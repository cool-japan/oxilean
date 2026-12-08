//! **Code blocks and directives** (W10 step V4 of track T-verso): `codeBlockFn` with its local
//! functions `withFence`, `blankCodeLine`, `codeFrom` and `closeFence`
//! (`Lean/DocString/Parser.lean:1813-1863`), and `directiveFn` with `withDelimiter`,
//! `delimiterAtom`, `withDelimiterSize`, `withDelimiterAt`, `guardOpenerSize` and
//! `closeDelimiter` (`:1865-1930`). Each function is the port of the Lean declaration it names.
//!
//! Recursion the category depth guard does not see (decision N3.5): a directive's contents are
//! `blocksFn`, which reaches `directiveFn` again through [`super::document::block_fn`]; every
//! such level runs under [`crate::native::guard::native_depth_guard`] there. The contents are
//! built when the opener has been read (they depend on the delimiter's length), so building
//! never recurses.

use super::args::{arg_end_ws_fn, name_and_args_fn};
use super::blocks::{recover_unindent, spaces};
use super::contexts::{block_trailing_ws, newline_or_unexpected, BlockCtxt};
use super::doc_start::{bol, bol_then};
use super::document::blocks_fn;
use super::errors::unterminated_delimiter_at_end;
use super::helpers::{
    as_token_fn, at_least_fn, atomic_fn_prime, eat_indent, eat_spaces, ignore_fn, line_tail_ws_fn,
    opt_nl_ws, rep_fn, skip_fn, unless_line_end_consumed, verso_code_line_kind, with_trailing,
    ws_fallback, FAMILY,
};
use super::lines::skip_ch_fn;
use super::markers::{line_end, nl, str_fn};
use super::position::{
    check_indent_eq, check_indent_ge, current_column, with_current_stack_size, with_position_at,
};
use super::recovery::{recover_eol_at_err_pos, recover_eol_with_at_err_pos, recover_here_with};
use crate::engine::choice::{lookahead_fn, not_followed_by_fn, orelse_fn};
use crate::engine::repetition::{many_fn, optional_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::format::syntax_to_string;
use crate::name::Name;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{ParserContext, ParserFn, ParserState, STACK_BACK_PANIC};
use crate::syntax::{BytePos, SourceInfo, Syntax};
use crate::token::basic::{ch_fn, satisfy_fn};
use std::sync::Arc;

/// Planted fault: `codeFrom` stops a code line at a run of three backticks whatever the fence's
/// width.
pub const FAULT_CODE_FROM_WIDTH_THREE: &str = "code-from-width-three";
/// Planted fault: `closeFence` accepts a closer followed by another backtick.
pub const FAULT_CLOSE_FENCE_EXTRA_OK: &str = "close-fence-extra-ok";
/// Planted fault: `blankCodeLine` keeps no indentation of the next line in its token.
pub const FAULT_BLANK_NO_EAT_INDENT: &str = "blank-no-eat-indent";
/// Planted fault: `codeBlockFn` recovers its body without `recoverUnindent` (the error stands).
pub const FAULT_CODE_NO_UNINDENT: &str = "code-no-unindent";
/// Planted fault: `guardOpenerSize` accepts a delimiter as long as `maxDirective`.
pub const FAULT_GUARD_LE: &str = "guard-le";
/// Planted fault: `closeDelimiter` leaves out its `checkIndentEq` (a closer at another column
/// closes the directive). (A first fault, accepting a closer followed by another colon, turned
/// out invisible: `bolThen` reports every failure of the closer as its description at the
/// position where the closer stopped, and the next check, `lineEnd`, fails there too.)
pub const FAULT_CLOSE_DELIM_NO_INDENT: &str = "close-delim-no-indent";
/// Planted fault: `directiveFn` does not lower `maxDirective` for its contents.
pub const FAULT_DIRECTIVE_MAX_NOT_SET: &str = "directive-max-not-set";
/// Planted fault: `withDelimiter`'s `missing` arm runs `p` instead of pushing `missing`.
pub const FAULT_DELIMITER_MISSING_RUNS: &str = "delimiter-missing-runs";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// The message of `codeBlockFn` and `directiveFn` after the name and arguments.
const AFTER_ARGS_MSG: &str = "positional argument, named argument, flag, or newline";

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// `versoCodeBlockKind` (`Lean/DocString/Syntax.lean:133`): `` ``versoCodeBlock ``.
fn verso_code_block_kind() -> Name {
    kind("versoCodeBlock")
}

/// `codeBlockFn.withFence p` (`Parser.lean:1835-1838`): `p openPos fence` when the top of the
/// stack is a node with the one child `atom (original (pos := openPos) ..) fence`; otherwise the
/// error `internal error: expected a code block fence` (on an empty stack Lean's `back` panics
/// and reads `missing`).
fn with_fence(p: impl Fn(BytePos, String) -> ParserFn + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let top = s.stack_back();
        if let Syntax::Node(node) = &top {
            if let [Syntax::Atom(atom)] = node.args.as_slice() {
                if let SourceInfo::Original { pos, .. } = atom.info {
                    let fence = atom.val.to_string();
                    p(pos, fence)(c, s);
                    return;
                }
            }
        }
        s.mk_error("internal error: expected a code block fence");
    })
}

/// `codeBlockFn.blankCodeLine col` (`Parser.lean:1840-1842`): `atomicFn' <| nodeFn
/// versoCodeLineKind (asTokenFn (takeWhileFn (· == ' ') >> nl) (eatIndent col))`.
pub fn blank_code_line(col: usize) -> ParserFn {
    let trailing = if fault(FAULT_BLANK_NO_EAT_INDENT) {
        Arc::new(skip_fn) as ParserFn
    } else {
        eat_indent(col)
    };
    atomic_fn_prime(node_fn(
        verso_code_line_kind(),
        as_token_fn(andthen_fn(spaces(), Arc::new(nl)), trailing),
    ))
}

/// `codeBlockFn.codeFrom col width` (`Parser.lean:1844-1851`): `atomicFn' (bol ctxt >>
/// lookaheadFn (ignoreFn (takeWhileFn (· == ' ') >> checkIndentGe "code block contents" >>
/// notFollowedByFn (atLeastFn width (skipChFn '`')) "ending fence"))) >> nodeFn
/// versoCodeLineKind (asTokenFn (manyFn (satisfyFn (· != '\n') "non-newline") >> satisfyFn
/// (· == '\n') "newline") (eatIndent col))`.
pub fn code_from(ctxt: &BlockCtxt, col: usize, width: usize) -> ParserFn {
    let width = if fault(FAULT_CODE_FROM_WIDTH_THREE) {
        3
    } else {
        width
    };
    let look = lookahead_fn(ignore_fn(andthen_fn(
        spaces(),
        andthen_fn(
            check_indent_ge("code block contents"),
            not_followed_by_fn(at_least_fn(width, skip_ch_fn('`')), "ending fence"),
        ),
    )));
    let non_newline: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        satisfy_fn(|ch| ch != '\n', "non-newline", c, s)
    });
    let newline: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        satisfy_fn(|ch| ch == '\n', "newline", c, s)
    });
    andthen_fn(
        atomic_fn_prime(andthen_fn(bol(ctxt), look)),
        node_fn(
            verso_code_line_kind(),
            as_token_fn(andthen_fn(many_fn(non_newline), newline), eat_indent(col)),
        ),
    )
}

/// `codeBlockFn.closeFence openPos fence` (`Parser.lean:1853-1863`): `bol ctxt >> takeWhileFn
/// (· == ' ') >> checkIndentEq s!"closing '{fence}' for the code block opened on line {line}" >>
/// atomicFn' (nodeFn codeBlockFence (asTokenFn (repFn fence.length (skipChFn '`')))) >>
/// notFollowedByFn (skipChFn '`') "extra `" >> withTrailing (takeWhileFn (· == ' ') >> ignoreFn
/// lineEnd >> blockTrailingWs ctxt)`, with `line` the opener's line.
pub fn close_fence(ctxt: &BlockCtxt, open_pos: BytePos, fence: &str) -> ParserFn {
    let ctxt = ctxt.clone();
    let fence = fence.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let line = c.input.file_map().to_position(open_pos).line;
        let closer = atomic_fn_prime(node_fn(
            kind("codeBlockFence"),
            as_token_fn(
                rep_fn(fence.chars().count(), skip_ch_fn('`')),
                Arc::new(skip_fn),
            ),
        ));
        let no_extra: ParserFn = if fault(FAULT_CLOSE_FENCE_EXTRA_OK) {
            Arc::new(skip_fn)
        } else {
            not_followed_by_fn(skip_ch_fn('`'), "extra `")
        };
        let p = seq(vec![
            bol(&ctxt),
            spaces(),
            check_indent_eq(&format!(
                "closing '{fence}' for the code block opened on line {line}"
            )),
            closer,
            no_extra,
            with_trailing(seq(vec![
                spaces(),
                ignore_fn(Arc::new(line_end)),
                block_trailing_ws(&ctxt),
            ])),
        ]);
        p(c, s)
    })
}

/// `p₁ >> p₂ >> …`.
fn seq(ps: Vec<ParserFn>) -> ParserFn {
    let mut it = ps.into_iter().rev();
    let last = it.next().unwrap_or_else(|| Arc::new(skip_fn));
    it.fold(last, |acc, p| andthen_fn(p, acc))
}

/// `codeBlockFn ctxt` (`Parser.lean:1817-1832`): `nodeFn Block.codeblock <|
/// withCurrentStackSize fun base => withCurrentColumn fun col => withPositionHere <| atomicFn'
/// (nodeFn codeBlockFence (asTokenFn (atLeastFn 3 (skipChFn '`')) (takeWhileFn (· == ' ') >>
/// optNlWs (eatIndent col)))) >> withFence fun openPos fence => recoverUnindent col <|
/// optionalFn (nameAndArgsFn (tail := argEndWs >> optNlWs (eatIndent col))) >>
/// unlessLineEndConsumed (wsFallback (ignoreFn (recoverEolAtErrPos (newlineOrUnexpected "…")) >>
/// eatIndent col) base) >> nodeFn versoCodeBlockKind (manyFn (blankCodeLine col <|> codeFrom
/// col fenceWidth)) >> unterminatedDelimiterAtEnd openPos fence "code block" >> closeFence
/// openPos fence`.
pub fn code_block_fn(ctxt: &BlockCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    let body = with_current_stack_size(move |base| {
        let ctxt = ctxt.clone();
        Arc::new(move |c: &ParserContext, s: &mut ParserState| {
            let col = current_column(c, s);
            let fence = atomic_fn_prime(node_fn(
                kind("codeBlockFence"),
                as_token_fn(
                    at_least_fn(3, skip_ch_fn('`')),
                    andthen_fn(spaces(), opt_nl_ws(eat_indent(col))),
                ),
            ));
            let ctxt = ctxt.clone();
            let rest = with_fence(move |open_pos, fence| {
                let fence_width = fence.chars().count();
                let header = optional_fn(name_and_args_fn(
                    andthen_fn(arg_end_ws_fn(), opt_nl_ws(eat_indent(col))),
                    Arc::new(|_| false),
                ));
                let after_args = unless_line_end_consumed(ws_fallback(
                    andthen_fn(
                        ignore_fn(recover_eol_at_err_pos(newline_or_unexpected(
                            AFTER_ARGS_MSG,
                        ))),
                        eat_indent(col),
                    ),
                    base,
                ));
                let lines = node_fn(
                    verso_code_block_kind(),
                    many_fn(orelse_fn(
                        blank_code_line(col),
                        code_from(&ctxt, col, fence_width),
                    )),
                );
                let body = seq(vec![
                    header,
                    after_args,
                    lines,
                    unterminated_delimiter_at_end(open_pos, &fence, "code block"),
                    close_fence(&ctxt, open_pos, &fence),
                ]);
                if fault(FAULT_CODE_NO_UNINDENT) {
                    return body;
                }
                recover_unindent(NatArg::from(col), body, Arc::new(skip_fn))
            });
            let here = s.pos;
            with_position_at(here, andthen_fn(fence, rest))(c, s)
        })
    });
    node_fn(kind("Block.codeblock"), body)
}

/// `directiveFn.delimiterAtom` (`Parser.lean:1902-1904`): the one child of a node with one
/// child, otherwise the syntax itself.
fn delimiter_atom(stx: &Syntax) -> Syntax {
    if let Syntax::Node(node) = stx {
        if let [a] = node.args.as_slice() {
            return a.clone();
        }
    }
    stx.clone()
}

/// The `back` of a copy of the stack with `pops` elements popped (`s.stxStack.pop.back`, …):
/// Lean's panic (recorded) and `missing` when no element is accessible.
fn back_after_pops(s: &mut ParserState, pops: usize) -> Syntax {
    let mut stack = s.stx_stack.clone();
    for _ in 0..pops {
        stack.pop();
    }
    match stack.back() {
        Some(stx) => stx.clone(),
        None => {
            s.lean_eprint(STACK_BACK_PANIC.to_owned());
            Syntax::Missing
        }
    }
}

/// `directiveFn.withDelimiter atDepth p` (`Parser.lean:1890-1900`): the delimiter atom of the
/// element `atDepth` below the top (`get! (size - (atDepth + 1))`; an index outside the stack
/// reads `missing`, where Lean's `get!` panics: no caller of Lean's reaches it): an atom of
/// colons runs `p info str`; another atom is the error `Internal error - index {atDepth} wasn't
/// the directive delimiter - it was the atom {str}`; `missing` is pushed again; anything else is
/// the error naming it and the four elements below the top.
fn with_delimiter(
    at_depth: usize,
    p: impl Fn(SourceInfo, String) -> ParserFn + Send + Sync + 'static,
) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.stx_stack.size().saturating_sub(at_depth + 1);
        let stx = s.stx_stack.get(i).cloned().unwrap_or(Syntax::Missing);
        match delimiter_atom(&stx) {
            Syntax::Atom(atom) => {
                if atom.val.chars().all(|ch| ch == ':') {
                    p(atom.info, atom.val.to_string())(c, s);
                } else {
                    s.mk_error(&format!(
                        "Internal error - index {at_depth} wasn't the directive delimiter - it was the atom {}",
                        atom.val
                    ));
                }
            }
            Syntax::Missing if !fault(FAULT_DELIMITER_MISSING_RUNS) => {
                s.push_syntax(Syntax::Missing);
            }
            Syntax::Missing => p(SourceInfo::None, String::new())(c, s),
            other => {
                let b0 = back_after_pops(s, 0);
                let b1 = back_after_pops(s, 1);
                let b2 = back_after_pops(s, 2);
                let b3 = back_after_pops(s, 3);
                s.mk_error(&format!(
                    "Internal error - index {at_depth} wasn't the directive delimiter - it was {} in {}, {}, {}, {}",
                    syntax_to_string(&other),
                    syntax_to_string(&b0),
                    syntax_to_string(&b1),
                    syntax_to_string(&b2),
                    syntax_to_string(&b3),
                ));
            }
        }
    })
}

/// `directiveFn.withDelimiterSize atDepth p` (`Parser.lean:1906-1907`): [`with_delimiter`] with
/// `p` of the delimiter's length (`lengthAssumingAscii`: its UTF-8 size).
fn with_delimiter_size(
    at_depth: usize,
    p: impl Fn(usize) -> ParserFn + Send + Sync + 'static,
) -> ParserFn {
    with_delimiter(at_depth, move |_, str| p(str.len()))
}

/// `directiveFn.withDelimiterAt atDepth p` (`Parser.lean:1909-1914`): [`with_delimiter`] with
/// `p` of the delimiter's position (`getPos?`) and text; a delimiter without a position is the
/// error `internal error: expected a positioned directive delimiter`.
fn with_delimiter_at(
    at_depth: usize,
    p: impl Fn(BytePos, String) -> ParserFn + Send + Sync + 'static,
) -> ParserFn {
    let p = Arc::new(p);
    with_delimiter(at_depth, move |info, str| {
        let p = Arc::clone(&p);
        Arc::new(
            move |c: &ParserContext, s: &mut ParserState| match info.get_pos(false) {
                Some(pos) => p(pos, str.clone())(c, s),
                None => s.mk_error("internal error: expected a positioned directive delimiter"),
            },
        )
    })
}

/// `directiveFn.guardOpenerSize` (`Parser.lean:1916-1919`): `withDelimiterSize 0 fun x =>` with
/// `ctxt.maxDirective = some m`: `skipFn` when `x < m`, else the error `Too many ':'s here`;
/// without `maxDirective`, `skipFn`.
pub fn guard_opener_size(ctxt: &BlockCtxt) -> ParserFn {
    let max = ctxt.max_directive;
    with_delimiter_size(0, move |x| match max {
        Some(m) => {
            let ok = if fault(FAULT_GUARD_LE) { x <= m } else { x < m };
            if ok {
                Arc::new(skip_fn)
            } else {
                Arc::new(|_c: &ParserContext, s: &mut ParserState| s.mk_error("Too many ':'s here"))
            }
        }
        None => Arc::new(skip_fn),
    })
}

/// `directiveFn.closeDelimiter delimiterPos str` (`Parser.lean:1921-1928`): `bolThen ctxt
/// (description := s!"closing '{str}' for the directive opened on line {line} at column
/// {col}") (checkIndentEq str >> nodeFn directiveDelimiter (asTokenFn (strFn str)) >>
/// notFollowedByFn (chFn ':') "':'" >> withTrailing (eatSpaces >> ignoreFn lineEnd >>
/// blockTrailingWs ctxt))`, with `line` and `col` the delimiter's.
pub fn close_delimiter(ctxt: &BlockCtxt, delimiter_pos: BytePos, str: &str) -> ParserFn {
    let ctxt = ctxt.clone();
    let str = str.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let at = c.input.file_map().to_position(delimiter_pos);
        let indent: ParserFn = if fault(FAULT_CLOSE_DELIM_NO_INDENT) {
            Arc::new(skip_fn)
        } else {
            check_indent_eq(&str)
        };
        let p = seq(vec![
            indent,
            node_fn(
                kind("directiveDelimiter"),
                as_token_fn(str_fn(&str), Arc::new(skip_fn)),
            ),
            not_followed_by_fn(ch_fn(':', false), "':'"),
            with_trailing(seq(vec![
                Arc::new(eat_spaces),
                ignore_fn(Arc::new(line_end)),
                block_trailing_ws(&ctxt),
            ])),
        ]);
        let description = format!(
            "closing '{str}' for the directive opened on line {} at column {}",
            at.line, at.column
        );
        bol_then(&ctxt, p, &description)(c, s)
    })
}

/// `directiveFn ctxt` (`Parser.lean:1865-1886`): `nodeFn Block.directive <|
/// withCurrentStackSize fun base => atomicFn' (nodeFn directiveDelimiter (asTokenFn (atLeastFn
/// 3 (skipChFn ':'))) >> guardOpenerSize >> withTrailing eatSpaces >> recoverEolWithAtErrPos
/// #[.missing, .node .none nullKind #[]] (nameAndArgsFn (tail := argEndWs >> optNlWs
/// lineTailWsFn) >> unlessLineEndConsumed (wsFallback (ignoreFn (newlineOrUnexpected "…"))
/// base))) >> wsFallback lineTailWsFn base >> (withDelimiterAt 2 fun delimiterPos delimiter =>
/// withPositionAt delimiterPos <| blocksFn {ctxt with topLevel := false, maxDirective :=
/// delimiter.lengthAssumingAscii} >> recoverHereWith #[.missing] (unterminatedDelimiterAtEnd
/// delimiterPos delimiter "directive" >> closeDelimiter delimiterPos delimiter))`. Recursive
/// through `blocksFn` (see the module).
pub fn directive_fn(ctxt: &BlockCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    node_fn(
        kind("Block.directive"),
        with_current_stack_size(move |base| {
            let header = recover_eol_with_at_err_pos(
                vec![Syntax::Missing, Syntax::mk_null_node(Vec::new())],
                andthen_fn(
                    name_and_args_fn(
                        andthen_fn(arg_end_ws_fn(), opt_nl_ws(Arc::new(line_tail_ws_fn))),
                        Arc::new(|_| false),
                    ),
                    unless_line_end_consumed(ws_fallback(
                        ignore_fn(newline_or_unexpected(AFTER_ARGS_MSG)),
                        base,
                    )),
                ),
            );
            let opener = atomic_fn_prime(seq(vec![
                node_fn(
                    kind("directiveDelimiter"),
                    as_token_fn(at_least_fn(3, skip_ch_fn(':')), Arc::new(skip_fn)),
                ),
                guard_opener_size(&ctxt),
                with_trailing(Arc::new(eat_spaces)),
                header,
            ]));
            let ctxt = ctxt.clone();
            let contents = with_delimiter_at(2, move |delimiter_pos, delimiter| {
                let inner = BlockCtxt {
                    top_level: false,
                    max_directive: if fault(FAULT_DIRECTIVE_MAX_NOT_SET) {
                        ctxt.max_directive
                    } else {
                        Some(delimiter.len())
                    },
                    ..ctxt.clone()
                };
                with_position_at(
                    delimiter_pos,
                    andthen_fn(
                        blocks_fn(&inner),
                        recover_here_with(
                            vec![Syntax::Missing],
                            andthen_fn(
                                unterminated_delimiter_at_end(
                                    delimiter_pos,
                                    &delimiter,
                                    "directive",
                                ),
                                close_delimiter(&ctxt, delimiter_pos, &delimiter),
                            ),
                        ),
                    ),
                )
            });
            seq(vec![
                opener,
                ws_fallback(Arc::new(line_tail_ws_fn), base),
                contents,
            ])
        }),
    )
}
