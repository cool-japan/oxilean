//! Port of Lean's `environment::add_quot` (`src/kernel/quot.cpp:47-108`): [`add_quot_lean`](crate::env::quot_lean::add_quot_lean).
//!
//! Lean's kernel makes the four quotient primitives itself; it takes none of
//! them from its input. [`quot_constants`](crate::env::quot_lean::quot_constants) builds them exactly as `quot.cpp`
//! does — the same local context, binder names (`α`, `r`, `a`, `β`, `f`, `b`,
//! `q`, the explicit `mk`), binder infos and arrows (`mk_arrow` names its
//! binder `a`, `src/kernel/expr.cpp:168-170`) — after `check_eq_type`
//! (`:19-45`). The legacy builder (`Environment::add_quot`, `env/quot.rs`) is
//! unchanged and serves the builtin environment until the flip (plan D8).

use crate::declaration::{ConstantInfo, ConstantVal, QuotKind, QuotVal};
use crate::env::{Checked, KernelEnv, KernelEnvMut};
use crate::inductive::lean::local_ctx::{LocalCtx, NameGenerator};
use crate::inductive::lean::terms::eqv;
use crate::{BinderInfo, Expr, KernelError, Level, Name, Node};

/// Lean `mk_arrow(t, e)` (`src/kernel/expr.cpp:168-170`): a non-dependent
/// `Pi` whose binder is named `a`.
fn mk_arrow(t: &Expr, e: &Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(t.clone()),
        Node::new(e.clone()),
    )
}

/// Lean `mk_Prop()`.
fn mk_prop() -> Expr {
    Expr::Sort(Level::zero())
}

/// `mk_app(f, args)`.
fn app(f: Expr, args: &[&Expr]) -> Expr {
    args.iter().fold(f, |acc, a| {
        Expr::App(Node::new(acc), Node::new((*a).clone()))
    })
}

/// A failure of `quot.cpp`, a Lean `exception` with its message.
fn quot_err(msg: &str) -> KernelError {
    KernelError::Other(msg.to_string())
}

/// `lctx.mk_pi(fvars, e)`.
fn pi(lctx: &LocalCtx, fvars: &[Expr], e: &Expr) -> Result<Expr, KernelError> {
    lctx.mk_pi(fvars, e).map_err(KernelError::Other)
}

/// Lean `check_eq_type` (`src/kernel/quot.cpp:19-45`): `Eq` and `Eq.refl`
/// have the types `add_quot` relies on (compared by `==`, i.e. up to binder
/// names and infos).
fn check_eq_type(env: &dyn KernelEnv) -> Result<(), KernelError> {
    let eq_name = Name::str("Eq");
    let eq_info = env
        .find(&eq_name)
        .ok_or_else(|| crate::env::unknown_constant(env, &eq_name))?;
    let Some(eq_val) = eq_info.to_inductive_val() else {
        return Err(quot_err(
            "failed to initialize quot module, environment does not have 'Eq' type",
        ));
    };
    if eq_info.level_params().len() != 1 {
        return Err(quot_err(
            "failed to initialize quot module, unexpected number of universe params at 'Eq' type",
        ));
    }
    if eq_val.ctors.len() != 1 {
        return Err(quot_err(
            "failed to initialize quot module, unexpected number of constructors for 'Eq' type",
        ));
    }
    let mut lctx = LocalCtx::new();
    let mut g = NameGenerator::new();
    {
        let u = Level::param(eq_info.level_params()[0].clone());
        let alpha = lctx.mk_local_decl(&mut g, Name::str("α"), Expr::Sort(u), BinderInfo::Implicit);
        let body = mk_arrow(&alpha, &mk_arrow(&alpha, &mk_prop()));
        let expected_eq_type = pi(&lctx, std::slice::from_ref(&alpha), &body)?;
        if !eqv(&expected_eq_type, eq_info.ty()) {
            return Err(quot_err(
                "failed to initialize quot module, 'Eq' has an expected type",
            ));
        }
    }
    {
        let refl_name = &eq_val.ctors[0];
        let eq_refl_info = env
            .find(refl_name)
            .ok_or_else(|| crate::env::unknown_constant(env, refl_name))?;
        let refl_lp = eq_refl_info
            .level_params()
            .first()
            .cloned()
            .ok_or_else(|| {
                quot_err(
                    "failed to initialize quot module, unexpected type for 'Eq' type constructor",
                )
            })?;
        let u = Level::param(refl_lp);
        let alpha = lctx.mk_local_decl(
            &mut g,
            Name::str("α"),
            Expr::Sort(u.clone()),
            BinderInfo::Implicit,
        );
        let a = lctx.mk_local_decl(&mut g, Name::str("a"), alpha.clone(), BinderInfo::Default);
        let body = app(Expr::Const(eq_name.clone(), vec![u]), &[&alpha, &a, &a]);
        let expected = pi(&lctx, &[alpha, a], &body)?;
        if !eqv(eq_refl_info.ty(), &expected) {
            return Err(quot_err(
                "failed to initialize quot module, unexpected type for 'Eq' type constructor",
            ));
        }
    }
    Ok(())
}

/// The four quotient primitives of Lean's `add_quot` (`quot.cpp:47-107`),
/// checked against `env`: `Quot`, `Quot.mk`, `Quot.lift`, `Quot.ind`, in
/// this order. Empty when `env` has them already (Lean returns the
/// environment unchanged).
///
/// # Errors
/// `check_eq_type` fails, a name is declared already, or the budget is spent
/// ([`crate::fuel::is_spent`]).
pub fn quot_constants(env: &dyn KernelEnv) -> Result<Checked, KernelError> {
    if env.quot_initialized() {
        return Ok(Checked::new(Vec::new()));
    }
    check_eq_type(env)?;
    let quot = Name::str("Quot");
    let quot_mk = Name::mk_str(quot.clone(), "mk");
    let quot_lift = Name::mk_str(quot.clone(), "lift");
    let quot_ind = Name::mk_str(quot.clone(), "ind");
    // The `add_core` calls overwrite in Lean, so a name already taken is refused first.
    for n in [&quot, &quot_mk, &quot_lift, &quot_ind] {
        if env.find(n).is_some() {
            return Err(KernelError::Other(format!("already declared '{n}'")));
        }
    }
    let mut out = Vec::with_capacity(4);
    let u_name = Name::str("u");
    let mut lctx = LocalCtx::new();
    let mut g = NameGenerator::new();
    let u = Level::param(u_name.clone());
    let sort_u = Expr::Sort(u.clone());
    let alpha = lctx.mk_local_decl(&mut g, Name::str("α"), sort_u.clone(), BinderInfo::Implicit);
    let r_ty = mk_arrow(&alpha, &mk_arrow(&alpha, &mk_prop()));
    let r = lctx.mk_local_decl(&mut g, Name::str("r"), r_ty, BinderInfo::Default);
    // constant {u} quot {α : Sort u} (r : α → α → Prop) : Sort u
    out.push(quot_val(
        &quot,
        vec![u_name.clone()],
        pi(&lctx, &[alpha.clone(), r.clone()], &sort_u)?,
        QuotKind::Type,
    ));
    let quot_c = Expr::Const(quot.clone(), vec![u.clone()]);
    let quot_r = app(quot_c.clone(), &[&alpha, &r]);
    let a = lctx.mk_local_decl(&mut g, Name::str("a"), alpha.clone(), BinderInfo::Default);
    // constant {u} quot.mk {α : Sort u} (r : α → α → Prop) (a : α) : @quot.{u} α r
    out.push(quot_val(
        &quot_mk,
        vec![u_name.clone()],
        pi(&lctx, &[alpha, r, a], &quot_r)?,
        QuotKind::Mk,
    ));
    // make r implicit
    lctx = LocalCtx::new();
    let alpha = lctx.mk_local_decl(&mut g, Name::str("α"), sort_u, BinderInfo::Implicit);
    let r_ty = mk_arrow(&alpha, &mk_arrow(&alpha, &mk_prop()));
    let r = lctx.mk_local_decl(&mut g, Name::str("r"), r_ty, BinderInfo::Implicit);
    let quot_r = app(quot_c, &[&alpha, &r]);
    let a = lctx.mk_local_decl(&mut g, Name::str("a"), alpha.clone(), BinderInfo::Default);
    let v_name = Name::str("v");
    let v = Level::param(v_name.clone());
    let sort_v = Expr::Sort(v.clone());
    let beta = lctx.mk_local_decl(&mut g, Name::str("β"), sort_v, BinderInfo::Implicit);
    let f = lctx.mk_local_decl(
        &mut g,
        Name::str("f"),
        mk_arrow(&alpha, &beta),
        BinderInfo::Default,
    );
    let b = lctx.mk_local_decl(&mut g, Name::str("b"), alpha.clone(), BinderInfo::Default);
    let r_a_b = app(r.clone(), &[&a, &b]);
    // f a = f b
    let f_a = app(f.clone(), &[&a]);
    let f_b = app(f.clone(), &[&b]);
    let f_a_eq_f_b = app(Expr::Const(Name::str("Eq"), vec![v]), &[&beta, &f_a, &f_b]);
    // (∀ a b : α, r a b → f a = f b)
    let sanity = pi(&lctx, &[a.clone(), b], &mk_arrow(&r_a_b, &f_a_eq_f_b))?;
    // constant {u v} quot.lift {α : Sort u} {r : α → α → Prop} {β : Sort v} (f : α → β)
    //                         : (∀ a b : α, r a b → f a = f b) →  @quot.{u} α r → β
    let lift_body = mk_arrow(&sanity, &mk_arrow(&quot_r, &beta));
    out.push(quot_val(
        &quot_lift,
        vec![u_name.clone(), v_name],
        pi(&lctx, &[alpha.clone(), r.clone(), beta, f], &lift_body)?,
        QuotKind::Lift,
    ));
    // {β : @quot.{u} α r → Prop}
    let beta = lctx.mk_local_decl(
        &mut g,
        Name::str("β"),
        mk_arrow(&quot_r, &mk_prop()),
        BinderInfo::Implicit,
    );
    let quot_mk_a = app(Expr::Const(quot_mk.clone(), vec![u]), &[&alpha, &r, &a]);
    let all_quot = pi(
        &lctx,
        std::slice::from_ref(&a),
        &app(beta.clone(), &[&quot_mk_a]),
    )?;
    let q = lctx.mk_local_decl(&mut g, Name::str("q"), quot_r, BinderInfo::Default);
    let beta_q = app(beta.clone(), &[&q]);
    // constant {u} quot.ind {α : Sort u} {r : α → α → Prop} {β : @quot.{u} α r → Prop}
    //                : (∀ a : α, β (@quot.mk.{u} α r a)) → ∀ q : @quot.{u} α r, β q
    let ind_body = Expr::Pi(
        BinderInfo::Default,
        Name::str("mk"),
        Node::new(all_quot),
        Node::new(pi(&lctx, std::slice::from_ref(&q), &beta_q)?),
    );
    out.push(quot_val(
        &quot_ind,
        vec![u_name],
        pi(&lctx, &[alpha, r, beta], &ind_body)?,
        QuotKind::Ind,
    ));
    crate::env::refuse_if_unfinished(env)?;
    Ok(Checked::new(out))
}

fn quot_val(name: &Name, level_params: Vec<Name>, ty: Expr, kind: QuotKind) -> ConstantInfo {
    ConstantInfo::Quotient(QuotVal {
        common: ConstantVal {
            name: name.clone(),
            level_params,
            ty,
        },
        kind,
    })
}

/// Lean `environment::add_quot` (`src/kernel/quot.cpp:47-108`): add the four
/// quotient primitives to `env` and mark it quotient-initialized; nothing
/// when it is already.
///
/// # Errors
/// As [`quot_constants`]; or `env` refuses the constants.
pub fn add_quot_lean<E: KernelEnvMut>(env: &mut E) -> Result<(), KernelError> {
    if env.quot_initialized() {
        return Ok(());
    }
    let checked = quot_constants(&*env)?;
    env.add_checked(checked)
        .map_err(|e| KernelError::Other(format!("add_quot: {e:?}")))?;
    env.mark_quot_initialized();
    Ok(())
}
