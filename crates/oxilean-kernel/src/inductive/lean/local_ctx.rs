//! The parts of Lean's `local_ctx` (`src/kernel/local_ctx.cpp`) and
//! `name_generator` (`src/util/name_generator.h`) the port of the inductive
//! construction needs: free variables with a user name, a type and a binder
//! info; closing a term over some of them (`mk_pi`, `mk_lambda`); and a type
//! checker over them (Lean's `type_checker(env, lctx, ...)`, built afresh for
//! every call as `inductive.cpp:202` does).
//!
//! A Lean free variable is named by the name generator; here it is a
//! [`FVarId`] from one [`NameGenerator`] per `add_inductive` call, so the free
//! variables of the nested elimination, of the construction and of the
//! restoration never collide.

use std::collections::HashMap;

use super::terms::abstract_fvars;
use crate::env::KernelEnv;
use crate::{BinderInfo, Expr, FVarId, Name, Node, TypeChecker};

/// Lean `name_generator` (`src/util/name_generator.h`): fresh free variables.
///
/// Lean gives the construction and the nested elimination generators with
/// different prefixes (`_ind_fresh`, `_nested_fresh`, `inductive.cpp:1372-1394`),
/// so their variables never coincide; here they start at different numbers
/// ([`NameGenerator::for_inductive`], [`NameGenerator::for_nested`]).
#[derive(Clone, Debug, Default)]
pub struct NameGenerator {
    next: u64,
}

/// The first variable of the nested elimination's generator: far above any
/// number the construction's generator reaches, and below the numbers the
/// kernel's def-eq checker opens binders with.
const NESTED_FRESH_BASE: u64 = 1 << 40;

impl NameGenerator {
    /// A generator whose first variable is `0`.
    #[must_use]
    pub fn new() -> Self {
        Self { next: 0 }
    }
    /// Lean `name_generator(*g_ind_fresh)` (`inductive.cpp:194`).
    #[must_use]
    pub fn for_inductive() -> Self {
        Self::new()
    }
    /// Lean `name_generator(*g_nested_fresh)` (`inductive.cpp:991`).
    #[must_use]
    pub fn for_nested() -> Self {
        Self {
            next: NESTED_FRESH_BASE,
        }
    }
    /// Lean `name_generator::next`.
    pub fn next_fvar(&mut self) -> FVarId {
        let id = FVarId::new(self.next);
        self.next += 1;
        id
    }
}

/// Lean `local_decl` (`src/kernel/local_ctx.h`) without a value: the port
/// never makes a let-bound local.
#[derive(Clone, Debug)]
pub struct LocalDecl {
    /// The free variable.
    pub fvar: FVarId,
    /// Lean `get_user_name`.
    pub user_name: Name,
    /// Lean `get_type`.
    pub ty: Expr,
    /// Lean `get_info`.
    pub bi: BinderInfo,
}

/// Lean `local_ctx` (`src/kernel/local_ctx.cpp`), declarations in the order
/// they were made.
#[derive(Clone, Debug, Default)]
pub struct LocalCtx {
    decls: Vec<LocalDecl>,
    index: HashMap<FVarId, usize>,
    /// The types by the variable's number, as the kernel's checker is seeded
    /// with them (`TypeChecker::with_fvar_types`).
    types: HashMap<u64, Expr>,
}

impl LocalCtx {
    /// An empty context.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lean `local_ctx::mk_local_decl(ngen, user_name, type, bi)`
    /// (`src/kernel/local_ctx.cpp`): a new free variable, returned as a term.
    pub fn mk_local_decl(
        &mut self,
        ngen: &mut NameGenerator,
        user_name: Name,
        ty: Expr,
        bi: BinderInfo,
    ) -> Expr {
        let fvar = ngen.next_fvar();
        self.index.insert(fvar, self.decls.len());
        self.types.insert(fvar.raw(), ty.clone());
        self.decls.push(LocalDecl {
            fvar,
            user_name,
            ty,
            bi,
        });
        Expr::FVar(fvar)
    }

    /// Lean `local_ctx::get_local_decl` for a free variable term.
    #[must_use]
    pub fn get_local_decl(&self, fvar: &Expr) -> Option<&LocalDecl> {
        match fvar {
            Expr::FVar(id) => self.index.get(id).and_then(|&i| self.decls.get(i)),
            _ => None,
        }
    }

    /// Lean `local_ctx::mk_binding` (`src/kernel/local_ctx.cpp:67-90`) for
    /// declarations without values: `b` abstracted over `fvars`, then each
    /// variable's binder from the innermost out, its type abstracted over the
    /// variables before it, under its user name and binder info.
    ///
    /// # Errors
    /// A term in `fvars` that is not a free variable of this context.
    pub fn mk_binding(&self, fvars: &[Expr], b: &Expr, is_lambda: bool) -> Result<Expr, String> {
        let ids = fvar_ids(fvars)?;
        let mut r = abstract_fvars(b, &ids);
        for i in (0..ids.len()).rev() {
            let decl = self
                .index
                .get(&ids[i])
                .and_then(|&k| self.decls.get(k))
                .ok_or_else(|| format!("unknown free variable {:?} in mk_binding", ids[i]))?;
            let ty = abstract_fvars(&decl.ty, &ids[..i]);
            r = if is_lambda {
                Expr::Lam(decl.bi, decl.user_name.clone(), Node::new(ty), Node::new(r))
            } else {
                Expr::Pi(decl.bi, decl.user_name.clone(), Node::new(ty), Node::new(r))
            };
        }
        Ok(r)
    }

    /// Lean `local_ctx::mk_pi(fvars, e)`.
    ///
    /// # Errors
    /// As [`Self::mk_binding`].
    pub fn mk_pi(&self, fvars: &[Expr], e: &Expr) -> Result<Expr, String> {
        self.mk_binding(fvars, e, false)
    }

    /// Lean `local_ctx::mk_lambda(fvars, e)`.
    ///
    /// # Errors
    /// As [`Self::mk_binding`].
    pub fn mk_lambda(&self, fvars: &[Expr], e: &Expr) -> Result<Expr, String> {
        self.mk_binding(fvars, e, true)
    }

    /// Lean `type_checker(env, lctx, ...)`: a new checker over `env` whose
    /// local context holds every variable of this context (each call builds
    /// a fresh one, so no cache spans two calls, as `inductive.cpp:202`).
    #[must_use]
    pub fn tc<'e>(&self, env: &'e dyn KernelEnv) -> TypeChecker<'e> {
        TypeChecker::with_fvar_types(env, &self.types)
    }
}

/// The free variables of `fvars`.
fn fvar_ids(fvars: &[Expr]) -> Result<Vec<FVarId>, String> {
    fvars
        .iter()
        .map(|e| match e {
            Expr::FVar(id) => Ok(*id),
            other => Err(format!(
                "mk_binding over a term that is not a free variable: {other:?}"
            )),
        })
        .collect()
}
