//! **The generic helpers of the Verso parser** (`Lean/DocString/Parser.lean:15-395` at the
//! pinned toolchain; W10 step V1a of track T-verso). Each function is the port of the Lean
//! function it names, with Lean's control flow, messages and positions; Lean's tail-recursive
//! `partial def`s are loops (decision N3.5 of the native design: `atLeastAux`, `atMostAux`,
//! `takeUntilEscFn`), and the tree walk of `extendLastTrailing` is the iterative
//! [`Syntax::map_last_info`]. Nothing here recurses with the input, so no function needs the
//! native depth guard.
//!
//! The planted faults of the step (gate G-ORC; [`crate::native::faults::active`] with the family
//! `verso`, switched on by `tests/native_verso_faults.rs` under the feature `instrument-faults`)
//! are the constants `FAULT_*` below, each at the line it changes.

use crate::format::syntax_to_string;
use crate::name::Name;
use crate::native::faults;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::{kinds, BytePos, SourceInfo, Span, Syntax};
use crate::token::basic::{raw_fn, take_while_fn};
use crate::token::classes::is_whitespace;
use std::sync::Arc;

/// The family of the planted faults.
pub const FAMILY: &str = "verso";
/// Planted fault: [`describe_char`] quotes a newline instead of naming it.
pub const FAULT_DESCRIBE_NEWLINE: &str = "describe-newline-quoted";
/// Planted fault: [`at_least_aux`] keeps a failure without progress at `n = 0` instead of
/// restoring the state.
pub const FAULT_AT_LEAST_NO_RESTORE: &str = "at-least-no-restore";
/// Planted fault: [`atomic_fn_prime`] keeps the stack of the failed parser.
pub const FAULT_ATOMIC_PRIME_KEEPS_STACK: &str = "atomic-prime-keeps-stack";
/// Planted fault: [`ws_fallback`] records nothing (no trailing extended).
pub const FAULT_WS_FALLBACK_NO_EXTEND: &str = "ws-fallback-no-extend";
/// Planted fault: [`consumed_line_end`] does not require the trailing whitespace to end at the
/// current position.
pub const FAULT_CONSUMED_ANY_POS: &str = "consumed-line-end-any-pos";
/// Planted fault: [`doc_end_ws`] takes Unicode whitespace (Rust's `char::is_whitespace`) for
/// Lean's `Char.isWhitespace`.
pub const FAULT_DOC_END_UNICODE_WS: &str = "doc-end-unicode-ws";
/// Planted fault: [`ignore_fn`] keeps what `p` pushed.
pub const FAULT_IGNORE_NO_SHRINK: &str = "ignore-no-shrink";
/// Planted fault: [`code_boundary_spaces_to_ws`] leaves the last line's closing space as
/// content.
pub const FAULT_CODE_BOUNDARY_NO_DROP_LAST: &str = "code-boundary-no-drop-last";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// The line real Lean prints on standard error when `Option.get!` meets `none`
/// (`Init/Data/Option/BasicAux.lean:22`, with the location the toolchain prints): what
/// `Substring.Raw.all` (`Init/Data/String/Substring.lean:272-273`, `s.toSlice?.get!.all p`)
/// prints for a substring whose positions are no valid slice of its string.
pub const OPTION_GET_PANIC: &str =
    "PANIC at Option.get! Init.Data.Option.BasicAux:22:14: value is none";

/// The message of `atLeastAux` when an iteration consumed nothing (`Parser.lean:43`).
pub const AT_LEAST_NO_PROGRESS: &str =
    "invalid 'atLeast' parser combinator application, parser did not consume anything";

/// The message of `atMostAux` when an iteration consumed nothing (`Parser.lean:112-113`; the
/// string continuation drops the line break and the indentation).
pub const AT_MOST_NO_PROGRESS: &str =
    "invalid 'atMost' parser combinator application, parser did not consume anything";

/// `` ``versoCode `` (`Lean/DocString/Syntax.lean`): the kind of inline code content.
pub fn verso_code_kind() -> Name {
    Name::dotted("Lean.Doc.Parser.versoCode")
}

/// `versoCodeLineKind` (`Lean/DocString/Syntax.lean:130`): `` ``versoCodeLine ``.
pub fn verso_code_line_kind() -> Name {
    Name::dotted("Lean.Doc.Parser.versoCodeLine")
}

/// `String.Pos.Raw.prev` on the input text (`Init/Data/String/Basic.lean:2856-2885`): `0` at
/// `0`; one byte back past the end of the text; otherwise the start of the character that
/// contains the byte before `pos` (the start of the character `pos` is inside of, when it is
/// inside one).
pub fn prev(c: &ParserContext, pos: BytePos) -> BytePos {
    let text = c.input.input_string();
    let i = pos.byte_idx();
    if i == 0 {
        return BytePos::ZERO;
    }
    if i > text.len() {
        return BytePos::new(i - 1);
    }
    let mut j = i - 1;
    while j > 0 && !text.is_char_boundary(j) {
        j -= 1;
    }
    BytePos::new(j)
}

/// `Substring.Raw.all ⟨c.inputString, start, stop⟩ p` (`Init/Data/String/Substring.lean:272`):
/// `s.toSlice?.get!.all p`. When the positions are no slice of the text (one of them inside a
/// character or past the end, or `start > stop`) Lean panics in `Option.get!` and goes on with
/// the empty default slice, whose `all` is `true`; so does this, recording the panic line.
pub fn substring_all(
    c: &ParserContext,
    s: &mut ParserState,
    span: Span,
    p: impl Fn(char) -> bool,
) -> bool {
    let text = c.input.input_string();
    let (b, e) = (span.start.byte_idx(), span.stop.byte_idx());
    let valid = |i: usize| i <= text.len() && text.is_char_boundary(i);
    if !(valid(b) && valid(e) && b <= e) {
        s.lean_eprint(OPTION_GET_PANIC.to_owned());
        return true;
    }
    text.get(b..e).is_some_and(|t| t.chars().all(p))
}

/// `atomicFn' p` (`Parser.lean:27-34`): runs `p`; on failure the position, the stack size and
/// the recovered errors go back to what they were before `p` (the error stays).
pub fn atomic_fn_prime(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stx_stack.size();
        let ini_errs = s.recovered_errors.clone();
        p(c, s);
        if s.has_error() {
            if !fault(FAULT_ATOMIC_PRIME_KEEPS_STACK) {
                s.stx_stack.shrink(ini_sz);
            }
            s.pos = ini_pos;
            s.recovered_errors = ini_errs;
        }
    })
}

/// `atLeastAux n p` (`Parser.lean:36-46`; a loop for Lean's tail call): `p` again and again;
/// a failure without progress after at least `n` runs is undone, any other failure stays; a run
/// that succeeds without consuming fails with [`AT_LEAST_NO_PROGRESS`]; the results of a run
/// that pushed more than one element become one null node.
pub fn at_least_aux(n: usize, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let mut n = n;
        loop {
            let ini_sz = s.stack_size();
            let ini_pos = s.pos;
            p(c, s);
            if s.has_error() {
                if ini_pos == s.pos && n == 0 && !fault(FAULT_AT_LEAST_NO_RESTORE) {
                    s.restore(ini_sz, ini_pos);
                }
                return;
            }
            if ini_pos == s.pos {
                s.mk_unexpected_error(AT_LEAST_NO_PROGRESS, Vec::new(), true);
                return;
            }
            if s.stack_size() > ini_sz + 1 {
                s.mk_node(kinds::null().clone(), ini_sz);
            }
            n = n.saturating_sub(1);
        }
    })
}

/// `atLeastFn n p` (`Parser.lean:48-51`): [`at_least_aux`] under one null node.
pub fn at_least_fn(n: usize, p: ParserFn) -> ParserFn {
    let aux = at_least_aux(n, p);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        aux(c, s);
        s.mk_node(kinds::null().clone(), ini_sz);
    })
}

/// `skipFn` (`Parser.lean:56`): does nothing.
pub fn skip_fn(_: &ParserContext, _: &mut ParserState) {}

/// `eatSpaces` (`Parser.lean:58`): `takeWhileFn (· == ' ')`.
pub fn eat_spaces(c: &ParserContext, s: &mut ParserState) {
    take_while_fn(|ch| ch == ' ', c, s);
}

/// `repFn n p` (`Parser.lean:60-62`): `p >> p >> … ` (`n` times; `skipFn` for 0), stopping at
/// the first failure as `andthenFn` does.
pub fn rep_fn(n: usize, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        for _ in 0..n {
            p(c, s);
            if s.has_error() {
                return;
            }
        }
    })
}

/// `describeChar ch` (`Parser.lean:68-71`): `newline`, `tab`, or the character quoted.
pub fn describe_char(ch: char) -> String {
    if ch == '\n' && !fault(FAULT_DESCRIBE_NEWLINE) {
        "newline".to_owned()
    } else if ch == '\t' {
        "tab".to_owned()
    } else {
        format!("'{ch}'")
    }
}

/// `expectFn p expected` (`Parser.lean:77-81`): one character that satisfies `p`; at the end of
/// the input `unexpected end of input`, otherwise `unexpected <describeChar>`, both with
/// `expected` (`c.get'` reads Lean's default character `'A'` inside a character).
pub fn expect_fn(p: impl Fn(char) -> bool + Send + Sync + 'static, expected: &str) -> ParserFn {
    let expected = expected.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(vec![expected.clone()]);
        } else if p(c.input.get(i)) {
            s.next(&c.input, i);
        } else {
            let msg = format!("unexpected {}", describe_char(c.input.get(i)));
            s.mk_unexpected_error(&msg, vec![expected.clone()], true);
        }
    })
}

/// `expectChFn c trailingWs` (`Parser.lean:88-89`): `rawFn (expectFn (· == c) s!"'{c}'")
/// trailingWs`.
pub fn expect_ch_fn(ch: char, trailing_ws: bool) -> ParserFn {
    raw_fn(expect_fn(move |d| d == ch, &format!("'{ch}'")), trailing_ws)
}

/// `expectedFn msg p` (`Parser.lean:96-101`): an error of `p` at the position where it started
/// becomes `{ expected := [msg] }`.
pub fn expected_fn(msg: &str, p: ParserFn) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        p(c, s);
        if s.has_error() && s.pos == ini_pos {
            s.set_error(ParserError {
                expected: vec![msg.clone()],
                ..ParserError::default()
            });
        }
    })
}

/// `atMostAux n p msg` (`Parser.lean:103-116`; a loop for Lean's tail call): up to `n` runs of
/// `p`, then `notFollowedByFn p msg`; a failure without progress is undone, a run without
/// progress fails with [`AT_MOST_NO_PROGRESS`], several results of one run become a null node.
pub fn at_most_aux(n: usize, p: ParserFn, msg: &str) -> ParserFn {
    let unexpected = format!("unexpected {msg}");
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let mut n = n;
        loop {
            let ini_sz = s.stack_size();
            let ini_pos = s.pos;
            if n == 0 {
                // `notFollowedByFn p msg` (`Lean/Parser/Basic.lean`).
                p(c, s);
                if s.has_error() {
                    s.restore(ini_sz, ini_pos);
                } else {
                    s.restore(ini_sz, ini_pos);
                    s.mk_unexpected_error(&unexpected, Vec::new(), true);
                }
                return;
            }
            p(c, s);
            if s.has_error() {
                if ini_pos == s.pos {
                    s.restore(ini_sz, ini_pos);
                }
                return;
            }
            if ini_pos == s.pos {
                s.mk_unexpected_error(AT_MOST_NO_PROGRESS, Vec::new(), true);
                return;
            }
            if s.stack_size() > ini_sz + 1 {
                s.mk_node(kinds::null().clone(), ini_sz);
            }
            n -= 1;
        }
    })
}

/// `atMostFn n p msg` (`Parser.lean:118-121`): [`at_most_aux`] under one null node.
pub fn at_most_fn(n: usize, p: ParserFn, msg: &str) -> ParserFn {
    let aux = at_most_aux(n, p, msg);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        aux(c, s);
        s.mk_node(kinds::null().clone(), ini_sz);
    })
}

/// `isRefNameChar` (`Parser.lean:129-131`): every character except `[`, `]`, `^`, `\`, line
/// feed and tab.
pub fn is_ref_name_char(ch: char) -> bool {
    !matches!(ch, '[' | ']' | '^' | '\\' | '\n' | '\t')
}

/// `satisfyEscFn p errorMsg` (`Parser.lean:134-145`): a backslash and the character after it,
/// or one character that satisfies `p`; `unexpected end of input` at the end (also after the
/// backslash), `errorMsg` otherwise.
pub fn satisfy_esc_fn(
    p: impl Fn(char) -> bool + Send + Sync + 'static,
    error_msg: &str,
) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(Vec::new());
        } else if c.input.get(i) == '\\' {
            s.next(&c.input, i);
            let i = s.pos;
            if c.input.at_end(i) {
                s.mk_eoi_error(Vec::new());
            } else {
                s.next(&c.input, i);
            }
        } else if p(c.input.get(i)) {
            s.next(&c.input, i);
        } else {
            s.mk_unexpected_error(&error_msg, Vec::new(), true);
        }
    })
}

/// `takeUntilEscFn p` (`Parser.lean:147-156`; a loop for Lean's tail call): characters up to
/// one that satisfies `p` or the end, a backslash taking the character after it along; a
/// backslash at the end fails with `unexpected end of input`.
pub fn take_until_esc_fn(p: impl Fn(char) -> bool + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| loop {
        let i = s.pos;
        if c.input.at_end(i) {
            return;
        }
        if c.input.get(i) == '\\' {
            s.next(&c.input, i);
            let i = s.pos;
            if c.input.at_end(i) {
                s.mk_eoi_error(Vec::new());
                return;
            }
            s.next(&c.input, i);
        } else if p(c.input.get(i)) {
            return;
        } else {
            s.next(&c.input, i);
        }
    })
}

/// `ignoreFn p` (`Parser.lean:161-164`): `p` with its results dropped from the stack.
pub fn ignore_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stx_stack.size();
        p(c, s);
        if !fault(FAULT_IGNORE_NO_SHRINK) {
            s.shrink_stack(ini_sz);
        }
    })
}

/// `extendLastTrailing input stopPos stx` (`Parser.lean:171-191`): the trailing whitespace of
/// the last atom or identifier with `original` information extended to `stop_pos` (its start
/// kept), and whether there was one. Iterative ([`Syntax::map_last_info`], decision N3.5): the
/// children of a node from the last to the first, stopping at the first token changed; other
/// information and `missing` are passed over.
pub fn extend_last_trailing(stop_pos: BytePos, stx: &Syntax) -> (Syntax, bool) {
    stx.map_last_info(&mut |info| match *info {
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } => Some(SourceInfo::Original {
            leading,
            pos,
            trailing: Span::new(trailing.start, stop_pos),
            end_pos,
        }),
        _ => None,
    })
}

/// `extendTrailingAbove input base stopPos s` (`Parser.lean:198-220`): the elements above `base`
/// are popped from the top until one has a token that [`extend_last_trailing`] extends; that one
/// goes back extended, the others back as they were. The flag says whether one was extended.
pub fn extend_trailing_above(base: usize, stop_pos: BytePos, s: &mut ParserState) -> bool {
    let mut saved: Vec<Syntax> = Vec::new();
    let mut extended = false;
    while s.stx_stack.size() > base {
        let top = s.stack_back();
        s.pop_syntax();
        let (top, ext) = extend_last_trailing(stop_pos, &top);
        if ext {
            s.push_syntax(top);
            extended = true;
            break;
        }
        saved.push(top);
    }
    for top in saved.into_iter().rev() {
        s.push_syntax(top);
    }
    extended
}

/// `wsFallback ws base` (`Parser.lean:229-233`): `ws`; what it consumed (without error) becomes
/// the trailing whitespace of the most recent token above `base`.
pub fn ws_fallback(ws: ParserFn, base: usize) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        ws(c, s);
        if s.has_error() || s.pos == start_pos || fault(FAULT_WS_FALLBACK_NO_EXTEND) {
            return;
        }
        let stop = s.pos;
        extend_trailing_above(base, stop, s);
    })
}

/// `withTrailing ws` (`Parser.lean:240-241`): [`ws_fallback`] above the element on top of the
/// stack (`size - 1`, `0` on an empty stack as Lean's `Nat` subtraction).
pub fn with_trailing(ws: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stx_stack.size().saturating_sub(1);
        ws_fallback(ws.clone(), base)(c, s);
    })
}

/// `lineTailWsFn` (`Parser.lean:250`): `takeWhileFn (fun ch => ch == ' ' || ch == '\n')`.
pub fn line_tail_ws_fn(c: &ParserContext, s: &mut ParserState) {
    take_while_fn(|ch| ch == ' ' || ch == '\n', c, s);
}

/// `eatIndent col` (`Parser.lean:256-263`): up to `col` spaces (`for _ in 0...col`, `col`
/// rounds), stopping at the end or at another character.
pub fn eat_indent(col: usize) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        for _ in 0..col {
            let i = s.pos;
            if c.input.at_end(i) || c.input.get(i) != ' ' {
                return;
            }
            s.next(&c.input, i);
        }
    })
}

/// `versoCodeBoundarySpaces str` (`Lean/DocString/Syntax.lean:210-211`): starts and ends with a
/// space and has a character other than a space.
pub fn verso_code_boundary_spaces(text: &str) -> bool {
    text.starts_with(' ') && text.ends_with(' ') && text.chars().any(|ch| ch != ' ')
}

/// `codeBoundarySpacesToWs.originalLine` (`Parser.lean:295-297`).
fn original_line(stx: &Syntax) -> bool {
    match stx {
        Syntax::Node(node) if node.kind == verso_code_line_kind() && node.args.len() == 1 => {
            matches!(&node.args[0], Syntax::Atom(atom) if matches!(atom.info, SourceInfo::Original { .. }))
        }
        _ => false,
    }
}

/// The one original atom of a node with exactly one child (the shape `lineStart`, `dropFirst`
/// and `dropLast` match, `Parser.lean:298-313`), with the node's information and kind.
fn single_original_atom(stx: &Syntax) -> Option<(&crate::syntax::SyntaxNode, SourceInfo, &str)> {
    let Syntax::Node(node) = stx else {
        return None;
    };
    if node.args.len() != 1 {
        return None;
    }
    let Syntax::Atom(atom) = &node.args[0] else {
        return None;
    };
    match atom.info {
        SourceInfo::Original { .. } => Some((node, atom.info, &atom.val)),
        _ => None,
    }
}

/// `codeBoundarySpacesToWs.lineStart` (`Parser.lean:298-300`).
fn line_start(stx: &Syntax) -> Option<BytePos> {
    match single_original_atom(stx)? {
        (_, SourceInfo::Original { pos, .. }, _) => Some(pos),
        _ => None,
    }
}

/// `codeBoundarySpacesToWs.dropFirst` (`Parser.lean:301-307`): the token starts one byte later
/// (`start + ' '`), with an empty leading there, and loses its first character.
fn drop_first(stx: &Syntax) -> Syntax {
    let Some((
        node,
        SourceInfo::Original {
            trailing,
            end_pos,
            pos,
            ..
        },
        val,
    )) = single_original_atom(stx)
    else {
        return stx.clone();
    };
    let start = pos.offset_by(' '.len_utf8());
    let info = SourceInfo::Original {
        leading: Span::new(start, start),
        pos: start,
        trailing,
        end_pos,
    };
    let rest: String = val.chars().skip(1).collect();
    Syntax::node(
        node.info,
        node.kind.clone(),
        vec![Syntax::atom(info, &rest)],
    )
}

/// `codeBoundarySpacesToWs.dropLast` (`Parser.lean:308-313`): the token ends one byte earlier
/// (`stop - ' '`), its trailing starts there, and it loses its last character.
fn drop_last(stx: &Syntax) -> Syntax {
    let Some((
        node,
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        },
        val,
    )) = single_original_atom(stx)
    else {
        return stx.clone();
    };
    let w = ' '.len_utf8();
    let info = SourceInfo::Original {
        leading,
        pos,
        trailing: Span::new(trailing.start.unoffset_by(w), trailing.stop),
        end_pos: end_pos.unoffset_by(w),
    };
    let mut rest = val.to_owned();
    rest.pop();
    Syntax::node(
        node.info,
        node.kind.clone(),
        vec![Syntax::atom(info, &rest)],
    )
}

/// `codeBoundarySpacesToWs` (`Parser.lean:272-313`): when the inline code content on top of the
/// stack begins and ends with a space and has another character, the first line's opening space
/// becomes the trailing whitespace of the token below the content and the last line's closing
/// space the trailing whitespace of the last line's token. Every other shape is one of Lean's
/// internal errors (`mkError`), the top printed with `toString` ([`syntax_to_string`]).
pub fn code_boundary_spaces_to_ws(_: &ParserContext, s: &mut ParserState) {
    let top = s.stack_back();
    let parts = match &top {
        Syntax::Node(node) if node.kind == verso_code_kind() && node.args.len() == 1 => {
            match &node.args[0] {
                Syntax::Node(inner) if inner.kind == *kinds::null() => {
                    Some((node.info, inner.info, inner.args.clone()))
                }
                _ => None,
            }
        }
        _ => None,
    };
    let Some((info, info_inner, lines)) = parts else {
        s.mk_error(&format!(
            "internal error: expected inline code content on stack top, got {}",
            syntax_to_string(&top)
        ));
        return;
    };
    let line_kind = verso_code_line_kind();
    let text: String = lines
        .iter()
        .map(|l| l.is_lit(&line_kind).unwrap_or(""))
        .collect();
    if !verso_code_boundary_spaces(&text) {
        return;
    }
    if !lines.iter().all(original_line) {
        s.mk_error("internal error: expected code lines with original source info");
        return;
    }
    let mut new_lines = lines.clone();
    if let Some(first) = new_lines.first_mut() {
        *first = drop_first(first);
    }
    if !fault(FAULT_CODE_BOUNDARY_NO_DROP_LAST) {
        let last = new_lines.len().saturating_sub(1);
        if let Some(l) = new_lines.get_mut(last) {
            *l = drop_last(l);
        }
    }
    match lines.first().and_then(line_start) {
        None => s.mk_error("internal error: expected code lines with original source info"),
        Some(start) => {
            s.pop_syntax();
            let base = s.stx_stack.size().saturating_sub(1);
            let extended = extend_trailing_above(base, start.offset_by(' '.len_utf8()), s);
            if extended {
                let inner = Syntax::node(info_inner, kinds::null().clone(), new_lines);
                s.push_syntax(Syntax::node(info, verso_code_kind(), vec![inner]));
            } else {
                s.mk_error("internal error: expected a token below the inline code content");
            }
        }
    }
}

/// `afterLineEnd c s` (`Parser.lean:319-320`): the character before the position is a line
/// feed (`c.get (c.prev s.pos)`, read on the whole text, past a moved end position too).
pub fn after_line_end(c: &ParserContext, s: &ParserState) -> bool {
    s.pos > BytePos::ZERO && c.input.get(prev(c, s.pos)) == '\n'
}

/// `codeLineTailWs col` (`Parser.lean:327-328`): [`eat_indent`] after a line end.
pub fn code_line_tail_ws(col: usize) -> ParserFn {
    let eat = eat_indent(col);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if after_line_end(c, s) {
            eat(c, s);
        }
    })
}

/// `consumedLineEnd s` (`Parser.lean:334-340`): the first stack element from the top with
/// `original` tail information decides: its trailing whitespace ends at the position and
/// contains a line feed (`!trail.all (· != '\n')`, [`substring_all`]).
pub fn consumed_line_end(c: &ParserContext, s: &mut ParserState) -> bool {
    let mut i = s.stx_stack.size();
    while i > 0 {
        i -= 1;
        let tail = s
            .stx_stack
            .get(i)
            .map(Syntax::get_tail_info)
            .unwrap_or_default();
        if let SourceInfo::Original { trailing, .. } = tail {
            let at_pos = trailing.stop == s.pos || fault(FAULT_CONSUMED_ANY_POS);
            return at_pos && !substring_all(c, s, trailing, |ch| ch != '\n');
        }
    }
    false
}

/// `atNewLine c s` (`Parser.lean:347-348`).
pub fn at_new_line(c: &ParserContext, s: &mut ParserState) -> bool {
    after_line_end(c, s) || consumed_line_end(c, s)
}

/// `unlessLineEndConsumed p` (`Parser.lean:353-354`).
pub fn unless_line_end_consumed(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if !consumed_line_end(c, s) {
            p(c, s);
        }
    })
}

/// `optNlWs blanks` (`Parser.lean:359-362`): a line feed and then `blanks`, or nothing.
pub fn opt_nl_ws(blanks: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if !c.input.at_end(i) && c.input.get(i) == '\n' {
            s.next(&c.input, i);
            blanks(c, s);
        }
    })
}

/// `docEndWs` (`Parser.lean:367-371`): to the end position when everything up to it is
/// `Char.isWhitespace` ([`substring_all`] on the whole text).
pub fn doc_end_ws(c: &ParserContext, s: &mut ParserState) {
    let end = c.input.end_pos();
    if s.pos < end {
        let unicode = fault(FAULT_DOC_END_UNICODE_WS);
        let ws = |ch: char| {
            if unicode {
                ch.is_whitespace()
            } else {
                is_whitespace(ch)
            }
        };
        if substring_all(c, s, Span::new(s.pos, end), ws) {
            s.set_pos(end);
        }
    }
}

/// `asTokenAux trailing startPos` (`Parser.lean:373-383`): the text from `start_pos` to the
/// position as one atom whose trailing whitespace is what `trailing` consumes (empty when it
/// fails; the error stays).
pub fn as_token_aux(trailing: ParserFn, start_pos: BytePos) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let stop_pos = s.pos;
        let leading = Span::empty_at(start_pos);
        let val = c.input.extract(start_pos, stop_pos).to_owned();
        trailing(c, s);
        let trail = if s.has_error() {
            Span::empty_at(stop_pos)
        } else {
            c.input.substring(stop_pos, s.pos)
        };
        s.push_syntax(Syntax::atom(
            SourceInfo::Original {
                leading,
                pos: start_pos,
                trailing: trail,
                end_pos: stop_pos,
            },
            &val,
        ));
    })
}

/// `asTokenFn p trailing` (`Parser.lean:389-394`): `p`, its results dropped, then
/// [`as_token_aux`] from where `p` started.
pub fn as_token_fn(p: ParserFn, trailing: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        let ini_sz = s.stx_stack.size();
        p(c, s);
        if s.has_error() {
            return;
        }
        s.shrink_stack(ini_sz);
        as_token_aux(trailing.clone(), start_pos)(c, s);
    })
}
