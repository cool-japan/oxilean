//! **Hand ports bound to their declaring module** (step S4c, finding A-F5 of the S4b review).
//!
//! The command registry ([`crate::command::Registry`]) and the scope tracker
//! ([`crate::env::context`]) follow some commands of modules outside the toolchain by hand
//! (Batteries' `alias`, Mathlib's `notation3`, `scoped[NS]`, `name_poly_vars`,
//! `name_power_vars`, `unsuppress_compilation … in`, `with_weak_namespace`): each port is the
//! port of the elaborator or macro one module declares for the kind. Lean runs whatever the
//! environment holds for the kind, so a command of such a kind is the ported one only when the
//! kind was registered by that module: the file that is that module, or an import whose summary
//! registers the kind there. A file that registers a kind of the same name itself, or imports
//! another module that does, gets the general rules of the driver (its own rules, or the
//! imports' classes 1 to 3, [`super::cmdkinds`]); for a kind the tracker takes apart
//! (`scoped[NS]`, `with_weak_namespace`) the driver makes such a command
//! `ElabCommandEffectUnknown` instead. A kind registered by its declaring module is the
//! ported one only while no other module's macro or elaborator entry for it is in force
//! (step S4f, finding B4: `Expansions::expand_first` asks the imports' entries at every node).

use super::cmdkinds::ImportedRules;
use crate::name::Name;
use std::collections::HashMap;

/// The kinds the port follows by hand, with the module whose parser registers each (the
/// `reg_module` of the grammar dump's `parser` records).
const PORTED: [(&str, &str); 7] = [
    ("Batteries.Tactic.Alias.alias", "Batteries.Tactic.Alias"),
    ("Mathlib.Notation3.notation3", "Mathlib.Util.Notation3"),
    ("Mathlib.Tactic.scopedNS", "Mathlib.Tactic.ScopedNS"),
    (
        "Mathlib.Tactic.namePolyVarsOver",
        "Mathlib.Tactic.Ring.NamePolyVars",
    ),
    (
        "Mathlib.Tactic.namePowerVarsOver",
        "Mathlib.Tactic.Ring.NamePowerVars",
    ),
    (
        "commandUnsuppress_compilationIn_",
        "Mathlib.Tactic.SuppressCompilation",
    ),
    (
        "Lean.Elab.Command.commandWith_weak_namespace__",
        "Mathlib.Util.WithWeakNamespace",
    ),
];

/// The module whose kind the hand port of `kind` follows, if `kind` has one.
pub(crate) fn declaring_module(kind: &Name) -> Option<Name> {
    PORTED
        .iter()
        .find(|(k, _)| *kind == Name::dotted(k))
        .map(|(_, m)| Name::dotted(m))
}

/// Whether a command of `kind` is not the one its hand port follows: the kind has a port, and
/// the file is not its declaring module and the kind was registered by the file itself or by
/// an import other than the declaring module (or by no summary the driver knows).
pub(crate) fn rebound(
    kind: &Name,
    main_module: &Name,
    own_kinds: &HashMap<Name, Name>,
    imported: &ImportedRules,
) -> bool {
    let Some(module) = declaring_module(kind) else {
        return false;
    };
    if *main_module == module {
        return false;
    }
    if own_kinds.contains_key(kind) {
        return true;
    }
    imported.registered_by_import(kind) != Some(&module)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ported_kinds_have_modules() {
        let alias = Name::dotted("Batteries.Tactic.Alias.alias");
        assert_eq!(
            declaring_module(&alias),
            Some(Name::dotted("Batteries.Tactic.Alias"))
        );
        let own: HashMap<Name, Name> = [(alias.clone(), alias.clone())].into_iter().collect();
        let none = ImportedRules::default();
        assert!(rebound(&alias, &Name::mk_simple("A"), &own, &none));
        assert!(!rebound(
            &alias,
            &Name::dotted("Batteries.Tactic.Alias"),
            &own,
            &none
        ));
        assert!(!rebound(
            &Name::dotted("Lean.Parser.Command.check"),
            &Name::mk_simple("A"),
            &own,
            &none
        ));
    }
}
