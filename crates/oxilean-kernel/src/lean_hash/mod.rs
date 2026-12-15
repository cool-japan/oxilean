//! Lean's runtime hash functions that the kernel's nodes need (decision K1.b of wave E1):
//! `mixHash`/`mixHash32`, `String.hash`, `Name.hash`, the `Level`, `Literal` and `Expr.Data`
//! hashes and the derived `Hashable` of the id types.
//!
//! Every function names the Lean source it ports (Lean 4.37.0-rc1). They are gated against
//! Lean's own values (`librarydump hash-vectors`, the test `tests/lean_hash_vectors.rs` of this
//! crate, gate G-HASH-PRIM; the `Expr` hashes of every constant of Init and Std, gate
//! G-HASH-KERNEL). The kernel's own structural hash (`structural_hash`, used by its caches and
//! by `==`) is a different function and is not changed by these.
//!
//! * [`mix`](crate::lean_hash::mix): `mixHash`, `mixHash32`
//! * [`string`](crate::lean_hash::string): `String.hash` (MurmurHash64A, seed 11)
//! * [`name`](crate::lean_hash::name): `Name.hash` (stored in every [`Name`](crate::Name), [`Name::lean_hash`](crate::Name::lean_hash))
//! * [`level`](crate::lean_hash::level): the hash of `Level.data` (stored in every [`Level`](crate::Level))
//! * [`nat`](crate::lean_hash::nat), [`list`](crate::lean_hash::list): `Hashable Nat`, `Hashable (List α)`
//! * [`literal`](crate::lean_hash::literal): `Literal.hash` (`lean_nat_hash` for a number)
//! * [`ids`](crate::lean_hash::ids): the derived `Hashable` of `FVarId`, `MVarId`, `LMVarId`
//! * [`expr`](crate::lean_hash::expr): the hash and approximate depth of `Expr.data` (stored in every [`Node`](crate::Node))

pub mod expr;
pub mod ids;
pub mod level;
pub mod list;
pub mod literal;
pub mod mix;
pub mod name;
pub mod nat;
pub mod string;

#[cfg(test)]
mod tests;

pub use ids::{id_hash, uniq_id_hash, uniq_name_hash};
pub use list::list_hash;
pub use literal::{literal_hash, nat_literal_hash};
pub use mix::{mix_hash, mix_hash32};
pub use name::{name_hash_of_components, NameComponentRef};
pub use nat::nat_hash;
pub use string::string_hash;
