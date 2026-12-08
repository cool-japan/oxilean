//! Namespaces, sections and section variables, for the final pipeline.
//!
//! The parser returns a `namespace` or `section` block as one command holding the commands
//! inside it. The frontend elaborates those commands one by one, as Lean does:
//!
//! - a command inside `namespace Foo` declares `Foo.<name>` (nested namespaces join with `.`);
//! - `variable` declares section variables, which add nothing to the environment; a later
//!   `def`, `theorem` or `axiom` of the same scope takes the ones it uses as leading binders.
//!
//! Which variables a declaration takes follows Lean 4.37 (probed with the real `lean`; the
//! cases are the frontend tests `section_variables_*`): the variables its statement mentions
//! (for a definition, also its body), the variables their types mention, transitively, and the
//! instance-implicit variables all of whose dependencies are taken. A variable shadowed by a
//! binder of the declaration is not a use.
//!
//! Known difference: Lean drops, after elaborating a *definition*, an instance-implicit
//! variable the body does not use (`variable {α} [Inhabited α] (x : α)` then `def pick : α := x`
//! is `{α : Type} → α → α` in Lean); here the instance is taken (`{α} → [Inhabited α] → α → α`).
//! Identifiers inside a `by` block are not seen, so a definition whose only use of a variable is
//! in a tactic block does not take it.

use crate::elaborate::resolve::OpenDecl;
use crate::info_tree::SectionLocal;
use oxilean_kernel::{Expr, Name};
use oxilean_parse::{Binder, BinderKind, Decl, Located, SurfaceExpr};

/// What opened a scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScopeKind {
    /// `namespace <name>`.
    Namespace,
    /// `section [<name>]` (and the file itself, the outermost scope).
    Section,
}

/// One open scope.
#[derive(Clone, Debug)]
struct Frame {
    kind: ScopeKind,
    name: String,
    variables: Vec<Binder>,
    /// Every variable the scope's `variable` commands write, in order, with whether OxiLean
    /// elaborated it (one it did not is not in `variables`, but Lean's contexts hold it).
    shown: Vec<(Binder, bool)>,
    /// The `include` (`true`) / `omit` (`false`) commands of the scope, in order: the names
    /// of the variables (an `omit [T]` is resolved to its variable when it is read).
    inclusions: Vec<(bool, String)>,
    /// The namespaces `open` (and `open … in`) opened in the scope.
    opens: Vec<String>,
    /// The open declarations of the scope, as Lean records them.
    open_decls: Vec<OpenDecl>,
}

/// Which section variables `include` and `omit` changed (Lean's `Scope.includedVars` and
/// `Scope.omittedVars`, `Lean/Elab/BuiltinCommand.lean` `elabInclude` / `elabOmit`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Inclusions {
    /// Taken by every declaration of the scope, mentioned or not.
    pub(super) included: Vec<String>,
    /// Not taken as an instance-implicit variable whose dependencies are taken.
    pub(super) omitted: Vec<String>,
}

/// The scopes open at a point of the file, outermost first.
#[derive(Clone, Debug)]
pub(super) struct Scopes {
    frames: Vec<Frame>,
}

impl Scopes {
    /// The file scope alone (a `variable` at the top level of a file is legal Lean).
    pub(super) fn new() -> Self {
        Self {
            frames: vec![Frame {
                kind: ScopeKind::Section,
                name: String::new(),
                variables: Vec::new(),
                shown: Vec::new(),
                inclusions: Vec::new(),
                opens: Vec::new(),
                open_decls: Vec::new(),
            }],
        }
    }

    /// Opens a scope.
    pub(super) fn open(&mut self, kind: ScopeKind, name: &str) {
        self.frames.push(Frame {
            kind,
            name: name.to_string(),
            variables: Vec::new(),
            shown: Vec::new(),
            inclusions: Vec::new(),
            opens: Vec::new(),
            open_decls: Vec::new(),
        });
    }

    /// Closes the innermost scope (never the file scope).
    pub(super) fn close(&mut self) {
        if self.frames.len() > 1 {
            self.frames.pop();
        }
    }

    /// The current namespace (`Foo.Bar`), or `None` at the top level.
    pub(super) fn namespace(&self) -> Option<String> {
        let parts: Vec<&str> = self
            .frames
            .iter()
            .filter(|f| f.kind == ScopeKind::Namespace && !f.name.is_empty())
            .map(|f| f.name.as_str())
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("."))
        }
    }

    /// Records the namespaces an `open` command opened, in the innermost scope. Inside a
    /// namespace `N`, `open A` may name `N.A` too: both are recorded (an over-approximation only
    /// turns a certified unknown name into a named outcome).
    pub(super) fn add_opens(&mut self, opened: &[String]) {
        let namespace = self.namespace();
        if let Some(frame) = self.frames.last_mut() {
            for ns in opened.iter().filter(|n| !n.is_empty()) {
                if let Some(cur) = &namespace {
                    frame.opens.push(format!("{cur}.{ns}"));
                }
                frame.opens.push(ns.clone());
            }
        }
    }

    /// Records the open declarations of an `open` command in the innermost scope (Lean's
    /// `elabOpenDecl`): inside a namespace `N`, `open A` may name `N.A` or `A`.
    pub(super) fn add_open_decls(
        &mut self,
        opened: &[String],
        names: &[String],
        hiding: &[String],
        renaming: &[(String, String)],
        scoped: bool,
    ) {
        let namespace = self.namespace();
        let mut namespaces = Vec::new();
        for ns in opened.iter().filter(|n| !n.is_empty()) {
            if let Some(cur) = &namespace {
                namespaces.push(format!("{cur}.{ns}"));
            }
            namespaces.push(ns.clone());
        }
        let decls =
            crate::elaborate::resolve::open_decls(&namespaces, names, hiding, renaming, scoped);
        if let Some(frame) = self.frames.last_mut() {
            frame.open_decls.extend(decls);
        }
    }

    /// The open declarations in force, outermost first.
    pub(super) fn open_decls(&self) -> Vec<OpenDecl> {
        self.frames
            .iter()
            .flat_map(|f| f.open_decls.iter().cloned())
            .collect()
    }

    /// The namespaces opened in the scopes in force, outermost first.
    pub(super) fn opened(&self) -> Vec<String> {
        self.frames
            .iter()
            .flat_map(|f| f.opens.iter().cloned())
            .collect()
    }

    /// The section variables in scope, in declaration order.
    pub(super) fn variables(&self) -> Vec<Binder> {
        self.frames
            .iter()
            .flat_map(|f| f.variables.iter().cloned())
            .collect()
    }

    /// What `include` and `omit` say for the scope (the commands of the outer scopes first, as
    /// Lean's scopes inherit them).
    pub(super) fn inclusions(&self) -> Inclusions {
        let mut out = Inclusions::default();
        for (include, name) in self.frames.iter().flat_map(|f| f.inclusions.iter()) {
            out.included.retain(|n| n != name);
            out.omitted.retain(|n| n != name);
            if *include {
                out.included.push(name.clone());
            } else {
                out.omitted.push(name.clone());
            }
        }
        out
    }

    /// Records `include` (`true`) or `omit` (`false`) of the variable `name` in the innermost
    /// scope.
    pub(super) fn add_inclusion(&mut self, include: bool, name: &str) {
        if let Some(frame) = self.frames.last_mut() {
            frame.inclusions.push((include, name.to_string()));
        }
    }

    /// Adds variables to the innermost scope.
    pub(super) fn add_variables(&mut self, binders: &[Binder]) {
        if let Some(frame) = self.frames.last_mut() {
            frame.variables.extend(binders.iter().cloned());
            frame
                .shown
                .extend(binders.iter().map(|b| (b.clone(), true)));
        }
    }

    /// Notes the variables of a `variable` command OxiLean did not elaborate: not in scope for
    /// the declarations, but in Lean's contexts.
    pub(super) fn add_unelaborated_variables(&mut self, binders: &[Binder]) {
        if let Some(frame) = self.frames.last_mut() {
            frame
                .shown
                .extend(binders.iter().map(|b| (b.clone(), false)));
        }
    }

    /// The section variables of the scope as Lean's contexts hold them, in order, for a command
    /// that takes `taken` (a subsequence of [`Scopes::variables`]).
    pub(super) fn section_context(&self, taken: &[Binder]) -> Vec<SectionLocal> {
        let mut next = 0;
        let mut out = Vec::new();
        for (b, elaborated) in self.frames.iter().flat_map(|f| f.shown.iter()) {
            let is_taken = *elaborated
                && taken
                    .get(next)
                    .is_some_and(|t| t.name == b.name && t.info == b.info && t.ty == b.ty);
            if is_taken {
                next += 1;
            }
            let shown = match (b.name.as_str(), &b.info) {
                ("_", BinderKind::Instance) => "inst\u{271d}".to_string(),
                ("_", _) => "x\u{271d}".to_string(),
                (name, _) => name.to_string(),
            };
            let written_ty =
                b.ty.as_deref()
                    .map_or_else(|| "_".to_string(), |t| oxilean_parse::print_expr(&t.value));
            out.push(SectionLocal {
                shown,
                written: b.name.clone(),
                ty: Expr::Const(Name::str(written_ty), Vec::new()),
                taken: is_taken,
            });
        }
        out
    }
}

/// Whether `expr` mentions the free identifier `name` (a binder of the same name inside it
/// shadows it).
pub(super) fn mentions(expr: &SurfaceExpr, name: &str) -> bool {
    match expr {
        SurfaceExpr::Var(v) => v == name,
        SurfaceExpr::Lam(binders, body) | SurfaceExpr::Pi(binders, body) => {
            for b in binders {
                if b.ty.as_deref().is_some_and(|t| mentions(&t.value, name)) {
                    return true;
                }
                if b.name == name {
                    return false;
                }
            }
            mentions(&body.value, name)
        }
        SurfaceExpr::Let(x, ty, val, body) => {
            ty.as_deref().is_some_and(|t| mentions(&t.value, name))
                || mentions(&val.value, name)
                || (x != name && mentions(&body.value, name))
        }
        other => other.children().iter().any(|c| mentions(&c.value, name)),
    }
}

/// Whether the telescope `binders` followed by `rest` mentions `name` (a binder named `name`
/// shadows it for what follows).
fn telescope_mentions(binders: &[Binder], rest: &[&Located<SurfaceExpr>], name: &str) -> bool {
    for b in binders {
        if b.ty.as_deref().is_some_and(|t| mentions(&t.value, name)) {
            return true;
        }
        if b.name == name {
            return false;
        }
    }
    rest.iter().any(|e| mentions(&e.value, name))
}

/// The variables of `variables` that `decl` takes, in declaration order; empty for a command
/// that takes none (anything but `def`, `theorem`, `axiom`).
#[cfg(test)]
pub(super) fn included_variables(variables: &[Binder], decl: &Decl) -> Vec<Binder> {
    included_variables_with(variables, &Inclusions::default(), decl)
}

/// [`included_variables`] in a scope whose `include` / `omit` commands are `inclusions`: an
/// included variable is taken as if mentioned; an omitted instance-implicit variable is not
/// taken for its dependencies alone (Lean's `omit`).
pub(super) fn included_variables_with(
    variables: &[Binder],
    inclusions: &Inclusions,
    decl: &Decl,
) -> Vec<Binder> {
    let (binders, used_in): (&[Binder], Vec<&Located<SurfaceExpr>>) = match decl {
        // A theorem takes the variables of its statement only (Lean 4: the proof does not
        // decide the statement).
        Decl::Theorem { binders, ty, .. } | Decl::Axiom { binders, ty, .. } => (binders, vec![ty]),
        Decl::Definition {
            binders,
            ty,
            val,
            where_clauses,
            ..
        } => {
            let mut exprs: Vec<&Located<SurfaceExpr>> = ty.iter().collect();
            exprs.push(val);
            for w in where_clauses {
                exprs.extend(w.ty.iter());
                exprs.push(&w.val);
            }
            (binders, exprs)
        }
        _ => return Vec::new(),
    };
    let mut taken = vec![false; variables.len()];
    for (i, var) in variables.iter().enumerate() {
        if var.name != "_" && telescope_mentions(binders, &used_in, &var.name) {
            taken[i] = true;
        }
        if inclusions.included.contains(&var.name) {
            taken[i] = true;
        }
    }
    // The variables the types of taken variables mention (only earlier ones can be mentioned).
    loop {
        let mut changed = false;
        for i in (0..variables.len()).rev() {
            if !taken[i] {
                continue;
            }
            let Some(ty) = variables[i].ty.as_deref() else {
                continue;
            };
            for j in 0..i {
                if !taken[j] && mentions(&ty.value, &variables[j].name) {
                    taken[j] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // Instance-implicit variables whose dependencies are all taken (and that depend on one).
    for i in 0..variables.len() {
        if taken[i]
            || variables[i].info != BinderKind::Instance
            || inclusions
                .omitted
                .contains(&super::commands::instance_key(&variables[i]))
        {
            continue;
        }
        let Some(ty) = variables[i].ty.as_deref() else {
            continue;
        };
        let deps: Vec<usize> = (0..i)
            .filter(|&j| mentions(&ty.value, &variables[j].name))
            .collect();
        if !deps.is_empty() && deps.iter().all(|&j| taken[j]) {
            taken[i] = true;
        }
    }
    variables
        .iter()
        .zip(taken)
        .filter(|(_, t)| *t)
        .map(|(v, _)| v.clone())
        .collect()
}

/// The section variables a declaration's context holds while it is elaborated, and for each
/// of them whether the declaration's signature keeps it (R3-m3 of round 3, recorded with real
/// Lean 4.37, `variable (p q r : Prop)`): a `theorem` (and an `axiom`) holds only the variables
/// its statement takes ([`included_variables_with`]: `theorem t1 (hp : p) : p` shows `p hp`);
/// a `def` and an `example` hold every variable in scope while their body is elaborated
/// (`def d1 (hp : p) : p := by exact hp` shows `p q r hp`; `example : True := by trivial` shows
/// `p q r`), and the signature keeps only those the declaration uses (Lean removes the unused
/// ones afterwards). A variable without a type is held only when it is used (its type comes
/// from the use).
pub(super) fn context_variables(
    variables: &[Binder],
    inclusions: &Inclusions,
    decl: &Decl,
) -> (Vec<Binder>, Vec<bool>) {
    let taken = included_variables_with(variables, inclusions, decl);
    if !matches!(decl, Decl::Definition { .. }) {
        let keep = vec![true; taken.len()];
        return (taken, keep);
    }
    let mut next = 0;
    let mut context = Vec::new();
    let mut keep = Vec::new();
    for v in variables {
        let is_taken = taken
            .get(next)
            .is_some_and(|t| t.name == v.name && t.info == v.info && t.ty == v.ty);
        if is_taken {
            next += 1;
        }
        if is_taken || (v.ty.is_some() && v.name != "_") {
            context.push(v.clone());
            keep.push(is_taken);
        }
    }
    (context, keep)
}

/// `pending` without the leading section variables whose entry of `keep` is `false`
/// ([`context_variables`]), each removed only when neither the rest of the type nor the rest of
/// the value uses it (Lean's removal of the unused variables of a definition).
pub(super) fn drop_unused_variables(
    pending: crate::elab_decl::PendingDecl,
    keep: &[bool],
) -> crate::elab_decl::PendingDecl {
    use crate::elab_decl::PendingDecl;
    use oxilean_kernel::expr_util::has_loose_bvar;
    use oxilean_kernel::{instantiate, Node};
    if keep.iter().all(|k| *k) {
        return pending;
    }
    let PendingDecl::Definition {
        name,
        ty,
        val,
        attrs,
    } = pending
    else {
        return pending;
    };
    /// Rebuilds the binders `outer` (outermost first) around `ty` / `val`.
    type Frame = (
        oxilean_kernel::BinderInfo,
        oxilean_kernel::Name,
        oxilean_kernel::Expr,
        oxilean_kernel::Expr,
    );
    let mut frames: Vec<Frame> = Vec::new();
    let (mut ty_rest, mut val_rest) = (ty.clone(), val.clone());
    for &k in keep {
        let (
            oxilean_kernel::Expr::Pi(bi, n, dom, ty_body),
            oxilean_kernel::Expr::Lam(_, _, vdom, val_body),
        ) = (&ty_rest, &val_rest)
        else {
            // Not the shape this function expects: leave the declaration as it was.
            return PendingDecl::Definition {
                name,
                ty,
                val,
                attrs,
            };
        };
        if !k && !has_loose_bvar(ty_body, 0) && !has_loose_bvar(val_body, 0) {
            // Unused: the bodies do not mention bound variable 0, so instantiating it with any
            // term only lowers the other bound variables.
            let dummy = oxilean_kernel::Expr::Sort(oxilean_kernel::Level::zero());
            (ty_rest, val_rest) = (instantiate(ty_body, &dummy), instantiate(val_body, &dummy));
        } else {
            frames.push((*bi, n.clone(), (**dom).clone(), (**vdom).clone()));
            (ty_rest, val_rest) = ((**ty_body).clone(), (**val_body).clone());
        }
    }
    for (bi, n, dom, vdom) in frames.into_iter().rev() {
        ty_rest = oxilean_kernel::Expr::Pi(bi, n.clone(), Node::new(dom), Node::new(ty_rest));
        val_rest = oxilean_kernel::Expr::Lam(bi, n, Node::new(vdom), Node::new(val_rest));
    }
    PendingDecl::Definition {
        name,
        ty: ty_rest,
        val: val_rest,
        attrs,
    }
}

/// `decl` with `variables` as its leading binders.
pub(super) fn with_variables(decl: &Decl, variables: Vec<Binder>) -> Decl {
    let mut out = decl.clone();
    if variables.is_empty() {
        return out;
    }
    match &mut out {
        Decl::Theorem { binders, .. }
        | Decl::Axiom { binders, .. }
        | Decl::Definition { binders, .. } => {
            let own = std::mem::take(binders);
            *binders = variables.into_iter().chain(own).collect();
        }
        _ => {}
    }
    out
}
