//! **What the port computes from text against what Lean runs compiled** (wave W11, step S4h,
//! S-U0 of the user-code decision, finding A11), checked against real Lean.
//!
//! Lean evaluates the compiled constant a `syntax` rule names (`mkParserOfConstantUnsafe`,
//! `Lean/Parser/Extension.lean`, lines 268-290) where the port evaluates its text; the two
//! differ under `@[implemented_by]`, `@[extern]` and a `@[csimp]` lemma
//! (`frontend::text_eval`). The fixtures (`tests/fixtures/frontend/text_eval/`):
//! `use/t_implby_safe.lean` (`@[implemented_by]` on a literal `ParserDescr`: the `syntax` naming
//! the constant is the gap `TextEvaluationDiffers`), `use/t_implby_unsafe.lean` (an `unsafe`
//! implementation on a `Parser`, for which Lean makes no code: it refuses the `syntax`; the same
//! gap), `use/t_implby_unsafe_string.lean` (an `unsafe` implementation of a `String` a description
//! reads: Lean's token is the implementation's; the same gap), `use/s3_implby.lean` (the decision's
//! fixture, with an `unsafe` `ParserDescr` as the implementation) and `use/t_implby_after.lean`
//! (`attribute [implemented_by]` after such a definition): since step S4w, part B, an `unsafe`
//! `ParserDescr` is a gap at its own definition, before the hatch (Lean takes the definition;
//! the cost is entry S4w-107), `use/t_extern.lean` (`@[extern]`: Lean's `syntax`
//! fails, the port's is the gap), `use/t_csimp.lean` (a `csimp` lemma on a `ParserDescr`
//! constant, then a definition naming it: the port does not evaluate a description that names
//! another, its answer today), `use/t_csimp_scalar.lean` (a `csimp` lemma on a `String` constant
//! a description reads: the gap), `use/t_csimp_other.lean` (a `csimp` lemma on a
//! constant no description reads: known, Lean's trees), `use/parserref3.lean` (the probe of the
//! doors work: a `Parser` whose body calls an `implemented_by` function in an `if`; the port's
//! answer today is the `if` it does not evaluate), and the importers `use/t_import.lean`,
//! `use/t_import_attr.lean` (of `src/H/Impl.lean`, with an `unsafe` `ParserDescr` as the
//! implementation), `use/t_import_safe.lean` (of `src/H/Safe.lean`) and `use/t_import_unsafe.lean`
//! (of `src/H/Unsafe.lean`, an `unsafe` `Parser`): the module's constant is under the hatch at
//! its end, so every importer is the header gap `TextEvaluationDiffers`. Real Lean
//! built the modules with `lean -o` and answered every file with `goldparse` of
//! `gold-tools-v2` and with `lean` (`lean/<id>.txt`); the generator is
//! `handover/w11-s4h-work/te/gen-te.sh` of the corpus directory, and
//! [`text_eval_fixtures_regenerate`] runs the same commands when `OXILEAN_LEAN_BIN` is set (and
//! `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the toolchain's `lib/lean` in the
//! caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryTextHatch, TextEvalHatch};
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/text_eval")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules (path below `src/` without `.lean`, module name).
const MODULES: &[(&str, &str)] = &[
    ("H/Impl", "H.Impl"),
    ("H/Safe", "H.Safe"),
    ("H/Unsafe", "H.Unsafe"),
];

/// The gap at the definition of an `unsafe` description (step S4w, part B, entry S4w-107).
const UNSAFE_DESCR: &str = "an `unsafe` `ParserDescr` definition";

const IMPORTERS: &[&str] = &[
    "s3_implby",
    "t_implby_safe",
    "t_implby_unsafe",
    "t_implby_unsafe_string",
    "t_implby_after",
    "t_extern",
    "t_csimp",
    "t_csimp_scalar",
    "t_csimp_other",
    "parserref3",
    "t_import",
    "t_import_attr",
    "t_import_safe",
    "t_import_unsafe",
];

/// What the port must answer for a file.
#[derive(Debug)]
enum Expected {
    /// Every command known with Lean's trees (the port does not predict the errors of term
    /// elaboration inside `#check`).
    Known,
    /// The command at the index is "not implemented" (`CommandNotImplemented`) with the text.
    NotImplemented(usize, &'static str),
    /// The command at the index (`usize::MAX`: the header) is `TextEvaluationDiffers` through
    /// the constant (its last component) under the hatch.
    Differs(usize, &'static str, TextEvalHatch),
}

fn expected(id: &str) -> Expected {
    use Expected::*;
    use TextEvalHatch::*;
    match id {
        "H.Safe" | "H.Unsafe" | "t_csimp_other" => Known,
        "H.Impl" | "s3_implby" | "t_implby_after" => NotImplemented(2, UNSAFE_DESCR),
        "t_implby_unsafe" => Differs(4, "pxText", ImplementedBy),
        "t_implby_unsafe_string" => Differs(4, "strText", ImplementedBy),
        "t_implby_safe" => Differs(4, "pdSafe", ImplementedBy),
        "t_extern" => Differs(3, "pdE", Extern),
        // `def pdUse : ParserDescr := pdC`: a description naming another is not evaluated.
        "t_csimp" => NotImplemented(5, "a reference to the constant 'pdC'"),
        "t_csimp_scalar" => Differs(5, "symA", Csimp),
        // `def myP : Parser := if hij `num 1 then ident else strLit`: the `if` is not
        // evaluated.
        "parserref3" => NotImplemented(4, "parser term of kind termIfThenElse"),
        "t_import" | "t_import_attr" => Differs(usize::MAX, "hPd", ImplementedBy),
        "t_import_safe" => Differs(usize::MAX, "hsPd", ImplementedBy),
        "t_import_unsafe" => Differs(usize::MAX, "huP", ImplementedBy),
        _ => Known,
    }
}

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// Compares one run with its gold file; returns the differences.
fn compare(id: &str, run: &FileOutput, gold: &Path, out: &mut Vec<String>) {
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
        out.push(format!(
            "{id}: commands: lean {}, ours {}",
            commands.len(),
            ran.len()
        ));
    }
    let exp = expected(id);
    let last_known = match exp {
        Expected::Known => usize::MAX,
        Expected::NotImplemented(i, _) | Expected::Differs(i, _, _) => i,
    };
    let header_gap = last_known == usize::MAX && !matches!(exp, Expected::Known);
    if run.header.after.unknown.is_some() != header_gap {
        out.push(format!("{id}: header: {:?}", run.header.after.unknown));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        if i > last_known || header_gap {
            break;
        }
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push(format!("{id}: c{i}: tree\nours {printed}\nlean {tree}"));
        }
    }
    let gap = run
        .commands
        .last()
        .and_then(|c| c.after.unknown.as_ref())
        .map(|g| (g.command_index.unwrap_or(usize::MAX), g.cause.clone()));
    let ok = match (&exp, &gap) {
        (Expected::Known, None) => true,
        (
            Expected::NotImplemented(i, text),
            Some((j, cause @ StateGapCause::CommandNotImplemented(_))),
        ) => i == j && format!("{cause:?}").contains(text),
        (
            Expected::Differs(i, through, hatch),
            Some((j, StateGapCause::TextEvaluationDiffers { diff })),
        ) => {
            i == j
                && diff.hatch.hatch == *hatch
                && diff
                    .through
                    .erase_macro_scopes()
                    .to_string()
                    .rsplit('.')
                    .next()
                    == Some(*through)
        }
        _ => false,
    };
    if !ok {
        out.push(format!("{id}: gap: ours {gap:?}, expected {exp:?}"));
    }
}

/// The runs of the modules (each over the summaries of the ones before it) and the importers.
fn runs(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> (Vec<ModuleSummary>, Vec<String>) {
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
    }
    (summaries, out)
}

/// **The gate**: every file gives real Lean's trees up to the command whose value the port
/// cannot take from text, that command carries the named cause, and a file whose hatches touch
/// no evaluated value stays known.
#[test]
fn text_evaluation_follows_lean() {
    let (summaries, d) = runs(&|s| Frontend::new(layered(s)));
    assert!(
        d.is_empty(),
        "differences from real Lean:\n{}",
        d.join("\n")
    );
    // `H.Safe` records its hatch, what its description read, and the difference at its end.
    let safe = summaries
        .iter()
        .find(|s| s.module == Name::dotted("H.Safe"))
        .expect("the summary of H.Safe");
    assert_eq!(
        safe.text_eval_hatches.as_deref(),
        Some(
            &[SummaryTextHatch {
                target: Some(Name::mk_simple("hsPd")),
                hatch: TextEvalHatch::ImplementedBy,
            }][..]
        )
    );
    let differs = safe.text_eval_differs.as_ref().expect("a difference");
    assert_eq!(differs.constant, Name::mk_simple("hsPd"));
    // The summary reads back.
    let text = safe.to_json().expect("serializes");
    assert_eq!(ModuleSummary::from_json(&text).as_ref(), Ok(safe));
}

/// The planted fault `TextHatchIgnored` (the check before step S4h): values computed from text
/// are taken for Lean's under every hatch; the files whose `syntax` names a constant under one
/// then differ from real Lean in a state counted as KNOWN. The importers of `H.Impl` differ too,
/// and are no known states: the summary of that module stops at its `unsafe` description.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_text_hatch_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) = runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::TextHatchIgnored));
    let files: std::collections::BTreeSet<&str> = d
        .iter()
        .filter_map(|l| l.split_once(':').map(|(f, _)| f))
        .collect();
    let expected: std::collections::BTreeSet<&str> = [
        "t_implby_safe",
        "t_implby_unsafe",
        "t_implby_unsafe_string",
        "t_extern",
        "t_csimp_scalar",
        "t_import",
        "t_import_attr",
        "t_import_safe",
        "t_import_unsafe",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected, "{}", d.join("\n"));
    let partial: std::collections::BTreeSet<&str> = d
        .iter()
        .filter(|l| l.contains("gap: ours Some("))
        .filter_map(|l| l.split_once(':').map(|(f, _)| f))
        .collect();
    let importers: std::collections::BTreeSet<&str> =
        ["t_import", "t_import_attr"].into_iter().collect();
    assert_eq!(partial, importers, "{}", d.join("\n"));
}

/// The regeneration: real Lean builds the modules (`lean -o`, below `std::env::temp_dir()`) and
/// answers every file with the recorded output.
#[test]
fn text_eval_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-texteval-{}", std::process::id()));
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
