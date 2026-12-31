//! The declarations behind the literals, held against what the kernel takes
//! them for: `Nat`, `Bool`, `List` as inductive types, the parts of `String`,
//! and the statement of an operation.
//!
//! These have one form in every version of Lean, so they are compared with
//! it: every field of the declaration, terms up to the names and the kinds
//! of their binders.

use super::{Declarations, NaturalNumbers, Spelling, Strings, TruthValues};
use crate::declaration::{ConstantInfo, ConstantVal, DefinitionSafety, InductiveVal};
use crate::{BinderInfo, Expr, Level, Name, Node};

/// Whether `a` and `b` are the same term up to the names and the kinds of
/// binders. `b` is one of the small terms of this file, so the walk is short
/// whatever `a` is.
pub(crate) fn same(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Pi(_, _, ty, body), Expr::Pi(_, _, other_ty, other_body)) => {
            same(ty, other_ty) && same(body, other_body)
        }
        (Expr::App(f, x), Expr::App(g, y)) => same(f, g) && same(x, y),
        (Expr::Pi(..) | Expr::App(..), _) | (_, Expr::Pi(..) | Expr::App(..)) => false,
        _ => a == b,
    }
}

fn constant(name: &Name) -> Expr {
    Expr::Const(name.clone(), Vec::new())
}

fn arrow(from: Expr, to: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(from),
        Node::new(to),
    )
}

/// `Type`
fn type_of_types() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

/// An inductive type as Lean's library declares it.
pub(crate) struct Wanted<'w> {
    pub(crate) name: &'w Name,
    pub(crate) ty: Expr,
    pub(crate) params: u32,
    pub(crate) indices: u32,
    /// Name, type and number of fields of each constructor, in order.
    pub(crate) constructors: Vec<(&'w Name, Expr, u32)>,
}

/// The inductive type `name` with `params` universe parameters, or why there
/// is none. The reason is empty when nothing is declared under the name.
pub(crate) fn inductive(
    from: &dyn Declarations,
    name: &Name,
    params: usize,
) -> Result<InductiveVal, String> {
    match from.constant(name).as_deref() {
        None => Err(String::new()),
        Some(ConstantInfo::Inductive(iv)) if iv.common.level_params.len() == params => {
            Ok(iv.clone())
        }
        Some(ConstantInfo::Inductive(_)) => Err(format!(
            "`{name}` is not Lean's: its number of universe parameters is another"
        )),
        Some(_) => Err(format!(
            "`{name}` is declared, and not as an inductive type"
        )),
    }
}

/// The universe parameters of a declaration, as levels.
pub(crate) fn level_params_of(common: &ConstantVal) -> Vec<Level> {
    let params = common.level_params.iter();
    params.map(|u| Level::param(u.clone())).collect()
}

/// Hold the inductive type `iv` against `wanted`.
pub(crate) fn check_inductive(
    from: &dyn Declarations,
    iv: &InductiveVal,
    wanted: &Wanted<'_>,
) -> Result<(), String> {
    let name = wanted.name;
    let not_the_one = |what: &str| Err(format!("`{name}` is not Lean's: {what}"));
    if iv.is_unsafe {
        return not_the_one("it is unsafe");
    }
    if iv.all.len() != 1 || iv.all.first() != Some(name) {
        return not_the_one("it is declared together with other types");
    }
    if iv.num_nested != 0 {
        return not_the_one("it is a nested inductive type");
    }
    if iv.num_params != wanted.params || iv.num_indices != wanted.indices {
        return not_the_one("its number of parameters or indices is another");
    }
    if !same(&iv.common.ty, &wanted.ty) {
        return not_the_one("its type is another");
    }
    let named = wanted.constructors.iter().map(|(name, _, _)| *name);
    if !iv.ctors.iter().eq(named) {
        return not_the_one("its constructors are others, or stand in another order");
    }
    for (position, (ctor, ty, fields)) in (0u32..).zip(&wanted.constructors) {
        let right = match from.constant(ctor).as_deref() {
            Some(ConstantInfo::Constructor(cv)) => {
                cv.induct == *name
                    && cv.cidx == position
                    && cv.num_params == wanted.params
                    && cv.num_fields == *fields
                    && !cv.is_unsafe
                    && cv.common.level_params == iv.common.level_params
                    && same(&cv.common.ty, ty)
            }
            _ => false,
        };
        if !right {
            return not_the_one(&format!("its constructor `{ctor}` is another"));
        }
    }
    Ok(())
}

/// `inductive Nat : Type | zero : Nat | succ (n : Nat) : Nat`
pub(super) fn natural_numbers(
    spelling: Spelling,
    from: &dyn Declarations,
) -> Result<NaturalNumbers, String> {
    let numbers = NaturalNumbers {
        ty: Name::str("Nat"),
        zero: spelling.name("Nat", "zero"),
        succ: spelling.name("Nat", "succ"),
    };
    let iv = inductive(from, &numbers.ty, 0)?;
    let nat = constant(&numbers.ty);
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &numbers.ty,
            ty: type_of_types(),
            params: 0,
            indices: 0,
            constructors: vec![
                (&numbers.zero, nat.clone(), 0),
                (&numbers.succ, arrow(nat.clone(), nat), 1),
            ],
        },
    )?;
    Ok(numbers)
}

/// `inductive Bool : Type | false : Bool | true : Bool`
pub(super) fn truth_values(
    spelling: Spelling,
    from: &dyn Declarations,
) -> Result<TruthValues, String> {
    let name = Name::str("Bool");
    let values = TruthValues {
        no: spelling.name("Bool", "false"),
        yes: spelling.name("Bool", "true"),
    };
    let iv = inductive(from, &name, 0)?;
    let boolean = constant(&name);
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &name,
            ty: type_of_types(),
            params: 0,
            indices: 0,
            constructors: vec![(&values.no, boolean.clone(), 0), (&values.yes, boolean, 0)],
        },
    )?;
    Ok(values)
}

/// `inductive List (α : Type u) : Type u | nil : List α | cons (head : α) (tail : List α) : List α`
fn check_list(from: &dyn Declarations, strings: &Strings) -> Result<(), String> {
    let iv = inductive(from, &strings.list, 1).map_err(|e| super::missing("List", &e))?;
    let u = level_params_of(&iv.common);
    let any = Expr::Sort(Level::succ(u.first().cloned().unwrap_or_else(Level::zero)));
    // `List α` with `α` the variable number `depth`.
    let list_of = |depth: u32| {
        Expr::App(
            Node::new(Expr::Const(strings.list.clone(), u.clone())),
            Node::new(Expr::BVar(depth)),
        )
    };
    check_inductive(
        from,
        &iv,
        &Wanted {
            name: &strings.list,
            ty: arrow(any.clone(), any.clone()),
            params: 1,
            indices: 0,
            constructors: vec![
                (&strings.nil, arrow(any.clone(), list_of(0)), 0),
                (
                    &strings.cons,
                    arrow(any, arrow(Expr::BVar(0), arrow(list_of(1), list_of(2)))),
                    2,
                ),
            ],
        },
    )
}

/// Whether a safe declaration may use `ci`: it is neither unsafe nor partial.
pub(super) fn is_safe(ci: &ConstantInfo) -> bool {
    match ci {
        ConstantInfo::Definition(dv) => dv.safety == DefinitionSafety::Safe,
        other => !other.is_unsafe(),
    }
}

/// The constant `name` of the type `ty`, without universe parameters.
fn check_statement(from: &dyn Declarations, name: &Name, ty: &Expr) -> Result<(), String> {
    let ci = from
        .constant(name)
        .ok_or_else(|| format!("`{name}` is not declared"))?;
    if !is_safe(&ci) {
        return Err(format!("`{name}` is unsafe or partial"));
    }
    if !ci.level_params().is_empty() || !same(ci.ty(), ty) {
        return Err(format!(
            "the type of `{name}` is not the one it has in Lean"
        ));
    }
    Ok(())
}

/// What a string literal is written out with: `List`, and
/// `String : Type`, `Char : Type`, `Char.ofNat : Nat → Char` and
/// `String.ofList : List Char → String` (where `String.mk` is the constructor
/// of `String`, or where `String.ofList` is not declared, `String.mk`, of the
/// same type).
///
/// The literal IS the term it is written out to, so it does not matter how the
/// four are declared, as long as that term has the type `String`; the kernel
/// is asked whether it has ([`super::proofs::strings_have_their_type`]). An
/// axiom among them is an axiom a theorem with a string in it depends on
/// ([`super::LiteralFacts::constants_behind`]).
pub(super) fn strings(spelling: Spelling, from: &dyn Declarations) -> Result<Strings, String> {
    let of_list = spelling.name("String", "ofList");
    let mk = spelling.name("String", "mk");
    let is_constructor = |ci: &ConstantInfo| matches!(ci, ConstantInfo::Constructor(_));
    let make = match from.constant(&mk).as_deref() {
        Some(ci) if is_constructor(ci) || from.constant(&of_list).is_none() => mk,
        _ => of_list,
    };
    let strings = Strings {
        ty: Name::str("String"),
        list: Name::str("List"),
        nil: spelling.name("List", "nil"),
        cons: spelling.name("List", "cons"),
        char: Name::str("Char"),
        char_of_nat: spelling.name("Char", "ofNat"),
        make,
        is_opaque: false,
    };
    let string = constant(&strings.ty);
    let ch = constant(&strings.char);
    check_statement(from, &strings.ty, &type_of_types())?;
    check_list(from, &strings)?;
    check_statement(from, &strings.char, &type_of_types())?;
    let nat = constant(&Name::str("Nat"));
    check_statement(from, &strings.char_of_nat, &arrow(nat, ch))?;
    check_statement(from, &strings.make, &arrow(strings.chars(), string))?;
    Ok(strings)
}

/// The statement of an operation on two numbers: a safe definition without
/// universe parameters of type `Nat → Nat → Nat`, or `Nat → Nat → Bool` for a
/// test.
pub(super) fn operation(ci: &ConstantInfo, is_test: bool) -> Result<(), String> {
    match ci {
        ConstantInfo::Definition(_) if is_safe(ci) => {}
        ConstantInfo::Definition(_) => return Err("it is unsafe or partial".to_string()),
        ConstantInfo::Axiom(_) => return Err("it is an axiom".to_string()),
        ConstantInfo::Opaque(_) => return Err("it is an opaque constant".to_string()),
        _ => return Err("it is not a definition".to_string()),
    }
    let nat = constant(&Name::str("Nat"));
    let result = if is_test {
        constant(&Name::str("Bool"))
    } else {
        nat.clone()
    };
    if ci.level_params().is_empty() && same(ci.ty(), &arrow(nat.clone(), arrow(nat, result))) {
        Ok(())
    } else {
        Err("its type is not the one it has in Lean".to_string())
    }
}
