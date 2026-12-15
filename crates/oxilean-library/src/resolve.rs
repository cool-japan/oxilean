//! Which copy of a name declared by several loaded modules an environment
//! keeps: a port of Lean's `resolveImportedEntry` and `subsumesInfo`
//! (`src/Lean/Environment.lean:2669-2730`), with the conflict check of
//! `checkImportConflicts` (`src/Lean/Environment.lean:2731-2790`, `throwAlreadyImported` 2469).
//!
//! The candidates are each loaded module's part of the name (its own copy,
//! passed through [`crate::exported::derive`] for the module's data part), in
//! module order. The first is kept unless a later one subsumes it:
//!
//! * a theorem subsumes a theorem with the same `all`;
//! * a theorem subsumes a safe axiom when its `all` is `[the axiom's name]`;
//! * an axiom subsumes an axiom of the same `isUnsafe` whose type passes
//!   `isPropCheap` (`∀ …, p xs…` with `p : ∀ args…, Prop`, `p` looked up as
//!   the first declaration of its name in module order, unresolved);
//!
//! always with equal names, equal level parameters and types equal by `==`,
//! which is `Expr.eqv` (binder names and binder infos ignored,
//! `src/Lean/Expr.lean:816-820`). When neither of two candidates subsumes the
//! other, Lean refuses the import (`throwAlreadyImported`).
//!
//! Lean exempts from that check a pair of modules that one direct import of
//! the header loaded when it was compiled (its compilation ran the same
//! check); for a library Lean compiled, such a pair can never conflict, so
//! the exemption does not change a result and is not modelled.

use oxilean_export::records::{ExprRec, LevelRec};
use oxilean_export::RecordStore;
use oxilean_kernel::Name;

use crate::compare::{DeclPart, EqvComparer};
use crate::error::{LibraryError, LibraryResult};

/// One module's part of a name: a declaration part in a store of its own.
#[derive(Debug)]
pub struct Candidate {
    /// The store the part's indices refer to.
    pub store: RecordStore,
    /// The part.
    pub part: DeclPart,
}

impl Candidate {
    /// The candidate's name.
    ///
    /// # Errors
    /// A name index out of the store.
    pub fn name(&self) -> LibraryResult<Name> {
        self.store
            .kernel_name(self.part.common().name)
            .cloned()
            .ok_or_else(|| LibraryError::Invalid("candidate: name out of range".into()))
    }
}

fn names_eq(a: &RecordStore, x: &[u32], b: &RecordStore, y: &[u32]) -> bool {
    x.len() == y.len()
        && x.iter()
            .zip(y)
            .all(|(&p, &q)| match (a.kernel_name(p), b.kernel_name(q)) {
                (Some(n), Some(m)) => n == m,
                _ => false,
            })
}

/// `isPropCheap` of `subsumesInfo` on an expression of `store`.
fn is_prop_cheap(
    store: &RecordStore,
    ty: u32,
    find: &mut dyn FnMut(&Name) -> LibraryResult<Option<Candidate>>,
) -> LibraryResult<bool> {
    let at = |s: &RecordStore, i: u32| s.exprs.get(i as usize).cloned();
    let mut t = ty;
    while let Some(ExprRec::ForallE(b)) = at(store, t) {
        t = b.body;
    }
    let mut f = t;
    let mut nargs = 0usize;
    while let Some(ExprRec::App { fun, .. }) = at(store, f) {
        f = fun;
        nargs += 1;
    }
    let Some(ExprRec::Const { name, .. }) = at(store, f) else {
        return Ok(false);
    };
    let Some(n) = store.kernel_name(name).cloned() else {
        return Ok(false);
    };
    let Some(decl) = find(&n)? else {
        return Ok(false);
    };
    let mut p = decl.part.common().ty;
    for _ in 0..nargs {
        match at(&decl.store, p) {
            Some(ExprRec::ForallE(b)) => p = b.body,
            _ => return Ok(false),
        }
    }
    Ok(match at(&decl.store, p) {
        Some(ExprRec::Sort(l)) => matches!(decl.store.levels.get(l as usize), Some(LevelRec::Zero)),
        _ => false,
    })
}

/// A fault planted into the subsumption test (the planted-fault tests of
/// gate G-K2-RESOLVE, wave E1): what a wrong port of `subsumesInfo` would
/// compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResolvePlant {
    /// No fault.
    #[default]
    None,
    /// The types are compared by `Expr.equal` (binder names and binder infos
    /// too) instead of Lean's `==`, which is `Expr.eqv`.
    StrictTypeEquality,
}

/// `subsumesInfo find? c1 c2`: whether `c1` represents the same theorem or
/// axiom as `c2`, possibly richer. `find` is `privFind?`: the first
/// declaration of a name in module order.
///
/// # Errors
/// What `find` returns.
pub fn subsumes_info(
    c1: &Candidate,
    c2: &Candidate,
    find: &mut dyn FnMut(&Name) -> LibraryResult<Option<Candidate>>,
) -> LibraryResult<bool> {
    subsumes_info_with(c1, c2, find, ResolvePlant::None)
}

/// [`subsumes_info`] with a planted fault.
///
/// # Errors
/// What `find` returns.
pub fn subsumes_info_with(
    c1: &Candidate,
    c2: &Candidate,
    find: &mut dyn FnMut(&Name) -> LibraryResult<Option<Candidate>>,
    plant: ResolvePlant,
) -> LibraryResult<bool> {
    let (a, b) = (c1.common(), c2.common());
    let mut types = match plant {
        ResolvePlant::None => EqvComparer::new(&c1.store, &c2.store),
        ResolvePlant::StrictTypeEquality => EqvComparer::new_exact(&c1.store, &c2.store),
    };
    if !names_eq(&c1.store, &[a.name], &c2.store, &[b.name])
        || !names_eq(&c1.store, &a.level_params, &c2.store, &b.level_params)
        || !types.expr_eqv(a.ty, b.ty)
    {
        return Ok(false);
    }
    Ok(match (&c1.part, &c2.part) {
        (DeclPart::Thm(t1), DeclPart::Thm(t2)) => names_eq(&c1.store, &t1.all, &c2.store, &t2.all),
        (DeclPart::Thm(t1), DeclPart::Axiom(a2, unsafe2)) => {
            names_eq(&c1.store, &t1.all, &c2.store, &[a2.name]) && !unsafe2
        }
        (DeclPart::Axiom(a1, unsafe1), DeclPart::Axiom(_, unsafe2)) => {
            unsafe1 == unsafe2 && is_prop_cheap(&c1.store, a1.ty, find)?
        }
        _ => false,
    })
}

impl Candidate {
    fn common(&self) -> &oxilean_export::records::ConstRec {
        self.part.common()
    }
}

/// `resolveImportedEntry` over the candidates in module order, with the
/// conflict check: the index of the kept candidate.
///
/// # Errors
/// No candidate; [`LibraryError::Import`] when neither of two candidates
/// subsumes the other (Lean's `environment already contains … from …`).
pub fn resolve_imported_entry(
    candidates: &[Candidate],
    modules: &[String],
    find: &mut dyn FnMut(&Name) -> LibraryResult<Option<Candidate>>,
) -> LibraryResult<usize> {
    resolve_imported_entry_with(candidates, modules, find, ResolvePlant::None)
}

/// [`resolve_imported_entry`] with a planted fault in the subsumption test.
///
/// # Errors
/// As [`resolve_imported_entry`].
pub fn resolve_imported_entry_with(
    candidates: &[Candidate],
    modules: &[String],
    find: &mut dyn FnMut(&Name) -> LibraryResult<Option<Candidate>>,
    plant: ResolvePlant,
) -> LibraryResult<usize> {
    if candidates.is_empty() {
        return Err(LibraryError::Invalid("resolve: no candidate".into()));
    }
    let mut winner = 0usize;
    for k in 1..candidates.len() {
        if subsumes_info_with(&candidates[k], &candidates[winner], find, plant)? {
            winner = k;
        } else if !subsumes_info_with(&candidates[winner], &candidates[k], find, plant)? {
            let name = candidates[k].name()?;
            return Err(LibraryError::Import(format!(
                "import {} failed, environment already contains '{name}' from {}",
                modules.get(k).cloned().unwrap_or_default(),
                modules.first().cloned().unwrap_or_default()
            )));
        }
    }
    Ok(winner)
}
