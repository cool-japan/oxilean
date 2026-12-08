//! **`notation` and the mixfix commands** (task 4.2, C-g).
//!
//! * `elabNotation` (`Lean/Elab/Notation.lean`, lines 135-163): `addInheritDocDefault` on the
//!   attributes, the priority evaluated, every item turned into a `syntax` item by
//!   `expandNotationItemIntoSyntaxItem` (lines 45-55), and the `syntax` command of the quotation
//!   (category `term`) elaborated by [`elab_syntax`]. What follows (the `macro_rules` of the
//!   pattern and the unexpander `mkUnexpander`, an `app_unexpander` attribute) registers no parser.
//! * `expandMixfix` (`Lean/Elab/Mixfix.lean`, lines 16-39), a macro: `infixl`, `infix`,
//!   `infixr`, `prefix`, `postfix` to the `notation` command with Lean's precedence arithmetic
//!   (`prec1 := evalPrec prec + 1`, quoted as a numeral); the attribute kind is set to global for
//!   the match and restored on the result (`withAttrKindGlobal`).

use super::env::CommandEnv;
use super::macro_cmd::eval_opt_named_prio;
use super::outcome::{elab_error, HandlerResult, Outcome};
use super::prec::eval_prec;
use super::quote::{
    app, attr_kind_global, ident, ident_prec, named_prio_num, notation_command, null, num_lit,
    precedence, quote_kinds, stx_atom, stx_term_cat, syntax_command, NotationCommandParts,
    SyntaxCommandParts,
};
use super::stx_macros::stx_kinds;
use super::syntax_cmd::elab_syntax;
use crate::name::Name;
use crate::syntax::{kinds, Syntax};
use std::sync::OnceLock;

struct Kinds {
    mixfix: Name,
    prefix: Name,
    infix: Name,
    infixl: Name,
    infixr: Name,
    postfix: Name,
}

fn cmd_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        mixfix: Name::dotted("Lean.Parser.Command.mixfix"),
        prefix: Name::dotted("Lean.Parser.Command.prefix"),
        infix: Name::dotted("Lean.Parser.Command.infix"),
        infixl: Name::dotted("Lean.Parser.Command.infixl"),
        infixr: Name::dotted("Lean.Parser.Command.infixr"),
        postfix: Name::dotted("Lean.Parser.Command.postfix"),
    })
}

/// The node kind of `notation`.
pub fn notation_kind() -> &'static Name {
    &quote_kinds().notation
}

/// The node kind of the mixfix commands.
pub fn mixfix_kind() -> &'static Name {
    &cmd_kinds().mixfix
}

/// **`expandNotationItemIntoSyntaxItem`**: `$_:ident$[:$prec?]?` to `term $[:$prec?]?`, `$s:str`
/// to the atom item, a `unicode(…)` item unchanged, anything else unsupported.
pub fn expand_notation_item_into_syntax_item(item: &Syntax) -> HandlerResult<Syntax> {
    if item.is_of_kind(&quote_kinds().ident_prec) {
        return Ok(stx_term_cat(item.get_arg(1).clone()));
    }
    if item.is_of_kind(kinds::str_lit()) {
        return Ok(stx_atom(item.clone()));
    }
    if item.is_of_kind(&stx_kinds().unicode_atom) {
        return Ok(item.clone());
    }
    elab_error("unsupported syntax (notation item)")
}

/// The head identifier of `$f:ident $_args*` or `$f:ident`.
fn head_ident(rhs: &Syntax) -> Option<&Syntax> {
    if rhs.is_ident() {
        return Some(rhs);
    }
    if rhs.is_of_kind(&quote_kinds().app) && rhs.get_arg(0).is_ident() {
        return Some(rhs.get_arg(0));
    }
    None
}

/// `` `(attrInstance| $attr:ident) ``: a global `attrInstance` of a simple attribute without
/// argument; the attribute identifier.
fn simple_attr_ident(inst: &Syntax) -> Option<&Syntax> {
    let k = quote_kinds();
    let kind = inst.get_arg(0);
    let attr = inst.get_arg(1);
    let plain = inst.is_of_kind(&k.attr_instance)
        && kind.is_of_kind(&k.attr_kind)
        && kind.get_arg(0).matches_null(0)
        && attr.is_of_kind(&k.attr_simple)
        && attr.get_arg(0).is_ident()
        && attr.get_arg(1).matches_null(0);
    plain.then(|| attr.get_arg(0))
}

/// **`addInheritDocDefault rhs attrs?`** (lines 32-42): when the right-hand side is `$f:ident
/// $_args*` or `$f:ident`, a bare `inherit_doc` attribute becomes `inherit_doc $f`.
pub fn add_inherit_doc_default(rhs: &Syntax, attrs: &Syntax) -> Syntax {
    let Some(f) = head_ident(rhs) else {
        return attrs.clone();
    };
    let k = quote_kinds();
    let Some(attributes) = attrs.get_args().first() else {
        return attrs.clone();
    };
    let insts = attributes.get_arg(1);
    let new_insts: Vec<Syntax> = insts
        .get_args()
        .iter()
        .enumerate()
        .map(|(i, inst)| {
            // The elements of the separated array are at the even places.
            if i % 2 != 0 {
                return inst.clone();
            }
            match simple_attr_ident(inst) {
                Some(attr)
                    if attr.get_id().erase_macro_scopes() == Name::mk_simple("inherit_doc") =>
                {
                    Syntax::mk_node(
                        k.attr_instance.clone(),
                        vec![
                            attr_kind_global(),
                            Syntax::mk_node(
                                k.attr_simple.clone(),
                                vec![attr.clone(), null(vec![f.clone()])],
                            ),
                        ],
                    )
                }
                _ => inst.clone(),
            }
        })
        .collect();
    null(vec![attributes.set_arg(1, insts.set_args(new_insts))])
}

/// The tree of the `syntax` command `notation` stands for (lines 136-144).
pub fn notation_syntax_command(stx: &Syntax) -> HandlerResult<Syntax> {
    if !(stx.is_of_kind(&quote_kinds().notation) && stx.get_num_args() == 10) {
        return elab_error("unsupported syntax");
    }
    let attrs = add_inherit_doc_default(stx.get_arg(9), stx.get_arg(1));
    let prio = eval_opt_named_prio(stx.get_arg(6))?;
    let items = stx
        .get_arg(7)
        .get_args()
        .iter()
        .map(expand_notation_item_into_syntax_item)
        .collect::<HandlerResult<Vec<Syntax>>>()?;
    Ok(syntax_command(SyntaxCommandParts {
        doc: stx.get_arg(0).clone(),
        attrs,
        attr_kind: stx.get_arg(2).clone(),
        prec: stx.get_arg(4).clone(),
        name: stx.get_arg(5).clone(),
        prio: named_prio_num(prio),
        items,
        cat: ident("term"),
    }))
}

/// **`elabNotation`**: the registration of the `syntax` command it stands for.
pub fn elab_notation(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match notation_syntax_command(stx) {
        Ok(cmd) => elab_syntax(env, &cmd),
        Err(e) => e.into_outcome(),
    }
}

/// `$id:$prec` as a notation item.
fn item(id: &str, prec: Syntax) -> Syntax {
    ident_prec(ident(id), null(vec![precedence(prec)]))
}

/// **`expandMixfix`**: the `notation` command a mixfix command stands for.
pub fn expand_mixfix(stx: &Syntax) -> HandlerResult<Syntax> {
    expand_mixfix_with(stx, 1)
}

/// [`expand_mixfix`] with the increment of `prec1` (1; 0 is a planted fault).
fn expand_mixfix_with(stx: &Syntax, increment: u64) -> HandlerResult<Syntax> {
    let k = cmd_kinds();
    let prec_node = stx.get_arg(4);
    if !(stx.is_of_kind(&k.mixfix)
        && stx.get_num_args() == 10
        && prec_node.is_of_kind(&quote_kinds().precedence))
    {
        return elab_error("unsupported syntax");
    }
    let which = stx.get_arg(3);
    let prec = prec_node.get_arg(1).clone();
    let op = stx.get_arg(7).clone();
    let f = stx.get_arg(9).clone();
    let prec1 =
        || -> HandlerResult<Syntax> { Ok(num_lit(u64::from(eval_prec(&prec)?) + increment)) };
    let (items, rhs) = if which.is_of_kind(&k.infixl) {
        (
            vec![item("lhs", prec.clone()), op, item("rhs", prec1()?)],
            app(f, vec![ident("lhs"), ident("rhs")]),
        )
    } else if which.is_of_kind(&k.infix) {
        let p1 = prec1()?;
        (
            vec![item("lhs", p1.clone()), op, item("rhs", p1)],
            app(f, vec![ident("lhs"), ident("rhs")]),
        )
    } else if which.is_of_kind(&k.infixr) {
        (
            vec![item("lhs", prec1()?), op, item("rhs", prec.clone())],
            app(f, vec![ident("lhs"), ident("rhs")]),
        )
    } else if which.is_of_kind(&k.prefix) {
        (
            vec![op, item("arg", prec.clone())],
            app(f, vec![ident("arg")]),
        )
    } else if which.is_of_kind(&k.postfix) {
        (
            vec![item("arg", prec.clone()), op],
            app(f, vec![ident("arg")]),
        )
    } else {
        return elab_error("unsupported syntax (mixfix kind)");
    };
    // `withAttrKindGlobal`: the result carries the command's own attribute kind again.
    Ok(notation_command(NotationCommandParts {
        doc: stx.get_arg(0).clone(),
        attrs: stx.get_arg(1).clone(),
        attr_kind: stx.get_arg(2).clone(),
        prec: null(vec![precedence(prec)]),
        name: stx.get_arg(5).clone(),
        prio: stx.get_arg(6).clone(),
        items,
        rhs,
    }))
}

/// **The mixfix commands**: the registration of the `notation` command they expand to.
pub fn elab_mixfix(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    #[cfg(feature = "instrument-faults")]
    let increment = if super::has_fault(env, super::CommandFault::MixfixWithoutIncrement) {
        0
    } else {
        1
    };
    #[cfg(not(feature = "instrument-faults"))]
    let increment = 1;
    match expand_mixfix_with(stx, increment) {
        Ok(notation) => elab_notation(env, &notation),
        Err(e) => e.into_outcome(),
    }
}
