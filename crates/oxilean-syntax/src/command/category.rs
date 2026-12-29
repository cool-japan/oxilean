//! **`Lean.Elab.Command.elabDeclareSyntaxCat`** (`Lean/Elab/Syntax.lean`, lines 308-323) with
//! **`declareSyntaxCatQuotParser`** (lines 294-306).
//!
//! `declare_syntax_cat c (behavior := b)`:
//!
//! 1. `registerParserCategory env (c ++ "_parser") c b (Lean.Parser.Category ++ c)`: a global
//!    category entry (an error if the category exists) and the attribute `c_parser`;
//! 2. the quotation parser: `@[term_parser] public meta def c.quot : ParserDescr :=
//!    node Lean.Parser.Term.quot maxPrec (node (c ++ quot) maxPrec ("`(" ++ last c ++ "| " >>
//!    cat c 0 >> ")"))`, declared in the current namespace, registered globally at the default
//!    priority (only when the last component of `c` is a string);
//! 3. `public meta def _root_.Lean.Parser.Category.c : Lean.Parser.Category := {}`.
//!
//! Steps 2 and 3 are `def` commands of their own (`elabCommand`): each runs
//! `checkNotAlreadyDeclared`, and a refused one logs its error and leaves the rest of the
//! command in force (step S4v, fourth run; `declares`). Step 3 names its constant below
//! `_root_`, so `ensureValidNamespace` refuses it for a category whose name has macro scopes or
//! a component `_root_` (step S4w, part B, entry S4w-72, by reading).

use super::env::CommandEnv;
use super::names::name_prefixes;
use super::outcome::{
    elab_error, AttrKind, CategoryRegistration, CommandEffect, ConstValue, DeclaredConst,
    HandlerResult, Outcome, ParserRegistration,
};
use crate::grammar::DescrTree;
use crate::name::{Name, NameView};
use crate::parser::{LeadingIdentBehavior, MAX_PREC};
use crate::syntax::Syntax;
use std::sync::Arc;

/// The node kind of `declare_syntax_cat`.
pub fn syntax_cat_kind() -> Name {
    Name::dotted("Lean.Parser.Command.syntaxCat")
}

fn behavior_of(stx: &Syntax) -> LeadingIdentBehavior {
    // `optional (" (" nonReservedSymbol "behavior" " := " (catBehaviorBoth <|> catBehaviorSymbol)
    // ")")`.
    if stx.is_none() {
        LeadingIdentBehavior::Default
    } else if stx
        .get_arg(3)
        .is_of_kind(&Name::dotted("Lean.Parser.Command.catBehaviorBoth"))
    {
        LeadingIdentBehavior::Both
    } else {
        LeadingIdentBehavior::Symbol
    }
}

/// `declareSyntaxCatQuotParser catName`, in the current namespace.
pub fn quot_parser(env: &dyn CommandEnv, cat_name: &Name) -> Option<ParserRegistration> {
    let NameView::Str(_, suffix) = cat_name.view() else {
        return None;
    };
    let quot_symbol = format!("`({suffix}| ");
    let name = cat_name.append(&Name::mk_simple("quot"));
    let andthen = |p: DescrTree, q: DescrTree| DescrTree::Binary {
        alias: Name::mk_simple("andthen"),
        p: Box::new(p),
        q: Box::new(q),
    };
    let quot_kind = Name::dotted("Lean.Parser.Term.quot");
    let tree = DescrTree::Node {
        kind: quot_kind.clone(),
        prec: MAX_PREC,
        p: Box::new(DescrTree::Node {
            kind: name.clone(),
            prec: MAX_PREC,
            p: Box::new(andthen(
                DescrTree::Symbol { val: quot_symbol },
                andthen(
                    DescrTree::Cat {
                        cat: cat_name.clone(),
                        prec: 0,
                    },
                    DescrTree::Symbol { val: ")".into() },
                ),
            )),
        }),
    };
    // `def $(mkIdent name)` in the current namespace: a name below `_root_` is the constant
    // without it (`mkDeclName`; step S4w, part B, entry S4w-78; real Lean: `p11_cat_root`).
    let root = Name::mk_simple("_root_");
    let decl = if root.is_prefix_of(&name) {
        name.replace_prefix(&root, &Name::anonymous())
    } else {
        env.curr_namespace().append(&name)
    };
    Some(ParserRegistration {
        cat: Name::mk_simple("term"),
        decl,
        kind: quot_kind,
        leading: true,
        prec: MAX_PREC,
        lhs_prec: None,
        prio: 1000,
        attr_kind: AttrKind::Global,
        tree: Arc::new(tree),
    })
}

/// Whether a `def` that `declare_syntax_cat` elaborates as a command of its own declares its
/// name: `checkNotAlreadyDeclared` (`Lean/Elab/DeclModifiers.lean:29-55`, the port of
/// `super::pdef::decl`; where the declaration set is a lower bound, mode N). A refusal is
/// Lean's error, logged by the `elabCommand` that runs the `def` (`Lean/Elab/Command.lean`),
/// so the command goes on; a free name is asked of the predicate of generated names
/// ([`crate::env::generated::AbsentSite::DeclName`]). Step S4v, fourth run (real Lean:
/// `pl_gen_catquot`, `pl_gen_catquotpriv`: after `def foocat.quot` or `private def
/// foocat.quot`, `declare_syntax_cat foocat` refuses the quotation parser and `` `(foocat| x)``
/// is read by `Lean.Parser.Term.dynamicQuot`).
fn declares(env: &dyn CommandEnv, name: &Name, effect: &mut CommandEffect) -> HandlerResult<bool> {
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::CategoryDeclsUnchecked) {
        return Ok(true);
    }
    match super::pdef::decl::check_not_already_declared(
        env,
        name,
        crate::env::generated::AbsentSite::DeclName,
    ) {
        Ok(()) => Ok(true),
        Err(super::outcome::HandlerError::Elab(message)) => {
            effect.errors.push(message.text);
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// The registrations of `declare_syntax_cat`.
pub fn syntax_cat_effect(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<CommandEffect> {
    if !(stx.is_of_kind(&syntax_cat_kind()) && stx.get_num_args() == 4) {
        return elab_error("unsupported syntax (not `declare_syntax_cat`)");
    }
    let cat_name = stx.get_arg(2).get_id().clone();
    if env.category(&cat_name).is_some() {
        return elab_error(format!(
            "parser category '{cat_name}' has already been defined"
        ));
    }
    let category = CategoryRegistration {
        name: cat_name.clone(),
        decl_name: Name::dotted("Lean.Parser.Category").append(&cat_name),
        behavior: behavior_of(stx.get_arg(3)),
        attr_name: cat_name.append_after("_parser"),
    };
    let mut effect = CommandEffect::default();
    if let Some(quot) = quot_parser(env, &cat_name) {
        // `elabCommand` of the quotation parser's `def` (line 306) runs
        // `checkNotAlreadyDeclared` (step S4v, fourth run): a refused name logs Lean's error,
        // the attribute `term_parser` is never applied (a quotation of the category is then
        // read by `Lean.Parser.Term.dynamicQuot`), and the command goes on.
        let written = cat_name.append(&Name::mk_simple("quot"));
        if let Some(issue) = crate::env::context::refused_root_name(&written) {
            effect.errors.push(issue.to_string());
        } else if declares(env, &quot.decl, &mut effect)? {
            effect.constants.push(DeclaredConst {
                name: quot.decl.clone(),
                value: ConstValue::Descr {
                    trailing: false,
                    tree: quot.tree.clone(),
                },
            });
            effect.parsers.push(quot);
        }
    }
    // The category's constant (`elabCommand cmd`, line 323): the same check; the category
    // registered at line 320 stays.
    let rooted = Name::mk_simple("_root_").append(&category.decl_name);
    if let Some(issue) = crate::env::context::refused_root_name(&rooted) {
        effect.errors.push(issue.to_string());
    } else if declares(env, &category.decl_name, &mut effect)? {
        effect.constants.push(DeclaredConst {
            name: category.decl_name.clone(),
            value: ConstValue::Category,
        });
    }
    for c in &effect.constants {
        for ns in name_prefixes(&c.name).into_iter().rev() {
            if !effect.namespaces.contains(&ns) {
                effect.namespaces.push(ns);
            }
        }
    }
    effect.categories.push(category);
    Ok(effect)
}

/// **`elabDeclareSyntaxCat`**.
pub fn elab_declare_syntax_cat(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match syntax_cat_effect(env, stx) {
        Ok(effect) => Outcome::Registered(effect),
        Err(e) => e.into_outcome(),
    }
}
