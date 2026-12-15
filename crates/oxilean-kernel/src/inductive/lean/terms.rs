//! The term operations of Lean's kernel that the port of `inductive.cpp` and
//! `quot.cpp` calls, where the kernel has no function with Lean's exact
//! behaviour (decision G11.c: the port keeps its own `match` arms over `Expr`
//! to these few walks, so that step S6 adds the new arms here mechanically).
//!
//! * [`replace`]: Lean `replace` (`src/kernel/replace_fn.cpp`), the walk with a
//!   binder offset, a cache for shared subterms keyed by (subterm, offset),
//!   children in Lean's order (function before argument, domain before body,
//!   type, value, body).
//! * [`abstract_fvars`]: Lean `abstract(e, n, subst)` (`src/kernel/abstract.cpp`).
//! * [`instantiate_rev`]: Lean `instantiate_rev(e, n, subst)`
//!   (`src/kernel/instantiate.cpp`).
//! * [`find`]: Lean `find` (`src/kernel/find_fn.cpp`), pre-order.
//! * [`eqv`]: Lean's `operator==` on `expr`, `is_equal` = `expr_eq_fn<false>`
//!   (`src/kernel/expr_eq_fn.h:14-15`, `expr_eq_fn.cpp`): binder names and
//!   binder infos ignored.
//! * [`instantiate_lparams`]: Lean `instantiate_lparams`
//!   (`src/kernel/instantiate.cpp`) over Lean's level `instantiate`
//!   (`src/kernel/level.cpp:277-299`), which rebuilds with the simplifying
//!   `mk_max`/`mk_imax` (`level.cpp:74-116`).

use std::collections::HashMap;

use crate::level::LevelView;
use crate::subst::functions::instantiate_rev_nodes;
use crate::{Expr, FVarId, Level, Name, Node};

/// A cache key: the address of a shared subterm and the binder offset.
type Key = (*const Expr, u32);

/// Lean `replace(e, f)` with an offset (`src/kernel/replace_fn.cpp`):
/// `f(t, offset)` is asked first at every subterm; `Some(r)` replaces the
/// subterm, `None` descends into its children. A subterm with several owners
/// is replaced once per offset (Lean caches `is_shared` subterms).
pub fn replace(e: &Expr, f: &mut dyn FnMut(&Expr, u32) -> Option<Expr>) -> Expr {
    let mut walk = Replace {
        f,
        cache: HashMap::new(),
    };
    walk.expr(e, 0)
}

struct Replace<'f> {
    f: &'f mut dyn FnMut(&Expr, u32) -> Option<Expr>,
    cache: HashMap<Key, Node>,
}

impl Replace<'_> {
    fn node(&mut self, n: &Node, offset: u32) -> Node {
        let key = (n.as_ptr(), offset);
        let shared = n.is_shared();
        if shared {
            if let Some(r) = self.cache.get(&key) {
                return r.clone();
            }
        }
        let r = match self.rebuild(n, offset) {
            Some(e) => Node::new(e),
            None => n.clone(),
        };
        if shared {
            self.cache.insert(key, r.clone());
        }
        r
    }

    /// The replacement of `e`, or `None` when it is left as it is.
    fn rebuild(&mut self, e: &Expr, offset: u32) -> Option<Expr> {
        if let Some(r) = (self.f)(e, offset) {
            return Some(r);
        }
        match e {
            Expr::Sort(_) | Expr::BVar(_) | Expr::FVar(_) | Expr::Const(_, _) | Expr::Lit(_) => {
                None
            }
            Expr::App(fun, arg) => {
                let nf = self.node(fun, offset);
                let na = self.node(arg, offset);
                if Node::ptr_eq(&nf, fun) && Node::ptr_eq(&na, arg) {
                    None
                } else {
                    Some(Expr::App(nf, na))
                }
            }
            Expr::Lam(bi, n, d, b) => {
                let nd = self.node(d, offset);
                let nb = self.node(b, offset + 1);
                if Node::ptr_eq(&nd, d) && Node::ptr_eq(&nb, b) {
                    None
                } else {
                    Some(Expr::Lam(*bi, n.clone(), nd, nb))
                }
            }
            Expr::Pi(bi, n, d, b) => {
                let nd = self.node(d, offset);
                let nb = self.node(b, offset + 1);
                if Node::ptr_eq(&nd, d) && Node::ptr_eq(&nb, b) {
                    None
                } else {
                    Some(Expr::Pi(*bi, n.clone(), nd, nb))
                }
            }
            Expr::Let(n, t, v, b) => {
                let nt = self.node(t, offset);
                let nv = self.node(v, offset);
                let nb = self.node(b, offset + 1);
                if Node::ptr_eq(&nt, t) && Node::ptr_eq(&nv, v) && Node::ptr_eq(&nb, b) {
                    None
                } else {
                    Some(Expr::Let(n.clone(), nt, nv, nb))
                }
            }
            Expr::Proj(n, i, s) => {
                let ns = self.node(s, offset);
                if Node::ptr_eq(&ns, s) {
                    None
                } else {
                    Some(Expr::Proj(n.clone(), *i, ns))
                }
            }
        }
    }

    fn expr(&mut self, e: &Expr, offset: u32) -> Expr {
        match self.rebuild(e, offset) {
            Some(r) => r,
            None => e.clone(),
        }
    }
}

/// Lean `abstract(e, n, subst)` (`src/kernel/abstract.cpp`): every free
/// variable `subst[i]` becomes the bound variable `offset + n - i - 1`; a
/// subterm without free variables is left as it is. Loose bound variables
/// of `e` are not shifted (Lean's `abstract` does not shift them either).
#[must_use]
pub fn abstract_fvars(e: &Expr, subst: &[FVarId]) -> Expr {
    if subst.is_empty() || !e.has_fvar() {
        return e.clone();
    }
    let n = subst.len() as u32;
    replace(e, &mut |t, offset| {
        if !t.has_fvar() {
            return Some(t.clone());
        }
        if let Expr::FVar(id) = t {
            // The last occurrence wins, as Lean's loop from the end does.
            if let Some(i) = subst.iter().rposition(|s| s == id) {
                return Some(Expr::BVar(offset + n - i as u32 - 1));
            }
            return Some(t.clone());
        }
        None
    })
}

/// Lean `instantiate_rev(e, n, subst)` (`src/kernel/instantiate.cpp`): the
/// loose bound variable `i < n` becomes `subst[n - i - 1]`.
#[must_use]
pub fn instantiate_rev(e: &Expr, subst: &[Expr]) -> Expr {
    if subst.is_empty() {
        return e.clone();
    }
    let nodes: Vec<Node> = subst.iter().cloned().map(Node::new).collect();
    let refs: Vec<&Node> = nodes.iter().collect();
    instantiate_rev_nodes(e, &refs)
}

/// Lean `instantiate(binding_body(t), x)`: the loose bound variable 0 of
/// `body` becomes `x`.
#[must_use]
pub fn instantiate1(body: &Expr, x: &Expr) -> Expr {
    crate::subst::instantiate(body, x)
}

/// Lean `find(e, p)` (`src/kernel/find_fn.cpp`): whether `p` holds of a
/// subterm (pre-order; each shared subterm visited once per offset).
pub fn find(e: &Expr, p: &mut dyn FnMut(&Expr, u32) -> bool) -> bool {
    let mut seen: std::collections::HashSet<Key> = std::collections::HashSet::new();
    find_aux(e, 0, p, &mut seen)
}

fn find_aux(
    e: &Expr,
    offset: u32,
    p: &mut dyn FnMut(&Expr, u32) -> bool,
    seen: &mut std::collections::HashSet<Key>,
) -> bool {
    if p(e, offset) {
        return true;
    }
    let mut child = |n: &Node, off: u32, seen: &mut std::collections::HashSet<Key>| {
        if n.is_shared() && !seen.insert((n.as_ptr(), off)) {
            return false;
        }
        find_aux(n, off, p, seen)
    };
    match e {
        Expr::Sort(_) | Expr::BVar(_) | Expr::FVar(_) | Expr::Const(_, _) | Expr::Lit(_) => false,
        Expr::App(f, a) => child(f, offset, seen) || child(a, offset, seen),
        Expr::Lam(_, _, d, b) | Expr::Pi(_, _, d, b) => {
            child(d, offset, seen) || child(b, offset + 1, seen)
        }
        Expr::Let(_, t, v, b) => {
            child(t, offset, seen) || child(v, offset, seen) || child(b, offset + 1, seen)
        }
        Expr::Proj(_, _, s) => child(s, offset, seen),
    }
}

/// Lean `has_loose_bvar(e, i)` (`src/kernel/expr.cpp:344-360`): the loose
/// bound variable `i` occurs in `e`. Subterms whose `looseBVarRange` is at
/// most the index are skipped, as Lean skips them.
#[must_use]
pub fn has_loose_bvar(e: &Expr, i: u32) -> bool {
    if e.range() <= i {
        return false;
    }
    match e {
        Expr::BVar(k) => *k == i,
        Expr::Sort(_) | Expr::FVar(_) | Expr::Const(_, _) | Expr::Lit(_) => false,
        Expr::App(f, a) => has_loose_bvar(f, i) || has_loose_bvar(a, i),
        Expr::Lam(_, _, d, b) | Expr::Pi(_, _, d, b) => {
            has_loose_bvar(d, i) || has_loose_bvar(b, i + 1)
        }
        Expr::Let(_, t, v, b) => {
            has_loose_bvar(t, i) || has_loose_bvar(v, i) || has_loose_bvar(b, i + 1)
        }
        Expr::Proj(_, _, s) => has_loose_bvar(s, i),
    }
}

/// Lean's `operator==` on `expr`: `is_equal` = `expr_eq_fn<false>`
/// (`src/kernel/expr_eq_fn.cpp`), structural equality with binder names and
/// binder infos ignored (`Expr.eqv`). Shared pairs are compared once.
#[must_use]
pub fn eqv(a: &Expr, b: &Expr) -> bool {
    let mut seen: std::collections::HashSet<(*const Expr, *const Expr)> =
        std::collections::HashSet::new();
    eqv_aux(a, b, &mut seen)
}

fn eqv_node(
    a: &Node,
    b: &Node,
    seen: &mut std::collections::HashSet<(*const Expr, *const Expr)>,
) -> bool {
    if Node::ptr_eq(a, b) {
        return true;
    }
    if a.range() != b.range() {
        return false;
    }
    if a.is_shared() && b.is_shared() && !seen.insert((a.as_ptr(), b.as_ptr())) {
        return true;
    }
    eqv_aux(a, b, seen)
}

fn eqv_aux(
    a: &Expr,
    b: &Expr,
    seen: &mut std::collections::HashSet<(*const Expr, *const Expr)>,
) -> bool {
    match (a, b) {
        (Expr::BVar(x), Expr::BVar(y)) => x == y,
        (Expr::Lit(x), Expr::Lit(y)) => x == y,
        (Expr::FVar(x), Expr::FVar(y)) => x == y,
        (Expr::Sort(x), Expr::Sort(y)) => x == y,
        (Expr::Const(n1, l1), Expr::Const(n2, l2)) => n1 == n2 && l1 == l2,
        (Expr::Proj(n1, i1, s1), Expr::Proj(n2, i2, s2)) => {
            eqv_node(s1, s2, seen) && n1 == n2 && i1 == i2
        }
        (Expr::App(f1, a1), Expr::App(f2, a2)) => eqv_node(a1, a2, seen) && eqv_node(f1, f2, seen),
        (Expr::Lam(_, _, d1, b1), Expr::Lam(_, _, d2, b2))
        | (Expr::Pi(_, _, d1, b1), Expr::Pi(_, _, d2, b2)) => {
            eqv_node(d1, d2, seen) && eqv_node(b1, b2, seen)
        }
        (Expr::Let(_, t1, v1, b1), Expr::Let(_, t2, v2, b2)) => {
            eqv_node(t1, t2, seen) && eqv_node(v1, v2, seen) && eqv_node(b1, b2, seen)
        }
        _ => false,
    }
}

/// Lean `is_explicit(l)` (`src/kernel/level.cpp`): `succ^k zero`.
fn is_explicit(l: &Level) -> bool {
    match l.view() {
        LevelView::Zero => true,
        LevelView::Succ(x) => is_explicit(x),
        _ => false,
    }
}

/// The `k` of `succ^k l`, with `l` (Lean `to_offset`, `level.cpp:65-72`).
fn to_offset(l: &Level) -> (Level, u32) {
    let mut k = 0;
    let mut cur = l.clone();
    loop {
        let next = match cur.view() {
            LevelView::Succ(x) => x.clone(),
            _ => return (cur, k),
        };
        cur = next;
        k += 1;
    }
}

/// Lean `mk_max` (`src/kernel/level.cpp:74-98`).
#[must_use]
pub fn mk_max(l1: &Level, l2: &Level) -> Level {
    if is_explicit(l1) && is_explicit(l2) {
        // `get_depth` grows with the number of `succ`s of an explicit level.
        return if to_offset(l1).1 >= to_offset(l2).1 {
            l1.clone()
        } else {
            l2.clone()
        };
    }
    if l1 == l2 {
        return l1.clone();
    }
    if l1.is_zero() {
        return l2.clone();
    }
    if l2.is_zero() {
        return l1.clone();
    }
    if let LevelView::Max(a, b) = l2.view() {
        if a == l1 || b == l1 {
            return l2.clone();
        }
    }
    if let LevelView::Max(a, b) = l1.view() {
        if a == l2 || b == l2 {
            return l1.clone();
        }
    }
    let (b1, k1) = to_offset(l1);
    let (b2, k2) = to_offset(l2);
    if b1 == b2 {
        return if k1 > k2 { l1.clone() } else { l2.clone() };
    }
    Level::max(l1.clone(), l2.clone())
}

/// Lean `mk_imax` (`src/kernel/level.cpp:104-116`).
#[must_use]
pub fn mk_imax(l1: &Level, l2: &Level) -> Level {
    if l2.is_not_zero() {
        return mk_max(l1, l2);
    }
    if l2.is_zero() {
        return l2.clone();
    }
    if l1.is_zero() || *l1 == Level::succ(Level::zero()) {
        return l2.clone();
    }
    if l1 == l2 {
        return l1.clone();
    }
    Level::imax(l1.clone(), l2.clone())
}

/// Lean `instantiate(l, ps, ls)` (`src/kernel/level.cpp:277-299`) through
/// `replace` with `update_succ`/`update_max` (`:261-275`): a parameter in
/// `ps` becomes its level in `ls`; a rebuilt `max`/`imax` is simplified by
/// `mk_max`/`mk_imax`.
#[must_use]
pub fn instantiate_level(l: &Level, ps: &[Name], ls: &[Level]) -> Level {
    if !l.has_param() {
        return l.clone();
    }
    match l.view() {
        LevelView::Param(id) => match ps.iter().position(|p| p == id) {
            Some(i) => ls.get(i).cloned().unwrap_or_else(|| l.clone()),
            None => l.clone(),
        },
        LevelView::Succ(x) => {
            let nx = instantiate_level(x, ps, ls);
            if &nx == x {
                l.clone()
            } else {
                Level::succ(nx)
            }
        }
        LevelView::Max(a, b) | LevelView::IMax(a, b) => {
            let na = instantiate_level(a, ps, ls);
            let nb = instantiate_level(b, ps, ls);
            if &na == a && &nb == b {
                l.clone()
            } else if l.is_max() {
                mk_max(&na, &nb)
            } else {
                mk_imax(&na, &nb)
            }
        }
        LevelView::Zero | LevelView::MVar(_) => l.clone(),
    }
}

/// Lean `instantiate_lparams(e, ps, ls)` (`src/kernel/instantiate.cpp`): the
/// universe parameters `ps` of every `Sort` and `Const` replaced by `ls`.
#[must_use]
pub fn instantiate_lparams(e: &Expr, ps: &[Name], ls: &[Level]) -> Expr {
    if ps.is_empty() || !e.has_level_param() {
        return e.clone();
    }
    replace(e, &mut |t, _| {
        if !t.has_level_param() {
            return Some(t.clone());
        }
        match t {
            Expr::Sort(l) => Some(Expr::Sort(instantiate_level(l, ps, ls))),
            Expr::Const(n, lvls) => Some(Expr::Const(
                n.clone(),
                lvls.iter().map(|l| instantiate_level(l, ps, ls)).collect(),
            )),
            _ => None,
        }
    })
}

/// `get_app_args`: the head of an application and its arguments.
#[must_use]
pub fn get_app_args(e: &Expr) -> (&Expr, Vec<&Expr>) {
    crate::expr_util::get_app_fn_args(e)
}

/// `mk_app(f, args)`.
#[must_use]
pub fn mk_app(f: Expr, args: &[Expr]) -> Expr {
    crate::expr_util::mk_app(f, args)
}

/// `mk_constant(n, ls)`.
#[must_use]
pub fn mk_constant(n: &Name, ls: &[Level]) -> Expr {
    Expr::Const(n.clone(), ls.to_vec())
}

/// `lparams_to_levels`: each universe parameter name as a level.
#[must_use]
pub fn lparams_to_levels(ps: &[Name]) -> Vec<Level> {
    ps.iter().cloned().map(Level::param).collect()
}
