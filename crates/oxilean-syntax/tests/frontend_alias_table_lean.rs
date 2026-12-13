//! **Imported parsers compiled with the importing file's alias table** (wave W11, step S4b,
//! entry 7), checked against real Lean.
//!
//! Lean files an imported parser registration as `mkLazyImportedParser env opts s.aliases …`
//! (`Lean/Parser/Extension.lean`, lines 370-397): it is compiled with the alias table of the
//! importing file, after the imported initializers ran. The port does the same for the
//! registrations and constants whose compilation reaches an alias that differs in the file
//! (`frontend::imported`, crate-internal).
//!
//! The fixtures (`tests/fixtures/frontend/alias_table/`): `src/AliasV/Plain.lean` registers the
//! alias `w11vP` with a plain `initialize register_parser_alias` (a `module` file);
//! `src/AliasV/UseMeta.lean` imports it with `meta import` (the alias is in force there) and
//! exports `syntax "w11v" w11vP(term) : term`; five importers use `w11v 1`: `i_pub`, `i_plain`
//! and `i_pubboth` (`module` files: the plain initializer of a run-time import does not run, the
//! alias is not in force, Lean answers "failed to load parser `termW11v_`: parser `w11vP` was
//! not found" and the term is missing), `i_meta` (`meta import`) and `i_nonmod` (not a
//! `module`), where it parses. Real Lean built the two modules with `lean -o` and answered
//! every file with `goldparse` of `gold-tools-v2` (`stats.seconds` removed) and with `lean`
//! (`lean/<id>.txt`). The generator is `handover/w11-s4b-work/alias7/gen-alias7.sh` of the
//! corpus directory; [`alias_table_fixtures_regenerate`] runs the same commands when
//! `OXILEAN_LEAN_BIN` is set (and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the
//! toolchain's `lib/lean` in the caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/alias_table")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules in import order (path below `src/` without `.lean`, module name).
const MODULES: &[(&str, &str)] = &[
    ("AliasV/Plain", "AliasV.Plain"),
    ("AliasV/UseMeta", "AliasV.UseMeta"),
];

const IMPORTERS: &[&str] = &["i_meta", "i_nonmod", "i_plain", "i_pub", "i_pubboth"];

/// The importers where Lean's imported parser fails to load.
const NOT_IN_FORCE: &[&str] = &["i_plain", "i_pub", "i_pubboth"];

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// Rule E (step S4i): `AliasV.Plain` applies `@[combinator_parenthesizer w11vP]` (and `combinator_formatter`), whose row in the door table is `R` (`Lean.ParserCompiler.CombinatorAttribute.runDeclFor`): the state is the gap
/// `UserCodeInForce` from there on, in the module and in every importer. The rules under test
/// are unchanged: the trees after the gap are still compared with Lean's.
fn rule_e_gap(cause: &str) -> bool {
    common::is_rule_e_attribute_gap(cause, &["combinator_parenthesizer", "combinator_formatter"])
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// Compares one run with its gold file: the trees, and no state gap.
fn compare(id: &str, run: &FileOutput, gold: &Path, out: &mut Vec<Difference>) {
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
    if commands.len() != ran.len() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
        ));
    }
    if run
        .header
        .after
        .unknown
        .as_ref()
        .is_some_and(|g| !rule_e_gap(&format!("{:?}", g.cause)))
    {
        out.push((
            id.to_owned(),
            format!("header: {:?}", run.header.after.unknown),
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        if let Some(gap) = step
            .after
            .unknown
            .as_ref()
            .filter(|g| !rule_e_gap(&format!("{:?}", g.cause)))
        {
            out.push((id.to_owned(), format!("c{i}: {gap:?}")));
        }
    }
}

/// The runs of the declaring modules (each over the summaries of the ones before it) and of the
/// importers, with every difference from real Lean; `frontend_of` makes the driver.
fn runs(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (
    Vec<ModuleSummary>,
    Vec<(String, FileOutput)>,
    Vec<Difference>,
) {
    let mut out = Vec::new();
    let mut summaries = Vec::new();
    for (path, module) in MODULES {
        let frontend = frontend_of(summaries.clone());
        let text = read(&dir().join("src").join(format!("{path}.lean")));
        let mut config = FileConfig::plain(&format!("{path}.lean"));
        config.main_module = Name::dotted(module);
        let run = frontend.parse_file(&text, &config);
        compare(
            module,
            &run,
            &dir().join("gold-src").join(format!("{path}.jsonl")),
            &mut out,
        );
        summaries.push(ModuleSummary::of_run(&run));
    }
    let frontend = frontend_of(summaries.clone());
    let mut importer_runs = Vec::new();
    for id in IMPORTERS {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        compare(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            &mut out,
        );
        importer_runs.push(((*id).to_owned(), run));
    }
    (summaries, importer_runs, out)
}

/// **The gate**: the modules and the importers, read from text, give real Lean's trees with no
/// state gap: where the alias is not in force, the use of the imported notation is a parse
/// error with Lean's message.
#[test]
fn imported_parsers_use_the_files_alias_table() {
    let (_, importers, d) = runs(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
    for (id, run) in &importers {
        let lean = read(&dir().join("lean").join(format!("{id}.txt")));
        let ours: Vec<&str> = run
            .commands
            .iter()
            .flat_map(|c| c.output.messages.iter())
            .map(|m| m.data.as_str())
            .collect();
        let expected = "failed to load parser `termW11v_`: parser `w11vP` was not found";
        if NOT_IN_FORCE.contains(&id.as_str()) {
            assert!(lean.contains(expected), "{id}: {lean}");
            assert!(ours.iter().any(|m| m.contains(expected)), "{id}: {ours:?}");
        } else {
            assert!(!lean.contains("failed to load"), "{id}: {lean}");
            assert!(
                !ours.iter().any(|m| m.contains("failed to load")),
                "{id}: {ours:?}"
            );
        }
    }
}

/// The planted fault `ImportedEveryAlias` (imported parsers compiled with every alias of the
/// source): the three importers where the alias is not in force parse the notation.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_imported_every_alias_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, _, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::ImportedEveryAlias));
    eprintln!("ImportedEveryAlias: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(files, NOT_IN_FORCE.iter().copied().collect());
}

/// The regeneration: real Lean builds the three modules (`lean -o`, below
/// `std::env::temp_dir()`) and answers every file with the recorded output.
#[test]
fn alias_table_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-atable-{}", std::process::id()));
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
    for (path, _) in MODULES {
        let olean = build.join(format!("{path}.olean"));
        if let Some(parent) = olean.parent() {
            std::fs::create_dir_all(parent).expect("the build directory");
        }
        let status = std::process::Command::new(&lean)
            .arg("-o")
            .arg(&olean)
            .arg("-i")
            .arg(build.join(format!("{path}.ilean")))
            .arg(format!("{path}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{path}: lean -o failed");
        run_goldparse(
            &dir().join("src"),
            &format!("{path}.lean"),
            &dir().join("gold-src").join(format!("{path}.jsonl")),
            &build.join("gold").join(format!("{path}.jsonl")),
        );
    }
    for id in IMPORTERS {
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
