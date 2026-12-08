//! `certainly_distinct` and `certify_distinct` (section 2.6 of the design): when may OxiLean
//! say "Lean can never unify these two types"?
//!
//! [`certainly_distinct`] is sound and incomplete: `false` means "do not know". Its rules:
//!
//! 1. Both sides are well typed for OxiLean's kernel; otherwise `false`.
//! 2. If the kernel says they are definitionally equal, `false`; else both are reduced to weak
//!    head normal form.
//! 3. If the compared terms are proofs (their type may be a proposition), `false` (proof
//!    irrelevance); if their type is a structure-like inductive type (one constructor, no
//!    indices) or may be one (a metavariable), `false` (eta for structures).
//! 4. A RIGID head is: a local hypothesis that is not a `let`; a constant that is an
//!    inductive type; a constructor; a literal (a `Nat` literal is compared as `Nat.zero` /
//!    `Nat.succ`, Lean's `Expr.toCtorIfLit`); a sort without universe parameters; a `∀` whose
//!    binder is explicit.
//! 5. Both heads rigid and different -> `true`.
//! 6. Both heads rigid and the same, with the same number of arguments -> `true` when some pair
//!    of arguments is certainly distinct (recursively, rule 3 applied to the pair). Two `∀`:
//!    the domains, or the codomains under a fresh hypothesis when the domains are equal.
//! 7. A metavariable makes its position unknown; a rigid difference above it still counts.
//! 8. Any other head (a `fun`, a recursor, a projection, a definition that did not unfold, an
//!    axiom, a `∀` with an implicit or instance binder, a universe parameter) -> `false`.
//!
//! Soundness, in Lean's terms: a free variable, an inductive type former and a constructor do
//! not reduce and are injective for definitional equality; the only rules that equate two
//! terms with different rigid heads are proof irrelevance and eta for structures and unit-like
//! types, both excluded by rule 3.
//!
//! [`certify_distinct`] adds the guards of the design: the reading guards R1 and R3; at a place
//! where Lean elaborates a term against an expected type (and may insert a coercion), both
//! types must be propositions; every constant the compared types and the terms came through is
//! a prelude constant whose type is verified against Lean's
//! ([`super::prelude_types::VERIFIED_PRELUDE_TYPES`]) or a declaration of this file that was
//! checked; and the message must be printable without a fallback of the printer
//! ([`print_user`]).

use super::{reading_guard, CertKind, Certificate, Limit, LimitKind};
use crate::unify::MVAR_OFFSET;
use oxilean_kernel::{instantiate, Node, TypeChecker};
use oxilean_kernel::{BinderInfo, ConstantInfo, Expr, FVarId, Level, LevelView, Literal, Name};

/// How deep [`certainly_distinct`] recurses into arguments before it gives up (`false`).
const MAX_DEPTH: usize = 24;

/// Whether Lean can never unify `a` and `b` in the local context of `tc` (see the module
/// documentation). Metavariables are free variables at or above [`MVAR_OFFSET`]; they may be
/// registered in `tc` with their types.
pub fn certainly_distinct(tc: &mut TypeChecker<'_>, a: &Expr, b: &Expr) -> bool {
    distinct(tc, a, b, 0)
}

/// The head of a term in weak head normal form, as rule 4 classifies it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Head {
    Local(FVarId),
    Inductive(Name),
    Constructor(Name),
    Str(String),
    Sort(u64),
    Pi,
    Unknown,
}

fn distinct(tc: &mut TypeChecker<'_>, a: &Expr, b: &Expr, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    // Rule 1.
    let (Ok(ta), Ok(tb)) = (tc.infer_type(a), tc.infer_type(b)) else {
        return false;
    };
    // Rule 2.
    if a == b || tc.is_def_eq(a, b) {
        return false;
    }
    // Rule 3.
    if may_be_proof(tc, &ta) || may_be_proof(tc, &tb) {
        return false;
    }
    if may_have_eta(tc, &ta) || may_have_eta(tc, &tb) {
        return false;
    }
    let a = literal_as_constructor(&tc.whnf(a));
    let b = literal_as_constructor(&tc.whnf(b));
    let (ha, args_a) = spine(&a);
    let (hb, args_b) = spine(&b);
    let (head_a, head_b) = (head(tc, ha), head(tc, hb));
    if head_a == Head::Unknown || head_b == Head::Unknown {
        return false;
    }
    // Rule 5.
    if head_a != head_b {
        return true;
    }
    // Rule 6.
    if head_a == Head::Pi {
        return pi_distinct(tc, &a, &b, depth);
    }
    if args_a.len() != args_b.len() {
        return false;
    }
    args_a
        .iter()
        .zip(&args_b)
        .any(|(x, y)| distinct(tc, x, y, depth + 1))
}

/// Two `∀` with explicit binders: their domains are certainly distinct, or the domains are
/// equal and the codomains, under a fresh hypothesis, are.
fn pi_distinct(tc: &mut TypeChecker<'_>, a: &Expr, b: &Expr, depth: usize) -> bool {
    let (Expr::Pi(_, name, dom_a, cod_a), Expr::Pi(_, _, dom_b, cod_b)) = (a, b) else {
        return false;
    };
    if distinct(tc, dom_a, dom_b, depth + 1) {
        return true;
    }
    if !tc.is_def_eq(dom_a, dom_b) {
        return false;
    }
    // A free variable far from the ones the elaborator and the tactics make (at or above
    // `MVAR_OFFSET` it is never a rigid head: conservative).
    let fresh = FVarId(u64::MAX / 2 + depth as u64);
    tc.push_local(oxilean_kernel::LocalDecl {
        fvar: fresh,
        name: name.clone(),
        ty: dom_a.as_ref().clone(),
        val: None,
    });
    let x = Expr::FVar(fresh);
    let out = distinct(
        tc,
        &instantiate(cod_a, &x),
        &instantiate(cod_b, &x),
        depth + 1,
    );
    tc.pop_local();
    out
}

/// Rule 4.
fn head(tc: &TypeChecker<'_>, e: &Expr) -> Head {
    match e {
        Expr::FVar(f) if f.0 >= MVAR_OFFSET => Head::Unknown,
        Expr::FVar(f) => match tc.local_ctx().iter().rev().find(|d| d.fvar == *f) {
            Some(decl) if decl.val.is_none() => Head::Local(*f),
            _ => Head::Unknown,
        },
        Expr::Const(name, _) => match tc.env().find(name) {
            Some(ConstantInfo::Inductive(_)) => Head::Inductive(name.clone()),
            Some(ConstantInfo::Constructor(_)) => Head::Constructor(name.clone()),
            _ => Head::Unknown,
        },
        Expr::Lit(Literal::Str(s)) => Head::Str(s.clone()),
        Expr::Sort(l) => closed_level(l).map_or(Head::Unknown, Head::Sort),
        Expr::Pi(BinderInfo::Default, ..) => Head::Pi,
        _ => Head::Unknown,
    }
}

/// The value of a level without parameters or metavariables.
fn closed_level(l: &Level) -> Option<u64> {
    match l.view() {
        LevelView::Zero => Some(0),
        LevelView::Succ(inner) => closed_level(inner).map(|n| n + 1),
        LevelView::Max(a, b) => Some(closed_level(a)?.max(closed_level(b)?)),
        LevelView::IMax(a, b) => {
            let b = closed_level(b)?;
            Some(if b == 0 { 0 } else { closed_level(a)?.max(b) })
        }
        LevelView::Param(_) | LevelView::MVar(_) => None,
    }
}

/// Whether a level is certainly not zero (whatever its parameters).
fn never_zero(l: &Level) -> bool {
    match l.view() {
        LevelView::Succ(_) => true,
        LevelView::Max(a, b) => never_zero(a) || never_zero(b),
        LevelView::IMax(_, b) => never_zero(b),
        LevelView::Zero | LevelView::Param(_) | LevelView::MVar(_) => false,
    }
}

/// Whether a term of type `ty` may be a proof: `ty`'s sort is not certainly above `Prop`.
fn may_be_proof(tc: &mut TypeChecker<'_>, ty: &Expr) -> bool {
    match tc.infer_type(ty).map(|s| tc.whnf(&s)) {
        Ok(Expr::Sort(l)) => !never_zero(&l),
        _ => true,
    }
}

/// Whether terms of type `ty` may be equal by eta for structures: `ty` is (or may be) an
/// inductive type with one constructor and no indices.
fn may_have_eta(tc: &mut TypeChecker<'_>, ty: &Expr) -> bool {
    let ty = tc.whnf(ty);
    let (h, _) = spine(&ty);
    match h {
        Expr::Const(name, _) => match tc.env().find(name) {
            Some(ConstantInfo::Inductive(v)) => v.ctors.len() == 1 && v.num_indices == 0,
            // A definition that did not unfold: its value may be a structure.
            Some(ConstantInfo::Definition(_)) | Some(ConstantInfo::Opaque(_)) => true,
            _ => false,
        },
        // A type that is a hypothesis is opaque: no eta.
        Expr::FVar(f) => f.0 >= MVAR_OFFSET,
        Expr::Sort(_) | Expr::Pi(..) => false,
        _ => true,
    }
}

/// `e` with a `Nat` literal at its head written with `Nat.zero` / `Nat.succ` (Lean's
/// `Expr.toCtorIfLit`).
fn literal_as_constructor(e: &Expr) -> Expr {
    match e {
        Expr::Lit(Literal::Nat(n)) if n.is_zero() => Expr::Const(Name::str("Nat.zero"), vec![]),
        Expr::Lit(Literal::Nat(n)) => Expr::App(
            Node::new(Expr::Const(Name::str("Nat.succ"), vec![])),
            Node::new(Expr::Lit(Literal::Nat(n.pred()))),
        ),
        _ => e.clone(),
    }
}

/// The head of an application and its arguments.
fn spine(e: &Expr) -> (&Expr, Vec<Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref().clone());
        cur = f;
    }
    args.reverse();
    (cur, args)
}

/// Where a mismatch stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MismatchPlace {
    /// A term elaborated against an expected type (an argument, a body, `exact e`, an
    /// argument of `⟨…⟩`): Lean may insert a coercion, so both types must be propositions.
    Expected,
    /// Lean only unifies and inserts nothing (the conclusion of `apply`, the sides of `rfl`,
    /// the hypotheses of `assumption`).
    Unify,
}

/// What a site knows about a mismatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistinctEvidence {
    /// [`certainly_distinct`] holds.
    pub distinct: bool,
    /// The local context and the expected type are Lean's: in a tactic block, the fidelity
    /// condition (every tactic that ran is on the fidelity table); in a term, always.
    pub faithful: bool,
    /// Both types are propositions.
    pub propositions: bool,
    /// Every constant the types and the terms came through is verified ([`verified_origin`]).
    pub verified: bool,
    /// The message prints without a fallback of the printer ([`print_user`]).
    pub printable: bool,
}

/// A certificate that Lean cannot unify the two types of a mismatch.
pub fn certify_distinct(
    place: MismatchPlace,
    evidence: DistinctEvidence,
) -> Result<Certificate, Limit> {
    let decided = evidence.distinct
        && evidence.faithful
        && evidence.verified
        && evidence.printable
        && (place == MismatchPlace::Unify || evidence.propositions);
    if !decided {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            "OxiLean cannot tell whether Lean unifies these types",
        ));
    }
    match reading_guard(false) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::DistinctTypes)),
    }
}

/// The evidence of a mismatch between `given` and `expected` in the context of `tc`, for a
/// message built from `terms` (the term, the function, … that the message names); `faithful`
/// and `printable` are decided by the site.
pub fn distinct_evidence(
    tc: &mut TypeChecker<'_>,
    given: &Expr,
    expected: &Expr,
    terms: &[&Expr],
    faithful: bool,
    printable: bool,
) -> DistinctEvidence {
    let mut all = vec![given, expected];
    all.extend_from_slice(terms);
    DistinctEvidence {
        faithful,
        verified: all.iter().all(|e| verified_origin(e)),
        propositions: is_proposition(tc, given) && is_proposition(tc, expected),
        distinct: certainly_distinct(tc, given, expected),
        printable,
    }
}

/// Whether `ty` is a proposition (its type is `Prop`).
fn is_proposition(tc: &mut TypeChecker<'_>, ty: &Expr) -> bool {
    matches!(
        tc.infer_type(ty).map(|s| tc.whnf(&s)),
        Ok(Expr::Sort(l)) if matches!(l.view(), LevelView::Zero)
    )
}

/// Whether every constant of `e` is a prelude constant whose type is verified against Lean's,
/// or a declaration of this file that was checked.
pub fn verified_origin(e: &Expr) -> bool {
    match e {
        Expr::Const(name, _) => {
            let name = name.to_string();
            super::prelude_types::is_verified(&name)
                || crate::elaborate::missing_core::file_checked(&name)
        }
        Expr::App(f, a) => verified_origin(f) && verified_origin(a),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => verified_origin(t) && verified_origin(b),
        Expr::Let(_, t, v, b) => verified_origin(t) && verified_origin(v) && verified_origin(b),
        Expr::Proj(s, _, x) => {
            super::prelude_types::is_verified(&s.to_string()) && verified_origin(x)
        }
        Expr::BVar(_) | Expr::FVar(_) | Expr::Sort(_) | Expr::Lit(_) => true,
    }
}

/// The user printer's text `printed`, or `None` when it contains a fallback of the printer (a
/// loose bound variable `#i`, an unnamed local `_fvar.N`, an anonymous metavariable `?m.N`):
/// a message that would need it says nothing about Lean.
pub fn print_user(printed: String) -> Option<String> {
    let fallback = printed.contains("_fvar")
        || printed.contains("?m.")
        || printed
            .char_indices()
            .any(|(i, c)| c == '#' && printed[i + 1..].starts_with(|d: char| d.is_ascii_digit()));
    (!fallback).then_some(printed)
}
