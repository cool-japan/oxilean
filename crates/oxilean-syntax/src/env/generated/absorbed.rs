//! **Names below a rewritten definition, kept as a description** (step S4v, ninth run).
//!
//! A name is **absorbed** when it has no macro scopes and its user name, or a name above that
//! (the anonymous one included), is a rewritten definition or a set declaration name
//! (`GeneratedDoubt::is_absorbed`, over the same sets as rule (a)'s `below_set_name`). A name
//! that ends INSIDE a private prefix (`_private.M`) is absorbed with the anonymous name only:
//! an identifier with a number (`0.W`) completes the prefix, and the user name `W` it then has
//! lies below nothing that `_private.M` lies below. (No text gives such an identifier; the
//! description is the list's for it all the same.) Once a name `S` is absorbed, every `S ++ id`
//! is absorbed too, is possible as a namespace, and stays so to the end of the file. So the
//! open declarations Lean may hold below such a name need not be written out: `open A B` after
//! an absorbed `S` gives `S.A`, `S.B` and `S.A.B`, and k identifiers give 2^k names, but it is
//! enough to keep where the absorbed names START (the roots) and which identifiers were opened
//! AFTERWARDS (the steps). [`AbsorbedSet`] is that description; [`TouchedPattern`] is what a
//! declaring attribute or command touches through it (rule (f)). Nothing here is a bound or a
//! guess: both answer for exactly the names the lists of the eighth run held (the differential
//! test `env::context::possible_tests` compares them).

use super::GeneratedDoubt;
use crate::command::names::{is_private_name, private_to_user_name};
use crate::env::view::mk_private_name;
use crate::name::{MacroScopesView, Name, NameComponent, NameView};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Whether `n` is a proper part of a private prefix (`_private`, `_private.M`): a further
/// identifier with a number can make a private name of it.
fn inside_private_prefix(n: &Name) -> bool {
    n.get_root() == Name::mk_simple("_private") && !is_private_name(n)
}

/// Whether `id` has a number, without which it completes no private prefix.
fn has_number(id: &Name) -> bool {
    id.components()
        .iter()
        .any(|c| matches!(c, NameComponent::Num(_)))
}

/// Where the absorbed names of an [`AbsorbedSet`] start: an absorbed open declaration that was
/// not made from another absorbed one of the set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AbsorbedRoot {
    /// The namespace.
    pub(crate) name: Name,
    /// The index of the first step that extends it.
    pub(crate) from: usize,
    /// The `open` command that made it (counted from 1).
    pub(crate) command: u32,
    /// Its `hiding` list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) hiding: Vec<Name>,
}

/// One opened identifier (`open id`, `open id hiding …`): every absorbed entry before it gives
/// another one, `entry ++ id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AbsorbedStep {
    /// The identifier.
    pub(crate) id: Name,
    /// The `open` command.
    pub(crate) command: u32,
    /// Its `hiding` list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) hiding: Vec<Name>,
}

/// An entry the port itself had open at the end of the command that made it: it is not kept
/// (`dropped` of [`AbsorbedSet`]), as it was written.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct DroppedEntry {
    command: u32,
    name: Name,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hiding: Vec<Name>,
}

/// The serialized form of an [`AbsorbedSet`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct AbsorbedRecord {
    roots: Vec<AbsorbedRoot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    steps: Vec<AbsorbedStep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dropped: Vec<DroppedEntry>,
}

/// The entries a command made and did not keep: command and name → their hiding lists.
type Dropped = HashMap<(u32, Name), Vec<Vec<Name>>>;

/// **The absorbed simple open declarations Lean may hold** (see the
/// [module documentation](self)): every root, extended by any subsequence of the steps from
/// its index `from` on. The hiding list of an entry is that of its last step, or the root's
/// own. An entry whose last step (the root itself, without one) belongs to a command that the
/// port ended with the same entry open is no member, and no later command extends it; inside
/// the command it still is extended (`open A B`).
///
/// Every collection sits behind an [`Arc`]: the driver clones the tracker for every command,
/// and a clone is a snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "AbsorbedRecord", into = "AbsorbedRecord")]
pub(crate) struct AbsorbedSet {
    roots: Arc<Vec<AbsorbedRoot>>,
    steps: Arc<Vec<AbsorbedStep>>,
    /// (command, name) → the hiding lists.
    dropped: Arc<Dropped>,
}

impl From<AbsorbedRecord> for AbsorbedSet {
    fn from(r: AbsorbedRecord) -> AbsorbedSet {
        let mut out = AbsorbedSet {
            roots: Arc::new(r.roots),
            steps: Arc::new(r.steps),
            dropped: Arc::default(),
        };
        for d in r.dropped {
            out.drop_entry(d.command, d.name, d.hiding);
        }
        out
    }
}

impl From<AbsorbedSet> for AbsorbedRecord {
    fn from(s: AbsorbedSet) -> AbsorbedRecord {
        let mut dropped: Vec<DroppedEntry> = s
            .dropped
            .iter()
            .flat_map(|((command, name), lists)| {
                lists.iter().map(|hiding| DroppedEntry {
                    command: *command,
                    name: name.clone(),
                    hiding: hiding.clone(),
                })
            })
            .collect();
        dropped.sort();
        AbsorbedRecord {
            roots: (*s.roots).clone(),
            steps: (*s.steps).clone(),
            dropped,
        }
    }
}

/// What the entries before the one at hand allow: whether every later command extends it, or
/// only the command that made it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Reached {
    /// The first step that can extend the entry.
    next: usize,
    command: u32,
    live: bool,
}

impl AbsorbedSet {
    /// No root: nothing is absorbed (then no step is kept either).
    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// The numbers of roots, steps and dropped entries.
    pub(crate) fn sizes(&self) -> (usize, usize, usize) {
        (self.roots.len(), self.steps.len(), self.dropped.len())
    }

    /// Adds the step of one opened identifier; without a root there is nothing to extend.
    ///
    /// A private entry the step makes out of one that is not private becomes a root as well,
    /// so every private entry comes from a private root and [`Self::holds`] finds its user
    /// name there. Such a step starts from the anonymous name or from one that ends inside a
    /// private prefix (`_private.M`), and only an identifier with a number can complete the
    /// prefix.
    pub(crate) fn push_step(&mut self, id: &Name, command: u32, hiding: &[Name]) {
        if self.roots.is_empty() {
            return;
        }
        let mut private: Vec<Name> = Vec::new();
        if has_number(id) {
            let inside = |n: &Name| n.is_anonymous() || inside_private_prefix(n);
            // An entry inside a private prefix is made from such entries only.
            self.each_entry_within(&inside, &mut |s, _| {
                let name = s.append(id);
                if is_private_name(&name) {
                    private.push(name);
                }
                true
            });
        }
        Arc::make_mut(&mut self.steps).push(AbsorbedStep {
            id: id.clone(),
            command,
            hiding: hiding.to_vec(),
        });
        for name in private {
            let root = AbsorbedRoot {
                name,
                from: self.steps.len(),
                command,
                hiding: hiding.to_vec(),
            };
            if !self.roots.contains(&root) {
                Arc::make_mut(&mut self.roots).push(root);
            }
        }
    }

    /// Adds the absorbed entry `name` of the command `command`, extended by the steps after
    /// this moment, unless the set holds it already.
    pub(crate) fn push_root(&mut self, name: &Name, command: u32, hiding: &[Name]) {
        if self.holds(name, false, &|h| h == hiding) {
            return;
        }
        let from = self.steps.len();
        Arc::make_mut(&mut self.roots).push(AbsorbedRoot {
            name: name.clone(),
            from,
            command,
            hiding: hiding.to_vec(),
        });
    }

    /// Records that the port itself had the entry open at the end of the command that made it.
    pub(crate) fn drop_entry(&mut self, command: u32, name: Name, hiding: Vec<Name>) {
        let lists = Arc::make_mut(&mut self.dropped)
            .entry((command, name))
            .or_default();
        if !lists.contains(&hiding) {
            lists.push(hiding);
        }
    }

    /// Whether the entry the command `command` made is no member after it.
    pub(crate) fn is_dropped(&self, command: u32, name: &Name, hiding: &[Name]) -> bool {
        !self.dropped.is_empty()
            && self
                .dropped
                .get(&(command, name.clone()))
                .is_some_and(|lists| lists.iter().any(|h| h == hiding))
    }

    /// Whether the set has an entry `name` whose hiding list `hiding` accepts. With `user`
    /// also when `name` is the user name of a private entry. The steps are run as an automaton
    /// over the components of `name` (a state: the last step taken), so the work is
    /// polynomial however many subsequences of the steps give the name.
    pub(crate) fn holds(&self, name: &Name, user: bool, hiding: &dyn Fn(&[Name]) -> bool) -> bool {
        if self.roots.is_empty() {
            return false;
        }
        // `prefixes[k]`: the first `k` components of `name`.
        let mut prefixes = vec![name.clone()];
        let mut n = name.clone();
        while !n.is_anonymous() {
            n = n.get_prefix();
            prefixes.push(n.clone());
        }
        prefixes.reverse();
        self.roots.iter().any(|root| {
            self.reaches(root, &root.name, &prefixes, hiding)
                || (user
                    && is_private_name(&root.name)
                    && self.reaches(root, &private_to_user_name(&root.name), &prefixes, hiding))
        })
    }

    /// [`Self::holds`] for one root, written as `form` (its name, or its user name).
    fn reaches(
        &self,
        root: &AbsorbedRoot,
        form: &Name,
        prefixes: &[Name],
        hiding: &dyn Fn(&[Name]) -> bool,
    ) -> bool {
        let start = form.get_num_parts();
        let end = prefixes.len() - 1;
        if prefixes.get(start) != Some(form) {
            return false;
        }
        // The entry's own name after `at` components.
        let entry = |at: usize| -> Name {
            if *form == root.name {
                return prefixes[at].clone();
            }
            let rest = prefixes[at].components().split_off(start);
            rest.into_iter()
                .fold(root.name.clone(), |acc, c| Name::mk_component(&acc, c))
        };
        let live = |command: u32, at: usize, hiding: &[Name]| {
            self.dropped.is_empty() || !self.is_dropped(command, &entry(at), hiding)
        };
        let mut reached: Vec<Vec<Reached>> = vec![Vec::new(); prefixes.len()];
        reached[start].push(Reached {
            next: root.from,
            command: root.command,
            live: live(root.command, start, &root.hiding),
        });
        if start == end {
            return reached[start].iter().any(|r| r.live) && hiding(&root.hiding);
        }
        for at in start..end {
            let states = std::mem::take(&mut reached[at]);
            // The earliest step of a later command, and the entries only their own command
            // extends.
            let Some(first) = states.iter().map(|r| r.next).min() else {
                continue;
            };
            let first_live = states.iter().filter(|r| r.live).map(|r| r.next).min();
            for (j, step) in self.steps.iter().enumerate().skip(first) {
                let to = at + step.id.get_num_parts();
                if to > end || !step.id.is_suffix_of(&prefixes[to]) {
                    continue;
                }
                let extends = first_live.is_some_and(|l| l <= j)
                    || states
                        .iter()
                        .any(|r| r.next <= j && r.command == step.command);
                if !extends {
                    continue;
                }
                let live = live(step.command, to, &step.hiding);
                if to == end {
                    if live && hiding(&step.hiding) {
                        return true;
                    }
                } else {
                    reached[to].push(Reached {
                        next: j + 1,
                        command: step.command,
                        live,
                    });
                }
            }
        }
        false
    }

    /// Hands every entry (name, hiding list) to `visit` until it answers `false`; each once.
    /// The entries are made step by step from the ones already made, never by walking the
    /// subsequences, so the work is at most entries times steps. The order is no one's: the
    /// order of the whole list is `env::context::possible`'s.
    pub(crate) fn each_entry(&self, visit: &mut dyn FnMut(&Name, &[Name]) -> bool) {
        self.each_entry_within(&|_| true, visit);
    }

    /// [`Self::each_entry`] for the entries that `within` accepts and that are made from
    /// accepted ones only; the others are not extended.
    fn each_entry_within(
        &self,
        within: &dyn Fn(&Name) -> bool,
        visit: &mut dyn FnMut(&Name, &[Name]) -> bool,
    ) {
        struct Made<'a> {
            name: Name,
            command: u32,
            live: bool,
            hiding: &'a [Name],
        }
        let mut made: Vec<Made<'_>> = Vec::new();
        // Live entries once each, the others once per command.
        let mut seen: HashSet<(Option<u32>, Name, &[Name])> = HashSet::new();
        let mut roots: Vec<&AbsorbedRoot> = self.roots.iter().collect();
        roots.sort_by_key(|r| r.from);
        let mut roots = roots.into_iter().peekable();
        for at in 0..=self.steps.len() {
            let mut fresh: Vec<Made<'_>> = Vec::new();
            while let Some(r) = roots.next_if(|r| r.from <= at) {
                if !within(&r.name) {
                    continue;
                }
                fresh.push(Made {
                    name: r.name.clone(),
                    command: r.command,
                    live: !self.is_dropped(r.command, &r.name, &r.hiding),
                    hiding: &r.hiding,
                });
            }
            // Roots first: the step `at` extends them.
            for m in fresh {
                let key = (!m.live).then_some(m.command);
                if seen.insert((key, m.name.clone(), m.hiding)) {
                    if m.live && !visit(&m.name, m.hiding) {
                        return;
                    }
                    made.push(m);
                }
            }
            let Some(step) = self.steps.get(at) else {
                return;
            };
            for i in 0..made.len() {
                if !(made[i].live || made[i].command == step.command) {
                    continue;
                }
                let name = made[i].name.append(&step.id);
                if !within(&name) {
                    continue;
                }
                let live = !self.is_dropped(step.command, &name, &step.hiding);
                let key = (!live).then_some(step.command);
                if seen.insert((key, name.clone(), &step.hiding)) {
                    if live && !visit(&name, &step.hiding) {
                        return;
                    }
                    made.push(Made {
                        name,
                        command: step.command,
                        live,
                        hiding: &step.hiding,
                    });
                }
            }
        }
    }
}

/// The most names a touched pattern may stand for and still be written to a summary as plain
/// names ([`GeneratedDoubt::touched_for_summary`]): a choice of the encoding, both forms say
/// the same set.
pub(crate) const EXPANDED_TOUCHED_NAMES: usize = 4_096;

/// **What a declaring attribute or command touches through the absorbed open declarations**
/// (rule (f), step S4v, ninth run; `ModuleSummary::touched_patterns`, format 27): for the
/// written identifier `id` and every absorbed entry `S`, exactly the names the enumeration of
/// the sixth run listed one by one:
///
/// - of what Lean's resolution can ask (an entry whose hiding list holds `id` asks nothing):
///   `S ++ id`, its private form under each of the recorded modules (the file's own and, in a
///   `module`, those of its `import all`), and the user name of each private one;
/// - `S ++ id` with `_root_` removed from `id`, whatever the entry hides.
///
/// Two kinds of names are no part of the pattern, the tracker adds them as names: the targets of
/// aliases among them, and the user name of a private name that `id` itself completes
/// (`_private.M` and `0.x` give `_private.M.0.x`, whose user name is `x`;
/// `TouchedPattern::completed_private_user`). So a file and its importers, which read the names
/// beside the pattern, hold it too.
///
/// ```
/// use oxilean_syntax::frontend::summary::ModuleSummary;
/// use oxilean_syntax::name::Name;
/// let summary = ModuleSummary::new(Name::dotted("M"), false);
/// assert!(summary.touched_patterns.is_empty());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TouchedPattern {
    /// The identifier as written (macro scopes included).
    pub(crate) id: Name,
    /// The modules under whose private prefix the resolution asks.
    pub(crate) privates: Vec<Name>,
    /// The absorbed entries at the command.
    #[serde(flatten)]
    pub(crate) set: AbsorbedSet,
}

/// `name` without the suffix `id`.
fn without_suffix(name: &Name, id: &Name) -> Option<Name> {
    if !id.is_suffix_of(name) {
        return None;
    }
    let mut out = name.clone();
    for _ in 0..id.get_num_parts() {
        out = out.get_prefix();
    }
    Some(out)
}

/// The identifier without `_root_` (the second part of a pattern).
fn without_root(id: &Name) -> Name {
    id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous())
}

/// `name` and `id` without their macro scopes, when those are the same.
fn same_scopes(name: &Name, id: &Name) -> Option<(Name, Name)> {
    match (name.has_macro_scopes(), id.has_macro_scopes()) {
        (false, false) => Some((name.clone(), id.clone())),
        (true, true) => {
            let (a, b) = (name.extract_macro_scopes(), id.extract_macro_scopes());
            let rest = |v: &MacroScopesView| (v.imported.clone(), v.ctx.clone(), v.scopes.clone());
            (rest(&a) == rest(&b)).then_some((a.name, b.name))
        }
        _ => None,
    }
}

impl TouchedPattern {
    /// The last component every name of the pattern ends with; `None`: not one (an `id` that
    /// is `_root_` alone).
    fn last(&self) -> Option<String> {
        let id = self.id.erase_macro_scopes();
        let last = id.last_str()?;
        (without_root(&id).last_str() == Some(last)).then(|| last.to_string())
    }

    /// Whether Lean's resolution of `id` can ask `c` through an absorbed entry: `S ++ id` and
    /// its private forms, hiding lists respected. The alias keys are tested with it.
    pub(crate) fn asks(&self, c: &Name) -> bool {
        self.asked(c, false)
    }

    /// Whether Lean's resolution asks anything for `id`: it runs while the last component of
    /// the identifier is a string (`env::names::each_asked`), so an anonymous identifier
    /// (`deriving instance` hands one over) and one that ends in a number have no first part.
    fn is_resolved(&self) -> bool {
        matches!(
            self.id.extract_macro_scopes().name.view(),
            NameView::Str(..)
        )
    }

    fn asked(&self, c: &Name, user: bool) -> bool {
        if !self.is_resolved() {
            return false;
        }
        let Some((name, id)) = same_scopes(c, &self.id) else {
            return false;
        };
        let shown = |hiding: &[Name]| !hiding.contains(&self.id);
        let below = |name: &Name, user: bool| {
            without_suffix(name, &id).is_some_and(|s| self.set.holds(&s, user, &shown))
        };
        if below(&name, user) {
            return true;
        }
        is_private_name(&name)
            && self.privates.iter().any(|m| {
                let prefix = mk_private_name(m, &Name::anonymous());
                prefix.is_prefix_of(&name) && {
                    let rest = name.components().split_off(prefix.get_num_parts());
                    let rest = rest
                        .into_iter()
                        .fold(Name::anonymous(), |acc, c| Name::mk_component(&acc, c));
                    below(&rest, false)
                }
            })
    }

    /// Whether the pattern stands for `c`.
    pub(crate) fn holds(&self, c: &Name) -> bool {
        if self.asked(c, true) {
            return true;
        }
        let Some((name, id)) = same_scopes(c, &self.id) else {
            return false;
        };
        without_suffix(&name, &without_root(&id))
            .is_some_and(|s| self.set.holds(&s, false, &|_| true))
    }

    /// The user name of the private names that `id` itself completes: `S ++ id` is private and
    /// `S` is not. [`Self::holds`] finds user names from private roots only, so the tracker
    /// touches this one by name (finding S1 of the final check of the ninth run).
    ///
    /// It is one name: such an `S` is the anonymous name or strings below `_private`, so the
    /// prefix ends at the first number of `id`, whatever `S` is. The search therefore stops at
    /// the first entry that does not hide `id`.
    pub(crate) fn completed_private_user(&self) -> Option<Name> {
        if !self.is_resolved() || !has_number(&self.id) {
            return None;
        }
        let mut found = None;
        let inside = |n: &Name| n.is_anonymous() || inside_private_prefix(n);
        self.set.each_entry_within(&inside, &mut |s, hiding| {
            let name = s.append(&self.id);
            if !hiding.contains(&self.id) && is_private_name(&name) {
                found = Some(private_to_user_name(&name));
            }
            found.is_none()
        });
        found
    }

    /// The names the pattern stands for, or `None` when they are more than `limit`; among them
    /// the one of [`Self::completed_private_user`].
    pub(crate) fn names_up_to(&self, limit: usize) -> Option<BTreeSet<Name>> {
        let mut out = BTreeSet::new();
        let id2 = without_root(&self.id);
        let resolved = self.is_resolved();
        self.set.each_entry(&mut |s, hiding| {
            if resolved && !hiding.contains(&self.id) {
                let asked = s.append(&self.id);
                let privates = self.privates.iter().map(|m| mk_private_name(m, &asked));
                for a in std::iter::once(asked.clone()).chain(privates) {
                    if is_private_name(&a) {
                        out.insert(private_to_user_name(&a));
                    }
                    out.insert(a);
                }
            }
            out.insert(s.append(&id2));
            out.len() <= limit
        });
        (out.len() <= limit).then_some(out)
    }
}

/// A pattern with its place in the order of the file and the text of its command.
type Indexed = (usize, String, TouchedPattern);

/// Patterns by the last component of their names: rule (f) asks for every level of every name,
/// and an importer can hold several patterns.
#[derive(Clone, Debug, Default)]
pub(super) struct PatternIndex {
    by_last: BTreeMap<String, Vec<Indexed>>,
    rest: Vec<Indexed>,
    count: usize,
}

impl PatternIndex {
    fn add(&mut self, what: &str, pattern: TouchedPattern) {
        match pattern.last() {
            Some(last) => self.by_last.entry(last).or_default(),
            None => &mut self.rest,
        }
        .push((self.count, what.to_string(), pattern));
        self.count += 1;
    }

    /// The first pattern that stands for `c`: the text of its command.
    ///
    /// Two patterns of different last components never hold one name; one without (an
    /// anonymous identifier, `_root_` alone) can hold names of any.
    pub(super) fn holder(&self, c: &Name) -> Option<&str> {
        if self.by_last.is_empty() && self.rest.is_empty() {
            return None;
        }
        let last = if c.has_macro_scopes() {
            c.erase_macro_scopes().last_str().map(str::to_string)
        } else {
            c.last_str().map(str::to_string)
        };
        let same_last = last
            .and_then(|l| self.by_last.get(&l))
            .into_iter()
            .flatten();
        same_last
            .chain(&self.rest)
            .filter(|(_, _, p)| p.holds(c))
            .min_by_key(|(place, _, _)| *place)
            .map(|(_, what, _)| what.as_str())
    }

    fn patterns(&self) -> impl Iterator<Item = &TouchedPattern> {
        self.by_last
            .values()
            .flatten()
            .chain(&self.rest)
            .map(|(_, _, p)| p)
    }
}

impl GeneratedDoubt {
    /// Whether `name` is absorbed (the [module documentation](self)): it has no macro scopes
    /// and its user name, or a name above that, is among the rewritten definitions and set
    /// names of the file or of its imports. For a name inside a private prefix only the
    /// anonymous name counts: what a number completes has a user name of its own.
    pub(crate) fn is_absorbed(&self, name: &Name) -> bool {
        if name.has_macro_scopes() {
            return false;
        }
        let user = if inside_private_prefix(name) {
            Name::anonymous()
        } else {
            private_to_user_name(name)
        };
        self.set_name_above(&user, true).is_some()
    }

    /// Rule (f) (step S4v, ninth run): records that a declaring attribute or command of the
    /// file (`what`) was applied to the names of `pattern`.
    pub(crate) fn note_touched_pattern(&mut self, pattern: TouchedPattern, what: &str) {
        Arc::make_mut(&mut self.touched_patterns).add(what, pattern);
    }

    /// The number of patterns of the file.
    pub(crate) fn touched_pattern_count(&self) -> usize {
        self.touched_patterns.patterns().count()
    }

    /// The constants of rule (f) of the file as a module summary writes them: the names
    /// (sorted), a pattern that stands for at most `limit` names written out among them, and
    /// the other patterns.
    pub(crate) fn touched_for_summary(&self, limit: usize) -> (Vec<Name>, Vec<TouchedPattern>) {
        let mut names: BTreeSet<Name> = self.touched.keys().cloned().collect();
        let mut patterns = Vec::new();
        for p in self.touched_patterns.patterns() {
            match p.names_up_to(limit) {
                Some(expanded) => names.extend(expanded),
                None => patterns.push(p.clone()),
            }
        }
        (names.into_iter().collect(), patterns)
    }

    /// The same predicate with the touched patterns of the lower-bound imports
    /// (`ModuleSummary::touched_patterns`), beside the names of
    /// [`Self::with_imported_touched`].
    pub(crate) fn with_imported_touched_patterns(
        &self,
        imported: Vec<TouchedPattern>,
    ) -> GeneratedDoubt {
        let mut index = PatternIndex::default();
        for p in imported {
            index.add("", p);
        }
        GeneratedDoubt {
            imported_touched_patterns: Arc::new(index),
            ..self.clone()
        }
    }

    /// The same predicate without the touched names of the file.
    #[cfg(test)]
    pub(crate) fn without_touched(&self) -> GeneratedDoubt {
        GeneratedDoubt {
            touched: Arc::default(),
            touched_patterns: Arc::default(),
            ..self.clone()
        }
    }

    /// Whether the file touched `c`.
    #[cfg(test)]
    pub(crate) fn is_touched(&self, c: &Name) -> bool {
        self.touched_here(c).is_some()
    }

    /// The text of the command that touched `c` first.
    #[cfg(test)]
    pub(crate) fn touched_text(&self, c: &Name) -> Option<&str> {
        self.touched_here(c)
    }

    /// Whether an import touched `c`.
    #[cfg(test)]
    pub(crate) fn is_touched_by_import(&self, c: &Name) -> bool {
        self.touched_by(c, &|_| false).is_some()
    }
}
