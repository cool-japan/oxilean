//! **The parser extension's state stack** (mode N, wave W11 step S2): a port of
//! `ScopedEnvExtension.StateStack` (`Lean/ScopedEnvExtension.lean`, pinned Lean v4.37.0-rc1) for
//! the parser extension, over [`OrderedState`].
//!
//! Lean keeps, for every scoped environment extension, a **stack of states**, one per open scope
//! (`namespace`, `section`, the `section … end` of `… in`), the innermost first; the state in
//! effect is the top one. What each operation does (Lean's lines in parentheses):
//!
//! | operation | Lean | here |
//! |---|---|---|
//! | the stack after the header | `addImportedFn` (122-133): one state, `scopedEntries` of the imports | [`ParserStateStack::new`] |
//! | `pushScope` | 227-234: a copy of the top state with `delimitsLocal := true` on top | [`ParserStateStack::push_scope`] |
//! | `popScope` | 236-240: the top state is dropped; with fewer than two states nothing happens | [`ParserStateStack::pop_scope`] |
//! | `setDelimitsLocal depth` | 246-255: `delimitsLocal := false` on the top `depth` states | [`ParserStateStack::set_delimits_local`] |
//! | `addEntry` (global) | `addEntryFn` 135-140: the entry enters **every** state of the stack and `newEntries` | [`ParserStateStack::add_entry`], [`ParserStateStack::add_category`] |
//! | `addScopedEntry ns` | `addEntryFn` 141-150: `scopedEntries[ns]`, `newEntries`, and every state whose `activeScopes` contains `ns` | [`ParserStateStack::add_scoped_entry`] |
//! | `addLocalEntry` | `stateStackModify` 276-283, `addLocalEntry` 285-287: the top state, and the states below it while the one above has `delimitsLocal = false`; never in `newEntries` | [`ParserStateStack::add_local_entry`] |
//! | `addCore kind` | 289-293: dispatch on the attribute kind | [`ParserStateStack::add_core`] |
//! | `activateScoped ns` | 305-320: on the top state only; unless `ns` is active, mark it active and, **when `ns` has scoped entries**, apply them in their stored order and set `delimitsLocal := true` on the top state | [`ParserStateStack::activate_scoped`] |
//!
//! A category is always a global entry of the parser extension (`addParserCategory`,
//! `Lean/Parser/Extension.lean:430-434`, calls `parserExtension.addEntry`).
//!
//! **Not modelled, by citation**: the fields `scopeChanged` and `scopeChangedDecls` of a state
//! (`ScopedEnvExtension.lean:24-35`) and `Descr.noteScopeChange` (95-104) record changes only
//! for an extension with `trackGen`, `logWrites` or `entryDecl?`; the parser extension sets none
//! of them (`Lean/Parser/Extension.lean:409-414`), so `noteScopeChange` is the identity for it
//! and the fields never change what the parser reads.
//!
//! `newEntries` (Lean conses, so its list is newest first; `exportEntriesFn`, 155-170, reverses
//! it) is kept here **oldest first** ([`ParserStateStack::new_entries`]): what a module exports
//! to its importers, global and scoped entries in registration order, never a local one.
//!
//! The state model of this crate keeps one entry per (category, declaration) key
//! ([`OrderedState::insert`]); where Lean would add a key a second time to a state (a global
//! entry that a scoped activation already put into one level), the insertion is reported per
//! level ([`StackReport::already_active`]) and the other levels still get the entry, so the
//! levels never disagree on what was applied.
//!
//! ```
//! use oxilean_syntax::env::stack::ParserStateStack;
//! use oxilean_syntax::env::{OrderedState, ScopedIndex};
//! use std::sync::Arc;
//!
//! let mut stack = ParserStateStack::new(OrderedState::new(), Arc::new(ScopedIndex::new()));
//! stack.push_scope();
//! assert_eq!(stack.depth(), 2);
//! stack.pop_scope();
//! stack.pop_scope(); // the outermost state stays
//! assert_eq!(stack.depth(), 1);
//! ```

use super::scoped::{EntrySpec, Placed, ScopedIndex, ScopedItem};
use super::state::{ActiveParser, CategoryDecl, EntryKey, OrderedState, StateError};
use super::{EntryScope, EntryTier};
use crate::name::Name;
use crate::parser::{Parser, ParserConstError};
use std::collections::BTreeSet;
use std::sync::Arc;

/// A planted defect of the state stack (the feature `instrument-faults` only): the gates of
/// mode N must catch each.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StackFault {
    /// `popScope` keeps the state of the popped scope (the entries a scope added locally, and
    /// the namespaces it activated, survive its end).
    PopKeepsTop,
}

/// One state of the stack: Lean's `ScopedEnvExtension.State` for the parser extension (its
/// `activeScopes` are [`OrderedState::active_scopes`]).
#[derive(Clone, Debug)]
pub struct StackLevel {
    /// `state` (with `activeScopes`).
    pub state: OrderedState,
    /// `delimitsLocal` (default `true`): a local entry added above this state does not pass
    /// below it.
    pub delimits_local: bool,
}

/// An entry of `newEntries`: what the module exports.
#[derive(Clone, Debug)]
pub enum NewEntry {
    /// A parser registration, global or scoped ([`EntrySpec::scope`]).
    Parser(Arc<EntrySpec>),
    /// A declared category (always global).
    Category {
        /// The category.
        name: Name,
        /// Its declaration and behaviour.
        decl: CategoryDecl,
    },
}

/// What an addition did to the levels it reached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackReport {
    /// The number of levels the entry was inserted into.
    pub inserted: usize,
    /// The levels (0: the outermost) where the key was already active (Lean would add it a
    /// second time; the state model keeps one entry per key).
    pub already_active: Vec<usize>,
}

/// Why an addition or an activation could not be applied. Nothing is changed then.
#[derive(Clone, Debug, PartialEq)]
pub enum StackError {
    /// The parser of a registration could not be built: the named entry of the namespace (for an
    /// activation) or of the command.
    ParserNotBuilt {
        /// The namespace of an activation; `None` for an addition.
        namespace: Option<Name>,
        /// The category of the entry.
        cat: Name,
        /// Its declaration.
        decl: Name,
        /// The builder's reason.
        error: ParserConstError,
    },
    /// A level refused the entry for a reason other than an active key (its category is not a
    /// category of that level).
    State {
        /// The level (0: the outermost).
        level: usize,
        /// The refusal.
        error: StateError,
    },
}

impl std::fmt::Display for StackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StackError::ParserNotBuilt {
                namespace,
                cat,
                decl,
                error,
            } => match namespace {
                Some(ns) => write!(f, "scoped entry {cat}:{decl} of {ns}: {error}"),
                None => write!(f, "entry {cat}:{decl}: {error}"),
            },
            StackError::State { level, error } => write!(f, "level {level}: {error}"),
        }
    }
}

impl std::error::Error for StackError {}

/// What one activation did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackActivation {
    /// Parsers inserted into the top state.
    pub inserted: usize,
    /// Categories added.
    pub categories: usize,
    /// Registrations whose key was already active.
    pub already_active: Vec<EntryKey>,
}

/// The builder of a registration's parser.
pub type BuildParser<'a> = dyn Fn(&EntrySpec) -> Result<Parser, ParserConstError> + 'a;

/// **The parser extension's state stack** (see the [module documentation](self)).
#[derive(Clone, Debug)]
pub struct ParserStateStack {
    /// Outermost first; never empty.
    levels: Vec<StackLevel>,
    scoped: Arc<ScopedIndex>,
    new_entries: Arc<Vec<NewEntry>>,
    #[cfg(feature = "instrument-faults")]
    fault: Option<StackFault>,
}

fn active_parser(spec: &EntrySpec, parser: Parser) -> ActiveParser {
    ActiveParser {
        cat: spec.cat.clone(),
        decl: spec.decl.clone(),
        leading: spec.leading,
        prio: spec.prio,
        parser,
    }
}

fn not_built(namespace: Option<&Name>, spec: &EntrySpec, error: ParserConstError) -> StackError {
    StackError::ParserNotBuilt {
        namespace: namespace.cloned(),
        cat: spec.cat.clone(),
        decl: spec.decl.clone(),
        error,
    }
}

impl ParserStateStack {
    /// The stack after the header (`addImportedFn`): one state, the imported global entries in
    /// it, the imported scoped entries in `scoped`.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// assert_eq!((stack.depth(), stack.new_entries().len()), (1, 0));
    /// ```
    pub fn new(initial: OrderedState, scoped: Arc<ScopedIndex>) -> ParserStateStack {
        ParserStateStack {
            levels: vec![StackLevel {
                state: initial,
                delimits_local: true,
            }],
            scoped,
            new_entries: Arc::new(Vec::new()),
            #[cfg(feature = "instrument-faults")]
            fault: None,
        }
    }

    /// The stack with a planted fault ([`StackFault`]; gates' fault tests only).
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: StackFault) -> ParserStateStack {
        self.fault = Some(fault);
        self
    }

    /// The state in effect (the top of the stack).
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// assert!(stack.top().categories().is_empty());
    /// ```
    pub fn top(&self) -> &OrderedState {
        &self.top_level().state
    }

    fn top_level(&self) -> &StackLevel {
        // `levels` is never empty: `pop_scope` keeps the outermost level.
        &self.levels[self.levels.len() - 1]
    }

    fn top_level_mut(&mut self) -> &mut StackLevel {
        let last = self.levels.len() - 1;
        &mut self.levels[last]
    }

    /// The levels, outermost first.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.push_scope();
    /// assert!(stack.levels().iter().all(|l| l.delimits_local));
    /// ```
    pub fn levels(&self) -> &[StackLevel] {
        &self.levels
    }

    /// The number of states (`stateStack.length`).
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.push_scope();
    /// assert_eq!(stack.depth(), 2);
    /// ```
    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// `scopedEntries`: the scoped registrations of the imports and of the file so far.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// assert!(stack.scoped().namespaces().next().is_none());
    /// ```
    pub fn scoped(&self) -> &Arc<ScopedIndex> {
        &self.scoped
    }

    /// `newEntries`, oldest first: the global and scoped entries added since the header.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// assert!(stack.new_entries().is_empty());
    /// ```
    pub fn new_entries(&self) -> &[NewEntry] {
        &self.new_entries
    }

    /// The active namespaces of every level, outermost first.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.push_scope();
    /// assert_eq!(stack.active_by_level().len(), 2);
    /// ```
    pub fn active_by_level(&self) -> Vec<&BTreeSet<Name>> {
        self.levels
            .iter()
            .map(|l| l.state.active_scopes())
            .collect()
    }

    /// `pushScope` (`ScopedEnvExtension.lean:227-234`): the new scope starts as a copy of the
    /// top state, with `delimitsLocal := true`.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.set_delimits_local(1);
    /// stack.push_scope();
    /// assert!(stack.levels()[1].delimits_local && !stack.levels()[0].delimits_local);
    /// ```
    pub fn push_scope(&mut self) {
        let mut level = self.top_level().clone();
        level.delimits_local = true;
        self.levels.push(level);
    }

    /// `popScope` (`ScopedEnvExtension.lean:236-240`): drops the top state; with fewer than two
    /// states the stack is unchanged.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.pop_scope();
    /// assert_eq!(stack.depth(), 1);
    /// ```
    pub fn pop_scope(&mut self) {
        if self.levels.len() < 2 {
            return;
        }
        let popped = self.levels.pop();
        #[cfg(feature = "instrument-faults")]
        if let (Some(StackFault::PopKeepsTop), Some(popped)) = (self.fault, &popped) {
            self.top_level_mut().state = popped.state.clone();
        }
        drop(popped);
    }

    /// `setDelimitsLocal depth` (`ScopedEnvExtension.lean:246-255`): `delimitsLocal := false` on
    /// the top `depth` states (the `end_local_scope` command).
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// stack.push_scope();
    /// stack.set_delimits_local(1);
    /// assert!(stack.levels()[0].delimits_local && !stack.levels()[1].delimits_local);
    /// ```
    pub fn set_delimits_local(&mut self, depth: usize) {
        for level in self.levels.iter_mut().rev().take(depth) {
            level.delimits_local = false;
        }
    }

    /// Inserts `entry` into the levels `which` (indices), all or none: a refusal other than an
    /// active key leaves the stack unchanged.
    fn insert_into(
        &mut self,
        which: &[usize],
        tier: EntryTier,
        entry: &ActiveParser,
    ) -> Result<StackReport, StackError> {
        let mut levels = self.levels.clone();
        let mut report = StackReport::default();
        for &i in which {
            match levels[i].state.insert(tier, entry.clone()) {
                Ok(()) => report.inserted += 1,
                Err(StateError::AlreadyActive(_)) => report.already_active.push(i),
                Err(error) => return Err(StackError::State { level: i, error }),
            }
        }
        self.levels = levels;
        Ok(report)
    }

    /// `addEntry` of a global parser entry (`addEntryFn`, `ScopedEnvExtension.lean:135-140`):
    /// into every state of the stack at `tier`, and into `newEntries`.
    pub fn add_entry(
        &mut self,
        spec: Arc<EntrySpec>,
        tier: EntryTier,
        build: &BuildParser<'_>,
    ) -> Result<StackReport, StackError> {
        let parser = build(&spec).map_err(|e| not_built(None, &spec, e))?;
        let all: Vec<usize> = (0..self.levels.len()).collect();
        let report = self.insert_into(&all, tier, &active_parser(&spec, parser))?;
        Arc::make_mut(&mut self.new_entries).push(NewEntry::Parser(spec));
        Ok(report)
    }

    /// `addEntry` of a category (`addParserCategory`, `Lean/Parser/Extension.lean:430-434`: a
    /// global entry): into every state and into `newEntries`.
    ///
    /// ```
    /// use oxilean_syntax::env::stack::ParserStateStack;
    /// use oxilean_syntax::env::{OrderedState, ScopedIndex};
    /// let mut stack =
    ///     ParserStateStack::new(OrderedState::new(), std::sync::Arc::new(ScopedIndex::new()));
    /// use oxilean_syntax::env::CategoryDecl;
    /// use oxilean_syntax::name::Name;
    /// use oxilean_syntax::parser::LeadingIdentBehavior;
    /// stack.push_scope();
    /// let decl = CategoryDecl {
    ///     decl_name: Name::dotted("myCat"),
    ///     behavior: LeadingIdentBehavior::Default,
    /// };
    /// stack.add_category(Name::dotted("myCat"), decl);
    /// stack.pop_scope();
    /// assert!(stack.top().categories().contains_key(&Name::dotted("myCat")));
    /// assert_eq!(stack.new_entries().len(), 1);
    /// ```
    pub fn add_category(&mut self, name: Name, decl: CategoryDecl) {
        for level in &mut self.levels {
            level.state.add_category(name.clone(), decl.clone());
        }
        Arc::make_mut(&mut self.new_entries).push(NewEntry::Category { name, decl });
    }

    /// `addScopedEntry ns` (`addEntryFn`, `ScopedEnvExtension.lean:141-150`): appended to
    /// `scopedEntries[ns]` (at `placed`'s place) and `newEntries`, and inserted at `tier` into
    /// every state whose `activeScopes` contains `ns`. The parser is built only when a state
    /// has `ns` active.
    pub fn add_scoped_entry(
        &mut self,
        ns: Name,
        spec: Arc<EntrySpec>,
        place: (u32, u32),
        tier: EntryTier,
        build: &BuildParser<'_>,
    ) -> Result<StackReport, StackError> {
        let which: Vec<usize> = (0..self.levels.len())
            .filter(|&i| self.levels[i].state.active_scopes().contains(&ns))
            .collect();
        let report = if which.is_empty() {
            StackReport::default()
        } else {
            let parser = build(&spec).map_err(|e| not_built(None, &spec, e))?;
            self.insert_into(&which, tier, &active_parser(&spec, parser))?
        };
        Arc::make_mut(&mut self.scoped).add_in_file(
            ns,
            Placed {
                item: ScopedItem::Parser(spec.clone()),
                module: place.0,
                index: place.1,
            },
        );
        Arc::make_mut(&mut self.new_entries).push(NewEntry::Parser(spec));
        Ok(report)
    }

    /// `addLocalEntry` (`stateStackModify`, `ScopedEnvExtension.lean:276-287`): into the top
    /// state, and into the state below a state whose `delimitsLocal` is `false`, recursively;
    /// never into `newEntries` (a local entry is not exported).
    pub fn add_local_entry(
        &mut self,
        spec: Arc<EntrySpec>,
        tier: EntryTier,
        build: &BuildParser<'_>,
    ) -> Result<StackReport, StackError> {
        let parser = build(&spec).map_err(|e| not_built(None, &spec, e))?;
        let mut which = Vec::new();
        for i in (0..self.levels.len()).rev() {
            which.push(i);
            if self.levels[i].delimits_local {
                break;
            }
        }
        self.insert_into(&which, tier, &active_parser(&spec, parser))
    }

    /// `addCore` (`ScopedEnvExtension.lean:289-293`): by the scope of the registration
    /// ([`EntrySpec::scope`]); `place` is the registration's (module position, index) in the
    /// scoped index.
    pub fn add_core(
        &mut self,
        spec: Arc<EntrySpec>,
        place: (u32, u32),
        tier: EntryTier,
        build: &BuildParser<'_>,
    ) -> Result<StackReport, StackError> {
        match spec.scope.clone() {
            EntryScope::Global => self.add_entry(spec, tier, build),
            EntryScope::Local => self.add_local_entry(spec, tier, build),
            EntryScope::Scoped(ns) => self.add_scoped_entry(ns, spec, place, tier, build),
        }
    }

    /// `activateScoped ns` (`ScopedEnvExtension.lean:305-320`) on the top state: unless `ns` is
    /// active there, marks it active; when `ns` has scoped entries, applies them in their
    /// stored order (each at `tier(placed)`) and sets `delimitsLocal := true` on the top state.
    /// `Ok(None)`: `ns` was active already. On an error nothing is changed (the entry whose
    /// parser cannot be built is named).
    pub fn activate_scoped(
        &mut self,
        ns: &Name,
        build: &BuildParser<'_>,
        tier: &dyn Fn(&Placed) -> EntryTier,
    ) -> Result<Option<StackActivation>, StackError> {
        if self.top().active_scopes().contains(ns) {
            return Ok(None);
        }
        let mut top = self.top_level().clone();
        top.state.mark_active(ns.clone());
        let entries = self.scoped.entries(ns);
        let mut done = StackActivation::default();
        if !entries.is_empty() {
            top.delimits_local = true;
            for placed in entries {
                match &placed.item {
                    ScopedItem::Category { name, decl } => {
                        top.state.add_category(name.clone(), decl.clone());
                        done.categories += 1;
                    }
                    ScopedItem::Parser(spec) => {
                        if top.state.contains(&spec.cat, &spec.decl) {
                            done.already_active
                                .push((spec.cat.clone(), spec.decl.clone()));
                            continue;
                        }
                        let parser = build(spec).map_err(|e| not_built(Some(ns), spec, e))?;
                        top.state
                            .insert(tier(placed), active_parser(spec, parser))
                            .map_err(|error| StackError::State {
                                level: self.levels.len() - 1,
                                error,
                            })?;
                        done.inserted += 1;
                    }
                }
            }
        }
        *self.top_level_mut() = top;
        Ok(Some(done))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{LeadingIdentBehavior, ParserInfo};

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn the_stack_is_send_and_sync() {
        assert_send_sync::<ParserStateStack>();
    }

    fn term() -> Name {
        Name::mk_simple("term")
    }

    fn spec(decl: &str, scope: EntryScope) -> Arc<EntrySpec> {
        Arc::new(EntrySpec {
            cat: term(),
            decl: Name::dotted(decl),
            leading: true,
            prio: 1000,
            scope,
            reg_module: Name::dotted("M"),
            reg_index: Some(0),
            builtin: false,
        })
    }

    fn build(s: &EntrySpec) -> Result<Parser, ParserConstError> {
        Ok(Parser::new(
            ParserInfo::symbol(&s.decl.to_string()),
            Arc::new(|_, _| {}),
        ))
    }

    fn failing(s: &EntrySpec) -> Result<Parser, ParserConstError> {
        Err(ParserConstError::Unknown(s.decl.clone()))
    }

    fn tier(step: u32) -> EntryTier {
        EntryTier::InFile {
            step,
            activation: 0,
            module: 0,
            index: 0,
        }
    }

    fn placed_tier(p: &Placed) -> EntryTier {
        EntryTier::InFile {
            step: 100,
            activation: 0,
            module: p.module,
            index: p.index,
        }
    }

    fn stack() -> ParserStateStack {
        let mut state = OrderedState::new();
        state.add_category(
            term(),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        ParserStateStack::new(state, Arc::new(ScopedIndex::new()))
    }

    fn has(stack: &ParserStateStack, decl: &str) -> bool {
        stack.top().contains(&term(), &Name::dotted(decl))
    }

    #[test]
    fn a_global_entry_enters_every_level_and_survives_pops() {
        let mut s = stack();
        s.push_scope();
        s.push_scope();
        let report = s
            .add_entry(spec("g", EntryScope::Global), tier(1), &build)
            .expect("added");
        assert_eq!(report.inserted, 3);
        s.pop_scope();
        s.pop_scope();
        assert_eq!(s.depth(), 1);
        assert!(has(&s, "g"));
        assert_eq!(s.new_entries().len(), 1);
    }

    #[test]
    fn a_local_entry_is_gone_after_its_scope_and_is_not_exported() {
        let mut s = stack();
        s.push_scope();
        let report = s
            .add_local_entry(spec("l", EntryScope::Local), tier(1), &build)
            .expect("added");
        assert_eq!(report.inserted, 1);
        assert!(has(&s, "l"));
        s.pop_scope();
        assert!(!has(&s, "l"));
        assert!(s.new_entries().is_empty());
    }

    #[test]
    fn set_delimits_local_lets_a_local_entry_reach_the_level_below() {
        let mut s = stack();
        s.push_scope(); // `namespace Foo`
        s.push_scope(); // an implicit scope
        s.set_delimits_local(1);
        let report = s
            .add_local_entry(spec("l", EntryScope::Local), tier(1), &build)
            .expect("added");
        assert_eq!(report.inserted, 2);
        s.pop_scope();
        assert!(has(&s, "l"), "the entry survives the implicit scope's end");
        s.pop_scope();
        assert!(!has(&s, "l"), "and ends with the delimiting scope");
    }

    #[test]
    fn a_local_entry_at_the_outermost_level_stays() {
        let mut s = stack();
        s.set_delimits_local(5);
        s.add_local_entry(spec("l", EntryScope::Local), tier(1), &build)
            .expect("added");
        assert!(has(&s, "l"));
    }

    #[test]
    fn a_scoped_entry_enters_only_levels_where_its_namespace_is_active() {
        let ns = Name::mk_simple("N");
        let mut s = stack();
        s.push_scope();
        let first = s
            .activate_scoped(&ns, &build, &placed_tier)
            .expect("activation");
        assert_eq!(first, Some(StackActivation::default()));
        let report = s
            .add_scoped_entry(
                ns.clone(),
                spec("s", EntryScope::Scoped(ns.clone())),
                (7, 0),
                tier(2),
                &build,
            )
            .expect("added");
        assert_eq!(report.inserted, 1);
        assert!(has(&s, "s"));
        assert_eq!(s.scoped().entries(&ns).len(), 1);
        assert_eq!(s.new_entries().len(), 1);
        s.pop_scope();
        assert!(!has(&s, "s"), "N is not active outside");
        // A later activation in the outer level applies it.
        let again = s
            .activate_scoped(&ns, &build, &placed_tier)
            .expect("activation")
            .expect("not active yet");
        assert_eq!(again.inserted, 1);
        assert!(has(&s, "s"));
        assert_eq!(
            s.activate_scoped(&ns, &build, &placed_tier)
                .expect("activation"),
            None
        );
    }

    #[test]
    fn a_scoped_entry_is_not_built_where_no_level_has_its_namespace() {
        let ns = Name::mk_simple("N");
        let mut s = stack();
        let report = s
            .add_scoped_entry(
                ns.clone(),
                spec("s", EntryScope::Scoped(ns.clone())),
                (7, 0),
                tier(2),
                &failing,
            )
            .expect("nothing to build");
        assert_eq!(report.inserted, 0);
        assert_eq!(s.scoped().entries(&ns).len(), 1);
    }

    #[test]
    fn activation_with_entries_resets_delimits_local_on_top() {
        // `activateScoped` sets `delimitsLocal := true` when the namespace has entries
        // (ScopedEnvExtension.lean:314): a later local entry does not pass below.
        let ns = Name::mk_simple("N");
        let mut s = stack();
        s.add_scoped_entry(
            ns.clone(),
            spec("s", EntryScope::Scoped(ns.clone())),
            (7, 0),
            tier(1),
            &build,
        )
        .expect("added");
        s.push_scope();
        s.set_delimits_local(1);
        assert!(!s.levels()[1].delimits_local);
        s.activate_scoped(&ns, &build, &placed_tier)
            .expect("activation");
        assert!(s.levels()[1].delimits_local);
        s.add_local_entry(spec("l", EntryScope::Local), tier(2), &build)
            .expect("added");
        s.pop_scope();
        assert!(!has(&s, "l"));
    }

    #[test]
    fn activation_without_entries_keeps_delimits_local() {
        let mut s = stack();
        s.push_scope();
        s.set_delimits_local(1);
        s.activate_scoped(&Name::mk_simple("Empty"), &build, &placed_tier)
            .expect("activation");
        assert!(!s.levels()[1].delimits_local);
        assert!(s.top().active_scopes().contains(&Name::mk_simple("Empty")));
        s.add_local_entry(spec("l", EntryScope::Local), tier(2), &build)
            .expect("added");
        s.pop_scope();
        assert!(has(&s, "l"));
    }

    #[test]
    fn a_failed_activation_names_the_entry_and_changes_nothing() {
        let ns = Name::mk_simple("N");
        let mut s = stack();
        s.add_scoped_entry(
            ns.clone(),
            spec("s", EntryScope::Scoped(ns.clone())),
            (7, 0),
            tier(1),
            &build,
        )
        .expect("added");
        let before = s.top().active_scopes().clone();
        match s.activate_scoped(&ns, &failing, &placed_tier) {
            Err(StackError::ParserNotBuilt {
                namespace: Some(n),
                decl,
                ..
            }) => {
                assert_eq!(n, ns);
                assert_eq!(decl, Name::dotted("s"));
            }
            other => panic!("expected a named failure, got {other:?}"),
        }
        assert_eq!(*s.top().active_scopes(), before);
    }

    #[test]
    fn a_global_entry_already_active_in_one_level_still_enters_the_others() {
        let ns = Name::mk_simple("N");
        let mut s = stack();
        s.add_scoped_entry(
            ns.clone(),
            spec("k", EntryScope::Scoped(ns.clone())),
            (7, 0),
            tier(1),
            &build,
        )
        .expect("added");
        s.push_scope();
        s.activate_scoped(&ns, &build, &placed_tier)
            .expect("activation");
        let report = s
            .add_entry(spec("k", EntryScope::Global), tier(2), &build)
            .expect("added");
        assert_eq!(report.inserted, 1);
        assert_eq!(report.already_active, vec![1]);
        s.pop_scope();
        assert!(has(&s, "k"));
    }

    #[test]
    fn popping_the_outermost_level_does_nothing() {
        let mut s = stack();
        s.add_entry(spec("g", EntryScope::Global), tier(1), &build)
            .expect("added");
        s.pop_scope();
        assert_eq!(s.depth(), 1);
        assert!(has(&s, "g"));
    }

    #[test]
    fn add_core_dispatches_on_the_scope() {
        let ns = Name::mk_simple("N");
        let mut s = stack();
        s.push_scope();
        s.add_core(spec("g", EntryScope::Global), (7, 0), tier(1), &build)
            .expect("added");
        s.add_core(spec("l", EntryScope::Local), (7, 1), tier(1), &build)
            .expect("added");
        s.add_core(
            spec("s", EntryScope::Scoped(ns.clone())),
            (7, 2),
            tier(1),
            &build,
        )
        .expect("added");
        assert!(has(&s, "g") && has(&s, "l") && !has(&s, "s"));
        assert_eq!(s.new_entries().len(), 2);
        s.pop_scope();
        assert!(has(&s, "g") && !has(&s, "l"));
    }

    #[test]
    fn categories_enter_every_level() {
        let mut s = stack();
        s.push_scope();
        s.add_category(
            Name::mk_simple("c"),
            CategoryDecl {
                decl_name: Name::dotted("Lean.Parser.Category.c"),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        s.pop_scope();
        assert!(s.top().categories().contains_key(&Name::mk_simple("c")));
        assert!(matches!(s.new_entries()[0], NewEntry::Category { .. }));
    }

    #[cfg(feature = "instrument-faults")]
    #[test]
    fn the_planted_pop_fault_keeps_a_local_entry() {
        let mut s = stack().with_fault(StackFault::PopKeepsTop);
        s.push_scope();
        s.add_local_entry(spec("l", EntryScope::Local), tier(1), &build)
            .expect("added");
        s.pop_scope();
        assert!(has(&s, "l"), "the fault keeps the popped scope's entries");
    }
}
