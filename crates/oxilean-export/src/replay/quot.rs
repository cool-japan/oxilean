//! Quotients: the four primitives of Lean's `add_quot`, a `quot` record held
//! against them, and the `Quot.sound` axiom.

use oxilean_kernel::env::quot_lean::quot_constants;
use oxilean_kernel::env::{
    canonical_quot_sound_level_params, canonical_quot_sound_type, quot_sound_name, KernelEnv,
    KernelEnvMut,
};
use oxilean_kernel::instantiate::instantiate_type_lparams;
use oxilean_kernel::{
    same_up_to_binders, AxiomVal, ConstantInfo, Expr, Level, Name, QuotVal, TypeChecker,
};

use super::compare::{first_difference, Sharing};
use super::{refuse_if_unfinished, SeamFailure};

/// Replay one `quot` record.
///
/// The **first** accepted quot record makes the kernel add the four primitives
/// (`Quot`, `Quot.mk`, `Quot.lift`, `Quot.ind`) as Lean's `add_quot` makes
/// them (`oxilean_kernel::env::quot_lean`; it requires `Eq` to be declared
/// first, with the type `add_quot` assumes). Every quot record — the
/// triggering one included — is then held against the primitive of its name
/// at the strength `sharing` (`compare::first_difference`); a record that is
/// not the kernel's primitive is a rejection. The record itself is never
/// installed.
///
/// **Whole or not at all**: the primitives go into the environment after the
/// record that makes the kernel add them has been compared and the budget
/// and the environment's storage have been asked, so a first record that is not accepted leaves nothing.
#[allow(clippy::result_large_err)] // KernelError is large; replay is not a hot error path
pub(super) fn replay_quot_core<E: KernelEnvMut>(
    env: &mut E,
    qv: &QuotVal,
    sharing: Sharing,
) -> Result<(), SeamFailure> {
    if env.quot_initialized() {
        compare_record(env.find(&qv.common.name), qv, sharing)?;
        return refuse_if_unfinished(&*env).map_err(SeamFailure::Kernel);
    }
    // The kernel's own error, so that an `Eq` that failed earlier in the file
    // is recognized as the cause (`Replayer::map_failure`).
    let checked = quot_constants(&*env).map_err(SeamFailure::Kernel)?;
    let made = checked
        .constants()
        .iter()
        .find(|ci| *ci.name() == qv.common.name);
    compare_record(made, qv, sharing)?;
    refuse_if_unfinished(&*env).map_err(SeamFailure::Kernel)?;
    env.add_checked(checked).map_err(|e| {
        SeamFailure::Reason(format!("cannot initialize quotients: add_quot: {e:?}"))
    })?;
    env.mark_quot_initialized();
    Ok(())
}

/// The record `qv` is the primitive `made` of its name.
#[allow(clippy::result_large_err)]
fn compare_record(
    made: Option<&ConstantInfo>,
    qv: &QuotVal,
    sharing: Sharing,
) -> Result<(), SeamFailure> {
    let Some(made @ ConstantInfo::Quotient(_)) = made else {
        return Err(SeamFailure::Reason(format!(
            "quot record '{}' does not name a quotient primitive of the kernel",
            qv.common.name
        )));
    };
    let record = ConstantInfo::Quotient(qv.clone());
    if let Some(diff) = first_difference(&record, made, sharing) {
        return Err(SeamFailure::Reason(format!(
            "quot record '{}' is not the primitive Lean's kernel makes ({} sharing): {diff}",
            oxilean_kernel::escaped_name(&qv.common.name),
            sharing
        )));
    }
    Ok(())
}

/// Instantiate `ty`'s level parameters `from` with the caller-supplied
/// parameter names `to`, or `None` if `to` is not a same-length list of
/// distinct names (level parameter lists with duplicates are ill-formed and
/// must not silently collapse distinct canonical parameters).
fn align_level_params(ty: &Expr, from: &[Name], to: &[Name]) -> Option<Expr> {
    if to.len() != from.len() {
        return None;
    }
    for (i, n) in to.iter().enumerate() {
        if to[..i].contains(n) {
            return None;
        }
    }
    let levels: Vec<Level> = to.iter().cloned().map(Level::param).collect();
    Some(instantiate_type_lparams(ty, from, levels.as_slice()))
}

/// Whether a type that arrived from outside is the type `kernel`: the same
/// as written (up to binder names and infos), or a closed term that is a
/// type in `env` and — only then — definitionally equal to it (the rule of
/// `oxilean_kernel::supplied_type_matches`, over any [`KernelEnv`]).
fn supplied_type_matches(env: &dyn KernelEnv, kernel: &Expr, supplied: &Expr) -> bool {
    if same_up_to_binders(kernel, supplied) {
        return true;
    }
    if oxilean_kernel::expr_util::has_any_fvar(supplied)
        || oxilean_kernel::expr_util::has_loose_bvars(supplied)
    {
        return false;
    }
    let mut tc = TypeChecker::new(env);
    tc.ensure_sort(supplied).is_ok() && tc.is_def_eq(kernel, supplied)
}

/// If `av` declares the quotient soundness axiom `Quot.sound`, validate its
/// type against the kernel's canonical form (see
/// [`oxilean_kernel::env::canonical_quot_sound_type`]):
///
/// ```text
/// ∀ {α : Sort u} {r : α → α → Prop} {a b : α},
///     r a b → Quot.mk r a = Quot.mk r b
/// ```
///
/// Returns `Some(reason)` if the axiom claims the trusted `Quot.sound` name
/// with a non-canonical type (or before the `#QUOT` primitives exist), and
/// `None` for every other axiom (or a canonical `Quot.sound`). (Lean's
/// kernel checks `Quot.sound` as any axiom; OxiLean holds the name its
/// reducer trusts to the canonical statement.)
pub(super) fn validate_quot_sound_axiom(env: &dyn KernelEnv, av: &AxiomVal) -> Option<String> {
    if av.common.name != quot_sound_name() {
        return None;
    }
    if !env.quot_initialized() {
        return Some(
            "axiom 'Quot.sound' requires the #QUOT primitives to be initialized first".into(),
        );
    }
    let canonical_params = canonical_quot_sound_level_params();
    let Some(aligned) = align_level_params(
        &canonical_quot_sound_type(),
        &canonical_params,
        &av.common.level_params,
    ) else {
        return Some(format!(
            "axiom 'Quot.sound' declares universe parameters {:?}, expected {} distinct parameter(s)",
            av.common.level_params,
            canonical_params.len()
        ));
    };
    // As written, or type-checked first and then definitionally equal: the
    // axiom's type is not handed to definitional equality unchecked. (The
    // kernel checks it once more when the axiom is added.)
    if !supplied_type_matches(env, &aligned, &av.common.ty) {
        return Some(
            "axiom 'Quot.sound' does not have the canonical quotient soundness type".into(),
        );
    }
    None
}
