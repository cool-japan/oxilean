//! **Batteries' `alias name := target`** (wave W11, step S4b, entry 6): the synonym of a
//! parser-typed constant.
//!
//! The command is Batteries' (`Batteries/Tactic/Alias.lean`, lines 166-231 at the pinned
//! commit; its kind `Batteries.Tactic.Alias.alias`):
//!
//! ```text
//! elab (name := alias) mods:declModifiers "alias " alias:ident " := " nameStx:ident : command
//! ```
//!
//! It resolves `nameStx` (`realizeAliasTarget`, lines 146-155: `realizeGlobalConstNoOverload`
//! in the ambient scope, and when that throws, once more with the current namespace extended by
//! `declNamespace? alias` (lines 134-139: the prefix of the alias's name, unless it starts with
//! `_root_` or has none); the first error is the one reported), takes the target's
//! `ConstantVal` (so **the alias has the target's type**), names the new constant with
//! `mkDeclName (← getCurrNamespace) declMods alias.getId` (the modifiers' visibility:
//! [`super::decl::decl_names`]), checks `checkNotAlreadyDeclared` and adds a definition whose
//! value is `mkConst target`. The check is the port `super::decl` holds for parser definitions
//! (step S4v, fourth run): in mode N the other form of the name is Lean's refusal and a name the
//! declaration set lacks is asked of the predicate of generated names
//! ([`crate::env::generated`], site `AliasName`), so an alias under a name Lean generated, a
//! reserved name or an inherited field is the named gap (real Lean: `use/u_gen_*.lean`).
//!
//! What the parser can see of that: when the target is a `ParserDescr` or
//! `TrailingParserDescr` constant ([`CommandEnv::parser_const_type`]), the alias is a
//! description constant of the same type whose value refers to the target
//! ([`DescrTree::Ref`]: what the grammar dump writes for it, `{"c":"ref","decl":target}`), so a
//! later `syntax` naming the alias, here or in an importer, builds the target's parser. Every
//! other target declares a constant the parser never reads (the context tracker declares its
//! name, [`crate::env::context`]). An alias of a `Parser` / `TrailingParser` constant would need
//! the definition record of a constant whose value is another constant: not implemented (a
//! named outcome). The second resolution Lean makes for a non-theorem target with exporting on
//! (`Lean.withExporting (isExporting := declMods.isInferredPublic env)`, line 175) fails only
//! when the target is private and the alias is not: that case is not implemented either.

use super::super::env::CommandEnv;
use super::super::names::{is_private_name, name_prefixes};
use super::super::outcome::{
    elab_error, not_implemented, CommandEffect, ConstValue, DeclaredConst, HandlerResult, Outcome,
};
use super::decl::{decl_names, is_private_decl};
use super::elab::resolve_global_in;
use crate::grammar::DescrTree;
use crate::name::{Name, NameView};
use crate::syntax::{Preresolved, Syntax};
use std::sync::{Arc, OnceLock};

/// The kind of Batteries' `alias` command (`elab (name := alias)` in the namespace
/// `Batteries.Tactic.Alias`).
pub fn alias_kind() -> &'static Name {
    static CELL: OnceLock<Name> = OnceLock::new();
    CELL.get_or_init(|| Name::dotted("Batteries.Tactic.Alias.alias"))
}

/// `declNamespace?` (`Batteries/Tactic/Alias.lean`, lines 134-139): the prefix of the alias's
/// name without macro scopes, unless the name starts with `_root_` or is atomic.
fn decl_namespace(alias: &Name) -> Option<Name> {
    if Name::mk_simple("_root_").is_prefix_of(alias) {
        return None;
    }
    match alias.extract_macro_scopes().name.view() {
        NameView::Str(pre, _) if !pre.is_anonymous() => Some(pre.clone()),
        _ => None,
    }
}

/// `realizeGlobalConstNoOverload` of the identifier `target` in the namespace `ns`
/// (`preprocessSyntaxAndResolve`: the pre-resolved declarations without fields when there are
/// any; else `resolveGlobalName`, `filterFieldList`, `ensureNoOverload`).
fn resolve_const(env: &dyn CommandEnv, ns: &Name, target: &Syntax) -> HandlerResult<Name> {
    let Syntax::Ident(id) = target else {
        return elab_error("expected identifier");
    };
    let pre: Vec<Name> = id
        .preresolved
        .iter()
        .filter_map(|p| match p {
            Preresolved::Decl(n, fields) if fields.is_empty() => Some(n.clone()),
            _ => None,
        })
        .collect();
    let found: Vec<Name> = if pre.is_empty() {
        let all = resolve_global_in(env, ns, &id.val);
        let consts: Vec<Name> = all
            .into_iter()
            .filter(|(_, fields)| fields.is_empty())
            .map(|(n, _)| n)
            .collect();
        if consts.is_empty() {
            // `throwUnknownConstantAt` (`Lean/Exception.lean`): Lean 4.37's text.
            return elab_error(format!("Unknown constant `{}`", id.val));
        }
        consts
    } else {
        pre
    };
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => elab_error(format!(
            "Ambiguous identifier `{}`; possible interpretations: [{}]",
            id.val,
            found
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// `realizeAliasTarget` (`Batteries/Tactic/Alias.lean`, lines 146-155).
fn realize_alias_target(
    env: &dyn CommandEnv,
    alias: &Name,
    target: &Syntax,
) -> HandlerResult<Name> {
    let curr = env.curr_namespace().clone();
    match resolve_const(env, &curr, target) {
        Ok(n) => Ok(n),
        Err(first) => {
            let Some(ns) = decl_namespace(alias) else {
                return Err(first);
            };
            resolve_const(env, &curr.append(&ns), target).map_err(|_| first)
        }
    }
}

/// **The handler of Batteries' `alias name := target`** (see the module documentation).
pub fn elab_alias(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match alias(env, stx) {
        Ok(o) => o,
        Err(e) => e.into_outcome(),
    }
}

fn alias(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Outcome> {
    let mods = stx.get_arg(0);
    let alias_stx = stx.get_arg(2);
    let target_stx = stx.get_arg(4);
    let written = alias_stx.get_id().clone();
    let target = realize_alias_target(env, &written, target_stx)?;
    let private = is_private_decl(env, mods.get_arg(2));
    let (_, full) = decl_names(env, &written, private);
    let Some(ty) = env.parser_const_type(&target) else {
        // A constant the parser never reads.
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    };
    #[cfg(feature = "instrument-faults")]
    if super::super::has_fault(env, super::super::CommandFault::AliasOfDescrDropped) {
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    }
    if !ty.is_descr {
        return not_implemented(format!(
            "an alias of the parser constant '{target}' (type `Parser` / `TrailingParser`: the definition record of a constant whose value is another constant is not built)"
        ));
    }
    if is_private_name(&target) && !private {
        return not_implemented(format!(
            "an alias that is not private of the private description '{target}' (Lean resolves the target again with exporting on)"
        ));
    }
    if env.contains(&full) {
        // `checkNotAlreadyDeclared` (`Lean/Elab/DeclModifiers.lean:29-55`).
        return elab_error(format!("'{full}' has already been declared"));
    }
    // The rest of `checkNotAlreadyDeclared declName` (`Batteries/Tactic/Alias.lean`, line 208,
    // after `mkDeclName` at line 190, which runs `checkIfShadowingStructureField`) where the
    // declaration set is a lower bound (mode N; step S4v, fourth run): the other form of the
    // name (a private declaration of that user name, a non-private one for a private alias) is
    // Lean's refusal, and a name the set lacks is a conclusion from absence
    // ([`crate::env::generated::AbsentSite::AliasName`]): a name Lean generated (`S.rec`
    // below a structure, `f.match_1` below a definition), a reserved name (`Nat.pred.eq_def`)
    // or an inherited field is the named gap, never a known state Lean does not have. Real
    // Lean: `tests/fixtures/frontend/batteries_alias/use/u_gen_*.lean`.
    #[cfg(feature = "instrument-faults")]
    let checked = !super::super::has_fault(env, super::super::CommandFault::AliasNameUnchecked);
    #[cfg(not(feature = "instrument-faults"))]
    let checked = true;
    if checked {
        super::decl::check_not_already_declared(
            env,
            &full,
            crate::env::generated::AbsentSite::AliasName,
        )?;
    }
    // `Term.applyAttributes declName declMods.attrs` on the new constant
    // (`Batteries/Tactic/Alias.lean`, line 217): a parser attribute runs `ParserAttribute.add`
    // (`mkParserOfConstant` of the alias, `Lean/Parser/Extension.lean`, lines 612-616), which the
    // port does not build for a description constant (as for a definition of type
    // `ParserDescr` with a parser attribute): a named gap. The other attributes leave the parser
    // state alone; `@[macro k]` and `@[command_elab k]` are rules the driver reads itself.
    if let Some(a) = super::attr::parser_attrs(env, stx).first() {
        return not_implemented(format!(
            "the parser attribute `{}` on the alias '{full}' (`Term.applyAttributes` registers the description)",
            a.name
        ));
    }
    let mut namespaces = name_prefixes(&full);
    namespaces.reverse();
    Ok(Outcome::NoParserEffect(CommandEffect {
        namespaces,
        constants: vec![DeclaredConst {
            name: full,
            value: ConstValue::Descr {
                trailing: !ty.leading,
                tree: Arc::new(DescrTree::Ref { decl: target }),
            },
        }],
        ..CommandEffect::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decl_namespace_is_batteries() {
        assert_eq!(
            decl_namespace(&Name::dotted("A.B.c")),
            Some(Name::dotted("A.B"))
        );
        assert_eq!(decl_namespace(&Name::mk_simple("c")), None);
        assert_eq!(decl_namespace(&Name::dotted("_root_.A.c")), None);
    }
}
