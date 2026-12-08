//! **The functions of `Lean.Html.Syntax`** (`Lean/Data/Html/Syntax.lean` at Lean v4.37.0-rc1;
//! W10 step H1), ported as Lean writes them: `satisfyCharFn`, `parseFirstMany`, `rawSymbol`,
//! `text` (with `isTextChar` and the predicates of `Lean/Data/Html/Spec.lean` it calls),
//! `commentContentsFn`, `commentFn`, `comment`, `contentWith`, `contentItemFn` and
//! `content = contentWith contentItemFn`.
//!
//! What a body calls back is the engine's: `takeWhileFn`, `takeWhile1Fn`, `mkNodeToken`,
//! `rawFn`, `nodeFn`, `manyAux`, `orelseFn`, `withAntiquotFn`. What `contentItemFn` evaluates
//! of the toolchain's `def` records (`elementWith (contentWith contentItemFn)`, `interpMany`,
//! `interp`) is the toolchain's own parser, applied by the environment of the run
//! ([`toolchain_fn`], decision N4.2 point 4): nothing of those records is written here.
//!
//! Planted faults (gate G-ORC, [`super::super::faults::active`] with the family `html`): see
//! [`FAULTS`].

use super::{html, CONTENT_ANTIQUOT};
use crate::engine::choice::orelse_fn;
use crate::engine::repetition::many_aux;
use crate::engine::sequence::node_fn;
use crate::engine::toolchain::{toolchain_fn, ToolchainApp, ToolchainArg};
use crate::grammar::CompileError;
use crate::name::Name;
use crate::native::faults::active;
use crate::native::guard::native_depth_guard;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::BytePos;
use crate::token::basic::{raw_fn, take_while1_fn, take_while_fn};
use crate::token::literal::mk_node_token;
use std::sync::{Arc, OnceLock};

/// The family of the planted faults.
pub const FAMILY: &str = "html";

/// `rawSymbol`: the bound `j ≤ c.endPos` of `Html/Syntax.lean:154` dropped (a symbol is
/// matched past the end of the input by `c.extract` alone).
pub const RAW_SYMBOL_END_UNCHECKED: &str = "raw-symbol-end-unchecked";
/// `text`: the message `"expected HTML text"` of `takeWhile1Fn` (`Html/Syntax.lean:219`)
/// swapped for another string.
pub const TEXT_MESSAGE_SWAPPED: &str = "text-message-swapped";
/// `commentContentsFn`: the branch `--!>` (`Html/Syntax.lean:295-296`) dropped (the scan goes
/// on as for any other character).
pub const COMMENT_BANG_GT_ALLOWED: &str = "comment-bang-gt-allowed";
/// `parseFirstMany`: the expected list of `satisfyCharFn` at the end of the input
/// (`Html/Syntax.lean:56`) dropped.
pub const PFM_EOI_EXPECTED_DROPPED: &str = "pfm-eoi-expected-dropped";
/// `contentWith`: the quotation-depth test `c.quotDepth > 0` (`Html/Syntax.lean:518`) dropped
/// (the antiquotation is tried at depth 0 as well). The fault N7 names for the family.
pub const QUOT_DEPTH_DROPPED: &str = "quot-depth-dropped";
/// `contentItemFn`: the arm `'/' => s.mkError "HTML content"` (`Html/Syntax.lean:527`) reports
/// another message.
pub const ITEM_MESSAGE_SWAPPED: &str = "item-message-swapped";

/// Every planted fault of the family, one per native: `rawSymbol`, `text`, `comment`,
/// `parseFirstMany`, `contentWith`, `content` (through `contentItemFn`), in that order.
pub const FAULTS: &[&str] = &[
    RAW_SYMBOL_END_UNCHECKED,
    TEXT_MESSAGE_SWAPPED,
    COMMENT_BANG_GT_ALLOWED,
    PFM_EOI_EXPECTED_DROPPED,
    QUOT_DEPTH_DROPPED,
    ITEM_MESSAGE_SWAPPED,
];

/// `satisfyCharFn p expected` (`Html/Syntax.lean:53-60`): one character satisfying `p`;
/// otherwise the end-of-input error or `unexpected character '<c>'`, each with `expected`.
/// Like Lean's, it does not look at a pending error.
fn satisfy_char_fn(
    p: &dyn Fn(char) -> bool,
    expected: &[String],
    c: &ParserContext,
    s: &mut ParserState,
) {
    let i = s.pos;
    if c.input.at_end(i) {
        let expected = if active(FAMILY, PFM_EOI_EXPECTED_DROPPED) {
            Vec::new()
        } else {
            expected.to_vec()
        };
        s.mk_eoi_error(expected);
    } else {
        let ch = c.input.get(i);
        if p(ch) {
            s.next(&c.input, i);
        } else {
            s.mk_unexpected_error(
                &format!("unexpected character '{ch}'"),
                expected.to_vec(),
                true,
            );
        }
    }
}

/// `parseFirstMany kind expected firstP manyP` (`Html/Syntax.lean:66-72`):
/// `andthenFn (satisfyCharFn firstP [expected]) (takeWhileFn manyP)`, then `mkNodeToken kind
/// startPos (includeWhitespace := true)`.
pub fn parse_first_many_fn(
    kind: Name,
    expected: &str,
    first_p: impl Fn(char) -> bool + Send + Sync + 'static,
    many_p: impl Fn(char) -> bool + Send + Sync + 'static,
) -> ParserFn {
    let expected = vec![expected.to_owned()];
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        satisfy_char_fn(&first_p, &expected, c, s);
        if !s.has_error() {
            take_while_fn(&many_p, c, s);
        }
        mk_node_token(&kind, start_pos, true, c, s);
    })
}

/// The inner function of `rawSymbol sym` (`Html/Syntax.lean:151-159`): `sym` at the current
/// position when it ends at most at `c.endPos` and `c.extract i j == sym`; otherwise the
/// end-of-input error (at the end) or `unexpected character '<c>'`, each with `expected`.
fn raw_symbol_inner(sym: &str, expected: &[String], c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    let j = BytePos::new(i.byte_idx() + sym.len());
    let in_bound =
        j.byte_idx() <= c.input.end_pos().byte_idx() || active(FAMILY, RAW_SYMBOL_END_UNCHECKED);
    if in_bound && c.input.extract(i, j) == sym {
        s.set_pos(j);
    } else if c.input.at_end(i) {
        s.mk_eoi_error(expected.to_vec());
    } else {
        let ch = c.input.get(i);
        s.mk_unexpected_error(
            &format!("unexpected character '{ch}'"),
            expected.to_vec(),
            true,
        );
    }
}

/// `rawSymbol sym trailingWs expected` (`Html/Syntax.lean:149-159`): `rawFn (trailingWs :=
/// trailingWs)` around `raw_symbol_inner` (private). `sym` is not a token.
pub fn raw_symbol_fn(sym: &str, trailing_ws: bool, expected: Vec<String>) -> ParserFn {
    let sym = sym.to_owned();
    raw_fn(
        Arc::new(move |c: &ParserContext, s: &mut ParserState| {
            raw_symbol_inner(&sym, &expected, c, s)
        }),
        trailing_ws,
    )
}

/// `Lean.Html.isControl` (`Lean/Data/Html/Spec.lean:23-25`): U+0000–U+001F, U+007F–U+009F.
fn is_control(ch: char) -> bool {
    let n = u32::from(ch);
    n <= 0x001F || (0x007F..=0x009F).contains(&n)
}

/// `Lean.Html.isAsciiWhitespace` (`Lean/Data/Html/Spec.lean:29-30`): TAB, LF, FF, CR, space.
fn is_ascii_whitespace(ch: char) -> bool {
    matches!(u32::from(ch), 0x0009 | 0x000A | 0x000C | 0x000D | 0x0020)
}

/// `Lean.Html.isNonCharacter` (`Lean/Data/Html/Spec.lean:33-39`): U+FDD0–U+FDEF and the last two
/// code points `xFFFE`, `xFFFF` of every plane 0–16.
fn is_non_character(ch: char) -> bool {
    let n = u32::from(ch);
    (0xFDD0..=0xFDEF).contains(&n) || (n & 0xFFFE == 0xFFFE && n <= 0x10FFFF)
}

/// `text.isTextChar` (`Html/Syntax.lean:222-223`): `(!isControl c || isAsciiWhitespace c) &&
/// !isNonCharacter c && c ∉ ['{', '}', '<']`.
pub fn is_text_char(ch: char) -> bool {
    (!is_control(ch) || is_ascii_whitespace(ch))
        && !is_non_character(ch)
        && !matches!(ch, '{' | '}' | '<')
}

/// `text`'s function (`Html/Syntax.lean:217-220`): `takeWhile1Fn isTextChar "expected HTML
/// text"`, then `mkNodeToken text startPos (includeWhitespace := false)`.
pub fn text_fn(c: &ParserContext, s: &mut ParserState) {
    let start_pos = s.pos;
    let msg = if active(FAMILY, TEXT_MESSAGE_SWAPPED) {
        "expected text"
    } else {
        "expected HTML text"
    };
    take_while1_fn(is_text_char, msg, c, s);
    mk_node_token(&html("text"), start_pos, false, c, s);
}

/// `commentContentsFn` (`Html/Syntax.lean:288-305`), Lean's tail recursion as a loop: up to and
/// including `-->`; `--!>` and `<!--` are errors; the end of the input is the error `'-->' (end
/// of HTML comment)`. The lookahead reads `c.get` at `i + 1 .. i + 3`, which is not bounded by
/// `c.endPos` (Lean's default character `'A'` outside a character of the text).
fn comment_contents_fn(c: &ParserContext, s: &mut ParserState) {
    let at = |i: BytePos, k: usize| c.input.get(BytePos::new(i.byte_idx() + k));
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(vec!["'-->' (end of HTML comment)".to_owned()]);
            return;
        }
        let ch = c.input.get(i);
        if ch == '-' && at(i, 1) == '-' {
            if at(i, 2) == '>' {
                s.set_pos(BytePos::new(i.byte_idx() + 3));
                return;
            } else if at(i, 2) == '!' && at(i, 3) == '>' && !active(FAMILY, COMMENT_BANG_GT_ALLOWED)
            {
                s.mk_unexpected_error("HTML comment may not contain '--!>'", Vec::new(), true);
                return;
            }
            s.next(&c.input, i);
        } else if ch == '<' && at(i, 1) == '!' && at(i, 2) == '-' && at(i, 3) == '-' {
            s.mk_unexpected_error("HTML comment may not contain '<!--'", Vec::new(), true);
            return;
        } else {
            s.next(&c.input, i);
        }
    }
}

/// `commentFn` (`Html/Syntax.lean:309-318`): `<!--` (else the error `<!--`), then
/// [`comment_contents_fn`] after it.
fn comment_open_fn(c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    let at = |k: usize| c.input.get(BytePos::new(i.byte_idx() + k));
    if at(0) != '<' || at(1) != '!' || at(2) != '-' || at(3) != '-' {
        s.mk_error("<!--");
    } else {
        s.set_pos(BytePos::new(i.byte_idx() + 4));
        comment_contents_fn(c, s);
    }
}

/// `comment`'s function (`Html/Syntax.lean:323`): `nodeFn comment <| rawFn commentFn
/// (trailingWs := false)`.
pub fn comment_fn() -> ParserFn {
    static FN: OnceLock<ParserFn> = OnceLock::new();
    FN.get_or_init(|| node_fn(html("comment"), raw_fn(Arc::new(comment_open_fn), false)))
        .clone()
}

/// `contentWith itemFn`'s function (`Html/Syntax.lean:509-519`): `contentFn := nodeFn
/// contentKind (manyAux itemFn)`; at `c.quotDepth > 0` it runs as `withAntiquotFn
/// antiquotP.fn contentFn` with `antiquotP := mkAntiquot "content" contentKind`
/// ([`CONTENT_ANTIQUOT`], the toolchain's `mkAntiquot`), at depth 0 as `contentFn` alone.
pub fn content_with_fn(item_fn: ParserFn) -> Result<ParserFn, CompileError> {
    let content_fn = node_fn(
        html("content"),
        Arc::new(move |c: &ParserContext, s: &mut ParserState| many_aux(&item_fn, c, s)),
    );
    let with_antiquot = CONTENT_ANTIQUOT.function(None, content_fn.clone())?;
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.cacheable.quot_depth > 0 || active(FAMILY, QUOT_DEPTH_DROPPED) {
            with_antiquot(c, s)
        } else {
            content_fn(c, s)
        }
    }))
}

/// `elementWith (contentWith contentItemFn)` of `contentItemFn` (`Html/Syntax.lean:528`): by
/// Lean's definitions `content := contentWith contentItemFn` (`:538`) and `element :=
/// elementWith content` (`:587`) this is the toolchain's constant `Lean.Html.Syntax.element`
/// (decision N4.2 point 4), evaluated lazily by the environment of the run.
fn element_fn() -> ParserFn {
    static FN: OnceLock<ParserFn> = OnceLock::new();
    FN.get_or_init(|| toolchain_fn(ToolchainApp::constant("Lean.Html.Syntax.element")))
        .clone()
}

/// `(interpMany <|> interp).fn` of `contentItemFn` (`Html/Syntax.lean:530`): the toolchain's
/// `interpMany` and `interp` with Lean's default `trailingWs := false` (`:182`, `:186`), under
/// `orelseFn`.
fn interp_fn() -> ParserFn {
    static FN: OnceLock<ParserFn> = OnceLock::new();
    FN.get_or_init(|| {
        let app = |decl: &str| ToolchainApp {
            decl: Name::dotted(decl),
            args: vec![ToolchainArg::Bool(false)],
        };
        orelse_fn(
            toolchain_fn(app("Lean.Html.Syntax.interpMany")),
            toolchain_fn(app("Lean.Html.Syntax.interp")),
        )
    })
    .clone()
}

/// `contentItemFn` (`Html/Syntax.lean:521-531`): by the character at the position (`c.get`,
/// Lean's default `'A'` at or past the end of the text): `<!` a comment, `</` the error `HTML
/// content`, any other `<` an element (whose content is `contentWith contentItemFn` again),
/// `{` an interpolation (`{...` first), anything else text.
///
/// **Recursive with the nesting of the input** (`contentItemFn` → `element` → `contentWith
/// contentItemFn` → `manyAux contentItemFn`): the element arm runs one level deeper under the
/// native depth guard [`native_depth_guard`] (decision N3.5; Lean has no limit there, the guard
/// records the engine's named `DepthLimit` gap instead of overflowing the Rust stack).
pub fn content_item_fn(c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    match c.input.get(i) {
        '<' => match c.input.get(BytePos::new(i.byte_idx() + 1)) {
            '!' => comment_fn()(c, s),
            '/' => {
                let msg = if active(FAMILY, ITEM_MESSAGE_SWAPPED) {
                    "HTML item"
                } else {
                    "HTML content"
                };
                s.mk_error(msg)
            }
            _ => {
                let element = element_fn();
                native_depth_guard(c, s, |c, s| element(c, s))
            }
        },
        '{' => interp_fn()(c, s),
        _ => text_fn(c, s),
    }
}

/// `content = contentWith contentItemFn` (`Html/Syntax.lean:538`).
pub fn content_fn() -> Result<ParserFn, CompileError> {
    content_with_fn(Arc::new(content_item_fn))
}
