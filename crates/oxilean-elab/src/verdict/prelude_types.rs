//! The prelude oracle (section 2.7 of the design, widened by R4-S1 of round 3): every constant
//! of the environment a user's file is elaborated in states what real Lean's constant of the
//! same name states. A constant whose statement is not Lean's lets OxiLean accept what Lean
//! rejects (`theorem bad : False := Classical.choice True` was "checked" while the builtin
//! `Classical.choice` took a proposition), and "checked" is the one status that must never be
//! false. Two gates:
//!
//! 1. Every constant of the prelude has a type the kernel accepts as a type
//!    ([`ill_typed_prelude_constants`]); there is no exception.
//! 2. `data/prelude_types.lean`, run through real Lean 4.37 (toolchain only), prints for EVERY
//!    constant of the prelude Lean's declaration of that name: its kind, its type as a
//!    [`canonical`] tree and, for a definition, its value; the output is committed as
//!    `data/prelude_types.txt`. [`compare`] judges each constant ([`Outcome`]): the kinds and the
//!    types must be equal, and so must the values of two definitions, except for the kind
//!    differences of [`KindRule`] (which keep the statement: an opaque constant of OxiLean for a
//!    Lean definition, a definition of OxiLean for a Lean theorem when it is a proof) and the
//!    pinned [`KIND_DIFFERS`] (types equal, each with its reason). A constant Lean does not have,
//!    a type that differs, or a definition with another value is [`Outcome::Differs`], and the
//!    gate fails on it: there is no pin that keeps a wrong statement in the environment. Such a
//!    constant leaves the prelude or is corrected (`crate::frontend::prelude_core`).
//!
//! A name that passes both gates is in [`VERIFIED_PRELUDE_TYPES`] (computed from the
//! comparison, never written by hand); certificates of distinct types rest on it.
//!
//! The canonical tree (the same grammar on both sides):
//!
//! | Term | Printed |
//! |---|---|
//! | `Sort l` | `(S l)` |
//! | bound variable `n` | `#n` |
//! | constant `c.{l…}` | `(C c l…)` |
//! | application | `(A f a)` |
//! | `fun` / `∀` with binder kind `k` (`d` default, `i` implicit, `s` strict, `c` instance) | `(L k ty body)` / `(P k ty body)` |
//! | `let` | `(Z ty value body)` |
//! | literal | `(N n)` / `(T "s")` |
//! | projection | `(J S i e)` |
//!
//! Levels: universe parameters are renamed by position (`u0`, `u1`, … in the order the
//! constant declares them); a level is the sorted set of the atoms of its `max`, each atom
//! `base+k` with `base` one of `0`, `uN`, `(imax a b)`; `0+k` atoms below another atom's offset
//! are dropped.

use oxilean_kernel::{
    BinderInfo, ConstantInfo, Environment, Expr, KernelError, Level, LevelView, Literal, Name,
    TypeChecker,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// The dump of real Lean 4.37: `name<TAB>kind<TAB>type<TAB>value<TAB>protected` per line.
const LEAN_DUMP: &str = include_str!("../../data/prelude_types.txt");

/// The constants whose kind differs from Lean's in a way [`KindRule`] does not cover, with the
/// reason. Their types are equal to Lean's (the gate checks it); a pin never covers a type, a
/// value, or a constant Lean does not have.
pub const KIND_DIFFERS: &[(&str, &str)] = &[
    (
        "Unit",
        "an inductive type in OxiLean, `abbrev Unit := PUnit.{1}` in Lean; the type is Lean's \
         (`Type`), `PUnit` is not in the prelude, and `Unit.rec` (which Lean has not) is retracted",
    ),
    (
        "Unit.unit",
        "a constructor in OxiLean, `abbrev Unit.unit := PUnit.unit.{1}` in Lean; the type is \
         Lean's (`Unit`)",
    ),
];

/// Lean's declaration of one name, from `LEAN_DUMP`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeanDecl {
    /// `axiom`, `def`, `thm`, `opaque`, `quot`, `induct`, `ctor`, `rec`, or `missing`.
    pub kind: String,
    /// The canonical type; for a missing name, the targets of Lean's aliases of it.
    pub ty: String,
    /// The canonical value of a definition, `-` otherwise.
    pub value: String,
    /// Whether Lean's constant is `protected`: an atomic name does not reach it through a
    /// namespace (`open Nat` does not make `add` mean `Nat.add`).
    pub protected: bool,
}

/// Lean's declaration per name, from `LEAN_DUMP`.
pub fn lean_decls() -> &'static BTreeMap<String, LeanDecl> {
    static DECLS: LazyLock<BTreeMap<String, LeanDecl>> = LazyLock::new(|| parse_dump(LEAN_DUMP));
    &DECLS
}

/// Reads a dump in the format of `data/prelude_types.txt`.
pub fn parse_dump(text: &str) -> BTreeMap<String, LeanDecl> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let mut cols = l.splitn(5, '\t');
            let name = cols.next()?;
            let kind = cols.next()?;
            let ty = cols.next()?;
            let value = cols.next()?;
            let protected = cols.next()? == "protected";
            Some((
                name.to_string(),
                LeanDecl {
                    kind: kind.to_string(),
                    ty: ty.to_string(),
                    value: value.to_string(),
                    protected,
                },
            ))
        })
        .collect()
}

/// A kind difference that keeps Lean's statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindRule {
    /// OxiLean declares an axiom with Lean's type where Lean has a definition, a theorem, an
    /// opaque constant or an inductive type: OxiLean knows less about it (it cannot unfold or
    /// eliminate it), so it accepts no more than Lean does.
    OpaqueInOxiLean,
    /// OxiLean has a definition where Lean has a theorem, and its type is a proposition: the
    /// value is a proof, and two proofs of a proposition are definitionally equal.
    ProofAsDefinition,
}

/// How one constant of the prelude compares with Lean's declaration of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Kind, type and (for definitions) value are Lean's.
    Equal,
    /// The type is Lean's; the kind differs by the rule.
    Allowed(KindRule),
    /// The type is Lean's; the kind differs as [`KIND_DIFFERS`] states.
    Pinned,
    /// The constant does not state what Lean's states: (what differs, OxiLean's, Lean's).
    Differs(String, String, String),
    /// The dump of real Lean has no line for this name (the dump is stale).
    NotInDump,
}

impl Outcome {
    /// Whether the constant states Lean's statement.
    pub fn is_lean_s(&self) -> bool {
        matches!(self, Outcome::Equal | Outcome::Allowed(_) | Outcome::Pinned)
    }
}

/// The kind of a constant, in the dump's words.
pub fn kind_of(ci: &ConstantInfo) -> &'static str {
    match ci {
        ConstantInfo::Axiom(_) => "axiom",
        ConstantInfo::Definition(_) => "def",
        ConstantInfo::Theorem(_) => "thm",
        ConstantInfo::Opaque(_) => "opaque",
        ConstantInfo::Inductive(_) => "induct",
        ConstantInfo::Constructor(_) => "ctor",
        ConstantInfo::Recursor(_) => "rec",
        ConstantInfo::Quotient(_) => "quot",
    }
}

/// The comparison of every constant of `env` with Lean's declarations in `lean`.
pub fn compare_with(
    env: &Environment,
    lean: &BTreeMap<String, LeanDecl>,
) -> BTreeMap<String, Outcome> {
    let mut out = BTreeMap::new();
    for (name, info) in env.constant_infos() {
        let key = name.to_string();
        let outcome = match lean.get(&key) {
            None => Outcome::NotInDump,
            Some(theirs) => judge(env, info, theirs),
        };
        out.insert(key, outcome);
    }
    out
}

/// [`compare_with`] against the committed dump of real Lean.
pub fn compare(env: &Environment) -> BTreeMap<String, Outcome> {
    compare_with(env, lean_decls())
}

fn judge(env: &Environment, info: &ConstantInfo, theirs: &LeanDecl) -> Outcome {
    let params = info.level_params();
    let ours_kind = kind_of(info);
    if theirs.kind == "missing" {
        let aliases = if theirs.ty.is_empty() {
            "no alias".to_string()
        } else {
            format!("an alias of {}", theirs.ty)
        };
        return Outcome::Differs(
            format!("not a constant of Lean ({aliases})"),
            ours_kind.to_string(),
            theirs.kind.clone(),
        );
    }
    let ours_ty = canonical(info.ty(), params);
    if ours_ty != theirs.ty {
        return Outcome::Differs("type".to_string(), ours_ty, theirs.ty.clone());
    }
    if ours_kind == theirs.kind {
        if let ConstantInfo::Definition(d) = info {
            let ours_value = canonical(&d.value, params);
            if ours_value != theirs.value {
                return Outcome::Differs("value".to_string(), ours_value, theirs.value.clone());
            }
        }
        return Outcome::Equal;
    }
    match (ours_kind, theirs.kind.as_str()) {
        ("axiom", "def" | "thm" | "opaque" | "induct") => {
            Outcome::Allowed(KindRule::OpaqueInOxiLean)
        }
        ("def", "thm") if is_proposition(env, info.ty()) => {
            Outcome::Allowed(KindRule::ProofAsDefinition)
        }
        _ if KIND_DIFFERS
            .iter()
            .any(|(n, _)| *n == info.name().to_string()) =>
        {
            Outcome::Pinned
        }
        _ => Outcome::Differs(
            "kind".to_string(),
            ours_kind.to_string(),
            theirs.kind.clone(),
        ),
    }
}

/// Whether the kernel types `ty` in `Prop`.
fn is_proposition(env: &Environment, ty: &Expr) -> bool {
    let mut tc = TypeChecker::new(env);
    match tc.infer_type(ty) {
        Ok(sort) => matches!(tc.whnf(&sort), Expr::Sort(l) if l.is_zero()),
        Err(_) => false,
    }
}

/// The prelude names whose statement is Lean's (generated from the comparison with the
/// committed dump of real Lean).
pub static VERIFIED_PRELUDE_TYPES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let Ok(env) = crate::frontend::prelude_environment() else {
        return BTreeSet::new();
    };
    let ill: BTreeSet<String> = ill_typed_prelude_constants(&env)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    compare(&env)
        .into_iter()
        .filter_map(|(name, outcome)| (outcome.is_lean_s() && !ill.contains(&name)).then_some(name))
        .collect()
});

/// Whether Lean's constant `name` is `protected` (from the dump of the prelude's constants).
pub fn lean_is_protected(name: &str) -> bool {
    lean_decls().get(name).is_some_and(|d| d.protected)
}

/// Whether the statement of the prelude constant `name` is verified against Lean's.
pub fn is_verified(name: &str) -> bool {
    VERIFIED_PRELUDE_TYPES.contains(name)
}

/// The names of every constant of `env`, sorted (the list the Lean script of the dump reads).
pub fn constant_names(env: &Environment) -> Vec<String> {
    let mut names: Vec<String> = env.constant_names().map(|n| n.to_string()).collect();
    names.sort();
    names
}

/// The constants of `env` whose type the kernel does not accept as a type, with the error.
pub fn ill_typed_prelude_constants(env: &Environment) -> Vec<(String, KernelError)> {
    let mut out = Vec::new();
    let mut infos: Vec<_> = env.constant_infos().collect();
    infos.sort_by_key(|(n, _)| n.to_string());
    for (name, info) in infos {
        if let Err(e) = TypeChecker::new(env).ensure_sort(info.ty()) {
            out.push((name.to_string(), e));
        }
    }
    out
}

/// The canonical tree of the type `ty` of a constant with universe parameters `params`.
pub fn canonical(ty: &Expr, params: &[Name]) -> String {
    let mut out = String::new();
    expr(ty, params, &mut out);
    out
}

fn binder(bi: BinderInfo) -> char {
    match bi {
        BinderInfo::Default => 'd',
        BinderInfo::Implicit => 'i',
        BinderInfo::StrictImplicit => 's',
        BinderInfo::InstImplicit => 'c',
    }
}

fn expr(e: &Expr, params: &[Name], out: &mut String) {
    match e {
        Expr::Sort(l) => {
            out.push_str("(S ");
            out.push_str(&level(l, params));
            out.push(')');
        }
        Expr::BVar(n) => {
            out.push('#');
            out.push_str(&n.to_string());
        }
        Expr::FVar(id) => out.push_str(&format!("(F {id:?})")),
        Expr::Const(name, levels) => {
            out.push_str("(C ");
            out.push_str(&name.to_string());
            for l in levels {
                out.push(' ');
                out.push_str(&level(l, params));
            }
            out.push(')');
        }
        Expr::App(f, a) => {
            out.push_str("(A ");
            expr(f, params, out);
            out.push(' ');
            expr(a, params, out);
            out.push(')');
        }
        Expr::Lam(bi, _, ty, body) | Expr::Pi(bi, _, ty, body) => {
            out.push_str(if matches!(e, Expr::Lam(..)) {
                "(L "
            } else {
                "(P "
            });
            out.push(binder(*bi));
            out.push(' ');
            expr(ty, params, out);
            out.push(' ');
            expr(body, params, out);
            out.push(')');
        }
        Expr::Let(_, ty, value, body) => {
            out.push_str("(Z ");
            expr(ty, params, out);
            out.push(' ');
            expr(value, params, out);
            out.push(' ');
            expr(body, params, out);
            out.push(')');
        }
        Expr::Lit(Literal::Nat(n)) => out.push_str(&format!("(N {n})")),
        Expr::Lit(Literal::Str(s)) => out.push_str(&format!("(T {s:?})")),
        Expr::Proj(s, i, e) => {
            out.push_str(&format!("(J {s} {i} "));
            expr(e, params, out);
            out.push(')');
        }
    }
}

/// The atoms `(base, offset)` of the `max` that `l` is.
fn atoms(l: &Level, params: &[Name], k: u32, out: &mut Vec<(String, u32)>) {
    match l.view() {
        LevelView::Zero => out.push(("0".to_string(), k)),
        LevelView::Succ(inner) => atoms(inner, params, k + 1, out),
        LevelView::Max(a, b) => {
            atoms(a, params, k, out);
            atoms(b, params, k, out);
        }
        LevelView::IMax(a, b) => {
            out.push((
                format!("(imax {} {})", level(a, params), level(b, params)),
                k,
            ));
        }
        LevelView::Param(n) => {
            let base = params
                .iter()
                .position(|p| p == n)
                .map_or_else(|| format!("?{n}"), |i| format!("u{i}"));
            out.push((base, k));
        }
        LevelView::MVar(id) => out.push((format!("?m{id:?}"), k)),
    }
}

/// The canonical form of a level (see the module documentation).
fn level(l: &Level, params: &[Name]) -> String {
    let mut parts = Vec::new();
    atoms(l, params, 0, &mut parts);
    // Per base, the largest offset; `0+k` is dropped below any other atom's offset.
    let mut best: BTreeMap<String, u32> = BTreeMap::new();
    for (base, k) in parts {
        let e = best.entry(base).or_insert(k);
        *e = (*e).max(k);
    }
    if best.len() > 1 {
        if let Some(&zero) = best.get("0") {
            if best.iter().any(|(b, &k)| b != "0" && k >= zero) {
                best.remove("0");
            }
        }
    }
    let shown: Vec<String> = best
        .into_iter()
        .map(|(b, k)| if k == 0 { b } else { format!("{b}+{k}") })
        .collect();
    if shown.len() == 1 {
        shown.into_iter().next().unwrap_or_default()
    } else {
        format!("(max {})", shown.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_print_in_normal_form() {
        let u = Name::str("u");
        let v = Name::str("v");
        let params = [u.clone(), v.clone()];
        let pu = Level::param(u);
        let pv = Level::param(v);
        assert_eq!(level(&Level::zero(), &params), "0");
        assert_eq!(level(&Level::succ(Level::zero()), &params), "0+1");
        assert_eq!(
            level(&Level::max(pv.clone(), Level::succ(pu.clone())), &params),
            "(max u0+1 u1)"
        );
        assert_eq!(
            level(&Level::max(Level::succ(Level::zero()), pu), &params),
            "(max 0+1 u0)"
        );
        assert_eq!(level(&Level::max(Level::zero(), pv), &params), "u1");
    }

    #[test]
    fn terms_print_as_trees() {
        use oxilean_kernel::Node;
        let ty = Expr::Pi(
            BinderInfo::Implicit,
            Name::str("α"),
            Node::new(Expr::Sort(Level::succ(Level::zero()))),
            Node::new(Expr::Pi(
                BinderInfo::Default,
                Name::str("a"),
                Node::new(Expr::BVar(0)),
                Node::new(Expr::Const(Name::str("Nat"), vec![])),
            )),
        );
        assert_eq!(canonical(&ty, &[]), "(P i (S 0+1) (P d #0 (C Nat)))");
    }
}
