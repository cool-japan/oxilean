//! **What an identifier of a macro's right-hand side denotes where the macro is defined**
//! (`resolveGlobalName` there): the constants `quoteSyntax` records with the identifiers of the
//! template (`Lean/Elab/Quotation.lean`, lines 114-130) and those the term elaborator finds for
//! the functions of an antiquotation `$(..)`; step S4w, part B, entries S4w-83, 84, 85 and 88.
//!
//! Two things tell the place from the state the command finds:
//!
//! * `elabMacro` elaborates the `syntax` it writes before the `macro_rules`
//!   (`Lean/Elab/Macro.lean`, lines 27-41), so **the constant of the macro's own parser is
//!   there**, though the tracker enters it behind the command. It hides an older constant of its
//!   name outside the namespace (real Lean: `p11_own_constant`, `p11_own_private`; through a
//!   summary `p11_own_constant_import`). This is what the item of a template takes, and for a
//!   description not yet the parser: its name is read once more, as a term, in the definition the
//!   command writes at the use, and only where nothing else has the name there is the parser the
//!   recorded one (`p11_second_own`, `p11_second_own_variable`; `check_second_reading` of
//!   [`crate::command::syntax_cmd`], entry S4w-91);
//! * the port's set lacks what Lean GENERATED (an instance of `deriving`, `T.casesOn`, a function
//!   of `where`), and Lean stops at the first round that finds something. So a name that was asked
//!   and not found makes the answer one the port does not have, when Lean may hold it: **whether
//!   the port finds a constant behind it** (`p11_generated_item`, `p11_generated_cases`)
//!   **or none** (`p11_generated_parser`, `p11_generated_category`: Lean finds a parser of
//!   `where`; `p11_generated_function_open`: a function of `where`, which Lean calls; but see
//!   [`crate::command::cmd_macro`] for the names of a definition). A name behind the one that is
//!   found is never asked, by Lean neither (`p11_found_first`): only
//!   [`crate::env::resolve_global_name`] itself asks here, in Lean's order. It tries the whole
//!   identifier in every place before it takes a component off as a field, so `T.f.x` in doubt goes
//!   before the constant `T.f` with the field `x` (`p11_generated_field`); and the namespaces, the
//!   open declarations and the aliases of one round are asked together, so one of them in doubt is
//!   not hidden by another that is found.
//!
//! What it costs: a generated constant that is `protected` is passed over by Lean where the
//! identifier is atomic, and one that is no parser takes nothing from an item; both are named gaps
//! here (`p11_generated_protected`, `p11_generated_beside`).

use crate::command::cmd_macro::Found;
use crate::env::names::Declarations;
use crate::env::FileDecls;
use crate::name::Name;
use crate::parser::OpenDecl;
use std::cell::Cell;

/// The place of a macro command.
pub(super) struct TemplateSite<'a> {
    /// The declarations the command finds.
    pub(super) found: &'a dyn Declarations,
    /// The set that says what Lean may have generated.
    pub(super) generated: &'a FileDecls,
    /// The constants the command itself declares.
    pub(super) own: &'a [Name],
    pub(super) curr_namespace: &'a Name,
    pub(super) open_decls: &'a [OpenDecl],
}

/// Why the port does not say what an identifier of an antiquotation's term denotes: a local.
pub(super) const MAY_BE_LOCAL: &str = "a local of the body may have the name";
/// The same: [`Found::in_doubt`].
pub(super) const MAY_BE_GENERATED: &str = "Lean may find a constant it generated first";

impl TemplateSite<'_> {
    /// `resolveGlobalName` of `id` at the place.
    pub(super) fn denoted(&self, id: &Name) -> Found {
        let asked = AskedAtSite {
            site: self,
            in_doubt: Cell::new(false),
        };
        let constants =
            crate::env::resolve_global_name(&asked, self.curr_namespace, self.open_decls, id);
        Found {
            constants,
            in_doubt: asked.in_doubt.get(),
        }
    }

    /// Whether Lean may have generated `id` in the current namespace or one around it.
    pub(super) fn in_doubt_in_a_namespace(&self, id: &Name) -> bool {
        let mut ns = self.curr_namespace.clone();
        loop {
            if self.generated.template_name_in_doubt(&ns.append(id)) {
                return true;
            }
            if ns.is_anonymous() {
                return false;
            }
            ns = ns.get_prefix();
        }
    }

    /// Whether Lean may hold the constant `name`, which is not among those of the place: the port
    /// counts it as generated, or it is below a constant the command declares (`c.eq_1`).
    fn may_hold(&self, name: &Name) -> bool {
        self.own.iter().any(|c| c.is_prefix_of(name)) || self.generated.template_name_in_doubt(name)
    }
}

/// The declarations at the place, for one identifier.
struct AskedAtSite<'a> {
    site: &'a TemplateSite<'a>,
    in_doubt: Cell<bool>,
}

impl AskedAtSite<'_> {
    fn asked(&self, name: &Name, found: bool) -> bool {
        let held = found || self.site.own.contains(name);
        if !held && !self.in_doubt.get() && self.site.may_hold(name) {
            self.in_doubt.set(true);
        }
        held
    }
}

impl Declarations for AskedAtSite<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.asked(name, self.site.found.contains(name))
    }

    fn contains_decl(&self, name: &Name) -> bool {
        self.asked(name, self.site.found.contains_decl(name))
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.site.found.is_protected(name)
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        self.site.found.aliases(alias, skip_protected)
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.site.found.private_candidates(name)
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        self.site.found.rev_aliases(target)
    }

    fn contains_imported(&self, name: &Name) -> bool {
        self.site.found.contains_imported(name)
    }

    fn is_lower_bound(&self) -> bool {
        self.site.found.is_lower_bound()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The round decides: a name asked before the found one, or in its round, makes the answer one
    /// in doubt, and a name behind it does not. `c.eq_1` below a constant `c` stands for what Lean
    /// may have generated.
    #[test]
    fn a_name_asked_and_not_found_is_the_doubt() {
        let n = Name::dotted;
        let mut decls = FileDecls {
            main_module: n("F"),
            ..FileDecls::default()
        };
        for c in ["N.f", "eq_1", "N.g", "N.g.eq_1", "N.g.M"] {
            decls.own.add_const(n(c), false);
        }
        let own = [n("N.k")];
        let opened = [OpenDecl::Simple {
            ns: n("N.f"),
            except: Vec::new(),
        }];
        let ask = |ns: &str, open_decls: &[OpenDecl], id: &str| {
            let curr = if ns.is_empty() {
                Name::anonymous()
            } else {
                n(ns)
            };
            let site = TemplateSite {
                found: &decls,
                generated: &decls,
                own: &own,
                curr_namespace: &curr,
                open_decls,
            };
            let found = site.denoted(&n(id));
            let constants: Vec<String> = found
                .constants
                .iter()
                .map(|(c, fields)| format!("{c}{}", fields.concat()))
                .collect();
            (constants.join(" "), found.in_doubt)
        };
        let found = |c: &str, in_doubt: bool| (c.to_string(), in_doubt);
        // `N.f.eq_1` is asked before `eq_1`.
        assert_eq!(ask("N.f", &[], "eq_1"), found("eq_1", true));
        // The same name behind a found one; and none in doubt.
        assert_eq!(ask("N.g", &[], "eq_1"), found("N.g.eq_1", false));
        assert_eq!(ask("", &[], "eq_1"), found("eq_1", false));
        // In the round of the found one, by an open declaration.
        assert_eq!(ask("", &opened, "eq_1"), found("eq_1", true));
        // The whole identifier goes before the constant with a field.
        assert_eq!(ask("N", &[], "f.eq_1"), found("N.feq_1", true));
        assert_eq!(ask("N", &[], "f.x"), found("N.fx", false));
        // The command's own constant is there, and what Lean generates below it in doubt.
        assert_eq!(ask("N", &[], "k"), found("N.k", false));
        assert_eq!(ask("N", &[], "k.eq_1"), found("N.keq_1", true));
        // Nothing found, without and with a doubt.
        assert_eq!(ask("N", &[], "q"), found("", false));
        assert_eq!(ask("N.k", &[], "eq_2"), found("", true));
    }
}
