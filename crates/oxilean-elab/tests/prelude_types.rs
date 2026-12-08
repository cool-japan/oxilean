//! The prelude oracle (section 2.7 of the design, widened by R4-S1 of round 3;
//! `src/verdict/prelude_types.rs`): EVERY constant of the environment a user's file is
//! elaborated in states what real Lean v4.37.0-rc1's constant of the same name states.
//!
//! - Gate 1: every constant has a type the kernel accepts as a type. No exception.
//! - Gate 2: every constant is in the dump of real Lean (`data/prelude_types.txt`, written by
//!   `data/prelude_types.lean`) with Lean's kind, Lean's type and, for a definition, Lean's
//!   value, but for the kind differences that keep Lean's statement (`KindRule`) and the pinned
//!   `KIND_DIFFERS` (types equal, with a reason). A constant Lean does not have, another type
//!   or another value fails, and no pin can keep it: it leaves the prelude or is corrected
//!   (`src/frontend/prelude_core.rs`).
//! - Planted faults: the comparison finds a wrong statement (the old `Classical.choice` and
//!   `propext`), a constant Lean does not have (the old `true`), another value and another
//!   kind.
//!
//! To refresh the dump after the prelude changed: the test `names_of_the_dump_are_current`
//! writes the name list it expects to `<temp_dir>/oxilean_prelude_type_names.txt` when it
//! fails; paste it into `data/prelude_types.lean` (the `names` string) and run that file through
//! `~/work/oxilean-corpus/bin/lean-guarded.sh` (toolchain only), with its output below the two
//! comment lines of `data/prelude_types.txt`.

use oxilean_elab::frontend::prelude_core::RETRACTED;
use oxilean_elab::frontend::prelude_environment;
use oxilean_elab::verdict::prelude_types::{
    compare, compare_with, constant_names, ill_typed_prelude_constants, lean_decls, LeanDecl,
    Outcome, KIND_DIFFERS, VERIFIED_PRELUDE_TYPES,
};
use oxilean_kernel::{BinderInfo, Declaration, Environment, Expr, Level, Name, Node};
use std::collections::BTreeSet;

fn env() -> Environment {
    match prelude_environment() {
        Ok(env) => env,
        Err(e) => panic!("the prelude does not build: {e}"),
    }
}

#[test]
fn gate_1_every_prelude_type_is_a_type() {
    let bad = ill_typed_prelude_constants(&env());
    assert!(
        bad.is_empty(),
        "{} prelude constants have a type the kernel does not accept as a type:\n{}",
        bad.len(),
        bad.iter()
            .map(|(n, e)| format!("{n}: {e:?}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn names_of_the_dump_are_current() {
    let expected = constant_names(&env());
    let dumped: Vec<String> = lean_decls().keys().cloned().collect();
    if expected != dumped {
        let path = std::env::temp_dir().join("oxilean_prelude_type_names.txt");
        let _ = std::fs::write(&path, expected.join("\n") + "\n");
        let want: BTreeSet<&String> = expected.iter().collect();
        let have: BTreeSet<&String> = dumped.iter().collect();
        panic!(
            "the dump of real Lean is stale: {} names missing from it ({:?}…), {} names it has that \
             the prelude has not ({:?}…); the expected list is in {}",
            want.difference(&have).count(),
            want.difference(&have).take(5).collect::<Vec<_>>(),
            have.difference(&want).count(),
            have.difference(&want).take(5).collect::<Vec<_>>(),
            path.display()
        );
    }
}

#[test]
fn gate_2_every_constant_states_lean_s_statement() {
    let outcome = compare(&env());
    let wrong: Vec<String> = outcome
        .iter()
        .filter(|(_, o)| !o.is_lean_s())
        .map(|(n, o)| match o {
            Outcome::Differs(what, ours, lean) => {
                format!("{n}: {what}\n  oxilean {ours}\n  lean    {lean}")
            }
            other => format!("{n}: {other:?}"),
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} constants of the prelude do not state Lean's statement:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    for (name, reason) in KIND_DIFFERS {
        assert!(!reason.trim().is_empty(), "{name}: a pin needs its reason");
        assert_eq!(
            outcome.get(*name),
            Some(&Outcome::Pinned),
            "{name} is pinned in KIND_DIFFERS but its kind is Lean's or the constant is gone"
        );
    }
}

#[test]
fn every_constant_is_verified() {
    let all: BTreeSet<String> = constant_names(&env()).into_iter().collect();
    assert_eq!(*VERIFIED_PRELUDE_TYPES, all);
}

#[test]
fn retracted_builtins_are_gone_or_restated() {
    let env = env();
    let outcome = compare(&env);
    for (name, reason) in RETRACTED {
        assert!(
            !reason.trim().is_empty(),
            "{name}: a retraction needs its reason"
        );
        if let Some(o) = outcome.get(*name) {
            assert!(
                o.is_lean_s(),
                "{name} was re-added with a statement that is not Lean's"
            );
        }
    }
    for gone in [
        "true",
        "false",
        "unit",
        "DecidableEq.decide",
        "String.beq",
        "Unit.rec",
        "String.rec",
    ] {
        assert!(
            !env.contains(&Name::str(gone)),
            "{gone} is still in the prelude"
        );
    }
    // The std helpers' lemmas are stated in OxiLean's terms, not Lean's: none is in the prelude.
    for helper in ["Int.add_comm", "eq_true_intro", "int_le_of_le", "eq_of_heq"] {
        assert!(
            !env.contains(&Name::str(helper)),
            "{helper} is in the prelude"
        );
    }
}

fn c(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}

fn pi(bi: BinderInfo, name: &str, dom: Expr, body: Expr) -> Expr {
    Expr::Pi(bi, Name::str(name), Node::new(dom), Node::new(body))
}

/// Replaces the axiom `name` of the prelude by an axiom of type `ty`.
fn planted(name: &str, params: &[&str], ty: Expr) -> Environment {
    let mut env = env();
    if let Err(e) = env.retract(&[Name::str(name)]) {
        panic!("{name}: {e}");
    }
    if let Err(e) = oxilean_kernel::check_declaration(
        &mut env,
        Declaration::Axiom {
            name: Name::str(name),
            univ_params: params.iter().map(|p| Name::str(*p)).collect(),
            ty,
        },
    ) {
        panic!("{name}: {e}");
    }
    env
}

fn assert_differs(env: &Environment, name: &str, what: &str) {
    match compare(env).get(name) {
        Some(Outcome::Differs(w, _, _)) if w.starts_with(what) => {}
        other => panic!("planted fault on {name} not found: {other:?}"),
    }
}

#[test]
fn planted_old_classical_choice_is_found() {
    // The old builtin: `Classical.choice.{u} : {α : Sort u} → Prop → α`.
    let ty = pi(
        BinderInfo::Implicit,
        "α",
        Expr::Sort(Level::param(Name::str("u"))),
        pi(
            BinderInfo::Default,
            "_",
            Expr::Sort(Level::zero()),
            Expr::BVar(1),
        ),
    );
    assert_differs(
        &planted("Classical.choice", &["u"], ty),
        "Classical.choice",
        "type",
    );
}

#[test]
fn planted_old_propext_is_found() {
    // The old builtin: `propext : {a b : Prop} → Prop`.
    let prop = Expr::Sort(Level::zero());
    let ty = pi(
        BinderInfo::Implicit,
        "a",
        prop.clone(),
        pi(BinderInfo::Implicit, "b", prop.clone(), prop),
    );
    assert_differs(&planted("propext", &[], ty), "propext", "type");
}

#[test]
fn planted_constant_lean_has_not_is_found() {
    // The old legacy axiom `true : Bool`; Lean's `true` is only an alias of `Bool.true`.
    let mut env = env();
    if let Err(e) = oxilean_kernel::check_declaration(
        &mut env,
        Declaration::Axiom {
            name: Name::str("true"),
            univ_params: vec![],
            ty: c("Bool"),
        },
    ) {
        panic!("{e}");
    }
    let outcome = compare(&env);
    assert_eq!(outcome.get("true"), Some(&Outcome::NotInDump));
    let mut lean = lean_decls().clone();
    lean.insert(
        "true".to_string(),
        LeanDecl {
            kind: "missing".to_string(),
            ty: "Bool.true".to_string(),
            value: "-".to_string(),
            protected: false,
        },
    );
    match compare_with(&env, &lean).get("true") {
        Some(Outcome::Differs(what, _, _)) if what.starts_with("not a constant of Lean") => {}
        other => panic!("planted constant not found: {other:?}"),
    }
}

#[test]
fn planted_value_and_kind_differences_are_found() {
    let env = env();
    let mut lean = lean_decls().clone();
    // Another value of a definition: `Not a := a → True`.
    if let Some(not) = lean.get_mut("Not") {
        not.value = "(L d (S 0) (P d #0 (C True)))".to_string();
    }
    // Another kind: Lean's `Eq.symm` as a definition while OxiLean's is a theorem.
    if let Some(symm) = lean.get_mut("Eq.symm") {
        symm.kind = "def".to_string();
    }
    let outcome = compare_with(&env, &lean);
    assert!(
        matches!(outcome.get("Not"), Some(Outcome::Differs(w, _, _)) if w == "value"),
        "{:?}",
        outcome.get("Not")
    );
    assert!(
        matches!(outcome.get("Eq.symm"), Some(Outcome::Differs(w, _, _)) if w == "kind"),
        "{:?}",
        outcome.get("Eq.symm")
    );
}

/// Lean's `String.quote` read back (the escapes of the strings of `data/literal_ops.lean`).
fn unquote(s: &str) -> String {
    let inner = s
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or_else(|| panic!("not a quoted string: {s}"));
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => panic!("dangling escape in {s}"),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn literal(arg: &str) -> Expr {
    use oxilean_kernel::{BigNat, Literal};
    if arg.starts_with('"') {
        Expr::Lit(Literal::Str(unquote(arg)))
    } else {
        let n: BigNat = arg
            .parse()
            .unwrap_or_else(|_| panic!("not a numeral: {arg}"));
        Expr::Lit(Literal::from(n))
    }
}

/// The prelude declares the operations of `Nat` and `String` opaque, and OxiLean's kernel
/// computes them on literals: for every application of `data/literal_ops.txt` (what real Lean
/// computes), the kernel's weak head normal form is Lean's value, or the application stays
/// unreduced. A wrong value would let OxiLean accept an equation Lean rejects.
#[test]
fn literal_operations_compute_lean_s_values() {
    let env = env();
    let text = include_str!("../data/literal_ops.txt");
    let mut computed = 0usize;
    let mut stuck = Vec::new();
    let mut wrong = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let cols: Vec<&str> = line.split('\t').collect();
        let (op, args, want) = match cols.as_slice() {
            [op, rest @ .., want] => (*op, rest, *want),
            _ => panic!("bad line: {line}"),
        };
        let term = args
            .iter()
            .fold(c(op), |f, a| Expr::App(Node::new(f), Node::new(literal(a))));
        let expected = match want {
            "true" => c("Bool.true"),
            "false" => c("Bool.false"),
            other => literal(other),
        };
        let got = oxilean_kernel::TypeChecker::new(&env).whnf(&term);
        if got == expected {
            computed += 1;
        } else if got == term {
            stuck.push(line.to_string());
        } else {
            wrong.push(format!("{line}: OxiLean {got:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} literal operations compute another value than Lean's:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Measured on 2026-12-08: every application computes (none stays unreduced).
    assert!(
        stuck.is_empty(),
        "{computed} computed, {} unreduced:\n{}",
        stuck.len(),
        stuck.join("\n")
    );
}
