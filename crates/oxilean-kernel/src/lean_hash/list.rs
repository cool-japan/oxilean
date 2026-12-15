//! Lean's `Hashable (List α)` (and `Hashable (Array α)`, which is the same fold).

use super::mix::mix_hash;

/// The start value of the fold (`Init/Data/Hashable.lean:37-41`).
pub const LIST_HASH_SEED: u64 = 7;

/// `hash as = as.foldl (fun r a => mixHash r (hash a)) 7` (`Init/Data/Hashable.lean:37-38`), given
/// the elements' hashes in list order. `Expr.data` uses it for the level list of `const`
/// (`Lean/Expr.lean:483`).
#[inline]
#[must_use]
pub fn list_hash(element_hashes: impl IntoIterator<Item = u64>) -> u64 {
    element_hashes.into_iter().fold(LIST_HASH_SEED, mix_hash)
}
