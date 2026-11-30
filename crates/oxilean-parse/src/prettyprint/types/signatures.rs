//! Printing of declaration signatures: `theorem`, `lemma`, `def`, `abbrev`,
//! `opaque`, `axiom`, `example` and `instance`.
//!
//! The output is the syntax the parser reads (see
//! `parser_impl::types::signatures`), as in Lean 4:
//!
//! ```text
//! theorem foo.{u} {α : Type u} [Monoid α] (x : α) : x * 1 = x := v
//! ```
//!
//! Names print with `«…»` around a component the lexer would not read back
//! as that identifier; binders print as written (see
//! [`PrettyPrinter::print_block_binder`]).

use super::*;
use crate::lexer::Lexer;
use crate::tokens::TokenKind;

/// The parts of a declaration with a signature, borrowed from the `Decl`
/// being printed.
pub(super) struct SignatureParts<'a> {
    /// The keyword(s) before the name (`"theorem"`, `"instance (priority := …)"`
    /// is printed by the caller).
    pub(super) keyword: &'a str,
    /// The name, if the declaration has one in the source.
    pub(super) name: Option<&'a str>,
    /// Universe parameters.
    pub(super) univ_params: &'a [String],
    /// Binders before the colon.
    pub(super) binders: &'a [Binder],
    /// The type, if written.
    pub(super) ty: Option<&'a Located<SurfaceExpr>>,
}

/// Whether `text` lexes back as the single identifier `text`.
fn lexes_as_ident(text: &str) -> bool {
    let tokens = Lexer::new(text).tokenize();
    match tokens.as_slice() {
        [first, last] => {
            matches!(&first.kind, TokenKind::Ident(s) if s == text)
                && last.kind == TokenKind::Eof
                && first.span.end.saturating_sub(first.span.start) == text.chars().count()
        }
        _ => false,
    }
}

/// The components of a joined declaration name: split at the dots that are
/// not inside `«…»`.
fn name_components(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in name.char_indices() {
        match c {
            '\u{AB}' => quoted = true,
            '\u{BB}' => quoted = false,
            '.' if !quoted => {
                parts.push(&name[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&name[start..]);
    parts
}

/// Whether `word` is a keyword the parser takes as a component of a dotted
/// name (`Monic.def`, `Prop.forall`); such a component needs no quotes there.
fn word_keyword(word: &str) -> bool {
    let tokens = Lexer::new(word).tokenize();
    match tokens.as_slice() {
        [first, last] => {
            last.kind == TokenKind::Eof
                && !matches!(first.kind, TokenKind::Ident(_) | TokenKind::Error(_))
                && first.span.end.saturating_sub(first.span.start) == word.chars().count()
                && word.chars().all(char::is_alphabetic)
        }
        _ => false,
    }
}

/// `name` written so that the parser reads it back: each component that
/// does not lex as itself is quoted with `«…»` (a keyword written as a word
/// is left as it is in a dotted name, as the parser reads it there).
pub(crate) fn quoted_name(name: &str) -> String {
    let parts = name_components(name);
    let dotted = parts.len() > 1;
    parts
        .iter()
        .map(|part| {
            let keep = part.starts_with('\u{AB}')
                || lexes_as_ident(part)
                || (dotted && word_keyword(part));
            if keep {
                (*part).to_string()
            } else {
                format!("\u{AB}{}\u{BB}", part)
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A variable name written so that the term parser reads it back: a
/// component with a letter that does not lex as itself (`Type`, `a b`) is
/// quoted with `«…»`. Operator names (`+`, `Eq` from `=`) and numeric
/// projections (`x.1`) are left as they are.
pub(crate) fn quoted_term_name(name: &str) -> String {
    if !name.chars().any(char::is_alphabetic) || lexes_as_ident(name) {
        return name.to_string();
    }
    name_components(name)
        .iter()
        .map(|part| {
            let keep = part.starts_with('\u{AB}')
                || !part.chars().any(char::is_alphabetic)
                || lexes_as_ident(part);
            if keep {
                (*part).to_string()
            } else {
                format!("\u{AB}{}\u{BB}", part)
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// The type and the default of a binder whose type is `optParam T v` (the
/// representation of `(x : T := v)`).
fn opt_param_parts(ty: &SurfaceExpr) -> Option<(&Located<SurfaceExpr>, &Located<SurfaceExpr>)> {
    let SurfaceExpr::App(head, default) = ty else {
        return None;
    };
    let SurfaceExpr::App(opt, inner) = &head.value else {
        return None;
    };
    matches!(&opt.value, SurfaceExpr::Var(name) if name == "optParam").then_some((inner, default))
}

impl PrettyPrinter {
    /// Print a declaration name, quoting components where needed.
    pub(super) fn print_decl_name(&mut self, name: &str) -> fmt::Result {
        write!(self.buffer, "{}", quoted_name(name))
    }
    /// Print `.{u, v}` when there are universe parameters.
    pub(super) fn print_univ_params(&mut self, univ_params: &[String]) -> fmt::Result {
        if !univ_params.is_empty() {
            write!(self.buffer, ".{{{}}}", univ_params.join(", "))?;
        }
        Ok(())
    }
    /// Print one binder as written: `(x : T)`, `(x : T := v)`, `{x}`,
    /// `{{x : T}}`, `[C a]` (anonymous instance), `[inst : C a]`.
    pub(super) fn print_block_binder(&mut self, binder: &Binder) -> fmt::Result {
        let (open, close) = match binder.info {
            BinderKind::Default => ("(", ")"),
            BinderKind::Implicit => ("{", "}"),
            BinderKind::Instance => ("[", "]"),
            BinderKind::StrictImplicit => ("{{", "}}"),
        };
        write!(self.buffer, " {}", open)?;
        match (&binder.info, &binder.ty) {
            (BinderKind::Instance, Some(ty)) if binder.name == "_" => {
                self.print_expr(&ty.value)?;
            }
            (_, ty) => {
                if binder.name == "_" {
                    write!(self.buffer, "_")?;
                } else {
                    self.print_decl_name(&binder.name)?;
                }
                if let Some(ty) = ty.as_deref() {
                    match (&binder.info, opt_param_parts(&ty.value)) {
                        (BinderKind::Default, Some((inner, default))) => {
                            write!(self.buffer, " : ")?;
                            self.print_expr(&inner.value)?;
                            write!(self.buffer, " := ")?;
                            self.print_expr(&default.value)?;
                        }
                        _ => {
                            write!(self.buffer, " : ")?;
                            self.print_expr(&ty.value)?;
                        }
                    }
                }
            }
        }
        write!(self.buffer, "{}", close)
    }
    /// Print `keyword name.{u} binders [: type]`.
    pub(super) fn print_signature(&mut self, parts: SignatureParts<'_>) -> fmt::Result {
        write!(self.buffer, "{}", parts.keyword)?;
        if let Some(name) = parts.name {
            write!(self.buffer, " ")?;
            self.print_decl_name(name)?;
            self.print_univ_params(parts.univ_params)?;
        }
        for binder in parts.binders {
            self.print_block_binder(binder)?;
        }
        if let Some(ty) = parts.ty {
            write!(self.buffer, " : ")?;
            self.print_expr(&ty.value)?;
        }
        Ok(())
    }
    /// Print ` := value`.
    pub(super) fn print_value(&mut self, value: &Located<SurfaceExpr>) -> fmt::Result {
        write!(self.buffer, " := ")?;
        self.print_expr(&value.value)
    }
}
