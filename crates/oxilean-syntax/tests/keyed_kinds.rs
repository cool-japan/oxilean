//! **Every name the crate keys syntax on exists where it says** (W9 instrument 2, K2).
//!
//! The context tracker once keyed `with_weak_namespace` on one kind only; the class of defect is
//! a name in the code that the grammar does not produce (a renamed or misspelt kind silently never
//! matches). This test closes the class for all code of `src/` (test modules excluded) and of the
//! gold driver `tests/gold/`:
//!
//! 1. **The scan** ([`scan_crate`]) reads every name literal of that code: the argument of
//!    `Name::dotted`, `Name::mk_simple`, `Name::from_display` and of `builtin_kind!`, every string
//!    literal that is a qualified name with one of the prefixes of [`QUALIFIED`] (Lean, Mathlib,
//!    the packages, and `Pure.` / `Bool.` for the `Init` constants the macro code names), and
//!    every call of a helper `|s: &str| Name::dotted(&format!("<prefix>.{s}"))` (the
//!    literal with its prefix). The tables of native parsers and functions
//!    (`src/grammar/natives.rs`, `src/engine/table.rs`, `src/engine/algebra.rs`) key on
//!    declaration names, not kinds, and are gated against the dump by `tests/grammar_natives.rs`
//!    and the engine's table tests: only their `Name::…` literals are read. The same holds for the
//!    declaration names of the registry's family modules (`src/native/<family>/`: the names in
//!    `primitive(…)`, `opaque(…)` and a function map's `id:`), which are not read; the rest of
//!    those modules is.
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
const MACRO_FN: &str = "a function of the closed set of antiquotation terms of command macros (`src/command/macro_eval.rs`, step S4b: `mkIdent`, `Init/Meta/Defs.lean:781`; `Quote.quote`, :1420-1426): the constant an identifier of the term must resolve to (`resolveGlobalName` in the scope of the `macro` command) for the port's evaluation of that function to apply; not a node kind";
const MACRO_FN_FAULT: &str = "the namespace the planted fault `FrontendFault::MacroTermsUnscoped` prefixes to an unresolved identifier of an antiquotation term (`src/frontend/driver/`): not a node kind";
const TOOLCHAIN_DEF: &str = "a `def` record of the toolchain with parameters that a native evaluates by name, applied to scalar arguments, through the environment of the run (`engine::toolchain::ToolchainApp`, decision N4.2 point 4; `Lean/Data/Html/Syntax.lean:530`: `(interpMany <|> interp).fn`, defs `:181-186`): not a `consts` record, so not `Const`";
const HELPER: &str = "the name of a helper of the native registry (`native::registry::HelperDef::name`): a Lean function an oracle case names that is no constant of the grammar data (`Mathlib/Util/Superscript.lean:50`, `def mkMapping`; family `script`, `src/native/script/mod.rs`), evaluated by the case language only: not a node kind";
const VERSO_TYPE: &str = "a Lean structure or inductive type of `Lean/DocString/Parser.lean` (`InlineCtxt` :1054, `BlockCtxt` :1407, `ListStyle` :1398, `OrderedListType` :609, `UnorderedListType` :632) that the family `verso` names in the error of a helper argument of the wrong form (`src/native/verso/contexts.rs`, `helper_defs.rs`): not a node kind";
const CMD_MACRO: &str = "the declaration of a toolchain macro entry of `data/core.cmdkinds.jsonl` (`expandMacroImpl?` tries the entries of a kind newest first, each under `withFreshMacroScope`; step S4d counts the entries tried up to the one that expands: `Lean/Elab/BuiltinCommand.lean:555`, `Lean/Elab/Declaration.lean:149`): not a node kind";
const INIT_CONST: &str = "a constant of `Init/Prelude.lean` (`Bool.true` / `Bool.false`, `inductive Bool`) that the elaborator of parser descriptions (`src/command/pdef/elab.rs`) names: not a node kind (step S4f, finding B6)";
const INIT_FN: &str = "a toolchain function of the closed set of initializer calls (`src/frontend/initializers.rs`, `CLOSED`, step S4f entry 1 (d)): the constant an identifier of an `initialize` block must resolve to for the call to count as registering nothing the driver's state holds; not a node kind";
const INIT_SLOT_TYPE: &str = "the toolchain type of a data parameter of a closed-set registration (`src/frontend/initializers.rs`, `Slot::Data`, step S4h: `applicationTime : AttributeApplicationTime`, `Lean/Attributes.lean:15-17, 27`; `asyncMode : EnvExtension.AsyncMode`, `Lean/Environment.lean:1454`): a `.c` given for it is the constant `<type>.c`; not a node kind";
const TOOLCHAIN_MACRO_SCOPE: &str = "the module, namespace or opened namespace of a toolchain macro's or elaborator's definition (`Lean/Data/Options.lean`, namespace `Lean.Option`; `Lean/Linter/Sets.lean`, namespace `Lean.Linter`, `open Lean.Elab.Command`) in which the hand port `src/frontend/toolchain_macros.rs` resolves the identifiers of its quotations, as `quoteSyntax` does where the quotation is written (step S4g): not a node kind";
const TEXT_HATCH_ATTR: &str = "a toolchain attribute name a hatch of text evaluation is read by (`src/frontend/text_eval.rs`, step S4h entry 2: `implemented_by`, `Lean/Compiler/ImplementedByAttr.lean:46-48`; `csimp`, `Lean/Compiler/CSimpAttr.lean:106-108`): attribute names are looked up as written; not a node kind";
const ERASED_ATTR: &str = "the attribute name of `attribute [-instance] c` (`eraseAttr`, `\"-\" rawIdent`, `Lean/Parser/Command.lean:777`; `instanceExtension`'s attribute `instance`, `Lean/Meta/Instances.lean`) that `src/frontend/instances.rs` reads as an erased instance (step S4n, instance 3): an attribute name as written, not a node kind";
const GAP: &str = "the name of an engine gap (`EngineGap::name`) among the pinned counts of the engine pass (`tests/gold/engine.rs`): the label of a measurement, not a kind the code matches";

/// Every name literal of the scanned code, with what it is (sorted by the literal).
const RPC_DERIVING: &str = "a class of the `RpcEncodable` deriving handler (`src/frontend/instances.rs`, step S4s: the handler class, and the classes `FromJson` / `ToJson` its packet type derives, `Lean/Server/Rpc/Deriving.lean:47-60,100-115`): a declaration name, not a node kind";
const USERCODE_NAME: &str = "a name rule E reads in a tree (`src/frontend/usercode.rs`, step S4i): the head `autoParam` of an explicit binder type (`decl:autoParam`, `Lean/Elab/App.lean:832`), the configuration item names `native` / `config` and the value `false` of `decide` (`Lean/Elab/ConfigEval/Instances.lean:30-41`); not a node kind";
const KEYED: &[(&str, Is)] = &[
    ("Batteries.ExtendedBinder.extBinders", MathlibKind),
    (
        "Batteries.Tactic.Alias",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    ("Batteries.Tactic.Alias.alias", MathlibKind),
    ("Batteries.Tactic.Alias.aliasLR", MathlibKind),
    ("Bool.false", Other(INIT_CONST)),
    ("Bool.true", Other(INIT_CONST)),
    ("Elab.inServer", Other(OPTION)),
    ("Init", Other("the module `Init` (module order)")),
    (
        "Lake.Toml.numeral",
        Built("Lake/Toml/Grammar.lean:584-591 `numeralAntiquot`: `mkAntiquot \"numeral\" `Lake.Toml.numeral (isPseudoKind := true)`, a pseudo kind no parser collects"),
    ),
    ("Lean", Other(MACRO_FN_FAULT)),
    ("Lean.AttributeApplicationTime", Other(INIT_SLOT_TYPE)),
    ("Lean.Data.Options", Other(TOOLCHAIN_MACRO_SCOPE)),
    ("Lean.Doc.Parser.ArgVal.ident", Kind),
    ("Lean.Doc.Parser.ArgVal.num", Kind),
    ("Lean.Doc.Parser.ArgVal.str", Kind),
    (
        "Lean.Doc.Parser.Block.blockquote",
        Built("Lean/DocString/Syntax.lean:818 `nodeWithAntiquot \"blockquote\" `Lean.Doc.Parser.Block.blockquote` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.codeblock",
        Built("Lean/DocString/Syntax.lean:822 `nodeWithAntiquot \"codeblock\" `Lean.Doc.Parser.Block.codeblock` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.command",
        Built("Lean/DocString/Syntax.lean:848 `nodeWithAntiquot \"command\" `Lean.Doc.Parser.Block.command` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.directive",
        Built("Lean/DocString/Syntax.lean:827 `nodeWithAntiquot \"directive\" `Lean.Doc.Parser.Block.directive` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.dl",
        Built("Lean/DocString/Syntax.lean:815 `nodeWithAntiquot \"dl\" `Lean.Doc.Parser.Block.dl` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.footnote_ref",
        Built("Lean/DocString/Syntax.lean:840 `nodeWithAntiquot \"footnote_ref\" `Lean.Doc.Parser.Block.footnote_ref` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.header",
        Built("Lean/DocString/Syntax.lean:832 `nodeWithAntiquot \"header\" `Lean.Doc.Parser.Block.header` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.link_ref",
        Built("Lean/DocString/Syntax.lean:836 `nodeWithAntiquot \"link_ref\" `Lean.Doc.Parser.Block.link_ref` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.metadata_block",
        Built("Lean/DocString/Syntax.lean:844 `nodeWithAntiquot \"metadata_block\" `Lean.Doc.Parser.Block.metadata_block` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.ol",
        Built("Lean/DocString/Syntax.lean:811 `nodeWithAntiquot \"ol\" `Lean.Doc.Parser.Block.ol` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.para",
        Built("Lean/DocString/Syntax.lean:795 `nodeWithAntiquot \"para\" `Lean.Doc.Parser.Block.para` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Block.ul",
        Built("Lean/DocString/Syntax.lean:807 `nodeWithAntiquot \"ul\" `Lean.Doc.Parser.Block.ul` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    ("Lean.Doc.Parser.BlockCtxt", Other(VERSO_TYPE)),
    (
        "Lean.Doc.Parser.DescItem.item",
        Built("Lean/DocString/Syntax.lean:802 `nodeWithAntiquot \"DescItem.item\" `Lean.Doc.Parser.DescItem.item` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.bold",
        Built("Lean/DocString/Syntax.lean:656 `nodeWithAntiquot \"bold\" `Lean.Doc.Parser.Inline.bold` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.code",
        Built("Lean/DocString/Syntax.lean:629 `nodeWithAntiquot \"code\" `Lean.Doc.Parser.Inline.code` inside the opaque `inlineCode` (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.display_math",
        Built("Lean/DocString/Syntax.lean:660 `nodeWithAntiquot \"display_math\" `Lean.Doc.Parser.Inline.display_math` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.emph",
        Built("Lean/DocString/Syntax.lean:652 `nodeWithAntiquot \"emph\" `Lean.Doc.Parser.Inline.emph` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.footnote",
        Built("Lean/DocString/Syntax.lean:679 `nodeWithAntiquot \"footnote\" `Lean.Doc.Parser.Inline.footnote` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.image",
        Built("Lean/DocString/Syntax.lean:675 `nodeWithAntiquot \"image\" `Lean.Doc.Parser.Inline.image` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.inline_math",
        Built("Lean/DocString/Syntax.lean:664 `nodeWithAntiquot \"inline_math\" `Lean.Doc.Parser.Inline.inline_math` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.linebreak",
        Built("Lean/DocString/Syntax.lean:683 `nodeWithAntiquot \"linebreak\" `Lean.Doc.Parser.Inline.linebreak` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.link",
        Built("Lean/DocString/Syntax.lean:671 `nodeWithAntiquot \"link\" `Lean.Doc.Parser.Inline.link` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.role",
        Built("Lean/DocString/Syntax.lean:686 `nodeWithAntiquot \"role\" `Lean.Doc.Parser.Inline.role` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    (
        "Lean.Doc.Parser.Inline.text",
        Built("Lean/DocString/Syntax.lean:649 `nodeWithAntiquot \"text\" `Lean.Doc.Parser.Inline.text` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    ("Lean.Doc.Parser.InlineCtxt", Other(VERSO_TYPE)),
    ("Lean.Doc.Parser.LinkTarget.ref", Kind),
    ("Lean.Doc.Parser.LinkTarget.url", Kind),
    (
        "Lean.Doc.Parser.ListItem.item",
        Built("Lean/DocString/Syntax.lean:798 `nodeWithAntiquot \"ListItem.item\" `Lean.Doc.Parser.ListItem.item` inside a Quot function of the `mutual` block (family `verso_quot`): the node its function builds; the native's information is empty, so no parser collects the kind"),
    ),
    ("Lean.Doc.Parser.ListStyle", Other(VERSO_TYPE)),
    ("Lean.Doc.Parser.OrderedListType", Other(VERSO_TYPE)),
    ("Lean.Doc.Parser.UnorderedListType", Other(VERSO_TYPE)),
    ("Lean.Doc.Parser.arg", Const),
    ("Lean.Doc.Parser.argEndWs", Other(HELPER)),
    ("Lean.Doc.Parser.argFn", Other(HELPER)),
    ("Lean.Doc.Parser.argsFn", Other(HELPER)),
    ("Lean.Doc.Parser.asTokenFn", Other(HELPER)),
    (
        "Lean.Doc.Parser.block",
        Built("Lean/DocString/Syntax.lean:791 `blockQuot`: `mkAntiquot \"block\" `Lean.Doc.Parser.block (isPseudoKind := true)`, the antiquotation of the native `block` (its `AntiquotUse`), a pseudo kind no parser collects"),
    ),
    ("Lean.Doc.Parser.blockCommandFn", Other(HELPER)),
    ("Lean.Doc.Parser.blockFn", Other(HELPER)),
    ("Lean.Doc.Parser.blockOpenerFn", Other(HELPER)),
    ("Lean.Doc.Parser.blockquoteFn", Other(HELPER)),
    ("Lean.Doc.Parser.blocks1Fn", Other(HELPER)),
    ("Lean.Doc.Parser.blocksFn", Other(HELPER)),
    ("Lean.Doc.Parser.boldDelimiter", Const),
    ("Lean.Doc.Parser.boldFn", Other(HELPER)),
    ("Lean.Doc.Parser.codeBlockFence", Const),
    ("Lean.Doc.Parser.codeBlockFn", Other(HELPER)),
    ("Lean.Doc.Parser.codeDelimiter", Const),
    ("Lean.Doc.Parser.codeFn", Other(HELPER)),
    ("Lean.Doc.Parser.definitionListFn", Other(HELPER)),
    ("Lean.Doc.Parser.delimitedInlineFn", Other(HELPER)),
    ("Lean.Doc.Parser.descItemFn", Other(HELPER)),
    ("Lean.Doc.Parser.directiveDelimiter", Const),
    ("Lean.Doc.Parser.directiveFn", Other(HELPER)),
    ("Lean.Doc.Parser.displayMathMarker", Const),
    ("Lean.Doc.Parser.documentFn", Other(HELPER)),
    ("Lean.Doc.Parser.emphDelimiter", Const),
    ("Lean.Doc.Parser.emphFn", Other(HELPER)),
    ("Lean.Doc.Parser.footnoteFn", Other(HELPER)),
    ("Lean.Doc.Parser.footnoteRefFn", Other(HELPER)),
    ("Lean.Doc.Parser.headerFn", Other(HELPER)),
    ("Lean.Doc.Parser.headerMarker", Const),
    ("Lean.Doc.Parser.ifVerso", Other(OPAQUE_3B)),
    ("Lean.Doc.Parser.ifVersoModuleDocs", Other(OPAQUE_3B)),
    ("Lean.Doc.Parser.imageFn", Other(HELPER)),
    (
        "Lean.Doc.Parser.inline",
        Built("Lean/DocString/Syntax.lean:645 `inlineQuot`: `mkAntiquot \"inline\" `Lean.Doc.Parser.inline (isPseudoKind := true)`, the antiquotation of the native `inline` (its `AntiquotUse`), a pseudo kind no parser collects"),
    ),
    ("Lean.Doc.Parser.inlineFn", Other(HELPER)),
    ("Lean.Doc.Parser.inlineMathMarker", Const),
    ("Lean.Doc.Parser.inlineTextCharFn", Other(HELPER)),
    ("Lean.Doc.Parser.isRefNameChar", Other(HELPER)),
    ("Lean.Doc.Parser.lineTailWsFn", Other(HELPER)),
    ("Lean.Doc.Parser.linkFn", Other(HELPER)),
    ("Lean.Doc.Parser.linkRefFn", Other(HELPER)),
    ("Lean.Doc.Parser.linkTarget", Const),
    ("Lean.Doc.Parser.listItemFn", Other(HELPER)),
    ("Lean.Doc.Parser.listMarker", Const),
    ("Lean.Doc.Parser.mathFn", Other(HELPER)),
    ("Lean.Doc.Parser.metadataBlockFn", Other(HELPER)),
    ("Lean.Doc.Parser.metadataContents", Const),
    ("Lean.Doc.Parser.nameAndArgsFn", Other(HELPER)),
    ("Lean.Doc.Parser.orderedListFn", Other(HELPER)),
    (
        "Lean.Doc.Parser.orderedListMarker",
        Other("the base of the private constant `_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.orderedListMarker` (Lean/DocString/Syntax.lean:539, `private def`; a `consts` record of the shipped grammar under the mangled name), joined to the module prefix by `combinators::private_constant` (family `verso_quot`): the bare name is no constant"),
    ),
    ("Lean.Doc.Parser.paraFn", Other(HELPER)),
    ("Lean.Doc.Parser.parseFailure", Kind),
    ("Lean.Doc.Parser.roleFn", Other(HELPER)),
    ("Lean.Doc.Parser.skipFn", Other(HELPER)),
    ("Lean.Doc.Parser.textFn", Other(HELPER)),
    ("Lean.Doc.Parser.textLineFn", Other(HELPER)),
    ("Lean.Doc.Parser.unorderedListFn", Other(HELPER)),
    (
        "Lean.Doc.Parser.unorderedListMarker",
        Other("the base of the private constant `_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.unorderedListMarker` (Lean/DocString/Syntax.lean:534, `private def`; a `consts` record of the shipped grammar under the mangled name), joined to the module prefix by `combinators::private_constant` (family `verso_quot`): the bare name is no constant"),
    ),
    ("Lean.Doc.Parser.valFn", Other(HELPER)),
    ("Lean.Doc.Parser.versoCode", Const),
    ("Lean.Doc.Parser.versoCodeBlock", Const),
    ("Lean.Doc.Parser.versoCodeLine", Kind),
    ("Lean.Doc.Parser.versoImageAlt", Const),
    ("Lean.Doc.Parser.versoLinkRefUrl", Const),
    ("Lean.Doc.Parser.versoLinkUrl", Kind),
    ("Lean.Doc.Parser.versoRef", Const),
    ("Lean.Doc.Parser.versoText", Const),
    ("Lean.Doc.Parser.withoutVersoSyntax", Other(OPAQUE_3B)),
    ("Lean.Elab.Command", Other(TOOLCHAIN_MACRO_SCOPE)),
    ("Lean.Elab.Command.commandWith_weak_namespace__", MathlibKind),
    ("Lean.Elab.Command.expandInCmd", Other(CMD_MACRO)),
    ("Lean.Elab.Command.expandNamespacedDeclaration", Other(CMD_MACRO)),
    ("Lean.EnvExtension.AsyncMode", Other(INIT_SLOT_TYPE)),
    ("Lean.FromJson", Other(RPC_DERIVING)),
    ("Lean.Html.Syntax.attr", Kind),
    ("Lean.Html.Syntax.attrVal", Kind),
    ("Lean.Html.Syntax.comment", Kind),
    ("Lean.Html.Syntax.content", Kind),
    ("Lean.Html.Syntax.element", Kind),
    ("Lean.Html.Syntax.interp", Other(TOOLCHAIN_DEF)),
    ("Lean.Html.Syntax.interpMany", Other(TOOLCHAIN_DEF)),
    ("Lean.Html.Syntax.rawSymbol", Other(GAP)),
    ("Lean.Html.Syntax.text", Kind),
    ("Lean.Linter", Other(TOOLCHAIN_MACRO_SCOPE)),
    ("Lean.Linter.Sets", Other(TOOLCHAIN_MACRO_SCOPE)),
    ("Lean.Linter.registerSet", Other(INIT_FN)),
    ("Lean.Meta.Grind._root_.Lean.Parser.Command.registerGrindAttr", Kind),
    ("Lean.Meta.Simp._root_.Lean.Parser.Command.registerSimpAttr", Kind),
    ("Lean.Name", Other(TYPE_CONST)),
    ("Lean.Option", Other(TOOLCHAIN_MACRO_SCOPE)),
    ("Lean.Option.register", Other(INIT_FN)),
    ("Lean.Option.registerOption", Kind),
    (
        "Lean.Parser.Attr",
        Other("the namespace of the attribute parsers `register_grind_attr` declares (Lean/Meta/Tactic/Grind/RegisterCommand.lean:16)"),
    ),
    ("Lean.Parser.Attr.class", Kind),
    ("Lean.Parser.Attr.default_instance", Kind),
    ("Lean.Parser.Attr.extern", Kind),
    ("Lean.Parser.Attr.grindMod", Const),
    ("Lean.Parser.Attr.instance", Kind),
    ("Lean.Parser.Attr.macro", Kind),
    ("Lean.Parser.Attr.simple", Kind),
    ("Lean.Parser.CacheableParserContext", Other(LOW_LEVEL)),
    (
        "Lean.Parser.Category",
        Other("the prefix of category declaration names (Lean/Elab/Syntax.lean:319)"),
    ),
    (
        "Lean.Parser.Command.",
        Other("the namespace prefix `env::generated::DeclKind::of_declaration_kind` strips from the syntax kind of a declaration command: no name (the kinds are told apart by their last component)"),
    ),
    ("Lean.Parser.Command.InternalSyntax.end_local_scope", Kind),
    ("Lean.Parser.Command.InternalSyntax.without_check_deprecated", Kind),
    ("Lean.Parser.Command.abbrev", Kind),
    ("Lean.Parser.Command.attribute", Kind),
    ("Lean.Parser.Command.axiom", Kind),
    ("Lean.Parser.Command.binderPredicate", Kind),
    ("Lean.Parser.Command.catBehaviorBoth", Kind),
    ("Lean.Parser.Command.check", Kind),
    ("Lean.Parser.Command.classAbbrev", Kind),
    ("Lean.Parser.Command.classInductive", Kind),
    ("Lean.Parser.Command.classTk", Kind),
    ("Lean.Parser.Command.coinductive", Kind),
    ("Lean.Parser.Command.commentBody", Kind),
    ("Lean.Parser.Command.computedField", Kind),
    ("Lean.Parser.Command.computedFields", Kind),
    ("Lean.Parser.Command.contractDeclVal", Kind),
    ("Lean.Parser.Command.ctor", Kind),
    ("Lean.Parser.Command.declId", Kind),
    ("Lean.Parser.Command.declModifiers", Kind),
    ("Lean.Parser.Command.declSig", Kind),
    ("Lean.Parser.Command.declValEqns", Kind),
    ("Lean.Parser.Command.declValSimple", Kind),
    ("Lean.Parser.Command.declaration", Kind),
    ("Lean.Parser.Command.definition", Kind),
    ("Lean.Parser.Command.deriving", Kind),
    ("Lean.Parser.Command.derivingClass", Kind),
    ("Lean.Parser.Command.docComment", Kind),
    ("Lean.Parser.Command.elab", Kind),
    ("Lean.Parser.Command.elabTail", Kind),
    ("Lean.Parser.Command.elab_rules", Kind),
    ("Lean.Parser.Command.end", Kind),
    ("Lean.Parser.Command.eoi", Kind),
    ("Lean.Parser.Command.eraseAttr", Kind),
    ("Lean.Parser.Command.example", Kind),
    ("Lean.Parser.Command.export", Kind),
    ("Lean.Parser.Command.extends", Kind),
    ("Lean.Parser.Command.genInjectiveTheorems", Kind),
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
    ("Lean.Parser.Command.meta", Kind),
    ("Lean.Parser.Command.mixfix", Kind),
    ("Lean.Parser.Command.moduleDoc", Kind),
    ("Lean.Parser.Command.mutual", Kind),
    ("Lean.Parser.Command.namedName", Kind),
    ("Lean.Parser.Command.namedPrio", Kind),
    ("Lean.Parser.Command.namespace", Kind),
    ("Lean.Parser.Command.noncomputable", Kind),
    ("Lean.Parser.Command.nonrec", Kind),
    ("Lean.Parser.Command.notation", Kind),
    ("Lean.Parser.Command.opaque", Kind),
    ("Lean.Parser.Command.open", Kind),
    ("Lean.Parser.Command.openHiding", Kind),
    ("Lean.Parser.Command.openOnly", Kind),
    ("Lean.Parser.Command.openRenaming", Kind),
    ("Lean.Parser.Command.openRenamingItem", Kind),
    ("Lean.Parser.Command.openScoped", Kind),
    ("Lean.Parser.Command.openSimple", Kind),
    ("Lean.Parser.Command.optDeclSig", Kind),
    ("Lean.Parser.Command.optDeriving", Kind),
    ("Lean.Parser.Command.partial", Kind),
    ("Lean.Parser.Command.postfix", Kind),
    ("Lean.Parser.Command.prefix", Kind),
    ("Lean.Parser.Command.private", Kind),
    ("Lean.Parser.Command.public", Kind),
    ("Lean.Parser.Command.quot", Kind),
    ("Lean.Parser.Command.section", Kind),
    ("Lean.Parser.Command.sectionHeader", Kind),
    ("Lean.Parser.Command.set_option", Kind),
    ("Lean.Parser.Command.structCtor", Kind),
    ("Lean.Parser.Command.structExplicitBinder", Kind),
    ("Lean.Parser.Command.structFields", Kind),
    ("Lean.Parser.Command.structImplicitBinder", Kind),
    ("Lean.Parser.Command.structInstBinder", Kind),
    ("Lean.Parser.Command.structParent", Kind),
    ("Lean.Parser.Command.structSimpleBinder", Kind),
    ("Lean.Parser.Command.structure", Kind),
    ("Lean.Parser.Command.syntax", Kind),
    ("Lean.Parser.Command.syntaxAbbrev", Kind),
    ("Lean.Parser.Command.syntaxCat", Kind),
    ("Lean.Parser.Command.theorem", Kind),
    ("Lean.Parser.Command.universe", Kind),
    ("Lean.Parser.Command.variable", Kind),
    ("Lean.Parser.Command.versoCommentBody", Kind),
    ("Lean.Parser.Command.versoCommentBodyFn", Other(HELPER)),
    ("Lean.Parser.Command.whereStructInst", Kind),
    ("Lean.Parser.Command.withExporting", Kind),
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
    ("Lean.Parser.Tactic.quot", Kind),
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
    ("Lean.Parser.Term.cdot", Kind),
    ("Lean.Parser.Term.declName", Kind),
    ("Lean.Parser.Term.depArrow", Kind),
    ("Lean.Parser.Term.do", Kind),
    ("Lean.Parser.Term.doExpr", Kind),
    ("Lean.Parser.Term.doLet", Kind),
    ("Lean.Parser.Term.doSeqBracketed", Kind),
    ("Lean.Parser.Term.doSeqIndent", Kind),
    ("Lean.Parser.Term.doSeqItem", Kind),
    ("Lean.Parser.Term.dotIdent", Kind),
    ("Lean.Parser.Term.doubleQuotedName", Kind),
    ("Lean.Parser.Term.dynamicQuot", Kind),
    ("Lean.Parser.Term.ellipsis", Kind),
    ("Lean.Parser.Term.explicit", Kind),
    ("Lean.Parser.Term.explicitBinder", Kind),
    ("Lean.Parser.Term.explicitUniv", Kind),
    ("Lean.Parser.Term.falseVal", Kind),
    ("Lean.Parser.Term.forall", Kind),
    ("Lean.Parser.Term.fun", Kind),
    ("Lean.Parser.Term.hole", Kind),
    ("Lean.Parser.Term.hygienicLParen", Kind),
    ("Lean.Parser.Term.ident", Const),
    ("Lean.Parser.Term.implicitBinder", Kind),
    ("Lean.Parser.Term.instBinder", Kind),
    ("Lean.Parser.Term.isIdent", Other(NATIVE_FN)),
    ("Lean.Parser.Term.isIdentOrDotIdentOrProj", Other(NATIVE_FN)),
    ("Lean.Parser.Term.leading_parser", Kind),
    ("Lean.Parser.Term.let", Kind),
    ("Lean.Parser.Term.letIdDecl", Kind),
    ("Lean.Parser.Term.letRecDecl", Kind),
    ("Lean.Parser.Term.local", Kind),
    ("Lean.Parser.Term.matchAltExpr", Const),
    ("Lean.Parser.Term.namedArgument", Kind),
    ("Lean.Parser.Term.namedPattern", Kind),
    ("Lean.Parser.Term.nestedAction", Kind),
    ("Lean.Parser.Term.paren", Kind),
    ("Lean.Parser.Term.proj", Kind),
    ("Lean.Parser.Term.prop", Kind),
    ("Lean.Parser.Term.quot", Kind),
    ("Lean.Parser.Term.quotedName", Kind),
    ("Lean.Parser.Term.scoped", Kind),
    ("Lean.Parser.Term.set_option", Kind),
    ("Lean.Parser.Term.show", Kind),
    ("Lean.Parser.Term.sort", Kind),
    ("Lean.Parser.Term.strictImplicitBinder", Kind),
    ("Lean.Parser.Term.structInst", Kind),
    ("Lean.Parser.Term.structInstField", Kind),
    ("Lean.Parser.Term.structInstFieldDef", Kind),
    ("Lean.Parser.Term.structInstFields", Kind),
    ("Lean.Parser.Term.structInstLVal", Kind),
    ("Lean.Parser.Term.trailing_parser", Kind),
    ("Lean.Parser.Term.trueVal", Kind),
    ("Lean.Parser.Term.type", Kind),
    ("Lean.Parser.Term.typeAscription", Kind),
    ("Lean.Parser.Term.typeSpec", Kind),
    ("Lean.Parser.Term.withDeclName", Kind),
    ("Lean.Parser.Termination.suffix", Kind),
    ("Lean.Parser.Token", Other(TYPE_CONST)),
    ("Lean.Parser.TokenTable", Other(LOW_LEVEL)),
    ("Lean.Parser.TrailingParser", Other(TYPE_CONST)),
    ("Lean.Parser.andthen", Other(DECL_NAME)),
    ("Lean.Parser.antiquotExpr", Other(DECL_NAME)),
    ("Lean.Parser.atomicFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.categoryParser", Other(DECL_NAME)),
    ("Lean.Parser.cbvSimprocPattern", Kind),
    ("Lean.Parser.cbvSimprocPatternBuiltin", Kind),
    ("Lean.Parser.ident", Const),
    ("Lean.Parser.interpolatedStrNoAntiquot", Other(GAP)),
    ("Lean.Parser.leadingNode", Other(DECL_NAME)),
    ("Lean.Parser.lookaheadFn", Other(PARSER_FN_MAP)),
    (
        "Lean.Parser.many",
        Other("the declaration of the parser alias `many` (Lean/Parser/Extra.lean, `register_parser_alias`), checked against `ParserAliasInfo.declName` before the alias is applied (`native::verso_quot::combinators::toolchain_unary`): a `def` with a parser parameter, not a `consts` record"),
    ),
    (
        "Lean.Parser.many1",
        Other("the declaration of the parser alias `many1` (Lean/Parser/Extra.lean, `register_parser_alias`), checked against `ParserAliasInfo.declName` before the alias is applied (`native::verso_quot::combinators::toolchain_unary`): a `def` with a parser parameter, not a `consts` record"),
    ),
    ("Lean.Parser.many1Fn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyAux", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyAux._unsafe_rec", Other(PARSER_FN_MAP)),
    ("Lean.Parser.manyFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.mkAntiquot", Other(DECL_NAME)),
    ("Lean.Parser.mkCategoryAntiquotParser", Other(DECL_NAME)),
    ("Lean.Parser.node", Other(DECL_NAME)),
    ("Lean.Parser.nodeWithAntiquot", Other(DECL_NAME)),
    ("Lean.Parser.nonReservedSymbol", Other(DECL_NAME)),
    (
        "Lean.Parser.optional",
        Other("the declaration of the parser alias `optional` (Lean/Parser/Extra.lean, `register_parser_alias`), checked against `ParserAliasInfo.declName` before the alias is applied (`native::verso_quot::combinators::toolchain_unary`): a `def` with a parser parameter, not a `consts` record"),
    ),
    ("Lean.Parser.optionalFn", Other(PARSER_FN_MAP)),
    ("Lean.Parser.orelse", Other(DECL_NAME)),
    ("Lean.Parser.parserOfStack", Other(GAP)),
    ("Lean.Parser.precedence", Kind),
    ("Lean.Parser.sepBy", Other(DECL_NAME)),
    ("Lean.Parser.sepBy1", Other(DECL_NAME)),
    ("Lean.Parser.simprocPattern", Kind),
    ("Lean.Parser.simprocPatternBuiltin", Kind),
    ("Lean.Parser.strLit", Const),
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
    ("Lean.Quote.quote", Other(MACRO_FN)),
    ("Lean.Server.RpcEncodable", Other(RPC_DERIVING)),
    ("Lean.SyntaxNodeKind", Other(TYPE_CONST)),
    ("Lean.TSyntax.Compat", Other("the namespace of the coercions between any two types of syntax, in force where it is open (`Init/Meta/Defs.lean:499-507, 1399-1404`; step S4w, part B)")),
    ("Lean.ToJson", Other(RPC_DERIVING)),
    ("Lean.TrailingParserDescr", Other(TYPE_CONST)),
    ("Lean._root_.Lean.Parser.Command.registerLabelAttr", Kind),
    ("Lean.deprecated", Kind),
    ("Lean.guardMsgsCmd", Kind),
    ("Lean.mkIdent", Other(MACRO_FN)),
    ("Lean.mkMapDeclarationExtension", Other(INIT_FN)),
    ("Lean.mkTagDeclarationExtension", Other(INIT_FN)),
    ("Lean.registerBuiltinAttribute", Other(INIT_FN)),
    ("Lean.registerParametricAttribute", Other(INIT_FN)),
    ("Lean.registerSimplePersistentEnvExtension", Other(INIT_FN)),
    ("Lean.registerSimpleScopedEnvExtension", Other(INIT_FN)),
    ("Lean.registerTagAttribute", Other(INIT_FN)),
    ("Lean.registerTraceClass", Other(INIT_FN)),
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
    (
        "Mathlib.Tactic.Ring.NamePolyVars",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    (
        "Mathlib.Tactic.Ring.NamePowerVars",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    (
        "Mathlib.Tactic.ScopedNS",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    ("Mathlib.Tactic.Superscript.mkMapping", Other(HELPER)),
    ("Mathlib.Tactic.Superscript.scriptParser", Other(GAP)),
    (
        "Mathlib.Tactic.SuppressCompilation",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    ("Mathlib.Tactic.namePolyVarsOver", MathlibKind),
    ("Mathlib.Tactic.namePowerVarsOver", MathlibKind),
    ("Mathlib.Tactic.scopedNS", MathlibKind),
    (
        "Mathlib.Util.Notation3",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    (
        "Mathlib.Util.Superscript",
        Other("a module name: the module of `mkMapping` (`native::script::MK_MAPPING_MODULE`)"),
    ),
    (
        "Mathlib.Util.WithWeakNamespace",
        Other("a module name: the declaring module of a hand port (`frontend::ported`)"),
    ),
    (
        "ProofWidgets.Jsx.jsxText",
        Built("ProofWidgets/Data/Html/Jsx.lean:40-45 `jsxText`: the node its function builds (`mkNodeToken`); its information has only the antiquotation kind"),
    ),
    (
        "SizeOf",
        Other("the toolchain class `SizeOf` (`Init/SizeOf.lean:30`) of the instance Lean makes for every inductive type, structure and class (`Lean/Meta/SizeOf.lean:528`), which `src/frontend/instances.rs` counts as foreign unless the class table narrows the class (step S4p): a declaration name, not a node kind"),
    ),
    (
        "Unit.unit",
        Other("the constructor `onFirstUse` applies its argument to (Lean/DocString/Syntax.lean:62 `p ()`; `native::verso_quot::metadata`): a value, not a node kind"),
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
        "_private.Lean.DocString.Syntax",
        Other("the module prefix of the private names of Lean/DocString/Syntax.lean (`privateHeader` ++ module, then the numeric component 0; `native::verso_quot::combinators::private_constant`)"),
    ),
    (
        "_root_",
        Other("the root-namespace marker of identifiers (Lean/ResolveName.lean)"),
    ),
    (
        "a",
        Other("the base name `elabArrow` gives the binder of `A → B` (Lean/Elab/Binders.lean:302); GK-5"),
    ),
    ("allowUnsafeReducibility", Other(OPTION)),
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
    ("attr", Category),
    ("autoImplicit", Other(OPTION)),
    ("autoParam", Other(USERCODE_NAME)),
    (
        "binders",
        Other("an identifier of Mathlib's `notation3` expansion (Mathlib/Util/Notation3.lean)"),
    ),
    ("char", Builtin),
    ("choice", Builtin),
    ("command", Category),
    ("commandUnsuppress_compilationIn_", MathlibKind),
    ("config", Other(USERCODE_NAME)),
    ("csimp", Other(TEXT_HATCH_ATTR)),
    (
        "deprecation?",
        Other("the field name `register_option` looks for in its declaration (`decl.raw.find? (·.getId == `deprecation?)`, Lean/Data/Options.lean:245; `src/frontend/toolchain_macros.rs`, step S4g): not a node kind"),
    ),
    (
        "dlmfId",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:332 `dlmfIdKind := `dlmfId`: the node `dlmfIdFn` builds (`mkNodeToken dlmfIdKind i true`, :353); the information of `dlmfIdNoAntiquot`, `mkAtomicInfo \"dlmfId\"` (:358), collects no kind, and the wrapper `dlmfIdParser`'s `mkAntiquot` (:363) the antiquotation's kinds (`dlmfId.antiquot`, …), not this one"),
    ),
    ("doc.verso", Other(OPTION)),
    (
        "extBinders",
        Other("an identifier of Mathlib's `notation3` expansion (Mathlib/Util/Notation3.lean)"),
    ),
    ("false", Other(USERCODE_NAME)),
    ("fieldIdx", Builtin),
    ("group", Builtin),
    ("hexnum", Builtin),
    ("hygiene", Other(OPTION)),
    ("hygieneInfo", Builtin),
    ("ident", Builtin),
    (
        "ident.antiquot",
        Built("Lean/Parser/Basic.lean:1862 `mkAntiquot` for `ident`"),
    ),
    ("implemented_by", Other(TEXT_HATCH_ATTR)),
    (
        "inherit_doc",
        Other("an attribute name (Lean/Elab/Notation.lean, `mkSimpleDelab`'s doc attribute)"),
    ),
    (
        "init",
        Other("the attribute `init` (`regularInitAttr`, `Lean/Compiler/InitAttr.lean:112`): an `@[init]` declaration runs in importers (`src/frontend/initializers.rs`, step S4f entry 1 (d)); an attribute name, not a node kind"),
    ),
    ("instance", Other(ERASED_ATTR)),
    ("interpolatedStrKind", Builtin),
    ("interpolatedStrLitKind", Builtin),
    ("lemma", MathlibKind),
    (
        "lmfdbId",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:253 `lmfdbIdKind := `lmfdbId`: the node `lmfdbIdFn` builds (`mkNodeToken lmfdbIdKind i true`, :270); the information of `lmfdbIdNoAntiquot`, `mkAtomicInfo \"lmfdbId\"` (:275), collects no kind, and the wrapper `lmfdbIdParser`'s `mkAntiquot` (:280) the antiquotation's kinds (`lmfdbId.antiquot`, …), not this one"),
    ),
    ("many", Alias),
    ("maxSynthPendingDepth", Other(OPTION)),
    ("missing", Builtin),
    (
        "mk",
        Other("the default constructor name of a structure (Lean/Elab/Structure.lean)"),
    ),
    (
        "mutual",
        Other("the placeholder name under which the doubt of a `mutual` block is recorded when no element of the block declares a name (`src/env/context/mutual.rs`, step S4w, rules R-3f-2 and R-3g-1): the label of a gap, not a kind the code matches"),
    ),
    ("name", Builtin),
    ("native", Other(USERCODE_NAME)),
    ("null", Builtin),
    ("num", Builtin),
    (
        "oeisId",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:368 `oeisIdKind := `oeisId`: the node `oeisIdFn` builds (`mkNodeToken oeisIdKind i true`, :385); the information of `oeisIdNoAntiquot`, `mkAtomicInfo \"oeisId\"` (:393), collects no kind, and the wrapper `oeisIdParser`'s `mkAntiquot` (:398) the antiquotation's kinds (`oeisId.antiquot`, …), not this one"),
    ),
    ("optional", Alias),
    ("orelse", Alias),
    (
        "pibaseId",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:286 `pibaseIdKind := `pibaseId`: the node `pibaseIdFn` builds (`mkNodeToken pibaseIdKind i true`, :310); the information of `pibaseIdNoAntiquot`, `mkAtomicInfo \"pibaseId\"` (:318), collects no kind, and the wrapper `pibaseIdParser`'s `mkAntiquot` (:323) the antiquotation's kinds (`pibaseId.antiquot`, …), not this one"),
    ),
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
    ("relaxedAutoImplicit", Other(OPTION)),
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
    (
        "stacksTag",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:182 `stacksTagKind := `stacksTag`: the node `stacksTagFn` builds (`mkNodeToken stacksTagKind i true`, :201); the information of `stacksTagNoAntiquot`, `mkAtomicInfo \"stacksTag\"` (:206), collects no kind, and the wrapper `stacksTagParser`'s `mkAntiquot` (:211) the antiquotation's kinds (`stacksTag.antiquot`, …), not this one"),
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
    ("term_$__", Kind),
    ("term_++_", Kind),
    ("term_<|_", Kind),
    ("term_=_", Kind),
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
    (
        "wikidataId",
        Built("Mathlib/Tactic/CrossRefAttribute.lean:216 `wikidataIdKind := `wikidataId`: the node `wikidataIdFn` builds (`mkNodeToken wikidataIdKind i true`, :231); the information of `wikidataIdNoAntiquot`, `mkAtomicInfo \"wikidataId\"` (:242), collects no kind, and the wrapper `wikidataIdParser`'s `mkAntiquot` (:247) the antiquotation's kinds (`wikidataId.antiquot`, …), not this one"),
    ),
];

/// The entries of [`KEYED`] (the scan of the code at W9 instrument 2: 196 at K2, 204 after the
/// gap names of the engine pass's pins, K1; 219 in phase 3d: the 12 ids of the ports of the
/// `ParserFn → ParserFn` constants, `src/engine/fnmap.rs`, the 3 Verso switches of the
/// expectation of the gaps outside phase 3e, `tests/gold/engine.rs`; 221 after the first run of
/// phase 3d: the gap names `lmfdbIdNoAntiquot` and `pibaseIdNoAntiquot` the dynamic quotations
/// reach, pinned there; with the evaluator of parser-typed definitions, task 4.5,
/// `src/command/pdef/`: 76 more, 297 at the merge of the two tracks; 298 with the W9
/// gatekeeper's fix GK-2, `Lean.Parser.antiquotExpr` evaluated from its record by
/// `src/engine/toolchain.rs`; 301 in W10 step S0a1: the primitive `Command.docCommentOpen`
/// declared in the registry's family `comment`, `src/native/comment/mod.rs`, outside the table
/// files; 307 in W10 step S0a2: the registry's declaration names are not read
/// ([`REGISTRY_DIR`]), so `Command.docCommentOpen` left the list, and the information of the
/// families `html` and `toml` moved out of the table files, so the kinds its helpers build
/// (`Lean.Html.Syntax.{attr, attrVal, comment, content, element, text}`, `Lake.Toml.numeral`)
/// are read; 310 with the `AntiquotUse` kinds the families declare: `Lean.Doc.Parser.inline`,
/// `Lean.Doc.Parser.block`, `Lean.Parser.Term.structInstFields`; 312 at the merge of the family
/// `html`: the toolchain `def` records `Lean.Html.Syntax.interp` and `interpMany` its
/// `contentItemFn` evaluates by name, `src/native/html/parsers.rs`; 318 at the merge of the family
/// `crossref`: the node kinds `stacksTag`, `wikidataId`, `lmfdbId`, `pibaseId`, `dlmfId` and
/// `oeisId` its six functions build, `src/native/crossref/mod.rs`, each `Built`: Lean's
/// `mkNodeToken` makes the node, no parser information collects the kind; 319 at the merge of the
/// family `script`: the helper name `Mathlib.Tactic.Superscript.mkMapping`,
/// `src/native/script/mod.rs`, classified as a helper of the registry; 370 at the merge of the
/// family `verso_quot`: the 25 node kinds its `nodeWithAntiquot` uses build (`Inline.*`,
/// `Block.*`, `ListItem.item`, `DescItem.item`, `Inline.code`), each `Built`: the natives'
/// information is empty, no parser collects them; the 19 toolchain constants its Quot functions
/// run by name (`Const`); the bare names of the private constants `orderedListMarker` and
/// `unorderedListMarker`, the declarations `Lean.Parser.many`, `many1`, `optional` of the parser
/// aliases it applies, the private-name prefix of `Lean/DocString/Syntax.lean` and `Unit.unit`,
/// each `Other` with what it is; `src/native/verso_quot/`); 424 at the merge of the family `verso`:
/// the node kinds its functions build (`ArgVal.str`, `.ident`, `.num`, `LinkTarget.ref`,
/// `.url`, `versoCodeLine`, `versoLinkUrl`; `Kind`, collected by the toolchain's Verso
/// quotation constants), the 42 names of its helpers (`Other`, helpers of the registry, as
/// `mkMapping`; the porter's proposal to skip `HelperDef::name` in the scan was not taken: the
/// test's rule lists every literal) and five type names of its argument errors (`Other`);
/// `src/native/verso/`); 426 at W11 S2b: the modifier kinds `Lean.Parser.Command.public` (the
/// declarations' visibility, `src/env/context/decls.rs`) and `Lean.Parser.Command.meta` (the
/// `meta` check of the file's own parser declarations, `src/frontend/driver/`), each `Kind`;
/// 427 at W11 S4: the option `Elab.inServer` the initializer rule of parser aliases reads
/// (`src/frontend/alias.rs`); 431 at W11 S4b: the functions `Lean.mkIdent` and `Lean.Quote.quote`
/// of the closed set of antiquotation terms (`src/command/macro_eval.rs`) and the kind
/// `Lean.Parser.Command.declId` of its identifier coercion, and the namespace `Lean` of the
/// planted fault `MacroTermsUnscoped` (`src/frontend/driver/`); 471 at W11 S4f: the kinds
/// `Lean.Parser.Command.check` and `Lean.Parser.Command.universe` of `splitMutualPreamble`
/// (`src/env/context/mod.rs`) and the option `hygiene` read where a macro is defined
/// (`src/frontend/driver/effects.rs`); 472 at W11 S4f (instance 3): the attribute name `init`
/// of `src/frontend/initializers.rs`, its kinds `Lean.Parser.Term.nestedAction` and
/// `Lean.Parser.Term.structInstLVal` and its eight closed-set functions (482); 482 at W11 S4g
/// (instance 2): the kind `Lean.Option.registerOption` and the field name `deprecation?` of the
/// hand port `src/frontend/toolchain_macros.rs`, the module and namespace it resolves its
/// quotations in, and the closed-set function `Lean.Option.register` (487); 487 at W11 S4g
/// (instance 3): the module, namespace and opened namespace of `register_linter_set`'s hand
/// port, the kind `Lean.Parser.Command.eoi` its template reader skips, and the closed-set
/// function `Lean.Linter.registerSet` (492). Step S4h: the structure-instance kinds
/// `structInstField`, `structInstFieldDef` and the two toolchain types of the closed set's data
/// parameters (496); step S4h, entry 2: the kinds `Lean.Parser.Attr.extern`,
/// `Lean.Parser.Command.declModifiers`, `Lean.Parser.Command.declSig`, `Lean.Parser.Term.explicit`
/// and `term_=_` and the attribute names `csimp` and `implemented_by` that
/// `src/frontend/text_eval.rs` reads hatches of text evaluation with (503); step S4i: four toolchain
/// deriving classes and five names that `src/frontend/usercode.rs` reads (512). Step S4n: the
/// kinds `Lean.Parser.Term.forall` (`src/command/pdef/vars.rs`, the written type of a section
/// variable), `Lean.Parser.Command.deriving` and `Lean.Parser.Command.derivingClass`
/// (`src/frontend/driver/plain_checks.rs`, E4 of the plain elaboration context) (519); since
/// step S4n's entry 4 the kinds `Lean.Parser.Attr.instance`, `Lean.Parser.Command.classTk`,
/// `Lean.Parser.Command.extends`, `Lean.Parser.Command.optDeclSig`,
/// `Lean.Parser.Command.structParent` and `Lean.Parser.Term.typeSpec`
/// (`src/frontend/instances.rs`, the conclusion of an instance) (525); since instance 3 of step
/// S4n the attribute name `instance` of `attribute [-instance]` (`src/frontend/instances.rs`,
/// an erased instance) (526); step S4o: the kinds `Lean.Parser.Attr.default_instance`
/// (`Lean/Parser/Attr.lean:48`) and `Lean.Parser.Command.optDeriving`
/// (`Lean/Parser/Command.lean:242`) that `src/frontend/instances.rs` reads (the default-instance
/// attribute, the `deriving` clause of a type declaration) (528); step S4p: the class `SizeOf`
/// (`src/frontend/instances.rs`, the instance Lean makes for every type) (529); instance 3 of
/// step S4p: the kind `Lean.Parser.Attr.class` (`Lean/Parser/Attr.lean:46`) that
/// `src/frontend/instances.rs` reads (`attribute [class]` given by hand, entry 2) (530);
/// step S4r: the type constant `Lean.Parser.Token` (`Lean/Parser/Types.lean:37`, `abbrev
/// Token := String`) that `src/command/pdef/accept.rs` unfolds (531); step S4s: the list of the
/// toolchain's deriving classes left `src/frontend/usercode.rs` (a `deriving` clause registers no
/// user code whatever its class), so `Lean.ToExpr` is no literal any more, and `Lean.FromJson`,
/// `Lean.ToJson`, `Lean.Server.RpcEncodable` are read by `src/frontend/instances.rs` (530);
/// step S4t: the kinds `Lean.Parser.Term.letRecDecl` (`Lean/Parser/Term.lean:839`) and
/// `Lean.Parser.Command.computedField` (`Lean/Parser/Command.lean:244`) whose declared names
/// the tracker records as written auxiliary names (`src/env/context/mod.rs`, `env::generated`
/// rule (a)) (532); step S4v: the kind `Lean.Parser.Command.genInjectiveTheorems`
/// (`Lean/Parser/Command.lean:1045`) whose target the tracker records as a touched constant
/// (`src/env/context/mod.rs`, `env::generated` rule (f)) (533); two literals of its later runs
/// (535); its eighth run: the kind `Lean.Parser.Command.example` (`src/env/context/decls.rs`, an
/// element of a `mutual` block of definitions) (536), and the kind
/// `Lean.Parser.Term.withDeclName` (`src/env/context/record.rs`, `Lean/Parser/Term.lean:929`:
/// the term that sets the declaration name) (537); step S4w: its parts 3f and 3g brought the
/// placeholder name `mutual` (`src/env/context/mutual.rs`) (538) and the kind
/// `Lean.Parser.Command.nonrec` (`src/env/context/decls.rs`, `Lean/Parser/Command.lean:98`: the
/// modifier Lean refuses in a `mutual` block of two or more definitions) (539); package 9 of
/// step S4w, fix turn 3: four constants that `command::macro_code` names for what a compiled
/// body generates (`Lean.Name.str`, `Lean.Syntax.isOfKind`, `Lean.Syntax.node`,
/// `Lean.addMacroScope`: the modules of what a body names) and the kind
/// `Lean.Parser.Command.computedFields` (`src/env/context/mutual.rs`,
/// `Lean/Parser/Command.lean:246`: an inductive type with it makes a `mutual` block) (544);
/// its fix turn 6: `command::macro_code` is gone, and with it the names of Lean's functions,
/// types, tokens and node kinds that only it read, and the attribute name `macro` that rule E
/// exempted (527); its fix turn 7: the category `attr`, whose parsers' kinds rule E asks for
/// (`src/frontend/driver/effects.rs`) (528); step S4w, part B: the kinds `Lean.Parser.Term.show`
/// and `Lean.Parser.Termination.suffix`, in which a universe name counts for no use
/// (`src/env/context/refused.rs`) (530).
const KEYED_COUNT: usize = 538;

/// The files whose qualified string literals are declaration names (see the module doc).
const TABLE_FILES: [&str; 3] = [
    "src/grammar/natives.rs",
    "src/engine/table.rs",
    "src/engine/algebra.rs",
];

/// The roots of the names read in any string literal.
const QUALIFIED: [&str; 13] = [
    "Lean.",
    // The `Init` constants the evaluators name (step S4f, finding B6: `Bool.true`, `Bool.false`
    // of `src/command/pdef/elab.rs`; `Pure.pure` has no reader since step S4w).
    "Pure.",
    "Bool.",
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

/// The registry's family modules (W10, `src/native/<family>/`): like the [`TABLE_FILES`], the
/// declaration names of their natives and function maps (the first argument of the
/// specification constructors `primitive(…)` / `opaque(…)` and the `id: …` of a function map)
/// are declaration names, not kinds, gated against the dump by `tests/grammar_natives.rs`, the
/// unit tests `registry_is_closed` (embedded toolchain grammar, `fn_types.out`) and
/// `tests/engine_fn_types.rs`: they are not read. Every other literal of these modules (the
/// kinds their information and functions build) is.
const REGISTRY_DIR: &str = "src/native/";

/// The forms whose string literal is a registry declaration name ([`REGISTRY_DIR`]).
const REGISTRY_DECLARATIONS: [&str; 3] = ["primitive(", "opaque(", "id:"];

/// `code` with the content of every registry declaration name blanked ([`REGISTRY_DIR`]).
fn strip_registry_declarations(code: &str) -> String {
    let mut out = code.to_owned();
    for form in REGISTRY_DECLARATIONS {
        let mut from = 0;
        while let Some(off) = out[from..].find(form) {
            let at = from + off;
            from = at + form.len();
            let preceded = out[..at].chars().next_back().is_some_and(is_ident_char);
            if preceded {
                continue;
            }
            let rest = &out[from..];
            let Some(literal) = literal_at(rest) else {
                continue;
            };
            let start = from + (rest.len() - rest.trim_start().len()) + 1;
            let end = start + literal.len();
            out.replace_range(start..end, "");
        }
    }
    out
}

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
    let code = if rel.starts_with(REGISTRY_DIR) {
        strip_registry_declarations(&code)
    } else {
        code
    };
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

/// The decision table of the toolchain's command kinds (step S4f, entry 1 (b)).
const DECISIONS_FILE: &str = "src/frontend/decisions.rs";

/// The command kinds of the shipped `data/core.cmdkinds.jsonl`: a literal of
/// [`DECISIONS_FILE`] that is one of them is classified by the data.
fn decided_kinds() -> BTreeSet<Name> {
    embedded::CORE_CMDKINDS
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| v["kind"].as_str().and_then(|k| Name::from_display(k).ok()))
        .collect()
}

/// The difference between a scan and a classification: (found but not listed, listed but not
/// found).
fn unclassified(
    scan: &BTreeMap<String, BTreeSet<String>>,
    keyed: &[(&str, Is)],
) -> (Vec<String>, Vec<String>) {
    let listed: BTreeSet<&str> = keyed.iter().map(|(k, _)| *k).collect();
    let decided = decided_kinds();
    let new = scan
        .keys()
        .filter(|k| !listed.contains(k.as_str()))
        // A key of the decision table of the toolchain's command kinds that no other file
        // names: a kind of `data/core.cmdkinds.jsonl` (the table is checked against the data
        // both ways by the unit test `every_toolchain_kind_has_one_decision`).
        .filter(|k| {
            !(scan[*k].iter().all(|f| f == DECISIONS_FILE)
                && Name::from_display(k).is_ok_and(|n| decided.contains(&n)))
        })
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
/// exactly those; test modules and comments are not read, nor the declaration names of a
/// registry family module (W10 S0a2), whose other literals are.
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
    // A registry family module: its declaration names are not read, its kinds are.
    let family = r#"
static NATIVES: &[NativeDef] = &[NativeDef {
    spec: opaque(
        "Lean.Parser.plantedDeclaration",
        &[],
    ),
    info: |_| Ok(ParserInfo::node(Name::dotted("Lean.Parser.Command.plantedFive"), &e())),
}];
static FN_MAPS: &[FnMapDef] = &[FnMapDef { id: "Lean.Parser.plantedFn", func: None }];
const KIND: &str = "Mathlib.Tactic.plantedSix";
"#;
    let mut scan = scan_crate();
    scan_text("src/planted.rs", planted, &mut scan);
    scan_text("src/native/planted/mod.rs", family, &mut scan);
    let (new, stale) = unclassified(&scan, KEYED);
    assert!(stale.is_empty(), "{stale:#?}");
    assert_eq!(
        new,
        [
            "Lean.Parser.Command.plantedFive (src/native/planted/mod.rs)",
            "Lean.Parser.Command.plantedOne (src/planted.rs)",
            "Lean.Parser.Command.plantedThree (src/planted.rs)",
            "Mathlib.Tactic.plantedFour (src/planted.rs)",
            "Mathlib.Tactic.plantedSix (src/native/planted/mod.rs)",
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
