//! **Gate G-AQ of the W10 native design** (decision N4.2 point 3; step S0b): the information of
//! every antiquotation a native builds with `mkAntiquot` is the toolchain's.
//!
//! * For every [`AntiquotUse`] of every native of the registry (the script one instantiated with
//!   Mathlib's two names, `superscript` and `subscript`, `Mathlib/Util/Superscript.lean:247`,
//!   `:284`), and for the antiquotations the crate builds with
//!   [`comb::mk_antiquot`] elsewhere (`fieldIdx`, `strLit`, and the literal and node
//!   antiquotations of Lake's TOML grammar in [`oxilean_syntax::native::toml`]), the information
//!   the crate computes equals the information of the toolchain's `mkAntiquot` `def` record
//!   (`Lean/Parser/Basic.lean:1861-1872`, compiled with the information algebra over the embedded
//!   `data/core.jsonl`) applied to the same arguments: first tokens, collected tokens in Lean's
//!   order with duplicates, kinds.
//! * Natives whose information contains the antiquotation's (`in_info`: `jsxText`,
//!   `contentWith`, and `content = contentWith contentItemFn`) have the record's antiquotation in
//!   front (`orelseInfo antiquotP.info …`); natives whose `AntiquotUse` is not in their
//!   information keep the values the crate had before W10, written below from Lean's source
//!   (`scriptParser`: `node kind` over `"$"` and the sorted `toNormal` keys,
//!   `Superscript.lean:189-196`; `metadataContentsLit`, `onFirstUse`, `inline`, `block`: the
//!   empty information, `Lean/DocString/Syntax.lean:61-62`).
//! * Planted fault (feature `instrument-faults`): `comb::mk_antiquot` ignoring `is_pseudo_kind`
//!   ([`EngineFault::MkAntiquotIgnoresPseudoKind`]) must break exactly the five pseudo-kind uses.
//!
//! The comparison with the oracle authors' `antiquots.tsv` (the third point of G-AQ) belongs to
//! each family's replay test (N5.2 point 7); no family with an `AntiquotUse` has one yet.
//!
//! [`EngineFault::MkAntiquotIgnoresPseudoKind`]: oxilean_syntax::engine::faults::EngineFault::MkAntiquotIgnoresPseudoKind

use oxilean_syntax::grammar::combinators as comb;
use oxilean_syntax::grammar::{
    embedded, native_info, Compiler, Grammar, GrammarCompiler, InfoAlgebra, MappingRecord, Value,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::native::registry::{self, AntiquotUse};
use oxilean_syntax::parser::{FirstTokens, ParserInfo};
use std::sync::Arc;

/// What G-AQ compares of an information.
#[derive(Clone, Debug, PartialEq)]
struct Info {
    first: FirstTokens,
    tokens: Vec<String>,
    kinds: Vec<String>,
}

impl Info {
    fn of(info: &ParserInfo) -> Info {
        let mut kinds: Vec<String> = info.kinds().iter().map(Name::to_string).collect();
        kinds.sort();
        Info {
            first: info.first_tokens.clone(),
            tokens: info.tokens().iter().map(|t| t.to_string()).collect(),
            kinds,
        }
    }
}

/// One application of `mkAntiquot name kind anonymous isPseudoKind`, and the crate's information
/// for it.
struct Use {
    label: String,
    name: String,
    kind: String,
    anonymous: bool,
    is_pseudo_kind: bool,
    crate_info: ParserInfo,
}

/// Mathlib's two `scriptParser` applications (`Superscript.lean:247`, `:284`).
const SCRIPT_NAMES: &[&str] = &["superscript", "subscript"];

/// The antiquotations of Lake's TOML grammar the crate builds with `comb::mk_antiquot`
/// (`src/native/toml/mod.rs`): `(name = kind suffix, anonymous, isPseudoKind)`.
const TOML_USES: &[(&str, bool, bool)] = &[
    // `litWithAntiquot name kind … (anonymous := false)`.
    ("unquotedKey", false, false),
    ("basicString", false, false),
    ("literalString", false, false),
    ("mlBasicString", false, false),
    ("mlLiteralString", false, false),
    ("header", false, false),
    // `nodeWithAntiquot name kind … (anonymous := true)`.
    ("simpleKey", true, false),
    ("key", true, false),
    ("keyval", true, false),
    // `nodeWithAntiquot name kind …` with `anonymous := false`.
    ("stdTable", false, false),
    ("arrayTable", false, false),
    ("inlineTable", false, false),
    ("array", false, false),
    // `numeralAntiquot`.
    ("float", false, false),
    ("decInt", false, false),
    ("binNum", false, false),
    ("octNum", false, false),
    ("hexNum", false, false),
    ("dateTime", false, false),
    ("numeral", false, true),
];

/// The registry's uses, instantiated (a use whose name is the native's argument once per name of
/// [`SCRIPT_NAMES`]).
fn registry_uses() -> Vec<(String, &'static AntiquotUse, Option<&'static str>)> {
    let mut out = Vec::new();
    for (_, def) in registry::natives() {
        for u in def.antiquots {
            if u.name.is_empty() {
                for arg in SCRIPT_NAMES {
                    out.push((format!("{} {arg}", def.spec.name), u, Some(*arg)));
                }
            } else {
                out.push((format!("{} {}", def.spec.name, u.name), u, None));
            }
        }
    }
    out
}

fn uses() -> Vec<Use> {
    let mut out = Vec::new();
    for (label, u, arg) in registry_uses() {
        let crate_info = u.info(arg).unwrap_or_else(|e| panic!("{label}: {e}"));
        out.push(Use {
            label,
            name: arg.unwrap_or(u.name).to_owned(),
            kind: u.kind.to_owned(),
            anonymous: u.anonymous,
            is_pseudo_kind: u.is_pseudo_kind,
            crate_info,
        });
    }
    // `fieldIdx = withAntiquot (mkAntiquot "fieldIdx" `fieldIdx) …` (Basic.lean:2037) and
    // `strLit = withAntiquot (mkAntiquot "str" strLitKind) …`: their information in the crate
    // is `comb::literal_with_antiquot`, whose antiquotation is this.
    for (name, kind) in [("fieldIdx", "fieldIdx"), ("str", "str")] {
        out.push(Use {
            label: format!("literal {name}"),
            name: name.to_owned(),
            kind: kind.to_owned(),
            anonymous: true,
            is_pseudo_kind: false,
            crate_info: comb::mk_antiquot(name, &Name::dotted(kind), true, false),
        });
    }
    for (name, anonymous, is_pseudo_kind) in TOML_USES {
        let kind = format!("Lake.Toml.{name}");
        out.push(Use {
            label: format!("toml {name}"),
            name: (*name).to_owned(),
            crate_info: comb::mk_antiquot(name, &Name::dotted(&kind), *anonymous, *is_pseudo_kind),
            kind,
            anonymous: *anonymous,
            is_pseudo_kind: *is_pseudo_kind,
        });
    }
    out
}

fn compiler() -> Compiler<InfoAlgebra, Arc<Grammar>> {
    let grammar = Arc::new(embedded::core_grammar().expect("the shipped grammar loads"));
    Compiler::new(InfoAlgebra, grammar)
}

/// The information of the toolchain's `mkAntiquot` record applied to `(name, kind, anonymous,
/// is_pseudo_kind)`.
fn record_info(
    compiler: &Compiler<InfoAlgebra, Arc<Grammar>>,
    name: &str,
    kind: &str,
    anonymous: bool,
    is_pseudo_kind: bool,
) -> Result<ParserInfo, String> {
    let def = compiler
        .eval_const(&Name::dotted("Lean.Parser.mkAntiquot"))
        .map_err(|e| e.to_string())?;
    let Value::Fn(f) = def else {
        return Err("Lean.Parser.mkAntiquot is not a function".to_owned());
    };
    let args = [
        Value::Str(Arc::from(name)),
        Value::Name(Name::dotted(kind)),
        Value::Bool(anonymous),
        Value::Bool(is_pseudo_kind),
    ];
    f(&args)
        .and_then(|v| v.into_parser())
        .map_err(|e| e.to_string())
}

/// The labels of the uses whose crate information differs from the record's, with the uses
/// checked.
fn mismatches() -> (Vec<String>, usize) {
    let compiler = compiler();
    let all = uses();
    let mut bad = Vec::new();
    for u in &all {
        let want = record_info(&compiler, &u.name, &u.kind, u.anonymous, u.is_pseudo_kind)
            .unwrap_or_else(|e| panic!("{}: {e}", u.label));
        if Info::of(&u.crate_info) != Info::of(&want) {
            bad.push(u.label.clone());
        }
    }
    (bad, all.len())
}

/// The registry's uses (7: jsxText, contentWith, scriptParser × 2, metadataContentsLit, inline,
/// block) + fieldIdx + strLit + 20 TOML = 29, written before the first run. 54 since the merge of
/// the family `verso_quot` (written before its run): its step Q1 declared the use of `inlineCode`
/// (`nodeWithAntiquot "code"`, `Lean/DocString/Syntax.lean:629`) and its step Q2 the 24 uses of
/// `nodeWithAntiquot` in the Quot functions (`:649-848`; `inline` and `block` were counted).
const USES_CHECKED: usize = 54;

#[test]
fn every_antiquotation_has_the_information_of_the_toolchains_mk_antiquot() {
    let (bad, checked) = mismatches();
    assert_eq!(checked, USES_CHECKED);
    assert!(
        bad.is_empty(),
        "differ from the toolchain's mkAntiquot: {bad:?}"
    );
}

fn name_of(text: &str) -> Name {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn info_of_native(name: &str, args: &[Value<ParserInfo>]) -> ParserInfo {
    native_info(&name_of(name), args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// `in_info`: `jsxText` is `withAntiquot (mkAntiquot "jsxText" …) { fn := … }` (Jsx.lean:40-45):
/// the record's antiquotation `orelseInfo` the default information; `contentWith`'s and
/// `content`'s information starts with the record's `mkAntiquot "content" contentKind`
/// (Html/Syntax.lean:510-514).
#[test]
fn natives_with_the_antiquotation_in_their_information_take_the_records() {
    let compiler = compiler();
    let jsx = record_info(
        &compiler,
        "jsxText",
        "ProofWidgets.Jsx.jsxText",
        true,
        false,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let want = ParserInfo::orelse(&jsx, &comb::default_info());
    assert_eq!(
        Info::of(&info_of_native("ProofWidgets.Jsx.jsxText", &[])),
        Info::of(&want)
    );
    let content = record_info(
        &compiler,
        "content",
        "Lean.Html.Syntax.content",
        true,
        false,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let antiquot = Info::of(&content);
    let with = Info::of(&info_of_native(
        "Lean.Html.Syntax.contentWith",
        &[Value::NativeFn(Arc::from("contentItemFn"))],
    ));
    let plain = Info::of(&info_of_native("Lean.Html.Syntax.content", &[]));
    assert_eq!(with, plain, "content = contentWith contentItemFn");
    // `orelseInfo antiquotP.info rest`: the antiquotation's tokens first, its kinds included.
    assert!(with.tokens.starts_with(&antiquot.tokens), "{with:?}");
    for kind in &antiquot.kinds {
        assert!(with.kinds.contains(kind), "{kind} missing from {with:?}");
    }
}

/// The values the crate had before W10 for the natives whose `AntiquotUse` is not in their
/// information (written from Lean's source, not computed by the code under test).
#[test]
fn natives_without_the_antiquotation_keep_their_pre_w10_information() {
    let empty = Info {
        first: FirstTokens::Unknown,
        tokens: Vec::new(),
        kinds: Vec::new(),
    };
    for (name, args) in [
        (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.metadataContentsLit",
            Vec::new(),
        ),
        ("Lean.Doc.Parser.inline", Vec::new()),
        ("Lean.Doc.Parser.block", Vec::new()),
        // The merge of `verso_quot`: `inlineCode` is `onFirstUse fun _ => nodeWithAntiquot …`
        // (`Lean/DocString/Syntax.lean:628-630`, `onFirstUse`'s information is empty, `:61-62`),
        // and the 24 natives `{ fn := xQuot }` (`:697-984`) carry the empty information of
        // `{ fn := … }`; their `nodeWithAntiquot` is inside the function only.
        (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.inlineCode",
            Vec::new(),
        ),
        ("Lean.Doc.Parser.Inline.text", Vec::new()),
        ("Lean.Doc.Parser.Inline.emph", Vec::new()),
        ("Lean.Doc.Parser.Inline.bold", Vec::new()),
        ("Lean.Doc.Parser.Inline.display_math", Vec::new()),
        ("Lean.Doc.Parser.Inline.inline_math", Vec::new()),
        ("Lean.Doc.Parser.Inline.link", Vec::new()),
        ("Lean.Doc.Parser.Inline.image", Vec::new()),
        ("Lean.Doc.Parser.Inline.footnote", Vec::new()),
        ("Lean.Doc.Parser.Inline.linebreak", Vec::new()),
        ("Lean.Doc.Parser.Inline.role", Vec::new()),
        ("Lean.Doc.Parser.Block.para", Vec::new()),
        ("Lean.Doc.Parser.ListItem.item", Vec::new()),
        ("Lean.Doc.Parser.DescItem.item", Vec::new()),
        ("Lean.Doc.Parser.Block.ul", Vec::new()),
        ("Lean.Doc.Parser.Block.ol", Vec::new()),
        ("Lean.Doc.Parser.Block.dl", Vec::new()),
        ("Lean.Doc.Parser.Block.blockquote", Vec::new()),
        ("Lean.Doc.Parser.Block.codeblock", Vec::new()),
        ("Lean.Doc.Parser.Block.directive", Vec::new()),
        ("Lean.Doc.Parser.Block.header", Vec::new()),
        ("Lean.Doc.Parser.Block.link_ref", Vec::new()),
        ("Lean.Doc.Parser.Block.footnote_ref", Vec::new()),
        ("Lean.Doc.Parser.Block.metadata_block", Vec::new()),
        ("Lean.Doc.Parser.Block.command", Vec::new()),
        (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.onFirstUse",
            vec![Value::NativeFn(Arc::from("skipFn"))],
        ),
    ] {
        assert_eq!(Info::of(&info_of_native(name, &args)), empty, "{name}");
    }
    // `scriptParser m antiquotName errorMsg p many kind`: `node kind { firstTokens := .tokens
    // tokens, collectTokens := (tokens ++ ·) }`, `tokens = "$" :: sorted toNormal keys`.
    let mapping = MappingRecord {
        name: Name::dotted("Mathlib.Tactic.Superscript.Mapping.test"),
        module: Name::dotted("Test"),
        to_special: vec![['1', '¹'], ['2', '²'], ['n', 'ⁿ']],
        to_normal: vec![['¹', '1'], ['²', '2'], ['ⁿ', 'n']],
    };
    let tokens: Vec<String> = ["$", "²", "¹", "ⁿ"]
        .iter()
        .map(|t| (*t).to_owned())
        .collect();
    let want = Info {
        first: FirstTokens::Tokens(tokens.iter().map(|t| Arc::from(t.as_str())).collect()),
        tokens,
        kinds: vec!["Mathlib.Tactic.superscript".to_owned()],
    };
    for arg in SCRIPT_NAMES {
        let args = vec![
            Value::Mapping(Arc::new(mapping.clone())),
            Value::Str(Arc::from(*arg)),
            Value::Str(Arc::from("expected superscript character")),
            Value::Parser(comb::default_info()),
            Value::Bool(true),
            Value::Name(Name::dotted("Mathlib.Tactic.superscript")),
        ];
        assert_eq!(
            Info::of(&info_of_native(
                "Mathlib.Tactic.Superscript.scriptParser",
                &args
            )),
            want,
            "{arg}"
        );
    }
}

/// Planted fault: `comb::mk_antiquot` ignoring `is_pseudo_kind`. Expected, written before the
/// first run: exactly the five pseudo-kind uses differ (the script use with both names, Verso's
/// `inline` and `block`, TOML's `numeral`); every other use still equals the record.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_mk_antiquot_ignoring_the_pseudo_kind_is_caught() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let (bad, checked) = with_fault(EngineFault::MkAntiquotIgnoresPseudoKind, mismatches);
    assert_eq!(checked, USES_CHECKED);
    let want: Vec<String> = [
        "Mathlib.Tactic.Superscript.scriptParser superscript",
        "Mathlib.Tactic.Superscript.scriptParser subscript",
        "Lean.Doc.Parser.block block",
        "Lean.Doc.Parser.inline inline",
        "toml numeral",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let mut got = bad;
    got.sort();
    let mut want = want;
    want.sort();
    assert_eq!(got, want);
}
