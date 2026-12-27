//! **What an `export N (x)`, or an `open N (x)`, can stand for in Lean, as a set** (step S4w; which targets those are:
//! the module documentation of [`super::open`], `each_id_target`).
//!
//! After `k` opened identifiers below an absorbed name ([`super::possible`]) `N` can be 2^k
//! namespaces `S ++ N`, and Lean's fallback asks `O ++ S ++ N ++ x` for 2^k open declarations
//! `O` in each. The list algorithm wrote the products out. Here the targets are handed over one
//! by one as the list had them (`Tables::each_target`), and a reader that needs all of them
//! lists them, or takes a set, as rules of lengths decide (`Tables::targets`; a set is tried once
//! the list has passed a length, and is given up where it would follow too many names one by one
//! for the length of the list; up to [`super::possible::PossibleOpens::listed_targets`] different
//! ones are listed in any case): the alias keeps the list, or [`Targets`], the inputs of the
//! command (the same names in the same order, for a reader that stops at its first hit) with
//! their [`TargetSet`] (for one that needs them all).
//!
//! **The set.** Write `D` for the names `n ++ x`, `n` a namespace `N` can be: `S ++ N ++ x` for
//! every absorbed entry `S`, and finitely many more. A `d` of `D` that is certain is its own only
//! target (`resolveId`). For every other `d` the names asked are, each with its private forms
//! (`env::names::each_asked`):
//!
//! | asked | here |
//! |---|---|
//! | `d`, and `p ++ d` for a prefix `p` of the current namespace | `G ++ d` for finitely many `G` |
//! | `d` without `_root_` | the `d` that begin with it, by [`Build::at_or_below`] |
//! | `P ++ d` for an open declaration of the scope or a possible one kept one by one that does not hide `d` | `G ++ d`, without the hidden `d` |
//! | `O ++ d` for an absorbed entry `O` that does not hide `d` | the automaton of the entries before that of `D` |
//! | `c ++ r` for an explicit open declaration `y → c`, `d = y ++ r` | `G = c` with the `d` that begin with `y` |
//! | the same where the declaration's targets are a set themselves (the module `deferred`) | the automaton of the set, with the `d` that begin with `y` behind its ends |
//! | the targets of the aliases among them, and theirs | by name, and the set of an alias that has one (one another module wrote is asked again: what put its names in doubt there may be hidden here) |
//!
//! A target is an asked name that is held or in doubt. **The lemma** of the module `cones` of
//! [`crate::env::generated`] settles most of them: once `G ++ S'` (`S'` a root with some of the
//! steps) is a name below which everything is in doubt to the end of the file, so is every
//! `G ++ S' ++ …`; for `O ++ d` that is so at once. So one state per step stands for all of them.
//! The same where every NAME below `G ++ S'` is in doubt and no namespace is, below a structure
//! with parents ([`Build::every_name_below`]); a later declaration can end that, so the set keeps
//! the names it was asked for and a later command asks them again ([`Build::still_in_doubt`]).
//! Before that point the names are followed one by one, but only while a constant or a name some
//! rule reads begins with them ([`Build::is_above_a_known_name`]; a name another module's
//! touched pattern stands for is one), or while they are held or in doubt themselves: every rule of
//! the predicate reads the name's own components, or compares a name at or above it with such a
//! name, and the reserved shapes (rule (e)) stand below a name that is held or in doubt, which may
//! be a sibling's (`P.foo_iff`, rule (d)) or a reserved shape again. So below a name that is above
//! no known name and is not in doubt itself only the components decide, whatever the name
//! ([`Build::quiet`]: one state per step again). Names below a cone that is not shown to last
//! (`Cone::Unsettled`) are asked one by one, as everywhere.
//!
//! What ends inside a private prefix is followed one by one when an identifier has a number (no
//! text gives one).
//!
//! **A set that takes in earlier sets** (the last row of the table: the sets of the aliases among
//! the names asked, which are the sets of the command's own alias where that alias is one of them,
//! `namespace N` / `export N (x)`) holds their states once: the automaton is written in its smallest
//! form (the module `targets` of [`crate::env::generated`], third fix of part A), so the second such
//! `export` makes a set equal to the first one's and the alias keeps one. **The list goes on where
//! it does not grow**: a target the alias lists already costs the list nothing, so it does not count
//! against the length behind which a set is tried (`Tables::targets`); an `export` whose targets the
//! alias has listed one by one already leaves the list as it is, as the list algorithm did.

use super::deferred::{Found, ItemTargets};
use super::moment::Moment;
use super::open::{OpenState, Tables};
use super::possible::{ListReader, PlainPart};
use crate::env::decls::{AliasTargets, FileDecls};
use crate::env::generated::{
    has_number, inside_private_prefix, AbsorbedRoot, AbsorbedSet, Cone, SplitSet, TargetBuilder,
    TargetSet,
};
use crate::env::known::KnownNames;
use crate::env::names::{Declarations, OpenSource};
use crate::env::view::mk_private_name;
use crate::name::{Name, NameView};
use crate::parser::OpenDecl;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::ControlFlow;
use std::rc::Rc;

/// The targets of one identifier of an `export` where they are too many to list: the inputs of
/// the command, and the set of the targets.
#[derive(Debug)]
pub(super) struct Targets {
    before: Moment,
    ns: Name,
    id: Name,
    set: TargetSet,
}

impl Targets {
    pub(super) fn new(
        tables: &Tables<'_>,
        state: &OpenState,
        ns: &Name,
        id: &Name,
        set: TargetSet,
    ) -> Targets {
        Targets {
            before: Moment::new(tables, state),
            ns: ns.clone(),
            id: id.clone(),
            set,
        }
    }
}

impl AliasTargets for Targets {
    fn set(&self) -> &TargetSet {
        &self.set
    }

    fn each(&self, visit: &mut dyn FnMut(Name) -> ControlFlow<()>) -> ControlFlow<()> {
        let reader = ListReader::Export;
        let state = self.before.state();
        let tables = self.before.tables();
        tables.each_target(&state, &self.ns, &self.id, None, reader, visit)
    }
}

/// The work around a set that is given up, in the tests of this crate: a count of work (third fix
/// of step S4w, part A). The last two are 0 unless the planted fault
/// `TrackerFault::GivenUpSetReadOn` reads on.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GivenUpWork {
    /// The attempts at a set that gave none.
    pub(super) attempts: usize,
    /// The entries of a part read into a set behind the moment it was given up.
    pub(super) read_behind: usize,
    /// The given-up sets whose automaton was finished all the same.
    pub(super) finished: usize,
}

#[cfg(test)]
thread_local! {
    /// [`GivenUpWork`] of the test's thread.
    pub(super) static GIVEN_UP_WORK: std::cell::Cell<GivenUpWork> =
        const { std::cell::Cell::new(GivenUpWork { attempts: 0, read_behind: 0, finished: 0 }) };
}

/// Notes work around a set that is given up ([`GivenUpWork`]).
#[cfg(test)]
pub(super) fn note_given_up(note: impl Fn(&mut GivenUpWork)) {
    GIVEN_UP_WORK.with(|cell| {
        let mut work = cell.get();
        note(&mut work);
        cell.set(work);
    });
}

/// `n ++ m` component by component (no macro scopes are moved).
fn join(n: &Name, m: &Name) -> Name {
    let parts = m.components().into_iter();
    parts.fold(n.clone(), |acc, c| Name::mk_component(&acc, c))
}

/// `n` without its first components `prefix`.
pub(super) fn without_prefix(n: &Name, prefix: &Name) -> Option<Name> {
    if !prefix.is_prefix_of(n) {
        return None;
    }
    let rest = n.components().split_off(prefix.get_num_parts());
    let parts = rest.into_iter();
    Some(parts.fold(Name::anonymous(), |acc, c| Name::mk_component(&acc, c)))
}

/// `n` without its last components `suffix`.
fn without_suffix(n: &Name, suffix: &Name) -> Option<Name> {
    if !suffix.is_suffix_of(n) {
        return None;
    }
    let mut out = n.clone();
    for _ in 0..suffix.get_num_parts() {
        out = out.get_prefix();
    }
    Some(out)
}

/// Before what the names `d` stand.
#[derive(Clone, Debug)]
struct Head {
    /// `G`; `None`: a name below which everything is in doubt, or no question is asked (the
    /// names asked, not the targets).
    before: Option<Name>,
    /// The components of `d` that `before` replaces.
    replaced: Name,
    /// The `d` that are not asked here.
    left_out: Rc<BTreeSet<Name>>,
}

/// An entry at which the walk over the steps stands.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Entry {
    /// Its name without [`Head::replaced`].
    name: Name,
    /// The first step that extends it.
    from: usize,
    /// The command that made it.
    command: u32,
    /// Kept after its command.
    live: bool,
}

/// The part of `D` that begins with a name.
#[derive(Debug, Default)]
struct Part {
    entries: Vec<Entry>,
    /// The `d` that are named one by one, without that name.
    names: BTreeSet<Name>,
}

struct Build<'a> {
    tables: Tables<'a>,
    absorbed: &'a AbsorbedSet,
    /// `N ++ x`, and `N`.
    tail: Name,
    ns: Name,
    /// Whether an absorbed entry with `N` behind it can be a namespace (not for an `N` with macro
    /// scopes: those are registered or none, and are among `others`).
    below_entries: bool,
    /// Names are asked: the automaton of the targets. Else that of the names asked.
    asks: bool,
    /// Some identifier has a number.
    numbers: bool,
    /// The certain `d`.
    certain: Rc<BTreeSet<Name>>,
    /// The `d` whose namespace is no absorbed entry with `N`.
    others: BTreeSet<Name>,
    /// The constants of the file and the names of the rules; those of the imports are kept
    /// (`ImportedDecls::known_constants`).
    known: Rc<KnownNames>,
    let_recs: Rc<Vec<Name>>,
    out: TargetBuilder,
    end: u32,
    heads: Vec<Head>,
    entries: HashMap<(usize, Entry), u32>,
    parts: HashMap<(Option<Name>, Vec<Name>), u32>,
    /// `loose[j]`: an entry below which everything is in doubt may be extended by step `j` or a
    /// later one.
    loose: Option<Vec<u32>>,
    quiet: HashMap<(usize, Name, bool), u32>,
    quiet_name: Option<Name>,
    /// The entries that were followed one by one.
    followed: usize,
    /// More of them are not followed: the set is given up.
    most: usize,
    #[cfg(feature = "instrument-faults")]
    fault: super::TrackerFault,
}

impl Build<'_> {
    fn possible(&self, n: &Name) -> bool {
        self.tables.decls.contains(n) || self.tables.decls.resolution_in_doubt(n)
    }

    /// [`Self::possible`] for a name of which only the components decide: then everything below it
    /// is in doubt too (the lemma of the module `deferred`).
    fn possible_by_components(&self, n: &Name) -> bool {
        let possible = self.possible(n);
        debug_assert!(!possible || self.is_settled(n), "{n}: no cone");
        possible
    }

    /// Whether a constant or a name a rule reads begins with `n` or with its user name.
    fn is_above_a_known_name(&self, n: &Name) -> bool {
        let user = crate::command::names::private_to_user_name(n);
        let imported = &self.tables.decls.imported.known_constants().beginnings;
        [n, &user]
            .into_iter()
            .any(|n| n.is_anonymous() || self.known.begins_one(n) || imported.begins_one(n))
            || self
                .tables
                .decls
                .generated
                .as_ref()
                .is_some_and(|g| g.begins_a_touched_name(n) || g.begins_a_touched_name(&user))
    }

    /// The names asked where two names with macro scopes meet, which append to the anonymous one:
    /// itself where `id` is read in one of the `namespaces`; and with its private forms where a
    /// name of `moved` stands before a `d`.
    fn nameless(
        &self,
        namespaces: &[Name],
        id: &Name,
        moved: &[(&Name, &Vec<Name>)],
        private: &[Name],
    ) -> Vec<Name> {
        if !id.has_macro_scopes() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if namespaces.iter().any(Name::has_macro_scopes) {
            out.push(Name::anonymous());
        }
        let met = moved.iter().any(|(_, hiding)| {
            let asked =
                |d: &Name| d.has_macro_scopes() && !hiding.contains(d) && !self.certain.contains(d);
            let mut found = self.others.iter().any(asked);
            if !found && self.below_entries {
                self.absorbed.each_entry(&mut |s, _| {
                    found = self.is_namespace(s) && asked(&s.append(&self.ns).append(id));
                    !found
                });
            }
            found
        });
        if met {
            out.push(Name::anonymous());
            out.extend(private.iter().cloned());
        }
        out
    }

    /// Whether everything below `n` that the identifiers of the file give is in doubt to the end
    /// of the file.
    fn is_settled(&self, n: &Name) -> bool {
        if self.numbers && (n.is_anonymous() || inside_private_prefix(n)) {
            return false;
        }
        matches!(self.tables.decls.cone(n), Cone::Lasting | Cone::UntilNumber)
    }

    /// Whether every name below `n` is in doubt although nothing holds the namespaces below it:
    /// below a structure with parents. A target is a name, and it is asked now, so this settles
    /// the names below `n` like a cone.
    fn every_name_below(&self, n: &Name) -> bool {
        !(self.numbers && (n.is_anonymous() || inside_private_prefix(n)))
            && self.tables.decls.cone(n) == Cone::None
            && self.tables.decls.every_name_below_in_doubt(n)
    }

    /// Whether everything that can be read below `n` is in doubt now.
    fn all_below(&self, n: &Name) -> bool {
        self.is_settled(n) || self.every_name_below(n)
    }

    /// The names of `set`, a set the file made earlier, that are in doubt with everything below
    /// them now: the automaton as it is where it is known to hold still ([`TargetSet::rests_on`];
    /// `whole`: nothing else speaks against it), else asked name by name.
    fn still_in_doubt(&mut self, set: &TargetSet, whole: bool) -> SplitSet {
        #[cfg(feature = "instrument-faults")]
        let asked_again = self.fault != super::TrackerFault::TargetsRestNotAsked;
        #[cfg(not(feature = "instrument-faults"))]
        let asked_again = true;
        if whole && (!asked_again || set.rests_on().iter().all(|n| self.all_below(n))) {
            return set.unsplit();
        }
        let rests: RefCell<BTreeSet<Name>> = RefCell::default();
        let mut split = set.split(self.most.saturating_sub(self.followed), &|n| {
            // The names of the set have the number that completes a private prefix, which ends the
            // doubt `_private` itself is in: they are followed to its end.
            if inside_private_prefix(n) {
                return false;
            }
            let settled = self.is_settled(n);
            let every_name = !settled && self.every_name_below(n);
            if every_name {
                rests.borrow_mut().insert(n.clone());
            }
            settled || every_name
        });
        split.rests = rests.into_inner();
        self.followed += split.followed;
        split
    }

    /// The set is given up: too much is followed one by one.
    fn is_given_up(&self) -> bool {
        self.followed > self.most
    }

    /// Whether nothing more is read into the set and it is not finished: it is given up, and
    /// `target_set` answers `None` whatever it holds (third fix of step S4w, part A: a first
    /// attempt that was given up paid the reads of a whole set, and the next one paid them again).
    fn ends_early(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault == super::TrackerFault::GivenUpSetReadOn {
            return false;
        }
        self.is_given_up()
    }

    /// The entries at or below `prefix` that no entry at or below it made, and the `d` that end
    /// below it although their entry does not begin with it.
    fn at_or_below(&self, prefix: &Name) -> Part {
        let mut part = Part::default();
        let roots = self
            .absorbed
            .roots()
            .iter()
            .filter(|_| self.below_entries)
            .map(|r| Entry {
                name: r.name.clone(),
                from: r.from,
                command: r.command,
                live: !self.absorbed.is_dropped(r.command, &r.name, &r.hiding),
            });
        let mut open: Vec<Entry> = roots.collect();
        let mut seen: HashSet<Entry> = open.iter().cloned().collect();
        while let Some(e) = open.pop() {
            if let Some(name) = without_prefix(&e.name, prefix) {
                part.entries.push(Entry { name, ..e });
                continue;
            }
            if !e.name.is_prefix_of(prefix) {
                continue;
            }
            let d = join(&e.name, &self.tail);
            if e.live && self.is_namespace(&e.name) {
                part.names.extend(without_prefix(&d, prefix));
            }
            for next in self.extended(&e, &e.name) {
                if seen.insert(next.clone()) {
                    open.push(next);
                }
            }
        }
        part.names
            .extend(self.others.iter().filter_map(|d| without_prefix(d, prefix)));
        // The order of the numbers of the states: the same in every run.
        part.entries
            .sort_by(|a, b| (&a.name, a.from, a.command).cmp(&(&b.name, b.from, b.command)));
        part
    }

    /// Whether `N` below the entry `s` is a namespace Lean may hold: always, but where a number
    /// can complete a private prefix.
    fn is_namespace(&self, s: &Name) -> bool {
        !self.numbers || self.tables.namespace_possible(&s.append(&self.ns))
    }

    /// The entries one step makes of `e`, whose whole name is `name`.
    fn extended(&self, e: &Entry, name: &Name) -> Vec<Entry> {
        let steps = self.absorbed.steps().iter().enumerate().skip(e.from);
        steps
            .filter(|(_, s)| e.live || s.command == e.command)
            .map(|(j, s)| Entry {
                name: join(&e.name, &s.id),
                from: j + 1,
                command: s.command,
                live: !self
                    .absorbed
                    .is_dropped(s.command, &join(name, &s.id), &s.hiding),
            })
            .collect()
    }

    /// The state that reads `part` behind `head`, and the names of it that were asked.
    fn part(&mut self, head: Head, part: &Part) -> u32 {
        let start = self.out.state();
        for d in &part.names {
            if head.left_out.contains(&join(&head.replaced, d)) {
                continue;
            }
            match &head.before {
                // No name with macro scopes is in doubt: the constants that end like `d` are asked
                // by `target_set`.
                None if self.asks && d.has_macro_scopes() => {}
                None => self.out.read(start, d, self.end),
                Some(g) => {
                    let name = join(g, d);
                    if self.possible(&name) {
                        self.out.name(name);
                    }
                }
            }
        }
        self.heads.push(head);
        let at = self.heads.len() - 1;
        for e in &part.entries {
            // A set that is given up is thrown away: nothing more is read into it.
            if self.ends_early() {
                break;
            }
            #[cfg(test)]
            if self.is_given_up() {
                note_given_up(|work| work.read_behind += 1);
            }
            let to = self.entry(at, e.clone());
            self.out.read(start, &e.name, to);
        }
        start
    }

    /// The state behind the entry `e`.
    fn entry(&mut self, head: usize, e: Entry) -> u32 {
        if self.is_given_up() {
            return self.end;
        }
        let key = (head, e);
        if let Some(s) = self.entries.get(&key) {
            return *s;
        }
        let (_, e) = &key;
        let e = e.clone();
        let state = self.out.state();
        self.entries.insert(key, state);
        let Head {
            before,
            replaced,
            left_out,
        } = self.heads[head].clone();
        let name = join(&replaced, &e.name);
        let full = before.as_ref().map(|g| join(g, &e.name));
        let lasting = full.as_ref().is_none_or(|n| self.is_settled(n));
        let settled = lasting || full.as_ref().is_some_and(|n| self.every_name_below(n));
        if let Some(n) = full.as_ref().filter(|_| settled && !lasting) {
            self.out.rest_on(n.clone());
        }
        // The names one of whose further names is an exception.
        let alone = self.absorbed.dropped_names().any(|d| name.is_prefix_of(d))
            || left_out.iter().any(|d| name.is_prefix_of(d))
            || (self.numbers && (name.is_anonymous() || inside_private_prefix(&name)));
        if settled && !alone {
            let loose = self.loose(e.from);
            self.out.read(state, &self.tail.clone(), self.end);
            self.out.read(state, &Name::anonymous(), loose);
            return state;
        }
        // Nothing decides but the components (the module documentation).
        let by_components = |n: &Name| {
            let numbered = self.numbers && (n.is_anonymous() || inside_private_prefix(n));
            let special = settled || alone || numbered;
            let user = crate::command::names::private_to_user_name(n);
            !special
                && self.tables.decls.cone(n) == Cone::None
                && !self.is_above_a_known_name(n)
                && !self.possible(n)
                && (user == *n || !self.possible(&user))
        };
        if let Some(full) = full.as_ref().filter(|n| by_components(n)) {
            let base = self
                .quiet_name
                .get_or_insert_with(|| Name::mk_str(full, "\u{1}"))
                .clone();
            let last = self.unfinished(full);
            // The first step is taken below the name itself.
            let own = self.possible_by_components(&join(&join(&base, &last), &self.tail));
            if own {
                self.out.read(state, &self.tail.clone(), self.end);
            }
            let next = self.quiet(e.from, &last);
            self.out.read(state, &Name::anonymous(), next);
            return state;
        }
        self.followed += 1;
        if e.live && self.is_namespace(&name) && !left_out.contains(&join(&name, &self.tail)) {
            match &full {
                Some(full) if !settled => {
                    let n = join(full, &self.tail);
                    if self.possible(&n) {
                        self.out.name(n);
                    }
                }
                _ => self.out.read(state, &self.tail.clone(), self.end),
            }
        }
        for next in self.extended(&e, &name) {
            let id = self.absorbed.steps()[next.from - 1].id.clone();
            let to = self.entry(head, next);
            self.out.read(state, &id, to);
        }
        state
    }

    /// The state in which everything read so far has everything below it in doubt, and the step
    /// `at` or a later one may follow.
    fn loose(&mut self, at: usize) -> u32 {
        if self.loose.is_none() {
            let steps = self.absorbed.steps();
            let states: Vec<u32> = (0..=steps.len()).map(|_| self.out.state()).collect();
            for (j, s) in steps.iter().enumerate() {
                let taken = self.out.state();
                self.out.read(states[j], &s.id, taken);
                self.out.read(taken, &self.tail, self.end);
                self.out.read(taken, &Name::anonymous(), states[j + 1]);
                self.out.read(states[j], &Name::anonymous(), states[j + 1]);
            }
            self.loose = Some(states);
        }
        self.loose.as_ref().map_or(self.end, |l| l[at])
    }

    /// The last components of `n` that a recorded `let rec` begins with, for the rule that asks
    /// what a name ENDS with.
    fn unfinished(&self, n: &Name) -> Name {
        let parts = n.components();
        for from in 0..parts.len() {
            let end = parts[from..]
                .iter()
                .fold(Name::anonymous(), |acc, c| Name::mk_component(&acc, *c));
            if self
                .let_recs
                .iter()
                .any(|r| end != *r && end.is_prefix_of(r))
            {
                return end;
            }
        }
        Name::anonymous()
    }

    /// The state behind a name that is above no known name and ends with `last`, where the step
    /// `at` or a later one may follow: only the components decide.
    fn quiet(&mut self, at: usize, last: &Name) -> u32 {
        let key = (at, last.clone(), true);
        if let Some(s) = self.quiet.get(&key) {
            return *s;
        }
        let state = self.out.state();
        self.quiet.insert(key, state);
        let Some(step) = self.absorbed.steps().get(at) else {
            return state;
        };
        let base = self.quiet_name.clone().unwrap_or_default();
        let name = join(&join(&base, last), &step.id);
        let to = if self.is_settled(&name) {
            let taken = self.out.state();
            let loose = self.loose(at + 1);
            self.out.read(taken, &self.tail.clone(), self.end);
            self.out.read(taken, &Name::anonymous(), loose);
            taken
        } else {
            let next = self.unfinished(&join(last, &step.id));
            let key = (at + 1, next.clone(), false);
            match self.quiet.get(&key) {
                Some(s) => *s,
                None => {
                    let taken = self.out.state();
                    self.quiet.insert(key, taken);
                    if self.possible_by_components(&join(&join(&base, &next), &self.tail)) {
                        self.out.read(taken, &self.tail.clone(), self.end);
                    }
                    let further = self.quiet(at + 1, &next);
                    self.out.read(taken, &Name::anonymous(), further);
                    taken
                }
            }
        };
        self.out.read(state, &step.id.clone(), to);
        let later = self.quiet(at + 1, last);
        self.out.read(state, &Name::anonymous(), later);
        state
    }

    /// `D` behind an entry with the `hiding` list `hiding`.
    fn all_behind(&mut self, before: Option<Name>, hiding: &[Name]) -> u32 {
        #[cfg(feature = "instrument-faults")]
        let hiding = if self.fault == super::TrackerFault::TargetsHidingIgnored {
            &[]
        } else {
            hiding
        };
        let mut left_out = (*self.certain).clone();
        left_out.extend(
            hiding
                .iter()
                .filter(|h| self.tail.is_suffix_of(h) || self.others.contains(*h))
                .cloned(),
        );
        let key = (before.clone(), left_out.iter().cloned().collect());
        if let Some(s) = self.parts.get(&key) {
            return *s;
        }
        let head = Head {
            before: before.filter(|_| self.asks),
            replaced: Name::anonymous(),
            left_out: Rc::new(left_out),
        };
        let all = self.at_or_below(&Name::anonymous());
        let state = self.part(head, &all);
        self.parts.insert(key, state);
        state
    }

    /// `O ++ d` for the absorbed entries `O` that do not hide `d`, behind `form` (the private
    /// prefix of a module, or nothing).
    fn behind_entries(&mut self, start: u32, form: &Name) {
        let steps = self.absorbed.steps().len();
        // `later[j]`: step `j` or a later one may follow.
        let later: Vec<u32> = (0..=steps).map(|_| self.out.state()).collect();
        for (j, s) in self.absorbed.steps().iter().enumerate() {
            let taken = self.out.state();
            self.out.read(later[j], &s.id, taken);
            #[cfg(feature = "instrument-faults")]
            let d = if self.fault == super::TrackerFault::TargetsStepHidingIgnored {
                self.all_behind(None, &[])
            } else {
                self.all_behind(None, &s.hiding)
            };
            #[cfg(not(feature = "instrument-faults"))]
            let d = self.all_behind(None, &s.hiding);
            self.out.read(taken, &Name::anonymous(), d);
            self.out.read(taken, &Name::anonymous(), later[j + 1]);
            self.out.read(later[j], &Name::anonymous(), later[j + 1]);
        }
        let mut made: HashMap<(Entry, Vec<Name>), u32> = HashMap::new();
        let mut open: Vec<(Entry, Vec<Name>)> = Vec::new();
        for r in self.absorbed.roots() {
            let AbsorbedRoot {
                name,
                from,
                command,
                hiding,
            } = r;
            let e = Entry {
                name: name.clone(),
                from: *from,
                command: *command,
                live: !self.absorbed.is_dropped(*command, name, hiding),
            };
            let key = (e, hiding.clone());
            let to = *made.entry(key.clone()).or_insert_with(|| {
                open.push(key);
                self.out.state()
            });
            let behind = join(form, name);
            self.out.read(start, &behind, to);
        }
        while let Some((e, hiding)) = open.pop() {
            let state = made[&(e.clone(), hiding.clone())];
            let full = join(form, &e.name);
            let settled = self.is_settled(&full);
            if e.live {
                let d = self.all_behind((!settled).then(|| full.clone()), &hiding);
                self.out.read(state, &Name::anonymous(), d);
            }
            let alone = self
                .absorbed
                .dropped_names()
                .any(|d| e.name.is_prefix_of(d));
            if settled && !alone {
                self.out.read(state, &Name::anonymous(), later[e.from]);
                continue;
            }
            for next in self.extended(&e, &e.name) {
                let step = &self.absorbed.steps()[next.from - 1];
                let key = (next, step.hiding.clone());
                let to = *made.entry(key.clone()).or_insert_with(|| {
                    open.push(key);
                    self.out.state()
                });
                self.out.read(state, &step.id, to);
            }
        }
    }
}

/// The namespaces `ns` can be that are no absorbed entry with `ns` behind it.
fn other_namespaces(tables: &Tables<'_>, st: &OpenState, ns: &Name) -> Vec<Name> {
    let mut opens = Listed {
        scope: &st.open_decls,
        plain: PlainPart(tables.possible),
    };
    let mut out = tables.lean_namespaces(&st.curr_namespace, &mut opens, ns);
    if ns.has_macro_scopes() {
        // Never in doubt: those that are registered.
        let own = ns.extract_macro_scopes();
        for n in tables.namespaces.with_macro_scopes() {
            let Some(above) = without_suffix(&n.extract_macro_scopes().name, &own.name) else {
                continue;
            };
            let held =
                above.append(ns) == n && tables.possible.absorbed().holds(&above, false, &|_| true);
            if held && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// The open declarations of the scope and the possible ones that are kept one by one.
struct Listed<'a> {
    scope: &'a [OpenDecl],
    plain: PlainPart<'a>,
}

impl OpenSource for Listed<'_> {
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        self.scope.iter().try_for_each(&mut *visit)?;
        self.plain.each_open(round, visit)
    }
}

/// The aliases that the names of `start`, or those `asked` accepts, are, followed to the end:
/// the targets that are listed, and the sets. `with_listed`: `start` has the listed targets of its
/// names already (what [`crate::env::names::each_asked`] hands over), so they are not looked up
/// a second time.
pub(super) fn followed<'a>(
    decls: &'a FileDecls,
    tables_as_lean: bool,
    start: Vec<Name>,
    with_listed: bool,
    asked: &dyn Fn(&Name) -> bool,
) -> (Vec<Name>, Vec<&'a TargetSet>) {
    let view = decls.lean_view_listed(tables_as_lean);
    let mut seen: HashSet<Name> = start.iter().cloned().collect();
    let keys: BTreeSet<&Name> = decls.alias_keys().collect();
    let asked = keys.iter().copied().filter(|k| asked(k)).cloned();
    let mut open: Vec<(Name, bool)> = start.into_iter().map(|n| (n, with_listed)).collect();
    open.extend(asked.map(|n| (n, false)));
    let (mut targets, mut sets): (Vec<Name>, Vec<&TargetSet>) = (Vec::new(), Vec::new());
    while let Some((n, listed)) = open.pop() {
        if !listed {
            for t in view.aliases(&n, false) {
                if seen.insert(t.clone()) {
                    open.push((t.clone(), false));
                    targets.push(t);
                }
            }
        }
        if tables_as_lean {
            continue;
        }
        for set in decls.possible_alias_sets(&n) {
            if sets.iter().any(|s| std::ptr::eq(*s, set)) {
                continue;
            }
            sets.push(set);
            let held = keys.iter().copied().filter(|k| set.holds(k)).cloned();
            open.extend(held.map(|n| (n, false)));
        }
    }
    (targets, sets)
}

/// The set of the targets of the identifier `id` of an `export ns (id)` or an `open ns (id)` in
/// the state `st`, after the items `earlier` of the same command; `None` where more than `most`
/// entries had to be followed one by one for it.
pub(super) fn target_set(
    tables: &Tables<'_>,
    st: &OpenState,
    ns: &Name,
    id: &Name,
    earlier: &[ItemTargets],
    most: usize,
) -> Option<TargetSet> {
    #[cfg(feature = "instrument-faults")]
    let fault = tables.possible.fault;
    let decls = tables.decls;
    let absorbed = tables.possible.absorbed();
    let namespaces = other_namespaces(tables, st, ns);
    let tail = ns.append(id);
    let resolved = matches!(id.extract_macro_scopes().name.view(), NameView::Str(..));
    let others: BTreeSet<Name> = namespaces
        .iter()
        .map(|n| n.append(id))
        .filter(|d| !d.is_anonymous())
        .collect();
    // Then no target is in doubt. (Two names with macro scopes append to the anonymous one, so a
    // namespace can have none although `ns` has.)
    let scoped = tail.has_macro_scopes() && others.iter().all(Name::has_macro_scopes);
    // What stands before a `d`, with the `hiding` list.
    let mut before_d: Vec<(Name, Vec<Name>)> = vec![(Name::anonymous(), Vec::new())];
    let mut renamed: BTreeSet<Name> = BTreeSet::new();
    let mut opens = Listed {
        scope: &st.open_decls,
        plain: PlainPart(tables.possible),
    };
    if resolved {
        let mut p = st.curr_namespace.clone();
        while let NameView::Str(up, _) = p.view() {
            let up = up.clone();
            before_d.push((p, Vec::new()));
            p = up;
        }
        let _ = opens.each_open(None, &mut |d| {
            match d {
                OpenDecl::Simple { ns, except } => before_d.push((ns.clone(), except.clone())),
                OpenDecl::Explicit { id, .. } => {
                    renamed.insert(id.clone());
                }
            }
            ControlFlow::Continue(())
        });
        renamed.extend(tables.possible.deferred_identifiers());
        renamed.extend(earlier.iter().map(|item| item.to.clone()));
    }
    #[cfg(feature = "instrument-faults")]
    let resolved_privately = resolved && fault != super::TrackerFault::TargetsPrivateDropped;
    #[cfg(not(feature = "instrument-faults"))]
    let resolved_privately = resolved;
    let private: Vec<Name> = if resolved_privately {
        let modules = decls.private_modules();
        let forms = modules
            .iter()
            .map(|m| mk_private_name(m, &Name::anonymous()));
        forms.collect()
    } else {
        Vec::new()
    };
    let step_ids = || absorbed.steps().iter().map(|s| &s.id);
    let mut build = Build {
        tables: *tables,
        absorbed,
        numbers: has_number(&tail)
            || step_ids().any(has_number)
            || absorbed.roots().iter().any(|r| has_number(&r.name))
            || others.iter().any(has_number),
        tail,
        ns: ns.clone(),
        below_entries: !ns.has_macro_scopes(),
        asks: false,
        certain: Rc::default(),
        others,
        known: Rc::default(),
        let_recs: Rc::new(
            decls
                .generated
                .as_ref()
                .map(|g| g.let_recs_below_any_name())
                .unwrap_or_default(),
        ),
        out: TargetBuilder::default(),
        end: 0,
        heads: Vec::new(),
        entries: HashMap::new(),
        parts: HashMap::new(),
        loose: None,
        quiet: HashMap::new(),
        quiet_name: None,
        followed: 0,
        most,
        #[cfg(feature = "instrument-faults")]
        fault,
    };
    // The explicit open declarations whose identifier a `d` begins with.
    let mut renames: Vec<Rename> = Vec::new();
    for id in renamed {
        let part = build.at_or_below(&id);
        if part.entries.is_empty() && part.names.is_empty() {
            continue;
        }
        let mut found: BTreeSet<Name> = BTreeSet::new();
        let _ = opens.each_open(Some(&id), &mut |d| {
            if let OpenDecl::Explicit { id: of, decl_name } = d {
                if *of == id {
                    found.insert(decl_name.clone());
                }
            }
            ControlFlow::Continue(())
        });
        let deferred = PlainPart(tables.possible).sets(&id);
        let mut sets: Vec<TargetSet> = Vec::new();
        sets.extend(
            deferred
                .into_iter()
                .filter(|(to, _)| *to == id)
                .map(|(_, s)| s.clone()),
        );
        for item in earlier.iter().filter(|item| item.to == id) {
            match &item.found {
                Found::Listed(list) => found.extend(list.iter().cloned()),
                Found::Set(set) => sets.push(set.clone()),
            }
        }
        #[cfg(feature = "instrument-faults")]
        if fault == super::TrackerFault::OpenSetsNotFollowed {
            sets.clear();
        }
        for set in &sets {
            found.extend(set.names().iter().cloned());
        }
        // Below a target inside a private prefix a number can complete the prefix (module
        // `deferred`): with a number every target is asked by itself.
        let sets: Vec<(TargetSet, SplitSet)> = sets
            .into_iter()
            .map(|set| {
                let split = build.still_in_doubt(&set, !build.numbers);
                found.extend(split.single.iter().cloned());
                (set, split)
            })
            .collect();
        if build.is_given_up() {
            return None;
        }
        renames.push(Rename {
            id,
            names: found,
            sets,
        });
    }
    // The constants: the certain `d`, those of the file by how they begin, and for an identifier
    // with macro scopes every constant that ends like it.
    let mut known = KnownNames::default();
    let mut certain: BTreeSet<Name> = BTreeSet::new();
    let imported = decls.imported.known_constants();
    let mut ending: Vec<Name> = imported.scoped.clone();
    for c in decls.own.names() {
        known.add(c);
        if c.has_macro_scopes() {
            ending.push(c.clone());
        }
    }
    // A certain constant is one of an import. (The index has the user names of private ones too.)
    for c in imported.beginnings.iter() {
        let of_entry = build.below_entries
            && without_suffix(c, &build.tail)
                .is_some_and(|s| absorbed.holds(&s, false, &|_| true) && build.is_namespace(&s));
        if of_entry && decls.imported.contains(c) && decls.is_certain(c) {
            certain.insert(c.clone());
        }
    }
    let others = build.others.iter();
    certain.extend(
        others
            .filter(|d| decls.contains(d) && decls.is_certain(d))
            .cloned(),
    );
    if let Some(g) = decls.generated.as_ref() {
        g.each_rule_name(&mut |n| known.add(n));
    }
    build.known = Rc::new(known);
    build.certain = Rc::new(certain);
    let parts = Parts {
        before_d: &before_d,
        renames: &renames,
        private: &private,
        resolved,
    };
    // The names asked; the aliases among them give their targets.
    let asked = parts.build(&mut build, false);
    if build.is_given_up() {
        return None;
    }
    // A name with macro scopes before a `d` (`P ++ d` moves them to the end).
    let moved: Vec<(&Name, &Vec<Name>)> = before_d
        .iter()
        .filter(|(g, _)| g.has_macro_scopes())
        .map(|(g, h)| (g, h))
        .collect();
    let all_d = (!moved.is_empty()).then(|| parts.build_d(&mut build));
    if build.is_given_up() {
        return None;
    }
    let by_moved = |c: &Name| {
        let Some(all_d) = all_d.as_ref().filter(|_| c.has_macro_scopes()) else {
            return false;
        };
        let forms = std::iter::once(c.clone())
            .chain(private.iter().filter_map(|p| without_prefix(c, p)))
            .collect::<Vec<_>>();
        forms.iter().any(|c| {
            let of = c.extract_macro_scopes();
            moved.iter().any(|(g, hiding)| {
                let view = g.extract_macro_scopes();
                let d = without_prefix(&of.name, &view.name);
                d.is_some_and(|d| g.append(&d) == *c && !hiding.contains(&d) && all_d.holds(&d))
            })
        })
    };
    let is_asked = |c: &Name| asked.holds(c) || by_moved(c);
    let nameless = build.nameless(&namespaces, id, &moved, &private);
    let (targets, sets) = followed(decls, false, nameless.clone(), false, &is_asked);
    let mut names: BTreeSet<Name> = (*build.certain).clone();
    names.extend(
        targets
            .into_iter()
            .chain(sets.iter().flat_map(|s| s.names().iter().cloned()))
            .filter(|t| build.possible(t)),
    );
    names.extend(ending.into_iter().filter(|c| is_asked(c)));
    names.extend(nameless.into_iter().filter(|n| build.possible(n)));
    let mut all = if scoped {
        TargetSet::default()
    } else {
        parts.build(&mut build, true)
    };
    if build.is_given_up() {
        return None;
    }
    names.extend(all.names().iter().cloned());
    if !sets.is_empty() {
        let mut both = TargetBuilder::default();
        #[cfg(feature = "instrument-faults")]
        both.keep_copies(fault == super::TrackerFault::TargetsCopiesKept);
        let start = both.state();
        both.embed(start, &all);
        for s in sets {
            let split = build.still_in_doubt(s, decls.is_own_alias_set(s));
            if build.is_given_up() {
                return None;
            }
            both.embed_split(start, s, &split, None);
            let single = split.single.into_iter();
            names.extend(single.filter(|n| build.possible(n)));
        }
        all = both.finish(start);
        names.extend(all.names().iter().cloned());
    }
    let all = all.with_names(names);
    tables.possible.note_set(&all, build.followed);
    Some(all)
}

/// An identifier explicit open declarations open, and what they open it to.
struct Rename {
    id: Name,
    names: BTreeSet<Name>,
    /// Only what their automata read; their names are among `names`.
    sets: Vec<(TargetSet, SplitSet)>,
}

/// What stands before the names `d` (the table of the [module documentation](self)).
struct Parts<'a> {
    before_d: &'a [(Name, Vec<Name>)],
    renames: &'a [Rename],
    private: &'a [Name],
    resolved: bool,
}

impl Parts<'_> {
    fn fresh(build: &mut Build<'_>, asks: bool) -> u32 {
        build.asks = asks;
        build.out = TargetBuilder::default();
        #[cfg(feature = "instrument-faults")]
        build
            .out
            .keep_copies(build.fault == super::TrackerFault::TargetsCopiesKept);
        build.heads.clear();
        build.entries.clear();
        build.parts.clear();
        build.loose = None;
        build.quiet.clear();
        let start = build.out.state();
        build.end = build.out.state();
        let end = build.end;
        build.out.end(end);
        start
    }

    fn finish(build: &mut Build<'_>, start: u32) -> TargetSet {
        let out = std::mem::take(&mut build.out);
        if build.ends_early() {
            // `target_set` answers `None`.
            return TargetSet::default();
        }
        #[cfg(test)]
        if build.is_given_up() {
            note_given_up(|work| work.finished += 1);
        }
        out.finish(start)
    }

    /// The names `d` themselves.
    fn build_d(&self, build: &mut Build<'_>) -> TargetSet {
        let start = Self::fresh(build, false);
        let d = build.all_behind(None, &[]);
        build.out.read(start, &Name::anonymous(), d);
        Self::finish(build, start)
    }

    /// The names asked, or (`asks`) those of them that are held or in doubt.
    fn build(&self, build: &mut Build<'_>, asks: bool) -> TargetSet {
        let start = Self::fresh(build, asks);
        let forms = |g: &Name| -> Vec<Name> {
            let private = self.private.iter().map(|p| join(p, g));
            std::iter::once(g.clone()).chain(private).collect()
        };
        for (g, hiding) in self.before_d.iter().filter(|(g, _)| !g.has_macro_scopes()) {
            for g in forms(g) {
                let d = build.all_behind(Some(g.clone()), hiding);
                build.out.read(start, &g, d);
            }
        }
        if !self.resolved {
            return Self::finish(build, start);
        }
        for form in forms(&Name::anonymous()) {
            build.behind_entries(start, &form);
        }
        let root = Name::mk_simple("_root_");
        self.replaced(build, start, &root, &Name::anonymous(), &forms);
        for Rename { id, names, sets } in self.renames {
            for c in names {
                self.replaced(build, start, id, c, &|g| vec![g.clone()]);
            }
            if sets.is_empty() {
                continue;
            }
            // Everything below a name such an automaton reads is in doubt (module `deferred`).
            let part = build.at_or_below(id);
            let head = Head {
                before: None,
                replaced: id.clone(),
                left_out: build.certain.clone(),
            };
            let then = build.part(head, &part);
            for (set, split) in sets {
                build.out.embed_split(start, set, split, Some(then));
            }
        }
        Self::finish(build, start)
    }

    /// The `d` that begin with `prefix`, with `by` in its place.
    fn replaced(
        &self,
        build: &mut Build<'_>,
        start: u32,
        prefix: &Name,
        by: &Name,
        forms: &dyn Fn(&Name) -> Vec<Name>,
    ) {
        let mut part = build.at_or_below(prefix);
        if by.is_anonymous() {
            // `resolveExact` asks nothing for `_root_` alone.
            part.names.remove(&Name::anonymous());
        }
        for g in forms(by) {
            let head = Head {
                before: build.asks.then(|| g.clone()),
                replaced: prefix.clone(),
                left_out: build.certain.clone(),
            };
            let d = build.part(head, &part);
            build.out.read(start, &g, d);
        }
    }
}
