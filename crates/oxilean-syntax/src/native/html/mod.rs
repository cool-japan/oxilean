//! **`Lean.Html.Syntax`** (family `html` of the registry, [`crate::native::registry`]; track T-html).
//!
//! Members (decision N2.4): `Lean.Html.Syntax.rawSymbol`, `text`, `comment`, `contentWith`, `content` and the private `parseFirstMany` (`Lean/Data/Html/Syntax.lean`).
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] (specification and information unchanged). Step H1 ported every
//! native ([`parsers`]); the private `contentItemFn` is a helper of the family (an oracle case
//! names it; no constant of the grammar data). Owned by the track alone (decision N2.6).
//!
//! `contentWith` applies `mkAntiquot "content" contentKind` in its own body
//! (`Html/Syntax.lean:510`) and its information contains the antiquotation's (`:514`, decision
//! N4.1, F5): its `AntiquotUse` ([`CONTENT_ANTIQUOT`]) is declared once with Lean's arguments
//! (defaults written out; applied only when `c.quotDepth > 0`, `:518`). `content = contentWith
//! contentItemFn` applies it through `contentWith`. The information below is built from that
//! constant ([`AntiquotUse::info_around`], step S0b); the track's function applies it with
//! [`AntiquotUse::function`].

pub mod parsers;

use super::registry::{
    fn_value, opaque, param, AntiquotBehavior, AntiquotUse, Family, FnArgs, HelperDef, InfoArgs,
    NativeDef, NativeFunc,
};
use crate::grammar::combinators::{self as comb, default_info};
use crate::grammar::{CompileError, ParamKind, Value};
use crate::name::Name;
use crate::parser::{Parser, ParserFn, ParserInfo};
use std::sync::Arc;

/// The family `html` of the registry.
pub static FAMILY: Family = Family {
    name: "html",
    natives: NATIVES,
    fn_maps: &[],
    helpers: HELPERS,
};

/// The private `contentItemFn` (`Html/Syntax.lean:521-531`), a `ParserFn` an oracle case names
/// (bare, and as the argument of `contentWith`).
static HELPERS: &[HelperDef] = &[HelperDef {
    name: "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.contentItemFn",
    lean: "Lean/Data/Html/Syntax.lean:521-531",
    build: content_item_helper,
}];

fn content_item_helper(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    if !a.is_empty() {
        return Err(CompileError::Arity {
            name: a.native().clone(),
            expected: 0,
            found: a.len(),
        });
    }
    Ok(fn_value(Arc::new(parsers::content_item_fn)))
}

/// `antiquotP := mkAntiquot "content" contentKind` of `contentWith` (`Html/Syntax.lean:510`),
/// in its information through `orelseInfo antiquotP.info` (`:514`, decision N4.1, F5), applied by
/// `withAntiquotFn` only when `c.quotDepth > 0` (`:518`). `content = contentWith contentItemFn`
/// (`:538`) has the same information.
pub const CONTENT_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "content",
    kind: "Lean.Html.Syntax.content",
    anonymous: true,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: true,
    lean: "Lean/Data/Html/Syntax.lean:510",
};

static NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: opaque("Lean.Html.Syntax.content", &[]),
        lean: "Lean/Data/Html/Syntax.lean:538 (content = contentWith contentItemFn), :509-519 (contentWith), :521-531 (contentItemFn)",
        info: content_info,
        func: NativeFunc::Ported(content_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "Lean.Html.Syntax.rawSymbol",
            &[
                param("sym", ParamKind::Str),
                param("trailingWs", ParamKind::Bool),
                param("expected", ParamKind::Strs),
            ],
        ),
        lean: "Lean/Data/Html/Syntax.lean:149-159",
        info: raw_symbol_info,
        func: NativeFunc::Ported(raw_symbol_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lean.Html.Syntax.comment", &[]),
        lean: "Lean/Data/Html/Syntax.lean:321-323 (comment), :309-318 (commentFn), :288-305 (commentContentsFn)",
        info: comment_info,
        func: NativeFunc::Ported(comment_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "Lean.Html.Syntax.contentWith",
            // `itemFn : ParserFn` (`Html/Syntax.lean:509`; changed from `Function` at the merge
            // of the track, its shared edit request 2).
            &[param("itemFn", ParamKind::ParserFn)],
        ),
        lean: "Lean/Data/Html/Syntax.lean:509-519",
        info: content_info,
        func: NativeFunc::Ported(content_with_builder),
        antiquots: &[CONTENT_ANTIQUOT],
    },
    NativeDef {
        spec: opaque("Lean.Html.Syntax.text", &[]),
        lean: "Lean/Data/Html/Syntax.lean:215-223",
        info: text_info,
        func: NativeFunc::Ported(text_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.parseFirstMany",
            &[
                param("kind", ParamKind::Name),
                param("expected", ParamKind::Str),
                param("firstP", ParamKind::Function),
                param("manyP", ParamKind::Function),
            ],
        ),
        lean: "Lean/Data/Html/Syntax.lean:66-72 (parseFirstMany), :53-60 (satisfyCharFn)",
        info: parse_first_many_info,
        func: NativeFunc::Ported(parse_first_many_builder),
        antiquots: &[],
    },
];

/// `Lean.Html.Syntax.<s>`.
fn html(s: &str) -> Name {
    Name::dotted(&format!("Lean.Html.Syntax.{s}"))
}

/// `content = contentWith contentItemFn` (`Html/Syntax.lean:538`).
fn content_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    parsers::content_fn()
}

/// `rawSymbol sym trailingWs expected` (`Html/Syntax.lean:149-159`).
fn raw_symbol_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    let expected = a.strs(2)?.iter().map(|t| t.to_string()).collect();
    Ok(parsers::raw_symbol_fn(a.s(0)?, a.b(1)?, expected))
}

/// `comment` (`Html/Syntax.lean:321-323`).
fn comment_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(parsers::comment_fn())
}

/// `contentWith itemFn` (`Html/Syntax.lean:509-519`). `itemFn : ParserFn` is a parser value of
/// the value model ([`fn_value`]: a `ParserFn`-level expression, a helper such as
/// `contentItemFn`).
fn content_with_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    match a.get(0)? {
        Value::Parser(p) => parsers::content_with_fn(p.func.clone()),
        other => Err(CompileError::TypeMismatch {
            expected: "ParserFn",
            found: other.kind_name(),
        }),
    }
}

/// `text` (`Html/Syntax.lean:215-223`).
fn text_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(Arc::new(parsers::text_fn))
}

/// `parseFirstMany kind expected firstP manyP` (`Html/Syntax.lean:66-72`); the predicates are
/// function values of the grammar data or declared predicates ([`FnArgs::char_pred`]).
fn parse_first_many_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    let first_p = a.char_pred(2)?;
    let many_p = a.char_pred(3)?;
    Ok(parsers::parse_first_many_fn(
        a.n(0)?,
        a.s(1)?,
        move |ch| first_p(ch),
        move |ch| many_p(ch),
    ))
}

/// `rawSymbol sym trailingWs expected`: `Parser where fn := …`, the default information
/// (`Html/Syntax.lean:149-159`).
fn raw_symbol_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(default_info())
}

/// `text`: `info := nodeInfo decl_name% {}` (`Html/Syntax.lean:216`).
fn text_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::node(html("text"), &default_info()))
}

/// `comment`: `info := nodeInfo decl_name% {}` (`Html/Syntax.lean:322`).
fn comment_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::node(html("comment"), &default_info()))
}

/// `parseFirstMany kind expected firstP manyP`: `info := nodeInfo kind {}`
/// (`Html/Syntax.lean:68`).
fn parse_first_many_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::node(a.name(0)?.clone(), &default_info()))
}

/// `contentWith itemFn` and `content = contentWith contentItemFn` (`Html/Syntax.lean:509-519`,
/// `:538`): the information does not depend on `itemFn`.
fn content_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    html_content()
}

/// `contentWith`'s information (`Lean/Data/Html/Syntax.lean:514-516`):
///
/// ```text
/// info := orelseInfo antiquotP.info <| nodeInfo contentKind <| noFirstTokenInfo <|
///   andthenInfo (elementWith skip).info <| andthenInfo interpMany.info <|
///   andthenInfo interp.info <| andthenInfo comment.info text.info
/// ```
fn html_content() -> Result<ParserInfo, CompileError> {
    // `rawSymbol`: `{ fn := … }`.
    let raw = default_info;
    // `parseFirstMany kind …`, `text`, `comment`: `nodeInfo kind {}`.
    let leaf = |kind: &str| ParserInfo::node(html(kind), &default_info());
    // `interpWith kind openSym trailingWs = node kind (rawSymbol openSym >> termParser >>
    // rawSymbol "}")`.
    let interp_with =
        |kind: &str| ParserInfo::node(html(kind), &comb::seq(&[raw(), comb::term_parser(), raw()]));
    let interp = interp_with("interp");
    let interp_many = interp_with("interpMany");
    // `attrVal = node attrValKind (strLit <|> interp true)`.
    let attr_val = ParserInfo::node(
        html("attrVal"),
        &ParserInfo::orelse(&comb::str_lit(), &interp),
    );
    // `attr = node attrKind ((attrName >> optional (rawSymbol "=" >> attrVal)) <|> interpMany
    // true <|> interp true)`.
    let attr = ParserInfo::node(
        html("attr"),
        &comb::alt(&[
            comb::seq(&[
                leaf("attrName"),
                comb::optional(&comb::seq(&[raw(), attr_val])),
            ]),
            interp_many.clone(),
            interp.clone(),
        ]),
    );
    // `elementWith content = node elementKind (rawSymbol "<" >> tagName >> many (ppSpace >>
    // attr) >> (rawSymbol "/>" <|> (rawSymbol ">" >> content >> rawSymbol "</" >> tagName >>
    // rawSymbol ">")))`, with `content := skip` and `ppSpace = skip`.
    let element_skip = ParserInfo::node(
        html("element"),
        &comb::seq(&[
            raw(),
            leaf("tagName"),
            comb::many(&comb::seq(&[ParserInfo::epsilon(), attr])),
            ParserInfo::orelse(
                &raw(),
                &comb::seq(&[raw(), ParserInfo::epsilon(), raw(), leaf("tagName"), raw()]),
            ),
        ]),
    );
    let items = comb::seq(&[
        element_skip,
        interp_many,
        interp,
        leaf("comment"),
        leaf("text"),
    ]);
    CONTENT_ANTIQUOT.info_around(
        None,
        &ParserInfo::node(html("content"), &ParserInfo::no_first_token(&items)),
    )
}
