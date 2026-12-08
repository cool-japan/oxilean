//! A command whose term failed to elaborate is still declared, as Lean's `exceptionToSorry`
//! does (checked with real Lean 4.37, files under the handover's `tui-2j-work/leancheck/`):
//! - a failing body (`def f : Nat := fooBar`): one error at the term; `f : Nat` is added with a
//!   synthetic sorry for its value; no "declaration uses `sorry`" warning; later commands use
//!   `f` (`#print axioms` shows `sorryAx`);
//! - a failing type of a definition (`def g : FooType := 1`): `g : sorry` is added;
//! - a failing binder type (`def h (x : BarType) : Nat := 0`): Lean adds `h (x : sorry) : Nat`;
//!   OxiLean adds `h : sorry` (the whole type is the placeholder: OxiLean cannot elaborate the
//!   rest of the telescope around a failed binder);
//! - a failing type of a theorem: Lean runs the proof on `⊢ sorry` and then does not add the
//!   theorem (the kernel reports it unknown at a later use). OxiLean does not add it either, and
//!   does not run its `by` blocks on a goal it cannot state.
//!
//! The sorry is [`crate::admit::session::failed_term`] ([`crate::admit::AdmitReason::ElabError`]):
//! the declaration's status is `Admitted` with that reason, and its error diagnostic stays, so a
//! command that promises verification still fails on it.

use crate::admit::session;
use crate::elab_decl::{elaborate_decl_located, DeclElabError, LocatedDeclElabError, PendingDecl};
use crate::elaborate::ElabError;
use oxilean_kernel::{Environment, Expr, Level, Name, TypeChecker};
use oxilean_parse::{Decl, Located, PositionMap, Span, SurfaceExpr};

/// The declaration to add for `surface` after its elaboration failed with `failed`, or `None`
/// when Lean adds nothing either (or the failure is not a term's).
pub(super) fn recover(
    env: &Environment,
    surface: &Decl,
    failed: &LocatedDeclElabError,
    positions: &PositionMap,
) -> Option<PendingDecl> {
    if !session::enabled_for(env)
        || matches!(failed.error, DeclElabError::Limit(_))
        || failed.error.cert_kind() == Some(crate::verdict::CertKind::DuplicateName)
        || crate::elab_decl::is_tactic_failure(&failed.error)
    {
        return None;
    }
    let bytes = failed.span.as_ref().map(|s| positions.span_to_bytes(s));
    let (name, univ_params, binders, ty, is_theorem) = match surface {
        Decl::Theorem {
            name,
            univ_params,
            binders,
            ty,
            ..
        } => (name, univ_params, binders, Some(ty), true),
        Decl::Definition {
            name,
            univ_params,
            binders,
            ty,
            ..
        } => (name, univ_params, binders, ty.as_ref(), false),
        _ => return None,
    };
    // The header alone: when it elaborates, the body failed.
    let header = ty.and_then(|ty| {
        let probe = Decl::Axiom {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: binders.clone(),
            ty: ty.clone(),
            attrs: Vec::new(),
        };
        match elaborate_decl_located(env, &probe) {
            Ok(PendingDecl::Axiom { ty, .. }) => Some(ty),
            _ => None,
        }
    });
    let kernel_name = Name::str(name);
    match header {
        Some(ty) => {
            let level = sort_level(env, &ty)?;
            let val = session::failed_term(&ty, Some(level), bytes)?;
            Some(if is_theorem {
                PendingDecl::Theorem {
                    name: kernel_name,
                    ty,
                    proof: val,
                    attrs: Vec::new(),
                }
            } else {
                PendingDecl::Definition {
                    name: kernel_name,
                    ty,
                    val,
                    attrs: Vec::new(),
                }
            })
        }
        // The type failed (or there is none to elaborate the body against): Lean does not add
        // a theorem whose type failed.
        None if is_theorem => None,
        None => {
            // `sorry : Type`, and a value of it.
            let ty = session::failed_term(
                &Expr::Sort(Level::succ(Level::zero())),
                Some(Level::succ(Level::succ(Level::zero()))),
                bytes,
            )?;
            let val = session::failed_term(&ty, Some(Level::succ(Level::zero())), None)?;
            Some(PendingDecl::Definition {
                name: kernel_name,
                ty,
                val,
                attrs: Vec::new(),
            })
        }
    }
}

/// The statement-first rule (R3-E8): a declaration whose statement OxiLean could not elaborate,
/// or whose elaborated statement its kernel rejects, shows no step and no goal of its `by`
/// blocks (their goals would be built on a statement Lean may read otherwise). The error is
/// the header's own (with its place), or the named outcome of the kernel's rejection.
pub(super) fn statement_check(
    env: &Environment,
    surface: &Decl,
) -> Result<(), LocatedDeclElabError> {
    let (name, univ_params, binders, ty) = match surface {
        Decl::Theorem {
            name,
            univ_params,
            binders,
            ty,
            ..
        } => (name, univ_params, binders, ty),
        Decl::Definition {
            name,
            univ_params,
            binders,
            ty: Some(ty),
            ..
        } => (name, univ_params, binders, ty),
        _ => return Ok(()),
    };
    let probe = Decl::Axiom {
        name: name.clone(),
        univ_params: univ_params.clone(),
        binders: binders.clone(),
        ty: ty.clone(),
        attrs: Vec::new(),
    };
    let ty = match elaborate_decl_located(env, &probe) {
        Ok(PendingDecl::Axiom { ty, .. }) => ty,
        Ok(_) => return Ok(()),
        Err(located) => return Err(located),
    };
    match TypeChecker::new(env).ensure_sort(&ty) {
        Ok(_) => Ok(()),
        Err(err) => Err(LocatedDeclElabError {
            error: DeclElabError::Limit(crate::verdict::kernel::statement_rejected(
                Some(name.as_str()),
                &err,
            )),
            span: None,
            node: None,
        }),
    }
}

/// The universe level of the type `ty` (`ty : Sort l`), by the kernel.
fn sort_level(env: &Environment, ty: &Expr) -> Option<Level> {
    TypeChecker::new(env).ensure_sort(ty).ok()
}

/// The further errors of a declaration header after its first one, as Lean reports them: Lean's
/// `exceptionToSorry` replaces each failed term by `sorry` and goes on, so every independent
/// error of the header is reported (`xs.foo = xs.foo`: one "Invalid field" error at each `foo`).
/// OxiLean's term elaborator stops at the first error; here the failed term (`first.node`) is
/// replaced by a hole and the header elaborated again, until it elaborates, the failure is not
/// in the header, or the elaborator stops at a construct it does not handle. At most
/// [`MAX_FURTHER_ERRORS`] more.
pub(super) fn further_header_errors(
    env: &Environment,
    surface: &Decl,
    first: &LocatedDeclElabError,
) -> Vec<LocatedDeclElabError> {
    let mut out = Vec::new();
    let (name, univ_params, mut binders, mut ty) = match surface {
        Decl::Theorem {
            name,
            univ_params,
            binders,
            ty,
            ..
        }
        | Decl::Axiom {
            name,
            univ_params,
            binders,
            ty,
            ..
        } => (name, univ_params, binders.clone(), ty.clone()),
        Decl::Definition {
            name,
            univ_params,
            binders,
            ty: Some(ty),
            ..
        } => (name, univ_params, binders.clone(), ty.clone()),
        _ => return out,
    };
    let mut node = first.node.clone();
    while out.len() < MAX_FURTHER_ERRORS {
        let Some(at) = node.take() else { break };
        let replaced = binders
            .iter_mut()
            .filter_map(|b| b.ty.as_deref_mut())
            .any(|t| hole_at(t, &at))
            || hole_at(&mut ty, &at);
        if !replaced {
            break;
        }
        let probe = Decl::Axiom {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: binders.clone(),
            ty: ty.clone(),
            attrs: Vec::new(),
        };
        match elaborate_decl_located(env, &probe) {
            Ok(_) => break,
            Err(e) if e.error.is_unsupported() || e.node.is_none() => break,
            Err(e) => {
                node = e.node.clone();
                out.push(e);
            }
        }
    }
    out
}

/// How many further header errors [`further_header_errors`] reports at most.
pub(super) const MAX_FURTHER_ERRORS: usize = 32;

/// Replaces the subterm of `e` at exactly `at` by a hole; whether there was one.
fn hole_at(e: &mut Located<SurfaceExpr>, at: &Span) -> bool {
    if e.span.start == at.start && e.span.end == at.end {
        e.value = SurfaceExpr::Hole;
        return true;
    }
    if e.span.end <= at.start || at.end <= e.span.start {
        return false;
    }
    e.value.children_mut().into_iter().any(|c| hole_at(c, at))
}

/// The error a failed declaration header really is when its unknown name is one Lean binds as
/// an auto-bound implicit argument (Lean 4.37's defaults `autoImplicit` and
/// `relaxedAutoImplicit`: any unknown atomic identifier of a declaration's header, `β` in
/// `def compose (f : β → γ) …`, becomes an implicit argument). OxiLean does not elaborate them
/// yet: the declaration is unsupported, not the user's error.
pub(super) fn auto_bound_implicit(
    surface: &Decl,
    failed: &LocatedDeclElabError,
) -> Option<ElabError> {
    let name = match failed.error.elab_error()? {
        ElabError::User(u) if u.cert.kind() == crate::verdict::CertKind::UnknownName => {
            match u.subject.as_deref() {
                Some(n) if crate::elaborate::resolve::auto_bound_candidate(n) => n.to_string(),
                _ => return None,
            }
        }
        _ => return None,
    };
    let at = failed.node.as_ref()?;
    let (binders, ty) = match surface {
        Decl::Theorem { binders, ty, .. } | Decl::Axiom { binders, ty, .. } => (binders, Some(ty)),
        Decl::Definition { binders, ty, .. } => (binders, ty.as_ref()),
        _ => return None,
    };
    let inside = |e: &Located<SurfaceExpr>| e.span.start <= at.start && at.end <= e.span.end;
    let in_header =
        binders.iter().filter_map(|b| b.ty.as_deref()).any(inside) || ty.is_some_and(inside);
    in_header.then(|| {
        ElabError::not_elaborated(format!(
            "OxiLean does not elaborate auto-bound implicit arguments yet: Lean binds the unknown \
             name `{name}` of the declaration's header as an implicit argument (`autoImplicit`)"
        ))
    })
}
