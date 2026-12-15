//! Lean's hash mixers: `mixHash` and `mixHash32`.

/// The multiplier of `lean_uint64_mix_hash` and of MurmurHash64A
/// (`src/include/lean/lean.h:2416`, `src/runtime/hash.cpp:16`).
pub const MURMUR_M: u64 = 0xc6a4_a793_5bd1_e995;

/// The shift of `lean_uint64_mix_hash` and of MurmurHash64A
/// (`src/include/lean/lean.h:2417`, `src/runtime/hash.cpp:17`).
pub const MURMUR_R: u32 = 47;

/// Lean `mixHash : UInt64 → UInt64 → UInt64` (`Init/Prelude.lean`, `@[extern "lean_uint64_mix_hash"]`),
/// a port of `lean_uint64_mix_hash` (`src/include/lean/lean.h:2415-2423`).
#[inline]
#[must_use]
pub const fn mix_hash(h: u64, k: u64) -> u64 {
    let mut k = k.wrapping_mul(MURMUR_M);
    k ^= k >> MURMUR_R;
    k ^= MURMUR_M;
    let h = h ^ k;
    h.wrapping_mul(MURMUR_M)
}

/// Lean `mixHash32 : UInt32 → UInt32 → UInt32` (`Init/Prelude.lean:4848`, `@[extern "lean_uint32_mix_hash"]`),
/// a port of `lean_uint32_mix_hash` (`src/include/lean/lean.h:2425-2432`).
#[inline]
#[must_use]
pub const fn mix_hash32(h: u32, k: u32) -> u32 {
    let mut k = k.wrapping_mul(0xcc9e_2d51);
    k ^= k >> 15;
    k = k.wrapping_mul(0x1b87_3593);
    let mut h = h ^ k;
    h = h.rotate_left(13);
    h.wrapping_mul(5).wrapping_add(0xe654_6b64)
}

/// Lean `UInt64.toUInt32`: the low 32 bits (`Init/Data/UInt/Basic.lean`, `lean_uint64_to_uint32`).
#[inline]
#[must_use]
pub const fn to_u32(h: u64) -> u32 {
    // Truncation is the point: Lean's `toUInt32` keeps the low 32 bits.
    (h & 0xffff_ffff) as u32
}
