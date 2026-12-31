//! A file that proves `False` through a check cut short by the per-declaration
//! deadline. It is generated here: a proposition `S` with a data field, a
//! family of definitions that read the datum out of a proof, and for each of
//! them the proof of `False` it gives. They differ in leading `let`s only,
//! which move the point of the check where the deadline is seen.
//!
//! Without a deadline every one of the definitions is rejected. With one, a
//! definition may be reported unsupported; neither it nor what follows from
//! it is ever verified.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use oxilean_export::{
    write_export, ExportDecl, InductiveBundle, KernelRecords, Meta, Replayer, WriteOptions,
};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::{
    check_and_derive_family_nested, restore_nested, BinderInfo, ConstantInfo, ConstantVal,
    DefinitionSafety, DefinitionVal, Expr, InductiveSpec, Level, Name, Node, ReducibilityHint,
    TheoremVal,
};
use oxilean_verify::{verify_stream, FileReport, Verdict, VerifyOptions};

/// How many definitions the file has: one more `let` in each.
const PADDINGS: usize = 600;

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn one() -> Level {
    Level::succ(Level::zero())
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn cnst_at(s: &str, levels: Vec<Level>) -> Expr {
    Expr::Const(n(s), levels)
}

fn app(f: Expr, args: &[Expr]) -> Expr {
    args.iter()
        .fold(f, |f, a| Expr::App(Node::new(f), Node::new(a.clone())))
}

fn pi(name: &str, dom: Expr, cod: Expr) -> Expr {
    Expr::Pi(BinderInfo::Default, n(name), Node::new(dom), Node::new(cod))
}

fn lam(name: &str, dom: Expr, body: Expr) -> Expr {
    Expr::Lam(
        BinderInfo::Default,
        n(name),
        Node::new(dom),
        Node::new(body),
    )
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

fn type0() -> Expr {
    Expr::Sort(one())
}

fn common(name: &str, ty: Expr) -> ConstantVal {
    ConstantVal {
        name: n(name),
        level_params: vec![],
        ty,
    }
}

fn theorem(name: &str, ty: Expr, value: Expr) -> ExportDecl {
    ExportDecl::Theorem(TheoremVal {
        common: common(name, ty),
        value,
        all: vec![n(name)],
    })
}

/// The declarations of the file so far, each held by the kernel without a
/// budget when it is added.
struct File {
    decls: Vec<ExportDecl>,
    replayer: Replayer,
}

impl File {
    fn new() -> Self {
        Self {
            decls: Vec::new(),
            replayer: Replayer::new().unwrap_or_else(|e| panic!("replayer: {e}")),
        }
    }

    /// Add a block of one type, as the kernel derives it, with its recursors
    /// under the names Lean's kernel gives them (`T.rec`, `T.rec_1`, …).
    fn inductive(
        &mut self,
        lparams: &[&str],
        nparams: u32,
        name: &str,
        ty: Expr,
        ctors: &[(&str, Expr)],
    ) {
        let spec = InductiveSpec::new(
            n(name),
            ty,
            ctors.iter().map(|(c, t)| (n(c), t.clone())).collect(),
        );
        let lparams: Vec<Name> = lparams.iter().map(|p| n(p)).collect();
        let (made, expanded) =
            check_and_derive_family_nested(self.replayer.env(), &lparams, nparams, &[spec])
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let made = match expanded {
            Some(expanded) => restore_nested(made, &expanded),
            None => made,
        };
        let mut bundle = InductiveBundle {
            types: vec![],
            ctors: vec![],
            recs: vec![],
        };
        for ci in made.into_constant_infos() {
            match ci {
                ConstantInfo::Inductive(v) => bundle.types.push(v),
                ConstantInfo::Constructor(v) => bundle.ctors.push(v),
                ConstantInfo::Recursor(v) => bundle.recs.push(v),
                other => panic!("not part of a family: {other:?}"),
            }
        }
        let names: Vec<(Name, Name)> = bundle
            .recs
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let last = match i {
                    0 => "rec".to_string(),
                    i => format!("rec_{i}"),
                };
                (r.common.name.clone(), Name::mk_str(n(name), last))
            })
            .collect();
        let renamed = |e: &Expr| {
            replace_expr(e, &mut |sub, _| match sub {
                Expr::Const(c, levels) => names
                    .iter()
                    .find(|(from, _)| from == c)
                    .map(|(_, to)| Expr::Const(to.clone(), levels.clone())),
                _ => None,
            })
        };
        for (r, (_, lean)) in bundle.recs.iter_mut().zip(&names) {
            r.common.name = lean.clone();
            r.common.ty = renamed(&r.common.ty);
            for rule in &mut r.rules {
                rule.rhs = renamed(&rule.rhs);
            }
        }
        let decl = ExportDecl::Inductive(bundle);
        let outcome = self.replayer.replay(&decl).outcome;
        assert!(outcome.is_checked(), "{name}: {outcome:?}");
        self.decls.push(decl);
    }

    /// `Bool`, `False`, `True`, `Eq`, the container `W`, and `S`: a
    /// proposition with a data field, whose level is not written `0`.
    fn prelude(&mut self) {
        let b = Expr::BVar;
        self.inductive(
            &[],
            0,
            "Bool",
            type0(),
            &[("Bool.false", cnst("Bool")), ("Bool.true", cnst("Bool"))],
        );
        self.inductive(&[], 0, "False", prop(), &[]);
        self.inductive(&[], 0, "True", prop(), &[("True.intro", cnst("True"))]);
        let u = Level::param(n("u"));
        let sort = Expr::Sort(u.clone());
        self.inductive(
            &["u"],
            2,
            "Eq",
            pi("α", sort.clone(), pi("a", b(0), pi("b", b(1), prop()))),
            &[(
                "Eq.refl",
                pi(
                    "α",
                    sort,
                    pi("a", b(0), app(cnst_at("Eq", vec![u]), &[b(1), b(0), b(0)])),
                ),
            )],
        );
        let w = |p: Expr| app(cnst("W"), &[p]);
        self.inductive(
            &[],
            1,
            "W",
            pi("p", prop(), prop()),
            &[
                ("W.none", pi("p", prop(), w(b(0)))),
                ("W.some", pi("p", prop(), pi("h", b(0), w(b(1))))),
            ],
        );
        self.inductive(
            &[],
            0,
            "S",
            Expr::Sort(Level::imax(one(), Level::zero())),
            &[(
                "S.mk",
                pi("x", cnst("Bool"), pi("w", w(cnst("S")), cnst("S"))),
            )],
        );
    }

    /// `f<p> : S → Bool := fun h => let x := true; …; h.0`, with `p` `let`s;
    /// `h<p> : f<p> (mk true) = f<p> (mk false) := rfl`, by proof
    /// irrelevance; and `bad<p> : False`, by transport along `h<p>`.
    fn proof_of_false(&mut self, p: usize) {
        let bool_ = || cnst("Bool");
        let index = u32::try_from(p).unwrap_or_else(|e| panic!("{e}"));
        let body = (0..p).fold(
            Expr::Proj(n("S"), 0, Node::new(Expr::BVar(index))),
            |body, _| {
                Expr::Let(
                    n("x"),
                    Node::new(bool_()),
                    Node::new(cnst("Bool.true")),
                    Node::new(body),
                )
            },
        );
        let f = format!("f{p}");
        self.decls.push(ExportDecl::Definition(DefinitionVal {
            common: common(&f, pi("h", cnst("S"), bool_())),
            value: lam("h", cnst("S"), body),
            hints: ReducibilityHint::Abbrev,
            safety: DefinitionSafety::Safe,
            all: vec![n(&f)],
        }));

        let eq = |x: Expr, y: Expr| app(cnst_at("Eq", vec![one()]), &[bool_(), x, y]);
        let of = |datum: &str| {
            let none = app(cnst("W.none"), &[cnst("S")]);
            app(cnst(&f), &[app(cnst("S.mk"), &[cnst(datum), none])])
        };
        let (left, right) = (of("Bool.true"), of("Bool.false"));
        let h = format!("h{p}");
        self.decls.push(theorem(
            &h,
            eq(left.clone(), right),
            app(cnst_at("Eq.refl", vec![one()]), &[bool_(), left]),
        ));

        // fun b _ => Bool.rec (fun _ => Prop) False True b
        let motive = lam(
            "b",
            bool_(),
            lam(
                "e",
                eq(cnst("Bool.true"), Expr::BVar(0)),
                app(
                    cnst_at("Bool.rec", vec![one()]),
                    &[
                        lam("_", bool_(), prop()),
                        cnst("False"),
                        cnst("True"),
                        Expr::BVar(1),
                    ],
                ),
            ),
        );
        self.decls.push(theorem(
            &format!("bad{p}"),
            cnst("False"),
            app(
                cnst_at("Eq.rec", vec![Level::zero(), one()]),
                &[
                    bool_(),
                    cnst("Bool.true"),
                    motive,
                    cnst("True.intro"),
                    cnst("Bool.false"),
                    cnst(&h),
                ],
            ),
        ));
    }

    fn written(self) -> Vec<u8> {
        let mut records = KernelRecords::new(Meta {
            exporter_name: "lean4export".into(),
            exporter_version: "3.1.0".into(),
            lean_githash: String::new(),
            lean_version: "4.37.0".into(),
            format_version: "3.1.0".into(),
        });
        let selection: Vec<usize> = self
            .decls
            .iter()
            .map(|d| {
                records
                    .add_decl(d)
                    .unwrap_or_else(|e| panic!("{}: {e}", d.primary_name()))
            })
            .collect();
        let mut out = Vec::new();
        write_export(
            &records.finish(),
            &selection,
            WriteOptions::default(),
            &mut out,
        )
        .unwrap_or_else(|e| panic!("write: {e}"));
        out
    }
}

fn file_with(paddings: std::ops::Range<usize>) -> Vec<u8> {
    let mut file = File::new();
    file.prelude();
    for p in paddings {
        file.proof_of_false(p);
    }
    file.written()
}

fn verify(bytes: &[u8], budget: Option<Duration>) -> (FileReport, Vec<(String, Verdict)>) {
    let mut events = Vec::new();
    let report = verify_stream(
        bytes,
        "test",
        VerifyOptions {
            per_decl_time_budget: budget,
            ..VerifyOptions::default()
        },
        |event| events.push((event.name.clone(), event.verdict.clone())),
    )
    .unwrap_or_else(|e| panic!("the file is not read: {e}"));
    (report, events)
}

/// The terms are deep; writing, reading and checking them recurse.
fn on_a_large_stack(f: impl FnOnce() + Send + 'static) {
    let run = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(f)
        .unwrap_or_else(|e| panic!("thread: {e}"));
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

/// Whether `name` is one of the family `stem<p>`.
fn of_family(name: &str, stem: &str) -> bool {
    name.strip_prefix(stem)
        .is_some_and(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
}

#[test]
fn no_definition_that_reads_data_out_of_a_proof_is_verified_without_a_deadline() {
    on_a_large_stack(|| {
        let (_, events) = verify(&file_with(0..PADDINGS), None);
        for (name, verdict) in &events {
            if of_family(name, "f") {
                assert!(
                    matches!(verdict, Verdict::Rejected { reason }
                        if reason.contains("data cannot be projected out of a proof")),
                    "{name}: {verdict:?}"
                );
            } else if of_family(name, "h") || of_family(name, "bad") {
                assert!(
                    !matches!(verdict, Verdict::Verified { .. }),
                    "{name}: {verdict:?}"
                );
            } else {
                assert!(
                    matches!(verdict, Verdict::Verified { .. }),
                    "{name}: {verdict:?}"
                );
            }
        }
        assert_eq!(events.len(), 6 + 3 * PADDINGS);
    });
}

/// A deadline that has passed when a declaration begins has passed when it
/// ends: nothing is verified under it, a proof of `False` least of all.
#[test]
fn no_proof_of_false_is_verified_under_a_deadline() {
    on_a_large_stack(|| {
        let (report, events) = verify(&file_with(0..PADDINGS), Some(Duration::ZERO));
        let verified = |stem: &str| -> Vec<&str> {
            events
                .iter()
                .filter(|(name, v)| of_family(name, stem) && matches!(v, Verdict::Verified { .. }))
                .map(|(name, _)| name.as_str())
                .collect()
        };
        assert!(
            verified("f").is_empty() && verified("bad").is_empty(),
            "read out of a proof: {:?}; proofs of False: {:?}",
            verified("f"),
            verified("bad")
        );
        assert_eq!(
            report.summary.verified, 0,
            "a declaration was verified after its deadline"
        );
    });
}

/// The same file through the command-line tool, without a deadline: exit code
/// 1, and the definition is named as rejected.
#[test]
fn the_tool_rejects_a_definition_that_reads_data_out_of_a_proof() {
    let mut path: PathBuf = std::env::temp_dir();
    path.push(format!(
        "oxilean-verify-cut-short-{}.ndjson",
        std::process::id()
    ));
    std::fs::write(&path, file_with(0..1)).unwrap_or_else(|e| panic!("{e}"));
    let out = Command::new(env!("CARGO_BIN_EXE_oxilean-verify"))
        .args(["--no-color", "--decl-timeout", "none"])
        .arg(&path)
        .output();
    let removed = std::fs::remove_file(&path);
    let out = out.unwrap_or_else(|e| panic!("oxilean-verify: {e}"));
    removed.unwrap_or_else(|e| panic!("{e}"));
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    let line = text
        .lines()
        .find(|l| l.split_whitespace().any(|w| w == "f0"))
        .unwrap_or_else(|| panic!("no line for f0: {text}"));
    assert!(
        line.contains("rejected") && line.contains("data cannot be projected out of a proof"),
        "{line}"
    );
}
