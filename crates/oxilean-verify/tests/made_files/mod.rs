//! Export files made in a test: declarations taken from a committed file or
//! written as kernel terms, put into a file, and the command run on it.
#![allow(dead_code)] // each test program uses its part

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use oxilean_export::{
    leanexport_order, read_str, write_export, ExportDecl, ExportFile, KernelRecords, Meta,
    WriteOptions,
};
use oxilean_kernel::expr_util::find_mentioned_name;
use oxilean_kernel::{
    AxiomVal, BinderInfo, ConstantVal, DefinitionSafety, DefinitionVal, Expr, Level, Literal, Name,
    Node, ReducibilityHint, TheoremVal,
};

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

pub fn fixture(name: &str) -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../../tests/fixtures/lean4export");
    p.push(format!("{name}.ndjson"));
    p
}

pub fn read(name: &str) -> ExportFile {
    let path = fixture(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    read_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// What the command says of a file.
pub struct Run {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Run {
    pub fn of(path: &Path, options: &[&str]) -> Self {
        let output = Command::new(env!("CARGO_BIN_EXE_oxilean-verify"))
            .args(options)
            .arg(path)
            .env("NO_COLOR", "1")
            .output()
            .unwrap_or_else(|e| panic!("the command does not start: {e}"));
        Self {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// The line about the declaration `name`.
    pub fn line(&self, name: &str) -> &str {
        self.out
            .lines()
            .find(|l| l.split_whitespace().any(|word| word == name))
            .unwrap_or_else(|| panic!("no line for {name} in:\n{}", self.out))
    }
}

/// `decls` as a file, in the order in which they are given (up to a `Nat` or
/// `String.ofList` that a literal brings with it, as LeanExport writes them).
pub fn write(meta: &Meta, decls: &[ExportDecl]) -> Vec<u8> {
    let mut records = KernelRecords::new_exact(meta.clone());
    for d in decls {
        if let Err(e) = records.add_decl(d) {
            panic!("{}: {e}", d.primary_name());
        }
    }
    let store = records.finish();
    let mut out = Vec::new();
    let order = leanexport_order(&store);
    if let Err(e) = write_export(&store, &order, WriteOptions::default(), &mut out) {
        panic!("the file is not written: {e}");
    }
    out
}

/// A file of this test run, gone when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str, bytes: &[u8]) -> Self {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "oxilean-literals-{}-{name}.ndjson",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ---------------------------------------------------------------------------
// Terms and declarations
// ---------------------------------------------------------------------------

pub fn nm(dotted: &str) -> Name {
    Name::from_str(dotted)
}

pub fn constant(name: Name) -> Expr {
    Expr::Const(name, vec![])
}

pub fn cnst(dotted: &str) -> Expr {
    constant(nm(dotted))
}

pub fn nat() -> Expr {
    cnst("Nat")
}

pub fn number(n: u64) -> Expr {
    Expr::Lit(Literal::nat(n))
}

pub fn apps<const N: usize>(f: Expr, args: [Expr; N]) -> Expr {
    args.into_iter()
        .fold(f, |f, a| Expr::App(Node::new(f), Node::new(a)))
}

pub fn lam(name: &str, ty: Expr, body: Expr) -> Expr {
    Expr::Lam(
        BinderInfo::Default,
        Name::str(name),
        Node::new(ty),
        Node::new(body),
    )
}

pub fn definition(name: Name, ty: Expr, value: Expr) -> ExportDecl {
    ExportDecl::Definition(DefinitionVal {
        all: vec![name.clone()],
        common: ConstantVal {
            name,
            level_params: vec![],
            ty,
        },
        value,
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
    })
}

/// `theorem name : @Eq ty a b := @Eq.refl ty b`
pub fn by_refl(name: &str, ty: Expr, a: Expr, b: Expr) -> ExportDecl {
    let one = vec![Level::succ(Level::zero())];
    let eq = Expr::Const(nm("Eq"), one.clone());
    let refl = Expr::Const(nm("Eq.refl"), one);
    ExportDecl::Theorem(TheoremVal {
        all: vec![nm(name)],
        common: ConstantVal {
            name: nm(name),
            level_params: vec![],
            ty: apps(eq, [ty.clone(), a, b.clone()]),
        },
        value: apps(refl, [ty, b]),
    })
}

/// The terms of a declaration.
pub fn terms(d: &ExportDecl) -> Vec<&Expr> {
    match d {
        ExportDecl::Axiom(v) => vec![&v.common.ty],
        ExportDecl::Definition(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Theorem(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Opaque(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Quot(v) => vec![&v.common.ty],
        ExportDecl::Inductive(b) => {
            let types = b.types.iter().map(|v| &v.common.ty);
            let ctors = b.ctors.iter().map(|v| &v.common.ty);
            let recs = b
                .recs
                .iter()
                .flat_map(|v| std::iter::once(&v.common.ty).chain(v.rules.iter().map(|r| &r.rhs)));
            types.chain(ctors).chain(recs).collect()
        }
        other => panic!("{}", other.primary_name()),
    }
}

/// The names a declaration declares.
pub fn names(d: &ExportDecl) -> Vec<Name> {
    match d {
        ExportDecl::Inductive(b) => {
            let types = b.types.iter().map(|v| v.common.name.clone());
            let ctors = b.ctors.iter().map(|v| v.common.name.clone());
            let recs = b.recs.iter().map(|v| v.common.name.clone());
            types.chain(ctors).chain(recs).collect()
        }
        other => vec![other.primary_name()],
    }
}

/// The declarations of `file` that `roots` rest on, in the order of the file.
pub fn closure(file: &ExportFile, roots: &[&str]) -> Vec<ExportDecl> {
    let mut by_name: HashMap<Name, usize> = HashMap::new();
    for (i, d) in file.decls.iter().enumerate() {
        for n in names(d) {
            by_name.insert(n, i);
        }
    }
    let mut wanted: HashSet<usize> = HashSet::new();
    let mut pending: Vec<usize> = roots
        .iter()
        .map(|r| *by_name.get(&nm(r)).unwrap_or_else(|| panic!("no {r}")))
        .collect();
    while let Some(i) = pending.pop() {
        if !wanted.insert(i) {
            continue;
        }
        for term in terms(&file.decls[i]) {
            let _ = find_mentioned_name(term, |n| {
                pending.extend(by_name.get(n));
                false
            });
        }
    }
    let kept = file.decls.iter().enumerate();
    kept.filter(|(i, _)| wanted.contains(i))
        .map(|(_, d)| d.clone())
        .collect()
}

pub fn axiom(name: Name, ty: Expr) -> ExportDecl {
    ExportDecl::Axiom(AxiomVal {
        common: ConstantVal {
            name,
            level_params: vec![],
            ty,
        },
        is_unsafe: false,
    })
}

/// `theorem target : ty := value`
pub fn theorem(name: &str, ty: Expr, value: Expr) -> ExportDecl {
    ExportDecl::Theorem(TheoremVal {
        all: vec![nm(name)],
        common: ConstantVal {
            name: nm(name),
            level_params: vec![],
            ty,
        },
        value,
    })
}

/// Run the command on `solution` with `challenge`.
pub fn compare(name: &str, meta: &Meta, challenge: &[ExportDecl], solution: &[ExportDecl]) -> Run {
    let challenge = Scratch::new(&format!("{name}-challenge"), &write(meta, challenge));
    let solution = Scratch::new(&format!("{name}-solution"), &write(meta, solution));
    let path = challenge.0.to_str().unwrap_or_else(|| panic!("{name}"));
    Run::of(&solution.0, &["--compare", path, "--theorems", "target"])
}
