//! **Command macros whose antiquotations are Lean terms** (wave W11, step S4b, entry 4),
//! checked against real Lean.
//!
//! `macro "…" x:ident : command => `(… $(mkIdent (`P ++ x.getId)) …)`: the antiquotation term is
//! evaluated when the macro runs (`expandMacroImpl?`, `Lean/Elab/Util.lean`, lines 160-170), and
//! its identifiers are resolved when the `macro` command elaborates the `macro_rules` it produces,
//! in that command's scope. The port evaluates terms of a closed set (the module documentation of
//! `oxilean_syntax::command::cmd_macro`): pattern variables, `x.getId`, literals, `++`,
//! `mkIdent`, `quote`, application, `$`, `<|`, parentheses.
//!
//! The fixtures (`tests/fixtures/frontend/macro_terms/`, toolchain imports only): each function
//! of the set (`e_mkident_paren`, `e_quote_name`, `e_quote_str`, `e_full_names`), Aesop's
//! `register_aesop_check_option` shape (`e_aesop`), a generated definition an importer's name
//! choice sees (`e_decl_visible`: the later `syntax` gets `termW11d_1`), resolution through the
//! current namespace (`e_ns_lean`), an unknown identifier (`e_mkident` without `open Lean`,
//! `e_unknown_quote`: Lean adds no rule, the use fails with "elaboration function … has not been
//! implemented", the state stays known), a file's own `mkIdent` shadowing Lean's (`e_shadow`) and
//! a function outside the set (`e_outside`, `Name.appendAfter`): both named gaps
//! (`MacroNotExpanded`). Two fixtures of entry 5: an elaborator attribute inside a quotation of a
//! macro's body is data and declares no rule (`e_quoted_attr`: the later `#check Nat` keeps the
//! state known), and a command the file defines with `elab` (`e_own_elab`: a named gap
//! `ElabCommandEffectUnknown`, known with a measured list that names its kind,
//! `Frontend::with_measured_no_effect`). Real Lean answered every file with `goldparse` of `gold-tools-v2`
//! (`gold/<id>.jsonl`) and with `lean` (`lean/<id>.txt`); the generator is
//! `handover/w11-s4b-work/macro/gen-macro.sh` of the corpus directory (`e_aesop_names`, the
//! list of the constants real Lean declared for the Aesop shape: step S4c,
//! `handover/w11-s4c-work/macro/gen-aesop-names.sh`), and [`macro_term_fixtures_regenerate`]
//! runs `lean` again when `OXILEAN_LEAN_BIN` is set, and `goldparse` when
//! `OXILEAN_GOLDPARSE_BIN` is set (with the toolchain's `lib/lean` in the caller's
//! `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/macro_terms")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every fixture with the index of the command whose own gap is expected (the use of a macro
/// outside the closed set) and the message the macro command is expected to log.
const FILES: &[(&str, Option<usize>, Option<&str>)] = &[
    ("e_aesop", None, None),
    // The `#eval` over the environment (c8) is a code runner (step S4f): the named gap.
    ("e_aesop_names", Some(8), None),
    ("e_decl_visible", None, None),
    ("e_full_names", None, None),
    ("e_mkident", None, Some("Unknown identifier `mkIdent`")),
    ("e_mkident_paren", None, None),
    ("e_ns_lean", None, None),
    // Step S4i (rule E): a `macro` whose right side the port's template check refuses is Lean
    // code, the registration `UserCodeInForce` (entry `Rule`, "code on the right side") at the
    // `macro` command itself: `appendAfter` outside the closed set (c0, was its use c1), a `do`
    // block (`e_quoted_attr` c0, until S4i known: the macro is never used), the file's own
    // `mkIdent` (`e_shadow` c2, was its use c4).
    ("e_outside", Some(0), None),
    ("e_quoted_attr", Some(0), None),
    ("e_quote_name", None, None),
    ("e_quote_str", None, None),
    ("e_shadow", Some(2), None),
    ("e_unknown_quote", None, Some("Unknown identifier `quote`")),
];

/// One difference between the driver and real Lean.
type Difference = (String, String);

fn run(frontend: &Frontend, id: &str) -> FileOutput {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

/// Compares one run with its gold file: the trees (up to the expected gap), the gaps, and the
/// message of the macro command.
fn compare(
    id: &str,
    run: &FileOutput,
    expected_gap: Option<usize>,
    message: Option<&str>,
    out: &mut Vec<Difference>,
) {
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
    // After an expected gap the commands are parsed in a state that is not known, and their
    // number may differ.
    if commands.len() != ran.len() && expected_gap.is_none() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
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
        if real_gap(&step.after).is_some() != gap_expected {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
    if let Some(g) = expected_gap {
        let cause = ran
            .get(g)
            .and_then(|c| real_gap(&c.after))
            .map(|g| g.cause.clone());
        // `MacroNotExpanded` for a macro term outside the closed set; since step S4f also
        // `ElabCommandEffectUnknown` for a code runner (`#eval`).
        // Since step S4i also rule E's `UserCodeInForce` (a macro with code) and `UserCodeRunAt`
        // (`#eval`, a `kind … C` row of the door table).
        if !matches!(
            cause,
            Some(
                StateGapCause::MacroNotExpanded(_)
                    | StateGapCause::ElabCommandEffectUnknown(_)
                    | StateGapCause::UserCodeInForce { .. }
                    | StateGapCause::UserCodeRunAt { .. }
            )
        ) {
            out.push((id.to_owned(), format!("the gap is not named: {cause:?}")));
        }
    }
    let logged: Vec<&str> = ran
        .first()
        .map(|c| c.effect_messages.iter().map(|m| m.data.as_str()).collect())
        .unwrap_or_default();
    let has_unknown = logged.iter().any(|m| m.starts_with("Unknown identifier"));
    match message {
        Some(m) if !logged.contains(&m) => {
            out.push((id.to_owned(), format!("message: {logged:?}, lean {m}")));
        }
        None if has_unknown => out.push((id.to_owned(), format!("message: {logged:?}"))),
        _ => {}
    }
}

/// The state's gap when it is a real one (`CommandStatus::Gap`): an Assumed state (step S4j,
/// `Frontend::assume_user_code`) passed over user code only.
fn real_gap(
    state: &oxilean_syntax::frontend::FrontendState,
) -> Option<&oxilean_syntax::frontend::StateGap> {
    match state.status() {
        oxilean_syntax::frontend::CommandStatus::Gap(g) => Some(g),
        _ => None,
    }
}

fn differences(frontend: &Frontend) -> Vec<Difference> {
    differences_in(frontend, FILES)
}

fn differences_in(
    frontend: &Frontend,
    files: &[(&str, Option<usize>, Option<&str>)],
) -> Vec<Difference> {
    let mut out = Vec::new();
    for (id, gap, message) in files {
        compare(id, &run(frontend, id), *gap, *message, &mut out);
    }
    out
}

/// [`FILES`] under the opt-in Assumed (`Frontend::assume_user_code(true)`, step S4j): rule E's
/// causes are passed over, so the first real gaps are those the fixtures were written for
/// before step S4i: the macros with code are the gaps at their uses (`e_outside` c1, `e_shadow`
/// c4), `e_quoted_attr`'s macro, never used, leaves no real gap, nor does `e_aesop_names`'s
/// `#eval` (a door, c8).
fn files_assumed() -> Vec<(&'static str, Option<usize>, Option<&'static str>)> {
    FILES
        .iter()
        .map(|&(id, gap, message)| match id {
            "e_outside" => (id, Some(1), message),
            "e_quoted_attr" => (id, None, message),
            "e_shadow" => (id, Some(4), message),
            // `#eval` (c8) is a door; passed over, no real gap follows.
            "e_aesop_names" => (id, None, message),
            _ => (id, gap, message),
        })
        .collect()
}

/// The base of the fault run under the opt-in Assumed: without a fault, every fixture is real
/// Lean's with the expectations of [`files_assumed`] (the user code of these fixtures leaves
/// the parser state alone).
#[test]
fn assumed_macro_terms_equal_real_lean() {
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .assume_user_code(true);
    let d = differences_in(&frontend, &files_assumed());
    assert!(d.is_empty(), "{d:#?}");
}

/// **The gate**: every fixture read from text gives real Lean's trees; the macros outside the
/// closed set are named gaps; an unknown identifier leaves the macro without its rule, as in
/// Lean.
#[test]
fn macro_terms_equal_real_lean() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let d = differences(&frontend);
    assert!(d.is_empty(), "{d:#?}");
}

/// The planted fault `MacroTermsUnscoped` (the identifiers resolved as if `Lean` were open):
/// `e_mkident` and `e_unknown_quote` get a rule Lean does not add, and their later commands
/// differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_macro_terms_unscoped_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::MacroTermsUnscoped);
    let d = differences(&frontend);
    eprintln!("MacroTermsUnscoped: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(
        files.into_iter().collect::<Vec<_>>(),
        vec!["e_mkident", "e_unknown_quote"]
    );
}

/// A command the file elaborates with its own `elab` (`e_own_elab`). Since step S4i (rule E)
/// the `elab` command itself is a registration of user code (case 3 of D3.2): the gap
/// `UserCodeInForce` (entry `Rule`, "elaborator") from that command on, and a measured answer
/// for the elaborated kind (`«command#w11e»`, gold's record) does not discharge it
/// ([`Frontend::with_measured_no_effect`] speaks for the parser-state effect of one command, not
/// for the code in force). Until S4i: `ElabCommandEffectUnknown` at the use, and no gap with the
/// measured list. The trees up to the gap are real Lean's either way.
#[test]
fn own_elab_command_with_a_measured_list() {
    let is_rule_e = |run: &FileOutput| {
        let cause = run
            .commands
            .last()
            .and_then(|c| c.after.unknown.as_ref())
            .map(|g| g.cause.clone());
        matches!(
            &cause,
            Some(StateGapCause::UserCodeInForce { entry })
                if format!("{entry:?}").contains("elaborator")
        )
    };
    let plain = Frontend::toolchain().expect("the shipped toolchain builds");
    let run_plain = run(&plain, "e_own_elab");
    assert!(
        is_rule_e(&run_plain),
        "{:?}",
        run_plain.commands.last().map(|c| &c.after.unknown)
    );
    let kinds: std::collections::HashSet<Name> =
        [Name::from_display("«command#w11e»").expect("a name")]
            .into_iter()
            .collect();
    let measured = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_measured_no_effect(std::sync::Arc::new(kinds));
    let run_measured = run(&measured, "e_own_elab");
    assert!(
        is_rule_e(&run_measured),
        "the measured answer does not discharge rule E"
    );
    let gap = run_measured
        .commands
        .last()
        .and_then(|c| c.after.unknown.as_ref())
        .and_then(|g| g.command_index);
    let mut out = Vec::new();
    compare("e_own_elab", &run_measured, gap, None, &mut out);
    assert!(out.is_empty(), "{out:#?}");
}

/// The regeneration: real Lean answers every file with the recorded output.
#[test]
fn macro_term_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    // With `OXILEAN_GOLDPARSE_BIN` (and the toolchain's `lib/lean` in `LEAN_PATH`) the trees are
    // asked again too (`stats.seconds` removed), as the other fixture tests of step S4b do.
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let out = std::env::temp_dir().join(format!("oxilean-w11-mterms-{}", std::process::id()));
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
    for id in FILES.iter().map(|(id, _, _)| *id).chain(["e_own_elab"]) {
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

/// The constants the Aesop-shaped macro declares, in the summary of the file: the public
/// `Check.<option>` names of `mkIdent`, and the hygienic `option` of the template with the
/// macro scope context and number real Lean gave them (`withInitQuotContext`: the hash of the
/// command's text; scope 3 for a top-level use). Real Lean lists the constants it declared for
/// the same commands in `use/e_aesop_names.lean` (an `#eval` over the environment; answer
/// `lean/e_aesop_names.txt`, asked again by [`macro_term_fixtures_regenerate`]): the port's
/// summary of that file has exactly the `W11A.option` names Lean lists, and the `Check.<option>`
/// constants of the macro among Lean's.
#[test]
fn aesop_shape_declares_lean_names() {
    use oxilean_syntax::frontend::summary::ModuleSummary;
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let summary = ModuleSummary::of_run(&run(&frontend, "e_aesop_names"));
    let ours: std::collections::BTreeSet<String> = summary
        .decls
        .iter()
        .map(|d| d.name.to_string())
        .filter(|n| n.starts_with("W11A."))
        .collect();
    let lean: std::collections::BTreeSet<String> =
        read(&dir().join("lean").join("e_aesop_names.txt"))
            .lines()
            .filter(|l| l.starts_with("W11A."))
            .map(str::to_owned)
            .collect();
    let options = |set: &std::collections::BTreeSet<String>| -> Vec<String> {
        set.iter()
            .filter(|n| n.starts_with("W11A.option."))
            .cloned()
            .collect()
    };
    assert_eq!(options(&ours), options(&lean));
    assert_eq!(options(&lean).len(), 2);
    for expected in [
        "W11A.Check.all",
        "W11A.Check.proofReconstruction",
        "W11A.Check.script.steps",
    ] {
        assert!(lean.contains(expected), "{expected}: not in Lean's answer");
        assert!(ours.contains(expected), "{expected}: {ours:?}");
    }
    // The same commands in `e_aesop` (another module name, the same command texts): the same
    // context hashes.
    let summary = ModuleSummary::of_run(&run(&frontend, "e_aesop"));
    for expected in [
        "W11A.option._@.e_aesop.1139735675._hygCtx._hyg.3",
        "W11A.option._@.e_aesop.448242467._hygCtx._hyg.3",
    ] {
        assert!(
            summary.decls.iter().any(|d| d.name.to_string() == expected),
            "{expected}"
        );
    }
}

/// The planted fault `AttributesInQuotations` (the attributes inside a macro body's quotation
/// read as rules of the macro command): `e_quoted_attr` gets a gap real Lean has no cause for.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_attributes_in_quotations_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    // Rule E (step S4i) makes `e_quoted_attr`'s `macro … => do …` a registration at its own
    // command, which would hide the fault: the run passes over user code (the opt-in Assumed,
    // step S4j).
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .assume_user_code(true)
        .with_fault(FrontendFault::AttributesInQuotations);
    let d = differences_in(&frontend, &files_assumed());
    eprintln!("AttributesInQuotations: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(files.into_iter().collect::<Vec<_>>(), vec!["e_quoted_attr"]);
}
