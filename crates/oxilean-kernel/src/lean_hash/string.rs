//! Lean's `String.hash`.

use super::mix::{MURMUR_M, MURMUR_R};

/// The seed `lean_string_hash` passes to `hash_str` (`src/runtime/object.cpp:2599-2603`).
pub const STRING_HASH_SEED: u64 = 11;

/// MurmurHash64A by Austin Appleby, as Lean's runtime has it: a port of `MurmurHash64A`
/// (`src/runtime/hash.cpp:15-55`), reached through `hash_str` (`hash.cpp:57-59`).
/// The 8-byte blocks are read little-endian (`memcpy` on the little-endian targets Lean
/// supports). A `const fn`, so that fixed names (the legacy `_uniq` prefix) hash at compile time.
#[must_use]
pub const fn murmur_hash64a(data: &[u8], seed: u64) -> u64 {
    let len = data.len();
    let mut h = seed ^ (len as u64).wrapping_mul(MURMUR_M);
    let full = len / 8 * 8;
    let mut i = 0;
    while i < full {
        let k0 = u64::from_le_bytes([
            data[i],
            data[i + 1],
            data[i + 2],
            data[i + 3],
            data[i + 4],
            data[i + 5],
            data[i + 6],
            data[i + 7],
        ]);
        let mut k = k0.wrapping_mul(MURMUR_M);
        k ^= k >> MURMUR_R;
        k = k.wrapping_mul(MURMUR_M);
        h ^= k;
        h = h.wrapping_mul(MURMUR_M);
        i += 8;
    }
    let rem = len & 7;
    if rem != 0 {
        // `switch (len & 7)` with fall-through: tail byte j is XORed in at shift 8 * j, then
        // one multiply.
        let mut j = rem;
        while j > 0 {
            j -= 1;
            h ^= (data[full + j] as u64) << (8 * j);
        }
        h = h.wrapping_mul(MURMUR_M);
    }
    h ^= h >> MURMUR_R;
    h = h.wrapping_mul(MURMUR_M);
    h ^= h >> MURMUR_R;
    h
}

/// Lean `String.hash` (`@[extern "lean_string_hash"]`): a port of `lean_string_hash`
/// (`src/runtime/object.cpp:2599-2603`): MurmurHash64A of the UTF-8 bytes (without the
/// terminating NUL) with seed 11.
#[inline]
#[must_use]
pub const fn string_hash(s: &str) -> u64 {
    murmur_hash64a(s.as_bytes(), STRING_HASH_SEED)
}
