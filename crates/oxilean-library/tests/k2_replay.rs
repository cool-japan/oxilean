//! Gate G-K2-REPLAY (wave E1, decision K2.f): the replay of step S1's
//! generic `Replayer<E: KernelEnvMut = Environment>` (`Replayer::with_env`,
//! `Replayer::replay`, `Replayer::env`) through the layered environment of
//! step S4. Ignored by default (it reads the library dumps and a cache). Run
//! it as
//!
//! ```text
//! OXILEAN_K2_INIT_DUMP=<Init dump> OXILEAN_K2_STD_DUMP=<Std layered dump> \
//! OXILEAN_LIBRARY_CACHE=<Init cache> OXILEAN_K2_INIT_NAMES=<gate/expected-replay.names.tsv> \
//! OXILEAN_K2_STD_NAMES=<gate-Std/expected-replay.names.tsv> OXILEAN_K2_OUT=<directory> \
//!   cargo test --release -p oxilean-library --test k2_replay -- --ignored --nocapture
//! ```
//!
//! No deadline is armed and the fuel budget stands at 2^62, which no
//! declaration reaches; `OXILEAN_GATE_TIME_LIMIT` (seconds, default 3,600)
//! bounds the process and names the declaration it ended at.
//!
//! 1. `g_k2_replay_init`: Init's export replayed through `Replayer<FileEnv>`
//!    into a `FileEnv` whose base is the empty header (every constant goes
//!    into the overlay through `add_checked`) and, record by record, through
//!    `Replayer<Environment>`: the same verdict per declaration (the two
//!    per-name outcome files written to `OXILEAN_K2_OUT` are equal), every
//!    one checked, and as many as the expected names file has lines
//!    (67,292).
//! 2. `g_k2_replay_std`: a `FileEnv` over Init's cache serves the lookups of
//!    a replay of Std's own export into its overlay: every declaration
//!    checked, the names and their order those of the expected names file
//!    (51,084).
//! 3. `g_k2_replay_planted`: an `add_checked` that drops a constructor
//!    (`EnvPlant::DropConstructor`): the replay of Init's export rejects a
//!    declaration. The first rejected one is the first declaration after the
//!    first inductive block that reaches the dropped constructor (measured
//!    on Init: `HXor.recOn`, whose type holds the recursor's minor premise
//!    over `HXor.mk`); the block itself, its recursor included, is checked
//!    before `add_checked` drops the constructor.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use oxilean_export::{limit_reached, ReplayEntry, ReplayOutcome, Replayer};
use oxilean_kernel::{KernelEnv, Name};
use oxilean_library::build::CHECK_STACK_BYTES;
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::env::{EnvPlant, FileEnv, HeaderBase, LibrarySession};
use oxilean_library::loader::Library;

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

fn env_path(var: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {var}"))
}

fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(f)
        .expect("spawn")
        .join()
        .expect("join");
}

/// One line of a per-name outcome file.
fn line(e: &ReplayEntry) -> String {
    let verdict = match &e.outcome {
        ReplayOutcome::Checked => "checked".to_string(),
        ReplayOutcome::Unsupported { feature } => format!("unsupported: {feature}"),
        ReplayOutcome::Rejected { reason } => format!("rejected: {reason}"),
    };
    format!("{}\t{}\t{verdict}", e.name, e.kind)
}

/// The primary names of an expected names file (`["A", "b", 1]<TAB>kind`).
fn expected_names(path: &PathBuf) -> Vec<Name> {
    std::fs::read_to_string(path)
        .expect("expected names")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let key = l.split('\t').next().unwrap_or_default();
            let parts: Vec<serde_json::Value> = serde_json::from_str(key).expect("name key");
            parts.into_iter().fold(Name::anonymous(), |n, c| match c {
                serde_json::Value::String(s) => n.append_str(s),
                serde_json::Value::Number(k) => n.append_num(k.as_u64().expect("component")),
                other => panic!("name component {other}"),
            })
        })
        .collect()
}

struct Counts {
    checked: u64,
    unsupported: u64,
    rejected: u64,
}

impl Counts {
    fn new() -> Self {
        Self {
            checked: 0,
            unsupported: 0,
            rejected: 0,
        }
    }
    fn add(&mut self, e: &ReplayEntry) {
        match e.outcome {
            ReplayOutcome::Checked => self.checked += 1,
            ReplayOutcome::Unsupported { .. } => self.unsupported += 1,
            ReplayOutcome::Rejected { .. } => self.rejected += 1,
        }
    }
}

#[test]
#[ignore = "needs the Init dump, its expected names file and an output directory"]
fn g_k2_replay_init() {
    on_big_stack(|| {
        let dump = DumpDir::open(env_path("OXILEAN_K2_INIT_DUMP")).expect("Init dump");
        let expected = expected_names(&env_path("OXILEAN_K2_INIT_NAMES"));
        let out = env_path("OXILEAN_K2_OUT");
        std::fs::create_dir_all(&out).expect("output directory");
        let mut legacy = Replayer::new().expect("replayer");
        legacy.set_per_decl_fuel(Some(GATE_DECL_FUEL));
        let mut layered = Replayer::with_env(FileEnv::empty());
        layered.set_per_decl_fuel(Some(GATE_DECL_FUEL));
        let mut f_legacy = std::io::BufWriter::new(
            std::fs::File::create(out.join("init.environment.tsv")).expect("create"),
        );
        let mut f_layered = std::io::BufWriter::new(
            std::fs::File::create(out.join("init.file_env.tsv")).expect("create"),
        );
        let (mut counts, mut differing, mut k) = (Counts::new(), 0u64, 0usize);
        let mut out_of_order = 0u64;
        let clock = GateClock::start();
        dump.stream_space(DumpLevel::Private, |decl, _span| {
            clock.stand_at(format!("event {k} of Init, '{}'", decl.primary_name()));
            let a = legacy.replay(&decl);
            let b = layered.replay(&decl);
            let (la, lb) = (line(&a), line(&b));
            if la != lb {
                differing += 1;
                if differing <= 20 {
                    println!("differs: Environment `{la}`, FileEnv `{lb}`");
                }
            }
            if expected.get(k) != Some(&b.name) {
                out_of_order += 1;
            }
            k += 1;
            counts.add(&b);
            writeln!(f_legacy, "{la}").expect("write");
            writeln!(f_layered, "{lb}").expect("write");
            Ok(())
        })
        .expect("stream the export");
        f_legacy.flush().expect("flush");
        f_layered.flush().expect("flush");
        let env = layered.env();
        println!(
            "G-K2-REPLAY Init into an empty base: {} · {} · {} (expected {} · 0 · 0); verdicts \
             differing from Replayer<Environment>: {differing}; events not at the expected \
             name: {out_of_order}; overlay constants {}; storage failure {:?}",
            counts.checked,
            counts.unsupported,
            counts.rejected,
            expected.len(),
            env.local_len(),
            env.storage_failure()
        );
        assert_eq!(differing, 0);
        assert_eq!(out_of_order, 0);
        assert_eq!(
            (counts.checked, counts.unsupported, counts.rejected),
            (expected.len() as u64, 0, 0)
        );
    });
}

#[test]
#[ignore = "needs the Init cache, Std's layered dump, its expected names file and an output directory"]
fn g_k2_replay_std() {
    on_big_stack(|| {
        let library =
            Arc::new(Library::open(&env_path("OXILEAN_LIBRARY_CACHE"), None).expect("Init cache"));
        let dump = DumpDir::open(env_path("OXILEAN_K2_STD_DUMP")).expect("Std dump");
        let expected = expected_names(&env_path("OXILEAN_K2_STD_NAMES"));
        let out = env_path("OXILEAN_K2_OUT");
        std::fs::create_dir_all(&out).expect("output directory");
        let session = LibrarySession::new(vec![Arc::clone(&library)]).expect("session");
        let env = session
            .file_env(&library.dump_header(DumpLevel::Private))
            .expect("the base of `import Init`");
        let base_constants = env.base().len();
        let mut layered = Replayer::with_env(env);
        layered.set_per_decl_fuel(Some(GATE_DECL_FUEL));
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(out.join("std.file_env.tsv")).expect("create"),
        );
        let (mut counts, mut k, mut out_of_order) = (Counts::new(), 0usize, 0u64);
        let (clock, mut at_limit) = (GateClock::start(), Vec::<String>::new());
        dump.stream_space(DumpLevel::Private, |decl, _span| {
            clock.stand_at(format!("event {k} of Std, '{}'", decl.primary_name()));
            let e = layered.replay(&decl);
            if let (true, Some(limit)) = (e.outcome.is_checked(), limit_reached()) {
                at_limit.push(format!("{} ({}): {limit}", e.name, e.kind));
            }
            if !e.outcome.is_checked() && counts.unsupported + counts.rejected < 20 {
                println!("{}", line(&e));
            }
            if expected.get(k) != Some(&e.name) {
                out_of_order += 1;
            }
            k += 1;
            counts.add(&e);
            writeln!(f, "{}", line(&e)).expect("write");
            Ok(())
        })
        .expect("stream the export");
        f.flush().expect("flush");
        let env = layered.env();
        println!(
            "G-K2-REPLAY Std over Init's cache: {} · {} · {} (expected {} · 0 · 0); events not \
             at the expected name: {out_of_order}; base constants {base_constants} (decoded \
             {}), overlay constants {}; storage failure {:?}",
            counts.checked,
            counts.unsupported,
            counts.rejected,
            expected.len(),
            env.base().decoded_count(),
            env.local_len(),
            env.storage_failure()
        );
        println!("G-K2-REPLAY Std: accepted at a limit: {}", at_limit.len());
        for a in &at_limit {
            println!("G-K2-REPLAY Std: accepted at a limit: {a}");
        }
        assert_eq!(env.storage_failure(), None);
        assert_eq!(out_of_order, 0);
        assert_eq!(
            (counts.checked, counts.unsupported, counts.rejected),
            (expected.len() as u64, 0, 0)
        );
    });
}

#[test]
#[ignore = "needs the Init dump"]
fn g_k2_replay_planted() {
    on_big_stack(|| {
        let dump = DumpDir::open(env_path("OXILEAN_K2_INIT_DUMP")).expect("Init dump");
        let planted = FileEnv::new(Arc::new(HeaderBase::empty_with(EnvPlant::DropConstructor)));
        let mut layered = Replayer::with_env(planted);
        layered.set_per_decl_fuel(Some(GATE_DECL_FUEL));
        let mut first: Option<String> = None;
        let mut rejected = 0u64;
        let mut seen = 0u64;
        // the first 2,000 declarations are enough to meet a recursor's use
        let _ = dump.stream_space(DumpLevel::Private, |decl, _span| {
            let e = layered.replay(&decl);
            seen += 1;
            if !e.outcome.is_checked() {
                rejected += 1;
                if first.is_none() {
                    first = Some(line(&e));
                }
            }
            if seen >= 2_000 {
                return Err(oxilean_library::LibraryError::Invalid("enough".into()));
            }
            Ok(())
        });
        println!(
            "G-K2-REPLAY planted (add_checked drops a constructor): {rejected} of the first \
             {seen} declarations not checked; first: {first:?}"
        );
        assert!(rejected > 0, "the planted fault is not caught");
    });
}
