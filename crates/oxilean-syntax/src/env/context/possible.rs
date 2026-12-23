//! **The open declarations Lean may hold, without writing out those below a rewritten
//! definition** (step S4v, ninth run; what the declarations are: the module documentation of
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
//! `S ++ id` is absorbed (also when `id` completes a private prefix that `S` starts: then the
//! anonymous name is rewritten, else `S` is not absorbed), is possible as a namespace
//! (`namespace_in_doubt` answers by the name above it), every name strictly below `S` is
//! possible as a constant (`resolution_in_doubt`), and all of it stays true to the end of the
//! file, because the set of the file only grows and that of the imports is fixed. So no
//! predicate is asked for `S ++ id`.
//!
//! **The order.** For one opened identifier the eighth run's loop went over the namespace walk,
//! the open declarations of the scope, and then over all entries before it in their order;
//! results are de-duplicated by name, and an entry is stored at the end of the command unless
//! the port has it open or the list holds it. [`PossibleOpens`] keeps per identifier what the
//! walk and the scope gave and what was found one by one ([`Item::Step`]); [`Walk`] runs the
//! same loop again from the entries it has made so far, lazily: a reader that stops at the
//! first hit makes no entry behind it, and no subsequence of the steps is ever walked.
//!
//! **`open N (x)`** ([`Item::Deferred`]): the product over the namespaces and entries is
//! computed when there is no simple entry at all, else only for a reader that resolves `x` or a
//! name below it, by the same function on snapshots of the tables of the moment before the
//! command ([`PossibleOpensReport::evaluations`] counts them).
//!
//! **What still costs as the list did** (counted in [`PossibleOpensReport`]; the crate's
//! README names them with the sizes at which they bite):
//!
//! - the entries kept one by one that a rule holds in doubt with everything below them
//!   ([`PossibleOpensReport::plain`]): below a constant a component a generator can have made
//!   (rule (a) of [`crate::env::generated`] answers by that pair, so when `T.low` is in doubt
//!   every `T.low ++ id` is), a component `inst…` or `_…`, a recorded `let rec` of a `variable`
//!   command. They double with every identifier opened after them;
//! - an `export N (x)` and the evaluation of a deferred `open N (x)`: every namespace `N` can be
//!   against every entry, a product, so a few hundred entries are enough;
//! - a structure parent whose first hit comes late or never: written with macro scopes, or
//!   hidden by the `hiding` lists of the entries.

use super::open::{LeanOpen, OpenState, Tables};
use crate::env::decls::FileDecls;
use crate::env::generated::AbsorbedSet;
use crate::env::names::{NamespaceSet, OpenSource};
use crate::name::{Name, NameView};
use crate::parser::OpenDecl;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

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

/// A simple entry that is kept one by one.
#[derive(Clone, Debug)]
struct Plain {
    name: Name,
    hiding: Vec<Name>,
    command: u32,
}

/// **The open declarations Lean may hold besides the scope's** (the
/// [module documentation](self)). One per tracker, for the whole file; a clone is a snapshot.
#[derive(Clone, Debug, Default)]
pub(super) struct PossibleOpens {
    items: Arc<Vec<Arc<Item>>>,
    /// The absorbed simple entries.
    absorbed: AbsorbedSet,
    /// The other simple entries that are kept.
    plain: Arc<Vec<Plain>>,
    /// The planted fault `TrackerFault::AbsorbedKeptOneByOne`.
    pub(super) one_by_one: bool,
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
}

/// Which reader went over a list ([`PossibleOpens::note_size`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListReader {
    Export,
    Deferred,
    Explicit,
    Parent,
}

/// What an `open N (x)` leaves for the end of the command.
#[derive(Debug)]
pub(super) enum Pending {
    Computed(Vec<OpenDecl>),
    Deferred(Box<DeferredOpen>),
}

/// An `open N (x)` or `open N renaming x → y` whose result is computed when a reader asks for
/// it: the inputs, and the tables of the moment before the command.
#[derive(Debug)]
pub(super) struct DeferredOpen {
    state: OpenState,
    command: LeanOpen,
    decls: FileDecls,
    namespaces: NamespaceSet,
    possible: PossibleOpens,
    /// The explicit open declarations the port had after the command: not among the result.
    in_scope: Vec<OpenDecl>,
    result: OnceLock<Vec<OpenDecl>>,
}

impl DeferredOpen {
    /// Whether one of the opened identifiers is `id` or a prefix of it: only then does Lean's
    /// resolution of `id` read the entries (`resolveOpenDecls`, `Lean/ResolveName.lean:192-197`).
    fn answers(&self, id: &Name) -> bool {
        match &self.command {
            LeanOpen::Explicit { items, .. } => items.iter().any(|(_, to)| to.is_prefix_of(id)),
            _ => false,
        }
    }

    fn result(&self) -> &[OpenDecl] {
        self.result.get_or_init(|| {
            let counts = &self.possible.counts;
            counts.evaluations.fetch_add(1, Ordering::Relaxed);
            let tables = Tables {
                decls: &self.decls,
                namespaces: &self.namespaces,
                possible: &self.possible,
            };
            let (mut found, size) = tables.explicit(&self.state, &self.command);
            self.possible.note_size(ListReader::Deferred, size);
            found.retain(|d| !self.in_scope.contains(d));
            found
        })
    }
}

impl PossibleOpens {
    /// The absorbed simple entries.
    pub(super) fn absorbed(&self) -> &AbsorbedSet {
        &self.absorbed
    }

    /// The figures of the file so far (`patterns` is the caller's).
    pub(super) fn report(&self) -> PossibleOpensReport {
        let (roots, steps, _) = self.absorbed.sizes();
        let get = |c: &AtomicUsize| c.load(Ordering::Relaxed);
        PossibleOpensReport {
            steps,
            roots,
            plain: self.plain.len(),
            deferred: self
                .items
                .iter()
                .filter(|i| matches!(***i, Item::Deferred(_)))
                .count(),
            evaluations: get(&self.counts.evaluations),
            patterns: 0,
            questions: get(&self.counts.questions),
            largest_export: get(&self.counts.largest_export),
            largest_deferred: get(&self.counts.largest_deferred),
            largest_explicit: get(&self.counts.largest_explicit),
            largest_parent: get(&self.counts.largest_parent),
        }
    }

    /// Notes how many entries a reader that costs as the list did went over.
    pub(super) fn note_size(&self, reader: ListReader, size: usize) {
        match reader {
            ListReader::Export => &self.counts.largest_export,
            ListReader::Deferred => &self.counts.largest_deferred,
            ListReader::Explicit => &self.counts.largest_explicit,
            ListReader::Parent => &self.counts.largest_parent,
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
        }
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
            LeanOpen::Explicit { .. } if self.absorbed.is_empty() && self.plain.is_empty() => {
                let tables = Tables {
                    decls,
                    namespaces,
                    possible: self,
                };
                let (found, size) = tables.explicit(st, &command);
                self.note_size(ListReader::Explicit, size.max(found.len()));
                Some(Pending::Computed(found))
            }
            LeanOpen::Explicit { .. } => Some(Pending::Deferred(Box::new(DeferredOpen {
                state: st.clone(),
                command,
                decls: decls.clone(),
                namespaces: namespaces.clone(),
                possible: self.clone(),
                in_scope: Vec::new(),
                result: OnceLock::new(),
            }))),
        }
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
                open.in_scope = in_scope
                    .iter()
                    .filter(|d| matches!(d, OpenDecl::Explicit { .. }))
                    .cloned()
                    .collect();
                self.push(Item::Deferred(Arc::from(open)));
                return;
            }
        }
        for d in in_scope {
            let OpenDecl::Simple { ns, except } = d else {
                continue;
            };
            let made = self.items.iter().rev().map_while(|i| match &**i {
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
        Arc::make_mut(&mut self.items).push(Arc::new(item));
    }

    /// The entries kept one by one that a rewritten definition has absorbed since: from now on
    /// they are roots.
    fn turn(&mut self, decls: &FileDecls) -> Vec<Name> {
        let mut turned = Vec::new();
        let mut kept = Vec::new();
        for p in self.plain.iter() {
            if !self.one_by_one && decls.is_absorbed(&p.name) {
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
        let one_by_one = self.one_by_one;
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
            self.absorbed.push_step(id, command, hiding);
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
                Arc::make_mut(&mut self.plain).push(Plain {
                    name: name.clone(),
                    hiding: hiding.to_vec(),
                    command,
                });
            }
        }
        self.push(Item::Step {
            id: id.clone(),
            command,
            hiding: hiding.to_vec(),
            turned,
            first,
            listed,
        });
    }
}

/// The entries that are not absorbed, for the reader that takes the absorbed ones as a pattern
/// (`note_touched_constants`); the order is not the list's.
pub(super) struct PlainPart<'a>(pub(super) &'a PossibleOpens);

impl PlainPart<'_> {
    /// The namespaces of the simple entries.
    pub(super) fn namespaces(&self) -> impl Iterator<Item = &Name> {
        self.0.plain.iter().map(|p| &p.name)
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
        for i in self.0.items.iter() {
            match &**i {
                Item::Step { .. } => {}
                Item::Explicit(decls) => decls.iter().try_for_each(&mut *visit)?,
                Item::Deferred(open) => {
                    if round.is_some_and(|r| open.answers(r)) {
                        open.result().iter().try_for_each(&mut *visit)?;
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
/// so a second reading (the next round of a resolution) starts from it.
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
}

impl Walk<'_> {
    /// The number of entries made so far.
    pub(super) fn made(&self) -> usize {
        self.out.len()
    }

    #[cfg(test)]
    pub(super) fn work(&self) -> usize {
        self.work
    }

    /// The whole list, the deferred commands computed at their places.
    #[cfg(test)]
    pub(super) fn everything(&mut self) -> Vec<OpenDecl> {
        while self.advance() {}
        let entries = self.out.iter();
        entries
            .flat_map(|e| match e {
                Listed::Decl(d) => vec![d.clone()],
                Listed::Deferred(open) => open.result().to_vec(),
            })
            .collect()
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
        let Some(item) = possible.items.get(self.item) else {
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
        while self.reach(at) {
            match &self.out[at] {
                Listed::Decl(d) => visit(d)?,
                Listed::Deferred(open) => {
                    if round.is_some_and(|r| open.answers(r)) {
                        open.result().iter().try_for_each(&mut *visit)?;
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
