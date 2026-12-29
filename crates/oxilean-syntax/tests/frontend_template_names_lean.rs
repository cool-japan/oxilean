//! **What Lean reads where a macro's template wrote a name, and which names are kinds** (step
//! S4w, part B), checked against real Lean's answers (4.37.0-rc1, one process per file); the
//! sister of `tests/frontend_declared_names_lean.rs`. In each of these the port called a state
//! known that Lean contradicts:
//!
//! - S4w-62, a QUOTATION is one by its kind: a user's node `X.quot` on the right side of a `macro`
//!   is a term without an elaborator, and no rule is added;
//! - S4w-73, the KINDS inside a parser count and its declaration does not (`collectKinds`);
//! - S4w-74, the NAMESPACE a declared name opens, for a name with macro scopes too;
//! - S4w-75, the PARSER a template's `syntax`, `macro` or `elab` names is the one of the macro's
//!   place;
//! - S4w-76, the TYPE and the BODY of a template's definition denote what they denote there;
//! - S4w-77, the kinds whose rule is no rule for a node of the kind: `X.antiquot`, `choice`,
//!   splices, literals, `ident`, `null`, `token_antiquot`;
//! - S4w-78, `declare_syntax_cat _root_.c` declares `c.quot`;
//! - S4w-79, a parser NAME never finds an alias an import registered;
//! - S4w-80, an ALIAS a template registers under a name of its own is refused;
//! - S4w-83, 85, 88, a constant Lean GENERATED stops the resolution of a template's identifier
//!   (an item, a name of a definition, the function of an antiquotation) before the one the port
//!   finds, or where it finds none;
//! - S4w-84, 88, the constant of the macro's OWN parser is one of those its template finds;
//! - S4w-86, the kinds inside the parser of an ALIAS a description of an import names;
//! - S4w-87, the kinds Lean has WITHOUT a parser (`num`, `ident`, ..);
//! - S4w-89, 92, a definer whose parser is REFUSED, its name taken or `scoped` outside a
//!   namespace, writes its rule all the same, for the kind of that name;
//! - S4w-91, an item that is a DESCRIPTION is an identifier of the definition the command writes and
//!   is read there a second time, as a term: the definition itself, a section variable or another
//!   constant may have the name (the definition itself only the whole name: a longer constant
//!   goes before the definition with a field, there and in a definition's own body, if it is one
//!   constant and Lean generated none that is nearer);
//! - S4w-93, 94, a constant of which the port cannot tell whether it is a parser: an item names it
//!   by a name with MACRO SCOPES, or beside a parser or an alias of the same name;
//! - S4w-95, an item that is an `unsafe` description: the kernel refuses the definition;
//! - S4w-97, an `unsafe` constant in the body of a safe parser: the same;
//! - S4w-100, 102, a constant Lean generated is nearer than the one the evaluator takes for an
//!   identifier of a parser, a description, a number or a string;
//! - S4w-101, the COMPANIONS of a definition: Lean refuses `f` where `f.eq_1`, `f.eq_def` or
//!   `f.eq_unfold` stands, a recursion where `f.induct` or `f.mutual_induct` does, and with the
//!   function of a `let rec` the definition around it;
//! - S4w-104 to 106, a declaration Lean refuses by its HEADER: a universe name without a use,
//!   written twice or declared already, `protected` outside every namespace.
//!
//! [`KNOWN`]: known to the end, with exactly Lean's parse errors (the last commands are
//! `example (tok : Nat) : Nat := ..`, a parse error where the token `tok` exists), and what Lean
//! refuses refused on the same lines. [`GAPS`]: the port names a gap where it does not follow
//! Lean, and says the same as Lean up to it. A row with a second file is a PART of that file: its
//! text behind `import Lean` stands there word for word, and Lean's answer is the one it gave
//! there ([`answer`]).
//!
//! The files are in `tests/fixtures/frontend/plain/{use,src,lean}`;
//! `template_name_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without
//! it).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileOutput, Frontend};
use plain_support::gaps::{
    check_gap, lean_errors_and_coded, parse, port_errors, sources, summaries_of, At,
};
use plain_support::{dir, gap_of, layered, read};

/// The place and the text of an error.
type Error = (String, String);

/// A file: its modules of `src/`, its name in `use/`, the file it is a part of, and the lines of
/// that file it is made of (first and last of each piece; none: its text behind `import Lean`
/// stands there once).
#[derive(Clone, Copy)]
struct File {
    modules: &'static [&'static str],
    id: &'static str,
    of: Option<&'static str>,
    lines: &'static [(usize, usize)],
}

const fn file(id: &'static str) -> File {
    using(&[], id)
}

const fn using(modules: &'static [&'static str], id: &'static str) -> File {
    File {
        modules,
        id,
        of: None,
        lines: &[],
    }
}

const fn part(id: &'static str, of: &'static str) -> File {
    File {
        modules: &[],
        id,
        of: Some(of),
        lines: &[],
    }
}

const fn pieces(
    modules: &'static [&'static str],
    id: &'static str,
    of: &'static str,
    lines: &'static [(usize, usize)],
) -> File {
    File {
        modules,
        id,
        of: Some(of),
        lines,
    }
}

/// The words of the gap of S4w-104 to S4w-106.
const HEADER: &str = "Lean refuses the declaration, or may, by its text";

/// Known to the end, with the places (line and column) of Lean's parse errors.
const KNOWN: &[(File, &[&str])] = &[
    // S4w-74. `syntax`, `scoped macro`, `def`, a syntax abbreviation with a dotted name in a
    // template; the same through a summary; declarations, attributes and `open` around it.
    (file("p11_scope_template"), &["8:9", "14:9"]),
    (file("p11_scope_template_forms"), &["13:9"]),
    (
        using(&["B4M"], "p11_scope_template_import"),
        &["12:9", "15:9", "21:9", "22:9", "27:9", "33:9"],
    ),
    (
        file("p11_scope_more"),
        &[
            "9:9", "18:9", "28:9", "30:9", "38:9", "42:9", "56:9", "65:9", "79:9", "85:9",
        ],
    ),
    (part("p11_names_root", "p11_names_more"), &[]),
    (
        part("p11_names_tail", "p11_names_more"),
        &["7:9", "44:9", "51:9", "55:9"],
    ),
    // S4w-73. The declaration of a category's quotation is no kind; a node inside a closed parser
    // of an import is one, though no declaration has its name; so is an abbreviation used there.
    (file("p11_kind_category"), &["7:9"]),
    (using(&["A57M"], "p11_kind_node_closed"), &[]),
    (using(&["B2M"], "p11_kind_abbrev_closed"), &[]),
    (file("p11_kind_more"), &["39:9"]),
    // S4w-75. The template's `zzitem` is `A.zzitem`, not the category of the use; it is found
    // through the `open` of the macro's place; a category and an alias stay what they are.
    (file("p11_item_shadow"), &["10:5"]),
    (part("p11_item_open", "p11_forms_more"), &["11:9"]),
    (
        part("p11_item_plain", "p11_template_more"),
        &["8:9", "10:9"],
    ),
    // S4w-77. `X.antiquot` writes the rule for `X`, which is no kind here; `choice` and the splices
    // are refused; `missing` is a kind as any other.
    (file("p11_kind_antiquot"), &[]),
    (part("p11_kind_choice", "p11_kind_odd"), &[]),
    (part("p11_kind_splice", "p11_kind_odd"), &[]),
    (part("p11_kind_splice_sep", "p11_kind_odd"), &[]),
    (part("p11_kind_missing", "p11_kind_odd"), &["5:9"]),
    // S4w-75, controls: the order of several constants (`open A B`, `open B A`, an alias, a
    // renaming, `hiding`); a constant before a category of its name, and a category where the
    // place of the macro has no constant; the item inside `,+`, `sepBy`, `?`, `<|>`, `*`, `group`,
    // `!` and in another template's argument; `open .. in`, a closed section, a private constant, a
    // name in part; and the constants of an importer's importer, a `local` one among them, and of a
    // `module`.
    (
        file("p11_item_order"),
        &[
            "48:21", "49:21", "51:21", "54:21", "55:21", "57:21", "60:21", "61:21", "64:21",
        ],
    ),
    (
        file("p11_item_category"),
        &["24:21", "28:27", "30:21", "31:21", "37:21", "43:21"],
    ),
    (
        file("p11_item_places"),
        &[
            "32:21", "34:21", "36:21", "38:21", "41:21", "43:25", "45:21", "48:21", "50:21",
        ],
    ),
    (file("p11_item_site"), &["20:21", "28:21", "40:21"]),
    (file("p11_item_opens"), &["22:21", "24:21"]),
    (
        pieces(
            &["Q7A", "Q7B"],
            "p11_item_importers",
            "p11_kind_in_alias",
            &[(1, 2), (11, 21)],
        ),
        &["9:21", "11:21", "13:21"],
    ),
    (using(&["R8M"], "p11_item_module"), &[]),
    // S4w-84. `elabMacro` elaborates its `syntax` first: the constant of the macro's own parser is
    // there when its template is read, a `private` one of a `local macro` too; the same through a
    // summary, without an older constant of the name.
    (file("p11_own_constant"), &["8:21", "19:21", "21:21"]),
    (
        using(&["R6P"], "p11_own_constant_import"),
        &["6:21", "9:21", "12:21"],
    ),
    (
        pieces(
            &[],
            "p11_own_private",
            "p11_macro_place",
            &[(1, 1), (44, 50)],
        ),
        &["7:21"],
    ),
    // S4w-83, a control: Lean stops at the constant it finds and asks nothing behind it.
    (
        pieces(
            &[],
            "p11_found_first",
            "p11_macro_place",
            &[(1, 1), (51, 60)],
        ),
        &["11:21"],
    ),
    // S4w-80, answered by real Lean: the alias a template names itself.
    (
        pieces(
            &[],
            "p11_alias_own_name",
            "p11_template_forms",
            &[(1, 1), (24, 27), (37, 44)],
        ),
        &[],
    ),
    // S4w-87, a control: a `syntax` whose kind has the name of a built-in one below a namespace,
    // or that name itself (`hexnum`, `fieldIdx`), and the rules for them.
    (
        pieces(
            &[],
            "p11_kind_builtin_own",
            "p11_kind_builtin",
            &[(1, 1), (17, 29)],
        ),
        &["10:9", "13:9"],
    ),
    // S4w-89, a control: the refused name of a `macro` is no kind, and Lean refuses the rule too.
    (
        pieces(
            &[],
            "p11_refused_no_kind",
            "p11_macro_place",
            &[(1, 1), (83, 84)],
        ),
        &[],
    ),
    // S4w-91, controls: nothing of the place of the use has the name (through an `open ..
    // renaming`, an `export`, an earlier part of an `in`; a variable or a definition whose name
    // only ends as the item's does).
    (
        pieces(
            &[],
            "p11_second_kept",
            "p11_second_reading",
            &[
                (1, 1),
                (70, 76),
                (79, 81),
                (127, 132),
                (135, 139),
                (142, 147),
                (150, 157),
                (160, 164),
                (382, 387),
            ],
        ),
        &[
            "7:22", "11:9", "17:9", "22:9", "28:9", "36:9", "41:9", "47:24",
        ],
    ),
    // S4w-92, controls: the name of the `scoped macro` is no kind, and Lean refuses the rule too;
    // or it opens a namespace.
    (
        pieces(
            &[],
            "p11_unscoped_kept",
            "p11_second_reading",
            &[(1, 1), (114, 117), (107, 111)],
        ),
        &["10:9"],
    ),
    // S4w-72 and 73: the kind `N.N.X.c` comes through the private import of a module, which a file
    // that is no module loads.
    (
        pieces(
            &["KMb", "KMf"],
            "p11_kind_private_import",
            "p11_second_reading",
            &[(1, 2), (3, 8)],
        ),
        &[],
    ),
    // The same in a module with `import all`.
    (
        pieces(
            &["KMb", "KMf"],
            "p11_kind_import_all",
            "p11_forms_in_module",
            &[(1, 3), (5, 9)],
        ),
        &[],
    ),
    // The item of an abbreviation has the abbreviation's own name, but in a module the constant it
    // found is private, and its full name is not the definition's (without `module` Lean refuses
    // the definition).
    (
        pieces(
            &[],
            "p11_second_private_module",
            "p11_forms_in_module",
            &[(1, 2), (23, 26)],
        ),
        &[],
    ),
    // S4w-91. An item below the name of the command's own definition is the longer constant: of a
    // `syntax`, an abbreviation, a `macro`; the names by the use or by the template; private.
    (part("p11_longer_item", "p11_longer_constant"), &[]),
    (part("p11_longer_abbrev", "p11_longer_constant"), &["12:9"]),
    (part("p11_longer_use", "p11_longer_constant"), &["5:9"]),
    (part("p11_longer_template", "p11_longer_constant"), &["5:9"]),
    (
        part("p11_longer_private", "p11_longer_constant"),
        &["6:9", "7:9", "8:9"],
    ),
    (part("p11_longer_local", "p11_longer_constant"), &["4:9"]),
    (part("p11_longer_macro", "p11_longer_constant"), &["5:9"]),
    // The same in the body of a definition, also of a `mutual` block; both in a module.
    (
        part("p11_longer_body", "p11_longer_constant"),
        &["9:9", "10:9"],
    ),
    (
        part("p11_longer_body_typed", "p11_longer_constant"),
        &["7:9", "8:9"],
    ),
    (
        part("p11_longer_body_block", "p11_longer_constant"),
        &["10:9", "11:9"],
    ),
    (file("p11_longer_in_module"), &["19:9", "21:9"]),
    // S4w-95, the control: an `unsafe` parser is a name literal in the definition a `syntax` writes.
    (part("p11_unsafe_parser", "p11_refused_items"), &["5:9"]),
    // S4w-91, the controls of a longer constant that is not in doubt: by a dotted name, `open N (x)`,
    // `export`; a reserved shape below another name than the definition's; `Parser` as a name.
    (
        part("p11_longer_control_open", "p11_doubt_forms"),
        &["10:9", "11:9"],
    ),
    (
        part("p11_longer_control_open_id", "p11_doubt_forms"),
        &["11:9"],
    ),
    (
        part("p11_longer_control_export", "p11_doubt_forms"),
        &["12:9"],
    ),
    (
        part("p11_longer_control_eq_def_below_ns", "p11_doubt_forms"),
        &["9:9"],
    ),
    (
        part("p11_longer_control_prefix", "p11_doubt_forms"),
        &["6:9"],
    ),
    // S4w-101, the controls: the companion has another form (private, or without the template's macro
    // scopes) or another name (`eq_2`, `induct`) than Lean asks for; an axiom is not asked.
    (
        part("p11_companion_control_private", "p11_refused_forms"),
        &["7:9"],
    ),
    (
        part("p11_companion_control_other", "p11_refused_forms"),
        &["8:9"],
    ),
    (
        part("p11_companion_control_template", "p11_refused_forms"),
        &["8:9"],
    ),
    (
        part("p11_companion_control_axiom", "p11_refused_forms"),
        &[],
    ),
    // No recursion: `f.induct` and `f.mutual_induct` are not asked.
    (
        part("p11_companion_control_induct", "p11_refused_functions"),
        &[],
    ),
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
    // S4w-97, the controls: an item is a name literal; an `unsafe` parser may have the attribute.
    (
        part("p11_unsafe_control_item", "p11_refused_forms"),
        &["7:9"],
    ),
    (
        part("p11_unsafe_control_alone", "p11_refused_forms"),
        &["6:9"],
    ),
];

/// The gaps: the command at which the first one stands, and words of its cause.
const GAPS: &[(File, At, &[&str])] = &[
    // S4w-62.
    (
        file("p11_quot_body"),
        At::Command("macro \"zzk53\""),
        &["UserCodeInForce", "code on the right side"],
    ),
    // S4w-73, what the port cannot tell: a parser of an import with the attribute `local`. (The
    // lines before it are S4w-72 read by an importer: what Lean refused opened no namespace, and
    // its token is none.)
    (
        using(&["P11T2M"], "p11_kind_local_import"),
        At::Command("macro (name := X.l)"),
        &["ElabCommandEffectUnknown(`N.N.X.l)"],
    ),
    // S4w-75. The name of a parser that another template handed over.
    (
        file("p11_item_handed"),
        At::Command("zzdef2"),
        &["MacroNotExpanded(`A.commandZzs2_)"],
    ),
    // S4w-76. The body, the type and a shadowed type name; the type behind a handed name; a number
    // read as a precedence; and the name a template declares beside the same letters by hand.
    (
        file("p11_template_body"),
        At::Command("zzd70"),
        &["CommandNotImplemented", "where the macro is defined"],
    ),
    (
        part("p11_template_type", "p11_template_body"),
        At::Command("zzd71"),
        &["CommandNotImplemented", "where the macro is defined"],
    ),
    (
        part("p11_template_type_root", "p11_template_body"),
        At::Command("zzd75"),
        &["CommandNotImplemented", "where the macro is defined"],
    ),
    (
        part("p11_template_def", "p11_template_more"),
        At::Command("syntax \"zzkd \""),
        &["UndecidedParserName", "`zzq"],
    ),
    (
        part("p11_template_number", "p11_template_more"),
        At::Command("@[term_parser] def zzp3"),
        &["CommandNotImplemented", "data identifier 'zzv'"],
    ),
    (
        file("p11_template_more"),
        At::Command("syntax \"zzkc \""),
        &["UndecidedParserName", "`zzp"],
    ),
    // S4w-75, S4w-76 and S4w-79 of an import: known up to the template whose type is another
    // constant at the use.
    (
        using(&["P11Last"], "p11_template_import"),
        At::Command("zzmd\nend C"),
        &["CommandNotImplemented", "where the macro is defined"],
    ),
    // S4w-77. The rule for `section` itself; a null node; a literal, `ident`, `token_antiquot`.
    (
        part("p11_kind_antiquot_of", "p11_template_more"),
        At::Command("macro (name := Lean.Parser.Command.section.antiquot)"),
        &["ElabCommandEffectUnknown(`Lean.Parser.Command.section)"],
    ),
    (
        file("p11_kind_null"),
        At::Command("zzk"),
        &["MacroNotExpanded(`null)"],
    ),
    (
        part("p11_kind_literal", "p11_forms_more"),
        At::Command("zzs1"),
        &["MacroNotExpanded(`str)"],
    ),
    (
        part("p11_kind_ident", "p11_kind_odd"),
        At::Command("zzk77"),
        &["MacroNotExpanded(`ident)"],
    ),
    (
        part("p11_kind_token", "p11_kind_odd"),
        At::Command("zzk82"),
        &["MacroNotExpanded(`token_antiquot)"],
    ),
    // S4w-78. The second declaration of `zzc37.quot`, which Lean refuses, is a named gap.
    (
        file("p11_cat_root"),
        At::Command("@[term_parser] def zzc37.quot"),
        &[
            "GeneratedNameInDoubt",
            "the earlier declaration `zzc37.quot` of the file",
        ],
    ),
    // S4w-83. Before the constant the port finds, Lean finds one it generated: an instance of
    // `deriving` (of the file, of an import), `T.casesOn`, a function of `where`. In the last three
    // the port finds nothing, a category, or a part of the name with a field behind it, and Lean a
    // PARSER of `where`.
    (
        pieces(&[], "p11_generated_item", "p11_template_forms", &[(1, 12)]),
        At::Command("zzm61"),
        &["MacroNotExpanded(`N6.A.commandZzm61)"],
    ),
    (
        pieces(
            &["Q6M"],
            "p11_generated_import",
            "p11_macro_place",
            &[(1, 2), (92, 93)],
        ),
        At::Command("zzm61"),
        &["MacroNotExpanded(`N6.A.commandZzm61)"],
    ),
    (
        pieces(&[], "p11_generated_cases", "p11_generated_wide", &[(1, 11)]),
        At::Command("zzm1"),
        &["MacroNotExpanded(`N1.T.commandZzm1)"],
    ),
    (
        pieces(
            &[],
            "p11_generated_parser",
            "p11_macro_place",
            &[(1, 1), (22, 29)],
        ),
        At::Command("zzt3"),
        &["MacroNotExpanded(`T3.f.commandZzt3)"],
    ),
    (
        pieces(
            &[],
            "p11_generated_category",
            "p11_macro_place",
            &[(1, 1), (30, 37)],
        ),
        At::Command("zzt4"),
        &["MacroNotExpanded(`T4.f.commandZzt4)"],
    ),
    (
        pieces(
            &[],
            "p11_generated_field",
            "p11_macro_place",
            &[(1, 1), (38, 43)],
        ),
        At::Command("zzt9"),
        &["MacroNotExpanded(`T9.commandZzt9)"],
    ),
    // S4w-83, the costs: the generated constant is `protected` (Lean passes it by), or it is found
    // beside the parser and is none.
    (
        pieces(
            &[],
            "p11_generated_protected",
            "p11_generated_wide",
            &[(1, 1), (12, 24)],
        ),
        At::Command("zzm3"),
        &["MacroNotExpanded(`N2.S.commandZzm3)"],
    ),
    (
        pieces(
            &[],
            "p11_generated_beside",
            "p11_macro_place",
            &[(1, 1), (69, 79)],
        ),
        At::Command("zzt13"),
        &["MacroNotExpanded(`commandZzt13)"],
    ),
    // S4w-85. The same in the body of a definition. The macro's own constant there (a control: the
    // evaluator already finds no value for the name with its scopes).
    (
        pieces(
            &[],
            "p11_generated_body",
            "p11_template_forms",
            &[(1, 1), (13, 23)],
        ),
        At::Command("zzm71"),
        &["MacroNotExpanded(`N7.A.commandZzm71)"],
    ),
    (
        pieces(&[], "p11_own_body", "p11_macro_place", &[(1, 1), (61, 68)]),
        At::Command("zzt12"),
        &[
            "CommandNotImplemented",
            "a reference to the constant 'zzself12.",
        ],
    ),
    // S4w-88. The functions of an antiquotation's term are looked up there too: the macro's own
    // constant, a generated one.
    (
        pieces(
            &[],
            "p11_own_function",
            "p11_macro_place",
            &[(1, 1), (3, 12)],
        ),
        At::Command("zzt1\n"),
        &["MacroNotExpanded(`T1.mkIdent)"],
    ),
    (
        pieces(
            &[],
            "p11_generated_function",
            "p11_macro_place",
            &[(1, 1), (13, 21)],
        ),
        At::Command("open Lean in\nmacro \"zzt2\""),
        &["UserCodeInForce"],
    ),
    // The same where the port finds none: Lean calls the function of `where`, by an open
    // declaration and by the namespace around it (a control: the gap names the constant).
    (
        file("p11_generated_function_open"),
        At::Command("macro \"zzt2\""),
        &["UserCodeInForce"],
    ),
    (
        pieces(
            &[],
            "p11_generated_function_below",
            "p11_generated_function_open",
            &[(1, 7), (14, 18)],
        ),
        At::Command("macro \"zzt3\""),
        &["ContextNotPlain", "GeneratedNameInDoubt", "T2.f.zzfn"],
    ),
    // S4w-76. The body names the definition itself, or the last part of its name: a local, which
    // Lean takes before the constant recorded.
    (
        pieces(
            &[],
            "p11_body_itself",
            "p11_template_forms",
            &[(1, 1), (24, 33)],
        ),
        At::Command("zzm2"),
        &["CommandNotImplemented", "names the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_body_itself_below",
            "p11_template_forms",
            &[(1, 1), (24, 30), (34, 36)],
        ),
        At::Command("zzm3"),
        &["CommandNotImplemented", "names the definition itself"],
    ),
    // S4w-86. The kind `N.N.X.c` is inside the parser of an alias that an import registers and
    // another one uses in a `local syntax`.
    (
        using(&["Q7A", "Q7B"], "p11_kind_in_alias"),
        At::Command("macro (name := X.c)"),
        &["ElabCommandEffectUnknown(`N.N.X.c)"],
    ),
    // S4w-87. The rule goes to `num`, a kind Lean has without a parser.
    (
        pieces(
            &[],
            "p11_kind_num_antiquot",
            "p11_template_forms",
            &[(1, 1), (45, 47)],
        ),
        At::Command("notation (name := num.antiquot)"),
        &["ElabCommandEffectUnknown(`num)"],
    ),
    // S4w-89. The `def` of a `macro` is refused, the name is taken; its rule stands for the kind
    // of that name, one of the file or the toolchain's.
    (
        pieces(
            &[],
            "p11_refused_own",
            "p11_macro_place",
            &[(1, 1), (85, 88)],
        ),
        At::Command("macro (name := zzdup)"),
        &["ElabCommandEffectUnknown(`zzdup)"],
    ),
    (
        pieces(
            &[],
            "p11_refused_toolchain",
            "p11_macro_place",
            &[(1, 1), (89, 91)],
        ),
        At::Command("macro (name := Lean.Parser.Command.check)"),
        &["ElabCommandEffectUnknown(`Lean.Parser.Command.check)"],
    ),
    // S4w-91. An item that is a description is read again as a term where the definition is
    // elaborated. In a template: another description of the place of the use, or the same beside
    // the macro's own parser; two of the name; no parser; a dotted name; a section variable,
    // `variable .. in` too; a constant Lean generates.
    (
        pieces(
            &[],
            "p11_second_use",
            "p11_second_reading",
            &[(1, 1), (257, 264)],
        ),
        At::Command("zzmat1\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_use_own",
            "p11_second_reading",
            &[(1, 1), (267, 273)],
        ),
        At::Command("zzmat2\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_open",
            "p11_second_reading",
            &[(1, 1), (276, 283)],
        ),
        At::Command("open Bt3 in\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_no_parser",
            "p11_second_reading",
            &[(1, 1), (286, 292)],
        ),
        At::Command("zzmat4\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_dotted",
            "p11_second_reading",
            &[(1, 1), (295, 304)],
        ),
        At::Command("zzmat5\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_variable",
            "p11_second_reading",
            &[(1, 1), (315, 321)],
        ),
        At::Command("zzmat7\n"),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_generated",
            "p11_second_reading",
            &[(1, 1), (25, 31)],
        ),
        At::Command("zzmv4\n"),
        &["GeneratedNameInDoubt", "`Nv4.instReprSv4"],
    ),
    // The same where the name is the one of the macro's own parser: the definition itself, no
    // parser, a variable, two of the name, a constant Lean generates.
    (
        pieces(
            &[],
            "p11_second_own",
            "p11_second_reading",
            &[(1, 1), (350, 354)],
        ),
        At::Command("zzmat21 zzst21\n"),
        &["read again as a term", "the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_second_own_no_parser",
            "p11_second_reading",
            &[(1, 1), (357, 362)],
        ),
        At::Command("zzmat22\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_own_variable",
            "p11_second_reading",
            &[(1, 1), (365, 370)],
        ),
        At::Command("zzmat23\n"),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_own_open",
            "p11_second_reading",
            &[(1, 1), (373, 379)],
        ),
        At::Command("open Bt24 in\n"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_own_generated",
            "p11_second_reading",
            &[(1, 1), (17, 22)],
        ),
        At::Command("zzmv3\n"),
        &["GeneratedNameInDoubt", "`Nv3.instReprSv3"],
    ),
    // The same in commands written by hand: `syntax`, a `macro` with an item of its own name, a
    // syntax abbreviation, and a template's.
    (
        pieces(
            &[],
            "p11_second_hand_variable",
            "p11_second_reading",
            &[(1, 1), (307, 312)],
        ),
        At::Command("syntax \"zzkat6 \""),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_variable_in",
            "p11_second_reading",
            &[(1, 1), (11, 14)],
        ),
        At::Command("variable (zzsv1 : Nat) in\n"),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_field",
            "p11_second_reading",
            &[(1, 1), (176, 183)],
        ),
        At::Command("syntax \"zzkr5 \""),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_own",
            "p11_second_reading",
            &[(1, 1), (324, 328)],
        ),
        At::Command("syntax (name := zzst8)"),
        &["read again as a term", "the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_own_dotted",
            "p11_second_reading",
            &[(1, 1), (331, 335)],
        ),
        At::Command("syntax (name := Ct10.zzst10)"),
        &["read again as a term", "the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_own_root",
            "p11_second_reading",
            &[(1, 1), (120, 124)],
        ),
        At::Command("syntax (name := _root_.Qr1.zzra1)"),
        &["read again as a term", "the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_own_macro",
            "p11_definer_forms",
            &[(1, 1), (196, 202)],
        ),
        At::Command("macro (name := zzs10)"),
        &["read again as a term", "the definition itself"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_nested",
            "p11_second_reading",
            &[(1, 1), (338, 347)],
        ),
        At::Command("syntax \"zzkbt13 \""),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_hand_below",
            "p11_second_reading",
            &[(1, 1), (167, 173)],
        ),
        At::Command("syntax (name := Br4.zzkkr4)"),
        &["read again as a term", "another constant, or several"],
    ),
    (
        pieces(
            &[],
            "p11_second_abbrev",
            "p11_second_reading",
            &[(1, 1), (248, 254)],
        ),
        At::Command("syntax zzwb4 :="),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_abbrev_use",
            "p11_second_reading",
            &[(1, 1), (227, 235)],
        ),
        At::Command("zzma5 zzwb5\n"),
        &["read again as a term", "another constant, or several"],
    ),
    // What it costs: Lean takes the one of two constants whose type fits; a variable of a template
    // has macro scopes, which the item's second reading has not.
    (
        pieces(
            &[],
            "p11_second_variable_scoped",
            "p11_forms_in_module",
            &[(1, 2), (19, 21)],
        ),
        At::Command("zzmv5\n"),
        &["read again as a term", "a section variable"],
    ),
    (
        pieces(
            &[],
            "p11_second_overload",
            "p11_second_reading",
            &[(1, 1), (186, 192)],
        ),
        At::Command("open Ar6 in\n"),
        &["read again as a term", "another constant, or several"],
    ),
    // An item that a macro of the category `stx` writes: the rule of the file is not run.
    (
        pieces(
            &[],
            "p11_stx_macro_item",
            "p11_second_reading",
            &[(1, 1), (217, 224)],
        ),
        At::Command("syntax \"zzkw2 \""),
        &["CommandNotImplemented", "stxZzsm2"],
    ),
    (
        pieces(
            &[],
            "p11_stx_macro_abbrev",
            "p11_second_reading",
            &[(1, 1), (238, 245)],
        ),
        At::Command("syntax zzwb3 :="),
        &["CommandNotImplemented", "stxZzsm3"],
    ),
    // S4w-92. A `scoped macro` outside a namespace: Lean leaves its parser out and adds the rule,
    // for the kind of an older parser of the name; in a section, below `open .. in`.
    (
        pieces(
            &[],
            "p11_unscoped_rule",
            "p11_definer_forms",
            &[(1, 1), (3, 7)],
        ),
        At::Command("scoped macro (name := zzkA)"),
        &["ElabCommandEffectUnknown(`zzkA)"],
    ),
    (
        pieces(
            &[],
            "p11_unscoped_late",
            "p11_definer_forms",
            &[(1, 1), (89, 93)],
        ),
        At::Command("scoped macro (name := zzk22)"),
        &["ElabCommandEffectUnknown(`zzk22)"],
    ),
    (
        pieces(
            &[],
            "p11_unscoped_section",
            "p11_definer_forms",
            &[(1, 1), (96, 103)],
        ),
        At::Command("scoped macro (name := zzk23)"),
        &["ElabCommandEffectUnknown(`zzk23)"],
    ),
    (
        pieces(
            &[],
            "p11_unscoped_module",
            "p11_forms_in_module",
            &[(1, 2), (12, 16)],
        ),
        At::Command("scoped macro (name := zzkMe)"),
        &["ElabCommandEffectUnknown(`zzkMe)"],
    ),
    (
        pieces(
            &[],
            "p11_unscoped_number",
            "p11_definer_forms",
            &[(1, 1), (468, 470)],
        ),
        At::Command("scoped macro (name := num)"),
        &["ElabCommandEffectUnknown(`num)"],
    ),
    (
        pieces(
            &[],
            "p11_unscoped_open",
            "p11_second_reading",
            &[(1, 1), (84, 92)],
        ),
        At::Command("open Pu3 in\n"),
        &["ElabCommandEffectUnknown(`zzkku3)"],
    ),
    (
        pieces(
            &[],
            "p11_refused_open",
            "p11_second_reading",
            &[(1, 1), (95, 104)],
        ),
        At::Command("open Pu2 in\n"),
        &["ElabCommandEffectUnknown(`zzkku2)"],
    ),
    // S4w-93. One template declares a constant the port does not read and names it in an item: a
    // name with macro scopes.
    (
        pieces(
            &[],
            "p11_unread_item",
            "p11_definer_forms",
            &[(1, 1), (382, 385)],
        ),
        At::Command("zzme11\n"),
        &["UndecidedParserName", "`zzx11"],
    ),
    (
        pieces(
            &[],
            "p11_unread_item_opaque",
            "p11_definer_forms",
            &[(1, 1), (388, 391)],
        ),
        At::Command("zzme12\n"),
        &["UndecidedParserName", "`zzx12"],
    ),
    (
        pieces(
            &[],
            "p11_unread_item_name",
            "p11_definer_forms",
            &[(1, 1), (371, 379)],
        ),
        At::Command("zzme7\n"),
        &["UndecidedParserName", "`zzx7"],
    ),
    (
        pieces(
            &[],
            "p11_unread_item_in",
            "p11_second_reading",
            &[(1, 1), (34, 37)],
        ),
        At::Command("syntax zzyu5 :="),
        &["UndecidedParserName", "`zzxu5"],
    ),
    // S4w-94. A constant the port does not read has the name of an item beside a parser, or before
    // an alias.
    (
        pieces(
            &[],
            "p11_unread_beside",
            "p11_second_reading",
            &[(1, 1), (40, 48)],
        ),
        At::Command("open Au6 Bu6 in\n"),
        &["UndecidedParserName", "`Au6.zzxu6"],
    ),
    (
        pieces(
            &[],
            "p11_unread_beside_macro",
            "p11_second_reading",
            &[(1, 1), (59, 67)],
        ),
        At::Command("open Au18 Bu18 in\n"),
        &["UndecidedParserName", "`Au18.zzxu18"],
    ),
    (
        pieces(
            &[],
            "p11_unread_alias",
            "p11_second_reading",
            &[(1, 1), (51, 56)],
        ),
        At::Command("syntax \"zzku17 \""),
        &["UndecidedParserName", "`Nu17.num"],
    ),
    // S4w-94, before an alias that takes arguments: the port refuses the command ("parser `optional`
    // takes 1 arguments, 0 given"), Lean takes the constant. By a template, in a `macro`, before
    // `in`, through an import.
    (
        part("p11_arity_alias", "p11_refused_items"),
        At::Command("syntax \"zzkar1 \""),
        &["UndecidedParserName", "`Nar1.optional"],
    ),
    (
        part("p11_arity_template", "p11_refused_items"),
        At::Command("zzmar2\n"),
        &["UndecidedParserName", "`many._@"],
    ),
    (
        part("p11_arity_macro", "p11_refused_items"),
        At::Command("macro \"zzkar3 \""),
        &["UndecidedParserName", "`Nar3.optional"],
    ),
    (
        part("p11_arity_chain", "p11_refused_items"),
        At::Command("syntax \"zzkar4 \""),
        &["UndecidedParserName", "`Nar4.optional"],
    ),
    (
        part("p11_arity_prefix", "p11_refused_items"),
        At::Command("syntax \"zzkar5 \""),
        &["UndecidedParserName", "`Nar5.optional"],
    ),
    (
        using(&["P11Arity"], "p11_arity_import"),
        At::Command("open Aar6 in\n"),
        &["UndecidedParserName", "`Aar6.optional"],
    ),
    // S4w-95. The kernel refuses the definition of a `syntax` with an item that is an `unsafe`
    // description.
    (
        part("p11_unsafe_item", "p11_refused_items"),
        At::Command("unsafe def zzbun1"),
        &["an `unsafe` `ParserDescr` definition"],
    ),
    (
        part("p11_unsafe_abbrev", "p11_refused_items"),
        At::Command("unsafe def zzbun2"),
        &["an `unsafe` `ParserDescr` definition"],
    ),
    (
        part("p11_unsafe_macro", "p11_refused_items"),
        At::Command("unsafe def zzbun4"),
        &["an `unsafe` `ParserDescr` definition"],
    ),
    (
        part("p11_unsafe_template", "p11_refused_items"),
        At::Command("zzmun5\n"),
        &["an `unsafe` `ParserDescr` definition"],
    ),
    (
        part("p11_unsafe_private", "p11_refused_items"),
        At::Command("private unsafe def zzbun6"),
        &["an `unsafe` `ParserDescr` definition"],
    ),
    // A body that names the definition itself: whole; by a field, where the longer constant is
    // declared behind it, where it is another element of the block, and where only the name
    // without the template's macro scopes is a constant.
    (
        part("p11_longer_body_own", "p11_longer_constant"),
        At::Command("@[term_parser] def zzblo12"),
        &["recursive reference to Nlo12.zzblo12"],
    ),
    (
        part("p11_longer_body_behind", "p11_longer_constant"),
        At::Command("@[term_parser] def zzblo13"),
        &["unknown identifier 'zzblo13.alts'"],
    ),
    (
        part("p11_longer_body_open", "p11_longer_constant"),
        At::Command("mutual\n"),
        &["unknown identifier 'zzblo14.alts'"],
    ),
    (
        part("p11_longer_body_template", "p11_longer_constant"),
        At::Command("zzmlo15\n"),
        &["names the definition itself"],
    ),
    // S4w-91. The longer constant of a definition's body has two readings (Lean: "Ambiguous term").
    (
        part("p11_doubt_two_heads", "p11_doubt_forms"),
        At::Command("open Adb1 Bdb1 in\n"),
        &["the body of `zzbdb1` names the definition itself"],
    ),
    (
        part("p11_doubt_two_untyped", "p11_doubt_forms"),
        At::Command("open Adb2 Bdb2 in\n"),
        &["the body of `zzbdb2` names the definition itself"],
    ),
    // S4w-91. A constant Lean GENERATES for an inductive type, a definition, a private type, a class or
    // a `where` is nearer than the one at the root.
    (
        part("p11_doubt_cases_on", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb3"),
        &["GeneratedNameInDoubt", "`Ndb3.zzbdb3.casesOn"],
    ),
    (
        part("p11_doubt_reserved_inner", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb4"),
        &["GeneratedNameInDoubt", "`Ndb4.zzbdb4.eq_1"],
    ),
    (
        part("p11_doubt_private_inductive", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb5"),
        &["GeneratedNameInDoubt", "Ndb5.zzbdb5.casesOn"],
    ),
    (
        part("p11_doubt_parent_projection", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb6"),
        &["GeneratedNameInDoubt", "`Ndb6.zzbdb6.toAdb6"],
    ),
    (
        part("p11_doubt_where_function", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb7"),
        &["GeneratedNameInDoubt", "`Ndb7.zzbdb7.go"],
    ),
    // S4w-100. The same below another name than the definition's own; without a written type.
    (
        part("p11_doubt_cases_on_other", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb8"),
        &["GeneratedNameInDoubt", "`Ndb8.zzgdb8.casesOn"],
    ),
    (
        part("p11_doubt_reserved_other", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb9"),
        &["GeneratedNameInDoubt", "`Ndb9.zzgdb9.eq_1"],
    ),
    (
        part("p11_doubt_cases_on_untyped", "p11_doubt_forms"),
        At::Command("def zzbdb18 "),
        &["GeneratedNameInDoubt", "`Ndb18.zzgdb18.casesOn"],
    ),
    // S4w-102. The same in a number and a string a parser reads.
    (
        part("p11_doubt_cases_on_number", "p11_doubt_forms"),
        At::Command("def zzldb10 "),
        &["GeneratedNameInDoubt", "`Ndb10.zzgdb10.casesOn"],
    ),
    (
        part("p11_doubt_cases_on_string", "p11_doubt_forms"),
        At::Command("def zzsdb11 "),
        &["GeneratedNameInDoubt", "`Ndb11.zzgdb11.casesOn"],
    ),
    // A cost of S4w-91: `syntax` makes no `formatter` below its name, which the port does not know.
    (
        part("p11_longer_generated_free", "p11_doubt_forms"),
        At::Command("@[term_parser] def zzbdb12"),
        &["GeneratedNameInDoubt", "`Ndb12.zzbdb12.formatter"],
    ),
    // A cost of S4w-100: a parameter with the name of a constant Lean generates is that parameter.
    (
        part("p11_doubt_cases_on_binder", "p11_doubt_forms"),
        At::Command("def zzgdb19 "),
        &["GeneratedNameInDoubt", "`Ndb19.casesOn"],
    ),
    // S4w-101. `f.eq_1`, `f.eq_def` or `f.eq_unfold` stands and Lean refuses the definition `f`: a parser
    // that reads it or not, private, what a `syntax`, an abbreviation or a `macro` writes, by the name
    // Lean makes for it, by the name of a use, through an import.
    (
        part("p11_doubt_eq_1_own", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf1"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf1.eq_1`"],
    ),
    (
        part("p11_doubt_eq_1_unread", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf2"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf2.eq_1`"],
    ),
    (
        part("p11_doubt_eq_def_unread", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf4"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf4.eq_def`"],
    ),
    (
        part("p11_doubt_eq_unfold", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf15"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf15.eq_unfold`"],
    ),
    (
        part("p11_doubt_eq_1_private", "p11_refused_forms"),
        At::Command("@[term_parser] private def zzbrf14"),
        &["ensureEqnReservedNamesAvailable", "zzbrf14.eq_1`"],
    ),
    (
        part("p11_doubt_eq_1_syntax", "p11_refused_forms"),
        At::Command("syntax (name := zzbrf3)"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf3.eq_1`"],
    ),
    (
        part("p11_doubt_eq_1_item", "p11_refused_forms"),
        At::Command("syntax (name := zzbrf5)"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf5.eq_1`"],
    ),
    (
        part("p11_doubt_eq_def_abbrev", "p11_refused_forms"),
        At::Command("syntax zzbrf6 :="),
        &["ensureEqnReservedNamesAvailable", "`zzbrf6.eq_def`"],
    ),
    (
        part("p11_doubt_eq_1_macro", "p11_refused_forms"),
        At::Command("macro (name := zzbrf16)"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf16.eq_1`"],
    ),
    (
        part("p11_doubt_eq_1_kind", "p11_refused_forms"),
        At::Command("syntax \"zzkrf13 \""),
        &["ensureEqnReservedNamesAvailable", "`termZzkrf13_.eq_1`"],
    ),
    (
        part("p11_doubt_eq_1_use", "p11_refused_forms"),
        At::Command("zzmrf17 zzbrf17\n"),
        &["ensureEqnReservedNamesAvailable", "`zzbrf17.eq_1`"],
    ),
    (
        using(&["P11Companion"], "p11_doubt_eq_1_import"),
        At::Command("syntax (name := zzbrm1)"),
        &["ensureEqnReservedNamesAvailable", "`zzbrm1.eq_1`"],
    ),
    // S4w-101, no parser: the definition Lean refuses does not hide the parser at the root.
    (
        part("p11_doubt_eq_1_plain", "p11_refused_forms"),
        At::Command("def Qrf18.zzxrf18 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_1_opaque", "p11_refused_forms"),
        At::Command("opaque Qrf20.zzxrf20 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_1_where", "p11_refused_forms"),
        At::Command("def Qrf21.zzxrf21 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    // A cost of S4w-101: Lean refuses the theorem and the recursion, and their names stand all the
    // same (the theorem's is declared before its body, the recursion is added again with `sorry`).
    (
        part("p11_doubt_eq_1_theorem", "p11_refused_forms"),
        At::Command("theorem Qrf19.zzxrf19 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_1_recursion", "p11_refused_forms"),
        At::Command("def Qrf22.zzxrf22 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    // S4w-101, more definitions Lean refuses: the one around a function of a `let rec` or a `where`, a
    // theorem of a block, a recursion where `f.induct` or `f.mutual_induct` stands.
    (
        part("p11_doubt_eq_1_let_rec", "p11_refused_functions"),
        At::Command("def Qrg1.zzxrg1 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_1_where_function", "p11_refused_functions"),
        At::Command("def Qrg2.zzxrg2 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_def_nested", "p11_refused_functions"),
        At::Command("def Qrg3.zzxrg3 :"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_eq_1_theorem_block", "p11_refused_functions"),
        At::Command("mutual\ntheorem Qrg4.zzxrg4"),
        &["ensureEqnReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_induct", "p11_refused_functions"),
        At::Command("def Qrg5.zzxrg5 :"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_mutual_induct", "p11_refused_functions"),
        At::Command("def Qrg6.zzxrg6 :"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_induct_block", "p11_refused_functions"),
        At::Command("mutual\ndef Qrg7.zzxrg7"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_induct_where", "p11_refused_functions"),
        At::Command("def Qrg8.zzxrg8 :"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
    (
        part("p11_doubt_induct_theorem", "p11_refused_functions"),
        At::Command("theorem Qrg9.zzxrg9 :"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
    // A cost of S4w-101: a `partial` recursion is not asked.
    (
        part("p11_doubt_induct_partial", "p11_refused_functions"),
        At::Command("partial def Qrg10.zzxrg10 :"),
        &["ensureFunIndReservedNamesAvailable"],
    ),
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
    // S4w-97. The kernel refuses a safe definition that uses an `unsafe` constant: a parser, a string, a
    // number, a kind, a function; below the definition's own name; through another definition.
    (
        part("p11_unsafe_own_name", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf7"),
        &["of another task", "zzbrf7.alts"],
    ),
    (
        part("p11_unsafe_own_number", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf8"),
        &["zzbrf8.w", "without a known value"],
    ),
    (
        part("p11_unsafe_other_name", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf9"),
        &["of another task", "zzgrf9"],
    ),
    (
        part("p11_unsafe_other_string", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf10"),
        &["zzsrf10", "without a known value"],
    ),
    (
        part("p11_unsafe_other_item", "p11_refused_forms"),
        At::Command("def zzbrf11 "),
        &["of another task", "zzgrf11"],
    ),
    (
        part("p11_unsafe_untyped", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf27"),
        &["of another task", "zzgrf27"],
    ),
    (
        part("p11_unsafe_untyped_string", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf28"),
        &["zzsrf28", "without a known value"],
    ),
    (
        part("p11_unsafe_function", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf29"),
        &["of another task", "zzgrf29"],
    ),
    (
        part("p11_unsafe_kind_name", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf30"),
        &["zznrf30", "without a known value"],
    ),
    (
        part("p11_unsafe_through_string", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf31"),
        &["zztrf31", "without a known value"],
    ),
    (
        part("p11_unsafe_trailing", "p11_refused_forms"),
        At::Command("@[term_parser] def zzbrf32"),
        &["of another task", "zzgrf32"],
    ),
    // A cost of S4w-97: an `unsafe` definition may use it.
    (
        part("p11_unsafe_reads_unsafe", "p11_refused_forms"),
        At::Command("@[term_parser] unsafe def zzbrf12"),
        &["of another task", "zzbrf12.p"],
    ),
];

/// The files real Lean answered of which only parts are rows. (Between the parts of
/// `p11_names_more` is a `coinductive` with a type error, which opens no namespace in Lean; the port
/// does not elaborate and sees no such error.)
const WHOLES: &[&str] = &[
    "p11_forms_more",
    "p11_kind_odd",
    "p11_names_more",
    "p11_template_forms",
    "p11_generated_wide",
    "p11_kind_builtin",
    "p11_macro_place",
    "p11_second_reading",
    "p11_definer_forms",
    "p11_forms_in_module",
    "p11_refused_items",
    "p11_longer_constant",
    "p11_doubt_forms",
    "p11_refused_forms",
    "p11_refused_functions",
    "p11_refused_by_protected",
    "p11_refused_by_universe",
];

fn text_of(id: &str) -> String {
    read(&dir().join("use").join(format!("{id}.lean")))
}

/// Lean's errors for `file`: those of its own run, or those of the lines of the file it is a part
/// of, counted from its own first line.
fn answer(file: File) -> Vec<Error> {
    let Some(of) = file.of else {
        return lean_errors_and_coded(file.id);
    };
    let (whole, own) = (text_of(of), text_of(file.id));
    if !file.lines.is_empty() {
        return answer_of_lines(file, of, &whole, &own);
    }
    let head = "import Lean\n";
    let body = own.strip_prefix(head).expect("a part imports Lean");
    let at: Vec<usize> = whole.match_indices(body).map(|(at, _)| at).collect();
    assert_eq!(at.len(), 1, "{}: once in {of}", file.id);
    let before = whole[..at[0]].lines().count();
    let last = before + body.lines().count();
    let shifted = |(at, text): Error| {
        let (line, column) = at.split_once(':')?;
        let line: usize = line.parse().ok()?;
        (line > before && line <= last).then(|| (format!("{}:{column}", line + 1 - before), text))
    };
    lean_errors_and_coded(of)
        .into_iter()
        .filter_map(shifted)
        .collect()
}

/// Lean's errors for the lines `file.lines` of the file `of`, of which the text of `file` consists.
fn answer_of_lines(file: File, of: &str, whole: &str, own: &str) -> Vec<Error> {
    let taken: Vec<usize> = file.lines.iter().flat_map(|&(a, b)| a..=b).collect();
    let lines: Vec<&str> = whole.lines().collect();
    let text: Vec<&str> = taken.iter().map(|&n| lines[n - 1]).collect();
    assert_eq!(own.lines().collect::<Vec<_>>(), text, "{}: {of}", file.id);
    let moved = |(at, text): Error| {
        let (line, column) = at.split_once(':')?;
        let line: usize = line.parse().ok()?;
        let place = taken.iter().position(|&n| n == line)?;
        Some((format!("{}:{column}", place + 1), text))
    };
    lean_errors_and_coded(of)
        .into_iter()
        .filter_map(moved)
        .collect()
}

fn line(error: &Error) -> usize {
    let first = error.0.split(':').next();
    first.and_then(|l| l.parse().ok()).expect("a line")
}

/// The parser's errors.
fn parse_errors(errors: &[Error]) -> Vec<Error> {
    let parser = ["unexpected token", "unexpected identifier"];
    let is_one = |e: &&Error| parser.iter().any(|s| e.1.starts_with(s));
    errors.iter().filter(is_one).cloned().collect()
}

/// `text` without the macro scopes of the names in it: they hold the name of the file, which a part
/// does not share with the whole.
fn without_scopes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, scopes)) = rest.split_once("._@.") {
        let end = scopes.find("._hyg.").map_or(scopes.len(), |i| i + 6);
        out.push_str(before);
        rest = scopes[end..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + rest
}

/// The errors of Lean's elaborator that the repairs of this file predict: the line and the text
/// (the port says them at the start of the command).
fn refusals(errors: &[Error]) -> Vec<(usize, String)> {
    let said = [
        "invalid namespace",
        "unknown namespace",
        "invalid macro_rules alternative",
        "invalid syntax node kind",
        "unexpected antiquotation splice",
        "unknown parser declaration",
        "unknown category",
        "unexpected precedence",
        "expected non-overloaded constant name",
    ];
    let of = |e: &'_ &Error| said.iter().any(|s| e.1.starts_with(s));
    errors
        .iter()
        .filter(of)
        .map(|e| (line(e), without_scopes(&e.1)))
        .collect()
}

/// The differences between the port's errors and Lean's on the lines before `end`: the parse
/// errors, the [`refusals`], and an error of the port on a line where Lean has none.
fn differences_before(end: usize, ours: Vec<Error>, lean: Vec<Error>) -> Vec<String> {
    let cut = |errors: Vec<Error>| -> Vec<Error> {
        errors.into_iter().filter(|e| line(e) < end).collect()
    };
    let (ours, lean) = (cut(ours), cut(lean));
    let mut out = Vec::new();
    let (shown, expected) = (parse_errors(&ours), parse_errors(&lean));
    if shown != expected {
        out.push(format!("parse errors {shown:?}, Lean's {expected:?}"));
    }
    let (said, refused) = (refusals(&ours), refusals(&lean));
    if said != refused {
        out.push(format!("refused {said:?}, Lean's {refused:?}"));
    }
    let lines: Vec<usize> = lean.iter().map(line).collect();
    let alone: Vec<&Error> = ours.iter().filter(|e| !lines.contains(&line(e))).collect();
    if !alone.is_empty() {
        out.push(format!("on lines without an error of Lean {alone:?}"));
    }
    out
}

/// The line of the command at which the first gap stands: the first line for a gap of the header,
/// and behind the end for none.
fn line_of_gap(run: &FileOutput, text: &str) -> usize {
    let Some(gap) = gap_of(run) else {
        return usize::MAX;
    };
    let command = gap.command_index.and_then(|i| run.commands.get(i));
    let start = command
        .and_then(|c| c.range)
        .map_or(0, |(start, _)| run.clamped_byte_offset(start));
    text[..start].matches('\n').count() + 1
}

fn shipped(summaries: Vec<ModuleSummary>) -> Frontend {
    Frontend::new(layered(summaries))
}

fn run_of(file: File, text: &str) -> FileOutput {
    let frontend = shipped(summaries_of(&shipped, &sources(file.modules)));
    parse(&frontend, file.id, text)
}

#[test]
fn template_names_follow_lean() {
    let mut out: Vec<String> = Vec::new();
    let mut say = |id: &str, wrong: Vec<String>| {
        out.extend(wrong.into_iter().map(|l| format!("{id}: {l}")));
    };
    for &(file, places) in KNOWN {
        let run = run_of(file, &text_of(file.id));
        let ours = port_errors(&run);
        let mut wrong = Vec::new();
        if let Some(gap) = gap_of(&run) {
            wrong.push(format!("a gap: {gap:?}"));
        }
        let shown = parse_errors(&ours);
        if !shown.iter().map(|(at, _)| at).eq(places) {
            wrong.push(format!("parse errors {shown:?}, expected at {places:?}"));
        }
        wrong.extend(differences_before(usize::MAX, ours, answer(file)));
        say(file.id, wrong);
    }
    for &(file, at, words) in GAPS {
        let text = text_of(file.id);
        let run = run_of(file, &text);
        let mut wrong = check_gap(file.id, &run, &text, at, words);
        let end = line_of_gap(&run, &text);
        wrong.extend(differences_before(end, port_errors(&run), answer(file)));
        say(file.id, wrong);
    }
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// S4w-101: with the planted fault the companions of a definition are not asked, and each of its rows
/// but the three costs is a state called known that Lean contradicts.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_companions_of_a_definition_are_asked() {
    use oxilean_syntax::frontend::FrontendFault;
    let mut asked = 0;
    for &(file, _, words) in GAPS {
        let stands = [
            "p11_doubt_eq_1_theorem",
            "p11_doubt_eq_1_recursion",
            "p11_doubt_induct_partial",
        ];
        let companion = [
            "ensureEqnReservedNamesAvailable",
            "ensureFunIndReservedNamesAvailable",
        ];
        if stands.contains(&file.id) || !words.iter().any(|w| companion.contains(w)) {
            continue;
        }
        asked += 1;
        let frontend = shipped(summaries_of(&shipped, &sources(file.modules)))
            .with_fault(FrontendFault::EqnCompanionUnchecked);
        let run = parse(&frontend, file.id, &text_of(file.id));
        assert!(gap_of(&run).is_none(), "{}: {:?}", file.id, gap_of(&run));
        let wrong = differences_before(usize::MAX, port_errors(&run), answer(file));
        assert!(
            !wrong.is_empty(),
            "{}: as Lean without the question",
            file.id
        );
    }
    assert_eq!(asked, 24);
}

/// S4w-104 to S4w-106: with the planted fault no header is asked, and each of the rows but the cost
/// is a state called known that Lean contradicts.
#[cfg(feature = "instrument-faults")]
#[test]
fn a_header_lean_refuses_is_asked() {
    use oxilean_syntax::frontend::FrontendFault;
    let mut asked = 0;
    for &(file, _, words) in GAPS.iter().filter(|r| r.2.contains(&HEADER)) {
        let frontend = shipped(summaries_of(&shipped, &sources(file.modules)))
            .with_fault(FrontendFault::RefusedHeaderUnchecked);
        let run = parse(&frontend, file.id, &text_of(file.id));
        assert!(gap_of(&run).is_none(), "{} {words:?}", file.id);
        let wrong = differences_before(usize::MAX, port_errors(&run), answer(file));
        let cost = file.id == "p11_refused_universe_macro";
        assert_eq!(wrong.is_empty(), cost, "{}: {wrong:?}", file.id);
        asked += 1;
    }
    assert_eq!(asked, 27);
}

/// S4w-80: `register_parser_alias f` in a template looks for the constant `f` with the macro scopes
/// (`Macro.resolveGlobalName declName.getId`, `Lean/Parser/Extra.lean`, lines 330-333) and finds
/// none, where the use wrote the name it finds it (real Lean's message: `p11_alias_own_name`).
/// Here what the module's summary holds: Lean writes no `.olean` for a module with the error, so
/// no importer shows it.
#[test]
fn an_alias_a_template_names_itself_is_refused() {
    let head = "import Lean\nopen Lean Parser\ndef zzf (p : Parser) : Parser := leading_parser \"zzin \" >> p\n";
    let own = "macro \"zzm\" : command => `(initialize register_parser_alias \"zzfa\" zzf)\nzzm\n";
    let given =
        "macro \"zzm \" f:ident : command => `(initialize register_parser_alias \"zzfa\" $f)\nzzm zzf\n";
    let refused = "expected non-overloaded constant name";
    for (text, aliases) in [(own, 0), (given, 1)] {
        let run = parse(&shipped(Vec::new()), "M", &format!("{head}{text}"));
        assert!(gap_of(&run).is_none(), "{text}: {:?}", gap_of(&run));
        let said: Vec<String> = port_errors(&run).into_iter().map(|(_, t)| t).collect();
        let expected: Vec<&str> = [refused].into_iter().filter(|_| aliases == 0).collect();
        assert_eq!(said, expected, "{text}");
        assert_eq!(ModuleSummary::of_run(&run).aliases.len(), aliases, "{text}");
    }
}

/// The regeneration: real Lean answers every whole file again with the recorded output.
#[test]
fn template_name_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let rows = KNOWN.iter().map(|r| r.0).chain(GAPS.iter().map(|r| r.0));
    let mut modules: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<&str> = WHOLES.to_vec();
    for file in rows {
        if file.of.is_none() {
            ids.push(file.id);
        }
        for &m in file.modules {
            if !modules.contains(&(m, m)) {
                modules.push((m, m));
            }
        }
    }
    plain_support::regenerate(&lean, "w11-s4w-template-names", &modules, &ids);
}
