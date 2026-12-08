//! **The block Quot functions** (`Lean/DocString/Syntax.lean:780-850`, the second `mutual` block;
//! step Q2): `blockQuot`, `paraQuot`, `listItemQuot`, `descItemQuot`, `ulQuot`, `olQuot`, `dlQuot`,
//! `blockquoteQuot`, `codeblockQuot`, `directiveQuot`, `headerQuot`, `linkRefQuot`,
//! `footnoteRefQuot`, `metadataQuot`, `commandQuot`, and the constants `ListItem.item` (`:856`),
//! `DescItem.item` (`:864`), `Block.*` (`:870-986`) and `block` (`:989`) that are `{ fn := xQuot
//! }` (`ListItem.item` = `{ fn := listItemQuot listMarker }`).
//!
//! Built like [`super::inline_quot`]: [`block_quot`] is a plain function reached by its pointer,
//! every Quot function is built once and kept in its own cell.
//!
//! **Recursion**: [`block_quot`] runs one level deeper under
//! [`crate::native::guard::native_depth_guard`] (decision N3.5): the block nesting (list items,
//! description items, block quotes, directives → `many (atomic blockQuot)` → `blockQuot`)
//! follows the input; at [`crate::parser::ParserState::max_depth`] it is the named gap `depth
//! limit` where Lean goes on (a list of `n` items nests `n` deep, the author's README of AQ2).

use super::antiquots::{
    BLOCKQUOTE_ANTIQUOT, BLOCK_ANTIQUOT, CODEBLOCK_ANTIQUOT, COMMAND_ANTIQUOT, DESC_ITEM_ANTIQUOT,
    DIRECTIVE_ANTIQUOT, DL_ANTIQUOT, FOOTNOTE_REF_ANTIQUOT, HEADER_ANTIQUOT, LINK_REF_ANTIQUOT,
    LIST_ITEM_ANTIQUOT, METADATA_BLOCK_ANTIQUOT, OL_ANTIQUOT, PARA_ANTIQUOT, UL_ANTIQUOT,
};
use super::atoms::{atom_of, desc_item_marker};
use super::combinators::{
    alt, constant, leaf, many, many1, node_with_antiquot, optional, private_constant, seq,
};
use super::fault;
use super::inline_quot::inline_quot;
use super::metadata::metadata_contents_lit;
use crate::engine::choice::atomic_fn;
use crate::engine::gaps::not_implemented_fn;
use crate::grammar::CompileError;
use crate::name::Name;
use crate::native::guard::native_depth_guard;
use crate::parser::{ParserContext, ParserFn, ParserState};
use std::sync::{Arc, OnceLock};

/// Fault: `block` without its antiquotation (`withAntiquotFn` dropped, the alternatives alone).
pub const FAULT_BLOCK_NO_ANTIQUOT: &str = "block-no-antiquot";
/// Fault: `Block.para` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_PARA_NO_ANTIQUOT: &str = "para-no-antiquot";
/// Fault: `ListItem.item` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_LIST_ITEM_NO_ANTIQUOT: &str = "list-item-no-antiquot";
/// Fault: `DescItem.item` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_DESC_ITEM_NO_ANTIQUOT: &str = "desc-item-no-antiquot";
/// Fault: `Block.ul` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_UL_NO_ANTIQUOT: &str = "ul-no-antiquot";
/// Fault: `Block.ol` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_OL_NO_ANTIQUOT: &str = "ol-no-antiquot";
/// Fault: `Block.dl` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_DL_NO_ANTIQUOT: &str = "dl-no-antiquot";
/// Fault: `Block.blockquote` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_BLOCKQUOTE_NO_ANTIQUOT: &str = "blockquote-no-antiquot";
/// Fault: `Block.codeblock` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_CODEBLOCK_NO_ANTIQUOT: &str = "codeblock-no-antiquot";
/// Fault: `Block.directive` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_DIRECTIVE_NO_ANTIQUOT: &str = "directive-no-antiquot";
/// Fault: `Block.header` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_HEADER_NO_ANTIQUOT: &str = "header-no-antiquot";
/// Fault: `Block.link_ref` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_LINK_REF_NO_ANTIQUOT: &str = "link-ref-no-antiquot";
/// Fault: `Block.footnote_ref` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_FOOTNOTE_REF_NO_ANTIQUOT: &str = "footnote-ref-no-antiquot";
/// Fault: `Block.metadata_block` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_METADATA_BLOCK_NO_ANTIQUOT: &str = "metadata-block-no-antiquot";
/// Fault: `Block.command` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_COMMAND_NO_ANTIQUOT: &str = "command-no-antiquot";

/// A Quot function, built once.
type Cell = OnceLock<Result<ParserFn, CompileError>>;

/// The function kept in `cell` (built by `build` at the first use).
fn cached(
    cell: &'static Cell,
    build: fn() -> Result<ParserFn, CompileError>,
) -> Result<ParserFn, CompileError> {
    cell.get_or_init(build).clone()
}

/// `atomic { fn := blockQuot }`.
fn atomic_block() -> ParserFn {
    atomic_fn(leaf(block_quot))
}

/// `atomic { fn := inlineQuot }`.
fn atomic_inline() -> ParserFn {
    atomic_fn(leaf(inline_quot))
}

static BLOCK: Cell = OnceLock::new();

/// `blockQuot` (`Syntax.lean:782-792`): `withAntiquotFn (mkAntiquot "block"
/// `Lean.Doc.Parser.block (isPseudoKind := true)).fn alts.fn (antiquotBehavior := .acceptLhs)`,
/// `alts` = `ul <|> ol <|> dl <|> blockquote <|> codeblock <|> directive <|> header <|>
/// footnoteRef <|> linkRef <|> metadata <|> command <|> para` (each `{ fn := xQuot }`;
/// right-associative). Recursive: one level of [`native_depth_guard`].
pub fn block_quot(c: &ParserContext, s: &mut ParserState) {
    native_depth_guard(c, s, |c, s| match BLOCK.get_or_init(build_block) {
        Ok(f) => f(c, s),
        // Never reached: the native's builder asks the same cell first and reports the error.
        Err(_) => not_implemented_fn(Name::dotted("Lean.Doc.Parser.block"))(c, s),
    });
}

fn build_block() -> Result<ParserFn, CompileError> {
    let alts = alt(vec![
        ul_quot()?,
        ol_quot()?,
        dl_quot()?,
        blockquote_quot()?,
        codeblock_quot()?,
        directive_quot()?,
        header_quot()?,
        footnote_ref_quot()?,
        link_ref_quot()?,
        metadata_quot()?,
        command_quot()?,
        para_quot()?,
    ]);
    let with = BLOCK_ANTIQUOT.function(None, alts.clone())?;
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_BLOCK_NO_ANTIQUOT) {
            // Planted fault (G-ORC): the antiquotation of `blockQuot` dropped.
            alts(c, s);
        } else {
            with(c, s);
        }
    }))
}

/// The function of the constant `Lean.Doc.Parser.block` (`Syntax.lean:989`): `{ fn :=
/// blockQuot }`.
pub fn block() -> Result<ParserFn, CompileError> {
    cached(&BLOCK, build_block)?;
    Ok(leaf(block_quot))
}

static PARA: Cell = OnceLock::new();

/// `paraQuot` (`Syntax.lean:794-795`): `nodeWithAntiquot "para" `Lean.Doc.Parser.Block.para
/// (many1 (atomic { fn := inlineQuot }))`.
pub fn para_quot() -> Result<ParserFn, CompileError> {
    cached(&PARA, || {
        node_with_antiquot(
            &PARA_ANTIQUOT,
            many1(atomic_inline()),
            FAULT_PARA_NO_ANTIQUOT,
        )
    })
}

/// `listItemQuot marker` (`Syntax.lean:797-799`): `nodeWithAntiquot "ListItem.item"
/// `Lean.Doc.Parser.ListItem.item (marker >> many (atomic { fn := blockQuot }))`.
fn list_item_quot(marker: ParserFn) -> Result<ParserFn, CompileError> {
    node_with_antiquot(
        &LIST_ITEM_ANTIQUOT,
        seq(vec![marker, many(atomic_block())]),
        FAULT_LIST_ITEM_NO_ANTIQUOT,
    )
}

static LIST_ITEM: Cell = OnceLock::new();

/// The function of the constant `ListItem.item` (`Syntax.lean:856`): `{ fn := listItemQuot
/// listMarker }`.
pub fn list_item() -> Result<ParserFn, CompileError> {
    cached(&LIST_ITEM, || {
        list_item_quot(constant("Lean.Doc.Parser.listMarker"))
    })
}

static DESC_ITEM: Cell = OnceLock::new();

/// `descItemQuot` (`Syntax.lean:801-804`): `nodeWithAntiquot "DescItem.item"
/// `Lean.Doc.Parser.DescItem.item (descItemMarker >> many (atomic { fn := inlineQuot }) >> many
/// (atomic { fn := blockQuot }))`.
pub fn desc_item_quot() -> Result<ParserFn, CompileError> {
    cached(&DESC_ITEM, || {
        node_with_antiquot(
            &DESC_ITEM_ANTIQUOT,
            seq(vec![
                desc_item_marker(),
                many(atomic_inline()),
                many(atomic_block()),
            ]),
            FAULT_DESC_ITEM_NO_ANTIQUOT,
        )
    })
}

static UL: Cell = OnceLock::new();

/// `ulQuot` (`Syntax.lean:806-808`): `nodeWithAntiquot "ul" `Lean.Doc.Parser.Block.ul (many1
/// (atomic { fn := listItemQuot unorderedListMarker }))`.
pub fn ul_quot() -> Result<ParserFn, CompileError> {
    cached(&UL, || {
        let item = list_item_quot(private_constant("Lean.Doc.Parser.unorderedListMarker"))?;
        node_with_antiquot(&UL_ANTIQUOT, many1(atomic_fn(item)), FAULT_UL_NO_ANTIQUOT)
    })
}

static OL: Cell = OnceLock::new();

/// `olQuot` (`Syntax.lean:810-812`): `nodeWithAntiquot "ol" `Lean.Doc.Parser.Block.ol (many1
/// (atomic { fn := listItemQuot orderedListMarker }))`.
pub fn ol_quot() -> Result<ParserFn, CompileError> {
    cached(&OL, || {
        let item = list_item_quot(private_constant("Lean.Doc.Parser.orderedListMarker"))?;
        node_with_antiquot(&OL_ANTIQUOT, many1(atomic_fn(item)), FAULT_OL_NO_ANTIQUOT)
    })
}

static DL: Cell = OnceLock::new();

/// `dlQuot` (`Syntax.lean:814-815`): `nodeWithAntiquot "dl" `Lean.Doc.Parser.Block.dl (many1
/// (atomic { fn := descItemQuot }))`.
pub fn dl_quot() -> Result<ParserFn, CompileError> {
    cached(&DL, || {
        node_with_antiquot(
            &DL_ANTIQUOT,
            many1(atomic_fn(desc_item_quot()?)),
            FAULT_DL_NO_ANTIQUOT,
        )
    })
}

static BLOCKQUOTE: Cell = OnceLock::new();

/// `blockquoteQuot` (`Syntax.lean:817-819`): `nodeWithAntiquot "blockquote"
/// `Lean.Doc.Parser.Block.blockquote (atomOf ">" >> many (atomic { fn := blockQuot }))`.
pub fn blockquote_quot() -> Result<ParserFn, CompileError> {
    cached(&BLOCKQUOTE, || {
        node_with_antiquot(
            &BLOCKQUOTE_ANTIQUOT,
            seq(vec![atom_of(">"), many(atomic_block())]),
            FAULT_BLOCKQUOTE_NO_ANTIQUOT,
        )
    })
}

static CODEBLOCK: Cell = OnceLock::new();

/// `codeblockQuot` (`Syntax.lean:821-824`): `nodeWithAntiquot "codeblock"
/// `Lean.Doc.Parser.Block.codeblock (codeBlockFence >> optional (ident >> many arg) >>
/// versoCodeBlock >> codeBlockFence)`.
pub fn codeblock_quot() -> Result<ParserFn, CompileError> {
    cached(&CODEBLOCK, || {
        node_with_antiquot(
            &CODEBLOCK_ANTIQUOT,
            seq(vec![
                constant("Lean.Doc.Parser.codeBlockFence"),
                optional(seq(vec![
                    constant("Lean.Parser.ident"),
                    many(constant("Lean.Doc.Parser.arg")),
                ])),
                constant("Lean.Doc.Parser.versoCodeBlock"),
                constant("Lean.Doc.Parser.codeBlockFence"),
            ]),
            FAULT_CODEBLOCK_NO_ANTIQUOT,
        )
    })
}

static DIRECTIVE: Cell = OnceLock::new();

/// `directiveQuot` (`Syntax.lean:826-829`): `nodeWithAntiquot "directive"
/// `Lean.Doc.Parser.Block.directive (directiveDelimiter >> ident >> many arg >> many (atomic {
/// fn := blockQuot }) >> directiveDelimiter)`.
pub fn directive_quot() -> Result<ParserFn, CompileError> {
    cached(&DIRECTIVE, || {
        node_with_antiquot(
            &DIRECTIVE_ANTIQUOT,
            seq(vec![
                constant("Lean.Doc.Parser.directiveDelimiter"),
                constant("Lean.Parser.ident"),
                many(constant("Lean.Doc.Parser.arg")),
                many(atomic_block()),
                constant("Lean.Doc.Parser.directiveDelimiter"),
            ]),
            FAULT_DIRECTIVE_NO_ANTIQUOT,
        )
    })
}

static HEADER: Cell = OnceLock::new();

/// `headerQuot` (`Syntax.lean:831-833`): `nodeWithAntiquot "header"
/// `Lean.Doc.Parser.Block.header (headerMarker >> many1 (atomic { fn := inlineQuot }))`.
pub fn header_quot() -> Result<ParserFn, CompileError> {
    cached(&HEADER, || {
        node_with_antiquot(
            &HEADER_ANTIQUOT,
            seq(vec![
                constant("Lean.Doc.Parser.headerMarker"),
                many1(atomic_inline()),
            ]),
            FAULT_HEADER_NO_ANTIQUOT,
        )
    })
}

static LINK_REF: Cell = OnceLock::new();

/// `linkRefQuot` (`Syntax.lean:835-837`): `nodeWithAntiquot "link_ref"
/// `Lean.Doc.Parser.Block.link_ref (atomOf "[" >> versoRef >> atomOf "]:" >> versoLinkRefUrl)`.
pub fn link_ref_quot() -> Result<ParserFn, CompileError> {
    cached(&LINK_REF, || {
        node_with_antiquot(
            &LINK_REF_ANTIQUOT,
            seq(vec![
                atom_of("["),
                constant("Lean.Doc.Parser.versoRef"),
                atom_of("]:"),
                constant("Lean.Doc.Parser.versoLinkRefUrl"),
            ]),
            FAULT_LINK_REF_NO_ANTIQUOT,
        )
    })
}

static FOOTNOTE_REF: Cell = OnceLock::new();

/// `footnoteRefQuot` (`Syntax.lean:839-841`): `nodeWithAntiquot "footnote_ref"
/// `Lean.Doc.Parser.Block.footnote_ref (atomOf "[^" >> versoRef >> atomOf "]:" >> many (atomic
/// { fn := inlineQuot }))`.
pub fn footnote_ref_quot() -> Result<ParserFn, CompileError> {
    cached(&FOOTNOTE_REF, || {
        node_with_antiquot(
            &FOOTNOTE_REF_ANTIQUOT,
            seq(vec![
                atom_of("[^"),
                constant("Lean.Doc.Parser.versoRef"),
                atom_of("]:"),
                many(atomic_inline()),
            ]),
            FAULT_FOOTNOTE_REF_NO_ANTIQUOT,
        )
    })
}

static METADATA: Cell = OnceLock::new();

/// `metadataQuot` (`Syntax.lean:843-845`): `nodeWithAntiquot "metadata_block"
/// `Lean.Doc.Parser.Block.metadata_block (atomOf "%%%" >> metadataContentsLit >> atomOf "%%%")`.
pub fn metadata_quot() -> Result<ParserFn, CompileError> {
    cached(&METADATA, || {
        node_with_antiquot(
            &METADATA_BLOCK_ANTIQUOT,
            seq(vec![
                atom_of("%%%"),
                metadata_contents_lit()?,
                atom_of("%%%"),
            ]),
            FAULT_METADATA_BLOCK_NO_ANTIQUOT,
        )
    })
}

static COMMAND: Cell = OnceLock::new();

/// `commandQuot` (`Syntax.lean:847-849`): `nodeWithAntiquot "command"
/// `Lean.Doc.Parser.Block.command (atomOf "{" >> ident >> many arg >> atomOf "}")`.
pub fn command_quot() -> Result<ParserFn, CompileError> {
    cached(&COMMAND, || {
        node_with_antiquot(
            &COMMAND_ANTIQUOT,
            seq(vec![
                atom_of("{"),
                constant("Lean.Parser.ident"),
                many(constant("Lean.Doc.Parser.arg")),
                atom_of("}"),
            ]),
            FAULT_COMMAND_NO_ANTIQUOT,
        )
    })
}
