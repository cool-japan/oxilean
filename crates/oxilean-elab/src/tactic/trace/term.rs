//! What the traced tactics need from the term elaborator, and the kernel checks they make.
//!
//! The traced evaluator elaborates the term arguments of `exact`, `apply`, `refine`, `have`,
//! `show`, `specialize`, `exists` and `obtain … :=` in the local context of the goal, through a
//! [`TermElab`]. Inside a declaration it is the declaration's own elaboration context
//! (`crate::elaborate::tactic_terms`); without one ([`NoTermElab`], the string entry
//! [`crate::tactic::eval_tactic`]) those tactics keep their older text-based behaviour.

use crate::tactic::Goal;
use oxilean_kernel::{Environment, Expr, FVarId, LocalDecl, Name, TypeChecker};
use oxilean_parse::{Located, Span, SurfaceExpr};

/// An elaborated term argument.
#[derive(Clone, Debug)]
pub struct ElabTerm {
    /// The term, with the solved metavariables substituted and universe levels filled in.
    pub expr: Expr,
    /// Its type, when it could be computed.
    pub ty: Option<Expr>,
    /// The synthetic holes (`?_`, `?x`) the term left unassigned, in order: the metavariable,
    /// its type, and the hole's name (`x` for `?x`, `None` for `?_`).
    pub holes: Vec<(Expr, Expr, Option<String>)>,
    /// Placeholders the elaborator put in for proofs it could not build (a `by` block nested in
    /// the term): free variables with their types, to be in scope when the term is checked.
    pub placeholders: Vec<(FVarId, Expr)>,
    /// Unassigned metavariables that are not synthetic holes (an `_` nothing determined).
    pub natural_holes: usize,
}

/// A term of a tactic whose elaboration failed with an error charged to the user.
#[derive(Clone, Debug)]
pub struct TermError {
    /// The message (Lean's wording).
    pub message: String,
    /// Where Lean reports it, when it is a part of the term or the unresolved term itself (the
    /// innermost node the error left, see `crate::elaborate::error_span`); `None`: at the
    /// tactic.
    pub at: Option<Span>,
    /// Why Lean reports it too.
    pub cert: crate::verdict::Certificate,
}

thread_local! {
    static TERM_ERROR: std::cell::RefCell<Option<TermError>> =
        const { std::cell::RefCell::new(None) };
}

/// Records that the elaboration of a tactic's term failed with `message`, an error charged to
/// the user with the certificate `cert`, at `at`.
pub fn note_term_error(message: &str, at: Option<Span>, cert: crate::verdict::Certificate) {
    TERM_ERROR.with(|t| {
        *t.borrow_mut() = Some(TermError {
            message: message.to_string(),
            at,
            cert,
        })
    });
}

/// The last term error recorded since the last call (and clears it).
pub fn take_term_error() -> Option<TermError> {
    TERM_ERROR.with(|t| t.borrow_mut().take())
}

thread_local! {
    static TERM_UNSUPPORTED: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// Records that the elaboration of a tactic's term stopped at a limit of OxiLean
/// (`crate::elaborate::ElabError::Limit`), with its sentence: the step is the named outcome
/// "unsupported", not a failure of the user's proof.
pub fn note_term_unsupported(message: &str) {
    TERM_UNSUPPORTED.with(|t| *t.borrow_mut() = Some(message.to_string()));
}

/// The sentence recorded by [`note_term_unsupported`] since the last call (and clears it).
pub fn take_term_unsupported() -> Option<String> {
    TERM_UNSUPPORTED.with(|t| t.borrow_mut().take())
}

/// The term elaborator of a traced tactic run.
pub trait TermElab {
    /// Whether this elaborator elaborates terms (`false` for [`NoTermElab`]).
    fn available(&self) -> bool;
    /// Elaborates `term` in the local context of `goal`, against `expected` when given.
    /// `source` is the text of the tactic the term belongs to and `origin` its span, which tells
    /// a synthetic hole `?_` from a natural `_` (both parse as a hole).
    fn elab_term(
        &mut self,
        goal: &Goal,
        term: &Located<SurfaceExpr>,
        expected: Option<&Expr>,
        source: (&str, &Span),
    ) -> Result<ElabTerm, String>;
    /// A free-variable id that no local of the elaboration uses.
    fn fresh_fvar(&mut self) -> FVarId;
    /// A fresh metavariable id (the metavariable is `Expr::FVar(FVarId(MVAR_OFFSET + id))`, the
    /// elaborator's encoding), for the arguments `apply` and `constructor` leave to unification.
    fn fresh_meta(&mut self) -> u64;
}

/// No term elaborator: the leaf tactics fall back to the string dispatcher.
pub struct NoTermElab {
    next: u64,
    next_meta: u64,
}

impl NoTermElab {
    /// A new one. Its free variables are numbered from `1 << 40` and its metavariables from
    /// `1 << 41`, far from the ids an elaboration context hands out.
    pub fn new() -> Self {
        Self {
            next: 1 << 40,
            next_meta: 1 << 41,
        }
    }
}

impl Default for NoTermElab {
    fn default() -> Self {
        Self::new()
    }
}

impl TermElab for NoTermElab {
    fn available(&self) -> bool {
        false
    }
    fn elab_term(
        &mut self,
        _goal: &Goal,
        _term: &Located<SurfaceExpr>,
        _expected: Option<&Expr>,
        _source: (&str, &Span),
    ) -> Result<ElabTerm, String> {
        Err("no term elaborator".to_string())
    }
    fn fresh_fvar(&mut self) -> FVarId {
        let id = FVarId(self.next);
        self.next += 1;
        id
    }
    fn fresh_meta(&mut self) -> u64 {
        let id = self.next_meta;
        self.next_meta += 1;
        id
    }
}

/// A kernel type checker with the hypotheses of `goal` (those that stand for a free variable)
/// and `extra` locals in scope.
pub fn goal_checker<'e>(
    env: &'e Environment,
    goal: &Goal,
    extra: &[(FVarId, Expr)],
) -> TypeChecker<'e> {
    let mut tc = TypeChecker::new(env);
    for (i, (name, ty)) in goal.hypotheses.iter().enumerate() {
        if let Some(fvar) = super::render::hyp_fvar(goal, i) {
            let val = goal
                .local_ctx
                .iter()
                .rev()
                .find(|(n, _, _)| n == name)
                .and_then(|(_, _, v)| v.clone());
            tc.push_local(LocalDecl {
                fvar,
                name: name.clone(),
                ty: ty.clone(),
                val,
            });
        }
    }
    for (i, (fvar, ty)) in extra.iter().enumerate() {
        tc.push_local(LocalDecl {
            fvar: *fvar,
            name: Name::str(format!("_placeholder{i}")),
            ty: ty.clone(),
            val: None,
        });
    }
    tc
}

/// Whether `a` and `b` are definitionally equal in the context of `goal`.
pub fn def_eq(env: &Environment, goal: &Goal, a: &Expr, b: &Expr) -> bool {
    if a == b {
        return true;
    }
    let mut tc = goal_checker(env, goal, &[]);
    tc.is_def_eq(a, b)
}

/// The weak head normal form of `e` in the context of `goal`.
pub fn whnf(env: &Environment, goal: &Goal, e: &Expr) -> Expr {
    let mut tc = goal_checker(env, goal, &[]);
    tc.whnf(e)
}

/// `e` with its head beta-reduced (`(fun x => b) a` → `b[a/x]`, repeatedly), as Lean's
/// `Expr.headBeta`: the type a local gets when `intro` or `cases` introduces it.
pub fn head_beta(e: &Expr) -> Expr {
    let mut args = Vec::new();
    let mut head = e;
    while let Expr::App(f, a) = head {
        args.push(a.as_ref().clone());
        head = f;
    }
    if !matches!(head, Expr::Lam(..)) || args.is_empty() {
        return e.clone();
    }
    let mut cur = head.clone();
    while let (Expr::Lam(_, _, _, body), Some(arg)) = (&cur, args.last()) {
        cur = oxilean_kernel::instantiate(body, arg);
        args.pop();
    }
    while let Some(arg) = args.pop() {
        cur = Expr::App(
            oxilean_kernel::Node::new(cur),
            oxilean_kernel::Node::new(arg),
        );
    }
    if matches!(cur, Expr::App(..)) && cur != *e {
        head_beta(&cur)
    } else {
        cur
    }
}
