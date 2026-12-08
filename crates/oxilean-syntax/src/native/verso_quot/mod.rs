//! **The Verso quotation grammar** (family `verso_quot` of the registry, [`crate::native::registry`]; track T-vquot).
//!
//! Members (decision N2.4): the 34 hand-written parsers of `Lean/DocString/Syntax.lean` (an own family: that file calls nothing of `DocString/Parser.lean`).
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] (specification and information unchanged), every native
//! `NotPorted` (its function the named gap); the track ported them here (steps Q1, Q2). Owned by the track alone
//! (decision N2.6).
//!
//! Every one of them has the empty information: `{ fn := … }` (`Inline.*`, `Block.*`,
//! `ListItem.item`, `DescItem.item`, `inline`, `block`), `onFirstUse p = { fn := … }`
//! (`Syntax.lean:61-62`), and `atomOf s`, `charRun ch`, `bulletAtom`, `numberAtom` =
//! `tokenWithAntiquot { fn := … }` (`tokenWithAntiquot` keeps the information); `inlineCode`,
//! `metadataContentsLit` and `descItemMarker` are `onFirstUse fun _ => …`. `metadataContentsLit`,
//! `inline`, `block` and `inlineCode` apply `mkAntiquot` in their functions only (decision N4.1,
//! F7; `inlineCode` by the orchestrator's decision for step Q1: its `nodeWithAntiquot` is inside
//! the opaque, `Syntax.lean:629`), so their information stays the empty one; their
//! `AntiquotUse`s (`in_info: false`) are declared for the function side.
//!
//! **Step Q1** (`Syntax.lean:61-62, 370-640`) ported, each in its module: [`metadata`]
//! (`onFirstUse`, `metadataContentsLit`), [`atoms`] (`atomOf`, `charRun`, `bulletAtom`,
//! `numberAtom`, `descItemMarker`), [`delims`] (`runLength`, `matchingDelimiterLengths`,
//! `inlineCode`). The private `matchingDelimiterLengths` (a `ParserFn`, neither a native nor a
//! grammar constant) is declared as a helper (the `helpers` of [`FAMILY`]) so that the oracle cases can name it.
//! The grammar-data constants of the range (`ArgVal.*`, `argVal`, `Arg.*`, `arg`,
//! `LinkTarget.*`, `linkTarget`, the markers and delimiters) are records of the dump compiled
//! from data; they need only `onFirstUse` and the atoms.
//!
//! **Step Q2** (`Syntax.lean:632-850, 852-989`) ported the two `mutual` blocks of Quot functions
//! and the 26 natives that are `{ fn := xQuot }`: [`inline_quot`] (`inline`, `Inline.*`),
//! [`block_quot`] (`block`, `Block.*`, `ListItem.item`, `DescItem.item`), with the combinators
//! of [`combinators`] (the toolchain's `many`/`many1`/`optional` through the parser alias table,
//! see there) and the 26 [`AntiquotUse`]s of [`antiquots`] (`inline`/`block` and one per
//! `nodeWithAntiquot`). Every native of the family is `Ported`. The recursion `inlineQuot` /
//! `blockQuot` runs under [`crate::native::guard::native_depth_guard`].
//!
//! **Planted faults** (gate G-ORC; [`crate::native::faults::active`] with the family
//! [`FAMILY_NAME`]; `tests/native_verso_quot_faults.rs` switches each on and names the cases it
//! must break):
//!
//! | fault | native | what changes |
//! |---|---|---|
//! | [`FAULT_NO_PERCENTS`] | `metadataContentsLit` | `%%%` is not added to the token table (the fault N7 names for the family) |
//! | [`FAULT_ATOM_OF_POS`] | `atomOf` | the error is reported where the scan stopped, not at the start |
//! | [`FAULT_CHAR_RUN_ONE`] | `charRun` | one character instead of a run |
//! | [`FAULT_BULLET_NO_PLUS`] | `bulletAtom` | `+` is refused |
//! | [`FAULT_NUMBER_NO_PAREN`] | `numberAtom` | `)` is refused after the digits |
//! | [`FAULT_DESC_NOT_ATOMIC`] | `descItemMarker` | `atomic` dropped |
//! | [`FAULT_MDL_CLOSER_LENGTH`] | `matchingDelimiterLengths` | the message writes the closer's length |
//! | [`FAULT_INLINE_CODE_NO_ANTIQUOT`] | `inlineCode` | the antiquotation of `nodeWithAntiquot` dropped |
//! | [`FAULT_ON_FIRST_USE_ATOMIC`] | `onFirstUse` | the parser is wrapped in `atomic` |
//! | [`FAULT_INLINE_NO_ANTIQUOT`], [`FAULT_BLOCK_NO_ANTIQUOT`] | `inline`, `block` | the `withAntiquotFn` antiquotation dropped |
//! | `FAULT_<X>_NO_ANTIQUOT` (24: [`FAULT_TEXT_NO_ANTIQUOT`] … [`FAULT_COMMAND_NO_ANTIQUOT`]) | each `Inline.*`, `Block.*`, `ListItem.item`, `DescItem.item` | the antiquotation of its `nodeWithAntiquot` dropped |
//! | [`FAULT_MATH_NOT_ATOMIC`] | `inline` (`mathQuot`) | `atomic` dropped around `displayMathQuot` |

pub mod antiquots;
pub mod atoms;
pub mod block_quot;
pub mod combinators;
pub mod delims;
pub mod inline_quot;
pub mod metadata;

pub use block_quot::{
    FAULT_BLOCKQUOTE_NO_ANTIQUOT, FAULT_BLOCK_NO_ANTIQUOT, FAULT_CODEBLOCK_NO_ANTIQUOT,
    FAULT_COMMAND_NO_ANTIQUOT, FAULT_DESC_ITEM_NO_ANTIQUOT, FAULT_DIRECTIVE_NO_ANTIQUOT,
    FAULT_DL_NO_ANTIQUOT, FAULT_FOOTNOTE_REF_NO_ANTIQUOT, FAULT_HEADER_NO_ANTIQUOT,
    FAULT_LINK_REF_NO_ANTIQUOT, FAULT_LIST_ITEM_NO_ANTIQUOT, FAULT_METADATA_BLOCK_NO_ANTIQUOT,
    FAULT_OL_NO_ANTIQUOT, FAULT_PARA_NO_ANTIQUOT, FAULT_UL_NO_ANTIQUOT,
};
pub use inline_quot::{
    FAULT_BOLD_NO_ANTIQUOT, FAULT_DISPLAY_MATH_NO_ANTIQUOT, FAULT_EMPH_NO_ANTIQUOT,
    FAULT_FOOTNOTE_NO_ANTIQUOT, FAULT_IMAGE_NO_ANTIQUOT, FAULT_INLINE_MATH_NO_ANTIQUOT,
    FAULT_INLINE_NO_ANTIQUOT, FAULT_LINEBREAK_NO_ANTIQUOT, FAULT_LINK_NO_ANTIQUOT,
    FAULT_MATH_NOT_ATOMIC, FAULT_ROLE_NO_ANTIQUOT, FAULT_TEXT_NO_ANTIQUOT,
};

use super::registry::{
    fn_value, opaque, param, AntiquotBehavior, AntiquotUse, Family, FnArgs, HelperDef, InfoArgs,
    NativeDef, NativeFunc,
};
use crate::grammar::combinators::default_info;
use crate::grammar::{CompileError, ParamKind, Value};
use crate::parser::{Parser, ParserFn, ParserInfo};

/// The family's name in the registry and in its planted faults.
pub const FAMILY_NAME: &str = "verso_quot";
/// Fault: `metadataContentsLit` without `%%%` in the token table.
pub const FAULT_NO_PERCENTS: &str = "no-percents";
/// Fault: `atomOf` reports its error where the scan stopped.
pub const FAULT_ATOM_OF_POS: &str = "atom-of-error-pos";
/// Fault: `charRun` reads one character.
pub const FAULT_CHAR_RUN_ONE: &str = "char-run-one";
/// Fault: `bulletAtom` refuses `+`.
pub const FAULT_BULLET_NO_PLUS: &str = "bullet-no-plus";
/// Fault: `numberAtom` refuses `)`.
pub const FAULT_NUMBER_NO_PAREN: &str = "number-no-paren";
/// Fault: `descItemMarker` without `atomic`.
pub const FAULT_DESC_NOT_ATOMIC: &str = "desc-not-atomic";
/// Fault: `matchingDelimiterLengths` writes the closer's length in its message.
pub const FAULT_MDL_CLOSER_LENGTH: &str = "mdl-closer-length";
/// Fault: `inlineCode` without the antiquotation of `nodeWithAntiquot`.
pub const FAULT_INLINE_CODE_NO_ANTIQUOT: &str = "inline-code-no-antiquot";
/// Fault: `onFirstUse` wraps the parser in `atomic`.
pub const FAULT_ON_FIRST_USE_ATOMIC: &str = "on-first-use-atomic";

/// Whether the planted fault `id` of the family is on for this thread (never without the unit
/// tests and `instrument-faults`).
fn fault(id: &'static str) -> bool {
    super::faults::active(FAMILY_NAME, id)
}

/// `metadataContentsLit`'s antiquotation (`Syntax.lean:514`): `mkAntiquot "metadataContents"
/// ``Lean.Parser.Term.structInstFields` under `withAntiquot` (behaviour `takeLongest`).
pub const METADATA_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "metadataContents",
    kind: "Lean.Parser.Term.structInstFields",
    anonymous: true,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:514",
};

/// `inlineCode`'s antiquotation (`Syntax.lean:629`): `nodeWithAntiquot "code"
/// `Lean.Doc.Parser.Inline.code …` applies `mkAntiquot "code" Inline.code (anonymous := false)`
/// (`Lean/Parser/Basic.lean:1936-1937`) under `withAntiquot`; the information is `onFirstUse`'s
/// (empty), so `in_info` is false.
pub const CODE_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "code",
    kind: "Lean.Doc.Parser.Inline.code",
    anonymous: false,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: false,
    lean: "Lean/DocString/Syntax.lean:629",
};

/// The family `verso_quot` of the registry.
pub static FAMILY: Family = Family {
    name: "verso_quot",
    natives: NATIVES,
    fn_maps: &[],
    helpers: HELPERS,
};

/// The helpers of the family: Lean functions an oracle case names that are no native and no
/// constant of the grammar data.
static HELPERS: &[HelperDef] = &[HelperDef {
    name: "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.matchingDelimiterLengths",
    lean: "Lean/DocString/Syntax.lean:605-622",
    build: matching_delimiter_lengths_builder,
}];

/// `matchingDelimiterLengths (delim : Parser) (ch : Char) (contents : Parser) : ParserFn`.
fn matching_delimiter_lengths_builder(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    Ok(fn_value(delims::matching_delimiter_lengths(
        a.p(0)?,
        a.ch(1)?,
        a.p(2)?,
    )))
}

fn atom_of_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(atoms::atom_of(a.s(0)?))
}

fn char_run_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(atoms::char_run(a.ch(0)?))
}

fn bullet_atom_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(atoms::bullet_atom())
}

fn number_atom_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(atoms::number_atom())
}

fn desc_item_marker_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(atoms::desc_item_marker())
}

fn inline_code_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    delims::inline_code()
}

fn metadata_contents_lit_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    metadata::metadata_contents_lit()
}

fn on_first_use_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    metadata::on_first_use(a.function(0)?)
}

fn block_blockquote_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::blockquote_quot()
}

fn block_codeblock_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::codeblock_quot()
}

fn block_command_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::command_quot()
}

fn block_directive_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::directive_quot()
}

fn block_dl_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::dl_quot()
}

fn block_footnote_ref_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::footnote_ref_quot()
}

fn block_header_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::header_quot()
}

fn block_link_ref_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::link_ref_quot()
}

fn block_metadata_block_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::metadata_quot()
}

fn block_ol_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::ol_quot()
}

fn block_para_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::para_quot()
}

fn block_ul_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::ul_quot()
}

fn descitem_item_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::desc_item_quot()
}

fn inline_bold_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::bold_quot()
}

fn inline_display_math_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::display_math_quot()
}

fn inline_emph_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::emph_quot()
}

fn inline_footnote_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::footnote_quot()
}

fn inline_image_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::image_quot()
}

fn inline_inline_math_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::inline_math_quot()
}

fn inline_linebreak_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::linebreak_quot()
}

fn inline_link_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::link_quot()
}

fn inline_role_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::role_quot()
}

fn inline_text_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::text_quot()
}

fn listitem_item_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::list_item()
}

fn block_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    block_quot::block()
}

fn inline_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    inline_quot::inline()
}

static NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.blockquote", &[]),
        lean: "Lean/DocString/Syntax.lean:886",
        info: empty_info,
        func: NativeFunc::Ported(block_blockquote_builder),
        antiquots: &[antiquots::BLOCKQUOTE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.codeblock", &[]),
        lean: "Lean/DocString/Syntax.lean:917",
        info: empty_info,
        func: NativeFunc::Ported(block_codeblock_builder),
        antiquots: &[antiquots::CODEBLOCK_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.command", &[]),
        lean: "Lean/DocString/Syntax.lean:984",
        info: empty_info,
        func: NativeFunc::Ported(block_command_builder),
        antiquots: &[antiquots::COMMAND_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.directive", &[]),
        lean: "Lean/DocString/Syntax.lean:950",
        info: empty_info,
        func: NativeFunc::Ported(block_directive_builder),
        antiquots: &[antiquots::DIRECTIVE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.dl", &[]),
        lean: "Lean/DocString/Syntax.lean:881",
        info: empty_info,
        func: NativeFunc::Ported(block_dl_builder),
        antiquots: &[antiquots::DL_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.footnote_ref", &[]),
        lean: "Lean/DocString/Syntax.lean:968",
        info: empty_info,
        func: NativeFunc::Ported(block_footnote_ref_builder),
        antiquots: &[antiquots::FOOTNOTE_REF_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.header", &[]),
        lean: "Lean/DocString/Syntax.lean:958",
        info: empty_info,
        func: NativeFunc::Ported(block_header_builder),
        antiquots: &[antiquots::HEADER_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.link_ref", &[]),
        lean: "Lean/DocString/Syntax.lean:963",
        info: empty_info,
        func: NativeFunc::Ported(block_link_ref_builder),
        antiquots: &[antiquots::LINK_REF_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.metadata_block", &[]),
        lean: "Lean/DocString/Syntax.lean:973",
        info: empty_info,
        func: NativeFunc::Ported(block_metadata_block_builder),
        antiquots: &[antiquots::METADATA_BLOCK_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.ol", &[]),
        lean: "Lean/DocString/Syntax.lean:878",
        info: empty_info,
        func: NativeFunc::Ported(block_ol_builder),
        antiquots: &[antiquots::OL_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.para", &[]),
        lean: "Lean/DocString/Syntax.lean:872",
        info: empty_info,
        func: NativeFunc::Ported(block_para_builder),
        antiquots: &[antiquots::PARA_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Block.ul", &[]),
        lean: "Lean/DocString/Syntax.lean:875",
        info: empty_info,
        func: NativeFunc::Ported(block_ul_builder),
        antiquots: &[antiquots::UL_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.DescItem.item", &[]),
        lean: "Lean/DocString/Syntax.lean:864",
        info: empty_info,
        func: NativeFunc::Ported(descitem_item_builder),
        antiquots: &[antiquots::DESC_ITEM_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.bold", &[]),
        lean: "Lean/DocString/Syntax.lean:713",
        info: empty_info,
        func: NativeFunc::Ported(inline_bold_builder),
        antiquots: &[antiquots::BOLD_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.display_math", &[]),
        lean: "Lean/DocString/Syntax.lean:732",
        info: empty_info,
        func: NativeFunc::Ported(inline_display_math_builder),
        antiquots: &[antiquots::DISPLAY_MATH_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.emph", &[]),
        lean: "Lean/DocString/Syntax.lean:704",
        info: empty_info,
        func: NativeFunc::Ported(inline_emph_builder),
        antiquots: &[antiquots::EMPH_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.footnote", &[]),
        lean: "Lean/DocString/Syntax.lean:755",
        info: empty_info,
        func: NativeFunc::Ported(inline_footnote_builder),
        antiquots: &[antiquots::FOOTNOTE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.image", &[]),
        lean: "Lean/DocString/Syntax.lean:748",
        info: empty_info,
        func: NativeFunc::Ported(inline_image_builder),
        antiquots: &[antiquots::IMAGE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.inline_math", &[]),
        lean: "Lean/DocString/Syntax.lean:729",
        info: empty_info,
        func: NativeFunc::Ported(inline_inline_math_builder),
        antiquots: &[antiquots::INLINE_MATH_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.linebreak", &[]),
        lean: "Lean/DocString/Syntax.lean:756",
        info: empty_info,
        func: NativeFunc::Ported(inline_linebreak_builder),
        antiquots: &[antiquots::LINEBREAK_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.link", &[]),
        lean: "Lean/DocString/Syntax.lean:738",
        info: empty_info,
        func: NativeFunc::Ported(inline_link_builder),
        antiquots: &[antiquots::LINK_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.role", &[]),
        lean: "Lean/DocString/Syntax.lean:773",
        info: empty_info,
        func: NativeFunc::Ported(inline_role_builder),
        antiquots: &[antiquots::ROLE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.Inline.text", &[]),
        lean: "Lean/DocString/Syntax.lean:697",
        info: empty_info,
        func: NativeFunc::Ported(inline_text_builder),
        antiquots: &[antiquots::TEXT_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.ListItem.item", &[]),
        lean: "Lean/DocString/Syntax.lean:856",
        info: empty_info,
        func: NativeFunc::Ported(listitem_item_builder),
        antiquots: &[antiquots::LIST_ITEM_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.block", &[]),
        lean: "Lean/DocString/Syntax.lean:989",
        info: empty_info,
        func: NativeFunc::Ported(block_builder),
        antiquots: &[antiquots::BLOCK_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.inline", &[]),
        lean: "Lean/DocString/Syntax.lean:778",
        info: empty_info,
        func: NativeFunc::Ported(inline_builder),
        antiquots: &[antiquots::INLINE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.atomOf",
            &[param("s", ParamKind::Str)],
        ),
        lean: "Lean/DocString/Syntax.lean:461-470",
        info: empty_info,
        func: NativeFunc::Ported(atom_of_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.bulletAtom",
            &[],
        ),
        lean: "Lean/DocString/Syntax.lean:483-492",
        info: empty_info,
        func: NativeFunc::Ported(bullet_atom_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.charRun",
            &[param("ch", ParamKind::Char)],
        ),
        lean: "Lean/DocString/Syntax.lean:474-479",
        info: empty_info,
        func: NativeFunc::Ported(char_run_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.descItemMarker",
            &[],
        ),
        lean: "Lean/DocString/Syntax.lean:546-547",
        info: empty_info,
        func: NativeFunc::Ported(desc_item_marker_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.inlineCode",
            &[],
        ),
        lean: "Lean/DocString/Syntax.lean:628-630",
        info: empty_info,
        func: NativeFunc::Ported(inline_code_builder),
        antiquots: &[CODE_ANTIQUOT],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.metadataContentsLit",
            &[],
        ),
        lean: "Lean/DocString/Syntax.lean:511-515",
        info: empty_info,
        func: NativeFunc::Ported(metadata_contents_lit_builder),
        antiquots: &[METADATA_ANTIQUOT],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.numberAtom",
            &[],
        ),
        lean: "Lean/DocString/Syntax.lean:496-502",
        info: empty_info,
        func: NativeFunc::Ported(number_atom_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.onFirstUse",
            &[param("p", ParamKind::Function)],
        ),
        lean: "Lean/DocString/Syntax.lean:61-62",
        info: empty_info,
        func: NativeFunc::Ported(on_first_use_builder),
        antiquots: &[],
    },
];

/// The empty information (`{ fn := … }`, `onFirstUse`, `tokenWithAntiquot { fn := … }`).
fn empty_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(default_info())
}
