//! The three axioms of Lean's library, held against their statements.
//!
//! "Proved from `propext`, `Classical.choice` and `Quot.sound` only" says
//! something if these are the axioms Lean means. A file can declare
//! `axiom propext : False`, or Lean's `propext` over an `Iff` of its own; the
//! name says nothing. [`check_standard_axiom`] compares the statement, and the
//! declarations the statement rests on, with the one form they have in Lean
//! (`src/Init/Core.lean`: `propext`, `Quot.sound`; `src/Init/Prelude.lean`:
//! `Classical.choice`, `Eq`, `Nonempty`).

use crate::declaration::{ConstantInfo, QuotKind};
use crate::env::{
    canonical_quot_level_params, canonical_quot_sound_level_params, canonical_quot_sound_type,
    canonical_quot_type, quot_sound_name,
};
use crate::literals::shapes::{check_inductive, inductive, level_params_of, same, Wanted};
use crate::literals::{missing, Declarations};
use crate::{BinderInfo, Expr, Level, Name, Node};
use std::rc::Rc;

/// Every constant [`check_standard_axiom`] may ask for: the three axioms and
/// what their statements rest on.
#[must_use]
pub fn constants_behind_standard_axioms() -> Rc<[Name]> {
    // One list for each thread: a `Name` is not shared between threads.
    thread_local! {
        static NAMES: Rc<[Name]> = names();
    }
    NAMES.with(Rc::clone)
}

fn names() -> Rc<[Name]> {
    let parts = [
        ("propext", None),
        ("Classical", Some("choice")),
        ("Quot", Some("sound")),
        ("Eq", None),
        ("Eq", Some("refl")),
        ("Iff", None),
        ("Iff", Some("intro")),
        ("Nonempty", None),
        ("Nonempty", Some("intro")),
        ("Quot", None),
        ("Quot", Some("mk")),
    ];
    Rc::new(parts.map(|(root, leaf)| {
        let root = Name::str(root);
        match leaf {
            Some(leaf) => root.append_str(leaf),
            None => root,
        }
    }))
}

/// Whether the axiom `name` of `from` is the axiom of this name in Lean's
/// library: `None` if Lean's library has none, else whether its statement and
/// what the statement rests on are Lean's.
///
/// # Errors
/// (Inside the `Some`.) What is not as in Lean.
pub fn check_standard_axiom(name: &Name, from: &dyn Declarations) -> Option<Result<(), String>> {
    let classical_choice = Name::str("Classical").append_str("choice");
    if *name == Name::str("propext") {
        Some(propext(name, from))
    } else if *name == classical_choice {
        Some(choice(name, from))
    } else if *name == quot_sound_name() {
        Some(sound(name, from))
    } else {
        None
    }
}

fn pi(ty: Expr, body: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(ty),
        Node::new(body),
    )
}

fn apps<const N: usize>(f: Expr, args: [u32; N]) -> Expr {
    args.into_iter()
        .fold(f, |f, i| Expr::App(Node::new(f), Node::new(Expr::BVar(i))))
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

/// The axiom `name` with `params` universe parameters, and those.
fn axiom(
    from: &dyn Declarations,
    name: &Name,
    params: usize,
) -> Result<(Expr, Vec<Level>), String> {
    match from.constant(name).as_deref() {
        Some(ConstantInfo::Axiom(av)) if !av.is_unsafe => {
            let levels = level_params_of(&av.common);
            if levels.len() == params {
                Ok((av.common.ty.clone(), levels))
            } else {
                Err(OTHER_STATEMENT.to_string())
            }
        }
        _ => Err("it is not a safe axiom".to_string()),
    }
}

const OTHER_STATEMENT: &str = "its statement is not the one it has in Lean";

fn same_statement(ty: &Expr, wanted: &Expr) -> Result<(), String> {
    if same(ty, wanted) {
        Ok(())
    } else {
        Err(OTHER_STATEMENT.to_string())
    }
}

/// `propext : ∀ {a b : Prop}, (a ↔ b) → a = b`
fn propext(name: &Name, from: &dyn Declarations) -> Result<(), String> {
    let (ty, _) = axiom(from, name, 0)?;
    let iff = Expr::Const(Name::str("Iff"), Vec::new());
    let eq = Expr::Const(Name::str("Eq"), vec![Level::succ(Level::zero())]);
    let eq_of_props = Expr::App(Node::new(eq), Node::new(prop()));
    let implied = pi(apps(iff, [1, 0]), apps(eq_of_props, [2, 1]));
    same_statement(&ty, &pi(prop(), pi(prop(), implied)))?;
    check_iff(from)?;
    check_eq(from)
}

/// `Classical.choice : {α : Sort u} → Nonempty α → α`
fn choice(name: &Name, from: &dyn Declarations) -> Result<(), String> {
    let (ty, levels) = axiom(from, name, 1)?;
    let u = levels.first().cloned().unwrap_or_else(Level::zero);
    let nonempty = Expr::Const(Name::str("Nonempty"), levels);
    let wanted = pi(Expr::Sort(u), pi(apps(nonempty, [0]), Expr::BVar(1)));
    same_statement(&ty, &wanted)?;
    check_nonempty(from)
}

/// `Quot.sound : ∀ {α : Sort u} {r : α → α → Prop} {a b : α}, r a b →
/// Quot.mk r a = Quot.mk r b`, over the kernel's `Quot` and `Quot.mk`.
fn sound(name: &Name, from: &dyn Declarations) -> Result<(), String> {
    let (ty, levels) = axiom(from, name, 1)?;
    let canonical = canonical_quot_sound_level_params();
    if levels
        .into_iter()
        .ne(canonical.into_iter().map(Level::param))
    {
        return Err(OTHER_STATEMENT.to_string());
    }
    same_statement(&ty, &canonical_quot_sound_type())?;
    let quot = Name::str("Quot");
    for (name, kind) in [
        (quot.clone(), QuotKind::Type),
        (quot.append_str("mk"), QuotKind::Mk),
    ] {
        let kernels = match from.constant(&name).as_deref() {
            Some(ConstantInfo::Quotient(qv)) => {
                qv.kind == kind
                    && qv.common.level_params == canonical_quot_level_params(kind)
                    && same(&qv.common.ty, &canonical_quot_type(kind))
            }
            _ => false,
        };
        if !kernels {
            return Err(format!("`{name}` is not the kernel's quotient"));
        }
    }
    check_eq(from)
}

/// `inductive Eq : {α : Sort u} → α → α → Prop | refl (a : α) : Eq a a`
fn check_eq(from: &dyn Declarations) -> Result<(), String> {
    let name = Name::str("Eq");
    let refl = name.clone().append_str("refl");
    let iv = inductive(from, &name, 1).map_err(|e| missing("Eq", &e))?;
    let levels = level_params_of(&iv.common);
    let any = Expr::Sort(levels.first().cloned().unwrap_or_else(Level::zero));
    let eq = Expr::Const(name.clone(), levels);
    let refl_type = pi(any.clone(), pi(Expr::BVar(0), apps(eq, [1, 0, 0])));
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &name,
            ty: pi(any, pi(Expr::BVar(0), pi(Expr::BVar(1), prop()))),
            params: 2,
            indices: 1,
            constructors: vec![(&refl, refl_type, 0)],
        },
    )
}

/// `structure Iff (a b : Prop) : Prop where intro :: (mp : a → b) (mpr : b → a)`
fn check_iff(from: &dyn Declarations) -> Result<(), String> {
    let name = Name::str("Iff");
    let intro = name.clone().append_str("intro");
    let iv = inductive(from, &name, 0).map_err(|e| missing("Iff", &e))?;
    let iff = Expr::Const(name.clone(), Vec::new());
    // Under `a`, `b`; then under `mp` too; then under both proofs.
    let mp = pi(Expr::BVar(1), Expr::BVar(1));
    let mpr = pi(Expr::BVar(1), Expr::BVar(3));
    let fields = pi(mp, pi(mpr, apps(iff, [3, 2])));
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &name,
            ty: pi(prop(), pi(prop(), prop())),
            params: 2,
            indices: 0,
            constructors: vec![(&intro, pi(prop(), pi(prop(), fields)), 2)],
        },
    )
}

/// `inductive Nonempty (α : Sort u) : Prop | intro (val : α) : Nonempty α`
fn check_nonempty(from: &dyn Declarations) -> Result<(), String> {
    let name = Name::str("Nonempty");
    let intro = name.clone().append_str("intro");
    let iv = inductive(from, &name, 1).map_err(|e| missing("Nonempty", &e))?;
    let levels = level_params_of(&iv.common);
    let any = Expr::Sort(levels.first().cloned().unwrap_or_else(Level::zero));
    let nonempty = Expr::Const(name.clone(), levels);
    let intro_type = pi(any.clone(), pi(Expr::BVar(0), apps(nonempty, [1])));
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &name,
            ty: pi(any, prop()),
            params: 1,
            indices: 0,
            constructors: vec![(&intro, intro_type, 1)],
        },
    )
}
