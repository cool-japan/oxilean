//! **What a macro's template says where it is defined** (step S4w, part B), checked against real Lean's
//! answers (4.37.0-rc1):
//! an identifier of the template denotes what it denotes there (entry S4w-81);
//! an antiquotation's term has a type, which has to fit its place (entry S4w-90).
//!
//! [`KNOWN`] and the lists of gaps are read as in the sister `tests/frontend_template_names_lean.rs`;
//! the files are in `tests/fixtures/frontend/plain/{use,lean}`, some of them parts of one of
//! [`WHOLES`]. `template_places_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped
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
use template_names::{differences, file, part, pieces, File, GapRow, KnownRow};

/// Known to the end, with the places (line and column) of Lean's parse errors.
const KNOWN: &[KnownRow] = &[
    // S4w-81, the controls.
    (file("p11_template_initialize"), &[]),
    (file("p11_template_variable_type"), &[]),
    (file("p11_template_parent"), &[]),
    // S4w-90, the controls: the kind of the place, or one Lean coerces.
    (part("p11_type_num", "p11_template_types"), &["6:9"]),
    (part("p11_type_ident_term", "p11_template_types"), &[]),
    (part("p11_type_ident_array", "p11_template_types"), &[]),
    (part("p11_type_ident_many", "p11_template_types"), &["9:9"]),
    (part("p11_type_ident_sep_by", "p11_template_types"), &[]),
    (
        part("p11_type_ident_get_id", "p11_template_types"),
        &["6:9"],
    ),
    (part("p11_type_quote_name", "p11_template_types"), &[]),
    (part("p11_type_quote_str", "p11_template_types"), &["6:9"]),
    (part("p11_type_quote_num", "p11_template_types"), &["6:9"]),
    (part("p11_type_str_lit", "p11_template_types"), &["6:9"]),
    (part("p11_type_decl_id", "p11_template_types"), &[]),
    (part("p11_type_mk_ident_decl_id", "p11_template_types"), &[]),
    (part("p11_type_rcases", "p11_template_types"), &["7:9"]),
    (part("p11_type_compat", "p11_template_types"), &["6:9"]),
    // In a `module` file: the coercion runs `Init` only; the module of what it runs is exported and
    // there for compile time, by the import of `Lean`, by one of its own, by two; one of Lake's.
    (
        in_module("p11_type_module_init", &[(1, 3), (34, 40)]),
        &["9:9"],
    ),
    (file("p11_type_module_public"), &["8:9", "12:9"]),
    (file("p11_type_module_hygiene"), &["9:9", "13:9"]),
    (file("p11_type_module_hygiene_twice"), &["10:9"]),
    (file("p11_type_module_lake"), &["9:9"]),
    // An exposed scope: the module of the instance is exported too, or is `Init`'s; one that is not
    // `meta`, or not exposed, or has ended; a `local macro` there, whose definition is private.
    (file("p11_type_module_exposed_public"), &["9:9"]),
    (file("p11_type_module_exposed_term"), &["9:9"]),
    (file("p11_type_module_exposed_init"), &["9:9"]),
    (file("p11_type_module_exposed_lean"), &["8:9"]),
    (file("p11_type_module_exposed_not_meta"), &["9:9"]),
    (file("p11_type_module_meta"), &["10:9"]),
    (file("p11_type_module_exposed_ended"), &["11:9"]),
    (file("p11_type_module_exposed_local"), &["10:9"]),
    // An attribute that keeps something folded: what it is called from is there for compile time;
    // its scope has ended; it names another instance; Lean refuses it.
    (file("p11_type_module_irreducible_term"), &["9:9"]),
    (file("p11_type_module_irreducible_there"), &["10:9"]),
    (file("p11_type_module_irreducible_ended"), &["15:9"]),
    (file("p11_type_module_irreducible_other"), &["10:9"]),
    (file("p11_type_module_irreducible_refused"), &["12:9"]),
];

/// A row of [`MODULE_TYPES`], one real file with the header of a `module` file.
const fn in_module(id: &'static str, lines: &'static [(usize, usize)]) -> File {
    pieces(&[], id, MODULE_TYPES, lines)
}

/// `module`, `import Lean`, `meta import Lean`: no module of Lean but `Init` is exported.
const MODULE_TYPES: &str = "p11_module_types";

/// S4w-81: an identifier of the template, which denotes something else where the macro is used.
const IDENTIFIERS: &[GapRow] = &[
    (
        file("p11_template_variable"),
        At::Command("syntax \"zzoldcd4 \""),
        &["UndecidedParserName"],
    ),
    // A gap for another reason too: the class is looked up where the macro is used, the instance is one of the file.
    (
        file("p11_template_instance"),
        At::Command("syntax \"fooAcd5 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_template_class"),
        At::Command("syntax \"fooAcd6 \""),
        &["UndecidedParserName"],
    ),
    (
        file("p11_template_variable_open_in"),
        At::Command("syntax \"zzoldcd7 \""),
        &["UndecidedParserName"],
    ),
];

/// S4w-90: a term of another type; Lean refuses the rule, and the use has no elaborator.
const TYPES: &[GapRow] = &[
    (
        part("p11_type_category", "p11_template_types"),
        At::Command("zzxce15"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_term", "p11_template_types"),
        At::Command("zzxce16"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_many", "p11_template_types"),
        At::Command("zzxce17"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_sep_by", "p11_template_types"),
        At::Command("zzxce18"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_get_id", "p11_template_types"),
        At::Command("zzxce19"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_mk_ident", "p11_template_types"),
        At::Command("zzxce20"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_quote", "p11_template_types"),
        At::Command("zzxce21"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_declaration", "p11_template_types"),
        At::Command("zzxce22"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_anonymous", "p11_template_types"),
        At::Command("zzxce23"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_token", "p11_template_types"),
        At::Command("zzxce24"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_interpolated", "p11_template_types"),
        At::Command("zzxce25"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_optional", "p11_template_types"),
        At::Command("zzxce26"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_single", "p11_template_types"),
        At::Command("zzxce27"),
        &["MacroNotExpanded"],
    ),
    // The costs: Lean drops the separators of an array, or puts them in, and takes both.
    (
        part("p11_type_sep_by_as_many", "p11_template_types"),
        At::Command("zzxce28"),
        &["MacroNotExpanded"],
    ),
    (
        part("p11_type_many_as_sep_by", "p11_template_types"),
        At::Command("zzxce29"),
        &["MacroNotExpanded"],
    ),
    // In a `module` file: the coercion runs `Unhygienic.run`, and its module is not exported.
    (
        in_module("p11_type_module_rcases", &[(1, 3), (4, 10)]),
        At::Command("zzxce30"),
        &["MacroNotExpanded"],
    ),
    (
        in_module("p11_type_module_rintro", &[(1, 3), (11, 17)]),
        At::Command("zzxce31"),
        &["MacroNotExpanded"],
    ),
    (
        in_module("p11_type_module_scoped", &[(1, 3), (18, 26)]),
        At::Command("zzxce32"),
        &["MacroNotExpanded"],
    ),
    // A cost: the definition of a `local macro` is private, and Lean does not ask.
    (
        in_module("p11_type_module_local", &[(1, 3), (27, 33)]),
        At::Command("zzxce33"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_import"),
        At::Command("zzxce35"),
        &["MacroNotExpanded"],
    ),
    // An exposed `meta` scope: the search runs on the exported environment, which does not hold the
    // instance.
    (
        file("p11_type_module_exposed"),
        At::Command("zzxce42"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_exposed_alone"),
        At::Command("zzxce50"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_exposed_runtime"),
        At::Command("zzxce51"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_exposed_lake"),
        At::Command("zzxce44"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_exposed_nested"),
        At::Command("zzxce52"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_exposed_no_expose"),
        At::Command("zzxce53"),
        &["MacroNotExpanded"],
    ),
    // The instance, or what stands before it, stays folded: the definition calls the instance.
    (
        file("p11_type_module_irreducible"),
        At::Command("zzxce43"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_runtime"),
        At::Command("zzxce45"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_class"),
        At::Command("zzxce59"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_chain"),
        At::Command("zzxce60"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_implicit"),
        At::Command("zzxce61"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_in"),
        At::Command("zzxce62"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_behind_in"),
        At::Command("zzxce63"),
        &["MacroNotExpanded"],
    ),
    (
        file("p11_type_module_irreducible_local"),
        At::Command("zzxce70"),
        &["MacroNotExpanded"],
    ),
    // `allowUnsafeReducibility` at the attribute, and no longer at the macro.
    (
        file("p11_type_module_irreducible_option"),
        At::Command("set_option allowUnsafeReducibility"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        file("p11_type_module_irreducible_scoped"),
        At::Command("set_option allowUnsafeReducibility"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        file("p11_macro_irreducible"),
        At::Command("set_option allowUnsafeReducibility"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        file("p11_macro_implicit_reducible"),
        At::Command("set_option allowUnsafeReducibility"),
        &["ElabCommandEffectUnknown"],
    ),
];

/// The lists of gaps.
const GAPS: &[&[GapRow]] = &[IDENTIFIERS, TYPES];

/// The files real Lean answered, of which rows are parts.
const WHOLES: &[&str] = &["p11_template_types", MODULE_TYPES];

#[test]
fn template_places_follows_lean() {
    let out = differences(KNOWN, &GAPS.concat());
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// The planted fault of each entry.
#[cfg(feature = "instrument-faults")]
const FAULTS: &[(FrontendFault, &[GapRow])] = &[
    (FrontendFault::TemplateNamesAtTheUse, IDENTIFIERS),
    (FrontendFault::AntiquotTypesNotAsked, TYPES),
];

/// Rows whose state is called known with the fault, and Lean's messages do not contradict it: the
/// costs of the rule, and what no message shows.
#[cfg(feature = "instrument-faults")]
const NOT_CONTRADICTED: &[&str] = &[
    "p11_type_mk_ident",
    "p11_type_sep_by_as_many",
    "p11_type_many_as_sep_by",
    "p11_type_module_local",
];

/// Rows with a gap also with the fault.
#[cfg(feature = "instrument-faults")]
const HELD: &[&str] = &[
    "p11_template_instance",
    "p11_template_class",
    "p11_template_variable_open_in",
    "p11_type_sep_by",
    "p11_type_anonymous",
    "p11_type_optional",
    "p11_type_single",
    "p11_type_module_irreducible_option",
    "p11_type_module_irreducible_scoped",
    "p11_macro_irreducible",
    "p11_macro_implicit_reducible",
];

/// With the planted fault of its entry each other row is a state called known that Lean
/// contradicts.
#[cfg(feature = "instrument-faults")]
#[test]
fn template_places_is_asked() {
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
    assert_eq!(asked, 42);
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn template_places_fixtures_regenerate() {
    template_names::regenerate("w11-s4w-template-places", KNOWN, &GAPS.concat(), WHOLES);
}
