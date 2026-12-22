//! The port of Lean 4.37's inductive construction (`src/kernel/inductive.cpp`):
//! `environment::add_inductive` (`inductive.cpp:1223-1340`) with the nested elimination
//! (decision G11.c of wave E1).
//!
//! [`add_inductive`](fn@crate::inductive::lean::add_inductive) takes Lean's `inductive_decl` (universe parameters, the
//! number of parameters, the types with their constructors, the unsafe flag)
//! and returns the constants Lean's kernel adds for it, checked against the
//! environment: the types, the constructors, and the recursors it constructs.
//! Nothing is taken from outside for a recursor; a recorded recursor is only
//! ever compared with the one made here (by the replay).

pub mod add_inductive;
pub mod annotations;
pub mod elim_nested;
pub mod local_ctx;
pub mod names;
pub mod terms;

use std::collections::HashMap;

use add_inductive::{
    check_duplicated_univ_params, check_name, check_no_loose_bvars, check_no_metavar_no_fvar,
    check_uniform_ind_occs, ind_err, tc_check, AddInductiveFn,
};
use elim_nested::{check_no_nested_aux, mk_aux_rec_name_map, ElimNestedFn, ElimNestedResult};
use local_ctx::NameGenerator;
use names::mk_rec_name;

use crate::declaration::{ConstantInfo, ConstructorVal, InductiveVal, RecursorRule, RecursorVal};
use crate::env::{Checked, Extending, KernelEnv};
use crate::{Expr, KernelError, Name, TypeChecker};

/// Lean `constructor` (`src/kernel/declaration.h`): a name and a type.
#[derive(Clone, Debug, PartialEq)]
pub struct Constructor {
    /// The constructor's name.
    pub name: Name,
    /// Its type, over the declaration's parameters.
    pub ty: Expr,
}

/// Lean `inductive_type` (`src/kernel/declaration.h`).
#[derive(Clone, Debug, PartialEq)]
pub struct InductiveType {
    /// The type's name.
    pub name: Name,
    /// Its type (parameters, indices, result sort).
    pub ty: Expr,
    /// Its constructors, in order.
    pub ctors: Vec<Constructor>,
}

/// Lean `inductive_decl` (`src/kernel/declaration.h`, `Declaration.inductDecl`).
#[derive(Clone, Debug, PartialEq)]
pub struct InductiveDecl {
    /// The universe parameters.
    pub lparams: Vec<Name>,
    /// The number of parameters (a `Nat` in Lean).
    pub nparams: u64,
    /// The types of the (mutual) block, in order.
    pub types: Vec<InductiveType>,
    /// Whether the block is unsafe.
    pub is_unsafe: bool,
}

impl InductiveDecl {
    /// Lean's replay of an inductive block (`Lean/Replay.lean`, `addInductive`):
    /// the declaration of the types `all` with their constructors, read from
    /// their constants (the `InductiveVal` of the first type gives the
    /// universe parameters, the number of parameters and the unsafe flag).
    ///
    /// # Errors
    /// `types` is empty, or a constructor named by a type is not in `ctors`.
    pub fn from_constants(
        types: &[InductiveVal],
        ctors: &[ConstructorVal],
    ) -> Result<Self, KernelError> {
        let first = types
            .first()
            .ok_or_else(|| ind_err("invalid empty (mutual) inductive datatype declaration"))?;
        let mut out = Vec::with_capacity(types.len());
        for t in types {
            let mut cs = Vec::with_capacity(t.ctors.len());
            for c in &t.ctors {
                let cv = ctors
                    .iter()
                    .find(|cv| &cv.common.name == c)
                    .ok_or_else(|| {
                        ind_err(format!("missing constructor '{c}' of '{}'", t.common.name))
                    })?;
                cs.push(Constructor {
                    name: c.clone(),
                    ty: cv.common.ty.clone(),
                });
            }
            out.push(InductiveType {
                name: t.common.name.clone(),
                ty: t.common.ty.clone(),
                ctors: cs,
            });
        }
        Ok(Self {
            lparams: first.common.level_params.clone(),
            nparams: u64::from(first.num_params),
            types: out,
            is_unsafe: first.is_unsafe,
        })
    }
}

/// Lean `environment::add_inductive` (`src/kernel/inductive.cpp:1223-1340`):
/// check the declaration `decl` against `env` and construct its recursors.
/// The result holds, in Lean's order, the types, their constructors and
/// recursors, and the auxiliary recursors of a nested block (`<main>.rec_<i>`).
///
/// **Limits.** As for [`crate::check::check()`]: nothing is constructed on a
/// spent budget, and a caller that handles several declarations calls
/// [`crate::fuel::set_budget`] before each, also one that sets only a
/// term-depth limit, and [`crate::deadline::set_deadline`] where it uses a
/// deadline. Beyond the budget, a constructor field whose type the
/// reducer could not bring to normal form within its own caps (the length of
/// a chain, the nesting, the size of a literal) is refused when
/// the recursor's shape depends on it ([`crate::fuel::reduction_limit_hit`],
/// or for a literal [`crate::fuel::literal_size_limit_hit`], is then set). Of
/// these Lean's kernel has only bounds on the results of `Nat` operations,
/// wider ones (128 MiB, and an exponent or shift of 32 bits), over which it
/// refuses the declaration. Nothing is constructed over an environment that
/// could not read one of its constants either
/// ([`crate::env::refuse_storage_failure`]).
///
/// # Errors
/// Lean's kernel exception for the declaration, as a [`KernelError`]; or a
/// resource limit, as above.
pub fn add_inductive(env: &dyn KernelEnv, decl: &InductiveDecl) -> Result<Checked, KernelError> {
    // Reject metavariables, free variables, and references to auxiliary declarations.
    for ind_type in &decl.types {
        check_no_metavar_no_fvar(&ind_type.name, &ind_type.ty)?;
        check_no_loose_bvars(&ind_type.ty)?;
        check_no_nested_aux(&ind_type.name, &ind_type.ty)?;
        for cnstr in &ind_type.ctors {
            check_no_metavar_no_fvar(&cnstr.name, &cnstr.ty)?;
            check_no_loose_bvars(&cnstr.ty)?;
            check_no_nested_aux(&cnstr.name, &cnstr.ty)?;
        }
    }
    check_uniform_ind_occs(decl)?;
    let mut res = ElimNestedFn::new(env, decl).run()?;
    let nnested = res.aux2nested.len();
    let aux_env =
        AddInductiveFn::new(env, &res.aux_decl, nnested, NameGenerator::for_inductive())?.run()?;
    if nnested == 0 {
        // `decl` did not contain nested inductive types.
        crate::env::refuse_if_unfinished(env)?;
        return Ok(aux_env.into_checked());
    }
    restore(env, decl, &mut res, &aux_env)
}

/// The nested branch of `add_inductive` (`inductive.cpp:1244-1338`): the
/// constants of `decl` rebuilt from the auxiliary environment, the nested
/// occurrences checked, everything rewritten checked again.
fn restore(
    env: &dyn KernelEnv,
    decl: &InductiveDecl,
    res: &mut ElimNestedResult,
    aux_env: &Extending<'_>,
) -> Result<Checked, KernelError> {
    let all_ind_names: Vec<Name> = decl.types.iter().map(|t| t.name.clone()).collect();
    let (aux_rec_names, aux_rec_name_map) = mk_aux_rec_name_map(aux_env, decl)?;
    let mut new_env = Extending::new(env);
    // The names, to re-check everything later.
    let mut new_rec_names: Vec<Name> = Vec::new();
    let no_map: HashMap<Name, Name> = HashMap::new();
    for ind_type in &decl.types {
        let ind_val = aux_env
            .get_inductive_val(&ind_type.name)
            .cloned()
            .ok_or_else(|| ind_err(format!("unknown constant '{}'", ind_type.name)))?;
        // We just need to "fix" the `all` field.
        let mut fixed = ind_val.clone();
        fixed.all = all_ind_names.clone();
        add_core(&mut new_env, ConstantInfo::Inductive(fixed))?;
        for cnstr_name in &ind_val.ctors {
            let cnstr_val = aux_env
                .get_constructor_val(cnstr_name)
                .cloned()
                .ok_or_else(|| ind_err(format!("unknown constant '{cnstr_name}'")))?;
            let new_type = res.restore_nested(&cnstr_val.common.ty, aux_env, &no_map)?;
            let mut restored = cnstr_val;
            restored.common.ty = new_type;
            add_core(&mut new_env, ConstantInfo::Constructor(restored))?;
        }
        process_rec(
            res,
            aux_env,
            &mut new_env,
            &aux_rec_name_map,
            &all_ind_names,
            &mk_rec_name(&ind_type.name),
            &mut new_rec_names,
        )?;
    }
    for aux_rec in &aux_rec_names {
        process_rec(
            res,
            aux_env,
            &mut new_env,
            &aux_rec_name_map,
            &all_ind_names,
            aux_rec,
            &mut new_rec_names,
        )?;
    }
    // Type check the nested inductive applications `I Ds` that were replaced
    // by auxiliary types, under the parameters, in `new_env`.
    {
        let mut tc = res.params_lctx.tc(&new_env);
        for (aux, nested) in &res.aux2nested {
            tc_check(&mut tc, nested, &decl.lparams, decl.is_unsafe, aux)?;
        }
    }
    // Re-check everything `restore_nested` rewrote: the constructor types,
    // and the recursor types and computation rules.
    {
        let mut tc = TypeChecker::new(&new_env);
        for ind_type in &decl.types {
            for cnstr in &ind_type.ctors {
                let ty = new_env
                    .get_type(&cnstr.name)
                    .cloned()
                    .ok_or_else(|| ind_err(format!("unknown constant '{}'", cnstr.name)))?;
                tc_check(&mut tc, &ty, &decl.lparams, decl.is_unsafe, &cnstr.name)?;
            }
        }
        for rec_name in &new_rec_names {
            let rec = new_env
                .get_recursor_val(rec_name)
                .cloned()
                .ok_or_else(|| ind_err(format!("unknown constant '{rec_name}'")))?;
            let lps = &rec.common.level_params;
            tc_check(&mut tc, &rec.common.ty, lps, decl.is_unsafe, rec_name)?;
            for rule in &rec.rules {
                tc_check(&mut tc, &rule.rhs, lps, decl.is_unsafe, rec_name)?;
            }
        }
    }
    crate::env::refuse_if_unfinished(env)?;
    Ok(new_env.into_checked())
}

/// `new_env.check_name(n); new_env.add_core(ci)`.
fn add_core(new_env: &mut Extending<'_>, ci: ConstantInfo) -> Result<(), KernelError> {
    let name = ci.name().clone();
    check_name(new_env, &name)?;
    new_env
        .add_core(ci)
        .map_err(|_| ind_err(format!("already declared '{name}'")))
}

/// Lean's `process_rec` (`inductive.cpp:1254-1279`): the recursor
/// `rec_name` of the auxiliary environment, restored and renamed.
fn process_rec(
    res: &mut ElimNestedResult,
    aux_env: &Extending<'_>,
    new_env: &mut Extending<'_>,
    aux_rec_name_map: &HashMap<Name, Name>,
    all_ind_names: &[Name],
    rec_name: &Name,
    new_rec_names: &mut Vec<Name>,
) -> Result<(), KernelError> {
    let new_rec_name = aux_rec_name_map
        .get(rec_name)
        .cloned()
        .unwrap_or_else(|| rec_name.clone());
    let rec_val = aux_env
        .get_recursor_val(rec_name)
        .cloned()
        .ok_or_else(|| ind_err(format!("unknown constant '{rec_name}'")))?;
    let new_rec_type = res.restore_nested(&rec_val.common.ty, aux_env, aux_rec_name_map)?;
    let mut new_rules = Vec::with_capacity(rec_val.rules.len());
    for rule in &rec_val.rules {
        let new_rhs = res.restore_nested(&rule.rhs, aux_env, aux_rec_name_map)?;
        let new_cnstr_name = if &new_rec_name != rec_name {
            // We need to fix the constructor name.
            res.restore_constructor_name(aux_env, &rule.ctor)?
        } else {
            rule.ctor.clone()
        };
        new_rules.push(RecursorRule {
            ctor: new_cnstr_name,
            nfields: rule.nfields,
            rhs: new_rhs,
        });
    }
    let mut common = rec_val.common.clone();
    common.name = new_rec_name.clone();
    common.ty = new_rec_type;
    let val = RecursorVal {
        common,
        all: all_ind_names.to_vec(),
        num_params: rec_val.num_params,
        num_indices: rec_val.num_indices,
        num_motives: rec_val.num_motives,
        num_minors: rec_val.num_minors,
        rules: new_rules,
        k: rec_val.k,
        is_unsafe: rec_val.is_unsafe,
    };
    add_core(new_env, ConstantInfo::Recursor(val))?;
    new_rec_names.push(new_rec_name);
    Ok(())
}
