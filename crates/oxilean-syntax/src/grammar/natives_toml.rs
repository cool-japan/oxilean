//! The information of the hand-written parsers of Lake's TOML grammar
//! (`Lake/Toml/ParserUtil.lean`, `Lake/Toml/Grammar.lean` of the toolchain), the part of
//! [`super::natives`] that W9 added when the dump began to hold a `def` record for every
//! parser-typed constant of `import Lean, Lake`.
//!
//! The dump marks these definitions opaque because they pass parser functions (`ParserFn`) as
//! data (`chAtom '.'` has `trailingFn := skipFn`), so their information is written here from the
//! Lean source, with the combinators Lean uses. Each function names the Lean definition it ports;
//! `tests/parser_info_lean.rs` compares every one with real Lean.

use super::combinators::{self as comb, default_info};
use super::compile::CompileError;
use crate::name::Name;
use crate::parser::ParserInfo;

/// `Lake.Toml.<s>`.
fn toml(s: &str) -> Name {
    Name::dotted(&format!("Lake.Toml.{s}"))
}

/// `nodeWithAntiquot name kind p anonymous = withAntiquot (mkAntiquot name kind anonymous) (node
/// kind p)` (`Lean/Parser/Basic.lean`).
fn node_with_antiquot(name: &str, kind: &str, p: &ParserInfo, anonymous: bool) -> ParserInfo {
    let kind = toml(kind);
    ParserInfo::orelse(
        &comb::mk_antiquot(name, &kind, anonymous, false),
        &ParserInfo::node(kind, p),
    )
}

/// `sepByElemParser p sep = withAntiquotSpliceAndSuffix `sepBy p (symbol (sep.trimAscii ++
/// "*"))` (`Lean/Parser/Basic.lean`).
fn sep_by_elem(p: &ParserInfo, sep: &str) -> ParserInfo {
    let suffix = format!("{}*", comb::trim_ascii(sep));
    comb::with_antiquot_splice_and_suffix(&Name::mk_simple("sepBy"), p, &comb::symbol(&suffix))
}

/// `sepBy p sep psep allowTrailingSep = sepByNoAntiquot (sepByElemParser p sep) psep …`.
fn sep_by(p: &ParserInfo, sep: &str, psep: &ParserInfo) -> ParserInfo {
    ParserInfo::sep_by(&sep_by_elem(p, sep), psep)
}

/// `sepBy1 p sep psep allowTrailingSep = sepBy1NoAntiquot (sepByElemParser p sep) psep …`.
fn sep_by1(p: &ParserInfo, sep: &str, psep: &ParserInfo) -> ParserInfo {
    ParserInfo::sep_by1(&sep_by_elem(p, sep), psep)
}

/// `atom p trailingFn`, `chAtom c …`, `strAtom s …`, `lit kind p …`, `dynamicNode p`,
/// `recNode f`: `Parser where fn := …`, the default information.
fn atom() -> ParserInfo {
    default_info()
}

/// `epsilon fn = {fn := fn, info := epsilonInfo}`; `trailing p = epsilon (extendTrailingFn p)`;
/// `trailingWs = trailing wsFn`, `trailingSep = trailing trailingFn`.
fn trailing() -> ParserInfo {
    ParserInfo::epsilon()
}

/// `litWithAntiquot name kind p trailingFn anonymous = withAntiquot (mkAntiquot name kind
/// anonymous) (lit kind p trailingFn)`, with `anonymous := false` at every use here.
fn lit_with_antiquot(name: &str) -> ParserInfo {
    ParserInfo::orelse(&comb::mk_antiquot(name, &toml(name), false, false), &atom())
}

/// `simpleKey = nodeWithAntiquot "simpleKey" `Lake.Toml.simpleKey (anonymous := true) $
/// unquotedKey <|> quotedKey`, with `quotedKey = basicString <|> literalString`.
fn simple_key() -> ParserInfo {
    let quoted = ParserInfo::orelse(
        &lit_with_antiquot("basicString"),
        &lit_with_antiquot("literalString"),
    );
    node_with_antiquot(
        "simpleKey",
        "simpleKey",
        &ParserInfo::orelse(&lit_with_antiquot("unquotedKey"), &quoted),
        true,
    )
}

/// `key = nodeWithAntiquot "key" `Lake.Toml.key (anonymous := true) $ setExpected ["key"] $
/// sepBy1 simpleKey "." (trailingWs >> chAtom '.' >> trailingWs)` (`setExpected` keeps the
/// information).
fn key() -> ParserInfo {
    let psep = comb::seq(&[trailing(), atom(), trailing()]);
    node_with_antiquot("key", "key", &sep_by1(&simple_key(), ".", &psep), true)
}

/// `keyvalCore val = nodeWithAntiquot "keyval" `Lake.Toml.keyval (anonymous := true) $ key >>
/// trailingWs >> chAtom '=' >> trailingWs >> val`.
fn keyval_core(val: &ParserInfo) -> ParserInfo {
    node_with_antiquot(
        "keyval",
        "keyval",
        &comb::seq(&[key(), trailing(), atom(), trailing(), val.clone()]),
        true,
    )
}

/// `numeralAntiquot`: the antiquotations of the numeral kinds, `<|>` from `float` to `numeral`
/// (the last one a pseudo kind).
fn numeral_antiquot() -> ParserInfo {
    let mut alternatives: Vec<ParserInfo> =
        ["float", "decInt", "binNum", "octNum", "hexNum", "dateTime"]
            .iter()
            .map(|k| comb::mk_antiquot(k, &toml(k), false, false))
            .collect();
    alternatives.push(comb::mk_antiquot("numeral", &toml("numeral"), false, true));
    comb::alt(&alternatives)
}

/// The information of the TOML native `name`; `parsers` are the parser-valued arguments in
/// order (the other arguments do not reach the information).
pub(super) fn info(name: &str, parsers: &[ParserInfo]) -> Result<ParserInfo, CompileError> {
    let parser = |i: usize| {
        parsers.get(i).cloned().ok_or_else(|| CompileError::Arity {
            name: Name::dotted(name),
            expected: i + 1,
            found: parsers.len(),
        })
    };
    Ok(match name {
        "Lake.Toml.atom"
        | "Lake.Toml.chAtom"
        | "Lake.Toml.strAtom"
        | "Lake.Toml.lit"
        | "Lake.Toml.dynamicNode"
        | "Lake.Toml.recNode"
        // `Toml.true = lit `Lake.Toml.true (strFn "true")`, `Toml.false` likewise.
        | "Lake.Toml.true"
        | "Lake.Toml.false" => atom(),
        "Lake.Toml.epsilon" | "Lake.Toml.trailing" | "Lake.Toml.trailingWs"
        | "Lake.Toml.trailingSep" => trailing(),
        // `skipInsideQuot p = withFn skipInsideQuotFn p`: `p.info`.
        "Lake.Toml.skipInsideQuot" => parser(0)?,
        "Lake.Toml.unquotedKey" => lit_with_antiquot("unquotedKey"),
        "Lake.Toml.basicString" => lit_with_antiquot("basicString"),
        "Lake.Toml.literalString" => lit_with_antiquot("literalString"),
        "Lake.Toml.mlBasicString" => lit_with_antiquot("mlBasicString"),
        "Lake.Toml.mlLiteralString" => lit_with_antiquot("mlLiteralString"),
        // `header = litWithAntiquot "header" `Lake.Toml.header skipFn trailingFn`.
        "Lake.Toml.header" => lit_with_antiquot("header"),
        "Lake.Toml.key" => key(),
        // `stdTable = nodeWithAntiquot "stdTable" `Lake.Toml.stdTable $ atomic (chAtom '['
        // ["table"] >> notFollowedBy (chAtom '[') "'['") >> trailingWs >> key >> trailingWs >>
        // chAtom ']'` (`atomic` keeps the information, `notFollowedBy` has the default one).
        "Lake.Toml.stdTable" => node_with_antiquot(
            "stdTable",
            "stdTable",
            &comb::seq(&[
                comb::seq(&[atom(), default_info()]),
                trailing(),
                key(),
                trailing(),
                atom(),
            ]),
            false,
        ),
        // `arrayTable = nodeWithAntiquot "arrayTable" `Lake.Toml.arrayTable $ atomic (chAtom '['
        // ["table"] >> chAtom '[') >> trailingWs >> key >> trailingWs >> chAtom ']' >>
        // chAtom ']'`.
        "Lake.Toml.arrayTable" => node_with_antiquot(
            "arrayTable",
            "arrayTable",
            &comb::seq(&[
                comb::seq(&[atom(), atom()]),
                trailing(),
                key(),
                trailing(),
                atom(),
                atom(),
            ]),
            false,
        ),
        // `numeral = withAntiquot numeralAntiquot $ dynamicNode numeralFn`.
        "Lake.Toml.numeral" => ParserInfo::orelse(&numeral_antiquot(), &atom()),
        "_private.Lake.Toml.Grammar.0.Lake.Toml.keyvalCore" => keyval_core(&parser(0)?),
        // `inlineTableCore val = nodeWithAntiquot "inlineTable" `Lake.Toml.inlineTable $
        // chAtom '{' … >> sepBy (keyvalCore val >> trailingWs) "," (chAtom ',' …) false >>
        // chAtom '}'`.
        "_private.Lake.Toml.Grammar.0.Lake.Toml.inlineTableCore" => node_with_antiquot(
            "inlineTable",
            "inlineTable",
            &comb::seq(&[
                atom(),
                sep_by(
                    &comb::seq(&[keyval_core(&parser(0)?), trailing()]),
                    ",",
                    &atom(),
                ),
                atom(),
            ]),
            false,
        ),
        // `arrayCore val = nodeWithAntiquot "array" `Lake.Toml.array $ chAtom '[' … >> sepBy (val
        // >> trailingSep) "," (chAtom ',' …) true >> chAtom ']'`.
        "_private.Lake.Toml.Grammar.0.Lake.Toml.arrayCore" => node_with_antiquot(
            "array",
            "array",
            &comb::seq(&[
                atom(),
                sep_by(&comb::seq(&[parser(0)?, trailing()]), ",", &atom()),
                atom(),
            ]),
            false,
        ),
        other => return Err(CompileError::UnknownNative(other.to_owned())),
    })
}
