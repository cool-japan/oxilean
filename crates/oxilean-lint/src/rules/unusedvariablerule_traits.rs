//! # UnusedVariableRule - Trait Implementations
//!
//! This module contains trait implementations for `UnusedVariableRule`.
//!
//! ## Implemented Traits
//!
//! - `LintRule`
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use crate::framework::{
    collect_var_refs, is_camel_case, is_pascal_case, is_snake_case, lint_ids, to_snake_case,
    AutoFix, LintCategory, LintContext, LintDiagnostic, LintId, LintRule, Severity, SourceRange,
};
use oxilean_parse::{Binder, Decl, DoAction, Located, MatchArm, Pattern, Span, SurfaceExpr};

use super::types::UnusedVariableRule;

impl LintRule for UnusedVariableRule {
    fn id(&self) -> LintId {
        lint_ids::unused_variable()
    }
    fn name(&self) -> &str {
        "unused variable"
    }
    fn description(&self) -> &str {
        "detects variables that are declared but never used"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn category(&self) -> LintCategory {
        LintCategory::Correctness
    }
    fn check_decl(&self, ctx: &mut LintContext<'_>, decl: &Located<Decl>) {
        if let Decl::Definition { .. } | Decl::Theorem { .. } = &decl.value {
            self.check_signature_binders(ctx, decl);
            if let Some(value) = decl.value.written_value() {
                self.check_expr_for_unused(ctx, value);
            }
        }
    }
    fn check_expr(&self, ctx: &mut LintContext<'_>, expr: &Located<SurfaceExpr>) {
        self.check_expr_for_unused(ctx, expr);
    }
}

impl UnusedVariableRule {
    /// The binders written before the colon of a definition or theorem.
    ///
    /// A binder is used when its name occurs in a later binder type, in the
    /// written type or in the value: `theorem t (α : Type) (x : α) : x = x`
    /// uses both. When the value holds a part the reference collector does
    /// not look into (a tactic block, `do`, `calc`, …), an occurrence there
    /// cannot be ruled out and nothing is reported.
    fn check_signature_binders(&self, ctx: &mut LintContext<'_>, decl: &Located<Decl>) {
        let binders = decl.value.signature_binders();
        let Some(value) = decl.value.written_value() else {
            return;
        };
        if !fully_visible(&value.value) {
            return;
        }
        for (index, binder) in binders.iter().enumerate() {
            if binder.name.starts_with('_') {
                continue;
            }
            let mut refs = collect_var_refs(&value.value);
            if let Some(ty) = decl.value.written_type() {
                refs.extend(collect_var_refs(&ty.value));
            }
            for later in &binders[index + 1..] {
                if let Some(ty) = &later.ty {
                    refs.extend(collect_var_refs(&ty.value));
                }
            }
            if !refs.contains(&binder.name) {
                ctx.emit(
                    LintDiagnostic::new(
                        self.id(),
                        Severity::Warning,
                        format!("unused variable `{}`", binder.name),
                        SourceRange::from_span(&decl.span),
                    )
                    .with_note("if this is intentional, prefix the name with `_`"),
                );
            }
        }
    }
}

/// Whether `collect_var_refs` sees every variable occurrence of `expr`.
fn fully_visible(expr: &SurfaceExpr) -> bool {
    let binder_types = |binders: &[Binder]| {
        binders
            .iter()
            .all(|b| b.ty.as_ref().is_none_or(|t| fully_visible(&t.value)))
    };
    match expr {
        SurfaceExpr::Sort(_) | SurfaceExpr::Var(_) | SurfaceExpr::Lit(_) | SurfaceExpr::Hole => {
            true
        }
        SurfaceExpr::App(f, a) | SurfaceExpr::Ann(f, a) => {
            fully_visible(&f.value) && fully_visible(&a.value)
        }
        SurfaceExpr::Lam(binders, body) | SurfaceExpr::Pi(binders, body) => {
            binder_types(binders) && fully_visible(&body.value)
        }
        SurfaceExpr::Let(_, ty, val, body) => {
            ty.as_ref().is_none_or(|t| fully_visible(&t.value))
                && fully_visible(&val.value)
                && fully_visible(&body.value)
        }
        SurfaceExpr::If(c, t, e) | SurfaceExpr::Have(_, c, t, e) => {
            fully_visible(&c.value) && fully_visible(&t.value) && fully_visible(&e.value)
        }
        SurfaceExpr::Match(scrut, arms) => {
            fully_visible(&scrut.value)
                && arms
                    .iter()
                    .all(|arm| arm.guard.is_none() && fully_visible(&arm.rhs.value))
        }
        SurfaceExpr::Proj(e, _) | SurfaceExpr::Return(e) => fully_visible(&e.value),
        SurfaceExpr::ListLit(elems)
        | SurfaceExpr::Tuple(elems)
        | SurfaceExpr::AnonymousCtor(elems) => elems.iter().all(|e| fully_visible(&e.value)),
        SurfaceExpr::Notation(n) => n.args.iter().all(|e| fully_visible(&e.value)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::LintConfig;
    use oxilean_parse::{Lexer, Parser};

    fn unused_messages(src: &str) -> Vec<String> {
        let mut parser = Parser::new(Lexer::new(src).tokenize());
        let decl = parser.parse_decl().expect("declaration parses");
        let config = LintConfig::default();
        let mut ctx = LintContext::new(src, &config);
        UnusedVariableRule::new().check_decl(&mut ctx, &decl);
        ctx.diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect()
    }

    #[test]
    fn head_binders_used_in_the_statement_are_used() {
        assert!(unused_messages("theorem t (α : Type) (x : α) : x = x := rfl").is_empty());
        assert!(unused_messages("theorem t (n : Nat) (h : n = 0) : n = 0 := h").is_empty());
        assert!(unused_messages("def f {α : Type} (x : α) : α := x").is_empty());
    }

    #[test]
    fn head_binder_used_nowhere_is_reported() {
        assert_eq!(
            unused_messages("def f (n : Nat) (m : Nat) : Nat := m"),
            vec!["unused variable `n`".to_string()]
        );
        assert!(unused_messages("def f (_n : Nat) : Nat := 0").is_empty());
    }

    #[test]
    fn head_binders_are_not_reported_behind_a_tactic_block() {
        assert!(unused_messages("theorem t (n : Nat) (h : n = 0) : True := by trivial").is_empty());
    }

    #[test]
    fn the_proofs_own_lambda_binders_are_still_checked() {
        assert_eq!(
            unused_messages("theorem t (n : Nat) : forall (m : Nat), n = n := fun m -> rfl"),
            vec!["unused variable `m`".to_string()]
        );
    }
}
