//! Elaboration of `alias` declarations, and the sentence of the declaration forms OxiLean does
//! not elaborate.
//!
//! `alias new := old` for a constant `old` of the environment is a definition `new := old` with
//! the type of `old`; the iff form of `alias` and an `alias` whose target is not in the
//! environment are explicit [`DeclElabError::Limit`]s. `structure`, `class`, `class inductive`,
//! `inductive`, `instance`, `deriving instance` and `mutual` are named outcomes of
//! [`super::not_elaborated`]: nothing of them is added to the environment.

use crate::context::ElabContext;
use crate::elaborate::elaborate_expr;
use oxilean_kernel::{Environment, Expr, Level, Name};
use oxilean_parse::{
    AliasNames, AttributeKind, Binder, BinderKind, Constructor, DeclModifier, FieldDecl, Located,
    StructCtor, StructParent, SurfaceExpr,
};

use super::functions::register_univ_params_ctx;
use super::types::{DeclElabError, PendingDecl};

/// An [`DeclElabError::Limit`] for `what` in declaration `name`.
fn unsupported(what: &str, name: &str) -> DeclElabError {
    DeclElabError::not_elaborated(format!(
        "OxiLean does not elaborate {what} yet (in '{name}')"
    ))
}

/// Elaborate `alias new := old`: a definition `new := old` with the type
/// and universe parameters of `old`, which must be in the environment.
pub(super) fn elaborate_alias(
    env: &Environment,
    names: &AliasNames,
    target: &str,
) -> Result<PendingDecl, DeclElabError> {
    let new_name = match names {
        AliasNames::Single(name) => name,
        AliasNames::Iff { .. } => {
            return Err(unsupported("iff aliases (`alias ⟨mp, mpr⟩ := h`)", target));
        }
    };
    let target_name = Name::from_str(target);
    let (ty, level_params) = if let Some(info) = env.find(&target_name) {
        (info.ty().clone(), info.level_params().to_vec())
    } else if let Some(decl) = env.get(&target_name) {
        (decl.ty().clone(), decl.univ_params().to_vec())
    } else {
        return Err(DeclElabError::Limit(crate::verdict::Limit::new(
            crate::verdict::LimitKind::CouldNotCheck,
            format!(
                "alias '{new_name}': OxiLean's environment has no constant '{target}', and \
                 OxiLean does not load Lean's library, so it cannot tell whether Lean has it"
            ),
        )));
    };
    let levels = level_params.into_iter().map(Level::param).collect();
    Ok(PendingDecl::Definition {
        name: Name::from_str(new_name),
        ty,
        val: Expr::Const(target_name, levels),
        attrs: vec![],
    })
}
