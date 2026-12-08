//! **The binders of `fun` and the arrows of a parser-typed definition's type** (the W9
//! gatekeeper's fix GK-5).
//!
//! `fun b₁ … bₙ => e` is elaborated by `expandFunBinders` (`Lean/Elab/Binders.lean:360-400`):
//!
//! | binder | Lean | here |
//! |---|---|---|
//! | `x`, `_` | kept (`ident`, `hole`; `_` becomes a fresh name, `expandBinderIdent`, Binders.lean:31) | one variable (`_`: a name no identifier can refer to) |
//! | `{x y : T}`, `⦃x : T⦄`, `[i : C]`, `[C]` | kept (`implicitBinder`, `strictImplicitBinder`, `instBinder`) | one variable per identifier |
//! | `(x y : T)` (`typeAscription`) | `getFunBinderIds?` (Binders.lean:320): the identifiers and holes of an application; each an explicit binder of type `T` | one variable each, with the type `T` |
//! | `(x y)` (`paren`) | the same, if no identifier names a global constant (`Macro.resolveGlobalName`) | the same |
//! | anything else (`⟨a, b⟩`, `(x, y)`, `(f x : T)` …) | `processAsPattern`: a fresh variable and `match` on it | the pattern's variables |
//!
//! The pattern variables of `processAsPattern` are the identifiers of the pattern that name no
//! global constant (Lean's `CollectPatternVars` keeps an identifier as a variable unless it
//! resolves to a constructor or is the function of an application; the port has no constructor
//! table, so a global name of any kind is not a variable). Nothing a parser-typed definition
//! computes can depend on the value of a pattern variable (the evaluator never reads the
//! components of a structure), so they are variables of unknown type.
//!
//! A parser-typed definition whose type ends in arrows (`def p : Nat → Parser := fun n => …`):
//! the grammar dump writes the parameters of the whole type (`GD.Walk.walkBody`:
//! `forallTelescope ci.type`, the user names of the binders of the type; an arrow `A → B` has
//! the name `addMacroScope `_internal `a reservedMacroScope`, `elabArrow`, Binders.lean:302) and
//! walks `v xs`, which `whnfCore` beta-reduces: the variables of the value's `fun` are the
//! parameters, by position. A binder of the type that is implicit, strict implicit or an
//! instance binder, met by an explicit binder of the `fun`, is introduced by Lean's implicit
//! lambda (`useImplicitLambda`, `Lean/Elab/Term.lean`) and has no binder of the `fun`.

use super::elab::{Bound, Elab, LocalParam, R};
use super::ty::{type_of_term, TypeShape};
use crate::command::outcome::{Binder, HandlerError};
use crate::name::{add_macro_scope, Name};
use crate::syntax::Syntax;

fn ni<T>(msg: impl Into<String>) -> R<T> {
    Err(HandlerError::NotImplemented(msg.into()))
}

const IDENT_HOLE: &str = "Lean.Parser.Term.hole";
const PAREN: &str = "Lean.Parser.Term.paren";
const TYPE_ASCRIPTION: &str = "Lean.Parser.Term.typeAscription";
const APP: &str = "Lean.Parser.Term.app";
const EXPLICIT_BINDER: &str = "Lean.Parser.Term.explicitBinder";
const IMPLICIT_BINDER: &str = "Lean.Parser.Term.implicitBinder";
const STRICT_IMPLICIT_BINDER: &str = "Lean.Parser.Term.strictImplicitBinder";
const INST_BINDER: &str = "Lean.Parser.Term.instBinder";
const ARROW: &str = "Lean.Parser.Term.arrow";
const DEP_ARROW: &str = "Lean.Parser.Term.depArrow";

/// The name `elabArrow` gives the binder of `A → B` (Binders.lean:302:
/// `addMacroScope `_internal `a reservedMacroScope`, `reservedMacroScope = 0`); printed
/// `a._@._internal._hyg.0`.
pub fn arrow_binder_name() -> Name {
    add_macro_scope(&Name::mk_simple("_internal"), &Name::mk_simple("a"), 0)
}

fn kind_str(stx: &Syntax) -> String {
    stx.get_kind().to_string()
}

/// What one binder of `fun` binds.
#[derive(Clone, Debug)]
pub struct FunBinder {
    /// The variables, in order (`Name::anonymous()` for `_`: no identifier refers to it).
    pub names: Vec<Name>,
    /// Its binder information (a pattern is an explicit binder of a fresh variable).
    pub binder: Binder,
    /// The written type, if any (`binderType`'s term, or the type of a `typeAscription`).
    pub ty: Option<Syntax>,
    /// A pattern (`processAsPattern`): one value, the variables are its components.
    pub pattern: bool,
}

/// One binder of the type of a parser-typed definition, after its own binders.
#[derive(Clone, Debug)]
pub struct ArrowParam {
    /// The user name of the binder.
    pub name: Name,
    /// Its binder information.
    pub binder: Binder,
    /// What the evaluator knows of its type.
    pub shape: TypeShape,
    /// Its type as printed (full names), when the evaluator prints it.
    pub printed: Option<String>,
}

/// The identifiers of a binder group (`binderIdent+`): an identifier, or `_`.
fn binder_ident(id: &Syntax) -> Name {
    if id.is_ident() {
        id.get_id().erase_macro_scopes()
    } else {
        Name::anonymous()
    }
}

/// `getFunBinderIds?` (Binders.lean:320): the identifiers and holes of `f a₁ … aₙ` or of a
/// single term, `None` if any element is something else.
fn fun_binder_ids(term: &Syntax) -> Option<Vec<&Syntax>> {
    let convert = |s: &Syntax| -> bool { s.is_ident() || kind_str(s) == IDENT_HOLE };
    let elems: Vec<&Syntax> = if kind_str(term) == APP {
        let mut v = vec![term.get_arg(0)];
        v.extend(term.get_arg(1).get_args().iter());
        v
    } else {
        vec![term]
    };
    elems.iter().all(|s| convert(s)).then_some(elems)
}

impl Elab<'_> {
    fn is_global(&self, id: &Syntax) -> bool {
        id.is_ident()
            && !super::elab::resolve_global_in(
                self.env,
                &self.ns,
                &id.get_id().erase_macro_scopes(),
            )
            .is_empty()
    }

    /// The variables of a pattern (see the module documentation).
    fn pattern_vars(&self, pattern: &Syntax) -> Vec<Name> {
        let mut out = Vec::new();
        for t in pattern.top_down(true) {
            if t.is_ident() && !self.is_global(t) {
                let n = t.get_id().erase_macro_scopes();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }

    /// One binder of `fun` (`expandFunBinders`, Binders.lean:370-397).
    pub fn fun_binder(&self, b: &Syntax) -> FunBinder {
        let simple = |names: Vec<Name>, binder: Binder, ty: Option<Syntax>| FunBinder {
            names,
            binder,
            ty,
            pattern: false,
        };
        let group = |binder: Binder| {
            let names = b.get_arg(1).get_args().iter().map(binder_ident).collect();
            let ty = b.get_arg(2).get_args().get(1).cloned();
            simple(names, binder, ty)
        };
        if b.is_ident() {
            return simple(vec![binder_ident(b)], Binder::Default, None);
        }
        match kind_str(b).as_str() {
            IDENT_HOLE => simple(vec![Name::anonymous()], Binder::Default, None),
            EXPLICIT_BINDER => group(Binder::Default),
            IMPLICIT_BINDER => group(Binder::Implicit),
            STRICT_IMPLICIT_BINDER => group(Binder::StrictImplicit),
            INST_BINDER => {
                // `[` optIdent term `]`: `optIdent` is `(ident " : ")?`.
                let name = b
                    .get_arg(1)
                    .get_args()
                    .first()
                    .map(binder_ident)
                    .unwrap_or_else(Name::anonymous);
                simple(vec![name], Binder::InstImplicit, Some(b.get_arg(2).clone()))
            }
            PAREN => match fun_binder_ids(b.get_arg(1)) {
                Some(ids) if !ids.iter().any(|i| self.is_global(i)) => simple(
                    ids.into_iter().map(binder_ident).collect(),
                    Binder::Default,
                    None,
                ),
                _ => self.as_pattern(b),
            },
            TYPE_ASCRIPTION => match fun_binder_ids(b.get_arg(1)) {
                Some(ids) => simple(
                    ids.into_iter().map(binder_ident).collect(),
                    Binder::Default,
                    b.get_arg(3).get_args().first().cloned(),
                ),
                None => self.as_pattern(b),
            },
            _ => self.as_pattern(b),
        }
    }

    fn as_pattern(&self, b: &Syntax) -> FunBinder {
        FunBinder {
            names: self.pattern_vars(b),
            binder: Binder::Default,
            ty: None,
            pattern: true,
        }
    }

    /// The type of a variable of `fun` as far as the evaluator reads it.
    fn fun_var_shape(&self, fb: &FunBinder) -> R<Option<TypeShape>> {
        match (&fb.ty, fb.pattern) {
            (Some(t), false) => Ok(Some(type_of_term(self, t)?.0)),
            _ => Ok(None),
        }
    }

    /// Binds the variables of `fun b₁ … bₙ : T => e` (`basicFun`); returns the depth to truncate
    /// to and the body. `T` (`optType`) is one type for every variable without its own.
    pub fn bind_fun_binders(&mut self, basic: &Syntax) -> R<(usize, Syntax)> {
        let common = match basic.get_arg(1).get_args().first() {
            Some(spec) => Some(type_of_term(self, spec.get_arg(1))?.0),
            None => None,
        };
        let depth = self.bindings.len();
        for b in basic.get_arg(0).get_args() {
            let fb = self.fun_binder(b);
            let shape = match self.fun_var_shape(&fb) {
                Ok(s) => s.or_else(|| common.clone()),
                Err(e) => {
                    self.bindings.truncate(depth);
                    return Err(e);
                }
            };
            for n in fb.names {
                self.bindings.push(Bound::Var(n, shape.clone()));
            }
        }
        let n = basic.get_num_args();
        Ok((depth, basic.get_arg(n.saturating_sub(1)).clone()))
    }

    /// Binds the `fun` of a parser-typed definition's value to the parameters `first..` (the
    /// binders of its type after its own binders; see the module documentation). Returns the
    /// depth to truncate to and the body.
    pub fn bind_fun_to_params(&mut self, value: &Syntax, first: usize) -> R<(usize, Syntax)> {
        if kind_str(value) == PAREN {
            return self.bind_fun_to_params(value.get_arg(1), first);
        }
        if kind_str(value) != "Lean.Parser.Term.fun" {
            return ni(
                "a parser-typed definition whose type has arrows, with a value that is not `fun`",
            );
        }
        let basic = value.get_arg(1);
        if kind_str(basic) != "Lean.Parser.Term.basicFun" {
            return ni("fun with match alternatives");
        }
        let depth = self.bindings.len();
        let mut next = first;
        for b in basic.get_arg(0).get_args() {
            let fb = self.fun_binder(b);
            let count = if fb.pattern { 1 } else { fb.names.len() };
            for k in 0..count {
                // Lean's implicit lambda: binders of the type the `fun` does not write.
                while fb.binder == Binder::Default
                    && self
                        .params
                        .get(next)
                        .is_some_and(|p| p.binder != Binder::Default)
                {
                    next += 1;
                }
                if next >= self.params.len() {
                    self.bindings.truncate(depth);
                    return ni("fun with more binders than the arrows of the type");
                }
                if fb.pattern {
                    for n in &fb.names {
                        self.bindings.push(Bound::Var(n.clone(), None));
                    }
                } else if let Some(n) = fb.names.get(k) {
                    self.bindings.push(Bound::ParamAs(n.clone(), next));
                }
                next += 1;
            }
        }
        if next != self.params.len() {
            self.bindings.truncate(depth);
            return ni("fun with fewer binders than the arrows of the type");
        }
        let n = basic.get_num_args();
        Ok((depth, basic.get_arg(n.saturating_sub(1)).clone()))
    }

    /// Pushes the binders of the arrows of `ty` (after the definition's own binders) as
    /// parameters; `None` when the type is not a chain of arrows the port reads.
    pub fn arrow_params(&mut self, ty: &Syntax) -> R<Vec<ArrowParam>> {
        let mut out = Vec::new();
        let mut cur = ty.clone();
        loop {
            match kind_str(&cur).as_str() {
                PAREN => cur = cur.get_arg(1).clone(),
                ARROW => {
                    let (shape, printed) = type_of_term(self, cur.get_arg(0))?;
                    out.push(ArrowParam {
                        name: arrow_binder_name(),
                        binder: Binder::Default,
                        shape,
                        printed,
                    });
                    cur = cur.get_arg(2).clone();
                }
                DEP_ARROW => {
                    let b = cur.get_arg(0);
                    let binder = match kind_str(b).as_str() {
                        EXPLICIT_BINDER => Binder::Default,
                        IMPLICIT_BINDER => Binder::Implicit,
                        STRICT_IMPLICIT_BINDER => Binder::StrictImplicit,
                        _ => {
                            return ni(format!(
                                "a binder of kind {} in the type of a parser-typed definition",
                                b.get_kind()
                            ))
                        }
                    };
                    let ty_term = b.get_arg(2).get_args().get(1).cloned();
                    let (shape, printed) = match &ty_term {
                        Some(t) => type_of_term(self, t)?,
                        None => (TypeShape::Other(None), None),
                    };
                    for id in b.get_arg(1).get_args() {
                        if !id.is_ident() {
                            return ni("a hole binder in the type of a parser-typed definition");
                        }
                        out.push(ArrowParam {
                            name: id.get_id().erase_macro_scopes(),
                            binder,
                            shape: shape.clone(),
                            printed: printed.clone(),
                        });
                    }
                    cur = cur.get_arg(2).clone();
                }
                _ => break,
            }
        }
        for p in &out {
            self.params.push(LocalParam {
                name: p.name.clone(),
                parser: p.shape.is_parser(),
                ty: p.printed.clone().unwrap_or_default(),
                shape: p.shape.clone(),
                binder: p.binder,
            });
        }
        Ok(out)
    }
}
