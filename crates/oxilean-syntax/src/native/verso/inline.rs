//! **Emphasis, bold, inline code and mathematics of the Verso parser** (W10 step V3a of track
//! T-verso): `emphLike` with its local functions `opener` and `noSpaceBefore`, `emphFn`,
//! `boldFn`, `codeFn` with its local functions (`opener`, `closingBackticks`, `orUnclosedAt`,
//! `contentAndCloser`, `restOfLine`, `codeLine`, `codeContentsFn`) and `mathFn`
//! (`Lean/DocString/Parser.lean:1107-1232`), each the port of the Lean declaration it names.
//!
//! Recursion the category depth guard does not see (decision N3.5): the content of an emphasis
//! is `manyFn (inlineFn …)`, built when the opener has been read (Lean computes the nested
//! context from the opener's length there), and every nesting passes through
//! [`super::paragraph::inline_fn`], which runs under
//! [`crate::native::guard::native_depth_guard`].

use super::contexts::InlineCtxt;
use super::errors::{unclosed_code_error, unterminated_at_end};
use super::helpers::{
    as_token_fn, at_most_fn, atomic_fn_prime, code_boundary_spaces_to_ws, code_line_tail_ws,
    expect_fn, prev, rep_fn, skip_fn, verso_code_kind, verso_code_line_kind, FAMILY,
};
use super::markers::{push_missing, str_fn};
use super::paragraph::inline_fn;
use super::position::with_start_pos;
use super::recovery::recover_skip;
use crate::engine::choice::{not_followed_by_fn, orelse_fn};
use crate::engine::recovery::{recover_fn, RecoveryContext};
use crate::engine::repetition::{many1_fn, many_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::{kinds, BytePos};
use crate::token::basic::{ch_fn, satisfy_fn, take_while_fn};
use crate::token::classes::is_whitespace;
use std::sync::Arc;

/// Planted fault: `emphLike.noSpaceBefore` counts every Unicode space as a space (Lean's
/// `Char.isWhitespace` is ASCII only).
pub const FAULT_NO_SPACE_BEFORE_UNICODE: &str = "no-space-before-unicode";
/// Planted fault: the content of an emphasis or bold text keeps the outer depth (the `setter`
/// of `emphLike` not applied).
pub const FAULT_EMPH_DEPTH_NOT_SET: &str = "emph-depth-not-set";
/// Planted fault: `codeFn.closingBackticks` without its `notFollowedByFn` (a longer run closes).
pub const FAULT_CLOSING_BACKTICKS_LONGER: &str = "closing-backticks-longer";
/// Planted fault: `codeFn.restOfLine` without the restore of the state before the content.
pub const FAULT_REST_OF_LINE_NO_RESTORE: &str = "rest-of-line-no-restore";
/// Planted fault: `mathFn`'s inline alternative without the node `inlineMathMarker`.
pub const FAULT_MATH_MARKER_NO_NODE: &str = "math-marker-no-node";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// `asTokenFn p` with Lean's default trailing parser `skipFn`.
fn as_token(p: ParserFn) -> ParserFn {
    as_token_fn(p, Arc::new(skip_fn))
}

/// `satisfyFn p msg` as a parser function.
fn satisfy(p: impl Fn(char) -> bool + Send + Sync + 'static, msg: &str) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| satisfy_fn(&p, &msg, c, s))
}

/// What `emphLike` takes besides the context (`Parser.lean:1108-1111`): the node kinds, the
/// delimiter character, the words of its messages, and the `getter` / `setter` of the depth
/// field of [`InlineCtxt`].
pub struct EmphLike {
    /// `name`: the kind of the element's node.
    pub name: &'static str,
    /// `delimKind`: the kind of the opener's and the closer's node.
    pub delim_kind: &'static str,
    /// `char`: the delimiter character.
    pub ch: char,
    /// `what`: the verb of "no room left to … here".
    pub what: &'static str,
    /// `plural`: the delimiter's name in the plural.
    pub plural: &'static str,
    /// `noun`: the element's name.
    pub noun: &'static str,
    /// `getter`: the depth field.
    pub getter: fn(&InlineCtxt) -> Option<NatArg>,
    /// `setter`: the context with the depth field replaced.
    pub setter: fn(&InlineCtxt, Option<NatArg>) -> InlineCtxt,
}

/// The arguments of `emphFn` (`Parser.lean:1145-1146`).
pub const EMPH: EmphLike = EmphLike {
    name: "Inline.emph",
    delim_kind: "emphDelimiter",
    ch: '_',
    what: "emphasize",
    plural: "underscores",
    noun: "emphasis",
    getter: |c| c.emph_depth.clone(),
    setter: |c, d| InlineCtxt {
        emph_depth: d,
        ..c.clone()
    },
};

/// The arguments of `boldFn` (`Parser.lean:1151-1152`).
pub const BOLD: EmphLike = EmphLike {
    name: "Inline.bold",
    delim_kind: "boldDelimiter",
    ch: '*',
    what: "bold",
    plural: "asterisks",
    noun: "bold text",
    getter: |c| c.bold_depth.clone(),
    setter: |c, d| InlineCtxt {
        bold_depth: d,
        ..c.clone()
    },
};

/// `emphLike.opener ctxt` (`Parser.lean:1125-1133`): without a depth `many1Fn (expectFn (· ==
/// char) s!"{plural} to open {noun}")`; at depth 0 or 1 "no room left to {what} here" without
/// reading; at depth `d` one delimiter and at most `d - 2` more ("at most {d - 1} {plural}").
pub fn emph_opener(e: &EmphLike, ctxt: &InlineCtxt) -> ParserFn {
    let ch = e.ch;
    match (e.getter)(ctxt) {
        None => many1_fn(expect_fn(
            move |d| d == ch,
            &format!("{} to open {}", e.plural, e.noun),
        )),
        Some(d) if d.word() <= 1 && !d.is_beyond_word() => {
            let msg = format!("no room left to {} here", e.what);
            Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
                s.mk_unexpected_error(&msg, Vec::new(), true);
            })
        }
        // `d` is Lean's `Nat`: the count `d - 2` saturates at the word (no input holds that many
        // delimiters), the message prints `d - 1` exactly.
        Some(d) => andthen_fn(
            expect_fn(
                move |x| x == ch,
                &format!("'{ch}' to open nested {}", e.noun),
            ),
            at_most_fn(
                d.pred().pred().word(),
                satisfy(move |x| x == ch, &ch.to_string()),
                &format!("at most {} {}", d.pred(), e.plural),
            ),
        ),
    }
}

/// `emphLike.noSpaceBefore` (`Parser.lean:1134-1139`): at position 0 nothing; otherwise, when
/// the character before the position is whitespace (`Char.isWhitespace`: space, tab, CR, LF),
/// the error "unexpected space before the closing '{char}'".
pub fn no_space_before(ch: char) -> ParserFn {
    let msg = format!("unexpected space before the closing '{ch}'");
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.pos == BytePos::ZERO {
            return;
        }
        let prior = c.input.get(prev(c, s.pos));
        let space = if fault(FAULT_NO_SPACE_BEFORE_UNICODE) {
            prior.is_whitespace()
        } else {
            is_whitespace(prior)
        };
        if space {
            s.mk_unexpected_error(&msg, Vec::new(), true);
        }
    })
}

/// `emphLike name delimKind char what plural noun getter setter ctxt` (`Parser.lean:1108-1122`):
/// `nodeFn name <| withStartPos fun openPos => atomicFn' (nodeFn delimKind <| asTokenFn
/// (asTokenFn (opener ctxt) >> notFollowedByFn (chFn ' ' false <|> chFn '\n' false) "space or
/// newline after opener")) >> recoverSkip (fun c s => …)`, where the body reads the content
/// `manyFn (inlineFn ((setter ctxt (some count)).inner))`, `unterminatedAtEnd openPos openStop
/// noun`, and the closer `nodeFn delimKind (asTokenFn (atomicFn' (noSpaceBefore >> repFn count
/// (expectFn (· == char) s!"'{delimiter}' to close {noun}"))) ctxt.tail)`.
pub fn emph_like(e: &'static EmphLike, ctxt: &InlineCtxt) -> ParserFn {
    let not_space = not_followed_by_fn(
        orelse_fn(ch_fn(' ', false), ch_fn('\n', false)),
        "space or newline after opener",
    );
    let open = atomic_fn_prime(node_fn(
        kind(e.delim_kind),
        as_token(andthen_fn(as_token(emph_opener(e, ctxt)), not_space)),
    ));
    let ctxt = ctxt.clone();
    let delim_kind = kind(e.delim_kind);
    node_fn(
        kind(e.name),
        with_start_pos(move |open_pos| {
            let ctxt = ctxt.clone();
            let delim_kind = delim_kind.clone();
            let body: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
                let open_stop = s.pos;
                let count = open_pos.byte_distance(open_stop);
                let delimiter = c.input.extract(open_pos, open_stop).to_owned();
                let inner_ctxt = if fault(FAULT_EMPH_DEPTH_NOT_SET) {
                    ctxt.inner()
                } else {
                    (e.setter)(&ctxt, Some(NatArg::from(count))).inner()
                };
                let ch = e.ch;
                let closer = node_fn(
                    delim_kind.clone(),
                    as_token_fn(
                        atomic_fn_prime(andthen_fn(
                            no_space_before(ch),
                            rep_fn(
                                count,
                                expect_fn(
                                    move |d| d == ch,
                                    &format!("'{delimiter}' to close {}", e.noun),
                                ),
                            ),
                        )),
                        ctxt.tail.clone(),
                    ),
                );
                let p = andthen_fn(
                    many_fn(inline_fn(&inner_ctxt)),
                    andthen_fn(
                        unterminated_at_end(open_pos, open_stop, e.noun, false),
                        closer,
                    ),
                );
                p(c, s);
            });
            andthen_fn(open.clone(), recover_skip(body))
        }),
    )
}

/// `emphFn ctxt` (`Parser.lean:1142-1146`): `emphLike Inline.emph emphDelimiter '_' "emphasize"
/// "underscores" "emphasis" (·.emphDepth) ({· with emphDepth := ·}) ctxt`.
pub fn emph_fn(ctxt: &InlineCtxt) -> ParserFn {
    emph_like(&EMPH, ctxt)
}

/// `boldFn ctxt` (`Parser.lean:1148-1152`): `emphLike Inline.bold boldDelimiter '*' "bold"
/// "asterisks" "bold text" (·.boldDepth) ({· with boldDepth := ·}) ctxt`.
pub fn bold_fn(ctxt: &InlineCtxt) -> ParserFn {
    emph_like(&BOLD, ctxt)
}

/// `codeFn.opener` (`Parser.lean:1167-1169`): `nodeFn codeDelimiter <| asTokenFn (many1Fn
/// (expectFn (· == '`') "backticks to open inline code"))`.
pub fn code_opener() -> ParserFn {
    node_fn(
        kind("codeDelimiter"),
        as_token(many1_fn(expect_fn(
            |d| d == '`',
            "backticks to open inline code",
        ))),
    )
}

/// `codeFn.closingBackticks count` (`Parser.lean:1170-1173`): `atomicFn' (repFn count <|
/// satisfyFn (· == '`') "backtick") >> notFollowedByFn (satisfyFn (· == '`') "`") "backtick"`.
pub fn closing_backticks(count: usize) -> ParserFn {
    let run = atomic_fn_prime(rep_fn(count, satisfy(|d| d == '`', "backtick")));
    let not_more = not_followed_by_fn(satisfy(|d| d == '`', "`"), "backtick");
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        run(c, s);
        if s.has_error() || fault(FAULT_CLOSING_BACKTICKS_LONGER) {
            return;
        }
        not_more(c, s);
    })
}

/// `codeFn.orUnclosedAt openPos openStop count p` (`Parser.lean:1174-1182`): `p`; when it
/// fails, its error becomes `unclosedCodeError c openPos openStop count`.
pub fn or_unclosed_at(
    open_pos: BytePos,
    open_stop: BytePos,
    count: NatArg,
    p: ParserFn,
) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if s.has_error() {
            s.error_msg = Some(unclosed_code_error(c, open_pos, open_stop, &count));
        }
    })
}

/// `codeFn.contentAndCloser openPos openStop` (`Parser.lean:1183-1200`): `recoverFn (recover :=
/// restOfLine) <| orUnclosed (nodeFn versoCodeKind (many1Fn (codeLine (count - 1)))) >>
/// codeBoundarySpacesToWs >> nodeFn codeDelimiter (asTokenFn (orUnclosed (closingBackticks
/// count)) ctxt.tail)`, with `count` the opener's length and `orUnclosed = orUnclosedAt openPos
/// openStop count`.
pub fn content_and_closer(ctxt: &InlineCtxt, open_pos: BytePos, open_stop: BytePos) -> ParserFn {
    let count = open_pos.byte_distance(open_stop);
    let or_unclosed = |p: ParserFn| or_unclosed_at(open_pos, open_stop, NatArg::from(count), p);
    let content = or_unclosed(node_fn(
        verso_code_kind(),
        many1_fn(code_line(ctxt, NatArg::from(count.saturating_sub(1)))),
    ));
    let closer = node_fn(
        kind("codeDelimiter"),
        as_token_fn(or_unclosed(closing_backticks(count)), ctxt.tail.clone()),
    );
    let p = andthen_fn(
        content,
        andthen_fn(Arc::new(code_boundary_spaces_to_ws), closer),
    );
    recover_fn(p, Arc::new(rest_of_line))
}

/// `codeFn.restOfLine rctx` (`Parser.lean:1201-1206`): back to the state before the content,
/// then the rest of the line as one code line (`nodeFn versoCodeKind (nodeFn nullKind (nodeFn
/// versoCodeLineKind (asTokenFn (takeWhileFn (· ≠ '\n')))))`), `codeBoundarySpacesToWs` and
/// `pushMissing`.
pub fn rest_of_line(rctx: RecoveryContext) -> ParserFn {
    let restore: ParserFn = Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if !fault(FAULT_REST_OF_LINE_NO_RESTORE) {
            s.restore(rctx.initial_size, rctx.initial_pos);
        }
    });
    let line: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        take_while_fn(|ch| ch != '\n', c, s);
    });
    let code = node_fn(
        verso_code_kind(),
        node_fn(
            kinds::null().clone(),
            node_fn(verso_code_line_kind(), as_token(line)),
        ),
    );
    andthen_fn(
        restore,
        andthen_fn(
            code,
            andthen_fn(Arc::new(code_boundary_spaces_to_ws), Arc::new(push_missing)),
        ),
    )
}

/// `codeFn.codeLine maxCount` (`Parser.lean:1207-1220`): `atomicFn' <| nodeFn versoCodeLineKind
/// <| asTokenFn (trailing := codeLineTailWs ctxt.baseColumn)` over the contents of the line
/// (`manyFn (codeContentsFn maxCount)`), its newline, or one more `codeContentsFn` when nothing
/// was read.
pub fn code_line(ctxt: &InlineCtxt, max_count: NatArg) -> ParserFn {
    let contents = code_contents_fn(max_count);
    let many = many_fn(contents.clone());
    let body: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        many(c, s);
        if s.has_error() {
            return;
        }
        let i = s.pos;
        if c.input.at_end(i) {
            if i == start_pos {
                contents(c, s);
            }
        } else if c.input.get(i) == '\n' {
            s.next(&c.input, i);
        } else if i == start_pos {
            contents(c, s);
        }
    });
    atomic_fn_prime(node_fn(
        verso_code_line_kind(),
        as_token_fn(body, code_line_tail_ws(ctxt.base_column)),
    ))
}

/// `codeFn.codeContentsFn maxCount` (`Parser.lean:1221-1223`): `atomicFn' (asTokenFn (satisfyFn
/// (maxCount > 0 && · == '`') >> atMostFn (maxCount - 1) (chFn '`') s!"at most {maxCount}
/// backticks")) <|> expectFn (fun ch => ch != '`' && ch != '\n') "a character other than a
/// backtick"` (`satisfyFn`'s default message "unexpected character").
pub fn code_contents_fn(max_count: NatArg) -> ParserFn {
    let positive = max_count.word() > 0;
    let run = atomic_fn_prime(as_token(andthen_fn(
        satisfy(move |d| positive && d == '`', "unexpected character"),
        at_most_fn(
            max_count.pred().word(),
            ch_fn('`', false),
            &format!("at most {max_count} backticks"),
        ),
    )));
    orelse_fn(
        run,
        expect_fn(
            |ch| ch != '`' && ch != '\n',
            "a character other than a backtick",
        ),
    )
}

/// `codeFn ctxt` (`Parser.lean:1155-1166`): `nodeFn Inline.code <| withStartPos fun openPos =>
/// atomicFn' opener >> (atomicFn' <| withStartPos fun openStop => contentAndCloser openPos
/// openStop)`.
pub fn code_fn(ctxt: &InlineCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    let opener = atomic_fn_prime(code_opener());
    node_fn(
        kind("Inline.code"),
        with_start_pos(move |open_pos| {
            let ctxt = ctxt.clone();
            andthen_fn(
                opener.clone(),
                atomic_fn_prime(with_start_pos(move |open_stop| {
                    content_and_closer(&ctxt, open_pos, open_stop)
                })),
            )
        }),
    )
}

/// `mathFn ctxt` (`Parser.lean:1228-1232`): `atomicFn' (nodeFn Inline.display_math <| nodeFn
/// displayMathMarker (strFn "$$") >> codeFn ctxt) <|> atomicFn' (nodeFn Inline.inline_math <|
/// nodeFn inlineMathMarker (strFn "$") >> codeFn ctxt)`.
pub fn math_fn(ctxt: &InlineCtxt) -> ParserFn {
    let display = atomic_fn_prime(node_fn(
        kind("Inline.display_math"),
        andthen_fn(
            node_fn(kind("displayMathMarker"), str_fn("$$")),
            code_fn(ctxt),
        ),
    ));
    let inline_marker = if fault(FAULT_MATH_MARKER_NO_NODE) {
        str_fn("$")
    } else {
        node_fn(kind("inlineMathMarker"), str_fn("$"))
    };
    let inline = atomic_fn_prime(node_fn(
        kind("Inline.inline_math"),
        andthen_fn(inline_marker, code_fn(ctxt)),
    ));
    orelse_fn(display, inline)
}
