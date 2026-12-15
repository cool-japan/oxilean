//! From records to kernel terms: the budgeted, memoized materializer.
//!
//! The export shares subterms by index, so the *tree* a record denotes can be
//! exponentially larger than the file (`{"app":{"fn":k,"arg":k}}` doubles at
//! every step). Kernel terms are therefore built only at declaration
//! boundaries (types, values, recursor rule right-hand sides), through a
//! file-global memo that maps each expression index to the one shared kernel
//! [`Node`] it denotes, and every node newly built is charged against a
//! per-declaration and a cumulative budget *before* it is allocated. The
//! materializers are iterative (explicit stacks), so stack depth does not
//! depend on term depth.
//!
//! ## The one place records lose information
//!
//! `kernel_shape` (crate-private) is the only function that decides how an expression
//! record becomes a kernel term. Today it erases `mdata` (the annotated
//! expression stands for it) and drops the `nondep` flag of `letE`, because
//! the kernel `Expr` has neither. Wave E1 of the elaborator-core port (plan
//! decisions D2 and D8) adds `Expr::MData` and `nondep` to the kernel; that
//! wave changes this function and nothing else here.

use oxilean_kernel::{
    AxiomVal, BinderInfo, ConstantVal, ConstructorVal, DefinitionVal, Expr, InductiveVal, Level,
    Literal, Name, Node, OpaqueVal, QuotVal, RecursorRule, RecursorVal, TheoremVal,
};

use crate::error::{ExportError, ExportResult, Position};
use crate::model::{ExportDecl, InductiveBundle};
use crate::reader::{Limits, BUDGET_FEATURE, DECL_BUDGET_FEATURE};
use crate::records::{ConstRec, DeclRec, ExprIdx, ExprRec, LevelRec, RecordStore};
use crate::replay::TERM_DEPTH_LIMIT;

/// How one expression record becomes a kernel term (see the module docs).
#[derive(Debug, Clone, Copy)]
pub(crate) enum KernelShape {
    /// A leaf: built from the record alone.
    Leaf,
    /// The record stands for another expression: its kernel term *is* that
    /// expression's (an erased `mdata`).
    Alias(ExprIdx),
    /// `App`.
    App(ExprIdx, ExprIdx),
    /// `Lam` (binder info, binder name index, type, body).
    Lam(BinderInfo, u32, ExprIdx, ExprIdx),
    /// `Pi`.
    Pi(BinderInfo, u32, ExprIdx, ExprIdx),
    /// `Let` (name index, type, value, body) — without `nondep`.
    Let(u32, ExprIdx, ExprIdx, ExprIdx),
    /// `Proj` (type name index, field, structure).
    Proj(u32, u32, ExprIdx),
}

/// The kernel's view of an expression record: **the one function where the
/// conversion to the kernel's `Expr` erases what that type cannot carry yet.**
///
/// * `mdata` is erased: the record aliases its annotated expression, as
///   Lean's kernel looks through `mdata` (its `instantiate`/`whnf` treat
///   `Expr.mdata _ e` as `e`).
/// * `letE`'s `nondep` flag is dropped: Lean's kernel ignores it too (it is
///   an elaborator hint), and the kernel `Let` has no field for it.
///
/// TODO(E1): wave E1 of the elaborator-core port adds `Expr::MData` and the
/// `nondep` field of `Expr::Let` to `oxilean-kernel` (plan D2, D8.1); then this
/// function maps both through instead of erasing them. Until then the records
/// ([`crate::records`]) keep both, so the writer and the library cache lose
/// nothing.
pub(crate) fn kernel_shape(rec: &ExprRec) -> KernelShape {
    match rec {
        ExprRec::BVar(_)
        | ExprRec::Sort(_)
        | ExprRec::Const { .. }
        | ExprRec::NatLit(_)
        | ExprRec::StrLit(_) => KernelShape::Leaf,
        ExprRec::MData { expr, .. } => KernelShape::Alias(*expr),
        ExprRec::App { fun, arg } => KernelShape::App(*fun, *arg),
        ExprRec::Lam(b) => KernelShape::Lam(b.info, b.name, b.ty, b.body),
        ExprRec::ForallE(b) => KernelShape::Pi(b.info, b.name, b.ty, b.body),
        ExprRec::LetE {
            name,
            ty,
            value,
            body,
            nondep: _,
        } => KernelShape::Let(*name, *ty, *value, *body),
        ExprRec::Proj {
            type_name,
            idx,
            structure,
        } => KernelShape::Proj(*type_name, *idx, *structure),
    }
}

/// The materializer's state over one [`RecordStore`]: memoized subtree sizes
/// (and depths, under a term-depth limit) per record, the shared-node memo,
/// and the budgets.
#[derive(Debug)]
pub struct MatState {
    lsizes: Vec<u64>,
    esizes: Vec<u64>,
    /// The limit on the depth of a term that the thread had when this state
    /// was made (`oxilean_kernel::fuel::term_depth_limit`; `None`, the
    /// default, is no limit): a term deeper than it is never materialized.
    term_depth_limit: Option<u32>,
    /// With such a limit, the depth of each expression; without one the table
    /// is not kept.
    edepths: Vec<u32>,
    memo: Vec<Option<Node>>,
    budget_left: u64,
    decl_budget: u64,
    decl_used: u64,
    /// Total kernel nodes materialized (charged).
    pub(crate) materialized_nodes: u64,
    /// The most nodes one declaration materialized.
    pub(crate) max_decl_materialized: u64,
}

impl MatState {
    /// A fresh state with the given limits and no records yet.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            lsizes: vec![1],
            esizes: Vec::new(),
            term_depth_limit: oxilean_kernel::fuel::term_depth_limit(),
            edepths: Vec::new(),
            memo: Vec::new(),
            budget_left: limits.materialize_budget,
            decl_budget: limits.decl_materialize_budget,
            decl_used: 0,
            materialized_nodes: 0,
            max_decl_materialized: 0,
        }
    }

    /// A state for a complete store (sizes computed for all its records).
    #[must_use]
    pub fn for_store(store: &RecordStore, limits: Limits) -> Self {
        let mut st = Self::new(limits);
        for l in store.levels.iter().skip(1) {
            st.note_level(l);
        }
        for e in &store.exprs {
            st.note_expr(e);
        }
        st
    }

    fn lsize(&self, idx: u32) -> u64 {
        self.lsizes.get(idx as usize).copied().unwrap_or(u64::MAX)
    }

    fn esize(&self, idx: u32) -> u64 {
        self.esizes.get(idx as usize).copied().unwrap_or(u64::MAX)
    }

    fn edepth(&self, idx: u32) -> u32 {
        self.edepths.get(idx as usize).copied().unwrap_or(u32::MAX)
    }

    /// Record the size of a level record just appended to the store.
    pub(crate) fn note_level(&mut self, rec: &LevelRec) {
        let size = match rec {
            LevelRec::Zero | LevelRec::Param(_) => 1,
            LevelRec::Succ(a) => 1u64.saturating_add(self.lsize(*a)),
            LevelRec::Max(a, b) | LevelRec::IMax(a, b) => 1u64
                .saturating_add(self.lsize(*a))
                .saturating_add(self.lsize(*b)),
        };
        self.lsizes.push(size);
    }

    /// Record the size (and depth) of an expression record just appended.
    ///
    /// An erased record ([`KernelShape::Alias`]) has its target's size and
    /// depth: it builds no node of its own.
    pub(crate) fn note_expr(&mut self, rec: &ExprRec) {
        let size = match (rec, kernel_shape(rec)) {
            (_, KernelShape::Alias(t)) => self.esize(t),
            (ExprRec::Sort(l), _) => 1u64.saturating_add(self.lsize(*l)),
            (ExprRec::Const { us, .. }, _) => us
                .iter()
                .fold(1u64, |s, u| s.saturating_add(self.lsize(*u))),
            (_, KernelShape::Leaf) => 1,
            (_, KernelShape::App(f, a)) => 1u64
                .saturating_add(self.esize(f))
                .saturating_add(self.esize(a)),
            (_, KernelShape::Lam(_, _, t, b) | KernelShape::Pi(_, _, t, b)) => 1u64
                .saturating_add(self.esize(t))
                .saturating_add(self.esize(b)),
            (_, KernelShape::Let(_, t, v, b)) => 1u64
                .saturating_add(self.esize(t))
                .saturating_add(self.esize(v))
                .saturating_add(self.esize(b)),
            (_, KernelShape::Proj(_, _, s)) => 1u64.saturating_add(self.esize(s)),
        };
        if self.term_depth_limit.is_some() {
            let depth = match kernel_shape(rec) {
                KernelShape::Alias(t) => self.edepth(t),
                KernelShape::Leaf => 1,
                KernelShape::App(f, a) => self.edepth(f).max(self.edepth(a)).saturating_add(1),
                KernelShape::Lam(_, _, t, b) | KernelShape::Pi(_, _, t, b) => {
                    self.edepth(t).max(self.edepth(b)).saturating_add(1)
                }
                KernelShape::Let(_, t, v, b) => self
                    .edepth(t)
                    .max(self.edepth(v))
                    .max(self.edepth(b))
                    .saturating_add(1),
                KernelShape::Proj(_, _, s) => self.edepth(s).saturating_add(1),
            };
            self.edepths.push(depth);
        }
        self.esizes.push(size);
    }

    /// Start a declaration: reset the per-declaration budget.
    pub(crate) fn begin_decl(&mut self) {
        self.decl_used = 0;
    }

    /// Charge `n` newly-materialized nodes against the per-declaration and file
    /// budgets. An over-budget declaration aborts with [`DECL_BUDGET_FEATURE`];
    /// the file budget is a hard [`BUDGET_FEATURE`] error. Charging `n` up
    /// front — for a Sort or Const, `n` includes the size of its (unmemoized)
    /// level subtree — keeps a sharing bomb from allocating.
    fn charge(&mut self, n: u64, pos: Position) -> ExportResult<()> {
        if self.decl_used.saturating_add(n) > self.decl_budget {
            return Err(ExportError::unsupported(pos, DECL_BUDGET_FEATURE));
        }
        if n > self.budget_left {
            return Err(ExportError::unsupported(pos, BUDGET_FEATURE));
        }
        self.budget_left -= n;
        self.decl_used = self.decl_used.saturating_add(n);
        if self.decl_used > self.max_decl_materialized {
            self.max_decl_materialized = self.decl_used;
        }
        self.materialized_nodes = self.materialized_nodes.saturating_add(n);
        Ok(())
    }
}

fn pop<T>(out: &mut Vec<T>, pos: Position) -> ExportResult<T> {
    out.pop()
        .ok_or_else(|| ExportError::internal(pos, "materializer value stack underflow"))
}

fn name_of(store: &RecordStore, idx: u32, pos: Position) -> ExportResult<Name> {
    store
        .kernel_name(idx)
        .cloned()
        .ok_or_else(|| ExportError::internal(pos, format!("name {idx} missing")))
}

/// Build the kernel [`Level`] of a level index (the caller has charged it).
fn build_level(store: &RecordStore, root: u32, pos: Position) -> ExportResult<Level> {
    enum Frame {
        Enter(u32),
        Exit(u32),
    }
    let get = |i: u32| {
        store
            .levels
            .get(i as usize)
            .copied()
            .ok_or_else(|| ExportError::internal(pos, format!("level node {i} missing")))
    };
    let mut stack = vec![Frame::Enter(root)];
    let mut out: Vec<Level> = Vec::new();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Enter(i) => match get(i)? {
                LevelRec::Zero => out.push(Level::zero()),
                LevelRec::Param(n) => out.push(Level::param(name_of(store, n, pos)?)),
                LevelRec::Succ(a) => {
                    stack.push(Frame::Exit(i));
                    stack.push(Frame::Enter(a));
                }
                LevelRec::Max(a, b) | LevelRec::IMax(a, b) => {
                    stack.push(Frame::Exit(i));
                    stack.push(Frame::Enter(b));
                    stack.push(Frame::Enter(a));
                }
            },
            Frame::Exit(i) => match get(i)? {
                LevelRec::Succ(_) => {
                    let a = pop(&mut out, pos)?;
                    out.push(Level::succ(a));
                }
                LevelRec::Max(_, _) => {
                    let b = pop(&mut out, pos)?;
                    let a = pop(&mut out, pos)?;
                    out.push(Level::max(a, b));
                }
                LevelRec::IMax(_, _) => {
                    let b = pop(&mut out, pos)?;
                    let a = pop(&mut out, pos)?;
                    out.push(Level::imax(a, b));
                }
                LevelRec::Zero | LevelRec::Param(_) => {
                    return Err(ExportError::internal(pos, "leaf level on exit stack"));
                }
            },
        }
    }
    pop(&mut out, pos)
}

/// Materialize the kernel [`Expr`] of an expression index.
///
/// A file-global memo maps each export index to the single shared [`Node`] it
/// materializes to, so cost is the number of *distinct* nodes newly built,
/// not the exploded tree size. An expression deeper than the checking
/// thread allows is not materialized at all ([`TERM_DEPTH_LIMIT`]).
///
/// # Errors
/// [`DECL_BUDGET_FEATURE`], [`BUDGET_FEATURE`] or [`TERM_DEPTH_LIMIT`] as named
/// unsupported errors, or an internal error on an inconsistent store.
pub fn materialize_expr(
    store: &RecordStore,
    st: &mut MatState,
    root: ExprIdx,
    pos: Position,
) -> ExportResult<Expr> {
    if st
        .term_depth_limit
        .is_some_and(|limit| st.edepth(root) > limit)
    {
        return Err(ExportError::unsupported(pos, TERM_DEPTH_LIMIT));
    }
    if st.memo.len() < store.exprs.len() {
        st.memo.resize(store.exprs.len(), None);
    }
    let node = build_expr(store, st, root, pos)?;
    // One shallow clone of the root (children are shared) so the caller
    // owns an `Expr`; the shared subtree stays interned in the memo.
    Ok((*node).clone())
}

fn intern(st: &mut MatState, i: u32, e: Expr) -> Node {
    let node = Node::new(e);
    if let Some(slot) = st.memo.get_mut(i as usize) {
        *slot = Some(node.clone());
    }
    node
}

fn memo_set(st: &mut MatState, i: u32, node: &Node) {
    if let Some(slot) = st.memo.get_mut(i as usize) {
        *slot = Some(node.clone());
    }
}

/// Iterative post-order expansion of an expression index into a *shared*
/// kernel tree. A memo hit short-circuits a whole subtree; each miss builds
/// one node, charges it and interns it.
fn build_expr(
    store: &RecordStore,
    st: &mut MatState,
    root: ExprIdx,
    pos: Position,
) -> ExportResult<Node> {
    enum Frame {
        Enter(u32),
        Exit(u32, KernelShape),
    }
    let mut stack = vec![Frame::Enter(root)];
    let mut out: Vec<Node> = Vec::new();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Enter(i) => {
                if let Some(Some(node)) = st.memo.get(i as usize) {
                    out.push(node.clone());
                    continue;
                }
                let rec = store
                    .exprs
                    .get(i as usize)
                    .ok_or_else(|| ExportError::internal(pos, format!("expr node {i} missing")))?;
                let shape = kernel_shape(rec);
                match shape {
                    KernelShape::Leaf => {
                        let e = match rec {
                            ExprRec::BVar(n) => {
                                st.charge(1, pos)?;
                                Expr::BVar(*n)
                            }
                            ExprRec::NatLit(n) => {
                                st.charge(1, pos)?;
                                Expr::Lit(Literal::Nat((**n).clone()))
                            }
                            ExprRec::StrLit(s) => {
                                st.charge(1, pos)?;
                                Expr::Lit(Literal::Str(s.to_string()))
                            }
                            ExprRec::Sort(l) => {
                                // Charge the Sort node plus its level subtree
                                // BEFORE building it: an over-budget level never
                                // reaches `build_level`.
                                st.charge(1u64.saturating_add(st.lsize(*l)), pos)?;
                                Expr::Sort(build_level(store, *l, pos)?)
                            }
                            ExprRec::Const { name, us } => {
                                let cost =
                                    us.iter().fold(1u64, |s, u| s.saturating_add(st.lsize(*u)));
                                st.charge(cost, pos)?;
                                let mut levels = Vec::with_capacity(us.len());
                                for u in us.iter() {
                                    levels.push(build_level(store, *u, pos)?);
                                }
                                Expr::Const(name_of(store, *name, pos)?, levels)
                            }
                            _ => return Err(ExportError::internal(pos, "non-leaf record as leaf")),
                        };
                        out.push(intern(st, i, e));
                    }
                    KernelShape::Alias(t) => {
                        stack.push(Frame::Exit(i, shape));
                        stack.push(Frame::Enter(t));
                    }
                    KernelShape::App(f, a) => {
                        stack.push(Frame::Exit(i, shape));
                        stack.push(Frame::Enter(a));
                        stack.push(Frame::Enter(f));
                    }
                    KernelShape::Lam(_, _, t, b) | KernelShape::Pi(_, _, t, b) => {
                        stack.push(Frame::Exit(i, shape));
                        stack.push(Frame::Enter(b));
                        stack.push(Frame::Enter(t));
                    }
                    KernelShape::Let(_, t, v, b) => {
                        stack.push(Frame::Exit(i, shape));
                        stack.push(Frame::Enter(b));
                        stack.push(Frame::Enter(v));
                        stack.push(Frame::Enter(t));
                    }
                    KernelShape::Proj(_, _, s) => {
                        stack.push(Frame::Exit(i, shape));
                        stack.push(Frame::Enter(s));
                    }
                }
            }
            Frame::Exit(i, shape) => {
                let e = match shape {
                    KernelShape::Alias(_) => {
                        // An erased record builds nothing and is charged
                        // nothing: it shares its target's node.
                        let target = pop(&mut out, pos)?;
                        memo_set(st, i, &target);
                        out.push(target);
                        continue;
                    }
                    KernelShape::App(_, _) => {
                        let a = pop(&mut out, pos)?;
                        let f = pop(&mut out, pos)?;
                        Expr::App(f, a)
                    }
                    KernelShape::Lam(bi, n, _, _) => {
                        let b = pop(&mut out, pos)?;
                        let t = pop(&mut out, pos)?;
                        Expr::Lam(bi, name_of(store, n, pos)?, t, b)
                    }
                    KernelShape::Pi(bi, n, _, _) => {
                        let b = pop(&mut out, pos)?;
                        let t = pop(&mut out, pos)?;
                        Expr::Pi(bi, name_of(store, n, pos)?, t, b)
                    }
                    KernelShape::Let(n, _, _, _) => {
                        let b = pop(&mut out, pos)?;
                        let v = pop(&mut out, pos)?;
                        let t = pop(&mut out, pos)?;
                        Expr::Let(name_of(store, n, pos)?, t, v, b)
                    }
                    KernelShape::Proj(n, field, _) => {
                        let s = pop(&mut out, pos)?;
                        Expr::Proj(name_of(store, n, pos)?, field, s)
                    }
                    KernelShape::Leaf => {
                        return Err(ExportError::internal(pos, "leaf expr on exit stack"));
                    }
                };
                st.charge(1, pos)?;
                out.push(intern(st, i, e));
            }
        }
    }
    pop(&mut out, pos)
}

fn names_of(store: &RecordStore, idxs: &[u32], pos: Position) -> ExportResult<Vec<Name>> {
    idxs.iter().map(|i| name_of(store, *i, pos)).collect()
}

fn constant_val(
    store: &RecordStore,
    st: &mut MatState,
    c: &ConstRec,
    pos: Position,
) -> ExportResult<ConstantVal> {
    Ok(ConstantVal {
        name: name_of(store, c.name, pos)?,
        level_params: names_of(store, &c.level_params, pos)?,
        ty: materialize_expr(store, st, c.ty, pos)?,
    })
}

/// Materialize one declaration record as the kernel-typed [`ExportDecl`] the
/// replay checks. The per-declaration budget is reset first.
///
/// # Errors
/// As [`materialize_expr`].
pub fn materialize_decl(
    store: &RecordStore,
    st: &mut MatState,
    rec: &DeclRec,
    pos: Position,
) -> ExportResult<ExportDecl> {
    st.begin_decl();
    Ok(match rec {
        DeclRec::Axiom { common, is_unsafe } => ExportDecl::Axiom(AxiomVal {
            common: constant_val(store, st, common, pos)?,
            is_unsafe: *is_unsafe,
        }),
        DeclRec::Defn(d) => ExportDecl::Definition(DefinitionVal {
            common: constant_val(store, st, &d.common, pos)?,
            value: materialize_expr(store, st, d.value, pos)?,
            hints: d.hints,
            safety: d.safety,
            all: names_of(store, &d.all, pos)?,
        }),
        DeclRec::Thm(d) => ExportDecl::Theorem(TheoremVal {
            common: constant_val(store, st, &d.common, pos)?,
            value: materialize_expr(store, st, d.value, pos)?,
            all: names_of(store, &d.all, pos)?,
        }),
        DeclRec::Opaque(d) => ExportDecl::Opaque(OpaqueVal {
            common: constant_val(store, st, &d.common, pos)?,
            value: materialize_expr(store, st, d.value, pos)?,
            is_unsafe: d.is_unsafe,
            all: names_of(store, &d.all, pos)?,
        }),
        DeclRec::Quot { common, kind } => ExportDecl::Quot(QuotVal {
            common: constant_val(store, st, common, pos)?,
            kind: *kind,
        }),
        DeclRec::Inductive(b) => {
            let mut types = Vec::with_capacity(b.types.len());
            for t in &b.types {
                types.push(InductiveVal {
                    common: constant_val(store, st, &t.common, pos)?,
                    num_params: t.num_params,
                    num_indices: t.num_indices,
                    all: names_of(store, &t.all, pos)?,
                    ctors: names_of(store, &t.ctors, pos)?,
                    num_nested: t.num_nested,
                    is_rec: t.is_rec,
                    is_unsafe: t.is_unsafe,
                    is_reflexive: t.is_reflexive,
                    // Not from the record (`isProp` is not one of Lean's
                    // fields, and the export has none); never installed: the
                    // replay installs the constant the kernel's port of
                    // `add_inductive` makes (`normalizes_to_zero` of the
                    // type's result level), the cache decoder the stored bit.
                    is_prop: false,
                });
            }
            let mut ctors = Vec::with_capacity(b.ctors.len());
            for c in &b.ctors {
                ctors.push(ConstructorVal {
                    common: constant_val(store, st, &c.common, pos)?,
                    induct: name_of(store, c.induct, pos)?,
                    cidx: c.cidx,
                    num_params: c.num_params,
                    num_fields: c.num_fields,
                    is_unsafe: c.is_unsafe,
                });
            }
            let mut recs = Vec::with_capacity(b.recs.len());
            for r in &b.recs {
                let common = constant_val(store, st, &r.common, pos)?;
                let all = names_of(store, &r.all, pos)?;
                let mut rules = Vec::with_capacity(r.rules.len());
                for rule in &r.rules {
                    rules.push(RecursorRule {
                        ctor: name_of(store, rule.ctor, pos)?,
                        nfields: rule.nfields,
                        rhs: materialize_expr(store, st, rule.rhs, pos)?,
                    });
                }
                recs.push(RecursorVal {
                    common,
                    all,
                    num_params: r.num_params,
                    num_indices: r.num_indices,
                    num_motives: r.num_motives,
                    num_minors: r.num_minors,
                    rules,
                    k: r.k,
                    is_unsafe: r.is_unsafe,
                });
            }
            ExportDecl::Inductive(InductiveBundle { types, ctors, recs })
        }
    })
}

/// The kernel names a declaration record introduces, without materializing
/// any expression (the oversized recovery of the reader).
///
/// # Errors
/// An internal error on an inconsistent store.
pub fn introduced_kernel_names(
    store: &RecordStore,
    rec: &DeclRec,
    pos: Position,
) -> ExportResult<Vec<Name>> {
    names_of(store, &rec.introduced_names(), pos)
}
