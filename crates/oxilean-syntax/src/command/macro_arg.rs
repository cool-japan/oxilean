//! **`Lean.Elab.Command.expandMacroArg`** (`Lean/Elab/MacroArgUtil.lean`, lines 19-80): an
//! argument of `macro`, `elab` or `binder_predicate` to the item of the `syntax` command the
//! command stands for.
//!
//! Lean returns the item and a pattern element (for the `macro_rules` / `elab_rules` the command
//! also emits). The pattern has no parser effect and is not built; what of its construction
//! decides the outcome is ported: `mkAntiquotNode` throws `unknown parser
//! declaration/category/alias` for a bound identifier that names nothing and `ambiguous parser`
//! through `elabParserName?` (`Lean/Elab/Syntax.lean`, line 90), and those errors stop the
//! command before anything is registered.
//!
//! The quotation patterns of `mkSyntaxAndPat` are matched the way Lean's compiled syntax
//! patterns match (`Lean/Elab/Quotation.lean`, `getHeadInfo`): a node pattern checks the node
//! kind only, a null node also its number of children (`Syntax.matchesNull`), an identifier its
//! name without macro scopes (`Syntax.matchesIdent`). So `optional($stx)` matches only an
//! `optional(…)` with one item; with two items the argument falls through to the last case and
//! is grouped (checked against Lean: `tests/fixtures/command/macro_cases.lean`, cases `m04`,
//! `m07`, `m25`, `m29`).
//!
//! The pattern gives its variable a TYPE, which decides whether the right-hand side elaborates:
//! `variable_type` (step S4w, part B, entry S4w-90).

use super::env::CommandEnv;
use super::macro_expand::expand_macros;
use super::macro_types::VarType;
use super::outcome::{elab_error, ElabMessage, HandlerResult};
use super::quote::stx_unary;
use super::stx_macros::stx_kinds;
use crate::name::Name;
use crate::parser::ParserResolution;
use crate::syntax::lit::is_str_lit;
use crate::syntax::{kinds, Syntax};

/// `| `(stx| $id:ident$[:$_]?)`: a category or parser name item.
fn is_cat_item(stx: &Syntax) -> bool {
    stx.is_of_kind(&stx_kinds().cat)
}

/// `alias($stx)` with one item: `Lean.Parser.Syntax.unary` whose identifier is `alias` (macro
/// scopes erased) and whose `many1` holds exactly one item; that item.
fn unary_single<'s>(stx: &'s Syntax, alias: &str) -> Option<&'s Syntax> {
    if !stx.is_of_kind(&stx_kinds().unary) {
        return None;
    }
    let id = stx.get_arg(0);
    if !(id.is_ident() && id.get_id().erase_macro_scopes() == Name::mk_simple(alias)) {
        return None;
    }
    let items = stx.get_arg(2);
    if items.matches_null(1) {
        Some(items.get_arg(0))
    } else {
        None
    }
}

/// `sepBy($stx, $sep:str $[, $stxsep]? $[, allowTrailingSep]?)` (and `sepBy1`): the node of the
/// kind with one item in its first `many1`, and in the optional separator parser, when present,
/// one item too.
fn sep_by_single(stx: &Syntax) -> Option<&Syntax> {
    let k = stx_kinds();
    if !(stx.is_of_kind(&k.sep_by) || stx.is_of_kind(&k.sep_by1)) {
        return None;
    }
    if !stx.get_arg(1).matches_null(1) {
        return None;
    }
    let psep = stx.get_arg(4);
    if !(psep.matches_null(0) || (psep.matches_null(2) && psep.get_arg(1).matches_null(1))) {
        return None;
    }
    Some(stx.get_arg(1).get_arg(0))
}

/// `interpolatedStr(term)`: the unary `interpolatedStr` around the category item `term` without
/// a precedence.
fn is_interpolated_str_term(stx: &Syntax) -> bool {
    unary_single(stx, "interpolatedStr").is_some_and(|inner| {
        is_cat_item(inner)
            && inner.get_arg(0).is_ident()
            && inner.get_arg(0).get_id().erase_macro_scopes() == Name::mk_simple("term")
            && inner.get_arg(1).matches_null(0)
    })
}

/// `elabParserName?` (`Lean/Elab/Syntax.lean`, line 90), the part that decides between a
/// resolution, none and an error: `ambiguous parser` for two or more resolutions, and the
/// module system's check of a category, `must be imported publicly`
/// ([`super::env::check_category_public`]), and of a parser, `must be marked or imported as
/// meta` (`getIRPhases`, [`super::env::check_parser_meta`]).
fn elab_parser_name(env: &dyn CommandEnv, id: &Syntax) -> HandlerResult<Option<ParserResolution>> {
    let mut found = env.resolve_parser_name(id);
    match found.len() {
        0 => Ok(None),
        1 => {
            match found.first() {
                Some(ParserResolution::Category(cat)) => {
                    super::env::check_category_public(env, cat)?;
                }
                Some(ParserResolution::Parser { decl_name, .. }) => {
                    super::env::check_parser_meta(env, decl_name)?;
                }
                _ => {}
            }
            Ok(found.pop())
        }
        _ => elab_error(format!("ambiguous parser {}", id.get_id())),
    }
}

/// The `pi` of an argument `v:(p1 … pn)` where all but that one produce no node: its
/// antiquotation is the argument's.
fn only_item<'s>(env: &dyn CommandEnv, stx: &'s Syntax) -> Option<&'s Syntax> {
    if !stx.is_of_kind(&stx_kinds().paren) {
        return None;
    }
    let nullary = |item: &Syntax| {
        // `$id:ident$[:$_]?` and `$id:ident($_)`.
        let names_alias = is_cat_item(item)
            || (item.is_of_kind(&stx_kinds().unary) && item.get_arg(2).matches_null(1));
        // `Parser.getParserAliasInfo id.getId`: the default `{}` has `stackSz? := some 1`.
        names_alias
            && env
                .alias_info(item.get_arg(0).get_id())
                .is_some_and(|info| info.stack_sz == Some(0))
    };
    let mut others = stx.get_arg(1).get_args().iter().filter(|i| !nullary(i));
    others.next().filter(|_| others.next().is_none())
}

/// The throwing part of `mkAntiquotNode stx term` (lines 51-80).
fn mk_antiquot_node(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<()> {
    if is_cat_item(stx) {
        let id = stx.get_arg(0);
        return match elab_parser_name(env, id)? {
            Some(_) => Ok(()),
            None => elab_error(ElabMessage::unknown_parser(id, id.get_id())),
        };
    }
    if let Some(one) = only_item(env, stx) {
        return mk_antiquot_node(env, one);
    }
    Ok(())
}

/// `mkSyntaxAndPat id? id stx` (lines 26-48), the item half.
fn mk_syntax_and_pat(env: &dyn CommandEnv, named: bool, stx: &Syntax) -> HandlerResult<Syntax> {
    let k = stx_kinds();
    // `$s:str` and `&$s:str`: the item as it is.
    if stx.is_of_kind(&k.atom) || stx.is_of_kind(&k.non_reserved) {
        return Ok(stx.clone());
    }
    // `optional($stx)`, `many($stx)`, `many1($stx)`: `mkSplicePat` over `mkAntiquotNode stx`.
    for alias in ["optional", "many", "many1"] {
        if let Some(inner) = unary_single(stx, alias) {
            mk_antiquot_node(env, inner)?;
            return Ok(stx.clone());
        }
    }
    if let Some(inner) = sep_by_single(stx) {
        mk_antiquot_node(env, inner)?;
        return Ok(stx.clone());
    }
    // `interpolatedStr(term)`: one node kind for all of them, no check.
    if is_interpolated_str_term(stx) {
        return Ok(stx.clone());
    }
    // `withPosition($stx)`: the inner item made, then wrapped again.
    if let Some(inner) = unary_single(stx, "withPosition") {
        let inner = mk_syntax_and_pat(env, named, inner)?;
        return Ok(stx_unary("withPosition", inner));
    }
    mk_antiquot_node(env, stx)?;
    if named {
        // "if there is a binding, we assume the user knows what they are doing".
        Ok(stx.clone())
    } else {
        // "otherwise `group` the syntax to enforce arity 1, e.g. for `noWs`".
        Ok(stx_unary("group", stx.clone()))
    }
}

/// **`expandMacroArg`**: the macros of the argument expanded, then `$id:ident:$stx` (named) or
/// `$stx:stx`, then the item of `mkSyntaxAndPat`.
pub fn expand_macro_arg(env: &dyn CommandEnv, arg: &Syntax) -> HandlerResult<Syntax> {
    #[cfg(feature = "instrument-faults")]
    let arg = if super::has_fault(env, super::CommandFault::SkipMacroArgExpansion) {
        arg.clone()
    } else {
        expand_macros(arg)?
    };
    #[cfg(not(feature = "instrument-faults"))]
    let arg = expand_macros(arg)?;
    // `macroArg := optional (atomic (ident >> checkNoWsBefore >> ":")) >> syntaxParser argPrec`.
    let binder = arg.get_arg(0);
    let named = if binder.matches_null(2) && binder.get_arg(0).is_ident() {
        true
    } else if binder.matches_null(0) {
        false
    } else {
        return elab_error("unsupported syntax (macro argument)");
    };
    mk_syntax_and_pat(env, named, arg.get_arg(1))
}

/// The kind `mkAntiquotNode stx term` gives the antiquotation (lines 51-80), `None` where it throws.
fn antiquot_node_kind(env: &dyn CommandEnv, stx: &Syntax) -> Option<Name> {
    if is_cat_item(stx) {
        let id = stx.get_arg(0);
        return Some(match elab_parser_name(env, id).ok()?? {
            ParserResolution::Parser { decl_name, .. } => {
                let is = |n: &str| decl_name == Name::dotted(n);
                if is("Lean.Parser.ident") || is("Lean.Parser.Term.ident") {
                    kinds::ident().clone()
                } else if is("Lean.Parser.strLit") {
                    kinds::str_lit().clone()
                } else {
                    // "assume kind == decl name".
                    decl_name
                }
            }
            ParserResolution::Category(cat) => cat,
            ParserResolution::Alias(_) => {
                let info = env.alias_info(&id.get_id().erase_macro_scopes());
                info.and_then(|i| i.kind).unwrap_or_else(Name::anonymous)
            }
        });
    }
    match only_item(env, stx) {
        Some(one) => antiquot_node_kind(env, one),
        None => Some(Name::anonymous()),
    }
}

/// **The type of the variable the argument `arg` binds** in the `macro_rules` a `macro` writes: the
/// pattern half of `mkSyntaxAndPat` (lines 26-50) and the type `getHeadInfo` gives a variable of
/// that pattern (`Lean/Elab/Quotation.lean`, lines 353-406). `None` where Lean throws.
pub(crate) fn variable_type(env: &dyn CommandEnv, arg: &Syntax) -> Option<VarType> {
    let arg = expand_macros(arg).ok()?;
    let k = stx_kinds();
    let mut stx = arg.get_arg(1);
    // `withPosition($stx)`: the variable is the inner item's.
    while let Some(inner) = unary_single(stx, "withPosition") {
        stx = inner;
    }
    if stx.is_of_kind(&k.atom) || stx.is_of_kind(&k.non_reserved) {
        return Some(VarType::Token);
    }
    if let Some(inner) = unary_single(stx, "optional") {
        return antiquot_node_kind(env, inner).map(VarType::Optional);
    }
    if let Some(inner) = unary_single(stx, "many").or_else(|| unary_single(stx, "many1")) {
        return antiquot_node_kind(env, inner).map(VarType::Many);
    }
    if let Some(inner) = sep_by_single(stx) {
        return Some(VarType::SepBy {
            kind: antiquot_node_kind(env, inner)?,
            sep: is_str_lit(stx.get_arg(3))?,
            trailing: !stx.get_arg(5).matches_null(0),
        });
    }
    if is_interpolated_str_term(stx) {
        return Some(VarType::One(kinds::interpolated_str().clone()));
    }
    antiquot_node_kind(env, stx).map(VarType::One)
}
