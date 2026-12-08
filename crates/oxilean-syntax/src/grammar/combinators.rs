//! The information of the Lean combinator definitions that native code is built from.
//!
//! Most combinators reach the compiler as trees of the dump (`def` records) and get their
//! information from there. A few **native** constants are written in Lean in terms of such
//! combinators (`fieldIdx` uses `mkAntiquot`, `Lean.Html.Syntax.content` uses `many`,
//! `optional`, `strLit`, …); their information is computed here by ports of those definitions
//! (`Lean/Parser/Basic.lean`, `Lean/Parser/Extra.lean`), at the level of [`ParserInfo`]. Each
//! function names the Lean definition it ports.
//!
//! Lean's `>>` and `<|>` are right associative (`Init/Notation.lean`: `term:61 " >> " term:60`),
//! so `a >> b >> c` is `andthen a (andthen b c)`; the functions below keep that shape.

use crate::name::Name;
use crate::parser::{FirstTokens, KindSet, ParserInfo};
use std::sync::Arc;

/// `String.trimAscii` ([`crate::token::classes::trim_ascii`], its one port in the crate).
pub use crate::token::classes::trim_ascii;

/// `{}`: the default information (nothing collected, first tokens `unknown`).
pub fn default_info() -> ParserInfo {
    ParserInfo::default()
}

/// `andthen` folded to the right: `ps[0] >> (ps[1] >> …)`.
pub fn seq(ps: &[ParserInfo]) -> ParserInfo {
    match ps.split_last() {
        None => ParserInfo::epsilon(),
        Some((last, init)) => init
            .iter()
            .rev()
            .fold(last.clone(), |acc, p| ParserInfo::andthen(p, &acc)),
    }
}

/// `orelse` folded to the right: `ps[0] <|> (ps[1] <|> …)`.
pub fn alt(ps: &[ParserInfo]) -> ParserInfo {
    match ps.split_last() {
        None => default_info(),
        Some((last, init)) => init
            .iter()
            .rev()
            .fold(last.clone(), |acc, p| ParserInfo::orelse(p, &acc)),
    }
}

/// `nodeInfo n {}` with first tokens and collected tokens replaced: the information of a
/// parser written as `node kind { info.firstTokens := …, info.collectTokens := … }`.
pub fn node_with(kind: Name, first_tokens: FirstTokens, tokens: Vec<Arc<str>>) -> ParserInfo {
    let inner = ParserInfo {
        collect_tokens: Some(Arc::new(move |out: &mut Vec<Arc<str>>| {
            out.extend(tokens.iter().cloned())
        })),
        collect_kinds: None,
        first_tokens,
    };
    ParserInfo::node(kind, &inner)
}

/// A collector of kinds that adds the given list (in order; a set is filled).
pub fn with_kinds(p: &ParserInfo, kinds: Vec<Name>) -> ParserInfo {
    let inner = p.collect_kinds.clone();
    ParserInfo {
        collect_tokens: p.collect_tokens.clone(),
        collect_kinds: Some(Arc::new(move |out: &mut KindSet| {
            if let Some(collect) = &inner {
                collect(out);
            }
            out.extend(kinds.iter().cloned());
        })),
        first_tokens: p.first_tokens.clone(),
    }
}

/// `symbolNoAntiquot sym`: the symbol trimmed with `trimAscii`.
pub fn symbol_no_antiquot(sym: &str) -> ParserInfo {
    ParserInfo::symbol(trim_ascii(sym))
}

/// `symbol sym = tokenWithAntiquot (symbolNoAntiquot sym)`; `tokenWithAntiquot` keeps the
/// information.
pub fn symbol(sym: &str) -> ParserInfo {
    symbol_no_antiquot(sym)
}

/// `nonReservedSymbolNoAntiquot sym includeIdent` (and `nonReservedSymbol`, which only adds
/// `tokenWithAntiquot`).
pub fn non_reserved_symbol(sym: &str, include_ident: bool) -> ParserInfo {
    ParserInfo::non_reserved_symbol(trim_ascii(sym), include_ident)
}

/// `unicodeSymbolNoAntiquot sym asciiSym preserveForPP` (and `unicodeSymbol`).
pub fn unicode_symbol(sym: &str, ascii_sym: &str) -> ParserInfo {
    ParserInfo::unicode_symbol(trim_ascii(sym), trim_ascii(ascii_sym))
}

/// `leadingNode n prec p = checkPrec prec >> node n p >> setLhsPrec prec`.
pub fn leading_node(kind: Name, p: &ParserInfo) -> ParserInfo {
    seq(&[
        ParserInfo::epsilon(),
        ParserInfo::node(kind, p),
        ParserInfo::epsilon(),
    ])
}

/// The kind of the antiquotation of `kind`: `kind ++ (if isPseudoKind then `pseudo else
/// .anonymous) ++ `antiquot` (`mkAntiquot`).
pub fn antiquot_kind(kind: &Name, is_pseudo_kind: bool) -> Name {
    let middle = if is_pseudo_kind {
        Name::mk_simple("pseudo")
    } else {
        Name::anonymous()
    };
    kind.append(&middle).append(&Name::mk_simple("antiquot"))
}

/// `antiquotExpr = identNoAntiquot <|> symbolNoAntiquot "_" <|> antiquotNestedExpr`, with
/// `antiquotNestedExpr = node `antiquotNestedExpr (symbolNoAntiquot "(" >> decQuotDepth
/// termParser >> symbolNoAntiquot ")")`.
pub fn antiquot_expr() -> ParserInfo {
    let nested = ParserInfo::node(
        Name::mk_simple("antiquotNestedExpr"),
        &seq(&[
            symbol_no_antiquot("("),
            default_info(),
            symbol_no_antiquot(")"),
        ]),
    );
    alt(&[ParserInfo::atomic("ident"), symbol_no_antiquot("_"), nested])
}

/// The common body of `mkAntiquot` and `mkAntiquotSplice`: `setExpected [] "$" >>
/// manyNoAntiquot (checkNoWsBefore "" >> "$") >> checkNoWsBefore "…" >> rest`.
fn dollar_prefix(rest: &[ParserInfo]) -> ParserInfo {
    let many_dollar = ParserInfo::no_first_token(&seq(&[ParserInfo::epsilon(), symbol("$")]));
    let mut parts = vec![symbol("$"), many_dollar, ParserInfo::epsilon()];
    parts.extend(rest.iter().cloned());
    seq(&parts)
}

/// `mkAntiquot name kind anonymous isPseudoKind` (`Lean/Parser/Basic.lean`).
///
/// Under the planted fault [`crate::engine::faults::EngineFault::MkAntiquotIgnoresPseudoKind`]
/// (gate G-AQ) `is_pseudo_kind` is read as `false`.
pub fn mk_antiquot(name: &str, kind: &Name, anonymous: bool, is_pseudo_kind: bool) -> ParserInfo {
    let is_pseudo_kind = is_pseudo_kind
        && !crate::engine::faults::active(
            &crate::engine::faults::EngineFault::MkAntiquotIgnoresPseudoKind,
        );
    let kind = antiquot_kind(kind, is_pseudo_kind);
    let name_p = ParserInfo::node(
        Name::mk_simple("antiquotName"),
        &seq(&[
            ParserInfo::epsilon(),
            symbol(":"),
            non_reserved_symbol(name, false),
        ]),
    );
    let name_p = if anonymous {
        // `checkNoImmediateColon >> pushNone`: both have the default information.
        ParserInfo::orelse(&name_p, &seq(&[default_info(), default_info()]))
    } else {
        name_p
    };
    leading_node(kind, &dollar_prefix(&[antiquot_expr(), name_p]))
}

/// `mkAntiquotSplice kind p suffix` (`Lean/Parser/Basic.lean`).
pub fn mk_antiquot_splice(kind: &Name, p: &ParserInfo, suffix: &ParserInfo) -> ParserInfo {
    let kind = kind.append(&Name::mk_simple("antiquot_scope"));
    let body = dollar_prefix(&[
        symbol("["),
        ParserInfo::node(Name::mk_simple("null"), p),
        symbol("]"),
        suffix.clone(),
    ]);
    leading_node(kind, &body)
}

/// `withAntiquotSpliceAndSuffix kind p suffix = withAntiquot (mkAntiquotSplice kind (withoutInfo
/// p) suffix) (withAntiquotSuffixSplice kind p suffix)`.
pub fn with_antiquot_splice_and_suffix(
    kind: &Name,
    p: &ParserInfo,
    suffix: &ParserInfo,
) -> ParserInfo {
    ParserInfo::orelse(
        &mk_antiquot_splice(kind, &default_info(), suffix),
        &ParserInfo::andthen(p, suffix),
    )
}

/// `many p = manyNoAntiquot (withAntiquotSpliceAndSuffix `many p (symbol "*"))`.
pub fn many(p: &ParserInfo) -> ParserInfo {
    ParserInfo::no_first_token(&with_antiquot_splice_and_suffix(
        &Name::mk_simple("many"),
        p,
        &symbol("*"),
    ))
}

/// `optional p = optionalNoAntiquot (withAntiquotSpliceAndSuffix `optional p (symbol "?"))`.
pub fn optional(p: &ParserInfo) -> ParserInfo {
    ParserInfo::optional(&with_antiquot_splice_and_suffix(
        &Name::mk_simple("optional"),
        p,
        &symbol("?"),
    ))
}

/// `withAntiquot (mkAntiquot name kind) p` for a literal parser with `mkAtomicInfo atom`
/// (`strLit`, `numLit`, …, `fieldIdx`).
pub fn literal_with_antiquot(name: &str, kind: &Name, atom: &str) -> ParserInfo {
    ParserInfo::orelse(
        &mk_antiquot(name, kind, true, false),
        &ParserInfo::atomic(atom),
    )
}

/// `strLit = withAntiquot (mkAntiquot "str" strLitKind) strLitNoAntiquot`.
pub fn str_lit() -> ParserInfo {
    literal_with_antiquot("str", &Name::mk_simple("str"), "str")
}

/// `termParser prec = categoryParser `term prec`: the default information.
pub fn term_parser() -> ParserInfo {
    default_info()
}
