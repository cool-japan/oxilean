//! What literals and the operations on them stand on: the kernel's judgement
//! ([`oxilean_kernel::literals`]) on environments that are put together
//! declaration by declaration.
//!
//! `5` has the type `Nat`, `"a"` is `String.ofList [Char.ofNat 97]`, and
//! `Nat.add 2 3` computes to `5`: rules about constants of the environment, and
//! an environment can declare anything under these names. Lean's kernel
//! believes the names (`src/kernel/type_checker.cpp` of Lean 4.37.0-rc1: the
//! names are made at 1260 to 1276, compared in `reduce_nat` at 660 to 688 and
//! in `try_string_lit_expansion_core` at 1113). Through 0.1.7 this kernel did
//! too, and by their PRINTED form, so that a file could prove anything. Each
//! test here states one thing an environment can get wrong.
//!
//! The declarations of Lean's own library are judged in `oxilean-verify`
//! (`tests/literal_foundations.rs`).

use oxilean_kernel::literals::Declarations;
use oxilean_kernel::{
    add_inductive_family, check_constant_info, check_constant_infos_atomic, init_builtin_env,
    AxiomVal, BinderInfo, ConstantInfo, ConstantVal, DefinitionSafety, DefinitionVal, Environment,
    Expr, InductiveSpec, Level, Literal, LiteralFacts, LiteralOp, Name, Node, ReducibilityHint,
    TheoremVal, TypeChecker,
};
use std::borrow::Cow;

// ---------------------------------------------------------------------------
// Terms
// ---------------------------------------------------------------------------

/// A name of the components between the dots.
fn nm(dotted: &str) -> Name {
    Name::from_str(dotted)
}

/// `Type`
fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

/// `Type 1`
fn type1() -> Expr {
    Expr::Sort(Level::succ(Level::succ(Level::zero())))
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

fn constant(name: Name) -> Expr {
    Expr::Const(name, vec![])
}

fn cnst(dotted: &str) -> Expr {
    constant(nm(dotted))
}

fn v(index: u32) -> Expr {
    Expr::BVar(index)
}

fn apps<const N: usize>(f: Expr, args: [Expr; N]) -> Expr {
    args.into_iter()
        .fold(f, |f, a| Expr::App(Node::new(f), Node::new(a)))
}

fn arrow(from: Expr, to: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(from),
        Node::new(to),
    )
}

fn lam(ty: Expr, body: Expr) -> Expr {
    Expr::Lam(
        BinderInfo::Default,
        Name::str("x"),
        Node::new(ty),
        Node::new(body),
    )
}

fn number(n: u64) -> Expr {
    Expr::Lit(Literal::nat(n))
}

fn string(s: &str) -> Expr {
    Expr::Lit(Literal::Str(s.to_string()))
}

fn nat() -> Expr {
    cnst("Nat")
}

fn boolean() -> Expr {
    cnst("Bool")
}

/// `Nat.rec` into the type `ty`: `start` at 0, `step` for the successor.
fn nat_rec(ty: Expr, start: Expr, step: Expr, at: Expr) -> Expr {
    let level = Level::succ(Level::zero());
    apps(
        Expr::Const(nm("Nat.rec"), vec![level]),
        [lam(nat(), ty), start, step, at],
    )
}

/// `if n = at then special else other`, for a number `at` and closed or
/// already lifted arguments.
fn at_one_number(n: Expr, at: u64, special: Expr, other: Expr) -> Expr {
    // `is_at k n` for the numbers down from `at`, by recursion on `n`:
    // `rec true (fun _ _ => false)` at 0, `rec false (fun m _ => is_at m)` above.
    let is_at = (0..=at).fold(None::<Expr>, |below, _| {
        let truth = |b: bool| cnst(if b { "Bool.true" } else { "Bool.false" });
        let (start, step) = match below {
            None => (truth(true), truth(false)),
            Some(below) => (truth(false), apps(below, [v(1)])),
        };
        let step = lam(nat(), lam(boolean(), step));
        Some(lam(nat(), nat_rec(boolean(), start, step, v(0))))
    });
    let level = Level::succ(Level::zero());
    let is_at = is_at.unwrap_or_else(|| unreachable!("there is at least one number"));
    apps(
        Expr::Const(nm("Bool.rec"), vec![level]),
        [lam(boolean(), nat()), other, special, apps(is_at, [n])],
    )
}

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

fn axiom_of(name: Name, ty: Expr) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name,
            level_params: vec![],
            ty,
        },
        is_unsafe: false,
    })
}

fn axiom(dotted: &str, ty: Expr) -> ConstantInfo {
    axiom_of(nm(dotted), ty)
}

fn definition_of(name: Name, ty: Expr, value: Expr, safety: DefinitionSafety) -> ConstantInfo {
    ConstantInfo::Definition(DefinitionVal {
        all: vec![name.clone()],
        common: ConstantVal {
            name,
            level_params: vec![],
            ty,
        },
        value,
        hints: ReducibilityHint::Regular(1),
        safety,
    })
}

fn definition(dotted: &str, ty: Expr, value: Expr) -> ConstantInfo {
    definition_of(nm(dotted), ty, value, DefinitionSafety::Safe)
}

/// `Nat → Nat → Nat`
fn binary() -> Expr {
    arrow(nat(), arrow(nat(), nat()))
}

/// `fun x y => x + y`, by recursion on `y`.
fn addition() -> Expr {
    let step = lam(nat(), lam(nat(), apps(cnst("Nat.succ"), [v(0)])));
    lam(nat(), lam(nat(), nat_rec(nat(), v(1), step, v(0))))
}

/// `theorem name : ∀ P : ty → Prop, P b → P a := fun P h => h`: `a` and `b`
/// are the same for the kernel. It needs no `Eq`.
fn same(name: &str, ty: Expr, a: Expr, b: Expr) -> ConstantInfo {
    let predicate = arrow(ty, prop());
    ConstantInfo::Theorem(TheoremVal {
        common: ConstantVal {
            name: nm(name),
            level_params: vec![],
            ty: arrow(
                predicate.clone(),
                arrow(apps(v(0), [b.clone()]), apps(v(1), [a])),
            ),
        },
        value: lam(predicate, lam(apps(v(0), [b]), v(0))),
        all: vec![nm(name)],
    })
}

fn declare(env: &mut Environment, ci: ConstantInfo) {
    let name = ci.name().clone();
    check_constant_info(env, ci).unwrap_or_else(|e| panic!("{name}: {e}"));
}

fn refused(env: &mut Environment, ci: ConstantInfo) -> String {
    let name = ci.name().clone();
    match check_constant_info(env, ci) {
        Ok(()) => panic!("{name} is accepted"),
        Err(e) => e.to_string(),
    }
}

/// An inductive type without universe parameters.
fn family(env: &mut Environment, name: &str, ty: Expr, params: u32, ctors: Vec<(Name, Expr)>) {
    let spec = InductiveSpec::new(nm(name), ty, ctors);
    add_inductive_family(env, vec![], params, vec![spec]).unwrap_or_else(|e| panic!("{name}: {e}"));
}

fn genuine_nat(env: &mut Environment) {
    let constructors = vec![
        (nm("Nat.zero"), nat()),
        (nm("Nat.succ"), arrow(nat(), nat())),
    ];
    family(env, "Nat", type0(), 0, constructors);
}

fn genuine_bool(env: &mut Environment) {
    let constructors = vec![(nm("Bool.false"), boolean()), (nm("Bool.true"), boolean())];
    family(env, "Bool", type0(), 0, constructors);
}

/// `List` with the constructors named `nil` and `cons`, and `more` of the type
/// `List α`.
fn list(env: &mut Environment, nil: Name, cons: Name, more: Option<Name>) {
    let u = Name::str("u");
    let any = Expr::Sort(Level::succ(Level::param(u.clone())));
    let of = |depth| {
        apps(
            Expr::Const(nm("List"), vec![Level::param(Name::str("u"))]),
            [v(depth)],
        )
    };
    let mut constructors = vec![
        (nil, arrow(any.clone(), of(0))),
        (cons, arrow(any.clone(), arrow(v(0), arrow(of(1), of(2))))),
    ];
    constructors.extend(more.map(|name| (name, arrow(any.clone(), of(0)))));
    let spec = InductiveSpec::new(nm("List"), arrow(any.clone(), any), constructors);
    add_inductive_family(env, vec![u], 1, vec![spec]).unwrap_or_else(|e| panic!("List: {e}"));
}

fn genuine_list(env: &mut Environment) {
    list(env, nm("List.nil"), nm("List.cons"), None);
}

/// `List Char`
fn chars() -> Expr {
    apps(Expr::Const(nm("List"), vec![Level::zero()]), [cnst("Char")])
}

/// `[]` and `[c]` in `List Char`, `c` the character of the code `code`.
fn char_list(code: Option<u64>) -> Expr {
    let of_char = |leaf: &str| {
        apps(
            Expr::Const(nm("List").append_str(leaf), vec![Level::zero()]),
            [cnst("Char")],
        )
    };
    let nil = of_char("nil");
    match code {
        None => nil,
        Some(code) => {
            let c = apps(cnst("Char.ofNat"), [number(code)]);
            apps(of_char("cons"), [c, nil])
        }
    }
}

/// `Nat` and `Bool` of Lean.
fn numbers() -> Environment {
    let mut env = Environment::new();
    genuine_nat(&mut env);
    genuine_bool(&mut env);
    env
}

/// `Nat`, `Bool`, `List`, and `Char`, `Char.ofNat`, `String` as axioms.
fn letters() -> Environment {
    let mut env = numbers();
    genuine_list(&mut env);
    declare(&mut env, axiom("Char", type0()));
    declare(&mut env, axiom("Char.ofNat", arrow(nat(), cnst("Char"))));
    declare(&mut env, axiom("String", type0()));
    env
}

/// Why no literal number has a type in `env`; checks that none has one.
fn no_numbers(env: &Environment) -> String {
    let reason = TypeChecker::new(env)
        .infer_type(&number(5))
        .expect_err("5 has a type")
        .to_string();
    assert!(
        reason.contains("a literal natural number has no type here"),
        "{reason}"
    );
    assert!(env.literal_facts().check_natural_numbers().is_err());
    assert!(env.literal_facts().operations().next().is_none());
    reason
}

/// Why no string literal has a type in `env`; checks that none has one.
fn no_strings(env: &Environment) -> String {
    let reason = TypeChecker::new(env)
        .infer_type(&string("a"))
        .expect_err("\"a\" has a type")
        .to_string();
    assert!(
        reason.contains("a string literal has no type here"),
        "{reason}"
    );
    assert!(env.literal_facts().check_strings().is_err());
    reason
}

fn computed(env: &Environment, dotted: &str) -> Option<LiteralOp> {
    env.literal_facts().operation(&nm(dotted))
}

/// Why the one declaration that is not recognised is not; `None` if there is
/// none.
fn unrecognised(env: &Environment) -> Option<(LiteralOp, String)> {
    match env.literal_facts().unrecognised() {
        [] => None,
        [one] => Some((one.operation, one.reason.clone())),
        more => panic!("{more:?}"),
    }
}

// ---------------------------------------------------------------------------
// The type of a number
// ---------------------------------------------------------------------------

#[test]
fn a_number_has_the_type_nat_where_nat_is_leans() {
    let env = numbers();
    let mut tc = TypeChecker::new(&env);
    assert_eq!(tc.infer_type(&number(5)).ok(), Some(nat()));
}

/// What is wrong with a `Nat`, its type, its constructors, and a word of the
/// reason.
type AnotherNat = (&'static str, Expr, Vec<(Name, Expr)>, &'static str);

/// Lean's kernel gives the literal the type `Nat` whatever `Nat` is
/// (`src/kernel/type_checker.cpp:310`, `infer_type_core`: `lit_type`).
#[test]
fn a_number_has_no_type_where_nat_is_another() {
    let zero = || (nm("Nat.zero"), nat());
    let succ = || (nm("Nat.succ"), arrow(nat(), nat()));
    let cases: Vec<AnotherNat> = vec![
        ("no constructor", type0(), vec![], "constructors"),
        ("one constructor", type0(), vec![zero()], "constructors"),
        (
            "three constructors",
            type0(),
            vec![zero(), succ(), (nm("Nat.more"), nat())],
            "constructors",
        ),
        (
            "exchanged constructors",
            type0(),
            vec![succ(), zero()],
            "constructors",
        ),
        (
            "other names",
            type0(),
            vec![(nm("Nat.nil"), nat()), succ()],
            "constructors",
        ),
        (
            "names of one component",
            type0(),
            vec![
                (Name::str("Nat.zero"), nat()),
                (Name::str("Nat.succ"), arrow(nat(), nat())),
            ],
            "constructors",
        ),
        (
            "a successor of truth values",
            type0(),
            vec![zero(), (nm("Nat.succ"), arrow(boolean(), nat()))],
            "`Nat.succ`",
        ),
        (
            "a zero with an argument",
            type0(),
            vec![(nm("Nat.zero"), arrow(boolean(), nat())), succ()],
            "`Nat.zero`",
        ),
        (
            "a larger universe",
            type1(),
            vec![zero(), succ()],
            "its type",
        ),
        ("a proposition", prop(), vec![zero(), succ()], "its type"),
    ];
    for (what, ty, constructors, word) in cases {
        let mut env = Environment::new();
        genuine_bool(&mut env);
        family(&mut env, "Nat", ty, 0, constructors);
        let reason = no_numbers(&env);
        assert!(reason.contains(word), "{what}: {reason}");
        let five = definition("five", nat(), number(5));
        let reason = refused(&mut env, five);
        assert!(reason.contains("no type here"), "{what}: {reason}");
    }
}

#[test]
fn a_number_has_no_type_where_nat_has_a_parameter_or_an_index() {
    for params in [1, 0] {
        let mut env = Environment::new();
        genuine_bool(&mut env);
        let of = |i| apps(nat(), [v(i)]);
        let constructors = vec![
            (nm("Nat.zero"), arrow(boolean(), of(0))),
            (nm("Nat.succ"), arrow(boolean(), arrow(of(0), of(1)))),
        ];
        family(
            &mut env,
            "Nat",
            arrow(boolean(), type0()),
            params,
            constructors,
        );
        let reason = no_numbers(&env);
        assert!(reason.contains("parameters or indices"), "{reason}");
    }
}

#[test]
fn a_number_has_no_type_where_nat_is_universe_polymorphic() {
    let mut env = Environment::new();
    let u = Name::str("u");
    let of = || Expr::Const(nm("Nat"), vec![Level::param(Name::str("u"))]);
    let spec = InductiveSpec::new(
        nm("Nat"),
        type0(),
        vec![(nm("Nat.zero"), of()), (nm("Nat.succ"), arrow(of(), of()))],
    );
    add_inductive_family(&mut env, vec![u], 0, vec![spec]).unwrap_or_else(|e| panic!("{e}"));
    let reason = no_numbers(&env);
    assert!(reason.contains("universe parameters"), "{reason}");
}

#[test]
fn a_number_has_no_type_where_nat_is_mutual() {
    let mut env = Environment::new();
    let other = InductiveSpec::new(nm("Other"), type0(), vec![(nm("Other.mk"), cnst("Other"))]);
    let genuine = InductiveSpec::new(
        nm("Nat"),
        type0(),
        vec![
            (nm("Nat.zero"), nat()),
            (nm("Nat.succ"), arrow(nat(), nat())),
        ],
    );
    add_inductive_family(&mut env, vec![], 0, vec![genuine, other])
        .unwrap_or_else(|e| panic!("{e}"));
    let reason = no_numbers(&env);
    assert!(reason.contains("together with other types"), "{reason}");
}

/// `add_constant` takes a declaration as it is; the constants of `Nat` are
/// taken from an environment where they were made, with one field changed.
#[test]
fn a_number_has_no_type_where_nat_is_unsafe_or_nested() {
    type Change = fn(&mut ConstantInfo);
    let changes: [(Change, &str); 3] = [
        (
            |ci| {
                if let ConstantInfo::Inductive(iv) = ci {
                    iv.is_unsafe = true;
                }
            },
            "unsafe",
        ),
        (
            |ci| {
                if let ConstantInfo::Inductive(iv) = ci {
                    iv.num_nested = 1;
                }
            },
            "nested",
        ),
        (
            |ci| {
                if let ConstantInfo::Constructor(cv) = ci {
                    cv.is_unsafe = true;
                }
            },
            "constructor",
        ),
    ];
    let made = numbers();
    for (change, word) in changes {
        let mut env = Environment::new();
        for name in ["Nat", "Nat.zero", "Nat.succ", "Nat.rec"] {
            let mut ci = made
                .find(&nm(name))
                .unwrap_or_else(|| panic!("{name}"))
                .clone();
            change(&mut ci);
            env.add_constant(ci)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let reason = no_numbers(&env);
        assert!(reason.contains(word), "{reason}");
    }
}

#[test]
fn a_number_has_no_type_where_nat_is_not_an_inductive_type() {
    // `Nat := ∀ p : Prop, p` and `5 : Nat` prove everything; so does an axiom
    // `Nat : Prop`.
    for ci in [
        definition("Nat", prop(), arrow(prop(), v(0))),
        axiom("Nat", prop()),
        axiom("Nat", type0()),
    ] {
        let mut env = Environment::new();
        declare(&mut env, ci);
        let reason = no_numbers(&env);
        assert!(reason.contains("not as an inductive type"), "{reason}");
        refused(&mut env, definition("absurdity", nat(), number(5)));
    }
}

#[test]
fn a_number_has_no_type_before_nat_and_a_type_after() {
    let mut env = Environment::new();
    let reason = no_numbers(&env);
    assert!(reason.contains("`Nat` is not declared"), "{reason}");
    genuine_nat(&mut env);
    declare(&mut env, definition("five", nat(), number(5)));
}

/// The rules between a number and the constructors go by the same judgement:
/// `5` is `Nat.succ 4`, and never a term of a constructor that is only printed
/// like it.
#[test]
fn a_number_is_its_constructor_form_by_the_components_of_the_name() {
    let mut env = numbers();
    declare(
        &mut env,
        same(
            "five",
            nat(),
            number(5),
            apps(cnst("Nat.succ"), [number(4)]),
        ),
    );
    declare(&mut env, same("none", nat(), number(0), cnst("Nat.zero")));
    let flat_succ = Name::str("Nat.succ");
    let flat_zero = Name::str("Nat.zero");
    declare(&mut env, axiom_of(flat_succ.clone(), arrow(nat(), nat())));
    declare(&mut env, axiom_of(flat_zero.clone(), nat()));
    refused(
        &mut env,
        same(
            "t",
            nat(),
            number(5),
            apps(constant(flat_succ), [number(4)]),
        ),
    );
    refused(&mut env, same("t", nat(), number(0), constant(flat_zero)));
}

// ---------------------------------------------------------------------------
// Strings
// ---------------------------------------------------------------------------

#[test]
fn a_string_is_what_it_is_written_out_with() {
    let mut env = letters();
    let make = arrow(chars(), cnst("String"));
    let reason = no_strings(&env);
    assert!(
        reason.contains("`String.ofList` is not declared"),
        "{reason}"
    );
    declare(&mut env, axiom("String.ofList", make));
    declare(
        &mut env,
        same(
            "a",
            cnst("String"),
            string("a"),
            apps(cnst("String.ofList"), [char_list(Some(97))]),
        ),
    );
    refused(
        &mut env,
        same(
            "t",
            cnst("String"),
            string("a"),
            apps(cnst("String.ofList"), [char_list(Some(98))]),
        ),
    );
}

/// Each part of a string literal another one. Lean's kernel writes the literal
/// out with constants made from the names
/// (`src/kernel/inductive.cpp:1358`, `string_lit_to_constructor`) and gives
/// it the type `String` unseen.
#[test]
fn a_string_has_no_type_where_a_part_of_it_is_another() {
    let make = || arrow(chars(), cnst("String"));
    let code = || axiom("Char.ofNat", arrow(nat(), cnst("Char")));
    let char_type = || axiom("Char", type0());
    let string_type = || axiom("String", type0());
    // `List` first (a function), then the declarations in order, then a word
    // of the reason.
    type Lists = fn(&mut Environment);
    let three: Lists = |env| {
        list(env, nm("List.nil"), nm("List.cons"), Some(nm("List.more")));
    };
    let flat: Lists = |env| list(env, Name::str("List.nil"), Name::str("List.cons"), None);
    let absent: Lists = |_| {};
    let cases: Vec<(&str, Lists, Vec<ConstantInfo>, &str)> = vec![
        (
            "`String` in a larger universe",
            genuine_list,
            vec![
                axiom("String", type1()),
                char_type(),
                code(),
                axiom("String.ofList", make()),
            ],
            "the type of `String`",
        ),
        (
            "`Char` a truth value",
            genuine_list,
            vec![
                string_type(),
                axiom("Char", boolean()),
                axiom("Char.ofNat", arrow(nat(), nat())),
            ],
            "the type of `Char`",
        ),
        (
            "`Char.ofNat` into the numbers",
            genuine_list,
            vec![
                string_type(),
                char_type(),
                axiom("Char.ofNat", arrow(nat(), nat())),
                axiom("String.ofList", make()),
            ],
            "the type of `Char.ofNat`",
        ),
        (
            "`String.ofList` into the numbers",
            genuine_list,
            vec![
                string_type(),
                char_type(),
                code(),
                axiom("String.ofList", arrow(chars(), nat())),
            ],
            "the type of `String.ofList`",
        ),
        (
            "a third constructor of `List`",
            three,
            vec![
                string_type(),
                char_type(),
                code(),
                axiom("String.ofList", make()),
            ],
            "`List` is not Lean's",
        ),
        (
            "constructors of `List` with names of one component",
            flat,
            vec![
                string_type(),
                char_type(),
                code(),
                axiom("String.ofList", make()),
            ],
            "`List` is not Lean's",
        ),
        (
            "no `List`",
            absent,
            vec![string_type(), char_type(), code()],
            "`List` is not declared",
        ),
        (
            "`String.ofList` a name of one component",
            genuine_list,
            vec![
                string_type(),
                char_type(),
                code(),
                axiom_of(Name::str("String.ofList"), make()),
            ],
            "`String.ofList` is not declared",
        ),
        (
            "`Char.ofNat` a name of one component",
            genuine_list,
            vec![
                string_type(),
                char_type(),
                axiom_of(Name::str("Char.ofNat"), arrow(nat(), cnst("Char"))),
                axiom("String.ofList", make()),
            ],
            "`Char.ofNat` is not declared",
        ),
    ];
    for (what, lists, declarations, word) in cases {
        let mut env = numbers();
        lists(&mut env);
        for ci in declarations {
            declare(&mut env, ci);
        }
        let reason = no_strings(&env);
        assert!(reason.contains(word), "{what}: {reason}");
    }
}

#[test]
fn a_string_has_no_type_where_it_is_a_proposition_or_numbers_are_missing() {
    // `String := ∀ p : Prop, p` and `"5" : String` prove everything.
    let mut env = Environment::new();
    declare(&mut env, definition("String", prop(), arrow(prop(), v(0))));
    no_strings(&env);
    refused(
        &mut env,
        definition("absurdity", cnst("String"), string("5")),
    );
}

/// What a string means is settled when it first has a type. `String.mk` and
/// `String.ofList` are two functions here; with the meaning changed in between,
/// `"a"` would be `String.mk ['a']` for the first theorem and `String.ofList
/// ['a']`, which is `String.mk []`, for the second, and `"" = "a"` with them.
#[test]
fn what_a_string_means_does_not_change_under_the_theorems_about_it() {
    let mut env = letters();
    let make = || arrow(chars(), cnst("String"));
    let made = |f: &str, code| apps(cnst(f), [char_list(code)]);
    declare(&mut env, axiom("String.mk", make()));
    declare(
        &mut env,
        same(
            "before",
            cnst("String"),
            string("a"),
            made("String.mk", Some(97)),
        ),
    );
    declare(
        &mut env,
        definition(
            "String.ofList",
            make(),
            lam(chars(), made("String.mk", None)),
        ),
    );
    refused(
        &mut env,
        same(
            "after",
            cnst("String"),
            string("a"),
            made("String.mk", None),
        ),
    );
    refused(
        &mut env,
        same(
            "after",
            cnst("String"),
            string("a"),
            made("String.ofList", Some(97)),
        ),
    );
    declare(
        &mut env,
        same(
            "still",
            cnst("String"),
            string("a"),
            made("String.mk", Some(97)),
        ),
    );
    // A declaration that has nothing to do with it goes and comes back.
    env.retract(&["Bool", "Bool.true", "Bool.false", "Bool.rec"].map(nm))
        .unwrap_or_else(|e| panic!("{e}"));
    refused(
        &mut env,
        same(
            "after",
            cnst("String"),
            string("a"),
            made("String.mk", None),
        ),
    );

    // An environment judged at once, where the order is not known: both
    // functions stand and are not the same, so a string means nothing.
    let facts = LiteralFacts::judge(&Lookup(&env));
    let reason = facts.check_strings().expect_err("two meanings");
    assert!(reason.contains("not shown to be the same"), "{reason}");
}

#[test]
fn two_functions_that_are_the_same_give_a_string_one_meaning() {
    let mut env = letters();
    let make = || arrow(chars(), cnst("String"));
    declare(&mut env, axiom("of", make()));
    for name in ["String.ofList", "String.mk"] {
        let value = lam(chars(), apps(cnst("of"), [v(0)]));
        declare(&mut env, definition(name, make(), value));
    }
    let facts = LiteralFacts::judge(&Lookup(&env));
    assert_eq!(facts.check_strings(), Ok(()));
}

/// The older `String`: a structure over its characters. Its constructor is
/// what a string is written out with, also beside a function `String.ofList`.
#[test]
fn a_string_of_the_older_form_is_its_constructor() {
    let mut env = numbers();
    genuine_list(&mut env);
    declare(&mut env, axiom("Char", type0()));
    declare(&mut env, axiom("Char.ofNat", arrow(nat(), cnst("Char"))));
    let made = |code| apps(cnst("String.mk"), [char_list(code)]);
    let string_type = || cnst("String");
    let constructors = vec![(nm("String.mk"), arrow(chars(), string_type()))];
    family(&mut env, "String", type0(), 0, constructors);
    declare(
        &mut env,
        definition(
            "String.ofList",
            arrow(chars(), string_type()),
            lam(chars(), made(None)),
        ),
    );
    declare(
        &mut env,
        same("a", string_type(), string("a"), made(Some(97))),
    );
    refused(&mut env, same("t", string_type(), string("a"), made(None)));
    let facts = LiteralFacts::judge(&Lookup(&env));
    assert_eq!(
        facts.constants_behind(&Literal::Str("a".into())).last(),
        Some(&nm("String.mk"))
    );
}

/// A `String` whose constructor takes the characters and has another name than
/// `String.mk`, beside a `String.ofList` that forgets them. The literal is
/// written out with the function, so the constructor of `['a']` is not `"a"`:
/// the characters are compared one by one only below what a literal is
/// written out with.
#[test]
fn a_constructor_of_string_under_another_name_is_not_what_a_string_is() {
    let mut env = numbers();
    genuine_list(&mut env);
    declare(&mut env, axiom("Char", type0()));
    declare(&mut env, axiom("Char.ofNat", arrow(nat(), cnst("Char"))));
    let made = |code| apps(cnst("String.of"), [char_list(code)]);
    let string_type = || cnst("String");
    let constructors = vec![(nm("String.of"), arrow(chars(), string_type()))];
    family(&mut env, "String", type0(), 0, constructors);
    declare(
        &mut env,
        definition(
            "String.ofList",
            arrow(chars(), string_type()),
            lam(chars(), made(None)),
        ),
    );
    declare(
        &mut env,
        same("empty", string_type(), string("a"), made(None)),
    );
    refused(
        &mut env,
        same("a", string_type(), string("a"), made(Some(97))),
    );
}

/// An environment as a set of declarations.
struct Lookup<'e>(&'e Environment);

impl Declarations for Lookup<'_> {
    fn constant(&self, name: &Name) -> Option<Cow<'_, ConstantInfo>> {
        self.0.find(name).map(Cow::Borrowed)
    }
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

/// 2 ^ 64 + 1 = 18446744073709551617, by computation: the definition alone
/// would take 2 ^ 64 steps the other way round.
#[test]
fn an_operation_that_is_shown_to_be_the_kernels_is_computed() {
    let mut env = numbers();
    declare(&mut env, definition("Nat.add", binary(), addition()));
    assert_eq!(computed(&env, "Nat.add"), Some(LiteralOp::Add));
    assert_eq!(unrecognised(&env), None);
    let sum = apps(cnst("Nat.add"), [number(1), number(u64::MAX)]);
    let next = apps(cnst("Nat.succ"), [number(u64::MAX)]);
    declare(&mut env, same("t", nat(), sum, next));
}

/// `add_constant` takes the constants in any order: an operation that was there
/// before `Nat` is judged when `Nat` is.
#[test]
fn an_operation_declared_before_the_numbers_is_judged_with_them() {
    let mut made = numbers();
    declare(&mut made, definition("Nat.add", binary(), addition()));
    let mut env = Environment::new();
    for name in ["Nat.add", "Nat.rec", "Nat", "Nat.zero", "Nat.succ"] {
        assert_eq!(computed(&env, "Nat.add"), None, "before {name}");
        let ci = made.find(&nm(name)).unwrap_or_else(|| panic!("{name}"));
        env.add_constant(ci.clone())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    assert_eq!(computed(&env, "Nat.add"), Some(LiteralOp::Add));
    assert_eq!(unrecognised(&env), None);
}

/// Lean's kernel computes `Nat.add 2 3` by the name of the constant
/// (`src/kernel/type_checker.cpp:660`, `reduce_nat`).
#[test]
fn an_operation_that_differs_at_one_number_is_not_computed() {
    // `x + y` for every `y` but 6, where it is 0.
    let mut env = numbers();
    let step = lam(nat(), lam(nat(), apps(cnst("Nat.succ"), [v(0)])));
    let sum = nat_rec(nat(), v(1), step, v(0));
    let body = lam(nat(), lam(nat(), at_one_number(v(0), 6, number(0), sum)));
    declare(&mut env, definition("Nat.add", binary(), body));
    assert_eq!(computed(&env, "Nat.add"), None);
    let (operation, reason) = unrecognised(&env).expect("it is named");
    assert_eq!(operation, LiteralOp::Add);
    assert!(reason.contains("not shown to be"), "{reason}");
    let sum = |x, y| apps(cnst("Nat.add"), [number(x), number(y)]);
    declare(&mut env, same("right", nat(), sum(2, 3), number(5)));
    declare(&mut env, same("its_own", nat(), sum(2, 6), number(0)));
    refused(&mut env, same("t", nat(), sum(2, 6), number(8)));
}

#[test]
fn a_name_that_only_prints_like_an_operation_is_a_constant_like_any_other() {
    // `«Nat.add» x y := x`, one component, beside the real one.
    let mut env = numbers();
    declare(&mut env, definition("Nat.add", binary(), addition()));
    let flat = Name::str("Nat.add");
    let first = lam(nat(), lam(nat(), v(1)));
    let ci = definition_of(flat.clone(), binary(), first, DefinitionSafety::Safe);
    declare(&mut env, ci);
    assert_eq!(env.literal_facts().operation(&flat), None);
    let sum = || apps(constant(flat.clone()), [number(2), number(3)]);
    refused(&mut env, same("t", nat(), sum(), number(5)));
    declare(&mut env, same("its_own", nat(), sum(), number(2)));
}

/// The answers of `Nat.beq` and `Nat.ble` are constants of `Bool`: with the
/// constructors exchanged `true` stands for the first one, `false`.
#[test]
fn a_test_is_not_computed_where_bool_is_another() {
    for (constructors, exchanged) in [(["false", "true"], false), (["true", "false"], true)] {
        let mut env = Environment::new();
        genuine_nat(&mut env);
        let constructors = constructors
            .map(|leaf| (nm("Bool").append_str(leaf), boolean()))
            .to_vec();
        family(&mut env, "Bool", type0(), 0, constructors);
        let truth = |b: bool| cnst(if b { "Bool.true" } else { "Bool.false" });
        // `x ≤ y` by recursion on both.
        let to_bool = || arrow(nat(), boolean());
        let above = lam(
            nat(),
            nat_rec(
                boolean(),
                truth(false),
                lam(nat(), lam(boolean(), apps(v(3), [v(1)]))),
                v(0),
            ),
        );
        let step = lam(nat(), lam(to_bool(), above));
        let less = lam(
            nat(),
            nat_rec(to_bool(), lam(nat(), truth(true)), step, v(0)),
        );
        let ty = arrow(nat(), to_bool());
        declare(&mut env, definition("Nat.ble", ty, less));
        let known = computed(&env, "Nat.ble");
        assert_eq!(known, (!exchanged).then_some(LiteralOp::Ble));
        if exchanged {
            let (_, reason) = unrecognised(&env).expect("it is named");
            assert!(reason.contains("`Bool` is not Lean's"), "{reason}");
        }
        let test = |x, y| apps(cnst("Nat.ble"), [number(x), number(y)]);
        declare(&mut env, same("yes", boolean(), test(3, 7), truth(true)));
        declare(&mut env, same("no", boolean(), test(7, 3), truth(false)));
        refused(&mut env, same("t", boolean(), test(7, 3), truth(true)));
    }
}

/// The declaration that defines an operation does not see it computed: here
/// the definition of `Nat.add` is checked against a statement about itself.
#[test]
fn an_operation_is_not_computed_before_it_stands() {
    let mut env = numbers();
    let sum = apps(cnst("Nat.add"), [number(2), number(3)]);
    refused(&mut env, same("early", nat(), sum.clone(), number(5)));
    assert_eq!(computed(&env, "Nat.add"), None);
    declare(&mut env, definition("Nat.add", binary(), addition()));
    declare(&mut env, same("late", nat(), sum, number(5)));
}

#[test]
fn an_operation_that_is_no_definition_is_not_computed() {
    let opaque = ConstantInfo::Opaque(oxilean_kernel::OpaqueVal {
        common: ConstantVal {
            name: nm("Nat.add"),
            level_params: vec![],
            ty: binary(),
        },
        value: addition(),
        is_unsafe: false,
        all: vec![nm("Nat.add")],
    });
    for (ci, word) in [
        (axiom("Nat.add", binary()), "an axiom"),
        (opaque, "opaque"),
        (
            definition("Nat.add", arrow(nat(), nat()), lam(nat(), v(0))),
            "its type",
        ),
    ] {
        let mut env = numbers();
        declare(&mut env, ci);
        assert_eq!(computed(&env, "Nat.add"), None);
        let (_, reason) = unrecognised(&env).expect("it is named");
        assert!(reason.contains(word), "{reason}");
    }
}

/// An unsafe or partial definition need not end, and one that does not end has
/// every equation: nothing that rests on one is taken for an operation. (The
/// kernel's check refuses a safe definition over an unsafe one; `add_constant`
/// takes it as it is.)
#[test]
fn an_operation_that_rests_on_an_unsafe_constant_is_not_computed() {
    for safety in [DefinitionSafety::Unsafe, DefinitionSafety::Partial] {
        let mut env = numbers();
        declare(
            &mut env,
            definition_of(nm("Nat.add"), binary(), addition(), safety),
        );
        assert_eq!(computed(&env, "Nat.add"), None);
        let (_, reason) = unrecognised(&env).expect("it is named");
        assert!(reason.contains("unsafe or partial"), "{reason}");

        // `helper` is the addition itself, so only the flag speaks against it.
        let mut env = numbers();
        let helper = definition_of(nm("helper"), binary(), addition(), safety);
        let over = |f| lam(nat(), lam(nat(), apps(f, [v(1), v(0)])));
        env.add_constant(helper).unwrap_or_else(|e| panic!("{e}"));
        env.add_constant(definition("Nat.add", binary(), over(cnst("helper"))))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(computed(&env, "Nat.add"), None);
        let (_, reason) = unrecognised(&env).expect("it is named");
        assert!(
            reason.contains("rests on `helper`, which is unsafe or partial"),
            "{reason}"
        );
    }
    // The control: the same with a safe one.
    let mut env = numbers();
    declare(&mut env, definition("helper", binary(), addition()));
    let over = lam(nat(), lam(nat(), apps(cnst("helper"), [v(1), v(0)])));
    declare(&mut env, definition("Nat.add", binary(), over));
    assert_eq!(computed(&env, "Nat.add"), Some(LiteralOp::Add));
}

/// A judgement that runs into a cap of the reducer says "not recognised", and
/// the declaration after it has its own budget whole.
#[test]
fn an_operation_whose_judgement_is_cut_short_is_not_computed() {
    use oxilean_kernel::fuel;
    let mut env = numbers();
    // `x + y` behind a detour of 10 ^ 9 steps that ends at `y`.
    let detour = nat_rec(
        nat(),
        v(0),
        lam(nat(), lam(nat(), v(0))),
        number(1_000_000_000),
    );
    let value = lam(nat(), lam(nat(), apps(addition(), [v(1), detour])));
    fuel::set_budget(Some(1_000_000));
    let verdict = check_constant_info(&mut env, definition("Nat.add", binary(), value));
    let spent = (
        fuel::used(),
        fuel::is_exhausted(),
        fuel::reduction_limit_hit(),
    );
    fuel::set_budget(None);
    assert!(verdict.is_ok(), "{verdict:?}");
    assert!(spent.0 < 1_000, "{spent:?}");
    assert!(!spent.1 && !spent.2, "{spent:?}");
    assert_eq!(computed(&env, "Nat.add"), None);
    let (operation, reason) = unrecognised(&env).expect("it is named");
    assert_eq!(operation, LiteralOp::Add);
    assert!(reason.contains("not shown to be"), "{reason}");
}

/// `x + y`, where `y` stands behind a detour of 1,000 steps. Each step makes a
/// term with `leaves` leaves, a power of two, and throws it away. The leaves
/// all differ, so that no part of the term is shared and made once only.
fn addition_with_a_detour(leaves: u64) -> (Expr, Expr) {
    let first = || lam(nat(), lam(nat(), v(1)));
    let mut row: Vec<Expr> = (0..leaves)
        .map(|leaf| apps(first(), [v(0), number(leaf)]))
        .collect();
    while row.len() > 1 {
        let pairs = row.chunks(2);
        row = pairs
            .map(|pair| pair.iter().cloned().fold(first(), |f, a| apps(f, [a])))
            .collect();
    }
    let thrown_away = row.pop().unwrap_or_else(|| panic!("no leaves"));
    let step = apps(lam(nat(), v(1)), [thrown_away]);
    let detour = nat_rec(nat(), v(0), lam(nat(), lam(nat(), step)), number(1_000));
    let sum = apps(addition(), [v(1), detour.clone()]);
    (lam(nat(), lam(nat(), sum)), detour)
}

/// The same where the judgement has used its budget up and met no cap.
#[test]
fn an_operation_whose_judgement_needs_too_much_work_is_not_computed() {
    use oxilean_kernel::{fuel, Reducer};
    // The length of the detour is no hindrance: with cheap steps it is taken.
    let mut env = numbers();
    let (value, _) = addition_with_a_detour(1);
    declare(&mut env, definition("Nat.add", binary(), value));
    assert_eq!(computed(&env, "Nat.add"), Some(LiteralOp::Add));

    // With costly ones the budget of a judgement ends inside the detour.
    let mut env = numbers();
    let (value, detour) = addition_with_a_detour(4_096);
    let at_zero = apps(lam(nat(), detour), [number(0)]);
    fuel::set_budget(Some(20_000_000));
    let _ = Reducer::new().whnf_env(&at_zero, &env);
    let limits = (fuel::is_exhausted(), fuel::reduction_limit_hit());
    fuel::set_budget(None);
    assert_eq!(limits, (true, false));

    declare(&mut env, definition("Nat.add", binary(), value));
    assert_eq!(computed(&env, "Nat.add"), None);
    let (operation, reason) = unrecognised(&env).expect("it is named");
    assert_eq!(operation, LiteralOp::Add);
    assert!(reason.contains("not shown to be"), "{reason}");
}

/// A budget the caller has all but spent does not turn a genuine operation
/// into an unrecognised one: the judgement is the same whatever is left.
#[test]
fn the_callers_budget_does_not_decide_the_judgement() {
    use oxilean_kernel::fuel;
    let cost_within = |budget: u64| {
        let mut env = numbers();
        fuel::set_budget(Some(budget));
        let verdict = check_constant_info(&mut env, definition("Nat.add", binary(), addition()));
        let cost = fuel::used();
        fuel::set_budget(None);
        assert!(verdict.is_ok(), "{budget}: {verdict:?}");
        assert_eq!(computed(&env, "Nat.add"), Some(LiteralOp::Add), "{budget}");
        cost
    };
    // Enough for the declaration, and nothing over for the judgement of it.
    let cost = cost_within(1_000_000);
    assert_eq!(cost_within(cost + 1), cost);
}

// ---------------------------------------------------------------------------
// Declarations that go again
// ---------------------------------------------------------------------------

/// A group is declared whole or not at all, and its facts go with it.
#[test]
fn a_group_that_fails_takes_its_facts_back() {
    let mut env = numbers();
    let group = vec![
        definition("Nat.add", binary(), addition()),
        definition("wrong", nat(), type0()),
    ];
    assert!(check_constant_infos_atomic(&mut env, group).is_err());
    assert!(!env.contains(&nm("Nat.add")));
    assert_eq!(computed(&env, "Nat.add"), None);
    // What comes under the name next is judged for what it is.
    let first = lam(nat(), lam(nat(), v(1)));
    declare(&mut env, definition("Nat.add", binary(), first));
    assert_eq!(computed(&env, "Nat.add"), None);
    let sum = || apps(cnst("Nat.add"), [number(2), number(3)]);
    refused(&mut env, same("t", nat(), sum(), number(5)));
    declare(&mut env, same("its_own", nat(), sum(), number(2)));
    // And the other way round: a refused group leaves no complaint behind.
    let mut env = numbers();
    let group = vec![
        axiom("Nat.add", binary()),
        definition("wrong", nat(), type0()),
    ];
    assert!(check_constant_infos_atomic(&mut env, group).is_err());
    assert_eq!(unrecognised(&env), None);
}

#[test]
fn a_retracted_declaration_takes_its_facts_with_it() {
    let mut env = numbers();
    declare(&mut env, definition("Nat.add", binary(), addition()));
    env.retract(&[nm("Nat.add")])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(computed(&env, "Nat.add"), None);
    declare(&mut env, axiom("Nat.add", binary()));
    assert_eq!(computed(&env, "Nat.add"), None);
    env.retract(&[nm("Nat.add")])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(unrecognised(&env), None);

    // `Nat` cannot go while a literal stands on it without naming it.
    let quiet = apps(
        lam(type0(), lam(v(0), cnst("Bool.true"))),
        [nat(), number(5)],
    );
    declare(&mut env, definition("quiet", boolean(), quiet));
    let nat_names = ["Nat", "Nat.zero", "Nat.succ", "Nat.rec"].map(nm);
    assert!(env.retract(&nat_names).is_err());
    env.retract(&[nm("quiet")])
        .unwrap_or_else(|e| panic!("{e}"));
    env.retract(&nat_names).unwrap_or_else(|e| panic!("{e}"));
    no_numbers(&env);
}

// ---------------------------------------------------------------------------
// The builtin environment
// ---------------------------------------------------------------------------

/// Its names have one component and its operations no definition: they are
/// known because its own initialiser declared them, and a constant added
/// later under such a name is not.
#[test]
fn the_builtin_environment_is_known_by_what_built_it() {
    let mut env = Environment::new();
    init_builtin_env(&mut env).unwrap_or_else(|e| panic!("{e}"));
    let facts = env.literal_facts();
    assert_eq!(facts.operation(&Name::str("Nat.add")), Some(LiteralOp::Add));
    assert_eq!(facts.operation(&nm("Nat.add")), None);
    assert_eq!(facts.check_natural_numbers(), Ok(()));
    assert_eq!(facts.check_strings(), Ok(()));

    env.retract(&[Name::str("Nat.gcd")])
        .unwrap_or_else(|e| panic!("{e}"));
    let flat = axiom_of(Name::str("Nat.gcd"), binary());
    declare(&mut env, flat);
    let facts = env.literal_facts();
    assert_eq!(facts.operation(&Name::str("Nat.gcd")), None);

    // The same constants in an environment that somebody else filled.
    let mut other = Environment::new();
    declare(&mut other, axiom("Nat", type0()));
    for name in ["Nat.zero", "Nat.succ", "Nat.add"] {
        let ty = match name {
            "Nat.zero" => nat(),
            "Nat.succ" => arrow(nat(), nat()),
            _ => binary(),
        };
        declare(&mut other, axiom_of(Name::str(name), ty));
    }
    no_numbers(&other);
}
