//! The information of every parser-typed constant of the toolchain grammar against real Lean
//! (W9, data refresh D1).
//!
//! `tests/fixtures/parser_info.lean` is run by Lean v4.37.0-rc1 with `import Lean, Lake` (the
//! environment of the shipped dump `core`); its output `tests/fixtures/parser_info.out` holds the
//! static information (first tokens, collected tokens in Lean's order, collected kinds sorted)
//! of
//!
//! * `C` lines: **every** constant of type `Parser` or `TrailingParser` of the environment (631),
//!   evaluated by `Environment.evalConst`: registered parsers, combinator definitions,
//!   primitives, hand-written parsers, and the definitions no registered parser reaches
//!   (`Lean.Parser.Term.matchAltExpr`, `Lean.Parser.Term.bracketedBinderF`, …);
//! * `A` lines: the hand-written parsers of the toolchain that take arguments, each applied to
//!   one set of arguments.
//!
//! The first test compiles each `C` constant from the shipped grammar (`grammar::embedded`) with
//! the crate's information algebra (`grammar::InfoAlgebra`: trees of the dump plus the native
//! table) and computes each `A` line with `grammar::native_info`, and requires equality of all
//! three parts for every line: no constant may be missing, fail to compile or differ. The kinds
//! of the two quotation constants are also those of `tests/fixtures/parser_const_kinds.out`.
//! A planted fault (one token dropped from one constant's information) must be reported as
//! exactly that difference. The last test regenerates the fixture with real Lean when
//! `OXILEAN_LEAN_BIN` is set (about 3 s).

mod common;

use common::{decode_hex, decode_name, run_lean_on_fixture};
use oxilean_syntax::grammar::{
    embedded, native_info, Compiler, GrammarCompiler, InfoAlgebra, Value,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, ParserInfo};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const FIXTURE_OUT: &str = include_str!("fixtures/parser_info.out");
const KINDS_FIXTURE: &str = include_str!("fixtures/parser_const_kinds.out");

/// The `C` lines the fixture must have (the `N` line of real Lean's output).
const CONSTANTS: usize = 631;
/// The `A` lines.
const APPLICATIONS: usize = 21;

/// The information as the fixture writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// `<length>;<hex>,<hex>,…` (the length tells `[""]`, the tokens of `symbol ""`, from `[]`).
fn hex_list(field: &str) -> Vec<String> {
    let (length, items) = field
        .split_once(';')
        .unwrap_or_else(|| panic!("a list without its length: {field:?}"));
    let length: usize = length.parse().expect("a list length");
    let items: Vec<String> = if length == 0 {
        Vec::new()
    } else {
        items.split(',').map(decode_hex).collect()
    };
    assert_eq!(items.len(), length, "list {field:?}");
    items
}

fn first_tokens(field: &str) -> FirstTokens {
    let tokens = |rest: &str| hex_list(rest).into_iter().map(Arc::from).collect();
    match field {
        "epsilon" => FirstTokens::Epsilon,
        "unknown" => FirstTokens::Unknown,
        other => match other.split_once(':') {
            Some(("tokens", rest)) => FirstTokens::Tokens(tokens(rest)),
            Some(("optTokens", rest)) => FirstTokens::OptTokens(tokens(rest)),
            _ => panic!("first tokens {other:?}"),
        },
    }
}

/// The fixture: `C` lines by constant, `A` lines by label, and the counts of the `N` line.
struct Fixture {
    constants: BTreeMap<Name, Info>,
    applications: BTreeMap<String, Info>,
    counted: (usize, usize),
}

fn read_fixture(text: &str) -> Fixture {
    let mut fixture = Fixture {
        constants: BTreeMap::new(),
        applications: BTreeMap::new(),
        counted: (0, 0),
    };
    for (line_no, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let info = |f: &[&str]| Info {
            first: first_tokens(f[2]),
            tokens: hex_list(f[3]),
            kinds: hex_list(f[4]),
        };
        match fields.as_slice() {
            ["C", name, _, _, _] => {
                let previous = fixture.constants.insert(decode_name(name), info(&fields));
                assert!(
                    previous.is_none(),
                    "line {}: repeated constant",
                    line_no + 1
                );
            }
            ["A", label, _, _, _] => {
                fixture
                    .applications
                    .insert((*label).to_owned(), info(&fields));
            }
            ["N", constants, errors] => {
                fixture.counted = (
                    constants.parse().expect("a count"),
                    errors.parse().expect("a count"),
                );
            }
            _ => panic!("line {}: unexpected {line:?}", line_no + 1),
        }
    }
    fixture
}

fn parser(p: ParserInfo) -> Value<ParserInfo> {
    Value::Parser(p)
}

fn native_fn(id: &str) -> Value<ParserInfo> {
    Value::NativeFn(Arc::from(id))
}

fn symbol(s: &str) -> Value<ParserInfo> {
    parser(oxilean_syntax::grammar::combinators::symbol(s))
}

fn string(s: &str) -> Value<ParserInfo> {
    Value::Str(Arc::from(s))
}

fn strs(items: &[&str]) -> Value<ParserInfo> {
    Value::Strs(items.iter().map(|s| Arc::from(*s)).collect())
}

/// The Rust computation of each `A` label (the arguments of `parser_info.lean`).
fn application(label: &str) -> Result<ParserInfo, String> {
    let (name, args): (&str, Vec<Value<ParserInfo>>) = match label {
        "atomOf [" => (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.atomOf",
            vec![string("[")],
        ),
        "charRun x" => (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.charRun",
            vec![Value::Char('x')],
        ),
        "onFirstUse symbol a" => (
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.onFirstUse",
            vec![Value::Fn(Arc::new(|_: &[Value<ParserInfo>]| {
                Ok(symbol("a"))
            }))],
        ),
        "parseFirstMany K e" => (
            "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.parseFirstMany",
            vec![
                Value::Name(Name::dotted("K.k")),
                string("e"),
                native_fn("Char.isAlpha"),
                native_fn("Char.isAlpha"),
            ],
        ),
        "ifVerso symbol a symbol b" => ("Lean.Doc.Parser.ifVerso", vec![symbol("a"), symbol("b")]),
        "ifVersoModuleDocs symbol a symbol b" => (
            "Lean.Doc.Parser.ifVersoModuleDocs",
            vec![symbol("a"), symbol("b")],
        ),
        "withoutVersoSyntax symbol a" => ("Lean.Doc.Parser.withoutVersoSyntax", vec![symbol("a")]),
        "Html contentWith skipFn" => ("Lean.Html.Syntax.contentWith", vec![native_fn("skipFn")]),
        "Html rawSymbol a" => (
            "Lean.Html.Syntax.rawSymbol",
            vec![string("a"), Value::Bool(true), strs(&["x"])],
        ),
        "Toml atom skipFn skipFn" => (
            "Lake.Toml.atom",
            vec![native_fn("skipFn"), native_fn("skipFn")],
        ),
        "Toml chAtom x" => (
            "Lake.Toml.chAtom",
            vec![Value::Char('x'), strs(&["'x'"]), native_fn("skipFn")],
        ),
        "Toml strAtom ab" => (
            "Lake.Toml.strAtom",
            vec![string(" ab "), strs(&["'ab'"]), native_fn("skipFn")],
        ),
        "Toml lit K skipFn skipFn" => (
            "Lake.Toml.lit",
            vec![
                Value::Name(Name::dotted("K.k")),
                native_fn("skipFn"),
                native_fn("skipFn"),
            ],
        ),
        "Toml dynamicNode skipFn" => ("Lake.Toml.dynamicNode", vec![native_fn("skipFn")]),
        "Toml epsilon skipFn" => ("Lake.Toml.epsilon", vec![native_fn("skipFn")]),
        "Toml trailing skipFn" => ("Lake.Toml.trailing", vec![native_fn("skipFn")]),
        "Toml recNode id" => ("Lake.Toml.recNode", vec![native_fn("id")]),
        "Toml skipInsideQuot symbol a" => ("Lake.Toml.skipInsideQuot", vec![symbol("a")]),
        "Toml arrayCore symbol a" => (
            "_private.Lake.Toml.Grammar.0.Lake.Toml.arrayCore",
            vec![symbol("a")],
        ),
        "Toml inlineTableCore symbol a" => (
            "_private.Lake.Toml.Grammar.0.Lake.Toml.inlineTableCore",
            vec![symbol("a")],
        ),
        "Toml keyvalCore symbol a" => (
            "_private.Lake.Toml.Grammar.0.Lake.Toml.keyvalCore",
            vec![symbol("a")],
        ),
        other => return Err(format!("no Rust computation for the label {other:?}")),
    };
    let name: Name = serde_json::from_value(serde_json::Value::String(name.to_owned()))
        .map_err(|e| format!("{name}: {e}"))?;
    native_info(&name, &args).map_err(|e| format!("{name}: {e}"))
}

/// What may go wrong for one line, by kind (the planted-fault test names them).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Problem {
    /// The constant does not compile (no record, no native, an error).
    NotCompiled(String),
    /// First tokens differ.
    FirstTokens(String),
    /// Collected tokens differ.
    Tokens(String),
    /// Collected kinds differ.
    Kinds(String),
}

/// Compares the computed information with the fixture's; `adjust` lets the planted-fault test
/// change a computed value before the comparison.
fn compare(
    fixture: &Fixture,
    adjust: &dyn Fn(&str, &mut Info),
) -> (BTreeSet<Problem>, usize, usize) {
    let grammar = Arc::new(embedded::core_grammar().expect("the shipped grammar loads"));
    let compiler = Compiler::new(InfoAlgebra, grammar);
    let mut problems = BTreeSet::new();
    let mut checked = (0, 0);
    let mut check = |label: String, computed: Result<ParserInfo, String>, want: &Info| {
        let mut got = match computed {
            Ok(info) => Info::of(&info),
            Err(e) => {
                problems.insert(Problem::NotCompiled(format!("{label}: {e}")));
                return;
            }
        };
        adjust(&label, &mut got);
        if got.first != want.first {
            problems.insert(Problem::FirstTokens(label.clone()));
        }
        if got.tokens != want.tokens {
            problems.insert(Problem::Tokens(label.clone()));
        }
        if got.kinds != want.kinds {
            problems.insert(Problem::Kinds(label));
        }
    };
    for (name, want) in &fixture.constants {
        let computed = compiler
            .eval_const(name)
            .and_then(|v| v.into_parser())
            .map_err(|e| e.to_string());
        check(name.to_string(), computed, want);
        checked.0 += 1;
    }
    for (label, want) in &fixture.applications {
        check(label.clone(), application(label), want);
        checked.1 += 1;
    }
    (problems, checked.0, checked.1)
}

#[test]
fn every_parser_constant_compiles_to_real_leans_information() {
    let fixture = read_fixture(FIXTURE_OUT);
    assert_eq!(fixture.counted, (CONSTANTS, 0), "the N line of the fixture");
    let (problems, constants, applications) = compare(&fixture, &|_, _| {});
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
    assert_eq!((constants, applications), (CONSTANTS, APPLICATIONS));
}

/// The kinds of the two constants the dynamic-quotation gate once took from
/// `parser_const_kinds.out` are what the dump now compiles to.
#[test]
fn quotation_constants_have_the_kinds_of_parser_const_kinds() {
    let grammar = Arc::new(embedded::core_grammar().expect("the shipped grammar loads"));
    let compiler = Compiler::new(InfoAlgebra, grammar);
    let mut seen = 0;
    for line in KINDS_FIXTURE.lines().filter(|l| !l.starts_with("--")) {
        let Some((name, kinds)) = line.split_once('\t') else {
            continue;
        };
        let name = Name::from_display(name).expect("a constant");
        let info = compiler
            .eval_const(&name)
            .and_then(|v| v.into_parser())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let want: Vec<&str> = kinds.split(' ').collect();
        let got = Info::of(&info).kinds;
        assert_eq!(got, want, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 2);
}

/// Planted fault: one token dropped from the computed information of
/// `Lean.Parser.Term.matchAltExpr`; the comparison must report exactly that.
#[test]
fn planted_dropped_token_is_caught() {
    let fixture = read_fixture(FIXTURE_OUT);
    let target = "Lean.Parser.Term.matchAltExpr";
    let (problems, _, _) = compare(&fixture, &|label, info| {
        if label == target {
            info.tokens.pop();
        }
    });
    assert_eq!(
        problems,
        BTreeSet::from([Problem::Tokens(target.to_owned())]),
        "exactly the planted difference"
    );
}

#[test]
fn fixture_is_what_real_lean_prints() {
    let Some(output) = run_lean_on_fixture("parser_info.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    assert!(
        output == FIXTURE_OUT,
        "Lean's output differs from parser_info.out"
    );
}
