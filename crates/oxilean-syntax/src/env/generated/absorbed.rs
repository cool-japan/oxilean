//! **Names in doubt with everything below them, kept as a description** (step S4v, ninth run;
//! step S4w for the rules besides the rewritten names).
//!
//! A name is **absorbed** when it has no macro scopes and one of the rules of
//! [`super`] holds it in doubt together with every name below it, to the end of the file
//! (`FileDecls::is_absorbed`, over `GeneratedDoubt::cone`; the rules, the lemma of each and why
//! the doubt lasts: module `cones`). Once a name `S` is absorbed, every `S ++ id` is absorbed
//! too, is possible as a namespace, and stays so. (A name that ends INSIDE a private prefix,
//! `_private.M`, is absorbed only until an identifier with a number, `0.W`, completes the
//! prefix: [`AbsorbedSet::release`]. No text gives such an identifier; the description is the
//! list's for it all the same.) So the open declarations Lean may hold below such a name need
//! not be written out: `open A B` after an absorbed `S` gives `S.A`, `S.B` and `S.A.B`, and k
//! identifiers give 2^k names, but it is enough to keep where the absorbed names START (the
//! roots) and which identifiers were opened AFTERWARDS (the steps). [`AbsorbedSet`] is that
//! description; [`TouchedPattern`] is what a declaring attribute or command touches through it
//! (rule (f)). Nothing here is a bound or a guess: both answer for exactly the names the lists
//! of the eighth run held (the differential test `env::context::possible_tests` compares them).

use super::targets::TargetSet;
use super::GeneratedDoubt;
use crate::command::names::{is_private_name, private_to_user_name};
use crate::env::shared::SharedMap;
use crate::env::view::mk_private_name;
use crate::name::{MacroScopesView, Name, NameComponent, NameView};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::ops::ControlFlow;
use std::sync::Arc;

/// Whether `n` is a proper part of a private prefix (`_private`, `_private.M`): a further
/// identifier with a number can make a private name of it.
pub(crate) fn inside_private_prefix(n: &Name) -> bool {
    n.get_root() == Name::mk_simple("_private") && !is_private_name(n)
}

/// Whether `id` has a number, without which it completes no private prefix.
pub(crate) fn has_number(id: &Name) -> bool {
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
type Dropped = SharedMap<(u32, Name), Vec<Vec<Name>>>;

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
    dropped: Dropped,
}

impl From<AbsorbedRecord> for AbsorbedSet {
    fn from(r: AbsorbedRecord) -> AbsorbedSet {
        let mut out = AbsorbedSet {
            roots: Arc::new(r.roots),
            steps: Arc::new(r.steps),
            dropped: Dropped::default(),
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

    /// The roots.
    pub(crate) fn roots(&self) -> &[AbsorbedRoot] {
        &self.roots
    }

    /// The steps.
    pub(crate) fn steps(&self) -> &[AbsorbedStep] {
        &self.steps
    }

    /// The names of the dropped entries.
    pub(crate) fn dropped_names(&self) -> impl Iterator<Item = &Name> {
        self.dropped.keys().map(|(_, n)| n)
    }

    /// Adds the step of one opened identifier; without a root there is nothing to extend.
    ///
    /// A private entry the step makes out of one that is not private becomes a root as well,
    /// so every private entry comes from a private root and [`Self::holds`] finds its user
    /// name there. Such a step starts from the anonymous name or from one that ends inside a
    /// private prefix (`_private.M`), and only an identifier with a number can complete the
    /// prefix.
    ///
    /// The answer: how many entries were written out for a number.
    pub(crate) fn push_step(&mut self, id: &Name, command: u32, hiding: &[Name]) -> usize {
        if self.roots.is_empty() {
            return 0;
        }
        let mut read = 0;
        let mut private: Vec<Name> = Vec::new();
        if has_number(id) {
            let inside = |n: &Name| n.is_anonymous() || inside_private_prefix(n);
            // An entry inside a private prefix is made from such entries only.
            self.each_entry_within(&inside, &mut |s, _, _| {
                read += 1;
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
        read
    }

    /// Takes the roots `weak` accepts out of the set, before a step they are not extended by:
    /// the entries only they gave, each with its command and its hiding list.
    pub(crate) fn release(&mut self, weak: &dyn Fn(&Name) -> bool) -> Vec<(Name, u32, Vec<Name>)> {
        let (taken, kept): (Vec<_>, Vec<_>) =
            self.roots.iter().cloned().partition(|r| weak(&r.name));
        if taken.is_empty() {
            return Vec::new();
        }
        let taken = AbsorbedSet {
            roots: Arc::new(taken),
            ..self.clone()
        };
        self.roots = Arc::new(kept);
        let mut out = Vec::new();
        taken.each_entry_within(&|_| true, &mut |name, command, hiding| {
            if !self.holds(name, false, &|h| h == hiding) {
                out.push((name.clone(), command, hiding.to_vec()));
            }
            true
        });
        out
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
        self.dropped.update((command, name), |lists| {
            if !lists.contains(&hiding) {
                lists.push(hiding);
            }
        });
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

    /// Whether an entry with one of `ids` behind it can begin with `n`, the entry by its name or,
    /// with `user`, a private one by its user name. Never a wrong no: the hiding lists and the
    /// dropped entries are not looked at. For each length of an entry that `n` begins with only the
    /// earliest step that can follow is kept, so the work is at most the length of `n` times the
    /// steps, for each root.
    fn begins(&self, n: &Name, user: bool, ids: &[Name]) -> bool {
        let parts = n.components();
        let ids: Vec<_> = ids.iter().map(Name::components).collect();
        let steps: Vec<_> = self.steps.iter().map(|s| s.id.components()).collect();
        self.roots.iter().any(|root| {
            if user && !is_private_name(&root.name) {
                return false;
            }
            let form = if user {
                private_to_user_name(&root.name)
            } else {
                root.name.clone()
            };
            let form = form.components();
            if form.starts_with(&parts) {
                return true;
            }
            if !parts.starts_with(&form) {
                return false;
            }
            let mut next: Vec<Option<usize>> = vec![None; parts.len() + 1];
            next[form.len()] = Some(root.from);
            for at in form.len()..=parts.len() {
                let Some(from) = next[at] else {
                    continue;
                };
                let rest = &parts[at..];
                if ids.iter().any(|id| id.starts_with(rest)) {
                    return true;
                }
                for (j, step) in steps.iter().enumerate().skip(from) {
                    if step.starts_with(rest) {
                        return true;
                    }
                    if rest.starts_with(step) {
                        let of = &mut next[at + step.len()];
                        *of = Some(of.map_or(j + 1, |k| k.min(j + 1)));
                    }
                }
            }
            false
        })
    }

    /// Hands every entry (name, hiding list) to `visit` until it answers `false`; each once.
    /// The entries are made step by step from the ones already made, never by walking the
    /// subsequences, so the work is at most entries times steps. The order is no one's: the
    /// order of the whole list is `env::context::possible`'s.
    pub(crate) fn each_entry(&self, visit: &mut dyn FnMut(&Name, &[Name]) -> bool) {
        self.each_entry_within(&|_| true, &mut |name, _, hiding| visit(name, hiding));
    }

    /// [`Self::each_entry`] for the entries that `within` accepts and that are made from
    /// accepted ones only; the others are not extended.
    fn each_entry_within(
        &self,
        within: &dyn Fn(&Name) -> bool,
        visit: &mut dyn FnMut(&Name, u32, &[Name]) -> bool,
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
                    if m.live && !visit(&m.name, m.command, m.hiding) {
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
                    if live && !visit(&name, step.command, &step.hiding) {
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
    /// The identifier as written, without its macro scopes (the tracker's `idents_below` takes them
    /// off).
    pub(crate) id: Name,
    /// The modules under whose private prefix the resolution asks.
    pub(crate) privates: Vec<Name>,
    /// The absorbed entries at the command.
    #[serde(flatten)]
    pub(crate) set: AbsorbedSet,
    /// Step S4w: the targets of an alias the command touches where they are too many to list
    /// (`env::context::targets`). Then the pattern stands for those and for the user name of
    /// each private one, and for nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) targets: Option<Box<TargetSet>>,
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
    /// The pattern of the targets of an alias.
    pub(crate) fn of_targets(targets: &TargetSet) -> TouchedPattern {
        TouchedPattern {
            id: Name::anonymous(),
            privates: Vec::new(),
            set: AbsorbedSet::default(),
            targets: Some(Box::new(targets.with_user_names())),
        }
    }

    /// The last component every name of the pattern ends with; `None`: not one (an `id` that
    /// is `_root_` alone).
    fn last(&self) -> Option<String> {
        if let Some(targets) = &self.targets {
            return targets.common_last();
        }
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
        if let Some(targets) = &self.targets {
            return targets.holds(c) || targets.reads_user(c);
        }
        if self.asked(c, true) {
            return true;
        }
        let Some((name, id)) = same_scopes(c, &self.id) else {
            return false;
        };
        without_suffix(&name, &without_root(&id))
            .is_some_and(|s| self.set.holds(&s, false, &|_| true))
    }

    /// Whether a name the pattern stands for can begin with `n`, but for those that a private
    /// prefix of [`Self::privates`] stands before (the caller asks for the user name of `n` as
    /// well). Never a wrong no.
    pub(crate) fn begins(&self, n: &Name) -> bool {
        match &self.targets {
            Some(targets) => targets.begins(n) || targets.begins_user(n),
            None => self.set.begins(n, false, &self.ids()) || self.begins_by_user_name(n),
        }
    }

    /// [`Self::begins`] for the user names of private entries alone; for a pattern of targets the
    /// whole answer.
    pub(crate) fn begins_by_user_name(&self, n: &Name) -> bool {
        if self.targets.is_some() {
            return self.begins(n);
        }
        let private = |r: &AbsorbedRoot| is_private_name(&r.name);
        self.set.roots.iter().any(private) && self.set.begins(n, true, &self.ids())
    }

    /// What stands behind an entry.
    fn ids(&self) -> [Name; 2] {
        [self.id.clone(), without_root(&self.id)]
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
        self.set.each_entry_within(&inside, &mut |s, _, hiding| {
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
        if let Some(targets) = &self.targets {
            let all = targets.each_in_order(&mut |n| {
                // The user names of the single names are among them already.
                if is_private_name(n) && targets.reads(n) {
                    out.insert(private_to_user_name(n));
                }
                out.insert(n.clone());
                if out.len() > limit {
                    return ControlFlow::Break(());
                }
                ControlFlow::Continue(())
            });
            return all.is_continue().then_some(out);
        }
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

/// Patterns by their place in the order of the file, each with the text of its command.
type Placed = SharedMap<usize, Arc<(String, TouchedPattern)>>;

/// Patterns by the last component of their names: rule (f) asks for every level of every name,
/// and an importer can hold several patterns.
#[derive(Clone, Debug, Default)]
pub(super) struct PatternIndex {
    by_last: SharedMap<String, Placed>,
    rest: Placed,
    count: usize,
    /// The planted fault of the test of the work: no pattern is found by its last component.
    #[cfg(feature = "instrument-faults")]
    last_ignored: bool,
}

#[cfg(test)]
thread_local! {
    /// How many patterns [`PatternIndex::holder`] asked on this thread.
    static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl PatternIndex {
    /// Adds `pattern`, the last one. A set of targets that is there already is not added again: the
    /// first command that touched its names is the one [`Self::holder`] names, and an attribute on
    /// an `x` that n commands `open N (x)` opened touches the same set n times.
    fn add(&mut self, what: &str, pattern: TouchedPattern) {
        let last = pattern.last();
        #[cfg(feature = "instrument-faults")]
        let last = last.filter(|_| !self.last_ignored);
        if pattern.targets.is_some() && self.has(last.as_ref(), &pattern) {
            return;
        }
        let place = self.count;
        let entry = Arc::new((what.to_string(), pattern));
        match last {
            Some(last) => self.by_last.update(last, |of| {
                of.insert(place, entry);
            }),
            None => {
                self.rest.insert(place, entry);
            }
        }
        self.count += 1;
    }

    /// Whether `pattern`, whose names end with `last`, is there.
    fn has(&self, last: Option<&String>, pattern: &TouchedPattern) -> bool {
        let same_last = match last {
            Some(last) => self.by_last.get(last),
            None => Some(&self.rest),
        };
        let mut same_last = same_last.into_iter().flat_map(SharedMap::values);
        same_last.any(|entry| entry.1 == *pattern)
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
            .flat_map(SharedMap::iter);
        same_last
            .chain(self.rest.iter())
            .filter(|(_, entry)| {
                #[cfg(test)]
                ASKED.set(ASKED.get() + 1);
                entry.1.holds(c)
            })
            .min_by_key(|(place, _)| **place)
            .map(|(_, entry)| entry.0.as_str())
    }

    pub(super) fn patterns(&self) -> impl Iterator<Item = &TouchedPattern> {
        self.by_last
            .values()
            .chain(std::iter::once(&self.rest))
            .flat_map(SharedMap::values)
            .map(|entry| &entry.1)
    }
}

impl GeneratedDoubt {
    /// Rule (f) (step S4v, ninth run): records that a declaring attribute or command of the
    /// file (`what`) was applied to the names of `pattern`.
    pub(crate) fn note_touched_pattern(&mut self, pattern: TouchedPattern, what: &str) {
        self.touched_patterns.add(what, pattern);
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
            touched: SharedMap::default(),
            touched_patterns: PatternIndex::default(),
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

#[cfg(test)]
mod index_tests {
    use super::*;

    /// The most patterns asked for one name among `n` patterns of different last components.
    fn most_asked(n: usize, mut of: PatternIndex) -> usize {
        for i in 0..n {
            let targets = TargetSet::default()
                .with_names([Name::dotted(&format!("A.c{i}"))].into_iter().collect());
            of.add(
                &format!("command {i}"),
                TouchedPattern::of_targets(&targets),
            );
        }
        let asked = (0..n).map(|i| {
            ASKED.set(0);
            let held = of.holder(&Name::dotted(&format!("A.c{i}")));
            assert_eq!(held, Some(format!("command {i}").as_str()));
            ASKED.get()
        });
        asked.max().unwrap_or_default()
    }

    /// A name is asked of the patterns with its last component alone (the final check of step S4w,
    /// part A, F5).
    #[test]
    fn a_name_is_asked_of_the_patterns_with_its_last_component() {
        assert_eq!(most_asked(200, PatternIndex::default()), 1);
    }

    #[cfg(feature = "instrument-faults")]
    #[test]
    fn the_count_of_asked_patterns_sees_an_index_without_the_last_component() {
        let without = PatternIndex {
            last_ignored: true,
            ..PatternIndex::default()
        };
        assert_eq!(most_asked(200, without), 200);
    }
}
