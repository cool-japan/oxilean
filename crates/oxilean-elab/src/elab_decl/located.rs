//! Declaration elaboration that also says where an error happened.

use super::functions::elaborate_decl;
use super::types::{DeclElabError, PendingDecl};
use crate::elaborate::error_span;
use crate::tactic::trace::{recorder, DeclTrace};
use oxilean_kernel::{Environment, Expr};
use oxilean_parse::{Decl, Located, Span, SurfaceExpr};

/// A [`DeclElabError`] with the span of the surface expression it came from, when there is one.
#[derive(Clone, Debug)]
pub struct LocatedDeclElabError {
    /// The error, exactly as [`elaborate_decl`] returns it.
    pub error: DeclElabError,
    /// Span (character offsets into the parsed source) of the innermost surface expression the
    /// error propagated from unchanged, or `None` when the error does not come from an
    /// expression (an unsupported declaration form, a duplicate name, ...). Callers fall back to
    /// the span of the declaration. Lean's place of the error: for an unknown field
    /// (`xs.foo`), the field name.
    pub span: Option<Span>,
    /// Span of the surface expression the error propagated from (the whole `xs.foo` where
    /// [`LocatedDeclElabError::span`] is the field): the term Lean's `exceptionToSorry`
    /// replaces by `sorry` before it goes on.
    pub node: Option<Span>,
}

impl std::fmt::Display for LocatedDeclElabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for LocatedDeclElabError {}

/// [`elaborate_decl`], plus the span of the expression an error came from.
///
/// The span is taken from the per-thread record of [`error_span`]: it is used only when the
/// recorded error is the one inside the returned [`DeclElabError::Elab`] (compared by the `Debug`
/// form of the [`crate::elaborate::ElabError`]), so a span is never attached to an error it does
/// not belong to.
pub fn elaborate_decl_located(
    env: &Environment,
    decl: &Decl,
) -> Result<PendingDecl, LocatedDeclElabError> {
    located(|| elaborate_decl(env, decl))
}

/// [`super::functions::elaborate_check_term`] (the term of `#check arg`: its value and type),
/// plus the span of the expression an error came from, as [`elaborate_decl_located`].
pub fn elaborate_check_located(
    env: &Environment,
    arg: &Located<SurfaceExpr>,
) -> Result<(Expr, Expr), LocatedDeclElabError> {
    located(|| super::functions::elaborate_check_term(env, arg))
}

/// `run` with the span of the expression its error came from (see [`elaborate_decl_located`]).
fn located<T>(run: impl FnOnce() -> Result<T, DeclElabError>) -> Result<T, LocatedDeclElabError> {
    // Metavariable ids restart with each declaration: forget the names of the last one's.
    crate::tactic::trace::pp::clear_meta_names();
    error_span::reset();
    let result = run();
    let recorded = error_span::last();
    error_span::reset();
    result.map_err(|error| {
        let rec = match (&error, recorded) {
            (DeclElabError::Elab(e), Some(rec)) if format!("{e:?}") == rec.error_debug => Some(rec),
            _ => None,
        };
        LocatedDeclElabError {
            error,
            span: rec.as_ref().map(|r| r.report.clone()),
            node: rec.map(|r| r.span),
        }
    })
}

/// [`elaborate_decl_located`] with every step of the declaration's `by` blocks recorded: the
/// traced tactic runs ([`DeclTrace`]), whose goal keys carry `trace_name` as the declaration.
/// The elaboration itself is the same as without the trace.
pub fn elaborate_decl_traced(
    env: &Environment,
    decl: &Decl,
    trace_name: &str,
) -> (Result<PendingDecl, LocatedDeclElabError>, DeclTrace) {
    elaborate_decl_traced_timed(env, decl, trace_name, false)
}

/// [`elaborate_decl_traced`], measuring the time of every step when `timing` (otherwise no
/// clock is read and [`crate::tactic::trace::TraceStep::elapsed`] stays `None`).
pub fn elaborate_decl_traced_timed(
    env: &Environment,
    decl: &Decl,
    trace_name: &str,
    timing: bool,
) -> (Result<PendingDecl, LocatedDeclElabError>, DeclTrace) {
    let blocks = decl.tactic_blocks();
    recorder::begin_timed(trace_name, &blocks, timing);
    let result = elaborate_decl_located(env, decl);
    let trace = recorder::finish();
    (result, trace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_parse::Parser;

    fn first_decl(src: &str) -> Decl {
        let mut parser = Parser::from_source(src);
        match parser.parse_decl() {
            Ok(d) => d.value,
            Err(e) => panic!("parse: {e}"),
        }
    }

    #[test]
    fn unknown_name_points_at_the_name() {
        let src = "theorem t (p : Prop) : p ∧ Foo := sorry";
        let decl = first_decl(src);
        let env = Environment::new();
        let err = match elaborate_decl_located(&env, &decl) {
            Ok(_) => panic!("must fail"),
            Err(e) => e,
        };
        let span = err
            .span
            .clone()
            .unwrap_or_else(|| panic!("no span: {err:?}"));
        let text: String = src
            .chars()
            .skip(span.start)
            .take(span.end - span.start)
            .collect();
        // `And` is not in an empty environment: the innermost failing node is the `∧`
        // application or the name itself; either way the span lies inside the statement.
        assert!(text.contains('∧') || text == "Foo", "span text {text:?}");
        assert!(span.end <= src.chars().count());
    }

    #[test]
    fn message_is_unchanged() {
        let decl = first_decl("theorem t : Foo := sorry");
        let env = Environment::new();
        let plain = elaborate_decl(&env, &decl).err().map(|e| e.to_string());
        let located = elaborate_decl_located(&env, &decl)
            .err()
            .map(|e| e.to_string());
        assert_eq!(plain, located);
        assert!(plain.is_some());
    }

    #[test]
    fn non_expression_errors_have_no_span() {
        let decl = first_decl("import Foo.Bar");
        let env = Environment::new();
        match elaborate_decl_located(&env, &decl) {
            Ok(_) => panic!("import must not elaborate"),
            Err(e) => assert!(e.span.is_none(), "{e:?}"),
        }
    }
}
