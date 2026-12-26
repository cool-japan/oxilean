//! **An `open N (x)` or `open N renaming y → x` whose result is found when a reader asks for
//! it** (step S4v, ninth run; as sets since step S4w).
//!
//! What such a command can open is, for each item `y → x`, every constant Lean's `resolveId`
//! can answer for `y` in every namespace `N` can be ([`super::open`], `each_id_target`), the
//! results of the items before it being open already (`open Lean Elab`). After `k` opened
//! identifiers below an absorbed name that is a product of 2^k namespaces and 2^k open
//! declarations, the same as for an `export N (y)` ([`super::targets`]), and it is kept in the
//! same way: the targets of an item are listed up to
//! [`super::possible::PossibleOpens::listed_targets`] different ones, and are a
//! [`TargetSet`] beyond that ([`Found`]).
//!
//! **What the readers do with a set.** A resolution of `x ++ r` asks `c ++ r` for every target
//! `c` of `x` (`resolveOpenDecls`, `Lean/ResolveName.lean:192-197`).
//!
//! - The reader that stops at its first hit (a structure's parent) and the one that lists up to
//!   the limit get the `c` one by one in the list's order, made as they are read
//!   ([`DeferredOpen::each`]).
//! - The touched constants (rule (f)) are all the `c ++ r`: the set with `r` behind every name
//!   ([`TargetSet::followed_by`]), as a pattern. It is asked, not possible, so nothing has to be
//!   shown.
//! - The targets of a LATER `open` or `export` whose name `d` begins with `x`, `d = x ++ r`, hold
//!   those `c ++ r` that are held or in doubt. **The lemma**: a name the automaton of a set reads is
//!   in doubt with everything below it, to the end of the file. The automaton reads `n` only
//!   where `n` is at or below a name whose cone is `Lasting` or `UntilNumber` (module `cones` of
//!   [`crate::env::generated`]), or where no constant and no name of a rule lies at or below
//!   the beginning of `n` and `n` is in doubt all the same: then a rule on the components alone holds
//!   it ((b), (c), a `let rec` of a `variable` command), and each of those gives a cone at `n`
//!   itself. So every `c ++ r` is in doubt, for every `r` without a number, and the automaton
//!   goes on behind its ends with the `r` of the later command. **A third case does not last**:
//!   below a structure with parents every NAME is in doubt although no cone is there
//!   (`every_name_below_in_doubt`), and a later declaration right below the structure ends that. The set
//!   keeps those names ([`TargetSet::rests_on`]) and the later command asks them again; where one
//!   of them fails, the names of the automaton are asked one by one down to the next name below
//!   which everything is in doubt (`still_in_doubt` of the module [`super::targets`]).
//!   `possible_tests::reviewed_tests::what_ends_the_doubt_below_a_structure_with_parents_is_seen_behind_a_set`
//!   runs the events; planted `TrackerFault::TargetsRestNotAsked`. The names of the set that were asked
//!   one by one are asked one by one again. With a number among the later identifiers (no text
//!   gives one) every `c` is asked, and counted (`PossibleOpensReport::largest_numbered`).
//!
//! **What the port opened itself is no part of the result** (`in_scope`): it is taken out by the
//! pair of identifier and constant, AFTER every item is found, for a later item of the command reads
//! the whole result of the earlier ones. Out of an automaton one name is taken by the
//! product with the path of its components ([`TargetSet::without_name`]).

use super::moment::Moment;
use super::open::{OpenState, Tables};
use super::possible::ListReader;
#[cfg(feature = "instrument-faults")]
use super::TrackerFault;
use crate::env::generated::TargetSet;
use crate::name::Name;
use crate::parser::OpenDecl;
use std::cell::OnceCell;
use std::ops::ControlFlow;
use std::sync::OnceLock;

/// The targets of one identifier.
#[derive(Clone, Debug)]
pub(super) enum Found {
    /// In the order of the list algorithm.
    Listed(Vec<Name>),
    /// Too many to list.
    Set(TargetSet),
}

/// What one item `from → to` of an `open N (…)` can open.
#[derive(Clone, Debug)]
pub(super) struct ItemTargets {
    pub(super) from: Name,
    pub(super) to: Name,
    pub(super) found: Found,
}

/// The results of the items of one command that come before the one at hand.
#[derive(Clone, Copy)]
pub(super) struct Earlier<'a> {
    pub(super) tables: Tables<'a>,
    pub(super) state: &'a OpenState,
    pub(super) ns: &'a Name,
    pub(super) items: &'a [ItemTargets],
}

impl Earlier<'_> {
    /// The targets of the item `at` in the order of the list, one by one.
    fn each_target(
        &self,
        at: usize,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let Some(item) = self.items.get(at) else {
            return ControlFlow::Continue(());
        };
        match &item.found {
            Found::Listed(list) => list.iter().cloned().try_for_each(visit),
            Found::Set(_) => {
                let before = Earlier {
                    items: &self.items[..at],
                    ..*self
                };
                let reader = ListReader::Deferred;
                self.tables.each_target(
                    self.state,
                    self.ns,
                    &item.from,
                    Some(before),
                    reader,
                    visit,
                )
            }
        }
    }

    /// The explicit open declarations a resolution of `round` reads.
    pub(super) fn each_open(
        &self,
        round: &Name,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        for (at, item) in self.items.iter().enumerate() {
            if item.to.is_prefix_of(round) {
                self.each_target(at, &mut |decl_name| {
                    visit(&OpenDecl::Explicit {
                        id: item.to.clone(),
                        decl_name,
                    })
                })?;
            }
        }
        ControlFlow::Continue(())
    }
}

/// The inputs of the command, the tables of the moment before it, and the result once a reader
/// asked for it.
#[derive(Debug)]
pub(super) struct DeferredOpen {
    pub(super) before: Moment,
    pub(super) ns: Name,
    /// The identifier read in `ns` and the one opened.
    pub(super) items: Vec<(Name, Name)>,
    /// The explicit open declarations of its identifiers the port had after the command: not
    /// among the result.
    pub(super) in_scope: Vec<OpenDecl>,
    pub(super) result: OnceLock<Results>,
}

/// The results of a [`DeferredOpen`].
#[derive(Debug)]
pub(super) struct Results {
    /// Everything Lean can open.
    whole: Vec<ItemTargets>,
    /// Without what the port opened itself.
    kept: Vec<ItemTargets>,
}

impl DeferredOpen {
    /// Whether one of the opened identifiers is `id` or a prefix of it: only then does Lean's
    /// resolution of `id` read the entries (`resolveOpenDecls`, `Lean/ResolveName.lean:192-197`).
    fn answers(&self, id: &Name) -> bool {
        self.items.iter().any(|(_, to)| to.is_prefix_of(id))
    }

    /// Keeps of the open declarations the port has after the command those the result can hold.
    pub(super) fn keep_the_ports(&mut self, in_scope: &[OpenDecl]) {
        for d in in_scope {
            let opened = |id: &Name| self.items.iter().any(|(_, to)| to == id);
            if matches!(d, OpenDecl::Explicit { id, .. } if opened(id))
                && !self.in_scope.contains(d)
            {
                self.in_scope.push(d.clone());
            }
        }
    }

    fn results(&self) -> &Results {
        self.result.get_or_init(|| {
            self.before.possible.note_evaluation();
            let tables = self.before.tables();
            let whole = tables.explicit(
                &self.before.state(),
                &self.ns,
                &self.items,
                ListReader::Deferred,
            );
            let kept = whole.iter().map(|item| self.without_the_ports(item));
            let results = Results {
                kept: kept.collect(),
                whole,
            };
            #[cfg(test)]
            if self.before.possible.listed == Some(0) {
                self.the_sets_are_the_lists(&results);
            }
            results
        })
    }

    /// Whether the port had `to → c` open after the command.
    fn is_the_ports(&self, to: &Name, c: &Name) -> bool {
        self.in_scope.iter().any(
            |d| matches!(d, OpenDecl::Explicit { id, decl_name } if id == to && decl_name == c),
        )
    }

    fn without_the_ports(&self, item: &ItemTargets) -> ItemTargets {
        let mut item = item.clone();
        match &mut item.found {
            Found::Listed(list) => list.retain(|c| !self.is_the_ports(&item.to, c)),
            Found::Set(set) => {
                #[cfg(feature = "instrument-faults")]
                if self.before.possible.fault == TrackerFault::OpenSetKeepsThePorts {
                    return item;
                }
                for d in &self.in_scope {
                    if let OpenDecl::Explicit { id, decl_name } = d {
                        if *id == item.to {
                            *set = set.without_name(decl_name);
                        }
                    }
                }
            }
        }
        item
    }

    /// The entries a resolution of `round` reads (`None`: all), in the order of the list; those
    /// kept as a set only with `sets`.
    pub(super) fn each(
        &self,
        round: Option<&Name>,
        sets: bool,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        if !round.is_none_or(|r| self.answers(r)) {
            return ControlFlow::Continue(());
        }
        self.each_of(self.results(), round, sets, visit)
    }

    fn each_of(
        &self,
        results: &Results,
        round: Option<&Name>,
        sets: bool,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let state = OnceCell::new();
        let whole = || Earlier {
            tables: self.before.tables(),
            state: state.get_or_init(|| self.before.state()),
            ns: &self.ns,
            items: &results.whole,
        };
        for (at, item) in results.kept.iter().enumerate() {
            if !round.is_none_or(|r| item.to.is_prefix_of(r)) {
                continue;
            }
            let mut hand_over = |decl_name| {
                visit(&OpenDecl::Explicit {
                    id: item.to.clone(),
                    decl_name,
                })
            };
            match &item.found {
                Found::Listed(list) => list.iter().cloned().try_for_each(hand_over)?,
                Found::Set(_) if sets => whole().each_target(at, &mut |c| {
                    if self.is_the_ports(&item.to, &c) {
                        return ControlFlow::Continue(());
                    }
                    hand_over(c)
                })?,
                Found::Set(_) => {}
            }
        }
        ControlFlow::Continue(())
    }

    /// Each set has the names of the list and no other (the tests with every item kept as a set).
    #[cfg(test)]
    fn the_sets_are_the_lists(&self, results: &Results) {
        for item in &results.kept {
            let Found::Set(set) = &item.found else {
                continue;
            };
            let mut list = std::collections::BTreeSet::new();
            let _ = self.each_of(results, Some(&item.to), true, &mut |d| {
                if let OpenDecl::Explicit { id, decl_name } = d {
                    if *id == item.to {
                        list.insert(decl_name.clone());
                    }
                }
                ControlFlow::Continue(())
            });
            // Several items can open one identifier.
            let mut named = std::collections::BTreeSet::new();
            for other in results.kept.iter().filter(|o| o.to == item.to) {
                match &other.found {
                    Found::Set(set) => {
                        named.extend(set.names_up_to(usize::MAX).unwrap_or_default())
                    }
                    Found::Listed(names) => named.extend(names.iter().cloned()),
                }
            }
            assert_eq!(named, list, "what `{}` opens", item.to);
            assert!(set
                .names_up_to(usize::MAX)
                .is_some_and(|n| n.is_subset(&list)));
            super::possible_tests::deferred_tests::note_a_set(named.len());
        }
    }

    /// The entries a resolution of `round` reads that are kept as sets: identifier and targets.
    pub(super) fn sets(&self, round: &Name) -> Vec<(Name, &TargetSet)> {
        if !self.answers(round) {
            return Vec::new();
        }
        let kept = self.results().kept.iter();
        kept.filter(|item| item.to.is_prefix_of(round))
            .filter_map(|item| match &item.found {
                Found::Set(set) => Some((item.to.clone(), set)),
                Found::Listed(_) => None,
            })
            .collect()
    }
}
