//! Tests of `lean_continuations` and of the token table: both tables are what Lean's grammar
//! dump in `oxilean-syntax` says, and a declaration that ends where Lean goes on is a command
//! that did not parse, while one that ends where Lean ends too is kept (Lean elaborates it:
//! `tui-r3-parse-work/p2/*.lean`, real Lean v4.37.0-rc1).

use super::lean_continuations::continuations;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// The continuation table derived from the grammar dump the way
/// `tui-r3-parse-work/scripts/gen_continuations.py` derives it.
fn derived_continuations() -> BTreeMap<String, BTreeSet<&'static str>> {
    const PSEUDO: &[&str] = &[
        "$",
        "ident",
        "num",
        "str",
        "scientific",
        "char",
        "name",
        "fieldIdx",
        "hygieneInfo",
    ];
    let mut out: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    for line in oxilean_syntax::grammar::embedded::CORE_JSONL.lines() {
        let Ok(rec) = serde_json::from_str::<serde_json::Value>(line) else {
            panic!("malformed record: {line}");
        };
        if rec["type"] != "parser" || rec["cat"] != "term" || rec["first_tokens"]["k"] != "tokens" {
            continue;
        }
        let Some(toks) = rec["first_tokens"]["toks"].as_array() else {
            continue;
        };
        let leading = rec["leading"].as_bool().unwrap_or(false);
        let prec = rec["prec"].as_u64().unwrap_or(1024);
        let role = match (leading, prec >= 1023) {
            (true, true) => "argument",
            (true, false) => continue,
            (false, _) => "trailing",
        };
        for tok in toks.iter().filter_map(|t| t.as_str()) {
            // `$` opens an antiquotation in leading positions; a trailing `$` is `f $ x`.
            if !PSEUDO.contains(&tok) || (tok == "$" && !leading) {
                out.entry(tok.to_string()).or_default().insert(role);
            }
        }
    }
    for tok in [
        "where",
        "termination_by",
        "termination_by?",
        "decreasing_by",
        "partial_fixpoint",
        "coinductive_fixpoint",
        "inductive_fixpoint",
        "deriving",
    ] {
        out.entry(tok.to_string())
            .or_default()
            .insert("declaration");
    }
    out
}

#[test]
fn the_continuation_table_is_leans_grammar() {
    let derived = derived_continuations();
    let table = continuations();
    let mut differences = Vec::new();
    for (tok, roles) in &derived {
        let Some(r) = table.get(tok) else {
            differences.push(format!("missing {tok}"));
            continue;
        };
        let ours: BTreeSet<&str> = [
            (r.trailing, "trailing"),
            (r.argument, "argument"),
            (r.declaration, "declaration"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        if &ours != roles {
            differences.push(format!("{tok}: {ours:?} vs Lean {roles:?}"));
        }
    }
    for tok in table.keys() {
        if !derived.contains_key(tok) {
            differences.push(format!("extra {tok}"));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}

#[test]
fn the_token_table_is_leans() {
    let ours: Vec<&str> = crate::tokens::lean_table::lean_core_tokens()
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    let lean: Vec<&str> = oxilean_syntax::grammar::embedded::CORE_TOKENS
        .lines()
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(ours, lean);
}

/// The outcome of the first command of `src`: `Ok(declared name)` or `Err((offset of the
/// error, message))`.
fn first_command(src: &str) -> Result<Option<String>, (usize, String)> {
    let mut parser = Parser::from_source(src);
    match parser.parse_decl() {
        Ok(decl) => Ok(decl.value.name().map(str::to_string)),
        Err(e) => Err((e.span.start, e.to_string())),
    }
}

/// A declaration read up to a token with which Lean continues it is a command that did not
/// parse, with the error at that token.
#[test]
fn a_declaration_lean_continues_is_not_read_as_whole() {
    let cases: &[(&str, &str)] = &[
        // `f $ x` (`$` is a token OxiLean does not read: the lexer's error stands there)
        (
            "def c (f : Nat \u{2192} Nat) (x : Nat) : Nat := f $ x\n",
            "$",
        ),
        // a `where` clause (Lean: `declValSimple … (whereDecls)?`)
        (
            "def c : Nat := aux 1\nwhere\n  aux (n : Nat) : Nat := n\n",
            "where",
        ),
        // `x |>.succ` (Lean: `pipeProj`)
        ("def c (x : Nat) : Nat := x |>.succ\n", "|>."),
        // `f <| x` (Lean: `<|`)
        (
            "def c (f : Nat \u{2192} Nat) (x : Nat) : Nat := f <| x\n",
            "<|",
        ),
        // `↑x` as an argument (Lean: `coeNotation`, max precedence)
        (
            "def c (f : Int \u{2192} Int) (n : Nat) : Int := f \u{2191}n\n",
            "\u{2191}",
        ),
        // `termination_by` after the body
        (
            "def c (n : Nat) : Nat := n\ntermination_by n\n",
            "termination_by",
        ),
    ];
    for (src, token) in cases {
        let Err((at, msg)) = first_command(src) else {
            panic!("`{src}` must not be read as a whole declaration");
        };
        let expected = src.find(token).map(|b| src[..b].chars().count());
        assert_eq!(Some(at), expected, "{src}: {msg}");
        assert!(msg.contains(&format!("`{token}`")), "{src}: {msg}");
        assert!(msg.contains("does not read"), "{src}: {msg}");
    }
}

/// Where Lean ends the declaration too, it is kept: Lean elaborates it and reports the next
/// token (`p2/c01_lexchar.lean`: "Type mismatch" and "expected token"; `p2/c12_rparen.lean`).
#[test]
fn a_declaration_lean_ends_there_too_is_kept() {
    let cases: &[&str] = &[
        // a character that is no token of Lean
        "theorem c (a b : Nat) (h : a = b) : b = a := h \u{00A4} rfl\n",
        // a closing bracket
        "theorem c (p : Prop) (hp : p) : p := hp)\n",
        // no space before `(`: Lean's `argument` needs whitespace
        "def c (f : Nat \u{2192} Nat) : Nat := f(1)\n",
        // a `by` body: nothing trails it (`declBody`)
        "theorem c (p : Prop) (hp : p) : p := by\n  exact hp\n<|> skip\n",
        // an argument in the command's column (Lean's `argument` is `checkColGt`)
        "def c (f : Nat \u{2192} Nat) : Nat \u{2192} Nat := f\n(1)\n",
    ];
    for src in cases {
        assert_eq!(
            first_command(src),
            Ok(Some("c".to_string())),
            "`{src}` must be read up to the token Lean stops at too"
        );
    }
}

/// `h ▸ e` is read (Lean's `subst`, `trailing_parser:75 " ▸ " >> termParser 75`).
#[test]
fn subst_is_read_with_leans_precedence() {
    assert_eq!(
        first_command("theorem c (a b : Nat) (h : a = b) : b = a := h \u{25B8} rfl\n"),
        Ok(Some("c".to_string()))
    );
    let mut parser = Parser::from_source("h \u{25B8} g \u{25B8} e");
    let Ok(expr) = parser.parse_expr() else {
        panic!("`h ▸ g ▸ e` must parse");
    };
    let SurfaceExpr::Notation(outer) = &expr.value else {
        panic!("not a notation node: {:?}", expr.value);
    };
    assert_eq!(outer.def.name, "subst");
    assert!(
        matches!(&outer.args[1].value, SurfaceExpr::Notation(inner) if inner.def.name == "subst"),
        "right-nested: {:?}",
        outer.args[1].value
    );
    // `=` (50) takes `b ▸ c` (75) as its right operand; application binds tighter than `▸`.
    let mut parser = Parser::from_source("a = f b \u{25B8} c");
    let Ok(expr) = parser.parse_expr() else {
        panic!("`a = f b ▸ c` must parse");
    };
    let text = format!("{:?}", expr.value);
    assert!(
        text.starts_with("App(Located { value: App(Located { value: Var(\"Eq\")"),
        "{text}"
    );
    assert!(text.contains("subst"), "{text}");
}

/// An error inside a declaration at a token of Lean's table that OxiLean does not read names
/// the token.
#[test]
fn an_error_at_an_unread_token_names_it() {
    let src = "theorem c (p : Prop) (hp : p) : p := (id $ hp)\n";
    let Err((at, msg)) = first_command(src) else {
        panic!("`{src}` must not parse");
    };
    assert_eq!(at, src.find('$').unwrap_or_default(), "{msg}");
    assert!(msg.contains("does not read the token `$`"), "{msg}");
    let src = "theorem c (p : Prop) (hp : p) : p := (id <| hp)\n";
    let Err((at, msg)) = first_command(src) else {
        panic!("`{src}` must not parse");
    };
    assert_eq!(at, src.find("<|").unwrap_or_default(), "{msg}");
    assert!(msg.contains("does not read the token `<|`"), "{msg}");
}
