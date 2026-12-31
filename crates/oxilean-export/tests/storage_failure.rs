//! The replay over an environment that cannot read one of its constants
//! (`KernelEnv::storage_failure`; the library's `FileEnv` with a damaged or
//! vanished cache file): the record is a named `unsupported`, neither checked
//! nor rejected, nothing of it is added, and the same holds for the records
//! after it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use oxilean_export::{
    replay_decl, ExportDecl, InductiveBundle, ReplayOutcome, Replayer, STORAGE_FAILURE,
};
use oxilean_kernel::declaration::{AxiomVal, DefinitionSafety, DefinitionVal};
use oxilean_kernel::env::quot_lean::quot_constants;
use oxilean_kernel::env::{canonical_quot_sound_type, quot_sound_name};
use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{
    fuel, BinderInfo, Checked, ConstantInfo, ConstantVal, EnvError, Environment, Expr, KernelEnv,
    KernelEnvMut, Level, LiteralFacts, Name, Node, ReducibilityHint,
};

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}

fn binder(bi: BinderInfo, name: &str, dom: Expr, cod: Expr) -> Expr {
    Expr::Pi(bi, n(name), Node::new(dom), Node::new(cod))
}

fn pi(name: &str, dom: Expr, cod: Expr) -> Expr {
    binder(BinderInfo::Default, name, dom, cod)
}

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn common(name: &str, ty: Expr) -> ConstantVal {
    ConstantVal {
        name: n(name),
        level_params: vec![],
        ty,
    }
}

fn axiom(name: &str, ty: Expr) -> ExportDecl {
    ExportDecl::Axiom(AxiomVal {
        common: common(name, ty),
        is_unsafe: false,
    })
}

fn definition(name: &str, ty: Expr, value: Expr) -> ExportDecl {
    ExportDecl::Definition(DefinitionVal {
        common: common(name, ty),
        value,
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
        all: vec![n(name)],
    })
}

/// The records of the block `decl`, as the kernel makes them over `env`.
fn bundle(env: &dyn KernelEnv, decl: &InductiveDecl) -> ExportDecl {
    let made = add_inductive(env, decl).unwrap_or_else(|e| panic!("{e:?}"));
    let mut out = InductiveBundle {
        types: vec![],
        ctors: vec![],
        recs: vec![],
    };
    for ci in made.into_constants() {
        match ci {
            ConstantInfo::Inductive(v) => out.types.push(v),
            ConstantInfo::Constructor(v) => out.ctors.push(v),
            ConstantInfo::Recursor(v) => out.recs.push(v),
            other => panic!("{other:?}"),
        }
    }
    ExportDecl::Inductive(out)
}

fn eq_decl() -> InductiveDecl {
    let u = Level::param(n("u"));
    let sort_u = || Expr::Sort(u.clone());
    let refl = [Expr::BVar(1), Expr::BVar(0), Expr::BVar(0)]
        .into_iter()
        .fold(Expr::Const(n("Eq"), vec![u.clone()]), app);
    let prop = Expr::Sort(Level::zero());
    InductiveDecl {
        lparams: vec![n("u")],
        nparams: 2,
        types: vec![InductiveType {
            name: n("Eq"),
            ty: binder(
                BinderInfo::Implicit,
                "α",
                sort_u(),
                pi("a", Expr::BVar(0), pi("b", Expr::BVar(1), prop)),
            ),
            ctors: vec![Constructor {
                name: n("Eq.refl"),
                ty: binder(
                    BinderInfo::Implicit,
                    "α",
                    sort_u(),
                    pi("a", Expr::BVar(0), refl),
                ),
            }],
        }],
        is_unsafe: false,
    }
}

/// What the environment of a test refuses to read, shared with the test.
#[derive(Default)]
struct Fault {
    denied: RefCell<Option<Name>>,
    cause: RefCell<Option<String>>,
    lookups: Cell<u64>,
}

/// An environment that cannot read the constant the test names, and says so
/// from then on.
struct Failing {
    inner: Environment,
    fault: Rc<Fault>,
}

impl KernelEnv for Failing {
    fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        self.fault.lookups.set(self.fault.lookups.get() + 1);
        let found = self.inner.find(name)?;
        if self.fault.denied.borrow().as_ref() == Some(name) {
            self.fault
                .cause
                .borrow_mut()
                .get_or_insert_with(|| format!("{name}: planted"));
            return None;
        }
        Some(found)
    }
    fn quot_initialized(&self) -> bool {
        self.inner.quot_initialized()
    }
    fn literal_facts(&self) -> &LiteralFacts {
        self.inner.literal_facts()
    }
    fn storage_failure(&self) -> Option<String> {
        self.fault.cause.borrow().clone()
    }
    fn contains(&self, name: &Name) -> bool {
        self.inner.contains(name)
    }
}

impl KernelEnvMut for Failing {
    fn add_checked(&mut self, c: Checked) -> Result<(), EnvError> {
        self.inner.add_checked(c)
    }
    fn mark_quot_initialized(&mut self) {
        KernelEnvMut::mark_quot_initialized(&mut self.inner);
    }
}

/// `N`, `z : N`, `Inner X := X`, `Outer X := Inner X`, `Eq`, and with `quot` the first quotient
/// record.
fn prelude(quot: bool) -> Vec<ExportDecl> {
    let on_types = || pi("X", type0(), type0());
    let lam_x = |body: Expr| {
        Expr::Lam(
            BinderInfo::Default,
            n("X"),
            Node::new(type0()),
            Node::new(body),
        )
    };
    let mut out = vec![
        axiom("N", type0()),
        axiom("z", cnst("N")),
        definition("Inner", on_types(), lam_x(Expr::BVar(0))),
        definition(
            "Outer",
            on_types(),
            lam_x(app(cnst("Inner"), Expr::BVar(0))),
        ),
        bundle(&Environment::new(), &eq_decl()),
    ];
    if quot {
        out.push(quot_record(0));
    }
    out
}

fn quot_record(k: usize) -> ExportDecl {
    let mut r = Replayer::new().unwrap_or_else(|e| panic!("{e}"));
    let eq = bundle(&Environment::new(), &eq_decl());
    assert!(r.replay(&eq).outcome.is_checked());
    let made = quot_constants(r.env()).unwrap_or_else(|e| panic!("{e:?}"));
    match &made.constants()[k] {
        ConstantInfo::Quotient(q) => ExportDecl::Quot(q.clone()),
        other => panic!("{other:?}"),
    }
}

fn quot_sound() -> ExportDecl {
    let mut ty = common("Quot.sound", canonical_quot_sound_type());
    ty.name = quot_sound_name();
    ty.level_params = oxilean_kernel::env::canonical_quot_sound_level_params();
    // Not the canonical spelling: the comparison has to look constants up.
    ty.ty = app(
        Expr::Lam(
            BinderInfo::Default,
            n("P"),
            Node::new(Expr::Sort(Level::zero())),
            Node::new(Expr::BVar(0)),
        ),
        ty.ty,
    );
    ExportDecl::Axiom(AxiomVal {
        common: ty,
        is_unsafe: false,
    })
}

/// `unsafe inductive I | mk : Outer I -> I`, with the recursor Lean makes.
fn block_behind_outer() -> ExportDecl {
    let mut r = Replayer::new().unwrap_or_else(|e| panic!("{e}"));
    for d in prelude(false) {
        assert!(r.replay(&d).outcome.is_checked());
    }
    let field = app(cnst("Outer"), cnst("I"));
    let decl = InductiveDecl {
        lparams: vec![],
        nparams: 0,
        types: vec![InductiveType {
            name: n("I"),
            ty: type0(),
            ctors: vec![Constructor {
                name: n("I.mk"),
                ty: pi("x", field, cnst("I")),
            }],
        }],
        is_unsafe: true,
    };
    bundle(r.env(), &decl)
}

fn replayer(prelude: &[ExportDecl]) -> (Replayer<Failing>, Rc<Fault>) {
    fuel::set_budget(None);
    let fault = Rc::new(Fault::default());
    let mut r = Replayer::with_env(Failing {
        inner: Environment::new(),
        fault: Rc::clone(&fault),
    });
    for d in prelude {
        let outcome = r.replay(d).outcome;
        assert!(outcome.is_checked(), "{}: {outcome:?}", d.primary_name());
    }
    (r, fault)
}

#[test]
fn a_record_that_meets_a_storage_failure_is_a_named_unsupported() {
    let named = ReplayOutcome::Unsupported {
        feature: STORAGE_FAILURE,
    };
    // (the record, the constant that cannot be read, the prelude has `Quot`)
    let records = [
        (
            definition("d", app(cnst("Outer"), cnst("N")), cnst("z")),
            "Inner",
            false,
        ),
        (axiom("a", cnst("N")), "N", false),
        (block_behind_outer(), "Outer", false),
        (block_behind_outer(), "Inner", false),
        (quot_record(0), "Eq", false),
        (quot_record(1), "Quot.mk", true),
        (quot_sound(), "Eq", true),
    ];
    let mut faults = Vec::new();
    for (record, denied, quot) in &records {
        let name = record.primary_name();
        let before = prelude(*quot);
        let (mut r, _) = replayer(&before);
        let healthy = r.replay(record).outcome;
        assert!(healthy.is_checked(), "{name}: {healthy:?}");

        let (mut r, fault) = replayer(&before);
        *fault.denied.borrow_mut() = Some(n(denied));
        let by_replayer = r.replay(record).outcome;
        assert!(fault.cause.borrow().is_some(), "{name}: no lookup failed");
        // The constant can be read again: the failure stays.
        *fault.denied.borrow_mut() = None;
        let next = r.replay(&axiom("next", cnst("N"))).outcome;
        // Nor is a record accepted that only the driver looks at, a later
        // quotient record.
        let next_quot = if *quot {
            r.replay(&quot_record(2)).outcome
        } else {
            named.clone()
        };

        let (r, fault) = replayer(&before);
        let mut env = r.into_env();
        *fault.denied.borrow_mut() = Some(n(denied));
        let by_replay_decl = replay_decl(&mut env, record).outcome;
        // The first quotient record declares `Quot`, a later one a constant
        // that is there already.
        let added = env.contains(&name) && !(*quot && name == n("Quot.mk"));
        for (what, got) in [
            ("Replayer", by_replayer),
            ("the record after it", next),
            ("the quotient record after it", next_quot),
            ("replay_decl", by_replay_decl),
        ] {
            if got != named {
                let got: String = format!("{got:?}").chars().take(160).collect();
                faults.push(format!("{name} without {denied}, {what}: {got}"));
            }
        }
        if added {
            faults.push(format!("{name} without {denied}: added"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
