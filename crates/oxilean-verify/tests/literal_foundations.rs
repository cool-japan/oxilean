//! Files that prove something false through a literal or an operation on
//! literals, and files that only look like it: each through the library and
//! through the command.
//!
//! The kernel computes `Nat.add 2 3` to `5` and gives `5` the type `Nat`
//! without a look at a definition. It may do so only where the file declares
//! under these names what Lean's library declares
//! (`oxilean_kernel::literals`). The six committed files `Literal*.ndjson`
//! were all accepted by 0.1.7 and prove a false statement each; the other
//! files are made here from the declarations of Lean's own library
//! (`LiteralOps432`, `LiteralOps437`: what the fourteen operations rest on, in
//! Lean 4.32.0-rc1 and 4.37.0-rc1).

mod made_files;

use std::collections::HashSet;

use made_files::{
    apps, axiom, by_refl, closure, cnst, compare, constant, definition, fixture, lam, names, nat,
    nm, number, read, theorem, write, Run, Scratch,
};
use oxilean_export::{ExportDecl, Meta, ReplayOutcome, Replayer, Sharing, DEFAULT_DECL_FUEL};
use oxilean_kernel::{
    fuel, BinderInfo, DefinitionVal, Environment, Expr, Level, Literal, LiteralOp, Name, Node,
};

/// What the library says of declarations in their order.
struct Replay {
    outcomes: Vec<(String, ReplayOutcome)>,
    env: Environment,
}

impl Replay {
    fn of(decls: &[ExportDecl]) -> Self {
        let mut replayer = Replayer::new().unwrap_or_else(|e| panic!("{e}"));
        replayer.set_sharing(Sharing::Eqv);
        replayer.set_per_decl_fuel(Some(DEFAULT_DECL_FUEL));
        let outcomes = decls
            .iter()
            .map(|d| {
                let entry = replayer.replay(d);
                (d.primary_name().to_string(), entry.outcome)
            })
            .collect();
        fuel::set_budget(None);
        Self {
            outcomes,
            env: replayer.into_env(),
        }
    }

    /// The declarations that were not accepted, and why.
    fn refused(&self) -> Vec<(&str, String)> {
        self.outcomes
            .iter()
            .filter(|(_, outcome)| !outcome.is_checked())
            .map(|(name, outcome)| (name.as_str(), format!("{outcome:?}")))
            .collect()
    }

    fn operations(&self) -> Vec<LiteralOp> {
        let facts = self.env.literal_facts();
        facts.operations().map(|(_, op)| op).collect()
    }

    fn unrecognised(&self) -> Vec<LiteralOp> {
        let facts = self.env.literal_facts();
        facts.unrecognised().iter().map(|u| u.operation).collect()
    }
}

/// Replay `decls` through the library and as a file through the command, and
/// hold them against each other: the declarations `refused`, and no others,
/// are rejected.
fn judge(name: &str, meta: &Meta, decls: &[ExportDecl], refused: &[&str]) -> (Replay, Run) {
    let replay = Replay::of(decls);
    let by_library: Vec<&str> = replay.refused().iter().map(|(n, _)| *n).collect();
    assert_eq!(by_library, refused, "{name}: {:#?}", replay.refused());
    let file = Scratch::new(name, &write(meta, decls));
    let run = Run::of(&file.0, &[]);
    assert_eq!(run.code, i32::from(!refused.is_empty()), "{}", run.out);
    for n in refused {
        assert!(run.line(n).contains("rejected"), "{}", run.line(n));
    }
    let summary = format!(
        "{} verified · 0 unsupported · {} rejected",
        decls.len() - refused.len(),
        refused.len()
    );
    assert!(run.out.contains(&summary), "{name}:\n{}", run.out);
    (replay, run)
}

// ---------------------------------------------------------------------------
// The committed files
// ---------------------------------------------------------------------------

/// Each proves a false statement, and 0.1.7 answered `0 rejected` and exit
/// code 0 for each.
#[test]
fn a_file_that_proves_something_false_through_a_literal_is_rejected() {
    // (the file, the declarations that are rejected, a word of the reason)
    let cases: [(&str, &[&str], &str); 6] = [
        // `Nat := ∀ p : Prop, p`, `absurdity : ∀ p : Prop, p := 5`
        (
            "LiteralNatFalse",
            &["absurdity"],
            "`Nat` is declared, and not as an inductive type",
        ),
        // `axiom Nat : Prop`, `theorem absurdity : Nat := 5`
        (
            "LiteralNatAxiom",
            &["absurdity"],
            "`Nat` is declared, and not as an inductive type",
        ),
        (
            "LiteralStringFalse",
            &["absurdity"],
            "a string literal has no type here",
        ),
        // `«Nat.add» x y := x` and `«Nat.add» 2 3 = 5`
        ("LiteralFlatNatAdd", &["two_is_five_a", "five_is_two"], ""),
        // `«Bool.true» := false` and `Nat.beq 0 0 = false`
        ("LiteralFlatBoolTrue", &["zero_not_zero"], ""),
        // The constructor `String.mk` beside another `String.ofList`
        ("LiteralStringMk", &["falsehood"], ""),
    ];
    for (name, refused, word) in cases {
        let file = read(name);
        let replay = Replay::of(&file.decls);
        let by_library = replay.refused();
        let library_names: Vec<&str> = by_library.iter().map(|(n, _)| *n).collect();
        for limits in [&[][..], &["--limits", "corpus"][..]] {
            let run = Run::of(&fixture(name), limits);
            assert_eq!(run.code, 1, "{name}:\n{}", run.out);
            for n in &library_names {
                assert!(run.line(n).contains("rejected"), "{}", run.line(n));
                assert!(run.line(n).contains(word), "{}", run.line(n));
            }
            let summary = format!(
                "{} verified · 0 unsupported · {} rejected",
                file.decls.len() - library_names.len(),
                library_names.len()
            );
            assert!(run.out.contains(&summary), "{name}:\n{}", run.out);
        }
        for (_, outcome) in &by_library {
            assert!(outcome.contains(word), "{name}: {outcome}");
        }
        assert!(
            library_names.iter().all(|n| refused.contains(n)) && !library_names.is_empty(),
            "{name}: {library_names:?}"
        );
    }
}

/// The operations as two versions of Lean define them: every declaration
/// verifies, and all fourteen are recognised.
#[test]
fn the_operations_of_leans_library_are_recognised() {
    for name in ["LiteralOps432", "LiteralOps437"] {
        let file = read(name);
        let replay = Replay::of(&file.decls);
        assert_eq!(replay.refused(), vec![], "{name}");
        let mut operations = replay.operations();
        assert_eq!(operations.len(), 15, "{name}: {operations:?}");
        operations.retain(|op| *op != LiteralOp::Succ);
        let found: HashSet<LiteralOp> = operations.into_iter().collect();
        assert_eq!(found, LiteralOp::OF_LEAN.into_iter().collect(), "{name}");
        assert_eq!(replay.unrecognised(), vec![], "{name}");
        assert_eq!(replay.env.literal_facts().check_strings(), Ok(()), "{name}");

        let report = Scratch::new(&format!("{name}-report"), b"");
        let json = report.0.to_str().unwrap_or_else(|| panic!("{name}"));
        let run = Run::of(&fixture(name), &["--json", json]);
        assert_eq!(run.code, 0, "{}", run.out);
        assert!(!run.out.contains("not computed"), "{}", run.out);
        let text = std::fs::read_to_string(&report.0).unwrap_or_else(|e| panic!("{e}"));
        let text: String = text.split_whitespace().collect();
        assert!(text.contains("\"unrecognised_operations\":[]"), "{text}");
    }
}

// ---------------------------------------------------------------------------
// Another operation under a name of Lean's
// ---------------------------------------------------------------------------

/// The definition of the operation `op` in `decls`.
fn definition_in(decls: &[ExportDecl], op: LiteralOp) -> &DefinitionVal {
    decls
        .iter()
        .find_map(|d| match d {
            ExportDecl::Definition(v) if v.common.name == op.name() => Some(v),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {op:?}"))
}

/// A number no sample reaches, and for each operation a second argument with
/// which it has an answer worth asserting.
const LARGE: u64 = 1_000_000_007;

fn second(op: LiteralOp) -> u64 {
    match op {
        LiteralOp::Pow | LiteralOp::ShiftLeft | LiteralOp::ShiftRight => 1,
        LiteralOp::Beq | LiteralOp::Ble => LARGE,
        _ => 3,
    }
}

/// `op LARGE (second op)` and `op 7 2`, by arithmetic; `Err` for a test.
fn answers(op: LiteralOp) -> [Result<u64, bool>; 2] {
    let of = |x: u64, y: u64| {
        Ok(match op {
            LiteralOp::Add => x + y,
            LiteralOp::Sub => x - y,
            LiteralOp::Mul => x * y,
            LiteralOp::Div => x / y,
            LiteralOp::Mod => x % y,
            LiteralOp::Pow => x.pow(u32::try_from(y).unwrap_or(1)),
            LiteralOp::Gcd => {
                let (mut a, mut b) = (x, y);
                while a != 0 {
                    (a, b) = (b % a, a);
                }
                b
            }
            LiteralOp::Land => x & y,
            LiteralOp::Lor => x | y,
            LiteralOp::Xor => x ^ y,
            LiteralOp::ShiftLeft => x << y,
            LiteralOp::ShiftRight => x >> y,
            LiteralOp::Beq => return Err(x == y),
            LiteralOp::Ble => return Err(x <= y),
            other => panic!("{other:?}"),
        })
    };
    [of(LARGE, second(op)), of(7, 2)]
}

/// For each of the fourteen operations: the file's own definition, right for
/// every first argument but one large number, where it is another value. The
/// statement that would hold of the operation is rejected there, the one that
/// holds of the definition is verified, and so is a small one.
#[test]
fn an_operation_that_is_wrong_at_one_large_number_is_not_computed() {
    for version in ["LiteralOps432", "LiteralOps437"] {
        let file = read(version);
        for op in LiteralOp::OF_LEAN {
            let shown = op.name().to_string();
            // Which number is the large one is asked with a test that is not
            // the operation itself.
            let (test, exchanged) = if op == LiteralOp::Beq {
                ("Nat.ble", true)
            } else {
                ("Nat.beq", false)
            };
            let mut decls = closure(&file, &["Eq", test]);
            let known: HashSet<Name> = decls.iter().flat_map(names).collect();
            let rest = closure(&file, &[shown.as_str()]);
            decls.extend(
                rest.into_iter()
                    .filter(|d| names(d).iter().all(|n| !known.contains(n))),
            );
            let real = definition_in(&decls, op).clone();
            // The real operation under another name, then the wrong one.
            decls.retain(|d| d.primary_name() != op.name());
            let renamed = nm("Real.operation");
            decls.push(definition(
                renamed.clone(),
                real.common.ty.clone(),
                real.value.clone(),
            ));
            let [large, small] = answers(op);
            let truth = |b: bool| cnst(if b { "Bool.true" } else { "Bool.false" });
            let write = |answer: Result<u64, bool>| answer.map_or_else(truth, number);
            let wrong = match large {
                Ok(n) => Ok(n + 1),
                Err(b) => Err(!b),
            };
            let result = if large.is_ok() { nat() } else { cnst("Bool") };
            let one = vec![Level::succ(Level::zero())];
            let (x, y) = (Expr::BVar(1), Expr::BVar(0));
            let is_large = if exchanged {
                apps(cnst(test), [number(LARGE), x.clone()])
            } else {
                apps(cnst(test), [x.clone(), number(LARGE)])
            };
            let body = apps(
                Expr::Const(nm("Bool.rec"), one),
                [
                    lam("b", cnst("Bool"), result.clone()),
                    apps(constant(renamed), [x, y]),
                    write(wrong),
                    is_large,
                ],
            );
            let value = lam("x", nat(), lam("y", nat(), body));
            decls.push(definition(op.name(), real.common.ty.clone(), value));
            let applied = |x, y| apps(constant(op.name()), [number(x), number(y)]);
            decls.push(by_refl(
                "small",
                result.clone(),
                applied(7, 2),
                write(small),
            ));
            decls.push(by_refl(
                "its_own",
                result.clone(),
                applied(LARGE, second(op)),
                write(wrong),
            ));
            decls.push(by_refl(
                "boom",
                result,
                applied(LARGE, second(op)),
                write(large),
            ));
            let name = format!("{version}-{shown}");
            let (replay, run) = judge(&name, &file.meta, &decls, &["boom"]);
            assert_eq!(replay.unrecognised(), vec![op], "{name}");
            let named = format!("not computed  {shown}: ");
            assert!(run.out.contains(&named), "{name}:\n{}", run.out);
        }
    }
}

/// An axiom under the name of an operation says nothing about its values.
/// Lean's kernel computes it all the same.
#[test]
fn an_axiom_under_the_name_of_an_operation_is_not_computed() {
    let file = read("LiteralOps437");
    for op in LiteralOp::OF_LEAN {
        let shown = op.name().to_string();
        let ty = definition_in(&file.decls, op).common.ty.clone();
        let result = if answers(op)[1].is_ok() {
            "Nat"
        } else {
            "Bool"
        };
        let mut decls = closure(&file, &["Eq", "Nat", "Bool"]);
        decls.push(axiom(op.name(), ty));
        let answer = answers(op)[1]
            .map_or_else(|b| cnst(if b { "Bool.true" } else { "Bool.false" }), number);
        let applied = apps(constant(op.name()), [number(7), number(2)]);
        decls.push(by_refl("boom", cnst(result), applied, answer));
        let (replay, run) = judge(&format!("axiom-{shown}"), &file.meta, &decls, &["boom"]);
        assert_eq!(replay.unrecognised(), vec![op]);
        let named = format!("not computed  {shown}: it is an axiom");
        assert!(run.out.contains(&named), "{}", run.out);
    }
}

/// A name of one component that is printed like an operation, beside the real
/// one: it reduces by its definition, and nothing is said of the real one.
#[test]
fn a_name_that_only_prints_like_an_operation_is_not_computed() {
    let file = read("LiteralOps437");
    for op in LiteralOp::OF_LEAN {
        let shown = op.name().to_string();
        let mut decls = closure(&file, &["Eq", &shown]);
        let ty = definition_in(&decls, op).common.ty.clone();
        let flat = Name::str(shown.clone());
        let [_, small] = answers(op);
        let truth = |b: bool| cnst(if b { "Bool.true" } else { "Bool.false" });
        let write = |answer: Result<u64, bool>| answer.map_or_else(truth, number);
        let wrong = match small {
            Ok(n) => Ok(n + 1),
            Err(b) => Err(!b),
        };
        let result = if small.is_ok() { nat() } else { cnst("Bool") };
        let value = lam("x", nat(), lam("y", nat(), write(wrong)));
        decls.push(definition(flat.clone(), ty, value));
        let applied = || apps(constant(flat.clone()), [number(7), number(2)]);
        decls.push(by_refl("its_own", result.clone(), applied(), write(wrong)));
        decls.push(by_refl("boom", result, applied(), write(small)));
        let (replay, _) = judge(&format!("flat-{shown}"), &file.meta, &decls, &["boom"]);
        assert_eq!(replay.unrecognised(), vec![], "{shown}");
        assert!(replay.operations().contains(&op), "{shown}");
    }
}

/// The opaque strings of the kernel (`oxilean_kernel::add_opaque_strings`) are
/// not to be had from a file: one that declares `String` and its operations
/// with the same statements, under names of two components or of one, has
/// axioms, and nothing is computed.
#[test]
fn the_strings_of_a_file_are_its_own() {
    let file = read("LiteralOps437");
    let common = closure(&file, &["Eq", "Nat", "List"]);
    let arrow = |from: Expr, to: Expr| {
        Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(from),
            Node::new(to),
        )
    };
    let string = |s: &str| Expr::Lit(Literal::Str(s.to_string()));
    let ty = || cnst("String");
    let type0 = || Expr::Sort(Level::succ(Level::zero()));
    for (spelling, spell) in [
        ("two-components", nm as fn(&str) -> Name),
        ("one-component", |dotted: &str| Name::str(dotted)),
    ] {
        let (length, append) = (spell("String.length"), spell("String.append"));
        let chars = apps(Expr::Const(nm("List"), vec![Level::zero()]), [cnst("Char")]);
        let mut decls = common.clone();
        decls.push(axiom(nm("Char"), type0()));
        decls.push(axiom(nm("Char.ofNat"), arrow(nat(), cnst("Char"))));
        decls.push(axiom(nm("String"), type0()));
        decls.push(axiom(nm("String.mk"), arrow(chars, ty())));
        decls.push(axiom(length.clone(), arrow(ty(), nat())));
        decls.push(axiom(append.clone(), arrow(ty(), arrow(ty(), ty()))));
        let two = apps(constant(length), [string("ab")]);
        let ab = apps(constant(append), [string("a"), string("b")]);
        decls.push(by_refl("counted", nat(), two, number(2)));
        decls.push(by_refl("joined", ty(), ab, string("ab")));
        decls.push(by_refl("itself", ty(), string("ab"), string("ab")));
        let (replay, _) = judge(
            &format!("strings-{spelling}"),
            &file.meta,
            &decls,
            &["counted", "joined"],
        );
        let computed = replay.operations();
        assert!(!computed.contains(&LiteralOp::StringLength), "{spelling}");
        assert!(!computed.contains(&LiteralOp::StringAppend), "{spelling}");
    }
}

// ---------------------------------------------------------------------------
// The axioms a theorem rests on
// ---------------------------------------------------------------------------

/// The permitted axiom is `Classical.choice`, two components. An axiom
/// `«Classical.choice» : False` is another one, and shown as such: 0.1.7
/// refused it too, and printed the two alike.
#[test]
fn an_axiom_that_only_prints_like_a_permitted_one_is_not_permitted() {
    let file = read("LiteralOps437");
    let mut challenge = closure(&file, &["False"]);
    let mut solution = challenge.clone();
    challenge.push(axiom(nm("target"), cnst("False")));
    let flat = Name::str("Classical.choice");
    solution.push(axiom(flat.clone(), cnst("False")));
    solution.push(theorem("target", cnst("False"), constant(flat)));
    let run = compare("flat-choice", &file.meta, &challenge, &solution);
    assert_eq!(run.code, 3, "{}", run.out);
    assert!(run.out.contains("NOT ESTABLISHED"), "{}", run.out);
    assert!(run.out.contains("«Classical.choice»"), "{}", run.out);
}

/// A string stands on `Char.ofNat` and `String.ofList`, without a mention of
/// them. If one of these is an axiom, a theorem about a string rests on the
/// axiom: it is refused where all the axioms are permitted but that one.
#[test]
fn an_axiom_behind_a_literal_is_counted() {
    let file = read("LiteralOps437");
    let string_literal = || Expr::Lit(Literal::Str("a".to_string()));
    let mut common = closure(&file, &["Nat", "List"]);
    common.push(axiom(nm("Char"), Expr::Sort(Level::succ(Level::zero()))));
    let arrow = |from, to| {
        Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(from),
            Node::new(to),
        )
    };
    let list = Expr::Const(nm("List"), vec![Level::zero()]);
    let chars = apps(list, [cnst("Char")]);
    common.push(axiom(nm("Char.ofNat"), arrow(nat(), cnst("Char"))));
    common.push(axiom(nm("String"), Expr::Sort(Level::succ(Level::zero()))));
    common.push(axiom(nm("String.ofList"), arrow(chars, cnst("String"))));
    // `∀ p : String → Prop, p "a" → p "a"`
    let predicate = arrow(cnst("String"), Expr::Sort(Level::zero()));
    let of_a = |p| apps(Expr::BVar(p), [string_literal()]);
    let ty = arrow(predicate.clone(), arrow(of_a(0), of_a(1)));
    let value = lam("p", predicate, lam("h", of_a(0), Expr::BVar(0)));
    let mut challenge = common.clone();
    challenge.push(axiom(nm("target"), ty.clone()));
    let mut solution = common;
    solution.push(theorem("target", ty, value));
    let challenge = Scratch::new("behind-a-string", &write(&file.meta, &challenge));
    let solution = Scratch::new("behind-a-string-solution", &write(&file.meta, &solution));
    let path = challenge.0.to_str().unwrap_or_else(|| panic!("no path"));
    let permit = |axioms: &str| {
        let options = [
            "--compare",
            path,
            "--theorems",
            "target",
            "--axioms",
            axioms,
        ];
        Run::of(&solution.0, &options)
    };
    let run = permit("String,Char,Char.ofNat,String.ofList");
    assert_eq!(run.code, 0, "{}", run.out);
    for (permitted, behind) in [
        ("String,Char,String.ofList", "Char.ofNat"),
        ("String,Char,Char.ofNat", "String.ofList"),
    ] {
        let run = permit(permitted);
        assert_eq!(run.code, 3, "{behind}: {}", run.out);
        let named = |line: &str| line.contains("NOT PERMITTED") && line.contains(behind);
        assert!(run.out.lines().any(named), "{behind}: {}", run.out);
    }
}
