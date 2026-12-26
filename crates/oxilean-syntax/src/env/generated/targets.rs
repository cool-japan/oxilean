//! **A set of names that an `export N (x)` can stand for, kept as a description** (step S4w):
//! names, and an automaton over the components of names.
//!
//! `export N (x)` after `k` opened identifiers below a name that is in doubt with everything
//! below it gives the alias every name `O ++ S ++ N ++ x`, `O` and `S` among the 2^k open
//! declarations Lean may hold (`env::context::targets` says which, and why). [`TargetSet`]
//! stands for exactly those names: each of [`TargetSet::names`] was asked one by one, every
//! name the automaton reads is in doubt to the end of the file (module `cones`).
//!
//! **The automaton is kept in its smallest form** (the third fix of step S4w, part A;
//! [`TargetBuilder::finish`]). A set is made of parts and of earlier sets ([`TargetBuilder::embed`]
//! copies the states of a set), and an `export` whose alias is among the names it asks takes in
//! every set the alias has: written as they are made, the states of an alias doubled with every
//! such `export` while its names stayed the same. So, for an automaton without a cycle (the builder
//! makes no other): two states from which the same is read are one state (decided from the ends
//! backwards: the same `end`, the same states reached freely, the same states reached by each
//! component); a state that is no end and has only free edges is passed through by the free edges
//! that lead to it, and is the state it leads to when that is one alone; the states are numbered
//! from the start in an order that reads nothing but the components and that structure. **Lemma:
//! the same names are read.** Merging two states with the same `end` and the same edges to the
//! same states changes no path's components; a free edge to a state that only passes on is the
//! free edges it passes on to. **Consequence:** a copy inside a set shares the states of the
//! original; two sets built of the same parts in another nesting are EQUAL, so the second is not
//! kept ([`crate::env::decls::OwnDecls::add_possible_alias_set`]) and the set a summary writes for
//! an alias is as large as what its sets read, not as their number. An automaton with a cycle (one
//! read from another writer's summary could have one) is numbered as it is.
//!
//! Three questions are answered, none by writing the set out: is a name in the set
//! ([`TargetSet::holds`]), what are its names in the order of [`Name`]
//! ([`TargetSet::each_in_order`], made as they are read, the order in which a module summary
//! lists the targets of an alias), and is a name the user name of a private one of the set
//! ([`TargetSet::reads_user`]).

use crate::command::names::{is_private_name, private_to_user_name};
use crate::name::{Name, NameComponent, NameView};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::ops::ControlFlow;
use std::sync::OnceLock;

/// One state of the automaton of a [`TargetSet`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct TargetState {
    /// A name may end here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    end: bool,
    /// The states reached without a component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    free: Vec<u32>,
    /// The states reached by one component (a name of one component).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    next: Vec<(Name, u32)>,
}

/// **A set of names as names and an automaton** (step S4w: the targets of an
/// `export` that are too many to list). State 0 is
/// the start; every state is reached from it and reaches an end.
///
/// ```
/// use oxilean_syntax::frontend::summary::ModuleSummary;
/// use oxilean_syntax::name::Name;
/// // A summary writes one only for an alias with more targets than it lists.
/// let summary = ModuleSummary::new(Name::dotted("M"), false);
/// assert!(summary.possible_export_sets.is_empty());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    names: Vec<Name>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    states: Vec<TargetState>,
    /// Found at the first question ([`TargetSet::reads_user`]).
    #[serde(skip)]
    behind_private: Found,
    /// [`TargetSet::rests_on`].
    #[serde(skip)]
    rests: Rests,
}

/// What a set rests on besides what lasts to the end of the file ([`TargetSet::rests_on`]). It is
/// no part of the set (two sets that differ in it alone are the same) and is not written.
#[derive(Clone, Debug, Default)]
struct Rests(BTreeSet<Name>);

impl PartialEq for Rests {
    fn eq(&self, _: &Rests) -> bool {
        true
    }
}

impl Eq for Rests {}

/// The states behind `_private.<strings>.0`, a function of the states of the set (so two sets
/// that differ in it alone are the same).
#[derive(Clone, Debug, Default)]
struct Found(OnceLock<Vec<u32>>);

impl PartialEq for Found {
    fn eq(&self, _: &Found) -> bool {
        true
    }
}

impl Eq for Found {}

/// The components of `n`, each as a name of its own.
fn components(n: &Name) -> Vec<Name> {
    n.components()
        .into_iter()
        .map(|c| Name::mk_component(&Name::anonymous(), c))
        .collect()
}

/// The states of a [`TargetSet`] being built.
#[derive(Debug, Default)]
pub(crate) struct TargetBuilder {
    states: Vec<TargetState>,
    names: BTreeSet<Name>,
    rests: Rests,
    /// The planted fault `TrackerFault::TargetsCopiesKept`.
    #[cfg(feature = "instrument-faults")]
    copies_kept: bool,
    /// A planted fault of this builder alone ([`Self::compare_names_first`]).
    #[cfg(feature = "instrument-faults")]
    names_first: bool,
    /// How many components [`Self::read`] compared with one of an edge: a count of work.
    #[cfg(test)]
    names_compared: usize,
}

/// One state of the smallest form: its edges by the rank of the component and the number of the
/// state reached, sorted, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Shape {
    end: bool,
    free: Vec<u32>,
    next: Vec<(u32, u32)>,
}

impl Shape {
    /// No end and no component: what is read from here is what is read from `free`.
    fn passes_on(&self) -> bool {
        !self.end && self.next.is_empty()
    }
}

impl TargetBuilder {
    /// FAULT (`TrackerFault::TargetsCopiesKept`): the states are written as they were made.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn keep_copies(&mut self, keep: bool) {
        self.copies_kept = keep;
    }

    /// FAULT (a count of work, seen by `a_name_read_into_a_state_of_many_edges_compares_few_names`
    /// alone): [`Self::read`] compares the component of every edge of a state, as it did before
    /// the third fix of step S4w, part A. The edges made are the same.
    #[cfg(all(test, feature = "instrument-faults"))]
    fn compare_names_first(&mut self, first: bool) {
        self.names_first = first;
    }

    /// The automaton reads names below `n` that are in doubt only as long as every name below `n`
    /// is ([`TargetSet::rests_on`]).
    pub(crate) fn rest_on(&mut self, n: Name) {
        self.rests.0.insert(n);
    }

    /// A new state.
    pub(crate) fn state(&mut self) -> u32 {
        self.states.push(TargetState::default());
        (self.states.len() - 1) as u32
    }

    /// Names may end in `at`.
    pub(crate) fn end(&mut self, at: u32) {
        self.states[at as usize].end = true;
    }

    /// `to` is reached from `from` by the components of `n`; by none, freely.
    pub(crate) fn read(&mut self, from: u32, n: &Name, to: u32) {
        let mut at = from;
        let mut parts = components(n).into_iter().peekable();
        if parts.peek().is_none() {
            if from != to && !self.states[from as usize].free.contains(&to) {
                self.states[from as usize].free.push(to);
            }
            return;
        }
        while let Some(c) = parts.next() {
            let last = parts.peek().is_none();
            let next = if last { to } else { self.state() };
            // A state made for this name is reached by no edge yet; for `to` the number of the
            // state is compared before the component (a state can have some thousand edges, most
            // of them with the same component: comparing the names of all of them for every name
            // read was a third of the time of a large set; third fix of step S4w, part A).
            let mut held = false;
            #[cfg(feature = "instrument-faults")]
            let every = self.names_first;
            #[cfg(not(feature = "instrument-faults"))]
            let every = false;
            if last || every {
                for (d, s) in &self.states[at as usize].next {
                    if !every && *s != next {
                        continue;
                    }
                    #[cfg(test)]
                    {
                        self.names_compared += 1;
                    }
                    if *d == c && *s == next {
                        held = true;
                        break;
                    }
                }
            }
            if !held {
                self.states[at as usize].next.push((c, next));
            }
            at = next;
        }
    }

    /// Adds a name that was asked one by one.
    pub(crate) fn name(&mut self, n: Name) {
        self.names.insert(n);
    }

    /// Adds the automaton of `set` below `from`, with what it rests on; its names are the caller's
    /// to ask again.
    pub(crate) fn embed(&mut self, from: u32, set: &TargetSet) {
        self.rests.0.extend(set.rests.0.iter().cloned());
        self.embed_before(from, set, None);
    }

    /// [`Self::embed`]; with `then` nothing ends where the set does, and `then` follows there.
    pub(crate) fn embed_before(&mut self, from: u32, set: &TargetSet, then: Option<u32>) {
        if set.states.is_empty() {
            return;
        }
        let base = self.states.len() as u32;
        self.states.extend(set.states.iter().map(|s| {
            TargetState {
                end: s.end && then.is_none(),
                free: s
                    .free
                    .iter()
                    .map(|t| t + base)
                    .chain(then.filter(|_| s.end))
                    .collect(),
                next: s.next.iter().map(|(c, t)| (c.clone(), t + base)).collect(),
            }
        }));
        self.states[from as usize].free.push(base);
    }

    /// The part of the automaton of `set` behind the beginnings of `split`, below `from`; `then` as
    /// for [`Self::embed_before`].
    pub(crate) fn embed_split(
        &mut self,
        from: u32,
        set: &TargetSet,
        split: &SplitSet,
        then: Option<u32>,
    ) {
        if split.beginnings.is_empty() {
            return;
        }
        let base = self.states.len() as u32;
        // Embedded below a state nothing reaches; the beginnings lead into it.
        let apart = self.state();
        self.rests.0.extend(split.rests.iter().cloned());
        self.embed_before(apart, set, then);
        for (name, s) in &split.beginnings {
            self.read(from, name, base + 1 + s);
        }
    }

    /// The set of what is read from `start`, and of the names; the automaton in its smallest form
    /// (the [module documentation](self)).
    pub(crate) fn finish(self, start: u32) -> TargetSet {
        #[cfg(feature = "instrument-faults")]
        let smallest = !self.copies_kept;
        #[cfg(not(feature = "instrument-faults"))]
        let smallest = true;
        self.finish_as(start, smallest)
    }

    /// [`Self::finish`]; without `smallest` the states are written as they were made.
    fn finish_as(self, start: u32, smallest: bool) -> TargetSet {
        // The states that reach an end.
        let mut before: Vec<Vec<u32>> = vec![Vec::new(); self.states.len()];
        let mut useful = vec![false; self.states.len()];
        let mut open: Vec<u32> = Vec::new();
        for (i, s) in self.states.iter().enumerate() {
            for t in s.free.iter().chain(s.next.iter().map(|(_, t)| t)) {
                before[*t as usize].push(i as u32);
            }
            if s.end {
                useful[i] = true;
                open.push(i as u32);
            }
        }
        while let Some(s) = open.pop() {
            for b in &before[s as usize] {
                if !std::mem::replace(&mut useful[*b as usize], true) {
                    open.push(*b);
                }
            }
        }
        let names: Vec<Name> = self.names.into_iter().collect();
        let rests = self.rests;
        if !useful.get(start as usize).copied().unwrap_or(false) {
            return TargetSet {
                names,
                ..TargetSet::default()
            };
        }
        let shared = if smallest {
            Self::smallest(&self.states, start, &useful)
        } else {
            None
        };
        let states = shared.unwrap_or_else(|| Self::as_made(&self.states, start, &useful));
        TargetSet {
            names,
            states,
            behind_private: Found::default(),
            rests,
        }
    }

    /// The `useful` states reached from `start`, numbered as they are reached: the written form is
    /// the same in every run.
    fn as_made(states: &[TargetState], start: u32, useful: &[bool]) -> Vec<TargetState> {
        let mut place: BTreeMap<u32, u32> = BTreeMap::from([(start, 0)]);
        let mut order = vec![start];
        let mut at = 0;
        while let Some(s) = order.get(at).copied() {
            let s = &states[s as usize];
            for t in s.free.iter().chain(s.next.iter().map(|(_, t)| t)) {
                if useful[*t as usize] && !place.contains_key(t) {
                    place.insert(*t, order.len() as u32);
                    order.push(*t);
                }
            }
            at += 1;
        }
        order
            .iter()
            .map(|s| {
                let s = &states[*s as usize];
                TargetState {
                    end: s.end,
                    free: s
                        .free
                        .iter()
                        .filter_map(|t| place.get(t).copied())
                        .collect(),
                    next: s
                        .next
                        .iter()
                        .filter_map(|(c, t)| Some((c.clone(), *place.get(t)?)))
                        .collect(),
                }
            })
            .collect()
    }

    /// The smallest form of what the `useful` states read from `start` (the
    /// [module documentation](self)); `None` where a state reaches itself.
    fn smallest(states: &[TargetState], start: u32, useful: &[bool]) -> Option<Vec<TargetState>> {
        let is_useful = |t: &u32| useful.get(*t as usize).copied().unwrap_or(false);
        // The states reached, each behind everything it reaches.
        let mut order: Vec<u32> = Vec::new();
        let mut mark = vec![0u8; states.len()];
        let mut path: Vec<(u32, usize)> = vec![(start, 0)];
        mark[start as usize] = 1;
        while let Some((s, i)) = path.last_mut() {
            let state = &states[*s as usize];
            let to = match state.free.get(*i) {
                Some(t) => Some(*t),
                None => state.next.get(*i - state.free.len()).map(|(_, t)| *t),
            };
            *i += 1;
            let Some(t) = to else {
                mark[*s as usize] = 2;
                order.push(*s);
                path.pop();
                continue;
            };
            if !is_useful(&t) {
                continue;
            }
            match mark[t as usize] {
                0 => {
                    mark[t as usize] = 1;
                    path.push((t, 0));
                }
                1 => return None,
                _ => {}
            }
        }
        // The components by their order.
        let mut components: Vec<&Name> = order
            .iter()
            .flat_map(|s| states[*s as usize].next.iter().map(|(c, _)| c))
            .collect::<std::collections::HashSet<&Name>>()
            .into_iter()
            .collect();
        components.sort();
        let rank: HashMap<&Name, u32> = components
            .iter()
            .enumerate()
            .map(|(i, c)| (*c, i as u32))
            .collect();
        // States from which the same is read are one shape. (The shapes are kept once: the table
        // has the hash of a shape, the next number where two shapes share one.)
        let mut shapes: Vec<Shape> = Vec::new();
        let mut found: HashMap<u64, u32> = HashMap::new();
        let mut shape_of = vec![u32::MAX; states.len()];
        for s in &order {
            let state = &states[*s as usize];
            let mut free: Vec<u32> = Vec::new();
            for t in state.free.iter().filter(|t| is_useful(t)) {
                let to = shape_of[*t as usize];
                let shape = &shapes[to as usize];
                if shape.passes_on() {
                    free.extend(shape.free.iter().copied());
                } else {
                    free.push(to);
                }
            }
            free.sort_unstable();
            free.dedup();
            let edges = state.next.iter().filter(|(_, t)| is_useful(t));
            let mut next: Vec<(u32, u32)> = edges
                .map(|(c, t)| (rank[c], shape_of[*t as usize]))
                .collect();
            next.sort_unstable();
            next.dedup();
            if let ([only], true, false) = (free.as_slice(), next.is_empty(), state.end) {
                shape_of[*s as usize] = *only;
                continue;
            }
            let shape = Shape {
                end: state.end,
                free,
                next,
            };
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            shape.hash(&mut hasher);
            let mut key = hasher.finish();
            shape_of[*s as usize] = loop {
                match found.get(&key) {
                    Some(at) if shapes[*at as usize] == shape => break *at,
                    Some(_) => key = key.wrapping_add(1),
                    None => {
                        let at = shapes.len() as u32;
                        found.insert(key, at);
                        shapes.push(shape);
                        break at;
                    }
                }
            };
        }
        drop(found);
        // An order of the shapes that reads only what they are: by how far the farthest end is,
        // then by the shape written with the places of the shapes it reaches (a shape reaches only
        // earlier ones, so those have theirs).
        let mut far = vec![0u32; shapes.len()];
        for (i, shape) in shapes.iter().enumerate() {
            let reached = shape.free.iter().chain(shape.next.iter().map(|(_, t)| t));
            far[i] = reached.map(|t| far[*t as usize] + 1).max().unwrap_or(0);
        }
        let mut by_far: Vec<u32> = (0..shapes.len() as u32).collect();
        by_far.sort_by_key(|i| far[*i as usize]);
        let mut place = vec![u32::MAX; shapes.len()];
        let mut at_place: Vec<u32> = Vec::with_capacity(shapes.len());
        let mut from = 0;
        while from < by_far.len() {
            let level = far[by_far[from] as usize];
            let to = from
                + by_far[from..]
                    .iter()
                    .take_while(|i| far[**i as usize] == level)
                    .count();
            let mut level: Vec<(Shape, u32)> = by_far[from..to]
                .iter()
                .map(|i| {
                    let shape = &shapes[*i as usize];
                    let mut free: Vec<u32> =
                        shape.free.iter().map(|t| place[*t as usize]).collect();
                    free.sort_unstable();
                    let mut next: Vec<(u32, u32)> = shape
                        .next
                        .iter()
                        .map(|(c, t)| (*c, place[*t as usize]))
                        .collect();
                    next.sort_unstable();
                    let written = Shape {
                        end: shape.end,
                        free,
                        next,
                    };
                    (written, *i)
                })
                .collect();
            level.sort();
            // A shape of a later level reads the places, not the shape: it is written over.
            for (written, i) in level {
                place[i as usize] = at_place.len() as u32;
                at_place.push(i);
                shapes[i as usize] = written;
            }
            from = to;
        }
        let placed = shapes;
        // Numbered from the start as they are reached, the edges in that order.
        let first = shape_of[start as usize];
        let mut number = vec![u32::MAX; placed.len()];
        number[first as usize] = 0;
        let mut reached = vec![first];
        let mut at = 0;
        while let Some(i) = reached.get(at).copied() {
            let shape = &placed[i as usize];
            for t in shape.free.iter().chain(shape.next.iter().map(|(_, t)| t)) {
                let t = at_place[*t as usize];
                if number[t as usize] == u32::MAX {
                    number[t as usize] = reached.len() as u32;
                    reached.push(t);
                }
            }
            at += 1;
        }
        let numbered = |t: &u32| number[at_place[*t as usize] as usize];
        Some(
            reached
                .iter()
                .map(|i| {
                    let shape = &placed[*i as usize];
                    TargetState {
                        end: shape.end,
                        free: shape.free.iter().map(numbered).collect(),
                        next: shape
                            .next
                            .iter()
                            .map(|(c, t)| (components[*c as usize].clone(), numbered(t)))
                            .collect(),
                    }
                })
                .collect(),
        )
    }
}

/// What [`TargetSet::split`] answers.
#[derive(Debug, Default)]
pub(crate) struct SplitSet {
    beginnings: Vec<(Name, u32)>,
    /// What the beginnings rest on ([`TargetSet::rests_on`]).
    pub(crate) rests: BTreeSet<Name>,
    /// The names that end before everything below them is in doubt.
    pub(crate) single: BTreeSet<Name>,
    /// How many names were followed; more than the limit when the split was given up.
    pub(crate) followed: usize,
}

impl TargetSet {
    /// The names that were asked one by one, sorted.
    pub(crate) fn names(&self) -> &[Name] {
        &self.names
    }

    /// The same set with these names instead of its own.
    pub(crate) fn with_names(&self, names: BTreeSet<Name>) -> TargetSet {
        TargetSet {
            names: names.into_iter().collect(),
            states: self.states.clone(),
            behind_private: self.behind_private.clone(),
            rests: self.rests.clone(),
        }
    }

    /// The names below which every name was in doubt when the set was made although no cone holds
    /// them (`every_name_below_in_doubt`, module `cones`): what the automaton reads there
    /// is in doubt only as long as that is so. A later declaration can end it, so a reader that
    /// takes the automaton for names in doubt asks these again.
    pub(crate) fn rests_on(&self) -> &BTreeSet<Name> {
        &self.rests.0
    }

    /// The split that leaves the automaton whole.
    pub(crate) fn unsplit(&self) -> SplitSet {
        let whole = (!self.states.is_empty()).then(|| (Name::anonymous(), 0));
        SplitSet {
            beginnings: whole.into_iter().collect(),
            rests: self.rests.0.clone(),
            ..SplitSet::default()
        }
    }

    /// The component every name of the set ends with (macro scopes left aside), when it is one
    /// string.
    pub(crate) fn common_last(&self) -> Option<String> {
        let ends: BTreeSet<u32> = (0..self.states.len() as u32)
            .filter(|s| self.states[*s as usize].end)
            .collect();
        let ends = self.freely_before(ends);
        if ends.contains(&0) {
            return None;
        }
        let edges = self.states.iter().flat_map(|s| &s.next);
        let mut found: Option<String> = None;
        let names = self.names.iter().map(Name::erase_macro_scopes);
        let read = edges.filter(|(_, t)| ends.contains(t)).map(|(c, _)| c);
        for n in names.chain(read.cloned()) {
            let last = n.last_str()?;
            match &found {
                None => found = Some(last.to_string()),
                Some(f) if f == last => {}
                Some(_) => return None,
            }
        }
        found
    }

    /// The number of states of the automaton.
    pub(crate) fn states(&self) -> usize {
        self.states.len()
    }

    /// The names of the set with `rest` behind each, component by component.
    pub(crate) fn followed_by(&self, rest: &Name) -> TargetSet {
        if rest.is_anonymous() {
            return self.clone();
        }
        let mut out = TargetBuilder {
            rests: self.rests.clone(),
            ..TargetBuilder::default()
        };
        let (start, then, end) = (out.state(), out.state(), out.state());
        out.end(end);
        out.read(then, rest, end);
        out.embed_before(start, self, Some(then));
        for n in &self.names {
            let parts = rest.components().into_iter();
            out.name(parts.fold(n.clone(), |acc, c| Name::mk_component(&acc, c)));
        }
        out.finish(start)
    }

    /// The set without the name `n`: the automaton beside the path of the components of `n`. A
    /// state of the product is a state with the number of components of `n` read so far, or
    /// with none once another component was read.
    pub(crate) fn without_name(&self, n: &Name) -> TargetSet {
        let others = |names: &[Name]| names.iter().filter(|m| *m != n).cloned().collect();
        if !self.reads(n) {
            return self.with_names(others(&self.names));
        }
        let path = components(n);
        let mut out = TargetBuilder {
            names: others(&self.names),
            rests: self.rests.clone(),
            ..TargetBuilder::default()
        };
        let mut place: BTreeMap<(u32, Option<usize>), u32> = BTreeMap::new();
        let start = out.state();
        place.insert((0, Some(0)), start);
        let mut open = vec![(0, Some(0))];
        while let Some((s, on)) = open.pop() {
            let from = place[&(s, on)];
            let state = &self.states[s as usize];
            if state.end && on != Some(path.len()) {
                out.end(from);
            }
            let free = state.free.iter().map(|t| (None, (*t, on)));
            let next = state.next.iter().map(|(c, t)| {
                let on = on.filter(|k| path.get(*k) == Some(c)).map(|k| k + 1);
                (Some(c), (*t, on))
            });
            for (c, key) in free.chain(next) {
                let to = *place.entry(key).or_insert_with(|| {
                    open.push(key);
                    out.state()
                });
                match c {
                    Some(c) => out.read(from, c, to),
                    None => out.read(from, &Name::anonymous(), to),
                }
            }
        }
        out.finish(start)
    }

    /// The names the automaton reads, as beginnings below which `cone` holds everything in
    /// doubt, each with the state that reads on, and single names: a name is followed until
    /// `cone` accepts it, and one that ends before is a single one. Given up behind `limit` names.
    pub(crate) fn split(&self, limit: usize, cone: &dyn Fn(&Name) -> bool) -> SplitSet {
        let mut out = SplitSet::default();
        if self.states.is_empty() {
            return out;
        }
        let mut seen: BTreeSet<(Name, u32)> = BTreeSet::from([(Name::anonymous(), 0)]);
        let mut open = vec![(Name::anonymous(), 0)];
        while let Some((name, s)) = open.pop() {
            if seen.len() > limit {
                break;
            }
            if cone(&name) {
                out.beginnings.push((name, s));
                continue;
            }
            let state = &self.states[s as usize];
            if state.end {
                out.single.insert(name.clone());
            }
            let free = state.free.iter().map(|t| (name.clone(), *t));
            let next = state.next.iter().flat_map(|(c, t)| {
                let parts = c.components().into_iter();
                parts.map(|c| (Name::mk_component(&name, c), *t))
            });
            for further in free.chain(next) {
                if seen.insert(further.clone()) {
                    open.push(further);
                }
            }
        }
        out.followed = seen.len();
        out
    }

    /// `at` with what is reached freely, sorted.
    fn closed(&self, mut at: Vec<u32>) -> Vec<u32> {
        let mut i = 0;
        let mut seen: BTreeSet<u32> = at.iter().copied().collect();
        while let Some(s) = at.get(i).copied() {
            if let Some(s) = self.states.get(s as usize) {
                at.extend(s.free.iter().filter(|t| seen.insert(**t)));
            }
            i += 1;
        }
        seen.into_iter().collect()
    }

    fn start(&self) -> Vec<u32> {
        if self.states.is_empty() {
            Vec::new()
        } else {
            self.closed(vec![0])
        }
    }

    fn after(&self, at: &[u32], c: &NameComponent<'_>) -> Vec<u32> {
        let mut out = Vec::new();
        for s in at.iter().filter_map(|s| self.states.get(*s as usize)) {
            for (d, t) in &s.next {
                let same = match (d.view(), c) {
                    (NameView::Str(_, a), NameComponent::Str(b)) => a == *b,
                    (NameView::Num(_, a), NameComponent::Num(b)) => a == *b,
                    _ => false,
                };
                if same && !out.contains(t) {
                    out.push(*t);
                }
            }
        }
        self.closed(out)
    }

    fn ends(&self, at: &[u32]) -> bool {
        at.iter()
            .any(|s| self.states.get(*s as usize).is_some_and(|s| s.end))
    }

    /// Whether the automaton reads `n`: every such name is in doubt, and stays so.
    pub(crate) fn reads(&self, n: &Name) -> bool {
        self.reads_from(self.start(), n)
    }

    fn reads_from(&self, mut at: Vec<u32>, n: &Name) -> bool {
        for c in n.components() {
            if at.is_empty() {
                return false;
            }
            at = self.after(&at, &c);
        }
        self.ends(&at)
    }

    /// Whether a name the automaton reads begins with `n` (or is `n`).
    pub(crate) fn begins(&self, n: &Name) -> bool {
        let mut at = self.start();
        for c in n.components() {
            at = self.after(&at, &c);
        }
        !at.is_empty()
    }

    /// [`Self::begins`] for the user names of the private names the automaton reads.
    pub(crate) fn begins_user(&self, n: &Name) -> bool {
        let mut at = self.behind_private().to_vec();
        for c in n.components() {
            at = self.after(&at, &c);
        }
        !at.is_empty()
    }

    /// Whether the set has `n`.
    pub(crate) fn holds(&self, n: &Name) -> bool {
        self.names.binary_search(n).is_ok() || self.reads(n)
    }

    /// The set with the user names of its private ones among those that were asked one by one.
    pub(crate) fn with_user_names(&self) -> TargetSet {
        let user = self.names.iter().filter(|n| is_private_name(n));
        let user = user.map(private_to_user_name);
        self.with_names(user.chain(self.names.iter().cloned()).collect())
    }

    /// Whether `n` is the user name of a private name the automaton reads
    /// (`privateToUserName`: the name without `_private.<strings>.0`).
    pub(crate) fn reads_user(&self, n: &Name) -> bool {
        if self.states.is_empty() {
            return false;
        }
        self.reads_from(self.behind_private().to_vec(), n)
    }

    /// The states behind `_private.<strings>.0`.
    fn behind_private(&self) -> &[u32] {
        self.behind_private.0.get_or_init(|| self.after_private())
    }

    /// Every state behind `_private`, then any strings, then `0`.
    fn after_private(&self) -> Vec<u32> {
        let mut within = self.after(&self.start(), &NameComponent::Str("_private"));
        let mut seen: BTreeSet<u32> = within.iter().copied().collect();
        let mut i = 0;
        while let Some(s) = within.get(i).copied() {
            if let Some(s) = self.states.get(s as usize) {
                let strings = s
                    .next
                    .iter()
                    .filter(|(c, _)| matches!(c.view(), NameView::Str(..)))
                    .map(|(_, t)| *t);
                let further = self.closed(strings.collect());
                within.extend(further.into_iter().filter(|t| seen.insert(*t)));
            }
            i += 1;
        }
        self.after(&within, &NameComponent::Num(0))
    }

    /// Hands every name over in the order of [`Name`], each once, until `visit` breaks. The
    /// names are made as they are read, and no path is followed in vain.
    ///
    /// [`Name::cmp_lean`] compares two names from their ENDS: the first place, counted from
    /// the end, where one name has ended, or one has a number and the other a string, decides
    /// (ended before number before string); only names of the same shape are compared component
    /// by component from the front. So the shapes are gone through in that order, backwards from
    /// the ends of the automaton, and the names of each shape in the order of their components.
    pub(crate) fn each_in_order(
        &self,
        visit: &mut dyn FnMut(&Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let mut names = self.names.iter().peekable();
        if !self.states.is_empty() {
            let mut merged = |n: &Name| {
                while let Some(m) = names.next_if(|m| *m < n) {
                    visit(m)?;
                }
                names.next_if(|m| *m == n);
                visit(n)
            };
            let ends: BTreeSet<u32> = (0..self.states.len() as u32)
                .filter(|s| self.states[*s as usize].end)
                .collect();
            let mut layers = vec![self.freely_before(ends)];
            self.shapes(&mut layers, &mut Vec::new(), &mut merged)?;
        }
        names.try_for_each(visit)
    }

    /// `to` with the states that reach one of them freely.
    fn freely_before(&self, mut to: BTreeSet<u32>) -> BTreeSet<u32> {
        loop {
            let more: Vec<u32> = (0..self.states.len() as u32)
                .filter(|s| {
                    !to.contains(s) && self.states[*s as usize].free.iter().any(|t| to.contains(t))
                })
                .collect();
            if more.is_empty() {
                return to;
            }
            to.extend(more);
        }
    }

    /// The names whose last components have the kinds `kinds` (a number: `true`), the last one
    /// first. `layers[i]`: the states from which the last `i` of them lead to an end.
    fn shapes(
        &self,
        layers: &mut Vec<BTreeSet<u32>>,
        kinds: &mut Vec<bool>,
        visit: &mut dyn FnMut(&Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let Some(last) = layers.last().filter(|l| !l.is_empty()).cloned() else {
            return ControlFlow::Continue(());
        };
        if last.contains(&0) {
            self.of_shape(&self.start(), layers, kinds, &Name::anonymous(), visit)?;
        }
        for number in [true, false] {
            let before = (0..self.states.len() as u32)
                .filter(|s| {
                    let next = &self.states[*s as usize].next;
                    next.iter()
                        .any(|(c, t)| c.last_str().is_none() == number && last.contains(t))
                })
                .collect();
            layers.push(self.freely_before(before));
            kinds.push(number);
            let found = self.shapes(layers, kinds, visit);
            layers.pop();
            kinds.pop();
            found?;
        }
        ControlFlow::Continue(())
    }

    /// The names of one shape that begin with `so_far`, which leads to the states `at`.
    fn of_shape(
        &self,
        at: &[u32],
        layers: &[BTreeSet<u32>],
        kinds: &[bool],
        so_far: &Name,
        visit: &mut dyn FnMut(&Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let Some((number, rest)) = kinds.split_last() else {
            return visit(so_far);
        };
        let within = &layers[rest.len()];
        let mut next: Vec<&Name> = at
            .iter()
            .filter_map(|s| self.states.get(*s as usize))
            .flat_map(|s| s.next.iter())
            .filter(|(c, t)| c.last_str().is_none() == *number && within.contains(t))
            .map(|(c, _)| c)
            .collect();
        next.sort();
        next.dedup();
        for c in next {
            for c in c.components() {
                let mut after = self.after(at, &c);
                after.retain(|s| within.contains(s));
                let name = Name::mk_component(so_far, c);
                self.of_shape(&after, layers, rest, &name, visit)?;
            }
        }
        ControlFlow::Continue(())
    }

    /// The names of the set, or `None` when they are more than `limit`.
    pub(crate) fn names_up_to(&self, limit: usize) -> Option<BTreeSet<Name>> {
        let mut out = BTreeSet::new();
        let all = self.each_in_order(&mut |n| {
            if out.len() == limit {
                return ControlFlow::Break(());
            }
            out.insert(n.clone());
            ControlFlow::Continue(())
        });
        all.is_continue().then_some(out)
    }

    /// Whether the set can have been written by [`TargetBuilder::finish`]: a summary with
    /// another one is refused.
    pub(crate) fn is_well_formed(&self) -> bool {
        let count = self.states.len() as u32;
        self.names
            .windows(2)
            .all(|w| w[0].cmp(&w[1]) == Ordering::Less)
            && self.states.iter().all(|s| {
                s.free.iter().all(|t| *t < count)
                    && s.next
                        .iter()
                        .all(|(c, t)| *t < count && c.get_num_parts() == 1)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> TargetSet {
        let mut b = TargetBuilder::default();
        let (start, done) = (b.state(), b.state());
        b.end(done);
        let loose: Vec<u32> = (0..5).map(|_| b.state()).collect();
        let private = Name::mk_num(&Name::dotted("_private.M"), 0);
        let behind = b.state();
        b.read(start, &private, behind);
        for from in [start, behind] {
            for r in ["W", "W.A"] {
                b.read(from, &Name::dotted(r), loose[0]);
            }
        }
        for w in loose.windows(2) {
            b.read(w[0], &Name::anonymous(), w[1]);
            for s in ["A", "B.C"] {
                b.read(w[0], &Name::dotted(s), w[1]);
            }
            b.read(w[0], &Name::mk_num(&Name::anonymous(), 3), w[1]);
            b.read(w[0], &Name::dotted("N.x"), done);
        }
        // A state nothing ends behind.
        let dead = b.state();
        b.read(loose[0], &Name::dotted("D"), dead);
        b.name(Name::dotted("V.x"));
        b.name(Name::dotted("Z.x"));
        b.finish(start)
    }

    /// Membership against the enumeration, which is in the order of the names; the written form
    /// is the set.
    #[test]
    fn a_set_is_what_it_enumerates() {
        let set = set();
        assert!(set.is_well_formed());
        let mut found = Vec::new();
        let all = set.each_in_order(&mut |n| {
            found.push(n.clone());
            ControlFlow::Continue(())
        });
        assert!(all.is_continue());
        assert!(found.len() > 100, "{}", found.len());
        assert!(found.windows(2).all(|w| w[0] < w[1]), "{found:?}");
        assert!(found.iter().all(|n| set.holds(n)));
        for n in &found {
            assert_eq!(set.holds(&n.get_prefix()), found.contains(&n.get_prefix()));
        }
        assert!(set.names_up_to(found.len() - 1).is_none());
        assert_eq!(
            set.names_up_to(found.len()),
            Some(found.iter().cloned().collect())
        );
        for (n, held) in [
            ("W.N.x", true),
            ("W.A.B.C.A.N.x", true),
            ("W.B.N.x", false),
            ("W.D.N.x", false),
            ("V.x", true),
            ("N.x", false),
        ] {
            assert_eq!(set.holds(&Name::dotted(n)), held, "{n}");
        }
        assert_eq!(set.common_last().as_deref(), Some("x"));
        let behind = set.followed_by(&Name::dotted("r.y"));
        assert_eq!(behind.common_last().as_deref(), Some("y"));
        let of = |names: &[&str]| {
            let names = names.iter().map(|n| Name::dotted(n)).collect();
            set.with_names(names).common_last()
        };
        assert_eq!(of(&["V.x", "V.y"]), None);
        assert!(set.reads_user(&Name::dotted("W.A.N.x")));
        assert!(!set.reads_user(&Name::dotted("W.B.N.x")));
        assert!(!set.reads_user(&Name::dotted("V.x")));
        let json = serde_json::to_string(&set).expect("JSON");
        assert_eq!(serde_json::from_str::<TargetSet>(&json).expect("read"), set);
    }

    /// The names of a set, written out.
    fn written(set: &TargetSet) -> Vec<Name> {
        let mut found = Vec::new();
        let all = set.each_in_order(&mut |n| {
            found.push(n.clone());
            ControlFlow::Continue(())
        });
        assert!(all.is_continue());
        found
    }

    /// What the automata of `parts` read, as one set.
    fn union(parts: &[&TargetSet], smallest: bool) -> TargetSet {
        let mut b = TargetBuilder::default();
        let start = b.state();
        for p in parts {
            b.embed(start, p);
        }
        b.finish_as(start, smallest)
    }

    /// The third fix of step S4w, part A: a copy inside a set shares the states of the original,
    /// and sets made of the same parts in another nesting are equal; written as they are made
    /// (the code before it) the states double with every nesting, for the same names.
    #[test]
    fn a_copy_shares_the_states_of_the_original() {
        let a = set().with_names(BTreeSet::new());
        assert_eq!(union(&[&a, &a], true), a);
        let made = union(&[&a, &a], false);
        assert_eq!(made.states(), 2 * a.states() + 1);
        assert_eq!(written(&made), written(&a));
        let other = a.followed_by(&Name::dotted("r.y"));
        let both = union(&[&a, &other], true);
        assert!(both.states() <= a.states() + other.states() + 1);
        let names: BTreeSet<Name> = written(&a).into_iter().chain(written(&other)).collect();
        assert_eq!(written(&both), names.iter().cloned().collect::<Vec<_>>());
        // An `export` that takes in every set its alias has, seven times: each new set is the
        // first one again; with the states as they were made it is as large as all before it.
        let mut as_made = vec![union(&[&a, &other], false)];
        let first = as_made[0].states();
        let mut kept = vec![both.clone()];
        for _ in 0..7 {
            let parts: Vec<&TargetSet> = [&a, &other].into_iter().chain(&kept).collect();
            let next = union(&parts, true);
            if !kept.contains(&next) {
                kept.push(next);
            }
            let parts: Vec<&TargetSet> = [&a, &other].into_iter().chain(&as_made).collect();
            as_made.push(union(&parts, false));
        }
        assert_eq!(kept, vec![both.clone()]);
        let last = &as_made[as_made.len() - 1];
        assert!(last.states() > 100 * first, "{}", last.states());
        assert_eq!(union(&[last], true), both);
        assert_eq!(union(&as_made.iter().collect::<Vec<_>>(), true), both);
        // The order of the parts is no part of the set.
        assert_eq!(union(&[&both, &other, &a, &other], true), both);
    }

    /// Random automata without a cycle: the smallest form reads the names the states read as
    /// they were made, is not larger, and is its own smallest form.
    #[test]
    fn the_smallest_form_reads_the_same_names() {
        let labels = ["a", "b", "a.b", "c"];
        let build = |round: u64| {
            let mut seed: u64 =
                0x9e37_79b9_7f4a_7c15 ^ (round + 1).wrapping_mul(0x2545_f491_4f6c_dd1d);
            let mut random = move |below: u64| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed % below
            };
            let mut b = TargetBuilder::default();
            let count = 2 + random(9) as u32;
            let states: Vec<u32> = (0..count).map(|_| b.state()).collect();
            for from in 0..count {
                for to in from + 1..count {
                    match random(6) {
                        0 => b.read(states[from as usize], &Name::anonymous(), to),
                        1 | 2 => {
                            let l = labels[random(labels.len() as u64) as usize];
                            b.read(states[from as usize], &Name::dotted(l), to);
                        }
                        3 if random(4) == 0 => {
                            let n = Name::mk_num(&Name::anonymous(), random(2));
                            b.read(states[from as usize], &n, to);
                        }
                        _ => {}
                    }
                }
                if random(4) == 0 {
                    b.end(states[from as usize]);
                }
            }
            b.end(states[count as usize - 1]);
            b
        };
        let mut merged = 0;
        for round in 0..400 {
            let small = build(round).finish_as(0, true);
            let made = build(round).finish_as(0, false);
            assert!(small.is_well_formed(), "round {round}");
            assert!(small.states() <= made.states(), "round {round}");
            assert_eq!(written(&small), written(&made), "round {round}");
            assert_eq!(union(&[&small], true), small, "round {round}");
            assert_eq!(union(&[&made], true), small, "round {round}");
            merged += usize::from(small.states() < made.states());
        }
        assert!(merged > 50, "{merged}");
    }

    /// A thousand names of three components and a thousand of one, read into one state: the
    /// components compared after each thousand, the edges of the state and the set.
    fn read_many(prepare: impl Fn(&mut TargetBuilder)) -> (usize, usize, usize, TargetSet) {
        let mut b = TargetBuilder::default();
        prepare(&mut b);
        let (start, done, other) = (b.state(), b.state(), b.state());
        b.end(done);
        b.end(other);
        for i in 0..1_000 {
            b.read(start, &Name::dotted(&format!("W.A{i}.x")), done);
        }
        let deep = b.names_compared;
        for i in 0..1_000 {
            b.read(start, &Name::dotted(&format!("B{i}")), other);
        }
        let flat = b.names_compared - deep;
        b.read(start, &Name::dotted("B7"), other);
        let edges = b.states[start as usize].next.len();
        (deep, flat, edges, b.finish(start))
    }

    /// The count of work of [`TargetBuilder::read`] (third fix of step S4w, part A): a name of
    /// several components is read into a state of a thousand edges without comparing a component
    /// with theirs, and one of a single component is compared only with the edges to its state.
    #[test]
    fn a_name_read_into_a_state_of_many_edges_compares_few_names() {
        let (deep, flat, edges, set) = read_many(|_| {});
        assert_eq!(deep, 0);
        // Each is compared with the edges to `other` before it, and not with the thousand of `W`.
        assert_eq!(flat, 999 * 1_000 / 2);
        assert_eq!(edges, 2_000);
        assert!(set.holds(&Name::dotted("W.A999.x")) && set.holds(&Name::dotted("B999")));
        assert!(!set.holds(&Name::dotted("W.B1")) && !set.holds(&Name::dotted("W.A1")));
        // The thousand states before `x` are one, and so are the two ends.
        assert!((1_001..1_010).contains(&set.states()), "{}", set.states());
    }

    /// The planted fault of the count above: every edge's component is compared, as before the
    /// third fix; the set is the same.
    #[cfg(feature = "instrument-faults")]
    #[test]
    fn the_planted_fault_of_the_names_compared_is_seen() {
        let (deep, flat, edges, set) = read_many(|b| b.compare_names_first(true));
        // The first component of each meets the edges of the names before it, and each of the
        // second thousand those of the first thousand too.
        assert_eq!(deep, 999 * 1_000 / 2);
        assert_eq!(flat, 1_000 * 1_000 + 999 * 1_000 / 2);
        assert_eq!(edges, 2_000);
        assert_eq!(written(&set), written(&read_many(|_| {}).3));
    }

    /// A state that reaches itself: the states stay as they were made.
    #[test]
    fn an_automaton_with_a_cycle_is_left_as_it_is() {
        let build = || {
            let mut b = TargetBuilder::default();
            let (start, there) = (b.state(), b.state());
            b.read(start, &Name::dotted("a"), there);
            b.read(there, &Name::dotted("b"), start);
            b.end(there);
            b
        };
        let set = build().finish_as(0, true);
        assert_eq!(set, build().finish_as(0, false));
        assert!(set.holds(&Name::dotted("a.b.a")) && !set.holds(&Name::dotted("a.b")));
    }
}
