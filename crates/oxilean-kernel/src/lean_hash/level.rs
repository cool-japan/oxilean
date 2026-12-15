//! The hash part of Lean's `Level.data`.
//!
//! `Level.data` is a computed field (`Lean/Level.lean:96-107`) built by `Level.mkData`
//! (`@[extern "lean_level_mk_data"]`, `src/kernel/level.cpp:42-50`), which keeps only the low
//! 32 bits of the hash it is given; `Level.hash` (`Level.lean:112`) reads them back
//! (`Level.Data.hash = c.toUInt32.toUInt64`, `Level.lean:34-35`). So every level's hash is a
//! 32-bit value, and a parent mixes its children's 32-bit hashes widened to 64 bits.
//!
//! The depth (24 bits) and the two flags of `Level.Data` are not ported: the kernel's level
//! cell keeps only the hash (decision K1.e; a later unit that needs `Level.depth` adds it).

use super::mix::{mix_hash, to_u32};

/// `Level.data .zero = mkData 2221` (`Lean/Level.lean:97`).
pub const LEVEL_ZERO_HASH: u32 = 2221;

/// `.succ u => mkData (mixHash 2243 u.data.hash)` (`Lean/Level.lean:100`), truncated by
/// `lean_level_mk_data` (`level.cpp:48`).
#[inline]
#[must_use]
pub const fn level_succ_hash(u: u32) -> u32 {
    to_u32(mix_hash(2243, u as u64))
}

/// `.max u v => mkData (mixHash 2251 (mixHash u.data.hash v.data.hash))` (`Lean/Level.lean:101`).
#[inline]
#[must_use]
pub const fn level_max_hash(u: u32, v: u32) -> u32 {
    to_u32(mix_hash(2251, mix_hash(u as u64, v as u64)))
}

/// `.imax u v => mkData (mixHash 2267 (mixHash u.data.hash v.data.hash))` (`Lean/Level.lean:103`).
#[inline]
#[must_use]
pub const fn level_imax_hash(u: u32, v: u32) -> u32 {
    to_u32(mix_hash(2267, mix_hash(u as u64, v as u64)))
}

/// `.param name => mkData (mixHash 2239 (hash name))` (`Lean/Level.lean:99`), given `Name.hash name`.
#[inline]
#[must_use]
pub const fn level_param_hash(name_hash: u64) -> u32 {
    to_u32(mix_hash(2239, name_hash))
}

/// `.mvar mvarId => mkData (mixHash 2237 (hash mvarId))` (`Lean/Level.lean:98`), given
/// `hash mvarId` (the derived `Hashable` of `LMVarId`, see `ids.rs`).
#[inline]
#[must_use]
pub const fn level_mvar_hash(id_hash: u64) -> u32 {
    to_u32(mix_hash(2237, id_hash))
}

/// The largest depth `Level.Data` can hold: 24 bits; `lean_level_mk_data` panics above it
/// ("universe level depth is too big", `src/kernel/level.cpp:46-47`).
pub const LEVEL_DEPTH_MAX: u32 = (1 << 24) - 1;

/// Lean `Level.mkData` (`Lean/Level.lean:49-50`, `@[extern "lean_level_mk_data"]`): a port of
/// `lean_level_mk_data` (`src/kernel/level.cpp:42-50`): the low 32 bits of the hash, `hasMVar`
/// at bit 32, `hasParam` at bit 33, the depth at bits 40-63. `None` where Lean panics (a depth
/// above 2^24 - 1). The kernel's level cell keeps only the hash (decision K1.e); this assembles
/// the whole word for a caller that has the other facts.
#[must_use]
pub const fn level_mk_data(hash: u64, depth: u32, has_mvar: bool, has_param: bool) -> Option<u64> {
    if depth > LEVEL_DEPTH_MAX {
        return None;
    }
    Some(
        (to_u32(hash) as u64)
            + ((has_mvar as u64) << 32)
            + ((has_param as u64) << 33)
            + ((depth as u64) << 40),
    )
}
