//! **Character mappings from source** (wave W11, step S4b, entry 2), checked against real Lean
//! and against the grammar dump.
//!
//! Mathlib's `Mathlib/Util/Superscript.lean` defines `Mapping.superscript` and
//! `Mapping.subscript` as `mkMapping "…" "…"` (lines 62-69); the parsers `superscript` and
//! `subscript` name them, so a module that imports it needs the mappings as data (the grammar
//! dump's `mapping` records). In mode N the declaration handler evaluates such a definition with
//! the crate's hand port of `mkMapping` ([`oxilean_syntax::native::script::mapping_constructor`])
//! and the module's summary carries the records ([`ModuleSummary::of_run`]).
//!
//! The fixtures (`tests/fixtures/frontend/script/`): `src/Mathlib/Util/Superscript.lean`, a copy
//! of Mathlib's file at the pinned commit with its one import `public import Mathlib.Init`
//! replaced by `public import Lean` (the module, its constants and its mappings keep Mathlib's
//! names; nothing in the file uses `Mathlib.Init`), and five importers (`use/*.lean`): the two
//! notations as Mathlib uses them (`n_use`, `m_use`), a file that defines its own mapping and
//! parser the same way, untyped and typed (`n_own`, `n_own_typed`), and a definition of the
//! mapping type with another value (`n_other_value`: a named gap). Real Lean built the module
//! with `lean -o` and answered every file with `goldparse` of `gold-tools-v2`
//! (`gold-src/Mathlib/Util/Superscript.jsonl`, `gold/<id>.jsonl`, `stats.seconds` removed) and
//! with `lean` (`lean/<id>.txt`); `dump-mappings.jsonl` holds the two records of the grammar
//! dump (`grammar-v2/mathlib.mappings.jsonl`). The generator is
//! `handover/w11-s4b-work/script/gen-script.sh` of the corpus directory; the regeneration test
//! [`mapping_fixtures_regenerate`] runs the same commands when `OXILEAN_LEAN_BIN` is set (and
//! `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the toolchain's `lib/lean` in the
//! caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/script")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const IMPORTERS: &[&str] = &["m_use", "n_other_value", "n_own", "n_own_typed", "n_use"];

/// The fixture's one instance (line 39): `Hashable` at `Char`, a toolchain class at a toolchain
/// type, so the port cannot show it harmless (step S4n, entry 4, `ForeignInstance`).
const FOREIGN_INSTANCE: &str = "instance : Hashable Char := ⟨fun c => hash c.val⟩";

/// The `deriving Inhabited` clause of the module's `structure Mapping`: since step S4o an
/// instance of a toolchain class at a user type is foreign whatever its arguments (the class-head
/// rule, finding N1 of the narrow check of S4n), so it is blanked like [`FOREIGN_INSTANCE`].
/// Both stay blanked after step S4p's class table: `Hashable Char` has no user type at all, and
/// `Inhabited` is not narrowed (toolchain instances with a variable head at its top priority).
const FOREIGN_DERIVING: &str = "  deriving Inhabited\n";

/// The run of the module and its summary.
fn superscript(frontend: &Frontend) -> (FileOutput, ModuleSummary) {
    superscript_text(
        frontend,
        &read(&dir().join("src/Mathlib/Util/Superscript.lean")),
    )
}

/// The summary of the module with its line [`FOREIGN_INSTANCE`] (and since step S4o its
/// clause [`FOREIGN_DERIVING`]) blanked: since step S4n the
/// definitions after that instance are undecided in the real module (the wide side of entry 4:
/// an instance of `Hashable Char` cannot change a mapping, but the rule decides from the
/// conclusion alone), so the rules under test here (the evaluation of mapping definitions,
/// their records, the importers' use of them) are run on the module without it. Lean's answers
/// are those of the real module; the instance concerns hashing of characters only.
fn superscript_plain_summary(frontend: &Frontend) -> ModuleSummary {
    let text = read(&dir().join("src/Mathlib/Util/Superscript.lean"));
    assert!(
        text.contains(FOREIGN_INSTANCE) && text.contains(FOREIGN_DERIVING),
        "the fixture's instance line and deriving clause"
    );
    superscript_text(
        frontend,
        &text
            .replacen(FOREIGN_INSTANCE, "", 1)
            .replacen(FOREIGN_DERIVING, "\n", 1),
    )
    .1
}

fn superscript_text(frontend: &Frontend, text: &str) -> (FileOutput, ModuleSummary) {
    let mut config = FileConfig::plain("Mathlib/Util/Superscript.lean");
    config.main_module = Name::dotted("Mathlib.Util.Superscript");
    let run = frontend.parse_file(text, &config);
    let summary = ModuleSummary::of_run(&run);
    (run, summary)
}

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// Rule E (step S4i): `Mathlib.Util.Superscript` applies `@[combinator_parenthesizer superscript]` (and `combinator_formatter`), whose row in the door table is `R` (`Lean.ParserCompiler.CombinatorAttribute.runDeclFor`): the state is the gap
/// `UserCodeInForce` from there on, in the module and in every importer. The rules under test
/// are unchanged: the trees after the gap are still compared with Lean's.
///
/// Step S4n (entry 4): in the real module the `deriving Inhabited` of `Mapping` after
/// [`FOREIGN_INSTANCE`] is the gap `ContextNotPlain` with `ForeignInstance` (E4), counted like
/// the rule-E gap; the trees are still compared with Lean's.
fn rule_e_gap(cause: &str) -> bool {
    common::is_rule_e_attribute_gap(cause, &["combinator_parenthesizer", "combinator_formatter"])
        || (cause.contains("ContextNotPlain") && cause.contains("ForeignInstance"))
}

/// Step S4n, instance 4: E4 consults only the foreign-rule condition, so the real module's
/// `deriving Inhabited` after [`FOREIGN_INSTANCE`] is no longer a gap; its first gap is now
/// `def superscript` (command 19), which names `scriptParser`, a definition after the instance
/// that is in doubt (E1, `ForeignInstance`: not entered as a parser constant), so the evaluator
/// refuses it (`CommandNotImplemented`: a gap, the wide side of entry 4). Counted like the
/// rule-E gap in the real module only; the trees are still compared with Lean's.
fn script_parser_in_doubt(difference: &str) -> bool {
    difference.contains("CommandNotImplemented")
        && difference.contains(
            "Mathlib.Tactic.Superscript.scriptParser which is not a parser constant with a known signature",
        )
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// Compares one run with its gold file: trees, and no state gap unless `expected_gap` names
/// the command index whose own gap is expected (then every later command carries it, and the
/// trees from that command on are not compared: the state they are parsed in is not known).
fn compare(
    id: &str,
    run: &FileOutput,
    gold: &Path,
    expected_gap: Option<usize>,
    out: &mut Vec<Difference>,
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
        let gap_expected = expected_gap.is_some_and(|g| i >= g);
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree && expected_gap.is_none_or(|g| i <= g) {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        let rule_e = step
            .after
            .unknown
            .as_ref()
            .is_some_and(|g| rule_e_gap(&format!("{:?}", g.cause)));
        if !rule_e && step.after.unknown.is_some() != gap_expected {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
}

/// Every difference on the module and the importers, with `frontend_of` making the driver.
fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<Difference> {
    let mut out = Vec::new();
    let (run, _) = superscript(&frontend_of(Vec::new()));
    let summary = superscript_plain_summary(&frontend_of(Vec::new()));
    let mut module_out = Vec::new();
    compare(
        "Mathlib.Util.Superscript",
        &run,
        &dir().join("gold-src/Mathlib/Util/Superscript.jsonl"),
        None,
        &mut module_out,
    );
    out.extend(
        module_out
            .into_iter()
            .filter(|(_, d)| !script_parser_in_doubt(d)),
    );
    let frontend = frontend_of(vec![summary]);
    for id in IMPORTERS {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        // `def myScript (p : Parser) : Parser := Superscript.scriptParser myMap …` (command 2
        // of `n_own`, `n_own_typed`): the evaluator of an importer knows the signatures of the
        // toolchain's parser functions only, not those of a summary's hand-written parser
        // (`scriptParser`, an `opaque` def record without parameters): a named gap (open).
        let expected_gap = matches!(*id, "n_own" | "n_own_typed").then_some(2);
        compare(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            expected_gap,
            &mut out,
        );
        if let Some(g) = expected_gap {
            let cause = run
                .commands
                .get(g)
                .and_then(|c| c.after.unknown.as_ref())
                .map(|g| g.cause.clone());
            let named = matches!(
                &cause,
                Some(StateGapCause::CommandNotImplemented(n))
                    if format!("{n:?}").contains("Mathlib.Tactic.Superscript.scriptParser which is not a parser constant with a known signature")
            );
            // Rule E (step S4i): the header's gap of the closure's `combinator_parenthesizer`
            // comes first; the named gap above is behind it.
            let rule_e = cause
                .as_ref()
                .is_some_and(|c| rule_e_gap(&format!("{c:?}")));
            if !named && !rule_e {
                out.push((id.to_string(), format!("the gap is not named: {cause:?}")));
            }
        }
    }
    out
}

/// **The gate**: the module and every importer, read from text, give real Lean's trees (the
/// importers over the module's summary made from source), and the definition of a mapping type
/// with another value is a named gap.
#[test]
fn mappings_from_source_equal_real_lean() {
    let d = differences(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
}

/// A definition of a character mapping type (a structure with the fields `toNormal` and
/// `toSpecial` declared in the file) whose value is not `mkMapping` of two string literals is a
/// named gap: its value needs Lean's evaluator. (In an importer the type of an imported
/// structure is not known to be a mapping type: `n_other_value` has no gap; the parser state
/// is unchanged by the definition, and a parser naming the constant fails to build, a named
/// `RegistrationNotApplied` gap.)
#[test]
fn another_mapping_value_is_a_named_gap() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let text = "import Lean\nstructure M where\n  toNormal : Std.HashMap Char Char := {}\n  \
                toSpecial : Std.HashMap Char Char := {}\ndef m : M := {}\n";
    let run = frontend.parse_file(text, &FileConfig::plain("M.lean"));
    let cause = run
        .commands
        .get(1)
        .and_then(|c| c.after.unknown.as_ref())
        .map(|g| g.cause.clone());
    assert!(
        matches!(&cause, Some(StateGapCause::CommandNotImplemented(n))
            if format!("{n:?}").contains("character mapping")),
        "{cause:?}"
    );
    assert!(run
        .commands
        .first()
        .is_some_and(|c| c.after.unknown.is_none()));
}

/// The two records made from source are the grammar dump's, byte for byte (as the dump writes
/// them: JSON with sorted keys).
#[test]
fn mapping_records_equal_the_dump() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let summary = superscript_plain_summary(&frontend);
    let ours: Vec<String> = summary
        .mappings
        .iter()
        .map(|m| {
            let mut v = serde_json::to_value(m).expect("a record");
            if let Some(o) = v.as_object_mut() {
                o.insert("type".to_owned(), serde_json::Value::from("mapping"));
            }
            serde_json::to_string(&v).expect("JSON")
        })
        .collect();
    let dump: Vec<String> = read(&dir().join("dump-mappings.jsonl"))
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(ours, dump);
}

/// The planted fault `NoMappingValues` (mapping definitions not evaluated): the summary has no
/// record, and the files that use a mapping differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_mapping_values_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoMappingValues);
    assert!(superscript_plain_summary(&frontend).mappings.is_empty());
    let d = differences(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::NoMappingValues));
    eprintln!("NoMappingValues: {d:#?}");
    assert!(!d.is_empty());
}

/// The regeneration: real Lean builds the module (`lean -o`, below `std::env::temp_dir()`) and
/// answers every file with the recorded output.
#[test]
fn mapping_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-script-{}", std::process::id()));
    std::fs::create_dir_all(build.join("Mathlib/Util")).expect("the build directory");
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
    let status = std::process::Command::new(&lean)
        .arg("-o")
        .arg(build.join("Mathlib/Util/Superscript.olean"))
        .arg("-i")
        .arg(build.join("Mathlib/Util/Superscript.ilean"))
        .arg("Mathlib/Util/Superscript.lean")
        .env("LEAN_PATH", &lean_path)
        .current_dir(dir().join("src"))
        .status()
        .expect("the Lean binary can be started");
    assert!(status.success(), "lean -o failed");
    run_goldparse(
        &dir().join("src"),
        "Mathlib/Util/Superscript.lean",
        &dir().join("gold-src/Mathlib/Util/Superscript.jsonl"),
        &build.join("gold/Mathlib/Util/Superscript.jsonl"),
    );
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
