//! Expressions printed the way Lean's delaborator and parenthesizer print them in goals.
//!
//! The rules (each checked against the oracle records of real Lean):
//! - operators through the notation table of the core syntax ([`crate::delaborator`]'s
//!   operator notations: symbol, spacing, precedence and the precedence of each argument), with
//!   implicit and instance arguments hidden (`@Eq Nat a b` is `a = b`);
//! - parentheses only where the precedences require them, and around a binder form (`∀`, `∃`,
//!   `fun`) that something follows (`(∀ (x : α), P x) → Q`, but `P → ∀ (x : α), Q x`);
//! - a dependent `∀` with binder types, consecutive binders of the same type and kind grouped
//!   (`∀ (a b : α), …`, `∀ {α : Type} (x : α), …`); a non-dependent one as `→`;
//! - `∃ x, P x` and `fun x => b` without binder types (Lean's `pp.funBinderTypes` is off), nested
//!   ones merged (`∃ x y, …`, `fun x y => …`);
//! - bound variables by their binder names, renamed (`x_1`) only when the name of a visible
//!   variable the body mentions would be shadowed;
//! - generalized field notation: `C.f x …` with `x` the first explicit argument and the function's
//!   binder for it of type `C …` prints as `x.f …`, unless `C.f` is a proof (`Or.elim h f g`);
//! - a structure's constructor applied to all its parameters and fields as `⟨a, b⟩` (a structure
//!   with `@[pp_using_anonymous_constructor]`, like `And`) or `{ mp := f, mpr := g }`;
//! - natural-number literals as numerals; metavariables as `?m.<n>`; a loose bound variable (never
//!   present in a well-formed goal) as `#<i>`.

use crate::delaborator::{core_operator_notations, CoreOperator, OperatorKind};
use crate::unify::MVAR_OFFSET;
use oxilean_kernel::{
    instantiate, BinderInfo, Environment, Expr, FVarId, Level, LevelView, Literal, Name,
};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The precedence of an atom (`maxPrec`).
const MAX_PREC: u32 = 1024;
/// The precedence of an application (`leadPrec`).
const APP_PREC: u32 = MAX_PREC - 1;
/// The precedence of a binder form (`∀`, `∃`, `fun`, `let`: `leading_parser:leadPrec`); its body
/// extends to the right, which [`Doc::open_right`] records.
const BINDER_PREC: u32 = MAX_PREC - 1;

/// The structures of Lean's core with `@[pp_using_anonymous_constructor]` (`Init/Prelude.lean`,
/// `Init/Core.lean`): printed `⟨a, b⟩` when their constructor is fully applied.
const ANONYMOUS_CONSTRUCTOR_STRUCTURES: &[&str] = &["And", "Subtype", "Fin", "Sigma", "PSigma"];

/// The other structures of Lean's core that OxiLean's prelude has (declared with `structure`
/// in `Init`; `Exists` and `PUnit` are inductives): printed `{ f := a, … }`. `Prod` is not one
/// of them: `Prod.mk` has an unexpander (`(a, b)`), which Lean's `delabStructureInstance` leaves
/// to the application printer.
const LEAN_STRUCTURES: &[&str] = &["Iff", "String", "Char"];

/// The first free-variable id the printer uses for the binders it opens.
const OPENED_BASE: u64 = u64::MAX / 4;

/// A printed expression: its text, the precedence it was printed at, and whether it ends in a
/// binder body (which would swallow anything written after it).
struct Doc {
    text: String,
    prec: u32,
    open_right: bool,
}

impl Doc {
    fn atom(text: String) -> Self {
        Doc {
            text,
            prec: MAX_PREC,
            open_right: false,
        }
    }
}

/// The printer: the names of the free variables.
pub struct Printer<'a> {
    env: &'a Environment,
    names: HashMap<FVarId, String>,
    opened: u64,
}

/// The operator notations by constant name (built once). A later notation for the same constant
/// replaces an earlier one (Lean tries the most recent unexpander first).
fn operators() -> &'static HashMap<String, CoreOperator> {
    static OPS: OnceLock<HashMap<String, CoreOperator>> = OnceLock::new();
    OPS.get_or_init(|| {
        core_operator_notations()
            .into_iter()
            .map(|op| (op.const_name.clone(), op))
            .collect()
    })
}

/// Whether `name` has an operator notation.
pub(crate) fn has_operator(name: &str) -> bool {
    operators().contains_key(name)
}

fn mentions_fvar(e: &Expr, f: FVarId) -> bool {
    match e {
        Expr::FVar(x) => *x == f,
        Expr::App(a, b) => mentions_fvar(a, f) || mentions_fvar(b, f),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => mentions_fvar(t, f) || mentions_fvar(b, f),
        Expr::Let(_, t, v, b) => mentions_fvar(t, f) || mentions_fvar(v, f) || mentions_fvar(b, f),
        Expr::Proj(_, _, x) => mentions_fvar(x, f),
        _ => false,
    }
}

fn has_loose(e: &Expr, depth: u32) -> bool {
    match e {
        Expr::BVar(i) => *i >= depth,
        Expr::App(a, b) => has_loose(a, depth) || has_loose(b, depth),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            has_loose(t, depth) || has_loose(b, depth + 1)
        }
        Expr::Let(_, t, v, b) => {
            has_loose(t, depth) || has_loose(v, depth) || has_loose(b, depth + 1)
        }
        Expr::Proj(_, _, x) => has_loose(x, depth),
        _ => false,
    }
}

/// Whether `e` is a `Lean.Name` literal (`Name.anonymous`, `Name.str`, `Name.num` chains): the
/// tag of a labelled sorry.
fn is_name_literal(e: &Expr) -> bool {
    let (head, _) = spine(e);
    matches!(head, Expr::Const(n, _) if n.to_string().starts_with("Lean.Name."))
}

fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f.as_ref();
    }
    args.reverse();
    (cur, args)
}

/// The display name of a bound variable. An inaccessible name (`x✝`, a hygienic name of a
/// macro expansion such as the `_` binder of `∃ _ x, p`) shows as its base in binder position
/// (Lean's `pp.sanitizeNames`: `∃ x x, True`); a clash is resolved by [`Printer::open`].
fn binder_name(name: &Name) -> String {
    let s = name.to_string();
    let base = s.strip_suffix('\u{271d}').unwrap_or(&s);
    if base.is_empty() || base == "_" {
        "a".to_string()
    } else {
        base.to_string()
    }
}

/// Parenthesizes `doc` unless it binds at least as tightly as `prec`, and, when something
/// follows it (`!rightmost`), unless it ends in a binder body.
fn wrap(doc: Doc, prec: u32, rightmost: bool) -> Doc {
    if doc.prec < prec || (doc.open_right && !rightmost) {
        Doc::atom(format!("({})", doc.text))
    } else {
        doc
    }
}

fn print_level(l: &Level) -> String {
    match l.view() {
        LevelView::Zero => "0".to_string(),
        LevelView::Param(n) => n.to_string(),
        _ => {
            // `u + n`.
            let mut n = 0;
            let mut cur = l;
            while let LevelView::Succ(inner) = cur.view() {
                n += 1;
                cur = inner;
            }
            if matches!(cur.view(), LevelView::Zero) {
                n.to_string()
            } else if n == 0 {
                format!("{l}")
            } else {
                format!("{} + {n}", print_level(cur))
            }
        }
    }
}

impl<'a> Printer<'a> {
    /// A printer with the free-variable names `names`.
    pub fn new(env: &'a Environment, names: HashMap<FVarId, String>) -> Self {
        Printer {
            env,
            names,
            opened: 0,
        }
    }

    /// `e` printed.
    pub fn print(&mut self, e: &Expr) -> String {
        let first = self.opened;
        let text = self.go(e).text;
        // The binders opened for this print are not visible in the next one: forgetting them
        // keeps the clash check of later prints with the same printer to their own names.
        for i in first..self.opened {
            self.names.remove(&FVarId(OPENED_BASE + i));
        }
        text
    }

    /// Opens the binder `name` over `body`: a fresh free variable under a display name that does
    /// not shadow a visible variable `body` mentions.
    fn open(&mut self, name: &Name, body: &Expr) -> (String, Expr) {
        let base = binder_name(name);
        let f = FVarId(OPENED_BASE + self.opened);
        self.opened += 1;
        let opened = instantiate(body, &Expr::FVar(f));
        let clashes = |printer: &Self, candidate: &str| {
            printer
                .names
                .iter()
                .any(|(v, n)| n == candidate && mentions_fvar(&opened, *v))
        };
        let mut display = base.clone();
        let mut i = 1;
        while clashes(self, &display) {
            display = format!("{base}_{i}");
            i += 1;
        }
        self.names.insert(f, display.clone());
        (display, opened)
    }

    /// The signature of the constant `shown` with type `ty`, as Lean's `#check c` prints it
    /// (`delabConstWithSignature`, `delabForallParamsWithSignature`): the leading binders are
    /// parameters, grouped when the binder kind and type are the same (`{a b : Prop}`), until
    /// an arrow whose name is inaccessible or already used; the rest is the type after `:`.
    pub fn signature(&mut self, shown: &str, ty: &Expr) -> String {
        let first = self.opened;
        let mut groups: Vec<(BinderInfo, Vec<String>, String)> = Vec::new();
        let mut used: Vec<String> = Vec::new();
        let mut cur = ty.clone();
        while let Expr::Pi(bi, name, dom, body) = &cur {
            let base = name.to_string();
            let inaccessible = base.is_empty() || base == "_" || base.contains('✝');
            let arrow = !has_loose(body, 0);
            if *bi == BinderInfo::InstImplicit && inaccessible {
                // An instance without a usable name prints as `[T]`.
                let ty_text = self.go(dom).text;
                groups.push((*bi, Vec::new(), ty_text));
                let (_, opened) = self.open(name, body);
                cur = opened;
                continue;
            }
            if arrow && (inaccessible || used.contains(&base)) {
                break;
            }
            let ty_text = self.go(dom).text;
            let (x, opened) = self.open(name, body);
            used.push(base);
            match groups.last_mut() {
                Some((gbi, xs, gty))
                    if *gbi == *bi
                        && *gty == ty_text
                        && *bi != BinderInfo::InstImplicit
                        && !xs.is_empty() =>
                {
                    xs.push(x)
                }
                _ => groups.push((*bi, vec![x], ty_text)),
            }
            cur = opened;
        }
        let rest = self.go(&cur).text;
        for i in first..self.opened {
            self.names.remove(&FVarId(OPENED_BASE + i));
        }
        let mut text = shown.to_string();
        for (bi, xs, ty) in &groups {
            let inner = if xs.is_empty() {
                ty.clone()
            } else {
                format!("{} : {ty}", xs.join(" "))
            };
            text.push(' ');
            text.push_str(&match bi {
                BinderInfo::Implicit => format!("{{{inner}}}"),
                BinderInfo::StrictImplicit => format!("⦃{inner}⦄"),
                BinderInfo::InstImplicit => format!("[{inner}]"),
                BinderInfo::Default => format!("({inner})"),
            });
        }
        format!("{text} : {rest}")
    }

    fn go(&mut self, e: &Expr) -> Doc {
        // A `Nat` literal prints as a numeral (the `Expr::Lit` arm); `Nat.zero` and `Nat.succ`
        // chains print as written, as Lean prints them (`Nat.zero`, `Nat.zero.succ`): turning
        // them into numerals would hide a difference Lean shows (decision D2 of round 3).
        match e {
            Expr::BVar(i) => Doc::atom(format!("#{i}")),
            Expr::FVar(f) => Doc::atom(match self.names.get(f) {
                Some(n) => n.clone(),
                None if f.0 >= MVAR_OFFSET && f.0 < OPENED_BASE => {
                    match meta_name(f.0 - MVAR_OFFSET) {
                        Some(n) => format!("?{n}"),
                        None => format!("?m.{}", f.0 - MVAR_OFFSET),
                    }
                }
                None => format!("_fvar.{}", f.0),
            }),
            Expr::Const(n, _) if n.to_string() == "List.nil" => Doc::atom("[]".to_string()),
            Expr::Const(n, _) if self.explicit_mode(e, 0) => {
                Doc::atom(format!("@{}", exported_short_name(&n.to_string())))
            }
            Expr::Const(n, _) => Doc::atom(exported_short_name(&n.to_string()).to_string()),
            Expr::Sort(l) => Doc::atom(match l.view() {
                LevelView::Zero => "Prop".to_string(),
                LevelView::Succ(inner) if matches!(inner.view(), LevelView::Zero) => {
                    "Type".to_string()
                }
                LevelView::Succ(inner) => {
                    let t = print_level(inner);
                    if t.contains(' ') {
                        format!("Type ({t})")
                    } else {
                        format!("Type {t}")
                    }
                }
                _ => {
                    let t = print_level(l);
                    if t.contains(' ') {
                        format!("Sort ({t})")
                    } else {
                        format!("Sort {t}")
                    }
                }
            }),
            Expr::Lit(Literal::Nat(n)) => Doc::atom(n.to_string()),
            Expr::Lit(Literal::Str(s)) => Doc::atom(format!("{s:?}")),
            Expr::App(..) => self.app(e),
            Expr::Lam(..) => self.lam(e),
            Expr::Pi(..) => self.pi(e),
            Expr::Let(name, _, val, body) => {
                let v = self.go(val);
                let (x, opened) = self.open(name, body);
                let b = self.go(&opened);
                Doc {
                    text: format!("let {x} := {};\n{}", v.text, b.text),
                    prec: BINDER_PREC,
                    open_right: true,
                }
            }
            Expr::Proj(_, idx, x) => {
                let d = wrap(self.go(x), MAX_PREC, false);
                Doc::atom(format!("{}.{}", d.text, idx + 1))
            }
        }
    }

    /// The binder infos of the first `n` binders of `head`'s type (explicit when unknown).
    fn binder_infos(&self, head: &Expr, n: usize) -> Vec<(BinderInfo, Option<Expr>)> {
        let mut out = Vec::with_capacity(n);
        if let Expr::Const(name, _) = head {
            if let Some(info) = self.env.find(name) {
                let mut ty = info.ty().clone();
                while out.len() < n {
                    match ty {
                        Expr::Pi(bi, _, dom, body) => {
                            out.push((bi, Some((*dom).clone())));
                            ty = (*body).clone();
                        }
                        _ => break,
                    }
                }
            }
        }
        while out.len() < n {
            out.push((BinderInfo::Default, None));
        }
        out
    }

    /// Lean's `useAppExplicit` for a constant applied to `n` arguments: the parameter after them
    /// is implicit or an instance, so the application prints with `@` and every argument
    /// (`@And.intro`, not `And.intro`).
    fn explicit_mode(&self, head: &Expr, n: usize) -> bool {
        let Expr::Const(name, _) = head else {
            return false;
        };
        let Some(info) = self.env.find(name) else {
            return false;
        };
        let mut ty = info.ty();
        for _ in 0..n {
            match ty {
                Expr::Pi(_, _, _, body) => ty = body.as_ref(),
                _ => return false,
            }
        }
        matches!(
            ty,
            Expr::Pi(BinderInfo::Implicit | BinderInfo::InstImplicit, ..)
        )
    }

    fn app(&mut self, e: &Expr) -> Doc {
        let (head, args) = spine(e);
        if let (true, Expr::Const(name, _)) = (self.explicit_mode(head, args.len()), head) {
            let text = format!("@{}", exported_short_name(&name.to_string()));
            return self.apply_args(text, &args);
        }
        let infos = self.binder_infos(head, args.len());
        let explicit: Vec<(usize, &Expr)> = args
            .iter()
            .enumerate()
            .filter(|(i, _)| matches!(infos[*i].0, BinderInfo::Default))
            .map(|(i, a)| (i, *a))
            .collect();
        if let Expr::Const(name, _) = head {
            let s = name.to_string();
            // Lean's `delabSorry`: `sorryAx α synthetic` prints `sorry`, and so does the labelled
            // sorry `sorryAx (Name → α) synthetic tag` of `mkLabeledSorry` (the tag is not
            // printed); further arguments are applied to it.
            if s == "sorryAx" && args.len() >= 2 {
                let used = if args.len() >= 3 && is_name_literal(args[2]) {
                    3
                } else {
                    2
                };
                return self.apply_args_or_atom("sorry", &args[used..]);
            }
            if s == "Exists" && matches!(explicit.last(), Some((_, Expr::Lam(..)))) {
                return self.exists(e);
            }
            if s == "List.nil" && explicit.is_empty() {
                return Doc::atom("[]".to_string());
            }
            if s == "List.cons" {
                if let Some(doc) = self.list_literal(e) {
                    return doc;
                }
            }
            if let Some(op) = operators().get(&s) {
                if explicit.len() >= op.arity && op.arity > 0 {
                    let (used, extra) = explicit.split_at(op.arity);
                    let doc = self.operator(op, used);
                    return self.apply_extra(doc, extra);
                }
            }
            if let Some(doc) = self.structure_instance(name, &args, &infos) {
                return doc;
            }
            if !self.is_proof_constant(name) {
                if let Some(doc) = self.field_notation(&s, &infos, &explicit) {
                    return doc;
                }
            }
        }
        // The head of an application that is not in explicit mode prints without `@` (the bare
        // constant's `@` of [`Self::explicit_mode`] counts no arguments: `And.intro hq` is
        // `@And.intro ?a ?b hq`, whose next parameter is explicit).
        let f = match head {
            Expr::Const(n, _) if n.to_string() != "List.nil" => {
                Doc::atom(exported_short_name(&n.to_string()).to_string())
            }
            _ => wrap(self.go(head), MAX_PREC, false),
        };
        let rest: Vec<&Expr> = explicit.iter().map(|(_, a)| *a).collect();
        if rest.is_empty() {
            return f;
        }
        self.apply_args(f.text, &rest)
    }

    fn apply_args_or_atom(&mut self, text: &str, args: &[&Expr]) -> Doc {
        if args.is_empty() {
            Doc::atom(text.to_string())
        } else {
            self.apply_args(text.to_string(), args)
        }
    }

    fn apply_args(&mut self, mut text: String, args: &[&Expr]) -> Doc {
        for a in args {
            let d = wrap(self.go(a), MAX_PREC, false);
            text.push(' ');
            text.push_str(&d.text);
        }
        Doc {
            text,
            prec: APP_PREC,
            open_right: false,
        }
    }

    fn apply_extra(&mut self, doc: Doc, extra: &[(usize, &Expr)]) -> Doc {
        if extra.is_empty() {
            return doc;
        }
        let f = wrap(doc, MAX_PREC, false);
        let rest: Vec<&Expr> = extra.iter().map(|(_, a)| *a).collect();
        self.apply_args(f.text, &rest)
    }

    /// Whether the constant `name` is a proof (its type is a proposition: the conclusion of its
    /// type is a proposition), for which Lean avoids field notation (`fieldNotationCandidate?`:
    /// "Avoid field notation for theorems": `Or.elim h f g`, not `h.elim f g`).
    fn is_proof_constant(&self, name: &Name) -> bool {
        let Some(info) = self.env.find(name) else {
            return false;
        };
        let mut binders: Vec<Expr> = Vec::new();
        let mut ty = info.ty().clone();
        while let Expr::Pi(_, _, dom, body) = ty {
            binders.push((*dom).clone());
            ty = (*body).clone();
        }
        let (head, _) = spine(&ty);
        let head_ty = match head {
            Expr::BVar(i) => {
                let i = *i as usize;
                match binders.len().checked_sub(i + 1) {
                    Some(at) => binders[at].clone(),
                    None => return false,
                }
            }
            Expr::Const(c, _) => match self.env.find(c) {
                Some(ci) => ci.ty().clone(),
                None => return false,
            },
            _ => return false,
        };
        let mut conclusion = head_ty;
        while let Expr::Pi(_, _, _, body) = conclusion {
            conclusion = (*body).clone();
        }
        matches!(&conclusion, Expr::Sort(l) if matches!(l.view(), LevelView::Zero))
    }

    /// A constructor of a structure applied to all its parameters and fields, as Lean's
    /// `delabStructureInstance` prints it: `⟨a, b⟩` for a structure with
    /// `@[pp_using_anonymous_constructor]` (its explicit fields), `{ f := a, g := b }` for
    /// another structure. A structure is one of Lean's core (`LEAN_STRUCTURES`; a structure of the
    /// file is never elaborated, decision D3); an `inductive` with one constructor (`Exists`) is not one.
    fn structure_instance(
        &mut self,
        ctor: &Name,
        args: &[&Expr],
        infos: &[(BinderInfo, Option<Expr>)],
    ) -> Option<Doc> {
        let cv = self.env.get_constructor_val(ctor)?;
        let params = cv.num_params as usize;
        let fields = cv.num_fields as usize;
        if args.len() != params + fields {
            return None;
        }
        let induct = cv.induct.to_string();
        let anonymous = ANONYMOUS_CONSTRUCTOR_STRUCTURES.contains(&induct.as_str());
        let structure = anonymous || LEAN_STRUCTURES.contains(&induct.as_str());
        if !structure || !self.env.is_structure_like(&cv.induct) {
            return None;
        }
        if anonymous {
            let shown: Vec<String> = (params..args.len())
                .filter(|i| matches!(infos[*i].0, BinderInfo::Default))
                .map(|i| self.go(args[i]).text)
                .collect();
            return Some(Doc::atom(format!("⟨{}⟩", shown.join(", "))));
        }
        let mut names = Vec::with_capacity(fields);
        let mut ty = self.env.find(ctor)?.ty().clone();
        while let Expr::Pi(_, name, _, body) = ty {
            names.push(name.to_string());
            ty = (*body).clone();
        }
        if names.len() != params + fields {
            return None;
        }
        let shown: Vec<String> = (params..args.len())
            .map(|i| format!("{} := {}", names[i], self.go(args[i]).text))
            .collect();
        Some(Doc::atom(format!("{{ {} }}", shown.join(", "))))
    }

    /// `x.f args` for `C.f x args` (see the module documentation).
    fn field_notation(
        &mut self,
        name: &str,
        infos: &[(BinderInfo, Option<Expr>)],
        explicit: &[(usize, &Expr)],
    ) -> Option<Doc> {
        let (namespace, field) = name.rsplit_once('.')?;
        if namespace.is_empty() || field.is_empty() || field.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let (first_index, first) = *explicit.first()?;
        let dom = infos.get(first_index)?.1.as_ref()?;
        let (dom_head, _) = spine(dom);
        match dom_head {
            Expr::Const(c, _) if c.to_string() == namespace => {}
            _ => return None,
        }
        // A numeral object would read as a decimal (`2.succ`); Lean does not use the notation.
        if matches!(first, Expr::Lit(_)) {
            return None;
        }
        // Nor on a metavariable (`appFieldNotationCandidate?`: "`(?m).fn` is unlikely to
        // elaborate"): `Nat.succ ?n`, not `?n.succ`.
        if let (Expr::FVar(f), _) = spine(first) {
            if f.0 >= MVAR_OFFSET && f.0 < OPENED_BASE {
                return None;
            }
        }
        let obj = wrap(self.go(first), MAX_PREC, false);
        let text = format!("{}.{field}", obj.text);
        let rest: Vec<&Expr> = explicit[1..].iter().map(|(_, a)| *a).collect();
        if rest.is_empty() {
            return Some(Doc::atom(text));
        }
        Some(self.apply_args(text, &rest))
    }

    fn operator(&mut self, op: &CoreOperator, args: &[(usize, &Expr)]) -> Doc {
        let n = args.len();
        let mut docs = Vec::with_capacity(n);
        for (k, (_, a)) in args.iter().enumerate() {
            let prec = op.arg_precs.get(k).copied().unwrap_or(MAX_PREC);
            let rightmost = k + 1 == n && !matches!(op.kind, OperatorKind::Postfix);
            docs.push(wrap(self.go(a), prec, rightmost));
        }
        let mut text = op.template.clone();
        for (k, d) in docs.iter().enumerate() {
            text = text.replace(&format!("{{{k}}}"), &d.text);
        }
        let open_right =
            !matches!(op.kind, OperatorKind::Postfix) && docs.last().is_some_and(|d| d.open_right);
        Doc {
            text: text.trim().to_string(),
            prec: op.precedence,
            open_right,
        }
    }

    /// `a :: b :: []` as Lean's list literal `[a, b]`; `None` when the chain does not end in
    /// `[]` (then it prints with `::`).
    fn list_literal(&mut self, e: &Expr) -> Option<Doc> {
        let mut items = Vec::new();
        let mut cur = e;
        loop {
            let (head, args) = spine(cur);
            let Expr::Const(name, _) = head else {
                return None;
            };
            let infos = self.binder_infos(head, args.len());
            let explicit: Vec<&Expr> = args
                .iter()
                .enumerate()
                .filter(|(i, _)| matches!(infos[*i].0, BinderInfo::Default))
                .map(|(_, a)| *a)
                .collect();
            match (name.to_string().as_str(), explicit.as_slice()) {
                ("List.nil", []) => break,
                ("List.cons", [x, rest]) => {
                    items.push(self.go(x).text);
                    cur = rest;
                }
                _ => return None,
            }
        }
        Some(Doc::atom(format!("[{}]", items.join(", "))))
    }

    fn exists(&mut self, e: &Expr) -> Doc {
        let mut names = Vec::new();
        let mut cur = e.clone();
        loop {
            let (head, args) = spine(&cur);
            let is_exists = matches!(head, Expr::Const(n, _) if n.to_string() == "Exists");
            match (is_exists, args.last()) {
                (true, Some(Expr::Lam(_, name, _, body))) => {
                    let (x, opened) = self.open(name, body);
                    names.push(x);
                    cur = opened;
                }
                _ => break,
            }
        }
        let body = self.go(&cur);
        Doc {
            text: format!("∃ {}, {}", names.join(" "), body.text),
            prec: BINDER_PREC,
            open_right: true,
        }
    }

    fn lam(&mut self, e: &Expr) -> Doc {
        let mut names = Vec::new();
        let mut cur = e.clone();
        while let Expr::Lam(_, name, _, body) = &cur {
            let (x, opened) = self.open(name, body);
            names.push(x);
            cur = opened;
        }
        let body = self.go(&cur);
        Doc {
            text: format!("fun {} => {}", names.join(" "), body.text),
            prec: BINDER_PREC,
            open_right: true,
        }
    }

    fn pi(&mut self, e: &Expr) -> Doc {
        let Expr::Pi(_, _, dom, body) = e else {
            return self.go(e);
        };
        if !has_loose(body, 0) {
            // `α → β`: `infixr:25`.
            let d = wrap(self.go(dom), 26, false);
            let b = wrap(self.go(body), 25, true);
            return Doc {
                text: format!("{} → {}", d.text, b.text),
                prec: 25,
                open_right: b.open_right,
            };
        }
        // Dependent binders, grouped.
        let mut groups: Vec<(BinderInfo, Vec<String>, String)> = Vec::new();
        let mut cur = e.clone();
        while let Expr::Pi(bi, name, dom, body) = &cur {
            if !has_loose(body, 0) {
                break;
            }
            let ty = self.go(dom).text;
            let (x, opened) = self.open(name, body);
            match groups.last_mut() {
                Some((gbi, xs, gty))
                    if *gbi == *bi && *gty == ty && *bi != BinderInfo::InstImplicit =>
                {
                    xs.push(x)
                }
                _ => groups.push((*bi, vec![x], ty)),
            }
            cur = opened;
        }
        let body = self.go(&cur);
        let binders: Vec<String> = groups
            .iter()
            .map(|(bi, xs, ty)| {
                let inner = format!("{} : {ty}", xs.join(" "));
                match bi {
                    BinderInfo::Implicit => format!("{{{inner}}}"),
                    BinderInfo::StrictImplicit => format!("⦃{inner}⦄"),
                    BinderInfo::InstImplicit => format!("[{inner}]"),
                    BinderInfo::Default => format!("({inner})"),
                }
            })
            .collect();
        Doc {
            text: format!("∀ {}, {}", binders.join(" "), body.text),
            prec: BINDER_PREC,
            open_right: true,
        }
    }
}

thread_local! {
    /// The user names of the metavariables that became goals (Lean's `MVarId.setTag`: a goal
    /// `apply` creates is named by its tag, and a goal that mentions it prints it as `?w`).
    static META_NAMES: std::cell::RefCell<HashMap<u64, String>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Names the metavariable `id` (relative to `MVAR_OFFSET`): it prints as `?name`.
pub(crate) fn name_meta(id: u64, name: &str) {
    META_NAMES.with(|m| {
        m.borrow_mut().insert(id, name.to_string());
    });
}

/// Forgets every metavariable name (at the start of a tactic block: ids restart).
pub(crate) fn clear_meta_names() {
    META_NAMES.with(|m| m.borrow_mut().clear());
}

fn meta_name(id: u64) -> Option<String> {
    META_NAMES.with(|m| m.borrow().get(&id).cloned())
}

/// The name Lean prints for the constant `full`: the root aliases that core Lean exports
/// (`export Bool (true false)` in `Init/Prelude.lean`) print by their short name.
pub(crate) fn exported_short_name(full: &str) -> &str {
    match full {
        "Bool.true" => "true",
        "Bool.false" => "false",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::Node;

    fn app(f: Expr, a: Expr) -> Expr {
        Expr::App(Node::new(f), Node::new(a))
    }
    fn c(n: &str) -> Expr {
        Expr::Const(Name::str(n), vec![])
    }
    fn arrow(a: Expr, b: Expr) -> Expr {
        Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(a),
            Node::new(b),
        )
    }

    fn printer(env: &Environment) -> (Printer<'_>, Expr, Expr, Expr) {
        let mut names = HashMap::new();
        names.insert(FVarId(1), "p".to_string());
        names.insert(FVarId(2), "q".to_string());
        names.insert(FVarId(3), "r".to_string());
        (
            Printer::new(env, names),
            Expr::FVar(FVarId(1)),
            Expr::FVar(FVarId(2)),
            Expr::FVar(FVarId(3)),
        )
    }

    #[test]
    fn sorry_prints_as_lean_prints_it() {
        // GK-m09: the labelled `sorryAx` of a failed term or a user's `sorry` prints `sorry`.
        let env = Environment::new();
        let (mut pp, p, _, _) = printer(&env);
        let prop = Expr::Sort(oxilean_kernel::Level::zero());
        let plain = app(app(c("sorryAx"), prop.clone()), c("Bool.false"));
        assert_eq!(pp.print(&plain), "sorry");
        let tag = app(
            app(c("Lean.Name.str"), c("Lean.Name.anonymous")),
            Expr::Lit(oxilean_kernel::Literal::Str("_sorry".to_string())),
        );
        let labelled = app(
            app(
                app(c("sorryAx"), arrow(c("Lean.Name"), prop)),
                c("Bool.false"),
            ),
            tag,
        );
        assert_eq!(pp.print(&labelled), "sorry");
        let and = app(app(c("And"), p.clone()), labelled.clone());
        assert_eq!(pp.print(&and), "p ∧ sorry");
        assert_eq!(pp.print(&app(labelled, p)), "sorry p");
        // Bool's constructors print by their exported names.
        assert_eq!(pp.print(&c("Bool.true")), "true");
        assert_eq!(pp.print(&c("Bool.false")), "false");
    }

    #[test]
    fn connectives_take_lean_parentheses() {
        let env = Environment::new();
        let (mut pp, p, q, r) = printer(&env);
        let and = |a: Expr, b: Expr| app(app(c("And"), a), b);
        let or = |a: Expr, b: Expr| app(app(c("Or"), a), b);
        assert_eq!(
            pp.print(&and(p.clone(), and(q.clone(), r.clone()))),
            "p ∧ q ∧ r"
        );
        assert_eq!(
            pp.print(&and(and(p.clone(), q.clone()), and(q.clone(), p.clone()))),
            "(p ∧ q) ∧ q ∧ p"
        );
        assert_eq!(
            pp.print(&or(and(p.clone(), q.clone()), r.clone())),
            "p ∧ q ∨ r"
        );
        assert_eq!(
            pp.print(&arrow(
                arrow(p.clone(), q.clone()),
                arrow(arrow(q.clone(), r.clone()), arrow(p.clone(), r.clone()))
            )),
            "(p → q) → (q → r) → p → r"
        );
        let not = |a: Expr| app(c("Not"), a);
        assert_eq!(
            pp.print(&app(app(c("Iff"), not(not(p.clone()))), c("True"))),
            "¬¬p ↔ True"
        );
        assert_eq!(pp.print(&not(and(p.clone(), q.clone()))), "¬(p ∧ q)");
    }

    #[test]
    fn binders_open_with_their_names() {
        let env = Environment::new();
        let (mut pp, p, _, _) = printer(&env);
        let alpha = Expr::Sort(Level::succ(Level::zero()));
        // ∀ (a : Type), p → ∀ (b : Type), p : the bodies print the binder names, never `#0`.
        let pred = app(p.clone(), Expr::BVar(0));
        let e = Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(alpha.clone()),
            Node::new(pred.clone()),
        );
        assert_eq!(pp.print(&e), "∀ (a : Type), p a");
        let ex = app(
            app(c("Exists"), alpha.clone()),
            Expr::Lam(
                BinderInfo::Default,
                Name::str("b"),
                Node::new(alpha.clone()),
                Node::new(pred),
            ),
        );
        assert_eq!(pp.print(&ex), "∃ b, p b");
        assert_eq!(pp.print(&arrow(ex.clone(), p.clone())), "(∃ b, p b) → p");
        assert_eq!(pp.print(&arrow(p.clone(), ex)), "p → ∃ b, p b");
    }

    #[test]
    fn lists_print_as_lean_literals() {
        // As the guarded real Lean printed `p (a :: b :: [])`, `p List.nil`, `p (a :: t)`,
        // `p (List.cons a List.nil)`: `p [a, b]`, `p []`, `p (a :: t)`, `p [a]`.
        let (env, _) = crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
        let (mut pp, p, a, t) = printer(&env);
        let nat = c("Nat");
        let nil = app(c("List.nil"), nat.clone());
        let cons = |x: Expr, xs: Expr| app(app(app(c("List.cons"), nat.clone()), x), xs);
        assert_eq!(
            pp.print(&app(
                p.clone(),
                cons(a.clone(), cons(a.clone(), nil.clone()))
            )),
            "p [q, q]"
        );
        assert_eq!(pp.print(&app(p.clone(), nil.clone())), "p []");
        assert_eq!(
            pp.print(&app(p.clone(), cons(a.clone(), t.clone()))),
            "p (q :: r)"
        );
        assert_eq!(pp.print(&app(p.clone(), cons(a, nil))), "p [q]");
    }

    /// Lean's `useAppExplicit` (recorded: `r3g_apply_fail`, `r3e_d4_kernel`): a constant whose
    /// next parameter is implicit prints with `@` (`@And.intro`, `@And.intro p`); an application
    /// whose next parameter is explicit prints its explicit arguments only, without `@`
    /// (`And.intro hq` for `@And.intro p q hq`, `Or.inl hq`).
    #[test]
    fn the_explicit_form_is_leans() {
        let (env, _) = crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
        let (mut pp, p, q, r) = printer(&env);
        let and_intro = c("And.intro");
        assert_eq!(pp.print(&and_intro), "@And.intro");
        assert_eq!(pp.print(&app(and_intro.clone(), p.clone())), "@And.intro p");
        let partial = app(app(app(and_intro.clone(), p.clone()), q.clone()), r.clone());
        assert_eq!(pp.print(&partial), "And.intro r");
        let full = app(partial, r.clone());
        assert_eq!(pp.print(&full), "⟨r, r⟩");
        let inl = app(app(app(c("Or.inl"), p.clone()), q), r);
        assert_eq!(pp.print(&inl), "Or.inl r");
        assert_eq!(pp.print(&c("Nat.succ")), "Nat.succ");
    }
}
