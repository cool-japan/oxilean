//! The term elaborator of the traced tactics: the term arguments of `exact`, `apply`, `refine`,
//! `have`, `show`, `specialize`, `exists`, `obtain … :=` elaborated in the local context of the
//! goal the tactic runs on ([`CtxTermElab`], the [`TermElab`] of a declaration's `by` blocks).
//!
//! While a term argument is elaborated, a *session* is open on this thread:
//! - the holes the elaborator creates are logged with their spans, so a synthetic hole `?_` /
//!   `?x` (a new goal) is told from a natural `_` (both parse as a hole);
//! - a `by` block inside the term whose goal type is not known yet (`exact ⟨by omega, by omega⟩`
//!   before the anonymous constructor met the target) is postponed and run after the term, when
//!   its type is known, as Lean does;
//! - a `by` block inside the term proves its goal by a placeholder: a free variable of the goal
//!   type (the tactic engine builds no proof terms), in scope when the term is checked. A block
//!   that failed gets one too, after its error was reported, as Lean admits the goal.

use super::app_unify::{spine_type, unify_with_expected};
use super::binders::instantiate_solved_metas;
use super::functions::{elaborate_expr, elaborate_with_expected_type};
use super::levels::infer_universe_levels_in;
use crate::context::{ElabContext, LocalEntry, LocalKind};
use crate::tactic::trace::render::hyp_fvar;
use crate::tactic::trace::term::goal_checker;
use crate::tactic::trace::{ElabTerm, TermElab};
use crate::tactic::Goal;
use crate::unify::MVAR_OFFSET;
use oxilean_kernel::{instantiate, Expr, FVarId};
use oxilean_parse::{Located, Span, SurfaceExpr, TacticBlock};
use std::cell::RefCell;
use std::collections::HashMap;

/// A `by` block whose goal type was not known when the elaborator met it.
struct Postponed {
    proof_id: u64,
    goal_ty: Expr,
    block: TacticBlock,
    locals: Vec<LocalEntry>,
}

#[derive(Default)]
struct Session {
    holes: Vec<(Span, u64, Expr)>,
    placeholders: Vec<(FVarId, Expr)>,
    postponed: Vec<Postponed>,
    /// The failure of a nested `by` block run without recovery: the term fails with it.
    nested_failed: Option<super::types::ElabError>,
}

thread_local! {
    static SESSIONS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
    /// Lean's `errToSorry` of the tactic whose terms are being elaborated (the innermost
    /// [`crate::tactic::trace::Walker::err_to_sorry`]); `true` outside any tactic.
    static ERR_TO_SORRY: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Runs `f` with [`err_to_sorry`] set to `on`, restoring the previous value after.
pub(crate) fn with_err_to_sorry<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let saved = ERR_TO_SORRY.with(|c| c.replace(on));
    let r = f();
    ERR_TO_SORRY.with(|c| c.set(saved));
    r
}

/// Whether the terms being elaborated recover from errors (Lean's `errToSorry`). A `by` block
/// nested in a term runs with recovery exactly then: inside `first` / `try` / `repeat` its
/// failure is the failure of the term (Lean: the exception leaves `Term.runTactic`), not a
/// reported error with the goal admitted.
pub(crate) fn err_to_sorry() -> bool {
    ERR_TO_SORRY.with(std::cell::Cell::get)
}

/// Records that a nested `by` block failed without recovery (`message`): the term fails.
pub(crate) fn note_nested_failure(error: super::types::ElabError) {
    with_session(|s| {
        s.nested_failed.get_or_insert(error);
    });
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSIONS.with(|s| s.borrow_mut().last_mut().map(f))
}

/// Whether a tactic's term argument is being elaborated on this thread.
pub(crate) fn in_session() -> bool {
    SESSIONS.with(|s| !s.borrow().is_empty())
}

/// Logs a hole the elaborator created (metavariable `id` of type `ty`) at `span`.
pub(crate) fn log_hole(span: &Span, id: u64, ty: &Expr) {
    with_session(|s| s.holes.push((span.clone(), id, ty.clone())));
}

/// Postpones the `by` block `block` (proving metavariable `proof_id` of type `goal_ty`) to the
/// end of the term, with the local context `locals` it was met in.
pub(crate) fn postpone(proof_id: u64, goal_ty: Expr, block: &TacticBlock, locals: Vec<LocalEntry>) {
    with_session(|s| {
        s.postponed.push(Postponed {
            proof_id,
            goal_ty,
            block: block.clone(),
            locals,
        })
    });
}

/// Registers the placeholder `fvar : ty` (the proof of a nested `by` block).
pub(crate) fn add_placeholder(fvar: FVarId, ty: Expr) {
    with_session(|s| s.placeholders.push((fvar, ty)));
}

/// The local context of `goal` as elaborator locals: every hypothesis with the free variable it
/// stands for (a fresh one for a hypothesis that has none), its type and its value.
pub(crate) fn goal_locals(ctx: &mut ElabContext, goal: &Goal) -> Vec<LocalEntry> {
    let mut out = Vec::with_capacity(goal.hypotheses.len());
    for (i, (name, ty)) in goal.hypotheses.iter().enumerate() {
        let fvar = match hyp_fvar(goal, i) {
            Some(f) => f,
            None => ctx.fresh_fvar_id(),
        };
        let val = goal
            .local_ctx
            .iter()
            .rev()
            .find(|(n, _, _)| n == name)
            .and_then(|(_, _, v)| v.clone());
        let kind = if val.is_some() {
            LocalKind::LetBinding
        } else {
            LocalKind::Hypothesis
        };
        out.push(LocalEntry {
            fvar,
            name: name.clone(),
            ty: ty.clone(),
            val,
            kind,
            depth: 0,
        });
    }
    out
}

/// The [`TermElab`] of a declaration's `by` blocks: its elaboration context.
pub struct CtxTermElab<'c, 'env> {
    ctx: &'c mut ElabContext<'env>,
}

impl<'c, 'env> CtxTermElab<'c, 'env> {
    /// The term elaborator over `ctx`.
    pub fn new(ctx: &'c mut ElabContext<'env>) -> Self {
        Self { ctx }
    }
}

/// The metavariable ids (at least `from`) still unassigned in `e`, in order of first occurrence.
fn metas_in(e: &Expr, from: u64, out: &mut Vec<u64>) {
    match e {
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET + from => {
            let id = fv.0 - MVAR_OFFSET;
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Expr::App(f, a) => {
            metas_in(f, from, out);
            metas_in(a, from, out);
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            metas_in(t, from, out);
            metas_in(b, from, out);
        }
        Expr::Let(_, t, v, b) => {
            metas_in(t, from, out);
            metas_in(v, from, out);
            metas_in(b, from, out);
        }
        Expr::Proj(_, _, x) => metas_in(x, from, out),
        _ => {}
    }
}

/// The types of the unassigned metavariables of `e` read off where they stand: the expected
/// type of the whole term, or the parameter type of the application argument they fill.
fn hole_types(ctx: &ElabContext, e: &Expr, expected: Option<&Expr>, out: &mut HashMap<u64, Expr>) {
    match e {
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET => {
            if let Some(t) = expected {
                out.entry(fv.0 - MVAR_OFFSET)
                    .or_insert_with(|| instantiate_solved_metas(ctx, t));
            }
        }
        Expr::App(..) => {
            let mut args = Vec::new();
            let mut head = e;
            while let Expr::App(f, a) = head {
                args.push(a.as_ref());
                head = f.as_ref();
            }
            args.reverse();
            let mut ty = spine_type(ctx, head);
            for arg in args {
                match ty.take() {
                    Some(Expr::Pi(_, _, dom, cod)) => {
                        hole_types(ctx, arg, Some(&dom), out);
                        ty = Some(instantiate(&cod, arg));
                    }
                    _ => hole_types(ctx, arg, None, out),
                }
            }
        }
        Expr::Lam(_, _, t, b) => {
            hole_types(ctx, t, None, out);
            hole_types(ctx, b, None, out);
        }
        _ => {}
    }
}

/// The text of `span` inside the tactic text `text` that starts at character `start`.
/// The source text from the start of `span` on: `?` and the identifier after it when the hole
/// is synthetic (`?_`, `?x`; the leaf tactics hand the term parser `_` in their place, see
/// `tactic::trace::leaf_tactics::parse_between`), otherwise the text the span covers.
fn text_at(text: &str, start: usize, span: &Span) -> String {
    let from = span.start.saturating_sub(start);
    let mut chars = text.chars().skip(from).peekable();
    if chars.peek() == Some(&'?') {
        let mut out = String::from("?");
        chars.next();
        out.extend(
            chars.take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '\'' || *c == '.'),
        );
        return out;
    }
    text.chars()
        .skip(from)
        .take(span.end.saturating_sub(span.start))
        .collect()
}

impl TermElab for CtxTermElab<'_, '_> {
    fn available(&self) -> bool {
        true
    }

    fn fresh_fvar(&mut self) -> FVarId {
        self.ctx.fresh_fvar_id()
    }

    fn fresh_meta(&mut self) -> u64 {
        self.ctx
            .fresh_meta(Expr::Sort(oxilean_kernel::Level::zero()))
            .0
    }

    fn elab_term(
        &mut self,
        goal: &Goal,
        term: &Located<SurfaceExpr>,
        expected: Option<&Expr>,
        source: (&str, &Span),
    ) -> Result<ElabTerm, String> {
        let ctx = &mut *self.ctx;
        let env = ctx.env_ref();
        let locals = goal_locals(ctx, goal);
        let saved = ctx.replace_locals(locals);
        let start_meta = ctx.next_meta_id();
        SESSIONS.with(|s| s.borrow_mut().push(Session::default()));
        let result = match expected {
            Some(t) => {
                ctx.push_expected_type(Some(t.clone()));
                let r = elaborate_with_expected_type(ctx, term, t);
                ctx.pop_expected_type();
                if let Ok(e) = &r {
                    unify_with_expected(ctx, e, t);
                }
                r
            }
            None => {
                ctx.push_expected_type(None);
                let r = elaborate_expr(ctx, term);
                ctx.pop_expected_type();
                r
            }
        };
        // The postponed `by` blocks, now that the term's metavariables are solved.
        if result.is_ok() {
            loop {
                let next = with_session(|s| {
                    if s.postponed.is_empty() {
                        None
                    } else {
                        Some(s.postponed.remove(0))
                    }
                })
                .flatten();
                let Some(p) = next else { break };
                let goal_ty = instantiate_solved_metas(ctx, &p.goal_ty);
                let outer = ctx.replace_locals(p.locals);
                super::tactic_block::run_block(ctx, &p.block, &goal_ty, p.proof_id);
                ctx.replace_locals(outer);
            }
        }
        let nested_failed = with_session(|s| s.nested_failed.take()).flatten();
        let result = match nested_failed {
            Some(error) if result.is_ok() => Err(error),
            _ => result,
        };
        let mut types = HashMap::new();
        let elaborated = result.map(|e| {
            let e = instantiate_solved_metas(ctx, &e);
            hole_types(ctx, &e, expected, &mut types);
            e
        });
        let session = SESSIONS.with(|s| s.borrow_mut().pop()).unwrap_or_default();
        ctx.replace_locals(saved);
        let expr = elaborated.map_err(|e| {
            let message = format!("{e}");
            let cert = match &e {
                // A limit of OxiLean: the step is the named outcome, never the user's error.
                super::types::ElabError::Limit(_) => {
                    crate::tactic::trace::term::note_term_unsupported(&message);
                    None
                }
                super::types::ElabError::User(u) => Some(u.cert.clone()),
            };
            // Where Lean reports it: at the innermost node of the term the error left, when
            // that is a part of the term or the term itself is unresolved (an unknown name, an
            // unknown field, a `by` cut by a comment that never ends: Lean reports it at the
            // `by`); an error of the whole term against the expected type stays at the tactic.
            let inner = super::error_span::last()
                .map(|r| r.report)
                .filter(|s| term.span.start <= s.start && s.end <= term.span.end);
            let whole = (term.span.start, term.span.end);
            let at = match inner {
                Some(s) if (s.start, s.end) != whole => Some(s),
                _ if matches!(
                    e.cert_kind(),
                    Some(
                        crate::verdict::CertKind::UnknownName
                            | crate::verdict::CertKind::NoSuchField
                            | crate::verdict::CertKind::Confirmed(
                                crate::verdict::ConfirmedClass::ByCutByComment
                            )
                    )
                ) =>
                {
                    Some(term.span.clone())
                }
                _ => None,
            };
            if let Some(cert) = cert {
                crate::tactic::trace::term::note_term_error(&message, at, cert);
            }
            message
        })?;
        let local_types: HashMap<FVarId, Expr> = goal
            .hypotheses
            .iter()
            .enumerate()
            .filter_map(|(i, (_, ty))| hyp_fvar(goal, i).map(|f| (f, ty.clone())))
            .chain(session.placeholders.iter().cloned())
            .collect();
        let expr = infer_universe_levels_in(env, &expr, &local_types);
        let mut ids = Vec::new();
        metas_in(&expr, start_meta, &mut ids);
        let mut holes = Vec::new();
        let mut natural_holes = 0;
        // The natural metavariables (implicit arguments nothing determined yet, `?p` of
        // `Exists.intro 0`) with their types: the term's type mentions them, as in Lean, where
        // `apply` then assigns them by unifying the conclusion with the goal.
        let mut naturals: Vec<(FVarId, Expr)> = Vec::new();
        for id in ids {
            let logged = session.holes.iter().find(|(_, h, _)| *h == id);
            let text = logged.map(|(span, _, _)| text_at(source.0, source.1.start, span));
            let synthetic = text.as_deref().is_some_and(|t| t.starts_with('?'));
            if !synthetic {
                natural_holes += 1;
                if let Some(t) = types.get(&id) {
                    naturals.push((FVarId(MVAR_OFFSET + id), instantiate_solved_metas(ctx, t)));
                }
                continue;
            }
            let name = text
                .as_deref()
                .map(|t| t.trim_start_matches('?').to_string())
                .filter(|n| n != "_" && !n.is_empty());
            let ty = types
                .get(&id)
                .cloned()
                .or_else(|| logged.map(|(_, _, t)| t.clone()))
                .ok_or_else(|| "cannot determine the type of a `?_` hole".to_string())?;
            // Lean: the hole's type is `?p 0` (the binder's domain, with the implicit `?p` of
            // the constant still a metavariable), and `instantiateMVars` beta-reduces it once
            // `?p := fun n => n = n` is assigned: the goal is `0 = 0`. OxiLean has already put
            // the value in, so the head is reduced here.
            let ty = head_beta(&instantiate_solved_metas(ctx, &ty));
            holes.push((Expr::FVar(FVarId(MVAR_OFFSET + id)), ty, name));
        }
        let ty = {
            let mut extra: Vec<(FVarId, Expr)> = session.placeholders.clone();
            for (m, t, _) in &holes {
                if let Expr::FVar(f) = m {
                    extra.push((*f, t.clone()));
                }
            }
            let mut tc = goal_checker(env, goal, &extra);
            tc.infer_type(&expr).ok().or_else(|| {
                extra.extend(naturals.iter().cloned());
                goal_checker(env, goal, &extra).infer_type(&expr).ok()
            })
        };
        Ok(ElabTerm {
            expr,
            ty,
            holes,
            placeholders: session.placeholders,
            natural_holes,
        })
    }
}

/// `e` with its head beta-reduced (`(fun x => b) a` to `b[a/x]`, repeated while the head is a
/// lambda applied to an argument), as Lean's `Expr.headBeta`.
pub(crate) fn head_beta(e: &Expr) -> Expr {
    let mut args = Vec::new();
    let mut head = e;
    while let Expr::App(f, a) = head {
        args.push(a.as_ref().clone());
        head = f;
    }
    if !matches!(head, Expr::Lam(..)) || args.is_empty() {
        return e.clone();
    }
    let mut fun = head.clone();
    while let (Expr::Lam(_, _, _, body), Some(arg)) = (&fun, args.last()) {
        fun = oxilean_kernel::instantiate(body, arg);
        args.pop();
    }
    args.into_iter().rev().fold(fun, |acc, a| {
        Expr::App(oxilean_kernel::Node::new(acc), oxilean_kernel::Node::new(a))
    })
}
