//! Tests of the notation system: the reader (D4), the environment and its
//! scope model (D1), the core tables (D5) and expansion (D7).

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::ast_impl::{Located, SurfaceExpr};
use crate::lexer::Lexer;
use crate::parser_impl::Parser;
use crate::tokens::TokenKind;

fn read(text: &str) -> NotationDef {
    match read_command(text, Origin::Text) {
        Ok(ReadCommand::Notation(def)) => (*def).clone(),
        Err(e) => panic!("`{text}` must be read, got {e}"),
    }
}

fn term_precs(def: &NotationDef) -> Vec<u32> {
    def.items
        .iter()
        .filter_map(|i| match i {
            NotationItem::Term { prec, .. } => Some(*prec),
            NotationItem::Atom(_) => None,
        })
        .collect()
}

// ---------------------------------------------------------------- reader

#[test]
fn mixfix_commands_translate_as_lean_does() {
    let l = read("infixl:65 \" + \" => HAdd.hAdd");
    assert_eq!(
        (l.prec, l.lhs_prec, term_precs(&l)),
        (65, Some(65), vec![65, 66])
    );
    let n = read("infix:50 \" = \" => Eq");
    assert_eq!(
        (n.prec, n.lhs_prec, term_precs(&n)),
        (50, Some(51), vec![51, 51])
    );
    let r = read("infixr:80 \" ^ \" => HPow.hPow");
    assert_eq!(
        (r.prec, r.lhs_prec, term_precs(&r)),
        (80, Some(81), vec![81, 80])
    );
    let p = read("prefix:75 \"-\" => Neg.neg");
    assert_eq!((p.prec, p.lhs_prec, term_precs(&p)), (75, None, vec![75]));
    let q = read("postfix:max \"\u{207b}\u{b9}\" => Inv.inv");
    assert_eq!(
        (q.prec, q.lhs_prec, term_precs(&q)),
        (1024, Some(1024), vec![1024])
    );
    assert_eq!(l.expansion, Expansion::Apply("HAdd.hAdd".to_string()));
    assert_eq!(l.name, "term_+_");
    assert_eq!(p.name, "term-_");
}

#[test]
fn notation_defaults_follow_lean() {
    // first and last items atoms: atom-like, precedence max
    let norm = read("notation \"\u{2016}\" e \"\u{2016}\" => norm e");
    assert_eq!(norm.prec, prec::MAX);
    assert_eq!(term_precs(&norm), vec![0]);
    // otherwise lead
    let sum = read("notation \"\u{2211} \" x \", \" e => sum x e");
    assert_eq!(sum.prec, prec::LEAD);
    // a placeholder first: trailing, left precedence = its precedence
    let mem = read("notation:50 a:50 \" \u{2208} \" b:50 => Membership.mem b a");
    assert_eq!((mem.prec, mem.lhs_prec), (50, Some(50)));
    let plain = read("notation a \" \u{27f6} \" b => hom a b");
    assert_eq!((plain.prec, plain.lhs_prec), (prec::LEAD, Some(0)));
    assert_eq!(
        mem.expansion,
        Expansion::Term("Membership.mem b a".to_string())
    );
    assert_eq!(mem.name, "term_\u{2208}_");
}

#[test]
fn precedence_expressions_and_options() {
    let d = read(
        "notation:(max-1) (name := myNot) (priority := high+1) \"\u{ac}\u{ac}\" p:(lead+1) => p",
    );
    assert_eq!(d.prec, prec::MAX - 1);
    assert_eq!(d.name, "myNot");
    assert_eq!(d.priority, prio::HIGH + 1);
    assert_eq!(term_precs(&d), vec![prec::LEAD + 1]);
    for (text, p) in [
        ("arg", prec::ARG),
        ("min", prec::MIN),
        ("min1", prec::MIN1),
        ("42", 42),
    ] {
        assert_eq!(
            read(&format!("prefix:{text} \"\u{221a}\" => s")).prec,
            p,
            "{text}"
        );
    }
    let low = read("infix:50 (priority := low) \" <= \" => LE.le");
    assert_eq!(low.priority, prio::LOW);
    // Lean allows whitespace after the colon of a precedence (checked with
    // Lean v4.37.0-rc1; Mathlib/Tactic/Tauto.lean writes `infixl: 50`)
    let spaced = read("local infixl: 50 \" <;> \" => andThenOnSubgoals");
    assert_eq!(spaced.prec, 50);
    assert_eq!(term_precs(&spaced), vec![50, 51]);
    let items = read("notation: 50 a: 51 \" \u{229e} \" b: 51 => a");
    assert_eq!(items.prec, 50);
    assert_eq!(term_precs(&items), vec![51, 51]);
}

#[test]
fn unicode_atoms_have_both_spellings() {
    let d = read("infix:50 unicode(\" \u{2264} \", \" <= \") => LE.le");
    let Some(atom) = d.index_atom().cloned() else {
        panic!("no index atom")
    };
    assert_eq!(atom.texts, vec!["\u{2264}".to_string(), "<=".to_string()]);
    assert_eq!(atom.spelling, " \u{2264} ");
    assert!(atom.matches("\u{2264}"));
    let d = read("infixr:35 unicode(\" \u{2227} \", \" /\\\\ \", preserveForPP) => And");
    assert_eq!(
        d.index_atom().map(|a| a.texts.clone()),
        Some(vec!["\u{2227}".to_string(), "/\\".to_string()])
    );
}

#[test]
fn doc_attributes_and_scopes() {
    let d = read("/-- doc -/ @[inherit_doc HAdd.hAdd] scoped infixl:65 \" +' \" => f");
    assert_eq!(d.scope, NotationScope::Scoped(None));
    let d = read("scoped[Foo.Bar] notation \"\u{1d53c}\" => expect");
    assert_eq!(d.scope, NotationScope::Scoped(Some("Foo.Bar".to_string())));
    let d = read("scoped [Foo] notation \"\u{1d53c}\" => expect");
    assert_eq!(d.scope, NotationScope::Scoped(Some("Foo".to_string())));
    let d = read("local notation \"\u{1d7d9}\" => one");
    assert_eq!(d.scope, NotationScope::Local);
}

#[test]
fn unsupported_kinds_are_typed_errors() {
    for (text, kind) in [
        ("syntax:max \"\u{2191}\" term:max : term", "syntax"),
        ("macro \"x\" : term => `(1)", "macro"),
        ("elab \"x\" : term => pure default", "elab"),
        (
            "binder_predicate x \" > \" y:term => `($x > $y)",
            "binder_predicate",
        ),
        (
            "notation3 \"\u{2200}\u{1da0} \" (...) \", \" r:(scoped p => f p) => r",
            "notation3",
        ),
        ("macro_rules | `(x) => `(1)", "macro_rules"),
        ("@[simp] syntax \"y\" : term", "syntax"),
    ] {
        match read_command(text, Origin::Text) {
            Err(NotationError::Unsupported { kind: k, .. }) => assert_eq!(k, kind, "{text}"),
            other => panic!("`{text}` must be unsupported, got {other:?}"),
        }
    }
}

#[test]
fn malformed_commands_are_errors_not_panics() {
    for text in [
        "",
        "infixl \" + \" => f",
        "infixl:65 => f",
        "infixl:65 \" + \" \" - \" => f",
        "notation:65 a b => f",
        "notation a => f",
        "notation \"x\"",
        "notation \"x\" =>",
        "notation:foo \"x\" => y",
        "theorem foo : True := trivial",
        "notation \"unterminated => x",
        "scoped[ notation \"x\" => y",
    ] {
        assert!(
            read_command(text, Origin::Text).is_err(),
            "`{text}` must be rejected"
        );
    }
}

// ---------------------------------------------------------------- environment

fn env_with(cmds: &[&str]) -> SyntaxEnv {
    let mut env = SyntaxEnv::core();
    for c in cmds {
        if let Err(e) = env.add_command(c) {
            panic!("`{c}` must register: {e}");
        }
    }
    env
}

fn add(env: &mut SyntaxEnv, cmd: &str) {
    if let Err(e) = env.add_command(cmd) {
        panic!("`{cmd}` must register: {e}");
    }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

#[test]
fn registering_adds_tokens_and_table_entries() {
    let env = env_with(&[
        "infixl:65 \" +++ \" => f",
        "notation \"\u{27e6}\" a \"\u{27e7}\" => q a",
    ]);
    assert!(env.is_token("+++"));
    assert!(env.is_token("\u{27e6}") && env.is_token("\u{27e7}"));
    assert!(env.has_trailing("+++"));
    assert!(env.has_leading("\u{27e6}"));
    assert!(!env.has_leading("+++"));
    assert_eq!(env.longest_token(&chars("+++x")), Some(3));
    assert_eq!(env.longest_token(&chars("++x")), Some(2));
}

#[test]
fn pop_scope_restores_tokens_and_locals_exactly() {
    let mut env = SyntaxEnv::core();
    let before = env.tokens();
    env.push_scope();
    add(&mut env, "local infixl:65 \" +-+ \" => f");
    assert!(env.is_token("+-+") && env.has_trailing("+-+"));
    env.pop_scope();
    assert!(!env.is_token("+-+") && !env.has_trailing("+-+"));
    assert_eq!(env.tokens(), before);
    // a global notation declared inside a section survives its end
    env.push_scope();
    add(&mut env, "infixl:65 \" +*+ \" => f");
    env.pop_scope();
    assert!(env.is_token("+*+"));
}

#[test]
fn scoped_notations_follow_namespace_activation() {
    let mut env = SyntaxEnv::core();
    env.enter_namespace("A.B");
    add(&mut env, "scoped infixl:65 \" *** \" => f");
    assert!(env.is_token("***"));
    // `namespace A.B` is two scopes (Lean's `addScopes`): `end A.B` closes both.
    env.exit_scopes(2);
    assert!(!env.is_token("***"), "inactive after `end A.B`");
    env.enter_namespace("A");
    assert!(
        !env.is_token("***"),
        "`namespace A` does not activate `A.B`"
    );
    env.pop_scope();
    env.enter_namespace("A.B.C");
    assert!(
        env.is_token("***"),
        "`namespace A.B.C` activates every prefix"
    );
    env.exit_scopes(3);
    env.push_scope();
    env.activate("A.B");
    assert!(env.is_token("***"), "`open A.B`");
    env.pop_scope();
    assert!(!env.is_token("***"), "the `open` ends with its section");
}

#[test]
fn notations_declared_later_under_an_active_namespace_are_active() {
    let mut env = SyntaxEnv::core();
    env.push_scope();
    env.activate("N");
    env.enter_namespace("N");
    add(&mut env, "scoped infixl:65 \" &~& \" => f");
    env.pop_scope();
    assert!(
        env.is_token("&~&"),
        "still active: `open N` of the enclosing section"
    );
    env.pop_scope();
    assert!(!env.is_token("&~&"));
    // explicit `scoped[NS]` from anywhere
    add(&mut env, "scoped[M] infixl:65 \" &^& \" => f");
    assert!(!env.is_token("&^&"));
    env.activate("M");
    assert!(env.is_token("&^&"));
}

#[test]
fn scoped_outside_a_namespace_is_rejected() {
    let mut env = SyntaxEnv::core();
    assert!(env.add_command("scoped infixl:65 \" &|& \" => f").is_err());
}

#[test]
fn one_read_definition_registers_in_many_environments() {
    let cmd = match read_command("infixl:65 \" \u{229e} \" => f", Origin::Text) {
        Ok(c) => c,
        Err(e) => panic!("{e}"),
    };
    let base = SyntaxEnv::core();
    let mut defs = Vec::new();
    for _ in 0..3 {
        let mut env = base.clone();
        match env.register(&cmd) {
            Ok(def) => defs.push(def),
            Err(e) => panic!("{e}"),
        }
        assert!(env.is_token("\u{229e}"));
    }
    assert!(!base.is_token("\u{229e}"));
    assert!(defs
        .windows(2)
        .all(|w| std::sync::Arc::ptr_eq(&w[0], &w[1])));
}

#[test]
fn frozen_environment_keeps_everything() {
    let env = env_with(&["infixl:65 \" +++ \" => f"]).frozen();
    assert!(env.is_token("+++") && env.has_trailing("+++"));
    assert!(env.active_notations().iter().any(|d| d.name == "term_+++_"));
}

fn kinds(src: &str, env: &SyntaxEnv) -> Vec<TokenKind> {
    Lexer::with_env(src, env)
        .tokenize()
        .into_iter()
        .map(|t| t.kind)
        .collect()
}

#[test]
fn lexer_takes_the_longest_table_token() {
    let env = env_with(&["infixl:65 \" +++ \" => f"]);
    assert_eq!(
        kinds("a +++ b ++ c + d \u{2208} e", &env),
        vec![
            TokenKind::Ident("a".into()),
            TokenKind::Symbol("+++".into()),
            TokenKind::Ident("b".into()),
            TokenKind::Symbol("++".into()),
            TokenKind::Ident("c".into()),
            TokenKind::Plus,
            TokenKind::Ident("d".into()),
            TokenKind::Symbol("\u{2208}".into()),
            TokenKind::Ident("e".into()),
            TokenKind::Eof,
        ]
    );
    // without the notation `+++` is `++` then `+`
    let core = SyntaxEnv::core();
    assert_eq!(
        kinds("+++", &core),
        vec![
            TokenKind::Symbol("++".into()),
            TokenKind::Plus,
            TokenKind::Eof
        ]
    );
    // a character no token starts with is an error token
    assert!(matches!(
        kinds("a \u{229b} b", &core)[1],
        TokenKind::Error(_)
    ));
}

// ---------------------------------------------------------------- core tables

/// The core commands the reader does not read yet (file:line, kind). The
/// list can only shrink: a later stage that reads a kind removes its rows.
const CORE_SKIPPED: &[(&str, &str)] = &[
    ("Init/BinderPredicates.lean:27", "syntax"),
    ("Init/BinderPredicates.lean:35", "syntax"),
    ("Init/BinderPredicates.lean:40", "syntax"),
    ("Init/BinderPredicates.lean:55", "binder_predicate"),
    ("Init/BinderPredicates.lean:57", "binder_predicate"),
    ("Init/BinderPredicates.lean:59", "binder_predicate"),
    ("Init/BinderPredicates.lean:61", "binder_predicate"),
    ("Init/BinderPredicates.lean:63", "binder_predicate"),
    ("Init/BinderPredicates.lean:67", "binder_predicate"),
    ("Init/BinderPredicates.lean:71", "binder_predicate"),
    ("Init/BinderPredicates.lean:75", "binder_predicate"),
    ("Init/BinderPredicates.lean:79", "binder_predicate"),
    ("Init/BinderPredicates.lean:83", "binder_predicate"),
    ("Init/BinderPredicates.lean:87", "binder_predicate"),
    ("Init/Coe.lean:296", "syntax"),
    ("Init/Coe.lean:299", "syntax"),
    ("Init/Coe.lean:302", "syntax"),
    ("Init/Data/Array/Basic.lean:29", "syntax"),
    ("Init/Data/Array/Subarray.lean:404", "syntax"),
    ("Init/Data/Array/Subarray.lean:406", "syntax"),
    ("Init/Data/Array/Subarray.lean:408", "syntax"),
    ("Init/Data/BitVec/Basic.lean:177", "syntax"),
    ("Init/Data/BitVec/Basic.lean:191", "syntax"),
    ("Init/Data/Format/Macro.lean:16", "syntax"),
    ("Init/Data/List/Notation.lean:35", "syntax"),
    ("Init/Data/List/Notation.lean:45", "syntax"),
    ("Init/Data/Range/Basic.lean:69", "syntax"),
    ("Init/Data/Range/Basic.lean:70", "syntax"),
    ("Init/Data/Range/Basic.lean:71", "syntax"),
    ("Init/Data/Range/Basic.lean:72", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:152", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:154", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:156", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:161", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:166", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:168", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:170", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:175", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:180", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:185", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:187", "syntax"),
    ("Init/Data/Range/Polymorphic/PRange.lean:192", "syntax"),
    ("Init/Data/ToString/Macro.lean:14", "syntax"),
    ("Init/Data/Vector/Basic.lean:51", "syntax"),
    ("Init/GetElem.lean:80", "syntax"),
    ("Init/GetElem.lean:84", "syntax"),
    ("Init/GetElem.lean:116", "macro"),
    ("Init/GetElem.lean:122", "macro"),
    ("Init/MacroTrace.lean:20", "macro"),
    ("Init/Meta.lean:22", "macro"),
    ("Init/Meta.lean:30", "macro"),
    ("Init/Notation.lean:132", "macro"),
    ("Init/Notation.lean:270", "syntax"),
    ("Init/Notation.lean:430", "syntax"),
    ("Init/Notation.lean:431", "syntax"),
    ("Init/Notation.lean:432", "syntax"),
    ("Init/Notation.lean:433", "syntax"),
    ("Init/Notation.lean:434", "syntax"),
    ("Init/Notation.lean:470", "syntax"),
    ("Init/Notation.lean:485", "syntax"),
    ("Init/Notation.lean:507", "syntax"),
    ("Init/Notation.lean:515", "syntax"),
    ("Init/Notation.lean:528", "syntax"),
    ("Init/Notation.lean:552", "syntax"),
    ("Init/Notation.lean:564", "syntax"),
    ("Init/Notation.lean:583", "syntax"),
    ("Init/Notation.lean:596", "macro"),
    ("Init/Notation.lean:606", "syntax"),
    ("Init/Notation.lean:618", "syntax"),
    ("Init/Notation.lean:621", "syntax"),
    ("Init/Notation.lean:748", "syntax"),
    ("Init/NotationExtra.lean:89", "macro"),
    ("Init/NotationExtra.lean:90", "macro"),
    ("Init/NotationExtra.lean:91", "macro"),
    ("Init/NotationExtra.lean:92", "macro"),
    ("Init/NotationExtra.lean:93", "macro"),
    ("Init/NotationExtra.lean:94", "macro"),
    ("Init/NotationExtra.lean:139", "syntax"),
    ("Init/NotationExtra.lean:320", "macro"),
    ("Init/NotationExtra.lean:335", "syntax"),
    ("Init/System/IO.lean:1971", "syntax"),
    ("Init/Tactics.lean:1890", "macro"),
    ("Init/Tactics.lean:1897", "macro"),
    ("Init/Tactics.lean:2737", "syntax"),
    ("Init/Tactics.lean:2802", "syntax"),
    ("Init/Try.lean:90", "macro"),
    ("Lean/Data/Json/Elab.lean:58", "syntax"),
    ("Lean/Exception.lean:264", "syntax"),
    ("Lean/Exception.lean:272", "syntax"),
    ("Lean/Message.lean:856", "syntax"),
    ("Lean/Parser/Extra.lean:329", "syntax"),
];

#[test]
fn core_skip_list_is_pinned() {
    let actual: BTreeSet<(String, String)> = core_skipped()
        .iter()
        .map(|s| {
            let kind = match &s.error {
                NotationError::Unsupported { kind, .. } => kind.clone(),
                NotationError::Malformed { message } => format!("malformed: {message}"),
            };
            (s.at.clone(), kind)
        })
        .collect();
    let pinned: BTreeSet<(String, String)> = CORE_SKIPPED
        .iter()
        .map(|(a, k)| (a.to_string(), k.to_string()))
        .collect();
    let new: Vec<_> = actual.difference(&pinned).collect();
    let gone: Vec<_> = pinned.difference(&actual).collect();
    assert!(new.is_empty(), "core commands newly skipped: {new:?}");
    assert!(
        gone.is_empty(),
        "core commands read now, remove them from CORE_SKIPPED: {gone:?}"
    );
}

#[test]
fn core_registers_every_operator_notation() {
    let mut env = SyntaxEnv::core();
    let names: BTreeSet<String> = env
        .active_notations()
        .iter()
        .map(|d| d.name.clone())
        .collect();
    for name in [
        "term_+_",
        "term_\u{2227}_",
        "term_\u{2208}_",
        "term\u{ac}_",
        "term-_",
        "term_\u{207b}\u{b9}",
        "term{}",
        "term\u{2205}",
    ] {
        assert!(names.contains(name), "{name}");
    }
    // scoped core notations are stored but not active at the top level
    assert!(!env.is_token("\u{2291}"));
    env.activate("Lean.Order");
    assert!(env.is_token("\u{2291}"));
}

/// The term-level part of Lean's token table, with OxiLean's status.
const LEAN_TERM_TOKENS: &str = include_str!("lean_term_tokens.tsv");

#[test]
fn core_token_table_matches_lean_up_to_pinned_differences() {
    let ours: BTreeSet<String> = SyntaxEnv::core().tokens().into_iter().collect();
    let mut expected_same = BTreeSet::new();
    let mut expected_missing = BTreeMap::new();
    let mut expected_extra = BTreeMap::new();
    for line in LEAN_TERM_TOKENS.lines() {
        // comment lines start with `# ` (the token `#` itself is a row)
        if line.starts_with("# ") || line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(3, '\t').collect();
        let [token, _sources, status] = cols.as_slice() else {
            panic!("malformed line: {line}");
        };
        if *status == "same" {
            expected_same.insert(token.to_string());
        } else if let Some(reason) = status.strip_prefix("missing: ") {
            expected_missing.insert(token.to_string(), reason.to_string());
        } else if let Some(reason) = status.strip_prefix("extra: ") {
            expected_extra.insert(token.to_string(), reason.to_string());
        } else {
            panic!("unknown status: {line}");
        }
    }
    for t in &expected_same {
        assert!(
            ours.contains(t),
            "Lean token `{t}` is no longer in OxiLean's table"
        );
    }
    for t in expected_missing.keys() {
        assert!(
            !ours.contains(t),
            "`{t}` is now in the table: mark it `same` in lean_term_tokens.tsv"
        );
    }
    for t in &ours {
        assert!(
            expected_same.contains(t) || expected_extra.contains_key(t),
            "OxiLean token `{t}` is neither a Lean term token nor a pinned extra"
        );
    }
    for t in expected_extra.keys() {
        assert!(ours.contains(t), "pinned extra `{t}` is gone");
    }
}

#[test]
fn legacy_heads_name_registered_core_notations() {
    let env = SyntaxEnv::core();
    let defs = env.active_notations();
    for (name, head) in LEGACY_HEADS {
        let Some(def) = defs.iter().find(|d| d.name == *name) else {
            panic!("{name} is not a core notation")
        };
        assert_eq!(def.shape, TreeShape::Legacy((*head).to_string()), "{name}");
    }
}

// ---------------------------------------------------------------- expansion

fn parse_in(env: &SyntaxEnv, src: &str) -> Located<SurfaceExpr> {
    let tokens = Lexer::with_env(src, env).tokenize();
    let mut parser = Parser::with_env(tokens, env);
    match parser.parse_expr() {
        Ok(e) if parser.is_eof() => e,
        Ok(_) => panic!("`{src}` not consumed"),
        Err(e) => panic!("`{src}`: {e}"),
    }
}

fn expand_of(env: &SyntaxEnv, src: &str) -> Result<Located<SurfaceExpr>, String> {
    let e = parse_in(env, src);
    match &e.value {
        SurfaceExpr::Notation(app) => app.expand(),
        other => panic!("`{src}` is not a notation node: {other:?}"),
    }
}

#[test]
fn expansion_substitutes_arguments() {
    let env = SyntaxEnv::core();
    let Ok(expanded) = expand_of(&env, "a \u{2208} s") else {
        panic!("no expansion")
    };
    assert_eq!(
        expanded.value.to_string(),
        parse_in(&env, "Membership.mem s a").value.to_string()
    );
    let Ok(expanded) = expand_of(&env, "a ++ b") else {
        panic!("no expansion")
    };
    assert_eq!(
        expanded.value.to_string(),
        parse_in(&env, "HAppend.hAppend a b").value.to_string()
    );
}

#[test]
fn expansion_renames_binders_bound_by_placeholders() {
    let env = env_with(&["notation \"\u{2200}\u{2200} \" x \", \" p => All (fun x => p)"]);
    let Ok(expanded) = expand_of(&env, "\u{2200}\u{2200} y, y = y") else {
        panic!("no expansion")
    };
    assert_eq!(
        expanded.value.to_string(),
        parse_in(&env, "All (fun y => y = y)").value.to_string()
    );
}

#[test]
fn an_unusable_expansion_is_an_error() {
    let env = env_with(&["notation \"\u{2989}\" a \"\u{298a}\" => (a \u{229b} a)"]);
    assert!(expand_of(&env, "\u{2989}x\u{298a}").is_err());
}

#[test]
fn legacy_operators_keep_their_tree_shape() {
    let env = SyntaxEnv::core();
    let e = parse_in(&env, "a + b");
    let SurfaceExpr::App(f, b) = &e.value else {
        panic!("{:?}", e.value)
    };
    let SurfaceExpr::App(head, a) = &f.value else {
        panic!("{:?}", f.value)
    };
    assert_eq!(head.value, SurfaceExpr::Var("+".into()));
    assert_eq!(a.value, SurfaceExpr::Var("a".into()));
    assert_eq!(b.value, SurfaceExpr::Var("b".into()));
    let e = parse_in(&env, "\u{ac} p");
    let SurfaceExpr::App(head, _) = &e.value else {
        panic!("{:?}", e.value)
    };
    assert_eq!(head.value, SurfaceExpr::Var("Not".into()));
    let e = parse_in(&env, "a <= b");
    let SurfaceExpr::App(f, _) = &e.value else {
        panic!("{:?}", e.value)
    };
    let SurfaceExpr::App(head, _) = &f.value else {
        panic!("{:?}", f.value)
    };
    assert_eq!(head.value, SurfaceExpr::Var("Le".into()));
}

#[test]
fn ambiguous_notations_are_counted() {
    let env = env_with(&[
        "infixl:65 \" \u{22b9} \" => f",
        "infixr:65 \" \u{22b9} \" => g",
    ]);
    let tokens = Lexer::with_env("a \u{22b9} b", &env).tokenize();
    let mut parser = Parser::with_env(tokens, &env);
    assert!(parser.parse_expr().is_ok());
    assert_eq!(parser.ambiguity_count(), 1);
    assert_eq!(
        parser.ambiguities(),
        &[crate::parser_impl::Ambiguity {
            offset: 2,
            chosen: "term_\u{22b9}_ => f (text)".to_string(),
            tied: vec!["term_\u{22b9}_ => g (text)".to_string()],
        }]
    );
    let tokens = Lexer::with_env("a + b", &env).tokenize();
    let mut parser = Parser::with_env(tokens, &env);
    assert!(parser.parse_expr().is_ok());
    assert_eq!(parser.ambiguity_count(), 0);
}

/// Lean excludes `λ` from identifiers (`isLetterLike`) and reads it as the
/// token of `fun`.
#[test]
fn lambda_is_the_fun_token() {
    let env = SyntaxEnv::core();
    assert!(env.is_token("\u{3bb}"));
    assert_eq!(kinds("\u{3bb} x", &env)[0], TokenKind::Fun);
    let e = parse_in(&env, "\u{3bb} x => x");
    assert!(matches!(e.value, SurfaceExpr::Lam(..)), "{:?}", e.value);
}

// ---------------------------------------------------------------- printing

/// Print-then-parse gives the same tree, in the environment the term was
/// parsed in.
fn assert_round_trip(env: &SyntaxEnv, src: &str) {
    let first = parse_in(env, src);
    let printed = crate::prettyprint::print_expr(&first.value);
    let second = parse_in(env, &printed);
    assert_eq!(
        crate::prettyprint::print_expr(&second.value),
        printed,
        "`{src}` printed as `{printed}`"
    );
    assert_eq!(
        strip_spans(&first.value),
        strip_spans(&second.value),
        "`{src}` printed as `{printed}` parses back differently"
    );
}

/// The tree with every span and notation reference rendered away: the
/// debug form of the printed structure.
fn strip_spans(e: &SurfaceExpr) -> String {
    match e {
        SurfaceExpr::Notation(app) => {
            let args: Vec<String> = app.args.iter().map(|a| strip_spans(&a.value)).collect();
            format!("{}[{}]", app.def.0.name, args.join(", "))
        }
        SurfaceExpr::App(f, a) => format!("({} {})", strip_spans(&f.value), strip_spans(&a.value)),
        other => crate::prettyprint::print_expr(other),
    }
}

#[test]
fn notations_print_and_parse_back() {
    let env = env_with(&[
        "infixl:65 \" +++ \" => f",
        "infixr:67 \" \u{2a2f} \" => g",
        "notation \"\u{2016}\" e \"\u{2016}\" => norm e",
        "prefix:max \"\u{221a}\" => sqrt",
        "postfix:max \"\u{2020}\" => dagger",
        "notation:50 a:50 \" \u{2291}\u{2291} \" b:51 => le2 a b",
    ]);
    for src in [
        "a \u{2208} s",
        "a ++ b",
        "x\u{207b}\u{b9}",
        "a +++ b +++ c",
        "a +++ (b +++ c)",
        "a \u{2a2f} b \u{2a2f} c",
        "(a \u{2a2f} b) \u{2a2f} c",
        "\u{2016}a \u{2208} s\u{2016} ++ b",
        "\u{221a}x + \u{221a}(y + z)",
        "x\u{2020} * y\u{2020}",
        "f (a +++ b) c",
        "a \u{2291}\u{2291} b \u{2291}\u{2291} c",
        "\u{2016}\u{2016}x\u{2016} +++ \u{221a}y\u{2016}",
        "a + b * c - d",
        "(a + b) * c",
        "\u{ac}a = b \u{2227} c \u{2228} d \u{2192} e",
        "-x ^ 2",
        "(-x) ^ 2",
    ] {
        assert_round_trip(&env, src);
    }
}

#[test]
fn atoms_lean_rejects_are_rejected() {
    // Lean's `isValidAtom` (W6a review minor): "invalid atom" for each.
    for atom in [
        "0x",
        "1st",
        "'q'",
        "a b",
        "\u{ab}x\u{bb}",
        "`foo",
        "`",
        "\"q",
    ] {
        let cmd = format!("notation {:?} => zx", atom);
        let mut env = SyntaxEnv::core();
        assert!(env.add_command(&cmd).is_err(), "accepted the atom {atom:?}");
    }
    // Still valid: `''`, a backquote before a symbol, a padded atom.
    for atom in ["''q", "`(", " \u{229e} "] {
        let cmd = format!("notation {:?} x => zx x", atom);
        let mut env = SyntaxEnv::core();
        assert!(env.add_command(&cmd).is_ok(), "rejected the atom {atom:?}");
    }
}

#[test]
fn notation_options_come_name_first_and_once() {
    let mut env = SyntaxEnv::core();
    assert!(env
        .add_command(
            "notation (name := foo1) (priority := high) \"\u{2997}\" x \"\u{2998}\" => g x"
        )
        .is_ok());
    let mut env = SyntaxEnv::core();
    assert!(env
        .add_command(
            "notation (priority := high) (name := foo1) \"\u{2997}\" x \"\u{2998}\" => g x"
        )
        .is_err());
    let mut env = SyntaxEnv::core();
    assert!(env
        .add_command("notation (name := a) (name := b) \"\u{2997}\" x \"\u{2998}\" => g x")
        .is_err());
}
