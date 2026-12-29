//! **From the term of a parser-typed definition to the walked expression** (task 4.5, C-t).
//!
//! The grammar dump describes a definition of type `Parser` in two steps
//! (`tools/lean-grammar-dump/GD/Walk.lean`):
//!
//! 1. `classify` runs **`touchesFn`** over its value: an expression built only from parser-typed
//!    constants applied to parser arguments and data is a combinator (`comb`); one that reaches
//!    the level of parser functions is `opaque` with a reason ("builds Parser.mk {info, fn}",
//!    "passes a parser-function argument to C"). [`Elab::touches`] is the same test over the
//!    term the source writes.
//! 2. For a combinator, **`walk`** writes the elaborated value: after `whnfCore` (β, ζ), a
//!    parser-typed constant applied to arguments becomes a `prim`, `call`, `ref` or `opaque`
//!    node, its parser arguments walked, its data arguments written as literal leaves
//!    (`litNode`), the parameters of the definition as `param` leaves. [`Elab::parser`] computes
//!    the same tree from the term.
//!
//! What the elaborator does to the forms parser definitions are written in:
//!
//! | source | elaborated (and walked) |
//! |---|---|
//! | `f a (x := b)` | `f a … b …`: arguments by position and by name, the omitted ones from their `optParam` default (`elabAppArgs`), an `autoParam` `exact decl_name%` run; fewer arguments than parameters: `partial` |
//! | `p >> q`, `p <\|> q` | `binop_lazy% HAndThen.hAndThen p q` → `andthen p q` (`instance : AndThen Parser`, `Lean/Parser/Basic.lean` line 113), `orelse p q` (line 288) |
//! | `"s"` where a parser is expected | `symbol "s"` (`instance : Coe String Parser := ⟨symbol⟩`, line 1837) |
//! | `f <\| x`, `x \|> f`, `(e)` | `f x`, `e` |
//! | `leading_parser[:prec][(withAnonymousAntiquot := b)] e` | `withCache k (withAntiquot (mkAntiquot s k b) (leadingNode k prec e))`, `withCache` only without local variables (`elabParserMacroAux`, `Lean/Elab/BuiltinNotation.lean` lines 166-185) |
//! | `trailing_parser[:prec[:lhsPrec]] e` | `trailingNode k prec lhsPrec e` (lines 187-197) |
//! | `let x := v; e` | `e` with `x` replaced by `v` (ζ, where it is used) |
//! | `fun x => e` | `lam` |
//! | `{ fn := …, info := … }`, `⟨…⟩` at type `Parser` | `Parser.mk …`: "builds Parser.mk {info, fn}" |
//!
//! Data arguments: string, number and name literals (`str`, `nat`, `name`, no `sym`), `true` and
//! `false` (the constructors `Bool.true`, `Bool.false`: `bool` with `sym`), `decl_name%`, a list
//! of string literals (`strs`), an identifier of a scalar constant (its value, `sym` the
//! constant: `closedScalar`), of a character mapping (`mapping`), `.c` resolved in the
//! namespace of the expected type, a parameter of the definition (`param`). A default that
//! depends on earlier parameters is instantiated with the arguments and, once closed, reduced to
//! the leaf `litNode` writes for its value (`strs` for a list of strings).
//!
//! Identifiers are resolved as `elabIdent` does: local variables first, then `resolveGlobalName`
//! in the namespace the declaration is elaborated in, with the open declarations; of several
//! global candidates the parser-typed ones remain at a parser position (overload resolution);
//! more than one is "ambiguous".
//!
//! What this evaluator does not cover stops with "not implemented: …" naming the form, never
//! with a guess.

use super::super::env::CommandEnv;
use super::super::outcome::{Binder, HandlerError, ParamDefault, ParserClass, ParserSig, SigParam};
use super::sig::ConstInfo;
use super::ty::TypeShape;
use crate::env::generated::AbsentSite;
use crate::env::{resolve_global_name, Declarations};
use crate::grammar::ExprTree;
use crate::name::Name;
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::Syntax;
use std::sync::Arc;

/// The result of an evaluation step: the port does not cover the input, or Lean rejects it.
pub type R<T> = Result<T, HandlerError>;

fn ni<T>(msg: impl Into<String>) -> R<T> {
    Err(HandlerError::NotImplemented(msg.into()))
}

fn elab_err<T>(msg: impl Into<String>) -> R<T> {
    super::super::outcome::elab_error(msg.into())
}

/// The reason `touchesFn` gives for `Parser.mk` (a structure instance at type `Parser`).
pub const BUILDS_PARSER_MK: &str = "builds Parser.mk {info, fn}";

/// The `autoParam` tactic `by exact decl_name%` as the grammar dump prints it (`toString` of
/// its syntax).
pub const DECL_NAME_TACTIC: &str = "(Tactic.tacticSeq (Tactic.tacticSeq1Indented [(Tactic.exact \"exact\" (Term.declName \"decl_name%\"))]))";

/// The types that only exist at the level of parser functions (`GD.Walk.lowLevelConsts`): an
/// argument of such a type passed to a parser-typed constant makes the definition opaque.
const LOW_LEVEL: [&str; 11] = [
    "Lean.Parser.ParserFn",
    "Lean.Parser.ParserState",
    "Lean.Parser.ParserContext",
    "Lean.Parser.ParserInfo",
    "Lean.Parser.FirstTokens",
    "Lean.Parser.ParserContextCore",
    "Lean.Parser.CacheableParserContext",
    "Lean.Parser.TokenTable",
    "Lean.Parser.InputContext",
    "Lean.Parser.ParserModuleContext",
    "Lean.Parser.Parser.mk",
];

/// The constants the elaborator's expansions name (fixed by Lean's source, not by a notation):
/// the method of `instance : AndThen Parser`, of `instance : OrElse Parser`, of `instance : Coe
/// String Parser` (`Lean/Parser/Basic.lean` lines 113, 288, 1837), the constants of the
/// expansions of `leading_parser` / `trailing_parser` (`Lean/Elab/BuiltinNotation.lean` lines
/// 166-197) and the constructors of `Bool`.
pub mod consts {
    use crate::name::Name;
    use std::sync::OnceLock;

    macro_rules! constant {
        ($fn_name:ident, $text:literal) => {
            #[doc = concat!("`", $text, "`.")]
            pub fn $fn_name() -> &'static Name {
                static CELL: OnceLock<Name> = OnceLock::new();
                CELL.get_or_init(|| Name::dotted($text))
            }
        };
    }

    constant!(andthen, "Lean.Parser.andthen");
    constant!(orelse, "Lean.Parser.orelse");
    constant!(symbol, "Lean.Parser.symbol");
    constant!(with_cache, "Lean.Parser.withCache");
    constant!(with_antiquot, "Lean.Parser.withAntiquot");
    constant!(mk_antiquot, "Lean.Parser.mkAntiquot");
    constant!(leading_node, "Lean.Parser.leadingNode");
    constant!(trailing_node, "Lean.Parser.trailingNode");
    constant!(bool_true, "Bool.true");
    constant!(bool_false, "Bool.false");
    constant!(parser, "Lean.Parser.Parser");
    constant!(trailing_parser, "Lean.Parser.TrailingParser");
    constant!(parser_descr, "Lean.ParserDescr");
    constant!(trailing_parser_descr, "Lean.TrailingParserDescr");
}

/// A parameter of the definition being evaluated.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalParam {
    /// Its user name.
    pub name: Name,
    /// Its type produces a parser.
    pub parser: bool,
    /// Its type as printed (full names).
    pub ty: String,
    /// What the evaluator knows of its type ([`super::ty::type_of_term`]).
    pub shape: TypeShape,
    /// Its binder information.
    pub binder: Binder,
}

#[derive(Clone, Debug)]
pub(super) enum Bound {
    /// The `i`-th parameter.
    Param(usize),
    /// A variable of the value's `fun` that is the `i`-th parameter (the binders of the type
    /// after the definition's own, [`super::funbind`]): the name the `fun` gives it.
    ParamAs(Name, usize),
    /// `let x := v`: `v`, evaluated where `x` is used, in the bindings before it.
    Let { name: Name, value: Syntax },
    /// A variable of `fun`, with what the evaluator knows of its type when the `fun` gives one.
    Var(Name, Option<TypeShape>),
}

/// What a local identifier is bound to ([`Elab::local_ref`]).
#[derive(Clone, Debug)]
pub enum LocalRef {
    /// The `i`-th parameter of the definition.
    Param(usize),
    /// A variable of `fun`: what the evaluator knows of its type (`fun x : T => …`), `None`
    /// without a written type (Lean would infer it by unification).
    Var(Option<TypeShape>),
    /// `let x := v`: `v`, to be evaluated with the bindings before it (`at`, for
    /// [`Elab::in_let`]).
    Let {
        /// The number of bindings before it.
        at: usize,
        /// The value.
        value: Syntax,
    },
}

/// Where an argument of a call comes from.
#[derive(Clone, Copy, Debug)]
enum ArgSrc<'s> {
    /// Written (by position or by name).
    Written(&'s Syntax),
    /// The `optParam` / `autoParam` default of the parameter.
    Default,
}

/// **The evaluator of one definition.**
pub struct Elab<'a> {
    /// The environment of the command.
    pub env: &'a dyn CommandEnv,
    /// The namespace the declaration is elaborated in (`expandNamespacedDeclaration`: the
    /// current namespace extended by the prefix of a dotted declaration name).
    pub ns: Name,
    /// The full name of the definition (`getDeclName?`).
    pub decl_name: Name,
    /// Its parameters.
    pub params: Vec<LocalParam>,
    pub(super) bindings: Vec<Bound>,
    /// FAULT (`instrument-faults`): `leading_parser` without its `withAntiquot` wrapper.
    #[cfg(feature = "instrument-faults")]
    pub drop_antiquot: bool,
}

/// `name` as written in a name literal `` `a.b `` (the text after the backquote).
fn decode_name_lit(text: &str) -> Option<Name> {
    let body = text.strip_prefix('`')?;
    Name::from_display(body).ok()
}

fn kind_of(stx: &Syntax) -> String {
    stx.get_kind().to_string()
}

/// Whether a printed type mentions a type of the parser-function level.
pub fn mentions_low_level(ty: &str) -> bool {
    LOW_LEVEL.iter().any(|c| {
        ty.match_indices(c).any(|(i, _)| {
            let after = ty[i + c.len()..].chars().next();
            !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.')
        })
    })
}

/// The node the walk writes for a parser-typed constant applied to `args` (proofs omitted) out
/// of `given` arguments (proofs counted): `prim` / `opaque` / `call`, `ref` for a combinator
/// without parameters; `partial` with the arity when fewer arguments than parameters are given.
pub fn app_node(sig: &ParserSig, args: Vec<ExprTree>, given: usize) -> ExprTree {
    let arity = sig.params.len();
    let partial = given < arity;
    let arity_field = partial.then(|| u32::try_from(arity).unwrap_or(u32::MAX));
    let name = sig.name.clone();
    match sig.class {
        ParserClass::Prim => ExprTree::Prim {
            name,
            args,
            partial,
            arity: arity_field,
        },
        ParserClass::Opaque => ExprTree::Opaque {
            name,
            args,
            partial,
            arity: arity_field,
        },
        ParserClass::Comb if arity == 0 => ExprTree::Ref { name },
        ParserClass::Comb => ExprTree::Call {
            name,
            args,
            partial,
            arity: arity_field,
        },
    }
}

/// The adapter of [`CommandEnv::contains`] for `resolveGlobalName` when the environment gives no
/// declarations (no protected names, no `export` aliases, the private name of the main module).
struct ContainsOnly<'e>(&'e dyn CommandEnv);

impl Declarations for ContainsOnly<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.0.contains(name)
    }
    fn contains_decl(&self, name: &Name) -> bool {
        self.0.contains(name)
    }
    fn is_protected(&self, _name: &Name) -> bool {
        false
    }
    fn aliases(&self, _alias: &Name, _skip_protected: bool) -> Vec<Name> {
        Vec::new()
    }
    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        vec![super::super::names::mk_private_name(
            self.0.main_module(),
            name,
        )]
    }
}

/// `resolveGlobalName` in the namespace `ns` with the environment's open declarations.
pub fn resolve_global_in(env: &dyn CommandEnv, ns: &Name, id: &Name) -> Vec<(Name, Vec<String>)> {
    let open = env.open_decls();
    match env.declarations() {
        Some(decls) => resolve_global_name(decls, ns, &open, id),
        None => resolve_global_name(&ContainsOnly(env), ns, &open, id),
    }
}

/// The declarations of the environment, where a name Lean may have generated is noted when it is
/// asked for and absent ([`Declarations::note_absent`]): the command is then in doubt.
struct AbsentNoted<'e>(&'e dyn Declarations);

impl Declarations for AbsentNoted<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.contains_decl(name)
    }
    fn contains_decl(&self, name: &Name) -> bool {
        let found = self.0.contains_decl(name);
        if !found {
            self.0.note_absent(name, AbsentSite::ParserName);
        }
        found
    }
    fn is_protected(&self, name: &Name) -> bool {
        self.0.is_protected(name)
    }
    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        self.0.aliases(alias, skip_protected)
    }
    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.0.private_candidates(name)
    }
}

/// Asks for every identifier of `part`, in the namespace `ns`, and keeps no answer: what counts is
/// the note each name leaves that Lean may have generated and would find before the constant there
/// is ([`the_global_in`], [`AbsentNoted`]). Nothing of it is a reading of the definition's value
/// ([`CommandEnv::without_reading`]). WIDER than Lean where a binder of the definition itself
/// (a parameter, `fun x`) has the name: it is asked as a global name too, which leaves a doubt
/// only where the name has a generated shape in `ns` (`p11_doubt_cases_on_binder`).
pub(crate) fn note_generated_before(env: &dyn CommandEnv, ns: &Name, part: &Syntax) {
    env.without_reading(&mut || {
        for s in part.top_down(false).filter(|s| s.is_ident()) {
            the_global_in(env, ns, &s.get_id().erase_macro_scopes());
        }
    });
}

/// The one constant `id` denotes in the namespace `ns`, with the fields it leaves; empty where it
/// denotes none, or several (Lean elaborates every reading and may refuse the definition,
/// "Ambiguous term"). For an identifier that a local declaration competes for
/// (`env::context::may_name_local`): a name Lean may have generated and would find first
/// (`N.f.casesOn` before `f.casesOn`) leaves the command in doubt.
pub(crate) fn the_global_in(
    env: &dyn CommandEnv,
    ns: &Name,
    id: &Name,
) -> Vec<(Name, Vec<String>)> {
    let found = match env.declarations() {
        Some(decls) => resolve_global_name(&AbsentNoted(decls), ns, &env.open_decls(), id),
        None => resolve_global_in(env, ns, id),
    };
    if found.len() == 1 {
        found
    } else {
        Vec::new()
    }
}

/// Every node of a walked expression, in pre-order.
pub fn visit_expr(tree: &ExprTree, f: &mut dyn FnMut(&ExprTree)) {
    f(tree);
    match tree {
        ExprTree::Prim { args, .. }
        | ExprTree::Call { args, .. }
        | ExprTree::Opaque { args, .. }
        | ExprTree::NameAppend { args }
        | ExprTree::StrAppend { args }
        | ExprTree::StrList { args } => {
            for t in args {
                visit_expr(t, f);
            }
        }
        ExprTree::Apply { func, args } => {
            visit_expr(func, f);
            for t in args {
                visit_expr(t, f);
            }
        }
        ExprTree::Lam { body, .. } => visit_expr(body, f),
        ExprTree::If {
            on,
            uses,
            then,
            otherwise,
            ..
        } => {
            if let Some(on) = on {
                visit_expr(on, f);
            }
            for t in uses {
                visit_expr(t, f);
            }
            visit_expr(then, f);
            visit_expr(otherwise, f);
        }
        ExprTree::TrimAscii { arg } => visit_expr(arg, f),
        ExprTree::NameToString { arg, escape } => {
            visit_expr(arg, f);
            visit_expr(escape, f);
        }
        ExprTree::Native { uses, .. } | ExprTree::Expr { uses, .. } => {
            for t in uses {
                visit_expr(t, f);
            }
        }
        _ => {}
    }
}

/// The tree with every `param i` leaf replaced by `supplied[i]` (`None` when one is missing).
fn subst_params(tree: &ExprTree, supplied: &[Option<ExprTree>]) -> Option<ExprTree> {
    let all = |ts: &[ExprTree]| -> Option<Vec<ExprTree>> {
        ts.iter().map(|t| subst_params(t, supplied)).collect()
    };
    let one = |t: &ExprTree| -> Option<Box<ExprTree>> { subst_params(t, supplied).map(Box::new) };
    Some(match tree {
        ExprTree::Param { i, .. } => supplied.get(usize::try_from(*i).ok()?)?.clone()?,
        ExprTree::Prim {
            name,
            args,
            partial,
            arity,
        } => ExprTree::Prim {
            name: name.clone(),
            args: all(args)?,
            partial: *partial,
            arity: *arity,
        },
        ExprTree::Call {
            name,
            args,
            partial,
            arity,
        } => ExprTree::Call {
            name: name.clone(),
            args: all(args)?,
            partial: *partial,
            arity: *arity,
        },
        ExprTree::Opaque {
            name,
            args,
            partial,
            arity,
        } => ExprTree::Opaque {
            name: name.clone(),
            args: all(args)?,
            partial: *partial,
            arity: *arity,
        },
        ExprTree::NameAppend { args } => ExprTree::NameAppend { args: all(args)? },
        ExprTree::StrAppend { args } => ExprTree::StrAppend { args: all(args)? },
        ExprTree::StrList { args } => ExprTree::StrList { args: all(args)? },
        ExprTree::TrimAscii { arg } => ExprTree::TrimAscii { arg: one(arg)? },
        ExprTree::NameToString { arg, escape } => ExprTree::NameToString {
            arg: one(arg)?,
            escape: one(escape)?,
        },
        ExprTree::Apply { func, args } => ExprTree::Apply {
            func: one(func)?,
            args: all(args)?,
        },
        ExprTree::Lam { vars, body } => ExprTree::Lam {
            vars: vars.clone(),
            body: one(body)?,
        },
        ExprTree::If {
            on,
            cond,
            uses,
            then,
            otherwise,
        } => ExprTree::If {
            on: match on {
                Some(o) => Some(one(o)?),
                None => None,
            },
            cond: cond.clone(),
            uses: all(uses)?,
            then: one(then)?,
            otherwise: one(otherwise)?,
        },
        ExprTree::Native { id, ty, pp, uses } => ExprTree::Native {
            id: id.clone(),
            ty: ty.clone(),
            pp: pp.clone(),
            uses: all(uses)?,
        },
        ExprTree::Expr { pp, ty, uses } => ExprTree::Expr {
            pp: pp.clone(),
            ty: ty.clone(),
            uses: all(uses)?,
        },
        other => other.clone(),
    })
}

/// The string value of a closed string-valued tree.
fn closed_str(t: &ExprTree) -> Option<String> {
    match t {
        ExprTree::Str { v, .. } => Some(v.clone()),
        ExprTree::StrAppend { args } => {
            let mut out = String::new();
            for a in args {
                out.push_str(&closed_str(a)?);
            }
            Some(out)
        }
        ExprTree::TrimAscii { arg } => {
            Some(super::super::lit::trim_ascii(&closed_str(arg)?).to_owned())
        }
        _ => None,
    }
}

/// The value of a closed data tree (the leaf `litNode` writes for the value of a closed
/// expression: no `sym`).
fn close_data(tree: &ExprTree) -> Option<ExprTree> {
    match tree {
        ExprTree::StrAppend { .. } | ExprTree::TrimAscii { .. } => Some(ExprTree::Str {
            v: closed_str(tree)?,
            sym: None,
        }),
        ExprTree::StrList { args } => {
            let mut v = Vec::new();
            for a in args {
                v.push(closed_str(a)?);
            }
            Some(ExprTree::Strs { v, sym: None })
        }
        ExprTree::NameAppend { args } => {
            let mut out = Name::anonymous();
            for a in args {
                match a {
                    ExprTree::Name { v, .. } => out = out.append(v),
                    _ => return None,
                }
            }
            Some(ExprTree::Name { v: out, sym: None })
        }
        _ => None,
    }
}

/// Whether a tree has `param` or `var` leaves.
fn has_locals(tree: &ExprTree) -> bool {
    let mut found = false;
    visit_expr(tree, &mut |t| {
        if matches!(t, ExprTree::Param { .. } | ExprTree::Var { .. }) {
            found = true;
        }
    });
    found
}

/// A default of the callee instantiated with the arguments given so far (`supplied[j]`: the
/// argument of the callee's parameter `j`). A default that is a parameter is the argument itself
/// (its `sym` kept); a compound default closed by the arguments is reduced to its value.
fn instantiate(tree: &ExprTree, supplied: &[Option<ExprTree>]) -> R<ExprTree> {
    let Some(out) = subst_params(tree, supplied) else {
        return ni("a default refers to an omitted argument");
    };
    if !matches!(tree, ExprTree::Param { .. }) && has_locals(tree) && !has_locals(&out) {
        if let Some(v) = close_data(&out) {
            return Ok(v);
        }
    }
    Ok(out)
}

impl<'a> Elab<'a> {
    /// The evaluator of the definition `decl_name` with `params`, elaborated in the namespace
    /// `ns`.
    pub fn new(
        env: &'a dyn CommandEnv,
        ns: Name,
        decl_name: Name,
        params: Vec<LocalParam>,
    ) -> Elab<'a> {
        Elab {
            env,
            ns,
            decl_name,
            params,
            bindings: Vec::new(),
            #[cfg(feature = "instrument-faults")]
            drop_antiquot: false,
        }
    }

    fn local(&self, id: &Name) -> Option<(usize, Bound)> {
        for (k, b) in self.bindings.iter().enumerate().rev() {
            let name = match b {
                Bound::Param(i) => &self.params[*i].name,
                Bound::Let { name, .. } | Bound::Var(name, _) | Bound::ParamAs(name, _) => name,
            };
            if name == id {
                return Some(match b {
                    Bound::ParamAs(_, i) => (k, Bound::Param(*i)),
                    other => (k, other.clone()),
                });
            }
        }
        self.params
            .iter()
            .rposition(|p| &p.name == id)
            .map(|i| (0, Bound::Param(i)))
    }

    /// What the local identifier `id` is bound to, if anything.
    pub fn local_ref(&self, id: &Name) -> Option<LocalRef> {
        self.local(id).map(|(k, b)| match b {
            Bound::Param(i) | Bound::ParamAs(_, i) => LocalRef::Param(i),
            Bound::Var(_, shape) => LocalRef::Var(shape),
            Bound::Let { value, .. } => LocalRef::Let { at: k, value },
        })
    }

    /// Runs `f` on the body of `let x := v; e` with `x` bound.
    pub fn with_let<T>(
        &mut self,
        stx: &Syntax,
        f: impl FnOnce(&mut Self, &Syntax) -> R<T>,
    ) -> R<T> {
        let depth = self.bind_let(stx)?;
        let body = stx.get_arg(stx.get_num_args().saturating_sub(1)).clone();
        let r = f(self, &body);
        self.bindings.truncate(depth);
        r
    }

    /// Runs `f` on the body of `fun x y => e` with its variables bound (and their number).
    pub fn with_fun<T>(
        &mut self,
        stx: &Syntax,
        f: impl FnOnce(&mut Self, &Syntax, usize) -> R<T>,
    ) -> R<T> {
        let (depth, body) = self.bind_fun(stx)?;
        let n = self.bindings.len() - depth;
        let r = f(self, &body, n);
        self.bindings.truncate(depth);
        r
    }

    /// Runs `f` with the bindings of a `let` value (those before it).
    pub fn in_let<T>(&mut self, depth: usize, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::take(&mut self.bindings);
        let keep = depth.min(saved.len());
        self.bindings = saved[..keep].to_vec();
        let r = f(self);
        self.bindings = saved;
        r
    }

    /// Whether the local context holds only auxiliary declarations (`elabParserMacroAux`: the
    /// cache is used only for parsers without parameters). The section variables are in the
    /// local context too (`runTermElabM` elaborates every `variable` of the scope before the
    /// definition, `Lean/Elab/Command.lean` line 1071), whether the definition uses them or not;
    /// an environment that does not know them leaves the answer open ("not implemented").
    fn lctx_empty(&self) -> R<bool> {
        if !(self.params.is_empty() && self.bindings.is_empty()) {
            return Ok(false);
        }
        match self.env.section_variables() {
            Some(vars) => Ok(!vars),
            None => ni("whether section variables are in scope (`withCache` of `leading_parser`)"),
        }
    }

    /// The global candidates of an identifier with what the environment knows about them.
    fn globals(&self, id: &Name) -> R<Vec<(Name, Option<ConstInfo>)>> {
        // Step S4r: `x.f` whose first component is a local is a projection or a field access
        // of the local (`elabAppFn`, `Lean/Elab/App.lean`), not a global: the evaluator reads
        // no value of a local, so it does not decide (a claimed "unknown identifier" would be
        // a decision Lean contradicts: `pl_lit_proj`).
        if id.components().len() > 1 && self.local(&id.get_root()).is_some() {
            return ni(format!(
                "'{id}': a projection of the local '{}'",
                id.get_root()
            ));
        }
        let found = resolve_global_in(self.env, &self.ns, id);
        let mut out = Vec::new();
        for (n, projs) in found {
            if !projs.is_empty() {
                return ni(format!("field access {}.{}", n, projs.join(".")));
            }
            let info = self.env.const_info(&n);
            if info == Some(ConstInfo::Foreign) {
                return ni(format!(
                    "reference to an in-file constant of another task ({n})"
                ));
            }
            out.push((n, info));
        }
        if out.is_empty() {
            // The auxiliary local declaration of the definition itself (a recursive
            // reference): not evaluated.
            let short = self.decl_name.extract_macro_scopes().name;
            if id.components().len() == 1 && short.last_str() == id.last_str() {
                return ni(format!("recursive reference to {}", self.decl_name));
            }
        }
        Ok(out)
    }

    /// **Entry 5 (c) of the plain elaboration context** (step S4n): a name that resolves to
    /// several globals is undecided. Lean's `elabAppFn` elaborates every reading and keeps the
    /// ones that elaborate without error (`Lean/Elab/App.lean`, `elabAppAux` /
    /// `mergeFailures`, "Ambiguous term" when more than one succeeds); whether a reading of
    /// another kind succeeds depends on coercions and instances the port does not evaluate
    /// (real Lean, `handover/w11-s4n-work/probes5/Ambig2.lean`: a `String` reading types at
    /// `Parser` through `Coe String Parser`, "Ambiguous term", the `syntax` naming the
    /// definition fails). Not implemented (a gap) unless exactly one candidate exists.
    fn single_candidate(&self, id: &Name, cands: &[(Name, Option<ConstInfo>)]) -> R<()> {
        #[cfg(feature = "instrument-faults")]
        if crate::command::has_fault(
            self.env,
            crate::command::CommandFault::AmbiguousNameFirstOfKind,
        ) {
            return Ok(());
        }
        if cands.len() > 1 {
            return ni(format!(
                "'{id}' resolves to several globals ({}): Lean elaborates every reading",
                cands
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        Ok(())
    }

    /// The parser-typed constant `id` denotes (overload resolution at a parser position).
    ///
    /// `atomic`: the identifier stands alone (no arguments), where a reading of another kind
    /// can type through a coercion ([`Self::single_candidate`]); at an application head the
    /// parser candidate is taken as before (the open route of README, an application head with
    /// several readings).
    fn parser_const(&self, id: &Name, atomic: bool) -> R<Arc<ParserSig>> {
        let cands = self.globals(id)?;
        if cands.is_empty() {
            return elab_err(format!("unknown identifier '{id}'"));
        }
        if atomic {
            self.single_candidate(id, &cands)?;
        }
        let parsers: Vec<Arc<ParserSig>> = cands
            .iter()
            .filter_map(|(_, i)| match i {
                Some(ConstInfo::Parser(s)) => Some(s.clone()),
                _ => None,
            })
            .collect();
        match parsers.as_slice() {
            [one] => Ok(one.clone()),
            [] => ni(format!(
                "'{id}' resolves to {} which is not a parser constant with a known signature",
                cands
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => ni(format!("ambiguous parser identifier '{id}'")),
        }
    }

    /// A signature of `name` the elaborator's expansions need.
    fn known(&self, name: &Name) -> R<Arc<ParserSig>> {
        match self.env.const_info(name) {
            Some(ConstInfo::Parser(s)) => Ok(s),
            _ => ni(format!("no signature of {name}")),
        }
    }

    /// The arguments of `sig` applied to `args` (`elabAppArgs`): for each parameter in order,
    /// the written argument (by name or position) or its default; stops at the first
    /// explicit parameter without argument or default (a partial application).
    fn match_args<'s>(&self, sig: &ParserSig, args: &'s [Syntax]) -> R<Vec<ArgSrc<'s>>> {
        let mut positional: Vec<&'s Syntax> = Vec::new();
        let mut named: Vec<(Name, &'s Syntax)> = Vec::new();
        for a in args {
            match kind_of(a).as_str() {
                "Lean.Parser.Term.namedArgument" => {
                    named.push((a.get_arg(1).get_id().erase_macro_scopes(), a.get_arg(3)));
                }
                "Lean.Parser.Term.ellipsis" => return ni("`..` in an application"),
                _ => positional.push(a),
            }
        }
        let mut pos = positional.into_iter();
        let mut out = Vec::new();
        for (k, p) in sig.params.iter().enumerate() {
            let pname = Name::mk_simple(&p.name);
            if let Some(at) = named.iter().position(|(n, _)| *n == pname) {
                let (_, a) = named.remove(at);
                out.push(ArgSrc::Written(a));
                continue;
            }
            if p.binder != Binder::Default {
                return ni(format!("implicit parameter {} of {}", p.name, sig.name));
            }
            if let Some(a) = pos.next() {
                out.push(ArgSrc::Written(a));
                continue;
            }
            if p.default.is_some() {
                out.push(ArgSrc::Default);
                continue;
            }
            if sig.params[k..].iter().any(|q| q.default.is_some()) || !named.is_empty() {
                return ni(format!(
                    "eta-expanded application of {} (an omitted argument before a default)",
                    sig.name
                ));
            }
            break;
        }
        if pos.next().is_some() {
            return elab_err(format!("too many arguments for {}", sig.name));
        }
        if let Some((n, _)) = named.first() {
            return elab_err(format!("invalid argument name '{n}' for {}", sig.name));
        }
        Ok(out)
    }

    // --- touchesFn ---------------------------------------------------------------------------

    /// **`touchesFn`** over the term at a parser position: `Some(reason)` when it reaches the
    /// level of parser functions (the definition is `opaque`), `None` when it is built from
    /// parser-typed constants, parser arguments and data only. Does not look inside the
    /// constants it meets.
    pub fn touches(&mut self, stx: &Syntax) -> R<Option<String>> {
        if stx.is_ident() {
            return self.touches_app(stx, &[]);
        }
        if is_str_lit(stx).is_some() {
            return Ok(None);
        }
        let kind = kind_of(stx);
        match kind.as_str() {
            "Lean.Parser.Term.paren" => self.touches(stx.get_arg(1)),
            "Lean.Parser.Term.app" => {
                let args = stx.get_arg(1).get_args().to_vec();
                self.touches_app(stx.get_arg(0), &args)
            }
            "«term_>>_»" | "«term_<|>_»" => match self.touches(stx.get_arg(0))? {
                Some(r) => Ok(Some(r)),
                None => self.touches(stx.get_arg(2)),
            },
            "«term_<|_»" => self.touches_applied(stx.get_arg(0), stx.get_arg(2).clone()),
            "«term_|>_»" => self.touches_applied(stx.get_arg(2), stx.get_arg(0).clone()),
            "Lean.Parser.Term.leading_parser" | "Lean.Parser.Term.trailing_parser" => {
                self.touches(stx.get_arg(3))
            }
            "Lean.Parser.Term.structInst" | "Lean.Parser.Term.anonymousCtor" => {
                Ok(Some(BUILDS_PARSER_MK.to_owned()))
            }
            "Lean.Parser.Term.let" => {
                let depth = self.bind_let(stx)?;
                let body = stx.get_arg(stx.get_num_args().saturating_sub(1)).clone();
                let r = self.touches(&body);
                self.bindings.truncate(depth);
                r
            }
            "Lean.Parser.Term.fun" => {
                let (depth, body) = self.bind_fun(stx)?;
                let r = self.touches(&body);
                self.bindings.truncate(depth);
                r
            }
            other => ni(format!("parser term of kind {other}")),
        }
    }

    fn touches_applied(&mut self, f: &Syntax, arg: Syntax) -> R<Option<String>> {
        if f.is_ident() {
            return self.touches_app(f, &[arg]);
        }
        match kind_of(f).as_str() {
            "Lean.Parser.Term.app" => {
                let mut args = f.get_arg(1).get_args().to_vec();
                args.push(arg);
                self.touches_app(f.get_arg(0), &args)
            }
            "Lean.Parser.Term.paren" => self.touches_applied(f.get_arg(1), arg),
            other => ni(format!("applied term of kind {other}")),
        }
    }

    fn touches_app(&mut self, head: &Syntax, args: &[Syntax]) -> R<Option<String>> {
        if !head.is_ident() {
            if args.is_empty() {
                return self.touches(head);
            }
            return ni(format!("application of a {}", kind_of(head)));
        }
        let id = head.get_id().erase_macro_scopes();
        if let Some((depth, bound)) = self.local(&id) {
            return match bound {
                // A parameter or variable (applied or not): `touchesFn` stops at a free
                // variable.
                Bound::Param(_) | Bound::ParamAs(..) | Bound::Var(..) => Ok(None),
                Bound::Let { value, .. } if args.is_empty() => {
                    self.in_let(depth, |s| s.touches(&value))
                }
                Bound::Let { .. } => ni("a let-bound function applied"),
            };
        }
        let sig = self.parser_const(&id, args.is_empty())?;
        let srcs = self.match_args(&sig, args)?;
        for (p, src) in sig.params.iter().zip(srcs.iter()) {
            if p.parser {
                if let ArgSrc::Written(a) = src {
                    if let Some(r) = self.touches(a)? {
                        return Ok(Some(r));
                    }
                }
            } else if mentions_low_level(&p.ty) {
                let is_fvar = matches!(src, ArgSrc::Written(a) if self.is_local_ident(a));
                if !is_fvar {
                    return Ok(Some(format!(
                        "passes a parser-function argument to {}",
                        sig.name
                    )));
                }
            }
        }
        Ok(None)
    }

    fn is_local_ident(&self, a: &Syntax) -> bool {
        a.is_ident() && self.local(&a.get_id().erase_macro_scopes()).is_some()
    }

    // --- the walk ------------------------------------------------------------------------------

    /// **A term at a parser position**, walked.
    pub fn parser(&mut self, stx: &Syntax) -> R<ExprTree> {
        if stx.is_ident() {
            return self.apply_head(stx, &[]);
        }
        if let Some(s) = is_str_lit(stx) {
            // `Coe String Parser`: `symbol s`.
            let sig = self.known(consts::symbol())?;
            return Ok(app_node(&sig, vec![ExprTree::Str { v: s, sym: None }], 1));
        }
        let kind = kind_of(stx);
        match kind.as_str() {
            "Lean.Parser.Term.paren" => self.parser(stx.get_arg(1)),
            "Lean.Parser.Term.app" => {
                let args = stx.get_arg(1).get_args().to_vec();
                self.apply_head(stx.get_arg(0), &args)
            }
            "«term_>>_»" | "«term_<|>_»" => {
                let head = if kind == "«term_>>_»" {
                    consts::andthen()
                } else {
                    consts::orelse()
                };
                let sig = self.known(head)?;
                let a = self.parser(stx.get_arg(0))?;
                let b = self.parser(stx.get_arg(2))?;
                Ok(app_node(&sig, vec![a, b], 2))
            }
            "«term_<|_»" => self.apply_term(stx.get_arg(0), stx.get_arg(2).clone()),
            "«term_|>_»" => self.apply_term(stx.get_arg(2), stx.get_arg(0).clone()),
            "Lean.Parser.Term.leading_parser" => self.leading_parser(stx),
            "Lean.Parser.Term.trailing_parser" => self.trailing_parser(stx),
            "Lean.Parser.Term.let" => {
                let depth = self.bind_let(stx)?;
                let body = stx.get_arg(stx.get_num_args().saturating_sub(1)).clone();
                let r = self.parser(&body);
                self.bindings.truncate(depth);
                r
            }
            "Lean.Parser.Term.fun" => {
                let (depth, body) = self.bind_fun(stx)?;
                let vars: Vec<String> = self.bindings[depth..]
                    .iter()
                    .filter_map(|b| match b {
                        Bound::Var(n, _) => Some(n.to_string()),
                        _ => None,
                    })
                    .collect();
                let r = self.parser(&body);
                self.bindings.truncate(depth);
                Ok(ExprTree::Lam {
                    vars,
                    body: Box::new(r?),
                })
            }
            other => ni(format!("parser term of kind {other}")),
        }
    }

    /// `f x` where `f` is a term (`f <| x`, `x |> f`): the arguments of an application `f` are
    /// extended by `x`.
    fn apply_term(&mut self, f: &Syntax, arg: Syntax) -> R<ExprTree> {
        if f.is_ident() {
            return self.apply_head(f, &[arg]);
        }
        match kind_of(f).as_str() {
            "Lean.Parser.Term.app" => {
                let mut args = f.get_arg(1).get_args().to_vec();
                args.push(arg);
                self.apply_head(f.get_arg(0), &args)
            }
            "Lean.Parser.Term.paren" => self.apply_term(f.get_arg(1), arg),
            other => ni(format!("applied term of kind {other}")),
        }
    }

    /// `head args…`: a local variable or a global parser constant applied.
    fn apply_head(&mut self, head: &Syntax, args: &[Syntax]) -> R<ExprTree> {
        if !head.is_ident() {
            if args.is_empty() {
                return self.parser(head);
            }
            return ni(format!("application of a {}", kind_of(head)));
        }
        let id = head.get_id().erase_macro_scopes();
        if let Some((depth, bound)) = self.local(&id) {
            return match bound {
                Bound::Param(i) | Bound::ParamAs(_, i) => {
                    let p = self.params[i].clone();
                    if !p.parser {
                        // Step S4r: a claimed rejection is a decision too; a `String` local
                        // would type through `Coe String Parser`, so the port does not decide.
                        return ni(format!(
                            "the parameter '{id}' of type `{}` at a parser position",
                            p.ty
                        ));
                    }
                    let leaf = ExprTree::Param {
                        i: u32::try_from(i).unwrap_or(u32::MAX),
                        name: p.name.to_string(),
                    };
                    self.apply_local(leaf, args, Some(&p.shape), &p.ty)
                }
                Bound::Var(name, shape) => {
                    let leaf = ExprTree::Var {
                        name: name.to_string(),
                    };
                    self.apply_local(leaf, args, shape.as_ref(), "")
                }
                Bound::Let { value, .. } if args.is_empty() => {
                    self.in_let(depth, |s| s.parser(&value))
                }
                Bound::Let { .. } => ni("a let-bound function applied"),
            };
        }
        let sig = self.parser_const(&id, args.is_empty())?;
        self.apply(&sig, args)
    }

    /// A parameter or variable of `fun` at a parser position, applied to `args` (step S4r,
    /// [`super::accept`]): its type must be shown to be a parser type after exactly as many
    /// binders as arguments (`shape`, and for arguments the printed type `ty`, whose domains
    /// must all be parser types: the walk writes the arguments of an applied local by their
    /// types, `GD.Walk.walkArgs`, and a data domain is not walked here). A variable of `fun`
    /// without a written type, at a parser position and not applied, takes the position's type
    /// by unification.
    fn apply_local(
        &mut self,
        leaf: ExprTree,
        args: &[Syntax],
        shape: Option<&TypeShape>,
        ty: &str,
    ) -> R<ExprTree> {
        #[cfg(feature = "instrument-faults")]
        let unchecked = crate::command::has_fault(
            self.env,
            crate::command::CommandFault::PdefValueTypeUnchecked,
        );
        #[cfg(not(feature = "instrument-faults"))]
        let unchecked = false;
        if !unchecked {
            match shape {
                None if args.is_empty() => {}
                Some(TypeShape::Parser { arity, .. }) if *arity == args.len() => {}
                _ => {
                    return ni(format!(
                        "a local of type `{ty}` applied to {} arguments at a parser position: not shown to be a parser (step S4r)",
                        args.len()
                    ))
                }
            }
        }
        if args.is_empty() {
            return Ok(leaf);
        }
        if !unchecked {
            let domains = super::accept::arrow_domains(ty)
                .filter(|(d, r)| super::accept::is_parser_type(r) && d.len() == args.len());
            let all_parsers = domains
                .as_ref()
                .is_some_and(|(d, _)| d.iter().all(|x| super::accept::is_parser_type(x)));
            if !all_parsers {
                return ni(format!(
                    "an argument of a local of type `{ty}`: its domain is not shown to be a parser type (step S4r)"
                ));
            }
        }
        let mut out = Vec::new();
        for a in args {
            out.push(self.parser(a)?);
        }
        Ok(ExprTree::Apply {
            func: Box::new(leaf),
            args: out,
        })
    }

    /// **Step S4r** ([`super::accept`]): an argument of the printed type `arg` (`None`: not
    /// known to the evaluator) at a position of the printed type `position` is shown accepted
    /// by Lean's elaborator, else "not implemented" (a named gap, never a claimed rejection).
    fn check_value(&self, position: &str, arg: Option<&str>, what: &str) -> R<()> {
        #[cfg(feature = "instrument-faults")]
        if crate::command::has_fault(
            self.env,
            crate::command::CommandFault::PdefValueTypeUnchecked,
        ) {
            return Ok(());
        }
        match arg {
            Some(a) if super::accept::accepts(position, a) => Ok(()),
            _ => ni(format!(
                "{what} of type `{}` at a position of type `{position}`: not shown accepted by Lean's elaborator (step S4r)",
                arg.unwrap_or("?")
            )),
        }
    }

    /// The printed type of a variable of `fun` (`None` without a written type, or one the
    /// evaluator cannot print).
    fn var_type(shape: Option<&TypeShape>) -> Option<String> {
        match shape {
            Some(TypeShape::Scalar(s)) => Some(super::ty::scalar_name(*s).to_owned()),
            Some(TypeShape::Other(Some(p))) => Some(p.clone()),
            Some(TypeShape::Parser {
                trailing: false,
                arity: 0,
            }) => Some("Lean.Parser.Parser".to_owned()),
            Some(TypeShape::Parser {
                trailing: true,
                arity: 0,
            }) => Some("Lean.Parser.TrailingParser".to_owned()),
            _ => None,
        }
    }

    /// **`elabAppArgs`** for a parser-typed constant, walked: the arguments by position and by
    /// name, the omitted explicit ones from their defaults, then the node.
    pub fn apply(&mut self, sig: &ParserSig, args: &[Syntax]) -> R<ExprTree> {
        let srcs = self.match_args(sig, args)?;
        let mut supplied: Vec<Option<ExprTree>> = Vec::new();
        let mut walked: Vec<ExprTree> = Vec::new();
        for (p, src) in sig.params.iter().zip(srcs.iter()) {
            let arg: Option<ExprTree> = match src {
                ArgSrc::Written(a) => Some(self.arg(sig, p, a)?),
                ArgSrc::Default => match &p.default {
                    Some(ParamDefault::Unwalkable(_) | ParamDefault::Tactic(_)) if p.proof => None,
                    Some(ParamDefault::Value(t)) => Some(instantiate(t, &supplied)?),
                    Some(ParamDefault::Unwalkable(text)) => {
                        return ni(format!(
                            "default of {}.{} outside the walked vocabulary: {text}",
                            sig.name, p.name
                        ))
                    }
                    Some(ParamDefault::Tactic(tac)) => Some(self.run_tactic(sig, p, tac)?),
                    None => None,
                },
            };
            if !p.proof {
                if let Some(t) = &arg {
                    walked.push(t.clone());
                }
            }
            supplied.push(arg);
        }
        Ok(app_node(sig, walked, srcs.len()))
    }

    /// An argument for the parameter `p` of `callee`.
    fn arg(&mut self, callee: &ParserSig, p: &SigParam, a: &Syntax) -> R<ExprTree> {
        if p.parser {
            return self.parser(a);
        }
        if p.proof {
            return ni(format!("explicit proof argument of {}", callee.name));
        }
        self.data(a, &p.ty)
    }

    /// The `autoParam` tactics the evaluator runs: `exact decl_name%` (the name of the
    /// declaration being elaborated).
    fn run_tactic(&mut self, callee: &ParserSig, p: &SigParam, tac: &str) -> R<ExprTree> {
        if tac == DECL_NAME_TACTIC {
            return Ok(ExprTree::Name {
                v: self.decl_name.clone(),
                sym: None,
            });
        }
        ni(format!(
            "autoParam tactic of {}.{}: {tac}",
            callee.name, p.name
        ))
    }

    /// Whether the printed type `ty` is a character mapping type (`GD.Walk.isMappingType`: a
    /// structure whose fields are exactly `toNormal` and `toSpecial`).
    pub(super) fn is_mapping_type(&self, ty: &str) -> bool {
        Name::from_display(ty)
            .ok()
            .is_some_and(|n| self.env.const_info(&n) == Some(ConstInfo::MappingType))
    }

    /// **The value of a mapping definition** (mode N): `body` is an application of a constant
    /// that the crate ports by hand as a mapping constructor
    /// ([`crate::native::script::mapping_constructor`]: Mathlib's `mkMapping`) to two string
    /// literals (parentheses around the whole allowed). `None` when the head is not such a
    /// constant; an error when it is and the arguments are not two string literals (the
    /// constructor would need Lean's evaluator).
    pub(super) fn mapping_value(
        &self,
        body: &Syntax,
    ) -> R<Option<crate::native::script::MkMapping>> {
        let kind = kind_of(body);
        if kind == "Lean.Parser.Term.paren" {
            return self.mapping_value(body.get_arg(1));
        }
        if kind != "Lean.Parser.Term.app" {
            return Ok(None);
        }
        let head = body.get_arg(0);
        if !head.is_ident() {
            return Ok(None);
        }
        let id = head.get_id().erase_macro_scopes();
        if self.local(&id).is_some() {
            return Ok(None);
        }
        // A head that does not resolve to one constant is not a mapping constructor this port
        // knows (its definition, if any, is elaborated as before).
        let Ok(cands) = self.globals(&id) else {
            return Ok(None);
        };
        let [(name, _)] = cands.as_slice() else {
            return Ok(None);
        };
        let Some(construct) = crate::native::script::mapping_constructor(name) else {
            return Ok(None);
        };
        // The hand port is the function of `Mathlib.Util.Superscript` (finding A-F5): in an
        // environment without that module the constant is another function.
        let module = Name::dotted(crate::native::script::MK_MAPPING_MODULE);
        if self.env.has_module(&module) == Some(false) {
            return ni(format!(
                "{name} applied in an environment without {module} (a function of another module)"
            ));
        }
        let args = body.get_arg(1).get_args();
        let lits: Vec<String> = args.iter().filter_map(is_str_lit).collect();
        match (args.len(), lits.as_slice()) {
            (2, [s1, s2]) if lits.len() == 2 => Ok(Some(construct(s1, s2))),
            _ => ni(format!(
                "{name} applied to arguments other than two string literals (Lean's evaluator)"
            )),
        }
    }

    /// An argument at a parameter of a mapping type: the walk writes a `mapping` leaf when the
    /// elaborated argument is a constant (`GD.Walk.litNode`, `isMappingType` of the parameter's
    /// type), an identifier or `.c` in the namespace of the type.
    fn mapping_arg(&mut self, stx: &Syntax, ty: &str) -> R<ExprTree> {
        let kind = kind_of(stx);
        if stx.is_ident() {
            let id = stx.get_id().erase_macro_scopes();
            if self.local(&id).is_some() {
                return ni(format!("a local variable at a mapping parameter ({ty})"));
            }
            let cands = self.globals(&id)?;
            return match cands.as_slice() {
                // Step S4r: the compiler's lookup of the mapping record by name
                // (`CompileError::UnknownMapping`) rejects a constant that is no mapping value;
                // the mapping TYPE of the value is not compared with the position's (no record
                // of it; the open point of README).
                [(n, _)] => Ok(ExprTree::Mapping { name: n.clone() }),
                [] => elab_err(format!("unknown identifier '{id}'")),
                _ => ni(format!(
                    "ambiguous identifier '{id}' at a mapping parameter"
                )),
            };
        }
        match kind.as_str() {
            "Lean.Parser.Term.paren" => self.mapping_arg(stx.get_arg(1), ty),
            "Lean.Parser.Term.dotIdent" => {
                let Ok(ty_name) = Name::from_display(ty) else {
                    return ni(format!("`.c` at type {ty}"));
                };
                let full = ty_name.append(&stx.get_arg(1).get_id().erase_macro_scopes());
                if self.env.contains(&full) {
                    Ok(ExprTree::Mapping { name: full })
                } else {
                    elab_err(format!("unknown constant '{full}'"))
                }
            }
            other => ni(format!("a term of kind {other} at a mapping parameter")),
        }
    }

    /// **A term at a data position** of type `ty` (printed).
    pub fn data(&mut self, stx: &Syntax, ty: &str) -> R<ExprTree> {
        if self.is_mapping_type(ty) {
            return self.mapping_arg(stx, ty);
        }
        if let Some(s) = is_str_lit(stx) {
            self.check_value(ty, Some("String"), "a string literal")?;
            return Ok(ExprTree::Str { v: s, sym: None });
        }
        if let Some(n) = is_nat_lit(stx) {
            // A numeral is `OfNat.ofNat T n`: only `Nat` is shown (step S4r).
            self.check_value(ty, Some("Nat"), "a numeral")?;
            let Some(v) = n.to_u64() else {
                return ni("a numeral beyond 64 bits");
            };
            return Ok(ExprTree::Nat { v, sym: None });
        }
        if stx.is_ident() {
            return self.data_ident(stx.get_id(), ty);
        }
        let kind = kind_of(stx);
        match kind.as_str() {
            "Lean.Parser.Term.quotedName" => self.data(stx.get_arg(0), ty),
            "name" => {
                self.check_value(ty, Some("Lean.Name"), "a name literal")?;
                let text = stx.get_arg(0).get_atom_val();
                match decode_name_lit(text) {
                    Some(v) => Ok(ExprTree::Name { v, sym: None }),
                    None => ni(format!("name literal {text}")),
                }
            }
            "Lean.Parser.Term.doubleQuotedName" => {
                // ``` ``x ```: the resolved constant.
                self.check_value(ty, Some("Lean.Name"), "a name literal")?;
                let id = stx.get_arg(2);
                let found =
                    resolve_global_in(self.env, &self.ns, &id.get_id().erase_macro_scopes());
                match found.as_slice() {
                    [(n, projs)] if projs.is_empty() => Ok(ExprTree::Name {
                        v: n.clone(),
                        sym: None,
                    }),
                    [] => elab_err(format!("unknown constant '{}'", id.get_id())),
                    _ => elab_err(format!("ambiguous identifier '{}'", id.get_id())),
                }
            }
            "Lean.Parser.Term.declName" => {
                self.check_value(ty, Some("Lean.Name"), "`decl_name%`")?;
                Ok(ExprTree::Name {
                    v: self.decl_name.clone(),
                    sym: None,
                })
            }
            "Lean.Parser.Term.paren" => self.data(stx.get_arg(1), ty),
            "Lean.Parser.Term.trueVal" => self.data_const(consts::bool_true(), ty),
            "Lean.Parser.Term.falseVal" => self.data_const(consts::bool_false(), ty),
            "Lean.Parser.Term.dotIdent" => {
                let Ok(ty_name) = Name::from_display(ty) else {
                    return ni(format!("`.c` at type {ty}"));
                };
                let full = ty_name.append(&stx.get_arg(1).get_id().erase_macro_scopes());
                self.data_const(&full, ty)
            }
            "«term[_]»" => {
                self.check_value(ty, Some("List String"), "a list literal")?;
                let mut v = Vec::new();
                for (j, e) in stx.get_arg(1).get_args().iter().enumerate() {
                    if j % 2 == 1 {
                        continue;
                    }
                    match is_str_lit(e) {
                        Some(s) => v.push(s),
                        None => return ni("a list literal with a non-literal element"),
                    }
                }
                Ok(ExprTree::Strs { v, sym: None })
            }
            other => ni(format!("data term of kind {other} (type {ty})")),
        }
    }

    fn data_ident(&mut self, id: &Name, ty: &str) -> R<ExprTree> {
        let id = id.erase_macro_scopes();
        if let Some((depth, bound)) = self.local(&id) {
            return match bound {
                Bound::Param(i) | Bound::ParamAs(_, i) => {
                    // Step S4r (the route S4q measured: `checkPrec w`, `w : W`): the
                    // parameter's written type against the position's.
                    let p = &self.params[i];
                    self.check_value(ty, Some(&p.ty), &format!("the parameter '{id}'"))?;
                    Ok(ExprTree::Param {
                        i: u32::try_from(i).unwrap_or(u32::MAX),
                        name: p.name.to_string(),
                    })
                }
                Bound::Var(name, shape) => {
                    let var_ty = Self::var_type(shape.as_ref());
                    self.check_value(
                        ty,
                        var_ty.as_deref(),
                        &format!("the variable '{id}' of `fun`"),
                    )?;
                    Ok(ExprTree::Var {
                        name: name.to_string(),
                    })
                }
                Bound::Let { value, .. } => self.in_let(depth, |s| s.data(&value, ty)),
            };
        }
        let cands = self.globals(&id)?;
        self.single_candidate(&id, &cands)?;
        // The constructors of `Bool` (`closedScalar` of the constant: its value, `sym` itself).
        for (n, _) in &cands {
            if n == consts::bool_true() || n == consts::bool_false() {
                return self.data_const(n, ty);
            }
        }
        let known: Vec<&(Name, Option<ConstInfo>)> = cands
            .iter()
            .filter(|(_, i)| {
                matches!(
                    i,
                    Some(ConstInfo::Scalar(_) | ConstInfo::Mapping | ConstInfo::NatBeyondU64)
                )
            })
            .collect();
        match known.as_slice() {
            [(n, _)] => self.data_const(n, ty),
            [] if cands.is_empty() => elab_err(format!("unknown identifier '{id}'")),
            [] => ni(format!(
                "data identifier '{id}' ({}) without a known value",
                cands
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => ni(format!("ambiguous data identifier '{id}'")),
        }
    }

    /// The value of the constant `n` at a data position of type `ty`: its leaf, whose type
    /// must be the position's (step S4r).
    fn data_const(&mut self, n: &Name, ty: &str) -> R<ExprTree> {
        let leaf = self.const_leaf(n)?;
        let leaf_ty = super::accept::leaf_type(&leaf);
        self.check_value(ty, leaf_ty, &format!("the constant {n}"))?;
        Ok(leaf)
    }

    fn const_leaf(&mut self, n: &Name) -> R<ExprTree> {
        if n == consts::bool_true() || n == consts::bool_false() {
            return Ok(ExprTree::Bool {
                v: n == consts::bool_true(),
                sym: Some(n.clone()),
            });
        }
        match self.env.const_info(n) {
            Some(ConstInfo::Scalar(leaf)) => Ok(leaf),
            Some(ConstInfo::Mapping) => Ok(ExprTree::Mapping { name: n.clone() }),
            Some(ConstInfo::NatBeyondU64) => ni(format!(
                "the value of {n} does not fit in 64 bits (a `nat` leaf holds a u64)"
            )),
            Some(ConstInfo::Foreign) => ni(format!(
                "reference to an in-file constant of another task ({n})"
            )),
            _ => ni(format!("constant {n} without a known value")),
        }
    }

    /// `leading_parser`: `elabParserMacroAux` (`Lean/Elab/BuiltinNotation.lean`, lines 166-185).
    fn leading_parser(&mut self, stx: &Syntax) -> R<ExprTree> {
        let prec = match stx.get_arg(1).get_args() {
            [_, p] => self.data(p, "Nat")?,
            _ => ExprTree::Nat { v: 1024, sym: None },
        };
        let anonymous = match stx.get_arg(2).get_args() {
            [w] => w
                .get_arg(3)
                .is_of_kind(&Name::dotted("Lean.Parser.Term.trueVal")),
            _ => true,
        };
        let body = self.parser(stx.get_arg(3))?;
        // `extractMacroScopes declName` must end in a string.
        let view = self.decl_name.extract_macro_scopes();
        let Some(s) = view.name.last_str().map(str::to_owned) else {
            return elab_err("invalid `leading_parser` macro, unexpected declaration name");
        };
        let kind = ExprTree::Name {
            v: self.decl_name.clone(),
            sym: None,
        };
        let leading_node = self.known(consts::leading_node())?;
        let node = app_node(&leading_node, vec![kind.clone(), prec, body], 3);
        #[allow(unused_mut)]
        let mut p = self.with_antiquot(s, &kind, anonymous, node.clone())?;
        #[cfg(feature = "instrument-faults")]
        if self.drop_antiquot {
            p = node;
        }
        if self.lctx_empty()? {
            let with_cache = self.known(consts::with_cache())?;
            return Ok(app_node(&with_cache, vec![kind, p], 2));
        }
        Ok(p)
    }

    /// `withAntiquot (mkAntiquot s kind anonymous) node` of `leading_parser`, the omitted
    /// parameters of `mkAntiquot` from their defaults.
    fn with_antiquot(
        &self,
        s: String,
        kind: &ExprTree,
        anonymous: bool,
        node: ExprTree,
    ) -> R<ExprTree> {
        let mk_antiquot = self.known(consts::mk_antiquot())?;
        let b = if anonymous {
            consts::bool_true()
        } else {
            consts::bool_false()
        };
        let mut supplied = vec![
            Some(ExprTree::Str { v: s, sym: None }),
            Some(kind.clone()),
            Some(ExprTree::Bool {
                v: anonymous,
                sym: Some(b.clone()),
            }),
        ];
        for p in mk_antiquot.params.iter().skip(supplied.len()) {
            match &p.default {
                Some(ParamDefault::Value(t)) => {
                    let v = instantiate(t, &supplied)?;
                    supplied.push(Some(v));
                }
                _ => return ni("a parameter of mkAntiquot without a default"),
            }
        }
        let given = supplied.len();
        let antiquot = app_node(
            &mk_antiquot,
            supplied.into_iter().flatten().collect(),
            given,
        );
        let with_antiquot = self.known(consts::with_antiquot())?;
        Ok(app_node(&with_antiquot, vec![antiquot, node], 2))
    }

    /// `trailing_parser`: `elabTParserMacroAux` (`Lean/Elab/BuiltinNotation.lean`, lines
    /// 187-197).
    fn trailing_parser(&mut self, stx: &Syntax) -> R<ExprTree> {
        let prec = match stx.get_arg(1).get_args() {
            [_, p] => self.data(p, "Nat")?,
            _ => ExprTree::Nat { v: 1024, sym: None },
        };
        let lhs_prec = match stx.get_arg(2).get_args() {
            [_, p] => self.data(p, "Nat")?,
            _ => ExprTree::Nat { v: 0, sym: None },
        };
        let body = self.parser(stx.get_arg(3))?;
        let kind = ExprTree::Name {
            v: self.decl_name.clone(),
            sym: None,
        };
        let sig = self.known(consts::trailing_node())?;
        Ok(app_node(&sig, vec![kind, prec, lhs_prec, body], 4))
    }

    /// Binds `let x := v` (ζ: `v` where `x` is used); returns the depth to truncate to.
    fn bind_let(&mut self, stx: &Syntax) -> R<usize> {
        let decl = stx.get_arg(2);
        let id_decl = decl.get_arg(0);
        if kind_of(id_decl) != "Lean.Parser.Term.letIdDecl" {
            return ni(format!("let declaration of kind {}", kind_of(id_decl)));
        }
        if id_decl.get_arg(1).get_num_args() > 0 {
            return ni("let with binders");
        }
        let id = id_decl.get_arg(0);
        let ident = if id.is_ident() { id } else { id.get_arg(0) };
        if !ident.is_ident() {
            return ni("let with a pattern");
        }
        let value = id_decl.get_arg(4).clone();
        let depth = self.bindings.len();
        self.bindings.push(Bound::Let {
            name: ident.get_id().erase_macro_scopes(),
            value,
        });
        Ok(depth)
    }

    /// Binds the variables of `fun b₁ … bₙ => e` (every binder form of `expandFunBinders`,
    /// [`super::funbind`]); returns the depth to truncate to and the body.
    fn bind_fun(&mut self, stx: &Syntax) -> R<(usize, Syntax)> {
        let basic = stx.get_arg(1);
        if kind_of(basic) != "Lean.Parser.Term.basicFun" {
            return ni("fun with match alternatives");
        }
        self.bind_fun_binders(basic)
    }
}

/// The node kind and precedences at the top of a walked parser (`GD.Walk.topNode`, the
/// dump's convention for the `kind`, `prec` and `lhs_prec` fields of a registered parser):
/// through `withCache` and `withAntiquot` (their second argument) to `leadingNode k prec`,
/// `trailingNode k prec lhsPrec`, `node k`, `nodeWithAntiquot _ k`.
pub fn top_node(tree: &ExprTree) -> Option<(Name, Option<u64>, Option<u64>)> {
    let (name, args) = match tree {
        ExprTree::Prim { name, args, .. }
        | ExprTree::Call { name, args, .. }
        | ExprTree::Opaque { name, args, .. } => (name.to_string(), args),
        _ => return None,
    };
    let nat = |i: usize| match args.get(i) {
        Some(ExprTree::Nat { v, .. }) => Some(*v),
        _ => None,
    };
    let kind = |i: usize| match args.get(i) {
        Some(ExprTree::Name { v, .. }) => Some(v.clone()),
        _ => None,
    };
    match name.as_str() {
        "Lean.Parser.withCache" | "Lean.Parser.withAntiquot" => args.get(1).and_then(top_node),
        "Lean.Parser.leadingNode" => kind(0).map(|k| (k, nat(1), None)),
        "Lean.Parser.trailingNode" => kind(0).map(|k| (k, nat(1), nat(2))),
        "Lean.Parser.node" => kind(0).map(|k| (k, None, None)),
        "Lean.Parser.nodeWithAntiquot" => kind(1).map(|k| (k, None, None)),
        _ => None,
    }
}

/// The constants a walked expression mentions (`St.deps` of the walk: the primitives noted and
/// the definitions enqueued), sorted as the dump sorts them (by their text).
pub fn tree_deps(tree: &ExprTree) -> Vec<Name> {
    let mut out: Vec<Name> = Vec::new();
    visit_expr(tree, &mut |t| match t {
        ExprTree::Prim { name, .. }
        | ExprTree::Call { name, .. }
        | ExprTree::Ref { name }
        | ExprTree::Opaque { name, .. }
            if !out.contains(name) =>
        {
            out.push(name.clone());
        }
        _ => {}
    });
    out.sort_by_key(Name::to_string);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_level_types_are_found_by_whole_name() {
        assert!(mentions_low_level("Lean.Parser.ParserFn"));
        assert!(mentions_low_level("optParam Lean.Parser.ParserFn x"));
        assert!(!mentions_low_level("Lean.Parser.ParserFnX"));
        assert!(!mentions_low_level("Lean.Parser.Parser"));
    }

    #[test]
    fn a_closed_default_becomes_its_value() {
        let default = ExprTree::StrList {
            args: vec![ExprTree::StrAppend {
                args: vec![
                    ExprTree::Str {
                        v: "'".into(),
                        sym: None,
                    },
                    ExprTree::Param {
                        i: 0,
                        name: "sym".into(),
                    },
                    ExprTree::Str {
                        v: "'".into(),
                        sym: None,
                    },
                ],
            }],
        };
        let arg = ExprTree::Str {
            v: "{".into(),
            sym: None,
        };
        let got = instantiate(&default, &[Some(arg)]).expect("instantiates");
        assert_eq!(
            got,
            ExprTree::Strs {
                v: vec!["'{'".into()],
                sym: None
            }
        );
        // A default that is a parameter is the argument itself.
        let sym_arg = ExprTree::Bool {
            v: true,
            sym: Some(Name::dotted("Bool.true")),
        };
        let p = ExprTree::Param {
            i: 0,
            name: "x".into(),
        };
        assert_eq!(
            instantiate(&p, &[Some(sym_arg.clone())]).expect("instantiates"),
            sym_arg
        );
    }

    #[test]
    fn the_top_node_goes_through_the_wrappers() {
        let k = Name::dotted("A.b");
        let node = ExprTree::Call {
            name: Name::dotted("Lean.Parser.leadingNode"),
            args: vec![
                ExprTree::Name {
                    v: k.clone(),
                    sym: None,
                },
                ExprTree::Nat {
                    v: 1022,
                    sym: Some(Name::dotted("Lean.Parser.leadPrec")),
                },
            ],
            partial: false,
            arity: None,
        };
        let wrapped = ExprTree::Prim {
            name: Name::dotted("Lean.Parser.withCache"),
            args: vec![
                ExprTree::Name {
                    v: k.clone(),
                    sym: None,
                },
                node,
            ],
            partial: false,
            arity: None,
        };
        assert_eq!(top_node(&wrapped), Some((k, Some(1022), None)));
    }
}
