//! The compiler on my own small records: every constructor of both tree vocabularies, partial
//! and over-application, evaluation once per constant, cycles, `parser_of_const`, and the
//! errors.

use oxilean_syntax::grammar::{
    CompileError, Compiler, ConstSource, DescrTree, ExprTree, Grammar, GrammarCompiler,
    GrammarLayer, InfoAlgebra, LayerKind, Value,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, ParserInfo};
use std::sync::Arc;

fn n(s: &str) -> Name {
    Name::dotted(s)
}

fn def(name: &str, params: &[(&str, bool)], body: &str) -> String {
    let params: Vec<String> = params
        .iter()
        .enumerate()
        .map(|(i, (p, parser))| format!(r#"{{"i":{i},"name":"{p}","parser":{parser},"type":"T"}}"#))
        .collect();
    format!(
        r#"{{"type":"def","name":"{name}","form":"expr","params":[{}],"body":{body},"module":"M","package":"p","file":"M.lean"}}"#,
        params.join(",")
    )
}

fn descr_def(name: &str, trailing: bool, tree: &str) -> String {
    format!(
        r#"{{"type":"def","name":"{name}","form":"descr","trailing":{trailing},"tree":{tree},"module":"M","package":"p","file":"M.lean"}}"#
    )
}

/// An alias record with its value (`None`: a format-1 record without one).
fn alias(alias: &str, arity: u8, decl: &str, value: Option<&str>) -> String {
    let value = value.map_or(String::new(), |v| format!(r#","value":{v}"#));
    format!(
        r#"{{"type":"alias","alias":"{alias}","arity":{arity},"decl":"{decl}","decl_module":"M","auto_group_args":true,"new_here":true{value}}}"#
    )
}

/// The value of an alias that is a primitive applied to fewer arguments than it takes.
fn partial_prim(name: &str, arity: u8) -> String {
    format!(r#"{{"t":"prim","name":"{name}","args":[],"partial":true,"arity":{arity}}}"#)
}

/// A small toolchain, written by hand after `Lean/Parser/Basic.lean` (without antiquotations).
fn toolchain() -> String {
    let p = |i: u32, name: &str| format!(r#"{{"t":"param","i":{i},"name":"{name}"}}"#);
    let prim = |name: &str, args: &[String]| {
        format!(
            r#"{{"t":"prim","name":"Lean.Parser.{name}","args":[{}]}}"#,
            args.join(",")
        )
    };
    let lines = [
        r#"{"type":"category","name":"term","behavior":"both","origin":"builtin","decl":"x","module":"M","scope":"global","new_here":true,"kinds":0,"leading_table_entries":0,"leading_any":0,"trailing_table_entries":0,"trailing_any":0}"#.to_owned(),
        def(
            "Lean.Parser.leadingNode",
            &[("n", false), ("prec", false), ("p", true)],
            &prim("andthen", &[prim("checkPrec", &[p(1, "prec")]), prim("andthen", &[prim("node", &[p(0, "n"), p(2, "p")]), prim("setLhsPrec", &[p(1, "prec")])])]),
        ),
        def(
            "Lean.Parser.trailingNode",
            &[("n", false), ("prec", false), ("lhsPrec", false), ("p", true)],
            &prim("andthen", &[prim("checkPrec", &[p(1, "prec")]), prim("andthen", &[prim("checkLhsPrec", &[p(2, "lhsPrec")]), prim("andthen", &[prim("trailingNodeAux", &[p(0, "n"), p(3, "p")]), prim("setLhsPrec", &[p(1, "prec")])])])]),
        ),
        def("Lean.Parser.symbol", &[("sym", false)], &prim("tokenWithAntiquot", &[prim("symbolNoAntiquot", &[p(0, "sym")])])),
        def(
            "Lean.Parser.nonReservedSymbol",
            &[("sym", false), ("includeIdent", false)],
            &prim("tokenWithAntiquot", &[prim("nonReservedSymbolNoAntiquot", &[p(0, "sym"), p(1, "includeIdent")])]),
        ),
        def(
            "Lean.Parser.unicodeSymbol",
            &[("sym", false), ("asciiSym", false), ("preserveForPP", false)],
            &prim("tokenWithAntiquot", &[prim("unicodeSymbolNoAntiquot", &[p(0, "sym"), p(1, "asciiSym"), p(2, "preserveForPP")])]),
        ),
        def(
            "Lean.Parser.sepBy",
            &[("p", true), ("sep", false), ("psep", true), ("allowTrailingSep", false)],
            &prim("sepByNoAntiquot", &[p(0, "p"), p(2, "psep"), p(3, "allowTrailingSep")]),
        ),
        def(
            "Lean.Parser.sepBy1",
            &[("p", true), ("sep", false), ("psep", true), ("allowTrailingSep", false)],
            &prim("sepBy1NoAntiquot", &[p(0, "p"), p(2, "psep"), p(3, "allowTrailingSep")]),
        ),
        def(
            "Lean.Parser.mkAntiquot",
            &[("name", false), ("kind", false), ("anonymous", false), ("isPseudoKind", false)],
            &prim("node", &[
                r#"{"t":"nameAppend","args":[{"t":"param","i":1,"name":"kind"},{"t":"if","on":{"t":"param","i":3,"name":"isPseudoKind"},"then":{"t":"name","v":"pseudo"},"else":{"t":"name","v":[]}},{"t":"name","v":"antiquot"}]}"#.to_owned(),
                prim("symbolNoAntiquot", &[r#"{"t":"str","v":"$"}"#.to_owned()]),
            ]),
        ),
        // `nodeWithAntiquot name kind p anonymous = withAntiquot (mkAntiquot name kind anonymous
        // false) (node kind p)`, as the dump writes it (`Lean/Parser/Basic.lean`).
        def(
            "Lean.Parser.nodeWithAntiquot",
            &[("name", false), ("kind", false), ("p", true), ("anonymous", false)],
            &prim("withAntiquot", &[
                format!(
                    r#"{{"t":"call","name":"Lean.Parser.mkAntiquot","args":[{},{},{},{{"t":"bool","v":false}}]}}"#,
                    p(0, "name"),
                    p(1, "kind"),
                    p(3, "anonymous")
                ),
                prim("node", &[p(1, "kind"), p(2, "p")]),
            ]),
        ),
        alias("andthen", 2, "Lean.Parser.andthen", Some(&partial_prim("Lean.Parser.andthen", 2))),
        alias("orelse", 2, "Lean.Parser.orelse", Some(&partial_prim("Lean.Parser.orelse", 2))),
        alias("many", 1, "Lean.Parser.manyNoAntiquot", Some(&partial_prim("Lean.Parser.manyNoAntiquot", 1))),
        alias("colGt", 0, "Lean.Parser.checkColGt", Some(r#"{"t":"prim","name":"Lean.Parser.checkColGt","args":[{"t":"str","v":"checkColGt"}]}"#)),
        alias("ident", 0, "Lean.Parser.identNoAntiquot", Some(r#"{"t":"prim","name":"Lean.Parser.identNoAntiquot","args":[]}"#)),
        alias("pushNone", 0, "Lean.Parser.pushNone", Some(r#"{"t":"prim","name":"Lean.Parser.pushNone","args":[]}"#)),
        alias(
            "notFollowedBy",
            1,
            "Lean.Parser.notFollowedBy",
            Some(r#"{"t":"lam","vars":["p"],"body":{"t":"prim","name":"Lean.Parser.notFollowedBy","args":[{"t":"var","name":"p"},{"t":"str","v":"element"}]}}"#),
        ),
        alias("bare", 1, "Lean.Parser.notFollowedBy", None),
    ];
    lines.join("\n")
}

struct Fixture {
    compiler: Compiler<InfoAlgebra, Arc<Grammar>>,
}

fn fixture(extra: &[String]) -> Fixture {
    let mut text = toolchain();
    for line in extra {
        text.push('\n');
        text.push_str(line);
    }
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Core, &text).expect("the records load"));
    Fixture {
        compiler: Compiler::new(InfoAlgebra, Arc::new(grammar)),
    }
}

impl Fixture {
    fn descr(&self, json: &str) -> Result<ParserInfo, CompileError> {
        let tree: DescrTree = serde_json::from_str(json).expect("a description");
        self.compiler.compile_descr(&tree)
    }

    fn expr(&self, json: &str) -> Result<Value<ParserInfo>, CompileError> {
        let tree: ExprTree = serde_json::from_str(json).expect("an expression");
        self.compiler.eval_expr(&tree, &[])
    }
}

fn toks(ts: &[&str]) -> FirstTokens {
    FirstTokens::Tokens(ts.iter().map(|t| Arc::from(*t)).collect())
}

fn tokens(info: &ParserInfo) -> Vec<String> {
    info.tokens().iter().map(|t| t.to_string()).collect()
}

fn kinds(info: &ParserInfo) -> Vec<String> {
    info.kinds().iter().map(Name::to_string).collect()
}

// ------------------------------------------------------------------ descriptions ("c" trees)

#[test]
fn descr_symbols_trim_and_collect() {
    let f = fixture(&[]);
    let info = f
        .descr(r#"{"c":"symbol","val":" foo "}"#)
        .expect("compiles");
    assert_eq!(
        (info.first_tokens.clone(), tokens(&info)),
        (toks(&["foo"]), vec!["foo".to_owned()])
    );
    let info = f
        .descr(r#"{"c":"nonReservedSymbol","val":" bar","includeIdent":false}"#)
        .expect("compiles");
    assert_eq!(
        (info.first_tokens.clone(), tokens(&info)),
        (toks(&["bar"]), vec![])
    );
    let info = f
        .descr(r#"{"c":"unicodeSymbol","val":" → ","ascii":" -> ","preserveForPP":false}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, toks(&["→", "->"]));
    // Lean's trimAscii removes space, tab, CR, LF but not form feed.
    let info = f
        .descr(r#"{"c":"symbol","val":"\u000cx\t"}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, toks(&["\u{c}x"]));
}

#[test]
fn descr_aliases_const_unary_binary() {
    let f = fixture(&[]);
    // `colGt` is `checkColGt` with its default message: default information.
    let info = f
        .descr(r#"{"c":"const","alias":"colGt"}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::Unknown);
    let info = f
        .descr(r#"{"c":"const","alias":"ident"}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, toks(&["ident"]));
    let info = f
        .descr(r#"{"c":"unary","alias":"many","p":{"c":"symbol","val":"a"}}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::Unknown);
    assert_eq!(tokens(&info), ["a"]);
    let info = f
        .descr(r#"{"c":"binary","alias":"orelse","p":{"c":"symbol","val":"a"},"q":{"c":"symbol","val":"b"}}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, toks(&["a", "b"]));
    let info = f
        .descr(r#"{"c":"binary","alias":"andthen","p":{"c":"const","alias":"colGt"},"q":{"c":"symbol","val":"b"}}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::Unknown);
}

#[test]
fn descr_alias_errors() {
    let f = fixture(&[]);
    assert_eq!(
        f.descr(r#"{"c":"const","alias":"nope"}"#)
            .expect_err("unknown"),
        CompileError::UnknownAlias(n("nope"))
    );
    assert_eq!(
        f.descr(r#"{"c":"unary","alias":"ident","p":{"c":"symbol","val":"a"}}"#)
            .expect_err("arity"),
        CompileError::AliasArity {
            alias: n("ident"),
            expected: 0,
            found: 1
        }
    );
    // An alias without a value (a format-1 record) is never rebuilt from its declaration.
    assert_eq!(
        f.descr(r#"{"c":"unary","alias":"bare","p":{"c":"symbol","val":"a"}}"#)
            .expect_err("no value"),
        CompileError::AliasWithoutValue(n("bare"))
    );
}

#[test]
fn descr_alias_is_its_registered_value() {
    // `notFollowedBy` is a 2-argument primitive registered under a unary alias as
    // `fun p => notFollowedBy p "element"`.
    let f = fixture(&[]);
    let info = f
        .descr(r#"{"c":"unary","alias":"notFollowedBy","p":{"c":"symbol","val":"a"}}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::Unknown);
    assert!(tokens(&info).is_empty());
}

#[test]
fn descr_nodes() {
    let f = fixture(&[]);
    let info = f
        .descr(r#"{"c":"node","kind":"K.a","prec":1024,"p":{"c":"symbol","val":"a"}}"#)
        .expect("compiles");
    assert_eq!(
        (info.first_tokens.clone(), kinds(&info)),
        (toks(&["a"]), vec!["K.a".to_owned()])
    );
    let info = f
        .descr(r#"{"c":"trailingNode","kind":"K.t","prec":65,"lhsPrec":66,"p":{"c":"symbol","val":"+"}}"#)
        .expect("compiles");
    assert_eq!(
        (info.first_tokens.clone(), kinds(&info)),
        (toks(&["+"]), vec!["K.t".to_owned()])
    );
    // `nodeWithAntiquot` is `withCache k (nodeWithAntiquot n k p true)`, from its record (here
    // `mkAntiquot` is the toolchain's small version).
    let info = f
        .descr(r#"{"c":"nodeWithAntiquot","name":"x","kind":"K.w","p":{"c":"symbol","val":"w"}}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, toks(&["$", "w"]));
    assert_eq!(kinds(&info), ["K.w", "K.w.antiquot"]);
}

#[test]
fn descr_constants_come_from_the_grammar_only() {
    // A grammar without a record of a constant the description compiler applies cannot compile
    // that node: nothing is expanded from a definition written into the compiler.
    let text: String = toolchain()
        .lines()
        .filter(|line| !line.contains(r#""name":"Lean.Parser.nodeWithAntiquot""#))
        .collect::<Vec<_>>()
        .join("\n");
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Core, &text).expect("the records load"));
    let compiler = Compiler::new(InfoAlgebra, Arc::new(grammar));
    let tree: DescrTree = serde_json::from_str(
        r#"{"c":"nodeWithAntiquot","name":"x","kind":"K.w","p":{"c":"symbol","val":"w"}}"#,
    )
    .expect("a description");
    assert_eq!(
        compiler.compile_descr(&tree).expect_err("no record"),
        CompileError::UnknownConstant(n("Lean.Parser.nodeWithAntiquot"))
    );
}

#[test]
fn descr_categories_parsers_refs() {
    let f = fixture(&[descr_def("D.sub", false, r#"{"c":"symbol","val":"s"}"#)]);
    let info = f
        .descr(r#"{"c":"cat","cat":"term","prec":0}"#)
        .expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::Unknown);
    assert_eq!(
        f.descr(r#"{"c":"cat","cat":"nocat","prec":0}"#)
            .expect_err("no such category"),
        CompileError::UnknownCategory(n("nocat"))
    );
    for node in [
        r#"{"c":"parser","decl":"D.sub"}"#,
        r#"{"c":"ref","decl":"D.sub"}"#,
    ] {
        assert_eq!(f.descr(node).expect("compiles").first_tokens, toks(&["s"]));
    }
    assert_eq!(
        f.descr(r#"{"c":"ref","decl":"D.none"}"#)
            .expect_err("unknown"),
        CompileError::UnknownConstant(n("D.none"))
    );
}

#[test]
fn descr_sep_by() {
    let f = fixture(&[]);
    for c in ["sepBy", "sepBy1"] {
        let json = format!(
            r#"{{"c":"{c}","p":{{"c":"symbol","val":"a"}},"sep":",","psep":{{"c":"symbol","val":","}},"allowTrailingSep":false}}"#
        );
        let info = f.descr(&json).expect("compiles");
        // `sepByInfo` sets no first tokens (unknown); `sepBy1Info` takes those of `p`.
        let expected = if c == "sepBy" {
            FirstTokens::Unknown
        } else {
            toks(&["a"])
        };
        assert_eq!(info.first_tokens, expected, "{c}");
        let mut collected = tokens(&info);
        collected.sort();
        assert_eq!(collected, [",", "a"], "{c}");
    }
}

// ------------------------------------------------------------------ expressions ("t" trees)

#[test]
fn expr_prim_call_ref_opaque_param() {
    let f = fixture(&[def(
        "D.twice",
        &[("p", true)],
        r#"{"t":"prim","name":"Lean.Parser.andthen","args":[{"t":"param","i":0,"name":"p"},{"t":"param","i":0,"name":"p"}]}"#,
    )]);
    let value = f
        .expr(r#"{"t":"call","name":"D.twice","args":[{"t":"call","name":"Lean.Parser.symbol","args":[{"t":"str","v":"x"}]}]}"#)
        .expect("evaluates");
    let info = value.as_parser().expect("a parser");
    assert_eq!(
        (info.first_tokens.clone(), tokens(info)),
        (toks(&["x"]), vec!["x".to_owned(), "x".to_owned()])
    );
    // `ref` gives the value of a constant: here a function.
    assert!(matches!(
        f.expr(r#"{"t":"ref","name":"D.twice"}"#),
        Ok(Value::Fn(_))
    ));
    // `opaque`: a hand-written parser.
    let value = f
        .expr(r#"{"t":"opaque","name":"Lean.Html.Syntax.content","args":[]}"#)
        .expect("evaluates");
    assert_eq!(
        value.as_parser().expect("a parser").first_tokens,
        FirstTokens::Unknown
    );
    // A `param` outside a definition is unbound.
    assert!(matches!(
        f.expr(r#"{"t":"param","i":0,"name":"p"}"#),
        Err(CompileError::Unbound(_))
    ));
    // A native with an argument of the wrong kind.
    assert!(matches!(
        f.expr(r#"{"t":"prim","name":"Lean.Parser.symbolNoAntiquot","args":[{"t":"nat","v":1}]}"#),
        Err(CompileError::In { .. })
    ));
    assert_eq!(
        f.expr(r#"{"t":"prim","name":"Lean.Parser.noSuchPrim","args":[]}"#)
            .expect_err("unknown"),
        CompileError::UnknownNative("Lean.Parser.noSuchPrim".to_owned())
    );
}

#[test]
fn expr_apply_lam_var_partial_and_over_application() {
    let f = fixture(&[def(
        "D.pair",
        &[("p", true), ("q", true)],
        r#"{"t":"prim","name":"Lean.Parser.orelse","args":[{"t":"param","i":0,"name":"p"},{"t":"param","i":1,"name":"q"}]}"#,
    )]);
    let sym = |s: &str| {
        format!(r#"{{"t":"call","name":"Lean.Parser.symbol","args":[{{"t":"str","v":"{s}"}}]}}"#)
    };
    // Partial application: `D.pair a` is a function of one parser.
    let partial = format!(
        r#"{{"t":"call","name":"D.pair","args":[{}],"partial":true,"arity":2}}"#,
        sym("a")
    );
    assert!(matches!(f.expr(&partial), Ok(Value::Fn(_))));
    let applied = format!(r#"{{"t":"apply","fn":{partial},"args":[{}]}}"#, sym("b"));
    let info = f
        .expr(&applied)
        .expect("evaluates")
        .into_parser()
        .expect("a parser");
    assert_eq!(info.first_tokens, toks(&["a", "b"]));
    // `lam` and `var`: (fun x y => andthen y x) a b.
    let lam = format!(
        r#"{{"t":"apply","fn":{{"t":"lam","vars":["x","y"],"body":{{"t":"prim","name":"Lean.Parser.andthen","args":[{{"t":"var","name":"y"}},{{"t":"var","name":"x"}}]}}}},"args":[{},{}]}}"#,
        sym("a"),
        sym("b")
    );
    let info = f
        .expr(&lam)
        .expect("evaluates")
        .into_parser()
        .expect("a parser");
    assert_eq!(tokens(&info), ["b", "a"]);
    // Over-application: a function returning a function, applied to all arguments at once.
    let curried = r#"{"t":"lam","vars":["x"],"body":{"t":"lam","vars":["y"],"body":{"t":"prim","name":"Lean.Parser.orelse","args":[{"t":"var","name":"x"},{"t":"var","name":"y"}]}}}"#;
    let over = format!(
        r#"{{"t":"apply","fn":{curried},"args":[{},{}]}}"#,
        sym("a"),
        sym("b")
    );
    let info = f
        .expr(&over)
        .expect("evaluates")
        .into_parser()
        .expect("a parser");
    assert_eq!(info.first_tokens, toks(&["a", "b"]));
    // An unbound variable; applying a non-function.
    assert!(matches!(
        f.expr(r#"{"t":"var","name":"z"}"#),
        Err(CompileError::Unbound(_))
    ));
    assert!(matches!(
        f.expr(r#"{"t":"apply","fn":{"t":"nat","v":1},"args":[{"t":"nat","v":2}]}"#),
        Err(CompileError::TypeMismatch {
            expected: "function",
            ..
        })
    ));
}

#[test]
fn expr_if_and_data_nodes() {
    let f = fixture(&[]);
    let pick = |on: &str| {
        format!(r#"{{"t":"if","on":{on},"then":{{"t":"nat","v":1}},"else":{{"t":"nat","v":2}}}}"#)
    };
    assert_eq!(
        f.expr(&pick(r#"{"t":"bool","v":true}"#))
            .expect("evaluates")
            .as_nat(),
        Ok(1)
    );
    assert_eq!(
        f.expr(&pick(r#"{"t":"bool","v":false}"#))
            .expect("evaluates")
            .as_nat(),
        Ok(2)
    );
    // v1 reading rule: no `on`, the single `uses` entry is the condition.
    let v1 = r#"{"t":"if","cond":"p = true","uses":[{"t":"bool","v":true}],"then":{"t":"str","v":"y"},"else":{"t":"str","v":"n"}}"#;
    assert_eq!(
        f.expr(v1).expect("evaluates").as_str().map(str::to_owned),
        Ok("y".to_owned())
    );
    let data = [
        (r#"{"t":"str","v":"s"}"#, "Str(\"s\")"),
        (r#"{"t":"nat","v":7}"#, "Nat(7)"),
        (r#"{"t":"name","v":"a.b"}"#, "Name(a.b)"),
        (r#"{"t":"bool","v":true}"#, "Bool(true)"),
        (r#"{"t":"opt_str","v":"o"}"#, "OptStr(Some(\"o\"))"),
        (r#"{"t":"opt_str"}"#, "OptStr(None)"),
        (r#"{"t":"opt_nat","v":3}"#, "OptNat(Some(3))"),
        (r#"{"t":"int","v":-1}"#, "Int(-1)"),
        (r#"{"t":"char","v":"`"}"#, "Char('`')"),
        (r#"{"t":"strs","v":["a","b"]}"#, "Strs([\"a\", \"b\"])"),
        (
            r#"{"t":"nameAppend","args":[{"t":"name","v":"K"},{"t":"name","v":[]},{"t":"name","v":"antiquot"}]}"#,
            "Name(K.antiquot)",
        ),
        (
            r#"{"t":"strAppend","args":[{"t":"str","v":"a"},{"t":"str","v":"b"}]}"#,
            "Str(\"ab\")",
        ),
        (
            r#"{"t":"trimAscii","arg":{"t":"str","v":" , "}}"#,
            "Str(\",\")",
        ),
    ];
    for (json, debug) in data {
        assert_eq!(format!("{:?}", f.expr(json).expect(json)), debug, "{json}");
    }
}

#[test]
fn expr_native_mapping_and_expr_leaves() {
    let mapping = r#"{"type":"mapping","name":"M.sup","module":"M","to_special":[["1","¹"]],"to_normal":[["¹","1"],["²","2"]]}"#;
    let f = fixture(&[mapping.to_owned()]);
    assert!(matches!(
        f.expr(r#"{"t":"native","id":"Lean.Parser.Term.isIdent","type":"Lean.Syntax → Bool"}"#),
        Ok(Value::NativeFn(_))
    ));
    // Since the W9 gatekeeper's fix GK-11 a record lambda `<owner>#<k>` is a leaf the
    // algebras accept (the engine runs it as the named gap of the lambda when no port exists);
    // an unknown constant stays unknown.
    assert!(matches!(
        f.expr(r#"{"t":"native","id":"X#0","type":"Char → Bool"}"#),
        Ok(Value::NativeFn(_))
    ));
    assert_eq!(
        f.expr(r#"{"t":"native","id":"X.unknown","type":"Char → Bool"}"#)
            .expect_err("unknown"),
        CompileError::UnknownNative("X.unknown".to_owned())
    );
    assert!(matches!(
        f.expr(r#"{"t":"mapping","name":"M.sup"}"#),
        Ok(Value::Mapping(_))
    ));
    assert_eq!(
        f.expr(r#"{"t":"mapping","name":"M.none"}"#)
            .expect_err("unknown"),
        CompileError::UnknownMapping(n("M.none"))
    );
    // `scriptParser`: first tokens "$" and the special characters, sorted.
    let script = r#"{"t":"opaque","name":"Mathlib.Tactic.Superscript.scriptParser","args":[{"t":"mapping","name":"M.sup"},{"t":"str","v":"sup"},{"t":"str","v":"msg"},{"t":"call","name":"Lean.Parser.symbol","args":[{"t":"str","v":"x"}]},{"t":"bool","v":true},{"t":"name","v":"K.sup"}]}"#;
    let info = f
        .expr(script)
        .expect("evaluates")
        .into_parser()
        .expect("a parser");
    assert_eq!(info.first_tokens, toks(&["$", "²", "¹"]));
    assert_eq!(kinds(&info), ["K.sup"]);
    assert!(matches!(
        f.expr(r#"{"t":"expr","pp":"x","type":"T"}"#),
        Err(CompileError::UnevaluatedExpr { .. })
    ));
}

// ------------------------------------------------------------------ the evaluation contract

#[test]
fn constants_are_evaluated_once_and_cycles_are_reported() {
    let f = fixture(&[
        descr_def(
            "D.a",
            false,
            r#"{"c":"binary","alias":"andthen","p":{"c":"ref","decl":"D.b"},"q":{"c":"ref","decl":"D.b"}}"#,
        ),
        descr_def("D.b", false, r#"{"c":"symbol","val":"b"}"#),
        descr_def("D.loop1", false, r#"{"c":"ref","decl":"D.loop2"}"#),
        descr_def("D.loop2", false, r#"{"c":"ref","decl":"D.loop1"}"#),
    ]);
    assert_eq!(f.compiler.evaluated_count(), 0);
    f.compiler.eval_const(&n("D.a")).expect("evaluates");
    // D.a, D.b, symbol, and the natives reached; D.b once although used twice.
    let after_first = f.compiler.evaluated_count();
    f.compiler.eval_const(&n("D.a")).expect("evaluates");
    f.compiler.eval_const(&n("D.b")).expect("evaluates");
    assert_eq!(f.compiler.evaluated_count(), after_first);
    assert_eq!(
        f.compiler.eval_const(&n("D.loop1")).expect_err("a cycle"),
        CompileError::Cycle(n("D.loop1"))
    );
    // The failure is remembered, not recomputed.
    assert_eq!(
        f.compiler.eval_const(&n("D.loop2")).expect_err("a cycle"),
        CompileError::Cycle(n("D.loop1"))
    );
}

#[test]
fn parser_of_const_reads_the_parser_type() {
    let f = fixture(&[
        descr_def("D.lead", false, r#"{"c":"symbol","val":"l"}"#),
        descr_def(
            "D.trail",
            true,
            r#"{"c":"trailingNode","kind":"D.trail","prec":0,"lhsPrec":0,"p":{"c":"symbol","val":"t"}}"#,
        ),
        def("D.fn", &[("p", true)], r#"{"t":"param","i":0,"name":"p"}"#),
    ]);
    let (leading, info) = f.compiler.parser_of_const(&n("D.lead")).expect("a parser");
    assert!(leading && info.first_tokens == toks(&["l"]));
    let (leading, _) = f.compiler.parser_of_const(&n("D.trail")).expect("a parser");
    assert!(!leading);
    assert_eq!(
        f.compiler
            .parser_of_const(&n("D.fn"))
            .expect_err("no parser type"),
        CompileError::UnknownParserType(n("D.fn"))
    );
    assert!(f.compiler.source().is_category(&n("term")));
}

#[test]
fn a_function_value_does_not_keep_its_compiler_alive() {
    let f = fixture(&[def(
        "D.id",
        &[("p", true)],
        r#"{"t":"param","i":0,"name":"p"}"#,
    )]);
    let function = f.compiler.eval_const(&n("D.id")).expect("a function");
    drop(f);
    let Value::Fn(function) = function else {
        panic!("a function")
    };
    assert_eq!(
        function(&[Value::Parser(ParserInfo::epsilon())]).expect_err("the compiler is gone"),
        CompileError::CompilerDropped
    );
}

// ------------------------------------------------------------------ reuse by the engine

/// An algebra shaped like the engine's: the information of each native comes from
/// `grammar::native_info`, the function is the algebra's own (here a no-op).
struct EngineLike;

impl oxilean_syntax::grammar::ParserAlgebra for EngineLike {
    type Parser = oxilean_syntax::parser::Parser;

    fn native_arity(&self, name: &Name) -> Option<usize> {
        oxilean_syntax::grammar::native_spec(name).map(|spec| spec.arity())
    }

    fn apply_native(
        &self,
        name: &Name,
        args: &[Value<Self::Parser>],
    ) -> Result<Value<Self::Parser>, CompileError> {
        let info = oxilean_syntax::grammar::native_info(name, args)?;
        Ok(Value::Parser(oxilean_syntax::parser::Parser::new(
            info,
            Arc::new(|_, _| {}),
        )))
    }

    fn has_native_fn(&self, id: &str) -> bool {
        oxilean_syntax::grammar::native_function(id).is_some()
    }
}

#[test]
fn an_engine_algebra_gets_the_same_information() {
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Core, &toolchain()).expect("the records load"));
    let grammar = Arc::new(grammar);
    let info = Compiler::new(InfoAlgebra, grammar.clone());
    let engine = Compiler::new(EngineLike, grammar);
    let trees = [
        r#"{"c":"node","kind":"K.a","prec":1024,"p":{"c":"binary","alias":"andthen","p":{"c":"symbol","val":"a"},"q":{"c":"unary","alias":"many","p":{"c":"const","alias":"ident"}}}}"#,
        r#"{"c":"nodeWithAntiquot","name":"x","kind":"K.w","p":{"c":"symbol","val":"w"}}"#,
        r#"{"c":"sepBy1","p":{"c":"symbol","val":"a"},"sep":",","psep":{"c":"symbol","val":","},"allowTrailingSep":true}"#,
        r#"{"c":"trailingNode","kind":"K.t","prec":65,"lhsPrec":66,"p":{"c":"unicodeSymbol","val":"→","ascii":"->","preserveForPP":false}}"#,
    ];
    for json in trees {
        let tree: DescrTree = serde_json::from_str(json).expect("a description");
        let a = info.compile_descr(&tree).expect("compiles");
        let b = engine.compile_descr(&tree).expect("compiles").info;
        assert_eq!(a.first_tokens, b.first_tokens, "{json}");
        assert_eq!(tokens(&a), tokens(&b), "{json}");
        assert_eq!(kinds(&a), kinds(&b), "{json}");
    }
}

#[test]
fn an_omitted_primitive_fails_with_its_name() {
    // No pinned dump uses the primitives without native code; a future one that does must not
    // fail as an unknown constant, but name the primitive and the reason.
    let f = fixture(&[]);
    for (name, _) in oxilean_syntax::grammar::OMITTED_PRIMITIVES {
        for json in [
            format!(r#"{{"t":"prim","name":"{name}","args":[]}}"#),
            format!(r#"{{"t":"ref","name":"{name}"}}"#),
        ] {
            let error = f.expr(&json).expect_err("no native code");
            let inner = match &error {
                CompileError::In { error, .. } => error.as_ref(),
                other => other,
            };
            assert!(
                matches!(inner, CompileError::OmittedPrimitive { name: n, .. } if n.to_string() == *name),
                "{json}: {error:?}"
            );
            assert!(error.to_string().contains(name), "{error}");
        }
    }
}
