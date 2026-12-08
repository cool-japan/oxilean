//! AST nodes of the block terms that Lean 4 statements use beyond the plain
//! `match` / `do` / `let` of [`super::types`]:
//!
//! - [`MultiMatch`]: a `match` with several scrutinees, a named scrutinee
//!   (`h : e`) or a `(motive := T)` clause;
//! - [`MatchAlt`]: one alternative of such a match or of a `fun | …` lambda
//!   (several pattern rows may share one right-hand side);
//! - [`PatternLet`]: `let ⟨a, b⟩ := v in body` / `have ⟨a, b⟩ := v; body`.
//!
//! The matching variants of `SurfaceExpr` are `MultiMatch`, `LamAlts`,
//! `LetPattern`, `NestedAction` and `CalcFrom`; `Pattern` gained `Tuple` and
//! `AnonCtor`; `DoAction` gained `BindTyped`, `BindPattern` and `LetPattern`.

use super::types::{CalcStep, DoAction, Located, Pattern, SurfaceExpr};

/// One scrutinee of a `match`: `e`, or `h : e` (the equation `h : e = p`
/// is available in each alternative).
#[derive(Clone, Debug, PartialEq)]
pub struct MatchScrutinee {
    /// Name of the equation hypothesis (`h` in `match h : e with`).
    pub name: Option<String>,
    /// The matched expression.
    pub expr: Located<SurfaceExpr>,
}

/// One alternative: `| p₁, p₂ | q₁, q₂ => rhs`.
///
/// Each row holds one pattern per scrutinee (per argument for `fun | …`);
/// several rows share the right-hand side.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchAlt {
    /// Pattern rows (at least one); every row has the same length.
    pub rows: Vec<Vec<Located<Pattern>>>,
    /// Right-hand side.
    pub rhs: Located<SurfaceExpr>,
}

impl MatchAlt {
    /// Number of patterns in each row (the number of scrutinees or lambda
    /// arguments the alternative matches).
    pub fn arity(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }
}

/// A `match` that the single-scrutinee `SurfaceExpr::Match` cannot hold:
/// `match (motive := T) h : e₁, e₂ with | p₁, p₂ => a | …`.
#[derive(Clone, Debug, PartialEq)]
pub struct MultiMatch {
    /// The `(motive := T)` clause.
    pub motive: Option<Located<SurfaceExpr>>,
    /// The scrutinees, in order (at least one).
    pub scrutinees: Vec<MatchScrutinee>,
    /// The alternatives, in order.
    pub alts: Vec<MatchAlt>,
}

/// The keyword of a local definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKeyword {
    /// `let` (the body sees the value)
    Let,
    /// `have` (the body sees only the type)
    Have,
}

/// A local definition that destructures its value:
/// `let ⟨a, b⟩ : T := v in body` or `have ⟨a, b⟩ := v; body`.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternLet {
    /// `let` or `have`.
    pub keyword: LocalKeyword,
    /// The pattern the value is matched against.
    pub pattern: Located<Pattern>,
    /// The type annotation, if any.
    pub ty: Option<Located<SurfaceExpr>>,
    /// The value.
    pub val: Located<SurfaceExpr>,
    /// The body, in which the pattern variables are bound.
    pub body: Located<SurfaceExpr>,
}

/// Pseudo-constructor name of a tuple pattern `(p, q, …)` in pattern analysis.
pub const TUPLE_PATTERN_CTOR: &str = "(,)";
/// Pseudo-constructor name of an anonymous constructor pattern `⟨p, q, …⟩`
/// in pattern analysis.
pub const ANON_CTOR_PATTERN_CTOR: &str = "\u{27e8},\u{27e9}";

impl Pattern {
    /// For a tuple or anonymous constructor pattern: the pseudo-constructor
    /// name pattern analysis uses for it (a single-constructor type, so the
    /// pattern is irrefutable when its components are) and its components.
    pub fn product_parts(&self) -> Option<(&'static str, &[Located<Pattern>])> {
        match self {
            Pattern::Tuple(elems) => Some((TUPLE_PATTERN_CTOR, elems)),
            Pattern::AnonCtor(elems) => Some((ANON_CTOR_PATTERN_CTOR, elems)),
            _ => None,
        }
    }
    /// A tuple pattern as the constructor applications it abbreviates:
    /// `(a, b, c)` is `Prod.mk a (Prod.mk b c)`, `()` is `Unit.unit` and
    /// `(p)` is `p`. `None` for every other pattern.
    pub fn desugar_tuple(&self) -> Option<Located<Pattern>> {
        let elems = match self {
            Pattern::Tuple(elems) => elems,
            _ => return None,
        };
        let mut rev = elems.iter().rev();
        let Some(last) = rev.next() else {
            return Some(Located::new(
                Pattern::Ctor("Unit.unit".to_string(), Vec::new()),
                crate::tokens::Span::new(0, 0, 0, 0),
            ));
        };
        let mut acc = last.clone();
        for elem in rev {
            let span = elem.span.merge(&acc.span);
            acc = Located::new(
                Pattern::Ctor("Prod.mk".to_string(), vec![elem.clone(), acc]),
                span,
            );
        }
        Some(acc)
    }
}

/// What a printer writes for a `do` element OxiLean did not read ([`DoAction::Unread`]): a
/// comment naming it (its text was not kept).
pub fn unread_do_comment(what: &str) -> String {
    format!("/- the `do` element `{what}`, not read by OxiLean's parser -/")
}

impl DoAction {
    /// The expressions of this `do` item (type annotations first).
    pub fn exprs(&self) -> Vec<&Located<SurfaceExpr>> {
        match self {
            DoAction::Let(_, e)
            | DoAction::Bind(_, e)
            | DoAction::Expr(e)
            | DoAction::Return(e) => {
                vec![e]
            }
            DoAction::LetTyped(_, ty, e) | DoAction::BindTyped(_, ty, e) => vec![ty, e],
            DoAction::BindPattern(_, ty, e) | DoAction::LetPattern(_, ty, e) => {
                ty.iter().chain(std::iter::once(e)).collect()
            }
            DoAction::Unread(_) => Vec::new(),
        }
    }
}

impl DoAction {
    /// The expressions of this `do` item, mutably.
    pub fn exprs_mut(&mut self) -> Vec<&mut Located<SurfaceExpr>> {
        match self {
            DoAction::Let(_, e)
            | DoAction::Bind(_, e)
            | DoAction::Expr(e)
            | DoAction::Return(e) => {
                vec![e]
            }
            DoAction::LetTyped(_, ty, e) | DoAction::BindTyped(_, ty, e) => vec![ty, e],
            DoAction::BindPattern(_, ty, e) | DoAction::LetPattern(_, ty, e) => {
                ty.iter_mut().chain(std::iter::once(e)).collect()
            }
            DoAction::Unread(_) => Vec::new(),
        }
    }
}

/// The expressions of a calc step, mutably.
fn calc_step_exprs_mut(step: &mut CalcStep) -> [&mut Located<SurfaceExpr>; 3] {
    [&mut step.lhs, &mut step.rhs, &mut step.proof]
}

/// The expressions of a calc step: both sides, then the proof.
fn calc_step_exprs(step: &CalcStep) -> [&Located<SurfaceExpr>; 3] {
    [&step.lhs, &step.rhs, &step.proof]
}

impl SurfaceExpr {
    /// The direct subexpressions, in source order (binder types included;
    /// patterns are not expressions and are left out).
    pub fn children(&self) -> Vec<&Located<SurfaceExpr>> {
        match self {
            SurfaceExpr::Sort(_)
            | SurfaceExpr::Var(_)
            | SurfaceExpr::Lit(_)
            | SurfaceExpr::Hole
            | SurfaceExpr::StringInterp(_)
            | SurfaceExpr::ByTactic(_) => Vec::new(),
            SurfaceExpr::App(f, a) => vec![f, a],
            SurfaceExpr::Lam(binders, body) | SurfaceExpr::Pi(binders, body) => binders
                .iter()
                .filter_map(|b| b.ty.as_deref())
                .chain(std::iter::once(&**body))
                .collect(),
            SurfaceExpr::Let(_, ty, val, body) => {
                ty.as_deref().into_iter().chain([&**val, &**body]).collect()
            }
            SurfaceExpr::Ann(e, ty) => vec![e, ty],
            SurfaceExpr::Proj(e, _) | SurfaceExpr::Return(e) | SurfaceExpr::NestedAction(e) => {
                vec![e]
            }
            SurfaceExpr::If(c, t, e) => vec![c, t, e],
            SurfaceExpr::Match(s, arms) => std::iter::once(&**s)
                .chain(
                    arms.iter()
                        .flat_map(|a| a.guard.iter().chain(std::iter::once(&a.rhs))),
                )
                .collect(),
            SurfaceExpr::Do(items) => items.iter().flat_map(DoAction::exprs).collect(),
            SurfaceExpr::Have(_, ty, proof, body) => vec![ty, proof, body],
            SurfaceExpr::Suffices(_, ty, body) | SurfaceExpr::Show(ty, body) => vec![ty, body],
            SurfaceExpr::NamedArg(f, _, a) => vec![f, a],
            SurfaceExpr::AnonymousCtor(es) | SurfaceExpr::ListLit(es) | SurfaceExpr::Tuple(es) => {
                es.iter().collect()
            }
            SurfaceExpr::Range(lo, hi) => lo.as_deref().into_iter().chain(hi.as_deref()).collect(),
            SurfaceExpr::Calc(steps) => steps.iter().flat_map(calc_step_exprs).collect(),
            SurfaceExpr::CalcFrom(head, steps) => std::iter::once(&**head)
                .chain(steps.iter().flat_map(calc_step_exprs))
                .collect(),
            SurfaceExpr::MultiMatch(m) => m
                .motive
                .iter()
                .chain(m.scrutinees.iter().map(|s| &s.expr))
                .chain(m.alts.iter().map(|a| &a.rhs))
                .collect(),
            SurfaceExpr::LamAlts(alts) => alts.iter().map(|a| &a.rhs).collect(),
            SurfaceExpr::LetPattern(b) => b.ty.iter().chain([&b.val, &b.body]).collect(),
            SurfaceExpr::Notation(n) => n.args.iter().collect(),
        }
    }
    /// The direct subexpressions, mutably, in the order of
    /// [`SurfaceExpr::children`].
    pub fn children_mut(&mut self) -> Vec<&mut Located<SurfaceExpr>> {
        match self {
            SurfaceExpr::Sort(_)
            | SurfaceExpr::Var(_)
            | SurfaceExpr::Lit(_)
            | SurfaceExpr::Hole
            | SurfaceExpr::StringInterp(_)
            | SurfaceExpr::ByTactic(_) => Vec::new(),
            SurfaceExpr::App(f, a) => vec![&mut **f, &mut **a],
            SurfaceExpr::Lam(binders, body) | SurfaceExpr::Pi(binders, body) => binders
                .iter_mut()
                .filter_map(|b| b.ty.as_deref_mut())
                .chain(std::iter::once(&mut **body))
                .collect(),
            SurfaceExpr::Let(_, ty, val, body) => ty
                .as_deref_mut()
                .into_iter()
                .chain([&mut **val, &mut **body])
                .collect(),
            SurfaceExpr::Ann(e, ty) => vec![&mut **e, &mut **ty],
            SurfaceExpr::Proj(e, _) | SurfaceExpr::Return(e) | SurfaceExpr::NestedAction(e) => {
                vec![&mut **e]
            }
            SurfaceExpr::If(c, t, e) => vec![&mut **c, &mut **t, &mut **e],
            SurfaceExpr::Match(s, arms) => std::iter::once(&mut **s)
                .chain(
                    arms.iter_mut()
                        .flat_map(|a| a.guard.iter_mut().chain(std::iter::once(&mut a.rhs))),
                )
                .collect(),
            SurfaceExpr::Do(items) => items.iter_mut().flat_map(DoAction::exprs_mut).collect(),
            SurfaceExpr::Have(_, ty, proof, body) => vec![&mut **ty, &mut **proof, &mut **body],
            SurfaceExpr::Suffices(_, ty, body) | SurfaceExpr::Show(ty, body) => {
                vec![&mut **ty, &mut **body]
            }
            SurfaceExpr::NamedArg(f, _, a) => vec![&mut **f, &mut **a],
            SurfaceExpr::AnonymousCtor(es) | SurfaceExpr::ListLit(es) | SurfaceExpr::Tuple(es) => {
                es.iter_mut().collect()
            }
            SurfaceExpr::Range(lo, hi) => lo
                .as_deref_mut()
                .into_iter()
                .chain(hi.as_deref_mut())
                .collect(),
            SurfaceExpr::Calc(steps) => steps.iter_mut().flat_map(calc_step_exprs_mut).collect(),
            SurfaceExpr::CalcFrom(head, steps) => std::iter::once(&mut **head)
                .chain(steps.iter_mut().flat_map(calc_step_exprs_mut))
                .collect(),
            SurfaceExpr::MultiMatch(m) => {
                let MultiMatch {
                    motive,
                    scrutinees,
                    alts,
                } = &mut **m;
                motive
                    .iter_mut()
                    .chain(scrutinees.iter_mut().map(|s| &mut s.expr))
                    .chain(alts.iter_mut().map(|a| &mut a.rhs))
                    .collect()
            }
            SurfaceExpr::LamAlts(alts) => alts.iter_mut().map(|a| &mut a.rhs).collect(),
            SurfaceExpr::LetPattern(b) => {
                let PatternLet { ty, val, body, .. } = &mut **b;
                ty.iter_mut().chain([val, body]).collect()
            }
            SurfaceExpr::Notation(n) => n.args.iter_mut().collect(),
        }
    }
    /// Whether this is one of the block terms of this module (`MultiMatch`,
    /// `LamAlts`, `LetPattern`, `NestedAction`, `CalcFrom`).
    pub fn is_block_term(&self) -> bool {
        matches!(
            self,
            SurfaceExpr::MultiMatch(_)
                | SurfaceExpr::LamAlts(_)
                | SurfaceExpr::LetPattern(_)
                | SurfaceExpr::NestedAction(_)
                | SurfaceExpr::CalcFrom(_, _)
        )
    }
}
