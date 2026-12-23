//! **Command macros written as Lean code** (step S4c, entry 1 (b)): the body of a definition
//! `@[macro k] def f : Macro := fun stx => …` (the shape of Mathlib's `expandLemma`,
//! `Mathlib/Tactic/Lemma.lean`, lines 27-33) when it is built from a closed set of Lean
//! functions whose meaning on syntax is definite, compiled in the scope of the defining command
//! (`MacroCode::of_macro_def`) and run on a command of the kind (`MacroCode::run`), as
//! `expandMacroImpl?` (`Lean/Elab/Util.lean`, about line 160) runs the entry of
//! `macroAttribute`.
//!
//! The closed set, each from its Lean definition at the pinned version:
//!
//! * `fun x => b` and `fun _ => b` with one binder and no type (`Lean.Parser.Term.fun`,
//!   `basicFun`), its binder
//!   of the type the context expects: `Macro` = `Syntax → MacroM Syntax` (`Init/Prelude.lean`),
//!   the third argument of `modifyArg` = `Syntax → Syntax`;
//! * `(… · …)`: a parenthesis whose term holds `·` is `fun x1 … xn => …` with one binder per
//!   `·` (`expandCDot?`, `Lean/Elab/BuiltinNotation.lean`, lines 285-333; the search stops at
//!   `paren`, `typeAscription` and `tuple`);
//! * `let x := v; b` (`Lean.Parser.Term.let` with a `letIdDecl` without binders and type);
//! * `f <| x`, `f $ x` (application), `f a (n := v)` (named arguments of the closed set);
//! * a local `x` and generalized field notation on it: `stx.f a …` for a local of type
//!   `Syntax` is `Lean.Syntax.f stx a …` (`elabAppFn`, the local first, the rest of the name a
//!   field);
//! * `Lean.Syntax.modifyArg stx i f` (`Lean/Syntax.lean`, lines 225-228: `args.modify i f`,
//!   `Init/Data/Array/Basic.lean`, line 576: an index out of range leaves the array as it is);
//! * `Lean.Syntax.setKind stx k` (`Init/Prelude.lean`, lines 5363-5366: a node gets the kind,
//!   anything else is returned as it is);
//! * `Lean.mkAtomFrom src val (canonical := c)` (`Init/Prelude.lean`, lines 5540-5558: an atom
//!   with `SourceInfo.fromRef src c`, [`Syntax::mk_atom_from`]);
//! * `pure e` (`Pure.pure` of `MacroM`: the expansion `e`);
//! * literals: natural numbers (`Syntax.isNatLit?`, so `0x10` is 16), strings, `true` /
//!   `false` (`Bool.true`, `Bool.false`), `` `a.b `` (`quotedName`) and `` ``a.b ``
//!   (`doubleQuotedName`, `elabDoubleQuotedName`, `Lean/Elab/BuiltinTerm.lean`, lines 256-261:
//!   `realizeGlobalConstNoOverloadWithInfo`, the one global constant the name resolves to
//!   without field accesses, `Lean/ResolveName.lean`, lines 385-397; private names allowed).
//!
//! * (step S4e, entry 1 (b)) `fun` with **quotation-pattern alternatives** of type `Macro`
//!   (`Lean.Parser.Term.matchAlts`; `expandMatchAltsIntoMatch` makes it a `match` on the one
//!   discriminant, `Lean/Elab/BuiltinNotation.lean`): the alternatives are compiled as Lean
//!   compiles a `match` on syntax ([`crate::command::match_syntax`]; a definition Lean refuses,
//!   or one whose outcome the port does not know, is outside the set), and each right-hand side
//!   is one of: a syntax quotation (`quoteSyntax`, the template evaluator of
//!   [`crate::command::cmd_macro`], its antiquotations limited to the pattern variables, which
//!   are bound as `match_syntax` binds them: an optional or a repetition as the null node of its
//!   children, re-inserted by `$x?`, `$x*`, `$x,*`), a `do` block of `let x := v` elements
//!   (`Lean.Parser.Term.doLet`, values of the closed set, names other than the pattern
//!   variables) ending with a quotation or `return` of one (`doExpr`, `doReturn`; `do` in
//!   `MacroM` = `Id`-like sequencing, `Lean/Elab/Do.lean`), or `Macro.throwUnsupported`
//!   (`Init/Prelude.lean`: `throw Macro.Exception.unsupportedSyntax`): the macro then declines
//!   ([`CodeRun::Unsupported`]) and Lean tries the next entry (`expandMacroImpl?`,
//!   `Lean/Elab/Util.lean`, lines 155-170). A quotation of a macro runs in `MacroM`: its
//!   identifiers take the macro scope of the expansion (`withFreshMacroScope`) and the quotation
//!   context of the module being elaborated, as a `macro_rules` template's do.
//!
//! Identifiers that are not locals are resolved by `resolveGlobalName` in the scope of the
//! defining command (the resolver the driver gives, [`crate::command::pdef::elab::resolve_global_in`]).
//! Anything else (another function, a `do` block of other elements, an ordinary `match`,
//! several binders, an identifier that does not resolve) is [`MacroCode::Outside`] with the
//! reason: the importer then names the gap (`MacroNotExpanded`).

use super::cmd_macro::{check_quotation_body, quotation_body, quote_body, same_tree};
use super::macro_eval::Resolver;
use super::match_syntax::{AltRhs, Bound, MatchRun, MatchVerdict, SyntaxMatch};
use crate::name::{Name, NameView};
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::Syntax;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A function of the closed set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum MacroFn {
    /// `Lean.Syntax.modifyArg stx i f`.
    ModifyArg,
    /// `Lean.Syntax.setKind stx k`.
    SetKind,
    /// `Lean.mkAtomFrom src val (canonical := c)`.
    MkAtomFrom,
    /// `Pure.pure e` in `MacroM`.
    Pure,
}

impl MacroFn {
    fn of_constant(n: &Name) -> Option<MacroFn> {
        [
            ("Lean.Syntax.modifyArg", MacroFn::ModifyArg),
            ("Lean.Syntax.setKind", MacroFn::SetKind),
            ("Lean.mkAtomFrom", MacroFn::MkAtomFrom),
            ("Pure.pure", MacroFn::Pure),
        ]
        .into_iter()
        .find(|(c, _)| *n == Name::dotted(c))
        .map(|(_, f)| f)
    }

    /// The explicit parameters' types and the result's.
    fn signature(self) -> (&'static [Ty], Ty) {
        match self {
            MacroFn::ModifyArg => (&[Ty::Syntax, Ty::Nat, Ty::SyntaxFn], Ty::Syntax),
            MacroFn::SetKind => (&[Ty::Syntax, Ty::Name], Ty::Syntax),
            MacroFn::MkAtomFrom => (&[Ty::Syntax, Ty::Str], Ty::Syntax),
            MacroFn::Pure => (&[Ty::Syntax], Ty::MacroSyntax),
        }
    }
}

/// The types of the closed set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    Syntax,
    Nat,
    Str,
    Name,
    Bool,
    /// `Syntax → Syntax`.
    SyntaxFn,
    /// `MacroM Syntax`.
    MacroSyntax,
    /// `Macro` = `Syntax → MacroM Syntax`.
    Macro,
}

/// A compiled term of the closed set (locals are de Bruijn indices, 0 the innermost).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MacroTerm {
    /// A local.
    Local {
        /// Its de Bruijn index.
        idx: u32,
    },
    /// `fun x => body`.
    Lam {
        /// The body.
        body: Box<MacroTerm>,
    },
    /// `let x := val; body`.
    Let {
        /// The value.
        val: Box<MacroTerm>,
        /// The body.
        body: Box<MacroTerm>,
    },
    /// A saturated call of a function of the set.
    Call {
        /// The function.
        func: MacroFn,
        /// The explicit arguments.
        args: Vec<MacroTerm>,
        /// `(canonical := c)` of `mkAtomFrom` (default `false`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        canonical: bool,
    },
    /// A name literal.
    Name {
        /// The name.
        name: Name,
    },
    /// A string literal.
    Str {
        /// The string.
        s: String,
    },
    /// A natural number literal (its value, decimal).
    Nat {
        /// The value.
        n: String,
    },
    /// `true` or `false`.
    Bool {
        /// The value.
        b: bool,
    },
    /// `fun | pat => rhs | …` of type `Macro` (step S4e, entry 1 (b)).
    Alts {
        /// The alternatives in their order (`| p₁ | p₂ => rhs` gives two).
        alts: Vec<MacroAlt>,
    },
}

/// An alternative of a `fun` with quotation patterns.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MacroAlt {
    /// The pattern term, in canonical bracket form ([`crate::canon`]).
    pattern: String,
    /// The right-hand side.
    rhs: AltCode,
}

/// The right-hand side of an alternative.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum AltCode {
    /// `Macro.throwUnsupported`.
    Throw,
    /// `do let x := v; …; `(…)` (no `let` for a quotation alone).
    Quote {
        /// The values of the `let` elements, in order.
        lets: Vec<MacroTerm>,
        /// The quotation's body, in canonical bracket form.
        body: String,
    },
}

/// What running a macro gives.
#[derive(Clone, Debug)]
pub enum CodeRun {
    /// The expansion.
    Expanded(Syntax),
    /// The macro declines (`Macro.Exception.unsupportedSyntax`): Lean tries the next entry.
    Unsupported,
}

/// What a quotation of a running macro takes from the expansion.
struct RunCtx<'a> {
    /// The command being expanded (the reference of the quotation's source information).
    use_: &'a Syntax,
    /// The quotation context (`getMainModule`).
    main_module: &'a Name,
    /// The macro scope of the expansion (`getCurrMacroScope`).
    scope: u64,
}

/// What the importers of a module get of one of its Lean-code command macros.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum MacroCode {
    /// The macro, compiled.
    Code {
        /// The body, a term of type `Macro`.
        body: MacroTerm,
    },
    /// The macro is outside the closed set: why.
    Outside {
        /// The construct outside the set.
        reason: String,
    },
}

type Compiled = Result<(MacroTerm, Ty), String>;

/// A local of the compilation: its name and type.
struct Local {
    name: Name,
    ty: Ty,
}

struct Compiler<'r, 'a> {
    resolve: &'r Resolver<'a>,
    locals: Vec<Local>,
    /// The binders `·` became, innermost parenthesis last.
    cdots: Vec<Vec<Syntax>>,
}

fn k(s: &str) -> Name {
    Name::dotted(s)
}

impl MacroCode {
    /// The macro a declaration `@[macro k] def f : Macro := body` defines, when `decl` is the
    /// `declaration` node of a definition (`None` otherwise), compiled with `resolve` (the scope
    /// of the declaration).
    pub(crate) fn of_macro_def(decl: &Syntax, resolve: &Resolver<'_>) -> Option<MacroCode> {
        let def = decl.get_arg(1);
        if !def.is_of_kind(&k("Lean.Parser.Command.definition")) {
            return None;
        }
        Some(match compile_def(def, resolve) {
            Ok(body) => MacroCode::Code { body },
            Err(reason) => MacroCode::Outside { reason },
        })
    }

    /// The body of a definition `def c : Macro := …` (no binders; the type an identifier that
    /// resolves, by `resolve` in the scope of the declaration, to exactly `Lean.Macro`, so
    /// nothing is concluded from the name's spelling), compiled; `None` for any other command
    /// (an entry of `macroAttribute` can name only a constant of type `Macro`, which
    /// `KeyedDeclsAttribute` checks, `Lean/KeyedDeclsAttribute.lean`, `declareBuiltin` /
    /// `add`'s `evalKey`).
    pub(crate) fn of_macro_typed_def(decl: &Syntax, resolve: &Resolver<'_>) -> Option<MacroCode> {
        let def = decl.get_arg(1);
        if !def.is_of_kind(&k("Lean.Parser.Command.definition")) {
            return None;
        }
        let sig = def.get_arg(2);
        let ty = sig.get_arg(1).get_arg(0).get_arg(1);
        // `export` cannot rename, so only an identifier whose last component is `Macro` can
        // resolve to `Lean.Macro` (a cheap test before the resolution, which decides).
        let macro_ty = sig.get_arg(0).get_args().is_empty()
            && ty.is_ident()
            && ty.get_id().last_str() == Some("Macro")
            && resolve(ty.get_id()).is_some_and(|found| {
                found.len() == 1 && found[0].0 == k("Lean.Macro") && found[0].1.is_empty()
            });
        macro_ty
            .then(|| MacroCode::of_macro_def(decl, resolve))
            .flatten()
    }

    /// The expansion of `stx` (Lean's `f stx` in `MacroM`, its quotations with the quotation
    /// context `main_module` and the macro scope `scope`), or why the port cannot give it.
    pub(crate) fn run(
        &self,
        stx: &Syntax,
        main_module: &Name,
        scope: u64,
    ) -> Result<CodeRun, String> {
        let body = match self {
            MacroCode::Code { body } => body,
            MacroCode::Outside { reason } => return Err(reason.clone()),
        };
        let ctx = RunCtx {
            use_: stx,
            main_module,
            scope,
        };
        let f = eval(body, &mut Vec::new(), &ctx)?;
        match apply_closure(f, Val::Stx(stx.clone()), &ctx)? {
            Val::Pure(s) => Ok(CodeRun::Expanded(s)),
            Val::Unsupported => Ok(CodeRun::Unsupported),
            _ => Err("the macro's value is not `pure` of syntax".to_owned()),
        }
    }

    /// Whether the macro declines `stx` (Lean's `unsupportedSyntax`; nothing of the answer
    /// depends on the macro scope or the quotation context).
    pub(crate) fn declines(&self, stx: &Syntax) -> bool {
        matches!(
            self.run(stx, &Name::anonymous(), 0),
            Ok(CodeRun::Unsupported)
        )
    }
}

/// `def f : Macro := body` without binders, universe parameters or `where`.
fn compile_def(def: &Syntax, resolve: &Resolver<'_>) -> Result<MacroTerm, String> {
    // `"def" declId optDeclSig declVal (deriving)?`
    // `expandDeclIdCore`: an identifier in the place of the node has no universe list
    // (`get_arg(1)` of an identifier is the missing node).
    let decl_id = def.get_arg(1);
    if !decl_id.get_arg(1).get_args().is_empty() {
        return Err("a macro definition with universe parameters".to_owned());
    }
    let sig = def.get_arg(2);
    if !sig.get_arg(0).get_args().is_empty() {
        return Err("a macro definition with binders".to_owned());
    }
    let ty = sig.get_arg(1).get_arg(0).get_arg(1);
    let macro_ty = ty.is_ident()
        && resolve(ty.get_id()).is_some_and(|found| {
            found.len() == 1 && found[0].0 == k("Lean.Macro") && found[0].1.is_empty()
        });
    if !macro_ty {
        return Err("a macro definition whose type is not written `Macro`".to_owned());
    }
    let val = def.get_arg(3);
    if !val.is_of_kind(&k("Lean.Parser.Command.declValSimple")) {
        return Err(format!("the definition's value {}", val.get_kind()));
    }
    // `":=" term Termination.suffix (whereDecls)?`
    let suffix = val.get_arg(2);
    if suffix.get_args().iter().any(|a| !a.get_args().is_empty())
        || val.get_arg(3).get_num_args() > 0
    {
        return Err(
            "a macro definition with `termination_by`, `decreasing_by` or `where`".to_owned(),
        );
    }
    let mut c = Compiler {
        resolve,
        locals: Vec::new(),
        cdots: Vec::new(),
    };
    c.term(val.get_arg(1), Some(Ty::Macro)).map(|(t, _)| t)
}

impl Compiler<'_, '_> {
    fn term(&mut self, t: &Syntax, expected: Option<Ty>) -> Compiled {
        let (code, ty) = self.term_inner(t, expected)?;
        match expected {
            Some(e) if e != ty => Err(format!("a term of type {ty:?} where {e:?} is expected")),
            _ => Ok((code, ty)),
        }
    }

    fn local(&self, n: &Name) -> Option<(u32, Ty)> {
        let pos = self.locals.iter().rposition(|l| l.name == *n)?;
        let idx = u32::try_from(self.locals.len() - 1 - pos).ok()?;
        Some((idx, self.locals[pos].ty))
    }

    fn term_inner(&mut self, t: &Syntax, expected: Option<Ty>) -> Compiled {
        if t.is_ident() {
            return self.ident(t.get_id(), Vec::new(), expected);
        }
        if let Some(s) = is_str_lit(t) {
            return Ok((MacroTerm::Str { s }, Ty::Str));
        }
        if let Some(n) = is_nat_lit(t) {
            return Ok((MacroTerm::Nat { n: n.to_string() }, Ty::Nat));
        }
        let kind = t.get_kind();
        if kind == k("Lean.Parser.Term.paren") {
            return self.paren(t, expected);
        }
        if kind == k("Lean.Parser.Term.cdot") {
            let Some(binders) = self.cdots.last_mut() else {
                return Err("`·` outside a parenthesis".to_owned());
            };
            binders.push(t.clone());
            if binders.len() > 1 {
                // `fun x1 x2 … => …`: no function of the set takes it.
                return Err(format!("a `·` function of {} binders", binders.len()));
            }
            return self.ident(&cdot_name(1), Vec::new(), expected);
        }
        if kind == k("Lean.Parser.Term.fun") {
            return self.fun(t.get_arg(1), expected);
        }
        if kind == k("Lean.Parser.Term.let") {
            return self.let_term(t, expected);
        }
        if kind == Name::mk_simple("term_<|_") || kind == Name::mk_simple("term_$__") {
            return self.app(t.get_arg(0), &[t.get_arg(2).clone()], expected);
        }
        if kind == k("Lean.Parser.Term.app") {
            return self.app(t.get_arg(0), t.get_arg(1).get_args(), expected);
        }
        if kind == k("Lean.Parser.Term.quotedName") {
            let text = match t.get_arg(0).get_arg(0) {
                Syntax::Atom(a) => a.val.to_string(),
                _ => return Err("a malformed name literal".to_owned()),
            };
            let name = text
                .strip_prefix('`')
                .and_then(|b| Name::from_display(b).ok())
                .ok_or_else(|| format!("the name literal {text}"))?;
            return Ok((MacroTerm::Name { name }, Ty::Name));
        }
        if kind == k("Lean.Parser.Term.doubleQuotedName") {
            let id = t.get_arg(2);
            let found = (self.resolve)(id.get_id())
                .ok_or_else(|| "no scope to resolve a double-quoted name in".to_owned())?;
            let consts: Vec<&Name> = found
                .iter()
                .filter(|(_, projs)| projs.is_empty())
                .map(|(n, _)| n)
                .collect();
            return match consts.as_slice() {
                [n] => Ok((MacroTerm::Name { name: (*n).clone() }, Ty::Name)),
                [] => Err(format!("``{}``: unknown constant", id.get_id())),
                _ => Err(format!("``{}``: ambiguous", id.get_id())),
            };
        }
        Err(format!("the term kind {kind}"))
    }

    /// An identifier, with the arguments it is applied to.
    fn ident(&mut self, id: &Name, args: Vec<Arg>, expected: Option<Ty>) -> Compiled {
        if let Some((idx, ty)) = self.local(id) {
            return if args.is_empty() {
                Ok((MacroTerm::Local { idx }, ty))
            } else {
                Err(format!("an application of the local {id}"))
            };
        }
        // `x.f …`: the longest local prefix, the rest fields (one field of the set).
        if let NameView::Str(prefix, field) = id.view() {
            if let Some((idx, Ty::Syntax)) = self.local(prefix) {
                let method = Name::mk_str(&k("Lean.Syntax"), field);
                let func = MacroFn::of_constant(&method)
                    .ok_or_else(|| format!("the field {method} of a local"))?;
                let mut all = vec![Arg::Code(MacroTerm::Local { idx }, Ty::Syntax)];
                all.extend(args);
                return self.call(func, all);
            }
            if self.local(&prefix.get_root()).is_some() {
                return Err(format!("the field access {id} of a local"));
            }
        }
        let found =
            (self.resolve)(id).ok_or_else(|| format!("{id} (no scope to resolve it in)"))?;
        let (c, projs) = match found.as_slice() {
            [one] => one,
            [] => return Err(format!("unknown identifier {id}")),
            _ => return Err(format!("the ambiguous identifier {id}")),
        };
        if !projs.is_empty() {
            return Err(format!("{c} with field accesses"));
        }
        if args.is_empty() {
            if *c == k("Bool.true") || *c == k("Bool.false") {
                return Ok((
                    MacroTerm::Bool {
                        b: *c == k("Bool.true"),
                    },
                    Ty::Bool,
                ));
            }
            if expected == Some(Ty::Macro) || expected == Some(Ty::SyntaxFn) {
                return Err(format!("the constant {c} as a function value"));
            }
        }
        let func = MacroFn::of_constant(c).ok_or_else(|| format!("the constant {c}"))?;
        self.call(func, args)
    }

    fn call(&mut self, func: MacroFn, args: Vec<Arg>) -> Compiled {
        let (params, result) = func.signature();
        let mut positional = Vec::new();
        let mut canonical = false;
        let mut pending: Vec<&Syntax> = Vec::new();
        let mut done: Vec<(MacroTerm, Ty)> = Vec::new();
        for a in &args {
            match a {
                Arg::Code(c, ty) => done.push((c.clone(), *ty)),
                Arg::Stx(s) if s.is_of_kind(&k("Lean.Parser.Term.namedArgument")) => {
                    // `"(" ident ":=" term ")"`
                    let name = s.get_arg(1).get_id();
                    if func != MacroFn::MkAtomFrom || !name.eq_str("canonical") {
                        return Err(format!("the named argument ({name} := …) of {func:?}"));
                    }
                    match self.term(s.get_arg(3), Some(Ty::Bool))? {
                        (MacroTerm::Bool { b }, _) => canonical = b,
                        _ => return Err("a `canonical` that is not a literal".to_owned()),
                    }
                }
                Arg::Stx(s) => pending.push(s),
            }
        }
        positional.extend(done);
        for s in pending {
            let i = positional.len();
            let Some(ty) = params.get(i) else {
                return Err(format!("{func:?} applied to too many arguments"));
            };
            positional.push(self.term(s, Some(*ty))?);
        }
        if positional.len() != params.len() {
            return Err(format!("{func:?} applied partially"));
        }
        for ((_, ty), p) in positional.iter().zip(params) {
            if ty != p {
                return Err(format!(
                    "{func:?}: an argument of type {ty:?}, {p:?} expected"
                ));
            }
        }
        Ok((
            MacroTerm::Call {
                func,
                args: positional.into_iter().map(|(c, _)| c).collect(),
                canonical,
            },
            result,
        ))
    }

    fn app(&mut self, head: &Syntax, args: &[Syntax], expected: Option<Ty>) -> Compiled {
        if !head.is_ident() {
            return Err(format!("an application of {}", head.get_kind()));
        }
        let args = args.iter().cloned().map(Arg::Stx).collect();
        self.ident(head.get_id(), args, expected)
    }

    fn paren(&mut self, t: &Syntax, expected: Option<Ty>) -> Compiled {
        // `hygienicLParen term ")"`
        let n = t.get_num_args();
        if n < 3 {
            return Err("a parenthesis without a term".to_owned());
        }
        let inner = t.get_arg(n - 2);
        if !has_cdot(inner) {
            return self.term(inner, expected);
        }
        // `expandCDot?`: `fun x1 … xn => inner`; the closed set's functions take one.
        let Some(Ty::SyntaxFn) = expected else {
            return Err("a `·` function where no `Syntax → Syntax` is expected".to_owned());
        };
        self.cdots.push(Vec::new());
        self.locals.push(Local {
            name: cdot_name(1),
            ty: Ty::Syntax,
        });
        let body = self.term(inner, Some(Ty::Syntax));
        self.locals.pop();
        let binders = self.cdots.pop().unwrap_or_default();
        let (body, _) = body?;
        if binders.len() != 1 {
            return Err(format!("a `·` function of {} binders", binders.len()));
        }
        Ok((
            MacroTerm::Lam {
                body: Box::new(body),
            },
            Ty::SyntaxFn,
        ))
    }

    fn fun(&mut self, basic: &Syntax, expected: Option<Ty>) -> Compiled {
        if basic.is_of_kind(&k("Lean.Parser.Term.matchAlts")) {
            return self.alts(basic, expected);
        }
        if !basic.is_of_kind(&k("Lean.Parser.Term.basicFun")) {
            return Err(format!("a `fun` of the form {}", basic.get_kind()));
        }
        // `many1 funBinder optType "=>" term`
        let binders = basic.get_arg(0).get_args();
        let [binder] = binders else {
            return Err(format!("a `fun` with {} binders", binders.len()));
        };
        // An identifier, or `_` (`Term.hole`: a binder no identifier names).
        let name = if binder.is_ident() {
            binder.get_id().clone()
        } else if binder.is_of_kind(&k("Lean.Parser.Term.hole")) {
            Name::mk_num(&Name::mk_simple("_"), 0)
        } else {
            return Err(format!("the `fun` binder {}", binder.get_kind()));
        };
        if basic.get_arg(1).get_num_args() > 0 {
            return Err("a `fun` binder with a type".to_owned());
        }
        let (param, body_ty, ty) = match expected {
            Some(Ty::Macro) => (Ty::Syntax, Ty::MacroSyntax, Ty::Macro),
            Some(Ty::SyntaxFn) => (Ty::Syntax, Ty::Syntax, Ty::SyntaxFn),
            _ => return Err("a `fun` of a type outside the set".to_owned()),
        };
        self.locals.push(Local { name, ty: param });
        let body = self.term(basic.get_arg(3), Some(body_ty));
        self.locals.pop();
        Ok((
            MacroTerm::Lam {
                body: Box::new(body?.0),
            },
            ty,
        ))
    }

    /// `fun | p => rhs | …` (`matchAlts`: `"|" sepBy1 (sepBy1 term ",") "|" "=>" rhs` per
    /// `matchAlt`) where a `Macro` is expected.
    fn alts(&mut self, alts: &Syntax, expected: Option<Ty>) -> Compiled {
        if expected != Some(Ty::Macro) {
            return Err("a `fun` with alternatives where no `Macro` is expected".to_owned());
        }
        let mut patterns: Vec<Syntax> = Vec::new();
        let mut flags: Vec<AltRhs> = Vec::new();
        let mut out: Vec<MacroAlt> = Vec::new();
        for alt in alts.get_arg(0).get_args() {
            let groups: Vec<&Syntax> = alt.get_arg(1).get_args().iter().step_by(2).collect();
            let mut vars = Vec::new();
            for g in &groups {
                if g.get_num_args() != 1 {
                    return Err("an alternative with several discriminants".to_owned());
                }
                pattern_vars(g.get_arg(0), &mut vars);
            }
            let rhs = self.alt_rhs(alt.get_arg(3), &vars)?;
            for g in groups {
                let p = g.get_arg(0);
                let text = crate::canon::print(p);
                match crate::canon::read_tree_strict(&text) {
                    Ok(back) if same_tree(p, &back) => {}
                    _ => return Err("a pattern whose canonical text does not read back".into()),
                }
                patterns.push(p.clone());
                flags.push(match rhs {
                    AltCode::Throw => AltRhs::Throw,
                    AltCode::Quote { .. } => AltRhs::Quotation,
                });
                out.push(MacroAlt {
                    pattern: text,
                    rhs: rhs.clone(),
                });
            }
        }
        match SyntaxMatch::compile_alternatives(&patterns, &flags, false).verdict() {
            MatchVerdict::Added { .. } => {}
            MatchVerdict::Refused(e) => return Err(format!("Lean refuses the definition: {e}")),
            MatchVerdict::NotDecided(e) => return Err(format!("the `match` on syntax: {e}")),
        }
        Ok((MacroTerm::Alts { alts: out }, Ty::Macro))
    }

    /// The right-hand side of an alternative whose pattern variables are `vars`.
    fn alt_rhs(&mut self, rhs: &Syntax, vars: &[Name]) -> Result<AltCode, String> {
        if rhs.is_ident() {
            let found = (self.resolve)(rhs.get_id()).unwrap_or_default();
            return match found.as_slice() {
                [(c, projs)] if projs.is_empty() && *c == k("Lean.Macro.throwUnsupported") => {
                    Ok(AltCode::Throw)
                }
                _ => Err(format!("the right-hand side {}", rhs.get_id())),
            };
        }
        if let Some(body) = quotation_body(rhs).filter(|_| matches!(rhs, Syntax::Node(_))) {
            return quote_code(body, vars, Vec::new());
        }
        if !rhs.is_of_kind(&k("Lean.Parser.Term.do")) {
            return Err(format!("the right-hand side {}", rhs.get_kind()));
        }
        // `"do" doSeq`; `doSeqIndent := many1Indent doSeqItem`, `doSeqBracketed := "{" … "}"`.
        let seq = rhs.get_arg(1);
        let items = if seq.is_of_kind(&k("Lean.Parser.Term.doSeqIndent")) {
            seq.get_arg(0).get_args()
        } else if seq.is_of_kind(&k("Lean.Parser.Term.doSeqBracketed")) {
            seq.get_arg(1).get_args()
        } else {
            return Err(format!("the `do` sequence {}", seq.get_kind()));
        };
        let Some((last, lets)) = items.split_last() else {
            return Err("an empty `do` block".to_owned());
        };
        let depth = self.locals.len();
        let mut values = Vec::new();
        let mut result = Ok(());
        for item in lets {
            let elem = item.get_arg(0);
            if !elem.is_of_kind(&k("Lean.Parser.Term.doLet")) {
                result = Err(format!("the `do` element {}", elem.get_kind()));
                break;
            }
            // `"let " optional "mut " letConfig letDecl`
            let decl = elem.get_arg(3).get_arg(0);
            let id = decl.get_arg(0).get_arg(0);
            if elem.get_arg(1).get_num_args() > 0
                || elem
                    .get_arg(2)
                    .get_args()
                    .iter()
                    .any(|a| a.get_num_args() > 0)
                || !decl.is_of_kind(&k("Lean.Parser.Term.letIdDecl"))
                || !id.is_ident()
                || decl.get_arg(1).get_num_args() > 0
                || decl.get_arg(2).get_num_args() > 0
            {
                result = Err("a `do` `let` of another form".to_owned());
                break;
            }
            if vars.contains(id.get_id()) {
                result = Err(format!(
                    "a `let` that shadows the pattern variable {}",
                    id.get_id()
                ));
                break;
            }
            match self.term(decl.get_arg(4), None) {
                Ok((v, ty)) => {
                    values.push(v);
                    self.locals.push(Local {
                        name: id.get_id().clone(),
                        ty,
                    });
                }
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        self.locals.truncate(depth);
        result?;
        let elem = last.get_arg(0);
        let quot = if elem.is_of_kind(&k("Lean.Parser.Term.doExpr")) {
            elem.get_arg(0)
        } else if elem.is_of_kind(&k("Lean.Parser.Term.doReturn")) {
            elem.get_arg(1).get_arg(0)
        } else {
            return Err(format!("the last `do` element {}", elem.get_kind()));
        };
        match quotation_body(quot).filter(|_| matches!(quot, Syntax::Node(_))) {
            Some(body) => quote_code(body, vars, values),
            None => Err(format!("a `do` block ending with {}", quot.get_kind())),
        }
    }

    fn let_term(&mut self, t: &Syntax, expected: Option<Ty>) -> Compiled {
        // `"let" letConfig letDecl optSemicolon(term)`
        if t.get_arg(1).get_args().iter().any(|a| a.get_num_args() > 0) {
            return Err("a `let` with a configuration".to_owned());
        }
        let decl = t.get_arg(2).get_arg(0);
        if !decl.is_of_kind(&k("Lean.Parser.Term.letIdDecl")) {
            return Err(format!("the `let` declaration {}", decl.get_kind()));
        }
        // `letId binders optType ":=" term`
        let id = decl.get_arg(0).get_arg(0);
        if !id.is_ident()
            || decl.get_arg(1).get_num_args() > 0
            || decl.get_arg(2).get_num_args() > 0
        {
            return Err("a `let` with binders, a type or a pattern".to_owned());
        }
        let (val, ty) = self.term(decl.get_arg(4), None)?;
        self.locals.push(Local {
            name: id.get_id().clone(),
            ty,
        });
        let n = t.get_num_args();
        let body = self.term(t.get_arg(n - 1), expected);
        self.locals.pop();
        let (body, body_ty) = body?;
        Ok((
            MacroTerm::Let {
                val: Box::new(val),
                body: Box::new(body),
            },
            body_ty,
        ))
    }
}

/// The quotation right-hand side of an alternative, checked once.
fn quote_code(body: &Syntax, vars: &[Name], lets: Vec<MacroTerm>) -> Result<AltCode, String> {
    check_quotation_body(body, vars).map_err(|e| e.to_string())?;
    let text = crate::canon::print(body);
    match crate::canon::read_tree_strict(&text) {
        Ok(back) if same_tree(body, &back) => Ok(AltCode::Quote { lets, body: text }),
        _ => Err("a quotation whose canonical text does not read back".to_owned()),
    }
}

/// The pattern variables of a pattern term: the identifiers of its antiquotations.
fn pattern_vars(p: &Syntax, out: &mut Vec<Name>) {
    if let Syntax::Node(node) = p {
        if p.get_kind().last_str() == Some("antiquot") && p.get_arg(2).is_ident() {
            out.push(p.get_arg(2).get_id().clone());
        }
        for a in &node.args {
            pattern_vars(a, out);
        }
    }
}

/// The template bindings of a run of the alternatives.
fn template_binds(bindings: Vec<(Name, Bound)>) -> HashMap<Name, Syntax> {
    let mut out = HashMap::new();
    for (name, b) in bindings {
        let value = match b {
            Bound::Syntax(s) => s,
            Bound::Optional(o) => Syntax::mk_null_node(o.into_iter().collect()),
            Bound::Many(v) | Bound::SepBy(v) => Syntax::mk_null_node(v),
            // A variable of a `$[…]` splice: the template evaluator has no such antiquotation;
            // a use of the name is its named error.
            Bound::SpliceOptional(_) | Bound::SpliceArray(_) => {
                out.remove(&name);
                continue;
            }
        };
        out.insert(name, value);
    }
    out
}

fn read_canon(text: &str) -> Result<Syntax, String> {
    crate::canon::read_tree_strict(text).map_err(|e| format!("a recorded tree: {e}"))
}

/// Runs the alternatives on `stx`.
fn run_alts(env: &[Val], alts: &[MacroAlt], stx: Syntax, ctx: &RunCtx<'_>) -> Result<Val, String> {
    let patterns = alts
        .iter()
        .map(|a| read_canon(&a.pattern))
        .collect::<Result<Vec<_>, _>>()?;
    let flags: Vec<AltRhs> = alts
        .iter()
        .map(|a| match a.rhs {
            AltCode::Throw => AltRhs::Throw,
            AltCode::Quote { .. } => AltRhs::Quotation,
        })
        .collect();
    let m = SyntaxMatch::compile_alternatives(&patterns, &flags, false);
    if !matches!(m.verdict(), MatchVerdict::Added { .. }) {
        return Err("the alternatives do not compile".to_owned());
    }
    match m.run(&stx) {
        MatchRun::Unsupported => Ok(Val::Unsupported),
        MatchRun::NoMatch => Err("no alternative matches".to_owned()),
        MatchRun::Alt { index, bindings } => match alts.get(index).map(|a| &a.rhs) {
            Some(AltCode::Throw) => Ok(Val::Unsupported),
            Some(AltCode::Quote { lets, body }) => {
                let mut env = env.to_vec();
                for l in lets {
                    let v = eval(l, &mut env, ctx)?;
                    env.push(v);
                }
                let body = read_canon(body)?;
                let binds = template_binds(bindings);
                quote_body(&body, &binds, ctx.use_, ctx.main_module, ctx.scope)
                    .map(Val::Pure)
                    .map_err(|e| e.to_string())
            }
            None => Err("an alternative out of range".to_owned()),
        },
    }
}

/// An argument before or after compilation (the receiver of field notation is compiled).
enum Arg {
    Code(MacroTerm, Ty),
    Stx(Syntax),
}

/// The name of the `n`-th `·` binder (a name no source identifier can be).
fn cdot_name(n: usize) -> Name {
    Name::mk_num(&Name::mk_simple("·"), n as u64)
}

/// `hasCDot` without a hygiene name: a `·` below, the search stopping at `paren`,
/// `typeAscription` and `tuple` (`isCDotBinderKind`).
fn has_cdot(t: &Syntax) -> bool {
    match t {
        Syntax::Node(n) => {
            if n.kind == k("Lean.Parser.Term.paren")
                || n.kind == k("Lean.Parser.Term.typeAscription")
                || n.kind == k("Lean.Parser.Term.tuple")
            {
                false
            } else if n.kind == k("Lean.Parser.Term.cdot") {
                true
            } else {
                n.args.iter().any(has_cdot)
            }
        }
        _ => false,
    }
}

/// A value of the evaluation.
#[derive(Clone)]
enum Val {
    Stx(Syntax),
    Nat(Option<usize>),
    Str(String),
    Name(Name),
    /// A Boolean (only a named argument reads one, as a literal of the compiled call).
    Bool,
    Closure(Vec<Val>, MacroTerm),
    /// `fun | …`, with its environment.
    Alts(Vec<Val>, Vec<MacroAlt>),
    Pure(Syntax),
    /// `Macro.Exception.unsupportedSyntax` thrown.
    Unsupported,
}

fn eval(t: &MacroTerm, env: &mut Vec<Val>, ctx: &RunCtx<'_>) -> Result<Val, String> {
    Ok(match t {
        MacroTerm::Local { idx } => {
            let i = usize::try_from(*idx).map_err(|_| "a local out of range".to_owned())?;
            env.iter()
                .rev()
                .nth(i)
                .cloned()
                .ok_or_else(|| "a local out of range".to_owned())?
        }
        MacroTerm::Lam { body } => Val::Closure(env.clone(), (**body).clone()),
        MacroTerm::Let { val, body } => {
            let v = eval(val, env, ctx)?;
            env.push(v);
            let r = eval(body, env, ctx);
            env.pop();
            r?
        }
        MacroTerm::Name { name } => Val::Name(name.clone()),
        MacroTerm::Str { s } => Val::Str(s.clone()),
        // A value beyond `usize` is beyond every array: `modify` leaves the array alone.
        MacroTerm::Nat { n } => Val::Nat(n.parse().ok()),
        MacroTerm::Bool { .. } => Val::Bool,
        MacroTerm::Alts { alts } => Val::Alts(env.clone(), alts.clone()),
        MacroTerm::Call {
            func,
            args,
            canonical,
        } => {
            let vals = args
                .iter()
                .map(|a| eval(a, env, ctx))
                .collect::<Result<Vec<_>, _>>()?;
            call(*func, vals, *canonical, ctx)?
        }
    })
}

fn apply_closure(f: Val, x: Val, ctx: &RunCtx<'_>) -> Result<Val, String> {
    match (f, x) {
        (Val::Closure(mut env, body), x) => {
            env.push(x);
            eval(&body, &mut env, ctx)
        }
        (Val::Alts(env, alts), Val::Stx(stx)) => run_alts(&env, &alts, stx, ctx),
        _ => Err("an application of a value that is not a function".to_owned()),
    }
}

fn call(func: MacroFn, vals: Vec<Val>, canonical: bool, ctx: &RunCtx<'_>) -> Result<Val, String> {
    let ill = || format!("{func:?} applied to values of other types");
    let mut it = vals.into_iter();
    match func {
        MacroFn::Pure => match it.next() {
            Some(Val::Stx(s)) => Ok(Val::Pure(s)),
            _ => Err(ill()),
        },
        MacroFn::SetKind => match (it.next(), it.next()) {
            (Some(Val::Stx(s)), Some(Val::Name(n))) => Ok(Val::Stx(s.set_kind(n))),
            _ => Err(ill()),
        },
        MacroFn::MkAtomFrom => match (it.next(), it.next()) {
            (Some(Val::Stx(s)), Some(Val::Str(v))) => {
                Ok(Val::Stx(Syntax::mk_atom_from(&s, &v, canonical)))
            }
            _ => Err(ill()),
        },
        MacroFn::ModifyArg => match (it.next(), it.next(), it.next()) {
            (Some(Val::Stx(s)), Some(Val::Nat(i)), Some(f)) => {
                let Some(arg) = i.and_then(|i| s.get_args().get(i).cloned()) else {
                    return Ok(Val::Stx(s));
                };
                let i = i.unwrap_or_default();
                match apply_closure(f, Val::Stx(arg), ctx)? {
                    Val::Stx(new) => Ok(Val::Stx(s.set_arg(i, new))),
                    _ => Err(ill()),
                }
            }
            _ => Err(ill()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modify_arg_out_of_range_keeps_the_node() {
        let node = Syntax::mk_node(k("a"), vec![Syntax::mk_atom("x")]);
        let main = k("M");
        let ctx = RunCtx {
            use_: &node,
            main_module: &main,
            scope: 1,
        };
        let f = Val::Closure(
            Vec::new(),
            MacroTerm::Call {
                func: MacroFn::SetKind,
                args: vec![
                    MacroTerm::Local { idx: 0 },
                    MacroTerm::Name { name: k("b") },
                ],
                canonical: false,
            },
        );
        let r = call(
            MacroFn::ModifyArg,
            vec![Val::Stx(node.clone()), Val::Nat(Some(3)), f],
            false,
            &ctx,
        );
        assert!(matches!(r, Ok(Val::Stx(s)) if s.get_num_args() == 1));
        let r = call(
            MacroFn::ModifyArg,
            vec![
                Val::Stx(node.clone()),
                Val::Nat(None),
                Val::Closure(Vec::new(), MacroTerm::Local { idx: 0 }),
            ],
            false,
            &ctx,
        );
        assert!(r.is_ok());
    }
}
