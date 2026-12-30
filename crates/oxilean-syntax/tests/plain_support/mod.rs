//! The helpers the plain-context fixture tests share (`tests/frontend_plain_lean.rs`,
//! `tests/frontend_generated_names_lean.rs` and `tests/frontend_rewritten_names_lean.rs`; each
//! test binary uses some of them, hence the `allow(dead_code)` on three): the fixture directory
//! `tests/fixtures/frontend/plain/`, the expected status of a fixture, the status check and the
//! comparison of the trees with the goldparse records of real Lean.

#[allow(dead_code)]
pub mod gaps;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGap};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/plain")
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The port's expected status of a fixture.
#[derive(Clone, Copy)]
pub enum Expected {
    /// Every state known.
    Known,
    /// The first gap at the command whose source starts with the text, its cause naming every
    /// word.
    GapAt(&'static str, &'static [&'static str]),
}

pub const NOT_PLAIN: &str = "ContextNotPlain";

pub fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

pub fn gap_of(run: &FileOutput) -> Option<StateGap> {
    run.commands
        .last()
        .map_or(&run.header.after, |c| &c.after)
        .unknown
        .clone()
}

pub fn index_of(run: &FileOutput, text: &str, prefix: &str) -> Option<usize> {
    run.commands.iter().position(|c| {
        c.range.is_some_and(|(start, _)| {
            text.get(run.clamped_byte_offset(start)..)
                .is_some_and(|t| t.starts_with(prefix))
        })
    })
}

/// The status of one run against the expectation; the index of the expected gap.
pub fn check_status(
    id: &str,
    run: &FileOutput,
    text: &str,
    exp: Expected,
    out: &mut Vec<String>,
) -> Option<usize> {
    let gap = gap_of(run);
    match exp {
        Expected::Known => {
            if let Some(g) = gap {
                out.push(format!("{id}: expected known, ours {g:?}"));
            }
            None
        }
        Expected::GapAt(prefix, words) => {
            let Some(at) = index_of(run, text, prefix) else {
                out.push(format!("{id}: no command starts with {prefix:?}"));
                return None;
            };
            let ok = gap.as_ref().is_some_and(|g| {
                let cause = format!("{:?}", g.cause);
                g.command_index == Some(at) && words.iter().all(|w| cause.contains(w))
            });
            if !ok {
                out.push(format!(
                    "{id}: expected the gap at {prefix:?} (c{at}) with {words:?}, ours {gap:?}"
                ));
            }
            Some(at)
        }
    }
}

/// The trees against Lean's up to the gap (inclusive).
pub fn compare_trees(
    id: &str,
    run: &FileOutput,
    gold: &Path,
    upto: Option<usize>,
    out: &mut Vec<String>,
) {
    let records: Vec<serde_json::Value> = read(gold)
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    if upto.is_none() && commands.len() != ran.len() {
        out.push(format!(
            "{id}: commands: lean {}, ours {}",
            commands.len(),
            ran.len()
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        if upto.is_some_and(|u| i > u) {
            break;
        }
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push(format!("{id}: c{i}: tree\nours {printed}\nlean {tree}"));
        }
    }
}

/// The summaries of `modules` (path below `src/`, module name; in import order), each file run
/// under the frontend `frontend_of` makes on the summaries before it, with the differences of
/// its status (known) and of its trees from Lean's.
#[allow(dead_code)]
pub fn module_summaries(
    modules: &[(&str, &str)],
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
    out: &mut Vec<String>,
) -> Vec<ModuleSummary> {
    let mut summaries = Vec::new();
    for &(path, module) in modules {
        let text = read(&dir().join("src").join(format!("{path}.lean")));
        let mut config = FileConfig::plain(&format!("{path}.lean"));
        config.main_module = Name::dotted(module);
        let run = frontend_of(summaries.clone()).parse_file(&text, &config);
        let upto = check_status(module, &run, &text, Expected::Known, out);
        let gold = dir().join("gold-src").join(format!("{path}.jsonl"));
        compare_trees(module, &run, &gold, upto, out);
        summaries.push(ModuleSummary::of_run(&run));
    }
    summaries
}

/// The differences of the file `use/{id}.lean` from the expected status and from Lean's trees.
#[allow(dead_code)]
pub fn row_differences(frontend: &Frontend, id: &str, exp: Expected) -> Vec<String> {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let run = frontend.parse_file(&text, &config);
    let mut out = Vec::new();
    let upto = check_status(id, &run, &text, exp, &mut out);
    let gold = dir().join("gold").join(format!("{id}.jsonl"));
    compare_trees(id, &run, &gold, upto, &mut out);
    out
}

/// Real Lean (`lean`, a binary) builds `modules` below `std::env::temp_dir()` and answers every
/// file of `ids` with the recorded output (`src-M`: the module `src/M.lean`, for one that Lean
/// refuses; every other id is a file of `use/`).
#[allow(dead_code)]
pub fn regenerate(lean: &std::ffi::OsStr, tag: &str, modules: &[(&str, &str)], ids: &[&str]) {
    let build = std::env::temp_dir().join(format!("oxilean-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&build).expect("the build directory");
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    for (path, _) in modules {
        let status = super::common::lean_command(lean)
            .arg("-o")
            .arg(build.join(format!("{path}.olean")))
            .arg("-i")
            .arg(build.join(format!("{path}.ilean")))
            .arg(format!("{path}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{path}: lean -o failed");
    }
    for id in ids {
        let module = id.strip_prefix("src-");
        let (folder, file) = module.map_or(("use", *id), |m| ("src", m));
        let output = super::common::lean_command(lean)
            .arg(format!("{file}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join(folder))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}
