//! Gates G11-TERMS, G11-ISPROP and G11-STD-CHAIN of wave E1 (decision G11 of
//! `e1-kernel-design`): Lean's library exports replayed in ONE environment,
//! one file after the other (`Init`, then `Std`, whose export names Init's
//! constants without carrying them), through the kernel's port of Lean's
//! `add_inductive` and `add_quot`.
//!
//! ```sh
//! OXILEAN_G11_FILES=…/library-4.37/Init.ndjson:…/library-4.37-Std/Std.ndjson \
//! OXILEAN_G11_EXPECTED=67292/616/4/197,51084/461/0/69 \
//! OXILEAN_G11_OUT=<a directory for the per-name lists> \
//!   cargo test --release -p oxilean-export --test g11_terms -- --ignored
//! ```
//!
//! Per file, in order: the declaration events and their three buckets, the
//! recursor records and the quotient records held against the constant of
//! their name in the environment after the replay with `Expr.equal` on
//! Lean's fields (`oxilean_export::first_difference` at `Sharing::Equal`,
//! whatever sharing the replay ran at, `OXILEAN_G11_SHARING`, default
//! `equal`), and the inductive types the replay installed with `is_prop`.
//! `OXILEAN_G11_EXPECTED` gives per file `events/recursors/quots/isProp`;
//! the gate fails on any other count, on any unsupported or rejected event,
//! and on any record that differs. `OXILEAN_G11_OUT` receives, per file,
//! `<stem>.events.tsv` (name, kind, verdict per event, in file order) and
//! `<stem>.isprop.txt` (the names of the inductive types installed with
//! `is_prop`), for the per-name comparisons of the gate scripts. The
//! verified events during whose check a kernel limit had been reached are
//! counted and named on stderr.
//!
//! No deadline is armed and the fuel budget stands at 2^62, which no
//! declaration reaches; `OXILEAN_GATE_TIME_LIMIT` (seconds, default 3,600)
//! bounds the process and names the declaration it ended at.

use std::fmt::Write as _;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use oxilean_export::{
    first_difference, limit_reached, read_streaming, ExportDecl, Limits, ReplayOutcome, Replayer,
    Sharing,
};
use oxilean_kernel::ConstantInfo;

/// The checking thread's stack (the command-line tool's default).
const STACK_BYTES: usize = 512 << 20;

/// The gate's per-declaration budget: armed, at a value no declaration
/// reaches, so that a verdict never rests on the budget (the deadline stays
/// unarmed for the same reason). What bounds the run is [`GateClock`].
const GATE_DECL_FUEL: u64 = 1 << 62;

/// The time limit on the gate process (`OXILEAN_GATE_TIME_LIMIT`, seconds;
/// default 3,600): when it ends the run, the process says where it stood and
/// exits with 124.
struct GateClock {
    at: std::sync::Arc<std::sync::Mutex<String>>,
}

impl GateClock {
    fn start() -> Self {
        let secs: u64 = std::env::var("OXILEAN_GATE_TIME_LIMIT")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(3_600);
        let at = std::sync::Arc::new(std::sync::Mutex::new("the first declaration".to_string()));
        let watched = std::sync::Arc::downgrade(&at);
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            // Ends with the gate: the clock's own handle is then gone.
            while let Some(at) = watched.upgrade() {
                if started.elapsed().as_secs() >= secs {
                    let at = at
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    let _ = std::io::Write::write_all(
                        &mut std::io::stderr(),
                        format!("GATE TIME LIMIT of {secs} s reached at {at}\n").as_bytes(),
                    );
                    std::process::exit(124);
                }
                drop(at);
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        Self { at }
    }

    fn stand_at(&self, what: String) {
        *self
            .at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = what;
    }
}

/// What one file gave.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct FileCounts {
    events: u64,
    verified: u64,
    unsupported: u64,
    rejected: u64,
    recursors: u64,
    recursors_differing: u64,
    quots: u64,
    quots_differing: u64,
    types: u64,
    is_prop: u64,
}

fn expected_counts(text: &str) -> Vec<(u64, u64, u64, u64)> {
    text.split(',')
        .map(|part| {
            let v: Vec<u64> = part
                .split('/')
                .map(|x| {
                    x.trim()
                        .parse::<u64>()
                        .unwrap_or_else(|e| panic!("{part}: {e}"))
                })
                .collect();
            assert_eq!(
                v.len(),
                4,
                "OXILEAN_G11_EXPECTED: {part} is not events/recs/quots/isProp"
            );
            (v[0], v[1], v[2], v[3])
        })
        .collect()
}

fn verdict_label(o: &ReplayOutcome) -> String {
    match o {
        ReplayOutcome::Checked => "verified".to_string(),
        ReplayOutcome::Unsupported { feature } => format!("unsupported ({feature})"),
        ReplayOutcome::Rejected { reason } => format!("rejected ({reason})"),
    }
}

fn run_gate() {
    let files: Vec<PathBuf> = std::env::var("OXILEAN_G11_FILES")
        .unwrap_or_else(|_| panic!("OXILEAN_G11_FILES is not set (see the module docs)"))
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    let expected = std::env::var("OXILEAN_G11_EXPECTED")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .map(|t| expected_counts(&t));
    let sharing: Sharing = std::env::var("OXILEAN_G11_SHARING")
        .unwrap_or_else(|_| "equal".to_string())
        .parse()
        .unwrap_or_else(|e| panic!("OXILEAN_G11_SHARING: {e}"));
    let out_dir = std::env::var_os("OXILEAN_G11_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("oxilean-g11-terms"));
    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| panic!("{out_dir:?}: {e}"));

    let mut replayer = Replayer::new().unwrap_or_else(|e| panic!("replayer: {e}"));
    replayer.set_per_decl_fuel(Some(GATE_DECL_FUEL));
    let clock = GateClock::start();
    replayer.set_sharing(sharing);
    let mut all = Vec::new();
    for path in &files {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut c = FileCounts::default();
        let mut events = String::new();
        let mut props = String::new();
        let mut first_bad: Vec<String> = Vec::new();
        let mut at_limit: Vec<String> = Vec::new();
        let file = File::open(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let start = std::time::Instant::now();
        read_streaming(BufReader::new(file), Limits::corpus(), |decl| {
            clock.stand_at(format!(
                "event {} of {stem}, '{}'",
                c.events,
                decl.primary_name()
            ));
            let entry = replayer.replay(&decl);
            c.events += 1;
            if let (true, Some(limit)) = (entry.outcome.is_checked(), limit_reached()) {
                at_limit.push(format!("{} ({}): {limit}", entry.name, entry.kind));
            }
            match &entry.outcome {
                ReplayOutcome::Checked => c.verified += 1,
                ReplayOutcome::Unsupported { .. } => c.unsupported += 1,
                ReplayOutcome::Rejected { .. } => c.rejected += 1,
            }
            if !entry.outcome.is_checked() && first_bad.len() < 10 {
                first_bad.push(format!("{}: {}", entry.name, verdict_label(&entry.outcome)));
            }
            let _ = writeln!(
                events,
                "{}\t{}\t{}",
                entry.name,
                entry.kind,
                verdict_label(&entry.outcome)
            );
            let env = replayer.env();
            let hold = |record: ConstantInfo, differing: &mut u64, bad: &mut Vec<String>| {
                let diff = match env.find(record.name()) {
                    Some(made) => first_difference(&record, made, Sharing::Equal),
                    None => Some("not in the environment".to_string()),
                };
                if let Some(d) = diff {
                    *differing += 1;
                    if bad.len() < 10 {
                        bad.push(format!("{}: {d}", record.name()));
                    }
                }
            };
            match decl {
                ExportDecl::Inductive(b) => {
                    for t in &b.types {
                        c.types += 1;
                        if let Some(ConstantInfo::Inductive(v)) = env.find(&t.common.name) {
                            if v.is_prop {
                                c.is_prop += 1;
                                let _ = writeln!(props, "{}", t.common.name);
                            }
                        }
                    }
                    for r in b.recs {
                        c.recursors += 1;
                        hold(
                            ConstantInfo::Recursor(r),
                            &mut c.recursors_differing,
                            &mut first_bad,
                        );
                    }
                }
                ExportDecl::Quot(q) => {
                    c.quots += 1;
                    hold(
                        ConstantInfo::Quotient(q),
                        &mut c.quots_differing,
                        &mut first_bad,
                    );
                }
                _ => {}
            }
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let secs = start.elapsed().as_secs_f64();
        std::fs::write(out_dir.join(format!("{stem}.events.tsv")), events)
            .unwrap_or_else(|e| panic!("write: {e}"));
        std::fs::write(out_dir.join(format!("{stem}.isprop.txt")), props)
            .unwrap_or_else(|e| panic!("write: {e}"));
        eprintln!(
            "G11 {stem} ({sharing} sharing, {secs:.1} s): events {} = {} verified . {} unsupported \
             . {} rejected; recursors {} ({} differing under Expr.equal); quot {} ({} differing); \
             inductive types {}, isProp {}{}",
            c.events,
            c.verified,
            c.unsupported,
            c.rejected,
            c.recursors,
            c.recursors_differing,
            c.quots,
            c.quots_differing,
            c.types,
            c.is_prop,
            if first_bad.is_empty() {
                String::new()
            } else {
                format!("; first: {}", first_bad.join("; "))
            }
        );
        eprintln!("G11 {stem}: accepted at a limit: {}", at_limit.len());
        for a in &at_limit {
            eprintln!("G11 {stem}: accepted at a limit: {a}");
        }
        all.push(c);
    }
    let total: u64 = all.iter().map(|c| c.events).sum();
    eprintln!("G11 chain: {total} events over {} files", all.len());
    for c in &all {
        assert_eq!((c.unsupported, c.rejected), (0, 0), "every event verified");
        assert_eq!(c.recursors_differing, 0, "every recursor record equal");
        assert_eq!(c.quots_differing, 0, "every quot record equal");
    }
    if let Some(exp) = expected {
        let got: Vec<(u64, u64, u64, u64)> = all
            .iter()
            .map(|c| (c.verified, c.recursors, c.quots, c.is_prop))
            .collect();
        assert_eq!(got, exp, "events/recursors/quots/isProp per file");
    }
}

#[test]
#[ignore = "needs Lean's library exports: OXILEAN_G11_FILES (see the module docs)"]
fn g11_terms_isprop_and_the_std_chain() {
    let handle = std::thread::Builder::new()
        .name("g11-terms".into())
        .stack_size(STACK_BYTES)
        .spawn(run_gate)
        .unwrap_or_else(|e| panic!("thread: {e}"));
    if let Err(panic) = handle.join() {
        std::panic::resume_unwind(panic);
    }
}
