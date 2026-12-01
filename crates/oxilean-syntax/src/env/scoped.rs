//! **Registrations and the per-namespace index of scoped entries.**
//!
//! [`EntrySpec`] is a parser registration as the environment needs it to place the parser:
//! category, declaration, leading or trailing, priority, scope, and where it was registered
//! (module and `reg_index`). It is built from a `parser` record of the grammar dump
//! ([`EntrySpec::from_record`]) or, in mode N, by the command side.
//!
//! [`ScopedIndex`] is Lean's `scopedEntries` of the parser extension: for every namespace the
//! entries registered with `scoped` in it, **in the order `activateScoped` applies them**:
//! imported ones by the position of their module in the file's module order and then
//! `reg_index`, then those of the file in the order the file declared them, whether or not their
//! namespace is open yet.

use super::state::{ActiveParser, CategoryDecl, OrderedState, StateError};
use super::{EntryScope, EntryTier};
use crate::grammar::{self, Scope};
use crate::name::Name;
use crate::parser::{Parser, ParserConstError, Prio};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A parser registration with what decides its place in the tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntrySpec {
    /// The category.
    pub cat: Name,
    /// The declaration registered.
    pub decl: Name,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// The priority.
    pub prio: Prio,
    /// Global, scoped in a namespace, or local.
    pub scope: EntryScope,
    /// The module that registers it (`reg_module`).
    pub reg_module: Name,
    /// Its position among the entries of that module (`reg_index`); absent for a local entry.
    pub reg_index: Option<u32>,
    /// Registered by Lean's own initialisation (`origin` `builtin`).
    pub builtin: bool,
}

impl EntrySpec {
    /// The registration of a `parser` record of the grammar dump.
    pub fn from_record(entry: &grammar::ParserEntry) -> EntrySpec {
        let scope = match entry.scope {
            Scope::Global => EntryScope::Global,
            Scope::Local => EntryScope::Local,
            Scope::Scoped => EntryScope::Scoped(entry.ns.clone().unwrap_or_default()),
        };
        EntrySpec {
            cat: entry.cat.clone(),
            decl: entry.decl.clone(),
            leading: entry.leading,
            prio: entry.prio,
            scope,
            reg_module: entry.reg_module.clone(),
            reg_index: entry.reg_index,
            builtin: entry.origin == "builtin",
        }
    }

    /// The tier of the entry after import: builtin entries by their position in the toolchain's
    /// initialisation order, imported ones by the position of their module in the file's module
    /// order; `None` when the module has no position (it is not loaded).
    pub fn import_tier(
        &self,
        builtin_position: &dyn Fn(&Name) -> Option<u32>,
        module_position: &dyn Fn(&Name) -> Option<u32>,
    ) -> Option<EntryTier> {
        let reg_index = self.reg_index.unwrap_or(0);
        if self.builtin {
            builtin_position(&self.reg_module)
                .map(|module| EntryTier::Builtin { module, reg_index })
        } else {
            module_position(&self.reg_module)
                .map(|module| EntryTier::Imported { module, reg_index })
        }
    }
}

/// One scoped registration of a namespace.
#[derive(Clone, Debug)]
pub enum ScopedItem {
    /// A parser.
    Parser(Arc<EntrySpec>),
    /// A category declared with `scoped` (`declare_syntax_cat` in a scoped context).
    Category {
        /// The category.
        name: Name,
        /// Its declaration and behaviour.
        decl: CategoryDecl,
    },
}

/// A scoped registration with its place in the order of activation.
#[derive(Clone, Debug)]
pub struct Placed {
    /// The registration.
    pub item: ScopedItem,
    /// The position of its module in the module order (the file itself comes after every
    /// imported module).
    pub module: u32,
    /// Its `reg_index`, or its place among the file's declarations.
    pub index: u32,
}

/// Lean's `scopedEntries`: for every namespace its scoped registrations in activation order.
#[derive(Clone, Debug, Default)]
pub struct ScopedIndex {
    by_ns: BTreeMap<Name, Vec<Placed>>,
}

impl ScopedIndex {
    /// The empty index.
    pub fn new() -> ScopedIndex {
        ScopedIndex::default()
    }

    /// Adds imported registrations: each item with the position of its module (items whose
    /// module is not loaded must not be given). The lists are kept in (module, index) order, so
    /// the items may come in any order.
    pub fn add_imported(&mut self, ns: Name, placed: Placed) {
        let list = self.by_ns.entry(ns).or_default();
        let at = list.partition_point(|p| (p.module, p.index) <= (placed.module, placed.index));
        list.insert(at, placed);
    }

    /// Adds a registration of the file being parsed at the end of its namespace's list.
    pub fn add_in_file(&mut self, ns: Name, placed: Placed) {
        self.by_ns.entry(ns).or_default().push(placed);
    }

    /// The registrations of `ns`, in activation order.
    pub fn entries(&self, ns: &Name) -> &[Placed] {
        self.by_ns.get(ns).map_or(&[], Vec::as_slice)
    }

    /// The namespaces with scoped registrations, in the order of [`Name`].
    pub fn namespaces(&self) -> impl Iterator<Item = &Name> {
        self.by_ns.keys()
    }
}

/// What one activation did.
#[derive(Clone, Debug, Default)]
pub struct Activation {
    /// Parsers inserted.
    pub inserted: usize,
    /// Categories added.
    pub categories: usize,
    /// Registrations that were already active (Lean would apply them again; one entry per key
    /// is kept).
    pub already_active: Vec<(Name, Name)>,
}

/// Why an activation failed.
#[derive(Clone, Debug)]
pub enum ActivationError {
    /// The parser of a registration could not be built.
    Parser(ParserConstError),
    /// The state refused the entry.
    State(StateError),
}

impl std::fmt::Display for ActivationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActivationError::Parser(e) => write!(f, "{e}"),
            ActivationError::State(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ActivationError {}

/// `ScopedEnvExtension.activateScoped` on the top level, as far as the parser extension is
/// concerned: unless `ns` is active already, marks it active and applies its registrations in
/// the stored order, each at the tier `tier(placed)`. Returns `None` when `ns` was active.
pub fn activate(
    state: &mut OrderedState,
    index: &ScopedIndex,
    ns: &Name,
    build: &dyn Fn(&EntrySpec) -> Result<Parser, ParserConstError>,
    tier: &dyn Fn(&Placed) -> EntryTier,
) -> Result<Option<Activation>, ActivationError> {
    if !state.mark_active(ns.clone()) {
        return Ok(None);
    }
    let mut done = Activation::default();
    for placed in index.entries(ns) {
        match &placed.item {
            ScopedItem::Category { name, decl } => {
                state.add_category(name.clone(), decl.clone());
                done.categories += 1;
            }
            ScopedItem::Parser(spec) => {
                if state.contains(&spec.cat, &spec.decl) {
                    done.already_active
                        .push((spec.cat.clone(), spec.decl.clone()));
                    continue;
                }
                let parser = build(spec).map_err(ActivationError::Parser)?;
                state
                    .insert(
                        tier(placed),
                        ActiveParser {
                            cat: spec.cat.clone(),
                            decl: spec.decl.clone(),
                            leading: spec.leading,
                            prio: spec.prio,
                            parser,
                        },
                    )
                    .map_err(ActivationError::State)?;
                done.inserted += 1;
            }
        }
    }
    Ok(Some(done))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{LeadingIdentBehavior, ParserInfo};

    fn spec(decl: &str) -> Arc<EntrySpec> {
        Arc::new(EntrySpec {
            cat: Name::mk_simple("term"),
            decl: Name::dotted(decl),
            leading: true,
            prio: 1000,
            scope: EntryScope::Scoped(Name::mk_simple("N")),
            reg_module: Name::dotted("M"),
            reg_index: Some(0),
            builtin: false,
        })
    }

    #[test]
    fn activation_order_is_module_then_index_then_file() {
        let ns = Name::mk_simple("N");
        let mut index = ScopedIndex::new();
        let placed = |d: &str, module, i| Placed {
            item: ScopedItem::Parser(spec(d)),
            module,
            index: i,
        };
        index.add_imported(ns.clone(), placed("b", 2, 0));
        index.add_imported(ns.clone(), placed("a", 1, 7));
        index.add_in_file(ns.clone(), placed("f", 9, 0));
        index.add_imported(ns.clone(), placed("c", 2, 3));
        let order: Vec<String> = index
            .entries(&ns)
            .iter()
            .map(|p| match &p.item {
                ScopedItem::Parser(s) => s.decl.to_string(),
                ScopedItem::Category { name, .. } => name.to_string(),
            })
            .collect();
        assert_eq!(order, ["a", "b", "c", "f"]);

        let mut state = OrderedState::new();
        state.add_category(
            Name::mk_simple("term"),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        let build = |s: &EntrySpec| -> Result<Parser, ParserConstError> {
            Ok(Parser::new(
                ParserInfo::symbol(&s.decl.to_string()),
                Arc::new(|_, _| {}),
            ))
        };
        let tier = |p: &Placed| EntryTier::InFile {
            step: 3,
            activation: 0,
            module: p.module,
            index: p.index,
        };
        let done = activate(&mut state, &index, &ns, &build, &tier)
            .expect("activation works")
            .expect("N was not active");
        assert_eq!(done.inserted, 4);
        assert!(activate(&mut state, &index, &ns, &build, &tier)
            .expect("activation works")
            .is_none());
        let in_order: Vec<String> = state.entries().map(|(_, e)| e.decl.to_string()).collect();
        assert_eq!(in_order, ["a", "b", "c", "f"]);
    }
}
