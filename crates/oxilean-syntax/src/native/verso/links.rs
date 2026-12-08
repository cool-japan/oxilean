//! **Links, footnotes, link targets, images and roles of the Verso parser** (W10 step V3b of
//! track T-verso): `linkFn`, `footnoteFn`, `linkTargetFn` with its local functions (`notUrlEnd`,
//! `notRefEnd`, `ref`, `url`), `imageFn` and `roleFn` with its local functions
//! (`nameAndArgsThenContent`, `closingBraceOnLine`, `nameAndArgs`, `closeMsg`, `bracketed`,
//! `nonBracketed`, `noContent`) (`Lean/DocString/Parser.lean:1240-1326`), each the port of the
//! Lean declaration it names.
//!
//! The content of a link and of a bracketed role is `inlineFn` of an inner context, and the
//! content of a role without brackets is `delimitedInlineFn` of the role's own context; both
//! lead back to these functions, so they are built when the parser runs (as Lean's mutual
//! `partial` functions are evaluated), never when it is built.
//!
//! Recursion the category depth guard does not see (decision N3.5): a link's and a bracketed
//! role's content passes through [`super::paragraph::inline_fn`], which runs under
//! [`crate::native::guard::native_depth_guard`]; a role without brackets runs
//! `delimitedInlineFn` directly (`{a}{a}{a}…`: `roleFn` → `nonBracketed` →
//! `delimitedInlineFn` → `roleFn`, never through `inlineFn`), so [`role_non_bracketed`] runs
//! it under [`native_depth_guard`] itself: one guard level per nesting level on both paths.

use super::args::{arg_end_ws_fn, name_and_args_fn, ref_name_fn};
use super::contexts::{not_in_link, InlineCtxt};
use super::helpers::{
    as_token_fn, atomic_fn_prime, describe_char, expect_ch_fn, expected_fn, ignore_fn,
    satisfy_esc_fn, skip_fn, take_until_esc_fn, with_trailing, ws_fallback, FAMILY,
};
use super::lines::skip_to_newline;
use super::markers::str_fn;
use super::paragraph::{delimited_inline_fn, inline_fn};
use super::position::with_current_stack_size;
use super::recovery::{
    close_ref_name, recover_at_err_pos, recover_eol, recover_eol_at_err_pos,
    recover_line_at_err_pos, recover_pending_error, recover_skip,
};
use crate::engine::choice::{not_followed_by_fn, orelse_fn};
use crate::engine::repetition::{many1_fn, many_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::native::guard::native_depth_guard;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::{kinds, Syntax};
use crate::token::basic::{ch_fn, raw_fn, take_until_fn};
use std::sync::Arc;

/// Planted fault: the content of a link is read with `inLink := false`.
pub const FAULT_LINK_CONTENT_NOT_IN_LINK: &str = "link-content-not-in-link";
/// Planted fault: `linkTargetFn` keeps the error of `ref <|> url` (no rewrite of `expected`).
pub const FAULT_TARGET_KEEPS_EXPECTED: &str = "target-keeps-expected";
/// Planted fault: the alt text of an image runs over a newline (stops only at `]`).
pub const FAULT_IMAGE_ALT_CROSSES_NEWLINE: &str = "image-alt-crosses-newline";
/// Planted fault: `footnoteFn` recovers with `recoverEolAtErrPos` (the newline not consumed).
pub const FAULT_FOOTNOTE_EOL_RECOVERY: &str = "footnote-eol-recovery";
/// Planted fault: the closing brace of a role is consumed without its atom.
pub const FAULT_ROLE_CLOSER_NO_ATOM: &str = "role-closer-no-atom";
/// Planted fault: `roleFn.noContent` pushes two null nodes instead of three.
pub const FAULT_NO_CONTENT_TWO: &str = "no-content-two";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// `p₁ >> p₂ >> …`.
fn seq(ps: Vec<ParserFn>) -> ParserFn {
    let mut it = ps.into_iter().rev();
    let last = it.next().unwrap_or_else(|| Arc::new(skip_fn));
    it.fold(last, |acc, p| andthen_fn(p, acc))
}

/// `asTokenFn p` with Lean's default trailing parser `skipFn`.
fn as_token(p: ParserFn) -> ParserFn {
    as_token_fn(p, Arc::new(skip_fn))
}

/// A parser built from `make` each time it runs (Lean's mutual `partial` definitions).
fn lazy(make: impl Fn() -> ParserFn + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| make()(c, s))
}

/// `linkFn ctxt` (`Parser.lean:1241-1246`): `nodeFn Inline.link <| (atomicFn' (notInLink
/// ctxt >> strFn "[" >> notFollowedByFn (chFn '^') "'^'")) >> (recoverEol <| many1Fn
/// (inlineFn {ctxt.inner with inLink := true}) >> strFn "]" >> linkTargetFn ctxt.tail)`.
pub fn link_fn(ctxt: &InlineCtxt) -> ParserFn {
    let opener = atomic_fn_prime(seq(vec![
        not_in_link(ctxt),
        str_fn("["),
        not_followed_by_fn(ch_fn('^', false), "'^'"),
    ]));
    let inner = InlineCtxt {
        in_link: !fault(FAULT_LINK_CONTENT_NOT_IN_LINK),
        ..ctxt.inner()
    };
    let content = lazy(move || many1_fn(inline_fn(&inner)));
    let rest = recover_eol(seq(vec![
        content,
        str_fn("]"),
        link_target_fn(ctxt.tail.clone()),
    ]));
    node_fn(kind("Inline.link"), andthen_fn(opener, rest))
}

/// `footnoteFn ctxt` (`Parser.lean:1249-1254`): `nodeFn Inline.footnote <| (atomicFn'
/// (notInLink ctxt >> strFn "[^")) >> (recoverLineAtErrPos <| nodeFn versoRefKind (asTokenFn
/// (refNameFn "a footnote name")) >> closeRefName >> withTrailing ctxt.tail)`.
pub fn footnote_fn(ctxt: &InlineCtxt) -> ParserFn {
    let opener = atomic_fn_prime(andthen_fn(not_in_link(ctxt), str_fn("[^")));
    let body = seq(vec![
        node_fn(kind("versoRef"), as_token(ref_name_fn("a footnote name"))),
        close_ref_name(),
        with_trailing(ctxt.tail.clone()),
    ]);
    let rest = if fault(FAULT_FOOTNOTE_EOL_RECOVERY) {
        recover_eol_at_err_pos(body)
    } else {
        recover_line_at_err_pos(body)
    };
    node_fn(kind("Inline.footnote"), andthen_fn(opener, rest))
}

/// `linkTargetFn.notUrlEnd` (`Parser.lean:1265`): `expectedFn "URL" (satisfyEscFn (· ∉
/// ")\n".toList)) >> takeUntilEscFn (· ∈ ")\n".toList)`.
pub fn not_url_end() -> ParserFn {
    andthen_fn(
        expected_fn(
            "URL",
            satisfy_esc_fn(|ch| ch != ')' && ch != '\n', "unexpected character"),
        ),
        take_until_esc_fn(|ch| ch == ')' || ch == '\n'),
    )
}

/// `linkTargetFn.notRefEnd` (`Parser.lean:1266`): `refNameFn "a reference name"`.
pub fn not_ref_end() -> ParserFn {
    ref_name_fn("a reference name")
}

/// `linkTargetFn.ref tail` (`Parser.lean:1267-1271`): `nodeFn LinkTarget.ref <| (atomicFn' <|
/// strFn "[") >> recoverEolAtErrPos (nodeFn versoRefKind (asTokenFn notRefEnd) >> closeRefName
/// >> withTrailing tail)`.
pub fn link_target_ref(tail: ParserFn) -> ParserFn {
    node_fn(
        kind("LinkTarget.ref"),
        andthen_fn(
            atomic_fn_prime(str_fn("[")),
            recover_eol_at_err_pos(seq(vec![
                node_fn(kind("versoRef"), as_token(not_ref_end())),
                close_ref_name(),
                with_trailing(tail),
            ])),
        ),
    )
}

/// `linkTargetFn.url tail` (`Parser.lean:1272-1276`): `nodeFn LinkTarget.url <| (atomicFn' <|
/// strFn "(") >> recoverEolAtErrPos (nodeFn versoLinkUrlKind (asTokenFn notUrlEnd) >> strFn
/// ")" >> withTrailing tail)`.
pub fn link_target_url(tail: ParserFn) -> ParserFn {
    node_fn(
        kind("LinkTarget.url"),
        andthen_fn(
            atomic_fn_prime(str_fn("(")),
            recover_eol_at_err_pos(seq(vec![
                node_fn(kind("versoLinkUrl"), as_token(not_url_end())),
                str_fn(")"),
                with_trailing(tail),
            ])),
        ),
    )
}

/// The `expected` text of [`link_target_fn`]'s error.
const LINK_TARGET_EXPECTED: &str = "link target '(url)' or '[ref]' (use '\\[' for a literal '[')";

/// `linkTargetFn tail` (`Parser.lean:1256-1263`): `ref <|> url`; on an error, the error with its
/// `expected` list replaced by `["link target '(url)' or '[ref]' (use '\\[' for a literal
/// '[')"]` (the `none` arm of Lean's `match` is unreachable: `hasError` is `errorMsg.isSome`).
pub fn link_target_fn(tail: ParserFn) -> ParserFn {
    let p = orelse_fn(link_target_ref(tail.clone()), link_target_url(tail));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if fault(FAULT_TARGET_KEEPS_EXPECTED) {
            return;
        }
        if let Some(e) = s.error_msg.clone() {
            s.set_error(ParserError {
                expected: vec![LINK_TARGET_EXPECTED.to_owned()],
                ..e
            });
        }
    })
}

/// `imageFn tail` (`Parser.lean:1279-1286`): `nodeFn Inline.image <| atomicFn' (strFn "![") >>
/// (recoverSkip <| nodeFn versoImageAltKind (asTokenFn (takeUntilEscFn (· ∈ "]\n".toList))) >>
/// strFn "]" >> linkTargetFn tail)`.
pub fn image_fn(tail: ParserFn) -> ParserFn {
    let alt = if fault(FAULT_IMAGE_ALT_CROSSES_NEWLINE) {
        take_until_esc_fn(|ch| ch == ']')
    } else {
        take_until_esc_fn(|ch| ch == ']' || ch == '\n')
    };
    node_fn(
        kind("Inline.image"),
        andthen_fn(
            atomic_fn_prime(str_fn("![")),
            recover_skip(seq(vec![
                node_fn(kind("versoImageAlt"), as_token(alt)),
                str_fn("]"),
                link_target_fn(tail),
            ])),
        ),
    )
}

/// `roleFn.closeMsg` (`Parser.lean:1314`).
pub const CLOSE_MSG: &str =
    "positional argument, named argument, flag, or '}' (use '\\{' for a literal '{')";

/// `roleFn.closingBraceOnLine` (`Parser.lean:1302-1303`): `atomicFn' (ignoreFn (takeUntilFn
/// (fun c => c == '}' || c == '\n')) >> chFn '}')`.
pub fn role_closing_brace_on_line() -> ParserFn {
    let skip: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        take_until_fn(|ch| ch == '}' || ch == '\n', c, s);
    });
    atomic_fn_prime(andthen_fn(ignore_fn(skip), ch_fn('}', false)))
}

/// The closer of `roleFn.nameAndArgs` (`Parser.lean:1308-1313`): `rawFn (fun c s => …) false`;
/// at the end `s.mkEOIError [closeMsg]`, a `}` is consumed, any other character `unexpected
/// {describeChar c}` with `[closeMsg]`.
fn role_closer() -> ParserFn {
    let check: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(vec![CLOSE_MSG.to_owned()]);
        } else if c.input.get(i) == '}' {
            s.next(&c.input, i);
        } else {
            let msg = format!("unexpected {}", describe_char(c.input.get(i)));
            s.set_pos(i);
            s.mk_unexpected_error(&msg, vec![CLOSE_MSG.to_owned()], true);
        }
    });
    if fault(FAULT_ROLE_CLOSER_NO_ATOM) {
        return check;
    }
    raw_fn(check, false)
}

/// `roleFn.nameAndArgs base` (`Parser.lean:1304-1313`): `withTrailing eatSpaces >>
/// nameAndArgsFn (tail := argEndWs) (closes := (· == '}')) >> wsFallback eatSpaces base >>
/// rawFn (the closer) false`.
pub fn role_name_and_args(base: usize) -> ParserFn {
    seq(vec![
        with_trailing(Arc::new(super::helpers::eat_spaces)),
        name_and_args_fn(arg_end_ws_fn(), Arc::new(|ch| ch == '}')),
        ws_fallback(Arc::new(super::helpers::eat_spaces), base),
        role_closer(),
    ])
}

/// `roleFn.bracketed ctxt` (`Parser.lean:1315-1318`): `atomicFn' (nodeFn nullKind (expectChFn
/// '[')) >> recoverEolAtErrPos (manyFn (inlineFn ctxt.inner) >> nodeFn nullKind (expectChFn
/// ']' >> withTrailing ctxt.tail))`.
pub fn role_bracketed(ctxt: &InlineCtxt) -> ParserFn {
    let inner = ctxt.inner();
    let content = lazy(move || many_fn(inline_fn(&inner)));
    andthen_fn(
        atomic_fn_prime(node_fn(kinds::null().clone(), expect_ch_fn('[', false))),
        recover_eol_at_err_pos(andthen_fn(
            content,
            node_fn(
                kinds::null().clone(),
                andthen_fn(expect_ch_fn(']', false), with_trailing(ctxt.tail.clone())),
            ),
        )),
    )
}

/// `roleFn.nonBracketed ctxt` (`Parser.lean:1319-1322`): a null node, `nodeFn nullKind
/// (delimitedInlineFn ctxt)`, a null node; the `delimitedInlineFn` runs one level of
/// [`native_depth_guard`] deeper (decision N3.5, the module documentation).
pub fn role_non_bracketed(ctxt: &InlineCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        s.push_syntax(Syntax::mk_null_node(Vec::new()));
        let ini_sz = s.stack_size();
        native_depth_guard(c, s, |c, s| delimited_inline_fn(&ctxt)(c, s));
        s.mk_node(kinds::null().clone(), ini_sz);
        s.push_syntax(Syntax::mk_null_node(Vec::new()));
    })
}

/// `roleFn.noContent` (`Parser.lean:1323-1324`): three null nodes.
pub fn role_no_content(_c: &ParserContext, s: &mut ParserState) {
    let n = if fault(FAULT_NO_CONTENT_TWO) { 2 } else { 3 };
    for _ in 0..n {
        s.push_syntax(Syntax::mk_null_node(Vec::new()));
    }
}

/// `roleFn.nameAndArgsThenContent ctxt base` (`Parser.lean:1297-1300`): `recoverAtErrPos
/// (nameAndArgs base) closingBraceOnLine`; on an error `recoverPendingError (ignoreFn
/// skipToNewline >> noContent)`, otherwise `bracketed <|> atomicFn' nonBracketed`.
pub fn role_name_and_args_then_content(ctxt: &InlineCtxt, base: usize) -> ParserFn {
    let head = recover_at_err_pos(role_name_and_args(base), role_closing_brace_on_line());
    let on_error = recover_pending_error(andthen_fn(
        ignore_fn(Arc::new(skip_to_newline)),
        Arc::new(role_no_content),
    ));
    let content = orelse_fn(
        role_bracketed(ctxt),
        atomic_fn_prime(role_non_bracketed(ctxt)),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        head(c, s);
        if s.has_error() {
            on_error(c, s);
        } else {
            content(c, s);
        }
    })
}

/// `roleFn ctxt` (`Parser.lean:1290-1292`): `nodeFn Inline.role <| withCurrentStackSize fun base
/// => atomicFn' (chFn '{') >> nameAndArgsThenContent base`.
pub fn role_fn(ctxt: &InlineCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    node_fn(
        kind("Inline.role"),
        with_current_stack_size(move |base| {
            andthen_fn(
                atomic_fn_prime(ch_fn('{', false)),
                role_name_and_args_then_content(&ctxt, base),
            )
        }),
    )
}
