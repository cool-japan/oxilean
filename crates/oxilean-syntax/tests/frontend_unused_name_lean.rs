//! **Generated syntax names against the declarations of the imports** (wave W11, step S4b,
//! entry 1), checked against real Lean on files written for it.
//!
//! A `syntax`, `notation`, `infix`, `macro`, … command without an explicit name gets the name
//! `mkNameFromParserSyntax` builds, made unused by `mkUnusedBaseName` (`Lean/Elab/Util.lean`,
//! lines 230-241): the suffixes `_1`, `_2`, … are added while `Macro.hasDecl` finds the name in
//! the current namespace. `hasDecl` (lines 197-200) reads `env.contains` with exporting off, on
//! the name's private form for the file's own module and on its public form: every constant of
//! every imported module whose data the file loads, the generated definitions of the imported
//! syntax commands included. In mode N those constants come from the imports' summaries made
//! from source ([`ModuleSummary::of_run`] puts the constants the command handlers declared into
//! the summary's declarations).
//!
//! The fixtures (`tests/fixtures/frontend/unused/`): five declaring modules (`src/UnT/*.lean`,
//! the build order in `MODULES.txt`) and seventeen importers (`use/*.lean`) that repeat the
//! imported notations in the same namespace (once, twice, in a `module` file and a non-`module`
//! file, through a public and a private import, with the first declaration in a `public
//! section`, outside it, `local`, `scoped`, or one level further down), plus `infixl` and
//! `macro`. Real Lean built the declaring modules with `lean -o` and answered every file with
//! `goldparse` of `gold-tools-v2` (`gold-src/UnT/<m>.jsonl` and `gold/<id>.jsonl`, the header's
//! `stats.seconds` removed) and with `lean` (`lean/<id>.txt`). The generator is
//! `handover/w11-s4b-work/unused/gen-unused.sh` of the corpus directory; the regeneration test
//! [`unused_name_fixtures_regenerate`] runs the same commands when `OXILEAN_LEAN_BIN` is set
//! (and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the toolchain's `lib/lean` in the
//! caller's `LEAN_PATH`).
//!
//! What is compared, per file: every command's tree, and the syntax kinds each command adds
//! (gold's `kind_add` of the next record, less the imported kinds an activation brings back,
//! against the kinds the driver registered for the command).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/unused")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules in build order.
fn modules() -> Vec<String> {
    read(&dir().join("MODULES.txt"))
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The importers.
fn importers() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(dir().join("use"))
        .unwrap_or_else(|e| panic!("use/: {e}"))
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".lean").map(str::to_owned)
        })
        .collect();
    ids.sort();
    ids
}

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// The summaries of the import closure of a file (the `UnT.*` modules its header names, and
/// theirs).
fn closure_of(all: &[ModuleSummary], text: &str) -> Vec<ModuleSummary> {
    let by: BTreeMap<String, &ModuleSummary> =
        all.iter().map(|s| (s.module.to_string(), s)).collect();
    let mut stack: Vec<String> = text
        .lines()
        .filter_map(|l| l.split_whitespace().last())
        .filter(|w| w.starts_with("UnT."))
        .map(str::to_owned)
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(m) = stack.pop() {
        if !seen.insert(m.clone()) {
            continue;
        }
        if let Some(s) = by.get(&m) {
            stack.extend(s.imports.iter().map(|i| i.module.to_string()));
        }
    }
    all.iter()
        .filter(|s| seen.contains(&s.module.to_string()))
        .cloned()
        .collect()
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// The kinds each command of a run registered (the file's own kinds after it, less those
/// before it).
fn kinds_per_command(run: &FileOutput) -> Vec<BTreeSet<String>> {
    let mut before = run.header.after.own_kinds.clone();
    let mut out = Vec::new();
    for c in &run.commands {
        let added: BTreeSet<String> = c
            .after
            .own_kinds
            .keys()
            .filter(|k| !before.contains_key(*k))
            .map(|k| k.to_string())
            .collect();
        out.push(added);
        before = c.after.own_kinds.clone();
    }
    out
}

/// Compares one run with its gold file.
fn compare(
    id: &str,
    run: &FileOutput,
    gold: &Path,
    imported: &BTreeSet<String>,
    out: &mut Vec<Difference>,
) {
    let records: Vec<serde_json::Value> = read(gold)
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    if run.header.after.unknown.is_some() {
        out.push((
            id.to_owned(),
            format!("header state not known: {:?}", run.header.after.unknown),
        ));
    }
    let ours = kinds_per_command(run);
    let commands = records.get(1..).unwrap_or_default();
    // Gold has no record for the end of input.
    let ran = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .count();
    if commands.len() != ran {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran),
        ));
    }
    for (i, c) in commands.iter().enumerate() {
        let Some(step) = run.commands.get(i) else {
            continue;
        };
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        if step.after.unknown.is_some() {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
        // The kinds command `i` added are in the next record's `kind_add` (the state the next
        // command is parsed in); the last command's are not recorded.
        let Some(next) = commands.get(i + 1) else {
            continue;
        };
        let lean: BTreeSet<String> = next["kind_add"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_str())
            .filter(|k| !imported.contains(*k))
            .map(str::to_owned)
            .collect();
        let mine = ours.get(i).cloned().unwrap_or_default();
        if mine != lean {
            out.push((
                id.to_owned(),
                format!("c{i}: kinds added: ours {mine:?}, lean {lean:?}"),
            ));
        }
    }
}

/// The kinds the summaries register (what an activation of an imported scoped entry adds).
fn imported_kinds(summaries: &[ModuleSummary]) -> BTreeSet<String> {
    summaries
        .iter()
        .flat_map(|s| s.parsers.iter())
        .filter_map(|p| p.kind.as_ref().map(|k| k.to_string()))
        .collect()
}

/// Every difference on the declaring modules and the importers, with `frontend_of` making the
/// driver over summaries; and the summaries of the declaring modules.
fn differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (Vec<Difference>, Vec<ModuleSummary>) {
    let mut out = Vec::new();
    let mut done: Vec<ModuleSummary> = Vec::new();
    for m in modules() {
        let text = read(&dir().join("src/UnT").join(format!("{m}.lean")));
        let closure = closure_of(&done, &text);
        let imported = imported_kinds(&closure);
        let frontend = frontend_of(closure);
        let mut config = FileConfig::plain(&format!("UnT/{m}.lean"));
        config.main_module = Name::dotted(&format!("UnT.{m}"));
        let run = frontend.parse_file(&text, &config);
        let gold = dir().join("gold-src/UnT").join(format!("{m}.jsonl"));
        compare(&format!("UnT.{m}"), &run, &gold, &imported, &mut out);
        done.push(ModuleSummary::of_run(&run));
    }
    for id in importers() {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let closure = closure_of(&done, &text);
        let imported = imported_kinds(&closure);
        let frontend = frontend_of(closure);
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(&id);
        let run = frontend.parse_file(&text, &config);
        let gold = dir().join("gold").join(format!("{id}.jsonl"));
        compare(&id, &run, &gold, &imported, &mut out);
    }
    (out, done)
}

/// **The gate**: every declaring module and every importer, read from its text over the
/// summaries of its closure, registers real Lean's kinds and gives real Lean's trees.
#[test]
fn generated_names_equal_real_lean() {
    let (d, summaries) = differences(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
    // The summaries hold the generated definitions as declarations: `UnT.Pub`'s three, the
    // public names (exported) of a `module` file.
    let pub_decls: BTreeSet<(String, bool)> = summaries
        .iter()
        .find(|s| s.module.to_string() == "UnT.Pub")
        .map(|s| {
            s.decls
                .iter()
                .filter(|d| d.name.to_string().contains(".term"))
                .map(|d| (d.name.to_string(), d.exported))
                .collect()
        })
        .unwrap_or_default();
    let expected: BTreeSet<(String, bool)> = ["Wq.termWq", "Wq.termWqs", "Wq.termWsc"]
        .into_iter()
        .map(|n| (n.to_owned(), true))
        .collect();
    assert_eq!(pub_decls, expected);
}

/// The planted fault `NoGeneratedDecls` (the summary leaves the handlers' constants out of its
/// declarations): the importers that repeat an imported notation in its namespace get the
/// imported name again.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_generated_decls_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (d, _) =
        differences(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::NoGeneratedDecls));
    let files: BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    eprintln!("NoGeneratedDecls: {d:#?}");
    // Every file whose real-Lean answer has a suffix caused by an imported constant: `UnT.Mid`
    // and the importers of `UnT.Pub`, `UnT.NonMod`, `UnT.Priv` and `UnT.Mid` that repeat a
    // notation in its namespace (not `m_other_ns`, not the importers of `UnT.Loc`, whose
    // constant is private, and not `m_infix`, whose suffixes come from its own commands).
    let expected: BTreeSet<&str> = [
        "UnT.Mid",
        "m_mid_once",
        "m_priv_once",
        "m_privall_once",
        "m_privimp_nosec",
        "m_privimp_pubsec",
        "m_pub_once",
        "m_pub_twice",
        "m_pubimp_nosec",
        "n_mid_once",
        "n_nonmod_once",
        "n_priv_once",
        "n_pub_once",
        "n_pub_twice",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The regeneration: real Lean builds the declaring modules (`lean -o`, below
/// `std::env::temp_dir()`) and answers every file with the recorded output.
#[test]
fn unused_name_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-unused-{}", std::process::id()));
    std::fs::create_dir_all(build.join("UnT")).expect("the build directory");
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    let strip = |text: &str| -> Vec<serde_json::Value> {
        text.lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).expect("JSON");
                if let Some(s) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
                    s.remove("seconds");
                }
                v
            })
            .collect()
    };
    let run_goldparse = |src: &Path, file: &str, recorded: &Path, fresh: &Path| {
        let Some(goldparse) = &goldparse else {
            return;
        };
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(build.join("gold"))
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(file)
            .env("LEAN_PATH", &lean_path)
            .current_dir(src)
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{file}: goldparse failed");
        assert!(
            strip(&read(fresh)) == strip(&read(recorded)),
            "{file}: goldparse's answer changed"
        );
    };
    for m in modules() {
        let status = std::process::Command::new(&lean)
            .arg("-o")
            .arg(build.join(format!("UnT/{m}.olean")))
            .arg("-i")
            .arg(build.join(format!("UnT/{m}.ilean")))
            .arg(format!("UnT/{m}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{m}: lean -o failed");
        run_goldparse(
            &dir().join("src"),
            &format!("UnT/{m}.lean"),
            &dir().join("gold-src/UnT").join(format!("{m}.jsonl")),
            &build.join("gold/UnT").join(format!("{m}.jsonl")),
        );
    }
    for id in importers() {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("use"))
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
        run_goldparse(
            &dir().join("use"),
            &format!("{id}.lean"),
            &dir().join("gold").join(format!("{id}.jsonl")),
            &build.join("gold").join(format!("{id}.jsonl")),
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}

/// The summaries of the declaring modules with `UnT.Pub`'s marked partial, each later one read
/// over the earlier ones (so `UnT.Mid`, which imports `UnT.Pub`, is read over a partial
/// summary).
fn summaries_over_partial_pub(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<ModuleSummary> {
    use oxilean_syntax::frontend::summary::SummaryStatus;
    let mut done: Vec<ModuleSummary> = Vec::new();
    for m in modules() {
        let text = read(&dir().join("src/UnT").join(format!("{m}.lean")));
        let frontend = frontend_of(closure_of(&done, &text));
        let mut config = FileConfig::plain(&format!("UnT/{m}.lean"));
        config.main_module = Name::dotted(&format!("UnT.{m}"));
        let mut summary = ModuleSummary::of_run(&frontend.parse_file(&text, &config));
        if m == "Pub" {
            summary.status = SummaryStatus::Partial {
                command_index: Some(1),
                cause: "planted for the test".to_owned(),
            };
        }
        done.push(summary);
    }
    done
}

/// The module of the `ImportedSummaryPartial` gap an importer starts with, if any.
fn partial_import_of(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
    id: &str,
) -> Option<String> {
    use oxilean_syntax::frontend::StateGapCause;
    let all = summaries_over_partial_pub(frontend_of);
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let frontend = frontend_of(closure_of(&all, &text));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let run = frontend.parse_file(&text, &config);
    let gap = run.header.after.unknown.as_ref()?;
    assert_eq!(
        gap.command_index, None,
        "{id}: the gap starts at the header"
    );
    // Every command is carried under it.
    assert!(run
        .commands
        .iter()
        .all(|c| c.after.unknown.as_ref() == Some(gap)));
    match &gap.cause {
        StateGapCause::ImportedSummaryPartial { module, cause } => {
            // The root cause, not nested, whichever module is the nearest.
            assert_eq!(cause, "planted for the test", "{id}");
            Some(module.to_string())
        }
        other => panic!("{id}: another cause {other:?}"),
    }
}

/// **Entry 3**: a file whose import closure holds a partial summary starts with the gap
/// `ImportedSummaryPartial`, naming the nearest such module in Lean's import order; a module
/// read over it has a partial summary itself; a file that does not load it is not affected.
#[test]
fn partial_summary_in_the_closure_is_a_named_gap() {
    use oxilean_syntax::frontend::summary::SummaryStatus;
    let frontend_of = |s| Frontend::new(layered(s));
    let all = summaries_over_partial_pub(&frontend_of);
    let mid = all
        .iter()
        .find(|s| s.module.to_string() == "UnT.Mid")
        .map(|s| s.status.clone());
    match mid {
        Some(SummaryStatus::Partial {
            command_index: None,
            cause,
        }) => {
            assert_eq!(
                cause,
                "ImportedSummaryPartial(UnT.Pub): planted for the test"
            );
        }
        other => panic!("UnT.Mid: {other:?}"),
    }
    assert_eq!(
        partial_import_of(&frontend_of, "m_pub_once").as_deref(),
        Some("UnT.Pub")
    );
    assert_eq!(
        partial_import_of(&frontend_of, "n_pub_once").as_deref(),
        Some("UnT.Pub")
    );
    // Through `UnT.Mid` (which imports `UnT.Pub`): the nearest partial module is `UnT.Mid`.
    assert_eq!(
        partial_import_of(&frontend_of, "m_mid_once").as_deref(),
        Some("UnT.Mid")
    );
    assert_eq!(partial_import_of(&frontend_of, "n_nonmod_once"), None);
}

/// The planted fault `NoPartialImports` (a partial summary in the closure ignored): the file
/// starts in a state counted as known.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_partial_imports_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend_of = |s| Frontend::new(layered(s)).with_fault(FrontendFault::NoPartialImports);
    assert_eq!(partial_import_of(&frontend_of, "m_pub_once"), None);
}
