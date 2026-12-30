//! **Antiquotation terms of a command macro's template** (step S4b, entry 4): the value of
//! `$(e)` when `e` is a term built from a closed set of Lean functions, as Lean computes it
//! when the macro runs (`expandMacroImpl?`, `Lean/Elab/Util.lean`; the quotation's
//! antiquotations are ordinary terms of the macro's body, `Lean/Elab/Quotation.lean`, lines
//! 112-190, evaluated in `MacroM`).
//!
//! The closed set, each from its Lean definition:
//!
//! * a **pattern variable** `x` of the macro (the syntax bound to it);
//! * `x.getId` for a pattern variable `x` bound to an identifier (`TSyntax.getId` =
//!   `Syntax.getId`, `Init/Prelude.lean`: the identifier's name, macro scopes included);
//! * **literals**: a name literal `` `a.b `` (`Lean.Parser.Term.quotedName`), a string literal,
//!   a natural number literal;
//! * `a ++ b` on names (`Name.append`, `Init/Prelude.lean`, lines 5920-5932: macro scopes of
//!   one side kept, [`Name::append`]) and on strings;
//! * `mkIdent n` / `Lean.mkIdent n` (`Init/Meta/Defs.lean`, line 781: an identifier without
//!   source information whose raw text is `toString n`);
//! * `quote v` / `Lean.quote v` of a name (`instance : Quote Name`, `Init/Meta/Defs.lean`,
//!   lines 1440-1454: `` `a.b `` as a `quotedName` node when every component has an escaped form
//!   (`getEscapedNameParts?`); a name with a numeric component, or a component without an escaped
//!   form, is quoted by `quoteNameMk` as `Name.mkStr` applications: outside the set), of a
//!   string (`Syntax.mkStrLit`) and of a natural number (`Syntax.mkNumLit`, lines 1434-1435);
//! * application by juxtaposition, `f $ x`, `f <| x`, and parentheses.
//!
//! At the antiquotation the value must be syntax; an identifier at a `declId` antiquotation is
//! coerced as Lean coerces it (`instance : Coe Ident (TSyntax ``declId)`, `Init/Meta/Defs.lean`,
//! lines 1611-1612: `declId` with the identifier and an empty universe list). A template read where
//! its macro is defined has the coercions in it already, and [`term_type`] says what type a term
//! has ([`super::macro_types`]).
//!
//! Anything else (another function, a `let`, a `do` block, a field of a pattern variable other
//! than `getId`) is [`TemplateError::AntiquotTerm`], named with the term's kind or identifier.
//!
//! **Name resolution.** Lean elaborates the right-hand side of the `macro_rules` that `elabMacro`
//! produces when the `macro` command runs, in the scope of that command (its namespace and open
//! declarations): an identifier of an antiquotation term is a pattern variable (a local of the
//! alternative, with its field accesses) or is resolved by `resolveGlobalName`
//! (`Lean/Elab/Term.lean`, `resolveName`). [`check_term`] does the same with the resolver the
//! driver gives (the port of `resolveGlobalName`, [`crate::command::pdef::elab::resolve_global_in`]):
//! an identifier that resolves to nothing makes Lean's elaboration fail ("Unknown identifier"),
//! so the `macro_rules` is not added and the command keeps only its syntax; one that resolves to
//! exactly `Lean.mkIdent` or `Lean.Quote.quote` (the `export Quote (quote)` alias,
//! `Init/Meta/Defs.lean`, line 1426) is a function of the set; anything else is outside it.

use super::cmd_macro::{Denoted, TemplateError};
use super::macro_types::VarType;
use crate::name::{escape_part, Name, NameView};
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::{kinds, Syntax};
use std::collections::HashMap;

/// A function of the closed set (recorded by name in a module summary's template,
/// [`super::cmd_macro::TemplateRecord`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Func {
    /// `Lean.quote`.
    Quote,
    /// `Lean.mkIdent`.
    MkIdent,
}

/// A value of the evaluation.
#[derive(Clone, Debug)]
enum Value {
    Stx(Syntax),
    Name(Name),
    Str(String),
    Nat(String),
    Func(Func),
}

fn outside(what: impl Into<String>) -> TemplateError {
    TemplateError::AntiquotTerm(what.into())
}

/// The function of the set a resolved constant is.
fn func_of_constant(n: &Name) -> Option<Func> {
    if *n == Name::dotted("Lean.mkIdent") {
        Some(Func::MkIdent)
    } else if *n == Name::dotted("Lean.Quote.quote") {
        Some(Func::Quote)
    } else {
        None
    }
}

/// `resolveGlobalName` in the scope of the `macro` command: the constants with their field
/// accesses, or why the port does not say (no scope is known, a local may have the name, Lean may
/// have found a constant it generated); the template is then not instantiated.
pub(crate) type Resolver<'r> = dyn Fn(&Name) -> Result<Denoted, &'static str> + 'r;

/// What [`check_term`] found for the identifiers of the antiquotation terms.
#[derive(Default)]
pub(super) struct Resolution {
    /// The identifiers that are functions of the set.
    pub(super) funcs: HashMap<Name, Func>,
    /// The identifiers that resolve to nothing (Lean: "Unknown identifier"), in order.
    pub(super) unknown: Vec<Name>,
}

/// The pattern variable an identifier starts with, if any (`elabIdent`: locals first, the rest
/// of the name being field accesses).
fn local_root<'v>(id: &Name, vars: &'v [Name]) -> Option<&'v Name> {
    let root = id.get_root();
    vars.iter().find(|v| **v == root)
}

/// Whether `t` is built from the closed set, its identifiers resolved with `resolve` into `res`
/// (the bindings themselves are checked when the macro runs).
pub(super) fn check_term(
    t: &Syntax,
    vars: &[Name],
    resolve: &Resolver<'_>,
    res: &mut Resolution,
) -> Result<(), TemplateError> {
    if t.is_ident() {
        let id = t.get_id();
        if let Some(var) = local_root(id, vars) {
            let get_id = Name::mk_str(var, "getId");
            return if id == var || *id == get_id {
                Ok(())
            } else {
                Err(outside(id.to_string()))
            };
        }
        let found = resolve(id).map_err(|why| outside(format!("{id} ({why})")))?;
        return match found.as_slice() {
            [] => {
                res.unknown.push(id.clone());
                Ok(())
            }
            [(n, projs)] if projs.is_empty() => match func_of_constant(n) {
                Some(f) => {
                    res.funcs.insert(id.clone(), f);
                    Ok(())
                }
                None => Err(outside(n.to_string())),
            },
            _ => Err(outside(id.to_string())),
        };
    }
    if is_str_lit(t).is_some() || is_nat_lit(t).is_some() {
        return Ok(());
    }
    let kind = t.get_kind();
    if kind == Name::mk_simple("antiquotNestedExpr") {
        return check_term(t.get_arg(1), vars, resolve, res);
    }
    if kind == Name::dotted("Lean.Parser.Term.paren") {
        return check_term(paren_term(t)?, vars, resolve, res);
    }
    if kind == Name::dotted("Lean.Parser.Term.quotedName") {
        return name_lit(t).map(|_| ());
    }
    if kind == Name::mk_simple("term_$__")
        || kind == Name::mk_simple("term_<|_")
        || kind == Name::mk_simple("term_++_")
    {
        check_term(t.get_arg(0), vars, resolve, res)?;
        return check_term(t.get_arg(2), vars, resolve, res);
    }
    if kind == Name::dotted("Lean.Parser.Term.app") {
        check_term(t.get_arg(0), vars, resolve, res)?;
        for a in t.get_arg(1).get_args() {
            check_term(a, vars, resolve, res)?;
        }
        return Ok(());
    }
    Err(outside(kind.to_string()))
}

fn paren_term(t: &Syntax) -> Result<&Syntax, TemplateError> {
    // `"(" term ")"`: the term is the child before the closing parenthesis.
    let n = t.get_num_args();
    if n >= 3 {
        Ok(t.get_arg(n - 2))
    } else {
        Err(outside("Lean.Parser.Term.paren"))
    }
}

fn name_lit(t: &Syntax) -> Result<Name, TemplateError> {
    let lit = t.get_arg(0);
    let text = match lit.get_arg(0) {
        Syntax::Atom(a) => a.val.clone(),
        _ => return Err(outside("a name literal")),
    };
    let body = text
        .strip_prefix('`')
        .ok_or_else(|| outside("a name literal"))?;
    Name::from_display(body).map_err(|_| outside(format!("the name literal {text}")))
}

/// The type Lean gives a term of the closed set.
#[derive(Clone, Debug)]
pub(super) enum TermType {
    /// A pattern variable's, or that of `mkIdent n`.
    Var(VarType),
    /// `quote v`: `TSyntax k'` for every `k'` that `TSyntax k` coerces to, `k` this one
    /// (`Quote α k`, `Init/Meta/Defs.lean`, lines 1410-1454).
    Quote(Name),
    Name,
    Str,
    Nat,
    Func(Func),
}

/// The type of the antiquotation term `t`, which [`check_term`] accepted: `None` where Lean finds
/// none, or the port does not say. `names`: whether `TSyntax.getId` takes a variable of the type
/// `TSyntax k`.
pub(super) fn term_type(
    t: &Syntax,
    vars: &HashMap<Name, VarType>,
    funcs: &HashMap<Name, Func>,
    names: &dyn Fn(&Name) -> bool,
) -> Option<TermType> {
    let of = |t: &Syntax| term_type(t, vars, funcs, names);
    let apply = |f: TermType, x: TermType| match (f, x) {
        (TermType::Func(Func::MkIdent), TermType::Name) => {
            Some(TermType::Var(VarType::One(kinds::ident().clone())))
        }
        (TermType::Func(Func::Quote), TermType::Name) => {
            Some(TermType::Quote(Name::mk_simple("term")))
        }
        (TermType::Func(Func::Quote), TermType::Str) => {
            Some(TermType::Quote(kinds::str_lit().clone()))
        }
        (TermType::Func(Func::Quote), TermType::Nat) => {
            Some(TermType::Quote(kinds::num_lit().clone()))
        }
        _ => None,
    };
    if t.is_ident() {
        let id = t.get_id();
        if let Some(ty) = vars.get(id) {
            return Some(TermType::Var(ty.clone()));
        }
        if let NameView::Str(var, "getId") = id.view() {
            if let Some(ty) = vars.get(var) {
                let taken = match ty {
                    // `Syntax.getId`.
                    VarType::Token => true,
                    VarType::One(k) => names(k),
                    _ => false,
                };
                return taken.then_some(TermType::Name);
            }
        }
        return funcs.get(id).copied().map(TermType::Func);
    }
    if is_str_lit(t).is_some() {
        return Some(TermType::Str);
    }
    if is_nat_lit(t).is_some() {
        return Some(TermType::Nat);
    }
    let kind = t.get_kind();
    if kind == Name::mk_simple("antiquotNestedExpr") {
        of(t.get_arg(1))
    } else if kind == Name::dotted("Lean.Parser.Term.paren") {
        of(paren_term(t).ok()?)
    } else if kind == Name::dotted("Lean.Parser.Term.quotedName") {
        Some(TermType::Name)
    } else if kind == Name::mk_simple("term_$__") || kind == Name::mk_simple("term_<|_") {
        apply(of(t.get_arg(0))?, of(t.get_arg(2))?)
    } else if kind == Name::mk_simple("term_++_") {
        match (of(t.get_arg(0))?, of(t.get_arg(2))?) {
            (TermType::Name, TermType::Name) => Some(TermType::Name),
            (TermType::Str, TermType::Str) => Some(TermType::Str),
            _ => None,
        }
    } else if kind == Name::dotted("Lean.Parser.Term.app") {
        let args = t.get_arg(1).get_args().iter();
        args.fold(of(t.get_arg(0)), |f, a| apply(f?, of(a)?))
    } else {
        None
    }
}

/// The value of the antiquotation term `t` with the macro's bindings, as syntax to put at an
/// antiquotation of kind `antiquot_kind`.
pub(super) fn eval_antiquot(
    t: &Syntax,
    binds: &HashMap<Name, Syntax>,
    funcs: &HashMap<Name, Func>,
    antiquot_kind: Option<&Name>,
) -> Result<Syntax, TemplateError> {
    match eval(t, binds, funcs)? {
        Value::Stx(s) => {
            let decl_id = Name::dotted("Lean.Parser.Command.declId");
            if s.is_ident() && antiquot_kind == Some(&decl_id) {
                Ok(Syntax::mk_node(
                    decl_id,
                    vec![s, Syntax::mk_null_node(Vec::new())],
                ))
            } else {
                Ok(s)
            }
        }
        _ => Err(outside("an antiquotation whose value is not syntax")),
    }
}

fn eval(
    t: &Syntax,
    binds: &HashMap<Name, Syntax>,
    funcs: &HashMap<Name, Func>,
) -> Result<Value, TemplateError> {
    if t.is_ident() {
        let id = t.get_id();
        if let Some(v) = binds.get(id) {
            return Ok(Value::Stx(v.clone()));
        }
        if let NameView::Str(prefix, "getId") = id.view() {
            if let Some(v) = binds.get(prefix) {
                return if v.is_ident() {
                    Ok(Value::Name(v.get_id().clone()))
                } else {
                    Err(outside(format!("{id}: the variable is not an identifier")))
                };
            }
        }
        return funcs
            .get(id)
            .copied()
            .map(Value::Func)
            .ok_or_else(|| outside(id.to_string()));
    }
    if let Some(s) = is_str_lit(t) {
        return Ok(Value::Str(s));
    }
    if let Some(n) = is_nat_lit(t) {
        return Ok(Value::Nat(n.to_string()));
    }
    let kind = t.get_kind();
    if kind == Name::mk_simple("antiquotNestedExpr") {
        return eval(t.get_arg(1), binds, funcs);
    }
    if kind == Name::dotted("Lean.Parser.Term.paren") {
        return eval(paren_term(t)?, binds, funcs);
    }
    if kind == Name::dotted("Lean.Parser.Term.quotedName") {
        return name_lit(t).map(Value::Name);
    }
    if kind == Name::mk_simple("term_$__") || kind == Name::mk_simple("term_<|_") {
        let f = eval(t.get_arg(0), binds, funcs)?;
        let x = eval(t.get_arg(2), binds, funcs)?;
        return apply(f, x);
    }
    if kind == Name::mk_simple("term_++_") {
        return match (
            eval(t.get_arg(0), binds, funcs)?,
            eval(t.get_arg(2), binds, funcs)?,
        ) {
            (Value::Name(a), Value::Name(b)) => Ok(Value::Name(a.append(&b))),
            (Value::Str(a), Value::Str(b)) => Ok(Value::Str(a + &b)),
            _ => Err(outside(
                "`++` of values other than two names or two strings",
            )),
        };
    }
    if kind == Name::dotted("Lean.Parser.Term.app") {
        let mut f = eval(t.get_arg(0), binds, funcs)?;
        for a in t.get_arg(1).get_args() {
            f = apply(f, eval(a, binds, funcs)?)?;
        }
        return Ok(f);
    }
    Err(outside(kind.to_string()))
}

fn apply(f: Value, x: Value) -> Result<Value, TemplateError> {
    match (f, x) {
        (Value::Func(Func::MkIdent), Value::Name(n)) => Ok(Value::Stx(Syntax::mk_ident(n))),
        (Value::Func(Func::Quote), Value::Name(n)) => quote_name(&n).map(Value::Stx),
        (Value::Func(Func::Quote), Value::Str(s)) => Ok(Value::Stx(super::lit::mk_str_lit(&s))),
        (Value::Func(Func::Quote), Value::Nat(n)) => Ok(Value::Stx(Syntax::mk_lit(
            kinds::num_lit().clone(),
            &n,
            crate::syntax::SourceInfo::None,
        ))),
        _ => Err(outside("an application outside the closed set")),
    }
}

/// `quote n` for a name (`instance : Quote Name`): the `quotedName` node of
/// `getEscapedNameParts?`, or outside the set when Lean takes `quoteNameMk`.
fn quote_name(n: &Name) -> Result<Syntax, TemplateError> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = n.clone();
    loop {
        match current.view() {
            NameView::Anonymous => break,
            NameView::Str(p, s) => {
                let escaped = escape_part(s, false)
                    .ok_or_else(|| outside(format!("quote of {n} (quoteNameMk)")))?;
                parts.push(escaped);
                current = p.clone();
            }
            NameView::Num(..) => return Err(outside(format!("quote of {n} (quoteNameMk)"))),
        }
    }
    if parts.is_empty() {
        return Err(outside("quote of the anonymous name (quoteNameMk)"));
    }
    parts.reverse();
    let lit = Syntax::mk_lit(
        kinds::name_lit().clone(),
        &format!("`{}", parts.join(".")),
        crate::syntax::SourceInfo::None,
    );
    Ok(Syntax::mk_node(
        Name::dotted("Lean.Parser.Term.quotedName"),
        vec![lit],
    ))
}
