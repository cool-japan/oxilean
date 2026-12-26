//! **The open declarations Lean may hold, without writing out those below a name that is in
//! doubt with everything below it** (step S4v, ninth run, and step S4w; what the declarations are: the module documentation of
//! [`super::open`]).
//!
//! The eighth run kept every open declaration Lean may hold in one list, and a name at or
//! below a rewritten definition is always in doubt, so once one entry lay there the list
//! doubled with every further opened identifier (two files of Mathlib never ended). Here the
//! entries that are **absorbed** ([`crate::env::generated`], module `absorbed`) are kept as
//! roots and steps, and everything else one by one as before. No entry is dropped and none is
//! bounded: [`PossibleOpens`] stands for the same list, in the same order.
//!
//! **The lemma.** Let `S` be absorbed and `id` an identifier without macro scopes. Then
//! `S ++ id` is absorbed, is possible as a namespace (`namespace_in_doubt`), every name strictly
//! below `S` is possible as a constant (`resolution_in_doubt`), and all of it stays true to the
//! end of the file. The proof, rule by rule, is in the module `cones` of
//! [`crate::env::generated`]. So no predicate is asked for `S ++ id`. The one exception is an
//! `S` that ends inside a private prefix and an `id` with a number: before that step the
//! entries of such roots are written out as plain ones (`PossibleOpens::release`).
//!
//! **The order.** For one opened identifier the eighth run's loop went over the namespace walk,
//! the open declarations of the scope, and then over all entries before it in their order;
//! results are de-duplicated by name, and an entry is stored at the end of the command unless
//! the port has it open or the list holds it. [`PossibleOpens`] keeps per identifier what the
//! walk and the scope gave and what was found one by one ([`Item::Step`]); [`Walk`] runs the
//! same loop again from the entries it has made so far, lazily: a reader that stops at the
//! first hit makes no entry behind it, and no subsequence of the steps is ever walked.
//!
//! **`open N (x)`** ([`Item::Deferred`]): what it can open is computed when there is no simple
//! entry at all, else only for a reader that resolves `x` or a name below it, by the same
//! function on snapshots of the tables of the moment before the command
//! ([`PossibleOpensReport::evaluations`] counts them); more than
//! [`PossibleOpens::listed_targets`] targets are kept as a set (the module
//! [`deferred`](super::deferred), step S4w).
//!
//! The copies of the tables, and the open declarations and items kept with them, share what
//! they have in common (`env::shared`, step S4w): one more such command costs a few nodes of
//! each table that changed since the last, not the tables. A copy is a value: what the file
//! declares or closes afterwards changes none of its answers.
//!
//! **What still costs as the list did** (counted in [`PossibleOpensReport`]; the crate's
//! README names them with the sizes at which they bite):
//!
//! - the entries kept one by one that are in doubt with everything below them where that is
//!   not shown to last ([`PossibleOpensReport::unsettled`]; module `cones` names the one such
//!   pair). They double with every identifier opened after them;
//! - the entries that are followed one by one for a set of targets
//!   ([`PossibleOpensReport::largest_followed`]; the module [`targets`](super::targets) says
//!   when);
//! - the names of a set of targets another module wrote for an alias, for a reader that stops at
//!   its first hit or lists up to the limit, while they are neither held nor in doubt here
//!   ([`PossibleOpensReport::largest_walked`]);
//! - a structure parent whose first hits are all the structure itself or settled.
//!
//! A reader that finds nothing among the first entries, because their `hiding` lists hold its
//! identifier or because it has macro scopes, does not make the rest of the list (step S4w: the
//! module `narrowed`).

mod narrowed;

use super::deferred::{DeferredOpen, Found};
use super::moment::Moment;
use super::open::{LeanOpen, OpenState, Tables};
#[cfg(feature = "instrument-faults")]
use super::TrackerFault;
use crate::env::decls::FileDecls;
use crate::env::generated::{has_number, AbsorbedSet, Cone, TargetSet, EXPANDED_TOUCHED_NAMES};
use crate::env::names::{NamespaceSet, OpenSource};
use crate::env::shared::SharedMap;
use crate::name::{Name, NameView};
use crate::parser::OpenDecl;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub(super) use narrowed::{held_with_macro_scopes, Interest};

/// What one opened identifier, or one `open N (x)`, added.
#[derive(Debug)]
enum Item {
    /// `open id`, `open id hiding …`: simple entries.
    Step {
        id: Name,
        command: u32,
        hiding: Vec<Name>,
        /// Entries before this one that were not absorbed when they were made and are now.
        turned: Vec<Name>,
        /// Entries before this one that were absorbed until an identifier has a number, as this
        /// one does (`env::generated`, module `cones`).
        released: Vec<Name>,
        /// What the namespace walk and the scope's open declarations gave, in order, each with
        /// whether it is absorbed.
        first: Vec<(Name, bool)>,
        /// What the entries before gave where it had to be asked: `P ++ id` for an entry that
        /// is not absorbed, and every `S ++ id` for an `id` with macro scopes.
        listed: HashMap<Name, bool>,
    },
    /// `open N (x)`, `open N renaming …`, computed.
    Explicit(Vec<OpenDecl>),
    /// The same, not computed.
    Deferred(Arc<DeferredOpen>),
}

/// The open declarations of a scope, the oldest first: `openDecls` grows at its other end.
pub(super) type Opens = SharedMap<usize, OpenDecl>;

/// A simple entry that is kept one by one.
#[derive(Clone, Debug)]
struct Plain {
    name: Name,
    hiding: Vec<Name>,
    command: u32,
    /// Everything below it is in doubt, not shown to last ([`Cone::Unsettled`]).
    unsettled: bool,
}

/// **The open declarations Lean may hold besides the scope's** (the
/// [module documentation](self)). One per tracker, for the whole file; a clone is a snapshot.
#[derive(Clone, Debug, Default)]
pub(super) struct PossibleOpens {
    items: SharedMap<usize, Arc<Item>>,
    /// The open declarations of the scope at the last command that kept them ([`Opens`]).
    opens: Opens,
    /// The absorbed simple entries.
    absorbed: AbsorbedSet,
    /// The other simple entries that are kept.
    plain: Arc<Vec<Plain>>,
    /// The planted fault of the tracker.
    #[cfg(feature = "instrument-faults")]
    pub(super) fault: TrackerFault,
    /// How many different targets an `export` lists for an alias before it keeps them as a set
    /// ([`super::targets`]); `None`: [`EXPANDED_TOUCHED_NAMES`]. A choice of the encoding: the
    /// readers answer the same (the differential test runs with small ones).
    pub(super) listed: Option<usize>,
    /// How many entries a reader makes before a narrower walk takes over ([`narrowed`]); `None`:
    /// its own constants. The readers answer the same.
    pub(super) walked: Option<usize>,
    /// In the tests of this crate: how many entries a set may follow one by one, whatever is
    /// listed ([`Self::may_follow`]); `None`: the rule. (With [`Self::listed`] set the rule follows
    /// without a bound, so a small world gives no set up.)
    #[cfg(test)]
    pub(super) follow_at_most: Option<usize>,
    command: u32,
    counts: Arc<Counts>,
}

/// The counters of a tracker and its clones.
#[derive(Debug, Default)]
struct Counts {
    questions: AtomicUsize,
    evaluations: AtomicUsize,
    largest_export: AtomicUsize,
    largest_deferred: AtomicUsize,
    largest_explicit: AtomicUsize,
    largest_parent: AtomicUsize,
    largest_numbered: AtomicUsize,
    sets: AtomicUsize,
    largest_set: AtomicUsize,
    largest_followed: AtomicUsize,
    narrowed: AtomicUsize,
    /// For the identifiers with more targets than are listed in any case, by namespace and
    /// identifier: how many were listed the last time, and whether a set took their place. Only the
    /// cost of the next one depends on it.
    answers: Mutex<HashMap<(Name, Name), (usize, bool)>>,
}

/// **What the description of the possible open declarations holds and cost** in one file
/// ([`super::ContextTracker::possible_opens_report`]): figures of an instrument, read by no
/// conclusion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PossibleOpensReport {
    /// Opened identifiers kept as steps.
    pub steps: usize,
    /// Absorbed entries the steps start from.
    pub roots: usize,
    /// Simple entries kept one by one.
    pub plain: usize,
    /// Those among them below which everything is in doubt although it is not shown to last
    /// (`env::generated`, module `cones`): they double with every identifier opened later.
    pub unsettled: usize,
    /// `open N (x)` commands kept without a result.
    pub deferred: usize,
    /// How many of them a reader made compute.
    pub evaluations: usize,
    /// Patterns of touched names.
    pub patterns: usize,
    /// Questions `open` and `export` asked the predicate of generated names for a namespace.
    pub questions: usize,
    /// The largest list an `export N (x)` went over.
    pub largest_export: usize,
    /// The largest list the evaluation of a deferred `open N (x)` went over.
    pub largest_deferred: usize,
    /// The largest list an `open N (x)` that was computed at once went over or made (no simple
    /// entry existed).
    pub largest_explicit: usize,
    /// The most entries a structure parent made before its first hit, or before the end of the
    /// list when it has none.
    pub largest_parent: usize,
    /// The most absorbed entries inside a private prefix that were written out for one opened
    /// identifier with a number (no text gives one).
    pub largest_numbered: usize,
    /// Sets of targets that were built, for an `export N (x)` or a deferred `open N (x)` with too
    /// many targets to list (step S4w: module `targets`).
    pub sets: usize,
    /// The most states of such a set.
    pub largest_set: usize,
    /// The most entries that were followed one by one for such a set.
    pub largest_followed: usize,
    /// How often a reader went on behind the first entries by a narrower walk (step S4w: module
    /// `narrowed`).
    pub narrowed: usize,
    /// The most names one reader took one by one out of the sets of targets other modules wrote for
    /// an alias.
    pub largest_walked: usize,
}

/// Which reader went over a list ([`PossibleOpens::note_size`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListReader {
    Export,
    Deferred,
    Explicit,
    Parent,
    Numbered,
}

/// What an `open N (x)` leaves for the end of the command.
#[derive(Debug)]
pub(super) enum Pending {
    Computed(Vec<OpenDecl>),
    Deferred(Box<DeferredOpen>),
}

impl PossibleOpens {
    /// The open declarations of the scope, for a command that keeps the moment before it. Those
    /// kept by an earlier command are shared.
    pub(super) fn keep_opens(&mut self, open_decls: &[OpenDecl]) {
        self.opens = self.kept_opens(open_decls);
    }

    /// `open_decls` (newest first) sharing what the last kept ones have in common with them.
    pub(super) fn kept_opens(&self, open_decls: &[OpenDecl]) -> Opens {
        let mut kept = self.opens.clone();
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::KeptScopeStale {
            return kept;
        }
        for at in open_decls.len()..kept.len() {
            kept.remove(&at);
        }
        let mut held = self.opens.values();
        for (at, d) in open_decls.iter().rev().enumerate() {
            if held.next() != Some(d) {
                kept.insert(at, d.clone());
            }
        }
        kept
    }

    /// How many targets are listed in any case ([`Self::listed`]).
    pub(super) fn listed_targets(&self) -> usize {
        self.listed.unwrap_or(EXPANDED_TOUCHED_NAMES)
    }

    /// Behind how many different targets of `id` in `ns` a set is tried first: behind that number
    /// where a set took the place of the list the last time, behind four times that number for
    /// another identifier, and where the list was the cheaper one the last time not before it is
    /// twice as long. **The first set of a file** costs the index of the imports' constants besides
    /// (some 6 MB in all, and up to 40 MB where it is given up; measured: step S4w, the second fix of
    /// part A): it is tried behind twelve times that number. After seven opened identifiers `N ++ x` has
    /// 33,025 targets, and that list is cheaper; one more identifier makes it four times as long.
    pub(super) fn first_attempt(&self, ns: &Name, id: &Name) -> usize {
        let limit = self.listed_targets();
        let is_first = self.listed.is_none() && self.counts.sets.load(Ordering::Relaxed) == 0;
        let floor = if is_first {
            limit.saturating_mul(12)
        } else {
            limit
        };
        match self.last_answer(ns, id) {
            Some((listed, false)) => floor.max(listed.saturating_mul(2)),
            None if self.listed.is_none() => floor.max(limit.saturating_mul(4)),
            _ => floor,
        }
    }

    /// How long a list becomes before the next attempt at a set, when the one behind `listed`
    /// targets was given up: from 32,768 targets on twice as long, for the entries allowed there
    /// ([`Self::may_follow`]) grow so fast that all given-up attempts together cost a third of the
    /// last one; a shorter one four times.
    pub(super) fn next_attempt(&self, listed: usize) -> usize {
        listed.saturating_mul(if listed >= 32_768 { 2 } else { 4 })
    }

    /// How many entries a set may follow one by one once `listed` different targets are listed (now,
    /// or the last time, where a set took the place of the list). After few opened identifiers one
    /// costs about five times as much as a listed target (measured: step S4w, the second fix of
    /// part A), so a quarter as many cost about what the list did so far. From 65,536 names on more are
    /// allowed, with the square of their number: a list that long is one that doubles with every
    /// opened identifier, and the list of step S4v compared each target with all others.
    pub(super) fn may_follow(&self, ns: &Name, id: &Name, listed: usize) -> usize {
        #[cfg(test)]
        if let Some(most) = self.follow_at_most {
            return most;
        }
        if self.listed.is_some() {
            return usize::MAX;
        }
        let before = match self.last_answer(ns, id) {
            Some((before, true)) => before,
            _ => 0,
        };
        let listed = listed.max(before);
        if listed < 65_536 {
            return listed / 4;
        }
        listed.saturating_mul(listed) / 32_768
    }

    /// Notes that `listed` different targets were listed for `id` in `ns`, and whether a set took
    /// their place.
    pub(super) fn note_answer(&self, ns: &Name, id: &Name, listed: usize, set: bool) {
        if self.listed.is_some() || listed <= self.listed_targets() {
            return;
        }
        let Ok(mut answers) = self.counts.answers.lock() else {
            return;
        };
        let answer = answers.entry((ns.clone(), id.clone())).or_default();
        // A set that is allowed for by the last time is reached after a shorter list.
        let longer = if answer.1 && set { answer.0 } else { 0 };
        *answer = (listed.max(longer), set);
    }

    fn last_answer(&self, ns: &Name, id: &Name) -> Option<(usize, bool)> {
        let answers = self.counts.answers.lock().ok()?;
        answers.get(&(ns.clone(), id.clone())).copied()
    }

    /// The identifiers of the deferred `open N (x)`.
    pub(super) fn deferred_identifiers(&self) -> Vec<Name> {
        let deferred = self.items.values().filter_map(|i| match &**i {
            Item::Deferred(open) => Some(&open.items),
            _ => None,
        });
        deferred.flatten().map(|(_, to)| to.clone()).collect()
    }

    /// The planted fault `TrackerFault::AbsorbedKeptOneByOne`.
    #[cfg(feature = "instrument-faults")]
    fn one_by_one(&self) -> bool {
        self.fault == TrackerFault::AbsorbedKeptOneByOne
    }

    /// Without the feature `instrument-faults` there is no fault.
    #[cfg(not(feature = "instrument-faults"))]
    fn one_by_one(&self) -> bool {
        false
    }

    /// Notes that a reader made a deferred `open N (x)` compute.
    pub(super) fn note_evaluation(&self) {
        self.counts.evaluations.fetch_add(1, Ordering::Relaxed);
    }

    /// Notes a set of targets that was built, for which `followed` entries were followed one by
    /// one.
    pub(super) fn note_set(&self, set: &TargetSet, followed: usize) {
        self.counts.sets.fetch_add(1, Ordering::Relaxed);
        let largest = &self.counts.largest_set;
        largest.fetch_max(set.states(), Ordering::Relaxed);
        let largest = &self.counts.largest_followed;
        largest.fetch_max(followed, Ordering::Relaxed);
    }

    /// The absorbed simple entries.
    pub(super) fn absorbed(&self) -> &AbsorbedSet {
        &self.absorbed
    }

    /// The figures of the file so far (`patterns` and `largest_walked` are the caller's).
    pub(super) fn report(&self) -> PossibleOpensReport {
        let (roots, steps, _) = self.absorbed.sizes();
        let get = |c: &AtomicUsize| c.load(Ordering::Relaxed);
        PossibleOpensReport {
            steps,
            roots,
            plain: self.plain.len(),
            unsettled: self.plain.iter().filter(|p| p.unsettled).count(),
            deferred: self
                .items
                .values()
                .filter(|i| matches!(***i, Item::Deferred(_)))
                .count(),
            evaluations: get(&self.counts.evaluations),
            patterns: 0,
            questions: get(&self.counts.questions),
            largest_export: get(&self.counts.largest_export),
            largest_deferred: get(&self.counts.largest_deferred),
            largest_explicit: get(&self.counts.largest_explicit),
            largest_parent: get(&self.counts.largest_parent),
            largest_numbered: get(&self.counts.largest_numbered),
            sets: get(&self.counts.sets),
            largest_set: get(&self.counts.largest_set),
            largest_followed: get(&self.counts.largest_followed),
            narrowed: get(&self.counts.narrowed),
            largest_walked: 0,
        }
    }

    /// Notes how many entries a reader that costs as the list did went over.
    pub(super) fn note_size(&self, reader: ListReader, size: usize) {
        match reader {
            ListReader::Export => &self.counts.largest_export,
            ListReader::Deferred => &self.counts.largest_deferred,
            ListReader::Explicit => &self.counts.largest_explicit,
            ListReader::Parent => &self.counts.largest_parent,
            ListReader::Numbered => &self.counts.largest_numbered,
        }
        .fetch_max(size, Ordering::Relaxed);
    }

    /// Notes a question to the predicate.
    pub(super) fn note_question(&self) {
        self.counts.questions.fetch_add(1, Ordering::Relaxed);
    }

    /// The entries in the order of the list, made as they are read.
    pub(super) fn walk(&self) -> Walk<'_> {
        Walk {
            possible: self,
            out: Vec::new(),
            stored: HashSet::new(),
            explicit: Vec::new(),
            entries: Vec::new(),
            command: 0,
            item: 0,
            stage: Stage::Begin,
            found: HashSet::new(),
            work: 0,
            decls: None,
            held: OnceCell::new(),
            interest: None,
            narrowed: 0,
        }
    }

    /// [`Self::walk`] for a reader of names that may have macro scopes: `decls` says which of them
    /// are held.
    pub(super) fn walk_over<'a>(&'a self, decls: &'a FileDecls) -> Walk<'a> {
        Walk {
            decls: Some(decls),
            ..self.walk()
        }
    }

    /// The identifiers of the explicit entries, those of the deferred commands among them.
    pub(super) fn explicit_identifiers(&self) -> Vec<Name> {
        let mut out = self.deferred_identifiers();
        for i in self.items.values() {
            if let Item::Explicit(decls) = &**i {
                out.extend(decls.iter().filter_map(|d| match d {
                    OpenDecl::Explicit { id, .. } => Some(id.clone()),
                    OpenDecl::Simple { .. } => None,
                }));
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// The first half of an `open` command, before the port's own elaboration: what Lean may
    /// hold after it, given the tables before it. `decls` and `namespaces` are those tables,
    /// `st` the scope.
    pub(super) fn begin(
        &mut self,
        decls: &FileDecls,
        namespaces: &NamespaceSet,
        st: &OpenState,
        command: LeanOpen,
    ) -> Option<Pending> {
        self.command += 1;
        match command {
            LeanOpen::Simple(ids) => {
                let mut turned = self.turn(decls);
                for id in &ids {
                    let turned = std::mem::take(&mut turned);
                    self.step(decls, namespaces, st, id, &[], turned);
                }
                None
            }
            LeanOpen::Hiding { ns, except } => {
                let turned = self.turn(decls);
                self.step(decls, namespaces, st, &ns, &except, turned);
                None
            }
            LeanOpen::Explicit { ns, items } => {
                if self.absorbed.is_empty() && self.plain.is_empty() {
                    if let Some(found) = self.computed(decls, namespaces, st, &ns, &items) {
                        return Some(Pending::Computed(found));
                    }
                }
                self.keep_opens(&st.open_decls);
                let tables = Tables {
                    decls,
                    namespaces,
                    possible: self,
                };
                Some(Pending::Deferred(Box::new(DeferredOpen {
                    before: Moment::new(&tables, st),
                    ns,
                    items,
                    in_scope: Vec::new(),
                    result: OnceLock::new(),
                })))
            }
        }
    }

    /// What an `open N (x)` can open, where no simple entry exists; `None` where an item has too
    /// many targets to list.
    fn computed(
        &self,
        decls: &FileDecls,
        namespaces: &NamespaceSet,
        st: &OpenState,
        ns: &Name,
        items: &[(Name, Name)],
    ) -> Option<Vec<OpenDecl>> {
        let tables = Tables {
            decls,
            namespaces,
            possible: self,
        };
        let mut found = Vec::new();
        for item in tables.explicit(st, ns, items, ListReader::Explicit) {
            let Found::Listed(list) = item.found else {
                return None;
            };
            found.extend(list.into_iter().map(|decl_name| OpenDecl::Explicit {
                id: item.to.clone(),
                decl_name,
            }));
        }
        self.note_size(ListReader::Explicit, found.len());
        Some(found)
    }

    /// The second half: `in_scope` are the open declarations the port has after the command;
    /// an entry the command made that is one of them is not kept.
    pub(super) fn end(&mut self, in_scope: &[OpenDecl], pending: Option<Pending>) {
        let command = self.command;
        match pending {
            None => {}
            Some(Pending::Computed(mut decls)) => {
                decls.retain(|d| !in_scope.contains(d));
                if !decls.is_empty() {
                    self.push(Item::Explicit(decls));
                }
                return;
            }
            Some(Pending::Deferred(mut open)) => {
                open.keep_the_ports(in_scope);
                self.push(Item::Deferred(Arc::from(open)));
                return;
            }
        }
        for d in in_scope {
            let OpenDecl::Simple { ns, except } = d else {
                continue;
            };
            let last_first = (0..self.items.len()).rev();
            let last_first = last_first.map_while(|at| self.items.get(&at));
            let made = last_first.map_while(|i| match &**i {
                Item::Step {
                    id,
                    command: c,
                    hiding,
                    first,
                    listed,
                    ..
                } if *c == command => Some((id, hiding, first, listed)),
                _ => None,
            });
            // `listed` too: two names with macro scopes append to the anonymous name.
            let here = made.into_iter().any(|(id, h, first, listed)| {
                h == except
                    && (id.is_suffix_of(ns)
                        || listed.contains_key(ns)
                        || first.iter().any(|(n, _)| n == ns))
            });
            if here {
                self.absorbed
                    .drop_entry(command, ns.clone(), except.clone());
            }
        }
        let absorbed = &self.absorbed;
        if self
            .plain
            .iter()
            .any(|p| absorbed.is_dropped(p.command, &p.name, &p.hiding))
        {
            let kept: Vec<Plain> = self
                .plain
                .iter()
                .filter(|p| !absorbed.is_dropped(p.command, &p.name, &p.hiding))
                .cloned()
                .collect();
            self.plain = Arc::new(kept);
        }
    }

    /// The simple entries kept one by one.
    #[cfg(test)]
    pub(super) fn plain_entries(&self) -> Vec<(Name, Vec<Name>)> {
        self.plain
            .iter()
            .map(|p| (p.name.clone(), p.hiding.clone()))
            .collect()
    }

    fn push(&mut self, item: Item) {
        self.items.insert(self.items.len(), Arc::new(item));
    }

    /// The entries kept one by one that a rewritten definition has absorbed since: from now on
    /// they are roots.
    fn turn(&mut self, decls: &FileDecls) -> Vec<Name> {
        let mut turned = Vec::new();
        let mut kept = Vec::new();
        for p in self.plain.iter() {
            if !self.one_by_one() && decls.is_absorbed(&p.name) {
                self.absorbed.push_root(&p.name, p.command, &p.hiding);
                turned.push(p.name.clone());
            } else {
                kept.push(p.clone());
            }
        }
        if !turned.is_empty() {
            self.plain = Arc::new(kept);
        }
        turned
    }

    /// One opened identifier: asks what has to be asked one by one and keeps the rest as a
    /// step.
    fn step(
        &mut self,
        decls: &FileDecls,
        namespaces: &NamespaceSet,
        st: &OpenState,
        id: &Name,
        hiding: &[Name],
        turned: Vec<Name>,
    ) {
        let command = self.command;
        let one_by_one = self.one_by_one();
        let released = self.release(decls, id);
        let tables = Tables {
            decls,
            namespaces,
            possible: self,
        };
        let mark = |n: Name| {
            let absorbed = !one_by_one && decls.is_absorbed(&n);
            (n, absorbed)
        };
        let first: Vec<(Name, bool)> = tables
            .lean_namespaces(&st.curr_namespace, &mut st.open_decls.as_slice(), id)
            .into_iter()
            .map(mark)
            .collect();
        let mut asked: HashSet<Name> = first.iter().map(|(n, _)| n.clone()).collect();
        let mut listed: HashMap<Name, bool> = HashMap::new();
        for p in self.plain.iter() {
            let candidate = p.name.append(id);
            if asked.insert(candidate.clone()) && tables.namespace_possible(&candidate) {
                listed.extend([mark(candidate)]);
            }
        }
        // No name with macro scopes is ever in doubt: `S ++ id` is possible only where it is
        // registered.
        if id.has_macro_scopes() && !self.absorbed.is_empty() {
            let own = id.extract_macro_scopes();
            for n in namespaces.with_macro_scopes() {
                let view = n.extract_macro_scopes();
                if !own.name.is_suffix_of(&view.name) {
                    continue;
                }
                let mut above = view.name.clone();
                for _ in 0..own.name.get_num_parts() {
                    above = above.get_prefix();
                }
                if above.append(id) == n
                    && self.absorbed.holds(&above, false, &|_| true)
                    && asked.insert(n.clone())
                {
                    listed.insert(n, false);
                }
            }
        }
        if !id.has_macro_scopes() {
            let read = self.absorbed.push_step(id, command, hiding);
            self.note_size(ListReader::Numbered, read);
        }
        // In the order of the names: a written pattern holds the roots in the order they were
        // pushed, and that must be the same in every run.
        let mut in_order: Vec<(&Name, &bool)> = listed.iter().collect();
        in_order.sort();
        for (name, absorbed) in first.iter().map(|(n, a)| (n, a)).chain(in_order) {
            if *absorbed {
                self.absorbed.push_root(name, command, hiding);
            } else if !self
                .plain
                .iter()
                .any(|p| p.name == *name && p.hiding == hiding)
            {
                let unsettled = decls.cone(name) == Cone::Unsettled;
                Arc::make_mut(&mut self.plain).push(Plain {
                    name: name.clone(),
                    hiding: hiding.to_vec(),
                    command,
                    unsettled,
                });
            }
        }
        self.push(Item::Step {
            id: id.clone(),
            command,
            hiding: hiding.to_vec(),
            turned,
            released,
            first,
            listed,
        });
    }

    /// Before the step of an `id` with a number: the entries inside a private prefix that are
    /// absorbed only until then are kept one by one from here on (the next command makes roots
    /// of them again). Their names.
    fn release(&mut self, decls: &FileDecls, id: &Name) -> Vec<Name> {
        if id.has_macro_scopes() || !has_number(id) {
            return Vec::new();
        }
        let weak = |n: &Name| decls.cone(n) == Cone::UntilNumber;
        let entries = self.absorbed.release(&weak);
        self.note_size(ListReader::Numbered, entries.len());
        let mut released = Vec::new();
        for (name, command, hiding) in entries {
            if !weak(&name) {
                self.absorbed.push_root(&name, command, &hiding);
                continue;
            }
            released.push(name.clone());
            let plain = Arc::make_mut(&mut self.plain);
            if !plain.iter().any(|p| p.name == name && p.hiding == hiding) {
                plain.push(Plain {
                    name,
                    hiding,
                    command,
                    unsettled: false,
                });
            }
        }
        released
    }
}

/// The entries that are not absorbed, for the reader that takes the absorbed ones as a pattern
/// (`note_touched_constants`); the order is not the list's.
pub(super) struct PlainPart<'a>(pub(super) &'a PossibleOpens);

impl<'a> PlainPart<'a> {
    /// The namespaces of the simple entries.
    pub(super) fn namespaces(&self) -> impl Iterator<Item = &Name> {
        self.0.plain.iter().map(|p| &p.name)
    }

    /// What the deferred `open N (x)` that a resolution of `id` reads keep as sets, which
    /// [`OpenSource::each_open`] leaves out: the opened identifier and its targets.
    pub(super) fn sets(&self, id: &Name) -> Vec<(Name, &'a TargetSet)> {
        let mut out = Vec::new();
        let possible: &'a PossibleOpens = self.0;
        for i in possible.items.values() {
            if let Item::Deferred(open) = &**i {
                out.extend(open.sets(id));
            }
        }
        out
    }
}

impl OpenSource for PlainPart<'_> {
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        for p in self.0.plain.iter() {
            visit(&OpenDecl::Simple {
                ns: p.name.clone(),
                except: p.hiding.clone(),
            })?;
        }
        for i in self.0.items.values() {
            match &**i {
                Item::Step { .. } => {}
                Item::Explicit(decls) => decls.iter().try_for_each(&mut *visit)?,
                Item::Deferred(open) => {
                    if round.is_some() {
                        open.each(round, false, visit)?;
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }
}

/// An entry of the list.
#[derive(Debug)]
enum Listed {
    Decl(OpenDecl),
    Deferred(Arc<DeferredOpen>),
}

/// Where the loop of an [`Item`] stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Begin,
    /// The next result of the walk and the scope, and the number of entries at the start.
    First(usize, usize),
    /// The next entry to extend, and the number of entries there were at the start.
    Extend(usize, usize),
}

/// A simple entry as the loop of the next identifier sees it.
#[derive(Debug)]
struct Open {
    name: Name,
    absorbed: bool,
    /// Kept after its command: neither the port's nor the list's already.
    stored: bool,
}

/// **The list, made as it is read** (the [module documentation](self)). What is made is kept,
/// so a second reading (the next round of a resolution) starts from it. A reader that has seen
/// the first entries and wants more gets them from the module [`narrowed`].
#[derive(Debug)]
pub(super) struct Walk<'a> {
    possible: &'a PossibleOpens,
    out: Vec<Listed>,
    stored: HashSet<(Name, Vec<Name>)>,
    explicit: Vec<OpenDecl>,
    entries: Vec<Open>,
    command: u32,
    item: usize,
    stage: Stage,
    /// The names of the present identifier (de-duplicated by name).
    found: HashSet<Name>,
    /// Elementary steps, for the tests of the count of work.
    work: usize,
    /// Which names are held, for the names with macro scopes.
    decls: Option<&'a FileDecls>,
    /// Those that have macro scopes.
    held: OnceCell<Vec<Name>>,
    /// The entries that can matter to a reader of all simple entries.
    pub(super) interest: Option<Interest>,
    /// The most entries a narrower walk made.
    narrowed: usize,
}

impl Walk<'_> {
    /// The number of entries made so far.
    pub(super) fn made(&self) -> usize {
        self.out.len().max(self.narrowed)
    }

    /// The entries behind the first ones by a narrower walk ([`narrowed`]); `None`: there is none
    /// for this reader.
    fn narrower(
        &self,
        round: Option<&Name>,
        from: usize,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> Option<(ControlFlow<()>, usize)> {
        let possible = self.possible;
        match (round, self.decls) {
            (None, _) => {
                let interest = self.interest.as_ref()?;
                Some(narrowed::within(possible, None, interest, visit))
            }
            (Some(round), _) if !round.has_macro_scopes() => {
                Some(narrowed::first_shown(possible, round, from, visit))
            }
            (Some(round), Some(decls)) => {
                let held = self.held.get_or_init(|| held_with_macro_scopes(decls));
                #[cfg(feature = "instrument-faults")]
                let held: &[Name] = if possible.fault == TrackerFault::ScopedHeldForgotten {
                    &[]
                } else {
                    held
                };
                let interest = Interest::of_round(held, round);
                Some(narrowed::within(possible, Some(round), &interest, visit))
            }
            (Some(_), None) => None,
        }
    }

    /// How many entries are made one after the other before [`Self::narrower`] takes over.
    fn first_entries(&self, round: Option<&Name>) -> usize {
        let scoped = self.interest.is_some() || round.is_some_and(Name::has_macro_scopes);
        self.possible.walked.unwrap_or(if scoped {
            narrowed::WALKED_SCOPED
        } else {
            narrowed::WALKED
        })
    }

    #[cfg(test)]
    pub(super) fn work(&self) -> usize {
        self.work
    }

    /// The whole list, the deferred commands computed at their places.
    #[cfg(test)]
    pub(super) fn everything(&mut self) -> Vec<OpenDecl> {
        while self.advance() {}
        let mut out = Vec::new();
        for e in &self.out {
            match e {
                Listed::Decl(d) => out.push(d.clone()),
                Listed::Deferred(open) => {
                    let _ = open.each(None, true, &mut |d| {
                        out.push(d.clone());
                        ControlFlow::Continue(())
                    });
                }
            }
        }
        out
    }

    /// Makes entries until there are more than `at`; `false`: the list ends before.
    fn reach(&mut self, at: usize) -> bool {
        while self.out.len() <= at {
            if !self.advance() {
                return false;
            }
        }
        true
    }

    /// One elementary step of the loop; `false` at the end.
    fn advance(&mut self) -> bool {
        let possible = self.possible;
        let Some(item) = possible.items.get(&self.item) else {
            return false;
        };
        self.work += 1;
        match &**item {
            Item::Explicit(decls) => {
                for d in decls {
                    if !self.explicit.contains(d) {
                        self.explicit.push(d.clone());
                        self.out.push(Listed::Decl(d.clone()));
                    }
                }
                self.item += 1;
            }
            Item::Deferred(open) => {
                self.out.push(Listed::Deferred(open.clone()));
                self.item += 1;
            }
            Item::Step {
                id,
                command,
                hiding,
                turned,
                released,
                first,
                listed,
            } => match self.stage {
                Stage::Begin => {
                    if *command != self.command {
                        self.entries.retain(|e| e.stored);
                        self.command = *command;
                    }
                    for e in self.entries.iter_mut() {
                        e.absorbed |= turned.contains(&e.name);
                        e.absorbed &= !released.contains(&e.name);
                    }
                    self.found.clear();
                    self.stage = Stage::First(0, self.entries.len());
                }
                Stage::First(i, n) => match first.get(i) {
                    Some((name, absorbed)) => {
                        self.keep(name.clone(), *absorbed, *command, hiding);
                        self.stage = Stage::First(i + 1, n);
                    }
                    None => self.stage = Stage::Extend(0, n),
                },
                Stage::Extend(i, n) if i < n => {
                    let e = &self.entries[i];
                    let name = e.name.append(id);
                    let by_lemma = e.absorbed && !id.has_macro_scopes();
                    let absorbed = if by_lemma {
                        Some(true)
                    } else {
                        listed.get(&name).copied()
                    };
                    if let Some(absorbed) = absorbed {
                        self.keep(name, absorbed, *command, hiding);
                    }
                    self.stage = Stage::Extend(i + 1, n);
                }
                Stage::Extend(..) => {
                    self.item += 1;
                    self.stage = Stage::Begin;
                }
            },
        }
        true
    }

    /// One result of the present identifier.
    fn keep(&mut self, name: Name, absorbed: bool, command: u32, hiding: &[Name]) {
        if !self.found.insert(name.clone()) {
            return;
        }
        let stored = !self.possible.absorbed.is_dropped(command, &name, hiding)
            && self.stored.insert((name.clone(), hiding.to_vec()));
        if stored {
            self.out.push(Listed::Decl(OpenDecl::Simple {
                ns: name.clone(),
                except: hiding.to_vec(),
            }));
        }
        self.entries.push(Open {
            name,
            absorbed,
            stored,
        });
    }
}

impl OpenSource for Walk<'_> {
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let mut at = 0;
        let first = self.first_entries(round);
        while self.reach(at) {
            if at == first {
                // What was handed over already is handed over again: that changes no answer.
                if let Some((found, made)) = self.narrower(round, first, visit) {
                    self.narrowed = self.narrowed.max(made);
                    let count = &self.possible.counts.narrowed;
                    count.fetch_add(1, Ordering::Relaxed);
                    return found;
                }
            }
            match &self.out[at] {
                Listed::Decl(d) => visit(d)?,
                Listed::Deferred(open) => {
                    if round.is_some() {
                        open.each(round, true, visit)?;
                    }
                }
            }
            at += 1;
        }
        ControlFlow::Continue(())
    }
}

/// The certain walk of the namespaces above the current one (`resolveNamespaceUsingScope?`,
/// `Lean/ResolveName.lean:237-247`), handed over from the innermost outward until `visit`
/// stops it.
pub(super) fn scope_candidates(
    curr: &Name,
    id: &Name,
    visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
) {
    let mut scope = curr.clone();
    loop {
        match scope.view() {
            NameView::Str(prefix, _) => {
                if visit(scope.append(id)).is_break() {
                    return;
                }
                scope = prefix.clone();
            }
            NameView::Anonymous => {
                let root = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
                let _ = visit(root);
                return;
            }
            NameView::Num(..) => return,
        }
    }
}
