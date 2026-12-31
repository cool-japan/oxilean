//! Lean `add_inductive_fn` (`src/kernel/inductive.cpp:153-857`): the checks of
//! a (mutual) inductive declaration without nested occurrences, and the
//! construction of its recursors.
//!
//! The port keeps Lean's order of operations, its local context (every
//! `mk_local_decl` of Lean is one here, in the same order) and its names; it
//! works on an [`Extending`] overlay where Lean works on its copy `m_env`, and
//! builds a fresh type checker for every `tc()` (`inductive.cpp:202`).
//!
//! Lean's `type_checker` is given the definition safety of the declaration;
//! OxiLean's checker has no safety, so `tc_check` (private) refuses
//! the constants a safe declaration may not use before it types a term (Lean
//! `type_checker::infer_constant`).

use std::collections::HashSet;

use super::annotations::{consume_type_annotations, infer_implicit};
use super::local_ctx::{LocalCtx, NameGenerator};
use super::names::{append_after, append_index_after, mk_rec_name, replace_prefix};
use super::terms::{eqv, find, get_app_args, lparams_to_levels, mk_app, mk_constant};
use super::{InductiveDecl, InductiveType};
use crate::check::check_reference_safety;
use crate::declaration::{
    ConstantInfo, ConstantVal, ConstructorVal, DefinitionSafety, InductiveVal, RecursorRule,
    RecursorVal,
};
use crate::env::{refuse_storage_failure, Extending, KernelEnv};
use crate::level::{is_equivalent, is_geq, normalizes_to_zero};
use crate::{
    instantiate, BinderInfo, Expr, KernelError, Level, LevelView, Name, Node, TypeChecker,
};

/// The error of a rejected inductive declaration, with Lean's message.
pub(super) fn ind_err(msg: impl Into<String>) -> KernelError {
    KernelError::InductiveError(msg.into())
}

/// Lean `environment::check_name` (`src/kernel/environment.cpp:106-109`).
pub(super) fn check_name(env: &dyn KernelEnv, n: &Name) -> Result<(), KernelError> {
    if env.find(n).is_some() {
        return Err(ind_err(format!("already declared '{n}'")));
    }
    Ok(())
}

/// Lean `check_no_metavar_no_fvar` (`src/kernel/environment.cpp:83-99`).
pub(super) fn check_no_metavar_no_fvar(n: &Name, e: &Expr) -> Result<(), KernelError> {
    if crate::expr_util::has_level_mvar(e) {
        return Err(ind_err(format!(
            "failed to add declaration '{n}' to environment, it contains metavariables"
        )));
    }
    if crate::expr_util::has_any_fvar(e) {
        return Err(ind_err(format!(
            "failed to add declaration '{n}' to environment, it contains free variables"
        )));
    }
    Ok(())
}

/// Lean `check_no_loose_bvars` (`src/kernel/environment.cpp:101-104`).
pub(super) fn check_no_loose_bvars(e: &Expr) -> Result<(), KernelError> {
    if crate::expr_util::has_loose_bvars(e) {
        return Err(ind_err(
            "type checker does not support loose bound variables, replace them with free \
             variables before invoking it",
        ));
    }
    Ok(())
}

/// Lean `check_duplicated_univ_params` (`src/kernel/environment.cpp:115-125`).
pub(super) fn check_duplicated_univ_params(ls: &[Name]) -> Result<(), KernelError> {
    for (i, p) in ls.iter().enumerate() {
        if ls[i + 1..].contains(p) {
            return Err(ind_err(format!(
                "failed to add declaration to environment, duplicate universe level parameter: '{p}'"
            )));
        }
    }
    Ok(())
}

/// The universe parameters of `e` that `lparams` does not declare (Lean
/// `type_checker::check_level` through `get_undef_param`, `level.cpp:249-259`).
fn undef_level_param(e: &Expr, lparams: &[Name]) -> Option<Name> {
    fn in_level(l: &Level, lparams: &[Name]) -> Option<Name> {
        if !l.has_param() {
            return None;
        }
        match l.view() {
            LevelView::Param(p) => (!lparams.contains(p)).then(|| p.clone()),
            LevelView::Succ(x) => in_level(x, lparams),
            LevelView::Max(a, b) | LevelView::IMax(a, b) => {
                in_level(a, lparams).or_else(|| in_level(b, lparams))
            }
            LevelView::Zero | LevelView::MVar(_) => None,
        }
    }
    let mut found: Option<Name> = None;
    find(e, &mut |t, _| {
        if !t.has_level_param() {
            // Nothing below can name a universe parameter; `find` still
            // descends, so stop it here by answering for the subterm.
            return false;
        }
        let r = match t {
            Expr::Sort(l) => in_level(l, lparams),
            Expr::Const(_, ls) => ls.iter().find_map(|l| in_level(l, lparams)),
            _ => None,
        };
        if r.is_some() {
            found = r;
            return true;
        }
        false
    });
    found
}

/// Lean `type_checker::check(e, lps)` (`src/kernel/type_checker.cpp`): `e`
/// typed in `tc`, its universe parameters declared by `lps`, and, for a safe
/// checker, no unsafe or partial constant used (`infer_constant`).
pub(super) fn tc_check(
    tc: &mut TypeChecker<'_>,
    e: &Expr,
    lps: &[Name],
    is_unsafe: bool,
    what: &Name,
) -> Result<Expr, KernelError> {
    if let Some(p) = undef_level_param(e, lps) {
        return Err(ind_err(format!(
            "invalid reference to undefined universe level parameter '{p}'"
        )));
    }
    if !is_unsafe {
        check_reference_safety(tc.env(), what, DefinitionSafety::Safe, &[e])?;
    }
    tc.infer_type(e)
}

/// The level of the sort `e` reduces to (Lean `type_checker::ensure_sort`
/// on a type: `e` itself, else its weak head normal form, must be a sort).
fn ensure_sort_core(tc: &mut TypeChecker<'_>, e: &Expr) -> Result<Level, KernelError> {
    if let Expr::Sort(l) = e {
        return Ok(l.clone());
    }
    match tc.whnf(e) {
        Expr::Sort(l) => Ok(l),
        other => Err(KernelError::NotASort(other)),
    }
}

/// The parts of a binder: info, name, domain, body.
type Binding<'e> = (BinderInfo, &'e Name, &'e Node, &'e Node);

/// `t` as a binder when it is a `Pi`.
fn as_pi(t: &Expr) -> Option<Binding<'_>> {
    match t {
        Expr::Pi(bi, n, d, b) => Some((*bi, n, d, b)),
        _ => None,
    }
}

/// Lean `rec_info` (`inductive.cpp:183-188`).
#[derive(Clone, Debug)]
struct RecInfo {
    /// The motive.
    c: Expr,
    /// The minor premises.
    minors: Vec<Expr>,
    /// The indices.
    indices: Vec<Expr>,
    /// The major premise.
    major: Expr,
}

/// Lean `add_inductive_fn` (`inductive.cpp:154-857`).
pub(super) struct AddInductiveFn<'a> {
    env: Extending<'a>,
    ngen: NameGenerator,
    lctx: LocalCtx,
    lparams: Vec<Name>,
    nparams: usize,
    is_unsafe: bool,
    ind_types: Vec<InductiveType>,
    nindices: Vec<usize>,
    result_level: Level,
    levels: Vec<Level>,
    is_not_zero: bool,
    params: Vec<Expr>,
    ind_cnsts: Vec<Expr>,
    elim_level: Level,
    k_target: bool,
    nnested: usize,
    rec_infos: Vec<RecInfo>,
}

impl<'a> AddInductiveFn<'a> {
    /// Lean's constructor (`inductive.cpp:193-200`).
    pub(super) fn new(
        env: &'a dyn KernelEnv,
        decl: &InductiveDecl,
        nnested: usize,
        ngen: NameGenerator,
    ) -> Result<Self, KernelError> {
        let nparams = small_nparams(decl.nparams)?;
        Ok(Self {
            env: Extending::new(env),
            ngen,
            lctx: LocalCtx::new(),
            lparams: decl.lparams.clone(),
            nparams,
            is_unsafe: decl.is_unsafe,
            ind_types: decl.types.clone(),
            nindices: Vec::new(),
            result_level: Level::zero(),
            levels: Vec::new(),
            is_not_zero: false,
            params: Vec::new(),
            ind_cnsts: Vec::new(),
            elim_level: Level::zero(),
            k_target: false,
            nnested,
            rec_infos: Vec::new(),
        })
    }

    /// Lean `tc()` (`inductive.cpp:202`): a new checker over the current
    /// environment and local context.
    fn tc(&self) -> TypeChecker<'_> {
        self.lctx.tc(&self.env)
    }

    /// Lean `get_param_type` (`:205-207`).
    fn get_param_type(&self, i: usize) -> Result<Expr, KernelError> {
        self.params
            .get(i)
            .and_then(|p| self.lctx.get_local_decl(p))
            .map(|d| d.ty.clone())
            .ok_or_else(|| ind_err("internal: parameter without a local declaration"))
    }

    /// Lean `mk_local_decl` (`:209-211`): the type's annotations consumed.
    fn mk_local_decl(&mut self, n: Name, t: &Expr, bi: BinderInfo) -> Expr {
        self.lctx
            .mk_local_decl(&mut self.ngen, n, consume_type_annotations(t), bi)
    }

    /// Lean `mk_local_decl_for` (`:213-216`).
    fn mk_local_decl_for(&mut self, b: &Binding<'_>) -> Expr {
        let (bi, n, d, _) = *b;
        self.mk_local_decl(n.clone(), d, bi)
    }

    /// Lean `whnf` (`:218`).
    fn whnf(&self, t: &Expr) -> Expr {
        self.tc().whnf(t)
    }

    /// Lean `infer_type` (`:220`).
    fn infer_type(&self, t: &Expr) -> Result<Expr, KernelError> {
        self.tc().infer_type(t)
    }

    /// Lean `is_def_eq` (`:222`).
    fn is_def_eq(&self, t1: &Expr, t2: &Expr) -> bool {
        self.tc().is_def_eq(t1, t2)
    }

    /// Lean `mk_pi(fvars, e)` (`:224-225`).
    fn mk_pi(&self, fvars: &[Expr], e: &Expr) -> Result<Expr, KernelError> {
        self.lctx.mk_pi(fvars, e).map_err(KernelError::Other)
    }

    /// Lean `mk_lambda(fvars, e)` (`:226-227`).
    fn mk_lambda(&self, fvars: &[Expr], e: &Expr) -> Result<Expr, KernelError> {
        self.lctx.mk_lambda(fvars, e).map_err(KernelError::Other)
    }

    /// `tc().check(e, lps)`.
    fn check_in_tc(&self, e: &Expr, lps: &[Name], what: &Name) -> Result<Expr, KernelError> {
        let mut tc = self.tc();
        tc_check(&mut tc, e, lps, self.is_unsafe, what)
    }

    /// Lean `check_inductive_types` (`:242-293`).
    fn check_inductive_types(&mut self) -> Result<(), KernelError> {
        self.levels = lparams_to_levels(&self.lparams);
        let mut first = true;
        let ind_types = self.ind_types.clone();
        for ind_type in &ind_types {
            let mut ty = ind_type.ty.clone();
            check_name(&self.env, &ind_type.name)?;
            check_name(&self.env, &mk_rec_name(&ind_type.name))?;
            check_no_metavar_no_fvar(&ind_type.name, &ty)?;
            self.check_in_tc(&ty, &self.lparams, &ind_type.name)?;
            self.nindices.push(0);
            let mut i = 0usize;
            ty = self.whnf(&ty);
            while let Some(b) = as_pi(&ty) {
                let next = if i < self.nparams {
                    let x = if first {
                        let param = self.mk_local_decl_for(&b);
                        self.params.push(param.clone());
                        param
                    } else {
                        if !self.is_def_eq(b.2, &self.get_param_type(i)?) {
                            return Err(ind_err(
                                "parameters of all inductive datatypes must match",
                            ));
                        }
                        self.params[i].clone()
                    };
                    i += 1;
                    instantiate(b.3, &x)
                } else {
                    let local = self.mk_local_decl_for(&b);
                    if let Some(n) = self.nindices.last_mut() {
                        *n += 1;
                    }
                    instantiate(b.3, &local)
                };
                ty = self.whnf(&next);
            }
            if i != self.nparams {
                return Err(ind_err(
                    "number of parameters mismatch in inductive datatype declaration",
                ));
            }
            let level = {
                let mut tc = self.tc();
                ensure_sort_core(&mut tc, &ty)?
            };
            if first {
                self.is_not_zero = level.is_not_zero();
                self.result_level = level;
            } else if !is_equivalent(&level, &self.result_level) {
                return Err(ind_err(
                    "mutually inductive types must live in the same universe",
                ));
            }
            self.ind_cnsts
                .push(mk_constant(&ind_type.name, &self.levels));
            first = false;
        }
        Ok(())
    }

    /// Lean `is_rec` (`:296-316`).
    fn is_rec(&self) -> bool {
        for ind_type in &self.ind_types {
            for cnstr in &ind_type.ctors {
                let mut t = &cnstr.ty;
                while let Expr::Pi(_, _, d, b) = t {
                    if find(d, &mut |e, _| self.is_ind_occ(e)) {
                        return true;
                    }
                    t = b;
                }
            }
        }
        false
    }

    /// Lean `is_reflexive` (`:324-339`).
    fn is_reflexive(&mut self) -> bool {
        let ind_types = self.ind_types.clone();
        for ind_type in &ind_types {
            for cnstr in &ind_type.ctors {
                let mut t = cnstr.ty.clone();
                while let Some(b) = as_pi(&t) {
                    let arg_type: &Expr = b.2;
                    if matches!(arg_type, Expr::Pi(..)) && self.has_ind_occ(arg_type) {
                        return true;
                    }
                    let local = self.mk_local_decl_for(&b);
                    let next = instantiate(b.3, &local);
                    t = next;
                }
            }
        }
        false
    }

    /// Lean `get_all_inductive_names` (`:51-57`).
    fn get_all_inductive_names(&self) -> Vec<Name> {
        self.ind_types.iter().map(|t| t.name.clone()).collect()
    }

    /// Lean `declare_inductive_types` (`:347-362`). `is_prop` is OxiLean's
    /// field (decision G11.a): Lean's inductive predicate,
    /// `normalizes_to_zero(m_result_level)`.
    fn declare_inductive_types(&mut self) -> Result<(), KernelError> {
        let rec = self.is_rec();
        let reflexive = self.is_reflexive();
        let all = self.get_all_inductive_names();
        let is_prop = normalizes_to_zero(&self.result_level);
        for idx in 0..self.ind_types.len() {
            let ind_type = &self.ind_types[idx];
            let n = ind_type.name.clone();
            let cnstr_names: Vec<Name> = ind_type.ctors.iter().map(|c| c.name.clone()).collect();
            check_name(&self.env, &n)?;
            let val = InductiveVal {
                common: ConstantVal {
                    name: n.clone(),
                    level_params: self.lparams.clone(),
                    ty: ind_type.ty.clone(),
                },
                num_params: to_u32(self.nparams)?,
                num_indices: to_u32(self.nindices[idx])?,
                all: all.clone(),
                ctors: cnstr_names,
                num_nested: to_u32(self.nnested)?,
                is_rec: rec,
                is_unsafe: self.is_unsafe,
                is_reflexive: reflexive,
                is_prop,
            };
            self.add_core(ConstantInfo::Inductive(val))?;
        }
        Ok(())
    }

    /// `m_env.add_core(ci)`.
    fn add_core(&mut self, ci: ConstantInfo) -> Result<(), KernelError> {
        let name = ci.name().clone();
        self.env
            .add_core(ci)
            .map_err(|_| ind_err(format!("already declared '{name}'")))
    }

    /// Lean `is_valid_ind_app(t, i)` (`:367-385`).
    fn is_valid_ind_app_at(&self, t: &Expr, i: usize) -> bool {
        let (fun, args) = get_app_args(t);
        if !eqv(fun, &self.ind_cnsts[i]) || args.len() != self.nparams + self.nindices[i] {
            return false;
        }
        for (p, a) in self.params.iter().zip(args.iter()).take(self.nparams) {
            if !eqv(p, a) {
                return false;
            }
        }
        // Lean issue 2125: no datatype being declared in an index.
        args[self.nparams..].iter().all(|a| !self.has_ind_occ(a))
    }

    /// Lean `is_valid_ind_app(t)` (`:388-394`).
    fn is_valid_ind_app(&self, t: &Expr) -> Option<usize> {
        (0..self.ind_types.len()).find(|&i| self.is_valid_ind_app_at(t, i))
    }

    /// Lean `is_ind_occ` (`:397-402`).
    fn is_ind_occ(&self, e: &Expr) -> bool {
        match e {
            Expr::Const(n, _) => self
                .ind_cnsts
                .iter()
                .any(|c| matches!(c, Expr::Const(cn, _) if cn == n)),
            _ => false,
        }
    }

    /// Lean `has_ind_occ` (`:405-407`).
    fn has_ind_occ(&self, t: &Expr) -> bool {
        find(t, &mut |e, _| self.is_ind_occ(e))
    }

    /// Lean `is_rec_argument` (`:411-418`): the type the argument is a
    /// recursive argument of, or `None` when it is not recursive.
    ///
    /// The answer decides the shape of the recursor, so "not recursive" must
    /// be an answer: when a reduction made for this question was cut short —
    /// by one of the reducer's own caps, by the bound on the size of a
    /// literal, by the budget, by the deadline —
    /// the term it left may still reduce to a type of the block, and the
    /// question is an error. (For a safe block `check_positivity` has refused
    /// the same cut term before; for an unsafe one nothing has.) So it is when
    /// the environment could not read a constant: the term may be one that
    /// did not unfold for that reason. A cut term that already IS a type of
    /// the block is recursive, whatever was cut on the way.
    ///
    /// The latches of the two kinds of cut are cleared for the question and a
    /// cut from before it is recorded again after it, so that a later failure
    /// is still classified by it. The whole block is refused on a spent budget
    /// and on a storage failure at its end too (`add_inductive`); here the
    /// question answers for itself.
    fn is_rec_argument(&mut self, t: &Expr) -> Result<Option<usize>, KernelError> {
        let cut_before = crate::fuel::reduction_limit_hit();
        let too_large_before = crate::fuel::literal_size_limit_hit();
        crate::fuel::clear_reduction_limit();
        let mut t = self.whnf(t);
        while let Some(b) = as_pi(&t) {
            let local = self.mk_local_decl_for(&b);
            let next = instantiate(b.3, &local);
            t = self.whnf(&next);
        }
        let cut_here = crate::fuel::reduction_limit_hit();
        let too_large = crate::fuel::literal_size_limit_hit();
        if cut_before {
            crate::fuel::note_reduction_limit();
        }
        if too_large_before {
            crate::fuel::note_literal_size_limit();
        }
        let found = self.is_valid_ind_app(&t);
        if found.is_none() {
            if cut_here || too_large || crate::fuel::is_exhausted() {
                return Err(KernelError::Other(
                    "reduction limit: cannot tell whether a field of the constructor is recursive"
                        .to_string(),
                ));
            }
            refuse_storage_failure(&self.env)?;
        }
        Ok(found)
    }

    /// Lean `check_positivity` (`:421-440`).
    fn check_positivity(
        &mut self,
        t: &Expr,
        cnstr_name: &Name,
        arg_idx: usize,
    ) -> Result<(), KernelError> {
        let t = self.whnf(t);
        if !self.has_ind_occ(&t) {
            // nonrecursive argument
            return Ok(());
        }
        if let Some(b) = as_pi(&t) {
            if self.has_ind_occ(b.2) {
                return Err(ind_err(format!(
                    "arg #{} of '{cnstr_name}' has a non positive occurrence of the datatypes being declared",
                    arg_idx + 1
                )));
            }
            let local = self.mk_local_decl_for(&b);
            let next = instantiate(b.3, &local);
            return self.check_positivity(&next, cnstr_name, arg_idx);
        }
        if self.is_valid_ind_app(&t).is_some() {
            // recursive argument
            return Ok(());
        }
        Err(ind_err(format!(
            "arg #{} of '{cnstr_name}' contains a non valid occurrence of the datatypes being declared",
            arg_idx + 1
        )))
    }

    /// Lean `check_constructors` (`:444-485`).
    fn check_constructors(&mut self) -> Result<(), KernelError> {
        let ind_types = self.ind_types.clone();
        for (idx, ind_type) in ind_types.iter().enumerate() {
            let mut found_cnstrs: HashSet<Name> = HashSet::new();
            for cnstr in &ind_type.ctors {
                let n = &cnstr.name;
                if !found_cnstrs.insert(n.clone()) {
                    return Err(ind_err(format!("duplicate constructor name '{n}'")));
                }
                let mut t = cnstr.ty.clone();
                check_name(&self.env, n)?;
                check_no_metavar_no_fvar(n, &t)?;
                self.check_in_tc(&t, &self.lparams, n)?;
                let mut i = 0usize;
                while let Some(b) = as_pi(&t) {
                    let next = if i < self.nparams {
                        if !self.is_def_eq(b.2, &self.get_param_type(i)?) {
                            return Err(ind_err(format!(
                                "arg #{} of '{n}' does not match inductive datatypes parameters'",
                                i + 1
                            )));
                        }
                        instantiate(b.3, &self.params[i])
                    } else {
                        let s = self.tc().ensure_sort(b.2)?;
                        // the sort is ok IF
                        //   1- its level is <= inductive datatype level, OR
                        //   2- is an inductive predicate
                        if !(is_geq(&self.result_level, &s)
                            || normalizes_to_zero(&self.result_level))
                        {
                            return Err(ind_err(format!(
                                "universe level of type_of(arg #{}) of '{n}' is too big for the \
                                 corresponding inductive datatype",
                                i + 1
                            )));
                        }
                        if !self.is_unsafe {
                            self.check_positivity(b.2, n, i)?;
                        }
                        let local = self.mk_local_decl_for(&b);
                        instantiate(b.3, &local)
                    };
                    t = next;
                    i += 1;
                }
                if !self.is_valid_ind_app_at(&t, idx) {
                    return Err(ind_err(format!("invalid return type for '{n}'")));
                }
            }
        }
        Ok(())
    }

    /// Lean `declare_constructors` (`:487-507`).
    fn declare_constructors(&mut self) -> Result<(), KernelError> {
        let ind_types = self.ind_types.clone();
        for ind_type in &ind_types {
            for (cidx, cnstr) in ind_type.ctors.iter().enumerate() {
                let n = &cnstr.name;
                let t = &cnstr.ty;
                let mut arity = 0usize;
                let mut it = t;
                while let Expr::Pi(_, _, _, b) = it {
                    it = b;
                    arity += 1;
                }
                let nfields = arity
                    .checked_sub(self.nparams)
                    .ok_or_else(|| ind_err(format!("invalid return type for '{n}'")))?;
                check_name(&self.env, n)?;
                let val = ConstructorVal {
                    common: ConstantVal {
                        name: n.clone(),
                        level_params: self.lparams.clone(),
                        ty: t.clone(),
                    },
                    induct: ind_type.name.clone(),
                    cidx: to_u32(cidx)?,
                    num_params: to_u32(self.nparams)?,
                    num_fields: to_u32(nfields)?,
                    is_unsafe: self.is_unsafe,
                };
                self.add_core(ConstantInfo::Constructor(val))?;
            }
        }
        Ok(())
    }

    /// Lean `elim_only_at_universe_zero` (`:510-565`).
    fn elim_only_at_universe_zero(&mut self) -> Result<bool, KernelError> {
        if self.is_not_zero {
            // For every universe parameter assignment, the resultant universe
            // is not 0. So, it is not an inductive predicate.
            return Ok(false);
        }
        if self.ind_types.len() > 1 {
            // Mutually recursive inductive predicates only eliminate into Prop.
            return Ok(true);
        }
        let num_intros = self.ind_types[0].ctors.len();
        if num_intros > 1 {
            return Ok(true);
        }
        if num_intros == 0 {
            // empty inductive predicate (e.g., `false`) can eliminate into any universe
            return Ok(false);
        }
        let mut ty = self.ind_types[0].ctors[0].ty.clone();
        let mut i = 0usize;
        let mut to_check: Vec<Expr> = Vec::new();
        while let Some(b) = as_pi(&ty) {
            let fvar = self.mk_local_decl_for(&b);
            if i >= self.nparams {
                let s = self.tc().ensure_sort(b.2)?;
                if !normalizes_to_zero(&s) {
                    to_check.push(fvar.clone());
                }
            }
            let next = instantiate(b.3, &fvar);
            ty = next;
            i += 1;
        }
        let (_, result_args) = get_app_args(&ty);
        for arg in &to_check {
            if !result_args.iter().any(|r| eqv(r, arg)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Lean `init_elim_level` (`:568-580`).
    fn init_elim_level(&mut self) -> Result<(), KernelError> {
        if self.elim_only_at_universe_zero()? {
            self.elim_level = Level::zero();
        } else {
            let base = Name::str("u");
            let mut u = base.clone();
            let mut i: u64 = 1;
            while self.lparams.contains(&u) {
                u = append_index_after(&base, i);
                i += 1;
            }
            self.elim_level = Level::param(u);
        }
        Ok(())
    }

    /// Lean `init_K_target` (`:582-604`).
    fn init_k_target(&mut self) {
        self.k_target = self.ind_types.len() == 1
            && normalizes_to_zero(&self.result_level)
            && self.ind_types[0].ctors.len() == 1;
        if !self.k_target {
            return;
        }
        let mut it = &self.ind_types[0].ctors[0].ty;
        let mut i = 0usize;
        while let Expr::Pi(_, _, _, b) = it {
            if i < self.nparams {
                it = b;
            } else {
                self.k_target = false;
                break;
            }
            i += 1;
        }
    }

    /// Lean `get_I_indices` (`:609-618`).
    fn get_i_indices(&self, t: &Expr) -> Result<(usize, Vec<Expr>), KernelError> {
        let r = self.is_valid_ind_app(t).ok_or_else(|| {
            ind_err("internal: expected an application of a datatype being declared")
        })?;
        let (_, all_args) = get_app_args(t);
        let indices = all_args[self.nparams.min(all_args.len())..]
            .iter()
            .map(|a| (*a).clone())
            .collect();
        Ok((r, indices))
    }

    /// The constructor `cnstr`'s fields after the parameters, as locals
    /// (`b_u`), and those that are recursive arguments (`u`); with the
    /// instantiated result type. Lean `mk_rec_infos` (`:672-684`) and
    /// `mk_rec_rules` (`:741-754`), the same loop.
    #[allow(clippy::type_complexity)]
    fn constructor_fields(
        &mut self,
        cnstr_ty: &Expr,
    ) -> Result<(Vec<Expr>, Vec<Expr>, Expr), KernelError> {
        let mut b_u = Vec::new();
        let mut u = Vec::new();
        let mut t = cnstr_ty.clone();
        let mut i = 0usize;
        while let Some(b) = as_pi(&t) {
            let next = if i < self.nparams {
                instantiate(b.3, &self.params[i])
            } else {
                let l = self.mk_local_decl_for(&b);
                b_u.push(l.clone());
                if self.is_rec_argument(b.2)?.is_some() {
                    u.push(l.clone());
                }
                instantiate(b.3, &l)
            };
            t = next;
            i += 1;
        }
        Ok((b_u, u, t))
    }

    /// The telescope of the recursive argument `u_i`'s type: its locals `xs`
    /// and the datatype application it ends in (`:686-692`, `:757-763`).
    fn rec_arg_telescope(&mut self, u_i: &Expr) -> Result<(Vec<Expr>, Expr), KernelError> {
        let ty = self.infer_type(u_i)?;
        let mut u_i_ty = self.whnf(&ty);
        let mut xs = Vec::new();
        while let Some(b) = as_pi(&u_i_ty) {
            let x = self.mk_local_decl_for(&b);
            xs.push(x.clone());
            let next = instantiate(b.3, &x);
            u_i_ty = self.whnf(&next);
        }
        Ok((xs, u_i_ty))
    }

    /// Lean `mk_rec_infos` (`:621-705`).
    fn mk_rec_infos(&mut self) -> Result<(), KernelError> {
        let ind_types = self.ind_types.clone();
        // First, populate the fields m_C, m_indices, m_major.
        for (d_idx, ind_type) in ind_types.iter().enumerate() {
            let mut indices = Vec::new();
            let mut t = self.whnf(&ind_type.ty);
            let mut i = 0usize;
            while let Some(b) = as_pi(&t) {
                let next = if i < self.nparams {
                    instantiate(b.3, &self.params[i])
                } else {
                    let idx = self.mk_local_decl_for(&b);
                    indices.push(idx.clone());
                    instantiate(b.3, &idx)
                };
                i += 1;
                t = self.whnf(&next);
            }
            let major_ty = mk_app(
                mk_app(self.ind_cnsts[d_idx].clone(), &self.params),
                &indices,
            );
            let major = self.mk_local_decl(Name::str("t"), &major_ty, BinderInfo::Default);
            let mut c_ty = Expr::Sort(self.elim_level.clone());
            c_ty = self.mk_pi(std::slice::from_ref(&major), &c_ty)?;
            c_ty = self.mk_pi(&indices, &c_ty)?;
            let mut c_name = Name::str("motive");
            if self.ind_types.len() > 1 {
                c_name = append_index_after(&c_name, d_idx as u64 + 1);
            }
            let c = self.mk_local_decl(c_name, &c_ty, BinderInfo::Default);
            self.rec_infos.push(RecInfo {
                c,
                minors: Vec::new(),
                indices,
                major,
            });
        }
        // Then, populate the field m_minors.
        for (d_idx, ind_type) in ind_types.iter().enumerate() {
            let ind_type_name = &ind_type.name;
            for cnstr in &ind_type.ctors {
                let cnstr_name = &cnstr.name;
                let (b_u, u, t) = self.constructor_fields(&cnstr.ty)?;
                let (it_idx, it_indices) = self.get_i_indices(&t)?;
                let mut c_app = mk_app(self.rec_infos[it_idx].c.clone(), &it_indices);
                let intro_app = mk_app(
                    mk_app(mk_constant(cnstr_name, &self.levels), &self.params),
                    &b_u,
                );
                c_app = Expr::App(Node::new(c_app), Node::new(intro_app));
                // populate v using u
                let mut v = Vec::new();
                for u_i in &u {
                    let (xs, u_i_ty) = self.rec_arg_telescope(u_i)?;
                    let (it_idx, it_indices) = self.get_i_indices(&u_i_ty)?;
                    let c_app_i = mk_app(self.rec_infos[it_idx].c.clone(), &it_indices);
                    let u_app = mk_app(u_i.clone(), &xs);
                    let c_app_i = Expr::App(Node::new(c_app_i), Node::new(u_app));
                    let v_i_ty = self.mk_pi(&xs, &c_app_i)?;
                    let user_name = self
                        .lctx
                        .get_local_decl(u_i)
                        .map(|d| d.user_name.clone())
                        .ok_or_else(|| ind_err("internal: recursive argument without a local"))?;
                    let v_i = self.mk_local_decl(
                        append_after(&user_name, "_ih"),
                        &v_i_ty,
                        BinderInfo::Default,
                    );
                    v.push(v_i);
                }
                let inner = self.mk_pi(&v, &c_app)?;
                let minor_ty = self.mk_pi(&b_u, &inner)?;
                let minor_name = replace_prefix(cnstr_name, ind_type_name, &Name::anonymous());
                let minor = self.mk_local_decl(minor_name, &minor_ty, BinderInfo::Default);
                self.rec_infos[d_idx].minors.push(minor);
            }
        }
        Ok(())
    }

    /// Lean `get_rec_levels` (`:708-713`).
    fn get_rec_levels(&self) -> Vec<Level> {
        if self.elim_level.is_param() {
            std::iter::once(self.elim_level.clone())
                .chain(self.levels.iter().cloned())
                .collect()
        } else {
            self.levels.clone()
        }
    }

    /// Lean `get_rec_lparams` (`:716-721`).
    fn get_rec_lparams(&self) -> Vec<Name> {
        match self.elim_level.view() {
            LevelView::Param(p) => std::iter::once(p.clone())
                .chain(self.lparams.iter().cloned())
                .collect(),
            _ => self.lparams.clone(),
        }
    }

    /// Lean `collect_Cs` (`:725-728`).
    fn collect_cs(&self) -> Vec<Expr> {
        self.rec_infos
            .iter()
            .take(self.ind_types.len())
            .map(|r| r.c.clone())
            .collect()
    }

    /// Lean `collect_minor_premises` (`:731-734`).
    fn collect_minor_premises(&self) -> Vec<Expr> {
        self.rec_infos
            .iter()
            .take(self.ind_types.len())
            .flat_map(|r| r.minors.iter().cloned())
            .collect()
    }

    /// Lean `mk_rec_rules` (`:736-780`).
    fn mk_rec_rules(
        &mut self,
        d_idx: usize,
        cs: &[Expr],
        minors: &[Expr],
        minor_idx: &mut usize,
    ) -> Result<Vec<RecursorRule>, KernelError> {
        let d = self.ind_types[d_idx].clone();
        let lvls = self.get_rec_levels();
        let mut rules = Vec::new();
        for cnstr in &d.ctors {
            let (b_u, u, _) = self.constructor_fields(&cnstr.ty)?;
            let mut v = Vec::new();
            for u_i in &u {
                let (xs, u_i_ty) = self.rec_arg_telescope(u_i)?;
                let (it_idx, it_indices) = self.get_i_indices(&u_i_ty)?;
                let rec_name = mk_rec_name(&self.ind_types[it_idx].name);
                let mut rec_app = mk_constant(&rec_name, &lvls);
                rec_app = mk_app(rec_app, &self.params);
                rec_app = mk_app(rec_app, cs);
                rec_app = mk_app(rec_app, minors);
                rec_app = mk_app(rec_app, &it_indices);
                rec_app = Expr::App(Node::new(rec_app), Node::new(mk_app(u_i.clone(), &xs)));
                v.push(self.mk_lambda(&xs, &rec_app)?);
            }
            let minor = minors
                .get(*minor_idx)
                .cloned()
                .ok_or_else(|| ind_err("internal: minor premise index out of range"))?;
            let e_app = mk_app(mk_app(minor, &b_u), &v);
            let mut comp_rhs = self.mk_lambda(&b_u, &e_app)?;
            comp_rhs = self.mk_lambda(minors, &comp_rhs)?;
            comp_rhs = self.mk_lambda(cs, &comp_rhs)?;
            comp_rhs = self.mk_lambda(&self.params.clone(), &comp_rhs)?;
            rules.push(RecursorRule {
                ctor: cnstr.name.clone(),
                nfields: to_u32(b_u.len())?,
                rhs: comp_rhs,
            });
            *minor_idx += 1;
        }
        Ok(rules)
    }

    /// Lean `declare_recursors` (`:783-806`).
    fn declare_recursors(&mut self) -> Result<(), KernelError> {
        let cs = self.collect_cs();
        let minors = self.collect_minor_premises();
        let nminors = minors.len();
        let nmotives = cs.len();
        let all = self.get_all_inductive_names();
        let mut minor_idx = 0usize;
        for d_idx in 0..self.ind_types.len() {
            let info = self.rec_infos[d_idx].clone();
            let c_app = Expr::App(
                Node::new(mk_app(info.c.clone(), &info.indices)),
                Node::new(info.major.clone()),
            );
            let mut rec_ty = self.mk_pi(std::slice::from_ref(&info.major), &c_app)?;
            rec_ty = self.mk_pi(&info.indices, &rec_ty)?;
            rec_ty = self.mk_pi(&minors, &rec_ty)?;
            rec_ty = self.mk_pi(&cs, &rec_ty)?;
            rec_ty = self.mk_pi(&self.params.clone(), &rec_ty)?;
            rec_ty = infer_implicit(&rec_ty, true);
            let rules = self.mk_rec_rules(d_idx, &cs, &minors, &mut minor_idx)?;
            let rec_name = mk_rec_name(&self.ind_types[d_idx].name);
            let rec_lparams = self.get_rec_lparams();
            check_name(&self.env, &rec_name)?;
            let val = RecursorVal {
                common: ConstantVal {
                    name: rec_name,
                    level_params: rec_lparams,
                    ty: rec_ty,
                },
                all: all.clone(),
                num_params: to_u32(self.nparams)?,
                num_indices: to_u32(self.nindices[d_idx])?,
                num_motives: to_u32(nmotives)?,
                num_minors: to_u32(nminors)?,
                rules,
                k: self.k_target,
                is_unsafe: self.is_unsafe,
            };
            self.add_core(ConstantInfo::Recursor(val))?;
        }
        Ok(())
    }

    /// Lean `check_recursors` (`:817-854`): each recursor's type is well
    /// typed, and each computation rule preserves types.
    fn check_recursors(&mut self) -> Result<(), KernelError> {
        let cs = self.collect_cs();
        let minors = self.collect_minor_premises();
        let rec_lparams = self.get_rec_lparams();
        let rec_levels = self.get_rec_levels();
        for d_idx in 0..self.ind_types.len() {
            let rec_name = mk_rec_name(&self.ind_types[d_idx].name);
            let rec_ty = self
                .env
                .find(&rec_name)
                .map(|ci| ci.ty().clone())
                .ok_or_else(|| ind_err(format!("unknown constant '{rec_name}'")))?;
            // (1) The recursor type must be well typed.
            self.check_in_tc(&rec_ty, &rec_lparams, &rec_name)?;
            let mut rec_pre = mk_constant(&rec_name, &rec_levels);
            rec_pre = mk_app(rec_pre, &self.params);
            rec_pre = mk_app(rec_pre, &cs);
            rec_pre = mk_app(rec_pre, &minors);
            // (2) Each computation rule must preserve types.
            let ctors = self.ind_types[d_idx].ctors.clone();
            for cnstr in &ctors {
                let mut b_u = Vec::new();
                let mut t = cnstr.ty.clone();
                let mut i = 0usize;
                while let Some(b) = as_pi(&t) {
                    let next = if i < self.nparams {
                        instantiate(b.3, &self.params[i])
                    } else {
                        let l = self.mk_local_decl_for(&b);
                        b_u.push(l.clone());
                        instantiate(b.3, &l)
                    };
                    t = next;
                    i += 1;
                }
                let (_, it_indices) = self.get_i_indices(&t)?;
                let intro_app = mk_app(
                    mk_app(mk_constant(&cnstr.name, &self.levels), &self.params),
                    &b_u,
                );
                let lhs = Expr::App(
                    Node::new(mk_app(rec_pre.clone(), &it_indices)),
                    Node::new(intro_app),
                );
                let mut tcheck = self.tc();
                let expected = tcheck.infer_type(&lhs)?;
                let reduct = tcheck.whnf(&lhs);
                let actual = tcheck.infer_type(&reduct)?;
                if !tcheck.is_def_eq(&actual, &expected) {
                    return Err(ind_err(format!(
                        "generated recursor computation rule for '{}' is not type-preserving",
                        cnstr.name
                    )));
                }
            }
        }
        Ok(())
    }

    /// Lean `operator()` (`:856-869`): the environment with the types, the
    /// constructors and the recursors added.
    pub(super) fn run(mut self) -> Result<Extending<'a>, KernelError> {
        check_duplicated_univ_params(&self.lparams)?;
        self.check_inductive_types()?;
        self.declare_inductive_types()?;
        self.check_constructors()?;
        self.declare_constructors()?;
        self.init_elim_level()?;
        self.init_k_target();
        self.mk_rec_infos()?;
        self.declare_recursors()?;
        self.check_recursors()?;
        Ok(self.env)
    }
}

/// Lean `nat::is_small` on the number of parameters (`inductive.cpp:195-197`):
/// the kernel's records hold it as `u32`.
pub(super) fn small_nparams(n: u64) -> Result<usize, KernelError> {
    u32::try_from(n)
        .map(|v| v as usize)
        .map_err(|_| ind_err("invalid inductive datatype, number of parameters is too big"))
}

/// A count as the `u32` the kernel's records hold.
pub(super) fn to_u32(n: usize) -> Result<u32, KernelError> {
    u32::try_from(n)
        .map_err(|_| ind_err("invalid inductive datatype, a count does not fit in 32 bits"))
}

/// Lean `check_uniform_ind_occs` (`inductive.cpp:122-152`): every occurrence
/// of a datatype being declared in a constructor type is applied to the
/// declaration's universe levels and to its parameters, which at binder
/// depth `offset` are the bound variables `#(offset-1) … #(offset-nparams)`.
///
/// # Errors
/// An occurrence that is not.
pub(super) fn check_uniform_ind_occs(d: &InductiveDecl) -> Result<(), KernelError> {
    let nparams = small_nparams(d.nparams)?;
    let lvls = lparams_to_levels(&d.lparams);
    let ind_names: Vec<&Name> = d.types.iter().map(|t| &t.name).collect();
    let walk = UniformOccs {
        nparams,
        lvls: &lvls,
        ind_names: &ind_names,
    };
    for ind_type in &d.types {
        for cnstr in &ind_type.ctors {
            let mut seen: HashSet<(*const Expr, u32)> = HashSet::new();
            walk.visit(&cnstr.ty, 0, &mut seen)?;
        }
    }
    Ok(())
}

/// The walk of [`check_uniform_ind_occs`]: Lean `for_each` (`for_each_fn.cpp`),
/// children in Lean's order, a shared subterm visited once per offset.
struct UniformOccs<'d> {
    nparams: usize,
    lvls: &'d [Level],
    ind_names: &'d [&'d Name],
}

impl UniformOccs<'_> {
    /// Whether to descend into `t`'s children (Lean's callback).
    fn callback(&self, t: &Expr, offset: u32) -> Result<bool, KernelError> {
        let (fun, args) = get_app_args(t);
        let Expr::Const(fn_name, fn_lvls) = fun else {
            return Ok(true);
        };
        if !self.ind_names.contains(&fn_name) {
            return Ok(true);
        }
        // Over-applied: descend, so that occurrences in the indices are
        // checked too. The parameter application itself is visited as a
        // subterm of `t` and checked below.
        if args.len() > self.nparams {
            return Ok(true);
        }
        let offset = offset as usize;
        let mut ok =
            args.len() == self.nparams && offset >= self.nparams && fn_lvls.as_slice() == self.lvls;
        let mut i = 0;
        while ok && i < self.nparams {
            ok = matches!(args[i], Expr::BVar(k) if *k as usize == offset - 1 - i);
            i += 1;
        }
        if !ok {
            return Err(ind_err(format!(
                "invalid occurrence of datatype '{fn_name}' being declared: it must be applied \
                 to the parameters and universe levels of the mutual declaration"
            )));
        }
        Ok(false)
    }

    fn visit(
        &self,
        t: &Expr,
        offset: u32,
        seen: &mut HashSet<(*const Expr, u32)>,
    ) -> Result<(), KernelError> {
        if !self.callback(t, offset)? {
            return Ok(());
        }
        let child = |n: &Node, off: u32, seen: &mut HashSet<(*const Expr, u32)>| {
            if n.is_shared() && !seen.insert((n.as_ptr(), off)) {
                return Ok(());
            }
            self.visit(n, off, seen)
        };
        match t {
            Expr::Sort(_) | Expr::BVar(_) | Expr::FVar(_) | Expr::Const(_, _) | Expr::Lit(_) => {
                Ok(())
            }
            Expr::App(f, a) => {
                child(f, offset, seen)?;
                child(a, offset, seen)
            }
            Expr::Lam(_, _, d, b) | Expr::Pi(_, _, d, b) => {
                child(d, offset, seen)?;
                child(b, offset + 1, seen)
            }
            Expr::Let(_, ty, v, b) => {
                child(ty, offset, seen)?;
                child(v, offset, seen)?;
                child(b, offset + 1, seen)
            }
            Expr::Proj(_, _, s) => child(s, offset, seen),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::Environment;
    use crate::fuel;

    /// An environment without constants that could not read one.
    struct Unreadable;

    impl KernelEnv for Unreadable {
        fn find(&self, _name: &Name) -> Option<&ConstantInfo> {
            None
        }
        fn quot_initialized(&self) -> bool {
            false
        }
        fn literal_facts(&self) -> &crate::LiteralFacts {
            crate::LiteralFacts::none()
        }
        fn storage_failure(&self) -> Option<String> {
            Some("planted".to_string())
        }
    }

    /// "Is a field of type `C` recursive?" in a block without types, asked
    /// after `before`: `C` is a constant that does not reduce.
    fn asked(env: &dyn KernelEnv, before: impl Fn()) -> Result<Option<usize>, KernelError> {
        let decl = InductiveDecl {
            lparams: vec![],
            nparams: 0,
            types: vec![],
            is_unsafe: true,
        };
        let mut block = AddInductiveFn::new(env, &decl, 0, NameGenerator::for_inductive())?;
        fuel::set_budget(Some(1_000_000));
        before();
        block.is_rec_argument(&Expr::Const(Name::str("C"), vec![]))
    }

    /// The question answers for itself: "not recursive" is no answer on a
    /// spent budget, nor when a constant could not be read, whatever is asked
    /// at the end of the block.
    #[test]
    fn a_field_is_not_called_plain_on_a_cut_answer() {
        let env = Environment::new();
        assert!(matches!(asked(&env, || ()), Ok(None)));
        assert!(asked(&env, || fuel::charge(1_000_000)).is_err());
        assert!(asked(&Unreadable, || ()).is_err());
        fuel::set_budget(None);
    }

    /// A cut from before the question neither counts for it nor is forgotten
    /// by it, for either kind of cut.
    #[test]
    fn a_cut_before_the_question_stays_recorded() {
        let env = Environment::new();
        assert!(matches!(asked(&env, fuel::note_reduction_limit), Ok(None)));
        assert!(fuel::reduction_limit_hit() && !fuel::literal_size_limit_hit());
        assert!(matches!(
            asked(&env, fuel::note_literal_size_limit),
            Ok(None)
        ));
        assert!(fuel::literal_size_limit_hit() && !fuel::reduction_limit_hit());
        fuel::set_budget(None);
        assert!(!fuel::literal_size_limit_hit());
    }
}
