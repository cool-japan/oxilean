//! The asserting replay gate of the elaborator-core plan (section 5.3): the
//! full `Init` export written by Lean's bundled exporter, replayed on an empty
//! environment, must verify exactly the declarations the expected-count file
//! lists, with nothing unsupported and nothing rejected.
//!
//! ```sh
//! OXILEAN_LIBRARY_EXPORT=…/library-4.37/Init.ndjson \
//! OXILEAN_LIBRARY_EXPECTED=…/gate/expected-replay.json \
//!   cargo test --release -p oxilean-verify --test replay_gate -- --ignored
//! ```
//!
//! `expected-replay.json` is written by
//! `tools/elab-core-gates/gate/expected-replay.py` (run it as
//! `tools/elab-core-gates/gate/replay/run-gate.sh LOG_DIR` for the logged gate)
//! from the export's records before any replay: the verified count (constants
//! minus constructors, recursors and the excluded unsafe list, counted per
//! declaration event) and the event list (`events_file`: one JSON name array
//! and kind per line, in file order). The gate fails on any difference — a
//! count, a name, a kind, a header field, a non-verified declaration — and
//! prints the three buckets, the wall time and the peak resident set size,
//! and the verified declarations during whose check a kernel limit had been
//! reached (their count and names). `OXILEAN_REPLAY_EVENTS_OUT=<file>` writes
//! name, kind and verdict of every event.
//!
//! No wall-clock deadline is armed and the fuel budget stands at 2^62, which
//! no declaration reaches: a verdict of the gate rests on neither. The run is
//! bounded by a time limit on the process (`OXILEAN_GATE_TIME_LIMIT`,
//! seconds, default 3,600), which names the declaration it ended at.
//!
//! The planted faults of the gate are tests of this file too: a theorem
//! whose value is replaced by its type, a theorem whose type is replaced
//! by another theorem's, a constructor whose type is replaced inside its
//! inductive record, and a recursor whose first rule takes the second rule's
//! right-hand side must each be rejected under the mutated declaration's
//! name (an inductive record is one event, named by its first type).

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use oxilean_export::json::{self, JsonValue};
use oxilean_export::Sharing;
use oxilean_export::{check_header, read_records, Limits, Meta};
use oxilean_kernel::{Name, NameView};
use oxilean_verify::engine::verify_stream_inspect_with;
use oxilean_verify::sha256::Sha256;
use oxilean_verify::{Verdict, VerifyOptions};

/// The checking thread's stack (the command-line tool's default).
const STACK_BYTES: usize = 512 << 20;

/// The tests of this file run one at a time (the gate's wall time and peak
/// RSS are its own, whatever `--test-threads` says).
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Print a result line on the process's stderr itself: libtest captures the
/// output of the print macros of a passing test, and the gate's numbers must
/// show under the plain gate command.
fn report_line(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
}

fn env_path(var: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(p) => PathBuf::from(p),
        None => panic!("{var} is not set (see the module docs for the gate command)"),
    }
}

fn read_json(path: &Path) -> JsonValue {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {path:?}: {e}"));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{path:?} is not JSON: {e:?}"))
}

fn field<'a>(v: &'a JsonValue, key: &str) -> &'a JsonValue {
    v.as_object()
        .and_then(|m| m.get(key))
        .unwrap_or_else(|| panic!("expected-replay.json has no {key:?}"))
}

fn int_field(v: &JsonValue, key: &str) -> usize {
    field(v, key)
        .as_int_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("{key:?} is not a count"))
}

/// One component of a hierarchical name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Comp {
    Str(String),
    Num(u64),
}

/// A name as its components, root first (an owned, `Send` form of
/// [`Name`], compared component by component).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Comps(Vec<Comp>);

impl Comps {
    fn of_name(n: &Name) -> Self {
        let mut out = Vec::new();
        let mut cur = n.clone();
        loop {
            let next = match cur.view() {
                NameView::Anonymous => break,
                NameView::Str(p, s) => {
                    out.push(Comp::Str(s.to_string()));
                    p.clone()
                }
                NameView::Num(p, i) => {
                    out.push(Comp::Num(i));
                    p.clone()
                }
            };
            cur = next;
        }
        out.reverse();
        Self(out)
    }
}

impl std::fmt::Display for Comps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (k, c) in self.0.iter().enumerate() {
            if k > 0 {
                f.write_str(".")?;
            }
            match c {
                Comp::Str(s) => f.write_str(s)?,
                Comp::Num(i) => write!(f, "{i}")?,
            }
        }
        Ok(())
    }
}

/// A name from its JSON component array (strings and numbers).
fn name_of_components(v: &JsonValue) -> Comps {
    let parts = v
        .as_array()
        .unwrap_or_else(|| panic!("a name must be a JSON array, got {v:?}"));
    Comps(
        parts
            .iter()
            .map(|p| match p {
                JsonValue::Str(s) => Comp::Str(s.clone()),
                JsonValue::Int(i) => Comp::Num(
                    i.parse::<u64>()
                        .unwrap_or_else(|_| panic!("bad numeric name component {i}")),
                ),
                other => panic!("bad name component {other:?}"),
            })
            .collect(),
    )
}

/// The expected event list: (name, kind) per declaration event, in order.
fn expected_events(path: &Path) -> Vec<(Comps, String)> {
    let f = File::open(path).unwrap_or_else(|e| panic!("cannot open {path:?}: {e}"));
    let mut out = Vec::new();
    for (i, line) in BufReader::new(f).lines().enumerate() {
        let line = line.unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let (name, kind) = line
            .rsplit_once('\t')
            .unwrap_or_else(|| panic!("{path:?}:{}: no TAB", i + 1));
        let v =
            json::parse(name.as_bytes()).unwrap_or_else(|e| panic!("{path:?}:{}: {e:?}", i + 1));
        out.push((name_of_components(&v), kind.to_string()));
    }
    out
}

fn sha256_file(path: &Path) -> String {
    let mut f = File::open(path).unwrap_or_else(|e| panic!("cannot open {path:?}: {e}"));
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f
            .read(&mut buf)
            .unwrap_or_else(|e| panic!("cannot read {path:?}: {e}"));
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    h.finalize_hex()
}

fn meta_of_first_line(path: &Path) -> Meta {
    let f = File::open(path).unwrap_or_else(|e| panic!("cannot open {path:?}: {e}"));
    let mut line = String::new();
    BufReader::new(f)
        .read_line(&mut line)
        .unwrap_or_else(|e| panic!("cannot read {path:?}: {e}"));
    let v = json::parse(line.trim_end().as_bytes())
        .unwrap_or_else(|e| panic!("header of {path:?}: {e:?}"));
    let m = field(&v, "meta");
    let s = |outer: &str, inner: &str| -> String {
        field(field(m, outer), inner)
            .as_str()
            .unwrap_or_else(|| panic!("header field {outer}.{inner}"))
            .to_string()
    };
    Meta {
        exporter_name: s("exporter", "name"),
        exporter_version: s("exporter", "version"),
        lean_githash: s("lean", "githash"),
        lean_version: s("lean", "version"),
        format_version: s("format", "version"),
    }
}

/// Samples this process's resident set size (`ps -o rss=`, KiB) until
/// dropped; the peak is kept.
struct RssSampler {
    stop: Arc<AtomicBool>,
    peak_kib: Arc<AtomicU64>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl RssSampler {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let peak_kib = Arc::new(AtomicU64::new(0));
        let (s, p) = (Arc::clone(&stop), Arc::clone(&peak_kib));
        let pid = std::process::id().to_string();
        let handle = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                if let Ok(out) = std::process::Command::new("ps")
                    .args(["-o", "rss=", "-p", &pid])
                    .output()
                {
                    if let Ok(kib) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                        p.fetch_max(kib, Ordering::Relaxed);
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        Self {
            stop,
            peak_kib,
            handle: Some(handle),
        }
    }

    fn finish(mut self) -> u64 {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        self.peak_kib.load(Ordering::Relaxed)
    }
}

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

/// The options of the gate, decided before the first run: the reader's
/// corpus materialization budget, [`GATE_DECL_FUEL`] and no deadline.
fn gate_options() -> VerifyOptions {
    VerifyOptions {
        limits: Limits::corpus(),
        fail_fast: false,
        per_decl_fuel: Some(GATE_DECL_FUEL),
        per_decl_time_budget: None,
    }
}

/// One verify event, as the gate keeps it.
struct Event {
    name: Comps,
    kind: &'static str,
    verdict: Verdict,
    /// Of a verified declaration: the kernel limit reached during its check.
    accepted_at_limit: Option<&'static str>,
}

/// Verify a stream on a large-stack thread; returns the events and the
/// summary.
fn run_verify<R: BufRead + Send + 'static>(reader: R) -> (Vec<Event>, oxilean_verify::Summary) {
    let worker = std::thread::Builder::new()
        .name("replay-gate".to_string())
        .stack_size(STACK_BYTES)
        .spawn(move || {
            let clock = GateClock::start();
            let mut events = Vec::new();
            // The Init export is a library dump (shared by `Expr.equal`):
            // the gate holds every record at that strength, by name.
            let report = verify_stream_inspect_with(
                reader,
                "replay-gate",
                gate_options(),
                Sharing::Equal,
                |decl, ev| {
                    clock.stand_at(format!(
                        "the declaration after event {} ('{}')",
                        ev.index, ev.name
                    ));
                    events.push(Event {
                        name: Comps::of_name(&decl.primary_name()),
                        kind: ev.kind,
                        verdict: ev.verdict.clone(),
                        accepted_at_limit: ev.accepted_at_limit,
                    });
                },
            );
            report.map(|r| (events, r.summary))
        })
        .unwrap_or_else(|e| panic!("cannot start the replay thread: {e}"));
    match worker.join() {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => panic!("the export could not be read to the end: {e}"),
        Err(_) => panic!("the replay thread panicked"),
    }
}

#[test]
#[ignore = "needs the full Init export: OXILEAN_LIBRARY_EXPORT and OXILEAN_LIBRARY_EXPECTED"]
fn replay_gate() {
    let _one = one_at_a_time();
    let export = env_path("OXILEAN_LIBRARY_EXPORT");
    let expected_path = env_path("OXILEAN_LIBRARY_EXPECTED");
    let expected = read_json(&expected_path);
    let mut failures: Vec<String> = Vec::new();

    // The export is the one the expected file was computed from.
    let want_sha = field(&expected, "export_sha256")
        .as_str()
        .unwrap_or_else(|| panic!("export_sha256 is not a string"))
        .to_string();
    let got_sha = sha256_file(&export);
    if got_sha != want_sha {
        failures.push(format!(
            "export sha256 {got_sha} differs from expected-replay.json ({want_sha})"
        ));
    }

    // Written by the pinned exporter of the pinned Lean.
    for m in check_header(&meta_of_first_line(&export)) {
        failures.push(format!("header: {m}"));
    }

    let want_verified = int_field(&expected, "verified");
    let want_unsupported = int_field(&expected, "unsupported");
    let want_rejected = int_field(&expected, "rejected");
    let events_file = field(&expected, "events_file")
        .as_str()
        .map(PathBuf::from)
        .unwrap_or_else(|| expected_path.with_extension("names.tsv"));
    let want_events = expected_events(&events_file);

    let sampler = RssSampler::start();
    let started = Instant::now();
    let file = File::open(&export).unwrap_or_else(|e| panic!("cannot open {export:?}: {e}"));
    let (events, summary) = run_verify(BufReader::with_capacity(1 << 20, file));
    let wall = started.elapsed();
    let peak_kib = sampler.finish();

    report_line(&format!(
        "replay_gate: verified {} unsupported {} rejected {} total {} wall {:.1}s peak_rss {} MiB",
        summary.verified,
        summary.unsupported,
        summary.rejected,
        summary.total,
        wall.as_secs_f64(),
        peak_kib / 1024
    ));

    // Verified declarations whose check had reached a kernel limit.
    let at_limit: Vec<&Event> = events
        .iter()
        .filter(|e| e.accepted_at_limit.is_some())
        .collect();
    report_line(&format!(
        "replay_gate: accepted at a limit: {}",
        at_limit.len()
    ));
    for ev in &at_limit {
        report_line(&format!(
            "accepted at a limit: {} ({}): {}",
            ev.name,
            ev.kind,
            ev.accepted_at_limit.unwrap_or_default()
        ));
    }
    // The verdicts by name, for the comparison with another run.
    if let Some(path) = std::env::var_os("OXILEAN_REPLAY_EVENTS_OUT") {
        let mut text = String::new();
        for ev in &events {
            let verdict = match &ev.verdict {
                Verdict::Verified { .. } => "verified".to_string(),
                Verdict::Unsupported { feature } => format!("unsupported ({feature})"),
                Verdict::Rejected { reason } => format!("rejected ({reason})"),
            };
            text.push_str(&format!("{}\t{}\t{verdict}\n", ev.name, ev.kind));
        }
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("cannot write {path:?}: {e}"));
    }

    if summary.verified != want_verified {
        failures.push(format!(
            "verified {} != expected {want_verified}",
            summary.verified
        ));
    }
    if summary.unsupported != want_unsupported {
        failures.push(format!(
            "unsupported {} != expected {want_unsupported}",
            summary.unsupported
        ));
    }
    if summary.rejected != want_rejected {
        failures.push(format!(
            "rejected {} != expected {want_rejected}",
            summary.rejected
        ));
    }
    for ev in events
        .iter()
        .filter(|e| !matches!(e.verdict, Verdict::Verified { .. }))
    {
        if failures.len() > 60 {
            break;
        }
        failures.push(format!(
            "not verified: {} ({}): {:?}",
            ev.name, ev.kind, ev.verdict
        ));
    }

    // The full-name-list check: the events are the expected ones, name by
    // name (compared as names) and kind by kind, in file order.
    if events.len() != want_events.len() {
        failures.push(format!(
            "{} events, expected {}",
            events.len(),
            want_events.len()
        ));
    }
    let mut name_diffs = 0usize;
    for (i, (ev, (name, kind))) in events.iter().zip(&want_events).enumerate() {
        if ev.name != *name || ev.kind != kind {
            name_diffs += 1;
            if name_diffs <= 20 {
                failures.push(format!(
                    "event {i}: {} ({}) where the list has {name} ({kind})",
                    ev.name, ev.kind
                ));
            }
        }
    }
    if name_diffs > 20 {
        failures.push(format!("{name_diffs} events differ from the list in all"));
    }

    assert!(
        failures.is_empty(),
        "replay gate failed:\n  {}",
        failures.join("\n  ")
    );
}

// --- Planted faults ---------------------------------------------------------

/// The record key of an NDJSON line (`"def"`, `"thm"`, …, or an index tag's
/// record kind).
fn record_key(v: &JsonValue) -> Option<&str> {
    v.as_object()?
        .keys()
        .find(|k| !matches!(k.as_str(), "in" | "il" | "ie"))
        .map(String::as_str)
}

/// The lines of the export up to and including the `nth` theorem record
/// with no universe parameters (0-based), with that record parsed.
fn prefix_to_theorem(export: &Path, nth: usize) -> (Vec<String>, JsonValue) {
    let f = File::open(export).unwrap_or_else(|e| panic!("cannot open {export:?}: {e}"));
    let mut lines = Vec::new();
    let mut seen = 0usize;
    for line in BufReader::new(f).lines() {
        let line = line.unwrap_or_else(|e| panic!("{export:?}: {e}"));
        let is_thm = line.starts_with("{\"thm\":");
        lines.push(line);
        if !is_thm {
            continue;
        }
        let v = json::parse(lines[lines.len() - 1].as_bytes())
            .unwrap_or_else(|e| panic!("{export:?}: {e:?}"));
        let no_params = field(field(&v, "thm"), "levelParams")
            .as_array()
            .is_some_and(<[JsonValue]>::is_empty);
        if record_key(&v) == Some("thm") && no_params {
            if seen == nth {
                return (lines, v);
            }
            seen += 1;
        }
    }
    panic!(
        "{export:?} has fewer than {} theorems without universe parameters",
        nth + 1
    )
}

/// Replace the integer value of `"key":N` inside a record line.
fn set_index(line: &str, key: &str, value: &str) -> String {
    let pat = format!("\"{key}\":");
    let at = line
        .find(&pat)
        .unwrap_or_else(|| panic!("no {key:?} in {line}"))
        + pat.len();
    let end = line[at..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(line.len(), |k| at + k);
    format!("{}{}{}", &line[..at], value, &line[end..])
}

fn int_of(v: &JsonValue, key: &str) -> String {
    field(v, key)
        .as_int_str()
        .unwrap_or_else(|| panic!("{key:?} is not an index"))
        .to_string()
}

/// The kernel name of the last declaration record of `lines`.
fn last_decl_name(lines: &[String]) -> Comps {
    let text = lines.join("\n");
    let (store, _) = read_records(Cursor::new(text))
        .unwrap_or_else(|e| panic!("the unmutated prefix does not read: {e}"));
    store
        .decls
        .last()
        .and_then(|d| d.primary_name())
        .and_then(|n| store.kernel_name(n))
        .map(Comps::of_name)
        .unwrap_or_else(|| panic!("the prefix has no declaration record"))
}

/// Replay the mutated prefix and check: every declaration before the last
/// verifies, and the last — the mutated one — is rejected under its name.
fn assert_mutation_rejected(lines: Vec<String>, mutated: String, what: &str) {
    let name = last_decl_name(&lines);
    let mut text = lines[..lines.len() - 1].join("\n");
    text.push('\n');
    text.push_str(&mutated);
    text.push('\n');
    let (events, summary) = run_verify(Cursor::new(text.into_bytes()));
    report_line(&format!(
        "{what}: {name}: verified {} unsupported {} rejected {}",
        summary.verified, summary.unsupported, summary.rejected
    ));
    let (last, before) = events
        .split_last()
        .unwrap_or_else(|| panic!("{what}: no events"));
    for ev in before {
        assert!(
            matches!(ev.verdict, Verdict::Verified { .. }),
            "{what}: {} before the mutation is not verified: {:?}",
            ev.name,
            ev.verdict
        );
    }
    assert_eq!(
        last.name, name,
        "{what}: the last event names another constant"
    );
    match &last.verdict {
        Verdict::Rejected { reason } => report_line(&format!("{what}: rejected: {reason}")),
        other => panic!("{what}: {name} is not rejected: {other:?}"),
    }
    assert_eq!(
        summary.rejected, 1,
        "{what}: exactly one rejection expected"
    );
}

#[test]
#[ignore = "needs the full Init export: OXILEAN_LIBRARY_EXPORT"]
fn planted_changed_value_is_rejected() {
    let _one = one_at_a_time();
    let export = env_path("OXILEAN_LIBRARY_EXPORT");
    let (lines, rec) = prefix_to_theorem(&export, 0);
    let thm = field(&rec, "thm");
    // The proof replaced by the proposition it proves.
    let ty = int_of(thm, "type");
    assert_ne!(ty, int_of(thm, "value"));
    let last = lines.last().cloned().unwrap_or_default();
    let mutated = set_index(&last, "value", &ty);
    assert_mutation_rejected(lines, mutated, "planted changed value");
}

#[test]
#[ignore = "needs the full Init export: OXILEAN_LIBRARY_EXPORT"]
fn planted_changed_type_is_rejected() {
    let _one = one_at_a_time();
    let export = env_path("OXILEAN_LIBRARY_EXPORT");
    let (_, first) = prefix_to_theorem(&export, 0);
    let first_ty = int_of(field(&first, "thm"), "type");
    // The first later theorem (no universe parameters) whose statement
    // differs, given the first theorem's statement.
    let mut nth = 1;
    loop {
        let (lines, rec) = prefix_to_theorem(&export, nth);
        let thm = field(&rec, "thm");
        if int_of(thm, "type") != first_ty {
            let last = lines.last().cloned().unwrap_or_default();
            let mutated = set_index(&last, "type", &first_ty);
            assert_mutation_rejected(lines, mutated, "planted changed type");
            return;
        }
        nth += 1;
    }
}

/// The lines of the export up to and including the first inductive record
/// for which `pick` returns a mutated line; returns the lines and that line.
fn prefix_to_inductive(
    export: &Path,
    pick: impl Fn(&JsonValue, &str) -> Option<String>,
) -> (Vec<String>, String) {
    let f = File::open(export).unwrap_or_else(|e| panic!("cannot open {export:?}: {e}"));
    let mut lines = Vec::new();
    for line in BufReader::new(f).lines() {
        let line = line.unwrap_or_else(|e| panic!("{export:?}: {e}"));
        let is_ind = line.starts_with("{\"inductive\":");
        lines.push(line);
        if !is_ind {
            continue;
        }
        let last = &lines[lines.len() - 1];
        let v = json::parse(last.as_bytes()).unwrap_or_else(|e| panic!("{export:?}: {e:?}"));
        if let Some(mutated) = pick(field(&v, "inductive"), last) {
            return (lines, mutated);
        }
    }
    panic!("{export:?} has no inductive record to mutate")
}

fn array<'a>(v: &'a JsonValue, key: &str) -> &'a [JsonValue] {
    field(v, key)
        .as_array()
        .unwrap_or_else(|| panic!("{key:?} is not an array"))
}

/// GK-11: a constructor type changed inside an inductive record — the first
/// constructor's type replaced by its inductive type's type (a constructor
/// whose result is not the inductive type) — is rejected under the
/// record's name.
#[test]
#[ignore = "needs the full Init export: OXILEAN_LIBRARY_EXPORT"]
fn planted_changed_constructor_is_rejected() {
    let _one = one_at_a_time();
    let export = env_path("OXILEAN_LIBRARY_EXPORT");
    let (lines, mutated) = prefix_to_inductive(&export, |ind, line| {
        let ctors = array(ind, "ctors");
        let types = array(ind, "types");
        let (first_ctor, first_type) = (ctors.first()?, types.first()?);
        let ty = int_of(first_type, "type");
        if int_of(first_ctor, "type") == ty {
            return None;
        }
        // Keys are sorted: the first `"type":` of the line is the first
        // constructor's (`ctors` precede `recs` and `types`).
        Some(set_index(line, "type", &ty))
    });
    assert_mutation_rejected(lines, mutated, "planted changed constructor");
}

/// GK-11: one recursor rule changed — the first rule's right-hand side
/// replaced by the second rule's — is rejected under the record's name.
#[test]
#[ignore = "needs the full Init export: OXILEAN_LIBRARY_EXPORT"]
fn planted_changed_recursor_rule_is_rejected() {
    let _one = one_at_a_time();
    let export = env_path("OXILEAN_LIBRARY_EXPORT");
    let (lines, mutated) = prefix_to_inductive(&export, |ind, line| {
        let rec = array(ind, "recs").first()?;
        let rules = array(rec, "rules");
        let (r0, r1) = (rules.first()?, rules.get(1)?);
        let rhs1 = int_of(r1, "rhs");
        if int_of(r0, "rhs") == rhs1 {
            return None;
        }
        // The first `"rhs":` of the line is the first recursor's first rule.
        Some(set_index(line, "rhs", &rhs1))
    });
    assert_mutation_rejected(lines, mutated, "planted changed recursor rule");
}
