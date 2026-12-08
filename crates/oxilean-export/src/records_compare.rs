//! Structural comparison of declaration records across two stores, constant
//! by constant, independent of indices.
//!
//! Two declarations are the same when they have the same kind, every field
//! the format has is equal (names compared as names, universe levels and
//! expressions as trees), and the trees agree on everything the records keep:
//! binder names and binder infos, `mdata` payloads, and `letE`'s `nondep`
//! flag — Lean's `Expr.equal`, not `Expr.eqv` (plan decision D12). Shared
//! subtrees are compared once (a memo of index pairs already proven equal).

use std::collections::{HashMap, HashSet};

use oxilean_kernel::Name;

use crate::records::{
    ConstRec, DeclRec, ExprIdx, ExprRec, LevelIdx, LevelRec, NameIdx, RecordStore,
};

/// The outcome of [`compare_stores`].
#[derive(Debug, Clone, Default)]
pub struct StoreComparison {
    /// Declarations present in both stores (by primary name) and compared.
    pub compared: usize,
    /// Primary names only the first store declares.
    pub only_in_first: Vec<Name>,
    /// Primary names only the second store declares.
    pub only_in_second: Vec<Name>,
    /// Declarations that differ, with the first difference found.
    pub differing: Vec<(Name, String)>,
}

impl StoreComparison {
    /// `true` when both stores declare the same constants and none differs.
    #[must_use]
    pub fn is_equal(&self) -> bool {
        self.only_in_first.is_empty() && self.only_in_second.is_empty() && self.differing.is_empty()
    }
}

/// Compare every declaration of `a` with the declaration of the same primary
/// name in `b`.
#[must_use]
pub fn compare_stores(a: &RecordStore, b: &RecordStore) -> StoreComparison {
    let mut out = StoreComparison::default();
    let by_name = |s: &RecordStore| -> HashMap<Name, usize> {
        let mut m = HashMap::new();
        for (i, d) in s.decls.iter().enumerate() {
            if let Some(n) = d.primary_name().and_then(|n| s.kernel_name(n)) {
                m.entry(n.clone()).or_insert(i);
            }
        }
        m
    };
    let bmap = by_name(b);
    let amap = by_name(a);
    let mut cmp = Comparer::new(a, b);
    for (i, d) in a.decls.iter().enumerate() {
        let Some(name) = d.primary_name().and_then(|n| a.kernel_name(n)).cloned() else {
            continue;
        };
        if amap.get(&name) != Some(&i) {
            continue;
        }
        match bmap.get(&name) {
            None => out.only_in_first.push(name),
            Some(&j) => {
                out.compared += 1;
                if let Err(why) = cmp.decl(d, &b.decls[j]) {
                    out.differing.push((name, why));
                }
            }
        }
    }
    for (i, d) in b.decls.iter().enumerate() {
        if let Some(name) = d.primary_name().and_then(|n| b.kernel_name(n)) {
            if bmap.get(name) == Some(&i) && !amap.contains_key(name) {
                out.only_in_second.push(name.clone());
            }
        }
    }
    out
}

/// A comparer of records of two stores.
pub struct Comparer<'s> {
    a: &'s RecordStore,
    b: &'s RecordStore,
    expr_memo: HashSet<(ExprIdx, ExprIdx)>,
    level_memo: HashSet<(LevelIdx, LevelIdx)>,
}

type Cmp = Result<(), String>;

impl<'s> Comparer<'s> {
    /// A comparer of records of `a` with records of `b`.
    #[must_use]
    pub fn new(a: &'s RecordStore, b: &'s RecordStore) -> Self {
        Self {
            a,
            b,
            expr_memo: HashSet::new(),
            level_memo: HashSet::new(),
        }
    }

    fn name(&self, x: NameIdx, y: NameIdx, what: &str) -> Cmp {
        match (self.a.kernel_name(x), self.b.kernel_name(y)) {
            (Some(p), Some(q)) if p == q => Ok(()),
            (p, q) => {
                let show = |n: Option<&Name>| {
                    n.map_or_else(|| "<out of range>".to_string(), Name::to_string)
                };
                Err(format!("{what}: name {} vs {}", show(p), show(q)))
            }
        }
    }

    fn names(&self, x: &[NameIdx], y: &[NameIdx], what: &str) -> Cmp {
        if x.len() != y.len() {
            return Err(format!("{what}: {} names vs {}", x.len(), y.len()));
        }
        for (p, q) in x.iter().zip(y) {
            self.name(*p, *q, what)?;
        }
        Ok(())
    }

    fn flag<T: PartialEq + std::fmt::Debug>(x: T, y: T, what: &str) -> Cmp {
        if x == y {
            Ok(())
        } else {
            Err(format!("{what}: {x:?} vs {y:?}"))
        }
    }

    /// Compare two levels as trees.
    fn level(&mut self, x: LevelIdx, y: LevelIdx, what: &str) -> Cmp {
        let mut stack = vec![(x, y)];
        let mut seen = HashSet::new();
        while let Some((p, q)) = stack.pop() {
            if self.level_memo.contains(&(p, q)) || !seen.insert((p, q)) {
                continue;
            }
            let (lp, lq) = match (self.a.levels.get(p as usize), self.b.levels.get(q as usize)) {
                (Some(lp), Some(lq)) => (*lp, *lq),
                _ => return Err(format!("{what}: level index out of range")),
            };
            match (lp, lq) {
                (LevelRec::Zero, LevelRec::Zero) => {}
                (LevelRec::Succ(a), LevelRec::Succ(b)) => stack.push((a, b)),
                (LevelRec::Max(a1, a2), LevelRec::Max(b1, b2))
                | (LevelRec::IMax(a1, a2), LevelRec::IMax(b1, b2)) => {
                    stack.push((a1, b1));
                    stack.push((a2, b2));
                }
                (LevelRec::Param(m), LevelRec::Param(n)) => self.name(m, n, what)?,
                (lp, lq) => return Err(format!("{what}: level {lp:?} vs {lq:?}")),
            }
        }
        self.level_memo.extend(seen);
        Ok(())
    }

    fn levels(&mut self, x: &[LevelIdx], y: &[LevelIdx], what: &str) -> Cmp {
        if x.len() != y.len() {
            return Err(format!(
                "{what}: {} universe arguments vs {}",
                x.len(),
                y.len()
            ));
        }
        for (p, q) in x.iter().zip(y) {
            self.level(*p, *q, what)?;
        }
        Ok(())
    }

    /// Compare two expressions as trees (binder names, binder infos, `mdata`
    /// and `nondep` included).
    ///
    /// # Errors
    /// The first difference found.
    pub fn expr(&mut self, x: ExprIdx, y: ExprIdx, what: &str) -> Cmp {
        let mut stack = vec![(x, y)];
        let mut seen = HashSet::new();
        while let Some((p, q)) = stack.pop() {
            if self.expr_memo.contains(&(p, q)) || !seen.insert((p, q)) {
                continue;
            }
            let (ep, eq) = match (self.a.exprs.get(p as usize), self.b.exprs.get(q as usize)) {
                (Some(ep), Some(eq)) => (ep, eq),
                _ => return Err(format!("{what}: expression index out of range")),
            };
            match (ep, eq) {
                (ExprRec::BVar(m), ExprRec::BVar(n)) => Self::flag(m, n, what)?,
                (ExprRec::Sort(l), ExprRec::Sort(m)) => self.level(*l, *m, what)?,
                (ExprRec::Const { name: m, us: u }, ExprRec::Const { name: n, us: v }) => {
                    self.name(*m, *n, what)?;
                    self.levels(u, v, what)?;
                }
                (ExprRec::App { fun: f, arg: a }, ExprRec::App { fun: g, arg: b }) => {
                    stack.push((*a, *b));
                    stack.push((*f, *g));
                }
                (ExprRec::Lam(b1), ExprRec::Lam(b2))
                | (ExprRec::ForallE(b1), ExprRec::ForallE(b2)) => {
                    self.name(b1.name, b2.name, &format!("{what} (binder name)"))?;
                    Self::flag(b1.info, b2.info, &format!("{what} (binder info)"))?;
                    stack.push((b1.body, b2.body));
                    stack.push((b1.ty, b2.ty));
                }
                (
                    ExprRec::LetE {
                        name: n1,
                        ty: t1,
                        value: v1,
                        body: d1,
                        nondep: k1,
                    },
                    ExprRec::LetE {
                        name: n2,
                        ty: t2,
                        value: v2,
                        body: d2,
                        nondep: k2,
                    },
                ) => {
                    self.name(*n1, *n2, &format!("{what} (let name)"))?;
                    Self::flag(k1, k2, &format!("{what} (letE nondep)"))?;
                    stack.push((*d1, *d2));
                    stack.push((*v1, *v2));
                    stack.push((*t1, *t2));
                }
                (ExprRec::NatLit(m), ExprRec::NatLit(n)) => Self::flag(m, n, what)?,
                (ExprRec::StrLit(m), ExprRec::StrLit(n)) => Self::flag(m, n, what)?,
                (ExprRec::MData { data: d1, expr: e1 }, ExprRec::MData { data: d2, expr: e2 }) => {
                    Self::flag(d1, d2, &format!("{what} (mdata payload)"))?;
                    stack.push((*e1, *e2));
                }
                (
                    ExprRec::Proj {
                        type_name: n1,
                        idx: i1,
                        structure: s1,
                    },
                    ExprRec::Proj {
                        type_name: n2,
                        idx: i2,
                        structure: s2,
                    },
                ) => {
                    self.name(*n1, *n2, what)?;
                    Self::flag(i1, i2, what)?;
                    stack.push((*s1, *s2));
                }
                (ep, eq) => return Err(format!("{what}: {} vs {}", expr_kind(ep), expr_kind(eq))),
            }
        }
        self.expr_memo.extend(seen);
        Ok(())
    }

    fn common(&mut self, x: &ConstRec, y: &ConstRec, what: &str) -> Cmp {
        self.name(x.name, y.name, &format!("{what} name"))?;
        self.names(
            &x.level_params,
            &y.level_params,
            &format!("{what} levelParams"),
        )?;
        self.expr(x.ty, y.ty, &format!("{what} type"))
    }

    /// Compare two declaration records.
    ///
    /// # Errors
    /// The first difference found.
    pub fn decl(&mut self, x: &DeclRec, y: &DeclRec) -> Cmp {
        match (x, y) {
            (
                DeclRec::Axiom {
                    common: c1,
                    is_unsafe: u1,
                },
                DeclRec::Axiom {
                    common: c2,
                    is_unsafe: u2,
                },
            ) => {
                self.common(c1, c2, "axiom")?;
                Self::flag(u1, u2, "axiom isUnsafe")
            }
            (DeclRec::Defn(a), DeclRec::Defn(b)) => {
                self.common(&a.common, &b.common, "def")?;
                self.expr(a.value, b.value, "def value")?;
                Self::flag(a.hints, b.hints, "def hints")?;
                Self::flag(a.safety, b.safety, "def safety")?;
                self.names(&a.all, &b.all, "def all")
            }
            (DeclRec::Thm(a), DeclRec::Thm(b)) => {
                self.common(&a.common, &b.common, "thm")?;
                self.expr(a.value, b.value, "thm value")?;
                self.names(&a.all, &b.all, "thm all")
            }
            (DeclRec::Opaque(a), DeclRec::Opaque(b)) => {
                self.common(&a.common, &b.common, "opaque")?;
                self.expr(a.value, b.value, "opaque value")?;
                Self::flag(a.is_unsafe, b.is_unsafe, "opaque isUnsafe")?;
                self.names(&a.all, &b.all, "opaque all")
            }
            (
                DeclRec::Quot {
                    common: c1,
                    kind: k1,
                },
                DeclRec::Quot {
                    common: c2,
                    kind: k2,
                },
            ) => {
                self.common(c1, c2, "quot")?;
                Self::flag(k1, k2, "quot kind")
            }
            (DeclRec::Inductive(a), DeclRec::Inductive(b)) => {
                Self::flag(a.types.len(), b.types.len(), "inductive types")?;
                Self::flag(a.ctors.len(), b.ctors.len(), "inductive ctors")?;
                Self::flag(a.recs.len(), b.recs.len(), "inductive recs")?;
                for (t, u) in a.types.iter().zip(&b.types) {
                    self.common(&t.common, &u.common, "inductive type")?;
                    Self::flag(
                        (t.num_params, t.num_indices, t.num_nested),
                        (u.num_params, u.num_indices, u.num_nested),
                        "inductive numParams/numIndices/numNested",
                    )?;
                    Self::flag(
                        (t.is_rec, t.is_reflexive, t.is_unsafe),
                        (u.is_rec, u.is_reflexive, u.is_unsafe),
                        "inductive isRec/isReflexive/isUnsafe",
                    )?;
                    self.names(&t.all, &u.all, "inductive all")?;
                    self.names(&t.ctors, &u.ctors, "inductive ctors")?;
                }
                for (c, d) in a.ctors.iter().zip(&b.ctors) {
                    self.common(&c.common, &d.common, "constructor")?;
                    self.name(c.induct, d.induct, "constructor induct")?;
                    Self::flag(
                        (c.cidx, c.num_params, c.num_fields, c.is_unsafe),
                        (d.cidx, d.num_params, d.num_fields, d.is_unsafe),
                        "constructor cidx/numParams/numFields/isUnsafe",
                    )?;
                }
                for (r, s) in a.recs.iter().zip(&b.recs) {
                    self.common(&r.common, &s.common, "recursor")?;
                    self.names(&r.all, &s.all, "recursor all")?;
                    Self::flag(
                        (r.num_params, r.num_indices, r.num_motives, r.num_minors),
                        (s.num_params, s.num_indices, s.num_motives, s.num_minors),
                        "recursor numParams/numIndices/numMotives/numMinors",
                    )?;
                    Self::flag(
                        (r.k, r.is_unsafe),
                        (s.k, s.is_unsafe),
                        "recursor k/isUnsafe",
                    )?;
                    Self::flag(r.rules.len(), s.rules.len(), "recursor rules")?;
                    for (p, q) in r.rules.iter().zip(&s.rules) {
                        self.name(p.ctor, q.ctor, "rule ctor")?;
                        Self::flag(p.nfields, q.nfields, "rule nfields")?;
                        self.expr(p.rhs, q.rhs, "rule rhs")?;
                    }
                }
                Ok(())
            }
            (x, y) => Err(format!("kind {} vs {}", x.kind_label(), y.kind_label())),
        }
    }
}

fn expr_kind(e: &ExprRec) -> &'static str {
    match e {
        ExprRec::BVar(_) => "bvar",
        ExprRec::Sort(_) => "sort",
        ExprRec::Const { .. } => "const",
        ExprRec::App { .. } => "app",
        ExprRec::Lam(_) => "lam",
        ExprRec::ForallE(_) => "forallE",
        ExprRec::LetE { .. } => "letE",
        ExprRec::NatLit(_) => "natVal",
        ExprRec::StrLit(_) => "strVal",
        ExprRec::MData { .. } => "mdata",
        ExprRec::Proj { .. } => "proj",
    }
}
