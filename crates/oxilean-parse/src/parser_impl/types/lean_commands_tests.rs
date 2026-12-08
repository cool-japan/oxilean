//! Tests of `lean_commands`: the table is what Lean's grammar dump says, a command word ends the
//! term before it, a command OxiLean does not read is one named error over the whole command,
//! and the commands `variable`, `attribute`, `universe`, `include` and `omit` read what Lean's
//! grammar reads (real Lean v4.37.0-rc1: `tui-r3-parse2-work/probe/*.lean`).

use super::lean_commands::{command_words, CommandWord};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// The command words derived from the grammar dump the way
/// `tui-r3-parse2-work/scripts/gen_commands.py` derives them.
fn derived_command_words() -> BTreeMap<String, CommandWord> {
    const DECL_KEYWORDS: &[&str] = &[
        "abbrev",
        "axiom",
        "class",
        "coinductive",
        "def",
        "example",
        "inductive",
        "instance",
        "opaque",
        "structure",
        "theorem",
    ];
    let is_word = |t: &str| {
        let mut chars = t.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '!' | '?' | '%'))
    };
    let mut decls: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in oxilean_syntax::grammar::embedded::CORE_JSONL.lines() {
        let Ok(rec) = serde_json::from_str::<serde_json::Value>(line) else {
            panic!("malformed record: {line}");
        };
        if rec["type"] != "parser"
            || rec["cat"] != "command"
            || rec["leading"] != true
            || rec["first_tokens"]["k"] != "tokens"
        {
            continue;
        }
        let module = rec["module"].as_str().unwrap_or("");
        let origin = rec["origin"].as_str().unwrap_or("");
        if !(origin == "builtin" || (origin == "descr" && module.starts_with("Init"))) {
            continue;
        }
        let decl = rec["decl"].as_str().unwrap_or("").to_string();
        let Some(toks) = rec["first_tokens"]["toks"].as_array() else {
            continue;
        };
        for tok in toks
            .iter()
            .filter_map(|t| t.as_str())
            .filter(|t| is_word(t))
        {
            decls
                .entry(tok.to_string())
                .or_default()
                .insert(decl.clone());
        }
    }
    decls
        .into_iter()
        .map(|(tok, ds)| {
            let prefix = !DECL_KEYWORDS.contains(&tok.as_str())
                && ds.contains("Lean.Parser.Command.declaration");
            let kind = if prefix {
                CommandWord::Prefix
            } else {
                CommandWord::Command
            };
            (tok, kind)
        })
        .collect()
}

#[test]
fn the_command_table_is_leans_grammar() {
    let derived = derived_command_words();
    let ours: BTreeMap<String, CommandWord> = command_words()
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    assert_eq!(ours, derived);
    for word in [
        "mutual",
        "deriving",
        "universe",
        "include",
        "omit",
        "macro_rules",
    ] {
        assert_eq!(ours.get(word), Some(&CommandWord::Command), "{word}");
    }
    for word in ["private", "noncomputable", "local", "scoped"] {
        assert_eq!(ours.get(word), Some(&CommandWord::Prefix), "{word}");
    }
    // Lake's commands need `import Lake`: in a file without imports they are identifiers.
    for word in ["target", "package", "require", "script"] {
        assert!(!ours.contains_key(word), "{word}");
    }
}

/// Each command of `src` in order: `Ok(name or kind)` or `Err((line, message))`.
fn commands(src: &str) -> Vec<Result<String, (usize, String)>> {
    let mut parser = Parser::from_source(src);
    let mut out = Vec::new();
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(decl) => out.push(Ok(decl.value.name().map(str::to_string).unwrap_or_else(
                || format!("{:?}", crate::incremental::DeclKind::of(&decl.value)),
            ))),
            Err(e) => {
                out.push(Err((e.span.line, e.to_string())));
                parser.advance();
            }
        }
    }
    out
}

fn ok(name: &str) -> Result<String, (usize, String)> {
    Ok(name.to_string())
}

fn unread(line: usize, cmd: &str) -> Result<String, (usize, String)> {
    Err((
        line,
        format!(
            "parse error at line {line}, column 1: OxiLean's parser does not read the command `{cmd}` yet"
        ),
    ))
}

/// A command word on the next line ends the body of the declaration before it, and the
/// command OxiLean does not read is one error over the whole command (`mutual` up to its `end`).
#[test]
fn a_command_word_ends_the_term_before_it() {
    let src = "theorem before (p : Prop) (hp : p) : p := hp\n\nmutual\n  def ping : Nat \u{2192} Nat\n    | 0 => 0\n    | n + 1 => pong n\n  def pong : Nat \u{2192} Nat\n    | 0 => 1\n    | n + 1 => ping n\nend\n\ntheorem after (p : Prop) (hp : p) : p := hp\n";
    assert_eq!(
        commands(src),
        vec![ok("before"), unread(3, "mutual"), ok("after")]
    );
    let src = "theorem one (p : Prop) (hp : p) : p := hp\nderiving instance Repr for Nat\ntheorem two (p : Prop) (hp : p) : p := hp\n";
    assert_eq!(
        commands(src),
        vec![ok("one"), unread(2, "deriving instance"), ok("two")]
    );
    for (cmd, text) in [
        ("macro_rules", "macro_rules\n  | `(myzero) => `(0)\n"),
        ("syntax", "syntax \"myzero\" : term\n"),
        ("set_option", "set_option autoImplicit false\n"),
        (
            "local macro_rules",
            "local macro_rules\n  | `(myzero) => `(0)\n",
        ),
    ] {
        let src =
            format!("def k (n : Nat) : Nat := n\n{text}theorem t (p : Prop) (hp : p) : p := hp\n");
        assert_eq!(
            commands(&src),
            vec![ok("k"), unread(2, cmd), ok("t")],
            "{src}"
        );
    }
}

/// `prefix.foo` is one identifier for Lean's tokenizer, not the keyword `prefix`.
#[test]
fn a_dotted_name_starting_with_a_command_word_is_an_argument() {
    let src = "def f (g : Nat \u{2192} Nat) (x : Nat) : Nat := g prefix.foo\n";
    assert_eq!(commands(src), vec![ok("f")]);
}

/// `variable` reads bracketed binders only, each past the command's column (Lean's
/// `many1 (ppSpace >> checkColGt >> Term.bracketedBinder)`).
#[test]
fn variable_takes_bracketed_binders_only() {
    for next in [
        "example (hp : p) : p := hp",
        "noncomputable def pick : Nat := 0",
        "private theorem t (hp : p) : p := hp",
        "abbrev MyNat := Nat",
        "infixl:65 \" +++ \" => Nat.add",
        "universe u",
        "set_option pp.all true in\ntheorem t (hp : p) : p := hp",
    ] {
        let src =
            format!("variable (p q : Prop) {{\u{03b1} : Type}} [Inhabited \u{03b1}]\n{next}\n");
        let out = commands(&src);
        assert_eq!(out.first(), Some(&ok("Variable")), "{src}");
        assert!(out.iter().all(Result::is_ok), "{src}: {out:?}");
        assert_eq!(out.len(), 2, "{src}: {out:?}");
    }
    let mut parser =
        Parser::from_source("variable (p q : Prop) {\u{03b1} : Type} [Inhabited \u{03b1}]\n");
    match parser.parse_decl().map(|d| d.value) {
        Ok(Decl::Variable { binders }) => assert_eq!(binders.len(), 4),
        other => panic!("{other:?}"),
    }
    assert!(Parser::from_source("variable x\n").parse_decl().is_err());
}

/// `attribute [simp] a b` names declarations; it declares none.
#[test]
fn the_attribute_command_names_declarations() {
    let mut parser = Parser::from_source(
        "attribute [local simp, -reducible] t1 Q.t2\n  t3\ntheorem t4 : True := trivial\n",
    );
    match parser.parse_decl().map(|d| d.value) {
        Ok(Decl::AttributeCommand { attrs, names }) => {
            assert_eq!(attrs, vec!["simp".to_string(), "-reducible".to_string()]);
            let names: Vec<&str> = names.iter().map(|n| n.value.as_str()).collect();
            assert_eq!(names, vec!["t1", "Q.t2", "t3"]);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        parser.parse_decl().map(|d| d.value),
        Ok(Decl::Theorem { .. })
    ));
    assert!(
        Parser::from_source("attribute [simp]\ntheorem t : True := trivial\n")
            .parse_decl()
            .is_err()
    );
}

/// `universe u v`, `include h`, `omit h [inst]` with their names past the command's column.
#[test]
fn universe_include_and_omit() {
    let mut parser = Parser::from_source(
        "universe u v\ninclude h\nomit h [Inhabited \u{03b1}] [i : Repr \u{03b1}]\nexample : True := trivial\n",
    );
    match parser.parse_decl().map(|d| d.value) {
        Ok(Decl::Universe { names }) => assert_eq!(names, vec!["u", "v"]),
        other => panic!("{other:?}"),
    }
    match parser.parse_decl().map(|d| d.value) {
        Ok(Decl::Include { omit, targets }) => {
            assert!(!omit);
            assert_eq!(targets.len(), 1);
        }
        other => panic!("{other:?}"),
    }
    match parser.parse_decl().map(|d| d.value) {
        Ok(Decl::Include { omit, targets }) => {
            assert!(omit);
            let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
            assert_eq!(names, vec!["h", "_", "i"]);
        }
        other => panic!("{other:?}"),
    }
    assert!(parser.parse_decl().is_ok());
}

/// With flat scopes, `namespace` / `section` / `end` are commands of their own: a command that
/// does not parse inside a scope leaves the commands around it in the scope, and a scope left
/// open at the end of the file is no error (Lean: "the `end` can be omitted").
#[test]
fn flat_scopes_keep_the_commands_around_an_error() {
    let src = "namespace N\n\nvariable {\u{03b1} : Type}\n\ntheorem a (x : \u{03b1}) : x = x := rfl\n\ndef bad : Nat :=\n  (1 +\n  2\n\ntheorem b (x : \u{03b1}) : x = x := rfl\n\nend N\n\nsection\ntheorem c : True := trivial\n";
    let mut parser = Parser::from_source(src);
    parser.set_flat_scopes(true);
    let mut out = Vec::new();
    while !parser.is_eof() {
        match parser.parse_command() {
            Ok(ParsedCommand::Scope(ev, _)) => out.push(format!("{ev:?}")),
            Ok(ParsedCommand::Decl(d)) => out.push(
                d.value
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{:?}", crate::incremental::DeclKind::of(&d.value))),
            ),
            Err(e) => {
                out.push(format!("error at line {}", e.span.line));
                parser.advance();
            }
        }
    }
    assert_eq!(
        out,
        vec![
            "Open { namespace: true, headers: [\"N\"] }",
            "Variable",
            "a",
            "error at line 9",
            "b",
            "Close { count: 1 }",
            "Open { namespace: false, headers: [\"\"] }",
            "c",
        ]
    );
}
