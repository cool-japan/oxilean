//! A module's own pools, filled by copying from a dump's pools or from kernel
//! terms.
//!
//! Every module file of the cache is self-contained, as Lean's `ModuleData`
//! is: its names, levels and expressions are its own, numbered from 0 like an
//! export's (name 0 anonymous, level 0 zero). Records are interned by their
//! **full** content (binder names, binder infos, `mdata` payloads and `nondep`
//! included), so a copy is exact: a record copied from a dump keeps every
//! field, and two kernel terms that differ only in a binder name stay two
//! records (unlike `oxilean_export::KernelRecords`, which shares up to alpha
//! equivalence as LeanExport does).

use std::collections::HashMap;

use oxilean_export::records::{ExprRec, LevelRec, NameRec};
use oxilean_export::RecordStore;
use oxilean_kernel::{Expr, Level, LevelView, Literal, Name, NameView, Node};

use super::format::{c_expr, c_level, CBinder, CBinderInfo, CExpr, CLevel, CName};
use crate::error::{LibraryError, LibraryResult};

/// A module's pools under construction.
#[derive(Debug, Default)]
pub struct LocalPools {
    /// Name records; local index `k + 1` is `names[k]`.
    pub names: Vec<CName>,
    name_ix: HashMap<CName, u32>,
    /// Level records; local index `k + 1` is `levels[k]`.
    pub levels: Vec<CLevel>,
    level_ix: HashMap<CLevel, u32>,
    /// Expression records; local index `k` is `exprs[k]`.
    pub exprs: Vec<CExpr>,
    expr_ix: HashMap<CExpr, u32>,
}

/// The memo of one copy source: source index → local index.
#[derive(Debug, Default)]
pub struct CopyMemo {
    names: HashMap<u32, u32>,
    levels: HashMap<u32, u32>,
    exprs: HashMap<u32, u32>,
}

fn len_u32(len: usize, what: &str) -> LibraryResult<u32> {
    u32::try_from(len).map_err(|_| LibraryError::Invalid(format!("{what} pool exceeds u32")))
}

impl LocalPools {
    /// Empty pools.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn intern_name(&mut self, rec: CName) -> LibraryResult<u32> {
        if let Some(&i) = self.name_ix.get(&rec) {
            return Ok(i);
        }
        let i = len_u32(self.names.len() + 1, "name")?;
        self.names.push(rec.clone());
        self.name_ix.insert(rec, i);
        Ok(i)
    }

    fn intern_level(&mut self, rec: CLevel) -> LibraryResult<u32> {
        if let Some(&i) = self.level_ix.get(&rec) {
            return Ok(i);
        }
        let i = len_u32(self.levels.len() + 1, "level")?;
        self.levels.push(rec);
        self.level_ix.insert(rec, i);
        Ok(i)
    }

    fn intern_expr(&mut self, rec: CExpr) -> LibraryResult<u32> {
        if let Some(&i) = self.expr_ix.get(&rec) {
            return Ok(i);
        }
        let i = len_u32(self.exprs.len(), "expr")?;
        self.exprs.push(rec.clone());
        self.expr_ix.insert(rec, i);
        Ok(i)
    }

    /// Copy a name (with its prefixes) from `src`.
    ///
    /// # Errors
    /// An index out of range in `src`.
    pub fn name_from(
        &mut self,
        src: &RecordStore,
        memo: &mut CopyMemo,
        idx: u32,
    ) -> LibraryResult<u32> {
        if idx == 0 {
            return Ok(0);
        }
        if let Some(&i) = memo.names.get(&idx) {
            return Ok(i);
        }
        let mut chain = vec![idx];
        loop {
            let top = chain[chain.len() - 1];
            let pre = match src.names.get(top as usize) {
                Some(NameRec::Str { pre, .. } | NameRec::Num { pre, .. }) => *pre,
                Some(NameRec::Anonymous) => 0,
                None => {
                    return Err(LibraryError::Invalid(format!(
                        "name index {top} out of range"
                    )))
                }
            };
            if pre == 0 || memo.names.contains_key(&pre) {
                break;
            }
            chain.push(pre);
        }
        while let Some(i) = chain.pop() {
            let local = match &src.names[i as usize] {
                NameRec::Anonymous => 0,
                NameRec::Str { pre, s } => {
                    let p = if *pre == 0 { 0 } else { memo.names[pre] };
                    self.intern_name(CName::Str(p, s.to_string()))?
                }
                NameRec::Num { pre, i: k } => {
                    let p = if *pre == 0 { 0 } else { memo.names[pre] };
                    self.intern_name(CName::Num(p, *k))?
                }
            };
            memo.names.insert(i, local);
        }
        memo.names
            .get(&idx)
            .copied()
            .ok_or_else(|| LibraryError::Invalid("name not copied".into()))
    }

    /// Copy a level from `src`.
    ///
    /// # Errors
    /// An index out of range in `src`.
    pub fn level_from(
        &mut self,
        src: &RecordStore,
        memo: &mut CopyMemo,
        idx: u32,
    ) -> LibraryResult<u32> {
        if idx == 0 {
            return Ok(0);
        }
        if let Some(&i) = memo.levels.get(&idx) {
            return Ok(i);
        }
        let rec = src
            .levels
            .get(idx as usize)
            .copied()
            .ok_or_else(|| LibraryError::Invalid(format!("level index {idx} out of range")))?;
        let local = match rec {
            LevelRec::Zero => 0,
            LevelRec::Succ(a) => {
                let a = self.level_from(src, memo, a)?;
                self.intern_level(CLevel::Succ(a))?
            }
            LevelRec::Max(a, b) => {
                let a = self.level_from(src, memo, a)?;
                let b = self.level_from(src, memo, b)?;
                self.intern_level(CLevel::Max(a, b))?
            }
            LevelRec::IMax(a, b) => {
                let a = self.level_from(src, memo, a)?;
                let b = self.level_from(src, memo, b)?;
                self.intern_level(CLevel::IMax(a, b))?
            }
            LevelRec::Param(n) => {
                let n = self.name_from(src, memo, n)?;
                self.intern_level(CLevel::Param(n))?
            }
        };
        memo.levels.insert(idx, local);
        Ok(local)
    }

    /// Copy an expression (with everything it refers to) from `src`,
    /// iteratively.
    ///
    /// # Errors
    /// An index out of range in `src`.
    pub fn expr_from(
        &mut self,
        src: &RecordStore,
        memo: &mut CopyMemo,
        idx: u32,
    ) -> LibraryResult<u32> {
        if let Some(&i) = memo.exprs.get(&idx) {
            return Ok(i);
        }
        let mut stack: Vec<(u32, bool)> = vec![(idx, false)];
        while let Some((i, ready)) = stack.pop() {
            if memo.exprs.contains_key(&i) {
                continue;
            }
            let rec = src
                .exprs
                .get(i as usize)
                .ok_or_else(|| LibraryError::Invalid(format!("expr index {i} out of range")))?;
            if !ready {
                stack.push((i, true));
                for c in rec.children() {
                    if !memo.exprs.contains_key(&c) {
                        stack.push((c, false));
                    }
                }
                continue;
            }
            let local = self.copy_node(src, memo, rec)?;
            memo.exprs.insert(i, local);
        }
        memo.exprs
            .get(&idx)
            .copied()
            .ok_or_else(|| LibraryError::Invalid("expr not copied".into()))
    }

    fn copy_node(
        &mut self,
        src: &RecordStore,
        memo: &mut CopyMemo,
        rec: &ExprRec,
    ) -> LibraryResult<u32> {
        let e = |m: &CopyMemo, i: u32| -> LibraryResult<u32> {
            m.exprs
                .get(&i)
                .copied()
                .ok_or_else(|| LibraryError::Invalid("child not copied".into()))
        };
        let mut c = c_expr(rec);
        match &mut c {
            CExpr::BVar(_) | CExpr::NatLit(_) | CExpr::StrLit(_) => {}
            CExpr::Sort(l) => *l = self.level_from(src, memo, *l)?,
            CExpr::Const(n, us) => {
                *n = self.name_from(src, memo, *n)?;
                for u in us.iter_mut() {
                    *u = self.level_from(src, memo, *u)?;
                }
            }
            CExpr::App(f, a) => {
                *f = e(memo, *f)?;
                *a = e(memo, *a)?;
            }
            CExpr::Lam(b) | CExpr::ForallE(b) => {
                b.name = self.name_from(src, memo, b.name)?;
                b.ty = e(memo, b.ty)?;
                b.body = e(memo, b.body)?;
            }
            CExpr::LetE(n, t, v, b, _) => {
                *n = self.name_from(src, memo, *n)?;
                *t = e(memo, *t)?;
                *v = e(memo, *v)?;
                *b = e(memo, *b)?;
            }
            CExpr::MData(_, x) => *x = e(memo, *x)?,
            CExpr::Proj(n, _, s) => {
                *n = self.name_from(src, memo, *n)?;
                *s = e(memo, *s)?;
            }
        }
        self.intern_expr(c)
    }

    /// Intern a kernel name.
    ///
    /// # Errors
    /// Pool overflow.
    pub fn kernel_name(&mut self, n: &Name) -> LibraryResult<u32> {
        match n.view() {
            NameView::Anonymous => Ok(0),
            NameView::Str(p, s) => {
                let p = self.kernel_name(p)?;
                self.intern_name(CName::Str(p, s.to_string()))
            }
            NameView::Num(p, i) => {
                let p = self.kernel_name(p)?;
                self.intern_name(CName::Num(p, i))
            }
        }
    }

    /// Intern a kernel level.
    ///
    /// # Errors
    /// A level metavariable, or pool overflow.
    pub fn kernel_level(&mut self, l: &Level) -> LibraryResult<u32> {
        Ok(match l.view() {
            LevelView::Zero => 0,
            LevelView::Succ(a) => {
                let a = self.kernel_level(a)?;
                self.intern_level(CLevel::Succ(a))?
            }
            LevelView::Max(a, b) => {
                let (a, b) = (self.kernel_level(a)?, self.kernel_level(b)?);
                self.intern_level(CLevel::Max(a, b))?
            }
            LevelView::IMax(a, b) => {
                let (a, b) = (self.kernel_level(a)?, self.kernel_level(b)?);
                self.intern_level(CLevel::IMax(a, b))?
            }
            LevelView::Param(n) => {
                let n = self.kernel_name(n)?;
                self.intern_level(CLevel::Param(n))?
            }
            LevelView::MVar(_) => {
                return Err(LibraryError::Invalid(
                    "a level metavariable in a checked constant".into(),
                ))
            }
        })
    }

    /// Intern a kernel expression exactly (iteratively; shared nodes once).
    ///
    /// # Errors
    /// A free variable, a level metavariable, or pool overflow.
    pub fn kernel_expr(&mut self, root: &Expr) -> LibraryResult<u32> {
        fn kids(e: &Expr) -> Vec<&Node> {
            match e {
                Expr::App(f, a) => vec![f, a],
                Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => vec![t, b],
                Expr::Let(_, t, v, b) => vec![t, v, b],
                Expr::Proj(_, _, s) => vec![s],
                _ => Vec::new(),
            }
        }
        let mut done: HashMap<usize, u32> = HashMap::new();
        let mut keep: Vec<Node> = Vec::new();
        let mut stack: Vec<(&Node, bool)> =
            kids(root).into_iter().rev().map(|n| (n, false)).collect();
        while let Some((n, ready)) = stack.pop() {
            let key = n.as_ptr() as usize;
            if done.contains_key(&key) {
                continue;
            }
            if !ready {
                stack.push((n, true));
                for c in kids(n).into_iter().rev() {
                    stack.push((c, false));
                }
                continue;
            }
            let ks: Vec<u32> = kids(n)
                .iter()
                .map(|c| done.get(&(c.as_ptr() as usize)).copied())
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| LibraryError::Invalid("child not interned".into()))?;
            let i = self.kernel_node(n, &ks)?;
            done.insert(key, i);
            keep.push(n.clone());
        }
        let ks: Vec<u32> = kids(root)
            .iter()
            .map(|c| done.get(&(c.as_ptr() as usize)).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| LibraryError::Invalid("child not interned".into()))?;
        self.kernel_node(root, &ks)
    }

    fn kernel_node(&mut self, e: &Expr, ks: &[u32]) -> LibraryResult<u32> {
        let k = |i: usize| {
            ks.get(i)
                .copied()
                .ok_or_else(|| LibraryError::Invalid("missing child".into()))
        };
        let bi = |b: oxilean_kernel::BinderInfo| match b {
            oxilean_kernel::BinderInfo::Default => CBinderInfo::Default,
            oxilean_kernel::BinderInfo::Implicit => CBinderInfo::Implicit,
            oxilean_kernel::BinderInfo::StrictImplicit => CBinderInfo::StrictImplicit,
            oxilean_kernel::BinderInfo::InstImplicit => CBinderInfo::InstImplicit,
        };
        let rec = match e {
            Expr::BVar(i) => CExpr::BVar(*i),
            Expr::FVar(_) => {
                return Err(LibraryError::Invalid(
                    "a free variable in a checked constant".into(),
                ))
            }
            Expr::Sort(l) => CExpr::Sort(self.kernel_level(l)?),
            Expr::Const(n, us) => {
                let n = self.kernel_name(n)?;
                let us = us
                    .iter()
                    .map(|u| self.kernel_level(u))
                    .collect::<LibraryResult<Vec<_>>>()?;
                CExpr::Const(n, us)
            }
            Expr::App(..) => CExpr::App(k(0)?, k(1)?),
            Expr::Lam(b, n, ..) => CExpr::Lam(CBinder {
                name: self.kernel_name(n)?,
                ty: k(0)?,
                body: k(1)?,
                info: bi(*b),
            }),
            Expr::Pi(b, n, ..) => CExpr::ForallE(CBinder {
                name: self.kernel_name(n)?,
                ty: k(0)?,
                body: k(1)?,
                info: bi(*b),
            }),
            Expr::Let(n, ..) => CExpr::LetE(self.kernel_name(n)?, k(0)?, k(1)?, k(2)?, false),
            Expr::Lit(Literal::Nat(v)) => CExpr::NatLit(v.as_limbs().to_vec()),
            Expr::Lit(Literal::Str(s)) => CExpr::StrLit(s.clone()),
            Expr::Proj(n, idx, _) => CExpr::Proj(self.kernel_name(n)?, *idx, k(0)?),
        };
        self.intern_expr(rec)
    }
}

/// The mirror of a level record, for callers that copy whole pools.
#[must_use]
pub fn mirror_level(l: &LevelRec) -> Option<CLevel> {
    c_level(l)
}
