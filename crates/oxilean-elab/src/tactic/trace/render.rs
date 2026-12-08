//! Goals printed the way Lean's infoview prints them.
//!
//! - Hypotheses keep their order. A name that ends in `✝` is inaccessible (a hypothesis the user
//!   did not name: `intros`, `cases h` without names, an `_` pattern); a hypothesis shadowed by a
//!   later one of the same name is shown inaccessible too. Inaccessible names with the same base
//!   are numbered from the last one backwards, as Lean does: `a✝¹ a✝`.
//! - Consecutive hypotheses with the same printed type share a line: `p q r : Prop`.
//! - Free variables print as the names of the hypotheses they stand for; bound variables print
//!   as their binder names; constants with a notation print through it, with Lean's
//!   parentheses ([`super::pp`], on the notation table of the core syntax).

use super::types::{GoalKey, GoalOrigin, GoalView, HypView};
use crate::tactic::Goal;
use oxilean_kernel::{Environment, Expr, FVarId, Literal, Name};
use std::collections::HashMap;

/// The marker of an inaccessible name.
pub const INACCESSIBLE: char = '\u{271D}';

const SUPERSCRIPTS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

/// `name` made inaccessible (`h` → `h✝`); an inaccessible name stays as it is.
pub fn inaccessible(name: &str) -> String {
    if name.ends_with(INACCESSIBLE) {
        name.to_string()
    } else {
        format!("{name}{INACCESSIBLE}")
    }
}

/// Whether `name` is inaccessible.
pub fn is_inaccessible(name: &str) -> bool {
    name.ends_with(INACCESSIBLE)
}

fn superscript(n: usize) -> String {
    n.to_string()
        .chars()
        .map(|c| c.to_digit(10).map_or(c, |d| SUPERSCRIPTS[d as usize]))
        .collect()
}

/// The display names of hypotheses named `names` (in order): inaccessible and shadowed names
/// get `✝`, numbered from the last one backwards per base name.
pub fn display_names(names: &[String]) -> Vec<String> {
    let bases: Vec<&str> = names
        .iter()
        .map(|n| n.trim_end_matches(INACCESSIBLE))
        .collect();
    let hidden: Vec<bool> = names
        .iter()
        .enumerate()
        .map(|(i, n)| is_inaccessible(n) || names[i + 1..].iter().any(|later| later == n))
        .collect();
    let mut seen_later: HashMap<&str, usize> = HashMap::new();
    let mut out = vec![String::new(); names.len()];
    for i in (0..names.len()).rev() {
        if hidden[i] {
            let count = seen_later.entry(bases[i]).or_insert(0);
            out[i] = if *count == 0 {
                format!("{}{INACCESSIBLE}", bases[i])
            } else {
                format!("{}{INACCESSIBLE}{}", bases[i], superscript(*count))
            };
            *count += 1;
        } else {
            out[i] = names[i].clone();
        }
    }
    out
}

/// The free-variable names of `goal` for printing: every recorded free variable by its display
/// name (a shadowed one as `name✝`).
fn fvar_display_names(goal: &Goal, display: &[String]) -> HashMap<FVarId, String> {
    let mut map = HashMap::new();
    // The visible hypotheses first: the latest free variable of each name is the hypothesis
    // with that name, shown under its display name.
    for (i, shown) in display.iter().enumerate().take(goal.hypotheses.len()) {
        if let Some(fvar) = hyp_fvar(goal, i) {
            map.insert(fvar, shown.clone());
        }
    }
    // Free variables of hypotheses that are gone (cleared, or replaced by `cases`): by name,
    // made inaccessible.
    for (name, fvar) in &goal.fvars {
        map.entry(*fvar)
            .or_insert_with(|| inaccessible(&name.to_string()));
    }
    map
}

/// The free variable of hypothesis `i`: the `k`-th entry of its name in [`Goal::fvars`] when it
/// is the `k`-th hypothesis of that name, counted from the end.
pub fn hyp_fvar(goal: &Goal, i: usize) -> Option<FVarId> {
    let name = &goal.hypotheses.get(i)?.0;
    let later_same = goal.hypotheses[i + 1..]
        .iter()
        .filter(|(n, _)| n == name)
        .count();
    goal.fvars
        .iter()
        .rev()
        .filter(|(n, _)| n == name)
        .nth(later_same)
        .map(|(_, f)| *f)
}

/// Prints `expr` with the free-variable names of `names` ([`super::pp`]).
pub fn print_expr(env: &Environment, expr: &Expr, names: &HashMap<FVarId, String>) -> String {
    super::pp::Printer::new(env, names.clone()).print(expr)
}

/// `expr` printed in the context of `goal` (its free variables as the goal's hypothesis names).
pub fn print_in_goal(env: &Environment, goal: &Goal, expr: &Expr) -> String {
    let names: Vec<String> = goal.hypotheses.iter().map(|(n, _)| n.to_string()).collect();
    let display = display_names(&names);
    let map = fvar_display_names(goal, &display);
    print_expr(env, expr, &map)
}

/// A placeholder key for a goal that has none (a goal printed outside a trace).
fn placeholder_key() -> GoalKey {
    GoalKey {
        decl: String::new(),
        step: Vec::new(),
        run: 0,
        index: 0,
        origin: GoalOrigin::Block,
    }
}

/// The case tag of a goal as Lean shows it (`case inl` → `inl`).
pub fn user_name(goal: &Goal) -> Option<String> {
    let tag = goal.tag.as_deref()?;
    let tag = tag.strip_prefix("case ").unwrap_or(tag).trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

/// Renders `goal`.
pub fn render_goal(env: &Environment, goal: &Goal) -> GoalView {
    let names: Vec<String> = goal.hypotheses.iter().map(|(n, _)| n.to_string()).collect();
    let display = display_names(&names);
    let fvar_names = fvar_display_names(goal, &display);
    let mut hyps: Vec<HypView> = Vec::new();
    for (i, (name, ty)) in goal.hypotheses.iter().enumerate() {
        let value = goal
            .local_ctx
            .iter()
            .rev()
            .find(|(n, _, _)| n == name)
            .and_then(|(_, _, v)| v.as_ref())
            .map(|v| print_expr(env, v, &fvar_names));
        let ty = print_expr(env, ty, &fvar_names);
        match hyps.last_mut() {
            Some(last) if last.value.is_none() && value.is_none() && last.ty == ty => {
                last.names.push(display[i].clone());
            }
            _ => hyps.push(HypView {
                names: vec![display[i].clone()],
                ty,
                value,
            }),
        }
    }
    let target = print_expr(env, &goal.target, &fvar_names);
    let user_name = user_name(goal);
    let mut pretty = String::new();
    if let Some(tag) = &user_name {
        pretty.push_str("case ");
        pretty.push_str(tag);
        pretty.push('\n');
    }
    for h in &hyps {
        pretty.push_str(&h.names.join(" "));
        pretty.push_str(" : ");
        pretty.push_str(&h.ty);
        if let Some(v) = &h.value {
            pretty.push_str(" := ");
            pretty.push_str(v);
        }
        pretty.push('\n');
    }
    pretty.push_str("⊢ ");
    pretty.push_str(&target);
    let local_fvars: Vec<FVarId> = goal.fvars.iter().map(|(_, f)| *f).collect();
    GoalView {
        key: goal.key.clone().unwrap_or_else(placeholder_key),
        parent: goal.parent.clone(),
        user_name,
        hyp_names: display,
        hyps,
        hyp_types: goal.hypotheses.iter().map(|(_, t)| t.clone()).collect(),
        hyp_fvars: (0..goal.hypotheses.len())
            .map(|i| hyp_fvar(goal, i))
            .collect(),
        // Lean lays a target out in 120 columns (`format.width`), breaking after operators;
        // OxiLean's printer has no layout, so a target longer than a line is not compared.
        printers_agree: printers_agree(&goal.target, &local_fvars)
            && target.chars().count() + 2 <= LEAN_FORMAT_WIDTH,
        target,
        target_expr: goal.target.clone(),
        pretty,
    }
}

/// Lean's `format.width` (the column at which its goal printer breaks lines).
pub const LEAN_FORMAT_WIDTH: usize = 120;

/// Whether OxiLean's printer ([`super::pp`]) spells `target` as Lean does, by construction: the
/// target is built only from
/// - local names (free variables of the goal; not metavariables, which Lean numbers its own way),
/// - constants of the root namespace (`True`, `Nat`; a namespaced constant may print shorter in
///   Lean under an open namespace), `Prop` and `Type`, natural-number literals,
/// - applications of a local (`R a b`) and of a constant with an operator notation (`∧`, `∨`, `↔`,
///   `¬`, `=`, `≠`, `+`, …) to such terms,
/// - `→`, `∀` (dependent, with binder types) and `∃` over such terms.
///
/// Anything else (namespaced constants and field notation, `fun`, `let`, projections,
/// metavariables, unfolded definitions) may print differently and is not compared as text.
pub fn printers_agree(target: &Expr, locals: &[FVarId]) -> bool {
    fn go(e: &Expr, locals: &mut Vec<FVarId>, next: &mut u64) -> bool {
        match e {
            Expr::FVar(f) => locals.contains(f),
            Expr::Const(n, _) => !n.to_string().contains('.'),
            Expr::Sort(l) => {
                l.is_zero() || *l == oxilean_kernel::Level::succ(oxilean_kernel::Level::zero())
            }
            Expr::Lit(Literal::Nat(_)) => true,
            Expr::Pi(_, _, dom, body) => {
                go(dom, locals, next) && {
                    let f = open(next);
                    locals.push(f);
                    go(
                        &oxilean_kernel::instantiate(body, &Expr::FVar(f)),
                        locals,
                        next,
                    )
                }
            }
            Expr::App(..) => {
                let (head, args) = spine(e);
                match head {
                    Expr::FVar(f) if locals.contains(f) => args.iter().all(|a| go(a, locals, next)),
                    Expr::Const(n, _) if n.to_string() == "Exists" => match args.last() {
                        Some(Expr::Lam(_, _, dom, body)) => {
                            go(dom, locals, next) && {
                                let f = open(next);
                                locals.push(f);
                                go(
                                    &oxilean_kernel::instantiate(body, &Expr::FVar(f)),
                                    locals,
                                    next,
                                )
                            }
                        }
                        _ => false,
                    },
                    Expr::Const(n, _) if super::pp::has_operator(&n.to_string()) => {
                        args.iter().all(|a| go(a, locals, next))
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
    fn open(next: &mut u64) -> FVarId {
        *next += 1;
        FVarId(u64::MAX / 8 + *next)
    }
    let mut scope = locals.to_vec();
    let mut next = 0;
    go(target, &mut scope, &mut next)
}

fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f.as_ref();
    }
    args.reverse();
    (cur, args)
}
