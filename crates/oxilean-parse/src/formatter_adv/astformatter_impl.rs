//! The methods of [`AstFormatter`]: surface syntax and declarations as [`Doc`] trees.

use super::functions::*;
use super::types::{Annotation, AstFormatter, Doc, FormatConfig};
use crate::ast_impl::*;
use std::collections::HashMap;

impl AstFormatter {
    /// Create a new formatter with default configuration.
    #[allow(missing_docs)]
    pub fn new() -> Self {
        Self {
            config: FormatConfig::default(),
            comments: HashMap::new(),
        }
    }
    /// Create a formatter with custom configuration.
    #[allow(missing_docs)]
    pub fn with_config(config: FormatConfig) -> Self {
        Self {
            config,
            comments: HashMap::new(),
        }
    }
    /// Register comments to be preserved during formatting.
    #[allow(missing_docs)]
    pub fn register_comments(&mut self, comments: HashMap<usize, String>) {
        self.comments = comments;
    }
    /// Format a surface expression to a Doc.
    #[allow(missing_docs)]
    pub fn format_expr(&self, expr: &SurfaceExpr) -> Doc {
        match expr {
            SurfaceExpr::Var(name) => ident(
                &crate::prettyprint::types::signatures::quoted_term_name(name),
            ),
            SurfaceExpr::Lit(lit) => self.format_literal(lit),
            SurfaceExpr::Hole => Doc::text("_"),
            SurfaceExpr::Sort(kind) => self.format_sort(kind),
            SurfaceExpr::App(f, arg) => {
                let f_doc = self.format_expr(&f.value);
                let arg_doc = self.format_expr(&arg.value);
                f_doc.space(arg_doc).group()
            }
            SurfaceExpr::Lam(binders, body) => {
                let mut doc = keyword("fun");
                for b in binders {
                    doc = doc.space(self.format_binder(b));
                }
                doc = doc.space(operator("=>"));
                doc = doc
                    .cat(Doc::SoftLine)
                    .cat(self.format_expr(&body.value).nest(self.config.indent_size));
                doc.group()
            }
            SurfaceExpr::Pi(binders, body) => {
                let arrow = "->";
                let mut binder_docs = Vec::new();
                for b in binders {
                    binder_docs.push(self.format_binder(b));
                }
                let binders_doc = hsep(&binder_docs);
                let body_doc = self.format_expr(&body.value);
                binders_doc.space(operator(arrow)).space(body_doc).group()
            }
            SurfaceExpr::Let(name, ty, val, body) => {
                let mut doc = keyword("let").space(ident(name));
                if let Some(ty_expr) = ty {
                    doc = doc
                        .space(operator(":"))
                        .space(self.format_expr(&ty_expr.value));
                }
                doc = doc
                    .space(operator(":="))
                    .cat(Doc::SoftLine)
                    .cat(self.format_expr(&val.value).nest(self.config.indent_size));
                doc = doc.cat(Doc::HardLine).cat(self.format_expr(&body.value));
                doc
            }
            SurfaceExpr::Ann(e, ty) => parens(
                self.format_expr(&e.value)
                    .space(operator(":"))
                    .space(self.format_expr(&ty.value)),
            ),
            SurfaceExpr::If(cond, then_e, else_e) => {
                let cond_doc = self.format_expr(&cond.value);
                let then_doc = self.format_expr(&then_e.value);
                let else_doc = self.format_expr(&else_e.value);
                keyword("if")
                    .space(cond_doc)
                    .space(keyword("then"))
                    .cat(Doc::SoftLine)
                    .cat(then_doc.nest(self.config.indent_size))
                    .cat(Doc::SoftLine)
                    .cat(keyword("else"))
                    .cat(Doc::SoftLine)
                    .cat(else_doc.nest(self.config.indent_size))
                    .group()
            }
            SurfaceExpr::Match(scrutinee, arms) => {
                let mut doc = keyword("match")
                    .space(self.format_expr(&scrutinee.value))
                    .space(keyword("with"));
                for arm in arms {
                    doc = doc
                        .cat(Doc::HardLine)
                        .cat(self.format_match_arm(arm).nest(self.config.indent_size));
                }
                doc
            }
            SurfaceExpr::ListLit(elems) => {
                if elems.is_empty() {
                    return Doc::text("[]");
                }
                let elem_docs: Vec<Doc> =
                    elems.iter().map(|e| self.format_expr(&e.value)).collect();
                brackets(intersperse(&elem_docs, Doc::text(", ").cat(Doc::SoftBreak))).group()
            }
            SurfaceExpr::Tuple(elems) => {
                let elem_docs: Vec<Doc> =
                    elems.iter().map(|e| self.format_expr(&e.value)).collect();
                parens(intersperse(&elem_docs, Doc::text(", ").cat(Doc::SoftBreak))).group()
            }
            SurfaceExpr::Proj(e, field) => self
                .format_expr(&e.value)
                .cat(Doc::text("."))
                .cat(ident(field)),
            SurfaceExpr::Have(name, ty, proof, body) => keyword("have")
                .space(ident(name))
                .space(operator(":"))
                .space(self.format_expr(&ty.value))
                .space(operator(":="))
                .cat(Doc::SoftLine)
                .cat(self.format_expr(&proof.value).nest(self.config.indent_size))
                .cat(Doc::HardLine)
                .cat(self.format_expr(&body.value)),
            SurfaceExpr::Do(actions) => {
                let mut doc = keyword("do");
                for action in actions {
                    doc = doc
                        .cat(Doc::HardLine)
                        .cat(self.format_do_action(action).nest(self.config.indent_size));
                }
                doc
            }
            SurfaceExpr::Return(e) => keyword("return").space(self.format_expr(&e.value)),
            SurfaceExpr::NamedArg(f, name, e) => self.format_expr(&f.value).space(parens(
                ident(name)
                    .space(operator(":="))
                    .space(self.format_expr(&e.value)),
            )),
            SurfaceExpr::Suffices(name, ty, body) => keyword("suffices")
                .space(ident(name))
                .space(operator(":"))
                .space(self.format_expr(&ty.value))
                .cat(Doc::HardLine)
                .cat(self.format_expr(&body.value)),
            // `show T by tacs` (the block prints its own `by`) or `show T from e`.
            SurfaceExpr::Show(ty, e) if matches!(e.value, SurfaceExpr::ByTactic(_)) => {
                keyword("show")
                    .space(self.format_expr(&ty.value))
                    .space(self.format_expr(&e.value))
            }
            SurfaceExpr::Show(ty, e) => keyword("show")
                .space(self.format_expr(&ty.value))
                .space(keyword("from"))
                .space(self.format_expr(&e.value)),
            SurfaceExpr::AnonymousCtor(fields) => {
                let field_docs: Vec<Doc> =
                    fields.iter().map(|f| self.format_expr(&f.value)).collect();
                Doc::text("<")
                    .cat(intersperse(&field_docs, Doc::text(", ")))
                    .cat(Doc::text(">"))
            }
            SurfaceExpr::ByTactic(block) => {
                // The tactics are laid out by their lines: the block is kept as written.
                let mut lines = block.text.split('\n');
                let mut doc = Doc::text(lines.next().unwrap_or_default().to_string());
                for line in lines {
                    doc = doc.cat(Doc::HardLine).cat(Doc::text(line.to_string()));
                }
                doc
            }
            SurfaceExpr::Calc(steps) => {
                let mut doc = keyword("calc");
                for step in steps {
                    doc = doc.cat(Doc::HardLine).cat(
                        self.format_expr(&step.lhs.value)
                            .space(Doc::text(&step.rel))
                            .space(self.format_expr(&step.rhs.value))
                            .space(operator(":="))
                            .space(self.format_expr(&step.proof.value))
                            .nest(self.config.indent_size),
                    );
                }
                doc
            }
            SurfaceExpr::CalcFrom(head, steps) => {
                let mut doc = keyword("calc").space(self.format_expr(&head.value));
                for step in steps {
                    doc = doc.cat(Doc::HardLine).cat(
                        self.format_expr(&step.lhs.value)
                            .space(Doc::text(&step.rel))
                            .space(self.format_expr(&step.rhs.value))
                            .space(operator(":="))
                            .space(self.format_expr(&step.proof.value))
                            .nest(self.config.indent_size),
                    );
                }
                doc
            }
            SurfaceExpr::MultiMatch(m) => {
                let mut doc = keyword("match");
                if let Some(motive) = &m.motive {
                    doc = doc.space(parens(
                        ident("motive")
                            .space(operator(":="))
                            .space(self.format_expr(&motive.value)),
                    ));
                }
                let scrut_docs: Vec<Doc> = m
                    .scrutinees
                    .iter()
                    .map(|s| match &s.name {
                        Some(name) => ident(name)
                            .space(operator(":"))
                            .space(self.format_expr(&s.expr.value)),
                        None => self.format_expr(&s.expr.value),
                    })
                    .collect();
                doc = doc
                    .space(intersperse(&scrut_docs, Doc::text(", ")))
                    .space(keyword("with"));
                for alt in &m.alts {
                    doc = doc
                        .cat(Doc::HardLine)
                        .cat(self.format_match_alt(alt).nest(self.config.indent_size));
                }
                doc
            }
            SurfaceExpr::LamAlts(alts) => {
                let mut doc = keyword("fun");
                for alt in alts {
                    doc = doc
                        .cat(Doc::HardLine)
                        .cat(self.format_match_alt(alt).nest(self.config.indent_size));
                }
                doc
            }
            SurfaceExpr::LetPattern(binding) => {
                let kw = match binding.keyword {
                    LocalKeyword::Let => "let",
                    LocalKeyword::Have => "have",
                };
                let mut doc = keyword(kw).space(self.format_pattern(&binding.pattern.value));
                if let Some(ty) = &binding.ty {
                    doc = doc.space(operator(":")).space(self.format_expr(&ty.value));
                }
                doc.space(operator(":="))
                    .cat(Doc::SoftLine)
                    .cat(
                        self.format_expr(&binding.val.value)
                            .nest(self.config.indent_size),
                    )
                    .cat(Doc::HardLine)
                    .cat(self.format_expr(&binding.body.value))
            }
            SurfaceExpr::NestedAction(action) => {
                parens(operator("<-").space(self.format_expr(&action.value)))
            }
            SurfaceExpr::Notation(n) => {
                let mut docs = Vec::new();
                let mut args = n.args.iter();
                for item in &n.def.items {
                    match item {
                        crate::notation_system::NotationItem::Atom(atom) => {
                            docs.push(operator(atom.text()))
                        }
                        crate::notation_system::NotationItem::Term { .. } => {
                            if let Some(arg) = args.next() {
                                docs.push(parens(self.format_expr(&arg.value)));
                            }
                        }
                    }
                }
                hsep(&docs).group()
            }
            SurfaceExpr::StringInterp(_parts) => Doc::text("s!\"...\""),
            SurfaceExpr::Range(start, end) => {
                let mut doc = Doc::Nil;
                if let Some(s) = start {
                    doc = self.format_expr(&s.value);
                }
                doc = doc.cat(Doc::text(".."));
                if let Some(e) = end {
                    doc = doc.cat(self.format_expr(&e.value));
                }
                doc
            }
        }
    }
    /// Format a literal.
    fn format_literal(&self, lit: &Literal) -> Doc {
        match lit {
            Literal::Nat(n) => Doc::text(n.to_string()).annotate(Annotation::Literal),
            Literal::Float(f) => Doc::text(f.to_string()).annotate(Annotation::Literal),
            Literal::String(s) => Doc::text(format!("\"{}\"", s)).annotate(Annotation::StringLit),
            Literal::Char(c) => Doc::text(format!("'{}'", c)).annotate(Annotation::Literal),
        }
    }
    /// Format a sort kind.
    fn format_sort(&self, kind: &SortKind) -> Doc {
        match kind {
            SortKind::Prop => keyword("Prop"),
            SortKind::Type => keyword("Type"),
            SortKind::TypeU(u) => keyword("Type").space(ident(u)),
            SortKind::SortU(u) => keyword("Sort").space(ident(u)),
        }
    }
    /// `doc` followed by the binders of a declaration signature, each as
    /// written (an anonymous instance binder as `[C a]`).
    fn format_signature_binders(&self, doc: Doc, binders: &[Binder]) -> Doc {
        binders
            .iter()
            .fold(doc, |doc, binder| doc.space(self.format_binder(binder)))
    }
    /// Format a binder: an anonymous instance binder as `[C a]`, every
    /// other one as `(x : T)`, `{x}`, … with its name quoted when needed.
    fn format_binder(&self, binder: &Binder) -> Doc {
        let (open, close) = match binder.info {
            BinderKind::Default => ("(", ")"),
            BinderKind::Implicit => ("{", "}"),
            BinderKind::StrictImplicit => ("{{", "}}"),
            BinderKind::Instance => ("[", "]"),
        };
        if let (BinderKind::Instance, Some(ty)) = (&binder.info, &binder.ty) {
            if binder.name == "_" {
                return Doc::text(open)
                    .cat(self.format_expr(&ty.value))
                    .cat(Doc::text(close));
            }
        }
        let name = if binder.name == "_" {
            ident("_")
        } else {
            decl_name(&binder.name)
        };
        let mut doc = Doc::text(open).cat(name);
        if let Some(ref ty) = binder.ty {
            doc = doc.space(operator(":")).space(self.format_expr(&ty.value));
        }
        doc.cat(Doc::text(close))
    }
    /// Format a match arm.
    fn format_match_arm(&self, arm: &MatchArm) -> Doc {
        let pat_doc = self.format_pattern(&arm.pattern.value);
        let mut doc = Doc::text("| ").cat(pat_doc);
        if let Some(ref guard) = arm.guard {
            doc = doc
                .space(keyword("when"))
                .space(self.format_expr(&guard.value));
        }
        doc = doc.space(operator("=>")).cat(Doc::SoftLine).cat(
            self.format_expr(&arm.rhs.value)
                .nest(self.config.indent_size),
        );
        doc
    }
    /// Format an alternative of a multi-scrutinee match or `fun | …`.
    fn format_match_alt(&self, alt: &MatchAlt) -> Doc {
        let row_docs: Vec<Doc> = alt
            .rows
            .iter()
            .map(|row| {
                let pats: Vec<Doc> = row.iter().map(|p| self.format_pattern(&p.value)).collect();
                intersperse(&pats, Doc::text(", "))
            })
            .collect();
        Doc::text("| ")
            .cat(intersperse(&row_docs, Doc::text(" | ")))
            .space(operator("=>"))
            .cat(Doc::SoftLine)
            .cat(
                self.format_expr(&alt.rhs.value)
                    .nest(self.config.indent_size),
            )
    }
    /// Format a pattern.
    fn format_pattern(&self, pat: &Pattern) -> Doc {
        match pat {
            Pattern::Wild => Doc::text("_"),
            Pattern::Var(name) => ident(name),
            Pattern::Ctor(name, args) => {
                if args.is_empty() {
                    ident(name)
                } else {
                    let arg_docs: Vec<Doc> =
                        args.iter().map(|a| self.format_pattern(&a.value)).collect();
                    ident(name).space(hsep(&arg_docs))
                }
            }
            Pattern::Lit(lit) => self.format_literal(lit),
            Pattern::Or(a, b) => self
                .format_pattern(&a.value)
                .space(operator("|"))
                .space(self.format_pattern(&b.value)),
            Pattern::Tuple(elems) => {
                let docs: Vec<Doc> = elems
                    .iter()
                    .map(|e| self.format_pattern(&e.value))
                    .collect();
                parens(intersperse(&docs, Doc::text(", ")))
            }
            Pattern::Typed(inner, ty) => parens(
                self.format_pattern(&inner.value)
                    .space(operator(":"))
                    .space(self.format_expr(&ty.value)),
            ),
            Pattern::AnonCtor(elems) => {
                let docs: Vec<Doc> = elems
                    .iter()
                    .map(|e| self.format_pattern(&e.value))
                    .collect();
                Doc::text("\u{27e8}")
                    .cat(intersperse(&docs, Doc::text(", ")))
                    .cat(Doc::text("\u{27e9}"))
            }
        }
    }
    /// Format a do-notation action.
    fn format_do_action(&self, action: &DoAction) -> Doc {
        match action {
            DoAction::Let(name, val) => keyword("let")
                .space(ident(name))
                .space(operator(":="))
                .space(self.format_expr(&val.value)),
            DoAction::LetTyped(name, ty, val) => keyword("let")
                .space(ident(name))
                .space(operator(":"))
                .space(self.format_expr(&ty.value))
                .space(operator(":="))
                .space(self.format_expr(&val.value)),
            DoAction::Bind(name, val) => ident(name)
                .space(operator("<-"))
                .space(self.format_expr(&val.value)),
            DoAction::Expr(expr) => self.format_expr(&expr.value),
            DoAction::Return(expr) => keyword("return").space(self.format_expr(&expr.value)),
            DoAction::BindTyped(name, ty, val) => keyword("let")
                .space(ident(name))
                .space(operator(":"))
                .space(self.format_expr(&ty.value))
                .space(operator("<-"))
                .space(self.format_expr(&val.value)),
            DoAction::BindPattern(pat, ty, val) | DoAction::LetPattern(pat, ty, val) => {
                let mut doc = keyword("let").space(self.format_pattern(&pat.value));
                if let Some(ty) = ty {
                    doc = doc.space(operator(":")).space(self.format_expr(&ty.value));
                }
                let op = if matches!(action, DoAction::BindPattern(..)) {
                    "<-"
                } else {
                    ":="
                };
                doc.space(operator(op)).space(self.format_expr(&val.value))
            }
            DoAction::Unread(what) => Doc::text(unread_do_comment(&what.value)),
        }
    }
    /// Format a top-level declaration.
    #[allow(missing_docs)]
    pub fn format_decl(&self, decl: &Decl) -> Doc {
        match decl {
            Decl::Definition {
                name,
                univ_params,
                binders,
                ty,
                val,
                attrs,
                ..
            } => {
                let mut doc = Doc::Nil;
                if !attrs.is_empty() {
                    let attr_docs: Vec<Doc> =
                        attrs.iter().map(|a| Doc::text(format!("{}", a))).collect();
                    doc = doc
                        .cat(Doc::text("@["))
                        .cat(intersperse(&attr_docs, Doc::text(", ")))
                        .cat(Doc::text("]"))
                        .cat(Doc::HardLine);
                }
                doc = doc.cat(keyword("def")).space(decl_name(name));
                if !univ_params.is_empty() {
                    let up_docs: Vec<Doc> = univ_params.iter().map(|u| ident(u)).collect();
                    doc = doc
                        .cat(Doc::text(".{"))
                        .cat(intersperse(&up_docs, Doc::text(", ")))
                        .cat(Doc::text("}"));
                }
                doc = self.format_signature_binders(doc, binders);
                if let Some(ty_expr) = ty {
                    doc = doc
                        .space(operator(":"))
                        .space(self.format_expr(&ty_expr.value));
                }
                doc = doc
                    .space(operator(":="))
                    .cat(Doc::SoftLine)
                    .cat(self.format_expr(&val.value).nest(self.config.indent_size));
                doc.group()
            }
            Decl::Theorem {
                name,
                univ_params,
                binders,
                ty,
                proof,
                attrs,
                ..
            } => {
                let mut doc = Doc::Nil;
                if !attrs.is_empty() {
                    let attr_docs: Vec<Doc> =
                        attrs.iter().map(|a| Doc::text(format!("{}", a))).collect();
                    doc = doc
                        .cat(Doc::text("@["))
                        .cat(intersperse(&attr_docs, Doc::text(", ")))
                        .cat(Doc::text("]"))
                        .cat(Doc::HardLine);
                }
                doc = doc.cat(keyword("theorem")).space(decl_name(name));
                if !univ_params.is_empty() {
                    let up_docs: Vec<Doc> = univ_params.iter().map(|u| ident(u)).collect();
                    doc = doc
                        .cat(Doc::text(".{"))
                        .cat(intersperse(&up_docs, Doc::text(", ")))
                        .cat(Doc::text("}"));
                }
                doc = self.format_signature_binders(doc, binders);
                doc = doc
                    .space(operator(":"))
                    .space(self.format_expr(&ty.value))
                    .space(operator(":="))
                    .cat(Doc::SoftLine)
                    .cat(self.format_expr(&proof.value).nest(self.config.indent_size));
                doc.group()
            }
            Decl::Axiom {
                name,
                univ_params,
                binders,
                ty,
                ..
            } => {
                let mut doc = keyword("axiom").space(decl_name(name));
                if !univ_params.is_empty() {
                    let up_docs: Vec<Doc> = univ_params.iter().map(|u| ident(u)).collect();
                    doc = doc
                        .cat(Doc::text(".{"))
                        .cat(intersperse(&up_docs, Doc::text(", ")))
                        .cat(Doc::text("}"));
                }
                self.format_signature_binders(doc, binders)
                    .space(operator(":"))
                    .space(self.format_expr(&ty.value))
            }
            // The block declarations and instances have many parts
            // (universes, binders of every kind, parents, constructor,
            // modifiers, priority, `where` methods, `deriving`, ...);
            // they are written by the pretty printer, whose output the
            // parser reads back to the same AST, so formatting never drops
            // a part of them.
            Decl::Inductive { .. }
            | Decl::InstanceDecl { .. }
            | Decl::Structure { .. }
            | Decl::ClassDecl { .. }
            | Decl::ClassAbbrev { .. }
            | Decl::Alias { .. } => printed_decl(decl),
            Decl::Import { path } => keyword("import").space(Doc::text(path.join("."))),
            Decl::Namespace { name, decls } => {
                let mut doc = keyword("namespace").space(ident(name));
                for d in decls {
                    doc = doc
                        .cat(Doc::HardLine)
                        .cat(Doc::HardLine)
                        .cat(self.format_decl(&d.value));
                }
                doc = doc
                    .cat(Doc::HardLine)
                    .cat(keyword("end"))
                    .space(ident(name));
                doc
            }
            Decl::Open { path, names, extra } => {
                let mut doc = keyword("open");
                if extra.scoped {
                    doc = doc.space(keyword("scoped"));
                }
                doc = doc.space(Doc::text(path.join(".")));
                for more in &extra.more {
                    doc = doc.space(Doc::text(more.join(".")));
                }
                if !names.is_empty() {
                    let name_docs: Vec<Doc> = names.iter().map(|n| ident(n)).collect();
                    doc = doc.space(parens(intersperse(&name_docs, Doc::text(" "))));
                }
                if !extra.hiding.is_empty() {
                    let name_docs: Vec<Doc> = extra.hiding.iter().map(|n| ident(n)).collect();
                    doc = doc
                        .space(keyword("hiding"))
                        .space(intersperse(&name_docs, Doc::text(" ")));
                }
                if !extra.renaming.is_empty() {
                    let pairs: Vec<Doc> = extra
                        .renaming
                        .iter()
                        .map(|(from, to)| Doc::text(format!("{from} \u{2192} {to}")))
                        .collect();
                    doc = doc
                        .space(keyword("renaming"))
                        .space(intersperse(&pairs, Doc::text(", ")));
                }
                doc
            }
            _ => Doc::text("<unsupported decl>"),
        }
    }
    /// Format an entire module (list of declarations).
    #[allow(missing_docs)]
    pub fn format_module(&self, decls: &[Located<Decl>]) -> Doc {
        let decl_docs: Vec<Doc> = decls.iter().map(|d| self.format_decl(&d.value)).collect();
        if self.config.blank_between_decls {
            intersperse(&decl_docs, Doc::HardLine.cat(Doc::HardLine))
        } else {
            vcat(&decl_docs)
        }
    }
}

/// `decl` as the pretty printer writes it (universes shown), one [`Doc`]
/// line per printed line.
fn printed_decl(decl: &Decl) -> Doc {
    let config = crate::prettyprint::PrettyConfig::new().with_show_universes(true);
    let text = crate::prettyprint::print_decl_with_config(decl, config);
    let mut doc = Doc::Nil;
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            doc = doc.cat(Doc::HardLine);
        }
        doc = doc.cat(Doc::text(line));
    }
    doc
}

/// A declaration or binder name, with `«…»` around a component that would
/// not lex back as that identifier (`theorem «a b»`).
fn decl_name(name: &str) -> Doc {
    ident(&crate::prettyprint::types::signatures::quoted_name(name))
}
