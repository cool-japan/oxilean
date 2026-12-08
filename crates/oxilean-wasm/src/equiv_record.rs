//! Equivalence recorder for the WebAssembly API's `check` ([`crate::api::OxiLean::check`]).
//!
//! The test is `#[ignore]`d: it asserts nothing and prints one record per input so that the
//! outputs can be compared before and after a change. Run it with
//!
//! ```text
//! OXILEAN_EQUIV_LIST=<file with one source path per line> \
//!     cargo test -p oxilean-wasm --lib equiv_record_ -- --ignored --nocapture --test-threads 1
//! ```
//!
//! The inputs are only read; nothing is written.

use oxilean_elab::frontend::{self, EnvSetup, FrontendOptions, LegacyPipeline};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Time limit of one input.
const INPUT_TIMEOUT: Duration = Duration::from_secs(30);
/// Stack of the thread that runs one input.
const INPUT_STACK: usize = 256 << 20;

/// `s` on one line: backslash, newline, carriage return and tab escaped.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// The input files named by `OXILEAN_EQUIV_LIST`, or `None` when it is not set.
fn input_list() -> Option<Vec<PathBuf>> {
    let list = std::env::var_os("OXILEAN_EQUIV_LIST")?;
    let text = std::fs::read_to_string(&list).ok()?;
    Some(
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect(),
    )
}

/// Whether the recorder runs the legacy setup (`OXILEAN_EQUIV_STAGE=legacy`: an empty
/// environment and [`LegacyPipeline::Wasm`], i.e. stage 1 of the equivalence check).
fn legacy_stage() -> bool {
    std::env::var("OXILEAN_EQUIV_STAGE").is_ok_and(|v| v == "legacy")
}

/// `record(source)`; with `OXILEAN_EQUIV_STAGE=no-admit`, with nothing admitted (the frontend
/// as before admitted proofs, step 1d: solved tactic proofs fail (since step 2j with the placeholder's
/// error, before with the bare constant `sorry` the kernel rejected), the
/// term `sorry` an unknown name), the reference that separates 1d's admitting from the other
/// changes since the last accepted records.
fn record_in_stage(record: fn(&str) -> Vec<String>, source: &str) -> Vec<String> {
    if std::env::var("OXILEAN_EQUIV_STAGE").is_ok_and(|v| v == "no-admit") {
        oxilean_elab::tactic::trace::with_fault(
            oxilean_elab::tactic::trace::TraceFault::NoAdmitting,
            || record(source),
        )
    } else {
        record(source)
    }
}

/// Runs `record` on every input of the list and prints its lines, framed by `#\t<id>`.
fn run_all(tag: &str, record: fn(&str) -> Vec<String>) {
    let Some(inputs) = input_list() else {
        println!("{tag}: OXILEAN_EQUIV_LIST not set, nothing recorded");
        return;
    };
    for path in inputs {
        let id = input_id(&path);
        println!("#\t{id}");
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                println!("unreadable\t{}", escape(&e.to_string()));
                continue;
            }
        };
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .stack_size(INPUT_STACK)
            .spawn(move || {
                let lines = std::panic::catch_unwind(|| record_in_stage(record, &source));
                let _ = tx.send(lines);
            });
        if spawned.is_err() {
            println!("spawn-failed");
            continue;
        }
        match rx.recv_timeout(INPUT_TIMEOUT) {
            Ok(Ok(lines)) => {
                for line in lines {
                    println!("{line}");
                }
            }
            Ok(Err(_)) => println!("panic"),
            Err(_) => println!("timeout"),
        }
    }
}

/// The file stem of an input (its corpus id).
fn input_id(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One record of `OxiLean::check`: success, then every declaration, error and warning.
fn record_wasm_check(source: &str) -> Vec<String> {
    let mut ox = crate::api::OxiLean::new();
    let result = if legacy_stage() {
        let (mut env, _) = frontend::environment(EnvSetup::Empty);
        ox.check_in(
            source,
            &mut env,
            &FrontendOptions::legacy(LegacyPipeline::Wasm),
        )
    } else {
        ox.check(source)
    };
    let mut lines = vec![format!("wasm\tsuccess={}", result.success)];
    for d in &result.declarations {
        lines.push(format!(
            "decl\t{}\t{:?}\t{}",
            escape(&d.name),
            d.kind,
            escape(&d.ty)
        ));
    }
    for e in &result.errors {
        lines.push(format!(
            "error\t{:?}:{:?}\t{}",
            e.line,
            e.column,
            escape(&e.message)
        ));
    }
    for w in &result.warnings {
        lines.push(format!(
            "warning\t{:?}:{:?}\t{}",
            w.line,
            w.column,
            escape(&w.message)
        ));
    }
    lines
}

#[test]
#[ignore = "equivalence recorder: needs OXILEAN_EQUIV_LIST, prints records"]
fn equiv_record_wasm_check() {
    run_all("wasm", record_wasm_check);
}
