//! **The declarations Lean refuses by their header** (step S4w, part B, entries S4w-104 to
//! S4w-106, S4w-108), checked against real Lean's answers (4.37.0-rc1): a universe name without a
//! use, written twice or declared already (also by the binders of a `variable`), `protected`
//! outside every namespace. The port holds such a constant and Lean does not: a named gap at the
//! declaration.
//!
//! [`KNOWN`] and [`GAPS`] are read as in the sister `tests/frontend_template_names_lean.rs`; the
//! files are in `tests/fixtures/frontend/plain/{use,lean}`, each a part of one of [`WHOLES`].
//! `refused_header_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without
//! it).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;
#[allow(dead_code)]
#[path = "template_names/mod.rs"]
mod template_names;

#[cfg(feature = "instrument-faults")]
use plain_support::gap_of;
use plain_support::gaps::{check_gap, parse, At};
#[cfg(feature = "instrument-faults")]
use plain_support::gaps::{port_errors, sources, summaries_of};
#[cfg(feature = "instrument-faults")]
use template_names::{answer, differences_before};
use template_names::{differences, part, shipped, text_of, GapRow, KnownRow};

/// The words of the gap of S4w-104 to S4w-106 and S4w-108.
const HEADER: &str = "Lean refuses the declaration, or may, by its text";

/// The words of the gap at a template that a `variable` can take a level from (S4w-108).
const TEMPLATE: &str = "a template written with `hygiene` off can declare the universe";

/// Known to the end, with the places (line and column) of Lean's parse errors.
const KNOWN: &[KnownRow] = &[
    // S4w-105, the controls: Lean takes the declaration.
    (
        part("p11_accepted_protected", "p11_refused_by_protected"),
        &[],
    ),
    (
        part("p11_accepted_protected_block", "p11_refused_by_protected"),
        &[],
    ),
    (
        part("p11_accepted_protected_scopes", "p11_refused_by_protected"),
        &["7:9"],
    ),
    (
        part("p11_accepted_protected_root", "p11_refused_by_protected"),
        &[],
    ),
    // S4w-104, S4w-106, the controls: Lean takes the declaration.
    (
        part("p11_refused_universe_theorem", "p11_refused_by_universe"),
        &[],
    ),
    (
        part("p11_accepted_universe_block", "p11_refused_by_universe"),
        &[],
    ),
    (
        part("p11_accepted_universe_places", "p11_refused_by_universe"),
        &[],
    ),
    (
        part("p11_accepted_universe_ended", "p11_refused_by_universe"),
        &[],
    ),
    (
        part("p11_accepted_universe_theorem", "p11_refused_by_universe"),
        &[],
    ),
    // S4w-108, the controls: Lean takes the declaration, for no binder of a `variable` in force
    // declares the universe name.
    (
        part("p11_accepted_variable_ended", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_behind_in", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_other", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_no_level", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_bound", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_tactic", "p11_refused_by_variable"),
        &[],
    ),
    (
        part(
            "p11_accepted_variable_option_off",
            "p11_refused_by_variable",
        ),
        &[],
    ),
    (
        part(
            "p11_accepted_variable_option_off_once",
            "p11_refused_by_variable",
        ),
        &[],
    ),
    (
        part("p11_accepted_variable_strict", "p11_refused_by_variable"),
        &[],
    ),
    (
        part(
            "p11_accepted_variable_template_command",
            "p11_refused_by_variable",
        ),
        &[],
    ),
    (
        part("p11_accepted_variable_template", "p11_refused_by_variable"),
        &[],
    ),
    (
        part("p11_accepted_variable_no_list", "p11_refused_by_variable"),
        &[],
    ),
];

/// The gaps: the command at which the first one stands, and words of its cause.
const GAPS: &[GapRow] = &[
    // S4w-105, `protected` outside every namespace, for every kind of declaration; the last
    // command tells whether Lean holds the constant.
    (
        part("p11_refused_protected", "p11_refused_by_protected"),
        At::Command("@[term_parser] protected def zzrp1"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_own", "p11_refused_by_protected"),
        At::Command("@[term_parser] protected def zzrp2"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_root", "p11_refused_by_protected"),
        At::Command("@[term_parser] protected def _root_.zzrp3"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_private", "p11_refused_by_protected"),
        At::Command("@[term_parser] private protected def zzrp4"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_def", "p11_refused_by_protected"),
        At::Command("protected def zzrp5"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_theorem", "p11_refused_by_protected"),
        At::Command("protected theorem zzrp6"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_protected_inductive",
            "p11_refused_by_protected",
        ),
        At::Command("protected inductive zzrp7"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_protected_structure",
            "p11_refused_by_protected",
        ),
        At::Command("protected structure zzrp8"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_axiom", "p11_refused_by_protected"),
        At::Command("protected axiom zzrp9"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_instance", "p11_refused_by_protected"),
        At::Command("protected instance zzrp10"),
        &[HEADER],
    ),
    (
        part("p11_refused_protected_block", "p11_refused_by_protected"),
        At::Command("mutual\nprotected def zzrp12"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_protected_initialize",
            "p11_refused_by_protected",
        ),
        At::Command("protected initialize Qrp13.zzrp13"),
        &[HEADER],
    ),
    // `initialize` with a modifier `elabInitialize` does not take; the last command tells whether
    // Lean holds the constant.
    (
        part(
            "p11_refused_noncomputable_initialize",
            "p11_refused_by_modifiers",
        ),
        At::Command("noncomputable initialize Qri1.zzri1"),
        &[HEADER],
    ),
    (
        part("p11_refused_partial_initialize", "p11_refused_by_modifiers"),
        At::Command("partial initialize Qri2.zzri2"),
        &[HEADER],
    ),
    (
        part("p11_refused_nonrec_initialize", "p11_refused_by_modifiers"),
        At::Command("nonrec initialize Qri3.zzri3"),
        &[HEADER],
    ),
    // S4w-104, S4w-106, a universe name without a use, written twice, declared already; the last
    // command tells whether Lean holds the constant.
    (
        part("p11_refused_universe", "p11_refused_by_universe"),
        At::Command("@[term_parser] def zzru1"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_own", "p11_refused_by_universe"),
        At::Command("def zzru2.alts"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_twice", "p11_refused_by_universe"),
        At::Command("@[term_parser] def zzru3"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_scope", "p11_refused_by_universe"),
        At::Command("def zzru4.{v}"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_scope_own", "p11_refused_by_universe"),
        At::Command("def zzru20.alts"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_term", "p11_refused_by_universe"),
        At::Command("def zzru5"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_unused", "p11_refused_by_universe"),
        At::Command("theorem zzru18"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_ascription", "p11_refused_by_universe"),
        At::Command("def zzru19"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_structure", "p11_refused_by_universe"),
        At::Command("structure zzru7"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_inductive", "p11_refused_by_universe"),
        At::Command("inductive zzru8"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_axiom", "p11_refused_by_universe"),
        At::Command("axiom zzru9"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_instance", "p11_refused_by_universe"),
        At::Command("instance zzru10"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_opaque", "p11_refused_by_universe"),
        At::Command("opaque zzru11"),
        &[HEADER],
    ),
    (
        part("p11_refused_universe_block", "p11_refused_by_universe"),
        At::Command("mutual\ndef zzru12"),
        &[HEADER],
    ),
    // A cost: the level stands in a macro's own syntax, Lean finds it used.
    (
        part("p11_refused_universe_macro", "p11_refused_by_universe"),
        At::Command("def zzru13"),
        &[HEADER],
    ),
    // S4w-108, a universe name that a `variable` declares by itself; the last command tells whether
    // Lean holds the constant.
    (
        part("p11_refused_variable", "p11_refused_by_variable"),
        At::Command("def zzrv1"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_theorem", "p11_refused_by_variable"),
        At::Command("theorem zzrv2"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_instance", "p11_refused_by_variable"),
        At::Command("instance zzrv3"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_structure", "p11_refused_by_variable"),
        At::Command("structure zzrv4"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_inductive", "p11_refused_by_variable"),
        At::Command("inductive zzrv5"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_class", "p11_refused_by_variable"),
        At::Command("class zzrv6"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_axiom", "p11_refused_by_variable"),
        At::Command("axiom zzrv7"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_opaque", "p11_refused_by_variable"),
        At::Command("opaque zzrv8"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_abbrev", "p11_refused_by_variable"),
        At::Command("abbrev zzrv9"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_block", "p11_refused_by_variable"),
        At::Command("mutual\ninductive zzrv10"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_root", "p11_refused_by_variable"),
        At::Command("def _root_.zzrv11"),
        &[HEADER],
    ),
    // The places of a level in the binders, and the scope of the `variable`.
    (
        part("p11_refused_variable_sort", "p11_refused_by_variable"),
        At::Command("def zzrv12"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_constant", "p11_refused_by_variable"),
        At::Command("def zzrv13"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_max", "p11_refused_by_variable"),
        At::Command("def zzrv14"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_instance_binder",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv15"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_ascription", "p11_refused_by_variable"),
        At::Command("def zzrv16"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_default", "p11_refused_by_variable"),
        At::Command("def zzrv17"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_arrow", "p11_refused_by_variable"),
        At::Command("def zzrv18"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_inner_section",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv19"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_in", "p11_refused_by_variable"),
        At::Command("variable {β : Type u} in"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_rebound", "p11_refused_by_variable"),
        At::Command("def zzrv21"),
        &[HEADER],
    ),
    // The options at the declaration count, not those at the `variable`.
    (
        part(
            "p11_refused_variable_option_behind",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv22"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_strict", "p11_refused_by_variable"),
        At::Command("def zzrv23"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_option_inside",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv24"),
        &[HEADER],
    ),
    // A macro puts the level there: from its use, by a rule behind the `variable`, by a template without hygiene (the gap is at the template).
    (
        part(
            "p11_refused_variable_macro_command",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv25"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_macro", "p11_refused_by_variable"),
        At::Command("def zzrv26"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_macro_argument",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv27"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_rule_behind",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv28"),
        &[HEADER],
    ),
    (
        part("p11_refused_variable_no_hygiene", "p11_refused_by_variable"),
        At::Command("set_option hygiene false in"),
        &[TEMPLATE],
    ),
    (
        part(
            "p11_refused_variable_no_hygiene_notation",
            "p11_refused_by_variable",
        ),
        At::Command("set_option hygiene false in"),
        &[TEMPLATE],
    ),
    (
        part(
            "p11_refused_variable_no_hygiene_rules",
            "p11_refused_by_variable",
        ),
        At::Command("set_option hygiene false in"),
        &[TEMPLATE],
    ),
    // A cost: the macro drops the name.
    (
        part("p11_refused_variable_dropped", "p11_refused_by_variable"),
        At::Command("def zzrv32"),
        &[HEADER],
    ),
];

/// S4w-108 under the opt-in for user code (known without it only behind the gap of the
/// `elab` command): an elaborator in a `variable` command names a level itself, `u_1`, whatever
/// `autoImplicit` says.
const OPT_IN: &[GapRow] = &[
    (
        part("p11_refused_variable_elaborator", "p11_refused_by_variable"),
        At::Command("def zzrv45"),
        &[HEADER],
    ),
    (
        part(
            "p11_refused_variable_elaborator_option",
            "p11_refused_by_variable",
        ),
        At::Command("def zzrv46"),
        &[HEADER],
    ),
];

/// The files real Lean answered, of which the rows are parts.
const WHOLES: &[&str] = &[
    "p11_refused_by_protected",
    "p11_refused_by_modifiers",
    "p11_refused_by_universe",
    "p11_refused_by_variable",
];

#[test]
fn refused_headers_follow_lean() {
    let out = differences(KNOWN, GAPS);
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// S4w-108: the gap stands also where the port assumes that user code does nothing it follows.
#[test]
fn a_level_an_elaborator_names_is_asked() {
    for &(file, at, words) in OPT_IN {
        let text = text_of(file.id);
        let run = parse(&shipped(Vec::new()).assume_user_code(true), file.id, &text);
        let wrong = check_gap(file.id, &run, &text, at, words);
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

/// S4w-104 to S4w-106, S4w-108: with the planted fault no header is asked, and each of the rows but the cost
/// is a state called known that Lean contradicts.
#[cfg(feature = "instrument-faults")]
#[test]
fn a_header_lean_refuses_is_asked() {
    use oxilean_syntax::frontend::FrontendFault;
    const COSTS: [&str; 2] = ["p11_refused_universe_macro", "p11_refused_variable_dropped"];
    let mut asked = 0;
    let rows = GAPS.iter().map(|r| (r, false));
    for (&(file, _, words), assume) in rows.chain(OPT_IN.iter().map(|r| (r, true))) {
        let frontend = shipped(summaries_of(&shipped, &sources(file.modules)))
            .assume_user_code(assume)
            .with_fault(FrontendFault::RefusedHeaderUnchecked);
        let run = parse(&frontend, file.id, &text_of(file.id));
        let gap = gap_of(&run).map(|g| format!("{:?}", g.cause));
        let known = gap
            .as_ref()
            .map_or(!assume, |g| assume && g.starts_with("UserCodeAssumed"));
        assert!(known, "{} {words:?}: {gap:?}", file.id);
        let wrong = differences_before(usize::MAX, port_errors(&run), answer(file));
        assert_eq!(
            wrong.is_empty(),
            COSTS.contains(&file.id),
            "{}: {wrong:?}",
            file.id
        );
        asked += 1;
    }
    assert_eq!(asked, 27 + 3 + 32 + 2);
}

/// The regeneration: real Lean answers every whole file again with the recorded output.
#[test]
fn refused_header_fixtures_regenerate() {
    template_names::regenerate("w11-s4w-refused-headers", KNOWN, GAPS, WHOLES);
}
