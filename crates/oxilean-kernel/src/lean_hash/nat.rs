//! Lean's `Hashable Nat`: `n mod 2^64`.
//!
//! This is the hash `Expr.data` uses for `bvar` and `proj` indices (`Lean/Expr.lean:484, 492`).
//! It is NOT the hash of a `natVal` literal, which is `lean_nat_hash` (see `literal.rs`); the
//! two differ at and above 2^64.

use crate::bignat::BigNat;

/// `hash (n : Nat) = UInt64.ofNat n` (`Init/Data/Hashable.lean:15-16`), for a number that fits
/// in a `u64` (every kernel index does).
#[inline]
#[must_use]
pub const fn nat_hash_u64(n: u64) -> u64 {
    n
}

/// `hash (n : Nat) = UInt64.ofNat n = n mod 2^64` (`Init/Data/Hashable.lean:15-16`): the lowest
/// 64-bit limb.
#[inline]
#[must_use]
pub fn nat_hash(n: &BigNat) -> u64 {
    n.as_limbs().first().copied().unwrap_or(0)
}
