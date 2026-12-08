//! **Lake's TOML grammar** (family `toml` of the registry, [`crate::native::registry`]; track T-toml).
//!
//! Members (decision N2.4): the 26 hand-written parsers of `Lake/Toml` and the function maps `Lake.Toml.extendTrailingFn`, `optFn`, `skipInsideQuotFn`.
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] and the module `grammar::natives_toml` (W9; specification and
//! information unchanged), every native `NotPorted` (its function the named gap) and every
//! function map without a port; no track has ported them (open point OP-1 of the design): this is
//! the one family of the registry that is still `NotPorted`, and no Mathlib command reaches it.
//! Owned by the track alone (decision N2.6).
//!
//! The dump marks these definitions opaque because they pass parser functions (`ParserFn`) as
//! data (`chAtom '.'` has `trailingFn := skipFn`), so their information is written here from the
//! Lean source, with the combinators Lean uses. Each function names the Lean definition it ports;
//! `tests/parser_info_lean.rs` compares every one with real Lean.

use super::registry::{opaque, param, Family, FnMapDef, InfoArgs, NativeDef, NativeFunc};
use crate::grammar::combinators::{
    alt, default_info, mk_antiquot, seq, symbol, trim_ascii, with_antiquot_splice_and_suffix,
};
use crate::grammar::{CompileError, ParamKind};
use crate::name::Name;
use crate::parser::ParserInfo;

/// The family `toml` of the registry.
pub static FAMILY: Family = Family {
    name: "toml",
    natives: NATIVES,
    fn_maps: FN_MAPS,
    helpers: &[],
};

static NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: opaque(
            "Lake.Toml.atom",
            &[
                param("p", ParamKind::Function),
                param("trailingFn", ParamKind::Function),
            ],
        ),
        lean: "Lake/Toml/ParserUtil.lean:146-147",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "Lake.Toml.chAtom",
            &[
                param("c", ParamKind::Char),
                param("expected", ParamKind::Strs),
                param("trailingFn", ParamKind::Function),
            ],
        ),
        lean: "Lake/Toml/ParserUtil.lean:163-164",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.dynamicNode", &[param("p", ParamKind::Function)]),
        lean: "Lake/Toml/ParserUtil.lean:250-251",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.epsilon", &[param("fn", ParamKind::Function)]),
        lean: "Lake/Toml/ParserUtil.lean:218-219",
        info: trailing_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "Lake.Toml.lit",
            &[
                param("kind", ParamKind::Name),
                param("p", ParamKind::Function),
                param("trailingFn", ParamKind::Function),
            ],
        ),
        lean: "Lake/Toml/ParserUtil.lean:203-204",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.recNode", &[param("f", ParamKind::Function)]),
        lean: "Lake/Toml/ParserUtil.lean:271-272 (recNode), :261-262 (recNodeFn)",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.skipInsideQuot", &[param("p", ParamKind::Parser)]),
        lean: "Lake/Toml/ParserUtil.lean:294-295",
        info: skip_inside_quot_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "Lake.Toml.strAtom",
            &[
                param("s", ParamKind::Str),
                param("expected", ParamKind::Strs),
                param("trailingFn", ParamKind::Function),
            ],
        ),
        lean: "Lake/Toml/ParserUtil.lean:175-176",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.trailing", &[param("p", ParamKind::Function)]),
        lean: "Lake/Toml/ParserUtil.lean:247-248",
        info: trailing_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.arrayTable", &[]),
        lean: "Lake/Toml/Grammar.lean:535-538",
        info: array_table_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.basicString", &[]),
        lean: "Lake/Toml/Grammar.lean:507-508",
        info: basic_string_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.false", &[]),
        lean: "Lake/Toml/Grammar.lean:577-578",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.header", &[]),
        lean: "Lake/Toml/Grammar.lean:551-552",
        info: header_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.key", &[]),
        lean: "Lake/Toml/Grammar.lean:526-528",
        info: key_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.literalString", &[]),
        lean: "Lake/Toml/Grammar.lean:510-511",
        info: literal_string_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.mlBasicString", &[]),
        lean: "Lake/Toml/Grammar.lean:513-514",
        info: ml_basic_string_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.mlLiteralString", &[]),
        lean: "Lake/Toml/Grammar.lean:516-517",
        info: ml_literal_string_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.numeral", &[]),
        lean: "Lake/Toml/Grammar.lean:594-595",
        info: numeral_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.stdTable", &[]),
        lean: "Lake/Toml/Grammar.lean:530-533",
        info: std_table_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.trailingSep", &[]),
        lean: "Lake/Toml/Grammar.lean:498-499",
        info: trailing_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.trailingWs", &[]),
        lean: "Lake/Toml/Grammar.lean:495-496",
        info: trailing_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.true", &[]),
        lean: "Lake/Toml/Grammar.lean:574-575",
        info: atom_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lake.Toml.unquotedKey", &[]),
        lean: "Lake/Toml/Grammar.lean:504-505",
        info: unquoted_key_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lake.Toml.Grammar.0.Lake.Toml.arrayCore",
            &[param("val", ParamKind::Parser)],
        ),
        lean: "Lake/Toml/Grammar.lean:564-568",
        info: array_core_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lake.Toml.Grammar.0.Lake.Toml.inlineTableCore",
            &[param("val", ParamKind::Parser)],
        ),
        lean: "Lake/Toml/Grammar.lean:558-562",
        info: inline_table_core_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
    NativeDef {
        spec: opaque(
            "_private.Lake.Toml.Grammar.0.Lake.Toml.keyvalCore",
            &[param("val", ParamKind::Parser)],
        ),
        lean: "Lake/Toml/Grammar.lean:543-545",
        info: keyval_core_info,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
];

/// The constants of type `ParserFn → ParserFn` of `Lake/Toml/ParserUtil.lean` (real Lean's list,
/// `tests/fixtures/engine/fn_types.out`).
static FN_MAPS: &[FnMapDef] = &[
    FnMapDef {
        id: "Lake.Toml.extendTrailingFn",
        lean: "Lake/Toml/ParserUtil.lean:235-244",
        func: None,
    },
    FnMapDef {
        id: "Lake.Toml.optFn",
        lean: "Lake/Toml/ParserUtil.lean:42-46",
        func: None,
    },
    FnMapDef {
        id: "Lake.Toml.skipInsideQuotFn",
        lean: "Lake/Toml/ParserUtil.lean:290-291",
        func: None,
    },
];

/// `Lake.Toml.<s>`.
fn toml(s: &str) -> Name {
    Name::dotted(&format!("Lake.Toml.{s}"))
}

/// `nodeWithAntiquot name kind p anonymous = withAntiquot (mkAntiquot name kind anonymous) (node
/// kind p)` (`Lean/Parser/Basic.lean`).
fn node_with_antiquot(name: &str, kind: &str, p: &ParserInfo, anonymous: bool) -> ParserInfo {
    let kind = toml(kind);
    ParserInfo::orelse(
        &mk_antiquot(name, &kind, anonymous, false),
        &ParserInfo::node(kind, p),
    )
}

/// `sepByElemParser p sep = withAntiquotSpliceAndSuffix `sepBy p (symbol (sep.trimAscii ++
/// "*"))` (`Lean/Parser/Basic.lean`).
fn sep_by_elem(p: &ParserInfo, sep: &str) -> ParserInfo {
    let suffix = format!("{}*", trim_ascii(sep));
    with_antiquot_splice_and_suffix(&Name::mk_simple("sepBy"), p, &symbol(&suffix))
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
    ParserInfo::orelse(&mk_antiquot(name, &toml(name), false, false), &atom())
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
    let psep = seq(&[trailing(), atom(), trailing()]);
    node_with_antiquot("key", "key", &sep_by1(&simple_key(), ".", &psep), true)
}

/// `keyvalCore val = nodeWithAntiquot "keyval" `Lake.Toml.keyval (anonymous := true) $ key >>
/// trailingWs >> chAtom '=' >> trailingWs >> val`.
fn keyval_core(val: &ParserInfo) -> ParserInfo {
    node_with_antiquot(
        "keyval",
        "keyval",
        &seq(&[key(), trailing(), atom(), trailing(), val.clone()]),
        true,
    )
}

/// `numeralAntiquot`: the antiquotations of the numeral kinds, `<|>` from `float` to `numeral`
/// (the last one a pseudo kind).
fn numeral_antiquot() -> ParserInfo {
    let mut alternatives: Vec<ParserInfo> =
        ["float", "decInt", "binNum", "octNum", "hexNum", "dateTime"]
            .iter()
            .map(|k| mk_antiquot(k, &toml(k), false, false))
            .collect();
    alternatives.push(mk_antiquot("numeral", &toml("numeral"), false, true));
    alt(&alternatives)
}

/// `atom p trailingFn`, `chAtom c …`, `strAtom s …`, `lit kind p …`, `dynamicNode p`,
/// `recNode f`, `Toml.true = lit `Lake.Toml.true (strFn "true")`, `Toml.false` likewise:
/// `Parser where fn := …`, the default information.
fn atom_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(atom())
}

/// `epsilon fn`, `trailing p`, `trailingWs`, `trailingSep`: `epsilonInfo`.
fn trailing_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(trailing())
}

/// `skipInsideQuot p = withFn skipInsideQuotFn p`: `p.info`.
fn skip_inside_quot_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(a.parser(0)?.clone())
}

/// `unquotedKey = litWithAntiquot "unquotedKey" `Lake.Toml.unquotedKey …`.
fn unquoted_key_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("unquotedKey"))
}

/// `basicString = litWithAntiquot "basicString" `Lake.Toml.basicString …`.
fn basic_string_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("basicString"))
}

/// `literalString = litWithAntiquot "literalString" `Lake.Toml.literalString …`.
fn literal_string_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("literalString"))
}

/// `mlBasicString = litWithAntiquot "mlBasicString" `Lake.Toml.mlBasicString …`.
fn ml_basic_string_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("mlBasicString"))
}

/// `mlLiteralString = litWithAntiquot "mlLiteralString" `Lake.Toml.mlLiteralString …`.
fn ml_literal_string_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("mlLiteralString"))
}

/// `header = litWithAntiquot "header" `Lake.Toml.header skipFn trailingFn`.
fn header_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(lit_with_antiquot("header"))
}

/// `key` (see [`key`]).
fn key_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(key())
}

/// `stdTable = nodeWithAntiquot "stdTable" `Lake.Toml.stdTable $ atomic (chAtom '['
/// ["table"] >> notFollowedBy (chAtom '[') "'['") >> trailingWs >> key >> trailingWs >>
/// chAtom ']'` (`atomic` keeps the information, `notFollowedBy` has the default one).
fn std_table_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(node_with_antiquot(
        "stdTable",
        "stdTable",
        &seq(&[
            seq(&[atom(), default_info()]),
            trailing(),
            key(),
            trailing(),
            atom(),
        ]),
        false,
    ))
}

/// `arrayTable = nodeWithAntiquot "arrayTable" `Lake.Toml.arrayTable $ atomic (chAtom '['
/// ["table"] >> chAtom '[') >> trailingWs >> key >> trailingWs >> chAtom ']' >>
/// chAtom ']'`.
fn array_table_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(node_with_antiquot(
        "arrayTable",
        "arrayTable",
        &seq(&[
            seq(&[atom(), atom()]),
            trailing(),
            key(),
            trailing(),
            atom(),
            atom(),
        ]),
        false,
    ))
}

/// `numeral = withAntiquot numeralAntiquot $ dynamicNode numeralFn`.
fn numeral_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::orelse(&numeral_antiquot(), &atom()))
}

/// `keyvalCore val` (see [`keyval_core`]).
fn keyval_core_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(keyval_core(a.parser(0)?))
}

/// `inlineTableCore val = nodeWithAntiquot "inlineTable" `Lake.Toml.inlineTable $
/// chAtom '{' … >> sepBy (keyvalCore val >> trailingWs) "," (chAtom ',' …) false >>
/// chAtom '}'`.
fn inline_table_core_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(node_with_antiquot(
        "inlineTable",
        "inlineTable",
        &seq(&[
            atom(),
            sep_by(&seq(&[keyval_core(a.parser(0)?), trailing()]), ",", &atom()),
            atom(),
        ]),
        false,
    ))
}

/// `arrayCore val = nodeWithAntiquot "array" `Lake.Toml.array $ chAtom '[' … >> sepBy (val
/// >> trailingSep) "," (chAtom ',' …) true >> chAtom ']'`.
fn array_core_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(node_with_antiquot(
        "array",
        "array",
        &seq(&[
            atom(),
            sep_by(&seq(&[a.parser(0)?.clone(), trailing()]), ",", &atom()),
            atom(),
        ]),
        false,
    ))
}
