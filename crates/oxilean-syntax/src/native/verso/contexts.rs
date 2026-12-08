//! **The inline and block contexts of the Verso parser and the parsers that only read them**
//! (`Lean/DocString/Parser.lean:1054-1106`, `:1407-1448`; W10 step V1c of track T-verso):
//! `InlineCtxt` with its defaults, `linebreakFn`, `notInLink`, `InlineCtxt.inner`,
//! `newlineOrUnexpected`, `BlockCtxt` with its defaults, `blockTrailingWs`, `blockSepFallback`,
//! each the port of the Lean declaration it names. The functions of the block context that read
//! the file map (`minContentIndent?`, `docStringBaseColumn`, `BlockCtxt.forDocString`,
//! `atDocStart`, `atBolAt`, `atBol`, `atBaseColumn`, `bol`, `bolThen`) are in
//! [`super::doc_start`].
//!
//! The two structures mirror Lean's `structure` declarations field by field with their default
//! values; [`InlineCtxt::from_value`] and [`BlockCtxt::from_value`] read a structure instance of
//! the case language (`{}`, `{ inLink := true }`) and apply Lean's default to every field the
//! instance does not give; a field Lean's structure does not have is an error.

use super::helpers::FAMILY;
use super::helpers::{
    as_token_fn, describe_char, eat_spaces, line_tail_ws_fn, skip_fn, ws_fallback,
};
use super::lines::{line_continues, skip_ch_fn};
use crate::engine::sequence::{error_fn, node_fn};
use crate::filemap::Position;
use crate::grammar::{CompileError, Value};
use crate::name::Name;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{Parser, ParserContext, ParserFn, ParserState};
use std::sync::Arc;

/// Planted fault: [`linebreak_fn`] builds no `Inline.linebreak` node.
pub const FAULT_LINEBREAK_NO_NODE: &str = "linebreak-no-node";
/// Planted fault: [`not_in_link`] pushes no `missing` with its error.
pub const FAULT_NOT_IN_LINK_NO_MISSING: &str = "not-in-link-no-missing";
/// Planted fault: [`newline_or_unexpected`] gives its message as the expected list of the
/// end-of-input error.
pub const FAULT_NOU_EOI_EXPECTS_MSG: &str = "nou-eoi-expects-msg";
/// Planted fault: [`block_trailing_ws`] ignores `recordTrailing`.
pub const FAULT_BTW_IGNORES_RECORD: &str = "btw-ignores-record";
/// Planted fault: [`block_sep_fallback`] runs its fallback without a recovered error.
pub const FAULT_BSF_ALWAYS: &str = "bsf-always";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A field of a structure instance that Lean's structure does not have.
fn unknown_field(structure: &'static str) -> CompileError {
    CompileError::TypeMismatch {
        expected: structure,
        found: "a structure instance with a field this structure does not have",
    }
}

/// An `Option Nat` field value (`none`, `some n`), exact ([`NatArg`]: a field Lean prints).
fn opt_nat_arg(v: &Value<Parser>) -> Result<Option<NatArg>, CompileError> {
    match v.as_opt()? {
        None => Ok(None),
        Some(n) => Ok(Some(NatArg::from_value(n)?)),
    }
}

/// An `Option Nat` field value (saturating, as [`crate::native::registry::FnArgs::offset`]).
fn opt_nat(v: &Value<Parser>) -> Result<Option<usize>, CompileError> {
    Ok(opt_nat_arg(v)?.map(|n| n.word()))
}

/// A `Nat` field value (saturating, as [`crate::native::registry::FnArgs::offset`]; a natural
/// beyond 64 bits saturates too).
fn nat(v: &Value<Parser>) -> Result<usize, CompileError> {
    Ok(NatArg::from_value(v)?.word())
}

/// `Lean.Doc.Parser.InlineCtxt` (`Parser.lean:1054-1076`): the context within which an inline
/// element is parsed. [`Default`] gives Lean's default values.
#[derive(Clone)]
pub struct InlineCtxt {
    /// `allowNewlines` (default `true`): are newlines allowed here?
    pub allow_newlines: bool,
    /// `boldDepth` (default `none`): how many asterisks introduced the current bold level
    /// (Lean's `Nat`, exact: `emphLike.opener` prints `d - 1`).
    pub bold_depth: Option<NatArg>,
    /// `emphDepth` (default `none`): how many underscores introduced the current emphasis
    /// (exact, as `boldDepth`).
    pub emph_depth: Option<NatArg>,
    /// `inLink` (default `false`): are we in a link?
    pub in_link: bool,
    /// `tail` (default `skipFn`): the trailing whitespace parser of the final token of a
    /// top-level inline element.
    pub tail: ParserFn,
    /// `baseColumn` (default `0`): the docstring's base column.
    pub base_column: usize,
}

impl Default for InlineCtxt {
    fn default() -> InlineCtxt {
        InlineCtxt {
            allow_newlines: true,
            bold_depth: None,
            emph_depth: None,
            in_link: false,
            tail: Arc::new(skip_fn),
            base_column: 0,
        }
    }
}

impl std::fmt::Debug for InlineCtxt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InlineCtxt")
            .field("allow_newlines", &self.allow_newlines)
            .field("bold_depth", &self.bold_depth)
            .field("emph_depth", &self.emph_depth)
            .field("in_link", &self.in_link)
            .field("base_column", &self.base_column)
            .finish_non_exhaustive()
    }
}

impl InlineCtxt {
    /// The context a structure instance of the case language denotes: Lean's default for every
    /// field it does not give.
    pub fn from_value(v: &Value<Parser>) -> Result<InlineCtxt, CompileError> {
        let mut ctxt = InlineCtxt::default();
        for (name, value) in v.as_struct()? {
            match &**name {
                "allowNewlines" => ctxt.allow_newlines = value.as_bool()?,
                "boldDepth" => ctxt.bold_depth = opt_nat_arg(value)?,
                "emphDepth" => ctxt.emph_depth = opt_nat_arg(value)?,
                "inLink" => ctxt.in_link = value.as_bool()?,
                "tail" => ctxt.tail = value.as_parser()?.func.clone(),
                "baseColumn" => ctxt.base_column = nat(value)?,
                _ => return Err(unknown_field("Lean.Doc.Parser.InlineCtxt")),
            }
        }
        Ok(ctxt)
    }

    /// `InlineCtxt.inner` (`Parser.lean:1098`): the context of the inline elements nested inside
    /// another one: `{ ctxt with tail := skipFn }`.
    pub fn inner(&self) -> InlineCtxt {
        InlineCtxt {
            tail: Arc::new(skip_fn),
            ..self.clone()
        }
    }
}

/// The kind `Lean.Doc.Parser.Inline.linebreak` (`DocString/Syntax.lean`; built at
/// `Parser.lean:1088`).
pub fn linebreak_kind() -> Name {
    Name::dotted("Lean.Doc.Parser.Inline.linebreak")
}

/// `linebreakFn ctxt` (`Parser.lean:1086-1092`): with `allowNewlines`, `nodeFn Inline.linebreak
/// (asTokenFn (trailing := eatSpaces) fun c s => if lineContinues c s then skipChFn '\n' c s
/// else s.mkError "newline")`; without, `errorFn "Newlines not allowed here"`.
pub fn linebreak_fn(ctxt: &InlineCtxt) -> ParserFn {
    if ctxt.allow_newlines {
        let inner: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
            if line_continues(c, s) {
                skip_ch_fn('\n')(c, s);
            } else {
                s.mk_error("newline");
            }
        });
        let token = as_token_fn(inner, Arc::new(eat_spaces));
        if fault(FAULT_LINEBREAK_NO_NODE) {
            return token;
        }
        node_fn(linebreak_kind(), token)
    } else {
        error_fn("Newlines not allowed here")
    }
}

/// `notInLink ctxt` (`Parser.lean:1094-1095`): in a link, `s.mkUnexpectedError "a link inside a
/// link"` (a `missing` pushed); otherwise the state unchanged.
pub fn not_in_link(ctxt: &InlineCtxt) -> ParserFn {
    let in_link = ctxt.in_link;
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if in_link {
            let push_missing = !fault(FAULT_NOT_IN_LINK_NO_MISSING);
            s.mk_unexpected_error("a link inside a link", Vec::new(), push_missing);
        }
    })
}

/// `newlineOrUnexpected msg` (`Parser.lean:1101-1105`): at the end of the input
/// `s.mkEOIError`; a `'\n'` is consumed; any other character fails with
/// `unexpected {describeChar c}` and the expected list `[msg]` (the position unchanged).
pub fn newline_or_unexpected(msg: &str) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if c.input.at_end(i) {
            let expected = if fault(FAULT_NOU_EOI_EXPECTS_MSG) {
                vec![msg.clone()]
            } else {
                Vec::new()
            };
            s.mk_eoi_error(expected);
        } else if c.input.get(i) == '\n' {
            s.next(&c.input, i);
        } else {
            let found = format!("unexpected {}", describe_char(c.input.get(i)));
            s.mk_unexpected_error(&found, vec![msg.clone()], true);
        }
    })
}

/// `Lean.Doc.Parser.BlockCtxt` (`Parser.lean:1407-1434`): the context within which a block is
/// parsed. [`Default`] gives Lean's default values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockCtxt {
    /// `topLevel` (default `true`).
    pub top_level: bool,
    /// `recordTrailing` (default `false`).
    pub record_trailing: bool,
    /// `maxDirective` (default `none`).
    pub max_directive: Option<usize>,
    /// `docStartPosition` (default `⟨1, 0⟩`).
    pub doc_start_position: Position,
    /// `baseColumn` (default `0`; Lean's `Nat`, exact: `headerFn` and
    /// `metadataBlockFn.atBaseColumn` print it).
    pub base_column: NatArg,
}

impl Default for BlockCtxt {
    fn default() -> BlockCtxt {
        BlockCtxt {
            top_level: true,
            record_trailing: false,
            max_directive: None,
            doc_start_position: Position { line: 1, column: 0 },
            base_column: NatArg::from(0),
        }
    }
}

impl BlockCtxt {
    /// The context a structure instance of the case language denotes: Lean's default for every
    /// field it does not give; `docStartPosition` is written `⟨line, column⟩`.
    pub fn from_value(v: &Value<Parser>) -> Result<BlockCtxt, CompileError> {
        let mut ctxt = BlockCtxt::default();
        for (name, value) in v.as_struct()? {
            match &**name {
                "topLevel" => ctxt.top_level = value.as_bool()?,
                "recordTrailing" => ctxt.record_trailing = value.as_bool()?,
                "maxDirective" => ctxt.max_directive = opt_nat(value)?,
                "docStartPosition" => ctxt.doc_start_position = position(value)?,
                "baseColumn" => ctxt.base_column = NatArg::from_value(value)?,
                _ => return Err(unknown_field("Lean.Doc.Parser.BlockCtxt")),
            }
        }
        Ok(ctxt)
    }
}

/// A `Lean.Position` value `⟨line, column⟩` (or a written-out constructor application).
fn position(v: &Value<Parser>) -> Result<Position, CompileError> {
    let (_, args) = v.as_ctor()?;
    match args {
        [line, column] => Ok(Position {
            line: nat(line)?,
            column: nat(column)?,
        }),
        _ => Err(CompileError::TypeMismatch {
            expected: "Lean.Position ⟨line, column⟩",
            found: "a constructor application without two arguments",
        }),
    }
}

/// `blockTrailingWs ctxt` (`Parser.lean:1440-1441`): `lineTailWsFn` when `recordTrailing`,
/// otherwise `skipFn`.
pub fn block_trailing_ws(ctxt: &BlockCtxt) -> ParserFn {
    if ctxt.record_trailing && !fault(FAULT_BTW_IGNORES_RECORD) {
        Arc::new(line_tail_ws_fn)
    } else {
        Arc::new(skip_fn)
    }
}

/// `blockSepFallback base` (`Parser.lean:1446-1448`): without a recovered error the state
/// unchanged; otherwise `wsFallback lineTailWsFn base`.
pub fn block_sep_fallback(base: usize) -> ParserFn {
    let fallback = ws_fallback(Arc::new(line_tail_ws_fn), base);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.recovered_errors.is_empty() && !fault(FAULT_BSF_ALWAYS) {
            return;
        }
        fallback(c, s);
    })
}
