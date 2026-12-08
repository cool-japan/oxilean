//! Expansion of a notation application: the arguments substituted into the
//! notation's right-hand side.
//!
//! The right-hand side is parsed in the environment the notation is declared
//! in, as Lean parses a command with the environment before it: when the
//! command is registered from a source file or text ([`prepare_expansion`],
//! called by [`super::SyntaxEnv::register`]), and otherwise (the core
//! notations, which only use core syntax) on first use with the core
//! environment. The result is cached in the definition.
//!
//! Substitution follows Lean's antiquotation semantics and its hygiene:
//! * every occurrence of a placeholder name is replaced by the argument;
//! * a binder whose name is a placeholder binds the argument, which must
//!   then be an identifier (`notation "∀ᶠ " x " in " f ", " p =>
//!   Filter.Eventually (fun x => p) f`); any other argument is an error;
//! * a binder of the right-hand side that is not a placeholder is hygienic:
//!   it is renamed to `name✝` together with the occurrences it binds, so it
//!   can never capture a variable of an argument (`notation "K " a => fun y
//!   => a`: `K y` is `fun y✝ => y`, as in Lean). `✝` is no identifier
//!   character, so no name of the source can be captured;
//! * a placeholder inside a form that is not substituted (a tactic block, an
//!   interpolated string) is an error at expansion, never left in place.

use std::collections::HashMap;

use super::types::{Expansion, NotationDef};
use super::SyntaxEnv;
use crate::ast_impl::{
    Binder, CalcStep, DoAction, Located, MatchAlt, MatchArm, MatchScrutinee, MultiMatch,
    NotationApp, Pattern, PatternLet, SurfaceExpr,
};
use crate::lexer::Lexer;
use crate::parser_impl::Parser;
use crate::tokens::{StringPart, TokenKind};

/// Parse `text` as a complete term with the core environment.
fn parse_term(text: &str) -> Result<Located<SurfaceExpr>, String> {
    parse_term_in(text, &SyntaxEnv::core())
}

/// Parse `text` as a complete term in `env`.
fn parse_term_in(text: &str, env: &SyntaxEnv) -> Result<Located<SurfaceExpr>, String> {
    let tokens = Lexer::with_env(text, env).tokenize();
    if let Some(tok) = tokens
        .iter()
        .find(|t| matches!(t.kind, TokenKind::Error(_)))
    {
        return Err(format!("the expansion `{text}` does not lex: {}", tok.kind));
    }
    let mut parser = Parser::with_env(tokens, env);
    let expr = parser
        .parse_expr()
        .map_err(|e| format!("the expansion `{text}` does not parse: {e}"))?;
    if !parser.is_eof() {
        return Err(format!("the expansion `{text}` does not parse to its end"));
    }
    Ok(expr)
}

/// Parse the right-hand side of `def` in `env`, the environment it is
/// declared in, and cache it. A failure is cached too and reported when the
/// notation is used, as a failure on first use is.
pub fn prepare_expansion(def: &NotationDef, env: &SyntaxEnv) {
    let _ = def
        .parsed_cell()
        .get_or_init(|| parse_term_in(def.expansion.text(), env));
}

/// The parsed right-hand side of `def` (cached).
fn parsed_rhs(def: &NotationDef) -> Result<Located<SurfaceExpr>, String> {
    def.parsed_cell()
        .get_or_init(|| parse_term(def.expansion.text()))
        .clone()
}

/// `def` applied to `args`: the expansion with the arguments substituted.
pub fn expand_notation(
    def: &NotationDef,
    args: &[Located<SurfaceExpr>],
) -> Result<Located<SurfaceExpr>, String> {
    let names = def.placeholders();
    if names.len() != args.len() {
        return Err(format!(
            "notation `{}` takes {} arguments, got {}",
            def.name,
            names.len(),
            args.len()
        ));
    }
    if let Expansion::Builtin(parser) = &def.expansion {
        return Err(format!(
            "`{}` is a builtin form of Lean (`{parser}`), elaborated by Lean's own elaborator \
             function; OxiLean does not elaborate it yet",
            def.atoms().map(|a| a.text()).collect::<Vec<_>>().join(" ")
        ));
    }
    let rhs = parsed_rhs(def)?;
    match &def.expansion {
        Expansion::Apply(_) => {
            let mut expr = rhs;
            for arg in args {
                let span = expr.span.merge(&arg.span);
                expr = Located::new(
                    SurfaceExpr::App(Box::new(expr), Box::new(arg.clone())),
                    span,
                );
            }
            Ok(expr)
        }
        Expansion::Builtin(_) => Err(format!("`{}` has no expansion", def.name)),
        Expansion::Term(_) => {
            let map: HashMap<&str, &Located<SurfaceExpr>> =
                names.iter().copied().zip(args.iter()).collect();
            let cx = Cx {
                map,
                notation: &def.name,
            };
            subst(&rhs, &cx, &Bound::new())
        }
    }
}

type Map<'a> = HashMap<&'a str, &'a Located<SurfaceExpr>>;

/// What a substitution needs: the placeholders with their arguments and the
/// notation's name (for errors).
struct Cx<'a> {
    map: Map<'a>,
    notation: &'a str,
}

/// The hygienic binders of the right-hand side in scope: written name to
/// the renamed one.
type Bound = HashMap<String, String>;

/// The marker of a hygienic name (Lean prints a macro-scoped name as `y✝`).
const HYGIENE_MARK: char = '\u{271d}';

impl Cx<'_> {
    /// The name a binder of the right-hand side gets, and the scope after
    /// it: a placeholder binds its argument's identifier; any other name is
    /// renamed hygienically.
    fn bind(&self, name: &str, bound: &Bound) -> Result<(String, Bound), String> {
        let mut inner = bound.clone();
        if name == "_" {
            return Ok((name.to_string(), inner));
        }
        if let Some(arg) = self.map.get(name) {
            return match &arg.value {
                SurfaceExpr::Var(id) => {
                    inner.remove(name);
                    Ok((id.clone(), inner))
                }
                other => Err(format!(
                    "notation `{}`: the binder placeholder `{name}` needs an identifier, got {other:?}",
                    self.notation
                )),
            };
        }
        let fresh = format!("{name}{HYGIENE_MARK}");
        inner.insert(name.to_string(), fresh.clone());
        Ok((fresh, inner))
    }

    /// A sequence of binders (each binder's type sees the earlier ones).
    fn binders(&self, bs: &[Binder], bound: &Bound) -> Result<(Vec<Binder>, Bound), String> {
        let mut scope = bound.clone();
        let mut out = Vec::with_capacity(bs.len());
        for b in bs {
            let ty = match &b.ty {
                Some(t) => Some(Box::new(self.subst(t, &scope)?)),
                None => None,
            };
            let (name, next) = self.bind(&b.name, &scope)?;
            scope = next;
            out.push(Binder {
                name,
                ty,
                info: b.info.clone(),
            });
        }
        Ok((out, scope))
    }

    fn sub_box(
        &self,
        e: &Located<SurfaceExpr>,
        bound: &Bound,
    ) -> Result<Box<Located<SurfaceExpr>>, String> {
        Ok(Box::new(self.subst(e, bound)?))
    }

    fn sub_vec(
        &self,
        es: &[Located<SurfaceExpr>],
        bound: &Bound,
    ) -> Result<Vec<Located<SurfaceExpr>>, String> {
        es.iter().map(|e| self.subst(e, bound)).collect()
    }

    /// A pattern, and the scope after it (its variables are binders).
    fn pattern(
        &self,
        p: &Located<Pattern>,
        bound: &Bound,
        scope: &mut Bound,
    ) -> Result<Located<Pattern>, String> {
        let value = match &p.value {
            Pattern::Wild => Pattern::Wild,
            Pattern::Var(name) => {
                let (new, next) = self.bind(name, scope)?;
                *scope = next;
                Pattern::Var(new)
            }
            Pattern::Ctor(name, args) => Pattern::Ctor(
                name.clone(),
                args.iter()
                    .map(|a| self.pattern(a, bound, scope))
                    .collect::<Result<_, _>>()?,
            ),
            Pattern::Lit(lit) => Pattern::Lit(lit.clone()),
            Pattern::Or(a, b) => {
                let a = self.pattern(a, bound, scope)?;
                let b = self.pattern(b, bound, scope)?;
                Pattern::Or(Box::new(a), Box::new(b))
            }
            Pattern::Tuple(ps) => Pattern::Tuple(
                ps.iter()
                    .map(|a| self.pattern(a, bound, scope))
                    .collect::<Result<_, _>>()?,
            ),
            Pattern::AnonCtor(ps) => Pattern::AnonCtor(
                ps.iter()
                    .map(|a| self.pattern(a, bound, scope))
                    .collect::<Result<_, _>>()?,
            ),
            Pattern::Typed(inner, ty) => {
                let ty = self.sub_box(ty, bound)?;
                Pattern::Typed(Box::new(self.pattern(inner, bound, scope)?), ty)
            }
        };
        Ok(Located::new(value, p.span.clone()))
    }

    /// Match alternatives: the patterns bind in the right-hand side.
    fn alt(&self, alt: &MatchAlt, bound: &Bound) -> Result<MatchAlt, String> {
        let mut scope = bound.clone();
        let mut rows = Vec::with_capacity(alt.rows.len());
        for row in &alt.rows {
            let mut new_row = Vec::with_capacity(row.len());
            for p in row {
                new_row.push(self.pattern(p, bound, &mut scope)?);
            }
            rows.push(new_row);
        }
        Ok(MatchAlt {
            rows,
            rhs: self.subst(&alt.rhs, &scope)?,
        })
    }

    fn step(&self, step: &CalcStep, bound: &Bound) -> Result<CalcStep, String> {
        Ok(CalcStep {
            lhs: self.subst(&step.lhs, bound)?,
            rel: step.rel.clone(),
            rhs: self.subst(&step.rhs, bound)?,
            proof: self.subst(&step.proof, bound)?,
        })
    }

    /// One `do` action, and the scope after it.
    fn action(&self, action: &DoAction, scope: &mut Bound) -> Result<DoAction, String> {
        let outer = scope.clone();
        Ok(match action {
            DoAction::Let(n, e) => {
                let e = self.subst(e, &outer)?;
                let (n, next) = self.bind(n, &outer)?;
                *scope = next;
                DoAction::Let(n, e)
            }
            DoAction::LetTyped(n, t, e) => {
                let t = self.subst(t, &outer)?;
                let e = self.subst(e, &outer)?;
                let (n, next) = self.bind(n, &outer)?;
                *scope = next;
                DoAction::LetTyped(n, t, e)
            }
            DoAction::Bind(n, e) => {
                let e = self.subst(e, &outer)?;
                let (n, next) = self.bind(n, &outer)?;
                *scope = next;
                DoAction::Bind(n, e)
            }
            DoAction::Expr(e) => DoAction::Expr(self.subst(e, &outer)?),
            DoAction::Return(e) => DoAction::Return(self.subst(e, &outer)?),
            DoAction::BindTyped(n, t, e) => {
                let t = self.subst(t, &outer)?;
                let e = self.subst(e, &outer)?;
                let (n, next) = self.bind(n, &outer)?;
                *scope = next;
                DoAction::BindTyped(n, t, e)
            }
            DoAction::BindPattern(p, t, e) => {
                let t = match t {
                    Some(t) => Some(self.subst(t, &outer)?),
                    None => None,
                };
                let e = self.subst(e, &outer)?;
                let p = self.pattern(p, &outer, scope)?;
                DoAction::BindPattern(p, t, e)
            }
            DoAction::LetPattern(p, t, e) => {
                let t = match t {
                    Some(t) => Some(self.subst(t, &outer)?),
                    None => None,
                };
                let e = self.subst(e, &outer)?;
                let p = self.pattern(p, &outer, scope)?;
                DoAction::LetPattern(p, t, e)
            }
            DoAction::Unread(what) => DoAction::Unread(what.clone()),
        })
    }

    /// The error for a placeholder inside a form that is not substituted.
    fn unsubstituted(&self, name: &str, form: &str) -> String {
        format!(
            "notation `{}`: the placeholder `{name}` occurs inside {form}, which expansion does not substitute",
            self.notation
        )
    }

    /// `e` with the placeholders substituted (see the module documentation).
    fn subst(
        &self,
        e: &Located<SurfaceExpr>,
        bound: &Bound,
    ) -> Result<Located<SurfaceExpr>, String> {
        let value = match &e.value {
            SurfaceExpr::Var(name) => {
                if let Some(fresh) = bound.get(name) {
                    SurfaceExpr::Var(fresh.clone())
                } else if let Some(arg) = self.map.get(name.as_str()) {
                    return Ok((*arg).clone());
                } else {
                    SurfaceExpr::Var(name.clone())
                }
            }
            SurfaceExpr::Sort(s) => SurfaceExpr::Sort(s.clone()),
            SurfaceExpr::App(f, a) => {
                SurfaceExpr::App(self.sub_box(f, bound)?, self.sub_box(a, bound)?)
            }
            SurfaceExpr::Lam(bs, body) => {
                let (bs, scope) = self.binders(bs, bound)?;
                SurfaceExpr::Lam(bs, self.sub_box(body, &scope)?)
            }
            SurfaceExpr::Pi(bs, body) => {
                let (bs, scope) = self.binders(bs, bound)?;
                SurfaceExpr::Pi(bs, self.sub_box(body, &scope)?)
            }
            SurfaceExpr::Let(n, ty, v, body) => {
                let ty = match ty {
                    Some(t) => Some(self.sub_box(t, bound)?),
                    None => None,
                };
                let v = self.sub_box(v, bound)?;
                let (n, scope) = self.bind(n, bound)?;
                SurfaceExpr::Let(n, ty, v, self.sub_box(body, &scope)?)
            }
            SurfaceExpr::Lit(lit) => SurfaceExpr::Lit(lit.clone()),
            SurfaceExpr::Ann(a, t) => {
                SurfaceExpr::Ann(self.sub_box(a, bound)?, self.sub_box(t, bound)?)
            }
            SurfaceExpr::Hole => SurfaceExpr::Hole,
            SurfaceExpr::Proj(a, field) => {
                SurfaceExpr::Proj(self.sub_box(a, bound)?, field.clone())
            }
            SurfaceExpr::If(c, t, f) => SurfaceExpr::If(
                self.sub_box(c, bound)?,
                self.sub_box(t, bound)?,
                self.sub_box(f, bound)?,
            ),
            SurfaceExpr::Match(s, arms) => {
                let s = self.sub_box(s, bound)?;
                let mut out = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut scope = bound.clone();
                    let pattern = self.pattern(&arm.pattern, bound, &mut scope)?;
                    let guard = match &arm.guard {
                        Some(g) => Some(self.subst(g, &scope)?),
                        None => None,
                    };
                    out.push(MatchArm {
                        pattern,
                        guard,
                        rhs: self.subst(&arm.rhs, &scope)?,
                    });
                }
                SurfaceExpr::Match(s, out)
            }
            SurfaceExpr::Do(actions) => {
                let mut scope = bound.clone();
                let mut out = Vec::with_capacity(actions.len());
                for a in actions {
                    out.push(self.action(a, &mut scope)?);
                }
                SurfaceExpr::Do(out)
            }
            SurfaceExpr::Have(n, ty, proof, body) => {
                let ty = self.sub_box(ty, bound)?;
                let proof = self.sub_box(proof, bound)?;
                let (n, scope) = self.bind(n, bound)?;
                SurfaceExpr::Have(n, ty, proof, self.sub_box(body, &scope)?)
            }
            SurfaceExpr::Suffices(n, ty, body) => {
                let ty = self.sub_box(ty, bound)?;
                let (n, scope) = self.bind(n, bound)?;
                SurfaceExpr::Suffices(n, ty, self.sub_box(body, &scope)?)
            }
            SurfaceExpr::Show(ty, proof) => {
                SurfaceExpr::Show(self.sub_box(ty, bound)?, self.sub_box(proof, bound)?)
            }
            SurfaceExpr::NamedArg(f, n, a) => {
                SurfaceExpr::NamedArg(self.sub_box(f, bound)?, n.clone(), self.sub_box(a, bound)?)
            }
            SurfaceExpr::AnonymousCtor(es) => SurfaceExpr::AnonymousCtor(self.sub_vec(es, bound)?),
            SurfaceExpr::ListLit(es) => SurfaceExpr::ListLit(self.sub_vec(es, bound)?),
            SurfaceExpr::Tuple(es) => SurfaceExpr::Tuple(self.sub_vec(es, bound)?),
            SurfaceExpr::Return(a) => SurfaceExpr::Return(self.sub_box(a, bound)?),
            SurfaceExpr::StringInterp(parts) => {
                for part in parts {
                    match part {
                        StringPart::Literal(_) => {}
                        StringPart::Interpolation(tokens) => {
                            for tok in tokens {
                                if let TokenKind::Ident(name) = &tok.kind {
                                    if self.map.contains_key(name.as_str()) {
                                        return Err(
                                            self.unsubstituted(name, "an interpolated string")
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                SurfaceExpr::StringInterp(parts.clone())
            }
            SurfaceExpr::Range(lo, hi) => SurfaceExpr::Range(
                match lo {
                    Some(x) => Some(self.sub_box(x, bound)?),
                    None => None,
                },
                match hi {
                    Some(x) => Some(self.sub_box(x, bound)?),
                    None => None,
                },
            ),
            SurfaceExpr::ByTactic(block) => {
                // A tactic is kept as text: a placeholder in it cannot be
                // substituted, so it is an error rather than a silent capture.
                let tokens = crate::Lexer::new(block.text.as_str()).tokenize();
                for tok in &tokens {
                    if let TokenKind::Ident(name) = &tok.kind {
                        if self.map.contains_key(name.as_str()) {
                            return Err(self.unsubstituted(name, "a tactic block"));
                        }
                    }
                }
                SurfaceExpr::ByTactic(block.clone())
            }
            SurfaceExpr::Calc(steps) => SurfaceExpr::Calc(
                steps
                    .iter()
                    .map(|s| self.step(s, bound))
                    .collect::<Result<_, _>>()?,
            ),
            SurfaceExpr::CalcFrom(head, steps) => SurfaceExpr::CalcFrom(
                self.sub_box(head, bound)?,
                steps
                    .iter()
                    .map(|s| self.step(s, bound))
                    .collect::<Result<_, _>>()?,
            ),
            SurfaceExpr::MultiMatch(m) => {
                let motive = match &m.motive {
                    Some(x) => Some(self.subst(x, bound)?),
                    None => None,
                };
                let mut scope = bound.clone();
                let mut scrutinees = Vec::with_capacity(m.scrutinees.len());
                for s in &m.scrutinees {
                    let expr = self.subst(&s.expr, bound)?;
                    let name = match &s.name {
                        Some(n) => {
                            let (n, next) = self.bind(n, &scope)?;
                            scope = next;
                            Some(n)
                        }
                        None => None,
                    };
                    scrutinees.push(MatchScrutinee { name, expr });
                }
                SurfaceExpr::MultiMatch(Box::new(MultiMatch {
                    motive,
                    scrutinees,
                    alts: m
                        .alts
                        .iter()
                        .map(|a| self.alt(a, &scope))
                        .collect::<Result<_, _>>()?,
                }))
            }
            SurfaceExpr::LamAlts(alts) => SurfaceExpr::LamAlts(
                alts.iter()
                    .map(|a| self.alt(a, bound))
                    .collect::<Result<_, _>>()?,
            ),
            SurfaceExpr::LetPattern(binding) => {
                let ty = match &binding.ty {
                    Some(t) => Some(self.subst(t, bound)?),
                    None => None,
                };
                let val = self.subst(&binding.val, bound)?;
                let mut scope = bound.clone();
                let pattern = self.pattern(&binding.pattern, bound, &mut scope)?;
                SurfaceExpr::LetPattern(Box::new(PatternLet {
                    keyword: binding.keyword,
                    pattern,
                    ty,
                    val,
                    body: self.subst(&binding.body, &scope)?,
                }))
            }
            SurfaceExpr::NestedAction(a) => SurfaceExpr::NestedAction(self.sub_box(a, bound)?),
            SurfaceExpr::Notation(app) => SurfaceExpr::Notation(Box::new(NotationApp {
                def: app.def.clone(),
                args: self.sub_vec(&app.args, bound)?,
            })),
        };
        Ok(Located::new(value, e.span.clone()))
    }
}

/// `e` with the placeholders of `cx` substituted, starting with no
/// hygienic binder in scope.
fn subst(e: &Located<SurfaceExpr>, cx: &Cx, bound: &Bound) -> Result<Located<SurfaceExpr>, String> {
    cx.subst(e, bound)
}
