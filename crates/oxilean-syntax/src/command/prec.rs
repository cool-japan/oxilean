//! **Precedences and priorities** (C-e): `evalPrec`, `evalPrio`, `evalOptPrio`,
//! `expandOptPrecedence`, with the core macro rules of the categories `prec` and `prio`.
//!
//! `evalPrec stx` (`Init/Meta/Defs.lean`, lines 1492-1497) expands the macros of `stx` and
//! requires a numeral. The macro rules that exist for these categories are core's own: no file
//! of the pinned Mathlib or of its packages declares a parser or a `macro_rules` in `prec` or
//! `prio` (the census of task 4.1 counts 0). They are ported here, keyed by the node kinds that
//! core's commands generate (each kind is checked against the toolchain grammar by a test):
//!
//! | kind | rule | source |
//! |---|---|---|
//! | `precMax`, `precArg`, `precLead`, `precMin`, `precMin1` | 1024, 1023, 1022, 10, 11 | `Init/Notation.lean` 117-127 |
//! | `«prec(_)»` | the inner precedence | `Init/Notation.lean` 123 |
//! | `prioDefault`, `prioLow`, `prioMid`, `prioHigh` | 1000, 100, 500, 10000 | `Init/Notation.lean` 135-143 |
//! | `«prio(_)»` | the inner priority | `Init/Notation.lean` 145 |
//! | `Lean.Parser.Syntax.addPrec`, `addPrio` | `a + b` | `Init/Meta.lean` 16, 24 |
//! | `Lean.Parser.Syntax.subPrec`, `subPrio` | `a - b`, truncated at 0 (`Nat.sub`) | `Init/Meta.lean` 19, 27 |
//!
//! A numeral is a bare `num` node (`numPrec` and `numPrio` are `checkPrec maxPrec >> numLit`,
//! without a node of their own); its value is `TSyntax.getNat`.

use super::outcome::{not_implemented, HandlerResult};
use crate::name::Name;
use crate::parser::{Prec, Prio};
use crate::syntax::lit::{to_nat, Nat};
use crate::syntax::{kinds, Syntax};
use std::sync::OnceLock;

/// The node kinds of the core rules, in the order of the table above.
pub struct PrecKinds {
    /// `precMax`.
    pub prec_max: Name,
    /// `precArg`.
    pub prec_arg: Name,
    /// `precLead`.
    pub prec_lead: Name,
    /// `precMin`.
    pub prec_min: Name,
    /// `precMin1`.
    pub prec_min1: Name,
    /// `«prec(_)»`.
    pub prec_paren: Name,
    /// `prioDefault`.
    pub prio_default: Name,
    /// `prioLow`.
    pub prio_low: Name,
    /// `prioMid`.
    pub prio_mid: Name,
    /// `prioHigh`.
    pub prio_high: Name,
    /// `«prio(_)»`.
    pub prio_paren: Name,
    /// `Lean.Parser.Syntax.addPrec`.
    pub add_prec: Name,
    /// `Lean.Parser.Syntax.subPrec`.
    pub sub_prec: Name,
    /// `Lean.Parser.Syntax.addPrio`.
    pub add_prio: Name,
    /// `Lean.Parser.Syntax.subPrio`.
    pub sub_prio: Name,
}

/// The kinds of [`PrecKinds`].
pub fn prec_kinds() -> &'static PrecKinds {
    static CELL: OnceLock<PrecKinds> = OnceLock::new();
    CELL.get_or_init(|| PrecKinds {
        prec_max: Name::mk_simple("precMax"),
        prec_arg: Name::mk_simple("precArg"),
        prec_lead: Name::mk_simple("precLead"),
        prec_min: Name::mk_simple("precMin"),
        prec_min1: Name::mk_simple("precMin1"),
        prec_paren: Name::mk_simple("prec(_)"),
        prio_default: Name::mk_simple("prioDefault"),
        prio_low: Name::mk_simple("prioLow"),
        prio_mid: Name::mk_simple("prioMid"),
        prio_high: Name::mk_simple("prioHigh"),
        prio_paren: Name::mk_simple("prio(_)"),
        add_prec: Name::dotted("Lean.Parser.Syntax.addPrec"),
        sub_prec: Name::dotted("Lean.Parser.Syntax.subPrec"),
        add_prio: Name::dotted("Lean.Parser.Syntax.addPrio"),
        sub_prio: Name::dotted("Lean.Parser.Syntax.subPrio"),
    })
}

/// The kinds the port keys on, with their category (for the check against the toolchain
/// grammar).
pub fn keyed_kinds() -> Vec<(&'static str, &'static Name)> {
    let k = prec_kinds();
    vec![
        ("prec", &k.prec_max),
        ("prec", &k.prec_arg),
        ("prec", &k.prec_lead),
        ("prec", &k.prec_min),
        ("prec", &k.prec_min1),
        ("prec", &k.prec_paren),
        ("prec", &k.add_prec),
        ("prec", &k.sub_prec),
        ("prio", &k.prio_default),
        ("prio", &k.prio_low),
        ("prio", &k.prio_mid),
        ("prio", &k.prio_high),
        ("prio", &k.prio_paren),
        ("prio", &k.add_prio),
        ("prio", &k.sub_prio),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Prec,
    Prio,
}

/// `Macro.withIncRecDepth`'s bound (`maxRecDepth` default 512).
const MAX_DEPTH: usize = 512;

fn eval(stx: &Syntax, cat: Category, depth: usize) -> HandlerResult<Nat> {
    if depth > MAX_DEPTH {
        return not_implemented("maximum recursion depth reached in a precedence");
    }
    // `| `(prec| $num:num) => return num.getNat`.
    if stx.is_of_kind(kinds::num_lit()) {
        return Ok(to_nat(stx));
    }
    let k = prec_kinds();
    let kind = stx.get_kind();
    let rec = |s: &Syntax| eval(s, cat, depth + 1);
    let value = match cat {
        Category::Prec if kind == k.prec_max => Nat::from(1024),
        Category::Prec if kind == k.prec_arg => Nat::from(1023),
        Category::Prec if kind == k.prec_lead => Nat::from(1022),
        Category::Prec if kind == k.prec_min => Nat::from(10),
        Category::Prec if kind == k.prec_min1 => Nat::from(11),
        Category::Prec if kind == k.prec_paren => rec(stx.get_arg(1))?,
        Category::Prec if kind == k.add_prec => rec(stx.get_arg(0))?.add(&rec(stx.get_arg(2))?),
        // `Nat` subtraction: truncated at zero.
        Category::Prec if kind == k.sub_prec => rec(stx.get_arg(0))?.sub(&rec(stx.get_arg(2))?),
        Category::Prio if kind == k.prio_default => Nat::from(1000),
        Category::Prio if kind == k.prio_low => Nat::from(100),
        Category::Prio if kind == k.prio_mid => Nat::from(500),
        Category::Prio if kind == k.prio_high => Nat::from(10000),
        Category::Prio if kind == k.prio_paren => rec(stx.get_arg(1))?,
        Category::Prio if kind == k.add_prio => rec(stx.get_arg(0))?.add(&rec(stx.get_arg(2))?),
        Category::Prio if kind == k.sub_prio => rec(stx.get_arg(0))?.sub(&rec(stx.get_arg(2))?),
        _ => {
            let what = match cat {
                Category::Prec => "precedence",
                Category::Prio => "priority",
            };
            return not_implemented(format!(
                "{what} of kind {kind}: no core macro rule (user-declared rules are not ported)"
            ));
        }
    };
    Ok(value)
}

fn to_u32(v: Nat, what: &str) -> HandlerResult<u32> {
    match v.to_u64().and_then(|v| u32::try_from(v).ok()) {
        Some(v) => Ok(v),
        None => not_implemented(format!("{what} {v} does not fit 32 bits")),
    }
}

/// `evalPrec` (`Init/Meta/Defs.lean`).
pub fn eval_prec(stx: &Syntax) -> HandlerResult<Prec> {
    to_u32(eval(stx, Category::Prec, 0)?, "precedence")
}

/// `evalPrio` (`Init/Meta/Defs.lean`).
pub fn eval_prio(stx: &Syntax) -> HandlerResult<Prio> {
    to_u32(eval(stx, Category::Prio, 0)?, "priority")
}

/// `evalOptPrio` (`Init/Meta/Defs.lean`): the priority, 1000 when absent.
pub fn eval_opt_prio(prio: Option<&Syntax>) -> HandlerResult<Prio> {
    match prio {
        Some(p) => eval_prio(p),
        None => Ok(1000),
    }
}

/// `Lean.Elab.Term.expandOptPrecedence` (`Lean/Elab/Syntax.lean`, line 22): `stx` is
/// `optional «precedence»`, `«precedence» := ":" >> precedenceParser`.
pub fn expand_opt_precedence(stx: &Syntax) -> HandlerResult<Option<Prec>> {
    if stx.is_none() {
        Ok(None)
    } else {
        eval_prec(stx.get_arg(0).get_arg(1)).map(Some)
    }
}

/// `expandOptNamedPrio` (`Lean/Elab/Util.lean`, line 43): `optional namedPrio`, `namedPrio :=
/// "(" "priority" ":=" prio ")"`; 1000 when absent.
pub fn expand_opt_named_prio(stx: &Syntax) -> HandlerResult<Prio> {
    if stx.is_none() {
        Ok(1000)
    } else {
        eval_prio(stx.get_arg(0).get_arg(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(s: &str) -> Syntax {
        Syntax::mk_node(kinds::num_lit().clone(), vec![Syntax::mk_atom(s)])
    }

    fn node(kind: &Name, args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(kind.clone(), args)
    }

    #[test]
    fn core_rules() {
        let k = prec_kinds();
        assert_eq!(eval_prec(&num("0x10")), Ok(16));
        assert_eq!(
            eval_prec(&node(&k.prec_max, vec![Syntax::mk_atom("max")])),
            Ok(1024)
        );
        let sum = node(
            &k.add_prec,
            vec![
                node(&k.prec_arg, vec![Syntax::mk_atom("arg")]),
                Syntax::mk_atom("+"),
                num("1"),
            ],
        );
        assert_eq!(eval_prec(&sum), Ok(1024));
        let sub = node(
            &k.sub_prio,
            vec![
                node(&k.prio_low, vec![Syntax::mk_atom("low")]),
                Syntax::mk_atom("-"),
                num("200"),
            ],
        );
        assert_eq!(eval_prio(&sub), Ok(0));
        let paren = node(
            &k.prio_paren,
            vec![
                Syntax::mk_atom("("),
                node(&k.prio_high, vec![]),
                Syntax::mk_atom(")"),
            ],
        );
        assert_eq!(eval_prio(&paren), Ok(10000));
        // A priority kind is not a precedence.
        assert!(eval_prec(&node(&k.prio_high, vec![])).is_err());
        assert_eq!(eval_opt_prio(None), Ok(1000));
    }
}
