//! **Every name the crate keys syntax on exists where it says** (W9 instrument 2, K2).
//!
//! The context tracker once keyed `with_weak_namespace` on one kind only; the class of defect is
//! a name in the code that the grammar does not produce (a renamed or misspelt kind silently never
//! matches). This test closes the class for all code of `src/` (test modules excluded) and of the
//! gold driver `tests/gold/`:
//!
//! 1. **The scan** ([`scan_crate`]) reads every name literal of that code: the argument of
//!    `Name::dotted`, `Name::mk_simple`, `Name::from_display` and of `builtin_kind!`, every string
//!    literal that is a qualified name of Lean, Mathlib or a package (`"Lean.…"`, `"Mathlib.…"`,
//!    …), and every call of a helper `|s: &str| Name::dotted(&format!("<prefix>.{s}"))` (the
//!    literal with its prefix). The tables of native parsers and functions
//!    (`src/grammar/natives.rs`, `src/grammar/natives_toml.rs`, `src/engine/table.rs`,
//!    `src/engine/algebra.rs`) key on declaration names, not kinds, and are gated against the dump
//!    by `tests/grammar_natives.rs` and the engine's table tests: only their `Name::…` literals are
//!    read.
//! 2. **The classification** [`KEYED`]: each literal the scan finds is listed exactly once with
//!    what it is ([`Is`]); a literal the list does not have, or a listed one the scan no longer
//!    finds, fails [`every_name_literal_is_classified`].
//! 3. **The checks**: a toolchain kind is collected (`ParserInfo.collectKinds`) by some parser
//!    constant of the shipped grammar (`grammar::embedded`, every `consts` record compiled with
//!    the information algebra) and a Mathlib kind is not; a parser constant keyed by its
//!    declaration name is a `consts` record; a category is one of the shipped
//!    grammar; an alias is one of its aliases; a builtin kind is what real Lean prints for the
//!    constant of `Init/Prelude.lean` (`tests/fixtures/keyed_builtin_kinds.lean`, regenerated
//!    with `OXILEAN_LEAN_BIN`). Mathlib kinds are collected by a constant of the Mathlib layer of
//!    `OXILEAN_GRAMMAR_ROOT` (ignored test). Kinds Lean's code builds without a parser (the
//!    antiquotation kinds, `<cat>.quot`, …) carry the Lean source that builds them.
//!
//! Planted faults: a renamed kind is reported as exactly that kind, a toolchain kind filed as
//! Mathlib's as exactly that one, and an unlisted literal of a planted source text (through each
//! of the scanned forms) as exactly those literals.
//!
//! Finding (K2): the brief said `Lean.Parser.Command.withWeakNamespace` is not a real kind. It is
//! (Lean v4.37 `Parser/Command.lean`, line 378); with Mathlib imported the same text parses to a
//! `choice` of Mathlib's `Lean.Elab.Command.commandWith_weak_namespace__` and Lean's kind
//! (`tests/fixtures/with_weak_namespace_choice.lean`). Both kinds pass this test; what the code
//! missed was the second kind and the `choice` node, fixed in the tracker and the command
//! registry.

mod common;

use oxilean_syntax::grammar::{
    embedded, Compiler, GrammarCompiler, GrammarLayer, InfoAlgebra, LayerKind,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::KindSet;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a name literal of the code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    /// A node kind of the toolchain: collected by a parser constant of the shipped grammar.
    Kind,
    /// A node kind of Mathlib or a package it imports: collected by a constant of the Mathlib
    /// layer, not by the toolchain's.
    MathlibKind,
    /// A builtin kind of `Init/Prelude.lean` (or the pseudo-kind of `Syntax.missing`).
    Builtin,
    /// A kind, or a component Lean appends to kinds, built by Lean's code without a parser
    /// information to collect it from: the Lean source (v4.37.0-rc1) that builds it.
    Built(&'static str),
    /// A parser constant of the toolchain (a `consts` record of the shipped grammar), keyed as a
    /// declaration name.
    Const,
    /// A syntax category of the toolchain.
    Category,
    /// A parser alias of the toolchain (`register_parser_alias`).
    Alias,
    /// Not a node kind: what it is.
    Other(&'static str),
}

use Is::*;

const DECL_NAME: &str = "a declaration name the compiler evaluates by name (a primitive of the dump's trees, `primitives.tsv`)";
const OPTION: &str = "an option name";
const NATIVE_FN: &str =
    "a native function id (`engine::functions::FUNCTION_IDS`, checked against `NATIVE_FUNCTIONS`)";
const PARSER_FN_MAP: &str = "a toolchain constant of type `ParserFn → ParserFn` with a port (`engine::fnmap::FN_MAP_IDS`, equal to `grammar::PARSER_FN_MAPS`; every id is in real Lean's list `tests/fixtures/engine/fn_types.out`, `tests/engine_fn_types.rs`)";
const OPAQUE_3B: &str = "a hand-written parser of the dump's `opaque.tsv` that the engine implements since phase 3b (the Verso switches; `OPAQUE_IMPLEMENTED_3B` of the expectation of the gaps outside phase 3e, `tests/gold/engine.rs`)";
const TYPE_CONST: &str = "a type the evaluator of parser-typed definitions reads in a declaration's signature (task 4.5: `mkParserOfConstant`, Lean/Parser/Extension.lean:586-599; the scalar types of `GD.Walk`)";
const LOW_LEVEL: &str = "a constant of the parser-function level (`GD.Walk.lowLevelConsts` of the dump tool): a definition whose value mentions it is opaque to the evaluator of task 4.5";
const MAPPING_FIELD: &str = "a field name of `GD.Walk.isMappingType` (the dump tool's test of a mapping structure, the fields of `Mathlib.Tactic.Superscript.Mapping`)";
const GAP: &str = "the name of an engine gap (`EngineGap::name`) among the pinned counts of the engine pass (`tests/gold/engine.rs`): the label of a measurement, not a kind the code matches";

/// Every name literal of the scanned code, with what it is (sorted by the literal).
const KEYED: &[(&str, Is)] = &[
    ("Batteries.ExtendedBinder.extBinders", MathlibKind),
    ("Batteries.Tactic.Alias.alias", MathlibKind),
    ("Batteries.Tactic.Alias.aliasLR", MathlibKind),
    ("Init", Other("the module `Init` (module order)")),
    ("Lean.Doc.Parser.ifVerso", Other(OPAQUE_3B)),
    ("Lean.Doc.Parser.ifVersoModuleDocs", Other(OPAQUE_3B)),
    ("Lean.Doc.Parser.parseFailure", Kind),
    ("Lean.Doc.Parser.withoutVersoSyntax", Other(OPAQUE_3B)),
    ("Lean.Elab.Command.commandWith_weak_namespace__", MathlibKind),
    ("Lean.Html.Syntax.rawSymbol", Other(GAP)),
    ("Lean.Meta.Grind._root_.Lean.Parser.Command.registerGrindAttr", Kind),
    ("Lean.Meta.Simp._root_.Lean.Parser.Command.registerSimpAttr", Kind),
    ("Lean.Name", Other(TYPE_CONST)),
    (
        "Lean.Parser.Attr",
        Other("the namespace of the attribute parsers `register_grind_attr` declares (Lean/Meta/Tactic/Grind/RegisterCommand.lean:16)"),
    ),
    ("Lean.Parser.Attr.grindMod", Const),
    ("Lean.Parser.Attr.simple", Kind),
    ("Lean.Parser.CacheableParserContext", Other(LOW_LEVEL)),
    (
        "Lean.Parser.Category",
        Other("the prefix of category declaration names (Lean/Elab/Syntax.lean:319)"),
    ),
    ("Lean.Parser.Command.abbrev", Kind),
    ("Lean.Parser.Command.attribute", Kind),
    ("Lean.Parser.Command.axiom", Kind),
    ("Lean.Parser.Command.binderPredicate", Kind),
    ("Lean.Parser.Command.catBehaviorBoth", Kind),
    ("Lean.Parser.Command.classAbbrev", Kind),
    ("Lean.Parser.Command.classInductive", Kind),
    ("Lean.Parser.Command.coinductive", Kind),
    ("Lean.Parser.Command.commentBody", Kind),
    ("Lean.Parser.Command.contractDeclVal", Kind),
    ("Lean.Parser.Command.ctor", Kind),
    ("Lean.Parser.Command.declValEqns", Kind),
    ("Lean.Parser.Command.declValSimple", Kind),
    ("Lean.Parser.Command.declaration", Kind),
    ("Lean.Parser.Command.definition", Kind),
    ("Lean.Parser.Command.docComment", Kind),
    ("Lean.Parser.Command.elab", Kind),
    ("Lean.Parser.Command.elabTail", Kind),
    ("Lean.Parser.Command.elab_rules", Kind),
    ("Lean.Parser.Command.end", Kind),
    ("Lean.Parser.Command.export", Kind),
    ("Lean.Parser.Command.identPrec", Kind),
    ("Lean.Parser.Command.in", Kind),
    ("Lean.Parser.Command.inductive", Kind),
    ("Lean.Parser.Command.infix", Kind),
    ("Lean.Parser.Command.infixl", Kind),
    ("Lean.Parser.Command.infixr", Kind),
    ("Lean.Parser.Command.initialize", Kind),
    ("Lean.Parser.Command.instance", Kind),
    ("Lean.Parser.Command.macro", Kind),
    ("Lean.Parser.Command.macroArg", Kind),
    ("Lean.Parser.Command.macroTail", Kind),
    ("Lean.Parser.Command.macro_rules", Kind),
    ("Lean.Parser.Command.mixfix", Kind),
    ("Lean.Parser.Command.moduleDoc", Kind),
    ("Lean.Parser.Command.mutual", Kind),
    ("Lean.Parser.Command.namedName", Kind),
    ("Lean.Parser.Command.namedPrio", Kind),
    ("Lean.Parser.Command.namespace", Kind),
    ("Lean.Parser.Command.notation", Kind),
    ("Lean.Parser.Command.opaque", Kind),
    ("Lean.Parser.Command.open", Kind),
    ("Lean.Parser.Command.openHiding", Kind),
    ("Lean.Parser.Command.openOnly", Kind),
    ("Lean.Parser.Command.openRenaming", Kind),
    ("Lean.Parser.Command.openRenamingItem", Kind),
    ("Lean.Parser.Command.openScoped", Kind),
    ("Lean.Parser.Command.openSimple", Kind),
    ("Lean.Parser.Command.partial", Kind),
    ("Lean.Parser.Command.postfix", Kind),
    ("Lean.Parser.Command.prefix", Kind),
    ("Lean.Parser.Command.private", Kind),
    ("Lean.Parser.Command.section", Kind),
    ("Lean.Parser.Command.sectionHeader", Kind),
    ("Lean.Parser.Command.set_option", Kind),
    ("Lean.Parser.Command.structCtor", Kind),
    ("Lean.Parser.Command.structExplicitBinder", Kind),
    ("Lean.Parser.Command.structFields", Kind),
    ("Lean.Parser.Command.structImplicitBinder", Kind),
    ("Lean.Parser.Command.structInstBinder", Kind),
    ("Lean.Parser.Command.structSimpleBinder", Kind),
    ("Lean.Parser.Command.structure", Kind),
    ("Lean.Parser.Command.syntax", Kind),
    ("Lean.Parser.Command.syntaxAbbrev", Kind),
    ("Lean.Parser.Command.syntaxCat", Kind),
    ("Lean.Parser.Command.theorem", Kind),
    ("Lean.Parser.Command.variable", Kind),
    ("Lean.Parser.Command.versoCommentBody", Kind),
    ("Lean.Parser.Command.whereStructInst", Kind),
    ("Lean.Parser.Command.withWeakNamespace", Kind),
    ("Lean.Parser.FirstTokens", Other(LOW_LEVEL)),
    ("Lean.Parser.InputContext", Other(LOW_LEVEL)),
    ("Lean.Parser.Module.header", Kind),
    ("Lean.Parser.Module.import", Kind),
    ("Lean.Parser.Parser", Other(TYPE_CONST)),
    ("Lean.Parser.Parser.mk", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserContext", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserContextCore", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserFn", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserInfo", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserModuleContext", Other(LOW_LEVEL)),
    ("Lean.Parser.ParserState", Other(LOW_LEVEL)),
    ("Lean.Parser.Syntax.addPrec", Kind),
    ("Lean.Parser.Syntax.addPrio", Kind),
    ("Lean.Parser.Syntax.atom", Kind),
    ("Lean.Parser.Syntax.binary", Kind),
    ("Lean.Parser.Syntax.cat", Kind),
    ("Lean.Parser.Syntax.nonReserved", Kind),
    ("Lean.Parser.Syntax.paren", Kind),
    ("Lean.Parser.Syntax.sepBy", Kind),
    ("Lean.Parser.Syntax.sepBy1", Kind),
    ("Lean.Parser.Syntax.subPrec", Kind),
    ("Lean.Parser.Syntax.subPrio", Kind),
    ("Lean.Parser.Syntax.unary", Kind),
    ("Lean.Parser.Syntax.unicodeAtom", Kind),
    ("Lean.Parser.Tactic.exact", Kind),
    ("Lean.Parser.Tactic.set_option", Kind),
    ("Lean.Parser.Tactic.tacticSeq", Kind),
    ("Lean.Parser.Tactic.tacticSeq1Indented", Kind),
    ("Lean.Parser.Term.anonymousCtor", Kind),
    ("Lean.Parser.Term.app", Kind),
    ("Lean.Parser.Term.arrow", Kind),
    ("Lean.Parser.Term.attrInstance", Kind),
    ("Lean.Parser.Term.attrKind", Kind),
    ("Lean.Parser.Term.attributes", Kind),
    ("Lean.Parser.Term.basicFun", Kind),
    ("Lean.Parser.Term.binderDefault", Kind),
    ("Lean.Parser.Term.binderTactic", Kind),
    ("Lean.Parser.Term.byTactic", Kind),
    ("Lean.Parser.Term.byTactic'", Kind),
    ("Lean.Parser.Term.declName", Kind),
    ("Lean.Parser.Term.depArrow", Kind),
    ("Lean.Parser.Term.doExpr", Kind),
    ("Lean.Parser.Term.doSeqBracketed", Kind),
    ("Lean.Parser.Term.doSeqIndent", Kind),
    ("Lean.Parser.Term.doSeqItem", Kind),
    ("Lean.Parser.Term.dotIdent", Kind),
    ("Lean.Parser.Term.doubleQuotedName", Kind),
    ("Lean.Parser.Term.dynamicQuot", Kind),
    ("Lean.Parser.Term.ellipsis", Kind),
    ("Lean.Parser.Term.explicitBinder", Kind),
    ("Lean.Parser.Term.falseVal", Kind),
    ("Lean.Parser.Term.fun", Kind),
    ("Lean.Parser.Term.hole", Kind),
    ("Lean.Parser.Term.hygienicLParen", Kind),
    ("Lean.Parser.Term.implicitBinder", Kind),
    ("Lean.Parser.Term.instBinder", Kind),
    ("Lean.Parser.Term.isIdent", Other(NATIVE_FN)),
    ("Lean.Parser.Term.isIdentOrDotIdentOrProj", Other(NATIVE_FN)),
    ("Lean.Parser.Term.leading_parser", Kind),
    ("Lean.Parser.Term.let", Kind),
    ("Lean.Parser.Term.letIdDecl", Kind),
    ("Lean.Parser.Term.local", Kind),
    ("Lean.Parser.Term.matchAltExpr", Const),
    ("Lean.Parser.Term.namedArgument", Kind),
    ("Lean.Parser.Term.paren", Kind),
    ("Lean.Parser.Term.proj", Kind),
    ("Lean.Parser.Term.prop", Kind),
    ("Lean.Parser.Term.quot", Kind),
    ("Lean.Parser.Term.quotedName", Kind),
    ("Lean.Parser.Term.scoped", Kind),
    ("Lean.Parser.Term.set_option", Kind),
    ("Lean.Parser.Term.sort", Kind),
    ("Lean.Parser.Term.strictImplicitBinder", Kind),
    ("Lean.Parser.Term.structInst", Kind),
    ("Lean.Parser.Term.trailing_parser", Kind),
    ("Lean.Parser.Term.trueVal", Kind),
    ("Lean.Parser.Term.type", Kind),
    ("Lean.Parser.Term.typeAscription", Kind),
    ("Lean.Parser.TokenTable", Other(LOW_LEVEL)),
    ("Lean.Parser.TrailingParser", Other(TYPE_CONST)),
    ("Lean.Parser.andthen", Other(DECL_NAME)),
    ("Lean.Parser.antiquotExpr", Other(DECL_NAME)),
    ("Lean.Parser.atomicFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.categoryParser", Other(DECL_NAME)),
    ("Lean.Parser.interpolatedStrNoAntiquot", Other(GAP)),
    ("Lean.Parser.leadingNode", Other(DECL_NAME)),
    ("Lean.Parser.lookaheadFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.many1Fn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyAux", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyAux._unsafe_rec", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.mkAntiquot", Other(DECL_NAME)),
    ("Lean.Parser.mkCategoryAntiquotParser", Other(DECL_NAME)),
    ("Lean.Parser.node", Other(DECL_NAME)),
    ("Lean.Parser.nodeWithAntiquot", Other(DECL_NAME)),
    ("Lean.Parser.nonReservedSymbol", Other(DECL_NAME)),
    ("Lean.Parser.optionalFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.orelse", Other(DECL_NAME)),
    ("Lean.Parser.parserOfStack", Other(GAP)),
    ("Lean.Parser.precedence", Kind),
    ("Lean.Parser.sepBy", Other(DECL_NAME)),
    ("Lean.Parser.sepBy1", Other(DECL_NAME)),
    ("Lean.Parser.symbol", Other(DECL_NAME)),
    ("Lean.Parser.trailingNode", Other(DECL_NAME)),
    ("Lean.Parser.unicodeSymbol", Other(DECL_NAME)),
    ("Lean.Parser.withAntiquot", Other(DECL_NAME)),
    ("Lean.Parser.withCache", Other(DECL_NAME)),
    ("Lean.Parser.withOpenDeclFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.withOpenFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.withResetCacheFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.withSetOptionFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.withSetOptionValueFn", Other(PARSER_FN_MAP)),
    ("Lean.ParserDescr", Other(TYPE_CONST)),
    ("Lean.SyntaxNodeKind", Other(TYPE_CONST)),
    ("Lean.TrailingParserDescr", Other(TYPE_CONST)),
    ("Lean._root_.Lean.Parser.Command.registerLabelAttr", Kind),
    ("Lean.deprecated", Kind),
    ("Lean.guardMsgsCmd", Kind),
    ("Lean.«termRegister_parser_alias(Kind:=_)______»", Kind),
    ("Mathlib.CrossRef.dlmfIdNoAntiquot", Other(GAP)),
    ("Mathlib.CrossRef.lmfdbIdNoAntiquot", Other(GAP)),
    ("Mathlib.CrossRef.oeisIdNoAntiquot", Other(GAP)),
    ("Mathlib.CrossRef.pibaseIdNoAntiquot", Other(GAP)),
    ("Mathlib.CrossRef.stacksTagNoAntiquot", Other(GAP)),
    ("Mathlib.CrossRef.wikidataIdNoAntiquot", Other(GAP)),
    ("Mathlib.Notation3.bindersItem", MathlibKind),
    ("Mathlib.Notation3.foldAction", MathlibKind),
    ("Mathlib.Notation3.identOptScoped", MathlibKind),
    ("Mathlib.Notation3.notation3", MathlibKind),
    ("Mathlib.Notation3.notation3Item", MathlibKind),
    ("Mathlib.Tactic.Superscript.scriptParser", Other(GAP)),
    ("Mathlib.Tactic.namePolyVarsOver", MathlibKind),
    ("Mathlib.Tactic.namePowerVarsOver", MathlibKind),
    ("Mathlib.Tactic.scopedNS", MathlibKind),
    (
        "ProofWidgets.Jsx.jsxText",
        Built("ProofWidgets/Data/Html/Jsx.lean:40-45 `jsxText`: the node its function builds (`mkNodeToken`); its information has only the antiquotation kind"),
    ),
    (
        "_internal",
        Other("the macro-scope module of the name `elabArrow` gives the binder of `A → B` (Lean/Elab/Binders.lean:302, `addMacroScope `_internal `a reservedMacroScope`); GK-5"),
    ),
    (
        "_private",
        Other("the first component of private names (Lean/Modifiers.lean `privateHeader`)"),
    ),
    (
        "_root_",
        Other("the root-namespace marker of identifiers (Lean/ResolveName.lean)"),
    ),
    (
        "a",
        Other("the base name `elabArrow` gives the binder of `A → B` (Lean/Elab/Binders.lean:302); GK-5"),
    ),
    ("andthen", Alias),
    (
        "antiquot",
        Built("Lean/Parser/Basic.lean:1862 `mkAntiquot`: kind ++ `antiquot`"),
    ),
    (
        "antiquotName",
        Built("Lean/Parser/Basic.lean:1863 `mkAntiquot`"),
    ),
    (
        "antiquotNestedExpr",
        Built("Lean/Parser/Basic.lean:1813 `antiquotNestedExpr`"),
    ),
    (
        "antiquot_scope",
        Built("Lean/Parser/Basic.lean:1906 `mkAntiquotSplice`: kind ++ `antiquot_scope`"),
    ),
    (
        "antiquot_suffix_splice",
        Built("Lean/Parser/Basic.lean:1919 `withAntiquotSuffixSpliceFn`"),
    ),
    (
        "atom",
        Other("a label of the gold driver for atoms (`Syntax.getKind` of an atom is its text)"),
    ),
    (
        "binders",
        Other("an identifier of Mathlib's `notation3` expansion (Mathlib/Util/Notation3.lean)"),
    ),
    ("char", Builtin),
    ("choice", Builtin),
    ("command", Category),
    ("commandUnsuppress_compilationIn_", MathlibKind),
    ("doc.verso", Other(OPTION)),
    (
        "extBinders",
        Other("an identifier of Mathlib's `notation3` expansion (Mathlib/Util/Notation3.lean)"),
    ),
    ("fieldIdx", Builtin),
    ("group", Builtin),
    ("hexnum", Builtin),
    ("hygieneInfo", Builtin),
    ("ident", Builtin),
    (
        "ident.antiquot",
        Built("Lean/Parser/Basic.lean:1862 `mkAntiquot` for `ident`"),
    ),
    (
        "inherit_doc",
        Other("an attribute name (Lean/Elab/Notation.lean, `mkSimpleDelab`'s doc attribute)"),
    ),
    ("interpolatedStrKind", Builtin),
    ("interpolatedStrLitKind", Builtin),
    ("lemma", MathlibKind),
    ("many", Alias),
    ("maxSynthPendingDepth", Other(OPTION)),
    ("missing", Builtin),
    (
        "mk",
        Other("the default constructor name of a structure (Lean/Elab/Structure.lean)"),
    ),
    ("name", Builtin),
    ("null", Builtin),
    ("num", Builtin),
    ("optional", Alias),
    ("orelse", Alias),
    ("prec(_)", Kind),
    ("precArg", Kind),
    ("precLead", Kind),
    ("precMax", Kind),
    ("precMin", Kind),
    ("precMin1", Kind),
    ("prio(_)", Kind),
    ("prioDefault", Kind),
    ("prioHigh", Kind),
    ("prioLow", Kind),
    ("prioMid", Kind),
    (
        "pseudo",
        Built("Lean/Parser/Basic.lean:1862 `mkAntiquot`: kind ++ `pseudo` ++ `antiquot`"),
    ),
    (
        "pseudo.antiquot",
        Built("Lean/Parser/Basic.lean:1862 `mkAntiquot` with an anonymous kind"),
    ),
    (
        "quot",
        Built("Lean/Elab/Syntax.lean:297 `elabDeclareSyntaxCat`: catName ++ `quot`"),
    ),
    ("scientific", Builtin),
    (
        "sepBy",
        Built("Lean/Parser/Extra.lean:209 `withAntiquotSpliceAndSuffix `sepBy`"),
    ),
    (
        "seval",
        Other("an attribute name of `simpAttrNameToSimprocAttrName` (Lean/Meta/Tactic/Simp/Simproc.lean:423)"),
    ),
    (
        "sevalprocAttr",
        Other("the simproc attribute name of `seval` (Lean/Meta/Tactic/Simp/Simproc.lean:425)"),
    ),
    (
        "simp",
        Other("an attribute name of `simpAttrNameToSimprocAttrName` (Lean/Meta/Tactic/Simp/Simproc.lean:423)"),
    ),
    (
        "simprocAttr",
        Other("the simproc attribute name of `simp` (Lean/Meta/Tactic/Simp/Simproc.lean:424)"),
    ),
    ("str", Builtin),
    ("stx", Category),
    ("stx!_", Kind),
    ("stx_*", Kind),
    ("stx_+", Kind),
    ("stx_,*", Kind),
    ("stx_,*,?", Kind),
    ("stx_,+", Kind),
    ("stx_,+,?", Kind),
    ("stx_<|>_", Kind),
    ("stx_?", Kind),
    (
        "syntax",
        Other("the category name `categoryParserFnImpl` reads as `stx` (Lean/Parser/Extension.lean:493)"),
    ),
    ("tactic", Category),
    ("term", Category),
    ("toNormal", Other(MAPPING_FIELD)),
    ("toSpecial", Other(MAPPING_FIELD)),
    (
        "token",
        Built("Lean/Elab/Syntax.lean:194 `Name.str `token sym` (kind of a non-reserved atom)"),
    ),
    (
        "token_antiquot",
        Built("Lean/Parser/Basic.lean:1824 `tokenWithAntiquot`"),
    ),
    ("w8e.kind", Other(OPTION)),
];

/// The entries of [`KEYED`] (the scan of the code at W9 instrument 2: 196 at K2, 204 after the
/// gap names of the engine pass's pins, K1; 219 in phase 3d: the 12 ids of the ports of the
/// `ParserFn → ParserFn` constants, `src/engine/fnmap.rs`, the 3 Verso switches of the
/// expectation of the gaps outside phase 3e, `tests/gold/engine.rs`; 221 after the first run of
/// phase 3d: the gap names `lmfdbIdNoAntiquot` and `pibaseIdNoAntiquot` the dynamic quotations
/// reach, pinned there; with the evaluator of parser-typed definitions, task 4.5,
/// `src/command/pdef/`: 76 more, 297 at the merge of the two tracks; 298 with the W9
/// gatekeeper's fix GK-2, `Lean.Parser.antiquotExpr` evaluated from its record by
/// `src/engine/toolchain.rs`).
const KEYED_COUNT: usize = 300;

/// The files whose qualified string literals are declaration names (see the module doc).
const TABLE_FILES: [&str; 4] = [
    "src/grammar/natives.rs",
    "src/grammar/natives_toml.rs",
    "src/engine/table.rs",
    "src/engine/algebra.rs",
];

/// The roots of the names read in any string literal.
const QUALIFIED: [&str; 11] = [
    "Lean.",
    "Mathlib.",
    "Batteries.",
    "Std.",
    "Lake.",
    "Aesop.",
    "Qq.",
    "ProofWidgets.",
    "LeanSearchClient.",
    "Plausible.",
    "ImportGraph.",
];

const CONSTRUCTORS: [&str; 3] = ["Name::dotted(", "Name::mk_simple(", "Name::from_display("];

// ------------------------------------------------------------------------------------ the scan

/// The text without `#[cfg(test)]` items: an item whose line ends with `{` up to its matching
/// brace, any other item (a `mod tests;` line) as one line.
fn strip_test_items(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut j = 0;
    while j < lines.len() {
        if !lines[j].trim_start().starts_with("#[cfg(test)]") {
            out.push(lines[j]);
            j += 1;
            continue;
        }
        let mut k = j + 1;
        while k < lines.len() && lines[k].trim_start().starts_with("#[") {
            k += 1;
        }
        let item = lines.get(k).copied().unwrap_or_default();
        if !item.trim_end().ends_with('{') {
            j = k + 1;
            continue;
        }
        let mut depth: i64 = 0;
        while k < lines.len() {
            depth += lines[k].matches('{').count() as i64 - lines[k].matches('}').count() as i64;
            k += 1;
            if depth <= 0 {
                break;
            }
        }
        j = k;
    }
    out.join("\n")
}

/// The text without lines that are comments.
fn strip_comment_lines(text: &str) -> String {
    text.split('\n')
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The content of the string literal at the start of `rest` (after white space), escapes kept.
fn literal_at(rest: &str) -> Option<&str> {
    let rest = rest.trim_start().strip_prefix('"')?;
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(&rest[..i]),
            _ => escaped = false,
        }
    }
    None
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A qualified name literal: one of [`QUALIFIED`] then letters, digits and `_.«»!?'`.
fn is_qualified_name(content: &str) -> bool {
    QUALIFIED.iter().any(|q| content.starts_with(q))
        && content
            .chars()
            .all(|c| is_ident_char(c) || matches!(c, '.' | '«' | '»' | '!' | '?' | '\''))
}

/// The helpers `|s: &str| Name::dotted(&format!("<prefix>.{s}"))` (or `fn h(s: &str) -> Name`
/// with that body) of a text: helper name and prefix.
fn helpers(text: &str) -> Vec<(String, String)> {
    let marker = "Name::dotted(&format!(";
    let mut out = Vec::new();
    for (at, _) in text.match_indices(marker) {
        let Some(format) = literal_at(&text[at + marker.len()..]) else {
            continue;
        };
        let Some((prefix, hole)) = format.rsplit_once(".{") else {
            continue;
        };
        if !hole.ends_with('}') {
            continue;
        }
        let before = &text[..at];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let line = &before[line_start..];
        let name = if let Some(rest) = line.trim_start().strip_prefix("let ") {
            rest.split(|c: char| !is_ident_char(c)).next()
        } else {
            before
                .rfind("fn ")
                .filter(|&i| at - i < 120)
                .and_then(|i| before[i + 3..].split(|c: char| !is_ident_char(c)).next())
        };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            out.push((name.to_owned(), prefix.to_owned()));
        }
    }
    out
}

/// The name literals of one file (`rel`: its path below the crate, `/`-separated).
fn scan_text(rel: &str, text: &str, out: &mut BTreeMap<String, BTreeSet<String>>) {
    let mut add = |name: &str| {
        out.entry(name.to_owned())
            .or_default()
            .insert(rel.to_owned());
    };
    // `builtin_kind!(/// doc …\n name, "text")`, read before comments are dropped.
    for (at, _) in text.match_indices("builtin_kind!(") {
        let mut rest = &text[at + "builtin_kind!(".len()..];
        loop {
            let trimmed = rest.trim_start();
            if trimmed.starts_with("///") {
                rest = trimmed.split_once('\n').map_or("", |(_, r)| r);
            } else {
                rest = trimmed;
                break;
            }
        }
        if let Some((_, after)) = rest.split_once(',') {
            if let Some(name) = literal_at(after) {
                add(name);
            }
        }
    }
    let code = if rel.starts_with("src/") {
        strip_comment_lines(&strip_test_items(text))
    } else {
        strip_comment_lines(text)
    };
    for ctor in CONSTRUCTORS {
        for (at, _) in code.match_indices(ctor) {
            if let Some(name) = literal_at(&code[at + ctor.len()..]) {
                add(name);
            }
        }
    }
    if TABLE_FILES.contains(&rel) {
        return;
    }
    let mut i = 0;
    while let Some(off) = code[i..].find('"') {
        let start = i + off;
        let body = &code[start + 1..];
        match body.find('"') {
            Some(end) if is_qualified_name(&body[..end]) => {
                add(&body[..end]);
                i = start + 1 + end + 1;
            }
            _ => i = start + 1,
        }
    }
    for (helper, prefix) in helpers(&code) {
        let call = format!("{helper}(");
        for (at, _) in code.match_indices(&call) {
            let preceded = code[..at].chars().next_back().is_some_and(is_ident_char);
            if preceded {
                continue;
            }
            let rest = &code[at + call.len()..];
            if let Some(arg) = literal_at(rest) {
                let after = rest.trim_start()[arg.len() + 2..].trim_start();
                if after.starts_with(')') {
                    add(&format!("{prefix}.{arg}"));
                }
            }
        }
    }
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .map(|e| e.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// The scan of `src/` (without `tests.rs` / `*_tests.rs` files and test modules) and
/// `tests/gold/`: literal → files.
fn scan_crate() -> BTreeMap<String, BTreeSet<String>> {
    let root = crate_dir();
    let mut out = BTreeMap::new();
    for base in ["src", "tests/gold"] {
        let mut files = Vec::new();
        rust_files(&root.join(base), &mut files);
        for path in files {
            let rel = path
                .strip_prefix(&root)
                .expect("below the crate")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned());
            let file = file.unwrap_or_default();
            if base == "src" && (file == "tests.rs" || file.ends_with("_tests.rs")) {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            scan_text(&rel, &text, &mut out);
        }
    }
    out
}

/// The difference between a scan and a classification: (found but not listed, listed but not
/// found).
fn unclassified(
    scan: &BTreeMap<String, BTreeSet<String>>,
    keyed: &[(&str, Is)],
) -> (Vec<String>, Vec<String>) {
    let listed: BTreeSet<&str> = keyed.iter().map(|(k, _)| *k).collect();
    let new = scan
        .keys()
        .filter(|k| !listed.contains(k.as_str()))
        .map(|k| {
            format!(
                "{k} ({})",
                scan[k].iter().cloned().collect::<Vec<_>>().join(", ")
            )
        })
        .collect();
    let stale = listed
        .iter()
        .filter(|k| !scan.contains_key(**k))
        .map(|k| (*k).to_owned())
        .collect();
    (new, stale)
}

#[test]
fn every_name_literal_is_classified() {
    let scan = scan_crate();
    let (new, stale) = unclassified(&scan, KEYED);
    assert!(
        new.is_empty() && stale.is_empty(),
        "literals not classified in KEYED: {new:#?}\nKEYED entries the scan no longer finds: {stale:#?}"
    );
    let distinct: BTreeSet<&str> = KEYED.iter().map(|(k, _)| *k).collect();
    assert_eq!(distinct.len(), KEYED.len(), "a literal listed twice");
    assert_eq!(KEYED.len(), KEYED_COUNT, "the classified literals");
    let sorted: Vec<&str> = KEYED.iter().map(|(k, _)| *k).collect();
    let mut by_name = sorted.clone();
    by_name.sort_unstable();
    assert_eq!(sorted, by_name, "KEYED is sorted by the literal");
}

// ---------------------------------------------------------------------------------- the checks

/// The kinds collected by the parser constants of a layer, compiled with the information
/// algebra over `compiler`; the names of the constants that do not compile.
fn collected_kinds(
    layer: &GrammarLayer,
    compiler: &Arc<Compiler<InfoAlgebra, Arc<oxilean_syntax::grammar::Grammar>>>,
) -> (KindSet, usize, Vec<String>) {
    let mut kinds = KindSet::new();
    let mut evaluated = 0;
    let mut failed = Vec::new();
    for record in layer.consts() {
        match compiler
            .eval_const(&record.name)
            .and_then(|v| v.into_parser())
        {
            Ok(info) => {
                info.collect_kinds_into(&mut kinds);
                evaluated += 1;
            }
            Err(e) => failed.push(format!("{}: {e}", record.name)),
        }
    }
    (kinds, evaluated, failed)
}

/// The toolchain's parser constants that compile (`core.consts.jsonl`: 620 `Parser`, 11
/// `TrailingParser`, 1,006 `ParserDescr`, 138 `TrailingParserDescr`).
const CORE_CONSTANTS: usize = 1_775;

/// What the toolchain layer has: collected kinds, parser constants, categories, aliases.
struct Toolchain {
    kinds: KindSet,
    consts: BTreeSet<Name>,
    categories: BTreeSet<Name>,
    aliases: BTreeSet<Name>,
}

fn toolchain() -> Toolchain {
    let layer = embedded::core_layer().expect("the shipped grammar loads");
    let grammar = Arc::new(embedded::core_grammar().expect("the shipped grammar loads"));
    let compiler = Arc::new(Compiler::new(InfoAlgebra, grammar));
    let (kinds, evaluated, failed) = collected_kinds(&layer, &compiler);
    assert!(
        failed.is_empty(),
        "constants that do not compile: {failed:#?}"
    );
    assert_eq!(
        evaluated, CORE_CONSTANTS,
        "the toolchain's parser constants"
    );
    Toolchain {
        kinds,
        consts: layer.consts().map(|c| c.name.clone()).collect(),
        categories: layer.categories().map(|c| c.name.clone()).collect(),
        aliases: layer.aliases().map(|a| a.alias.clone()).collect(),
    }
}

/// The values `tests/fixtures/keyed_builtin_kinds.out` records (real Lean).
fn lean_builtin_kinds() -> BTreeSet<String> {
    include_str!("fixtures/keyed_builtin_kinds.out")
        .lines()
        .filter_map(|l| l.split_once(' ').map(|(_, v)| v.to_owned()))
        .collect()
}

/// The name a literal stands for: an escaped literal (`«…»`, which the code passes to
/// `Name::from_display`) read as Lean prints names, any other split at its dots.
fn literal_name(literal: &str) -> Name {
    if literal.contains('«') {
        Name::from_display(literal).unwrap_or_else(|e| panic!("{literal}: {e:?}"))
    } else {
        Name::dotted(literal)
    }
}

/// The problems of a classification against the toolchain: `<class> <literal>`.
fn toolchain_problems(keyed: &[(&str, Is)], tc: &Toolchain) -> BTreeSet<String> {
    let builtin = lean_builtin_kinds();
    let mut problems = BTreeSet::new();
    for (literal, is) in keyed {
        let name = literal_name(literal);
        let ok = match is {
            Kind => tc.kinds.contains(&name),
            MathlibKind => !tc.kinds.contains(&name),
            Builtin => builtin.contains(*literal),
            Const => tc.consts.contains(&name),
            Category => tc.categories.contains(&name),
            Alias => tc.aliases.contains(&name),
            Built(_) | Other(_) => true,
        };
        if !ok {
            problems.insert(format!("{is:?} {literal}"));
        }
    }
    problems
}

#[test]
fn keyed_names_exist_in_the_toolchain_grammar() {
    let tc = toolchain();
    let problems = toolchain_problems(KEYED, &tc);
    assert!(
        problems.is_empty(),
        "names the toolchain does not have as classified: {problems:#?}"
    );
    let builtin: BTreeSet<String> = KEYED
        .iter()
        .filter(|(_, is)| *is == Builtin)
        .map(|(k, _)| (*k).to_owned())
        .collect();
    assert_eq!(
        builtin,
        lean_builtin_kinds(),
        "the builtin kinds keyed are those the fixture prints"
    );
}

/// FAULT: a renamed toolchain kind and a toolchain kind filed as Mathlib's are reported as
/// exactly those.
#[test]
fn keyed_names_fault_renamed_and_misfiled_kinds_are_reported() {
    let tc = toolchain();
    let mut planted: Vec<(&str, Is)> = KEYED.to_vec();
    for entry in &mut planted {
        if entry.0 == "Lean.Parser.Command.withWeakNamespace" {
            entry.0 = "Lean.Parser.Command.withWeakNamespaceRenamed";
        }
        if entry.0 == "Lean.Parser.Command.openSimple" {
            entry.1 = MathlibKind;
        }
        if entry.0 == "stx" {
            entry.1 = Alias;
        }
    }
    let problems = toolchain_problems(&planted, &tc);
    let want: BTreeSet<String> = [
        "Kind Lean.Parser.Command.withWeakNamespaceRenamed",
        "MathlibKind Lean.Parser.Command.openSimple",
        "Alias stx",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(problems, want);
}

/// FAULT: literals a planted source introduces through each scanned form are reported as
/// exactly those; test modules and comments are not read.
#[test]
fn keyed_names_fault_unlisted_literals_are_reported() {
    let planted = r#"
use crate::name::Name;
fn kinds() -> Vec<Name> {
    let c = |s: &str| Name::dotted(&format!("Lean.Parser.Command.{s}"));
    vec![
        Name::dotted("Lean.Parser.Command.plantedOne"),
        Name::mk_simple("plantedTwo"),
        c("plantedThree"),
        c("namespace"),
    ]
}
const LIST: [&str; 1] = ["Mathlib.Tactic.plantedFour"];
// Name::dotted("Lean.Parser.Command.inAComment")
#[cfg(test)]
mod tests {
    fn f() { let _ = Name::dotted("Lean.Parser.Command.inATest"); }
}
"#;
    let mut scan = scan_crate();
    scan_text("src/planted.rs", planted, &mut scan);
    let (new, stale) = unclassified(&scan, KEYED);
    assert!(stale.is_empty(), "{stale:#?}");
    assert_eq!(
        new,
        [
            "Lean.Parser.Command.plantedOne (src/planted.rs)",
            "Lean.Parser.Command.plantedThree (src/planted.rs)",
            "Mathlib.Tactic.plantedFour (src/planted.rs)",
            "plantedTwo (src/planted.rs)",
        ]
    );
}

/// Real Lean prints the builtin kinds of `tests/fixtures/keyed_builtin_kinds.lean` as recorded
/// (skipped without `OXILEAN_LEAN_BIN`; about 8 s).
#[test]
fn builtin_kinds_fixture_is_what_real_lean_prints() {
    let Some(out) = common::run_lean_on_fixture("keyed_builtin_kinds.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    assert_eq!(out, include_str!("fixtures/keyed_builtin_kinds.out"));
}

// ------------------------------------------------------------------------ the Mathlib layer

/// The Mathlib layer's parser constants (`mathlib.consts.jsonl` of the v2 dump: 41 `Parser`,
/// 1,968 `ParserDescr`, 693 `TrailingParserDescr`).
const MATHLIB_CONSTANTS: usize = 2_702;

fn load_layer(root: &Path, env: &str, kind: LayerKind) -> GrammarLayer {
    let read = |file: &str| {
        let path = root.join(file);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
    };
    let mut layer = GrammarLayer::parse(kind, &read(&format!("{env}.jsonl")))
        .unwrap_or_else(|e| panic!("{env}.jsonl: {e}"));
    for side in ["aliases", "mappings", "consts"] {
        layer
            .add_text(&read(&format!("{env}.{side}.jsonl")))
            .unwrap_or_else(|e| panic!("{env}.{side}.jsonl: {e}"));
    }
    layer
}

#[test]
#[ignore = "needs OXILEAN_GRAMMAR_ROOT (the v2 dump with Mathlib's layer)"]
fn keyed_mathlib_kinds_exist_in_the_mathlib_grammar() {
    let root = PathBuf::from(common::required_var("OXILEAN_GRAMMAR_ROOT"));
    let core = Arc::new(load_layer(&root, "core", LayerKind::Core));
    let mathlib = Arc::new(load_layer(&root, "mathlib", LayerKind::Mathlib));
    let mut grammar = oxilean_syntax::grammar::Grammar::new();
    grammar.push_shared(core);
    grammar.push_shared(mathlib.clone());
    let compiler = Arc::new(Compiler::new(InfoAlgebra, Arc::new(grammar)));
    let (kinds, evaluated, failed) = collected_kinds(&mathlib, &compiler);
    assert!(
        failed.is_empty(),
        "constants that do not compile: {failed:#?}"
    );
    assert_eq!(
        evaluated, MATHLIB_CONSTANTS,
        "the Mathlib layer's parser constants"
    );
    let missing: Vec<&str> = KEYED
        .iter()
        .filter(|(k, is)| *is == MathlibKind && !kinds.contains(&literal_name(k)))
        .map(|(k, _)| *k)
        .collect();
    assert!(
        missing.is_empty(),
        "Mathlib kinds no constant collects: {missing:#?}"
    );
    // FAULT: a renamed Mathlib kind is reported as exactly that one.
    let renamed = Name::dotted("Mathlib.Tactic.scopedNSRenamed");
    assert!(!kinds.contains(&renamed));
    assert!(kinds.contains(&Name::dotted("Mathlib.Tactic.scopedNS")));
}
