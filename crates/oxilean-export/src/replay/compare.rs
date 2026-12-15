//! A record held against the constant the kernel made, at the strength the
//! input's sharing allows (decision G11.e of wave E1).
//!
//! The constants of an inductive declaration and the quotient primitives are
//! made by the kernel (Lean's `add_inductive`, `add_quot`); a record of one of
//! them is only compared with what the kernel made, never installed.
//!
//! * [`Sharing::Equal`] (the default of the replay; fail closed): a file whose
//!   expressions are shared by `Expr.equal` (a library dump) carries each
//!   declaration's own binder names and infos, so the record must be the
//!   kernel's constant exactly, on Lean's fields, with terms compared by
//!   `Expr.equal` (binder names and infos included). This is stricter than
//!   Lean's own replay.
//! * [`Sharing::Eqv`]: a file whose expressions are shared by `Expr.eqv` (a
//!   LeanExport file) may carry the binder names of another occurrence of an
//!   `eqv`-equal term, so terms are compared up to the names and the infos of
//!   binders (`oxilean_kernel::same_up_to_binders`). This is the strength of
//!   Lean's own replay, which compares the recorded constructor and recursor
//!   with the kernel's by `==` (`Lean/Replay.lean:153`, `:164`): the derived
//!   `BEq` of `ConstructorVal`, `RecursorVal` and `RecursorRule`
//!   (`Lean/Declaration.lean`), which on terms is `Expr.eqv`
//!   (`instance : BEq Expr`, `Lean/Expr.lean:816-820`).
//!
//! `is_prop` is not one of Lean's fields (`Lean/Declaration.lean:239-275`
//! has no such field, and no record carries it), so it is never compared:
//! the installed constant has the kernel's (decision G11.a).

use oxilean_kernel::{same_up_to_binders, ConstantInfo, Expr, Name};

/// How the expressions of an input are shared, which decides how strictly a
/// record is held against the constant the kernel made (see the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sharing {
    /// Shared by `Expr.equal`: records are compared exactly.
    #[default]
    Equal,
    /// Shared by `Expr.eqv`: records are compared up to binder names and infos.
    Eqv,
}

impl Sharing {
    /// The option value (`equal` or `eqv`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Sharing::Equal => "equal",
            Sharing::Eqv => "eqv",
        }
    }
}

impl std::str::FromStr for Sharing {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "equal" => Ok(Sharing::Equal),
            "eqv" => Ok(Sharing::Eqv),
            other => Err(format!(
                "unknown sharing '{other}': expected 'equal' or 'eqv'"
            )),
        }
    }
}

impl std::fmt::Display for Sharing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Two terms at the strength `sharing`.
#[must_use]
pub fn same_term(a: &Expr, b: &Expr, sharing: Sharing) -> bool {
    match sharing {
        Sharing::Equal => a == b,
        Sharing::Eqv => same_up_to_binders(a, b),
    }
}

/// The first place where `record` differs from `made` (the kernel's
/// constant) at the strength `sharing`, as a field path; `None` when they
/// agree on Lean's fields.
#[must_use]
pub fn first_difference(
    record: &ConstantInfo,
    made: &ConstantInfo,
    sharing: Sharing,
) -> Option<String> {
    let mut d = Diff { sharing, out: None };
    d.ci(record, made);
    d.out
}

struct Diff {
    sharing: Sharing,
    out: Option<String>,
}

impl Diff {
    fn note(&mut self, what: String) {
        if self.out.is_none() {
            self.out = Some(what);
        }
    }

    fn field<T: PartialEq + std::fmt::Debug>(&mut self, name: &str, a: &T, b: &T) {
        if a != b {
            self.note(format!("{name}: record {a:?}, kernel {b:?}"));
        }
    }

    fn names(&mut self, name: &str, a: &[Name], b: &[Name]) {
        if a != b {
            let show = |v: &[Name]| {
                v.iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            self.note(format!(
                "{name}: record [{}], kernel [{}]",
                show(a),
                show(b)
            ));
        }
    }

    fn term(&mut self, name: &str, a: &Expr, b: &Expr) {
        if self.out.is_some() || same_term(a, b, self.sharing) {
            return;
        }
        let mut path = String::from(name);
        term_path(a, b, self.sharing, &mut path);
        self.note(path);
    }

    fn common(&mut self, a: &oxilean_kernel::ConstantVal, b: &oxilean_kernel::ConstantVal) {
        self.field("name", &a.name, &b.name);
        self.names("levelParams", &a.level_params, &b.level_params);
        self.term("type", &a.ty, &b.ty);
    }

    fn ci(&mut self, record: &ConstantInfo, made: &ConstantInfo) {
        match (record, made) {
            (ConstantInfo::Inductive(a), ConstantInfo::Inductive(b)) => {
                self.common(&a.common, &b.common);
                self.field("numParams", &a.num_params, &b.num_params);
                self.field("numIndices", &a.num_indices, &b.num_indices);
                self.names("all", &a.all, &b.all);
                self.names("ctors", &a.ctors, &b.ctors);
                self.field("numNested", &a.num_nested, &b.num_nested);
                self.field("isRec", &a.is_rec, &b.is_rec);
                self.field("isUnsafe", &a.is_unsafe, &b.is_unsafe);
                self.field("isReflexive", &a.is_reflexive, &b.is_reflexive);
            }
            (ConstantInfo::Constructor(a), ConstantInfo::Constructor(b)) => {
                self.common(&a.common, &b.common);
                self.field("induct", &a.induct, &b.induct);
                self.field("cidx", &a.cidx, &b.cidx);
                self.field("numParams", &a.num_params, &b.num_params);
                self.field("numFields", &a.num_fields, &b.num_fields);
                self.field("isUnsafe", &a.is_unsafe, &b.is_unsafe);
            }
            (ConstantInfo::Recursor(a), ConstantInfo::Recursor(b)) => {
                self.common(&a.common, &b.common);
                self.names("all", &a.all, &b.all);
                self.field("numParams", &a.num_params, &b.num_params);
                self.field("numIndices", &a.num_indices, &b.num_indices);
                self.field("numMotives", &a.num_motives, &b.num_motives);
                self.field("numMinors", &a.num_minors, &b.num_minors);
                self.field("rules.len", &a.rules.len(), &b.rules.len());
                for (i, (ra, rb)) in a.rules.iter().zip(&b.rules).enumerate() {
                    self.field(&format!("rules[{i}].ctor"), &ra.ctor, &rb.ctor);
                    self.field(&format!("rules[{i}].nfields"), &ra.nfields, &rb.nfields);
                    self.term(&format!("rules[{i}].rhs"), &ra.rhs, &rb.rhs);
                }
                self.field("k", &a.k, &b.k);
                self.field("isUnsafe", &a.is_unsafe, &b.is_unsafe);
            }
            (ConstantInfo::Quotient(a), ConstantInfo::Quotient(b)) => {
                self.common(&a.common, &b.common);
                self.field("kind", &a.kind, &b.kind);
            }
            (a, b) => self.note(format!(
                "kind: record {}, kernel {}",
                kind_label(a),
                kind_label(b)
            )),
        }
    }
}

/// The kind of a constant, as the export names it.
fn kind_label(ci: &ConstantInfo) -> &'static str {
    match ci {
        ConstantInfo::Axiom(_) => "axiom",
        ConstantInfo::Definition(_) => "def",
        ConstantInfo::Theorem(_) => "thm",
        ConstantInfo::Opaque(_) => "opaque",
        ConstantInfo::Inductive(_) => "inductive",
        ConstantInfo::Constructor(_) => "ctor",
        ConstantInfo::Recursor(_) => "rec",
        ConstantInfo::Quotient(_) => "quot",
    }
}

/// Append to `path` the way down to the first subterm where `a` and `b`
/// differ, and what differs there.
fn term_path(a: &Expr, b: &Expr, sharing: Sharing, path: &mut String) {
    use std::fmt::Write;
    let mut a = a;
    let mut b = b;
    loop {
        let step: Option<(&'static str, &Expr, &Expr)> = match (a, b) {
            (Expr::App(f1, x1), Expr::App(f2, x2)) => {
                if same_term(f1, f2, sharing) {
                    Some(("arg", x1, x2))
                } else {
                    Some(("fn", f1, f2))
                }
            }
            (Expr::Lam(bi1, n1, d1, b1), Expr::Lam(bi2, n2, d2, b2))
            | (Expr::Pi(bi1, n1, d1, b1), Expr::Pi(bi2, n2, d2, b2)) => {
                if sharing == Sharing::Equal && (n1 != n2 || bi1 != bi2) {
                    let _ = write!(
                        path,
                        ": binder record ({n1}, {bi1:?}), kernel ({n2}, {bi2:?})"
                    );
                    return;
                }
                if same_term(d1, d2, sharing) {
                    Some(("body", b1, b2))
                } else {
                    Some(("domain", d1, d2))
                }
            }
            (Expr::Let(n1, t1, v1, b1), Expr::Let(n2, t2, v2, b2)) => {
                if sharing == Sharing::Equal && n1 != n2 {
                    let _ = write!(path, ": let name record {n1}, kernel {n2}");
                    return;
                }
                if !same_term(t1, t2, sharing) {
                    Some(("letType", t1, t2))
                } else if !same_term(v1, v2, sharing) {
                    Some(("letValue", v1, v2))
                } else {
                    Some(("letBody", b1, b2))
                }
            }
            (Expr::Proj(s1, i1, e1), Expr::Proj(s2, i2, e2)) if s1 == s2 && i1 == i2 => {
                Some(("proj", e1, e2))
            }
            _ => None,
        };
        match step {
            Some((label, x, y)) => {
                path.push('.');
                path.push_str(label);
                a = x;
                b = y;
            }
            None => {
                let _ = write!(path, ": record {}, kernel {}", short(a), short(b));
                return;
            }
        }
    }
}

/// A short rendering of a term's head, for a difference report.
fn short(e: &Expr) -> String {
    match e {
        Expr::Sort(l) => format!("Sort({l:?})"),
        Expr::BVar(i) => format!("#{i}"),
        Expr::FVar(f) => format!("fvar {f:?}"),
        Expr::Const(n, ls) => format!("{n}.{{{}}}", ls.len()),
        Expr::App(..) => "app".to_string(),
        Expr::Lam(_, n, _, _) => format!("fun {n}"),
        Expr::Pi(_, n, _, _) => format!("pi {n}"),
        Expr::Let(n, _, _, _) => format!("let {n}"),
        Expr::Lit(l) => format!("lit {l:?}"),
        Expr::Proj(s, i, _) => format!("proj {s}.{i}"),
    }
}
