//! **A macro written as Lean code outside the toolchain is user code in force** (step S4w,
//! part B, package 9, fix turn 6). `@[macro k] def f : Macro := …` and `attribute [macro k] f`
//! put a function into `macroAttribute`, and `expandMacroImpl?` (`Lean/Elab/Util.lean`, lines
//! 160-170) runs it wherever Lean meets a node of the kind: a term, a tactic, a `do` element,
//! a tactic block kept as the default of a parameter, a node another parser or a template
//! makes. What the function makes there no question of the port was asked about, so the port
//! names the gap `UserCodeInForce` at the attribute, and at the header of every importer. It
//! is decided at one point, the attribute (`attribute_entry` of `src/frontend/usercode.rs`):
//! not the body, not the kind, not the form of the attribute.
//!
//! Three tables:
//!
//! - [`ROWS`]: the inputs with an answer of real Lean. In each, code written in a macro fires
//!   where an earlier form of the port did not look, and a token `zzold` exists behind it: Lean
//!   refuses the last line. The earlier form ran the code itself and called the state known,
//!   without that error;
//! - [`FORMS`]: every form of the attribute, as text. No answer of Lean: they hold that the port
//!   names the gap at that command, not what Lean does;
//! - [`CONTROLS`]: what is followed. The template of a `macro` command (the file's and an
//!   import's), a `macro_rules` template, the toolchain's own macros (`infixl`, `… in`,
//!   `mutual`, `register_option`, a namespaced `def`): known, every error equal to Lean's.
//!
//! Mathlib's `lemma` (`Mathlib/Tactic/Lemma.lean`) is such a macro: a named gap until item
//! `s4w-macro-code` (`src/T5Lem.lean`, `use/t5_lem_use.lean`).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::summary::{ModuleSummary, UserCodeEntry};
use oxilean_syntax::frontend::Frontend;
use oxilean_syntax::name::Name;
use plain_support::gaps::{check_gap, lean_errors, parse, port_errors, sources, summaries_of, At};
use plain_support::{dir, gap_of, layered, read};

/// The words of the cause: an attribute entry of `macro`.
const MACRO_CODE: &[&str] = &["UserCodeInForce", "Attribute", "attr: `macro,"];

/// The inputs with an answer of real Lean (`lean/<input>.txt`): the modules of `src/` in the
/// order they are built, the file of `use/`, the gap.
const ROWS: &[(&[&str], &str, At)] = &[
    // The code fires in a tactic block an import keeps as the default of a parameter: on a kind
    // of the module, on the toolchain's `#synth`, in a `do` block (Lean 9:9 in each).
    (&["C5A"], "c5a_use", At::Command("@[macro zzK] def zzF")),
    (
        &["C5T"],
        "c5t_use",
        At::Command("@[macro Lean.Parser.Command.synth] def zzF"),
    ),
    (&["D6A"], "d6_use", At::Command("@[macro zzK] def zzF")),
    // The code of one import and the node another import's template makes (Lean 5:9, 12:9).
    (&["C5M1", "C5MU"], "c5mu_use", At::Header("C5M1")),
    // A quotation in a definition, kept as the default of a parameter (Lean 12:9).
    (&[], "c5_aparam2", At::Command("@[macro zzD] def zzG")),
    // Another parser that makes a node of the kind, its section closed (Lean 12:9).
    (&[], "c5_local_nested3", At::Command("@[macro zzk] def zzF")),
    // Code in the expansion of other code, below a `mutual` (Lean 18:9).
    (&[], "c5_mutual3", At::Command("@[macro zzD] def zzG")),
    // `do` lifts a `(← …)` out of a node of any kind (Lean 13:9, 11:9, 11:9, 13:9).
    (&[], "t6_do_lift", At::Command("@[macro zzK] def zzF")),
    (&[], "t6_do_data", At::Command("@[macro zzK] def zzF")),
    (&[], "t6_do_deep", At::Command("@[macro zzK] def zzF")),
    (&[], "t6_do_open", At::Command("@[macro zzK] def zzF")),
    // A rule of the file on the toolchain's `declaration` answers for the node the code makes
    // (Lean 14:9, 12:9, 12:9).
    (&[], "t6_foreign2", At::Command("@[macro zzK] def zzF")),
    (&["D6A"], "d6_foreign2", At::Command("@[macro zzK] def zzF")),
    (&["D6A"], "d6_foreign3", At::Command("@[macro zzK] def zzF")),
    // Mathlib's `lemma`: the importer of its module (Lean 11:9, the file's own token alone).
    (&["T5Lem"], "t5_lem_use", At::Header("T5Lem")),
];

/// The followed macros beside no code, with real Lean's answer.
const CONTROLS: &[(&[&str], &str)] = &[(&[], "t6b_ctl"), (&["T6BC"], "t6b_impctl")];

/// The begin of every text of [`FORMS`].
const HEAD: &str = "import Lean\nopen Lean\nsyntax (name := zzK) \"zzk\" : command\n";
/// A body an earlier form of the port ran.
const BODY: &str = "fun | `(zzk) => `(notation \"zzold\" => 0) | _ => Macro.throwUnsupported\n";
/// A definition with that body, without an attribute.
const PLAIN_DEF: &str =
    "def zzF : Macro := fun | `(zzk) => `(notation \"zzold\" => 0) | _ => Macro.throwUnsupported\n";

/// The forms of the attribute in one file: a name, what stands between [`HEAD`] and the use
/// (`BODY` and `DEF` are replaced by the constants above), the begin of the command of the gap.
const FORMS: &[(&str, &str, &str)] = &[
    ("def", "@[macro zzK] def zzF : Macro := BODY", "@[macro"),
    ("abbrev", "@[macro zzK] abbrev zzF : Macro := BODY", "@[macro"),
    ("private", "@[macro zzK] private def zzF : Macro := BODY", "@[macro"),
    ("two attributes", "@[inline, macro zzK] def zzF : Macro := BODY", "@[inline"),
    ("a namespaced name", "@[macro zzK] def ZzN.zzF : Macro := BODY", "@[macro"),
    ("local", "@[local macro zzK] def zzF : Macro := BODY", "@[local"),
    (
        "scoped",
        "namespace ZzN\n@[scoped macro zzK] def zzF : Macro := BODYend ZzN\n",
        "@[scoped",
    ),
    ("attribute", "DEFattribute [macro zzK] zzF\n", "attribute"),
    ("attribute local", "DEFattribute [local macro zzK] zzF\n", "attribute"),
    (
        "attribute scoped",
        "namespace ZzN\nDEFattribute [scoped macro zzK] zzF\nend ZzN\n",
        "attribute",
    ),
    (
        "attribute on a private constant",
        "private DEFattribute [macro zzK] zzF\n",
        "attribute",
    ),
    ("behind in", "DEFopen Nat in attribute [macro zzK] zzF\n", "open Nat in"),
    ("before in", "DEFattribute [local macro zzK] zzF in\n#print Nat\n", "attribute"),
    (
        "guard_msgs",
        "#guard_msgs in\n@[macro zzK] def zzF : Macro := BODY",
        "#guard_msgs",
    ),
    (
        "hygiene off",
        "set_option hygiene false in\n@[macro zzK] def zzF : Macro := BODY",
        "set_option",
    ),
    (
        "mutual",
        "mutual\ndef zzG : Nat := 1\n@[macro zzK] def zzF : Macro := BODYend\n",
        "mutual",
    ),
    (
        "let rec",
        "def zzG : Macro := let rec @[macro zzK] zzF : Macro := fun _ => Macro.throwUnsupported; zzF\n",
        "def zzG",
    ),
    (
        "where",
        "def zzG : Macro := zzF\nwhere @[macro zzK] zzF : Macro := BODY",
        "def zzG",
    ),
    // A function of the toolchain under a kind of the file: the entry is the file's.
    (
        "a toolchain function",
        "attribute [macro zzK] Lean.Elab.Command.expandInCmd\n",
        "attribute",
    ),
    // The entry counts from its command on, although the next command erases it (a cost).
    (
        "erased",
        "DEFattribute [macro zzK] zzF\nattribute [-macro] zzF\n",
        "attribute [macro",
    ),
    // The body is not read by the port: the attribute alone is asked.
    (
        "a body of any form",
        "@[macro zzK] def zzF : Macro := fun _ => do\n  let x ← `(notation \"zzold\" => 0)\n  return x\n",
        "@[macro",
    ),
    // A kind of another category, a kind of the toolchain.
    (
        "a term kind",
        "syntax (name := zzT) \"zzt\" : term\n@[macro zzT] def zzF : Macro := fun _ => `(1)\n",
        "@[macro",
    ),
    (
        "a toolchain kind",
        "@[macro Lean.Parser.Command.print] def zzF : Macro := fun _ => Macro.throwUnsupported\n",
        "@[macro",
    ),
];

/// Attributes that a macro writes: the gap stands at the rule that holds the attribute or makes
/// it (`tests/frontend_rule_attributes_lean.rs`); its cause is another entry of user code. The
/// words are of that cause.
const WRITTEN_BY_A_MACRO: &[(&str, &str, &str, &[&str])] = &[
    (
        "the template of a macro command",
        "macro \"zzgen\" : command => `(@[macro zzK] def zzF : Macro := fun _ => Macro.throwUnsupported)\nzzgen\n",
        "macro \"zzgen\"",
        &["UserCodeInForce", "Command.macro,", "marker attribute macro"],
    ),
    (
        "a template with an attribute command",
        "DEFmacro \"zzgen\" : command => `(attribute [macro zzK] $(mkIdent `zzF))\nzzgen\n",
        "macro \"zzgen\"",
        &["UserCodeInForce", "Command.macro,", "marker attribute macro"],
    ),
    (
        "a macro_rules template",
        "syntax \"zzgen\" : command\nmacro_rules | `(zzgen) => `(@[macro zzK] def zzF : Macro := fun _ => Macro.throwUnsupported)\nzzgen\n",
        "macro_rules",
        &["UserCodeInForce", "Command.macro_rules", "marker attribute macro"],
    ),
    (
        "an attribute given to a macro",
        "macro \"zzgen \" a:attr : command => `(@[$a:attr] def zzF : Macro := fun _ => Macro.throwUnsupported)\nzzgen macro zzK\n",
        "macro \"zzgen \"",
        &["UserCodeInForce", "Command.macro,", "marker attribute antiquot"],
    ),
    (
        "an attribute that is a macro",
        "macro \"zzattr\" : attr => `(attr| macro zzK)\n@[zzattr] def zzF : Macro := BODY",
        "macro \"zzattr\"",
        &["UserCodeInForce", "Command.macro,", "\"attribute macro on"],
    ),
];

/// The module of the forms across an import: a kind and a constant of type `Macro` that has no
/// attribute (known).
const IMPORTED: &str = "namespace ZzN\nend ZzN\nDEF";

/// The forms across an import of [`IMPORTED`], itself known: the module `ZzE` (empty: none) that
/// adds the entry, the text of the importer, the gap.
const IMPORT_FORMS: &[(&str, &str, &str, At)] = &[
    (
        "the attribute on an imported constant",
        "",
        "import ZzD\nattribute [macro zzK] zzF\nzzk\n",
        At::Command("attribute"),
    ),
    (
        "local, on an imported constant",
        "",
        "import ZzD\nattribute [local macro zzK] zzF\nzzk\n",
        At::Command("attribute"),
    ),
    (
        "an import's attribute on another import's constant",
        "import ZzD\nattribute [macro zzK] zzF\n",
        "import ZzE\nzzk\n",
        At::Header("ZzE"),
    ),
    (
        "an import's scoped attribute",
        "import ZzD\nnamespace ZzN\nattribute [scoped macro zzK] zzF\nend ZzN\n",
        "import ZzE\nopen ZzN\nzzk\n",
        At::Header("ZzE"),
    ),
    // Lean exports no local entry: a cost.
    (
        "an import's local attribute",
        "import ZzD\nattribute [local macro zzK] zzF\n",
        "import ZzE\nzzk\n",
        At::Header("ZzE"),
    ),
];

fn text_of(between: &str) -> String {
    let between = between.replace("BODY", BODY).replace("DEF", PLAIN_DEF);
    format!("{HEAD}{between}zzk\nexample (zzold : Nat) : Nat := zzold\n")
}

/// The differences of every row that names a gap, under its label.
fn gap_differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for &(modules, id, at) in ROWS {
        let frontend = frontend_of(summaries_of(frontend_of, &sources(modules)));
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let run = parse(&frontend, id, &text);
        out.push((id.to_owned(), check_gap(id, &run, &text, at, MACRO_CODE)));
    }
    let plain = frontend_of(Vec::new());
    for &(name, between, prefix) in FORMS {
        let text = text_of(between);
        let run = parse(&plain, "ZzForm", &text);
        let d = check_gap(name, &run, &text, At::Command(prefix), MACRO_CODE);
        out.push((name.to_owned(), d));
    }
    for &(name, between, prefix, words) in WRITTEN_BY_A_MACRO {
        let text = text_of(between);
        let run = parse(&plain, "ZzForm", &text);
        let d = check_gap(name, &run, &text, At::Command(prefix), words);
        out.push((name.to_owned(), d));
    }
    let imported = format!("{HEAD}{}", IMPORTED.replace("DEF", PLAIN_DEF));
    for &(name, adds, text, at) in IMPORT_FORMS {
        let mut modules = vec![("ZzD", imported.clone())];
        if !adds.is_empty() {
            modules.push(("ZzE", adds.to_owned()));
        }
        let summaries = summaries_of(frontend_of, &modules);
        let mut d = Vec::new();
        if summaries
            .first()
            .is_none_or(|s| s.user_code != Some(Vec::new()))
        {
            d.push(format!("{name}: the constant alone is user code in force"));
        }
        let run = parse(&frontend_of(summaries), "ZzForm", text);
        d.extend(check_gap(name, &run, text, at, MACRO_CODE));
        out.push((name.to_owned(), d));
    }
    out
}

#[test]
fn every_macro_attribute_is_user_code_in_force() {
    let out: Vec<String> = gap_differences(&|s| Frontend::new(layered(s)))
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// In every row with an answer of Lean the code ran: the token it adds exists behind it. In
/// the row of `lemma` the file's own last `notation` declares `zzold`: Lean's one error is that
/// one, every `lemma` command before it went through.
#[test]
fn lean_ran_the_code_of_every_row() {
    for &(_, id, _) in ROWS {
        let ran = lean_errors(id)
            .iter()
            .any(|(_, t)| t.starts_with("unexpected token 'zzold'"));
        assert!(ran, "{id}");
    }
}

/// What the port follows beside no code of a macro: known to the end, every error Lean's.
#[test]
fn the_followed_macros_stay_known() {
    for &(modules, id) in CONTROLS {
        let summaries = summaries_of(&|s| Frontend::new(layered(s)), &sources(modules));
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let run = parse(&Frontend::new(layered(summaries)), id, &text);
        assert!(gap_of(&run).is_none(), "{id}: {:?}", gap_of(&run));
        let lean = lean_errors(id);
        assert!(!lean.is_empty(), "{id}: nothing compared");
        assert_eq!(port_errors(&run), lean, "{id}");
    }
}

/// The summary of the module of `lemma` names its entry, and keeps its rule without a template.
#[test]
fn the_summary_of_lemma_names_the_entry() {
    let summaries = summaries_of(&|s| Frontend::new(layered(s)), &sources(&["T5Lem"]));
    let summary = summaries.first().expect("one summary");
    let entries = summary.user_code.clone().unwrap_or_default();
    let [one] = entries.as_slice() else {
        panic!("{entries:?}");
    };
    assert_eq!(
        one.entry,
        UserCodeEntry::Attribute {
            attr: Name::mk_simple("macro"),
            decl: Name::mk_simple("expandLemma"),
            module: Name::mk_simple("T5Lem"),
        }
    );
    let rules = summary.command_rules.clone().unwrap_or_default();
    assert!(
        matches!(rules.as_slice(), [r] if r.kind == Some(Name::mk_simple("lemma"))
            && !r.elab && r.template.is_none()),
        "{rules:?}"
    );
}

/// The planted fault `MacroAttributeNotAsked` (the question of the one point left out): every
/// row whose gap is the attribute's is red, the ones a macro writes are not (their cause is the
/// macro's own entry); and with the fault `d6_use`, `d6_foreign3` and `c5_aparam2` are KNOWN to
/// the end where Lean's token exists: the wrong known states come back.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_macro_attribute_not_asked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let faulty = |s| Frontend::new(layered(s)).with_fault(FrontendFault::MacroAttributeNotAsked);
    let red: Vec<String> = gap_differences(&faulty)
        .into_iter()
        .filter(|(_, d)| !d.is_empty())
        .map(|(label, _)| label)
        .collect();
    let expected: Vec<&str> = ROWS
        .iter()
        .map(|(_, id, _)| *id)
        .chain(FORMS.iter().map(|(name, _, _)| *name))
        // The three rules whose template writes `macro` itself; the other two forms are gaps by
        // another entry.
        .chain(
            WRITTEN_BY_A_MACRO
                .iter()
                .take(3)
                .map(|(name, _, _, _)| *name),
        )
        .chain(IMPORT_FORMS.iter().map(|(name, _, _, _)| *name))
        .collect();
    let known: Vec<&str> = ROWS
        .iter()
        .filter(|(modules, id, _)| {
            let frontend = faulty(summaries_of(&faulty, &sources(modules)));
            let text = read(&dir().join("use").join(format!("{id}.lean")));
            let run = parse(&frontend, id, &text);
            let known = gap_of(&run).is_none();
            // Known and wrong: Lean's parser refuses a token there that the port accepts.
            let ours = port_errors(&run);
            let missed = lean_errors(id)
                .into_iter()
                .any(|e| e.1.starts_with("unexpected token") && !ours.contains(&e));
            assert!(
                !known || missed,
                "{id}: known without the question, and right"
            );
            known
        })
        .map(|(_, id, _)| *id)
        .collect();
    assert_eq!(
        (red, known),
        (
            expected.iter().map(|s| (*s).to_owned()).collect(),
            WRONG_WITHOUT_THE_QUESTION.to_vec()
        )
    );
}

/// The rows of [`ROWS`] that are known to the end without the question, each with a parser
/// error of real Lean the port then does not have (from a run of the test above).
#[cfg(feature = "instrument-faults")]
const WRONG_WITHOUT_THE_QUESTION: &[&str] = &[
    "c5a_use",
    "c5t_use",
    "d6_use",
    "c5mu_use",
    "c5_local_nested3",
    "t6_do_lift",
    "t6_do_data",
    "t6_do_deep",
    "t6_do_open",
    "d6_foreign3",
];

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn macro_code_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let mut modules: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    let rows = ROWS.iter().map(|&(m, id, _)| (m, id));
    for (of, id) in rows.chain(CONTROLS.iter().copied()) {
        ids.push(id);
        for &m in of {
            if !modules.contains(&(m, m)) {
                modules.push((m, m));
            }
        }
    }
    plain_support::regenerate(&lean, "w11-s4w-macro-code", &modules, &ids);
}
