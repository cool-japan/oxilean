//! **The parser attributes of a declaration** (task 4.5, C-u): `@[term_parser]`,
//! `@[scoped command_parser 500]`, … on a definition.
//!
//! Lean elaborates the attributes of a declaration before its value (`Term.elabAttrs`,
//! `Lean/Elab/Attributes.lean` lines 80-87) and applies those of application time
//! `afterCompilation` after compiling it (`applyAttributesCore`,
//! `Lean/Elab/Term/TermElabM.lean` lines 1100-1150). Both steps run **each attribute under its
//! own error handler** (`logException`, `withLogging`): an attribute Lean rejects is logged and
//! dropped, the definition and the other attributes stay. The handler reports such errors in
//! [`CommandEffect::errors`](super::super::outcome::CommandEffect) and keeps the rest of the
//! effect (checked against real Lean, `tests/fixtures/command/parser_attr_cases.lean`).
//!
//! * **`elabAttr`** (lines 50-78): the attribute kind (`toAttributeKind`, line 38: `scoped`
//!   outside a namespace is an error), the attribute's syntax with its macros expanded
//!   (`expandMacros`: the priority `high` is the numeral 10000 when the attribute reads it).
//! * **`ParserAttribute.add`** (`Lean/Parser/Extension.lean` lines 612-632): the priority
//!   (`Attribute.Builtin.getPrio`, `Lean/Attributes.lean` line 160: a numeral, none the default
//!   1000, anything else an error); the parser of the constant (`mkParserOfConstant`, lines
//!   268-288: the type must be the constant `Parser` or `TrailingParser`, which decides leading
//!   or trailing, or `ParserDescr` / `TrailingParserDescr`; any other type, a function type
//!   included, is "unexpected parser type"); its tokens (`addToken` with the attribute kind) and
//!   kinds (`collectKinds`), computed from the registration's tree `parser decl` by the crate's
//!   compiler; `addParser` to the category, with the attribute kind.
//!
//! A parser attribute is `<cat>_parser` for a category of the environment: the attribute
//! `registerParserCategory` creates with the category (`Lean/Elab/Syntax.lean` line 320,
//! `Lean/Parser/Extension.lean` lines 660 and 665).

use super::super::env::CommandEnv;
use super::super::outcome::{
    elab_error, not_implemented, AttrKind, HandlerError, HandlerResult, ParserDef,
    ParserRegistration,
};
use super::super::prec::eval_prio;
use super::super::syntax_cmd::attr_kind_of;
use super::elab::{resolve_global_in, top_node};
use crate::grammar::DescrTree;
use crate::name::Name;
use crate::parser::{Prec, Prio};
use crate::syntax::Syntax;
use std::sync::{Arc, OnceLock};

struct Kinds {
    attr_instance: Name,
    attr_simple: Name,
    paren: Name,
    arrow: Name,
    dep_arrow: Name,
    app: Name,
    sort: Name,
    type_: Name,
    prop: Name,
    parser_descr: Name,
    trailing_parser_descr: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
        paren: Name::dotted("Lean.Parser.Term.paren"),
        arrow: Name::dotted("Lean.Parser.Term.arrow"),
        dep_arrow: Name::dotted("Lean.Parser.Term.depArrow"),
        app: Name::dotted("Lean.Parser.Term.app"),
        sort: Name::dotted("Lean.Parser.Term.sort"),
        type_: Name::dotted("Lean.Parser.Term.type"),
        prop: Name::dotted("Lean.Parser.Term.prop"),
        // The description types `mkParserOfConstantUnsafe` also accepts (`Init/Prelude.lean`).
        parser_descr: Name::dotted("Lean.ParserDescr"),
        trailing_parser_descr: Name::dotted("Lean.TrailingParserDescr"),
    })
}

/// The default priority (`eval_prio default`).
pub const DEFAULT_PRIO: Prio = 1000;

const UNEXPECTED_TYPE: &str =
    "(`ParserDescr`, `TrailingParserDescr`, `Parser` or `TrailingParser` expected)";

/// A parser attribute of a declaration: its instance (`attrKind attr`), the attribute
/// (`Lean.Parser.Attr.simple`: `ident (priorityParser <|> ident)?`) and the category.
pub struct ParserAttr<'s> {
    /// The `attrInstance`.
    pub inst: &'s Syntax,
    /// The attribute.
    pub attr: &'s Syntax,
    /// The attribute's name.
    pub name: Name,
    /// The category it registers in.
    pub cat: Name,
}

/// The category of a parser attribute: `<cat>_parser` for a category of the environment.
pub fn parser_attribute_category(env: &dyn CommandEnv, attr: &Name) -> Option<Name> {
    if !attr.is_atomic() {
        return None;
    }
    let s = attr.last_str()?;
    let cat = Name::mk_simple(s.strip_suffix("_parser")?);
    env.category(&cat).map(|_| cat)
}

/// The attribute instances of a declaration's modifiers (`declModifiers`, argument 1:
/// `optional Term.attributes`, `"@[" sepBy1 attrInstance ", " "]"`).
pub fn attribute_instances(decl: &Syntax) -> Vec<&Syntax> {
    let k = kinds();
    decl.get_arg(0)
        .get_arg(1)
        .get_args()
        .first()
        .map(|a| {
            a.get_arg(1)
                .get_args()
                .iter()
                .filter(|x| x.is_of_kind(&k.attr_instance))
                .collect()
        })
        .unwrap_or_default()
}

/// The parser attributes among the declaration's attributes, in order.
pub fn parser_attrs<'s>(env: &dyn CommandEnv, decl: &'s Syntax) -> Vec<ParserAttr<'s>> {
    let k = kinds();
    attribute_instances(decl)
        .into_iter()
        .filter_map(|inst| {
            let attr = inst.get_arg(1);
            if !attr.is_of_kind(&k.attr_simple) {
                return None;
            }
            let name = attr.get_arg(0).get_id().erase_macro_scopes();
            parser_attribute_category(env, &name).map(|cat| ParserAttr {
                inst,
                attr,
                name,
                cat,
            })
        })
        .collect()
}

/// `toAttributeKind` (`Lean/Elab/Attributes.lean` line 38): global, scoped in the current
/// namespace, local; `scoped` outside a namespace is an error.
fn attribute_kind(env: &dyn CommandEnv, inst: &Syntax) -> HandlerResult<AttrKind> {
    match attr_kind_of(inst.get_arg(0), env.curr_namespace()) {
        AttrKind::Scoped(_) if env.curr_namespace().is_anonymous() => {
            elab_error(super::super::syntax_cmd::SCOPED_OUTSIDE_NAMESPACE)
        }
        AttrKind::Scoped(_) => Ok(AttrKind::Scoped(env.curr_namespace().clone())),
        other => Ok(other),
    }
}

/// `Attribute.Builtin.getPrio` of the attribute after `elabAttr`'s `expandMacros`
/// (`getAttrParamOptPrio`, `Lean/Attributes.lean` line 153): no argument is the default 1000;
/// a priority with the macros of the category `prio` expanded is a numeral (`evalPrio`:
/// `500`, `high`, `default + 1`); an identifier is no numeral (an error).
fn attribute_prio(attr: &Syntax) -> HandlerResult<Prio> {
    match attr.get_arg(1).get_args().first() {
        None => Ok(DEFAULT_PRIO),
        Some(p) if p.is_ident() => elab_error("Unexpected attribute argument: Expected a priority"),
        Some(p) => eval_prio(p),
    }
}

/// What `mkParserOfConstant` makes of the declaration (decided once for all its attributes).
pub enum ParserOfConstant<'d> {
    /// A constant of type `Parser` or `TrailingParser`, evaluated.
    Parser(&'d ParserDef),
    /// Lean throws "unexpected parser type at `decl`": its type is another one.
    Rejected,
    /// The port does not decide (the reason).
    Undecided(String),
}

/// The verdict of `mkParserOfConstant` on a definition the evaluator did not classify as
/// parser-typed, from its binders and its written type (the type is taken syntactically:
/// a definition with binders has a function type; a written type is the constant it resolves
/// to, an application, an arrow, a sort, or a local of the definition's context that becomes
/// a binder).
pub fn verdict_of_other(
    env: &dyn CommandEnv,
    ns: &Name,
    has_binders: bool,
    ty: Option<&Syntax>,
) -> ParserOfConstant<'static> {
    if has_binders {
        return ParserOfConstant::Rejected;
    }
    match ty {
        Some(t) => written_type_verdict(env, ns, t),
        None => ParserOfConstant::Undecided(
            "a parser attribute on a definition without a type whose inferred type the port does not know".to_owned(),
        ),
    }
}

fn written_type_verdict(env: &dyn CommandEnv, ns: &Name, t: &Syntax) -> ParserOfConstant<'static> {
    let k = kinds();
    if t.is_ident() {
        let id = t.get_id().erase_macro_scopes();
        let found = resolve_global_in(env, ns, &id);
        let consts: Vec<&Name> = found
            .iter()
            .filter(|(_, projs)| projs.is_empty())
            .map(|(n, _)| n)
            .collect();
        return match consts.as_slice() {
            [c] if *c == &k.parser_descr || *c == &k.trailing_parser_descr => {
                ParserOfConstant::Undecided(format!(
                    "a parser attribute on a definition of type {c} (the description is not evaluated from source)"
                ))
            }
            [_] => ParserOfConstant::Rejected,
            // A local of the context (a section variable or an auto-bound implicit, a binder
            // of the definition once elaborated) or a field access (an application).
            [] => ParserOfConstant::Rejected,
            _ => ParserOfConstant::Undecided(format!(
                "a parser attribute on a definition of the ambiguous type {id}"
            )),
        };
    }
    let kind = t.get_kind();
    if kind == k.paren {
        return written_type_verdict(env, ns, t.get_arg(1));
    }
    if [&k.arrow, &k.dep_arrow, &k.app, &k.sort, &k.type_, &k.prop].contains(&&kind) {
        return ParserOfConstant::Rejected;
    }
    ParserOfConstant::Undecided(format!(
        "a parser attribute on a definition whose type is a term of kind {kind}"
    ))
}

/// **`ParserAttribute.add`** for each parser attribute of the declaration `decl_name`
/// (`elabAttr` first): the registrations, and the errors Lean logs for the attributes it
/// rejects.
pub fn parser_registrations(
    env: &dyn CommandEnv,
    attrs: &[ParserAttr<'_>],
    decl_name: &Name,
    parser: &ParserOfConstant<'_>,
) -> HandlerResult<(Vec<ParserRegistration>, Vec<String>)> {
    let mut regs = Vec::new();
    let mut errors = Vec::new();
    for a in attrs {
        match add_one(env, a, decl_name, parser) {
            Ok(reg) => regs.push(reg),
            Err(HandlerError::Elab(m)) => errors.push(m.text),
            Err(e @ HandlerError::NotImplemented(_)) => return Err(e),
        }
    }
    Ok((regs, errors))
}

fn add_one(
    env: &dyn CommandEnv,
    a: &ParserAttr<'_>,
    decl_name: &Name,
    parser: &ParserOfConstant<'_>,
) -> HandlerResult<ParserRegistration> {
    // `elabAttr`: the kind, then the syntax with its macros expanded.
    let attr_kind = attribute_kind(env, a.inst)?;
    #[allow(unused_mut)]
    let mut prio = attribute_prio(a.attr)?;
    #[cfg(feature = "instrument-faults")]
    if super::super::has_fault(env, super::super::CommandFault::PdefPrioDropped) {
        prio = DEFAULT_PRIO;
    }
    // `mkParserOfConstant`.
    let def = match parser {
        ParserOfConstant::Parser(def) if def.sig.params.is_empty() => *def,
        ParserOfConstant::Parser(_) | ParserOfConstant::Rejected => {
            return elab_error(format!(
                "unexpected parser type at `{decl_name}` {UNEXPECTED_TYPE}"
            ));
        }
        ParserOfConstant::Undecided(r) => return not_implemented(r.clone()),
    };
    // The kind and precedences of the parser's outer node (`GD.Walk.topNode`, the fields of
    // the dump's `parser` record).
    let Some((kind, prec, lhs_prec)) = def.record.body.as_ref().and_then(top_node) else {
        return not_implemented(format!(
            "the parser attribute `{}` on {decl_name}, whose value has no node at its top",
            a.name
        ));
    };
    Ok(ParserRegistration {
        cat: a.cat.clone(),
        decl: def.sig.name.clone(),
        kind,
        leading: !def.sig.trailing,
        prec: prec.and_then(|p| Prec::try_from(p).ok()).unwrap_or(0),
        lhs_prec: lhs_prec.and_then(|p| Prec::try_from(p).ok()),
        prio,
        attr_kind,
        tree: Arc::new(DescrTree::Parser {
            decl: def.sig.name.clone(),
        }),
    })
}
