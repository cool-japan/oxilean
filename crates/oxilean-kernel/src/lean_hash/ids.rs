//! The derived `Hashable` of Lean's id structures `FVarId`, `MVarId` and `LMVarId`.
//!
//! Each is a one-constructor, one-field structure over a `Name` with `deriving Hashable`
//! (`Lean/Expr.lean:218-220, 266-268`; `Lean/Level.lean:65-67`). The derived instance starts
//! from the constructor index and mixes in each field's hash
//! (`Lean/Elab/Deriving/Hashable.lean:41-55`: `mixHash (hash ctorIdx) (hash field)`, the index
//! being the `Nat` literal 0, whose hash is 0), so `hash id = mixHash 0 (Name.hash id.name)`,
//! not `Name.hash id.name`.

use super::mix::mix_hash;
use super::name::{name_num_hash, name_str_hash, NAME_ANONYMOUS_HASH};

/// `hash (⟨n⟩ : FVarId)` = `hash (⟨n⟩ : MVarId)` = `hash (⟨n⟩ : LMVarId)` =
/// `mixHash 0 (Name.hash n)`, given `Name.hash n` (derived `Hashable`,
/// `Lean/Elab/Deriving/Hashable.lean:41-55`).
#[inline]
#[must_use]
pub const fn id_hash(name_hash: u64) -> u64 {
    mix_hash(0, name_hash)
}

/// `Name.hash` of `_uniq` (`Init/Prelude.lean:4910-4917`), computed at compile time: the prefix
/// of the names Lean's `NameGenerator` hands out (`Init/MetaTypes.lean:15-17`: the default
/// `namePrefix` is the name `_uniq`).
pub const UNIQ_PREFIX_HASH: u64 = name_str_hash(NAME_ANONYMOUS_HASH, "_uniq");

/// `Name.hash` of `_uniq.<i>`: the name of the legacy numeric ids `FVarId(i)` and
/// `LevelMVarId(i)` (decision K1.b: `FVarId::new(i)` becomes the `NameGenerator` form
/// `_uniq.<i>` in step S6.1, so the hash of a legacy id is already the hash of that name and
/// does not change when the id type does). No allocation: the prefix's hash is a constant.
#[inline]
#[must_use]
pub const fn uniq_name_hash(i: u64) -> u64 {
    name_num_hash(UNIQ_PREFIX_HASH, i)
}

/// `hash` of the id whose name is `_uniq.<i>` (the legacy numeric ids, see [`uniq_name_hash`]).
#[inline]
#[must_use]
pub const fn uniq_id_hash(i: u64) -> u64 {
    id_hash(uniq_name_hash(i))
}
