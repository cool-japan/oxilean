//! **Mathlib's `notation3`** (task 4.3, C-i): a port of the elaborator `Mathlib.Notation3.notation3`
//! (`Mathlib/Util/Notation3.lean` at the pinned Mathlib commit, lines 525-677), the part that
//! decides what the command registers.
//!
//! `notation3` is an `elab` of Mathlib (node kind `Mathlib.Notation3.notation3`):
//! `doc? attrs? attrKind "notation3" prec? name? prio? pp? (ppSpace notation3Item)+ " => " term`,
//! eleven arguments. Its elaborator turns every item into an item of a `syntax` command (lines
//! 553-611), checks the `(...)` / `scoped` rule (lines 612-613) and elaborates
//! `$[$doc]? $(attrs?)? $attrKind syntax $(prec?)? $[$name?:namedName]? $(prio?)? $[$syntaxArgs]*
//! : term` with `elabSyntax` (lines 615-618): the precedence, the name and the priority as
//! written, the attributes as written (no `addInheritDocDefault`, unlike `notation`), the
//! attribute kind as written. What follows (the `macro_rules` of the pattern, lines 620-628; the
//! delaborator, an `aux_def` with a `delab` attribute, lines 630-677) registers no parser and
//! cannot undo the registration; errors there do not reach the parser.
//!
//! The items (`notation3Item := strLit <|> bindersItem <|> identOptScoped <|> foldAction`,
//! lines 83-95), each matched by the arms of lines 555-611 in order (a quotation pattern checks
//! the node kinds and the explicit antiquotation kinds, `Lean/Elab/Quotation.lean`,
//! `getHeadInfo`):
//!
//! | item | `syntax` item |
//! |---|---|
//! | `$lit:str` (555) | `` `(stx| $lit:str) `` |
//! | `$_:bindersItem` (560) | at most one (else "Cannot have more than one `(...)` item."); the previous item, when it is `` `(stx| $lit:str) ``, gets the string with its trailing ASCII whitespace removed (`trimAsciiEnd`, quoted again); then `expandMacroArg` of `binders:extBinders` |
//! | `($id:ident $sep:str* $(prec?)? => $kind ($x $y => $t) $init)` (570) | `expandMacroArg` of `$id:ident:sepBy(term $(prec?)?, $sep:str)`; `foldl` and `foldr` give the same item |
//! | `$lit:ident $(prec?)? : (scoped $id => $t)` (593) | `expandMacroArg` of `$lit:ident:term $(prec?)?`; marks a `scoped` item |
//! | `$lit:ident $(prec?)?` (605) | `expandMacroArg` of `$lit:ident:term $(prec?)?` |
//! | anything else (611) | `throwUnsupportedSyntax` |
//!
//! A `scoped` item without a `(...)` item is an error (line 613: "If there is a `scoped` item
//! then there must be a `(...)` item for binders."). Both errors come before `elabSyntax`:
//! nothing is registered.
//!
//! The identifier `extBinders` of the quotation `` `(macroArg| binders:extBinders) `` (line 569)
//! is resolved when Notation3.lean is compiled (`quoteSyntax`, `Lean/Elab/Quotation.lean`, lines
//! 114-130: the global names `resolveGlobalName` finds become `Preresolved.decl`s of the
//! identifier): in `namespace Mathlib.Notation3` with `open Batteries.ExtendedBinder` (lines 28-30)
//! it is `Batteries.ExtendedBinder.extBinders`, the syntax abbreviation of
//! `Batteries/Util/ExtendedBinder.lean`. `resolveParserNameCore` takes a preresolved parser
//! first (`Lean/Parser/Extension.lean`, lines 805-808), so the item is that parser in every file,
//! whether `Batteries.ExtendedBinder` is open there or not. Identifiers a quotation introduces
//! carry macro scopes in Lean; they are built here without (as in [`super::quote`]): every reader
//! erases them or does not read the name.
//!
//! `notation3` cannot be run with toolchain imports only; its oracle is the gold dump and the
//! grammar dump (`tests/command_wrapped_gate.rs`).

use super::env::CommandEnv;
use super::lit::{mk_str_lit, trim_ascii_end};
use super::macro_arg::expand_macro_arg;
use super::outcome::{elab_error, AttrKind, HandlerResult, Outcome};
use super::quote::{atom, null, stx_atom, syntax_command, SyntaxCommandParts};
use super::stx_macros::stx_kinds;
use super::syntax_cmd::elab_syntax;
use crate::name::Name;
use crate::syntax::lit::is_str_lit;
use crate::syntax::{kinds, Preresolved, SourceInfo, Syntax};
use std::sync::OnceLock;

struct Kinds {
    notation3: Name,
    item: Name,
    binders_item: Name,
    ident_opt_scoped: Name,
    fold_action: Name,
    macro_arg: Name,
    attr_kind: Name,
    ext_binders: Name,
}

fn n3_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        notation3: Name::dotted("Mathlib.Notation3.notation3"),
        item: Name::dotted("Mathlib.Notation3.notation3Item"),
        binders_item: Name::dotted("Mathlib.Notation3.bindersItem"),
        ident_opt_scoped: Name::dotted("Mathlib.Notation3.identOptScoped"),
        fold_action: Name::dotted("Mathlib.Notation3.foldAction"),
        macro_arg: Name::dotted("Lean.Parser.Command.macroArg"),
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
        ext_binders: Name::dotted("Batteries.ExtendedBinder.extBinders"),
    })
}

/// The node kind of `notation3`.
pub fn notation3_kind() -> &'static Name {
    &n3_kinds().notation3
}

/// `` `(macroArg| $id:ident:$stx) ``: `macroArg := optional (atomic (ident >> ":")) >>
/// syntaxParser argPrec`.
fn named_macro_arg(id: Syntax, stx: Syntax) -> Syntax {
    Syntax::mk_node(
        n3_kinds().macro_arg.clone(),
        vec![null(vec![id, atom(":")]), stx],
    )
}

/// `` `(stx| $cat:ident $(prec?)?) ``: `Lean.Parser.Syntax.cat` = `ident optPrecedence`.
fn stx_cat(id: Syntax, opt_prec: Syntax) -> Syntax {
    Syntax::mk_node(stx_kinds().cat.clone(), vec![id, opt_prec])
}

/// The identifier `extBinders` of the quotation at line 569, with its preresolution (module
/// documentation).
fn ext_binders_ident(env: &dyn CommandEnv) -> Syntax {
    let preresolved = vec![Preresolved::Decl(
        n3_kinds().ext_binders.clone(),
        Vec::new(),
    )];
    #[cfg(feature = "instrument-faults")]
    let preresolved = if super::has_fault(env, super::CommandFault::DropPreresolution) {
        Vec::new()
    } else {
        preresolved
    };
    #[cfg(not(feature = "instrument-faults"))]
    let _ = env;
    Syntax::ident(
        SourceInfo::None,
        "extBinders",
        Name::mk_simple("extBinders"),
        preresolved,
    )
}

/// `` `(stx| sepBy($p, $sep:str)) ``: `Lean.Parser.Syntax.sepBy` = `"sepBy(" many1 syntaxParser
/// ", " strLit optional(", " many1 syntaxParser) optional(", " &"allowTrailingSep") ")"`.
fn stx_sep_by(p: Syntax, sep: Syntax) -> Syntax {
    Syntax::mk_node(
        stx_kinds().sep_by.clone(),
        vec![
            atom("sepBy("),
            null(vec![p]),
            atom(","),
            sep,
            null(Vec::new()),
            null(Vec::new()),
            atom(")"),
        ],
    )
}

/// `` `(stx| $lit:str) `` as a pattern: a `Syntax.atom` item around a string literal; the literal.
fn atom_item_lit(stx: &Syntax) -> Option<&Syntax> {
    (stx.is_of_kind(&stx_kinds().atom)
        && stx.get_num_args() == 1
        && stx.get_arg(0).is_of_kind(kinds::str_lit()))
    .then(|| stx.get_arg(0))
}

/// The `(...)` item's trim of the previous item (lines 564-568). With no previous item
/// `syntaxArgs.back!` panics and yields `default`, which no pattern matches: nothing happens.
fn trim_previous_atom(env: &dyn CommandEnv, syntax_args: &mut [Syntax]) {
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::Notation3NoTrim) {
        return;
    }
    #[cfg(not(feature = "instrument-faults"))]
    let _ = env;
    let Some(last) = syntax_args.last_mut() else {
        return;
    };
    let Some(value) = atom_item_lit(last).and_then(is_str_lit) else {
        return;
    };
    *last = stx_atom(mk_str_lit(trim_ascii_end(&value)));
}

/// The state of the item loop (lines 549-552).
#[derive(Default)]
struct ItemLoop {
    syntax_args: Vec<Syntax>,
    has_binders_item: bool,
    has_scoped: bool,
}

impl ItemLoop {
    /// One item, the arms of lines 554-611.
    fn item(&mut self, env: &dyn CommandEnv, item: &Syntax) -> HandlerResult<()> {
        let k = n3_kinds();
        if !(item.is_of_kind(&k.item) && item.get_num_args() == 1) {
            return elab_error("unsupported syntax (notation3 item)");
        }
        let x = item.get_arg(0);
        if x.is_of_kind(kinds::str_lit()) {
            // Line 555: `$lit:str`.
            self.syntax_args.push(stx_atom(x.clone()));
        } else if x.is_of_kind(&k.binders_item) {
            // Line 560: `$_:bindersItem`.
            if self.has_binders_item {
                return elab_error("Cannot have more than one `(...)` item.");
            }
            self.has_binders_item = true;
            trim_previous_atom(env, &mut self.syntax_args);
            let arg = named_macro_arg(
                Syntax::mk_ident(Name::mk_simple("binders")),
                stx_cat(ext_binders_ident(env), null(Vec::new())),
            );
            self.syntax_args.push(expand_macro_arg(env, &arg)?);
        } else if x.is_of_kind(&k.fold_action)
            && x.get_num_args() == 15
            && x.get_arg(1).is_ident()
            && x.get_arg(2).is_of_kind(kinds::str_lit())
        {
            // Line 570: `($id:ident $sep:str* $(prec?)? => $kind ($x $y => $t) $init)`; the
            // item is `$id:ident:sepBy(term $(prec?)?, $sep:str)` whichever fold kind it is.
            let term = stx_cat(
                Syntax::mk_ident(Name::mk_simple("term")),
                x.get_arg(4).clone(),
            );
            let arg = named_macro_arg(x.get_arg(1).clone(), stx_sep_by(term, x.get_arg(2).clone()));
            self.syntax_args.push(expand_macro_arg(env, &arg)?);
        } else if x.is_of_kind(&k.ident_opt_scoped)
            && x.get_num_args() == 3
            && x.get_arg(0).is_ident()
            && (x.get_arg(2).matches_null(7) || x.get_arg(2).matches_null(0))
        {
            // Line 593 (`: (scoped $id => $t)`, seven children) and line 605 (none): both
            // `$lit:ident:term $(prec?)?`.
            if x.get_arg(2).matches_null(7) {
                if !x.get_arg(2).get_arg(3).is_ident() {
                    return elab_error("unsupported syntax (notation3 item)");
                }
                self.has_scoped = true;
            }
            let term = stx_cat(
                Syntax::mk_ident(Name::mk_simple("term")),
                x.get_arg(1).clone(),
            );
            let arg = named_macro_arg(x.get_arg(0).clone(), term);
            self.syntax_args.push(expand_macro_arg(env, &arg)?);
        } else {
            // Line 611.
            return elab_error("unsupported syntax (notation3 item)");
        }
        Ok(())
    }
}

/// **The `syntax` command `notation3` elaborates** (lines 525-618), or the error it throws
/// before.
pub fn notation3_syntax_command(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Syntax> {
    let k = n3_kinds();
    if !(stx.is_of_kind(&k.notation3)
        && stx.get_num_args() == 11
        && stx.get_arg(2).is_of_kind(&k.attr_kind))
    {
        return elab_error("unsupported syntax");
    }
    let mut lp = ItemLoop::default();
    for item in stx.get_arg(8).get_args() {
        lp.item(env, item)?;
    }
    if lp.has_scoped && !lp.has_binders_item {
        return elab_error(
            "If there is a `scoped` item then there must be a `(...)` item for binders.",
        );
    }
    Ok(syntax_command(SyntaxCommandParts {
        doc: stx.get_arg(0).clone(),
        attrs: stx.get_arg(1).clone(),
        attr_kind: stx.get_arg(2).clone(),
        prec: stx.get_arg(4).clone(),
        name: stx.get_arg(5).clone(),
        prio: stx.get_arg(6).clone(),
        items: lp.syntax_args,
        cat: Syntax::mk_ident(Name::mk_simple("term")),
    }))
}

/// **`notation3`**: the registration of the `syntax` command it elaborates.
pub fn elab_notation3(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match notation3_syntax_command(env, stx) {
        Ok(cmd) => elab_syntax(env, &cmd),
        Err(e) => e.into_outcome(),
    }
}

/// The parts of a `notation3` command, for the commands that elaborate one they build
/// (`name_poly_vars`, `name_power_vars`, task 4.4: `` `(command| local notation3 $var:str =>
/// …) `` per variable, `Mathlib/Tactic/Ring/NamePolyVars.lean`, line 59).
#[derive(Clone, Debug)]
pub struct Notation3CommandParts {
    /// The optional node of the doc comment.
    pub doc: Syntax,
    /// The optional node of `Term.attributes`.
    pub attrs: Syntax,
    /// `Term.attrKind` ([`attr_kind_node`]).
    pub attr_kind: Syntax,
    /// The optional node of `«precedence»`.
    pub prec: Syntax,
    /// The optional node of `namedName`.
    pub name: Syntax,
    /// The optional node of `namedPrio`.
    pub prio: Syntax,
    /// The optional node of `ppSpace prettyPrintOpt`.
    pub pp: Syntax,
    /// The items, each a `notation3Item` node ([`notation3_str_item`]).
    pub items: Vec<Syntax>,
    /// The right-hand side.
    pub rhs: Syntax,
}

/// The tree of a `notation3` command (eleven arguments).
pub fn notation3_command(parts: Notation3CommandParts) -> Syntax {
    Syntax::mk_node(
        n3_kinds().notation3.clone(),
        vec![
            parts.doc,
            parts.attrs,
            parts.attr_kind,
            atom("notation3"),
            parts.prec,
            parts.name,
            parts.prio,
            parts.pp,
            null(parts.items),
            atom("=>"),
            parts.rhs,
        ],
    )
}

/// The `notation3Item` of a string literal with value `s` (`quote s`, `Syntax.mkStrLit`).
pub fn notation3_str_item(s: &str) -> Syntax {
    Syntax::mk_node(n3_kinds().item.clone(), vec![mk_str_lit(s)])
}

/// `Term.attrKind` of an attribute kind (`optional (scoped <|> local)`; the namespace of a
/// scoped kind is not part of the tree).
pub fn attr_kind_node(kind: &AttrKind) -> Syntax {
    let inner = match kind {
        AttrKind::Global => Vec::new(),
        AttrKind::Scoped(_) => vec![Syntax::mk_node(
            Name::dotted("Lean.Parser.Term.scoped"),
            vec![atom("scoped")],
        )],
        AttrKind::Local => vec![Syntax::mk_node(
            Name::dotted("Lean.Parser.Term.local"),
            vec![atom("local")],
        )],
    };
    Syntax::mk_node(n3_kinds().attr_kind.clone(), vec![null(inner)])
}
