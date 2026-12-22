//! Inductive families: a bundle replayed through the port of Lean's
//! `add_inductive` (`oxilean_kernel::inductive::lean`), its records held
//! against what the kernel made, the kernel's constants installed.

use std::collections::HashMap;

use oxilean_kernel::env::KernelEnvMut;
use oxilean_kernel::inductive::lean::{add_inductive, InductiveDecl};
use oxilean_kernel::{escaped_name, ConstantInfo, KernelError, Name};

use super::compare::{first_difference, Sharing};
use super::{refuse_if_unfinished, SeamFailure};
use crate::model::InductiveBundle;

/// Replay one `inductive` bundle (a whole mutual block).
///
/// Lean's replay makes the declaration of the block from its records — the
/// universe parameters and the number of parameters of the first type, each
/// type's name and type, its constructors' names (in the order the type
/// lists them) and types, the unsafe flag — and adds it with Lean's
/// `add_inductive`, which checks it and constructs everything else: the
/// counts and flags of the types and constructors, and the recursors (and,
/// for a nested block, the auxiliary recursors `<first type>.rec_<i>`). This
/// replay does the same with the kernel's port of `add_inductive`
/// (`oxilean_kernel::inductive::lean::add_inductive`), then holds **every**
/// record of the bundle against the constant of its name the kernel made, at
/// the strength `sharing` (`compare`): one record per constant made, no
/// record of a constant not made, every one of Lean's fields the same
/// (`is_prop`, not one of Lean's fields, excepted). Only then are the
/// kernel's constants installed, as one group; the records are dropped.
///
/// **Whole or not at all**: nothing of a bundle that fails anywhere is
/// installed.
#[allow(clippy::result_large_err)] // KernelError is large; replay is not a hot error path
pub(super) fn replay_inductive_core<E: KernelEnvMut>(
    env: &mut E,
    b: &InductiveBundle,
    sharing: Sharing,
) -> Result<(), SeamFailure> {
    let decl = InductiveDecl::from_constants(&b.types, &b.ctors).map_err(SeamFailure::Kernel)?;
    let checked = add_inductive(&*env, &decl).map_err(SeamFailure::Kernel)?;
    compare_bundle(b, checked.constants(), sharing)?;
    // The comparison clones every record: it charges the budget too.
    refuse_if_unfinished(&*env).map_err(SeamFailure::Kernel)?;
    env.add_checked(checked).map_err(|e| {
        SeamFailure::Kernel(KernelError::Other(format!(
            "inductive bundle '{}': {e:?}",
            bundle_name(b)
        )))
    })
}

/// Every record of `b` is the constant of its name in `made`, and every
/// constant of `made` has its record.
#[allow(clippy::result_large_err)]
fn compare_bundle(
    b: &InductiveBundle,
    made: &[ConstantInfo],
    sharing: Sharing,
) -> Result<(), SeamFailure> {
    let by_name: HashMap<&Name, &ConstantInfo> = made.iter().map(|ci| (ci.name(), ci)).collect();
    let records: Vec<ConstantInfo> = b
        .types
        .iter()
        .cloned()
        .map(ConstantInfo::Inductive)
        .chain(b.ctors.iter().cloned().map(ConstantInfo::Constructor))
        .chain(b.recs.iter().cloned().map(ConstantInfo::Recursor))
        .collect();
    let mut seen: HashMap<&Name, ()> = HashMap::new();
    for record in &records {
        let name = record.name();
        let spelled = escaped_name(name);
        if seen.insert(name, ()).is_some() {
            return Err(SeamFailure::Reason(format!(
                "inductive bundle '{}' has two records of '{spelled}'",
                bundle_name(b)
            )));
        }
        let Some(kernel) = by_name.get(name) else {
            return Err(SeamFailure::Reason(format!(
                "record '{spelled}' of inductive bundle '{}' is not a constant Lean's kernel \
                 makes for this declaration",
                bundle_name(b)
            )));
        };
        if let Some(diff) = first_difference(record, kernel, sharing) {
            return Err(SeamFailure::Reason(format!(
                "record '{spelled}' is not the constant Lean's kernel makes ({sharing} sharing): \
                 {diff}"
            )));
        }
    }
    if let Some(missing) = made.iter().find(|ci| !seen.contains_key(ci.name())) {
        return Err(SeamFailure::Reason(format!(
            "inductive bundle '{}' has no record of '{}', which Lean's kernel makes for this \
             declaration",
            bundle_name(b),
            escaped_name(missing.name())
        )));
    }
    Ok(())
}

/// The name a bundle is reported under: its first type's.
fn bundle_name(b: &InductiveBundle) -> String {
    b.types
        .first()
        .map(|t| escaped_name(&t.common.name))
        .unwrap_or_default()
}
