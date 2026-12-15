//! Lean's elimination of nested inductive occurrences and its inverse
//! (`src/kernel/inductive.cpp:871-1221`):
//!
//! * [`ElimNestedFn`]: `elim_nested_inductive_fn` (`:965-1168`), which replaces
//!   every nested occurrence `I Ds is` by an auxiliary type `Iaux As is` of a
//!   new mutual declaration;
//! * [`ElimNestedResult`]: `elim_nested_inductive_result` (`:874-963`) with
//!   `restore_nested`, `restore_constructor_name` and
//!   `get_nested_if_aux_constructor`;
//! * [`mk_aux_rec_name_map`] (`:1179-1208`) and [`check_no_nested_aux`]
//!   (`:1210-1221`).

use std::collections::HashMap;

use super::add_inductive::{ind_err, small_nparams};
use super::local_ctx::{LocalCtx, NameGenerator};
use super::names::{append_core, append_index_after, is_prefix_of, mk_rec_name, replace_prefix};
use super::terms::{
    abstract_fvars, find, get_app_args, instantiate_lparams, instantiate_rev, lparams_to_levels,
    mk_app, mk_constant, replace,
};
use super::{Constructor, InductiveDecl, InductiveType};
use crate::declaration::InductiveVal;
use crate::env::KernelEnv;
use crate::{instantiate, Expr, FVarId, KernelError, Level, Name};

/// Lean `*g_nested` (`inductive.cpp:1374`): the prefix of the auxiliary types.
#[must_use]
pub fn nested_prefix() -> Name {
    Name::str("_nested")
}

/// The free variables of `params` (each one is a free variable).
fn fvar_ids(params: &[Expr]) -> Vec<FVarId> {
    params
        .iter()
        .filter_map(|p| match p {
            Expr::FVar(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// `instantiate_rev(abstract(e, from), to)`: the free variables `from`
/// replaced by the terms `to`.
fn replace_fvars(e: &Expr, from: &[Expr], to: &[Expr]) -> Expr {
    instantiate_rev(&abstract_fvars(e, &fvar_ids(from)), to)
}

/// Run `replace` with a callback that may fail; the first failure is the
/// result (the walk stops descending once one is recorded).
fn try_replace(
    e: &Expr,
    f: &mut dyn FnMut(&Expr) -> Result<Option<Expr>, KernelError>,
) -> Result<Expr, KernelError> {
    let mut err: Option<KernelError> = None;
    let r = replace(e, &mut |t, _| {
        if err.is_some() {
            return Some(t.clone());
        }
        match f(t) {
            Ok(r) => r,
            Err(x) => {
                err = Some(x);
                Some(t.clone())
            }
        }
    });
    match err {
        Some(x) => Err(x),
        None => Ok(r),
    }
}

/// Lean `elim_nested_inductive_result` (`inductive.cpp:874-963`).
#[derive(Clone, Debug)]
pub struct ElimNestedResult {
    ngen: NameGenerator,
    /// Lean `m_params`.
    pub params: Vec<Expr>,
    /// Lean `m_params_lctx`: the local context declaring `params`.
    pub params_lctx: LocalCtx,
    /// Lean `m_aux2nested`: each auxiliary type with the nested occurrence
    /// `I Ds` it stands for (in the order they were made).
    pub aux2nested: Vec<(Name, Expr)>,
    index: HashMap<Name, usize>,
    /// Lean `m_aux_decl`: the declaration with the auxiliary types.
    pub aux_decl: InductiveDecl,
}

impl ElimNestedResult {
    /// The nested occurrence the auxiliary type `n` stands for.
    fn aux2nested_find(&self, n: &Name) -> Option<&Expr> {
        self.index
            .get(n)
            .and_then(|&i| self.aux2nested.get(i))
            .map(|(_, e)| e)
    }

    /// Lean `get_nested_if_aux_constructor` (`:891-898`).
    fn get_nested_if_aux_constructor(
        &self,
        aux_env: &dyn KernelEnv,
        c: &Name,
    ) -> Option<(Expr, Name)> {
        let info = aux_env.get_constructor_val(c)?;
        let aux_i_name = info.induct.clone();
        let nested = self.aux2nested_find(&aux_i_name)?;
        Some((nested.clone(), aux_i_name))
    }

    /// Lean `restore_constructor_name` (`:904-913`).
    ///
    /// # Errors
    /// `cnstr_name` is not a constructor of an auxiliary type, or the nested
    /// occurrence is not an application of an inductive type.
    pub fn restore_constructor_name(
        &self,
        aux_env: &dyn KernelEnv,
        cnstr_name: &Name,
    ) -> Result<Name, KernelError> {
        let (nested, aux_i_name) = self
            .get_nested_if_aux_constructor(aux_env, cnstr_name)
            .ok_or_else(|| {
                ind_err(format!(
                    "failed to restore nested inductive types, '{cnstr_name}' is not a \
                     constructor of an auxiliary type"
                ))
            })?;
        match crate::expr_util::get_app_fn(&nested) {
            Expr::Const(i_name, _) => Ok(replace_prefix(cnstr_name, &aux_i_name, i_name)),
            _ => Err(ind_err(
                "failed to restore nested inductive types, nested occurrence is not an \
                 inductive type application",
            )),
        }
    }

    /// Lean `restore_nested` (`:915-962`): the auxiliary types (and their
    /// constructors, and the auxiliary recursors of `aux_rec_name_map`) in
    /// `e` replaced by what they stand for, under `e`'s parameter binders.
    ///
    /// # Errors
    /// The conditions `elim_nested_inductive_fn` establishes do not hold.
    pub fn restore_nested(
        &mut self,
        e: &Expr,
        aux_env: &dyn KernelEnv,
        aux_rec_name_map: &HashMap<Name, Name>,
    ) -> Result<Expr, KernelError> {
        let mut lctx = LocalCtx::new();
        let mut as_: Vec<Expr> = Vec::new();
        let pi = matches!(e, Expr::Pi(..));
        let mut e = e.clone();
        for _ in 0..self.params.len() {
            let next =
                match &e {
                    Expr::Pi(bi, n, d, b) | Expr::Lam(bi, n, d, b) => {
                        let a = lctx.mk_local_decl(&mut self.ngen, n.clone(), (**d).clone(), *bi);
                        let next = instantiate(b, &a);
                        as_.push(a);
                        next
                    }
                    _ => return Err(ind_err(
                        "failed to restore nested inductive types, fewer binders than parameters",
                    )),
                };
            e = next;
        }
        let nparams = self.params.len();
        let this = &*self;
        let e = try_replace(&e, &mut |t| {
            if let Expr::Const(n, ls) = t {
                if let Some(rec_name) = aux_rec_name_map.get(n) {
                    return Ok(Some(mk_constant(rec_name, ls)));
                }
            }
            let (fun, args) = get_app_args(t);
            let Expr::Const(fn_name, _) = fun else {
                return Ok(None);
            };
            if let Some(nested) = this.aux2nested_find(fn_name) {
                if args.len() < nparams {
                    return Err(ind_err(
                        "failed to restore nested inductive types, auxiliary type is not \
                         applied to all parameters",
                    ));
                }
                let new_t = replace_fvars(nested, &this.params, &as_);
                let rest: Vec<Expr> = args[nparams..].iter().map(|a| (*a).clone()).collect();
                return Ok(Some(mk_app(new_t, &rest)));
            }
            if let Some((nested, aux_i_name)) = this.get_nested_if_aux_constructor(aux_env, fn_name)
            {
                // `t` is a constructor-application of an auxiliary inductive type.
                if args.len() < nparams {
                    return Err(ind_err(
                        "failed to restore nested inductive types, auxiliary constructor is \
                         not applied to all parameters",
                    ));
                }
                let new_nested = replace_fvars(&nested, &this.params, &as_);
                let (i, i_args) = get_app_args(&new_nested);
                let Expr::Const(i_name, i_lvls) = i else {
                    return Err(ind_err(
                        "failed to restore nested inductive types, nested occurrence is not an \
                         inductive type application",
                    ));
                };
                let new_fn_name = replace_prefix(fn_name, &aux_i_name, i_name);
                let new_fn = mk_constant(&new_fn_name, i_lvls);
                let i_args: Vec<Expr> = i_args.iter().map(|a| (*a).clone()).collect();
                let rest: Vec<Expr> = args[nparams..].iter().map(|a| (*a).clone()).collect();
                return Ok(Some(mk_app(mk_app(new_fn, &i_args), &rest)));
            }
            Ok(None)
        })?;
        let r = if pi {
            lctx.mk_pi(&as_, &e)
        } else {
            lctx.mk_lambda(&as_, &e)
        };
        r.map_err(KernelError::Other)
    }
}

/// Lean `elim_nested_inductive_fn` (`inductive.cpp:972-1168`).
pub struct ElimNestedFn<'e> {
    env: &'e dyn KernelEnv,
    decl: &'e InductiveDecl,
    ngen: NameGenerator,
    params_lctx: LocalCtx,
    params: Vec<Expr>,
    /// The expressions stored here contain the free variables `params`.
    nested_aux: Vec<(Expr, Name)>,
    lvls: Vec<Level>,
    new_types: Vec<InductiveType>,
    next_idx: u64,
}

impl<'e> ElimNestedFn<'e> {
    /// Lean's constructor (`:984-987`).
    #[must_use]
    pub fn new(env: &'e dyn KernelEnv, decl: &'e InductiveDecl) -> Self {
        Self {
            env,
            decl,
            ngen: NameGenerator::for_nested(),
            params_lctx: LocalCtx::new(),
            params: Vec::new(),
            nested_aux: Vec::new(),
            lvls: lparams_to_levels(&decl.lparams),
            new_types: Vec::new(),
            next_idx: 1,
        }
    }

    /// Lean `mk_unique_name` (`:989-995`).
    fn mk_unique_name(&mut self, n: &Name) -> Name {
        loop {
            let r = append_index_after(n, self.next_idx);
            self.next_idx += 1;
            if self.env.find(&r).is_none() {
                return r;
            }
        }
    }

    /// Lean `throw_ill_formed` (`:997-999`).
    fn ill_formed() -> KernelError {
        ind_err("invalid nested inductive datatype, ill-formed declaration")
    }

    /// Lean `replace_params` (`:1001-1004`).
    fn replace_params(&self, e: &Expr, as_: &[Expr]) -> Expr {
        replace_fvars(e, as_, &self.params)
    }

    /// Lean `is_nested_inductive_app` (`:1011-1044`).
    fn is_nested_inductive_app(&self, e: &Expr) -> Result<Option<InductiveVal>, KernelError> {
        if !matches!(e, Expr::App(..)) {
            return Ok(None);
        }
        let (fun, args) = get_app_args(e);
        let Expr::Const(fn_name, _) = fun else {
            return Ok(None);
        };
        let Some(info) = self.env.get_inductive_val(fn_name) else {
            return Ok(None);
        };
        let nparams = info.num_params as usize;
        if nparams > args.len() {
            return Ok(None);
        }
        let mut is_nested = false;
        let mut loose_bvars = false;
        for a in &args[..nparams] {
            if crate::expr_util::has_loose_bvars(a) {
                loose_bvars = true;
            }
            if find(
                a,
                &mut |t, _| matches!(t, Expr::Const(n, _) if self.new_types.iter().any(|it| &it.name == n)),
            ) {
                is_nested = true;
            }
        }
        if !is_nested {
            return Ok(None);
        }
        if loose_bvars {
            return Err(ind_err(format!(
                "invalid nested inductive datatype '{fn_name}', nested inductive datatypes \
                 parameters cannot contain local variables."
            )));
        }
        Ok(Some(info.clone()))
    }

    /// Lean `instantiate_pi_params` (`:1046-1052`).
    fn instantiate_pi_params(
        e: &Expr,
        nparams: usize,
        params: &[Expr],
    ) -> Result<Expr, KernelError> {
        let mut e = e;
        for _ in 0..nparams {
            match e {
                Expr::Pi(_, _, _, b) => e = b,
                _ => return Err(Self::ill_formed()),
            }
        }
        Ok(instantiate_rev(e, &params[..nparams]))
    }

    /// Lean `replace_if_nested` (`:1055-1117`): if `e` is a nested occurrence
    /// `I Ds is`, `Iaux As is`.
    fn replace_if_nested(
        &mut self,
        lctx: &LocalCtx,
        as_: &[Expr],
        e: &Expr,
    ) -> Result<Option<Expr>, KernelError> {
        let Some(i_val) = self.is_nested_inductive_app(e)? else {
            return Ok(None);
        };
        // `e` is of the form `I As is` where `As` are the parameters and `is` the indices.
        let (fun, args) = get_app_args(e);
        let (i_name, i_lvls) = match fun {
            Expr::Const(n, ls) => (n.clone(), ls.clone()),
            _ => return Ok(None),
        };
        let args: Vec<Expr> = args.iter().map(|a| (*a).clone()).collect();
        let i_nparams = i_val.num_params as usize;
        let i_as = mk_app(fun.clone(), &args[..i_nparams]);
        // Check whether we have already created an auxiliary inductive_type for `I As`.
        let i_params = self.replace_params(&i_as, as_);
        let aux_i_name = self
            .nested_aux
            .iter()
            .find(|(nested, _)| super::terms::eqv(nested, &i_params))
            .map(|(_, n)| n.clone());
        if let Some(aux_i_name) = aux_i_name {
            let aux_i = mk_app(mk_constant(&aux_i_name, &self.lvls), as_);
            return Ok(Some(mk_app(aux_i, &args[i_nparams..])));
        }
        let mut result: Option<Expr> = None;
        // Copy all inductive datatypes `J` of the mutual declaration containing
        // `I` to `m_new_types` as new auxiliary types.
        for j_name in &i_val.all {
            let j_info = self
                .env
                .find(j_name)
                .cloned()
                .ok_or_else(|| ind_err(format!("unknown constant '{j_name}'")))?;
            let j_val = j_info
                .to_inductive_val()
                .cloned()
                .ok_or_else(|| ind_err(format!("'{j_name}' is not an inductive type")))?;
            let j = mk_constant(j_name, &i_lvls);
            let j_as = mk_app(j, &args[..i_nparams]);
            let aux_j_name = self.mk_unique_name(&append_core(&nested_prefix(), j_name));
            let mut aux_j_type = instantiate_lparams(j_info.ty(), j_info.level_params(), &i_lvls);
            aux_j_type = Self::instantiate_pi_params(&aux_j_type, i_nparams, &args)?;
            aux_j_type = lctx.mk_pi(as_, &aux_j_type).map_err(KernelError::Other)?;
            let key = self.replace_params(&j_as, as_);
            self.nested_aux.push((key, aux_j_name.clone()));
            if *j_name == i_name {
                // Create result.
                let aux_i = mk_app(mk_constant(&aux_j_name, &self.lvls), as_);
                result = Some(mk_app(aux_i, &args[i_nparams..]));
            }
            let mut aux_j_constructors = Vec::new();
            for j_cnstr_name in &j_val.ctors {
                let j_cnstr_info = self
                    .env
                    .find(j_cnstr_name)
                    .cloned()
                    .ok_or_else(|| ind_err(format!("unknown constant '{j_cnstr_name}'")))?;
                let aux_j_cnstr_name = replace_prefix(j_cnstr_name, j_name, &aux_j_name);
                // The type still refers to `J`; that is fixed when it is processed.
                let mut ty =
                    instantiate_lparams(j_cnstr_info.ty(), j_cnstr_info.level_params(), &i_lvls);
                ty = Self::instantiate_pi_params(&ty, i_nparams, &args)?;
                ty = lctx.mk_pi(as_, &ty).map_err(KernelError::Other)?;
                aux_j_constructors.push(Constructor {
                    name: aux_j_cnstr_name,
                    ty,
                });
            }
            self.new_types.push(InductiveType {
                name: aux_j_name,
                ty: aux_j_type,
                ctors: aux_j_constructors,
            });
        }
        result
            .map(Some)
            .ok_or_else(|| ind_err("internal: nested occurrence's type is not in its own block"))
    }

    /// Lean `replace_all_nested` (`:1120-1122`).
    fn replace_all_nested(
        &mut self,
        lctx: &LocalCtx,
        as_: &[Expr],
        e: &Expr,
    ) -> Result<Expr, KernelError> {
        try_replace(e, &mut |t| self.replace_if_nested(lctx, as_, t))
    }

    /// Lean `get_params` (`:1124-1132`): the first `nparams` binders of
    /// `ty` as locals of `lctx` (raw `mk_local_decl`: no annotation consumed).
    fn get_params(
        &mut self,
        ty: &Expr,
        nparams: usize,
        lctx: &mut LocalCtx,
        params: &mut Vec<Expr>,
    ) -> Result<Expr, KernelError> {
        let mut ty = ty.clone();
        for _ in 0..nparams {
            let next =
                match &ty {
                    Expr::Pi(bi, n, d, b) => {
                        let p = lctx.mk_local_decl(&mut self.ngen, n.clone(), (**d).clone(), *bi);
                        let next = instantiate(b, &p);
                        params.push(p);
                        next
                    }
                    _ => return Err(ind_err(
                        "invalid inductive datatype declaration, incorrect number of parameters",
                    )),
                };
            ty = next;
        }
        Ok(ty)
    }

    /// Lean `operator()` (`:1134-1167`).
    ///
    /// # Errors
    /// An ill-formed declaration or nested occurrence.
    pub fn run(mut self) -> Result<ElimNestedResult, KernelError> {
        let d_nparams = small_nparams(self.decl.nparams).map_err(|_| Self::ill_formed())?;
        self.new_types = self.decl.types.clone();
        if self.new_types.is_empty() {
            return Err(ind_err(
                "invalid empty (mutual) inductive datatype declaration, it must contain at least \
                 one inductive type.",
            ));
        }
        // Initialize m_params and m_params_lctx.
        let first_ty = self.new_types[0].ty.clone();
        let mut params_lctx = std::mem::take(&mut self.params_lctx);
        let mut params = Vec::new();
        self.get_params(&first_ty, d_nparams, &mut params_lctx, &mut params)?;
        self.params_lctx = params_lctx;
        self.params = params;
        let mut qhead = 0usize;
        // Main elimination loop.
        while qhead < self.new_types.len() {
            let ind_type = self.new_types[qhead].clone();
            let mut new_cnstrs = Vec::new();
            for cnstr in &ind_type.ctors {
                let mut lctx = LocalCtx::new();
                let mut as_ = Vec::new();
                // Consume parameters; they are re-created for each constructor
                // to preserve the binder information.
                let cnstr_type = self.get_params(&cnstr.ty, d_nparams, &mut lctx, &mut as_)?;
                let new_cnstr_type = self.replace_all_nested(&lctx, &as_, &cnstr_type)?;
                let new_cnstr_type = lctx
                    .mk_pi(&as_, &new_cnstr_type)
                    .map_err(KernelError::Other)?;
                new_cnstrs.push(Constructor {
                    name: cnstr.name.clone(),
                    ty: new_cnstr_type,
                });
            }
            self.new_types[qhead] = InductiveType {
                name: ind_type.name.clone(),
                ty: ind_type.ty.clone(),
                ctors: new_cnstrs,
            };
            qhead += 1;
        }
        let aux_decl = InductiveDecl {
            lparams: self.decl.lparams.clone(),
            nparams: self.decl.nparams,
            types: self.new_types,
            is_unsafe: self.decl.is_unsafe,
        };
        let mut aux2nested = Vec::new();
        let mut index = HashMap::new();
        for (nested, name) in self.nested_aux {
            // Lean `name_map::insert`: a later entry for the same name wins
            // (each auxiliary name is unique, so none does).
            match index.get(&name) {
                Some(&i) => aux2nested[i] = (name, nested),
                None => {
                    index.insert(name.clone(), aux2nested.len());
                    aux2nested.push((name, nested));
                }
            }
        }
        Ok(ElimNestedResult {
            ngen: self.ngen,
            params: self.params,
            params_lctx: self.params_lctx,
            aux2nested,
            index,
            aux_decl,
        })
    }
}

/// Lean `mk_aux_rec_name_map` (`inductive.cpp:1179-1208`): the recursors of
/// the auxiliary types, and for each its new name `<main>.rec_<i>`.
///
/// # Errors
/// The main type is not an inductive type of `aux_env`.
pub fn mk_aux_rec_name_map(
    aux_env: &dyn KernelEnv,
    d: &InductiveDecl,
) -> Result<(Vec<Name>, HashMap<Name, Name>), KernelError> {
    let ntypes = d.types.len();
    let main_name = &d
        .types
        .first()
        .ok_or_else(|| ind_err("invalid empty (mutual) inductive datatype declaration"))?
        .name;
    let main_info = aux_env
        .get_inductive_val(main_name)
        .ok_or_else(|| ind_err(format!("unknown constant '{main_name}'")))?;
    let mut old_rec_names = Vec::new();
    let mut rec_map = HashMap::new();
    let mut next_idx: u64 = 1;
    for (i, ind_name) in main_info.all.iter().enumerate() {
        if i >= ntypes {
            let old = mk_rec_name(ind_name);
            let new_rec_name = append_index_after(&mk_rec_name(main_name), next_idx);
            next_idx += 1;
            rec_map.insert(old.clone(), new_rec_name);
            old_rec_names.push(old);
        }
    }
    Ok((old_rec_names, rec_map))
}

/// Lean `check_no_nested_aux` (`inductive.cpp:1213-1221`): `e` names no
/// constant, and projects from no structure, under the reserved prefix
/// `_nested`.
///
/// # Errors
/// It does.
pub fn check_no_nested_aux(n: &Name, e: &Expr) -> Result<(), KernelError> {
    let prefix = nested_prefix();
    if find(e, &mut |t, _| match t {
        Expr::Const(c, _) => is_prefix_of(&prefix, c),
        Expr::Proj(s, _, _) => is_prefix_of(&prefix, s),
        _ => false,
    }) {
        return Err(ind_err(format!(
            "invalid declaration '{n}', it uses the reserved prefix '{prefix}'"
        )));
    }
    Ok(())
}
