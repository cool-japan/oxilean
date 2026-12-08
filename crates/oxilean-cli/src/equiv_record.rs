//! Equivalence recorders for the pipeline copies of this binary (`oxilean check`, the build
//! executor and the LSP analysis path).
//!
//! These tests are `#[ignore]`d: they do not assert anything, they print one record per input so
//! that the outputs of a pipeline can be compared before and after a change. Run them with
//!
//! ```text
//! OXILEAN_EQUIV_LIST=<file with one source path per line> \
//!     cargo test -p oxilean-cli --bin oxilean equiv_record_ -- --ignored --nocapture --test-threads 1
//! ```
//!
//! With `OXILEAN_EQUIV_STAGE=legacy` each copy runs through the frontend with the environment
//! and the [`LegacyPipeline`] options that reproduce the pipeline it replaced (stage 1 of the
//! equivalence check: the records must equal the ones taken before the replacement); without
//! it, each copy runs as it ships.
//!
//! Every input runs on its own thread (large stack, panics caught, time limit), so one input that
//! overflows the stack or loops cannot stop the others. The inputs are only read; nothing is
//! written.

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

/// Whether the recorders run the replaced copies' legacy setups (`OXILEAN_EQUIV_STAGE=legacy`).
pub(crate) fn legacy_stage() -> bool {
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

/// One record of `oxilean check` (`commands::check_source`): status, exit code, message.
fn record_cli_check(source: &str) -> Vec<String> {
    let result = if legacy_stage() {
        let (mut env, _) = frontend::environment(EnvSetup::StdHelpers);
        crate::commands::check_source_in(
            source,
            &mut env,
            &FrontendOptions::legacy(LegacyPipeline::Cli),
        )
    } else {
        crate::commands::check_source(source)
    };
    match result {
        Ok(()) => vec!["cli\tok".to_string()],
        Err(e) => vec![format!(
            "cli\terr\t{}\t{}",
            e.code.as_u32(),
            escape(&e.message)
        )],
    }
}

/// One record of the build executor (`build::BuildExecutor::execute_step`), run on the source
/// through a graph with one node.
fn record_build_step(source: &str) -> Vec<String> {
    use crate::build::{BuildConfig, BuildExecutor, BuildGraph, BuildNode};
    // The executor reads its source from disk: give it the text through a file below the
    // temporary directory, one per thread.
    let dir = std::env::temp_dir().join(format!(
        "oxilean_equiv_build_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        return vec!["build\tno-temp-dir".to_string()];
    }
    let file = dir.join("Main.lean");
    if std::fs::write(&file, source).is_err() {
        return vec!["build\tno-temp-file".to_string()];
    }
    let mut graph = BuildGraph::new();
    graph.add_node(BuildNode::new(
        "Main".to_string(),
        file.clone(),
        dir.join("Main.olean"),
    ));
    let config = BuildConfig {
        force_rebuild: true,
        ..BuildConfig::for_project(&dir)
    };
    let executor = BuildExecutor::new(config, graph);
    let (status, diagnostics) = if legacy_stage() {
        let (mut env, _) = frontend::environment(EnvSetup::Empty);
        executor.check_module_source(
            "Main",
            source,
            &mut env,
            &FrontendOptions::legacy(LegacyPipeline::BuildStep),
        )
    } else {
        let result = executor.execute_step("Main");
        (result.status, result.diagnostics)
    };
    let _ = std::fs::remove_dir_all(&dir);
    let mut lines = vec![format!("build\t{:?}", status)];
    for d in &diagnostics {
        lines.push(format!("bdiag\t{}", escape(d)));
    }
    lines
}

/// One record of the LSP analysis path (`lsp::analysis::elaborate_document`): every
/// declaration with its type, every diagnostic with its range, and the info-tree roots.
fn record_lsp_elaborate(source: &str) -> Vec<String> {
    let (decls, trees, diags) = if legacy_stage() {
        let (mut env, _) = frontend::environment(EnvSetup::Empty);
        crate::lsp::analysis::elaborate_document_in(
            source,
            &mut env,
            &FrontendOptions::legacy(LegacyPipeline::Lsp),
        )
    } else {
        crate::lsp::analysis::elaborate_document(source)
    };
    let mut lines = Vec::new();
    for (name, ty) in &decls {
        lines.push(format!("decl\t{}\t{}", escape(name), escape(ty)));
    }
    for d in &diags {
        lines.push(format!(
            "diag\t{:?}\t{}:{}-{}:{}\t{}",
            d.severity,
            d.range.start.line,
            d.range.start.character,
            d.range.end.line,
            d.range.end.character,
            escape(&d.message)
        ));
    }
    for t in &trees {
        if let oxilean_elab::info_tree::InfoTree::Node { info, .. } = t {
            lines.push(format!(
                "tree\t{}-{}\t{}",
                info.stx_range.0,
                info.stx_range.1,
                escape(&format!("{:?}", info.data))
            ));
        }
    }
    lines
}

#[test]
#[ignore = "equivalence recorder: needs OXILEAN_EQUIV_LIST, prints records"]
fn equiv_record_cli_check() {
    run_all("cli", record_cli_check);
}

#[test]
#[ignore = "equivalence recorder: needs OXILEAN_EQUIV_LIST, prints records"]
fn equiv_record_build_step() {
    run_all("build", record_build_step);
}

#[test]
#[ignore = "equivalence recorder: needs OXILEAN_EQUIV_LIST, prints records"]
fn equiv_record_lsp_elaborate() {
    run_all("lsp", record_lsp_elaborate);
}
