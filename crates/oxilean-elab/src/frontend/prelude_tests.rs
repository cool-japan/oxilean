//! Tests of the prelude against the signatures real Lean 4.37 prints
//! (`tests/fixtures/prelude/lean-4.37-signatures.{lean,txt}`, written by `lean` on the `.lean`
//! file through the corpus's guarded runner).

use super::prelude::{build_prelude, LOGIC_NAMES};
use super::{elaborate_source, environment, DeclStatus, EnvSetup, FrontendOptions};
use oxilean_kernel::{BinderInfo, Environment, Expr, Name};

/// The Lean output, as recorded; `None` (after a message) when the crate was unpacked from its
/// published package, which leaves out `tests/fixtures` (GK-M14). Inside the repository a
/// missing file fails the test.
fn lean_output() -> Option<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = dir
        .join("tests")
        .join("fixtures")
        .join("prelude")
        .join("lean-4.37-signatures.txt");
    if !path.is_file() {
        let in_repository = std::fs::read_to_string(dir.join("../../Cargo.toml"))
            .is_ok_and(|t| t.contains("[workspace]") && t.contains("\"crates/oxilean-elab\""));
        if in_repository {
            panic!(
                "test data missing inside the repository: {}",
                path.display()
            );
        }
        eprintln!(
            "skipped: {} is not in the published package of oxilean-elab; run the tests from \
             the OxiLean repository",
            path.display()
        );
        return None;
    }
    Some(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

/// The Lean `#check` line of `name` (`@name…` or `name : …`).
fn lean_line<'a>(out: &'a str, name: &str) -> Option<&'a str> {
    out.lines().find(|l| {
        let l = l.strip_prefix('@').unwrap_or(l);
        l.starts_with(&format!("{name} :")) || l.starts_with(&format!("{name}.{{"))
    })
}

/// The binder infos of the leading Pi binders of `ty`.
fn binder_infos(ty: &Expr) -> Vec<BinderInfo> {
    let mut out = Vec::new();
    let mut cur = ty;
    while let Expr::Pi(bi, _, _, body) = cur {
        out.push(*bi);
        cur = body;
    }
    out
}

/// One expectation read off the Lean output: universe parameter count and the binder infos of
/// the leading binders (`{…}` implicit, `(…)` and arrows explicit).
struct Signature {
    name: &'static str,
    universes: usize,
    binders: &'static [BinderInfo],
}

const I: BinderInfo = BinderInfo::Implicit;
const D: BinderInfo = BinderInfo::Default;

/// Transcribed from `lean-4.37-signatures.txt`.
const SIGNATURES: &[Signature] = &[
    Signature {
        name: "True",
        universes: 0,
        binders: &[],
    },
    Signature {
        name: "True.intro",
        universes: 0,
        binders: &[],
    },
    Signature {
        name: "False",
        universes: 0,
        binders: &[],
    },
    Signature {
        name: "False.elim",
        universes: 1,
        binders: &[I, D],
    },
    Signature {
        name: "And",
        universes: 0,
        binders: &[D, D],
    },
    Signature {
        name: "And.intro",
        universes: 0,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "And.left",
        universes: 0,
        binders: &[I, I, D],
    },
    Signature {
        name: "And.right",
        universes: 0,
        binders: &[I, I, D],
    },
    Signature {
        name: "Or",
        universes: 0,
        binders: &[D, D],
    },
    Signature {
        name: "Or.inl",
        universes: 0,
        binders: &[I, I, D],
    },
    Signature {
        name: "Or.inr",
        universes: 0,
        binders: &[I, I, D],
    },
    Signature {
        name: "Or.elim",
        universes: 0,
        binders: &[I, I, I, D, D, D],
    },
    Signature {
        name: "Iff",
        universes: 0,
        binders: &[D, D],
    },
    Signature {
        name: "Iff.intro",
        universes: 0,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "Iff.mp",
        universes: 0,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "Iff.mpr",
        universes: 0,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "Exists",
        universes: 1,
        binders: &[I, D],
    },
    Signature {
        name: "Exists.intro",
        universes: 1,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "Not",
        universes: 0,
        binders: &[D],
    },
    Signature {
        name: "Ne",
        universes: 1,
        binders: &[I, D, D],
    },
    Signature {
        name: "rfl",
        universes: 1,
        binders: &[I, I],
    },
    Signature {
        name: "absurd",
        universes: 1,
        binders: &[I, I, D, D],
    },
    Signature {
        name: "sorryAx",
        universes: 1,
        binders: &[D, D],
    },
    Signature {
        name: "Lean.Name",
        universes: 0,
        binders: &[],
    },
    Signature {
        name: "Lean.Name.anonymous",
        universes: 0,
        binders: &[],
    },
    Signature {
        name: "Lean.Name.str",
        universes: 0,
        binders: &[D, D],
    },
    Signature {
        name: "Lean.Name.num",
        universes: 0,
        binders: &[D, D],
    },
];

#[test]
fn prelude_builds_and_has_every_logic_name() {
    let env = match build_prelude() {
        Ok(env) => env,
        Err(e) => panic!("prelude: {e}"),
    };
    for name in LOGIC_NAMES {
        assert!(env.find(&Name::str(*name)).is_some(), "{name} missing");
    }
    // The recursors of the inductive types are there too.
    for rec in [
        "True.rec",
        "False.rec",
        "And.rec",
        "Or.rec",
        "Iff.rec",
        "Exists.rec",
        "Lean.Name.rec",
    ] {
        assert!(env.find(&Name::str(rec)).is_some(), "{rec} missing");
    }
}

#[test]
fn signatures_match_lean() {
    let Some(out) = lean_output() else {
        return;
    };
    let env: Environment = match build_prelude() {
        Ok(env) => env,
        Err(e) => panic!("prelude: {e}"),
    };
    for sig in SIGNATURES {
        let line = lean_line(&out, sig.name)
            .unwrap_or_else(|| panic!("{} is not in the Lean output", sig.name));
        let lean_universes = if line.contains(&format!("{}.{{u_1, u_2}}", sig.name)) {
            2
        } else if line.contains(&format!("{}.{{u_1}}", sig.name)) {
            1
        } else {
            0
        };
        assert_eq!(
            lean_universes, sig.universes,
            "table vs Lean for {}: {line}",
            sig.name
        );
        let info = env
            .find(&Name::str(sig.name))
            .unwrap_or_else(|| panic!("{} not in the prelude", sig.name));
        assert_eq!(info.level_params().len(), sig.universes, "{}", sig.name);
        assert_eq!(
            binder_infos(info.ty()),
            sig.binders,
            "{}: {:?}",
            sig.name,
            info.ty()
        );
    }
}

/// Elaborates `src` in the prelude and returns the status of every command.
fn statuses(src: &str) -> Vec<(Option<String>, DeclStatus)> {
    let (mut env, failures) = environment(EnvSetup::Prelude);
    assert!(failures.is_empty(), "{failures:?}");
    let file = elaborate_source(src, &mut env, &FrontendOptions::default());
    file.decls
        .iter()
        .map(|d| (d.name.clone(), d.status))
        .collect()
}

#[test]
fn connectives_elaborate_with_their_lean_meaning() {
    let src = "\
theorem and_swap (p q : Prop) (h : p ∧ q) : q ∧ p := And.intro (And.right h) (And.left h)
theorem or_left (p q : Prop) (hp : p) : p ∨ q := Or.inl hp
theorem iff_refl' (p : Prop) : p ↔ p := Iff.intro (fun (h : p) => h) (fun (h : p) => h)
theorem zero_eq : Nat.zero = Nat.zero := rfl
theorem ex_zero (n : Nat) : Exists (fun (m : Nat) => Eq m n) := Exists.intro n (Eq.refl n)
theorem not_false' : Not False := fun (h : False) => h
theorem triv : True := True.intro
";
    let got = statuses(src);
    assert_eq!(got.len(), 7, "{got:?}");
    for (name, status) in &got {
        assert_eq!(*status, DeclStatus::Checked, "{name:?}: {got:?}");
    }
}

#[test]
fn a_wrong_proof_is_still_rejected() {
    let got = statuses("theorem bad (p q : Prop) (h : p ∧ q) : p := And.right h\n");
    assert_eq!(got.len(), 1);
    assert_ne!(got[0].1, DeclStatus::Checked, "{got:?}");
}

/// The clone a caller gets from [`environment`] must cost less than building the prelude (which
/// no longer carries the std helpers, R4-S1 of round 4), which is why that is built once per
/// thread. Prints both (`--nocapture`) for
/// the record.
#[test]
fn cloning_the_prelude_costs_less_than_building_it() {
    use std::time::Instant;
    const BUILDS: u32 = 5;
    const CLONES: u32 = 50;
    let start = Instant::now();
    let mut built = None;
    for _ in 0..BUILDS {
        let env = build_prelude().unwrap_or_else(|e| panic!("prelude: {e}"));
        built = Some(env);
    }
    let build = start.elapsed() / BUILDS;
    let Some(built) = built else {
        panic!("no prelude was built");
    };
    // The first call fills the per-thread cache; the following ones are clones.
    let first = super::prelude_environment().unwrap_or_else(|e| panic!("prelude: {e}"));
    assert_eq!(
        first.constant_names().count(),
        built.constant_names().count()
    );
    let start = Instant::now();
    for _ in 0..CLONES {
        let copy = super::prelude_environment().unwrap_or_else(|e| panic!("prelude: {e}"));
        std::hint::black_box(&copy);
    }
    let clone = start.elapsed() / CLONES;
    let constants = built.constant_names().count();
    eprintln!("prelude with std helpers: {constants} constants; build {build:?}, clone {clone:?}");
    assert!(
        clone < build,
        "cloning ({clone:?}) must be cheaper than building ({build:?})"
    );
}

/// `sorryAx` and `Lean.Name` have the declarations `#print` shows in real Lean: an axiom with one
/// universe parameter, and an inductive type with Lean's three constructors, whose literals the
/// kernel types (string and natural-number literals are what a `sorry` label is made of).
#[test]
fn sorry_support_matches_lean() {
    let Some(out) = lean_output() else {
        return;
    };
    assert!(
        out.contains("axiom sorryAx.{u} : (α : Sort u) → Bool → α"),
        "{out}"
    );
    for ctor in ["Lean.Name.anonymous", "Lean.Name.str", "Lean.Name.num"] {
        assert!(
            out.lines().any(|l| l.starts_with(&format!("{ctor} :"))),
            "{ctor} not in the Lean output"
        );
    }
    let env = build_prelude().unwrap_or_else(|e| panic!("prelude: {e}"));
    match env.find(&Name::str("sorryAx")) {
        Some(oxilean_kernel::ConstantInfo::Axiom(_)) => {}
        other => panic!("sorryAx must be an axiom, got {other:?}"),
    }
    let lean_ctors = ["Lean.Name.anonymous", "Lean.Name.str", "Lean.Name.num"];
    match env.find(&Name::str("Lean.Name")) {
        Some(oxilean_kernel::ConstantInfo::Inductive(ind)) => {
            let ctors: Vec<String> = ind.ctors.iter().map(|n| n.to_string()).collect();
            assert_eq!(ctors, lean_ctors, "constructors of Lean.Name");
        }
        other => panic!("Lean.Name must be an inductive type, got {other:?}"),
    }
    let mut checker = oxilean_kernel::TypeChecker::new(&env);
    let nat_lit = Expr::Lit(oxilean_kernel::Literal::Nat(4u64.into()));
    let str_lit = Expr::Lit(oxilean_kernel::Literal::Str("form".to_string()));
    let name = Expr::App(
        oxilean_kernel::Node::new(Expr::App(
            oxilean_kernel::Node::new(Expr::Const(Name::str("Lean.Name.num"), vec![])),
            oxilean_kernel::Node::new(Expr::App(
                oxilean_kernel::Node::new(Expr::App(
                    oxilean_kernel::Node::new(Expr::Const(Name::str("Lean.Name.str"), vec![])),
                    oxilean_kernel::Node::new(Expr::Const(
                        Name::str("Lean.Name.anonymous"),
                        vec![],
                    )),
                )),
                oxilean_kernel::Node::new(str_lit),
            )),
        )),
        oxilean_kernel::Node::new(nat_lit),
    );
    match checker.infer_type(&name) {
        Ok(ty) => assert_eq!(ty, Expr::Const(Name::str("Lean.Name"), vec![])),
        Err(e) => panic!("a Lean.Name literal must type-check: {e}"),
    }
}
