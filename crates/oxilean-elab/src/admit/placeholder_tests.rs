//! Gate: no producer emits the bare constant `sorry` (step 2j). Every term OxiLean cannot build
//! yet is a labelled `sorryAx` whose tag names the [`Placeholder`], in and outside a session:
//! the match guard's fall-through (`elaborate::elaborate_match`), a derived instance without a
//! combinator (`typeclass::derive_instances`), a termination proof
//! (`mutual::WellFoundedRecursion::generate_termination_proof`, reached by no pipeline: only its
//! tests call it), and a tactic proof without a term outside a session
//! (`elaborate::tactic_block`).
//!
//! Planted fault: [`TraceFault::BareSorry`] breaks `labelled-placeholders`.

use super::{placeholder, sorries_in, Placeholder};
use crate::tactic::trace::{with_fault, TraceFault};
use oxilean_kernel::{Environment, Expr, Level, Name};
use oxilean_parse::Parser;

/// Whether `e` contains the bare constant `sorry`.
fn has_bare_sorry(e: &Expr) -> bool {
    match e {
        Expr::Const(n, _) => *n == Name::str("sorry"),
        Expr::App(f, a) => has_bare_sorry(f) || has_bare_sorry(a),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => has_bare_sorry(t) || has_bare_sorry(b),
        Expr::Let(_, t, v, b) => has_bare_sorry(t) || has_bare_sorry(v) || has_bare_sorry(b),
        Expr::Proj(_, _, e) => has_bare_sorry(e),
        _ => false,
    }
}

/// `labelled-placeholders`: the violations of the rule for the term `e` that should hold the
/// placeholder `what`.
fn check(e: &Expr, what: Placeholder, out: &mut Vec<String>) {
    if has_bare_sorry(e) {
        out.push(format!("{what:?}: the bare constant `sorry`"));
    }
    let found: Vec<Option<Placeholder>> = sorries_in(e).iter().map(|v| v.placeholder).collect();
    if !found.contains(&Some(what)) {
        out.push(format!("{what:?}: no labelled placeholder ({found:?})"));
    }
}

fn violations() -> Vec<String> {
    let mut out = Vec::new();
    let prop = Expr::Sort(Level::zero());
    for what in Placeholder::ALL {
        check(
            &placeholder(&prop, Some(Level::succ(Level::zero())), None, what),
            what,
            &mut out,
        );
    }
    // A tactic proof without a term, outside a session.
    let (env, _): (Environment, _) =
        crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
    let src = "theorem u (p : Prop) (hp : p) : p := by\n  exact hp\n";
    match Parser::from_source(src).parse_decl() {
        Ok(decl) => match crate::elab_decl::elaborate_decl(&env, &decl.value) {
            Ok(crate::elab_decl::PendingDecl::Theorem { proof, .. }) => {
                check(&proof, Placeholder::TacticProofWithoutTerm, &mut out)
            }
            other => out.push(format!("tactic proof: {other:?}")),
        },
        Err(e) => out.push(format!("parse: {e:?}")),
    }
    // A derived instance without a combinator.
    let mut registry = crate::typeclass::TypeClassRegistry::new();
    let rule = crate::typeclass::DeriveRule::sorry(
        Name::str("instInhabited"),
        Name::str("Inhabited"),
        vec![],
    );
    let nat = Expr::Const(Name::str("Nat"), vec![]);
    let derived = crate::typeclass::derive_instances(&mut registry, &[rule], &nat);
    if derived.is_empty() {
        out.push("derived instance: none derived".to_string());
    }
    for inst in derived {
        check(&inst.implementation, Placeholder::DerivedInstance, &mut out);
    }
    out
}

#[test]
fn every_placeholder_is_a_labelled_sorry() {
    let v = violations();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn fault_bare_sorry_is_caught() {
    let v = with_fault(TraceFault::BareSorry, violations);
    assert!(
        v.iter().any(|x| x.contains("the bare constant `sorry`")),
        "{v:?}"
    );
}
