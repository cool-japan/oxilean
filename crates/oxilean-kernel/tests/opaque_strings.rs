//! The kernel's opaque strings ([`oxilean_kernel::add_opaque_strings`]): what
//! is computed on their literals, what is not, and where they are refused.

use oxilean_kernel::{
    add_inductive_family, add_opaque_strings, check_declaration, init_builtin_env, BinderInfo,
    Declaration, EnvError, Environment, Expr, InductiveSpec, Level, Literal, LiteralOp, Name, Node,
    OpaqueStringsError, ReducibilityHint, TypeChecker,
};

const FOUR: [&str; 4] = ["String", "String.mk", "String.length", "String.append"];

// ---------------------------------------------------------------------------
// Terms. Every name has one component, as those of the builtins.
// ---------------------------------------------------------------------------

fn cnst(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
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

fn length(s: Expr) -> Expr {
    apps(cnst("String.length"), [s])
}

fn append(a: Expr, b: Expr) -> Expr {
    apps(cnst("String.append"), [a, b])
}

/// `List.{0} Char`, or a function of `List` for characters.
fn of_chars(name: &str) -> Expr {
    apps(
        Expr::Const(Name::str(name), vec![Level::zero()]),
        [cnst("Char")],
    )
}

/// `String.mk [c, …]`: what `s` is where `String.mk` is its constructor.
fn written_out(s: &str) -> Expr {
    let list = s.chars().rev().fold(of_chars("List.nil"), |rest, c| {
        let character = apps(cnst("Char.ofNat"), [number(u64::from(u32::from(c)))]);
        apps(of_chars("List.cons"), [character, rest])
    });
    apps(cnst("String.mk"), [list])
}

// ---------------------------------------------------------------------------
// Declarations and environments
// ---------------------------------------------------------------------------

fn axiom(name: &str, ty: Expr) -> Declaration {
    Declaration::Axiom {
        name: Name::str(name),
        univ_params: vec![],
        ty,
    }
}

/// `theorem same : ∀ P : ty → Prop, P b → P a := fun P h => h`: `a` and `b`
/// are the same for the kernel. It needs no `Eq`.
fn same(ty: Expr, a: Expr, b: Expr) -> Declaration {
    let predicate = arrow(ty, prop());
    let holds = |index: u32, of: Expr| apps(Expr::BVar(index), [of]);
    Declaration::Theorem {
        name: Name::str("same"),
        univ_params: vec![],
        ty: arrow(predicate.clone(), arrow(holds(0, b.clone()), holds(1, a))),
        val: lam(predicate, lam(holds(0, b), Expr::BVar(0))),
    }
}

/// Whether the kernel accepts a theorem that says `a` and `b` are the same;
/// it gives one answer whichever side stands first.
fn are_the_same(env: &Environment, ty: &str, a: Expr, b: Expr) -> bool {
    let accepted = |a: &Expr, b: &Expr| {
        let theorem = same(cnst(ty), a.clone(), b.clone());
        check_declaration(&mut env.clone(), theorem).is_ok()
    };
    let answer = accepted(&a, &b);
    assert_eq!(answer, accepted(&b, &a), "{a:?} and {b:?}");
    answer
}

fn declare(env: &mut Environment, declaration: Declaration) {
    let name = declaration.name().clone();
    check_declaration(env, declaration).unwrap_or_else(|e| panic!("{name}: {e}"));
}

fn builtins() -> Environment {
    let mut env = Environment::new();
    init_builtin_env(&mut env).unwrap_or_else(|e| panic!("{e}"));
    env
}

/// Take `names` out, with everything that refers to them.
fn take_out(env: &mut Environment, names: &[&str]) {
    let mut gone: Vec<Name> = names.iter().map(|n| Name::str(*n)).collect();
    loop {
        match env.retract(&gone) {
            Ok(()) => return,
            Err(EnvError::StillReferenced { by, .. }) => gone.push(by),
            Err(e) => panic!("{e}"),
        }
    }
}

/// The builtins without `String` and all that is about it.
fn without_strings() -> Environment {
    let mut env = builtins();
    take_out(&mut env, &["String"]);
    for name in FOUR.iter().chain(&["String.beq", "String.rec"]) {
        assert!(!env.contains(&Name::str(*name)), "{name}");
    }
    env
}

fn opaque() -> Environment {
    let mut env = without_strings();
    add_opaque_strings(&mut env).unwrap_or_else(|e| panic!("{e}"));
    env
}

fn computed(env: &Environment, name: &str) -> Option<LiteralOp> {
    env.literal_facts().operation(&Name::str(name))
}

/// All that is known of an environment, to be compared.
fn shown(env: &Environment) -> (Vec<String>, String) {
    let mut constants: Vec<String> = env
        .constant_infos()
        .map(|(name, ci)| format!("{name:?} {ci:?} {:?}", env.get(name)))
        .collect();
    constants.sort();
    (constants, format!("{:?}", env.literal_facts()))
}

// ---------------------------------------------------------------------------
// What is computed
// ---------------------------------------------------------------------------

#[test]
fn the_two_operations_are_computed_on_literals() {
    let env = opaque();
    for (s, characters, bytes) in [
        ("", 0, 0),
        ("a", 1, 1),
        ("ab", 2, 2),
        ("é", 1, 2),
        ("e\u{301}", 2, 3),
        ("日本", 2, 6),
        ("😀x", 2, 5),
        ("a\0b", 3, 3),
    ] {
        assert_eq!(s.len(), bytes, "{s:?}");
        assert!(
            are_the_same(&env, "Nat", length(string(s)), number(characters)),
            "{s:?}"
        );
        for wrong in 0..8 {
            assert_eq!(
                are_the_same(&env, "Nat", length(string(s)), number(wrong)),
                wrong == characters,
                "{s:?} {wrong}"
            );
        }
    }
    for (a, b, both) in [
        ("", "", ""),
        ("a", "", "a"),
        ("", "a", "a"),
        ("a", "b", "ab"),
        ("日", "本", "日本"),
        ("e", "\u{301}", "e\u{301}"),
    ] {
        let sum = append(string(a), string(b));
        assert!(are_the_same(&env, "String", sum.clone(), string(both)));
        assert!(!are_the_same(&env, "String", sum, string("ba")));
    }
    // One inside the other.
    let nested = length(append(append(string("日"), string("b")), string("")));
    assert!(are_the_same(&env, "Nat", nested.clone(), number(2)));
    assert!(!are_the_same(&env, "Nat", nested, number(4)));
    // Nothing is known of what is not a literal.
    assert!(!are_the_same(
        &env,
        "Nat",
        length(written_out("ab")),
        number(2)
    ));
}

#[test]
fn exactly_the_two_operations_are_added() {
    let before = without_strings();
    let after = opaque();
    let names = |env: &Environment| -> Vec<String> {
        let mut names: Vec<String> = env
            .literal_facts()
            .operations()
            .map(|(name, op)| format!("{name:?} {op:?}"))
            .collect();
        names.sort();
        names
    };
    let known = names(&before);
    let added: Vec<String> = names(&after)
        .into_iter()
        .filter(|n| !known.contains(n))
        .collect();
    assert_eq!(names(&after).len(), known.len() + 2);
    assert_eq!(added.len(), 2, "{added:?}");
    assert_eq!(
        computed(&after, "String.length"),
        Some(LiteralOp::StringLength)
    );
    assert_eq!(
        computed(&after, "String.append"),
        Some(LiteralOp::StringAppend)
    );
    // The constants too: four more, each an axiom.
    let (constants, _) = shown(&before);
    let new: Vec<String> = shown(&after)
        .0
        .into_iter()
        .filter(|c| !constants.contains(c))
        .collect();
    assert_eq!(new.len(), 4, "{new:?}");
    for name in FOUR {
        let ci = after.find(&Name::str(name));
        assert!(ci.is_some_and(|ci| ci.is_axiom()), "{name}");
    }
}

#[test]
fn the_statements_are_those_of_the_builtins() {
    let (before, after) = (builtins(), opaque());
    for name in FOUR.map(Name::str) {
        let ty = |env: &Environment| env.find(&name).map(|ci| ci.ty().clone());
        assert!(ty(&after).is_some(), "{name}");
        assert_eq!(ty(&after), ty(&before), "{name}");
    }
}

// ---------------------------------------------------------------------------
// A literal is not written out
// ---------------------------------------------------------------------------

#[test]
fn a_literal_has_its_type_and_is_not_written_out() {
    let env = opaque();
    assert_eq!(env.literal_facts().check_strings(), Ok(()));
    let mut checker = TypeChecker::new(&env);
    let ty = checker.infer_type(&string("ab"));
    assert_eq!(ty.unwrap_or_else(|e| panic!("{e}")), cnst("String"));
    assert_eq!(checker.whnf(&string("ab")), string("ab"));
    for s in ["", "ab", "日本"] {
        assert!(!are_the_same(&env, "String", string(s), written_out(s)));
        assert!(are_the_same(&env, "String", string(s), string(s)));
    }
    assert!(!are_the_same(&env, "String", string("a"), string("b")));

    // It is where `String.mk` is the constructor.
    let env = builtins();
    for s in ["", "ab", "日本"] {
        assert!(are_the_same(&env, "String", string(s), written_out(s)));
    }
}

/// `String.ofList` is the function Lean's kernel writes a string out with. One
/// that is declared here, whatever it is, says nothing about the literals.
#[test]
fn a_function_declared_later_does_not_write_a_literal_out() {
    let mut env = opaque();
    declare(
        &mut env,
        Declaration::Definition {
            name: Name::str("String.ofList"),
            univ_params: vec![],
            ty: arrow(of_chars("List"), cnst("String")),
            val: lam(of_chars("List"), string("x")),
            hint: ReducibilityHint::Regular(1),
        },
    );
    let made = apps(cnst("String.ofList"), [of_chars("List.nil")]);
    assert!(are_the_same(&env, "String", made.clone(), string("x")));
    assert!(!are_the_same(&env, "String", made, string("")));
    assert!(!are_the_same(&env, "String", string("ab"), string("x")));
    assert!(!are_the_same(&env, "Nat", length(string("ab")), number(1)));
    assert!(are_the_same(&env, "Nat", length(string("ab")), number(2)));
}

// ---------------------------------------------------------------------------
// What is taken out is forgotten
// ---------------------------------------------------------------------------

#[test]
fn a_constant_declared_again_by_someone_else_is_an_axiom_like_any_other() {
    let two = || length(string("ab"));
    let ab = || append(string("a"), string("b"));

    let mut env = opaque();
    let text = cnst("String");
    take_out(&mut env, &["String.length"]);
    declare(
        &mut env,
        axiom("String.length", arrow(text.clone(), cnst("Nat"))),
    );
    assert_eq!(computed(&env, "String.length"), None);
    assert!(!are_the_same(&env, "Nat", two(), number(2)));
    assert!(are_the_same(&env, "String", ab(), string("ab")));

    // All four, with the very statements of the kernel.
    let mut env = opaque();
    let mut again: Vec<Declaration> = Vec::new();
    for name in FOUR {
        let declared = env.get(&Name::str(name)).cloned();
        again.push(declared.unwrap_or_else(|| panic!("{name}")));
    }
    take_out(&mut env, &["String"]);
    assert!(env.literal_facts().check_strings().is_err());
    for declaration in again {
        declare(&mut env, declaration);
    }
    assert_eq!(computed(&env, "String.length"), None);
    assert_eq!(computed(&env, "String.append"), None);
    assert!(!are_the_same(&env, "Nat", two(), number(2)));
    assert!(!are_the_same(&env, "String", ab(), string("ab")));

    // The kernel's own again.
    take_out(&mut env, &["String"]);
    add_opaque_strings(&mut env).unwrap_or_else(|e| panic!("{e}"));
    assert!(are_the_same(&env, "Nat", two(), number(2)));
}

/// `inductive String | mk : List Char → String`, as the builtins declare it.
fn genuine_strings(env: &mut Environment) {
    let constructor = arrow(of_chars("List"), cnst("String"));
    let spec = InductiveSpec::new(
        Name::str("String"),
        type0(),
        vec![(Name::str("String.mk"), constructor)],
    )
    .with_rec_name(Name::str("String.rec"));
    add_inductive_family(env, vec![], 0, vec![spec]).unwrap_or_else(|e| panic!("{e}"));
}

/// Whichever of the four goes first: once the others are gone too, a `String`
/// that is declared then is judged for what it is. Its literals are written
/// out, and no operation of the opaque strings is left.
#[test]
fn a_genuine_string_after_the_opaque_ones_is_judged_for_itself() {
    let text = || cnst("String");
    for first in FOUR {
        let mut env = opaque();
        take_out(&mut env, &[first]);
        assert_eq!(computed(&env, first), None, "{first}");
        // Without `String` or `String.mk` no string is left; without an
        // operation the rest is as it was.
        let is_type_gone = first == "String" || first == "String.mk";
        assert_eq!(env.literal_facts().check_strings().is_err(), is_type_gone);
        for operation in ["String.length", "String.append"] {
            let is_left = !is_type_gone && first != operation;
            assert_eq!(computed(&env, operation).is_some(), is_left, "{first}");
        }
        if !is_type_gone {
            assert!(!are_the_same(&env, "String", string("a"), written_out("a")));
        }

        if env.contains(&Name::str("String")) {
            take_out(&mut env, &["String"]);
        }
        genuine_strings(&mut env);
        assert_eq!(env.literal_facts().check_strings(), Ok(()), "{first}");
        for s in ["", "ab", "日本"] {
            assert!(are_the_same(&env, "String", string(s), written_out(s)));
        }
        assert!(!are_the_same(&env, "String", string("a"), written_out("b")));
        declare(&mut env, axiom("String.length", arrow(text(), cnst("Nat"))));
        declare(
            &mut env,
            axiom("String.append", arrow(text(), arrow(text(), text()))),
        );
        for operation in ["String.length", "String.append"] {
            assert_eq!(computed(&env, operation), None, "{first}");
        }
        assert!(!are_the_same(&env, "Nat", length(string("ab")), number(2)));
        let ab = append(string("a"), string("b"));
        assert!(!are_the_same(&env, "String", ab, string("ab")));
    }

    // `String.mk` alone, declared again by someone else: the literals are
    // written out with it, as with any `String.mk` that is declared.
    let mut env = opaque();
    take_out(&mut env, &["String.mk"]);
    declare(
        &mut env,
        axiom("String.mk", arrow(of_chars("List"), text())),
    );
    assert!(are_the_same(&env, "String", string("a"), written_out("a")));
    assert!(!are_the_same(&env, "Nat", length(string("ab")), number(2)));
}

/// `String.beq` is an operation of the builtins and not one of the opaque
/// strings: declared here it is not computed.
#[test]
fn a_third_operation_is_not_computed() {
    let mut env = opaque();
    let test = arrow(cnst("String"), arrow(cnst("String"), cnst("Bool")));
    declare(&mut env, axiom("String.beq", test));
    assert_eq!(computed(&env, "String.beq"), None);
    let equal = apps(cnst("String.beq"), [string("a"), string("a")]);
    assert!(!are_the_same(&env, "Bool", equal, cnst("Bool.true")));
}

#[test]
fn a_string_cannot_go_while_a_literal_stands_on_it() {
    let mut env = opaque();
    declare(
        &mut env,
        Declaration::Definition {
            name: Name::str("greeting"),
            univ_params: vec![],
            ty: cnst("String"),
            val: string("hello"),
            hint: ReducibilityHint::Regular(1),
        },
    );
    let four = FOUR.map(Name::str);
    assert!(matches!(
        env.retract(&four),
        Err(EnvError::StillReferenced { .. })
    ));
}

// ---------------------------------------------------------------------------
// Where the strings are refused
// ---------------------------------------------------------------------------

/// `add_opaque_strings` refuses `env` and leaves it as it was.
fn refused(env: &Environment) -> OpaqueStringsError {
    let mut tried = env.clone();
    let Err(error) = add_opaque_strings(&mut tried) else {
        panic!("the strings are added");
    };
    assert_eq!(shown(&tried), shown(env), "{error}");
    error
}

#[test]
fn a_name_that_is_taken_is_refused() {
    let taken = |name: &str| OpaqueStringsError::AlreadyDeclared(Name::str(name));
    assert_eq!(refused(&builtins()), taken("String"));
    assert_eq!(refused(&opaque()), taken("String"));
    for name in FOUR {
        let mut env = without_strings();
        declare(&mut env, axiom(name, cnst("Nat")));
        assert_eq!(refused(&env), taken(name));
        assert_eq!(
            refused(&env).to_string(),
            format!("`{name}` is declared already")
        );
    }
}

#[test]
fn an_environment_of_someone_else_is_refused() {
    assert_eq!(
        refused(&Environment::new()),
        OpaqueStringsError::NotTheBuiltins
    );
    // The declarations of the builtins, entered by hand.
    let builtins = without_strings();
    let mut other = Environment::new();
    for (_, ci) in builtins.constant_infos() {
        if !ci.is_quotient() {
            other
                .add_constant(ci.clone())
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }
    assert!(other.contains(&Name::str("List")));
    assert_eq!(refused(&other), OpaqueStringsError::NotTheBuiltins);
}

/// The types below the strings are judged as they are for any string.
#[test]
fn other_types_below_the_strings_are_refused() {
    let reason = |env: &Environment| match refused(env) {
        OpaqueStringsError::NoStringLiterals(reason) => reason,
        other => panic!("{other}"),
    };
    let nat = || cnst("Nat");
    let list = || arrow(type0(), type0());
    type Case = (&'static str, Vec<Declaration>, &'static str);
    let cases: Vec<Case> = vec![
        ("Nat", vec![], "`Nat` is not declared"),
        ("Nat", vec![axiom("Nat", type0())], "`Nat`"),
        ("List", vec![], "`List` is not declared"),
        ("List", vec![axiom("List", list())], "`List`"),
        ("Char", vec![], "`Char` is not declared"),
        ("Char", vec![axiom("Char", prop())], "`Char`"),
        ("Char.ofNat", vec![], "`Char.ofNat` is not declared"),
        (
            "Char.ofNat",
            vec![axiom("Char.ofNat", arrow(nat(), nat()))],
            "`Char.ofNat`",
        ),
    ];
    for (name, instead, expected) in cases {
        let mut env = without_strings();
        take_out(&mut env, &[name]);
        for declaration in instead {
            declare(&mut env, declaration);
        }
        let reason = reason(&env);
        let literal = if name == "Nat" {
            "a literal natural number has no type here"
        } else {
            "a string literal has no type here"
        };
        assert!(reason.contains(literal), "{name}: {reason}");
        assert!(reason.contains(expected), "{name}: {reason}");
    }
}
