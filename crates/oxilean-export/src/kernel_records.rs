//! From kernel declarations back to records: the kernel side of the writer.
//!
//! [`KernelRecords`] turns kernel-typed declarations ([`ExportDecl`], or the
//! constants a replay left in its [`Environment`]) into a [`RecordStore`],
//! which [`crate::writer::write_export`] then writes. Names and levels are
//! shared by structural equality and expressions up to alpha equivalence
//! (binder names and binder infos ignored; the first one met wins), as
//! LeanExport shares Lean's expressions (`visitedExprs` keyed by Lean's
//! `BEq Expr`, which is `Expr.eqv`). [`KernelRecords::new_exact`] shares
//! expressions by what Lean's `Expr.equal` distinguishes instead (binder
//! names and binder infos kept apart), as the library dump does. The
//! kernel's `Expr` has no `mdata` and no `nondep` (wave E1 adds them), so a
//! store built here has neither.

use std::collections::HashMap;

use oxilean_kernel::{
    ConstantInfo, ConstantVal, Environment, Expr, Level, LevelView, Literal, Name, NameView, Node,
};

use crate::model::{ExportDecl, Meta};
use crate::records::{
    BinderRec, ConstRec, CtorRec, DeclRec, DefnRec, ExprIdx, ExprRec, InductTypeRec, InductiveRec,
    LevelIdx, LevelRec, NameIdx, NameRec, OpaqueRec, RecordStore, RecursorRec, RuleRec, ThmRec,
};

/// A binder info as a small key.
fn binder_info_code(bi: oxilean_kernel::BinderInfo) -> u8 {
    match bi {
        oxilean_kernel::BinderInfo::Default => 0,
        oxilean_kernel::BinderInfo::Implicit => 1,
        oxilean_kernel::BinderInfo::StrictImplicit => 2,
        oxilean_kernel::BinderInfo::InstImplicit => 3,
    }
}

/// Builds a [`RecordStore`] from kernel declarations.
pub struct KernelRecords {
    store: RecordStore,
    names: HashMap<Name, NameIdx>,
    levels: HashMap<LevelRec, LevelIdx>,
    exprs: HashMap<AlphaKey, ExprIdx>,
    /// Share by `Expr.equal` (binder names and infos part of the key).
    exact: bool,
    /// Shared kernel nodes already converted (keyed by allocation; the node
    /// is kept alive by the entry so the address cannot be reused).
    nodes: HashMap<usize, (Node, ExprIdx)>,
}

/// An expression up to alpha equivalence, by its children's indices.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AlphaKey {
    BVar(u32),
    Sort(LevelIdx),
    Const(NameIdx, Box<[LevelIdx]>),
    App(ExprIdx, ExprIdx),
    Lam(ExprIdx, ExprIdx),
    Pi(ExprIdx, ExprIdx),
    Let(ExprIdx, ExprIdx, ExprIdx),
    Nat(Box<oxilean_kernel::BigNat>),
    Str(Box<str>),
    Proj(NameIdx, u32, ExprIdx),
    /// Exact mode: a binder with its name and binder info (`true` = lambda).
    Binder(bool, ExprIdx, ExprIdx, NameIdx, u8),
    /// Exact mode: a `let` with its bound name.
    LetNamed(ExprIdx, ExprIdx, ExprIdx, NameIdx),
}

impl KernelRecords {
    /// An empty builder; the store gets `meta` as its header.
    #[must_use]
    pub fn new(meta: Meta) -> Self {
        let mut names = HashMap::new();
        names.insert(Name::anonymous(), 0);
        Self {
            store: RecordStore::new(meta),
            names,
            levels: HashMap::new(),
            exprs: HashMap::new(),
            exact: false,
            nodes: HashMap::new(),
        }
    }

    /// An empty builder that shares expressions by `Expr.equal` (binder
    /// names and binder infos distinguished), as the library dump shares its
    /// exports; the store gets `meta` as its header.
    #[must_use]
    pub fn new_exact(meta: Meta) -> Self {
        Self {
            exact: true,
            ..Self::new(meta)
        }
    }

    /// The finished store.
    #[must_use]
    pub fn finish(self) -> RecordStore {
        self.store
    }

    fn name(&mut self, n: &Name) -> Result<NameIdx, String> {
        if let Some(&i) = self.names.get(n) {
            return Ok(i);
        }
        // Prefixes first, iteratively.
        let mut chain = vec![n.clone()];
        loop {
            let parent = match chain.last().map(Name::view) {
                Some(NameView::Str(p, _) | NameView::Num(p, _)) => p.clone(),
                _ => return Err("anonymous name in a chain".to_string()),
            };
            if self.names.contains_key(&parent) {
                break;
            }
            chain.push(parent);
        }
        while let Some(m) = chain.pop() {
            let rec = match m.view() {
                NameView::Str(p, s) => NameRec::Str {
                    pre: self.names[p],
                    s: s.into(),
                },
                NameView::Num(p, i) => NameRec::Num {
                    pre: self.names[p],
                    i,
                },
                NameView::Anonymous => continue,
            };
            let idx = self.store.push_name(rec)?;
            self.names.insert(m, idx);
        }
        self.names
            .get(n)
            .copied()
            .ok_or_else(|| "name not interned".to_string())
    }

    fn level_rec(&mut self, rec: LevelRec) -> Result<LevelIdx, String> {
        if rec == LevelRec::Zero {
            return Ok(0);
        }
        if let Some(&i) = self.levels.get(&rec) {
            return Ok(i);
        }
        let i = self.store.push_level(rec)?;
        self.levels.insert(rec, i);
        Ok(i)
    }

    fn level(&mut self, l: &Level) -> Result<LevelIdx, String> {
        Ok(match l.view() {
            LevelView::Zero => 0,
            LevelView::Succ(a) => {
                let a = self.level(a)?;
                self.level_rec(LevelRec::Succ(a))?
            }
            LevelView::Max(a, b) => {
                let (a, b) = (self.level(a)?, self.level(b)?);
                self.level_rec(LevelRec::Max(a, b))?
            }
            LevelView::IMax(a, b) => {
                let (a, b) = (self.level(a)?, self.level(b)?);
                self.level_rec(LevelRec::IMax(a, b))?
            }
            LevelView::Param(n) => {
                let n = self.name(n)?;
                self.level_rec(LevelRec::Param(n))?
            }
            LevelView::MVar(_) => return Err("cannot export a level metavariable".to_string()),
        })
    }

    fn intern(&mut self, key: AlphaKey, rec: ExprRec) -> Result<ExprIdx, String> {
        if let Some(&i) = self.exprs.get(&key) {
            return Ok(i);
        }
        let i = self.store.push_expr(rec)?;
        self.exprs.insert(key, i);
        Ok(i)
    }

    /// Convert one kernel expression node whose children are converted.
    fn node(&mut self, e: &Expr, kids: &[ExprIdx]) -> Result<ExprIdx, String> {
        let kid = |k: usize| -> Result<ExprIdx, String> {
            kids.get(k)
                .copied()
                .ok_or_else(|| "missing converted child".to_string())
        };
        match e {
            Expr::BVar(n) => self.intern(AlphaKey::BVar(*n), ExprRec::BVar(*n)),
            Expr::FVar(_) => Err("cannot export a free variable".to_string()),
            Expr::Sort(l) => {
                let l = self.level(l)?;
                self.intern(AlphaKey::Sort(l), ExprRec::Sort(l))
            }
            Expr::Const(n, us) => {
                let n = self.name(n)?;
                let us = us
                    .iter()
                    .map(|u| self.level(u))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_boxed_slice();
                self.intern(
                    AlphaKey::Const(n, us.clone()),
                    ExprRec::Const { name: n, us },
                )
            }
            Expr::App(..) => {
                let (f, a) = (kid(0)?, kid(1)?);
                self.intern(AlphaKey::App(f, a), ExprRec::App { fun: f, arg: a })
            }
            Expr::Lam(bi, n, ..) | Expr::Pi(bi, n, ..) => {
                let name = self.name(n)?;
                let (ty, body) = (kid(0)?, kid(1)?);
                let b = BinderRec {
                    name,
                    ty,
                    body,
                    info: *bi,
                };
                let is_lam = matches!(e, Expr::Lam(..));
                let key = if self.exact {
                    AlphaKey::Binder(is_lam, ty, body, name, binder_info_code(*bi))
                } else if is_lam {
                    AlphaKey::Lam(ty, body)
                } else {
                    AlphaKey::Pi(ty, body)
                };
                if is_lam {
                    self.intern(key, ExprRec::Lam(b))
                } else {
                    self.intern(key, ExprRec::ForallE(b))
                }
            }
            Expr::Let(n, ..) => {
                let name = self.name(n)?;
                let (ty, value, body) = (kid(0)?, kid(1)?, kid(2)?);
                let key = if self.exact {
                    AlphaKey::LetNamed(ty, value, body, name)
                } else {
                    AlphaKey::Let(ty, value, body)
                };
                self.intern(
                    key,
                    ExprRec::LetE {
                        name,
                        ty,
                        value,
                        body,
                        nondep: false,
                    },
                )
            }
            Expr::Lit(Literal::Nat(v)) => {
                let v = Box::new(v.clone());
                self.intern(AlphaKey::Nat(v.clone()), ExprRec::NatLit(v))
            }
            Expr::Lit(Literal::Str(s)) => {
                let s: Box<str> = s.as_str().into();
                self.intern(AlphaKey::Str(s.clone()), ExprRec::StrLit(s))
            }
            Expr::Proj(n, idx, _) => {
                let n = self.name(n)?;
                let s = kid(0)?;
                self.intern(
                    AlphaKey::Proj(n, *idx, s),
                    ExprRec::Proj {
                        type_name: n,
                        idx: *idx,
                        structure: s,
                    },
                )
            }
        }
    }

    /// Convert a kernel expression (iteratively; shared nodes once).
    ///
    /// # Errors
    /// A free variable or a level metavariable (not exportable), or an
    /// internal inconsistency.
    pub fn expr(&mut self, root: &Expr) -> Result<ExprIdx, String> {
        fn children(e: &Expr) -> Vec<&Node> {
            match e {
                Expr::App(f, a) => vec![f, a],
                Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => vec![t, b],
                Expr::Let(_, t, v, b) => vec![t, v, b],
                Expr::Proj(_, _, s) => vec![s],
                _ => Vec::new(),
            }
        }
        enum Frame<'e> {
            Enter(&'e Node),
            Exit(&'e Node),
        }
        // Convert every child node of the root, then the root.
        let mut stack: Vec<Frame<'_>> =
            children(root).into_iter().rev().map(Frame::Enter).collect();
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(n) => {
                    if self.nodes.contains_key(&(n.as_ptr() as usize)) {
                        continue;
                    }
                    stack.push(Frame::Exit(n));
                    for c in children(n).into_iter().rev() {
                        stack.push(Frame::Enter(c));
                    }
                }
                Frame::Exit(n) => {
                    if self.nodes.contains_key(&(n.as_ptr() as usize)) {
                        continue;
                    }
                    let kids = self.kids_of(n)?;
                    let i = self.node(n, &kids)?;
                    self.nodes.insert(n.as_ptr() as usize, (n.clone(), i));
                }
            }
        }
        let kids = self.kids_of(root)?;
        self.node(root, &kids)
    }

    fn kids_of(&self, e: &Expr) -> Result<Vec<ExprIdx>, String> {
        let get = |n: &Node| {
            self.nodes
                .get(&(n.as_ptr() as usize))
                .map(|(_, i)| *i)
                .ok_or_else(|| "child node not converted".to_string())
        };
        Ok(match e {
            Expr::App(f, a) => vec![get(f)?, get(a)?],
            Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => vec![get(t)?, get(b)?],
            Expr::Let(_, t, v, b) => vec![get(t)?, get(v)?, get(b)?],
            Expr::Proj(_, _, s) => vec![get(s)?],
            _ => Vec::new(),
        })
    }

    fn names(&mut self, ns: &[Name]) -> Result<Box<[NameIdx]>, String> {
        ns.iter()
            .map(|n| self.name(n))
            .collect::<Result<Vec<_>, _>>()
            .map(Vec::into_boxed_slice)
    }

    fn common(&mut self, c: &ConstantVal) -> Result<ConstRec, String> {
        let name = self.name(&c.name)?;
        let level_params = self.names(&c.level_params)?;
        // `dumpUparams` writes a `Level.param` record for each parameter.
        for &n in level_params.iter() {
            self.level_rec(LevelRec::Param(n))?;
        }
        Ok(ConstRec {
            name,
            level_params,
            ty: self.expr(&c.ty)?,
        })
    }

    /// Add one kernel declaration as a declaration record; returns its index
    /// in the store.
    ///
    /// # Errors
    /// An [`ExportDecl::Oversized`] (it has no terms), or anything
    /// [`KernelRecords::expr`] refuses.
    pub fn add_decl(&mut self, d: &ExportDecl) -> Result<usize, String> {
        let rec = match d {
            ExportDecl::Axiom(v) => DeclRec::Axiom {
                common: self.common(&v.common)?,
                is_unsafe: v.is_unsafe,
            },
            ExportDecl::Definition(v) => DeclRec::Defn(DefnRec {
                common: self.common(&v.common)?,
                value: self.expr(&v.value)?,
                hints: v.hints,
                safety: v.safety,
                all: self.names(&v.all)?,
            }),
            ExportDecl::Theorem(v) => DeclRec::Thm(ThmRec {
                common: self.common(&v.common)?,
                value: self.expr(&v.value)?,
                all: self.names(&v.all)?,
            }),
            ExportDecl::Opaque(v) => DeclRec::Opaque(OpaqueRec {
                common: self.common(&v.common)?,
                value: self.expr(&v.value)?,
                all: self.names(&v.all)?,
                is_unsafe: v.is_unsafe,
            }),
            ExportDecl::Quot(v) => DeclRec::Quot {
                common: self.common(&v.common)?,
                kind: v.kind,
            },
            ExportDecl::Inductive(b) => {
                let mut types = Vec::new();
                for t in &b.types {
                    types.push(InductTypeRec {
                        common: self.common(&t.common)?,
                        num_params: t.num_params,
                        num_indices: t.num_indices,
                        all: self.names(&t.all)?,
                        ctors: self.names(&t.ctors)?,
                        num_nested: t.num_nested,
                        is_rec: t.is_rec,
                        is_reflexive: t.is_reflexive,
                        is_unsafe: t.is_unsafe,
                    });
                }
                let mut ctors = Vec::new();
                for c in &b.ctors {
                    ctors.push(CtorRec {
                        common: self.common(&c.common)?,
                        induct: self.name(&c.induct)?,
                        cidx: c.cidx,
                        num_params: c.num_params,
                        num_fields: c.num_fields,
                        is_unsafe: c.is_unsafe,
                    });
                }
                let mut recs = Vec::new();
                for r in &b.recs {
                    let common = self.common(&r.common)?;
                    let all = self.names(&r.all)?;
                    let mut rules = Vec::new();
                    for rule in &r.rules {
                        rules.push(RuleRec {
                            ctor: self.name(&rule.ctor)?,
                            nfields: rule.nfields,
                            rhs: self.expr(&rule.rhs)?,
                        });
                    }
                    recs.push(RecursorRec {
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
                DeclRec::Inductive(InductiveRec { types, ctors, recs })
            }
            ExportDecl::Oversized(v) => {
                return Err(format!(
                    "oversized declaration {} has no terms to write",
                    v.names.first().map_or_else(String::new, Name::to_string)
                ))
            }
        };
        self.store.push_decl(rec)
    }
}

/// The declaration a replay installed for the names of a declaration record:
/// the constants of `env` named by `rec` (for an inductive record, its types,
/// constructors and recursors — the recursors being those the kernel derived,
/// not the exported ones), as an [`ExportDecl`].
///
/// # Errors
/// A name the environment lacks, or a constant of another kind.
pub fn decl_from_env(
    env: &Environment,
    store: &RecordStore,
    rec: &DeclRec,
) -> Result<ExportDecl, String> {
    let get = |n: NameIdx| -> Result<&ConstantInfo, String> {
        let name = store
            .kernel_name(n)
            .ok_or_else(|| format!("name index {n} out of range"))?;
        env.find(name)
            .ok_or_else(|| format!("{name} is not in the environment"))
    };
    let wrong = |n: NameIdx, what: &str| {
        format!(
            "{} is not {what} in the environment",
            store
                .kernel_name(n)
                .map_or_else(|| n.to_string(), Name::to_string)
        )
    };
    Ok(match rec {
        DeclRec::Axiom { common, .. } => match get(common.name)? {
            ConstantInfo::Axiom(v) => ExportDecl::Axiom(v.clone()),
            _ => return Err(wrong(common.name, "an axiom")),
        },
        DeclRec::Defn(d) => match get(d.common.name)? {
            ConstantInfo::Definition(v) => ExportDecl::Definition(v.clone()),
            _ => return Err(wrong(d.common.name, "a definition")),
        },
        DeclRec::Thm(d) => match get(d.common.name)? {
            ConstantInfo::Theorem(v) => ExportDecl::Theorem(v.clone()),
            _ => return Err(wrong(d.common.name, "a theorem")),
        },
        DeclRec::Opaque(d) => match get(d.common.name)? {
            ConstantInfo::Opaque(v) => ExportDecl::Opaque(v.clone()),
            _ => return Err(wrong(d.common.name, "an opaque constant")),
        },
        DeclRec::Quot { common, .. } => match get(common.name)? {
            ConstantInfo::Quotient(v) => ExportDecl::Quot(v.clone()),
            _ => return Err(wrong(common.name, "a quotient primitive")),
        },
        DeclRec::Inductive(b) => {
            let mut bundle = crate::model::InductiveBundle {
                types: Vec::new(),
                ctors: Vec::new(),
                recs: Vec::new(),
            };
            for t in &b.types {
                match get(t.common.name)? {
                    ConstantInfo::Inductive(v) => bundle.types.push(v.clone()),
                    _ => return Err(wrong(t.common.name, "an inductive type")),
                }
            }
            for c in &b.ctors {
                match get(c.common.name)? {
                    ConstantInfo::Constructor(v) => bundle.ctors.push(v.clone()),
                    _ => return Err(wrong(c.common.name, "a constructor")),
                }
            }
            for r in &b.recs {
                match get(r.common.name)? {
                    ConstantInfo::Recursor(v) => bundle.recs.push(v.clone()),
                    _ => return Err(wrong(r.common.name, "a recursor")),
                }
            }
            ExportDecl::Inductive(bundle)
        }
    })
}
