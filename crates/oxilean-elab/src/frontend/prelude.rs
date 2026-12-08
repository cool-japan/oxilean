//! The prelude: the core declarations every source is elaborated against.
//!
//! It is the kernel's builtin environment ([`init_builtin_env`]: `Bool`, `Unit`, `Empty`, `Nat`
//! and its operations, `Eq`, `Quot`, `Prod`, `List`, `String`), corrected to Lean's statements
//! by [`super::prelude_core`] (some builtins leave, `Empty`, `String`, `propext`,
//! `Classical.choice`, `DecidableEq` are re-added in Lean's form, and Lean's equality theorems
//! are added with kernel-checked proofs), plus Lean's logical core, with
//! the signatures real Lean 4.37 gives them (`#check` / `#print` output pinned in
//! `tests/fixtures/prelude/lean-4.37-signatures.txt` and checked by the tests of this module):
//!
//! - inductive types, checked by the kernel with their recursors: `True`, `False`, `And`, `Or`,
//!   `Iff`, `Exists`;
//! - the structure projections `And.left`, `And.right`, `Iff.mp`, `Iff.mpr`;
//! - definitions: `Not`, `Ne`, `rfl`, `False.elim`, `absurd`, `Or.elim`;
//! - the theorem `trivial : True`;
//! - what Lean's `sorry` is made of (see [`crate::admit`]): the axiom
//!   `sorryAx.{u} : (α : Sort u) → Bool → α` and the inductive type `Lean.Name` (`anonymous`,
//!   `str`, `num`), whose literals label each `sorry` with its source range.
//!
//! Names are spelled as one string component (`Name::str("And.intro")`), as the builtins and the
//! elaborator spell them.

use oxilean_kernel::{
    add_inductive_family, init_builtin_env, BinderInfo, Declaration, Environment, Expr,
    InductiveSpec, Level, Name, Node, ReducibilityHint,
};

/// Builds the prelude environment.
pub fn build_prelude() -> Result<Environment, String> {
    let mut env = Environment::new();
    init_builtin_env(&mut env)?;
    super::prelude_core::add_replacements(&mut env)?;
    add_logic(&mut env)?;
    super::prelude_core::add_lean_core(&mut env)?;
    add_sorry_support(&mut env)?;
    Ok(env)
}

/// The names this module adds, in the order it adds them.
pub const LOGIC_NAMES: &[&str] = &[
    "True",
    "True.intro",
    "False",
    "And",
    "And.intro",
    "And.left",
    "And.right",
    "Or",
    "Or.inl",
    "Or.inr",
    "Iff",
    "Iff.intro",
    "Iff.mp",
    "Iff.mpr",
    "Exists",
    "Exists.intro",
    "Not",
    "Ne",
    "rfl",
    "False.elim",
    "absurd",
    "Or.elim",
    "trivial",
    "Lean.Name",
    "Lean.Name.anonymous",
    "Lean.Name.str",
    "Lean.Name.num",
    "sorryAx",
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

fn sort_u() -> Expr {
    Expr::Sort(Level::param(Name::str("u")))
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

fn arrow(dom: Expr, cod: Expr) -> Expr {
    pi(BinderInfo::Default, "a", dom, cod)
}

const I: BinderInfo = BinderInfo::Implicit;
const D: BinderInfo = BinderInfo::Default;

/// `∀ {a b : Prop}, body`.
fn over_ab(body: Expr) -> Expr {
    pi(I, "a", prop(), pi(I, "b", prop(), body))
}

/// `fun {a b : Prop} => body`.
fn lam_ab(body: Expr) -> Expr {
    lam(I, "a", prop(), lam(I, "b", prop(), body))
}

fn inductive(
    env: &mut Environment,
    lparams: Vec<Name>,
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
    add_inductive_family(env, lparams, num_params, vec![spec])
        .map_err(|e| format!("prelude: {name}: {e}"))
}

fn definition(
    env: &mut Environment,
    name: &str,
    univ_params: Vec<Name>,
    ty: Expr,
    val: Expr,
) -> Result<(), String> {
    oxilean_kernel::check_declaration(
        env,
        Declaration::Definition {
            name: Name::str(name),
            univ_params,
            ty,
            val,
            hint: ReducibilityHint::Abbrev,
        },
    )
    .map_err(|e| format!("prelude: {name}: {e}"))
}

/// Adds Lean's logical core (see the module documentation).
fn add_logic(env: &mut Environment) -> Result<(), String> {
    let u = || vec![Name::str("u")];
    // inductive True : Prop | intro : True
    inductive(
        env,
        vec![],
        0,
        "True",
        prop(),
        vec![("True.intro", c("True"))],
    )?;
    // inductive False : Prop
    inductive(env, vec![], 0, "False", prop(), vec![])?;
    // structure And (a b : Prop) : Prop | intro {a b : Prop} (left : a) (right : b) : a ∧ b
    inductive(
        env,
        vec![],
        2,
        "And",
        arrow(prop(), arrow(prop(), prop())),
        vec![(
            "And.intro",
            over_ab(pi(
                D,
                "left",
                v(1),
                pi(D, "right", v(1), app(c("And"), &[v(3), v(2)])),
            )),
        )],
    )?;
    // And.left : ∀ {a b : Prop}, a ∧ b → a      (projection 0)
    definition(
        env,
        "And.left",
        vec![],
        over_ab(pi(D, "self", app(c("And"), &[v(1), v(0)]), v(2))),
        lam_ab(lam(
            D,
            "self",
            app(c("And"), &[v(1), v(0)]),
            Expr::Proj(Name::str("And"), 0, Node::new(v(0))),
        )),
    )?;
    // And.right : ∀ {a b : Prop}, a ∧ b → b     (projection 1)
    definition(
        env,
        "And.right",
        vec![],
        over_ab(pi(D, "self", app(c("And"), &[v(1), v(0)]), v(1))),
        lam_ab(lam(
            D,
            "self",
            app(c("And"), &[v(1), v(0)]),
            Expr::Proj(Name::str("And"), 1, Node::new(v(0))),
        )),
    )?;
    // inductive Or : Prop → Prop → Prop | inl : a → a ∨ b | inr : b → a ∨ b
    inductive(
        env,
        vec![],
        2,
        "Or",
        arrow(prop(), arrow(prop(), prop())),
        vec![
            (
                "Or.inl",
                over_ab(pi(D, "h", v(1), app(c("Or"), &[v(2), v(1)]))),
            ),
            (
                "Or.inr",
                over_ab(pi(D, "h", v(0), app(c("Or"), &[v(2), v(1)]))),
            ),
        ],
    )?;
    // structure Iff (a b : Prop) : Prop | intro {a b : Prop} (mp : a → b) (mpr : b → a) : a ↔ b
    inductive(
        env,
        vec![],
        2,
        "Iff",
        arrow(prop(), arrow(prop(), prop())),
        vec![(
            "Iff.intro",
            over_ab(pi(
                D,
                "mp",
                arrow(v(1), v(1)),
                pi(D, "mpr", arrow(v(1), v(3)), app(c("Iff"), &[v(3), v(2)])),
            )),
        )],
    )?;
    // Iff.mp : ∀ {a b : Prop}, (a ↔ b) → a → b   (projection 0)
    definition(
        env,
        "Iff.mp",
        vec![],
        over_ab(pi(
            D,
            "self",
            app(c("Iff"), &[v(1), v(0)]),
            arrow(v(2), v(2)),
        )),
        lam_ab(lam(
            D,
            "self",
            app(c("Iff"), &[v(1), v(0)]),
            Expr::Proj(Name::str("Iff"), 0, Node::new(v(0))),
        )),
    )?;
    // Iff.mpr : ∀ {a b : Prop}, (a ↔ b) → b → a  (projection 1)
    definition(
        env,
        "Iff.mpr",
        vec![],
        over_ab(pi(
            D,
            "self",
            app(c("Iff"), &[v(1), v(0)]),
            arrow(v(1), v(3)),
        )),
        lam_ab(lam(
            D,
            "self",
            app(c("Iff"), &[v(1), v(0)]),
            Expr::Proj(Name::str("Iff"), 1, Node::new(v(0))),
        )),
    )?;
    // inductive Exists.{u} : {α : Sort u} → (α → Prop) → Prop
    //   | intro : ∀ {α : Sort u} {p : α → Prop} (w : α), p w → Exists p
    let level_u = Level::param(Name::str("u"));
    inductive(
        env,
        u(),
        2,
        "Exists",
        pi(I, "α", sort_u(), arrow(arrow(v(0), prop()), prop())),
        vec![(
            "Exists.intro",
            pi(
                I,
                "α",
                sort_u(),
                pi(
                    I,
                    "p",
                    arrow(v(0), prop()),
                    pi(
                        D,
                        "w",
                        v(1),
                        pi(
                            D,
                            "h",
                            app(v(1), &[v(0)]),
                            app(cl("Exists", vec![level_u.clone()]), &[v(3), v(2)]),
                        ),
                    ),
                ),
            ),
        )],
    )?;
    // def Not (a : Prop) : Prop := a → False
    definition(
        env,
        "Not",
        vec![],
        arrow(prop(), prop()),
        lam(D, "a", prop(), arrow(v(0), c("False"))),
    )?;
    // def Ne.{u} {α : Sort u} (a b : α) : Prop := ¬(a = b)
    let eq_u = || cl("Eq", vec![Level::param(Name::str("u"))]);
    definition(
        env,
        "Ne",
        u(),
        pi(I, "α", sort_u(), pi(D, "a", v(0), pi(D, "b", v(1), prop()))),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                D,
                "a",
                v(0),
                lam(
                    D,
                    "b",
                    v(1),
                    app(c("Not"), &[app(eq_u(), &[v(2), v(1), v(0)])]),
                ),
            ),
        ),
    )?;
    // def rfl.{u} {α : Sort u} {a : α} : a = a := Eq.refl a
    definition(
        env,
        "rfl",
        u(),
        pi(
            I,
            "α",
            sort_u(),
            pi(I, "a", v(0), app(eq_u(), &[v(1), v(0), v(0)])),
        ),
        lam(
            I,
            "α",
            sort_u(),
            lam(
                I,
                "a",
                v(0),
                app(cl("Eq.refl", vec![level_u.clone()]), &[v(1), v(0)]),
            ),
        ),
    )?;
    // def False.elim.{u} {C : Sort u} (h : False) : C := False.rec (fun _ => C) h
    definition(
        env,
        "False.elim",
        u(),
        pi(I, "C", sort_u(), pi(D, "h", c("False"), v(1))),
        lam(
            I,
            "C",
            sort_u(),
            lam(
                D,
                "h",
                c("False"),
                app(
                    cl("False.rec", vec![level_u.clone()]),
                    &[lam(D, "t", c("False"), v(2)), v(0)],
                ),
            ),
        ),
    )?;
    // def absurd.{u} {a : Prop} {b : Sort u} (h₁ : a) (h₂ : ¬a) : b := (h₂ h₁).rec
    definition(
        env,
        "absurd",
        u(),
        pi(
            I,
            "a",
            prop(),
            pi(
                I,
                "b",
                sort_u(),
                pi(D, "h₁", v(1), pi(D, "h₂", app(c("Not"), &[v(2)]), v(2))),
            ),
        ),
        lam(
            I,
            "a",
            prop(),
            lam(
                I,
                "b",
                sort_u(),
                lam(
                    D,
                    "h₁",
                    v(1),
                    lam(
                        D,
                        "h₂",
                        app(c("Not"), &[v(2)]),
                        // Lean's value: `False.rec (fun _ => b) (h₂ h₁)`.
                        app(
                            cl("False.rec", vec![level_u]),
                            &[lam(D, "t", c("False"), v(3)), app(v(0), &[v(1)])],
                        ),
                    ),
                ),
            ),
        ),
    )?;
    // def Or.elim {a b c : Prop} (h : a ∨ b) (left : a → c) (right : b → c) : c :=
    //   Or.rec (motive := fun _ => c) left right h
    definition(
        env,
        "Or.elim",
        vec![],
        pi(
            I,
            "a",
            prop(),
            pi(
                I,
                "b",
                prop(),
                pi(
                    I,
                    "c",
                    prop(),
                    pi(
                        D,
                        "h",
                        app(c("Or"), &[v(2), v(1)]),
                        pi(
                            D,
                            "left",
                            arrow(v(3), v(2)),
                            pi(D, "right", arrow(v(3), v(3)), v(3)),
                        ),
                    ),
                ),
            ),
        ),
        lam(
            I,
            "a",
            prop(),
            lam(
                I,
                "b",
                prop(),
                lam(
                    I,
                    "c",
                    prop(),
                    lam(
                        D,
                        "h",
                        app(c("Or"), &[v(2), v(1)]),
                        lam(
                            D,
                            "left",
                            arrow(v(3), v(2)),
                            lam(
                                D,
                                "right",
                                arrow(v(3), v(3)),
                                app(
                                    c("Or.rec"),
                                    &[
                                        v(5),
                                        v(4),
                                        lam(D, "t", app(c("Or"), &[v(5), v(4)]), v(4)),
                                        v(1),
                                        v(0),
                                        v(2),
                                    ],
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )?;
    // theorem trivial : True := ⟨⟩
    oxilean_kernel::check_declaration(
        env,
        Declaration::Theorem {
            name: Name::str("trivial"),
            univ_params: vec![],
            ty: c("True"),
            val: c("True.intro"),
        },
    )
    .map_err(|e| format!("prelude: trivial: {e}"))?;
    Ok(())
}

/// Adds `Lean.Name` and `sorryAx` (see the module documentation).
fn add_sorry_support(env: &mut Environment) -> Result<(), String> {
    let name_ty = || c("Lean.Name");
    // inductive Lean.Name : Type
    //   | anonymous : Lean.Name
    //   | str (pre : Lean.Name) (str : String) : Lean.Name
    //   | num (pre : Lean.Name) (i : Nat) : Lean.Name
    inductive(
        env,
        vec![],
        0,
        "Lean.Name",
        Expr::Sort(Level::succ(Level::zero())),
        vec![
            ("Lean.Name.anonymous", name_ty()),
            (
                "Lean.Name.str",
                pi(D, "pre", name_ty(), pi(D, "str", c("String"), name_ty())),
            ),
            (
                "Lean.Name.num",
                pi(D, "pre", name_ty(), pi(D, "i", c("Nat"), name_ty())),
            ),
        ],
    )?;
    // axiom sorryAx.{u} (α : Sort u) (synthetic : Bool) : α
    oxilean_kernel::check_declaration(
        env,
        Declaration::Axiom {
            name: Name::str("sorryAx"),
            univ_params: vec![Name::str("u")],
            ty: pi(D, "α", sort_u(), pi(D, "synthetic", c("Bool"), v(1))),
        },
    )
    .map_err(|e| format!("prelude: sorryAx: {e}"))
}
