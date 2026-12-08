//! **The inline Quot functions** (`Lean/DocString/Syntax.lean:632-693`, the first `mutual` block;
//! step Q2): `inlineQuot`, `textQuot`, `emphQuot`, `boldQuot`, `displayMathQuot`,
//! `inlineMathQuot`, `mathQuot`, `linkQuot`, `imageQuot`, `footnoteQuot`, `linebreakQuot`,
//! `roleQuot`, and the constants `Inline.*` (`:695-776`) and `inline` (`:778`) that are `{ fn :=
//! xQuot }`.
//!
//! Lean breaks the recursion at the `ParserFn` level (`partial def`s, the comment of `:632-633`);
//! here [`inline_quot`] is a plain function that the other functions reach by its pointer, and
//! every Quot function is built once (a parser value is pure; building it once is not observable)
//! and kept in its own cell. The combinators are [`super::combinators`]'s.
//!
//! **Recursion**: [`inline_quot`] runs one level deeper under
//! [`crate::native::guard::native_depth_guard`] (decision N3.5): the inline nesting `emph`/`bold`/
//! `link`/`role` → `many (atomic inlineQuot)` → `inlineQuot` follows the input; at
//! [`crate::parser::ParserState::max_depth`] it is the named gap `depth limit` where Lean (which
//! has no limit) goes on.

use super::antiquots::{
    BOLD_ANTIQUOT, DISPLAY_MATH_ANTIQUOT, EMPH_ANTIQUOT, FOOTNOTE_ANTIQUOT, IMAGE_ANTIQUOT,
    INLINE_ANTIQUOT, INLINE_MATH_ANTIQUOT, LINEBREAK_ANTIQUOT, LINK_ANTIQUOT, ROLE_ANTIQUOT,
    TEXT_ANTIQUOT,
};
use super::atoms::{atom_of, char_run};
use super::combinators::{alt, constant, leaf, many, many1, node_with_antiquot, seq};
use super::delims::{inline_code, matching_delimiter_lengths};
use super::fault;
use crate::engine::choice::{atomic_fn, orelse_fn};
use crate::engine::gaps::not_implemented_fn;
use crate::engine::repetition::skip_fn;
use crate::engine::sequence::node_fn;
use crate::grammar::CompileError;
use crate::name::Name;
use crate::native::guard::native_depth_guard;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::kinds;
use std::sync::{Arc, OnceLock};

/// Fault: `inline` without its antiquotation (`withAntiquotFn` dropped, the alternatives alone).
pub const FAULT_INLINE_NO_ANTIQUOT: &str = "inline-no-antiquot";
/// Fault: `Inline.text` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_TEXT_NO_ANTIQUOT: &str = "text-no-antiquot";
/// Fault: `Inline.emph` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_EMPH_NO_ANTIQUOT: &str = "emph-no-antiquot";
/// Fault: `Inline.bold` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_BOLD_NO_ANTIQUOT: &str = "bold-no-antiquot";
/// Fault: `Inline.display_math` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_DISPLAY_MATH_NO_ANTIQUOT: &str = "display-math-no-antiquot";
/// Fault: `Inline.inline_math` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_INLINE_MATH_NO_ANTIQUOT: &str = "inline-math-no-antiquot";
/// Fault: `Inline.link` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_LINK_NO_ANTIQUOT: &str = "link-no-antiquot";
/// Fault: `Inline.image` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_IMAGE_NO_ANTIQUOT: &str = "image-no-antiquot";
/// Fault: `Inline.footnote` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_FOOTNOTE_NO_ANTIQUOT: &str = "footnote-no-antiquot";
/// Fault: `Inline.linebreak` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_LINEBREAK_NO_ANTIQUOT: &str = "linebreak-no-antiquot";
/// Fault: `Inline.role` without the antiquotation of its `nodeWithAntiquot`.
pub const FAULT_ROLE_NO_ANTIQUOT: &str = "role-no-antiquot";
/// Fault: `mathQuot` without `atomic` around `displayMathQuot`.
pub const FAULT_MATH_NOT_ATOMIC: &str = "math-not-atomic";

/// A Quot function, built once.
type Cell = OnceLock<Result<ParserFn, CompileError>>;

/// The function kept in `cell` (built by `build` at the first use).
fn cached(
    cell: &'static Cell,
    build: fn() -> Result<ParserFn, CompileError>,
) -> Result<ParserFn, CompileError> {
    cell.get_or_init(build).clone()
}

/// `{ fn := inlineQuot }` under `atomic`: `atomic { fn := inlineQuot }`.
fn atomic_inline() -> ParserFn {
    atomic_fn(leaf(inline_quot))
}

static INLINE: Cell = OnceLock::new();

/// `inlineQuot` (`Syntax.lean:636-646`): `withAntiquotFn (mkAntiquot "inline"
/// `Lean.Doc.Parser.inline (isPseudoKind := true)).fn alts.fn (antiquotBehavior := .acceptLhs)`,
/// `alts` = `text <|> emph <|> bold <|> inlineCode <|> math <|> footnote <|> link <|> image <|>
/// linebreak <|> role` (each `{ fn := xQuot }`; right-associative). Recursive: one level of
/// [`native_depth_guard`].
pub fn inline_quot(c: &ParserContext, s: &mut ParserState) {
    native_depth_guard(c, s, |c, s| match INLINE.get_or_init(build_inline) {
        Ok(f) => f(c, s),
        // Never reached: the native's builder asks the same cell first and reports the error.
        Err(_) => not_implemented_fn(Name::dotted("Lean.Doc.Parser.inline"))(c, s),
    });
}

fn build_inline() -> Result<ParserFn, CompileError> {
    let alts = alt(vec![
        text_quot()?,
        emph_quot()?,
        bold_quot()?,
        inline_code()?,
        math_quot()?,
        footnote_quot()?,
        link_quot()?,
        image_quot()?,
        linebreak_quot()?,
        role_quot()?,
    ]);
    let with = INLINE_ANTIQUOT.function(None, alts.clone())?;
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_INLINE_NO_ANTIQUOT) {
            // Planted fault (G-ORC): the antiquotation of `inlineQuot` dropped.
            alts(c, s);
        } else {
            with(c, s);
        }
    }))
}

/// The function of the constant `Lean.Doc.Parser.inline` (`Syntax.lean:778`): `{ fn :=
/// inlineQuot }`.
pub fn inline() -> Result<ParserFn, CompileError> {
    cached(&INLINE, build_inline)?;
    Ok(leaf(inline_quot))
}

static TEXT: Cell = OnceLock::new();

/// `textQuot` (`Syntax.lean:648-649`): `nodeWithAntiquot "text" `Lean.Doc.Parser.Inline.text
/// versoText`.
pub fn text_quot() -> Result<ParserFn, CompileError> {
    cached(&TEXT, || {
        node_with_antiquot(
            &TEXT_ANTIQUOT,
            constant("Lean.Doc.Parser.versoText"),
            FAULT_TEXT_NO_ANTIQUOT,
        )
    })
}

static EMPH: Cell = OnceLock::new();

/// `emphQuot` (`Syntax.lean:651-653`): `nodeWithAntiquot "emph" `Lean.Doc.Parser.Inline.emph
/// { fn := matchingDelimiterLengths emphDelimiter '_' (many (atomic { fn := inlineQuot })) }`.
pub fn emph_quot() -> Result<ParserFn, CompileError> {
    cached(&EMPH, || {
        node_with_antiquot(
            &EMPH_ANTIQUOT,
            matching_delimiter_lengths(
                constant("Lean.Doc.Parser.emphDelimiter"),
                '_',
                many(atomic_inline()),
            ),
            FAULT_EMPH_NO_ANTIQUOT,
        )
    })
}

static BOLD: Cell = OnceLock::new();

/// `boldQuot` (`Syntax.lean:655-657`): `nodeWithAntiquot "bold" `Lean.Doc.Parser.Inline.bold
/// { fn := matchingDelimiterLengths boldDelimiter '*' (many (atomic { fn := inlineQuot })) }`.
pub fn bold_quot() -> Result<ParserFn, CompileError> {
    cached(&BOLD, || {
        node_with_antiquot(
            &BOLD_ANTIQUOT,
            matching_delimiter_lengths(
                constant("Lean.Doc.Parser.boldDelimiter"),
                '*',
                many(atomic_inline()),
            ),
            FAULT_BOLD_NO_ANTIQUOT,
        )
    })
}

static DISPLAY_MATH: Cell = OnceLock::new();

/// `displayMathQuot` (`Syntax.lean:659-661`): `nodeWithAntiquot "display_math"
/// `Lean.Doc.Parser.Inline.display_math (displayMathMarker >> inlineCode)`.
pub fn display_math_quot() -> Result<ParserFn, CompileError> {
    cached(&DISPLAY_MATH, || {
        node_with_antiquot(
            &DISPLAY_MATH_ANTIQUOT,
            seq(vec![
                constant("Lean.Doc.Parser.displayMathMarker"),
                inline_code()?,
            ]),
            FAULT_DISPLAY_MATH_NO_ANTIQUOT,
        )
    })
}

static INLINE_MATH: Cell = OnceLock::new();

/// `inlineMathQuot` (`Syntax.lean:663-665`): `nodeWithAntiquot "inline_math"
/// `Lean.Doc.Parser.Inline.inline_math (inlineMathMarker >> inlineCode)`.
pub fn inline_math_quot() -> Result<ParserFn, CompileError> {
    cached(&INLINE_MATH, || {
        node_with_antiquot(
            &INLINE_MATH_ANTIQUOT,
            seq(vec![
                constant("Lean.Doc.Parser.inlineMathMarker"),
                inline_code()?,
            ]),
            FAULT_INLINE_MATH_NO_ANTIQUOT,
        )
    })
}

/// `mathQuot` (`Syntax.lean:667-668`): `atomic { fn := displayMathQuot } <|> { fn :=
/// inlineMathQuot }`.
fn math_quot() -> Result<ParserFn, CompileError> {
    let display = display_math_quot()?;
    let atomic = orelse_fn(atomic_fn(display.clone()), inline_math_quot()?);
    let plain = orelse_fn(display, inline_math_quot()?);
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_MATH_NOT_ATOMIC) {
            // Planted fault (G-ORC): `atomic` dropped around `displayMathQuot`.
            plain(c, s);
        } else {
            atomic(c, s);
        }
    }))
}

static LINK: Cell = OnceLock::new();

/// `linkQuot` (`Syntax.lean:670-672`): `nodeWithAntiquot "link" `Lean.Doc.Parser.Inline.link
/// (atomOf "[" >> many (atomic { fn := inlineQuot }) >> atomOf "]" >> linkTarget)`.
pub fn link_quot() -> Result<ParserFn, CompileError> {
    cached(&LINK, || {
        node_with_antiquot(
            &LINK_ANTIQUOT,
            seq(vec![
                atom_of("["),
                many(atomic_inline()),
                atom_of("]"),
                constant("Lean.Doc.Parser.linkTarget"),
            ]),
            FAULT_LINK_NO_ANTIQUOT,
        )
    })
}

static IMAGE: Cell = OnceLock::new();

/// `imageQuot` (`Syntax.lean:674-676`): `nodeWithAntiquot "image" `Lean.Doc.Parser.Inline.image
/// (atomOf "![" >> versoImageAlt >> atomOf "]" >> linkTarget)`.
pub fn image_quot() -> Result<ParserFn, CompileError> {
    cached(&IMAGE, || {
        node_with_antiquot(
            &IMAGE_ANTIQUOT,
            seq(vec![
                atom_of("!["),
                constant("Lean.Doc.Parser.versoImageAlt"),
                atom_of("]"),
                constant("Lean.Doc.Parser.linkTarget"),
            ]),
            FAULT_IMAGE_NO_ANTIQUOT,
        )
    })
}

static FOOTNOTE: Cell = OnceLock::new();

/// `footnoteQuot` (`Syntax.lean:678-680`): `nodeWithAntiquot "footnote"
/// `Lean.Doc.Parser.Inline.footnote (atomOf "[^" >> versoRef >> atomOf "]")`.
pub fn footnote_quot() -> Result<ParserFn, CompileError> {
    cached(&FOOTNOTE, || {
        node_with_antiquot(
            &FOOTNOTE_ANTIQUOT,
            seq(vec![
                atom_of("[^"),
                constant("Lean.Doc.Parser.versoRef"),
                atom_of("]"),
            ]),
            FAULT_FOOTNOTE_NO_ANTIQUOT,
        )
    })
}

static LINEBREAK: Cell = OnceLock::new();

/// `linebreakQuot` (`Syntax.lean:682-683`): `nodeWithAntiquot "linebreak"
/// `Lean.Doc.Parser.Inline.linebreak (charRun '\n')`.
pub fn linebreak_quot() -> Result<ParserFn, CompileError> {
    cached(&LINEBREAK, || {
        node_with_antiquot(
            &LINEBREAK_ANTIQUOT,
            char_run('\n'),
            FAULT_LINEBREAK_NO_ANTIQUOT,
        )
    })
}

static ROLE: Cell = OnceLock::new();

/// `roleQuot` (`Syntax.lean:685-692`): `nodeWithAntiquot "role" `Lean.Doc.Parser.Inline.role
/// (atomOf "{" >> ident >> many arg >> atomOf "}" >> ((node nullKind (atomOf "[") >> many
/// (atomic { fn := inlineQuot }) >> node nullKind (atomOf "]")) <|> (node nullKind skip >> many1
/// (atomic { fn := inlineQuot }) >> node nullKind skip)))`.
pub fn role_quot() -> Result<ParserFn, CompileError> {
    cached(&ROLE, || {
        let null = || kinds::null().clone();
        let bracketed = seq(vec![
            node_fn(null(), atom_of("[")),
            many(atomic_inline()),
            node_fn(null(), atom_of("]")),
        ]);
        let bare = seq(vec![
            node_fn(null(), leaf(skip_fn)),
            many1(atomic_inline()),
            node_fn(null(), leaf(skip_fn)),
        ]);
        node_with_antiquot(
            &ROLE_ANTIQUOT,
            seq(vec![
                atom_of("{"),
                constant("Lean.Parser.ident"),
                many(constant("Lean.Doc.Parser.arg")),
                atom_of("}"),
                alt(vec![bracketed, bare]),
            ]),
            FAULT_ROLE_NO_ANTIQUOT,
        )
    })
}
