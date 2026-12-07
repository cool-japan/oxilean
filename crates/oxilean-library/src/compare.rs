//! Comparisons the gates use.
//!
//! * [`KernelComparer`]: two kernel constants, exactly (`Expr` equality),
//!   memoized on pairs of shared nodes, so that two separately built DAGs are
//!   compared in time linear in their sizes. (The derived `PartialEq` of
//!   `Expr` is exact too but walks a DAG as a tree when the two sides share
//!   no allocation.) Gate G-1 and `verify` use it.
//! * [`EqvComparer`]: two declaration-record parts of two record stores up
//!   to Lean's `Expr.eqv` (binder names and binder infos ignored, `mdata`
//!   compared), or, made with [`EqvComparer::new_exact`], by Lean's
//!   `Expr.equal` (binder names and binder infos compared too). Gate G-2
//!   uses the exact comparer: the dump shares its exports by what
//!   `Expr.equal` distinguishes (gatekeeper GK-1), so every binder is its
//!   own.

use std::collections::HashSet;

use oxilean_export::records::{
    ConstRec, CtorRec, DefnRec, ExprRec, InductTypeRec, LevelRec, OpaqueRec, RecursorRec, ThmRec,
};
use oxilean_export::RecordStore;
use oxilean_kernel::{ConstantInfo, Expr, Level};

/// Exact comparison of kernel constants, memoized on node pairs.
#[derive(Default)]
pub struct KernelComparer {
    equal: HashSet<(usize, usize)>,
}

fn placeholder() -> Expr {
    Expr::BVar(u32::MAX)
}

/// The constant with every expression replaced by a placeholder (compared
/// with the derived equality, which then touches no expression).
fn skeleton(ci: &ConstantInfo) -> ConstantInfo {
    let mut c = ci.clone();
    match &mut c {
        ConstantInfo::Axiom(v) => v.common.ty = placeholder(),
        ConstantInfo::Definition(v) => {
            v.common.ty = placeholder();
            v.value = placeholder();
        }
        ConstantInfo::Theorem(v) => {
            v.common.ty = placeholder();
            v.value = placeholder();
        }
        ConstantInfo::Opaque(v) => {
            v.common.ty = placeholder();
            v.value = placeholder();
        }
        ConstantInfo::Inductive(v) => v.common.ty = placeholder(),
        ConstantInfo::Constructor(v) => v.common.ty = placeholder(),
        ConstantInfo::Recursor(v) => {
            v.common.ty = placeholder();
            for r in &mut v.rules {
                r.rhs = placeholder();
            }
        }
        ConstantInfo::Quotient(v) => v.common.ty = placeholder(),
    }
    c
}

/// The expressions of a constant, in field order, borrowed in place.
fn exprs_of(ci: &ConstantInfo) -> Vec<&Expr> {
    match ci {
        ConstantInfo::Axiom(v) => vec![&v.common.ty],
        ConstantInfo::Definition(v) => vec![&v.common.ty, &v.value],
        ConstantInfo::Theorem(v) => vec![&v.common.ty, &v.value],
        ConstantInfo::Opaque(v) => vec![&v.common.ty, &v.value],
        ConstantInfo::Inductive(v) => vec![&v.common.ty],
        ConstantInfo::Constructor(v) => vec![&v.common.ty],
        ConstantInfo::Recursor(v) => std::iter::once(&v.common.ty)
            .chain(v.rules.iter().map(|r| &r.rhs))
            .collect(),
        ConstantInfo::Quotient(v) => vec![&v.common.ty],
    }
}

impl KernelComparer {
    /// A comparer with an empty memo. The memo holds addresses of shared
    /// nodes, so one comparer must only be used while the constants it has
    /// compared are alive (as in [`crate::verify::compare_env`]).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `None` when the constants are equal, else the first difference.
    pub fn diff(&mut self, a: &ConstantInfo, b: &ConstantInfo) -> Option<String> {
        if skeleton(a) != skeleton(b) {
            return Some(format!(
                "{}: the fields other than expressions differ",
                a.name()
            ));
        }
        let (ea, eb) = (exprs_of(a), exprs_of(b));
        if ea.len() != eb.len() {
            return Some(format!("{}: expression counts differ", a.name()));
        }
        for (k, (x, y)) in ea.iter().zip(eb.iter()).enumerate() {
            if !self.expr_eq(x, y) {
                return Some(format!("{}: expression {k} differs", a.name()));
            }
        }
        None
    }

    /// Exact equality of two kernel expressions. Only pairs of shared nodes
    /// (reached through a `Node`) are memoized, and only once the whole
    /// comparison has succeeded.
    pub fn expr_eq(&mut self, a: &Expr, b: &Expr) -> bool {
        let mut pending: HashSet<(usize, usize)> = HashSet::new();
        let mut stack: Vec<(&Expr, &Expr, bool)> = vec![(a, b, false)];
        while let Some((x, y, shared)) = stack.pop() {
            let key = (
                std::ptr::from_ref(x) as usize,
                std::ptr::from_ref(y) as usize,
            );
            if key.0 == key.1 || (shared && (self.equal.contains(&key) || pending.contains(&key))) {
                continue;
            }
            let ok = match (x, y) {
                (Expr::Sort(l), Expr::Sort(m)) => l == m,
                (Expr::BVar(i), Expr::BVar(j)) => i == j,
                (Expr::FVar(i), Expr::FVar(j)) => i == j,
                (Expr::Const(n, ls), Expr::Const(m, ms)) => n == m && level_lists_eq(ls, ms),
                (Expr::App(f, a1), Expr::App(g, a2)) => {
                    stack.push((f, g, true));
                    stack.push((a1, a2, true));
                    true
                }
                (Expr::Lam(bi, n, t, b1), Expr::Lam(bj, m, u, b2))
                | (Expr::Pi(bi, n, t, b1), Expr::Pi(bj, m, u, b2)) => {
                    stack.push((t, u, true));
                    stack.push((b1, b2, true));
                    bi == bj && n == m
                }
                (Expr::Let(n, t, v, b1), Expr::Let(m, u, w, b2)) => {
                    stack.push((t, u, true));
                    stack.push((v, w, true));
                    stack.push((b1, b2, true));
                    n == m
                }
                (Expr::Lit(l), Expr::Lit(m)) => l == m,
                (Expr::Proj(n, i, s), Expr::Proj(m, j, t)) => {
                    stack.push((s, t, true));
                    n == m && i == j
                }
                _ => false,
            };
            if !ok {
                return false;
            }
            if shared {
                pending.insert(key);
            }
        }
        self.equal.extend(pending);
        true
    }
}

fn level_lists_eq(a: &[Level], b: &[Level]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y)
}

/// One constant of a declaration record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclPart {
    /// An axiom (name, universe parameters, type) and `isUnsafe`.
    Axiom(ConstRec, bool),
    /// A definition.
    Defn(DefnRec),
    /// A theorem.
    Thm(ThmRec),
    /// An opaque constant.
    Opaque(OpaqueRec),
    /// A quotient primitive.
    Quot(ConstRec, oxilean_kernel::QuotKind),
    /// An inductive type.
    Induct(InductTypeRec),
    /// A constructor.
    Ctor(CtorRec),
    /// A recursor.
    Rec(RecursorRec),
}

impl DeclPart {
    /// The constant's name index.
    #[must_use]
    pub fn common(&self) -> &ConstRec {
        match self {
            DeclPart::Axiom(c, _) | DeclPart::Quot(c, _) => c,
            DeclPart::Defn(d) => &d.common,
            DeclPart::Thm(d) => &d.common,
            DeclPart::Opaque(d) => &d.common,
            DeclPart::Induct(d) => &d.common,
            DeclPart::Ctor(d) => &d.common,
            DeclPart::Rec(d) => &d.common,
        }
    }

    /// A short kind label.
    #[must_use]
    pub fn kind_label(&self) -> &'static str {
        match self {
            DeclPart::Axiom(..) => "axiom",
            DeclPart::Defn(_) => "defn",
            DeclPart::Thm(_) => "thm",
            DeclPart::Opaque(_) => "opaque",
            DeclPart::Quot(..) => "quot",
            DeclPart::Induct(_) => "induct",
            DeclPart::Ctor(_) => "ctor",
            DeclPart::Rec(_) => "rec",
        }
    }
}

/// The constants of a declaration record, in record order.
#[must_use]
pub fn split_decl(d: &oxilean_export::records::DeclRec) -> Vec<DeclPart> {
    use oxilean_export::records::DeclRec;
    match d {
        DeclRec::Axiom { common, is_unsafe } => vec![DeclPart::Axiom(common.clone(), *is_unsafe)],
        DeclRec::Defn(x) => vec![DeclPart::Defn(x.clone())],
        DeclRec::Thm(x) => vec![DeclPart::Thm(x.clone())],
        DeclRec::Opaque(x) => vec![DeclPart::Opaque(x.clone())],
        DeclRec::Quot { common, kind } => vec![DeclPart::Quot(common.clone(), *kind)],
        DeclRec::Inductive(b) => b
            .types
            .iter()
            .cloned()
            .map(DeclPart::Induct)
            .chain(b.ctors.iter().cloned().map(DeclPart::Ctor))
            .chain(b.recs.iter().cloned().map(DeclPart::Rec))
            .collect(),
    }
}

/// Comparison of record parts of two stores up to `Expr.eqv`, or exactly.
pub struct EqvComparer<'a> {
    a: &'a RecordStore,
    b: &'a RecordStore,
    equal: HashSet<(u32, u32)>,
    /// Compare binder names and binder infos (`Expr.equal`).
    exact: bool,
}

impl<'a> EqvComparer<'a> {
    /// A comparer of store `a` against store `b`.
    #[must_use]
    pub fn new(a: &'a RecordStore, b: &'a RecordStore) -> Self {
        Self {
            a,
            b,
            equal: HashSet::new(),
            exact: false,
        }
    }

    /// A comparer by Lean's `Expr.equal`: binder names and binder infos are
    /// compared as well.
    #[must_use]
    pub fn new_exact(a: &'a RecordStore, b: &'a RecordStore) -> Self {
        Self {
            exact: true,
            ..Self::new(a, b)
        }
    }

    fn name_eq(&self, x: u32, y: u32) -> bool {
        match (self.a.kernel_name(x), self.b.kernel_name(y)) {
            (Some(n), Some(m)) => n == m,
            _ => false,
        }
    }

    fn names_eq(&self, x: &[u32], y: &[u32]) -> bool {
        x.len() == y.len() && x.iter().zip(y).all(|(&p, &q)| self.name_eq(p, q))
    }

    fn level_eq(&self, x: u32, y: u32) -> bool {
        let mut stack = vec![(x, y)];
        while let Some((p, q)) = stack.pop() {
            let ok = match (self.a.levels.get(p as usize), self.b.levels.get(q as usize)) {
                (Some(LevelRec::Zero), Some(LevelRec::Zero)) => true,
                (Some(LevelRec::Succ(i)), Some(LevelRec::Succ(j))) => {
                    stack.push((*i, *j));
                    true
                }
                (Some(LevelRec::Max(i, k)), Some(LevelRec::Max(j, l)))
                | (Some(LevelRec::IMax(i, k)), Some(LevelRec::IMax(j, l))) => {
                    stack.push((*i, *j));
                    stack.push((*k, *l));
                    true
                }
                (Some(LevelRec::Param(n)), Some(LevelRec::Param(m))) => self.name_eq(*n, *m),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        true
    }

    /// `Expr.eqv` of expression `x` of store `a` and `y` of store `b`.
    pub fn expr_eqv(&mut self, x: u32, y: u32) -> bool {
        let mut pending: HashSet<(u32, u32)> = HashSet::new();
        let mut stack = vec![(x, y)];
        while let Some((p, q)) = stack.pop() {
            if self.equal.contains(&(p, q)) || pending.contains(&(p, q)) {
                continue;
            }
            let (Some(ea), Some(eb)) = (self.a.exprs.get(p as usize), self.b.exprs.get(q as usize))
            else {
                return false;
            };
            let ok = match (ea, eb) {
                (ExprRec::BVar(i), ExprRec::BVar(j)) => i == j,
                (ExprRec::Sort(l), ExprRec::Sort(m)) => self.level_eq(*l, *m),
                (ExprRec::Const { name: n, us: ls }, ExprRec::Const { name: m, us: ms }) => {
                    self.name_eq(*n, *m)
                        && ls.len() == ms.len()
                        && ls.iter().zip(ms.iter()).all(|(l, m)| self.level_eq(*l, *m))
                }
                (ExprRec::App { fun: f, arg: a1 }, ExprRec::App { fun: g, arg: a2 }) => {
                    stack.push((*f, *g));
                    stack.push((*a1, *a2));
                    true
                }
                (ExprRec::Lam(b1), ExprRec::Lam(b2))
                | (ExprRec::ForallE(b1), ExprRec::ForallE(b2)) => {
                    // `Expr.eqv` ignores binder names and binder infos;
                    // `Expr.equal` compares them.
                    stack.push((b1.ty, b2.ty));
                    stack.push((b1.body, b2.body));
                    !self.exact || (b1.info == b2.info && self.name_eq(b1.name, b2.name))
                }
                (
                    ExprRec::LetE {
                        ty: t,
                        value: v,
                        body: b1,
                        nondep: n1,
                        name: m1,
                    },
                    ExprRec::LetE {
                        ty: u,
                        value: w,
                        body: b2,
                        nondep: n2,
                        name: m2,
                    },
                ) => {
                    // The bound name is a binder name (ignored up to
                    // `Expr.eqv`, compared exactly); `nondep` is compared.
                    stack.push((*t, *u));
                    stack.push((*v, *w));
                    stack.push((*b1, *b2));
                    n1 == n2 && (!self.exact || self.name_eq(*m1, *m2))
                }
                (ExprRec::NatLit(i), ExprRec::NatLit(j)) => i == j,
                (ExprRec::StrLit(s), ExprRec::StrLit(t)) => s == t,
                (ExprRec::MData { data: d, expr: e }, ExprRec::MData { data: f, expr: g }) => {
                    stack.push((*e, *g));
                    d == f
                }
                (
                    ExprRec::Proj {
                        type_name: n,
                        idx: i,
                        structure: s,
                    },
                    ExprRec::Proj {
                        type_name: m,
                        idx: j,
                        structure: t,
                    },
                ) => {
                    stack.push((*s, *t));
                    self.name_eq(*n, *m) && i == j
                }
                _ => false,
            };
            if !ok {
                return false;
            }
            pending.insert((p, q));
        }
        self.equal.extend(pending);
        true
    }

    fn common_eq(&mut self, x: &ConstRec, y: &ConstRec) -> bool {
        self.name_eq(x.name, y.name)
            && self.names_eq(&x.level_params, &y.level_params)
            && self.expr_eqv(x.ty, y.ty)
    }

    /// `None` when part `x` of store `a` equals part `y` of store `b` (up to
    /// `Expr.eqv`, or by `Expr.equal` for an exact comparer), else what
    /// differs.
    pub fn part_diff(&mut self, x: &DeclPart, y: &DeclPart) -> Option<&'static str> {
        if !self.common_eq(x.common(), y.common()) {
            return Some("name, universe parameters or type");
        }
        let ok = match (x, y) {
            (DeclPart::Axiom(_, u), DeclPart::Axiom(_, v)) => u == v,
            (DeclPart::Defn(d), DeclPart::Defn(e)) => {
                d.hints == e.hints
                    && d.safety == e.safety
                    && self.names_eq(&d.all, &e.all)
                    && self.expr_eqv(d.value, e.value)
            }
            (DeclPart::Thm(d), DeclPart::Thm(e)) => {
                self.names_eq(&d.all, &e.all) && self.expr_eqv(d.value, e.value)
            }
            (DeclPart::Opaque(d), DeclPart::Opaque(e)) => {
                d.is_unsafe == e.is_unsafe
                    && self.names_eq(&d.all, &e.all)
                    && self.expr_eqv(d.value, e.value)
            }
            (DeclPart::Quot(_, k), DeclPart::Quot(_, l)) => k == l,
            (DeclPart::Induct(d), DeclPart::Induct(e)) => {
                d.num_params == e.num_params
                    && d.num_indices == e.num_indices
                    && d.num_nested == e.num_nested
                    && d.is_rec == e.is_rec
                    && d.is_reflexive == e.is_reflexive
                    && d.is_unsafe == e.is_unsafe
                    && self.names_eq(&d.all, &e.all)
                    && self.names_eq(&d.ctors, &e.ctors)
            }
            (DeclPart::Ctor(d), DeclPart::Ctor(e)) => {
                self.name_eq(d.induct, e.induct)
                    && d.cidx == e.cidx
                    && d.num_params == e.num_params
                    && d.num_fields == e.num_fields
                    && d.is_unsafe == e.is_unsafe
            }
            (DeclPart::Rec(d), DeclPart::Rec(e)) => {
                d.num_params == e.num_params
                    && d.num_indices == e.num_indices
                    && d.num_motives == e.num_motives
                    && d.num_minors == e.num_minors
                    && d.k == e.k
                    && d.is_unsafe == e.is_unsafe
                    && self.names_eq(&d.all, &e.all)
                    && d.rules.len() == e.rules.len()
                    && d.rules.iter().zip(e.rules.iter()).all(|(r, s)| {
                        r.nfields == s.nfields
                            && self.name_eq(r.ctor, s.ctor)
                            && self.expr_eqv(r.rhs, s.rhs)
                    })
            }
            _ => return Some("kind"),
        };
        if ok {
            None
        } else {
            Some("fields or value")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::KernelComparer;
    use oxilean_kernel::{Expr, Node};

    fn leaf(i: u32) -> Node {
        Node::new(Expr::BVar(i))
    }

    #[test]
    fn equal_dags_built_apart_are_equal() {
        let a = Node::new(Expr::App(leaf(0), leaf(1)));
        let b = Node::new(Expr::App(leaf(0), leaf(1)));
        let mut cmp = KernelComparer::new();
        assert!(cmp.expr_eq(
            &Expr::App(a.clone(), a.clone()),
            &Expr::App(b.clone(), b.clone())
        ));
        assert!(cmp.expr_eq(&Expr::App(a.clone(), leaf(7)), &Expr::App(b, leaf(7))));
    }

    /// A pair whose comparison failed below it must not be remembered as
    /// equal: a later comparison through the same shared nodes must fail.
    #[test]
    fn a_failed_comparison_leaves_no_stale_equal_pair() {
        let (s, t) = (leaf(0), leaf(0));
        let a = Node::new(Expr::App(s.clone(), leaf(1)));
        let b = Node::new(Expr::App(t.clone(), leaf(2)));
        let mut cmp = KernelComparer::new();
        assert!(!cmp.expr_eq(
            &Expr::App(a.clone(), s.clone()),
            &Expr::App(b.clone(), t.clone())
        ));
        assert!(!cmp.expr_eq(&Expr::App(s, a), &Expr::App(t, b)));
    }
}
