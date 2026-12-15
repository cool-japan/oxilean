//! The child edge of an [`Expr`] and the facts cached beside the subterm.
//!
//! Moved out of `types.rs` by wave E1 step S0 (no change of content); step S3
//! added Lean's `Expr.Data` words (decision K1.b): the hash and the
//! approximate depth Lean caches in every `Expr` (`Lean/Expr.lean:128-171`).

use std::sync::Arc;

use super::types::Expr;

/// A child edge in an [`Expr`]: an atomically reference-counted subterm (`Arc`,
/// so terms can be shared between threads: wave E1 step S3) together with
/// the facts about it that the kernel needs in O(1) (structural sharing,
/// wave5 Stage E; the hash and the three flags added for 0.1.4).
///
/// * `range` — the subterm's `looseBVarRange`: `1 + the largest loose de Bruijn
///   index in the subterm` (0 = closed). It lets a substitution or lift decide
///   in O(1) whether a subtree is affected — `range <= depth` means "no loose
///   bvar can be touched, share it unchanged" — without traversing the subtree.
/// * `cost` — the size of the subterm counted as a TREE (a shared subterm once
///   per path to it), saturating at [`REBUILD_COST_MAX`]: one unit per node
///   plus one more per leaf, so `cost(leaf) = 2` and
///   `cost(internal) = 1 + Σ cost(children)`. The reduction and def-eq caches
///   read it to keep giant terms out (`expr_util::expr_size_within`). Through
///   0.1.4's first performance pass this was also what a substitution charged
///   to the per-declaration budget for a subtree it shared instead of
///   rebuilding; sharing a subtree now charges one unit (see [`crate::fuel`]).
/// * `hash` — the hash of the subterm's structure (the kernel-private
///   `structural_hash` module documents it). `Hash` writes it instead of
///   walking the subterm, and `==` uses it as a fast negative test.
/// * three flags — whether the subterm contains a free variable, a universe
///   parameter, a universe metavariable. They let the operations that only
///   concern those (abstracting a free variable, instantiating universe
///   parameters, the universe hygiene check of a declaration) pass over
///   everything else without visiting it.
/// * `lean_hash` and `aux` — Lean's own `Expr.Data` facts that the range and
///   the flags above do not already give: the 32-bit hash Lean's `Expr.hash`
///   returns and the approximate depth (capped at 255) with `hasExprMVar`
///   (`Lean/Expr.lean:128-171, 482-524`; computed by [`crate::lean_hash::expr`]).
///   [`Node::lean_data`] assembles Lean's whole 64-bit `Expr.Data` word.
///
/// All of them are computed once, bottom-up, in [`Node::new`] from the
/// subterm's own immediate children (also `Node`s), so construction stays
/// O(nodes) and none of them ever needs a traversal.
///
/// # Layout
///
/// The facts live in the shared allocation, next to the subterm; a `Node` is
/// one pointer. (Through 0.1.3 `range` and `cost` sat on the edge beside the
/// pointer, and the allocation held the bare `Expr`.) An allocation is the
/// two reference counts, 24 bytes of facts and a 40-byte `Expr` — 80 bytes
/// (72 before Lean's two words were added in wave E1; the flags share a word
/// with `cost`) — and an `Expr` held by value, as every cache key is, is 40
/// bytes. Reading a fact dereferences the
/// edge, which costs nothing extra where it matters: a substitution that
/// skips a subtree shares it by bumping the reference count stored right
/// beside the facts, and one that does not skip it walks into it.
///
/// `Node` is a transparent wrapper: it `Deref`s to the inner [`Expr`], and its
/// `PartialEq`/`Eq`/`Hash` are those of the subterm (so the instances on
/// `Expr` keep exactly their structural meaning). The cached facts are
/// functions of the subterm and so never change what is equal to what.
#[derive(Clone)]
pub struct Node {
    rc: Arc<Shared>,
}

/// The shared allocation behind a [`Node`]: a subterm and the facts cached
/// about it.
///
/// Invariant: `range` and `hash` are `expr.range()` and
/// `expr.structural_hash()`, `meta` is `expr.rebuild_cost()` in its low
/// 29 bits with `expr.flags()` above them, and `(lean_hash, aux)` is
/// `crate::lean_hash::expr::expr_data(&expr)`. They are set in [`Node::new`],
/// the only place a `Shared` is built, and never changed — a `Node` gives no
/// mutable access to its allocation.
struct Shared {
    range: u32,
    /// The tree size (`cost`, at most [`REBUILD_COST_MAX`]) and the three
    /// content flags, in one word.
    meta: u32,
    /// Lean's `Expr.Data.hash` (`Lean/Expr.lean:482-524`).
    lean_hash: u32,
    /// Bits 0-7: Lean's `approxDepth` (saturating at 255, `src/kernel/expr.cpp:97`);
    /// bit 8: `hasExprMVar`.
    aux: u32,
    hash: u64,
    /// `expr.depth()`, in a build that tracks the depth of terms
    /// ([`crate::fuel::TERM_DEPTH_TRACKED`]).
    #[cfg(feature = "term-depth")]
    depth: u32,
    expr: Expr,
}

/// The largest value [`Expr::rebuild_cost`] and [`Node::rebuild_cost`]
/// report: the count saturates here. (It shares a 32-bit word with the three
/// content flags, which take the bits above it — see the `node_facts` module
/// of this directory; no cache keeps a term anywhere near this size.)
pub const REBUILD_COST_MAX: u32 = (1 << 29) - 1;

impl Node {
    /// Wrap an [`Expr`] as a child edge, caching its `looseBVarRange`, its
    /// tree size, its content flags and the hash of its structure. O(1): each
    /// is read off the cached facts of `e`'s immediate children (for a `Sort`
    /// or a `Const`, off its universe levels).
    ///
    /// In a build that tracks the depth of terms
    /// ([`crate::fuel::TERM_DEPTH_TRACKED`]) the depth is cached too, and a
    /// subterm deeper than the limit of
    /// [`crate::fuel::set_term_depth_limit`] spends the budget of the
    /// declaration being checked.
    #[inline]
    pub fn new(e: Expr) -> Node {
        #[cfg(feature = "term-depth")]
        let depth = {
            let depth = e.depth();
            crate::fuel::note_term_depth(depth);
            depth
        };
        let (lean_hash, aux) = crate::lean_hash::expr::expr_data(&e);
        Node {
            rc: Arc::new(Shared {
                range: e.range(),
                meta: e.rebuild_cost() | e.flags(),
                lean_hash,
                aux,
                hash: e.structural_hash(),
                #[cfg(feature = "term-depth")]
                depth,
                expr: e,
            }),
        }
    }

    /// The cached depth of this subterm (O(1)); see [`Expr::depth`].
    #[cfg(feature = "term-depth")]
    #[inline]
    #[must_use]
    pub(crate) fn depth(&self) -> u32 {
        self.rc.depth
    }

    /// The cached `looseBVarRange` of this subterm (O(1)).
    #[inline]
    #[must_use]
    pub fn range(&self) -> u32 {
        self.rc.range
    }

    /// The cached size of this subterm counted as a tree (O(1)); see
    /// [`Expr::rebuild_cost`].
    #[inline]
    #[must_use]
    pub fn rebuild_cost(&self) -> u32 {
        self.rc.meta & REBUILD_COST_MAX
    }

    /// Lean's hash of this subterm (`Expr.hash`, the 32-bit hash of
    /// `Expr.Data`, `Lean/Expr.lean:482-524`). O(1): cached.
    #[inline]
    #[must_use]
    pub fn lean_hash(&self) -> u32 {
        self.rc.lean_hash
    }

    /// Lean's `approxDepth` of this subterm (`Expr.Data.approxDepth`,
    /// `Lean/Expr.lean:143-144`): leaves 0, a parent one more than its deepest
    /// child, saturating at 255. O(1): cached.
    #[inline]
    #[must_use]
    pub fn approx_depth(&self) -> u32 {
        self.rc.aux & crate::lean_hash::expr::AUX_DEPTH_MASK
    }

    /// Whether this subterm contains an expression metavariable (Lean's
    /// `hasExprMVar`, `Lean/Expr.lean:161-162`). O(1). Always `false` until the
    /// kernel's `Expr` has an `MVar` arm (wave E1 step S6.3).
    #[inline]
    #[must_use]
    pub fn has_expr_mvar(&self) -> bool {
        self.rc.aux & crate::lean_hash::expr::AUX_HAS_EXPR_MVAR != 0
    }

    /// Whether this subterm contains a metavariable of either kind (Lean's
    /// `Expr.hasMVar`: `hasExprMVar || hasLevelMVar`, `Lean/Expr.lean`). O(1).
    #[inline]
    #[must_use]
    pub fn has_mvar(&self) -> bool {
        self.has_expr_mvar() || self.rc.expr.has_level_mvar()
    }

    /// The `aux` word: approximate depth and `hasExprMVar`.
    #[inline]
    #[must_use]
    pub(crate) fn aux(&self) -> u32 {
        self.rc.aux
    }

    /// Lean's whole `Expr.Data` word for this subterm, as `lean_expr_mk_data`
    /// lays it out (`src/kernel/expr.cpp:96-105`): hash (bits 0-31),
    /// approxDepth (32-39), hasFVar (40), hasExprMVar (41), hasLevelMVar (42),
    /// hasLevelParam (43), looseBVarRange (44-63). `None` when the range does not
    /// fit its 20 bits, where Lean panics ("too many bound variables",
    /// `expr.cpp:100`).
    #[must_use]
    pub fn lean_data(&self) -> Option<u64> {
        let e = &self.rc.expr;
        crate::lean_hash::expr::mk_data(
            self.rc.lean_hash,
            self.rc.range,
            self.approx_depth(),
            e.has_fvar(),
            self.has_expr_mvar(),
            e.has_level_mvar(),
            e.has_level_param(),
        )
    }

    /// The cached content flags of this subterm (O(1)): the bits of the
    /// shared word above the tree size.
    #[inline]
    #[must_use]
    pub(super) fn flags(&self) -> u32 {
        self.rc.meta & !REBUILD_COST_MAX
    }

    /// Whether this allocation has more than one owner — another parent in
    /// the same term, a cache, another term. A subterm that is reached twice
    /// while one term is walked always has; the walks that rebuild a term
    /// keep the result for such a subterm and reuse it the second time, so a
    /// shared subterm stays shared in what they build.
    #[inline]
    #[must_use]
    pub(crate) fn is_shared(&self) -> bool {
        Arc::strong_count(&self.rc) > 1
    }

    /// The cached hash of this subterm's structure (O(1)): the value
    /// [`Expr::structural_hash`] computes for the subterm.
    #[inline]
    #[must_use]
    pub(crate) fn structural_hash(&self) -> u64 {
        self.rc.hash
    }

    /// The address of the shared subterm. Two nodes return the same address
    /// exactly when they share one allocation, for as long as either is
    /// alive — so the address can key a memo table over a term whose subterms
    /// are shared, visiting each shared subterm once.
    ///
    /// The pointer is for comparison only. (This replaces `rc()`, which
    /// exposed the `Rc<Expr>` the edge used to hold.)
    #[inline]
    #[must_use]
    pub fn as_ptr(&self) -> *const Expr {
        &self.rc.expr
    }

    /// Whether two nodes share one allocation (which implies they are equal;
    /// equal nodes need not share one).
    #[inline]
    #[must_use]
    pub fn ptr_eq(this: &Node, other: &Node) -> bool {
        Arc::ptr_eq(&this.rc, &other.rc)
    }
}

impl std::ops::Deref for Node {
    type Target = Expr;
    #[inline]
    fn deref(&self) -> &Expr {
        &self.rc.expr
    }
}

impl PartialEq for Node {
    /// Structural equality of the two subterms, decided without comparing
    /// them when it can be: one allocation is equal to itself, and two
    /// subterms whose cached hashes differ are different (equal terms always
    /// hash equal). Only when the hashes agree are the subterms compared.
    #[inline]
    fn eq(&self, other: &Node) -> bool {
        Arc::ptr_eq(&self.rc, &other.rc)
            || (self.rc.hash == other.rc.hash && self.rc.expr == other.rc.expr)
    }
}
impl Eq for Node {}
impl std::hash::Hash for Node {
    /// Writes the cached structural hash: what `Expr`'s `Hash` writes for the
    /// subterm (as `Borrow<Expr>` requires), without walking it.
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.rc.hash);
    }
}
impl std::fmt::Debug for Node {
    /// The derived `Debug` of [`Expr`] reaches every subterm through here, so
    /// the bound of [`RENDER_NODE_LIMIT`](super::expr_traits::RENDER_NODE_LIMIT)
    /// is applied here for it (`Display` applies it in `Expr`'s own impl).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let turn = super::expr_traits::RenderTurn::take();
        if turn.is_spent() {
            return f.write_str("…");
        }
        std::fmt::Debug::fmt(&self.rc.expr, f)
    }
}
impl std::fmt::Display for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.rc.expr, f)
    }
}
impl AsRef<Expr> for Node {
    #[inline]
    fn as_ref(&self) -> &Expr {
        &self.rc.expr
    }
}
impl std::borrow::Borrow<Expr> for Node {
    #[inline]
    fn borrow(&self) -> &Expr {
        &self.rc.expr
    }
}

// The kernel's terms can be shared between threads (wave E1 step S3: `Arc` cells; the
// layered library environment of step S4 is `Sync` through them). A compile-time check.
const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Node>();
    send_sync::<Expr>();
    send_sync::<crate::Name>();
    send_sync::<crate::Level>();
    send_sync::<crate::ConstantInfo>();
};
