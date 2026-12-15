//! Lean's `Name.hash`.
//!
//! Lean stores the hash inside each name as a computed field; the kernel's
//! [`Name`](crate::Name) does the same (its cell holds the value these
//! functions compute, set where the cell is built).

use super::mix::mix_hash;
use super::string::string_hash;
use crate::bignat::BigNat;

/// `Name.hash .anonymous` (`Init/Prelude.lean:4914`).
pub const NAME_ANONYMOUS_HASH: u64 = 1723;

/// The value `Name.hash` mixes in for a numeric component `v ≥ 2^64` (`Init/Prelude.lean:4916`).
/// The kernel's `Name` holds `u64` components, so its cells never meet this case;
/// [`name_hash_of_components`] (a name given as a component list) does.
pub const NAME_NUM_OVERFLOW_HASH: u64 = 17;

/// `Name.hash (.str p s) = mixHash p.hash s.hash` (`Init/Prelude.lean:4915`).
#[inline]
#[must_use]
pub const fn name_str_hash(parent: u64, s: &str) -> u64 {
    mix_hash(parent, string_hash(s))
}

/// `Name.hash (.num p v) = mixHash p.hash v` for `v < 2^64` (`Init/Prelude.lean:4916`).
#[inline]
#[must_use]
pub const fn name_num_hash(parent: u64, v: u64) -> u64 {
    mix_hash(parent, v)
}

/// `Name.hash (.num p v)` for any natural number `v` (`Init/Prelude.lean:4916`):
/// `mixHash p.hash v` if `v < 2^64`, else `mixHash p.hash 17`. The kernel's [`crate::Name`]
/// holds `u64` components only (the export reader refuses a wider one, decision K1.e), so
/// its cell uses [`name_num_hash`]; this is the whole rule, for names given as components.
#[must_use]
pub fn name_num_hash_nat(parent: u64, v: &BigNat) -> u64 {
    name_num_hash(parent, v.to_u64().unwrap_or(NAME_NUM_OVERFLOW_HASH))
}

/// One component of a name given as a list: a string or a natural number.
#[derive(Clone, Copy, Debug)]
pub enum NameComponentRef<'a> {
    /// A string component (`Name.str`).
    Str(&'a str),
    /// A numeric component (`Name.num`), of any size.
    Num(&'a BigNat),
}

/// Lean's `Name.hash` (`Init/Prelude.lean:4910-4917`) of a name given as its components, root
/// first. The kernel's names read the value stored in their cell ([`crate::Name::lean_hash`]);
/// this is the same function over a plain component list, including numeric components at or
/// above 2^64, which a kernel `Name` cannot hold.
#[must_use]
pub fn name_hash_of_components<'a>(
    components: impl IntoIterator<Item = NameComponentRef<'a>>,
) -> u64 {
    components
        .into_iter()
        .fold(NAME_ANONYMOUS_HASH, |h, c| match c {
            NameComponentRef::Str(s) => name_str_hash(h, s),
            NameComponentRef::Num(v) => name_num_hash_nat(h, v),
        })
}
