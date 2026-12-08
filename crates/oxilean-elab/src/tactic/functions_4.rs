//! Helpers of the tactic dispatcher [`super::functions_2::eval_tactic_leaf`]: proof search for
//! `auto`, rewriting and substitution in expressions, and numeric evaluation of goals.

use oxilean_kernel::Node;
use oxilean_kernel::{Expr, Literal, Name};

use super::eval_entry::eval_tactic;
use super::functions::*;
use super::functions_3::{
    is_const_named, try_close_numeric, try_linarith_with_hyps, try_ring_norm,
};
use super::types::{NumCmp, TacticError, TacticState, TypeShape};

/// Depth-limited proof search (for `auto` tactic).
pub(super) fn auto_search(
    state: &TacticState,
    depth: usize,
    env: &oxilean_kernel::Environment,
) -> TacticResult {
    if state.is_complete() {
        return Ok(state.clone());
    }
    if let Ok(s) = tactic_trivial(state) {
        return Ok(s);
    }
    if let Ok(s) = tactic_refl(state) {
        return Ok(s);
    }
    if let Ok(s) = tactic_assumption(state) {
        return Ok(s);
    }
    if let Ok(s) = try_close_numeric(state) {
        return Ok(s);
    }
    if depth == 0 {
        return Err(TacticError::TypeMismatch(
            "auto: depth limit reached".to_string(),
        ));
    }
    if let Ok(s) = eval_tactic(state, "contradiction", env) {
        return Ok(s);
    }
    if let Ok(s) = try_ring_norm(state) {
        return Ok(s);
    }
    if let Ok(s) = try_linarith_with_hyps(state) {
        return Ok(s);
    }
    let goal = get_focused_goal(state)?.clone();
    if matches!(&goal.target, Expr::Pi(_, _, _, _)) {
        if let Ok(after_intro) = tactic_intro(state, Name::str("h_auto")) {
            if let Ok(s) = auto_search(&after_intro, depth - 1, env) {
                return Ok(s);
            }
        }
    }
    match analyze_type(&goal.target) {
        TypeShape::And(_, _) | TypeShape::Iff(_, _) | TypeShape::Prod(_, _) => {
            if let Ok(after_ctor) = tactic_constructor(state) {
                if let Ok(s) = auto_search_all_goals(&after_ctor, depth - 1, env) {
                    return Ok(s);
                }
            }
        }
        TypeShape::Or(_, _) => {
            if let Ok(after_l) = tactic_left(state) {
                if let Ok(s) = auto_search(&after_l, depth - 1, env) {
                    return Ok(s);
                }
            }
            if let Ok(after_r) = tactic_right(state) {
                if let Ok(s) = auto_search(&after_r, depth - 1, env) {
                    return Ok(s);
                }
            }
        }
        TypeShape::False => {
            return replace_focused(state, vec![]);
        }
        _ => {}
    }
    let hyps = goal.hypotheses.clone();
    for (_, hyp_ty) in &hyps {
        if let Ok(after_apply) = tactic_apply(state, hyp_ty.clone()) {
            if let Ok(s) = auto_search_all_goals(&after_apply, depth - 1, env) {
                return Ok(s);
            }
        }
    }
    if depth >= 2 {
        for (hyp_name, _) in &hyps {
            if let Ok(after_cases) = tactic_cases(state, hyp_name) {
                if let Ok(s) = auto_search_all_goals(&after_cases, depth - 1, env) {
                    return Ok(s);
                }
            }
        }
    }
    Err(TacticError::TypeMismatch(
        "auto: failed to find proof".to_string(),
    ))
}
/// Apply auto_search to every open goal in sequence.
pub(super) fn auto_search_all_goals(
    state: &TacticState,
    depth: usize,
    env: &oxilean_kernel::Environment,
) -> TacticResult {
    let mut current = state.clone();
    let num_goals = current.num_goals();
    for _ in 0..num_goals {
        if current.is_complete() {
            break;
        }
        current = auto_search(&current, depth, env)?;
    }
    Ok(current)
}
/// Rewrite all occurrences of `from` in `expr` with `to`.
pub(super) fn rewrite_in_expr(expr: &Expr, from: &Expr, to: &Expr) -> Expr {
    if expr == from {
        return to.clone();
    }
    match expr {
        Expr::App(f, a) => Expr::App(
            Node::new(rewrite_in_expr(f, from, to)),
            Node::new(rewrite_in_expr(a, from, to)),
        ),
        Expr::Lam(bi, n, ty, body) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(rewrite_in_expr(ty, from, to)),
            Node::new(rewrite_in_expr(body, from, to)),
        ),
        Expr::Pi(bi, n, ty, body) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(rewrite_in_expr(ty, from, to)),
            Node::new(rewrite_in_expr(body, from, to)),
        ),
        Expr::Let(n, ty, val, body) => Expr::Let(
            n.clone(),
            Node::new(rewrite_in_expr(ty, from, to)),
            Node::new(rewrite_in_expr(val, from, to)),
            Node::new(rewrite_in_expr(body, from, to)),
        ),
        _ => expr.clone(),
    }
}
/// Extract the two sides from an `Iff A B` expression.
pub(super) fn extract_iff_sides(expr: &Expr) -> Option<(Expr, Expr)> {
    if let Expr::App(f, b) = expr {
        if let Expr::App(iff, a) = f.as_ref() {
            if is_const_named(iff, "Iff") {
                return Some(((**a).clone(), (**b).clone()));
            }
        }
    }
    None
}
/// Extract the lhs and rhs from an equality expression `Eq _ lhs rhs`.
///
/// If `forward` is true, returns `(lhs, rhs)`; otherwise `(rhs, lhs)`.
pub(super) fn extract_eq_sides(expr: &Expr, forward: bool) -> Option<(Expr, Expr)> {
    if let Expr::App(f1, rhs) = expr {
        if let Expr::App(f2, lhs) = f1.as_ref() {
            if let Expr::App(eq, _ty) = f2.as_ref() {
                if matches!(eq.as_ref(), Expr::Const(n, _) if n == & Name::str("Eq")) {
                    return if forward {
                        Some((lhs.as_ref().clone(), rhs.as_ref().clone()))
                    } else {
                        Some((rhs.as_ref().clone(), lhs.as_ref().clone()))
                    };
                }
            }
        }
    }
    None
}
/// Parse a very simple expression from a string (for tactic arguments).
pub(super) fn parse_simple_expr(s: &str) -> Result<Expr, TacticError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(TacticError::InvalidArg(
            "expected expression, got empty string".to_string(),
        ));
    }
    if let Ok(n) = s.parse::<u64>() {
        return Ok(Expr::Lit(Literal::nat(n)));
    }
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        return Ok(Expr::Lit(Literal::Str(s[1..s.len() - 1].to_string())));
    }
    Ok(Expr::Const(Name::str(s), vec![]))
}
/// Apply beta reduction to `expr`: `(fun x -> body) arg` → `body[arg/x]`.
pub(super) fn beta_reduce(expr: &Expr) -> Expr {
    match expr {
        Expr::App(f, arg) => {
            let f_red = beta_reduce(f);
            let arg_red = beta_reduce(arg);
            if let Expr::Lam(_, _, _, body) = &f_red {
                beta_reduce(&substitute_bvar_0(body, &arg_red))
            } else {
                Expr::App(Node::new(f_red), Node::new(arg_red))
            }
        }
        Expr::Lam(bi, n, ty, body) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(beta_reduce(ty)),
            Node::new(beta_reduce(body)),
        ),
        Expr::Pi(bi, n, ty, body) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(beta_reduce(ty)),
            Node::new(beta_reduce(body)),
        ),
        Expr::Let(n, ty, val, body) => {
            let val_red = beta_reduce(val);
            let body_red = beta_reduce(body);
            Expr::Let(
                n.clone(),
                Node::new(beta_reduce(ty)),
                Node::new(val_red),
                Node::new(body_red),
            )
        }
        _ => expr.clone(),
    }
}
/// Substitute `BVar(0)` with `replacement` in `expr` (shift other BVars down by 1).
pub(super) fn substitute_bvar_0(expr: &Expr, replacement: &Expr) -> Expr {
    subst_bvar(expr, 0, replacement)
}
pub(super) fn subst_bvar(expr: &Expr, depth: u32, replacement: &Expr) -> Expr {
    match expr {
        Expr::BVar(i) => {
            if *i == depth {
                replacement.clone()
            } else if *i > depth {
                Expr::BVar(i - 1)
            } else {
                expr.clone()
            }
        }
        Expr::App(f, a) => Expr::App(
            Node::new(subst_bvar(f, depth, replacement)),
            Node::new(subst_bvar(a, depth, replacement)),
        ),
        Expr::Lam(bi, n, ty, body) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(subst_bvar(ty, depth, replacement)),
            Node::new(subst_bvar(body, depth + 1, replacement)),
        ),
        Expr::Pi(bi, n, ty, body) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(subst_bvar(ty, depth, replacement)),
            Node::new(subst_bvar(body, depth + 1, replacement)),
        ),
        Expr::Let(n, ty, val, body) => Expr::Let(
            n.clone(),
            Node::new(subst_bvar(ty, depth, replacement)),
            Node::new(subst_bvar(val, depth, replacement)),
            Node::new(subst_bvar(body, depth + 1, replacement)),
        ),
        _ => expr.clone(),
    }
}
/// Lift free variables in `expr` by `amount` (for correct substitution under binders).
#[allow(dead_code)]
pub(super) fn lift_bvars(expr: &Expr, amount: u32) -> Expr {
    lift_bvars_above(expr, 0, amount)
}
#[allow(dead_code)]
pub(super) fn lift_bvars_above(expr: &Expr, threshold: u32, amount: u32) -> Expr {
    match expr {
        Expr::BVar(i) => {
            if *i >= threshold {
                Expr::BVar(i + amount)
            } else {
                expr.clone()
            }
        }
        Expr::App(f, a) => Expr::App(
            Node::new(lift_bvars_above(f, threshold, amount)),
            Node::new(lift_bvars_above(a, threshold, amount)),
        ),
        Expr::Lam(bi, n, ty, body) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(lift_bvars_above(ty, threshold, amount)),
            Node::new(lift_bvars_above(body, threshold + 1, amount)),
        ),
        Expr::Pi(bi, n, ty, body) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(lift_bvars_above(ty, threshold, amount)),
            Node::new(lift_bvars_above(body, threshold + 1, amount)),
        ),
        Expr::Let(n, ty, val, body) => Expr::Let(
            n.clone(),
            Node::new(lift_bvars_above(ty, threshold, amount)),
            Node::new(lift_bvars_above(val, threshold, amount)),
            Node::new(lift_bvars_above(body, threshold + 1, amount)),
        ),
        _ => expr.clone(),
    }
}
/// Evaluate a closed Nat arithmetic expression to a concrete `u64`, if possible.
///
/// Handles: `Lit(Nat(n))`, `Nat.succ`, `Nat.add`, `Nat.mul`, `Nat.sub`,
/// `Nat.div`, `Nat.mod`, `HAdd.hAdd` (with type-class wrapper stripped),
/// `HMul.hMul` likewise.
pub(super) fn eval_nat_expr(expr: &Expr) -> Option<u64> {
    match expr {
        Expr::Lit(Literal::Nat(n)) => n.to_u64(),
        Expr::App(f, a) => {
            if let Expr::Const(name, _) = f.as_ref() {
                let s = name.to_string();
                if s == "Nat.succ" {
                    return eval_nat_expr(a).map(|n| n + 1);
                }
            }
            let (head, args) = decompose_app_tactic(expr);
            if let Expr::Const(name, _) = head {
                let s = name.to_string();
                match s.as_str() {
                    "Nat.add" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs + rhs);
                    }
                    "Nat.mul" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs * rhs);
                    }
                    "Nat.sub" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.saturating_sub(rhs));
                    }
                    "Nat.div" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.checked_div(rhs).unwrap_or(0));
                    }
                    "Nat.mod" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return if rhs == 0 { Some(lhs) } else { Some(lhs % rhs) };
                    }
                    "Nat.pow" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        if rhs <= 63 {
                            return Some(lhs.pow(rhs as u32));
                        }
                        return None;
                    }
                    "HAdd.hAdd" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs + rhs);
                    }
                    "HMul.hMul" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs * rhs);
                    }
                    "HSub.hSub" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.saturating_sub(rhs));
                    }
                    "HDiv.hDiv" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.checked_div(rhs).unwrap_or(0));
                    }
                    "HMod.hMod" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return if rhs == 0 { Some(lhs) } else { Some(lhs % rhs) };
                    }
                    "HPow.hPow" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        if rhs <= 63 {
                            return Some(lhs.saturating_pow(rhs as u32));
                        }
                        return None;
                    }
                    "Nat.max" | "Max.max" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.max(rhs));
                    }
                    "Nat.min" | "Min.min" if args.len() >= 2 => {
                        let lhs = eval_nat_expr(args[args.len() - 2])?;
                        let rhs = eval_nat_expr(args[args.len() - 1])?;
                        return Some(lhs.min(rhs));
                    }
                    "Nat.gcd" | "GCD.gcd" if args.len() >= 2 => {
                        let a = eval_nat_expr(args[args.len() - 2])?;
                        let b = eval_nat_expr(args[args.len() - 1])?;
                        return Some(nat_gcd(a, b));
                    }
                    "Nat.lcm" if args.len() >= 2 => {
                        let a = eval_nat_expr(args[args.len() - 2])?;
                        let b = eval_nat_expr(args[args.len() - 1])?;
                        let g = nat_gcd(a, b);
                        return Some(a.checked_div(g).unwrap_or(0).saturating_mul(b));
                    }
                    "Nat.factorial" | "Nat.fact" if !args.is_empty() => {
                        let n = eval_nat_expr(args[args.len() - 1])?;
                        if n > 20 {
                            return None;
                        }
                        return Some((1..=n).product());
                    }
                    "Nat.choose" | "Nat.binomial" if args.len() >= 2 => {
                        let n = eval_nat_expr(args[args.len() - 2])?;
                        let k = eval_nat_expr(args[args.len() - 1])?;
                        if k > n || n > 62 {
                            return None;
                        }
                        let k = k.min(n - k);
                        let mut result: u64 = 1;
                        for i in 0..k {
                            result = result.saturating_mul(n - i) / (i + 1);
                        }
                        return Some(result);
                    }
                    "Nat.sqrt" if !args.is_empty() => {
                        let n = eval_nat_expr(args[args.len() - 1])?;
                        return Some((n as f64).sqrt() as u64);
                    }
                    "Nat.succ_pred" if !args.is_empty() => {
                        return eval_nat_expr(args[args.len() - 1]);
                    }
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}
/// Euclidean GCD for u64.
pub(super) fn nat_gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}
/// Trial-division primality test for small concrete `n`.
/// Returns `true` iff `n` is prime.
pub(super) fn is_prime(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    if n == 2 {
        return true;
    }
    if n.is_multiple_of(2) {
        return false;
    }
    let mut i = 3u64;
    while i * i <= n {
        if n.is_multiple_of(i) {
            return false;
        }
        i += 2;
    }
    true
}
/// Decompose an application spine into `(head, [arg0, arg1, …, argN])`.
pub(super) fn decompose_app_tactic(expr: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = expr;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f;
    }
    args.reverse();
    (cur, args)
}
/// Try to parse the goal as a numeric comparison `lhs OP rhs` where both sides
/// can be evaluated to concrete `u64`s.  Returns `Some((lhs_val, cmp, rhs_val))`
/// on success.
///
/// Recognised forms (after spine decomposition):
/// - `Eq _ lhs rhs`           → Eq
/// - `Not (Eq _ lhs rhs)`     → Ne
/// - `Nat.lt lhs rhs`         → Lt  (also `LT.lt _ inst lhs rhs`)
/// - `Nat.le lhs rhs`         → Le  (also `LE.le _ inst lhs rhs`)
/// - `GT.gt _ inst lhs rhs`   → Gt
/// - `GE.ge _ inst lhs rhs`   → Ge
pub(super) fn parse_numeric_comparison(target: &Expr) -> Option<(u64, NumCmp, u64)> {
    let try_binary = |args: &Vec<&Expr>| -> Option<(u64, u64)> {
        if args.len() < 2 {
            return None;
        }
        let lhs = eval_nat_expr(args[args.len() - 2])?;
        let rhs = eval_nat_expr(args[args.len() - 1])?;
        Some((lhs, rhs))
    };
    if let Expr::App(f, inner) = target {
        if let Expr::Const(n, _) = f.as_ref() {
            if n.to_string() == "Not" {
                let (h, a) = decompose_app_tactic(inner);
                if let Expr::Const(hn, _) = h {
                    if hn.to_string() == "Eq" {
                        if let Some((lhs, rhs)) = try_binary(&a) {
                            return Some((lhs, NumCmp::Ne, rhs));
                        }
                    }
                }
            }
        }
    }
    let (head, args) = decompose_app_tactic(target);
    let head_name = if let Expr::Const(n, _) = head {
        n.to_string()
    } else {
        return None;
    };
    match head_name.as_str() {
        "Eq" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Eq, rhs))
        }
        "Ne" | "Nat.ne" | "BEq.ne" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Ne, rhs))
        }
        "Nat.lt" | "LT.lt" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Lt, rhs))
        }
        "Nat.le" | "LE.le" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Le, rhs))
        }
        "Nat.gt" | "GT.gt" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Gt, rhs))
        }
        "Nat.ge" | "GE.ge" => {
            let (lhs, rhs) = try_binary(&args)?;
            Some((lhs, NumCmp::Ge, rhs))
        }
        _ => None,
    }
}
