//! **`macro`, `elab`, `binder_predicate`, `macro_rules`, `elab_rules`** (task 4.2, C-f and C-h).
//!
//! * `elabMacro` (`Lean/Elab/Macro.lean`, lines 18-47), `elabElab` (`Lean/Elab/ElabRules.lean`,
//!   lines 82-95) and `elabBinderPred` (`Lean/Elab/BinderPredicates.lean`, lines 16-31): the
//!   priority is evaluated, every argument goes through [`expand_macro_arg`], and the `syntax`
//!   command of the quotation is elaborated by [`elab_syntax`]; what follows in Lean (the
//!   `macro_rules` / `elab_rules` of the pattern, which may fail afterwards, e.g. `elab_rules` on
//!   a category it does not support) registers no parser and cannot undo the registration.
//! * `elabMacroRules` (`Lean/Elab/MacroRules.lean`, line 46) and `elabElabRules`
//!   (`Lean/Elab/ElabRules.lean`, line 72): they declare an auxiliary definition with a `macro`
//!   or elaborator attribute; no parser, token or category changes ([`Outcome::NoParserEffect`]).
//!   The auxiliary constants (`_aux_…`) are not modelled.

use super::env::CommandEnv;
use super::macro_arg::expand_macro_arg;
use super::notation;
use super::outcome::{elab_error, CommandEffect, HandlerResult, Outcome};
use super::prec::eval_opt_prio;
use super::quote::{ident, named_prio_num, null, syntax_command, SyntaxCommandParts};
use super::stx_macros::stx_kinds;
use super::syntax_cmd::elab_syntax;
use crate::name::Name;
use crate::parser::Prio;
use crate::syntax::{Syntax, SyntaxIdent};
use std::sync::OnceLock;

struct Kinds {
    macro_: Name,
    elab: Name,
    binder_predicate: Name,
    macro_rules: Name,
    elab_rules: Name,
    macro_tail: Name,
    elab_tail: Name,
    attr_kind: Name,
}

fn cmd_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        macro_: Name::dotted("Lean.Parser.Command.macro"),
        elab: Name::dotted("Lean.Parser.Command.elab"),
        binder_predicate: Name::dotted("Lean.Parser.Command.binderPredicate"),
        macro_rules: Name::dotted("Lean.Parser.Command.macro_rules"),
        elab_rules: Name::dotted("Lean.Parser.Command.elab_rules"),
        macro_tail: Name::dotted("Lean.Parser.Command.macroTail"),
        elab_tail: Name::dotted("Lean.Parser.Command.elabTail"),
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
    })
}

/// The node kind of `macro`.
pub fn macro_kind() -> &'static Name {
    &cmd_kinds().macro_
}

/// The node kind of `elab`.
pub fn elab_kind() -> &'static Name {
    &cmd_kinds().elab
}

/// The node kind of `binder_predicate`.
pub fn binder_predicate_kind() -> &'static Name {
    &cmd_kinds().binder_predicate
}

/// The node kind of `macro_rules`.
pub fn macro_rules_kind() -> &'static Name {
    &cmd_kinds().macro_rules
}

/// The node kind of `elab_rules`.
pub fn elab_rules_kind() -> &'static Name {
    &cmd_kinds().elab_rules
}

/// `evalOptPrio prio?` of `$[(priority := $prio?)]?` (`optNamedPrio`; `namedPrio`'s priority is
/// its argument 3).
pub fn eval_opt_named_prio(opt: &Syntax) -> HandlerResult<Prio> {
    let prio = opt.get_args().first().map(|n| n.get_arg(3));
    eval_opt_prio(prio)
}

/// The arguments of `macroArg*` turned into items.
fn items_of(env: &dyn CommandEnv, args: &Syntax) -> HandlerResult<Vec<Syntax>> {
    args.get_args()
        .iter()
        .map(|a| expand_macro_arg(env, a))
        .collect()
}

/// `$[doc]? $[@[attrs]]? $attrKind macro|elab $[:prec]? $[(name := n)]? $[(priority := p)]?
/// $args* <tail>`: the `syntax` command of the quotation, the category taken from `tail[1]`.
fn macro_like_syntax(
    env: &dyn CommandEnv,
    stx: &Syntax,
    tail_kind: &Name,
) -> HandlerResult<Syntax> {
    let tail = stx.get_arg(8);
    if !(stx.get_num_args() == 9 && tail.is_of_kind(tail_kind) && tail.get_arg(1).is_ident()) {
        return elab_error("unsupported syntax");
    }
    let prio = eval_opt_named_prio(stx.get_arg(6))?;
    let items = items_of(env, stx.get_arg(7))?;
    Ok(syntax_command(SyntaxCommandParts {
        doc: stx.get_arg(0).clone(),
        attrs: stx.get_arg(1).clone(),
        attr_kind: stx.get_arg(2).clone(),
        prec: stx.get_arg(4).clone(),
        name: stx.get_arg(5).clone(),
        prio: named_prio_num(prio),
        items,
        cat: tail.get_arg(1).clone(),
    }))
}

/// The tree of the `syntax` command `macro` stands for (`elabMacro`, lines 23-29).
pub fn macro_syntax_command(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Syntax> {
    macro_like_syntax(env, stx, &cmd_kinds().macro_tail)
}

/// The tree of the `syntax` command `elab` stands for (`elabElab`, lines 87-91).
pub fn elab_syntax_command(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Syntax> {
    macro_like_syntax(env, stx, &cmd_kinds().elab_tail)
}

/// The tree of the `syntax` command `binder_predicate` stands for (`elabBinderPred`, lines
/// 18-23): `binderPredicate := optional docComment >> optional Term.attributes >> optional
/// Term.attrKind >> "binder_predicate" >> optNamedName >> optNamedPrio >> ident >> many macroArg
/// >> " => " >> termParser`; the quotation's `$attrKind:attrKind` matches the one child of the
/// optional node (argument 2). No precedence; the category is `binderPred`.
pub fn binder_predicate_syntax_command(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<Syntax> {
    let attr_kind = stx.get_arg(2);
    if !(stx.get_num_args() == 10
        && attr_kind.matches_null(1)
        && attr_kind.get_arg(0).is_of_kind(&cmd_kinds().attr_kind))
    {
        return elab_error("unsupported syntax");
    }
    let prio = eval_opt_named_prio(stx.get_arg(5))?;
    let items = items_of(env, stx.get_arg(7))?;
    Ok(syntax_command(SyntaxCommandParts {
        doc: stx.get_arg(0).clone(),
        attrs: stx.get_arg(1).clone(),
        attr_kind: attr_kind.get_arg(0).clone(),
        prec: null(Vec::new()),
        name: stx.get_arg(4).clone(),
        prio: named_prio_num(prio),
        items,
        cat: ident("binderPred"),
    }))
}

fn via_syntax(
    env: &dyn CommandEnv,
    stx: &Syntax,
    build: fn(&dyn CommandEnv, &Syntax) -> HandlerResult<Syntax>,
) -> Outcome {
    match build(env, stx) {
        Ok(cmd) => elab_syntax(env, &cmd),
        Err(e) => e.into_outcome(),
    }
}

/// **`elabMacro`**: the registration of the `syntax` command it stands for.
pub fn elab_macro(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    via_syntax(env, stx, macro_syntax_command)
}

/// **`elabElab`**: the registration of the `syntax` command it stands for.
pub fn elab_elab(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    via_syntax(env, stx, elab_syntax_command)
}

/// **`elabBinderPred`**: the registration of the `syntax` command it stands for.
pub fn elab_binder_predicate(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    via_syntax(env, stx, binder_predicate_syntax_command)
}

/// The kind for which a definer (`macro`, `elab`, `binder_predicate`, `notation`, a mixfix
/// command, Mathlib's `notation3`) goes on to write its rule though no parser of it enters
/// ([`super::syntax_cmd::kind_without_parser`]); `None` for every other command.
///
/// `macro` leaves `scoped` out of its rule (`Lean/Elab/Macro.lean`, lines 32-36) and `elab`
/// writes no attribute kind at all (`Lean/Elab/ElabRules.lean`, line 101); the rule of `notation`
/// and the mixfix commands is `scoped` as the parser is, and refused with it.
pub(crate) fn kind_without_parser(env: &dyn CommandEnv, stx: &Syntax) -> Option<Name> {
    let (kind, k) = (stx.get_kind(), cmd_kinds());
    let rule_unscoped = kind == k.macro_ || kind == k.elab;
    let command = if kind == k.macro_ {
        macro_syntax_command(env, stx)
    } else if kind == k.elab {
        elab_syntax_command(env, stx)
    } else if kind == k.binder_predicate {
        binder_predicate_syntax_command(env, stx)
    } else if kind == *notation::notation_kind() {
        notation::notation_syntax_command(stx)
    } else if kind == *notation::mixfix_kind() {
        notation::expand_mixfix(stx).and_then(|n| notation::notation_syntax_command(&n))
    } else if kind == *super::notation3::notation3_kind() {
        super::notation3::notation3_syntax_command(env, stx)
    } else {
        return None;
    };
    super::syntax_cmd::kind_without_parser(env, &command.ok()?, rule_unscoped)
}

/// The names of the items (`Lean.Parser.Syntax.cat`) from which `syntax`, a syntax abbreviation,
/// `macro`, `elab` and `binder_predicate` make a parser, in no order; none for any other command.
/// What stands in a quotation (the right side of a `macro`) is no item of the command.
pub(crate) fn named_items(command: &Syntax) -> Vec<&SyntaxIdent> {
    let (kind, k) = (command.get_kind(), cmd_kinds());
    let mut out = Vec::new();
    if !(kind == k.macro_
        || kind == k.elab
        || kind == k.binder_predicate
        || kind == *super::syntax_cmd::syntax_kind()
        || kind == *super::syntax_cmd::syntax_abbrev_kind())
    {
        return out;
    }
    let mut todo = vec![command];
    while let Some(stx) = todo.pop() {
        if super::cmd_macro::is_quotation(stx) {
            continue;
        }
        if let (true, Syntax::Ident(name)) = (stx.is_of_kind(&stx_kinds().cat), stx.get_arg(0)) {
            out.push(name);
        }
        todo.extend(stx.get_args());
    }
    out
}

/// **`elabMacroRules`** and **`elabElabRules`**: no parser effect.
pub fn elab_rules_no_parser_effect(_env: &dyn CommandEnv, _stx: &Syntax) -> Outcome {
    Outcome::NoParserEffect(CommandEffect::default())
}
