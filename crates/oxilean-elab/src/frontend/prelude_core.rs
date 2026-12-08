//! The part of the prelude that makes the kernel's builtins Lean's (R4-S1 of round 3).
//!
//! Every constant of the environment a user's file is elaborated in must state what real Lean's
//! constant of the same name states: a constant whose statement is not Lean's lets OxiLean
//! accept what Lean rejects (`theorem bad : False := Classical.choice True` was "checked" while
//! the builtin `Classical.choice` took a proposition). The gate is the prelude oracle
//! (`crate::verdict::prelude_types`, `tests/prelude_types.rs`), which compares every constant
//! with the dump of real Lean v4.37.0-rc1.
//!
//! The kernel's builtins serve other callers too, so they are corrected here, for the
//! frontend's environment:
//!
//! - [`RETRACTED`]: builtins that leave the environment, each with the reason (not in Lean, or
//!   a statement that is not Lean's and is re-added below in Lean's form).
//! - `add_replacements` (before the logical core): `Empty : Type`; `String` as an opaque type
//!   with Lean's `String.mk`, `String.length`, `String.append` (Lean's `String` is a structure
//!   over UTF-8 bytes, which OxiLean cannot state).
//! - `add_lean_core` (after the logical core): `propext` and `Classical.choice` (with
//!   `Nonempty`) as Lean's axioms; `Decidable` (opaque, with Lean's `isFalse` / `isTrue`) and
//!   Lean's definition `DecidableEq`; and Lean's theorems
//!   `Eq.symm`, `Eq.trans`, `Eq.subst`, `congrArg`, `congr`, `Ne.symm`, universe-polymorphic and
//!   with proofs the kernel checks.

use oxilean_kernel::{
    add_inductive_family, BinderInfo, Declaration, Environment, Expr, InductiveSpec, Level, Name,
    Node, ReducibilityHint,
};

/// The builtins of the kernel that leave the frontend's environment, with the reason.
pub const RETRACTED: &[(&str, &str)] = &[
    (
        "true",
        "not a constant of Lean: Lean's `true` is the alias of `Bool.true` (`export Bool (true false)`); \
         the builtin was an axiom of type `Bool`, distinct from `Bool.true`",
    ),
    (
        "false",
        "not a constant of Lean: Lean's `false` is the alias of `Bool.false`; the builtin was an axiom",
    ),
    ("unit", "not a constant of Lean (Lean has `Unit.unit` and `()`)"),
    (
        "propext",
        "the builtin stated `{a b : Prop} → Prop`; re-added with Lean's statement `(a ↔ b) → a = b`",
    ),
    (
        "Classical.choice",
        "the builtin took a proposition (`Classical.choice True : False` was accepted); re-added with \
         Lean's statement `Nonempty α → α`",
    ),
    (
        "DecidableEq.decide",
        "not a constant of Lean (Lean has `Decidable.decide`)",
    ),
    (
        "DecidableEq",
        "the builtin was an axiom `Type → Prop`; re-added as Lean's definition \
         `(α : Sort u) → Sort (max 1 u) := (a b : α) → Decidable (a = b)`",
    ),
    ("String.beq", "not a constant of Lean"),
    (
        "Unit.rec",
        "not a constant of Lean: Lean's `Unit` is `PUnit.{1}`, whose recursor is `PUnit.rec`",
    ),
    (
        "String.rec",
        "Lean's `String` is a structure over UTF-8 bytes (`String.ofByteArray`), so its recursor \
         is not OxiLean's over a list of characters",
    ),
    (
        "String.length",
        "re-added below, because `String` is re-added as an opaque type",
    ),
    (
        "String.append",
        "re-added below, because `String` is re-added as an opaque type",
    ),
    (
        "String.mk",
        "a constructor in the builtins, a function in Lean; re-added as an opaque constant with \
         Lean's type `List Char → String`",
    ),
    (
        "String",
        "an inductive type over `List Char` in the builtins; re-added as an opaque type (`cases` on \
         a string would show OxiLean's constructor, not Lean's)",
    ),
    (
        "Empty.rec",
        "re-derived with `Empty`, whose builtin lived in `Prop`",
    ),
    ("Empty", "the builtin was `Empty : Prop`; Lean's is `Empty : Type`"),
];

// ── term builders ───────────────────────────────────────────────────────────────────────────

fn c(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}

fn cl(name: &str, levels: Vec<Level>) -> Expr {
    Expr::Const(Name::str(name), levels)
}

fn v(i: u32) -> Expr {
    Expr::BVar(i)
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn lu() -> Level {
    Level::param(Name::str("u"))
}

fn lv() -> Level {
    Level::param(Name::str("v"))
}

fn app(f: Expr, args: &[Expr]) -> Expr {
    args.iter()
        .fold(f, |acc, a| Expr::App(Node::new(acc), Node::new(a.clone())))
}

fn pi(bi: BinderInfo, name: &str, dom: Expr, body: Expr) -> Expr {
    Expr::Pi(bi, Name::str(name), Node::new(dom), Node::new(body))
}

fn lam(bi: BinderInfo, name: &str, dom: Expr, body: Expr) -> Expr {
    Expr::Lam(bi, Name::str(name), Node::new(dom), Node::new(body))
}

const I: BinderInfo = BinderInfo::Implicit;
const D: BinderInfo = BinderInfo::Default;

/// `@Eq.{l} α a b`.
fn eq(l: Level, alpha: Expr, a: Expr, b: Expr) -> Expr {
    app(cl("Eq", vec![l]), &[alpha, a, b])
}

fn axiom(env: &mut Environment, name: &str, params: &[&str], ty: Expr) -> Result<(), String> {
    oxilean_kernel::check_declaration(
        env,
        Declaration::Axiom {
            name: Name::str(name),
            univ_params: params.iter().map(|p| Name::str(*p)).collect(),
            ty,
        },
    )
    .map_err(|e| format!("prelude: {name}: {e}"))
}

fn theorem(
    env: &mut Environment,
    name: &str,
    params: &[&str],
    ty: Expr,
    val: Expr,
) -> Result<(), String> {
    oxilean_kernel::check_declaration(
        env,
        Declaration::Theorem {
            name: Name::str(name),
            univ_params: params.iter().map(|p| Name::str(*p)).collect(),
            ty,
            val,
        },
    )
    .map_err(|e| format!("prelude: {name}: {e}"))
}

fn inductive(
    env: &mut Environment,
    lparams: &[&str],
    num_params: u32,
    name: &str,
    ty: Expr,
    ctors: Vec<(&str, Expr)>,
) -> Result<(), String> {
    let spec = InductiveSpec::new(
        Name::str(name),
        ty,
        ctors.into_iter().map(|(n, t)| (Name::str(n), t)).collect(),
    )
    .with_rec_name(Name::str(format!("{name}.rec")));
    add_inductive_family(
        env,
        lparams.iter().map(|p| Name::str(*p)).collect(),
        num_params,
        vec![spec],
    )
    .map_err(|e| format!("prelude: {name}: {e}"))
}

/// Takes the builtins of [`RETRACTED`] out and adds `Empty` and `String` in Lean's form. Runs
/// right after the kernel's builtins, before the logical core.
pub(super) fn add_replacements(env: &mut Environment) -> Result<(), String> {
    let names: Vec<Name> = RETRACTED.iter().map(|(n, _)| Name::str(*n)).collect();
    env.retract(&names)
        .map_err(|e| format!("prelude: retracting the builtins: {e}"))?;
    // inductive Empty : Type
    inductive(env, &[], 0, "Empty", type0(), vec![])?;
    // `String` as an opaque type with Lean's statements of its operations.
    axiom(env, "String", &[], type0())?;
    let list_char = app(cl("List", vec![Level::zero()]), &[c("Char")]);
    axiom(env, "String.mk", &[], pi(D, "data", list_char, c("String")))?;
    axiom(env, "String.length", &[], pi(D, "s", c("String"), c("Nat")))?;
    axiom(
        env,
        "String.append",
        &[],
        pi(D, "a", c("String"), pi(D, "b", c("String"), c("String"))),
    )?;
    Ok(())
}

/// Adds Lean's axioms, `Nonempty`, `Decidable`, `DecidableEq` and the equality theorems (see
/// the module documentation). Runs after the logical core (it needs `Iff`, `Not`, `Ne`).
pub(super) fn add_lean_core(env: &mut Environment) -> Result<(), String> {
    let sort_u = || Expr::Sort(lu());
    // axiom propext {a b : Prop} : (a ↔ b) → a = b
    axiom(
        env,
        "propext",
        &[],
        pi(
            I,
            "a",
            prop(),
            pi(
                I,
                "b",
                prop(),
                pi(
                    D,
                    "h",
                    app(c("Iff"), &[v(1), v(0)]),
                    eq(Level::succ(Level::zero()), prop(), v(2), v(1)),
                ),
            ),
        ),
    )?;
    // class inductive Nonempty (α : Sort u) : Prop | intro (val : α) : Nonempty α
    inductive(
        env,
        &["u"],
        1,
        "Nonempty",
        pi(D, "α", sort_u(), prop()),
        vec![(
            "Nonempty.intro",
            pi(
                I,
                "α",
                sort_u(),
                pi(D, "val", v(0), app(cl("Nonempty", vec![lu()]), &[v(1)])),
            ),
        )],
    )?;
    // axiom Classical.choice {α : Sort u} : Nonempty α → α
    axiom(
        env,
        "Classical.choice",
        &["u"],
        pi(
            I,
            "α",
            sort_u(),
            pi(D, "a", app(cl("Nonempty", vec![lu()]), &[v(0)]), v(1)),
        ),
    )?;
    // `Decidable : Prop → Type` with Lean's `isFalse` / `isTrue`, opaque: Lean v4.37's
    // `Decidable` is a structure over `Bool.Reflects` (`Decidable.intro (b : Bool)
    // (h : Bool.Reflects p b)`) whose `isFalse` / `isTrue` are functions, so its recursor is
    // not one OxiLean states; the three constants are axioms with Lean's types.
    axiom(env, "Decidable", &[], pi(D, "p", prop(), type0()))?;
    axiom(
        env,
        "Decidable.isFalse",
        &[],
        pi(
            I,
            "p",
            prop(),
            pi(D, "h", app(c("Not"), &[v(0)]), app(c("Decidable"), &[v(1)])),
        ),
    )?;
    axiom(
        env,
        "Decidable.isTrue",
        &[],
        pi(
            I,
            "p",
            prop(),
            pi(D, "h", v(0), app(c("Decidable"), &[v(1)])),
        ),
    )?;
    // abbrev DecidableEq (α : Sort u) := (a b : α) → Decidable (Eq a b)
    oxilean_kernel::check_declaration(
        env,
        Declaration::Definition {
            name: Name::str("DecidableEq"),
            univ_params: vec![Name::str("u")],
            ty: pi(
                D,
                "α",
                sort_u(),
                Expr::Sort(Level::max(Level::succ(Level::zero()), lu())),
            ),
            val: lam(
                D,
                "α",
                sort_u(),
                pi(
                    D,
                    "a",
                    v(0),
                    pi(
                        D,
                        "b",
                        v(1),
                        app(c("Decidable"), &[eq(lu(), v(2), v(1), v(0))]),
                    ),
                ),
            ),
            hint: ReducibilityHint::Abbrev,
        },
    )
    .map_err(|e| format!("prelude: DecidableEq: {e}"))?;
    add_equality_theorems(env)
}

/// `Eq.symm`, `Eq.trans`, `Eq.subst`, `congrArg`, `congr`, `Ne.symm` with Lean's statements;
/// their proofs go through `Eq.rec` and are checked by the kernel.
fn add_equality_theorems(env: &mut Environment) -> Result<(), String> {
    let sort_u = || Expr::Sort(lu());
    let sort_v = || Expr::Sort(lv());
    let refl = |l: Level, alpha: Expr, a: Expr| app(cl("Eq.refl", vec![l]), &[alpha, a]);
    // `@Eq.rec.{0, l} α a motive refl b h`: the motive's universe first, then α's.
    let eq_rec = |l: Level, args: &[Expr]| app(cl("Eq.rec", vec![Level::zero(), l]), args);

    // theorem Eq.symm {α : Sort u} {a b : α} (h : a = b) : b = a
    theorem(
        env,
        "Eq.symm",
        &["u"],
        pi(
            I,
            "α",
            sort_u(),
            pi(
                I,
                "a",
                v(0),
                pi(
                    I,
                    "b",
                    v(1),
                    pi(
                        D,
                        "h",
                        eq(lu(), v(2), v(1), v(0)),
                        eq(lu(), v(3), v(1), v(2)),
                    ),
                ),
            ),
        ),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                I,
                "a",
                v(0),
                lam(
                    I,
                    "b",
                    v(1),
                    lam(
                        D,
                        "h",
                        eq(lu(), v(2), v(1), v(0)),
                        eq_rec(
                            lu(),
                            &[
                                v(3),
                                v(2),
                                lam(
                                    D,
                                    "x",
                                    v(3),
                                    lam(
                                        D,
                                        "e",
                                        eq(lu(), v(4), v(3), v(0)),
                                        eq(lu(), v(5), v(1), v(4)),
                                    ),
                                ),
                                refl(lu(), v(3), v(2)),
                                v(1),
                                v(0),
                            ],
                        ),
                    ),
                ),
            ),
        ),
    )?;

    // theorem Eq.trans {α : Sort u} {a b c : α} (h₁ : a = b) (h₂ : b = c) : a = c
    let over_abc = |body: Expr| {
        pi(
            I,
            "α",
            sort_u(),
            pi(I, "a", v(0), pi(I, "b", v(1), pi(I, "c", v(2), body))),
        )
    };
    let lam_abc = |body: Expr| {
        lam(
            I,
            "α",
            sort_u(),
            lam(I, "a", v(0), lam(I, "b", v(1), lam(I, "c", v(2), body))),
        )
    };
    theorem(
        env,
        "Eq.trans",
        &["u"],
        over_abc(pi(
            D,
            "h₁",
            eq(lu(), v(3), v(2), v(1)),
            pi(
                D,
                "h₂",
                eq(lu(), v(4), v(2), v(1)),
                eq(lu(), v(5), v(4), v(2)),
            ),
        )),
        lam_abc(lam(
            D,
            "h₁",
            eq(lu(), v(3), v(2), v(1)),
            lam(
                D,
                "h₂",
                eq(lu(), v(4), v(2), v(1)),
                eq_rec(
                    lu(),
                    &[
                        v(5),
                        v(3),
                        lam(
                            D,
                            "x",
                            v(5),
                            lam(
                                D,
                                "e",
                                eq(lu(), v(6), v(4), v(0)),
                                eq(lu(), v(7), v(6), v(1)),
                            ),
                        ),
                        v(1),
                        v(2),
                        v(0),
                    ],
                ),
            ),
        )),
    )?;

    // theorem Eq.subst {α : Sort u} {motive : α → Prop} {a b : α}
    //   (h₁ : a = b) (h₂ : motive a) : motive b
    let motive_ty = || pi(D, "a", v(0), prop());
    theorem(
        env,
        "Eq.subst",
        &["u"],
        pi(
            I,
            "α",
            sort_u(),
            pi(
                I,
                "motive",
                motive_ty(),
                pi(
                    I,
                    "a",
                    v(1),
                    pi(
                        I,
                        "b",
                        v(2),
                        pi(
                            D,
                            "h₁",
                            eq(lu(), v(3), v(1), v(0)),
                            pi(D, "h₂", app(v(3), &[v(2)]), app(v(4), &[v(2)])),
                        ),
                    ),
                ),
            ),
        ),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                I,
                "motive",
                motive_ty(),
                lam(
                    I,
                    "a",
                    v(1),
                    lam(
                        I,
                        "b",
                        v(2),
                        lam(
                            D,
                            "h₁",
                            eq(lu(), v(3), v(1), v(0)),
                            lam(
                                D,
                                "h₂",
                                app(v(3), &[v(2)]),
                                eq_rec(
                                    lu(),
                                    &[
                                        v(5),
                                        v(3),
                                        lam(
                                            D,
                                            "x",
                                            v(5),
                                            lam(
                                                D,
                                                "e",
                                                eq(lu(), v(6), v(4), v(0)),
                                                app(v(6), &[v(1)]),
                                            ),
                                        ),
                                        v(0),
                                        v(2),
                                        v(1),
                                    ],
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )?;

    // theorem congrArg {α : Sort u} {β : Sort v} {a₁ a₂ : α} (f : α → β) (h : a₁ = a₂) :
    //   f a₁ = f a₂
    let fun_ty = |alpha: u32, beta: u32| pi(D, "a", v(alpha), v(beta));
    theorem(
        env,
        "congrArg",
        &["u", "v"],
        pi(
            I,
            "α",
            sort_u(),
            pi(
                I,
                "β",
                sort_v(),
                pi(
                    I,
                    "a₁",
                    v(1),
                    pi(
                        I,
                        "a₂",
                        v(2),
                        pi(
                            D,
                            "f",
                            fun_ty(3, 3),
                            pi(
                                D,
                                "h",
                                eq(lu(), v(4), v(2), v(1)),
                                eq(lv(), v(4), app(v(1), &[v(3)]), app(v(1), &[v(2)])),
                            ),
                        ),
                    ),
                ),
            ),
        ),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                I,
                "β",
                sort_v(),
                lam(
                    I,
                    "a₁",
                    v(1),
                    lam(
                        I,
                        "a₂",
                        v(2),
                        lam(
                            D,
                            "f",
                            fun_ty(3, 3),
                            lam(
                                D,
                                "h",
                                eq(lu(), v(4), v(2), v(1)),
                                eq_rec(
                                    lu(),
                                    &[
                                        v(5),
                                        v(3),
                                        lam(
                                            D,
                                            "x",
                                            v(5),
                                            lam(
                                                D,
                                                "e",
                                                eq(lu(), v(6), v(4), v(0)),
                                                eq(
                                                    lv(),
                                                    v(6),
                                                    app(v(3), &[v(5)]),
                                                    app(v(3), &[v(1)]),
                                                ),
                                            ),
                                        ),
                                        refl(lv(), v(4), app(v(1), &[v(3)])),
                                        v(2),
                                        v(0),
                                    ],
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )?;

    // theorem congr {α : Sort u} {β : Sort v} {f₁ f₂ : α → β} {a₁ a₂ : α}
    //   (h₁ : f₁ = f₂) (h₂ : a₁ = a₂) : f₁ a₁ = f₂ a₂
    let l_fun = Level::imax(lu(), lv());
    let congr_ty = pi(
        I,
        "α",
        sort_u(),
        pi(
            I,
            "β",
            sort_v(),
            pi(
                I,
                "f₁",
                fun_ty(1, 1),
                pi(
                    I,
                    "f₂",
                    fun_ty(2, 2),
                    pi(
                        I,
                        "a₁",
                        v(3),
                        pi(
                            I,
                            "a₂",
                            v(4),
                            pi(
                                D,
                                "h₁",
                                eq(l_fun.clone(), fun_ty(5, 5), v(3), v(2)),
                                pi(
                                    D,
                                    "h₂",
                                    eq(lu(), v(6), v(2), v(1)),
                                    eq(lv(), v(6), app(v(5), &[v(3)]), app(v(4), &[v(2)])),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    // Under the eight binders: h₂ #0, h₁ #1, a₂ #2, a₁ #3, f₂ #4, f₁ #5, β #6, α #7.
    let congr_body = eq_rec(
        l_fun.clone(),
        &[
            fun_ty(7, 7),
            v(5),
            lam(
                D,
                "g",
                fun_ty(7, 7),
                lam(
                    D,
                    "e",
                    eq(l_fun.clone(), fun_ty(8, 8), v(6), v(0)),
                    eq(lv(), v(8), app(v(7), &[v(5)]), app(v(1), &[v(4)])),
                ),
            ),
            app(
                cl("congrArg", vec![lu(), lv()]),
                &[v(7), v(6), v(3), v(2), v(5), v(0)],
            ),
            v(4),
            v(1),
        ],
    );
    let congr_val = lam(
        I,
        "α",
        sort_u(),
        lam(
            I,
            "β",
            sort_v(),
            lam(
                I,
                "f₁",
                fun_ty(1, 1),
                lam(
                    I,
                    "f₂",
                    fun_ty(2, 2),
                    lam(
                        I,
                        "a₁",
                        v(3),
                        lam(
                            I,
                            "a₂",
                            v(4),
                            lam(
                                D,
                                "h₁",
                                eq(l_fun.clone(), fun_ty(5, 5), v(3), v(2)),
                                lam(D, "h₂", eq(lu(), v(6), v(2), v(1)), congr_body),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    theorem(env, "congr", &["u", "v"], congr_ty, congr_val)?;

    // theorem Ne.symm {α : Sort u} {a b : α} (h : a ≠ b) : b ≠ a := fun h' => h h'.symm
    let ne = |alpha: Expr, a: Expr, b: Expr| app(cl("Ne", vec![lu()]), &[alpha, a, b]);
    theorem(
        env,
        "Ne.symm",
        &["u"],
        pi(
            I,
            "α",
            sort_u(),
            pi(
                I,
                "a",
                v(0),
                pi(
                    I,
                    "b",
                    v(1),
                    pi(D, "h", ne(v(2), v(1), v(0)), ne(v(3), v(1), v(2))),
                ),
            ),
        ),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                I,
                "a",
                v(0),
                lam(
                    I,
                    "b",
                    v(1),
                    lam(
                        D,
                        "h",
                        ne(v(2), v(1), v(0)),
                        lam(
                            D,
                            "h'",
                            eq(lu(), v(3), v(1), v(2)),
                            app(
                                v(1),
                                &[app(cl("Eq.symm", vec![lu()]), &[v(4), v(2), v(3), v(0)])],
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}
