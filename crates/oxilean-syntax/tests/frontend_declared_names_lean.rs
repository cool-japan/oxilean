//! **What Lean makes of a name a command writes** (step S4w, part B),
//! checked against real Lean's answers (4.37.0-rc1, one process per file). In each of these the
//! port called a state known that Lean contradicts:
//!
//! - S4w-73, a KIND: a `macro` writes its rule as `macro_rules (kind := k)` with the full kind
//!   `k`, which Lean resolves in the current namespace once more; a kind counts there whether
//!   its parser is active or not (`ParserAttribute.add` enters it globally);
//! - S4w-74, a SCOPE: the parser of `scoped syntax (name := X.c)` in `N` is scoped in `N.X`;
//! - S4w-66, a NAMESPACE a template hands to a second macro is the one of the first quotation;
//! - S4w-67, a FIELD of a structure in a template loses the macro scopes;
//! - S4w-72, a declared name below `_root_` with macro scopes, or with `_root_` twice, is
//!   refused.
//!
//! [`KNOWN`]: files known to the end, with exactly Lean's parse errors; the last commands are
//! `example (tok : Nat) : Nat := ..`, a parse error where the token `tok` exists. [`GAPS`]: the
//! port names a gap where it does not follow Lean. [`ASSUMED`]: user code, compared under the
//! opt-in (S4w-61, the name of an attribute in a template). More rows of S4w-73 and S4w-74, and
//! the entries S4w-75 to S4w-79, are in `tests/frontend_template_names_lean.rs`.
//!
//! The files are in `tests/fixtures/frontend/plain/{use,src,lean}`;
//! `declared_name_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without
//! it).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileOutput, Frontend};
use plain_support::gaps::{check_gap, lean_errors, parse, port_errors, sources, summaries_of, At};
use plain_support::{dir, gap_of, layered, read};

/// One file that stays known: its modules of `src/`, its name in `use/`, and where Lean's
/// parse errors are (line and column).
type Known = (
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
);

/// Known to the end, with Lean's parse errors.
const KNOWN: &[Known] = &[
    // S4w-74: `syntax`, `macro`, `notation`, `infixl` and `@[scoped ..] def` with a dotted name in
    // a namespace; outside one (a dotted name opens it, an atomic one and `_root_` do not, and the
    // rule of a notation has none); a syntax of an import.
    (
        &[],
        "p11_scope_forms",
        &[
            "17:9", "18:9", "22:9", "23:9", "24:9", "25:9", "26:9", "33:9",
        ],
    ),
    (&[], "p11_scope_root", &["13:9", "18:9", "19:9", "21:9"]),
    (&["K5M"], "p11_scope_import", &["6:9", "6:13"]),
    // S4w-73: another kind beside it, and the global rule of a scoped macro. Then `N.N.X.c` is a
    // kind, of the same file, of a `local syntax`, of an import whose namespace nobody opened, of a
    // node inside a parser of an import: Lean refuses the rule, and the port with the same words.
    (&[], "p11_kind_ctl", &["7:9", "15:9"]),
    (&[], "p11_kind_inner", &[]),
    (&[], "p11_kind_inner_local", &[]),
    (&["K6M"], "p11_kind_import", &[]),
    (&["P11Kinds"], "p11_kind_closed", &[]),
    (&["P11Kinds"], "p11_kind_nested", &[]),
    // S4w-66: the name is written at the use.
    (&[], "c10_preres_open_plain", &["8:9"]),
    // S4w-72: `def`; `syntax`, `def`, `notation`; `declare_syntax_cat` and a syntax abbreviation;
    // two blocks of `mutual`.
    (&[], "c2_root_scoped2", &[]),
    (&[], "p11_root_forms", &[]),
    (&[], "p11_root_more", &["7:9", "14:9"]),
    (&[], "p11_root_mutual", &["7:9", "16:9"]),
];

/// One input that is a gap: its modules of `src/`, the file of `use/`, the gap, the words.
type Row = (
    &'static [&'static str],
    &'static str,
    At,
    &'static [&'static str],
);

/// The gaps, each at the command whose effect the port does not follow.
const GAPS: &[Row] = &[
    // S4w-73. `(kind := A.c)` names the kind of the import: the rule is one of `zzs2`.
    (
        &["P11Kinds"],
        "p11_kind_closed_rule",
        At::Command("zzs2"),
        &["ElabCommandEffectUnknown(`N.A.c)"],
    ),
    // The constant `N.X.c` is no kind (a syntax abbreviation is registered nowhere), and
    // `(kind := X.c)` the attribute's kind: the rule makes an attribute of a command (`elabAttr`
    // takes its name from the last part of any kind). Of an import, it may be one.
    (
        &[],
        "p11_attr_other",
        At::Command("macro_rules"),
        &["UserCodeInForce", "\"rule of an attribute\""],
    ),
    (
        &["P11Const"],
        "p11_attr_other_imp",
        At::Command("macro_rules"),
        &["UserCodeInForce", "may be a rule of an attribute"],
    ),
    // S4w-74 at a pattern: `zzs` of the import is no token here, the quotation breaks off.
    (
        &["K5M"],
        "p11_scope_kind",
        At::Command("open A in\nmacro_rules"),
        &["UserCodeInForce", "Rule"],
    ),
    // S4w-66: through one macro and through two.
    (
        &[],
        "c10_preres_open",
        At::Command("zzmk"),
        &["MacroNotExpanded"],
    ),
    (
        &[],
        "p11_preres_forms",
        At::Command("zzmk"),
        &["MacroNotExpanded"],
    ),
    // S4w-67: the field stands without scopes, and one of the two declarations is refused: the
    // named gap of a name declared twice in one file.
    (
        &[],
        "p11_field_forms",
        At::Command("@[term_parser] def zzS.zzy"),
        &[
            "GeneratedNameInDoubt",
            "the earlier declaration `zzS.zzy` of the file",
        ],
    ),
    // S4w-62, a cost: below a node of a user's kind `Zz.quot` the names are Lean's, and the doubt
    // is about the name written there.
    (
        &[],
        "p11_quot_lean",
        At::Command("open ZzN.zzd"),
        &[
            "GeneratedNameInDoubt",
            "a declaration below `ZzN.zzd` of the file",
        ],
    ),
];

/// S4w-61, under the opt-in: the template's `@[term_parser] syntax` is the gap of the same text
/// without a template. (Without the opt-in the rule that writes it is user code in force.)
const ASSUMED: &[Row] = &[(
    &[],
    "s4w61_syntax_parser",
    At::Command("zzm"),
    &[
        "CommandNotImplemented",
        "user parser attribute `term_parser`",
    ],
)];

fn text_of(id: &str) -> String {
    read(&dir().join("use").join(format!("{id}.lean")))
}

fn shipped(summaries: Vec<ModuleSummary>) -> Frontend {
    Frontend::new(layered(summaries))
}

/// The parser's errors among `errors`.
fn parse_errors(errors: Vec<(String, String)>) -> Vec<(String, String)> {
    errors
        .into_iter()
        .filter(|(_, t)| t.starts_with("unexpected token"))
        .collect()
}

/// The errors of Lean's elaborator that the repairs of this file predict.
fn refusals(errors: &[(String, String)]) -> Vec<&(String, String)> {
    let said = [
        "invalid namespace",
        "Scoped attributes must be used",
        "invalid macro_rules alternative",
    ];
    errors
        .iter()
        .filter(|(_, t)| said.iter().any(|s| t.starts_with(s)))
        .collect()
}

/// The lines (without the column) of the errors that are no parse errors.
fn elab_lines(errors: &[(String, String)]) -> Vec<String> {
    let mut lines: Vec<String> = errors
        .iter()
        .filter(|(_, t)| !t.starts_with("unexpected token"))
        .filter_map(|(at, _)| at.split(':').next().map(str::to_owned))
        .collect();
    lines.dedup();
    lines
}

/// The differences of a run that must be known to the end: Lean's parse errors, at the places
/// `places`, the same [`refusals`], and no other error of the port on a line where Lean has none.
fn known_differences(id: &str, run: &FileOutput, places: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let ours = port_errors(run);
    let shown = parse_errors(ours.clone());
    if !shown.iter().map(|(at, _)| at).eq(places) {
        out.push(format!("parse errors {shown:?}, expected at {places:?}"));
    }
    let lean = lean_errors(id);
    let without_lean: Vec<String> = elab_lines(&ours)
        .into_iter()
        .filter(|l| !elab_lines(&lean).contains(l))
        .collect();
    if !without_lean.is_empty() {
        out.push(format!(
            "errors Lean does not have on the lines {without_lean:?}"
        ));
    }
    let (said, refused) = (refusals(&ours), refusals(&lean));
    if said != refused {
        out.push(format!("refused {said:?}, Lean's {refused:?}"));
    }
    let lean = parse_errors(lean);
    if shown != lean {
        out.push(format!("parse errors {shown:?}, Lean's {lean:?}"));
    }
    out
}

/// The differences of every row, under its name.
fn differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    for &(modules, id, places) in KNOWN {
        let frontend = frontend_of(summaries_of(frontend_of, &sources(modules)));
        let run = parse(&frontend, id, &text_of(id));
        let mut wrong = known_differences(id, &run, places);
        if let Some(gap) = gap_of(&run) {
            wrong.push(format!("a gap: {gap:?}"));
        }
        out.push((id, wrong));
    }
    for &(modules, id, at, words) in GAPS {
        let frontend = frontend_of(summaries_of(frontend_of, &sources(modules)));
        let text = text_of(id);
        let run = parse(&frontend, id, &text);
        out.push((id, check_gap(id, &run, &text, at, words)));
    }
    let assuming = |summaries| frontend_of(summaries).assume_user_code(true);
    for &(modules, id, at, words) in ASSUMED {
        let frontend = assuming(summaries_of(&assuming, &sources(modules)));
        let text = text_of(id);
        let run = parse(&frontend, id, &text);
        let mut wrong = known_differences(id, &run, &[]);
        wrong.extend(check_gap(id, &run, &text, at, words));
        out.push((id, wrong));
    }
    out
}

#[test]
fn declared_names_follow_lean() {
    let out: Vec<String> = differences(&shipped)
        .into_iter()
        .flat_map(|(id, d)| d.into_iter().map(move |l| format!("{id}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// Every file of the lists and its modules.
fn files() -> impl Iterator<Item = (&'static [&'static str], &'static str)> {
    let known = KNOWN.iter().map(|&(m, id, _)| (m, id));
    let gaps = GAPS.iter().chain(ASSUMED).map(|&(m, id, _, _)| (m, id));
    known.chain(gaps)
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn declared_name_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let mut modules: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    for (of, id) in files() {
        ids.push(id);
        for &m in of {
            if !modules.contains(&(m, m)) {
                modules.push((m, m));
            }
        }
    }
    plain_support::regenerate(&lean, "w11-s4w-declared-names", &modules, &ids);
}
