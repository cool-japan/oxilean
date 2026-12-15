//! The hash and the approximate depth of Lean's `Expr.data`, per constructor.
//!
//! Lean's `Expr` carries a computed field `data : Expr.Data` (`Lean/Expr.lean:480-524`): a
//! 64-bit word with the hash (32 bits), the approximate depth (8 bits), four flags and the
//! loose bound-variable range (20 bits), built by `Expr.mkData` (`lean_expr_mk_data`,
//! `src/kernel/expr.cpp:96-105`, which caps the depth at 255) and, for an application, by
//! `Expr.mkAppData` (`lean_expr_mk_app_data`, `expr.cpp:111-118`). The kernel's
//! [`Node`] already holds the range and the flags it needs; this module computes
//! the two words it adds (decision K1.b): the hash and an `aux` word with the approximate depth
//! (bits 0-7) and `hasExprMVar` (bit 8).
//!
//! Every arm reads only the cached data of the immediate children (as Lean's computed field
//! does), so it is O(1) per node except for the levels of a `const` (one cached hash each)
//! and the bytes of a string literal.
//!
//! Today's ten `Expr` arms are covered. `mvar` (`mixHash 17 (hash mvarId)`, `hasExprMVar`) and
//! `mdata` (`mixHash32 19 e.hash`, depth + 1, everything else from `e`) come with the arms
//! themselves (step S6.3), and `letE`'s seed 41 for `nondep` with S6.2.

use super::ids::uniq_id_hash;
use super::list::list_hash;
use super::literal::literal_hash;
use super::mix::{mix_hash, mix_hash32, to_u32};
use super::nat::nat_hash_u64;
use crate::{Expr, Node};

/// The largest approximate depth: `lean_expr_mk_data` and `lean_expr_mk_app_data` cap it at 255
/// (`src/kernel/expr.cpp:97, 113`), the width of its 8-bit field (`Lean/Expr.lean:128-141`).
pub const APPROX_DEPTH_MAX: u32 = 255;

/// The bits of the `aux` word that hold the approximate depth.
pub const AUX_DEPTH_MASK: u32 = 0xff;

/// The bit of the `aux` word that holds `hasExprMVar` (`Lean/Expr.lean:161-162`).
pub const AUX_HAS_EXPR_MVAR: u32 = 1 << 8;

/// The largest `looseBVarRange` Lean's `Expr.Data` can hold: 20 bits; `lean_expr_mk_data`
/// panics above it ("too many bound variables", `src/kernel/expr.cpp:100`).
pub const LOOSE_BVAR_RANGE_MAX: u32 = (1 << 20) - 1;

/// Seed of a `letE` that is not `nondep` (`Lean/Expr.lean:512`: `if nondep then 41 else 37`).
pub const LET_SEED: u32 = 37;

/// `Expr.data` of `e` as far as the kernel's node keeps it: `(hash, aux)`, where `aux` holds the
/// approximate depth (bits 0-7) and `hasExprMVar` (bit 8). A port of the computed field
/// `Expr.data` (`Lean/Expr.lean:482-524`), arm by arm:
///
/// * `const n lvls`: `mixHash 5 (mixHash (hash n) (hash lvls))`, depth 0
/// * `bvar idx`: `mixHash 7 (hash idx)` (`Hashable Nat`), depth 0
/// * `sort lvl`: `mixHash 11 (hash lvl)`, depth 0
/// * `fvar id`: `mixHash 13 (hash id)`, depth 0 (`hash id = mixHash 0 (Name.hash name)`; the
///   kernel's legacy `FVarId(i)` is the name `_uniq.<i>`, see `ids.rs`)
/// * `proj s i e`: `mixHash32 (mixHash 23 (mixHash (hash s) (hash i))).toUInt32 e.hash`, depth `e + 1`
/// * `app f a`: `lean_expr_mk_app_data` (`expr.cpp:111-118`): `lean_uint32_mix_hash f.hash a.hash`,
///   depth `max + 1` capped at 255, flags ORed
/// * `lam _ t b _` / `forallE _ t b _`: `mixHash32 (mixHash32 29|31 t.hash) b.hash`,
///   depth `max + 1` (binder names and binder infos are NOT hashed)
/// * `letE _ t v b nondep`: `mixHash32 (mixHash32 (mixHash32 (41|37) t.hash) v.hash) b.hash`
/// * `lit l`: `mixHash 3 (Literal.hash l)`, depth 0
///
/// Each 64-bit result is truncated to the 32 bits `Expr.mkData` takes (`.toUInt32`), and every
/// depth is capped at 255 by `mkData` / `mkAppData`.
#[must_use]
pub(crate) fn expr_data(e: &Expr) -> (u32, u32) {
    match e {
        Expr::Const(name, levels) => {
            let lvls = list_hash(levels.iter().map(|l| u64::from(l.lean_hash())));
            (to_u32(mix_hash(5, mix_hash(name.lean_hash(), lvls))), 0)
        }
        Expr::BVar(idx) => (to_u32(mix_hash(7, nat_hash_u64(u64::from(*idx)))), 0),
        Expr::Sort(level) => (sort_hash(level.lean_hash()), 0),
        Expr::FVar(id) => (fvar_hash(uniq_id_hash(id.0)), 0),
        Expr::Proj(s, i, inner) => {
            let head = to_u32(mix_hash(
                23,
                mix_hash(s.lean_hash(), nat_hash_u64(u64::from(*i))),
            ));
            (mix_hash32(head, inner.lean_hash()), parent_aux(&[inner]))
        }
        Expr::App(f, a) => (
            mix_hash32(f.lean_hash(), a.lean_hash()),
            parent_aux(&[f, a]),
        ),
        Expr::Lam(_, _, ty, body) => (
            mix_hash32(mix_hash32(29, ty.lean_hash()), body.lean_hash()),
            parent_aux(&[ty, body]),
        ),
        Expr::Pi(_, _, ty, body) => (
            mix_hash32(mix_hash32(31, ty.lean_hash()), body.lean_hash()),
            parent_aux(&[ty, body]),
        ),
        Expr::Let(_, ty, val, body) => (
            mix_hash32(
                mix_hash32(mix_hash32(LET_SEED, ty.lean_hash()), val.lean_hash()),
                body.lean_hash(),
            ),
            parent_aux(&[ty, val, body]),
        ),
        Expr::Lit(lit) => (to_u32(mix_hash(3, literal_hash(lit))), 0),
    }
}

/// `.sort lvl => mkData (mixHash 11 (hash lvl)).toUInt32` (`Lean/Expr.lean:485`), given the
/// level's (32-bit) hash.
#[inline]
#[must_use]
pub const fn sort_hash(level_hash: u32) -> u32 {
    to_u32(mix_hash(11, level_hash as u64))
}

/// `.fvar fvarId => mkData (mixHash 13 (hash fvarId)).toUInt32` (`Lean/Expr.lean:486`), given
/// `hash fvarId` (`ids.rs`: `mixHash 0 (Name.hash name)`).
#[inline]
#[must_use]
pub const fn fvar_hash(id_hash: u64) -> u32 {
    to_u32(mix_hash(13, id_hash))
}

/// `.mvar mvarId => mkData (mixHash 17 (hash mvarId)).toUInt32` (`Lean/Expr.lean:487`), given
/// `hash mvarId`. The kernel's `Expr` gets its `MVar` arm in step S6.3, which uses this.
#[inline]
#[must_use]
pub const fn mvar_hash(id_hash: u64) -> u32 {
    to_u32(mix_hash(17, id_hash))
}

/// Lean `Expr.mkData` (`Lean/Expr.lean:179-181`, `@[extern "lean_expr_mk_data"]`): a port of
/// `lean_expr_mk_data` (`src/kernel/expr.cpp:96-105`): hash in bits 0-31, the approximate depth
/// capped at 255 in bits 32-39, `hasFVar` 40, `hasExprMVar` 41, `hasLevelMVar` 42,
/// `hasLevelParam` 43, `looseBVarRange` in bits 44-63. `None` where Lean panics: a range above
/// 1,048,575 ("too many bound variables").
#[allow(clippy::fn_params_excessive_bools)]
#[must_use]
pub const fn mk_data(
    hash: u32,
    loose_bvar_range: u32,
    approx_depth: u32,
    has_fvar: bool,
    has_expr_mvar: bool,
    has_level_mvar: bool,
    has_level_param: bool,
) -> Option<u64> {
    if loose_bvar_range > LOOSE_BVAR_RANGE_MAX {
        return None;
    }
    let depth = if approx_depth > APPROX_DEPTH_MAX {
        APPROX_DEPTH_MAX
    } else {
        approx_depth
    };
    Some(
        hash as u64
            + ((depth as u64) << 32)
            + ((has_fvar as u64) << 40)
            + ((has_expr_mvar as u64) << 41)
            + ((has_level_mvar as u64) << 42)
            + ((has_level_param as u64) << 43)
            + ((loose_bvar_range as u64) << 44),
    )
}

/// The `aux` word of an inner node: depth `max(children) + 1` capped at 255 (`expr.cpp:97, 113`)
/// and `hasExprMVar` ORed from the children.
#[inline]
fn parent_aux(children: &[&Node]) -> u32 {
    let mut depth = 0;
    let mut mvar = 0;
    for child in children {
        depth = depth.max(child.approx_depth());
        mvar |= child.aux() & AUX_HAS_EXPR_MVAR;
    }
    (depth + 1).min(APPROX_DEPTH_MAX) | mvar
}
