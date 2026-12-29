//! **Commands around a syntax-defining command** (task 4.3, C-j and C-k): `scoped[NS] …`,
//! `with_weak_namespace NS …` and `… in …`. Each unwraps the command it carries, puts it in the
//! scope Lean elaborates it in ([`ScopeEnv`]) and hands it to the registry's handler of its kind.
//!
//! * `scoped[NS] cmd` (Mathlib, `Mathlib/Tactic/ScopedNS.lean`, line 36: `syntax (name :=
//!   scopedNS) (docComment)? (Parser.Term.attributes)? "scoped" "[" ident "] " command`) has no
//!   elaborator; its eight `macro_rules` (seven in `Mathlib/Tactic/ScopedNS.lean`, lines 37-59,
//!   one in `Mathlib/Util/Notation3.lean`, lines 683-686; no other file of Mathlib or its packages
//!   has one) rewrite it to `with_weak_namespace _root_.NS (…)` ([`scoped_ns_arm`]). A command no
//!   rule accepts is an error ("unexpected syntax"): nothing is registered.
//! * `with_weak_namespace ns cmd`: two parsers read this text. The toolchain's
//!   (`Lean/Parser/Command.lean`, line 378, node kind `Lean.Parser.Command.withWeakNamespace`,
//!   elaborated by `elabWithWeakNamespace`, `Lean/Elab/Command/WithWeakNamespace.lean`, lines
//!   26-37) and Mathlib's (`Mathlib/Util/WithWeakNamespace.lean`, lines 36-45, node kind
//!   `Lean.Elab.Command.commandWith_weak_namespace__`) do the same: `cmd` elaborated with the
//!   current namespace `resolveNamespace old ns` (`_root_` is the root: `scoped[NS]` therefore
//!   names NS absolutely) and NS registered as a namespace; nothing is activated, so a `scoped`
//!   entry it registers is in force afterwards only where NS is active. With Mathlib imported
//!   the text parses to a `choice` of both (Mathlib's first), see the next item; the expansion of
//!   `scoped[NS]` builds Mathlib's node.
//! * `choice` of commands (`elabChoice`, `Lean/Elab/BuiltinCommand.lean`, lines 275-286): only the
//!   first alternative is elaborated (`elabCommand` logs every exception of it, so
//!   `elabChoiceAux` never tries the next one; `tests/fixtures/with_weak_namespace_choice.lean`).
//! * `C₁ in C₂` (`expandInCmd`, `Lean/Elab/BuiltinCommand.lean`, lines 555-565): `section C₁
//!   end_local_scope 1 C₂ end`; every command of the chain is elaborated in the scope the earlier
//!   prefixes leave ([`CommandEnv::scope_after_prefixes`]), a syntax-defining prefix by its
//!   handler (its non-local registrations stay), see [`elab_in`]; chains `C₁ in C₁' in C₂` are
//!   unwrapped at once.

use super::env::CommandEnv;
use super::layer::LayerEnv;
use super::outcome::{AttrKind, CommandEffect, NotImplemented, Outcome};
use super::scope::ScopeEnv;
use super::Registry;
use crate::env::context::resolve_namespace_relative;
use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::OnceLock;

struct Kinds {
    scoped_ns: Name,
    with_weak_namespace: Name,
    with_weak_namespace_lean: Name,
    in_: Name,
    notation: Name,
    mixfix: Name,
    notation3: Name,
    attribute: Name,
    mixfix_kinds: [Name; 5],
    attr_kind: Name,
    scoped: Name,
    attr_instance: Name,
    attr_simple: Name,
    root: Name,
    unsuppress_compilation: Name,
}

fn w_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        scoped_ns: Name::dotted("Mathlib.Tactic.scopedNS"),
        with_weak_namespace: Name::dotted("Lean.Elab.Command.commandWith_weak_namespace__"),
        with_weak_namespace_lean: Name::dotted("Lean.Parser.Command.withWeakNamespace"),
        in_: Name::dotted("Lean.Parser.Command.in"),
        notation: Name::dotted("Lean.Parser.Command.notation"),
        mixfix: Name::dotted("Lean.Parser.Command.mixfix"),
        notation3: Name::dotted("Mathlib.Notation3.notation3"),
        attribute: Name::dotted("Lean.Parser.Command.attribute"),
        mixfix_kinds: [
            Name::dotted("Lean.Parser.Command.prefix"),
            Name::dotted("Lean.Parser.Command.infix"),
            Name::dotted("Lean.Parser.Command.infixl"),
            Name::dotted("Lean.Parser.Command.infixr"),
            Name::dotted("Lean.Parser.Command.postfix"),
        ],
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
        scoped: Name::dotted("Lean.Parser.Term.scoped"),
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
        root: Name::mk_simple("_root_"),
        unsuppress_compilation: Name::mk_simple("commandUnsuppress_compilationIn_"),
    })
}

/// The node kind of `scoped[NS]`.
pub fn scoped_ns_kind() -> &'static Name {
    &w_kinds().scoped_ns
}

/// The node kind of Mathlib's `with_weak_namespace` (the one `scoped[NS]` expands to).
pub fn with_weak_namespace_kind() -> &'static Name {
    &w_kinds().with_weak_namespace
}

/// The node kind of the toolchain's `with_weak_namespace` (`Lean.Parser.Command.withWeakNamespace`).
pub fn with_weak_namespace_lean_kind() -> &'static Name {
    &w_kinds().with_weak_namespace_lean
}

/// The node kind of Mathlib's `unsuppress_compilation (" in " command)?`.
pub fn unsuppress_compilation_kind() -> &'static Name {
    &w_kinds().unsuppress_compilation
}

/// The node kind of `… in …`.
pub fn in_kind() -> &'static Name {
    &w_kinds().in_
}

/// What the `macro_rules` of `scoped[NS]` make of a command.
#[derive(Clone, Debug)]
pub enum ScopedNsArm {
    /// `notation`, a mixfix command or `notation3` (ScopedNS.lean lines 38-56, Notation3.lean
    /// lines 684-686): the command with the outer documentation and attributes and the attribute
    /// kind `scoped`, inside `with_weak_namespace _root_.NS`.
    Command(Syntax),
    /// `attribute [a, …] ids` (ScopedNS.lean lines 57-59): `attribute [scoped a, …] ids` inside
    /// `with_weak_namespace _root_.NS`; the names of the simple attributes.
    Attribute(Vec<Name>),
    /// No rule matches.
    None,
}

/// The inner command carries no documentation, no attributes and no attribute kind of its own
/// (the quotation patterns name none of the three: an empty optional node, `Syntax.matchesNull
/// 0`, and the `attrKind` node with an empty optional).
fn bare_head(cmd: &Syntax) -> bool {
    let k = w_kinds();
    cmd.get_arg(0).matches_null(0)
        && cmd.get_arg(1).matches_null(0)
        && cmd.get_arg(2).is_of_kind(&k.attr_kind)
        && cmd.get_arg(2).get_arg(0).matches_null(0)
}

/// `scoped` as `Term.attrKind`.
fn scoped_attr_kind() -> Syntax {
    let k = w_kinds();
    Syntax::mk_node(
        k.attr_kind.clone(),
        vec![Syntax::mk_null_node(vec![Syntax::mk_node(
            k.scoped.clone(),
            vec![Syntax::mk_atom("scoped")],
        )])],
    )
}

/// **The `macro_rules` of `scoped[NS]`**, in Mathlib's order (`Mathlib/Tactic/ScopedNS.lean`,
/// lines 38-59; `Mathlib/Util/Notation3.lean`, lines 684-686). The arms are disjoint (each names
/// the node kind of the inner command, the mixfix arms the kind of its keyword), so the order
/// in which Lean tries them does not matter.
pub fn scoped_ns_arm(stx: &Syntax) -> ScopedNsArm {
    let k = w_kinds();
    let cmd = stx.get_arg(6);
    let doc = stx.get_arg(0);
    let attrs = stx.get_arg(1);
    let command_arm = |cmd: &Syntax| {
        ScopedNsArm::Command(
            cmd.set_arg(0, doc.clone())
                .set_arg(1, attrs.clone())
                .set_arg(2, scoped_attr_kind()),
        )
    };
    if cmd.is_of_kind(&k.notation) && cmd.get_num_args() == 10 && bare_head(cmd) {
        // Line 38: `$[$doc]? $(attr)? scoped[$ns] notation $(prec)? $(n)? $(prio)? $sym* => $t`.
        return command_arm(cmd);
    }
    if cmd.is_of_kind(&k.mixfix)
        && cmd.get_num_args() == 10
        && bare_head(cmd)
        && k.mixfix_kinds.iter().any(|m| cmd.get_arg(3).is_of_kind(m))
    {
        // Lines 41-56: `$mk:prefix`, `$mk:infix`, `$mk:infixl`, `$mk:infixr`, `$mk:postfix`,
        // each `$prec $(n)? $(prio)? $sym => $t`.
        return command_arm(cmd);
    }
    if cmd.is_of_kind(&k.notation3) && cmd.get_num_args() == 11 && bare_head(cmd) {
        // Notation3.lean line 684.
        return command_arm(cmd);
    }
    if cmd.is_of_kind(&k.attribute)
        && cmd.get_num_args() == 5
        && doc.matches_null(0)
        && attrs.matches_null(0)
    {
        // Line 57: `scoped[$ns] attribute [$[$attr:attr],*] $ids*`: every element an
        // `attrInstance` whose own attribute kind is empty (the quotation's `$attr:attr` sits in
        // the `attr` position of an `attrInstance` with an empty `attrKind`); eraseAttr does not
        // match. The 163 `scoped[NS] attribute` commands of the corpus all take this arm; none
        // has an element with an attribute kind of its own, so the rejection is not exercised.
        let mut names = Vec::new();
        for (i, el) in cmd.get_arg(2).get_args().iter().enumerate() {
            if i % 2 == 1 {
                continue;
            }
            if !(el.is_of_kind(&k.attr_instance)
                && el.get_arg(0).is_of_kind(&k.attr_kind)
                && el.get_arg(0).get_arg(0).matches_null(0))
            {
                return ScopedNsArm::None;
            }
            let attr = el.get_arg(1);
            if attr.is_of_kind(&k.attr_simple) {
                // Without macro scopes, as Lean looks the attribute up
                // (`Lean/Elab/Attributes.lean`, line 60).
                names.push(attr.get_arg(0).get_id().erase_macro_scopes());
            }
        }
        return ScopedNsArm::Attribute(names);
    }
    ScopedNsArm::None
}

/// The command the `scoped[NS]` arm for `attribute` makes (ScopedNS.lean lines 57-59):
/// `attribute [scoped a, …] ids`, every element of the list given the attribute kind `scoped`.
pub fn scoped_attribute_command(cmd: &Syntax) -> Syntax {
    let list: Vec<Syntax> = cmd
        .get_arg(2)
        .get_args()
        .iter()
        .enumerate()
        .map(|(i, el)| {
            if i % 2 == 0 && el.is_of_kind(&w_kinds().attr_instance) {
                el.set_arg(0, scoped_attr_kind())
            } else {
                el.clone()
            }
        })
        .collect();
    cmd.set_arg(2, cmd.get_arg(2).set_args(list))
}

/// `rootNamespace ++ ns`, then `resolveNamespace old` of `withWeakNamespace`.
fn weak_namespace_of(env: &dyn CommandEnv, ns: &Name) -> Name {
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::ScopedNsRelative) {
        return resolve_namespace_relative(env.curr_namespace(), ns);
    }
    resolve_namespace_relative(env.curr_namespace(), &w_kinds().root.append(ns))
}

/// `registerNamespace ns` (the namespace and its prefixes, outermost first), before the
/// namespaces of the inner command.
fn with_registered(ns: &Name, outcome: Outcome) -> Outcome {
    let mut registered = Vec::new();
    let mut n = ns.clone();
    while !n.is_anonymous() {
        registered.push(n.clone());
        n = n.get_prefix();
    }
    registered.reverse();
    let add = |mut e: CommandEffect| {
        registered.append(&mut e.namespaces);
        e.namespaces = registered;
        e
    };
    match outcome {
        Outcome::Registered(e) => Outcome::Registered(add(e)),
        Outcome::NoParserEffect(e) => Outcome::NoParserEffect(add(e)),
        other => other,
    }
}

/// **`scoped[NS] cmd`** (wrapper handler): `None` when the registry has no handler for the
/// command the rule produces.
pub fn elab_scoped_ns(reg: &Registry, env: &dyn CommandEnv, stx: &Syntax) -> Option<Outcome> {
    if !(stx.is_of_kind(&w_kinds().scoped_ns)
        && stx.get_num_args() == 7
        && stx.get_arg(4).is_ident())
    {
        return Some(Outcome::ElabError("unsupported syntax".into()));
    }
    let ns = stx.get_arg(4).get_id().clone();
    match scoped_ns_arm(stx) {
        ScopedNsArm::None => Some(Outcome::ElabError(
            "unexpected syntax (no `macro_rules` of `scoped[NS]` matches)".into(),
        )),
        ScopedNsArm::Attribute(names) => {
            let ns = weak_namespace_of(env, &ns);
            let outcome = match names
                .iter()
                .find(|n| n.last_str().is_some_and(|s| s.ends_with("_parser")))
            {
                Some(n) => Outcome::NotImplemented(NotImplemented(format!(
                    "parser attribute `{n}` through `scoped[NS] attribute` (task 4.5)"
                ))),
                None => Outcome::NoParserEffect(CommandEffect::default()),
            };
            Some(with_registered(&ns, outcome))
        }
        ScopedNsArm::Command(inner) => {
            let ns = weak_namespace_of(env, &ns);
            let scoped = ScopeEnv::weak_namespace(env, ns.clone());
            let outcome = reg.handle(&scoped, &inner)?;
            Some(with_registered(&ns, outcome))
        }
    }
}

/// **`with_weak_namespace ns cmd`** (wrapper handler of both kinds): `elabWithWeakNamespace`
/// (`Lean/Elab/Command/WithWeakNamespace.lean`, lines 26-37) and Mathlib's elaborator
/// (`Mathlib/Util/WithWeakNamespace.lean`, lines 41-45), the same function.
pub fn elab_with_weak_namespace(
    reg: &Registry,
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> Option<Outcome> {
    if !(stx.get_num_args() == 3 && stx.get_arg(1).is_ident()) {
        return Some(Outcome::ElabError("unsupported syntax".into()));
    }
    let ns = resolve_namespace_relative(env.curr_namespace(), stx.get_arg(1).get_id());
    let scoped = ScopeEnv::weak_namespace(env, ns.clone());
    let outcome = reg.handle(&scoped, stx.get_arg(2))?;
    Some(with_registered(&ns, outcome))
}

/// **A `choice` of commands** (wrapper handler): `elabChoice` (`Lean/Elab/BuiltinCommand.lean`,
/// lines 275-286) elaborates the first alternative; an exception of it is logged by
/// `elabCommand`, so the others are never tried. Without alternatives `elabChoiceAux` throws
/// `unsupportedSyntax`, which `elabCommand` reports as "unexpected syntax".
pub fn elab_choice(reg: &Registry, env: &dyn CommandEnv, stx: &Syntax) -> Option<Outcome> {
    if stx.get_num_args() == 0 {
        return Some(Outcome::ElabError(
            "unexpected syntax (a `choice` without alternatives)".into(),
        ));
    }
    reg.handle(env, stx.get_arg(0))
}

/// **`C₁ in C₂`** (wrapper handler): `expandInCmd` (`Lean/Elab/BuiltinCommand.lean`, lines
/// 555-565) makes it `section C₁ end_local_scope 1 C₂ end`, so **every command of the chain is
/// elaborated**, each in the scope the earlier prefixes leave, and each in the environment the
/// earlier ones left ([`LayerEnv`]: the constants and categories they declared):
///
/// * a prefix the registry handles (a syntax-defining `C₁`: `syntax`, `notation`, `macro`,
///   `declare_syntax_cat`, a declaration, …) is handed to its handler; its global and scoped
///   registrations, categories, constants and namespaces stay after the `end`, its `local`
///   registrations end with the section (they are made before `end_local_scope 1`, so only the
///   section's state holds them; `tests/fixtures/command/in_prefix_cases.lean`). A prefix the
///   registry does not handle (`open`, `set_option`, `variable`, …) is a scope command: only the
///   scope it leaves matters ([`CommandEnv::scope_after_prefixes`]);
/// * the innermost `C₂`, when the registry handles it, keeps every registration, its `local`
///   ones included (`end_local_scope 1` cleared the section's `delimitsLocal`;
///   `tests/fixtures/command/in_scope_cases.lean`). When it has no handler (`#check`, …) it adds
///   nothing.
///
/// An exception of one of the commands is logged (`elabCommand` runs `withLogging`) and the
/// others' effects stay (the message joins [`CommandEffect::errors`]); the outcome is the error
/// when no command of the chain succeeded. A command that is not implemented makes the whole
/// chain not implemented. `None` when the registry handles neither the innermost command nor
/// any prefix (checked before any command is elaborated).
pub fn elab_in(reg: &Registry, env: &dyn CommandEnv, stx: &Syntax) -> Option<Outcome> {
    let k = w_kinds();
    let mut prefixes = Vec::new();
    let mut cur = stx;
    while cur.is_of_kind(&k.in_) && cur.get_num_args() == 3 {
        prefixes.push(cur.get_arg(0).clone());
        cur = cur.get_arg(2);
    }
    let inner_handled = reg.handles(cur);
    if !inner_handled && !prefixes.iter().any(|p| reg.handles(p)) {
        return None;
    }
    let mut layer = LayerEnv::new(env);
    let mut merged = CommandEffect::default();
    let mut errors: Vec<super::outcome::ElabMessage> = Vec::new();
    let mut succeeded = 0usize;
    for (i, prefix) in prefixes.iter().enumerate() {
        if !reg.handles(prefix) {
            continue;
        }
        let Some(outcome) = in_step(reg, &layer, &prefixes[..i], prefix) else {
            continue;
        };
        match outcome {
            Outcome::Registered(e) | Outcome::NoParserEffect(e) => {
                layer.apply(&e);
                merge_effect(&mut merged, without_local(e));
                succeeded += 1;
            }
            Outcome::ElabError(m) => errors.push(m),
            ni @ Outcome::NotImplemented(_) => return Some(ni),
        }
    }
    if inner_handled {
        match in_step(reg, &layer, &prefixes, cur) {
            Some(Outcome::Registered(e) | Outcome::NoParserEffect(e)) => {
                merge_effect(&mut merged, e);
                succeeded += 1;
            }
            Some(Outcome::ElabError(m)) => errors.push(m),
            Some(ni @ Outcome::NotImplemented(_)) => return Some(ni),
            None => {}
        }
    }
    if succeeded == 0 {
        if let Some(first) = errors.into_iter().next() {
            return Some(Outcome::ElabError(first));
        }
        return Some(Outcome::NoParserEffect(merged));
    }
    merged.errors.extend(errors.into_iter().map(|m| m.text));
    Some(
        if merged.parsers.is_empty() && merged.categories.is_empty() {
            Outcome::NoParserEffect(merged)
        } else {
            Outcome::Registered(merged)
        },
    )
}

/// One command of a `… in` chain: `cmd` handed to the registry in the scope after `prefixes`
/// (the earlier prefixes), over `layer`.
fn in_step(
    reg: &Registry,
    layer: &LayerEnv<'_>,
    prefixes: &[Syntax],
    cmd: &Syntax,
) -> Option<Outcome> {
    let scope = match layer.scope_after_prefixes(prefixes) {
        Ok(scope) => scope,
        Err(e) => return Some(e.into_outcome()),
    };
    #[cfg(feature = "instrument-faults")]
    let scope = if super::has_fault(layer, super::CommandFault::InPrefixIgnored) {
        super::env::InScope {
            curr_namespace: layer.curr_namespace().clone(),
            open_decls: layer.open_decls(),
            options: scope.options,
        }
    } else {
        scope
    };
    let inner = ScopeEnv::in_prefixes(layer, prefixes.to_vec(), scope);
    reg.handle(&inner, cmd)
}

/// The effect of a prefix of `… in` that survives the `end` of the section: everything but the
/// `local` registrations.
fn without_local(mut e: CommandEffect) -> CommandEffect {
    e.parsers.retain(|p| p.attr_kind != AttrKind::Local);
    e
}

/// Appends `e` to `merged`, in order.
fn merge_effect(merged: &mut CommandEffect, e: CommandEffect) {
    merged.categories.extend(e.categories);
    merged.parsers.extend(e.parsers);
    merged.constants.extend(e.constants);
    merged.namespaces.extend(e.namespaces);
    merged.aliases.extend(e.aliases);
    merged.errors.extend(e.errors);
}

/// **`unsuppress_compilation (in cmd)?`** (wrapper handler, Mathlib,
/// `Mathlib/Tactic/SuppressCompilation.lean`): the syntax is at line 60, its `macro_rules` at
/// lines 89-100. The expansion is `attribute [-command_elab] …`, `attribute [-macro] …`, then
/// `cmd`, then `suppress_compilation` (a macro of two `attribute [local …]` commands); the
/// commands are the elements of a `null` node and are elaborated one after the other **in the
/// current scope**: this is not `… in` and opens no section, so the `local` registrations of
/// `cmd` stay (a `local notation3` or `local macro` inside it is in force afterwards). The
/// `attribute` commands change no parser; `cmd` is handed to the registry's handler of its
/// kind. Without `in` the expansion is the two `attribute` commands alone: no parser effect.
pub fn elab_unsuppress_compilation(
    reg: &Registry,
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> Option<Outcome> {
    if !(stx.is_of_kind(&w_kinds().unsuppress_compilation) && stx.get_num_args() == 2) {
        return Some(Outcome::ElabError("unsupported syntax".into()));
    }
    let Some(cmd) = unsuppress_carried(stx) else {
        return Some(Outcome::NoParserEffect(CommandEffect::default()));
    };
    let outcome = reg.handle(env, cmd)?;
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::UnsuppressInSection) {
        return Some(without_local_registrations(outcome));
    }
    Some(outcome)
}

/// FAULT (`UnsuppressInSection`): what a `section` does to the command it holds: its `local`
/// registrations end with it.
#[cfg(feature = "instrument-faults")]
fn without_local_registrations(outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Registered(mut e) => {
            e.parsers.retain(|p| p.attr_kind != AttrKind::Local);
            if e.parsers.is_empty() && e.categories.is_empty() {
                Outcome::NoParserEffect(e)
            } else {
                Outcome::Registered(e)
            }
        }
        other => other,
    }
}

/// The carried command of a wrapper kind that carries it as an argument of its own.
fn arg_2(stx: &Syntax) -> Option<&Syntax> {
    Some(stx.get_arg(2))
}

fn arg_6(stx: &Syntax) -> Option<&Syntax> {
    Some(stx.get_arg(6))
}

fn arg_0(stx: &Syntax) -> Option<&Syntax> {
    Some(stx.get_arg(0))
}

/// `unsuppress_compilation (" in " command)?`: the command is the second child of the
/// optional node (argument 1); `None` without `in`.
fn unsuppress_carried(stx: &Syntax) -> Option<&Syntax> {
    stx.get_arg(1).get_args().get(1)
}

/// Where a wrapper kind carries its command: the argument for `… in`, the two
/// `with_weak_namespace`s, `scoped[NS]` and a `choice`; inside the optional node for
/// `unsuppress_compilation`.
pub(super) fn carried_command(kind: &Name) -> Option<super::Carried> {
    let k = w_kinds();
    if *kind == k.in_ || *kind == k.with_weak_namespace || *kind == k.with_weak_namespace_lean {
        Some(arg_2)
    } else if *kind == k.scoped_ns {
        Some(arg_6)
    } else if kind == crate::syntax::kinds::choice() {
        Some(arg_0)
    } else if *kind == k.unsuppress_compilation {
        Some(unsuppress_carried)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::read_tree;
    use crate::name::add_macro_scope;

    /// The attributes of the `scoped[NS] attribute` arm without the macro scopes a template gives
    /// their names (`Lean/Elab/Attributes.lean`, line 60; step S4w, part B, entry S4w-61).
    #[test]
    fn the_attribute_arm_drops_macro_scopes() {
        let text = "(Mathlib.Tactic.scopedNS [] [] \"scoped\" \"[\" N \"]\" (Lean.Parser.Command.attribute \"attribute\" \"[\" [(Lean.Parser.Term.attrInstance (Lean.Parser.Term.attrKind []) (Lean.Parser.Attr.simple term_parser []))] \"]\" [x]))";
        let read = read_tree(text).unwrap_or_else(|e| panic!("{e}"));
        let of_template = |stx: &Syntax| {
            let list = stx.get_arg(6).get_arg(2);
            let instance = list.get_arg(0);
            let attr = instance.get_arg(1);
            let name = attr.get_arg(0).get_id().clone();
            let scoped = add_macro_scope(&Name::dotted("M._hygCtx"), &name, 3);
            let attr = attr.set_arg(0, Syntax::mk_ident(scoped));
            let list = list.set_arg(0, instance.set_arg(1, attr));
            stx.set_arg(6, stx.get_arg(6).set_arg(2, list))
        };
        for stx in [read.syntax.clone(), of_template(&read.syntax)] {
            let ScopedNsArm::Attribute(names) = scoped_ns_arm(&stx) else {
                panic!("another arm of {stx:?}");
            };
            assert_eq!(names, [Name::mk_simple("term_parser")]);
        }
    }
}
