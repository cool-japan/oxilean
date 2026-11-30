//! Printing of the block terms of `crate::ast_impl::term_forms`: multi-
//! scrutinee matches, alternatives lambdas, destructuring `let` / `have`,
//! the extra `do` items and `calc` chains.
//!
//! The output re-parses to the same tree: items of a `do` block and steps of
//! a `calc` chain are separated by `;`, and a block term that would swallow
//! the separators or alternatives after it is put in parentheses.

use super::*;
use crate::notation_system::NotationItem;

/// Relation symbols that a calc step prints between its sides (the parser
/// reads each of them as a binary operator).
const INFIX_RELATIONS: &[&str] = &[
    "=", "\u{2260}", "<", "\u{2264}", ">", "\u{2265}", "\u{2194}", "\u{2227}", "\u{2228}", "+",
    "-", "*", "/", "%", "^", "&&", "||",
];

/// Whether the printed form of `expr` ends in a block term that would take
/// a following `;` or `|` (a `do` block, a `by` block, a match, an
/// alternatives lambda or a calc chain), either itself or as the last,
/// unbracketed part of a lambda, binder, `let`, `have`, `if`, `show`, ….
fn ends_in_block(expr: &SurfaceExpr) -> bool {
    match expr {
        SurfaceExpr::Do(_)
        | SurfaceExpr::ByTactic(_)
        | SurfaceExpr::Match(_, _)
        | SurfaceExpr::MultiMatch(_)
        | SurfaceExpr::LamAlts(_)
        | SurfaceExpr::Calc(_)
        | SurfaceExpr::CalcFrom(_, _) => true,
        SurfaceExpr::Lam(_, body)
        | SurfaceExpr::Pi(_, body)
        | SurfaceExpr::Let(_, _, _, body)
        | SurfaceExpr::Have(_, _, _, body)
        | SurfaceExpr::Suffices(_, _, body)
        | SurfaceExpr::Show(_, body)
        | SurfaceExpr::If(_, _, body)
        | SurfaceExpr::Return(body) => ends_in_block(&body.value),
        SurfaceExpr::LetPattern(binding) => ends_in_block(&binding.body.value),
        SurfaceExpr::Range(_, Some(hi)) => ends_in_block(&hi.value),
        _ => false,
    }
}

/// Operator names that the parser produces for infix symbols and that do
/// not re-parse in prefix position (`+ a b`), so an application of one of
/// them to two arguments is printed infix.
const SYMBOLIC_OPERATORS: &[&str] = &["+", "-", "*", "/", "%", "^", "&&", "||"];

/// Whether `expr` is `op lhs rhs` for a symbolic operator `op`, printed
/// infix by [`PrettyPrinter::print_symbolic_binop`]: in function position
/// (`(a + b) c`, `(a + b) (x := 1)`) it needs brackets.
pub(super) fn is_symbolic_binop(expr: &SurfaceExpr) -> bool {
    match expr {
        SurfaceExpr::App(fun_part, _) => match &fun_part.value {
            SurfaceExpr::App(head, _) => {
                matches!(&head.value, SurfaceExpr::Var(op) if SYMBOLIC_OPERATORS.contains(&op.as_str()))
            }
            _ => false,
        },
        _ => false,
    }
}

impl PrettyPrinter {
    /// Print the function part of an application or named argument,
    /// bracketed when it is an infix operator application.
    pub(super) fn print_function_part(&mut self, fun_part: &SurfaceExpr) -> fmt::Result {
        if is_symbolic_binop(fun_part) {
            write!(self.buffer, "(")?;
            self.print_expr(fun_part)?;
            write!(self.buffer, ")")
        } else {
            self.print_expr(fun_part)
        }
    }
    /// Print `op lhs rhs` infix when `fun_part` is `op lhs` for a symbolic
    /// operator `op`; returns `None` when the application is not such a
    /// binary operator application. Both sides are printed as atoms, so the
    /// grouping survives re-parsing whatever the operator precedences are.
    /// Print a notation from its items: atoms in their main spelling,
    /// arguments as atoms (parenthesized unless atomic), single spaces
    /// between all pieces so that no two symbols fuse into another token.
    pub(super) fn print_notation(&mut self, n: &NotationApp) -> fmt::Result {
        let config = self.config.clone();
        let text = n.try_render(|arg| {
            let mut sub = PrettyPrinter::with_config(config.clone());
            sub.print_atom(&arg.value)?;
            Ok::<String, fmt::Error>(sub.buffer)
        })?;
        write!(self.buffer, "{text}")
    }
    pub(super) fn print_symbolic_binop(
        &mut self,
        fun_part: &SurfaceExpr,
        rhs: &SurfaceExpr,
    ) -> Option<fmt::Result> {
        let SurfaceExpr::App(head, lhs) = fun_part else {
            return None;
        };
        let SurfaceExpr::Var(op) = &head.value else {
            return None;
        };
        if !SYMBOLIC_OPERATORS.contains(&op.as_str()) {
            return None;
        }
        let op = op.clone();
        Some((|| {
            self.print_atom(&lhs.value)?;
            write!(self.buffer, " {} ", op)?;
            self.print_atom(rhs)
        })())
    }
    /// Print `expr` where a following `;` or `|` belongs to an enclosing
    /// block: when `last` is false, a block term that would take it is
    /// parenthesized.
    pub(super) fn print_block_operand(&mut self, expr: &SurfaceExpr, last: bool) -> fmt::Result {
        if !last && ends_in_block(expr) {
            write!(self.buffer, "(")?;
            self.print_expr(expr)?;
            write!(self.buffer, ")")
        } else {
            self.print_expr(expr)
        }
    }
    /// Print a tuple, anonymous constructor or type-ascribed pattern.
    pub(super) fn print_product_pattern(&mut self, pat: &Pattern) -> fmt::Result {
        if let Pattern::Typed(inner, ty) = pat {
            write!(self.buffer, "(")?;
            self.print_pattern(&inner.value)?;
            write!(self.buffer, " : ")?;
            self.print_expr(&ty.value)?;
            return write!(self.buffer, ")");
        }
        let (open, close, elems) = match pat {
            Pattern::Tuple(elems) => ("(", ")", elems),
            Pattern::AnonCtor(elems) => ("\u{27e8}", "\u{27e9}", elems),
            _ => return self.print_pattern(pat),
        };
        write!(self.buffer, "{}", open)?;
        for (i, elem) in elems.iter().enumerate() {
            if i > 0 {
                write!(self.buffer, ", ")?;
            }
            self.print_pattern(&elem.value)?;
        }
        write!(self.buffer, "{}", close)
    }
    /// Print one pattern of a row (an or-pattern needs brackets there).
    fn print_row_pattern(&mut self, pat: &Pattern) -> fmt::Result {
        if matches!(pat, Pattern::Or(_, _)) {
            write!(self.buffer, "(")?;
            self.print_pattern(pat)?;
            write!(self.buffer, ")")
        } else {
            self.print_pattern(pat)
        }
    }
    /// Print alternatives, one per line: `| p, q | r, s => rhs`.
    pub(super) fn print_match_alts(&mut self, alts: &[MatchAlt]) -> fmt::Result {
        for (index, alt) in alts.iter().enumerate() {
            writeln!(self.buffer)?;
            self.write_indent();
            write!(self.buffer, "|")?;
            for (r, row) in alt.rows.iter().enumerate() {
                if r > 0 {
                    write!(self.buffer, " |")?;
                }
                for (i, pat) in row.iter().enumerate() {
                    write!(self.buffer, "{}", if i > 0 { ", " } else { " " })?;
                    self.print_row_pattern(&pat.value)?;
                }
            }
            write!(self.buffer, " => ")?;
            self.print_block_operand(&alt.rhs.value, index + 1 == alts.len())?;
        }
        Ok(())
    }
    /// Print `match (motive := T) h : e₁, e₂ with | … `.
    pub(super) fn print_multi_match(&mut self, m: &MultiMatch) -> fmt::Result {
        write!(self.buffer, "match ")?;
        if let Some(motive) = &m.motive {
            write!(self.buffer, "(motive := ")?;
            self.print_expr(&motive.value)?;
            write!(self.buffer, ") ")?;
        }
        for (i, scrutinee) in m.scrutinees.iter().enumerate() {
            if i > 0 {
                write!(self.buffer, ", ")?;
            }
            if let Some(name) = &scrutinee.name {
                write!(self.buffer, "{} : ", name)?;
            }
            self.print_expr(&scrutinee.expr.value)?;
        }
        write!(self.buffer, " with")?;
        self.print_match_alts(&m.alts)
    }
    /// Print `let ⟨a, b⟩ : T := v in body` / `have ⟨a, b⟩ : T := v; body`.
    pub(super) fn print_pattern_let(&mut self, binding: &PatternLet) -> fmt::Result {
        let (keyword, separator) = match binding.keyword {
            LocalKeyword::Let => ("let", " in "),
            LocalKeyword::Have => ("have", "; "),
        };
        write!(self.buffer, "{} ", keyword)?;
        self.print_pattern_atom(&binding.pattern.value)?;
        if let Some(ty) = &binding.ty {
            write!(self.buffer, " : ")?;
            self.print_expr(&ty.value)?;
        }
        write!(self.buffer, " := ")?;
        self.print_block_operand(&binding.val.value, false)?;
        write!(self.buffer, "{}", separator)?;
        self.print_expr(&binding.body.value)
    }
    /// Print a `do` item that binds a typed name or a pattern.
    pub(super) fn print_do_binding(&mut self, action: &DoAction, last: bool) -> fmt::Result {
        let la = self.left_arrow().to_string();
        match action {
            DoAction::BindTyped(name, ty, val) => {
                write!(self.buffer, "let {} : ", name)?;
                self.print_expr(&ty.value)?;
                write!(self.buffer, " {} ", la)?;
                self.print_block_operand(&val.value, last)
            }
            DoAction::BindPattern(pat, ty, val) | DoAction::LetPattern(pat, ty, val) => {
                write!(self.buffer, "let ")?;
                self.print_pattern_atom(&pat.value)?;
                if let Some(ty) = ty {
                    write!(self.buffer, " : ")?;
                    self.print_expr(&ty.value)?;
                }
                if matches!(action, DoAction::BindPattern(..)) {
                    write!(self.buffer, " {} ", la)?;
                } else {
                    write!(self.buffer, " := ")?;
                }
                self.print_block_operand(&val.value, last)
            }
            _ => Ok(()),
        }
    }
    /// Print one side of an infix relation (applications and atoms as they
    /// are, anything else in parentheses).
    fn print_relation_side(&mut self, expr: &SurfaceExpr) -> fmt::Result {
        if matches!(expr, SurfaceExpr::App(_, _)) {
            self.print_expr(expr)
        } else {
            self.print_atom(expr)
        }
    }
    /// Print a calc chain, steps separated by `;`.
    pub(super) fn print_calc(
        &mut self,
        head: Option<&SurfaceExpr>,
        steps: &[CalcStep],
    ) -> fmt::Result {
        write!(self.buffer, "calc")?;
        if let Some(head) = head {
            write!(self.buffer, " ")?;
            self.print_expr(head)?;
        }
        for (index, step) in steps.iter().enumerate() {
            if index > 0 || head.is_some() {
                write!(self.buffer, ";")?;
            }
            write!(self.buffer, "\n  ")?;
            if INFIX_RELATIONS.contains(&step.rel.as_str()) {
                self.print_relation_side(&step.lhs.value)?;
                write!(self.buffer, " {} ", step.rel)?;
                self.print_relation_side(&step.rhs.value)?;
            } else {
                write!(self.buffer, "{} ", step.rel)?;
                self.print_atom(&step.lhs.value)?;
                write!(self.buffer, " ")?;
                self.print_atom(&step.rhs.value)?;
            }
            write!(self.buffer, " := ")?;
            self.print_block_operand(&step.proof.value, index + 1 == steps.len())?;
        }
        Ok(())
    }
}
