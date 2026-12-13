//! **The macro scope numbers of command expansions** (wave W11, step S4d, entry 1; finding A-F3
//! of the S4b review), checked against real Lean.
//!
//! `withInitQuotContext` starts every top-level command with `nextMacroScope := 2`
//! (`Lean/Elab/Command.lean`, lines 894-912); `elabCommand` takes one scope for every command it
//! is called on, null nodes included (line 780), and `expandMacroImpl?` one for every macro
//! entry it tries, newest first, the one that expands included (`Lean/Elab/Util.lean`, lines
//! 160-170). A quotation of an expansion uses the scope of the entry that ran, so the kind of a
//! `syntax (name := k) …` a template declares is `k._@.<module>.<ctx>._hygCtx._hyg.<n>` with `n`
//! depending on every step before it in the command. The driver counts the steps the tracker
//! follows (module `frontend::hygiene`); after an elaborator whose scopes it does not count, a
//! hygienic registration is the named gap `MacroScopeUnknown`.
//!
//! The fixtures (`tests/fixtures/frontend/macro_scopes/`, toolchain imports only): nested
//! templates two and three levels deep inside `namespace` and `section` (`s_nested`: Lean's
//! `_hyg.5`, `_hyg.7`, and `_hyg.3` for a direct use after an unrelated command), `… in`
//! (`s_in`: `open X in`, `set_option … in`, two `in` levels inside a namespace and a section:
//! `_hyg.11`, `_hyg.9`, `_hyg.15`, `_hyg.17`), an expansion of several commands (`s_multi`: a null
//! node with `open`, with `section`/`end` and a `namespace` of a hygienic name that Lean refuses
//! as an invalid scope, with two `syntax` commands of one expansion: `_hyg.7`, `_hyg.10`,
//! `_hyg.3`), a declaration before the nested template (`s_leaf`: Lean's `_hyg.9`; the port does
//! not count what an elaborator takes, the named gap), and two macro entries of one kind whose
//! newer one throws `unsupportedSyntax` (`s_rules`: Lean's `_hyg.4`), a nested template with a
//! `local notation`, a `local syntax` and a `syntax (name := k)` (`s_local`: the local kinds are
//! private names without a scope, `addMacroScopeIfLocal` being unused in Lean 4.37; `k` gets
//! `_hyg.5`). `s_names` lists the
//! hygienic constants real Lean declared for these shapes (an `#eval`). Real Lean answered every
//! file with `goldparse` of `gold-tools-v2` (`gold/<id>.jsonl`) and with `lean`
//! (`lean/<id>.txt`); the generator is `handover/w11-s4d-work/scope/gen-scope.sh` of the corpus
//! directory, and [`macro_scope_fixtures_regenerate`] runs `lean` again when `OXILEAN_LEAN_BIN`
//! is set, and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set (with the toolchain's `lib/lean`
//! in the caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/macro_scopes")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every fixture compared tree by tree, with the command whose own gap is expected and its
/// cause.
const FILES: &[(&str, Option<(usize, &str)>)] = &[
    ("s_nested", None),
    ("s_in", None),
    ("s_multi", None),
    ("s_local", None),
    ("s_leaf", Some((3, "MacroScopeUnknown"))),
    // The newer `macro_rules` (c2) is Lean code (`Macro.throwUnsupported`): since step S4i
    // (rule E) the rule itself is the registration, `UserCodeInForce` with the entry `Rule`
    // "code on the right side", from c2 on (until S4i: an own rule the port does not run,
    // `ElabCommandEffectUnknown` at its use, c3).
    ("s_rules", Some((2, "UserCodeInForce"))),
];

/// One difference between the driver and real Lean.
type Difference = (String, String);

fn run(frontend: &Frontend, id: &str) -> FileOutput {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

fn cause_name(cause: &StateGapCause) -> &'static str {
    match cause {
        StateGapCause::MacroScopeUnknown(_) => "MacroScopeUnknown",
        StateGapCause::MacroNotExpanded(_) => "MacroNotExpanded",
        StateGapCause::ElabCommandEffectUnknown(_) => "ElabCommandEffectUnknown",
        StateGapCause::UserCodeInForce { .. } => "UserCodeInForce",
        StateGapCause::UserCodeRunAt { .. } => "UserCodeRunAt",
        _ => "other",
    }
}

/// Compares one run with its gold file: the trees up to the expected gap and the gaps.
fn compare(id: &str, run: &FileOutput, expected: Option<(usize, &str)>, out: &mut Vec<Difference>) {
    let records: Vec<serde_json::Value> = read(&dir().join("gold").join(format!("{id}.jsonl")))
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    let gap = expected.map(|(g, _)| g);
    if commands.len() != ran.len() && gap.is_none() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        let gap_expected = gap.is_some_and(|g| i >= g);
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree && gap.is_none_or(|g| i <= g) {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        if step.after.unknown.is_some() != gap_expected {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
    if let Some((g, name)) = expected {
        let cause = ran
            .get(g)
            .and_then(|c| c.after.unknown.as_ref())
            .map(|g| g.cause.clone());
        if cause.as_ref().map(cause_name) != Some(name) {
            out.push((
                id.to_owned(),
                format!("the gap: {cause:?}, expected {name}"),
            ));
        }
    }
}

fn differences(frontend: &Frontend) -> Vec<Difference> {
    let mut out = Vec::new();
    for (id, expected) in FILES {
        compare(id, &run(frontend, id), *expected, &mut out);
    }
    out
}

/// **The gate**: every fixture read from text gives real Lean's trees (the hygienic kinds with
/// Lean's scope numbers); what the port cannot count is a named gap.
#[test]
fn macro_scopes_equal_real_lean() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let d = differences(&frontend);
    assert!(d.is_empty(), "{d:#?}");
}

/// The planted fault `MacroScopeNestedOffByOne` (every expansion after the first of a command
/// one scope off): the nested and `… in` fixtures differ, the direct uses do not.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_macro_scope_off_by_one_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::MacroScopeNestedOffByOne);
    let d = differences(&frontend);
    eprintln!("MacroScopeNestedOffByOne: {d:#?}");
    let rows: std::collections::BTreeSet<String> = d
        .iter()
        .map(|(f, text)| format!("{f} {}", text.split(':').next().unwrap_or_default()))
        .collect();
    // The `#check` of every kind a nested or `… in` expansion declared, and nothing else.
    assert_eq!(
        rows.into_iter().collect::<Vec<_>>(),
        vec![
            "s_in c14",
            "s_in c17",
            "s_local c6",
            "s_multi c8",
            "s_multi c9",
            "s_nested c14",
            "s_nested c15",
        ]
    );
}

/// The regeneration: real Lean answers every file with the recorded output.
#[test]
fn macro_scope_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let out = std::env::temp_dir().join(format!("oxilean-w11-mscopes-{}", std::process::id()));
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
    for id in FILES.iter().map(|(id, _)| *id).chain(["s_names"]) {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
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
        let Some(goldparse) = &goldparse else {
            continue;
        };
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(&out)
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(format!("{id}.lean"))
            .current_dir(dir().join("use"))
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{id}: goldparse failed");
        let fresh = read(&out.join(format!("{id}.jsonl")));
        let recorded = read(&dir().join("gold").join(format!("{id}.jsonl")));
        assert!(
            strip(&fresh) == strip(&recorded),
            "{id}: goldparse's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}
