//! `--compare`: a permitted axiom is a statement, not a name, and a challenge
//! has to say what its statements rest on. Each file here is made from
//! declarations of Lean's own library or is an export of the committed
//! fixtures; the command is run on it.
//!
//! Through 0.1.7 `axiom propext : False` with `theorem target : False :=
//! propext` was ESTABLISHED "from the permitted axioms".

mod made_files;

use made_files::{
    apps, axiom, by_refl, closure, cnst, compare, definition, fixture, lam, nm, read, theorem,
    write, Run, Scratch,
};
use oxilean_export::{ExportDecl, ExportFile, InductiveBundle};
use oxilean_kernel::{
    AxiomVal, BinderInfo, ConstantVal, ConstructorVal, Expr, InductiveVal, Level, Literal, Name,
    Node, RecursorRule, RecursorVal, TheoremVal,
};

fn pi(ty: Expr, body: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(ty),
        Node::new(body),
    )
}

fn v(index: u32) -> Expr {
    Expr::BVar(index)
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

/// The declaration of `name` in `decls`.
fn at(decls: &[ExportDecl], name: &str) -> usize {
    decls
        .iter()
        .position(|d| d.primary_name() == nm(name))
        .unwrap_or_else(|| panic!("no {name}"))
}

/// The record of `inductive name.{lparams} (params) : Prop | intro`, a type
/// whose one constructor asks for nothing, with the recursor the kernel makes
/// of it. The parameters are given by their types.
fn proved_by_nothing(name: &str, lparams: Vec<Name>, params: &[Expr]) -> ExportDecl {
    let count = u32::try_from(params.len()).unwrap_or_else(|e| panic!("{e}"));
    let (name, intro) = (nm(name), nm(name).append_str("intro"));
    let levels: Vec<Level> = lparams.iter().cloned().map(Level::param).collect();
    // `f` applied to the parameters, with `below` binders under them.
    let of_params = |f: &Name, below: u32| {
        (0..count)
            .rev()
            .fold(Expr::Const(f.clone(), levels.clone()), |f, i| {
                apps(f, [v(below + i)])
            })
    };
    let over_params = |make: fn(Expr, Expr) -> Expr, body: Expr| {
        params
            .iter()
            .rev()
            .fold(body, |body, ty| make(ty.clone(), body))
    };
    let common = |name: &Name, level_params: &[Name], ty: Expr| ConstantVal {
        name: name.clone(),
        level_params: level_params.to_vec(),
        ty,
    };
    // The kernel's name for the universe of the motive: the first that is free.
    let taken = lparams.contains(&Name::str("u"));
    let into = Name::str(if taken { "u_1" } else { "u" });
    let mut rec_params = vec![into.clone()];
    rec_params.extend(lparams.iter().cloned());
    let motive = pi(of_params(&name, 0), Expr::Sort(Level::param(into)));
    let minor = apps(v(0), [of_params(&intro, 1)]);
    let conclusion = pi(of_params(&name, 2), apps(v(2), [v(0)]));
    let rec_type = pi(motive.clone(), pi(minor.clone(), conclusion));
    ExportDecl::Inductive(InductiveBundle {
        types: vec![InductiveVal {
            common: common(&name, &lparams, over_params(pi, prop())),
            num_params: count,
            num_indices: 0,
            all: vec![name.clone()],
            ctors: vec![intro.clone()],
            num_nested: 0,
            is_rec: false,
            is_unsafe: false,
            is_reflexive: false,
            is_prop: true,
        }],
        ctors: vec![ConstructorVal {
            common: common(&intro, &lparams, over_params(pi, of_params(&name, 0))),
            induct: name.clone(),
            cidx: 0,
            num_params: count,
            num_fields: 0,
            is_unsafe: false,
        }],
        recs: vec![RecursorVal {
            common: common(
                &name.clone().append_str("rec"),
                &rec_params,
                over_params(pi, rec_type),
            ),
            all: vec![name.clone()],
            num_params: count,
            num_indices: 0,
            num_motives: 1,
            num_minors: 1,
            rules: vec![RecursorRule {
                ctor: intro.clone(),
                nfields: 0,
                rhs: over_params(fun, fun(motive, fun(minor, v(0)))),
            }],
            k: true,
            is_unsafe: false,
        }],
    })
}

fn fun(ty: Expr, body: Expr) -> Expr {
    lam("a", ty, body)
}

/// `False` as the target of a challenge that declares nothing else.
fn falsehood(file: &ExportFile) -> (Vec<ExportDecl>, Vec<ExportDecl>) {
    let base = closure(file, &["False"]);
    let mut challenge = base.clone();
    challenge.push(axiom(nm("target"), cnst("False")));
    (challenge, base)
}

fn established(run: &Run) {
    assert_eq!(run.code, 0, "{}", run.out);
    assert!(
        run.out.contains("compare verdict: ESTABLISHED"),
        "{}",
        run.out
    );
}

fn refused(run: &Run, reason: &str) {
    assert_eq!(run.code, 3, "{}", run.out);
    assert!(run.out.contains("0 rejected"), "{}", run.out);
    assert!(run.out.contains("NOT ESTABLISHED"), "{}", run.out);
    let line = run
        .out
        .lines()
        .find(|l| l.contains("NOT PERMITTED"))
        .unwrap_or_else(|| panic!("{}", run.out));
    assert!(line.contains(reason), "{line}");
}

/// Each of the three names over the statement `False`.
#[test]
fn a_permitted_name_over_another_statement_is_not_permitted() {
    let file = read("LiteralOps437");
    for name in ["propext", "Classical.choice", "Quot.sound"] {
        let (challenge, mut solution) = falsehood(&file);
        solution.push(axiom(nm(name), cnst("False")));
        solution.push(theorem("target", cnst("False"), cnst(name)));
        // `Quot.sound` with another statement is refused by the replay too.
        let run = compare(name, &file.meta, &challenge, &solution);
        assert_ne!(run.code, 0, "{}", run.out);
        assert!(!run.out.contains("verdict: ESTABLISHED"), "{}", run.out);
        if name != "Quot.sound" {
            refused(
                &run,
                &format!("{name} (its statement is not the one it has in Lean)"),
            );
        }
    }
}

/// The unsafe flag is part of an axiom.
#[test]
fn an_unsafe_axiom_is_not_leans() {
    let file = read("LiteralOps437");
    let mut base = closure(&file, &["propext"]);
    let i = at(&base, "propext");
    let ExportDecl::Axiom(genuine) = base.remove(i) else {
        panic!("propext is no axiom");
    };
    let mut challenge = base.clone();
    let ty = genuine.common.ty.clone();
    challenge.push(axiom(nm("target"), ty.clone()));
    let mut solution = base;
    solution.push(ExportDecl::Axiom(AxiomVal {
        is_unsafe: true,
        ..genuine
    }));
    solution.push(theorem("target", ty, cnst("propext")));
    let run = compare("unsafe-propext", &file.meta, &challenge, &solution);
    assert_ne!(run.code, 0, "{}", run.out);
    assert!(!run.out.contains("verdict: ESTABLISHED"), "{}", run.out);
}

/// `theorem target : T := ax` for the axiom `ax : T` of Lean, where the
/// challenge does not declare `ax`: the statement is known without it.
#[test]
fn leans_axioms_are_permitted_without_the_challenge() {
    let file = read("LiteralOps437");
    let quotients = read("QuotPartialApp");
    for (file, name) in [
        (&file, "propext"),
        (&file, "Classical.choice"),
        (&quotients, "Quot.sound"),
    ] {
        let mut solution = closure(file, &[name]);
        let i = at(&solution, name);
        let ExportDecl::Axiom(genuine) = solution[i].clone() else {
            panic!("{name} is no axiom");
        };
        let mut challenge = solution.clone();
        challenge.remove(i);
        let common = ConstantVal {
            name: nm("target"),
            ..genuine.common
        };
        let levels = common.level_params.iter().cloned().map(Level::param);
        let value = Expr::Const(nm(name), levels.collect());
        // `Classical.choice` states no proposition: a target has to be one.
        if name == "Classical.choice" {
            let one = Level::succ(Level::zero());
            let nonempty = |i| apps(Expr::Const(nm("Nonempty"), vec![one.clone()]), [i]);
            let ty = pi(Expr::Sort(one.clone()), pi(nonempty(v(0)), nonempty(v(1))));
            let chosen = apps(Expr::Const(nm(name), vec![one.clone()]), [v(1), v(0)]);
            let intro = Expr::Const(nm("Nonempty.intro"), vec![one.clone()]);
            let body = apps(intro, [v(1), chosen]);
            let value = lam("α", Expr::Sort(one.clone()), lam("h", nonempty(v(0)), body));
            challenge.push(axiom(nm("target"), ty.clone()));
            solution.push(theorem("target", ty, value));
        } else {
            challenge.push(ExportDecl::Axiom(AxiomVal {
                common: common.clone(),
                is_unsafe: false,
            }));
            solution.push(ExportDecl::Theorem(TheoremVal {
                all: vec![nm("target")],
                common,
                value,
            }));
        }
        let run = compare(
            &format!("genuine-{name}"),
            &file.meta,
            &challenge,
            &solution,
        );
        established(&run);
        assert!(
            run.out
                .contains(&format!("axioms used by the targets: {name} ")),
            "{}",
            run.out
        );
    }
}

/// Lean's `propext` over an `Iff` with a constructor that asks for nothing:
/// every proposition is `True` then, and `False` too.
#[test]
fn a_genuine_statement_over_a_counterfeit_type_is_not_permitted() {
    let file = read("LiteralOps437");

    // `Iff a b | intro`, without fields.
    let (challenge, mut solution) = falsehood(&file);
    solution.extend(closure(&file, &["Eq", "True"]));
    solution.push(proved_by_nothing("Iff", vec![], &[prop(), prop()]));
    let genuine = closure(&file, &["propext"]);
    solution.push(genuine[at(&genuine, "propext")].clone());
    // `propext Iff.intro : True = False`, and `Eq.rec` along it.
    let one = Level::succ(Level::zero());
    let (yes, no) = (|| cnst("True"), || cnst("False"));
    let proof = apps(
        cnst("propext"),
        [yes(), no(), apps(cnst("Iff.intro"), [yes(), no()])],
    );
    let eq = |a, b| apps(Expr::Const(nm("Eq"), vec![one.clone()]), [prop(), a, b]);
    let motive = lam("p", prop(), lam("h", eq(yes(), v(0)), v(1)));
    let value = apps(
        Expr::Const(nm("Eq.rec"), vec![Level::zero(), one.clone()]),
        [prop(), yes(), motive, cnst("True.intro"), no(), proof],
    );
    solution.push(theorem("target", no(), value));
    let run = compare("counterfeit-iff", &file.meta, &challenge, &solution);
    refused(&run, "propext (`Iff` is not Lean's");

    // `Nonempty α | intro`, without a field.
    let (challenge, mut solution) = falsehood(&file);
    let genuine = closure(&file, &["Classical.choice"]);
    let mut lparams = vec![Name::str("u")];
    if let ExportDecl::Axiom(a) = &genuine[at(&genuine, "Classical.choice")] {
        lparams.clone_from(&a.common.level_params);
    }
    let any = Expr::Sort(Level::param(lparams[0].clone()));
    solution.push(proved_by_nothing("Nonempty", lparams, &[any]));
    solution.push(genuine[at(&genuine, "Classical.choice")].clone());
    let at_prop = |name: &str| Expr::Const(nm(name), vec![Level::zero()]);
    let value = apps(
        at_prop("Classical.choice"),
        [no(), apps(at_prop("Nonempty.intro"), [no()])],
    );
    solution.push(theorem("target", no(), value));
    let run = compare("counterfeit-nonempty", &file.meta, &challenge, &solution);
    refused(&run, "Classical.choice (`Nonempty` is not Lean's");
}

/// An axiom named with `--axioms`: its statement is the challenge's, or it is
/// not known what was permitted.
#[test]
fn an_axiom_named_by_the_caller_must_stand_in_the_challenge() {
    let file = read("LiteralOps437");
    let (challenge, mut solution) = falsehood(&file);
    let mine = || axiom(nm("mine"), cnst("False"));
    solution.push(mine());
    solution.push(theorem("target", cnst("False"), cnst("mine")));
    let mut with_axiom = challenge.clone();
    with_axiom.insert(1, mine());
    let solution = Scratch::new("named-axiom-solution", &write(&file.meta, &solution));
    let run_on = |name: &str, challenge: &[ExportDecl], options: &[&str]| {
        let challenge = Scratch::new(name, &write(&file.meta, challenge));
        let path = challenge.0.to_str().unwrap_or_else(|| panic!("{name}"));
        let mut all = vec!["--compare", path, "--theorems", "target"];
        all.extend(options);
        Run::of(&solution.0, &all)
    };
    let run = run_on("not-named", &with_axiom, &[]);
    refused(&run, "mine");
    let run = run_on("named-and-stated", &with_axiom, &["--axioms", "mine"]);
    established(&run);
    let run = run_on("named-only", &challenge, &["--axioms", "mine"]);
    refused(&run, "mine (statement not compared");
}

/// The challenge's own standard axiom has to be the one of the export, as any
/// other declaration of it.
#[test]
fn an_axiom_that_differs_from_the_challenges_is_not_permitted() {
    let file = read("LiteralOps437");
    let genuine = closure(&file, &["propext", "False"]);
    let mut challenge = genuine.clone();
    challenge.push(axiom(nm("target"), cnst("False")));
    let mut solution = genuine;
    let i = at(&solution, "propext");
    solution[i] = axiom(nm("propext"), cnst("False"));
    // `False` stands before the axiom that names it now.
    solution.sort_by_key(|d| d.primary_name() == nm("propext"));
    solution.push(theorem("target", cnst("False"), cnst("propext")));
    let run = compare("differs", &file.meta, &challenge, &solution);
    refused(
        &run,
        "propext (its statement is not the one it has in Lean)",
    );
}

/// The part of the JSON report that names the axioms the challenge states
/// otherwise than Lean.
fn unlike_lean(run: &Run) -> &str {
    let member = "\"axioms_unlike_lean\"";
    let start = run
        .out
        .find(member)
        .unwrap_or_else(|| panic!("no {member} in {}", run.out));
    let end = run.out[start..]
        .find(']')
        .unwrap_or_else(|| panic!("{}", run.out));
    &run.out[start..=start + end]
}

/// A challenge may state an axiom of its own under one of the three names, and
/// permit it. The verdict stands, and the report says whose axiom it is.
#[test]
fn an_axiom_the_challenge_states_otherwise_than_lean_is_named_as_its_own() {
    let file = read("LiteralOps437");
    let own = |name: &str| format!("axiom {name}: the challenge's own statement, not Lean's (");
    let run_with = |challenge: &[ExportDecl], solution: &[ExportDecl], options: &[&str]| {
        let challenge = Scratch::new("own-axiom-challenge", &write(&file.meta, challenge));
        let solution = Scratch::new("own-axiom-solution", &write(&file.meta, solution));
        let path = challenge.0.to_str().unwrap_or_else(|| panic!("no path"));
        let options = [&["--compare", path, "--theorems", "target"], options].concat();
        Run::of(&solution.0, &options)
    };
    let none_named = |challenge: &[ExportDecl], solution: &[ExportDecl]| {
        let run = run_with(challenge, solution, &[]);
        established(&run);
        assert!(!run.out.contains("own statement"), "{}", run.out);
        let run = run_with(challenge, solution, &["-q", "--json", "-"]);
        assert_eq!(unlike_lean(&run).matches("name").count(), 0, "{}", run.out);
    };

    // `Quot.sound` over another statement is refused by the kernel.
    for name in ["propext", "Classical.choice"] {
        let mut challenge = closure(&file, &["False"]);
        challenge.push(axiom(nm(name), cnst("False")));
        let mut solution = challenge.clone();
        challenge.push(axiom(nm("target"), cnst("False")));
        solution.push(theorem("target", cnst("False"), cnst(name)));
        let run = run_with(&challenge, &solution, &[]);
        established(&run);
        let lines: Vec<&str> = run.out.lines().filter(|l| l.contains(&own(name))).collect();
        assert_eq!(lines.len(), 1, "{}", run.out);
        assert_eq!(run.out.matches("the challenge's own statement").count(), 1);
        let run = run_with(&challenge, &solution, &["-q", "--json", "-"]);
        assert_eq!(run.code, 0, "{}", run.err);
        let member = unlike_lean(&run);
        assert!(member.contains(&format!("\"{name}\"")), "{member}");
        assert!(member.contains("not the one it has in Lean"), "{member}");
        // A name that is not permitted is not one of these.
        let run = run_with(&challenge, &solution, &["--axioms", "other"]);
        assert_eq!(run.code, 3, "{}", run.out);
        assert!(!run.out.contains("own statement"), "{}", run.out);
    }

    // Lean's own axioms in the challenge.
    let quotients = read("QuotPartialApp");
    for (file, roots) in [
        (&file, &["propext", "Classical.choice"][..]),
        (&quotients, &["Quot.sound"][..]),
    ] {
        let mut solution = closure(file, roots);
        let ExportDecl::Axiom(genuine) = solution[at(&solution, roots[0])].clone() else {
            panic!("{} is no axiom", roots[0]);
        };
        let common = ConstantVal {
            name: nm("target"),
            ..genuine.common
        };
        let levels = common.level_params.iter().cloned().map(Level::param);
        let value = Expr::Const(nm(roots[0]), levels.collect());
        let mut challenge = solution.clone();
        challenge.push(ExportDecl::Axiom(AxiomVal {
            common: common.clone(),
            is_unsafe: false,
        }));
        solution.push(ExportDecl::Theorem(TheoremVal {
            all: vec![nm("target")],
            common,
            value,
        }));
        none_named(&challenge, &solution);
    }

    // A challenge without an axiom.
    let mut solution = closure(&file, &["True"]);
    let mut challenge = solution.clone();
    challenge.push(axiom(nm("target"), cnst("True")));
    solution.push(theorem("target", cnst("True"), cnst("True.intro")));
    none_named(&challenge, &solution);
}

// ---------------------------------------------------------------------------
// What a challenge has to declare
// ---------------------------------------------------------------------------

/// The challenge is refused: `target` rests on `missing`.
fn open(run: &Run, target: &str, missing: &str) {
    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(!run.out.contains("ESTABLISHED"), "{}", run.out);
    let reason = format!(
        "the statement of '{target}' rests on '{missing}', which the challenge does not declare"
    );
    assert!(run.err.contains(&reason), "{}", run.err);
}

/// Exports of the real exporter are complete: each is a challenge for itself.
/// `simple_add` states `2 + 3 = 5`, with literals; `Quot.sound` and the
/// quotient constants stand behind the statements of `QuotPartialApp`.
#[test]
fn an_export_of_lean_is_a_complete_challenge() {
    for (name, targets) in [
        ("simple_add", "simple_add"),
        ("QuotPartialApp", ""),
        ("CongruenceFirst", "CongruenceFirst.mod_stuck_divisor"),
    ] {
        let file = read(name);
        let theorems: Vec<String> = file
            .decls
            .iter()
            .filter(|d| matches!(d, ExportDecl::Theorem(_)))
            .map(|d| d.primary_name().to_string())
            .collect();
        let targets = if targets.is_empty() {
            theorems.join(",")
        } else {
            targets.to_string()
        };
        // Its own name is no axiom: what it uses is Lean's.
        let path = fixture(name);
        let challenge = path.to_str().unwrap_or_else(|| panic!("{name}"));
        let run = Run::of(&path, &["--compare", challenge, "--theorems", &targets]);
        if name == "CongruenceFirst" {
            // One declaration of this file is rejected, on purpose.
            assert_eq!(run.code, 1, "{}", run.out);
        } else {
            assert_eq!(run.code, 0, "{}", run.out);
        }
        assert!(run.out.contains("verdict: ESTABLISHED"), "{}", run.out);
    }
}

/// A statement with a string in it stands on `Char.ofNat` and
/// `String.ofList`, as the exporter writes them behind the string.
#[test]
fn a_statement_with_a_string_is_followed_to_what_the_string_stands_on() {
    let file = read("LiteralOps437");
    let base = closure(&file, &["Eq", "Char.ofNat", "String.ofList"]);
    let string = || Expr::Lit(Literal::Str("a".to_string()));
    let mut solution = base.clone();
    solution.push(by_refl("target", cnst("String"), string(), string()));
    let run = compare("string", &file.meta, &solution, &solution);
    established(&run);

    for name in ["Char.ofNat", "String.ofList"] {
        let mut challenge = solution.clone();
        challenge.remove(at(&challenge, name));
        let run = compare("string-open", &file.meta, &challenge, &solution);
        open(&run, "target", name);
    }
}

/// The same with a constant below an axiom that the challenge permits.
#[test]
fn an_axiom_of_the_challenge_has_to_say_what_it_means() {
    let file = read("LiteralOps437");
    let (mut challenge, mut solution) = falsehood(&file);
    challenge.push(axiom(nm("mine"), cnst("Meant")));
    solution.push(definition(nm("Meant"), prop(), cnst("False")));
    solution.push(axiom(nm("mine"), cnst("Meant")));
    solution.push(theorem("target", cnst("False"), cnst("mine")));
    let challenge = Scratch::new("vague-axiom", &write(&file.meta, &challenge));
    let solution = Scratch::new("vague-axiom-solution", &write(&file.meta, &solution));
    let path = challenge.0.to_str().unwrap_or_else(|| panic!("no path"));
    let options = [
        "--compare",
        path,
        "--theorems",
        "target",
        "--axioms",
        "mine",
    ];
    open(&Run::of(&solution.0, &options), "mine", "Meant");
}

/// The challenge states `target : Meant` and does not declare `Meant`; the
/// export defines it as something that is easy to prove.
#[test]
fn a_challenge_that_leaves_a_constant_open_is_refused() {
    let file = read("LiteralOps437");
    let mut solution = vec![definition(nm("Meant"), prop(), pi(prop(), pi(v(0), v(1))))];
    let proof = lam("p", prop(), lam("h", v(0), v(0)));
    solution.push(theorem("target", cnst("Meant"), proof));
    let challenge = [axiom(nm("target"), cnst("Meant"))];
    let run = compare("open", &file.meta, &challenge, &solution);
    open(&run, "target", "Meant");
    // Below a definition of the statement, too.
    let below = [
        definition(nm("Over"), prop(), cnst("Meant")),
        axiom(nm("target"), cnst("Over")),
    ];
    let mut solution_below = solution;
    solution_below.insert(1, definition(nm("Over"), prop(), cnst("Meant")));
    if let Some(ExportDecl::Theorem(t)) = solution_below.last_mut() {
        t.common.ty = cnst("Over");
    }
    let run = compare("open-below", &file.meta, &below, &solution_below);
    open(&run, "target", "Meant");
    // The control: a challenge that says what it means.
    let mut complete = solution_below.clone();
    complete.pop();
    complete.push(axiom(nm("target"), cnst("Over")));
    let run = compare("complete", &file.meta, &complete, &solution_below);
    established(&run);
}
