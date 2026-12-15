//! Lean's `Literal.hash`.

use super::mix::mix_hash;
use super::string::string_hash;
use crate::bignat::BigNat;
use crate::Literal;

/// Lean `Literal.natHash` (`@[extern "lean_nat_hash"]`, `Lean/Expr.lean:27-32`): a port of
/// `lean_nat_hash` (`src/include/lean/lean.h:1889`): the value itself for a scalar, otherwise
/// `lean_nat_big_hash` (`src/runtime/object.cpp:1728-1730`) = `mpz::hash64`
/// (`src/runtime/mpz.cpp:254-257`, `929-930`) = `hash_digits` (`mpz.cpp:22-34`): the number's
/// 64-bit words `w₀, …, wₖ` (low first, `wₖ ≠ 0`), `w₀` if `k = 0`, else
/// `mix(… mix(mix(w₀, w₁), w₂) …, wₖ)` with `lean_uint64_mix_hash`. The two cases agree, so the
/// result does not depend on where Lean's scalar range ends; 0 (no word) hashes to 0.
///
/// Not `Hashable Nat` (`n mod 2^64`, see `nat.rs`): they differ at and above 2^64.
#[must_use]
pub fn nat_literal_hash(n: &BigNat) -> u64 {
    let mut words = n.as_limbs().iter().copied();
    match words.next() {
        None => 0,
        Some(first) => words.fold(first, mix_hash),
    }
}

/// Lean `Literal.hash` (`Lean/Expr.lean:34-36`): `natVal v => Literal.natHash v`,
/// `strVal v => hash v` (`String.hash`).
#[inline]
#[must_use]
pub fn literal_hash(lit: &Literal) -> u64 {
    match lit {
        Literal::Nat(n) => nat_literal_hash(n),
        Literal::Str(s) => string_hash(s),
    }
}
