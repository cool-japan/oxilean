//! **`Lean.Elab.Term.expandMacrosReportingDeprecated`** (`Lean/Elab/Term/TermElabM.lean`,
//! lines 1784-1792) over the syntax a `macro`, `elab` or `binder_predicate` argument can hold.
//!
//! `expandMacroArg` (`Lean/Elab/MacroArgUtil.lean`, line 20) expands every macro inside an
//! argument before it looks at its shape, so the `syntax` command a `macro` stands for holds the
//! expansions (`p,*` becomes `sepBy(p, ",", ", ")`), and the kind name Lean generates from it
//! visits the string literals of the expansions (`es:term,+` gives `…_,,`). The function:
//!
//! ```text
//! partial def expandMacrosReportingDeprecated (stx : Syntax) (p := (· != ``Parser.Term.byTactic)) := do
//!   let .node info k args := stx | return stx
//!   unless p k do return stx
//!   if let some (_, stxNew) ← expandMacroReportingDeprecated? stx then
//!     expandMacrosReportingDeprecated stxNew p
//!   else
//!     return .node info k (← args.mapM (expandMacrosReportingDeprecated · p))
//! ```
//!
//! The macros that exist for the node kinds of an argument are core's: the rules of the
//! category `stx` ([`super::stx_macros`]) and of `prec` and `prio` ([`super::prec`]); no file of
//! the pinned Mathlib or of its packages declares a parser or a `macro_rules` in these
//! categories (census of task 4.1). A node of any other kind is expanded only if it is one of the
//! kinds known to have no macro (the builtin parsers of `stx`, the literals, the null node, the
//! nodes of `macroArg`, `precedence`); a kind outside that list is "not implemented: macro
//! expansion of kind …", never guessed.

use super::outcome::{not_implemented, HandlerResult};
use super::prec::{eval_prec, eval_prio, prec_kinds};
use super::quote::num_lit;
use super::stx_macros::{expand, stx_kinds};
use crate::name::Name;
use crate::syntax::{kinds, Syntax};
use std::sync::OnceLock;

/// `maxRecDepth` (default 512), the bound of `withIncRecDepth`.
const MAX_DEPTH: usize = 512;

/// The node kinds that have no macro in the pinned toolchain and Mathlib and occur in macro
/// arguments: their children are expanded.
fn kinds_without_macro() -> &'static [Name] {
    static CELL: OnceLock<Vec<Name>> = OnceLock::new();
    CELL.get_or_init(|| {
        let k = stx_kinds();
        vec![
            kinds::null().clone(),
            kinds::str_lit().clone(),
            kinds::num_lit().clone(),
            kinds::choice().clone(),
            k.paren.clone(),
            k.cat.clone(),
            k.unary.clone(),
            k.binary.clone(),
            k.sep_by.clone(),
            k.sep_by1.clone(),
            k.atom.clone(),
            k.non_reserved.clone(),
            k.unicode_atom.clone(),
            Name::dotted("Lean.Parser.Command.macroArg"),
            Name::dotted("Lean.Parser.precedence"),
            Name::dotted("Lean.Parser.Command.identPrec"),
        ]
    })
}

/// The core macros of `prec` and `prio` as tree rewrites (`Init/Notation.lean` 117-145,
/// `Init/Meta.lean` 16-27): a keyword precedence becomes its numeral, a parenthesis its content,
/// a sum or difference the numeral of its value.
fn expand_prec_prio(stx: &Syntax) -> HandlerResult<Option<Syntax>> {
    let k = prec_kinds();
    let kind = stx.get_kind();
    let num = |n: u64| Ok(Some(num_lit(n)));
    if kind == k.prec_max {
        num(1024)
    } else if kind == k.prec_arg {
        num(1023)
    } else if kind == k.prec_lead {
        num(1022)
    } else if kind == k.prec_min {
        num(10)
    } else if kind == k.prec_min1 {
        num(11)
    } else if kind == k.prec_paren || kind == k.prio_paren {
        // `macro "(" p:prec ")" : prec => return p`.
        Ok(Some(stx.get_arg(1).clone()))
    } else if kind == k.add_prec || kind == k.sub_prec {
        num(u64::from(eval_prec(stx)?))
    } else if kind == k.prio_default {
        num(1000)
    } else if kind == k.prio_low {
        num(100)
    } else if kind == k.prio_mid {
        num(500)
    } else if kind == k.prio_high {
        num(10000)
    } else if kind == k.add_prio || kind == k.sub_prio {
        num(u64::from(eval_prio(stx)?))
    } else {
        Ok(None)
    }
}

/// `expandMacroImpl?` restricted to the macros above: the expansion of `stx`, `None` when its kind
/// has no macro.
fn expand_macro(stx: &Syntax) -> HandlerResult<Option<Syntax>> {
    if let Some(e) = expand(stx) {
        return Ok(Some(e));
    }
    expand_prec_prio(stx)
}

fn go(stx: &Syntax, depth: usize) -> HandlerResult<Syntax> {
    if depth > MAX_DEPTH {
        return not_implemented("maximum recursion depth reached while expanding macros");
    }
    let Syntax::Node(node) = stx else {
        return Ok(stx.clone());
    };
    // `p := (· != ``Parser.Term.byTactic)`: a `by` block is not entered; it cannot occur in the
    // syntax of an argument.
    if let Some(e) = expand_macro(stx)? {
        return go(&e, depth + 1);
    }
    if !kinds_without_macro().contains(&node.kind) {
        return not_implemented(format!(
            "macro expansion of kind {} (no port of a macro of this kind)",
            node.kind
        ));
    }
    let args = node
        .args
        .iter()
        .map(|a| go(a, depth + 1))
        .collect::<HandlerResult<Vec<Syntax>>>()?;
    Ok(Syntax::node(node.info, node.kind.clone(), args))
}

/// **`expandMacrosReportingDeprecated stx`**: every macro of `stx` expanded, outermost first,
/// each expansion expanded again.
pub fn expand_macros(stx: &Syntax) -> HandlerResult<Syntax> {
    go(stx, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sep_by_shorthand_is_expanded_inside_an_argument() {
        let k = stx_kinds();
        let cat = Syntax::mk_node(
            k.cat.clone(),
            vec![
                Syntax::mk_ident(Name::mk_simple("term")),
                Syntax::mk_null_node(vec![]),
            ],
        );
        let short = Syntax::mk_node(k.sep_by1_comma.clone(), vec![cat, Syntax::mk_atom(",+")]);
        let arg = Syntax::mk_node(
            Name::dotted("Lean.Parser.Command.macroArg"),
            vec![Syntax::mk_null_node(vec![]), short],
        );
        let out = expand_macros(&arg).expect("expands");
        assert!(out.get_arg(1).is_of_kind(&k.sep_by1));
    }

    #[test]
    fn unknown_kinds_are_not_guessed() {
        let odd = Syntax::mk_node(Name::mk_simple("userStx"), vec![]);
        assert!(expand_macros(&odd).is_err());
    }
}
