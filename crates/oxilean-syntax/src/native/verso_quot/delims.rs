//! **Matching delimiters and inline code** (`Lean/DocString/Syntax.lean:597-630`): `runLength`,
//! `matchingDelimiterLengths` and `inlineCode`.

use super::{fault, CODE_ANTIQUOT, FAULT_INLINE_CODE_NO_ANTIQUOT, FAULT_MDL_CLOSER_LENGTH};
use crate::engine::sequence::node_fn;
use crate::engine::toolchain::{toolchain_fn, ToolchainApp};
use crate::grammar::CompileError;
use crate::name::Name;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::Syntax;
use std::sync::Arc;

/// `runLength` (`Syntax.lean:597-599`): the number of characters of the atom of a node with
/// exactly one child that is an atom; `none` for anything else.
pub fn run_length(stx: &Syntax) -> Option<usize> {
    match stx {
        Syntax::Node(node) => match node.args.as_slice() {
            [Syntax::Atom(atom)] => Some(atom.val.chars().count()),
            _ => None,
        },
        _ => None,
    }
}

/// `"".pushn ch n`: `n` copies of `ch`.
fn pushn(ch: char, n: usize) -> String {
    std::iter::repeat_n(ch, n).collect()
}

/// `matchingDelimiterLengths delim ch contents` (`Syntax.lean:605-622`): `delim`, `contents`,
/// `delim`, stopping at the first error; then, when both delimiters are nodes over one atom
/// (`runLength`), a closer of another length fails with `mkErrorAt "'<opener>' to close what
/// '<opener>' opened" closerPos` (Lean writes the opener's length in both places). The closer's
/// position is the position after `contents`.
pub fn matching_delimiter_lengths(delim: ParserFn, ch: char, contents: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        delim(c, s);
        if s.has_error() {
            return;
        }
        let opener = s.stack_back();
        contents(c, s);
        if s.has_error() {
            return;
        }
        let closer_pos = s.pos;
        delim(c, s);
        if s.has_error() {
            return;
        }
        let closer = s.stack_back();
        if let (Some(open), Some(close)) = (run_length(&opener), run_length(&closer)) {
            if open != close {
                // Planted fault (G-ORC): the closer's length in the message.
                let shown = if fault(FAULT_MDL_CLOSER_LENGTH) {
                    close
                } else {
                    open
                };
                let text = pushn(ch, shown);
                let msg = format!("'{text}' to close what '{text}' opened");
                s.mk_error_at(&msg, closer_pos, None);
            }
        }
    })
}

/// `inlineCode` (`Syntax.lean:628-630`): `nodeWithAntiquot "code" `Lean.Doc.Parser.Inline.code
/// { fn := matchingDelimiterLengths codeDelimiter '`' versoCode }`, that is (`nodeWithAntiquot`,
/// `Lean/Parser/Basic.lean:1936-1937`) `withAntiquot (mkAntiquot "code" Inline.code (anonymous
/// := false)) (node Inline.code …)`: the antiquotation is [`CODE_ANTIQUOT`]. `codeDelimiter`
/// (`Syntax.lean:564-565`) and `versoCode` (`Syntax.lean:86`) are `def` records of the
/// toolchain grammar, taken from the environment of the run (decision N4.2 point 4).
pub fn inline_code() -> Result<ParserFn, CompileError> {
    let body = node_fn(
        Name::dotted("Lean.Doc.Parser.Inline.code"),
        matching_delimiter_lengths(
            toolchain_fn(ToolchainApp::constant("Lean.Doc.Parser.codeDelimiter")),
            '`',
            toolchain_fn(ToolchainApp::constant("Lean.Doc.Parser.versoCode")),
        ),
    );
    let with = CODE_ANTIQUOT.function(None, body.clone())?;
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_INLINE_CODE_NO_ANTIQUOT) {
            // Planted fault (G-ORC): the antiquotation of `nodeWithAntiquot` dropped.
            body(c, s);
        } else {
            with(c, s);
        }
    }))
}
