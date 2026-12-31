//! What the kernel computes on literals in the environment a user's file is elaborated in
//! (`src/frontend/prelude_core.rs`): the prelude takes `String` and its operations out of the
//! kernel's builtins and has the kernel declare them again as opaque constants, and the two that
//! are left are computed as they were.

use oxilean_elab::frontend::prelude_environment;
use oxilean_kernel::{
    check_declaration, init_builtin_env, is_nat_op, is_string_op, BinderInfo, Declaration,
    Environment, Expr, Level, Literal, Name, Node, ReducibilityHint, TypeChecker,
};
use std::collections::BTreeSet;

fn prelude() -> Environment {
    prelude_environment().unwrap_or_else(|e| panic!("the prelude does not build: {e}"))
}

fn c(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}

fn app<const N: usize>(f: Expr, args: [Expr; N]) -> Expr {
    args.into_iter()
        .fold(f, |f, a| Expr::App(Node::new(f), Node::new(a)))
}

fn number(n: u64) -> Expr {
    Expr::Lit(Literal::nat(n))
}

fn string(s: &str) -> Expr {
    Expr::Lit(Literal::Str(s.to_string()))
}

fn length(s: &str) -> Expr {
    app(c("String.length"), [string(s)])
}

fn append(a: &str, b: &str) -> Expr {
    app(c("String.append"), [string(a), string(b)])
}

fn of_chars(name: &str) -> Expr {
    app(
        Expr::Const(Name::str(name), vec![Level::zero()]),
        [c("Char")],
    )
}

/// Whether the kernel accepts `theorem t : @Eq ty a b := @Eq.refl ty b`.
fn accepts(env: &Environment, ty: &str, a: Expr, b: Expr) -> bool {
    let eq = |name: &str| Expr::Const(Name::str(name), vec![Level::succ(Level::zero())]);
    let theorem = Declaration::Theorem {
        name: Name::str("t"),
        univ_params: vec![],
        ty: app(eq("Eq"), [c(ty), a, b.clone()]),
        val: app(eq("Eq.refl"), [c(ty), b]),
    };
    check_declaration(&mut env.clone(), theorem).is_ok()
}

#[test]
fn true_equations_of_strings_are_accepted() {
    let env = prelude();
    for (s, n) in [("", 0), ("ab", 2), ("é", 1), ("日本", 2), ("😀x", 2)] {
        assert!(accepts(&env, "Nat", length(s), number(n)), "{s:?}");
    }
    for (a, b, both) in [("", "", ""), ("a", "b", "ab"), ("日", "本", "日本")] {
        assert!(
            accepts(&env, "String", append(a, b), string(both)),
            "{a:?} {b:?}"
        );
    }
}

#[test]
fn wrong_equations_of_strings_are_refused() {
    let env = prelude();
    // The last three are the numbers of bytes.
    for (s, n) in [("", 1), ("ab", 3), ("é", 2), ("日本", 6), ("😀x", 5)] {
        assert!(!accepts(&env, "Nat", length(s), number(n)), "{s:?}");
    }
    for (a, b, wrong) in [("", "", "a"), ("a", "b", "ba"), ("日", "本", "日")] {
        assert!(
            !accepts(&env, "String", append(a, b), string(wrong)),
            "{a:?} {b:?}"
        );
    }
    assert!(!accepts(&env, "String", string("a"), string("b")));
}

/// A literal is no application of `String.mk`, which is an opaque constant here, nor of a
/// `String.ofList` that the file declares: with this one every string would be `"x"`.
#[test]
fn a_string_literal_is_not_written_out() {
    let mut env = prelude();
    let empty = || app(c("String.mk"), [of_chars("List.nil")]);
    assert!(!accepts(&env, "String", string(""), empty()));
    assert!(!accepts(&env, "String", empty(), string("")));

    let chars = of_chars("List");
    let made = Declaration::Definition {
        name: Name::str("String.ofList"),
        univ_params: vec![],
        ty: Expr::Pi(
            BinderInfo::Default,
            Name::str("data"),
            Node::new(chars.clone()),
            Node::new(c("String")),
        ),
        val: Expr::Lam(
            BinderInfo::Default,
            Name::str("data"),
            Node::new(chars),
            Node::new(string("x")),
        ),
        hint: ReducibilityHint::Regular(1),
    };
    check_declaration(&mut env, made).unwrap_or_else(|e| panic!("{e}"));
    assert!(!accepts(&env, "String", string("ab"), string("x")));
    assert!(!accepts(&env, "Nat", length("ab"), number(1)));
}

/// Every operation the kernel computes in its builtin environment is computed in the prelude, with
/// the same result, but for those the prelude does not have.
#[test]
fn the_prelude_computes_what_the_builtins_compute() {
    let mut builtins = Environment::new();
    init_builtin_env(&mut builtins).unwrap_or_else(|e| panic!("{e}"));
    let prelude = prelude();
    let operations: BTreeSet<String> = builtins
        .constant_infos()
        .map(|(name, _)| name)
        .filter(|name| is_nat_op(name) || is_string_op(name))
        .map(ToString::to_string)
        .chain([String::from("Nat.succ")])
        .collect();
    let arguments: Vec<Expr> = [
        number(0),
        number(2),
        number(13),
        c("Nat.zero"),
        string(""),
        string("a日"),
    ]
    .into();
    let mut computed = BTreeSet::new();
    for operation in &operations {
        let mut terms: Vec<Expr> = Vec::new();
        for a in &arguments {
            terms.push(app(c(operation), [a.clone()]));
            terms.extend(
                arguments
                    .iter()
                    .map(|b| app(c(operation), [a.clone(), b.clone()])),
            );
        }
        for term in terms {
            let here = TypeChecker::new(&builtins).whnf(&term);
            if here == term {
                continue;
            }
            if prelude.contains(&Name::str(operation)) {
                assert_eq!(TypeChecker::new(&prelude).whnf(&term), here, "{term:?}");
            }
            computed.insert(operation.clone());
        }
    }
    assert_eq!(computed, operations, "what the builtins compute");
    let gone: Vec<&String> = operations
        .iter()
        .filter(|name| !prelude.contains(&Name::str(name.as_str())))
        .collect();
    assert_eq!(gone, ["String.beq"]);
}
