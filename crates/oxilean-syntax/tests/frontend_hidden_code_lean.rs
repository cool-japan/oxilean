//! **The user code a command holds where no reader of its modifiers looks** (step S4w, part B), checked
//! against real Lean's answers (4.37.0-rc1):
//! the terms of the antiquotations in a quotation (entry S4w-65);
//! an attribute on a `where` or `let rec` function (entry S4w-43);
//! the word `autoParam` where it is not in scope, quoted, made by a macro or renamed (entry S4w-70).
//!
//! [`KNOWN`] and the lists of gaps are read as in the sister `tests/frontend_template_names_lean.rs`;
//! the files are in `tests/fixtures/frontend/plain/{use,lean}`, some of them parts of one of
//! [`WHOLES`]. `hidden_code_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped
//! without it).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;
#[allow(dead_code)]
#[path = "template_names/mod.rs"]
mod template_names;

#[cfg(feature = "instrument-faults")]
use oxilean_syntax::frontend::FrontendFault;
#[cfg(feature = "instrument-faults")]
use plain_support::gap_of;
use plain_support::gaps::At;
#[cfg(feature = "instrument-faults")]
use plain_support::gaps::{parse, port_errors};
#[cfg(feature = "instrument-faults")]
use template_names::{answer, differences_before, shipped, text_of};
use template_names::{differences, file, part, GapRow, KnownRow};

/// Known to the end, with the places (line and column) of Lean's parse errors.
const KNOWN: &[KnownRow] = &[
    // S4w-65, the control: an antiquotation of the inner quotation is data.
    (
        part("p11_quoted_code_escaped", "p11_code_in_quotations"),
        &[],
    ),
    // S4w-43, the control: an attribute without user code.
    (file("p11_attr_where_inline"), &[]),
    // S4w-70, the controls: the name of a section or a namespace is no term, and a renaming ends with its section.
    (part("p11_auto_param_section", "p11_auto_param_hidden"), &[]),
    (
        part("p11_auto_param_namespace", "p11_auto_param_hidden"),
        &[],
    ),
    (part("p11_auto_param_ended", "p11_auto_param_hidden"), &[]),
];

/// S4w-65: Lean elaborates the term of an antiquotation where the quotation stands.
const QUOTED: &[GapRow] = &[
    (
        part("p11_quoted_code", "p11_code_in_quotations"),
        At::Command("def zzqca2"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_command", "p11_code_in_quotations"),
        At::Command("def zzqca3"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_default", "p11_code_in_quotations"),
        At::Command("def zzqca4"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_splice", "p11_code_in_quotations"),
        At::Command("def zzqca5"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_suffix", "p11_code_in_quotations"),
        At::Command("def zzqca6"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_token", "p11_code_in_quotations"),
        At::Command("def zzqca7"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_nested", "p11_code_in_quotations"),
        At::Command("def zzqca8"),
        &["UserCodeRunAt", "byElab"],
    ),
    (
        part("p11_quoted_code_macro", "p11_code_in_quotations"),
        At::Command("macro \"zzmkca9\""),
        &["UserCodeInForce", "door Lean.byElab"],
    ),
    (
        part("p11_quoted_auto_param", "p11_code_in_quotations"),
        At::Command("def zzqca10"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_quoted_code_attribute", "p11_code_in_quotations"),
        At::Command("def zzqca11"),
        &["UserCodeInForce", "term_parser"],
    ),
    (
        part("p11_quoted_code_attribute_unused", "p11_code_in_quotations"),
        At::Command("def zzqca12"),
        &["UserCodeInForce", "term_parser"],
    ),
];

/// S4w-43: an attribute below a declaration. The gap stands where a definition of a parser is read under the instance.
const BELOW: &[GapRow] = &[
    (
        file("p11_attr_where"),
        At::Command("syntax \"fooAcb2 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_let_rec"),
        At::Command("syntax \"fooAcb3 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_where_coercion"),
        At::Command("syntax \"fooBcb4 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_from_macro"),
        At::Command("syntax \"fooAcb5 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_list_from_macro"),
        At::Command("syntax \"fooAcb6 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_stored"),
        At::Command("syntax \"fooAcb7 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_variable"),
        At::Command("syntax \"fooAcb8 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_initialize"),
        At::Command("syntax \"fooAcb9 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_initialize_let_rec"),
        At::Command("syntax \"fooAcb10 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_mutual"),
        At::Command("syntax \"fooAcb11 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_where_in"),
        At::Command("syntax \"fooAcb12 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_where_theorem_sync"),
        At::Command("syntax \"fooAcb13 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_quoted"),
        At::Command("syntax \"fooAcb14 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_where_csimp"),
        At::Command("def zzpUcb15"),
        &["TextEvaluationDiffers", "Csimp"],
    ),
    // The costs: no parser of the file asks for the default instance; Lean elaborates the body of a theorem beside the file and loses the attribute.
    (
        file("p11_attr_where_default"),
        At::Command("syntax \"fooAcb16 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_attr_where_theorem"),
        At::Command("syntax \"fooAcb17 \""),
        &["UndecidedParserName"],
    ),
];

/// S4w-70: the constant `autoParam` without its word in scope.
const AUTO_PARAM: &[GapRow] = &[
    (
        part("p11_auto_param_stored", "p11_auto_param_hidden"),
        At::Command("def zzdcc4"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_mk_ident", "p11_auto_param_hidden"),
        At::Command("macro \"zzapcc5\""),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_append", "p11_auto_param_hidden"),
        At::Command("macro \"zzapcc6\""),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_from_use", "p11_auto_param_hidden"),
        At::Command("def zzdcc7"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_behind_use", "p11_auto_param_hidden"),
        At::Command("macro \"zzapcc8 \""),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_in_section", "p11_auto_param_hidden"),
        At::Command("def zzdcc9"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_renamed", "p11_auto_param_hidden"),
        At::Command("open _root_ renaming"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_opened", "p11_auto_param_hidden"),
        At::Command("def zzdcc11"),
        &["UserCodeInForce", "autoParam"],
    ),
    (
        part("p11_auto_param_opened_behind", "p11_auto_param_hidden"),
        At::Command("def zzusecc12"),
        &["UserCodeInForce", "autoParam"],
    ),
];

/// The lists of gaps.
const GAPS: &[&[GapRow]] = &[QUOTED, BELOW, AUTO_PARAM];

/// The files real Lean answered, of which rows are parts.
const WHOLES: &[&str] = &["p11_code_in_quotations", "p11_auto_param_hidden"];

#[test]
fn hidden_code_follows_lean() {
    let out = differences(KNOWN, &GAPS.concat());
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// The planted fault of each entry.
#[cfg(feature = "instrument-faults")]
const FAULTS: &[(FrontendFault, &[GapRow])] = &[
    (FrontendFault::AntiquotationTermsAsData, QUOTED),
    (FrontendFault::AttributesBelowNotAsked, BELOW),
    (FrontendFault::AutoParamResolved, AUTO_PARAM),
];

/// Rows whose state is called known with the fault, and Lean's messages do not contradict it: the
/// costs of the rule, and what no message shows.
#[cfg(feature = "instrument-faults")]
const NOT_CONTRADICTED: &[&str] = &["p11_attr_where_default", "p11_attr_where_theorem"];

/// Rows with a gap also with the fault.
#[cfg(feature = "instrument-faults")]
const HELD: &[&str] = &[
    "p11_quoted_auto_param",
    "p11_auto_param_from_use",
    "p11_auto_param_in_section",
];

/// With the planted fault of its entry each other row is a state called known that Lean
/// contradicts.
#[cfg(feature = "instrument-faults")]
#[test]
fn hidden_code_is_asked() {
    let mut asked = 0;
    let mut out = Vec::new();
    for &(fault, rows) in FAULTS {
        for &(file, _, _) in rows {
            let frontend = shipped(Vec::new()).with_fault(fault);
            let run = parse(&frontend, file.id, &text_of(file.id));
            let gap = gap_of(&run);
            if gap.is_some() != HELD.contains(&file.id) {
                out.push(format!("{}: {gap:?}", file.id));
            }
            if gap.is_none() {
                let wrong = differences_before(usize::MAX, port_errors(&run), answer(file));
                if wrong.is_empty() != NOT_CONTRADICTED.contains(&file.id) {
                    out.push(format!("{}: {wrong:?}", file.id));
                }
            }
            asked += 1;
        }
    }
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
    assert_eq!(asked, 36);
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn hidden_code_fixtures_regenerate() {
    template_names::regenerate("w11-s4w-hidden-code", KNOWN, &GAPS.concat(), WHOLES);
}
