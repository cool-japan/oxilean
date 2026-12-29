//! **The declarations of an environment as name resolution sees them**: which constants exist,
//! which are `protected`, and the aliases `export` added (`Lean.aliasExtension`).
//!
//! Name resolution asks the environment three questions about declarations
//! (`Lean/ResolveName.lean`, `Lean/Elab/Open.lean`): does a constant exist (`env.contains`), is
//! it `protected` (`isProtected`), and which declarations were exported under a name
//! (`getAliases`). [`super::names::Declarations`] is that interface; this module implements it
//! for the imports of a file ([`ImportedDecls`], built once per environment from per-module data)
//! and for the declarations of the file itself ([`OwnDecls`], built from the trees of the
//! commands before the one being parsed), and joins the two ([`FileDecls`]).
//!
//! # Visibility of imported constants
//!
//! A file sees the constants of a module only when it loads the module's data
//! ([`crate::module::ImportedModule::has_data`]). A file that is a `module` loads the exported
//! part of a module (its `.olean` file: the public declarations), unless it imports the module
//! with `import all`, which loads the private part as well; a file that is not a `module` loads
//! every part ([`ModuleView`]). Aliases come with the module's data at every level.
//!
//! # Not here
//!
//! `containsDeclOrReserved` also accepts the **reserved names** of Lean's reserved-name
//! predicates (equation lemmas `f.eq_1`, `f.eq_def`, `f.induct`, …): a name for which a
//! predicate holds counts as declared before the declaration is realized. The predicates read
//! the definitions themselves (whether `f` is a safe definition, a structural recursion, …),
//! which the data has not; [`is_reserved_name_candidate`] says whether a name can be one at all
//! (the predicates' `isCandidate` on the last component). Since step S4v the mode-N
//! predicate of [`super::generated`] calls it (rule (e), in [`FileDecls::record_absent`]): a
//! reserved candidate whose prefix is a constant of the set is the named gap wherever the port
//! concludes from its absence; [`Declarations::contains_decl`] itself still answers without the
//! reserved names.

use super::generated::{AbsentSite, Cone, DoubtHit, DoubtRule, TargetBuilder, TargetSet};
use super::known::KnownConstants;
use super::names::Declarations;
use super::shared::{ByHash, SharedMap};
use super::view::mk_private_name;
use crate::name::{Name, NameView};
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// The flags of one constant of one module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeclFlags {
    /// `isProtected`.
    pub protected: bool,
    /// The constant is in the module's exported part (`.olean`).
    pub exported: bool,
}

/// The declarations of the modules of an environment, per module (the side files
/// `<env>.declnames.tsv` and `<env>.exports.jsonl` of the grammar dump): built once and shared by
/// every file of the environment.
#[derive(Clone, Debug, Default)]
pub struct ModuleDecls {
    modules: Vec<Name>,
    module_ids: HashMap<Name, u32>,
    consts: HashMap<Name, Vec<(u32, DeclFlags)>>,
    /// alias → (module, target), in the order the entries were added.
    aliases: HashMap<Name, Vec<(u32, Name)>>,
    /// Step S4v, seventh run: alias → (module, target) for the targets Lean's `export` may
    /// have given the alias where the module's text does not decide it
    /// ([`OwnDecls::add_possible_alias`]; `ModuleSummary::possible_exports`).
    possible_aliases: HashMap<Name, Vec<(u32, Name)>>,
    /// Step S4w: the same targets where a module's summary writes them as a set
    /// (`ModuleSummary::possible_export_sets`): alias → (module, how many entries of
    /// `possible_aliases` come before it, the set).
    possible_alias_sets: HashMap<Name, Vec<(u32, usize, Arc<TargetSet>)>>,
    /// Step S4v, seventh run: the constants more than one module of the index declares
    /// ([`Self::contested_names`]).
    repeated: std::collections::BTreeSet<Name>,
}

impl ModuleDecls {
    /// The empty index.
    pub fn new() -> ModuleDecls {
        ModuleDecls::default()
    }

    /// The identifier of `module`, added if it is new.
    pub fn intern(&mut self, module: &Name) -> u32 {
        if let Some(id) = self.module_ids.get(module) {
            return *id;
        }
        let id = u32::try_from(self.modules.len()).unwrap_or(u32::MAX);
        self.modules.push(module.clone());
        self.module_ids.insert(module.clone(), id);
        id
    }

    /// Records the constant `name` of `module`.
    pub fn add_const(&mut self, module: u32, name: Name, flags: DeclFlags) {
        if let Some(list) = self.consts.get_mut(&name) {
            if !list.iter().any(|(m, _)| *m == module) {
                list.push((module, flags));
                self.repeated.insert(name);
            }
            return;
        }
        self.consts.insert(name, vec![(module, flags)]);
    }

    /// **The constants two loaded modules declare, one of them read from its text** (step S4v,
    /// seventh run; `is_loaded` and `is_text` by the module's index). Lean refuses an import
    /// of two modules that hold one constant, so where the import succeeded Lean REFUSED the
    /// declaration of the text module in one of them (under `#guard_msgs`), and what that
    /// module's summary says about the constant (its kind, its structure record) is not what
    /// Lean holds: the header drops both, and the wide rule answers below the name (real
    /// Lean: `pl_gen_sumtwice`).
    pub(crate) fn contested_names(
        &self,
        is_loaded: &dyn Fn(u32) -> bool,
        is_text: &dyn Fn(u32) -> bool,
    ) -> Vec<Name> {
        self.repeated
            .iter()
            .filter(|n| {
                let loaded: Vec<u32> = self
                    .consts
                    .get(*n)
                    .into_iter()
                    .flatten()
                    .map(|(m, _)| *m)
                    .filter(|m| is_loaded(*m))
                    .collect();
                loaded.len() > 1 && loaded.into_iter().any(is_text)
            })
            .cloned()
            .collect()
    }

    /// Records the `export` alias `alias ↦ target` of `module` (`aliasExtension` entry).
    pub fn add_alias(&mut self, module: u32, alias: Name, target: Name) {
        self.aliases
            .entry(alias)
            .or_default()
            .push((module, target));
    }

    /// Records a target the `export` alias `alias` of `module` may have in Lean besides the
    /// one [`Self::add_alias`] records (step S4v, seventh run: the module was read from its
    /// text, and the identifier of its `export` resolved through a constant Lean may not
    /// hold). Read only by the enumeration of the names Lean's resolution can ask
    /// (`FileDecls::lean_view`), never by the resolution itself.
    pub fn add_possible_alias(&mut self, module: u32, alias: Name, target: Name) {
        self.possible_aliases
            .entry(alias)
            .or_default()
            .push((module, target));
    }

    /// Records the targets of [`Self::add_possible_alias`] for an alias that has more of them
    /// than a summary lists (step S4w).
    pub(crate) fn add_possible_alias_set(&mut self, module: u32, alias: Name, set: TargetSet) {
        let before = self.possible_aliases.get(&alias).map_or(0, Vec::len);
        self.possible_alias_sets
            .entry(alias)
            .or_default()
            .push((module, before, Arc::new(set)));
    }

    /// The modules known to the index, in the order they were first added.
    pub fn modules(&self) -> &[Name] {
        &self.modules
    }

    /// The number of distinct constant names.
    pub fn len(&self) -> usize {
        self.consts.len()
    }

    /// `true` when no constant is recorded.
    pub fn is_empty(&self) -> bool {
        self.consts.is_empty()
    }

    /// The number of alias names.
    pub fn alias_count(&self) -> usize {
        self.aliases.len()
    }

    /// Whether a module of the index declares `name`.
    pub fn contains_const(&self, name: &Name) -> bool {
        self.consts.contains_key(name)
    }
}

/// How a file sees the constants of one module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModuleView {
    /// The module's data is not loaded.
    #[default]
    Hidden,
    /// The exported part (a `module` file's ordinary import).
    Exported,
    /// Every part (`import all`, or a file that is not a `module`).
    All,
}

/// The imported declarations a file sees: the shared index with the view of each module.
#[derive(Clone, Debug, Default)]
pub struct ImportedDecls {
    index: Arc<ModuleDecls>,
    views: Arc<[ModuleView]>,
    /// The most names one reader took out of the sets of targets of an alias
    /// ([`Self::each_possible_alias`]): an instrument, shared by the clones of a file.
    walked: Arc<AtomicUsize>,
    /// The constants this view shows, made at the first question about all of them
    /// ([`Self::known_constants`]).
    known: Arc<OnceLock<KnownConstants>>,
}

impl ImportedDecls {
    /// The declarations of `index` as seen through `view` (called once per module of the index,
    /// in [`ModuleDecls::modules`] order).
    pub fn new(index: Arc<ModuleDecls>, view: &dyn Fn(&Name) -> ModuleView) -> ImportedDecls {
        let views: Arc<[ModuleView]> = index.modules.iter().map(view).collect();
        ImportedDecls {
            index,
            views,
            walked: Arc::default(),
            known: Arc::default(),
        }
    }

    fn view(&self, module: u32) -> ModuleView {
        self.views
            .get(module as usize)
            .copied()
            .unwrap_or(ModuleView::Hidden)
    }

    fn visible(&self, name: &Name) -> Option<DeclFlags> {
        self.index.consts.get(name).and_then(|list| {
            list.iter().find_map(|(m, f)| match self.view(*m) {
                ModuleView::All => Some(*f),
                ModuleView::Exported if f.exported => Some(*f),
                _ => None,
            })
        })
    }

    /// The modules that declare `name` and whose declarations this view sees (step S4l, entry
    /// 2: the module of a candidate of a dynamic quotation's resolution).
    pub fn declaring_modules(&self, name: &Name) -> Vec<Name> {
        let Some(list) = self.index.consts.get(name) else {
            return Vec::new();
        };
        list.iter()
            .filter(|(m, f)| match self.view(*m) {
                ModuleView::All => true,
                ModuleView::Exported => f.exported,
                _ => false,
            })
            .filter_map(|(m, _)| self.index.modules.get(*m as usize).cloned())
            .collect()
    }

    /// The indices of the modules that declare `name` and whose declarations this view sees.
    fn declaring_module_indices(&self, name: &Name) -> Vec<u32> {
        let Some(list) = self.index.consts.get(name) else {
            return Vec::new();
        };
        list.iter()
            .filter(|(m, f)| match self.view(*m) {
                ModuleView::All => true,
                ModuleView::Exported => f.exported,
                _ => false,
            })
            .map(|(m, _)| *m)
            .collect()
    }

    /// `env.contains name` for the imported part.
    pub fn contains(&self, name: &Name) -> bool {
        self.visible(name).is_some()
    }

    /// `isProtected` for the imported part.
    pub fn is_protected(&self, name: &Name) -> bool {
        self.visible(name).is_some_and(|f| f.protected)
    }

    /// The targets of the alias `alias` in loaded modules, newest first (`addAliasEntry` conses
    /// a new target to the front).
    pub fn aliases(&self, alias: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = Vec::new();
        if let Some(list) = self.index.aliases.get(alias) {
            for (m, target) in list {
                if self.view(*m) != ModuleView::Hidden && !out.contains(target) {
                    out.insert(0, target.clone());
                }
            }
        }
        out
    }

    /// The targets the alias `alias` may have in Lean besides [`Self::aliases`], in loaded
    /// modules read from their text ([`ModuleDecls::add_possible_alias`]).
    pub fn possible_aliases(&self, alias: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = Vec::new();
        if let Some(list) = self.index.possible_aliases.get(alias) {
            let seen = list
                .iter()
                .filter(|(m, _)| self.view(*m) != ModuleView::Hidden);
            push_new(&mut out, seen.map(|(_, t)| t.clone()).collect());
        }
        out
    }

    /// The targets of [`Self::possible_aliases`] one by one, those a summary writes as a set
    /// among them at the place of their module and in the order in which a summary lists
    /// targets, until `visit` breaks.
    fn each_possible_alias(
        &self,
        alias: &Name,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let list = self.index.possible_aliases.get(alias);
        let list = list.map(Vec::as_slice).unwrap_or_default();
        let sets = self.index.possible_alias_sets.get(alias);
        let mut sets = sets.into_iter().flatten().peekable();
        let mut walked = 0;
        for at in 0..=list.len() {
            while let Some((m, _, set)) = sets.next_if(|(_, before, _)| *before <= at) {
                if self.view(*m) != ModuleView::Hidden {
                    let more = set.each_in_order(&mut |n| {
                        walked += 1;
                        visit(n.clone())
                    });
                    self.walked.fetch_max(walked, Ordering::Relaxed);
                    more?;
                }
            }
            if let Some((m, target)) = list.get(at) {
                if self.view(*m) != ModuleView::Hidden {
                    visit(target.clone())?;
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// The constants of the imports, for the questions about all of them.
    pub(crate) fn known_constants(&self) -> &KnownConstants {
        self.known.get_or_init(|| {
            let names = self.index.consts.keys();
            KnownConstants::of(names.filter(|c| self.contains(c)))
        })
    }

    /// The most names one reader has taken out of the imported sets of targets of an alias.
    pub(crate) fn largest_walked(&self) -> usize {
        self.walked.load(Ordering::Relaxed)
    }

    /// The aliases of `target` in loaded modules (`getRevAliases`), sorted by their text.
    pub fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = self
            .index
            .aliases
            .iter()
            .filter(|(_, list)| {
                list.iter()
                    .any(|(m, t)| t == target && self.view(*m) != ModuleView::Hidden)
            })
            .map(|(alias, _)| alias.clone())
            .collect();
        out.sort_by_key(|a| a.to_string());
        out
    }
}

/// The declarations of the file itself, from the trees of the commands elaborated so far: the
/// constants (with their `protected` flag) and the aliases of its `export` commands. Cloning
/// shares (a snapshot).
#[derive(Clone, Debug, Default)]
pub struct OwnDecls {
    consts: SharedMap<Name, bool, ByHash>,
    aliases: SharedMap<Name, Vec<Name>, ByHash>,
    /// Step S4v, seventh run: for an alias of an `export` of the file, the targets Lean may
    /// have given it besides the port's ([`Self::add_possible_alias`]).
    possible_aliases: SharedMap<Name, Vec<Name>, ByHash>,
    /// Step S4w: the same targets where they are too many to list
    /// ([`Self::add_possible_alias_set`]): for an alias, how many of its listed targets come
    /// before the set, and the set.
    possible_alias_sets: SharedMap<Name, Vec<PlacedTargets>, ByHash>,
}

/// The targets an `export` gives an alias where they are too many to list (step S4w): the set,
/// and its names in the order in which `export` finds them, made as they are read.
pub(crate) trait AliasTargets: std::fmt::Debug + Send + Sync {
    /// The names as a set.
    fn set(&self) -> &TargetSet;
    /// The names one by one until `visit` breaks; one may come twice.
    fn each(&self, visit: &mut dyn FnMut(Name) -> ControlFlow<()>) -> ControlFlow<()>;
}

impl OwnDecls {
    /// The declarations without those `is_private` holds for (the public part of the file's
    /// own declarations, which exporting sees: `VisibilityMap.get`, `Lean/Environment.lean`,
    /// line 722); an alias keeps only its targets that stay.
    pub(crate) fn without(&self, is_private: &dyn Fn(&Name) -> bool) -> OwnDecls {
        let consts = self
            .consts
            .iter()
            .filter(|(n, _)| !is_private(n))
            .map(|(n, p)| (n.clone(), *p))
            .collect();
        let aliases = self
            .aliases
            .iter()
            .filter_map(|(a, ts)| {
                let ts: Vec<Name> = ts.iter().filter(|t| !is_private(t)).cloned().collect();
                (!ts.is_empty()).then(|| (a.clone(), ts))
            })
            .collect();
        OwnDecls {
            consts,
            aliases,
            // Not filtered: a possible target only widens what the enumeration asks.
            possible_aliases: self.possible_aliases.clone(),
            possible_alias_sets: self.possible_alias_sets.clone(),
        }
    }

    /// Adds the constant `name` (`addDecl`); `true` when it is new.
    pub fn add_const(&mut self, name: Name, protected: bool) -> bool {
        if self.consts.contains_key(&name) {
            return false;
        }
        self.consts.insert(name, protected);
        true
    }

    /// `addAlias env alias target` (`addAliasEntry`: a new target goes to the front).
    pub fn add_alias(&mut self, alias: Name, target: Name) {
        self.aliases.update(alias, |list| {
            if !list.contains(&target) {
                list.insert(0, target);
            }
        });
    }

    /// **A target the alias may have in Lean and not in the port** (step S4v, seventh run,
    /// findings F-a1 and F-a2 of the check of the sixth run). `elabExport`
    /// (`Lean/Elab/BuiltinCommand.lean:303-315`) resolves each identifier with `resolveId`
    /// (`Lean/Elab/Open.lean:39-44`): `ns ++ id` when Lean's environment holds it, else
    /// `resolveGlobalConstNoOverloadCore (ns ++ id)`. The port's set holds constants Lean may
    /// not hold (every constant entered from text), so the port's target is one of several
    /// Lean can have; the others are kept here. They are read only by the enumeration of the
    /// names Lean's resolution can ask (`FileDecls::lean_view`); the alias table the
    /// resolution itself reads ([`Self::add_alias`]) is unchanged.
    pub fn add_possible_alias(&mut self, alias: Name, target: Name) {
        self.add_possible_alias_list(alias, vec![target]);
    }

    /// [`Self::add_possible_alias`] for every target of `targets`, in their order.
    pub(crate) fn add_possible_alias_list(&mut self, alias: Name, mut targets: Vec<Name>) {
        if let Some(port) = self.aliases.get(&alias) {
            targets.retain(|t| !port.contains(t));
        }
        // The list is shared with the moments before: it is written only where it grows.
        if let Some(list) = self.possible_aliases.get(&alias) {
            targets = new_among(list, targets);
        }
        if targets.is_empty() {
            return;
        }
        self.possible_aliases
            .update(alias, |list| push_new(list, targets));
    }

    /// The targets the alias `alias` has one by one: the port's and the listed possible ones. A
    /// list of [`Self::add_possible_alias_list`] does not grow by one of them.
    pub(crate) fn listed_alias_targets(&self, alias: &Name) -> impl Iterator<Item = &Name> {
        let port = self.aliases.get(alias).into_iter().flatten();
        port.chain(self.possible_aliases.get(alias).into_iter().flatten())
    }

    /// The targets of [`Self::add_possible_alias`] of one `export` where they are too many to
    /// list (step S4w). An equal set the alias has already is not kept again: its names come
    /// where the first one stands, so no reader's first hit moves.
    pub(crate) fn add_possible_alias_set(&mut self, alias: Name, targets: Arc<dyn AliasTargets>) {
        let held = self.possible_alias_sets.get(&alias);
        if held.is_some_and(|h| h.iter().any(|(_, t)| t.set() == targets.set())) {
            return;
        }
        let before = self.possible_aliases.get(&alias).map_or(0, Vec::len);
        self.possible_alias_sets
            .update(alias, |sets| sets.push((before, targets)));
    }

    /// The possible targets as a module summary writes them (step S4w): the `(alias, target)`
    /// pairs, those of a set of at most `limit` names among them, sorted; and for every other
    /// alias with a set all its possible targets as one set, sorted by alias. A name of a set
    /// that the port gave the alias itself is left out, also when it did so after the `export` that
    /// gave the set (a listed one is kept then): it is among the port's aliases, which the summary
    /// writes beside these, so an importer has it.
    pub(crate) fn possible_aliases_for_summary(&self, limit: usize) -> SummaryAliases {
        let mut listed: Vec<(Name, Name)> = Vec::new();
        let mut sets: Vec<(Name, TargetSet)> = Vec::new();
        let port = |a: &Name, t: &Name| self.aliases.get(a).is_some_and(|l| l.contains(t));
        for (alias, of) in self.possible_alias_sets.iter() {
            let mut all = TargetBuilder::default();
            let start = all.state();
            let alone = self.possible_aliases.get(alias);
            let alone = alone.map(Vec::as_slice).unwrap_or_default();
            for t in alone {
                all.name(t.clone());
            }
            for (_, targets) in of {
                all.embed(start, targets.set());
                for t in targets.set().names().iter().filter(|t| !port(alias, t)) {
                    all.name(t.clone());
                }
            }
            let all = all.finish(start);
            match all.names_up_to(limit) {
                Some(names) => {
                    let names = names
                        .into_iter()
                        .filter(|t| alone.contains(t) || !port(alias, t));
                    listed.extend(names.map(|t| (alias.clone(), t)));
                }
                None => sets.push((alias.clone(), all)),
            }
        }
        for (alias, target) in self.possible_alias_pairs() {
            if !self.possible_alias_sets.contains_key(alias) {
                listed.push((alias.clone(), target.clone()));
            }
        }
        listed.sort();
        sets.sort_by(|a, b| a.0.cmp(&b.0));
        (listed, sets)
    }

    /// The possible targets of [`Self::add_possible_alias`] as `(alias, target)` pairs, in no
    /// particular order.
    pub fn possible_alias_pairs(&self) -> impl Iterator<Item = (&Name, &Name)> {
        self.possible_aliases
            .iter()
            .flat_map(|(a, ts)| ts.iter().map(move |t| (a, t)))
    }

    /// The number of constants.
    pub fn len(&self) -> usize {
        self.consts.len()
    }

    /// `true` when the file declared nothing yet.
    pub fn is_empty(&self) -> bool {
        self.consts.is_empty()
    }

    /// The constants of the file, in no particular order.
    pub fn names(&self) -> impl Iterator<Item = &Name> {
        self.consts.keys()
    }

    /// The `export` aliases of the file as `(alias, target)` pairs, in no particular order.
    pub fn alias_pairs(&self) -> impl Iterator<Item = (&Name, &Name)> {
        self.aliases
            .iter()
            .flat_map(|(a, ts)| ts.iter().map(move |t| (a, t)))
    }
}

/// The declarations a command of a file sees: the imported ones and the file's own so far.
///
/// A caller who builds one (the type is public, with [`Default`] and a public
/// [`FileDecls::generated`]) and leaves `generated` `None` promises a COMPLETE declaration set:
/// every constant and namespace Lean's environment holds at the command (mode G, the engine
/// with a recorded environment). Only then is a conclusion from absence sound without the
/// predicate of [`super::generated`]; the mode-N header sets it.
#[derive(Clone, Debug, Default)]
pub struct FileDecls {
    /// The imports.
    pub imported: ImportedDecls,
    /// The file's own.
    pub own: OwnDecls,
    /// `env.mainModule`, for `mkPrivateName`.
    pub main_module: Name,
    /// The modules imported with `import all`, in header order (`resolvePrivateName` tries their
    /// private names in this order).
    pub import_all: Arc<[Name]>,
    /// The file is a `module` (`env.header.isModule`): only then are the private names of the
    /// `import all` modules tried.
    pub is_module: bool,
    /// Step S4t ([`super::generated`]): the predicate "possibly generated" and its record, set
    /// only by the mode-N header; `None` (mode G, a caller's own environment) records nothing.
    pub generated: Option<super::generated::GeneratedDoubt>,
}

/// The sites at which the name of a DEFINITION is taken as free: what `syntax`, `macro`, a syntax
/// abbreviation and `declare_syntax_cat` write is one, and a parser definition.
fn is_definition_site(site: AbsentSite) -> bool {
    matches!(
        site,
        AbsentSite::DeclName | AbsentSite::ParserDef | AbsentSite::KindName
    )
}

impl FileDecls {
    /// Who declared the constant `c` when it is the file's or a module's whose declaration set
    /// is a lower bound (step S4t): `the file`, the module; `None` otherwise.
    fn lower_bound_declarer(&self, c: &Name) -> Option<String> {
        if self.own.consts.contains_key(c) {
            // Finding B-F9: the command that declared it, when the tracker recorded it.
            let by = self
                .generated
                .as_ref()
                .and_then(|g| g.declarer_of(c))
                .map(|what| format!(" (`{what}`)"))
                .unwrap_or_default();
            return Some(format!("the file{by}"));
        }
        let flags = &self.generated.as_ref()?.lower_bound;
        self.imported
            .declaring_module_indices(c)
            .into_iter()
            .find(|m| flags.get(*m as usize).copied().unwrap_or(false))
            .and_then(|m| self.imported.index.modules.get(m as usize))
            .map(|m| format!("the module `{m}`"))
    }

    /// Step S4t: a `false` answer about the constant `name` (or, at
    /// [`AbsentSite::Namespace`], the namespace) is recorded when the name is possibly
    /// generated ([`super::generated`]). Step S4v adds the rules that act below a constant of
    /// any module, the toolchain's included: (e) a reserved name, (g) a flattened field of a
    /// toolchain structure (rule (f), the touched constants, is part of the predicate itself).
    pub fn record_absent(&self, name: &Name, site: AbsentSite) {
        let Some(doubt) = &self.generated else {
            return;
        };
        #[cfg(feature = "instrument-faults")]
        if doubt.gap_not_asked(name) {
            return;
        }
        let namespace = site == AbsentSite::Namespace;
        let declared = |c: &Name| self.lower_bound_declarer(c);
        let is_constant = |c: &Name| self.contains(c);
        let why = if namespace {
            doubt.namespace_possibly_generated_rule(name, &declared, &is_constant)
        } else {
            doubt
                .possibly_generated_rule_in(name, &declared, &is_constant)
                .or_else(|| self.reserved_doubt(name))
                .or_else(|| self.inherited_field_doubt(name, site))
                .or_else(|| self.other_form_doubt(name, site, doubt, &declared, &is_constant))
                .or_else(|| {
                    self.companion_doubt(name, false)
                        .filter(|_| is_definition_site(site))
                })
        };
        if let Some((generator, rule)) = why {
            doubt.record(DoubtHit {
                name: name.clone(),
                namespace,
                generator,
                site,
                rule,
            });
        }
    }

    /// The question of [`Self::companion_doubt`] for a definition the tracker enters
    /// (`ContextTracker::register_declarations` of `env::context`), recorded at
    /// [`AbsentSite::Declaration`]. `recurs`: it may be one of a recursion.
    pub(crate) fn record_companion(&self, name: &Name, recurs: bool) {
        let Some(doubt) = &self.generated else {
            return;
        };
        if let Some((generator, rule)) = self.companion_doubt(name, recurs) {
            doubt.record(DoubtHit {
                name: name.clone(),
                namespace: false,
                generator,
                site: AbsentSite::Declaration,
                rule,
            });
        }
    }

    /// Whether Lean may hold a GENERATED constant `name` that the port's set lacks (rules (a)
    /// to (d) and (f) of [`super::generated`]; the query of [`Self::record_absent`] for a
    /// name, without the record). The tracker asks it for the name of a declaration before it
    /// records the declaration's kind: where it holds, Lean may have refused the declaration
    /// (`checkNotAlreadyDeclared`) and the constant of that name is the generator's, of a kind
    /// the port does not know (`def T.below` after an inductive predicate `T`: Lean's
    /// `T.below` is an inductive type with `T.below.rec`), so no kind is recorded and the
    /// wide rule stays below it. Rules (e) and (g) are not asked: a reserved name has only
    /// reserved shapes below it and an inherited field is no constant.
    pub(crate) fn generated_constant_in_doubt(&self, name: &Name) -> bool {
        let Some(doubt) = &self.generated else {
            return false;
        };
        #[cfg(feature = "instrument-faults")]
        if doubt.gap_not_asked(name) {
            return false;
        }
        let declared = |c: &Name| self.lower_bound_declarer(c);
        let is_constant = |c: &Name| self.contains(c);
        doubt
            .possibly_generated_rule_in(name, &declared, &is_constant)
            .is_some()
    }

    /// Whether Lean may find a constant `name` the port's set lacks where `resolveGlobalName` asks
    /// for it at the place of a macro (`quoteSyntax`, `Lean/Elab/Quotation.lean`, lines 114-130;
    /// step S4w, part B, entries S4w-83, 85, 88): the rules of [`Self::record_absent`] that hold
    /// for a name a program writes, without the record. The two others are not asked: an
    /// inherited field is no constant, and another form of a name is one of a declaration.
    pub(crate) fn template_name_in_doubt(&self, name: &Name) -> bool {
        self.generated_constant_in_doubt(name) || self.reserved_doubt(name).is_some()
    }

    /// The constant `c` is declared by the file being read (whatever else declares it).
    pub(crate) fn is_own(&self, c: &Name) -> bool {
        self.own.consts.contains_key(c)
    }

    /// Whether the file or a loaded module declares `c`, as far as the file's view of the module
    /// shows it (`ImportedDecls::declaring_module_indices` filters by it; the summary of a module
    /// read from text marks every name that is not private as exported).
    pub(crate) fn is_declared(&self, c: &Name) -> bool {
        self.own.consts.contains_key(c) || !self.imported.declaring_module_indices(c).is_empty()
    }

    /// **The constant `c` is CERTAIN: Lean's environment holds it** (step S4v, seventh run;
    /// finding B1-F1 of the check of the sixth run). True only for a constant a loaded module
    /// of the TOOLCHAIN declares: the toolchain's declaration names are shipped data written
    /// from Lean's own environment. Every constant the port entered from TEXT is doubtful,
    /// Lean may hold it or not: a constant of the file being read, and a constant of the
    /// summary of a module outside the toolchain (a module whose declaration set is a lower
    /// bound, [`super::generated::GeneratedDoubt`]'s flag per module of the import index:
    /// the crate does not ship its data, `ModuleSource::is_toolchain_module`). "The import
    /// succeeded" does not
    /// make the second kind certain: Lean writes the `.olean` whenever no error was REPORTED
    /// (`Lean/Elab/Frontend.lean:385-392`), and `#guard_msgs in` swallows the refusal of a
    /// declaration (`Lean/Elab/GuardMsgs.lean:240-242`), so a module that compiles can hold,
    /// in the port's summary, a constant Lean refused (real Lean: the two modules `PlGenB`
    /// and `pl_gen_sumparent` / `pl_gen_sumredecl` of the fixtures).
    ///
    /// With no predicate set (mode G, a complete recorded environment) every constant of an
    /// imported module is certain.
    pub(crate) fn is_certain(&self, c: &Name) -> bool {
        let modules = self.imported.declaring_module_indices(c);
        match self.generated.as_ref() {
            None => !modules.is_empty(),
            Some(g) => modules
                .into_iter()
                .any(|m| !g.lower_bound.get(m as usize).copied().unwrap_or(false)),
        }
    }

    /// Step S4v, seventh run: the declaration set as the enumeration of the names LEAN's
    /// resolution can ask must read it ([`super::names::resolution_asks`]): the alias table
    /// with every target an `export` may have in Lean ([`OwnDecls::add_possible_alias`],
    /// [`ModuleDecls::add_possible_alias`]) beside the port's. `tables_as_lean` (the planted
    /// fault of the seventh run: the port's tables read as Lean's) leaves them out.
    pub(crate) fn lean_view(&self, tables_as_lean: bool) -> LeanView<'_> {
        LeanView {
            inner: self,
            tables_as_lean,
            sets: true,
        }
    }

    /// [`Self::lean_view`] without the targets that are kept as a set, for a reader that takes
    /// those as a set ([`Self::possible_alias_sets`]).
    pub(crate) fn lean_view_listed(&self, tables_as_lean: bool) -> LeanView<'_> {
        LeanView {
            sets: false,
            ..self.lean_view(tables_as_lean)
        }
    }

    /// The sets of targets the alias `alias` may have in Lean (step S4w), of the file and of
    /// the loaded modules.
    pub(crate) fn possible_alias_sets(&self, alias: &Name) -> Vec<TargetSetRef<'_>> {
        let own = self.own.possible_alias_sets.get(alias);
        let own = own.into_iter().flatten().map(|(_, t)| t.set());
        let index = self.imported.index.possible_alias_sets.get(alias);
        let imported = index
            .into_iter()
            .flatten()
            .filter(|(m, _, _)| self.imported.view(*m) != ModuleView::Hidden)
            .map(|(_, _, s)| &**s);
        own.chain(imported).collect()
    }

    /// Whether `set` is one of [`Self::possible_alias_sets`] that an `export` of the file gave.
    pub(crate) fn is_own_alias_set(&self, set: &TargetSet) -> bool {
        let own = self.own.possible_alias_sets.values().flatten();
        own.into_iter().any(|(_, t)| std::ptr::eq(t.set(), set))
    }

    /// Step S4v, seventh run: the declarations of the imported module `module` were entered
    /// from its TEXT (a module outside the toolchain: its flag in
    /// [`super::generated::GeneratedDoubt`]); a module the import index does not know counts
    /// as text (the doubtful side). `false` with no predicate set (a complete environment).
    pub(crate) fn module_is_text(&self, module: &Name) -> bool {
        let Some(g) = self.generated.as_ref() else {
            return false;
        };
        match self.imported.index.module_ids.get(module) {
            Some(m) => g.lower_bound.get(*m as usize).copied().unwrap_or(false),
            None => true,
        }
    }

    /// Whether Lean may have registered the namespace `ns` although the port's set lacks it
    /// (the question of [`Self::record_absent`] at [`AbsentSite::Namespace`], without the
    /// record).
    pub(crate) fn namespace_in_doubt(&self, ns: &Name) -> bool {
        let Some(doubt) = &self.generated else {
            return false;
        };
        let declared = |c: &Name| self.lower_bound_declarer(c);
        let is_constant = |c: &Name| self.contains(c);
        doubt
            .namespace_possibly_generated_rule(ns, &declared, &is_constant)
            .is_some()
    }

    /// Whether `name` is at or below a rewritten definition or a set name (step S4v, ninth
    /// run); `false` with no predicate set.
    pub(crate) fn is_below_set_name(&self, name: &Name) -> bool {
        self.generated
            .as_ref()
            .is_some_and(|g| g.is_below_set_name(name))
    }

    /// Whether everything below `name` is in doubt, and to the end of the file (step S4w:
    /// `env::generated`, module `cones`); [`Cone::None`] with no predicate set.
    pub(crate) fn cone(&self, name: &Name) -> Cone {
        let Some(doubt) = &self.generated else {
            return Cone::None;
        };
        let declared = |c: &Name| {
            self.own.consts.contains_key(c)
                || self
                    .imported
                    .declaring_module_indices(c)
                    .into_iter()
                    .any(|m| doubt.lower_bound.get(m as usize).copied().unwrap_or(false))
        };
        doubt.cone(name, &declared, &|c| self.contains(c))
    }

    /// Whether every name below `name` is in doubt now (`env::generated`, module `cones`), be it
    /// that no namespace is.
    pub(crate) fn every_name_below_in_doubt(&self, name: &Name) -> bool {
        self.generated.as_ref().is_some_and(|g| {
            let declared = |c: &Name| self.lower_bound_declarer(c).is_some();
            g.every_name_below_in_doubt(name, &declared, &|c| self.contains(c))
        })
    }

    /// Whether `name` is absorbed (`env::generated`, module `absorbed`): its cone lasts, or lasts
    /// until an identifier with a number is opened.
    pub(crate) fn is_absorbed(&self, name: &Name) -> bool {
        matches!(self.cone(name), Cone::Lasting | Cone::UntilNumber)
    }

    /// The modules whose private forms the resolution asks ([`Declarations::private_candidates`]
    /// is the private name of each).
    pub(crate) fn private_modules(&self) -> Vec<Name> {
        let mut out = vec![self.main_module.clone()];
        if self.is_module {
            out.extend(self.import_all.iter().cloned());
        }
        out
    }

    /// The names that are an alias in one of the four stores (the port's and the possible
    /// ones, of the file and of the import index, whose hidden modules
    /// [`Declarations::aliases`] leaves out).
    pub(crate) fn alias_keys(&self) -> impl Iterator<Item = &Name> {
        let index = &self.imported.index;
        self.own
            .aliases
            .keys()
            .chain(self.own.possible_aliases.keys())
            .chain(index.aliases.keys())
            .chain(index.possible_aliases.keys())
            .chain(self.own.possible_alias_sets.keys())
            .chain(index.possible_alias_sets.keys())
    }

    /// The targets the alias `alias` may have in Lean besides the port's.
    fn possible_alias_targets(&self, alias: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = self
            .own
            .possible_aliases
            .get(alias)
            .cloned()
            .unwrap_or_default();
        push_new(&mut out, self.imported.possible_aliases(alias));
        out
    }

    /// **A second declaration of a name of the file** (step S4v, sixth run, point 3): the
    /// declaration `name` meets the constant `held` (the name itself or its other form, public
    /// against private) that the FILE declared and no imported module declares. Lean refuses
    /// one of the two (`checkNotAlreadyDeclared`, `Lean/Elab/DeclModifiers.lean:29-55`), but
    /// the port's set holds the first whether Lean accepted or refused it, so which of them
    /// Lean holds is not shown by the text: recorded as the named gap
    /// ([`DoubtRule::Redeclared`]), whatever the predicate of generated names says.
    pub(crate) fn record_redeclared(&self, name: &Name, held: &Name, site: AbsentSite) {
        let Some(doubt) = &self.generated else {
            return;
        };
        // Seventh run (finding B1-F1): the constant met is the file's own or one of the
        // summary of a module read from its text; the generator names which.
        let whose = self
            .lower_bound_declarer(held)
            .unwrap_or_else(|| "the file".to_string());
        doubt.record(DoubtHit {
            name: name.clone(),
            namespace: false,
            generator: format!(
                "the earlier declaration `{held}` of {whose}: Lean refused one of the two declarations of the name (`checkNotAlreadyDeclared`) and the text does not show which"
            ),
            site,
            rule: DoubtRule::Redeclared,
        });
    }

    /// Whether Lean's resolution may stop at `name` although the port's set lacks it (step
    /// S4v, sixth run): Lean may hold a generated constant of that name (rules (a) to (d) and
    /// (f) of [`super::generated`]) or the name may be reserved (rule (e);
    /// `containsDeclOrReserved`, `Lean/ResolveName.lean:118-120`). For a name without macro
    /// scopes this is the question of [`Self::record_absent`] at a resolution site, without the
    /// record.
    ///
    /// **A name with macro scopes: "no" here, although Lean may hold it** (step S4w, package 10;
    /// entry S4w-60). The readers of the possible open declarations and aliases leave the names
    /// with scopes that no table holds out before they ask, in the sets and in the narrowed walks;
    /// the lists ask here and have to say the same. What rests on this "no", all in
    /// `env::context`: the targets of an `open N (x)` and of an `export N (x)`
    /// (`Tables::each_id_target` in `open`, `Build::possible` in `targets`) and the other
    /// candidates for a structure's parent (`other_parent_candidate` in `structs`). The question of
    /// a `mutual` block (`mutual`) asks here too and records the name with
    /// [`Self::record_absent`] at once. What makes a gap does not ask here:
    /// [`Self::record_absent`] and [`Self::generated_constant_in_doubt`] have rule R-10
    /// (`env::generated::scoped`).
    pub(crate) fn resolution_in_doubt(&self, name: &Name) -> bool {
        !name.has_macro_scopes()
            && (self.generated_constant_in_doubt(name) || self.reserved_doubt(name).is_some())
    }

    /// **The other form of a declaration name** (third run of step S4v, third instance).
    /// `checkNotAlreadyDeclared declName` (`Lean/Elab/DeclModifiers.lean:29-55`) does not ask
    /// the name alone: "a private declaration cannot shadow a non-private one and vice-versa".
    /// For a public `declName` it refuses when `mkPrivateName env declName` is reserved
    /// (`:44-45`) or a constant (`:47-49`, "a private declaration … has already been
    /// declared"); for a private one when its user name is a constant (`:50-55`, "a
    /// non-private declaration … has already been declared"). The names Lean generates below
    /// a private constant of the file are private names (`_private.<module>.0.S.casesOn`,
    /// `_private.<module>.0.f.match_1`), so a public `S.casesOn` is refused through that form.
    /// At the declaration-name sites ([`AbsentSite::DeclName`], [`AbsentSite::ParserDef`],
    /// [`AbsentSite::KindName`], [`AbsentSite::AliasName`], [`AbsentSite::Declaration`]: where
    /// Lean runs `checkNotAlreadyDeclared`, the kind-name loop through the definition it then
    /// makes) the port therefore asks the other form as well:
    /// the constant itself, rules (a) to (d) and (f), and rule (e). A hit is the named gap
    /// ([`DoubtRule::PrivateForm`]); Lean's refusal with its message is ported for parser
    /// definitions only (`command::pdef::decl`, before this question). Name resolution is
    /// not concerned: `resolveGlobalName` asks the private candidates itself
    /// (`FileDecls::private_candidates`). Real Lean: `pl_gen_privconst` (`private def foo`,
    /// then `syntax (name := foo)`), `pl_gen_privgen` (`PS.casesOn` below a private
    /// structure), `pl_gen_privmatch` (`g.match_1` below a private definition),
    /// `pl_gen_privrev` (`local syntax (name := pubc)` after `def pubc`); a free name
    /// registers in each.
    fn other_form_doubt(
        &self,
        name: &Name,
        site: AbsentSite,
        doubt: &super::generated::GeneratedDoubt,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Option<(String, DoubtRule)> {
        if !matches!(
            site,
            AbsentSite::DeclName
                | AbsentSite::ParserDef
                | AbsentSite::KindName
                | AbsentSite::AliasName
                | AbsentSite::Declaration
        ) || name.extract_macro_scopes().name.is_anonymous()
        {
            return None;
        }
        // Step S4w, package 10 (rule R-10): a name with macro scopes has the two forms as well,
        // each with the same scopes (`mkPrivateName` and `privateToUserName` change the front of
        // the name, the scopes are its end).
        #[cfg(feature = "instrument-faults")]
        if name.has_macro_scopes() && doubt.scoped_twin_not_asked() {
            return None;
        }
        let user = crate::command::names::private_to_user_name(name);
        if user != *name {
            // A private name: its user name as a constant (the generated names below a
            // constant of that user name are rule (a)'s second form already).
            return self.contains(&user).then(|| {
                (
                    format!(
                        "the non-private declaration `{user}` (`checkNotAlreadyDeclared` refuses the private name)"
                    ),
                    DoubtRule::PrivateForm,
                )
            });
        }
        let private = mk_private_name(&self.main_module, name);
        if self.contains(&private) {
            return Some((
                format!(
                    "the private declaration `{name}` of the file (`checkNotAlreadyDeclared` refuses the public name)"
                ),
                DoubtRule::PrivateForm,
            ));
        }
        doubt
            .possibly_generated_rule_in(&private, declared, is_constant)
            .or_else(|| self.reserved_doubt(&private))
            .map(|(generator, _)| {
                (
                    format!("{generator}, asked for the private form of `{name}`"),
                    DoubtRule::PrivateForm,
                )
            })
    }

    /// **The companions of a definition** (step S4w, part B, entry S4w-101): where one of
    /// `f.eq_unfold`, `f.eq_def`, `f.eq_1` is a constant, Lean refuses the definition `f`
    /// ("failed to declare `f` because `f.eq_1` has already been declared":
    /// `ensureEqnReservedNamesAvailable`, `Lean/Meta/Eqns.lean:89-92`). The hit is the named gap
    /// [`DoubtRule::EqnCompanion`]. A definition that recurs (`recurs`) is refused as well where
    /// `f.induct` or `f.mutual_induct` is one (`ensureFunIndReservedNamesAvailable`,
    /// `Lean/Elab/PreDefinition/Main.lean:152-155`).
    ///
    /// Lean asks it where it adds a definition: `addPreDefinitions`
    /// (`Lean/Elab/PreDefinition/Main.lean:306`) for each that does not recur, `registerEqnsInfo`
    /// of the three recursions for the others (`Structural/Eqns.lean:159`, `WF/Eqns.lean:35`,
    /// `PartialFixpoint/Eqns.lean:76`): `def`, `abbrev`, `instance`, `opaque`, `theorem`,
    /// `initialize`, a function of a `where` or a `let rec` (the definition around it is then not added
    /// either), and the definition a `syntax`, a
    /// `macro` or a `declare_syntax_cat` writes. It does not ask at an axiom, an inductive type or
    /// a structure, nor does Batteries' `alias`, which adds its constant itself. So the question
    /// belongs to the sites of a definition ([`is_definition_site`]) and to the definitions the
    /// tracker enters ([`Self::record_companion`]), not to [`AbsentSite::AliasName`] nor to
    /// every [`AbsentSite::Declaration`].
    ///
    /// The name is asked in the definition's own form, as Lean asks it: a private `f.eq_1` does
    /// not stop a public `f`. WIDER than Lean where the constant stands all the same: a theorem
    /// alone in its command, whose name is declared before its body unless `Elab.async` is off or
    /// its type has a hole (`Lean/Elab/MutualDef.lean:1240`); a definition that recurs and has an
    /// equation's name below it, which is added again with `sorry` (`PreDefinition/Main.lean:349`),
    /// or, if it is `partial` or `unsafe`, is not asked. And where `recurs` is only possible: every
    /// element of a `mutual` block, every function of a `let rec`, a definition whose text has the
    /// last component of its name again.
    fn companion_doubt(&self, name: &Name, recurs: bool) -> Option<(String, DoubtRule)> {
        const EQUATIONS: &str = "ensureEqnReservedNamesAvailable";
        const INDUCTION: &str = "ensureFunIndReservedNamesAvailable";
        let (held, asked) = [
            ("eq_unfold", EQUATIONS),
            ("eq_def", EQUATIONS),
            ("eq_1", EQUATIONS),
            ("induct", INDUCTION),
            ("mutual_induct", INDUCTION),
        ]
        .into_iter()
        .filter(|(_, asked)| recurs || *asked == EQUATIONS)
        .map(|(s, asked)| (Name::mk_str(name, s), asked))
        .find(|(n, _)| self.contains(n))?;
        Some((
            format!("the declaration `{held}` (`{asked}` refuses the definition above it)"),
            DoubtRule::EqnCompanion,
        ))
    }

    /// Rule (e) (step S4v, finding A-F1): `isReservedName env name`
    /// (`Lean/ResolveName.lean:69-70`), which `checkNotAlreadyDeclared`
    /// (`Lean/Elab/DeclModifiers.lean:44-46`) and `containsDeclOrReserved` (`:118-121`, name
    /// resolution) ask, holds only for a name whose last component is a candidate of a
    /// registered predicate ([`is_reserved_name_candidate`]) and whose prefix `p` (or
    /// `privateToUserName p`) is a constant: every predicate of the pinned toolchain reads the
    /// prefix's own declaration (a safe definition, a matcher, a constructor, an inductive, its
    /// equation information, a `method_specs` instance; `congr_simp` / `hcongr_<n>` only that
    /// it exists). The port does not hold the kinds of the toolchain's constants: where the
    /// prefix is a constant, the answer is the doubt (a named gap, never "free").
    fn reserved_doubt(&self, name: &Name) -> Option<(String, DoubtRule)> {
        if !is_reserved_name_candidate(name) {
            return None;
        }
        let p = name.get_prefix();
        let user = crate::command::names::private_to_user_name(&p);
        let Some(base) = [&p, &user].into_iter().find(|c| self.contains(c)) else {
            // Eighth run (finding A-N2 of the check of the seventh): the rules compose. A prefix
            // Lean may have GENERATED is a constant for `isReservedName` like a written one (real
            // Lean: `pl_gen_reservedbelow`, `foo_ext_iff.congr_simp` below the `foo_ext_iff` of
            // `@[ext]`), and a prefix that is itself a reserved shape of a constant is one once
            // some proof realized it, which no text shows (`pl_gen_reservedreal`, where Lean refuses
            // the name with `Elab.async false` and registers it with `true`; the twin
            // `pl_gen_reservedtwice` registers in Lean and is a named gap here).
            #[cfg(feature = "instrument-faults")]
            if self
                .generated
                .as_ref()
                .is_some_and(|g| g.fault_reserved_below_generated_free)
            {
                return None;
            }
            let below = self.generated_constant_in_doubt(&p)
                || self.generated_constant_in_doubt(&user)
                || self.reserved_doubt(&p).is_some();
            return below.then(|| {
                (
                    format!(
                        "the reserved name `{name}` of `{p}`, which Lean may have generated or realized (`isReservedName`)"
                    ),
                    DoubtRule::Reserved,
                )
            });
        };
        Some((
            format!(
                "the reserved name `{name}` of `{base}` (`isReservedName`, a predicate of `registerReservedNamePredicate` the port cannot evaluate)"
            ),
            DoubtRule::Reserved,
        ))
    }

    /// The record of the shipped structure table for `c` when an imported toolchain module
    /// declares the constant (third run of step S4v, items 2 and 3): what
    /// `getStructureInfo? env c` answers for a toolchain structure the file sees
    /// (`Lean/Structure.lean:134-137`). `None` for a constant of the file or of a module
    /// outside the toolchain (their records are the tracker's and the summaries'), and for a
    /// name no imported toolchain module declares.
    pub(crate) fn toolchain_structure(
        &self,
        c: &Name,
    ) -> Option<&'static super::structures::StructureRecord> {
        if self.own.consts.contains_key(c) {
            return None;
        }
        let flags = self.generated.as_ref().map(|g| g.lower_bound.clone());
        let toolchain = self
            .imported
            .declaring_module_indices(c)
            .into_iter()
            .any(|m| {
                !flags
                    .as_ref()
                    .and_then(|f| f.get(m as usize).copied())
                    .unwrap_or(false)
            });
        if !toolchain {
            return None;
        }
        super::structures::toolchain_structures().get(c)
    }

    /// Rule (g) (step S4v, finding A-F3): `checkIfShadowingStructureField`
    /// (`Lean/Elab/DeclModifiers.lean:256-264`, called by `mkDeclName`) refuses `C.s` exactly
    /// when `isStructure env C` and `s` is one of `getStructureFieldsFlattened env C`, the
    /// inherited fields included, which are no constants. For a constant `C` of the file or of
    /// a module outside the toolchain rule (a)'s extending set answers. For a toolchain
    /// constant the answer is Lean's own, read from the shipped table of the toolchain's
    /// structures ([`super::structures`], third run of the step, item 3: the structure flag and
    /// the flattened fields, regenerated from real Lean): `C.s` is in doubt exactly when `C` is
    /// a structure of the table that an imported toolchain module declares and `s` is one of
    /// its flattened fields (Lean refuses the declaration name there; the port names the gap
    /// and registers nothing); below every other toolchain constant, an inductive type that is
    /// no structure included, the name is not a field. Only for a declaration name (the sites
    /// [`AbsentSite::DeclName`], [`AbsentSite::ParserDef`], [`AbsentSite::KindName`],
    /// [`AbsentSite::AliasName`], [`AbsentSite::Declaration`]): a field
    /// is no constant, so name resolution never meets it.
    fn inherited_field_doubt(&self, name: &Name, site: AbsentSite) -> Option<(String, DoubtRule)> {
        if !matches!(
            site,
            AbsentSite::DeclName
                | AbsentSite::ParserDef
                | AbsentSite::KindName
                | AbsentSite::AliasName
                | AbsentSite::Declaration
        ) {
            return None;
        }
        let user = crate::command::names::private_to_user_name(name);
        let NameView::Str(c, s) = user.view() else {
            return None;
        };
        let c = c.clone();
        if c.is_anonymous() || self.own.consts.contains_key(&c) {
            return None;
        }
        if !self
            .toolchain_structure(&c)
            .is_some_and(|r| r.flattened.iter().any(|f| f == s))
        {
            return None;
        }
        Some((
            format!(
                "the field `{s}` of the toolchain's structure `{c}`, its own or inherited (`checkIfShadowingStructureField`: Lean refuses the declaration name; `getStructureFieldsFlattened` from the shipped structure table)"
            ),
            DoubtRule::InheritedField,
        ))
    }

    /// Where `name` is declared (step S4l, entry 2): `None` for the file's own declaration,
    /// `Some(m)` for every imported module that declares it and is seen.
    pub fn declaring_modules(&self, name: &Name) -> Vec<Option<Name>> {
        let mut out: Vec<Option<Name>> = Vec::new();
        if self.own.consts.contains_key(name) {
            out.push(None);
        }
        out.extend(self.imported.declaring_modules(name).into_iter().map(Some));
        out
    }
}

impl Declarations for FileDecls {
    fn contains(&self, name: &Name) -> bool {
        self.own.consts.contains_key(name) || self.imported.contains(name)
    }

    fn note_absent(&self, name: &Name, site: AbsentSite) {
        self.record_absent(name, site);
    }

    fn contains_imported(&self, name: &Name) -> bool {
        self.is_certain(name)
    }

    fn note_redeclared(&self, name: &Name, held: &Name, site: AbsentSite) {
        self.record_redeclared(name, held, site);
    }

    fn is_lower_bound(&self) -> bool {
        self.generated.is_some()
    }

    /// `containsDeclOrReserved` without the reserved-name predicates (module documentation).
    fn contains_decl(&self, name: &Name) -> bool {
        self.contains(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        match self.own.consts.get(name) {
            Some(p) => *p,
            None => self.imported.is_protected(name),
        }
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        let mut out: Vec<Name> = self.own.aliases.get(alias).cloned().unwrap_or_default();
        for t in self.imported.aliases(alias) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        if skip_protected {
            out.retain(|t| !self.is_protected(t));
        }
        out
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        let mut out = self.imported.rev_aliases(target);
        for (alias, targets) in self.own.aliases.iter() {
            if targets.contains(target) && !out.contains(alias) {
                out.push(alias.clone());
            }
        }
        out.sort_by_key(|a| a.to_string());
        out
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.private_modules()
            .iter()
            .map(|m| mk_private_name(m, name))
            .collect()
    }
}

/// The names of `more` that `held` lacks, each once, in their order. (An alias can have some
/// thousand targets: they are not compared one with the other.)
fn new_among(held: &[Name], more: Vec<Name>) -> Vec<Name> {
    /// Up to here a comparison of all is cheaper than a table.
    const FEW: usize = 16;
    if held.len() <= FEW && more.len() <= FEW {
        let mut new: Vec<Name> = Vec::new();
        for t in more {
            if !held.contains(&t) && !new.contains(&t) {
                new.push(t);
            }
        }
        return new;
    }
    let mut seen: HashSet<Name> = held.iter().cloned().collect();
    more.into_iter()
        .filter(|t| seen.insert(t.clone()))
        .collect()
}

/// Adds [`new_among`] to `out`.
fn push_new(out: &mut Vec<Name>, more: Vec<Name>) {
    let new = new_among(out, more);
    out.extend(new);
}

/// [`FileDecls::lean_view`]: the declaration set with the alias table widened to every target
/// Lean may hold. Only [`Declarations::aliases`] differs from the set itself.
pub(crate) struct LeanView<'a> {
    inner: &'a FileDecls,
    tables_as_lean: bool,
    /// The targets that are kept as a set are handed over too.
    sets: bool,
}

/// Targets that are kept as a set, and how many listed ones of the same alias come before them.
type PlacedTargets = (usize, Arc<dyn AliasTargets>);

/// The possible alias targets of a module summary: the listed `(alias, target)` pairs, and the
/// aliases with a set.
pub(crate) type SummaryAliases = (Vec<(Name, Name)>, Vec<(Name, TargetSet)>);

/// A set of alias targets of a [`FileDecls`].
pub(crate) type TargetSetRef<'a> = &'a TargetSet;

impl Declarations for LeanView<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.inner.contains(name)
    }

    fn contains_decl(&self, name: &Name) -> bool {
        self.inner.contains_decl(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.inner.is_protected(name)
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        if self.sets && !self.tables_as_lean && !self.inner.possible_alias_sets(alias).is_empty() {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            let _ = self.each_alias(alias, &mut |t| {
                if seen.insert(t.clone()) && !(skip_protected && self.is_protected(&t)) {
                    out.push(t);
                }
                ControlFlow::Continue(())
            });
            return out;
        }
        let mut out = self.inner.aliases(alias, skip_protected);
        if !self.tables_as_lean {
            push_new(&mut out, self.inner.possible_alias_targets(alias));
        }
        out
    }

    fn each_alias(
        &self,
        alias: &Name,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let sets = self.sets && !self.inner.possible_alias_sets(alias).is_empty();
        if self.tables_as_lean || !sets {
            return self.aliases(alias, false).into_iter().try_for_each(visit);
        }
        self.inner
            .aliases(alias, false)
            .into_iter()
            .try_for_each(&mut *visit)?;
        let own = &self.inner.own;
        let list = own.possible_aliases.get(alias);
        let list = list.map(Vec::as_slice).unwrap_or_default();
        let sets = own.possible_alias_sets.get(alias);
        let mut sets = sets.into_iter().flatten().peekable();
        for at in 0..=list.len() {
            while let Some((_, targets)) = sets.next_if(|(before, _)| *before <= at) {
                targets.each(visit)?;
            }
            if let Some(target) = list.get(at) {
                visit(target.clone())?;
            }
        }
        self.inner.imported.each_possible_alias(alias, visit)
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.inner.private_candidates(name)
    }

    fn is_lower_bound(&self) -> bool {
        self.inner.is_lower_bound()
    }

    fn contains_imported(&self, name: &Name) -> bool {
        self.inner.contains_imported(name)
    }
}

/// Whether the last component of `name` is a candidate of one of the reserved-name predicates
/// the pinned toolchain registers (`registerReservedNamePredicate`, the `isCandidate` part):
/// `eq_<n>`, `eq_def`, `eq_unfold` (`Meta/Eqns.lean`, `isEqnLikeSuffix`); `eq_<n>`, `splitter`
/// and `congr_eq_<n>` (`Meta/Match/MatchEqs.lean`); `induct`, `induct_unfolding`,
/// `mutual_induct`, `mutual_induct_unfolding`, `fun_cases`, `fun_cases_unfolding`
/// (`Meta/Tactic/FunInd.lean`); `hinj` (`Meta/Injective.lean`, `Meta/CtorIdxHInj.lean`);
/// `congr_simp`, `hcongr_<n>` (`Meta/CongrTheorems.lean`); a suffix ending in `_spec` or
/// containing `_spec_` (`Meta/MethodSpecs.lean`, `isSpecThmLikeSuffixCandidate`);
/// `enumToBitVec`, `eq_iff_enumToBitVec_eq`, `enumToBitVec_le`, `eq_cond_enumToBitVec`
/// (`Meta/Tactic/BVDecide/Normalize/Enums.lean`); step S4v (the inventory of
/// [`super::generated`]): `fixpoint_induct`, `coinduct`, `strong_coinduct`, `strong_induct`,
/// `strong_mutual_induct`, `mutual_fixpoint_induct` (`Elab/PreDefinition/PartialFixpoint/
/// Induction.lean:411`), `partial_correctness`, `mutual_partial_correctness` (`:535`) and
/// `else_eq` (`Meta/Constructions/SparseCasesOnEq.lean:92`), which the list missed. `<n>` is a
/// natural number as [`string_is_nat`] reads it (`String.isNat`: digit separators `_` allowed
/// between digits, so `eq_1_0` and `hcongr_1_0` are reserved; step S4v, fifth run, finding A3).
pub fn is_reserved_name_candidate(name: &Name) -> bool {
    is_reserved_name_candidate_with(name, string_is_nat)
}

/// The planted fault `FrontendFault::NumberSeparatorsUnchecked` (step S4v, fifth run): `name`
/// is a reserved shape only because [`string_is_nat`] admits digit separators (the test of
/// ASCII digits alone, the port before the fifth run, calls it free).
#[cfg(feature = "instrument-faults")]
pub(crate) fn reserved_only_by_separators(name: &Name) -> bool {
    is_reserved_name_candidate(name)
        && !is_reserved_name_candidate_with(name, |s| {
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
        })
}

/// `String.isNat` of the pinned toolchain (`Init/Data/String/Search.lean:280`, `s.toSlice.isNat`;
/// the definition is `String.Slice.isNat`, `Init/Data/String/Slice/Numeric.lean:45-60`): a
/// non-empty run of digits (`Char.isDigit`, `'0'` to `'9'`, `Init/Data/Char/Basic.lean:129-130`)
/// in which a `_` may stand only right after a digit and must be followed by one (no leading,
/// trailing or doubled separator). The one test of the crate for a number in a generated or
/// reserved name that Lean reads with `isNat` (`Lean/Meta/Eqns.lean:58-59`,
/// `Lean/Meta/CongrTheorems.lean:396-397`, `Lean/Meta/Match/Basic.lean:316-317`,
/// `Lean/Meta/MethodSpecs.lean:134-135`).
///
/// ```
/// use oxilean_syntax::env::decls::string_is_nat;
/// assert!(string_is_nat("12") && string_is_nat("1_0") && string_is_nat("1_000_0"));
/// for s in ["", "_1", "1_", "1__0", "x", "0xff", "１"] {
///     assert!(!string_is_nat(s), "{s}");
/// }
/// ```
pub fn string_is_nat(s: &str) -> bool {
    let mut last_was_digit = false;
    for c in s.chars() {
        if c == '_' {
            if !last_was_digit {
                return false;
            }
            last_was_digit = false;
        } else if c.is_ascii_digit() {
            last_was_digit = true;
        } else {
            return false;
        }
    }
    last_was_digit
}

fn is_reserved_name_candidate_with(name: &Name, is_nat: fn(&str) -> bool) -> bool {
    let NameView::Str(_, s) = name.view() else {
        return false;
    };
    let numbered = |prefix: &str| s.strip_prefix(prefix).is_some_and(is_nat);
    matches!(
        s,
        "eq_def"
            | "eq_unfold"
            | "splitter"
            | "induct"
            | "induct_unfolding"
            | "mutual_induct"
            | "mutual_induct_unfolding"
            | "fun_cases"
            | "fun_cases_unfolding"
            | "hinj"
            | "congr_simp"
            | "enumToBitVec"
            | "eq_iff_enumToBitVec_eq"
            | "enumToBitVec_le"
            | "eq_cond_enumToBitVec"
            | "fixpoint_induct"
            | "coinduct"
            | "strong_coinduct"
            | "strong_induct"
            | "strong_mutual_induct"
            | "mutual_fixpoint_induct"
            | "partial_correctness"
            | "mutual_partial_correctness"
            | "else_eq"
    ) || numbered("eq_")
        || numbered("hcongr_")
        || numbered("congr_eq_")
        || s.ends_with("_spec")
        || s.contains("_spec_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name {
        Name::dotted(s)
    }

    #[test]
    fn visibility_follows_the_module_view() {
        let mut index = ModuleDecls::new();
        let a = index.intern(&n("M.A"));
        let b = index.intern(&n("M.B"));
        index.add_const(
            a,
            n("x"),
            DeclFlags {
                protected: true,
                exported: true,
            },
        );
        index.add_const(
            a,
            n("_private.M.A.0.y"),
            DeclFlags {
                protected: false,
                exported: false,
            },
        );
        index.add_const(b, n("z"), DeclFlags::default());
        index.add_alias(a, n("w"), n("x"));
        index.add_alias(b, n("w"), n("z"));
        let index = Arc::new(index);
        let only_a = ImportedDecls::new(index.clone(), &|m| {
            if *m == n("M.A") {
                ModuleView::Exported
            } else {
                ModuleView::Hidden
            }
        });
        assert!(only_a.contains(&n("x")) && only_a.is_protected(&n("x")));
        assert!(!only_a.contains(&n("_private.M.A.0.y")));
        assert!(!only_a.contains(&n("z")));
        assert_eq!(only_a.aliases(&n("w")), vec![n("x")]);
        let all = ImportedDecls::new(index, &|_| ModuleView::All);
        assert!(all.contains(&n("_private.M.A.0.y")) && all.contains(&n("z")));
        // Newest first.
        assert_eq!(all.aliases(&n("w")), vec![n("z"), n("x")]);
    }

    #[test]
    fn own_declarations_join_the_imported_ones() {
        let mut f = FileDecls {
            main_module: n("F"),
            ..FileDecls::default()
        };
        assert!(!f.contains(&n("a.b")));
        f.own.add_const(n("a.b"), true);
        assert!(f.contains(&n("a.b")) && f.is_protected(&n("a.b")));
        f.own.add_alias(n("c"), n("a.b"));
        assert_eq!(f.aliases(&n("c"), false), vec![n("a.b")]);
        assert!(f.aliases(&n("c"), true).is_empty());
        assert_eq!(
            f.private_candidates(&n("q")),
            vec![mk_private_name(&n("F"), &n("q"))]
        );
    }

    /// Step S4v: rules (e), (f) and (g) below the toolchain's constants (module 0 is a
    /// toolchain module: not a lower bound).
    #[test]
    fn rules_below_toolchain_constants() {
        let mut index = ModuleDecls::new();
        let m = index.intern(&n("Init.Core"));
        for c in [
            "Nat.pred",
            "Monad",
            "Monad.rec",
            "List",
            "List.rec",
            "Rat.ext",
            "Nat",
            "Nat.rec",
            "Prod.fst",
        ] {
            index.add_const(m, n(c), DeclFlags::default());
        }
        let imported = ImportedDecls::new(Arc::new(index), &|_| ModuleView::All);
        let file = |doubt: crate::env::generated::GeneratedDoubt| FileDecls {
            imported: imported.clone(),
            main_module: n("F"),
            generated: Some(doubt),
            ..FileDecls::default()
        };
        let doubt =
            crate::env::generated::GeneratedDoubt::new(vec![false], Some(Default::default()));
        let f = file(doubt.clone());
        let hits = |name: &str, site: AbsentSite| {
            f.record_absent(&n(name), site);
            doubt.take_hits()
        };
        // (e): a reserved candidate below a constant; not below a non-constant.
        let h = hits("Nat.pred.eq_def", AbsentSite::DeclName);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].rule, DoubtRule::Reserved);
        assert!(hits("Nat.pred.freeName", AbsentSite::DeclName).is_empty());
        assert!(hits("Nat.nothing.eq_1", AbsentSite::DeclName).is_empty());
        // (g): a flattened field of a toolchain structure, at a declaration site only; no
        // other name below the structure, and none below an inductive type that is no
        // structure (the shipped structure table).
        let h = hits("Monad.pure", AbsentSite::DeclName);
        assert_eq!(h[0].rule, DoubtRule::InheritedField);
        assert!(hits("Monad.pure", AbsentSite::ParserName).is_empty());
        assert!(hits("Monad.free_name", AbsentSite::DeclName).is_empty());
        assert!(hits("List.free_name", AbsentSite::KindName).is_empty());
        assert!(hits("Nat.pred.Free", AbsentSite::DeclName).is_empty());
        // (f): only after the attribute was recorded.
        assert!(hits("Rat.ext_iff", AbsentSite::DeclName).is_empty());
        let mut touched = doubt.clone();
        touched.note_touched(&n("Rat.ext"), "`attribute [ext]`");
        let g = file(touched.clone());
        g.record_absent(&n("Rat.ext_iff"), AbsentSite::DeclName);
        let h = touched.take_hits();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].rule, DoubtRule::Touched);
        // (f) with an import outside the toolchain that records no touched constants: every
        // constant counts as touched, a name that is no constant does not.
        let wide =
            crate::env::generated::GeneratedDoubt::new(vec![false, true], Some(Default::default()))
                .with_imported_rewritten(Some(Default::default()))
                .with_imported_variable_let_recs(Some(Default::default()));
        let mut index2 = ModuleDecls::new();
        let t = index2.intern(&n("Init.Core"));
        index2.intern(&n("Lib.M"));
        index2.add_const(t, n("Rat.ext"), DeclFlags::default());
        let w = FileDecls {
            imported: ImportedDecls::new(Arc::new(index2), &|_| ModuleView::All),
            main_module: n("F"),
            generated: Some(wide.clone()),
            ..FileDecls::default()
        };
        w.record_absent(&n("Rat.ext_iff"), AbsentSite::DeclName);
        assert_eq!(wide.take_hits()[0].rule, DoubtRule::Touched);
        w.record_absent(&n("Nope.x_iff"), AbsentSite::DeclName);
        assert!(wide.take_hits().is_empty());
        // Without the predicate (mode G), nothing is recorded.
        let complete = FileDecls {
            imported: imported.clone(),
            ..FileDecls::default()
        };
        complete.record_absent(&n("Nat.pred.eq_def"), AbsentSite::DeclName);
        assert!(!complete.is_lower_bound());
    }

    /// Third run of step S4v, third instance: `checkNotAlreadyDeclared` asks the other form
    /// of a declaration name (the private form of a public name, the user name of a private
    /// one), at the declaration-name sites only.
    #[test]
    fn the_other_form_of_a_declaration_name_is_asked() {
        use crate::env::generated::DeclKind;
        let main = n("F");
        let private = |s: &str| mk_private_name(&main, &n(s));
        let mut doubt =
            crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
        let mut own = OwnDecls::default();
        for (c, kind) in [
            (private("foo"), DeclKind::Definition),
            (private("T"), DeclKind::Inductive),
            (n("pubc"), DeclKind::Definition),
        ] {
            own.add_const(c.clone(), false);
            doubt.note_declarer(&c, "a command");
            doubt.note_kind(&c, kind);
        }
        let f = FileDecls {
            own,
            main_module: main.clone(),
            generated: Some(doubt.clone()),
            ..FileDecls::default()
        };
        let rules = |name: &Name, site: AbsentSite| -> Vec<DoubtRule> {
            f.record_absent(name, site);
            doubt.take_hits().into_iter().map(|h| h.rule).collect()
        };
        let sites = [
            AbsentSite::DeclName,
            AbsentSite::ParserDef,
            AbsentSite::KindName,
            AbsentSite::AliasName,
            AbsentSite::Declaration,
        ];
        for site in sites {
            // The private constant itself, a name a generator makes below it, a reserved
            // name of it: the public name is refused through its private form.
            for refused in ["foo", "foo.match_1", "foo.eq_def", "T.casesOn"] {
                assert_eq!(
                    rules(&n(refused), site),
                    vec![DoubtRule::PrivateForm],
                    "{refused}"
                );
            }
            // A free name below a private constant, and a name without any counterpart.
            for free in ["foo.free_name", "T.free_name", "bar"] {
                assert!(rules(&n(free), site).is_empty(), "{free}");
            }
            // A private name whose user name is a constant; a free private name.
            assert_eq!(rules(&private("pubc"), site), vec![DoubtRule::PrivateForm]);
            assert!(rules(&private("pubcFree"), site).is_empty());
        }
        // Not at a resolution site: `resolveGlobalName` asks its private candidates itself.
        for site in [AbsentSite::ParserName, AbsentSite::OpenId] {
            assert!(rules(&n("foo"), site).is_empty());
            assert!(rules(&n("T.casesOn"), site).is_empty());
        }
    }

    /// Entry S4w-101 (step S4w, part B): the companions of a definition are asked where Lean adds
    /// a definition, in the form of its name, and nowhere else.
    #[test]
    fn the_companions_of_a_definition() {
        let main = n("F");
        let private = |s: &str| mk_private_name(&main, &n(s));
        let doubt = crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
        let mut own = OwnDecls::default();
        for c in ["a.eq_1", "b.eq_def", "c.eq_unfold", "d.eq_2", "g.induct"].map(n) {
            own.add_const(c, false);
        }
        own.add_const(private("e.eq_1"), false);
        let f = FileDecls {
            own,
            main_module: main.clone(),
            generated: Some(doubt.clone()),
            ..FileDecls::default()
        };
        let hits = || -> Vec<DoubtRule> { doubt.take_hits().into_iter().map(|h| h.rule).collect() };
        for (name, refused) in [
            (n("a"), true),
            (n("b"), true),
            (n("c"), true),
            (private("e"), true),
            (n("d"), false),
            (n("e"), false),
            (n("g"), false),
            (private("a"), false),
        ] {
            let expected = vec![DoubtRule::EqnCompanion; usize::from(refused)];
            for site in [
                AbsentSite::DeclName,
                AbsentSite::ParserDef,
                AbsentSite::KindName,
            ] {
                f.record_absent(&name, site);
                assert_eq!(hits(), expected, "{name} at {site:?}");
            }
            f.record_companion(&name, false);
            assert_eq!(hits(), expected, "{name}");
            f.record_companion(&name, true);
            let recursion = usize::from(refused || name == n("g"));
            assert_eq!(hits().len(), recursion, "{name}, a recursion");
            for site in [
                AbsentSite::AliasName,
                AbsentSite::Declaration,
                AbsentSite::ParserName,
            ] {
                f.record_absent(&name, site);
                assert!(hits().is_empty(), "{name} at {site:?}");
            }
        }
    }

    /// Finding B-F9 (step S4v): a hit of rule (a) below a constant of the file names the
    /// command that declared it; a hit of rule (c) names the component and the name above it.
    #[test]
    fn hits_name_the_command() {
        let mut doubt =
            crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
        doubt.note_declarer(&n("S"), "Lean.Parser.Command.structure");
        let mut own = OwnDecls::default();
        own.add_const(n("S"), false);
        let f = FileDecls {
            own,
            main_module: n("F"),
            generated: Some(doubt.clone()),
            ..FileDecls::default()
        };
        f.record_absent(&n("S.casesOn"), AbsentSite::DeclName);
        let h = doubt.take_hits();
        assert_eq!(h.len(), 1);
        assert_eq!(
            h[0].generator,
            "a declaration under `S` of the file (`Lean.Parser.Command.structure`)"
        );
        f.record_absent(&n("T._aux_1.x"), AbsentSite::DeclName);
        let h = doubt.take_hits();
        assert_eq!(h.len(), 1);
        assert_eq!(
            h[0].generator,
            "an auxiliary declaration `_aux_1` below `T` (`mkAuxDeclName`)"
        );
    }

    /// Third run of step S4v, item 1: rule (a) asks the list of the constant's kind; a
    /// constant without a kind (a member, a constant of another command) keeps the wide rule;
    /// rule (f)'s pass never asks the list.
    #[test]
    fn kinds_have_their_lists() {
        use crate::env::generated::DeclKind;
        let mut doubt =
            crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
        let mut own = OwnDecls::default();
        for (c, kind) in [
            ("d", Some(DeclKind::Definition)),
            ("t", Some(DeclKind::Theorem)),
            ("i", Some(DeclKind::Instance)),
            ("T", Some(DeclKind::Inductive)),
            ("T.c", None),
            ("k", None),
        ] {
            own.add_const(n(c), false);
            doubt.note_declarer(&n(c), "a command");
            if let Some(kind) = kind {
                doubt.note_kind(&n(c), kind);
            }
        }
        doubt.note_written_aux(&n("d.go"));
        let f = FileDecls {
            own,
            main_module: n("F"),
            generated: Some(doubt.clone()),
            ..FileDecls::default()
        };
        let hit = |name: &str| {
            f.record_absent(&n(name), AbsentSite::DeclName);
            !doubt.take_hits().is_empty()
        };
        // Free below a definition, a theorem, an instance, an inductive type.
        for free in [
            "d.ident",
            "t.tacticSeq",
            "i.free_name",
            "T.free_name",
            "d.free.x",
        ] {
            assert!(!hit(free), "{free}");
        }
        // The generators' names below a definition (`mkAuxDeclName` kinds with one index and
        // with a parent's index, the packed fixpoint, the compiled parser functions, the doc
        // wrappers, the contract theorem, reserved shapes, the written `where` name).
        for listed in [
            "d.match_1",
            "d.match_1_2",
            "d.match_1.splitter",
            "d.unsafe_1",
            "d.unsafe_impl_1",
            "d.grind_3",
            "d.proof_1",
            "d.mutual",
            "d.formatter",
            "d.parenthesizer",
            "d.getArgs",
            "d.mdRenderer",
            "d.spec",
            "d.eq_1",
            "d.eq_1.x",
            "d.induct",
            "d.go",
            "d._unary",
            "t.match_1",
            "i.match_1",
        ] {
            assert!(hit(listed), "{listed}");
        }
        // Below an inductive type: the list of `mkAuxConstructions`; not the names of a
        // definition's own generators.
        for listed in [
            "T.casesOn",
            "T.rec",
            "T.below_1",
            "T.match_1",
            "T.ofNat",
            "T.ofNat_ctorIdx",
        ] {
            assert!(hit(listed), "{listed}");
        }
        assert!(!hit("T.formatter"));
        // No kind: the wide rule (a constructor, a constant of another command).
        assert!(hit("T.c.free_name"));
        assert!(hit("k.free_name"));
        // Rule (f): an attribute applied later adds names of its own below the constant.
        let mut touched = doubt.clone();
        touched.note_touched(&n("d"), "`attribute [ext]`");
        let g = FileDecls {
            generated: Some(touched.clone()),
            ..f.clone()
        };
        g.record_absent(&n("d.ident"), AbsentSite::DeclName);
        assert_eq!(touched.take_hits().len(), 1);
    }

    #[test]
    fn reserved_candidates() {
        for s in [
            "f.eq_1",
            "f.eq_def",
            "f.induct",
            "C.mk.hinj",
            "f.eq_12",
            "g.map_spec",
            "f.fixpoint_induct",
            "f.partial_correctness",
            "c.else_eq",
        ] {
            assert!(is_reserved_name_candidate(&n(s)), "{s}");
        }
        // `String.isNat` admits digit separators (fifth run, finding A3).
        for s in [
            "f.eq_1_0",
            "f.hcongr_1_0",
            "f.match_1.congr_eq_1_0",
            "f.eq_12_345",
        ] {
            assert!(is_reserved_name_candidate(&n(s)), "{s}");
        }
        for s in [
            "f.eq",
            "f.eq_x",
            "f",
            "Nat.add",
            "f.eq_1_",
            "f.eq__1",
            "f.eq_1__0",
        ] {
            assert!(!is_reserved_name_candidate(&n(s)), "{s}");
        }
    }
}
