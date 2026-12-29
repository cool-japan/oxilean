//! **`initialize register_parser_alias …`** (task 4.5, C-u): a parser alias for the importers
//! of the module.
//!
//! The macro (`Lean/Parser/Extra.lean`, lines 329-339)
//!
//! ```text
//! register_parser_alias $[(kind := $kind?)]? $(aliasName?)? $declName $(info?)?
//! ```
//!
//! resolves `declName` (`Macro.resolveGlobalName`: exactly one constant, no field access, else
//! "expected non-overloaded constant name"; the name WITH the macro scopes of a template that
//! wrote it, and not the constants recorded with it, so only a constant the same template declared
//! is found: step S4w, part B, entry S4w-80, real Lean `p11_template_forms`) and expands to `Parser.registerAlias aliasName
//! ``declName declName info (kind? := some kind)`: the alias is the string given
//! (`Name.mkSimple`) or the identifier as written; the value is `declName` elaborated as a
//! `ParserAliasValue` (the coercions from `Parser`, `Parser → Parser`, `Parser → Parser →
//! Parser`: arity 0, 1, 2; the omitted trailing defaults filled in); `kind?` the resolved
//! constant unless `(kind := …)` gives one; `info` `{}` unless given (`stackSz? := some 1`,
//! `autoGroupArgs := true`).
//!
//! `Parser.registerAlias` (`Lean/Parser/Extension.lean`, line 241) adds to `IO.Ref`s that
//! `registerAliasCore` only lets an initializer change: the `initialize` runs in every module
//! that imports this one, **never in the declaring file**. The handler therefore reports the
//! registration as a module effect ([`super::super::outcome::AliasRegistration`],
//! `in_force_here: false`) and changes nothing the rest of the file parses with. Mode N
//! (phase 5) applies the aliases of a module's imports when it loads them: the shipped grammar
//! holds them for Mathlib's modules (`alias` records); for a module parsed from source, its
//! effect's aliases enter the alias table of the modules that import it.

use super::super::env::CommandEnv;
use super::super::outcome::{
    elab_error, not_implemented, AliasRegistration, CommandEffect, HandlerResult, Outcome,
    ParamDefault,
};
use super::elab::{resolve_global_in, Elab};
use super::sig::ConstInfo;
use crate::grammar::ExprTree;
use crate::name::Name;
use crate::syntax::lit::is_str_lit;
use crate::syntax::Syntax;
use std::sync::OnceLock;

struct Kinds {
    register_parser_alias: Name,
    do_seq_indent: Name,
    do_seq_bracketed: Name,
    do_seq_item: Name,
    do_expr: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        // The kind of the core syntax `register_parser_alias` (`Lean/Parser/Extra.lean`, line
        // 329; `mkNameFromParserSyntax`).
        register_parser_alias: Name::from_display(
            "Lean.«termRegister_parser_alias(Kind:=_)______»",
        )
        .unwrap_or_else(|_| Name::anonymous()),
        do_seq_indent: Name::dotted("Lean.Parser.Term.doSeqIndent"),
        do_seq_bracketed: Name::dotted("Lean.Parser.Term.doSeqBracketed"),
        do_seq_item: Name::dotted("Lean.Parser.Term.doSeqItem"),
        do_expr: Name::dotted("Lean.Parser.Term.doExpr"),
    })
}

/// Whether a tree holds a `register_parser_alias` term anywhere.
fn mentions_alias(stx: &Syntax) -> bool {
    stx.is_of_kind(&kinds().register_parser_alias) || stx.get_args().iter().any(mentions_alias)
}

/// The items of a `doSeq`.
fn do_items(seq: &Syntax) -> Option<&[Syntax]> {
    let k = kinds();
    if seq.is_of_kind(&k.do_seq_indent) {
        Some(seq.get_arg(0).get_args())
    } else if seq.is_of_kind(&k.do_seq_bracketed) {
        Some(seq.get_arg(1).get_args())
    } else {
        None
    }
}

/// **The handler of `initialize`**: the `register_parser_alias` items of its `do` block.
pub fn elab_initialize(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match initialize(env, stx) {
        Ok(o) => o,
        Err(e) => e.into_outcome(),
    }
}

fn initialize(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Outcome> {
    let k = kinds();
    if !mentions_alias(stx) {
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    }
    if stx.get_arg(1).get_arg(0).get_atom_val() != "initialize" {
        return not_implemented("`register_parser_alias` in `builtin_initialize`");
    }
    let Some(items) = do_items(stx.get_arg(3)) else {
        return not_implemented("`register_parser_alias` in a `do` block of another form");
    };
    let mut aliases = Vec::new();
    for item in items {
        if !item.is_of_kind(&k.do_seq_item) {
            continue;
        }
        let e = item.get_arg(0);
        let term = if e.is_of_kind(&k.do_expr) {
            Some(e.get_arg(0))
        } else {
            None
        };
        match term {
            Some(t) if t.is_of_kind(&k.register_parser_alias) => {
                aliases.push(register_parser_alias(env, t)?);
            }
            _ if mentions_alias(e) => {
                return not_implemented("`register_parser_alias` nested in another `do` item")
            }
            _ => {}
        }
    }
    Ok(Outcome::NoParserEffect(CommandEffect {
        aliases,
        ..CommandEffect::default()
    }))
}

/// One `register_parser_alias $[(kind := k)]? $[str]? ident $[info]?`.
fn register_parser_alias(env: &dyn CommandEnv, t: &Syntax) -> HandlerResult<AliasRegistration> {
    let decl_id = t.get_arg(3);
    if !decl_id.is_ident() {
        return elab_error("expected non-overloaded constant name");
    }
    let id = decl_id.get_id();
    let found = resolve_global_in(env, env.curr_namespace(), id);
    let full = match found.as_slice() {
        [(n, projs)] if projs.is_empty() => n.clone(),
        _ => return elab_error("expected non-overloaded constant name"),
    };
    if !t.get_arg(4).is_none() {
        return not_implemented("`register_parser_alias` with an alias info");
    }
    let alias = match t.get_arg(2).get_args().first() {
        Some(s) => match is_str_lit(s) {
            Some(text) => Name::mk_simple(&text),
            None => return elab_error("expected a string literal"),
        },
        None => id.clone(),
    };
    let sig = match env.const_info(&full) {
        Some(ConstInfo::Parser(sig)) => sig,
        Some(ConstInfo::Foreign) => {
            return not_implemented(format!(
                "reference to an in-file constant of another task ({full})"
            ))
        }
        _ => {
            return not_implemented(format!(
                "the alias value {full} is not a parser constant with a known signature"
            ))
        }
    };
    if sig
        .params
        .iter()
        .any(|p| matches!(p.default, Some(ParamDefault::Tactic(_))))
    {
        return not_implemented("an alias value with an `autoParam` (run in the initializer)");
    }
    let mut elab = Elab::new(
        env,
        env.curr_namespace().clone(),
        Name::anonymous(),
        Vec::new(),
    );
    let kind = match t.get_arg(1).get_args().first() {
        // group("(" &"kind" " := " term ") ")
        Some(g) => match elab.data(g.get_arg(3), "Lean.SyntaxNodeKind")? {
            ExprTree::Name { v, .. } => v,
            _ => return not_implemented("a `(kind := …)` that is not a name"),
        },
        None => full.clone(),
    };
    let value = elab.apply(&sig, &[])?;
    // The coercion to `ParserAliasValue`: `elabAppArgs` without arguments fills the leading
    // parameters that have defaults; the parameters still to be given must all be parsers.
    let given = sig
        .params
        .iter()
        .take_while(|p| p.default.is_some())
        .count();
    let remaining = sig.params.len() - given;
    let rest_are_parsers = sig.params[given..].iter().all(|p| p.parser);
    if sig.trailing || remaining > 2 || !rest_are_parsers {
        return elab_error(format!(
            "type mismatch: {full} is not a `Parser`, `Parser → Parser` or `Parser → Parser → Parser`"
        ));
    }
    Ok(AliasRegistration {
        alias,
        decl: full,
        kind,
        value,
        arity: u8::try_from(remaining).unwrap_or(u8::MAX),
        stack_size: Some(1),
        auto_group_args: true,
        in_force_here: fault_in_force_here(env),
    })
}

#[cfg(feature = "instrument-faults")]
fn fault_in_force_here(env: &dyn CommandEnv) -> bool {
    super::super::has_fault(env, super::super::CommandFault::AliasInDeclaringFile)
}

#[cfg(not(feature = "instrument-faults"))]
fn fault_in_force_here(_env: &dyn CommandEnv) -> bool {
    false
}
