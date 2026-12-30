//! **The macros and elaborators of the file's own command kinds** (design W11, M2, the
//! no-handler rule; step S2b): what `elabCommand` (`Lean/Elab/Command.lean`, lines 774-860)
//! would find for a command whose kind the file registered: a macro the port can instantiate
//! ([`crate::command::cmd_macro::CommandMacro`]), a macro or elaborator written as Lean code, or
//! nothing (Lean's "elaboration function for `k` has not been implemented").
//!
//! A kind the file registers can only get its macros and elaborators from the file itself (an
//! imported module cannot name a kind that did not exist when it was compiled), so the rules
//! the file's commands declare are all there is. The file can also add rules for an imported
//! kind (`macro_rules | `(#check $x) => …`, `@[command_elab Lean.Parser.Command.check]`):
//! `elabCommand` tries the macros first (`expandMacroImpl?`, `Lean/Elab/Command.lean`, line
//! 794) and the newest elaborator first, so such a command's effect is not the toolchain's
//! where the file has an entry in force for its kind ([`OwnRules::may_have_rules`]).
//!
//! **A macro written as Lean code** (`@[macro k] def f : Macro := …`, `attribute [macro k] f`,
//! `local` and `scoped` ones, an import's constant) is an opaque entry here, whatever its body:
//! the attribute is USER CODE IN FORCE from its command on, decided at one point for the file
//! and, by the summary, for every importer: rule E's `attribute_entry`
//! ([`crate::frontend::usercode`]). Steps S4c to S4w ran the bodies of a closed set of functions
//! (Mathlib's `lemma`); fix turn 6 of package 9 of step S4w took that out: Lean runs the code
//! wherever a node of the kind stands, not only where the port sees one, and what it makes
//! there no question of the port was asked about. `lemma` is a named gap until item
//! `s4w-macro-code`.
//!
//! The entries are kept per scope level (step S4d, entry 2 (a)), as Lean keeps the state of
//! `macroAttribute` and `commandElabAttribute` (`KeyedDeclsAttribute`, a `ScopedEnvExtension`,
//! `Lean/KeyedDeclsAttribute.lean`, lines 63-183). Since step S4w, package 9 (entries S4w-44
//! and S4w-45), [`OwnRules`] is a port of the state stack (`Lean/ScopedEnvExtension.lean`) for
//! the file's entries of the two extensions:
//!
//! | operation | Lean (`ScopedEnvExtension.lean`) | here |
//! |---|---|---|
//! | `pushScope` | 227-235: a copy of the top with `delimitsLocal := true` | [`OwnRules::push_scope`] |
//! | `popScope` | 236-240 | [`OwnRules::pop_scope`] |
//! | `setDelimitsLocal depth` | 246-255: `delimitsLocal := false` on the top `depth` levels, in EVERY scoped extension (343-345) | [`OwnRules::set_delimits_local`] (rule R-9a) |
//! | a global entry | 139-143: every level | `add_entry` |
//! | a scoped entry | 144-153: `scopedEntries`, and the levels whose `activeScopes` hold its namespace | `add_entry` (rule R-9b) |
//! | a local entry | `stateStackModify`, 275-285: the top, and the level below while the level above does not delimit | `add_entry` (rule R-9a) |
//! | `activateScoped ns` | 305-322: nothing when `ns` is active at the top; else its entries folded into the top in their order, each put first, and `delimitsLocal := true` ONLY WHEN the extension has entries for `ns` | [`OwnRules::activate`] (rules R-9b, R-9c) |
//! | an erasure | `modifyState`, 324-330: the top level only | [`OwnRules::erase`] |
//!
//! **Rule R-9c, the doubt.** Whether an extension has scoped entries for a namespace is not a
//! fact the port holds in general (the toolchain's scoped entries of kinds that are no
//! commands, such as a `scoped notation`'s `macro_rules`, are in no data of the crate; an
//! opaque rule may be one Lean refused, or an `elab_rules` of another category). So an
//! activation leaves a cleared flag in [`Delimits::Doubt`], and a local entry whose levels
//! that flag decides is a named gap at its command ([`OwnRules::take_doubt`]). The two
//! extensions have a flag each: an activation can set one and not the other in Lean (real Lean:
//! `p9_reset_macro_only`, `p9_reset_elab_only`).

use crate::command::cmd_macro::{
    resolve_syntax_kind_in, rule_targets_with, CommandMacro, RuleScope,
};
use crate::command::names::is_private_name;
use crate::command::outcome::AttrKind;
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// One macro or elaborator of a kind, in the order the file declares them.
#[derive(Clone, Debug)]
pub(crate) enum KindRule {
    /// The rule of a `macro` command (`elabMacro`'s `macro_rules`), with its template.
    Template(Arc<CommandMacro>),
    /// A rule whose expansion or elaboration is Lean code (`@[macro k]` and
    /// `@[command_elab k]` on a definition, whatever its body: the attribute is user code in
    /// force, [`crate::frontend::usercode`]; `elab`, `elab_rules`, `macro_rules`
    /// with a pattern of its own, a `notation` or mixfix command, whose template the command
    /// side does not instantiate for commands).
    Opaque,
}

/// A macro or elaborator entry the file adds (an entry of `macroAttribute` or
/// `commandElabAttribute`, `Lean/KeyedDeclsAttribute.lean`), in the order the file adds them:
/// what the module summary exports of it (every entry but the local ones: the attributes'
/// extension is a `ScopedEnvExtension` without `exportEntry?`, whose `newEntries` are the global
/// and scoped entries).
#[derive(Clone, Debug)]
pub(crate) struct AddedRule {
    /// The kind, `None` when the port cannot name it (an unresolved `(kind := k)` or attribute
    /// argument, a pattern whose kind is not read from the tree).
    pub(crate) kind: Option<Name>,
    /// An elaborator (`elab`, `elab_rules`, `@[command_elab]`), not a macro.
    pub(crate) elab: bool,
    /// The attribute kind, with the namespace of a scoped entry.
    pub(crate) scope: AttrKind,
    /// The template of a `macro` command's rule ([`KindRule::Template`]): what the summary
    /// records of it ([`crate::command::cmd_macro::TemplateRecord`]).
    pub(crate) template: Option<Arc<CommandMacro>>,
}

/// One rule entry of a kind in the state of a scope level: the rule, and the constant the
/// attribute was applied to when the port knows it (`OLeanEntry.declName`: the argument of an
/// `attribute […] f` command), which an erasure names.
#[derive(Clone, Debug)]
struct Entry {
    rule: KindRule,
    decl: Option<Name>,
    /// An entry of `commandElabAttribute`, not of `macroAttribute`.
    elab: bool,
}

/// `delimitsLocal` of one extension at one level (`ScopedEnvExtension.State`,
/// `Lean/ScopedEnvExtension.lean`, line 24), as far as the port knows it (rule R-9c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Delimits {
    /// `true` (the default of a level): a local entry does not pass below the level.
    #[default]
    Yes,
    /// `false` (`end_local_scope`): a local entry also enters the level below.
    No,
    /// Cleared by `end_local_scope`, and a namespace was activated afterwards of which the
    /// port cannot say whether the extension has scoped entries for it (Lean sets the flag
    /// again exactly then).
    Doubt,
}

/// A planted defect of the table (the feature `instrument-faults` only sets one; the driver's
/// `FrontendFault` of the same meaning names it): the wrong forms of step S4w, package 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RulesFault {
    /// `setDelimitsLocal` clears the flag of the top level only, whatever the depth.
    DelimitsTopOnly,
    /// `pushScope` copies the flags of the level below.
    PushKeepsDelimits,
    /// Every activation sets the flags again.
    ActivationAlwaysResets,
    /// No activation sets a flag, and none is put in doubt.
    ActivationNeverResets,
    /// A scoped entry is entered at every level (the form before the package, entry S4w-45).
    ScopedEverywhere,
    /// The entries an activation folds in are entered as the oldest of their kind.
    ActivatedOldest,
    /// `popScope` keeps what the popped level activated.
    ActivationSurvivesEnd,
    /// An erasure reaches every level.
    ErasureAllLevels,
    /// The entries an activation folds in are entered as entries of `macroAttribute` (form
    /// w6 of the run check of package 9; the unit tests only).
    ActivationForgetsExtension,
    /// `setDelimitsLocal` takes the doubt from the levels below its depth (form w8).
    DelimitsClearDoubtBelow,
    /// A flag in doubt below the top level records no doubt (form w12).
    DoubtAtTopOnly,
}

/// The state of `macroAttribute` and `commandElabAttribute` at one scope level, as far as the
/// file's own entries go (`KeyedDeclsAttribute.ExtensionState`,
/// `Lean/KeyedDeclsAttribute.lean`, lines 71-76: `table`, newest entry first, and `erased`).
#[derive(Clone, Debug, Default)]
struct Level {
    by_kind: HashMap<Name, Vec<Entry>>,
    /// A rule was declared whose kind is not read from the tree (`(kind := k)`, an elaborator
    /// attribute): any own kind may have it.
    unknown_targets: bool,
    /// An entry whose constant the port does not know is in force (an erasure cannot be
    /// matched against it).
    unknown_decls: bool,
    /// The constants erased at this level, with the attribute (`true`: `commandElabAttribute`,
    /// `false`: `macroAttribute`; each `KeyedDeclsAttribute` has its own extension state,
    /// `ExtensionState.erase`, lines 112-115): their entries of that attribute are not returned
    /// (`getEntries`, lines 177-183).
    erased: HashSet<(Name, bool)>,
    /// `activeScopes` (`Lean/ScopedEnvExtension.lean`, line 23). One set for the two
    /// extensions: `pushScope` copies it and `activateScoped` inserts into it in every scoped
    /// extension, whether or not the extension has entries for the namespace (lines 309-317).
    active: BTreeSet<Name>,
    /// `delimitsLocal` of `macroAttribute` (index 0) and of `commandElabAttribute` (index 1).
    delimits: [Delimits; 2],
    /// The constants a `local` attribute of the file keeps folded ([`OwnRules::keep_folded`]).
    folded: HashSet<Name>,
}

impl Level {
    fn entries<'a>(&'a self, kind: &Name) -> impl Iterator<Item = &'a KindRule> + 'a {
        self.entries_with(kind).map(|e| &e.rule)
    }

    /// The entries of `kind` in force (`getEntries`, lines 177-183: the erased constants'
    /// entries left out), oldest first.
    fn entries_with<'a>(&'a self, kind: &Name) -> impl Iterator<Item = &'a Entry> + 'a {
        self.by_kind
            .get(kind)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|e| {
                e.decl
                    .as_ref()
                    .is_none_or(|d| !self.erased.contains(&(d.clone(), e.elab)))
            })
    }
}

/// What an erasure (`attribute [-command_elab] f`, `attribute [-macro] f`) did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Erasure {
    /// The constant is the file's own and has an entry in force: its entries are erased at the
    /// current level.
    Erased,
    /// Lean's error (`ExtensionState.erase`, line 114: the constant has no entry), no change.
    NotTagged,
    /// The port cannot tell which entries the erasure removes: the constant is an import's (an
    /// entry of the toolchain or of an import may have it, and a builtin elaborator of a
    /// command the tracker follows can be erased), it does not resolve, or an own entry's
    /// constant is not known.
    Unknown,
}

/// The rules of the file's own kinds so far: the attributes' state at the current scope level
/// and at the levels around it (`ScopedEnvExtension`'s state stack,
/// `Lean/ScopedEnvExtension.lean`; the table of the [module documentation](self) says what
/// each operation does).
#[derive(Clone, Debug, Default)]
pub(crate) struct OwnRules {
    top: Level,
    /// The levels around the top, the outermost first.
    outer: Vec<Level>,
    /// `scopedEntries` (`Lean/ScopedEnvExtension.lean`, lines 40-42) as far as the file adds
    /// them: per namespace the entries of both extensions in the order they were added, each
    /// with its kind (`None`: a kind the port cannot name).
    scoped: HashMap<Name, Vec<(Option<Name>, Entry)>>,
    /// Rule R-9c: a local entry was added whose levels a flag in doubt decides (the words of
    /// the gap), until the observer takes it ([`OwnRules::take_doubt`]).
    doubt: Option<String>,
    /// The planted fault of the table ([`RulesFault`]).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault: Option<RulesFault>,
    /// Every macro and elaborator entry the file added, in order ([`AddedRule`]).
    added: Vec<AddedRule>,
    /// The planted fault `ErasureAnyAttribute`: an erasure erases the constant's entries of
    /// both attributes (the rule before step S4f, finding B1).
    #[cfg(feature = "instrument-faults")]
    pub(crate) erasure_any_attribute: bool,
}

fn attribute_kind() -> &'static Name {
    static K: std::sync::OnceLock<Name> = std::sync::OnceLock::new();
    K.get_or_init(|| Name::dotted("Lean.Parser.Command.attribute"))
}

fn erase_attr_kind() -> &'static Name {
    static K: std::sync::OnceLock<Name> = std::sync::OnceLock::new();
    K.get_or_init(|| Name::dotted("Lean.Parser.Command.eraseAttr"))
}

/// What [`OwnRules::note_command`] knows of the constants an `attribute` command names.
pub(crate) struct AttrConsts<'a> {
    /// `realizeGlobalConstNoOverloadWithInfo`: the one constant an identifier denotes.
    pub(crate) resolve: &'a dyn Fn(&Syntax) -> Option<Name>,
    /// Whether the file declared the constant.
    pub(crate) is_own: &'a dyn Fn(&Name) -> bool,
    /// The module of the file (its `local` kinds are private names of it).
    pub(crate) module: &'a Name,
}

/// Which names are node kinds for Lean ([`OwnRules::note_command`]; the driver's module
/// `kinds` has the sets behind the two questions).
pub(crate) struct KindTest<'a> {
    /// The name is a node kind, or may be one.
    pub(crate) may_hold: &'a dyn Fn(&Name) -> bool,
    /// The port cannot say whether it is one.
    pub(crate) in_doubt: &'a dyn Fn(&Name) -> bool,
}

/// The attribute kind of a rule declared in the namespace `curr_namespace`.
pub(crate) fn rule_attr_kind(scope: RuleScope, curr_namespace: &Name) -> AttrKind {
    match scope {
        RuleScope::Global => AttrKind::Global,
        RuleScope::Scoped => AttrKind::Scoped(curr_namespace.clone()),
        RuleScope::Local => AttrKind::Local,
    }
}

/// The attribute kind of the RULE that a `macro`, `elab`, `notation` or mixfix command of the
/// kind `definer_kind` writes, from the kind `written` on the command (step S4w, package 9;
/// before it the command's own kind was taken, which the table read at every level):
/// - `macro`: the written kind, `scoped` elided (`Lean/Elab/Macro.lean`, lines 32-36: a
///   `scoped macro` has a GLOBAL rule, real Lean `a1_scoped_gone`; a `local macro` a local
///   one, `p9_local_macro`);
/// - `elab`, `binder_predicate`: none, the rule is global (`Lean/Elab/ElabRules.lean`,
///   `elabElab`; `Lean/Elab/BinderPredicates.lean`, line 29; real Lean `p9_local_elab`, and
///   behind the `end` of the section or namespace `p9_def_local_elab`, `p9_def_scoped_elab`);
/// - `notation` and mixfix: the written kind (`Lean/Elab/Notation.lean`, line 151).
///
/// Which arm a row of real Lean holds (`tests/frontend_rules_in_force_lean.rs`): the `scoped
/// macro` (`a1_scoped_gone`, `a2_scoped_quot`), the `local macro` whose rule ends with its
/// section (`p9_def_local_macro`), the `local elab` and the `scoped elab` (above; a command
/// with an elaborator is user code, so these two are rows of the opt-in run). The arms of
/// `notation`, of the mixfix commands and of `binder_predicate` decide rules of kinds that
/// are no commands: no state of a file depends on them (the port expands no term), and they
/// show only in what the summary records (`ModuleSummary::command_rules`), which the test
/// `the_summary_records_the_rule_of_each_definer` pins for every arm from Lean's source.
///
/// **The rule of a `binder_predicate`** is recorded on the kind of the predicate, where
/// Lean's `macro_rules` is keyed on the toolchain's term kind of `satisfies_binder_pred%`
/// with the predicate's node as its only pattern (`BinderPredicates.lean`, lines 29-31): the
/// rule answers `unsupportedSyntax` on every node that does not hold a predicate of this
/// kind, so "a rule on the predicate's kind" says where it can act, and the record keeps a
/// `binder_predicate` from counting as a rule on a toolchain kind (the foreign rule of
/// `frontend::plain`'s entry 3). Nothing reads the record for a command, the kind being of
/// the category `binderPred`.
pub(crate) fn definer_rule_scope(definer_kind: &Name, written: RuleScope) -> RuleScope {
    use crate::command::macro_cmd::{binder_predicate_kind, elab_kind, macro_kind};
    let no_kind = definer_kind == elab_kind() || definer_kind == binder_predicate_kind();
    let scoped_elided = definer_kind == macro_kind() && written == RuleScope::Scoped;
    if no_kind || scoped_elided {
        RuleScope::Global
    } else {
        written
    }
}

/// What a command of an own kind does when it is elaborated.
#[derive(Clone, Debug)]
pub(crate) enum OwnElaboration<'a> {
    /// No macro and no elaborator: Lean's error, no effect.
    NoElaborator,
    /// Exactly one rule, the template of a `macro` command, and nothing else that could apply.
    Template(&'a Arc<CommandMacro>),
    /// Rules the port cannot follow; `template` says whether one of them is a `macro`'s.
    Unknown {
        /// One of the rules comes from a `macro`, `notation` or mixfix command.
        macro_like: bool,
    },
}

impl OwnRules {
    /// Whether the fault `fault` is planted (never without the feature `instrument-faults`).
    fn planted(&self, fault: RulesFault) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(fault)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            let _ = fault;
            false
        }
    }

    /// The level a scope opens (`pushScope`, `Lean/ScopedEnvExtension.lean`, lines 227-235): a
    /// copy of the current one that delimits local entries again (rule R-9a).
    pub(crate) fn push_scope(&mut self) {
        self.outer.push(self.top.clone());
        if !self.planted(RulesFault::PushKeepsDelimits) {
            self.top.delimits = [Delimits::Yes; 2];
        }
    }

    /// The end of a scope (`popScope`, lines 236-240): the level goes with its local entries,
    /// its erasures, the namespaces it activated and their entries.
    pub(crate) fn pop_scope(&mut self) {
        if let Some(level) = self.outer.pop() {
            let popped = std::mem::replace(&mut self.top, level);
            if self.planted(RulesFault::ActivationSurvivesEnd) {
                let kept: Vec<Name> = popped
                    .active
                    .difference(&self.top.active)
                    .cloned()
                    .collect();
                for ns in &kept {
                    self.activate(ns);
                }
            }
        }
    }

    /// `setDelimitsLocal depth` (lines 246-255; `end_local_scope`, which reaches every scoped
    /// extension, lines 343-345): the top `depth` levels no longer delimit local entries, in
    /// both extensions (rule R-9a).
    pub(crate) fn set_delimits_local(&mut self, depth: usize) {
        let depth = if self.planted(RulesFault::DelimitsTopOnly) {
            depth.min(1)
        } else {
            depth
        };
        let clears_doubt = self.planted(RulesFault::DelimitsClearDoubtBelow);
        let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut().rev());
        for (at, level) in levels.enumerate() {
            if at < depth {
                level.delimits = [Delimits::No; 2];
            } else if clears_doubt {
                level.delimits = level.delimits.map(|d| match d {
                    Delimits::Doubt => Delimits::Yes,
                    d => d,
                });
            } else {
                break;
            }
        }
    }

    /// `activateScoped ns` (lines 305-322) on the top level: nothing when `ns` is active
    /// there; else it is marked active and the file's scoped entries of `ns` enter the top in
    /// the order they were added, each as the newest of its kind (rule R-9b: an activated
    /// entry is newer than every entry that stood; real Lean: `p9_sc_order_scoped_newer`).
    /// The flags (rule R-9c): Lean sets `delimitsLocal := true` exactly when the extension has
    /// scoped entries for `ns`, which the port does not know (the module documentation): a set
    /// flag stays set (Lean leaves or sets `true`), a cleared one is in doubt from here on.
    pub(crate) fn activate(&mut self, ns: &Name) {
        if self.top.active.contains(ns) {
            return;
        }
        self.top.active.insert(ns.clone());
        if self.planted(RulesFault::ScopedEverywhere) {
            return;
        }
        let stored = self.scoped.get(ns).cloned().unwrap_or_default();
        let oldest = self.planted(RulesFault::ActivatedOldest);
        let forgets = self.planted(RulesFault::ActivationForgetsExtension);
        for (at, (kind, entry)) in stored.iter().enumerate() {
            let mut entry = entry.clone();
            entry.elab = entry.elab && !forgets;
            Self::enter(&mut self.top, kind.as_ref(), entry, oldest.then_some(at));
        }
        if self.planted(RulesFault::ActivationNeverResets) {
            return;
        }
        let always = self.planted(RulesFault::ActivationAlwaysResets);
        for flag in &mut self.top.delimits {
            if always {
                *flag = Delimits::Yes;
            } else if *flag == Delimits::No {
                *flag = Delimits::Doubt;
            }
        }
    }

    /// A `local` entry of `reducibilityExtraExt` (`Lean/ReducibilityAttrs.lean`) that takes the
    /// status `reducible` or `instance_reducible` from `constant`: in the levels a local rule
    /// enters (`stateStackModify`, `Lean/ScopedEnvExtension.lean`). Here a flag in doubt is a
    /// cleared one: a namespace with scoped entries of this extension alone sets it again, the
    /// toolchain writes none, and one of the file could only end the entry earlier.
    pub(crate) fn keep_folded(&mut self, constant: &Name) {
        let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut().rev());
        for level in levels {
            level.folded.insert(constant.clone());
            if level.delimits[0] == Delimits::Yes {
                break;
            }
        }
    }

    /// Whether `constant` is kept folded at the current level.
    pub(crate) fn is_folded(&self, constant: &Name) -> bool {
        self.top.folded.contains(constant)
    }

    /// The words of the gap of rule R-9c when the last additions put a local entry at levels
    /// a flag in doubt decides; taken once.
    pub(crate) fn take_doubt(&mut self) -> Option<String> {
        self.doubt.take()
    }

    /// One entry into one level: `ExtensionState.insert` (`Lean/KeyedDeclsAttribute.lean`,
    /// lines 97-102) puts it first (here: last of the oldest-first list; `oldest`: at that
    /// position from the front, a planted fault only) and takes its constant out of `erased`.
    fn enter(level: &mut Level, kind: Option<&Name>, entry: Entry, oldest: Option<usize>) {
        match &entry.decl {
            Some(d) => {
                level.erased.remove(&(d.clone(), entry.elab));
            }
            None => level.unknown_decls = true,
        }
        match kind {
            Some(kind) => {
                let entries = level.by_kind.entry(kind.clone()).or_default();
                match oldest {
                    Some(at) => entries.insert(at.min(entries.len()), entry),
                    None => entries.push(entry),
                }
            }
            None => level.unknown_targets = true,
        }
    }

    /// An entry added with the attribute kind `scope` (`ScopedEnvExtension.addCore`, lines
    /// 287-291):
    /// - a global one at every level (`addEntryFn`, lines 139-143);
    /// - a scoped one in `scopedEntries` and at the levels whose active namespaces hold its
    ///   namespace (lines 144-153; rule R-9b);
    /// - a local one at the top, and at the level below while the level just entered does not
    ///   delimit (`stateStackModify`, lines 275-281; rule R-9a). At a level whose flag is in
    ///   doubt with a level below it, the walk stops and the doubt is recorded (rule R-9c).
    fn add_entry(
        &mut self,
        kind: Option<&Name>,
        (rule, elab): (KindRule, bool),
        decl: Option<Name>,
        scope: &AttrKind,
    ) {
        let entry = Entry { rule, decl, elab };
        let everywhere = self.planted(RulesFault::ScopedEverywhere);
        match scope {
            AttrKind::Scoped(ns) if !everywhere => {
                let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut());
                for level in levels.filter(|l| l.active.contains(ns)) {
                    Self::enter(level, kind, entry.clone(), None);
                }
                self.scoped
                    .entry(ns.clone())
                    .or_default()
                    .push((kind.cloned(), entry));
            }
            AttrKind::Global | AttrKind::Scoped(_) => {
                let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut());
                for level in levels {
                    Self::enter(level, kind, entry.clone(), None);
                }
            }
            AttrKind::Local => {
                let x = usize::from(elab);
                let top_only = self.planted(RulesFault::DoubtAtTopOnly);
                let below = self.outer.len();
                let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut().rev());
                for (depth, level) in levels.enumerate() {
                    Self::enter(level, kind, entry.clone(), None);
                    match level.delimits[x] {
                        Delimits::No => {}
                        Delimits::Yes => break,
                        Delimits::Doubt => {
                            if depth < below && !(top_only && depth > 0) {
                                let attribute = if elab { "command_elab" } else { "macro" };
                                let of = kind.map_or_else(
                                    || "a kind the port cannot name".to_owned(),
                                    |k| format!("`{k}`"),
                                );
                                self.doubt.get_or_insert(format!(
                                    "a local `{attribute}` entry of {of} behind `end_local_scope`: \
                                     a namespace was activated in a scope that did not delimit, \
                                     and whether Lean set the scope's flag again is not known"
                                ));
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    /// The rules after one more command of the file (`stx`, a leaf of the tracker, elaborated in
    /// the namespace `curr_namespace`): the pattern kinds, `(kind := k)` and elaborator
    /// attributes of the command ([`crate::command::cmd_macro::rule_targets`]), the named kinds resolved by
    /// [`resolve_syntax_kind_in`] over `is_kind` (`isValidSyntaxNodeKind`). A name that does not
    /// resolve is Lean's error ("invalid syntax node kind") only when `is_kind` is exact: an
    /// unresolved name is kept as an unknown target, so is one that resolves to a name of which
    /// the port cannot say whether it is a kind ([`KindTest`]), and so is one that Lean resolves
    /// to the private kind of a `local syntax`
    /// ([`resolve_syntax_kind_in`]): never the public kind of that name further out. The
    /// constants of an `attribute […] f g` command are resolved by `consts.resolve`
    /// (`realizeGlobalConstNoOverloadWithInfo`: `None` when the name is not exactly one
    /// constant); its erasures of `command_elab` and `macro` entries are applied
    /// ([`OwnRules::erase`], `consts.is_own` saying which constants the file declared), and the
    /// returned value is [`Erasure::Unknown`] when one of them cannot be followed.
    pub(crate) fn note_command(
        &mut self,
        stx: &Syntax,
        curr_namespace: &Name,
        is_kind: &KindTest<'_>,
        quotations_as_data: bool,
        consts: &AttrConsts<'_>,
    ) -> Option<Erasure> {
        let (resolve, is_own) = (consts.resolve, consts.is_own);
        let attribute_command = stx.is_of_kind(attribute_kind());
        // `attribute "[" sepBy1 (eraseAttr <|> attrInstance) ", " "]" many1 ident`
        // (`Lean/Parser/Command.lean`): the entries are added for every constant.
        let decls: Vec<Option<Name>> = if attribute_command {
            stx.get_arg(4).get_args().iter().map(resolve).collect()
        } else {
            vec![None]
        };
        let targets = rule_targets_with(stx, quotations_as_data);
        let rules_scope = rule_attr_kind(targets.rules_scope, curr_namespace);
        // (kind, elaborator, attribute kind, constant)
        let mut adds: Vec<(Option<Name>, bool, AttrKind, Option<Name>)> = Vec::new();
        if targets.unknown {
            adds.push((None, targets.rules_elab, rules_scope.clone(), None));
        }
        for k in targets.kinds {
            adds.push((Some(k), targets.rules_elab, rules_scope.clone(), None));
        }
        let named = |k: &Name, default_namespace: Option<&Name>| {
            resolve_syntax_kind_in(
                consts.module,
                k,
                curr_namespace,
                default_namespace,
                is_kind.may_hold,
            )
            .filter(|kind| !is_private_name(kind) && !(is_kind.in_doubt)(kind))
        };
        for k in &targets.explicit_kinds {
            let resolved = named(k, None);
            adds.push((resolved, targets.rules_elab, rules_scope.clone(), None));
        }
        let attributes: Vec<(Option<Name>, bool, AttrKind)> = targets
            .attributes
            .iter()
            .map(|a| {
                let scope = rule_attr_kind(a.scope, curr_namespace);
                let resolved = named(&a.kind, Some(&a.default_namespace));
                (resolved, a.elab, scope)
            })
            .collect();
        if !attribute_command {
            for (kind, elab, scope) in &attributes {
                adds.push((kind.clone(), *elab, scope.clone(), None));
            }
        }
        for (kind, elab, scope, decl) in adds {
            self.add_rule(kind, elab, scope, decl);
        }
        if !attribute_command {
            return None;
        }
        // `elabAttr` (`Lean/Elab/Declaration.lean`, lines 301-340): the `command_elab` / `macro`
        // erasures of the command (`eraseAttr`, an attribute name `isAttribute` knows), then, for
        // each identifier in order, `Term.applyAttributes declName attrs` (the additions, in
        // their order) followed by `Attribute.erase declName attrName` for every erasure.
        // Each erasure names its attribute (`true`: `command_elab`, step S4f, finding B1).
        let erasures: Vec<bool> = stx
            .get_arg(2)
            .get_args()
            .iter()
            .filter(|e| e.is_of_kind(erase_attr_kind()))
            .filter_map(|e| {
                let attr = e.get_arg(1);
                if !attr.is_ident() {
                    return None;
                }
                let name = attr.get_id();
                #[cfg(feature = "instrument-faults")]
                let raw = crate::frontend::usercode::planted::is(
                    crate::frontend::usercode::planted::Fault::ErasureNameRaw,
                );
                #[cfg(not(feature = "instrument-faults"))]
                let raw = false;
                // `attrKindStx[1].getId.eraseMacroScopes` (`Lean/Elab/Declaration.lean`, line
                // 306; real Lean: `t5b_sib`, finding F-2 of the check of fix turn 4).
                let name = if raw {
                    name.clone()
                } else {
                    name.erase_macro_scopes()
                };
                if name.eq_str("command_elab") {
                    Some(true)
                } else {
                    name.eq_str("macro").then_some(false)
                }
            })
            .collect();
        // An erasure of a constant without the entry throws (`ExtensionState.erase`, lines
        // 112-115): `elabCommand` logs it and the identifiers after it are not processed.
        let mut outcome = None;
        'decls: for decl in &decls {
            for (kind, elab, scope) in &attributes {
                self.add_rule(kind.clone(), *elab, scope.clone(), decl.clone());
            }
            for elab in &erasures {
                let e = match decl {
                    Some(d) => self.erase(d, *elab, is_own(d)),
                    None => Erasure::Unknown,
                };
                let not_tagged = e == Erasure::NotTagged;
                if e == Erasure::Unknown || outcome.is_none() {
                    outcome = Some(e);
                }
                if not_tagged {
                    break 'decls;
                }
            }
        }
        outcome
    }

    /// One entry added by a command ([`OwnRules::note_command`]): recorded in
    /// [`OwnRules::added`] and in force as an opaque rule.
    fn add_rule(&mut self, kind: Option<Name>, elab: bool, scope: AttrKind, decl: Option<Name>) {
        self.added.push(AddedRule {
            kind: kind.clone(),
            elab,
            scope: scope.clone(),
            template: None,
        });
        self.add_entry(kind.as_ref(), (KindRule::Opaque, elab), decl, &scope);
    }

    /// `ExtensionState.erase` (`Lean/KeyedDeclsAttribute.lean`, lines 112-115) at the current
    /// level (`ScopedEnvExtension.modifyState`): every entry of the constant `decl`, of any kind,
    /// is erased when the constant has one. `own`: the file declared the constant, so no entry
    /// of the toolchain or of an import can have it.
    pub(crate) fn erase(&mut self, decl: &Name, elab: bool, own: bool) -> Erasure {
        if !own || self.top.unknown_decls {
            return Erasure::Unknown;
        }
        let key = (decl.clone(), elab);
        #[cfg(feature = "instrument-faults")]
        let any_attribute = self.erasure_any_attribute;
        #[cfg(not(feature = "instrument-faults"))]
        let any_attribute = false;
        let tagged = !self.top.erased.contains(&key)
            && self
                .top
                .by_kind
                .values()
                .flatten()
                .any(|e| e.decl.as_ref() == Some(decl) && (any_attribute || e.elab == elab));
        if !tagged {
            return Erasure::NotTagged;
        }
        if any_attribute {
            self.top.erased.insert((decl.clone(), !elab));
        }
        if self.planted(RulesFault::ErasureAllLevels) {
            for level in &mut self.outer {
                level.erased.insert(key.clone());
            }
        }
        self.top.erased.insert(key);
        Erasure::Erased
    }

    /// Whether a macro entry of the file may be in force for `kind` (an entry of an unknown
    /// kind may be one).
    pub(crate) fn may_have_macro(&self, kind: &Name) -> bool {
        self.top.unknown_targets || self.top.entries_with(kind).any(|e| !e.elab)
    }

    /// Whether an entry of the file, macro or elaborator, may be in force for a command of
    /// `kind`, a kind the file did not register. `elabCommand` (`Lean/Elab/Command.lean`, lines
    /// 794-860) tries every macro (`expandMacroImpl?`, `Lean/Elab/Util.lean`, lines 160-170: the
    /// file's entries before the imports' and the toolchain's) and then the newest elaborator,
    /// and every such entry of the file is Lean code or a `macro_rules` rule, which the port
    /// does not run.
    pub(crate) fn may_have_rules(&self, kind: &Name) -> bool {
        self.top.unknown_targets || self.top.entries_with(kind).next().is_some()
    }

    /// A kind registered by a command that also declares its macro or elaborator (`macro`,
    /// `elab`, `notation`, mixfix, `binder_predicate`).
    /// `elab`: the rule is an elaborator; `scope`: the command's attribute kind.
    pub(crate) fn note_rule(&mut self, kind: &Name, rule: KindRule, elab: bool, scope: AttrKind) {
        let template = match &rule {
            KindRule::Template(m) => Some(m.clone()),
            _ => None,
        };
        self.added.push(AddedRule {
            kind: Some(kind.clone()),
            elab,
            scope: scope.clone(),
            template,
        });
        self.add_entry(Some(kind), (rule, elab), None, &scope);
    }

    /// Every macro and elaborator entry the file added so far, in order.
    pub(crate) fn added(&self) -> &[AddedRule] {
        &self.added
    }

    /// The ONE entry of `macroAttribute` in force for the own kind `kind`, when it is a
    /// template and no entry has an unknown target; the entries of
    /// `commandElabAttribute` are not asked. `elabCommand` asks the elaborators only when no
    /// macro expands (`expandMacroImpl?` first: `Lean/Elab/Command.lean`, lines 793-809), so
    /// an elaborator entry beside the kind's one macro does not change the expansion (rule
    /// R-3c of step S4w, part 3c, reads it for an entry an earlier part of the same command
    /// added; real Lean: `r3c_elab_in`).
    pub(crate) fn sole_template(&self, kind: &Name) -> Option<&Arc<CommandMacro>> {
        if self.top.unknown_targets {
            return None;
        }
        let mut macros = self.top.entries_with(kind).filter(|e| !e.elab);
        let first = macros.next()?;
        match (&first.rule, macros.next()) {
            (KindRule::Template(m), None) => Some(m),
            _ => None,
        }
    }

    /// How a command of the own kind `kind` is elaborated.
    pub(crate) fn elaboration(&self, kind: &Name) -> OwnElaboration<'_> {
        let rules: Vec<&KindRule> = self.top.entries(kind).collect();
        let macro_like = rules.iter().any(|r| matches!(r, KindRule::Template(_)));
        let unknown = self.top.unknown_targets;
        match rules.as_slice() {
            [] if !unknown => OwnElaboration::NoElaborator,
            [KindRule::Template(m)] if !unknown => OwnElaboration::Template(m),
            _ => OwnElaboration::Unknown { macro_like },
        }
    }
}

/// The state stack of the file's rules against `Lean/ScopedEnvExtension.lean` (step S4w,
/// package 9): each scenario is a sequence of Lean's operations, its expectation read off
/// Lean's lines (and, where a fixture of `tests/frontend_rules_in_force_lean.rs` shows the
/// same sequence, off real Lean's answer); each planted fault of the table turns its
/// scenario wrong.
#[cfg(test)]
mod tests {
    use super::*;

    fn table(fault: Option<RulesFault>) -> OwnRules {
        #[cfg(feature = "instrument-faults")]
        {
            OwnRules {
                fault,
                ..OwnRules::default()
            }
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            let _ = fault;
            OwnRules::default()
        }
    }

    fn name(n: &str) -> Name {
        Name::mk_simple(n)
    }

    /// The constant of the entry number `i`.
    fn entry(i: usize) -> Name {
        name(&format!("e{i}"))
    }

    /// Adds an opaque entry of the kind `k` for the constant [`entry`] of its number.
    fn add(r: &mut OwnRules, k: &str, elab: bool, scope: AttrKind) -> usize {
        let i = r.added.len();
        r.add_rule(Some(name(k)), elab, scope, Some(entry(i)));
        i
    }

    /// The numbers of the entries of `k` in force at the top, oldest first.
    fn in_force(r: &OwnRules, k: &str) -> Vec<usize> {
        r.top
            .entries_with(&name(k))
            .filter_map(|e| (0..r.added.len()).find(|i| e.decl.as_ref() == Some(&entry(*i))))
            .collect()
    }

    /// `section; end_local_scope 1; local rule; end` (`C₁ in C₂`): in force behind the `end`
    /// (real Lean: `p9_local_mr_own`); without `end_local_scope` it ends with the section.
    fn local_behind_in(fault: Option<RulesFault>, told: bool) -> Vec<usize> {
        let mut r = table(fault);
        r.push_scope();
        if told {
            r.set_delimits_local(1);
        }
        add(&mut r, "k", false, AttrKind::Local);
        r.pop_scope();
        in_force(&r, "k")
    }

    /// `namespace A.B; end_local_scope 2; local rule; end A.B` (real Lean: `p9_namespaced_two`).
    fn local_depth_two(fault: Option<RulesFault>) -> Vec<usize> {
        let mut r = table(fault);
        r.push_scope();
        r.push_scope();
        r.set_delimits_local(2);
        add(&mut r, "k", false, AttrKind::Local);
        r.pop_scope();
        r.pop_scope();
        in_force(&r, "k")
    }

    /// `section; end_local_scope 1; section; local rule; end; <here>` (real Lean:
    /// `p9_push_resets`): the inner section delimits again.
    fn pushed_level_delimits(fault: Option<RulesFault>) -> Vec<usize> {
        let mut r = table(fault);
        r.push_scope();
        r.set_delimits_local(1);
        r.push_scope();
        add(&mut r, "k", false, AttrKind::Local);
        r.pop_scope();
        in_force(&r, "k")
    }

    /// Behind `end_local_scope`, `open N` of a namespace for which the file holds a scoped
    /// macro entry, then a local rule of each extension: the doubts of the two rules. Real
    /// Lean resets the macro extension's flag there (`p9_reset_code`) and not the elaborator
    /// extension's (`p9_reset_code_elab`); the port holds the entry for Lean code whose
    /// acceptance by Lean it does not know, so both levels are in doubt.
    fn reset_with_entry(fault: Option<RulesFault>) -> [bool; 2] {
        let mut r = table(fault);
        r.push_scope();
        r.activate(&name("N"));
        add(&mut r, "q", false, AttrKind::Scoped(name("N")));
        r.pop_scope();
        r.push_scope();
        r.set_delimits_local(1);
        r.activate(&name("N"));
        [false, true].map(|elab| {
            add(&mut r, "k", elab, AttrKind::Local);
            r.take_doubt().is_some()
        })
    }

    /// Behind `end_local_scope`, `open E` of a namespace the file has no entry for,
    /// then a local rule: the doubt (real Lean decides either way: `p9_reset_with`,
    /// `p9_reset_without`).
    fn reset_unknown(fault: Option<RulesFault>) -> bool {
        let mut r = table(fault);
        r.push_scope();
        r.set_delimits_local(1);
        r.activate(&name("E"));
        add(&mut r, "k", false, AttrKind::Local);
        r.take_doubt().is_some()
    }

    /// A scoped entry: in force inside its namespace, not behind its `end`, in force after
    /// `open N` in a section, not behind that section's `end` (real Lean: `p9_sc_inside`,
    /// `p9_sc_outside`, `p9_sc_open`, `p9_sc_section_end`).
    fn scoped_where_active(fault: Option<RulesFault>) -> [Vec<usize>; 4] {
        let mut r = table(fault);
        r.push_scope();
        r.activate(&name("N"));
        add(&mut r, "k", false, AttrKind::Scoped(name("N")));
        let inside = in_force(&r, "k");
        r.pop_scope();
        let outside = in_force(&r, "k");
        r.push_scope();
        r.activate(&name("N"));
        r.activate(&name("N"));
        let opened = in_force(&r, "k");
        r.pop_scope();
        [inside, outside, opened, in_force(&r, "k")]
    }

    /// A scoped entry (record 0), a global one behind it (record 1), then `open N`: the
    /// activated entry is the newest (real Lean: `p9_sc_order_scoped_newer`); a global one
    /// added after the activation (record 2) is newer still (`p9_sc_order_global_newer`).
    fn activated_order(fault: Option<RulesFault>) -> Vec<usize> {
        let mut r = table(fault);
        r.push_scope();
        r.activate(&name("N"));
        add(&mut r, "k", false, AttrKind::Scoped(name("N")));
        r.pop_scope();
        add(&mut r, "k", false, AttrKind::Global);
        r.activate(&name("N"));
        add(&mut r, "k", false, AttrKind::Global);
        in_force(&r, "k")
    }

    /// An erasure inside a section ends with the section (real Lean: `p9_erase_in`).
    fn erasure_ends(fault: Option<RulesFault>) -> (Erasure, Vec<usize>, Vec<usize>) {
        let mut r = table(fault);
        add(&mut r, "k", false, AttrKind::Global);
        r.push_scope();
        let done = r.erase(&entry(0), false, true);
        let inside = in_force(&r, "k");
        r.pop_scope();
        (done, inside, in_force(&r, "k"))
    }

    /// A scoped ELABORATOR entry activated in a section is an entry of
    /// `commandElabAttribute` there (form w6 of the run check: entered as a macro entry).
    fn activation_keeps_extension(fault: Option<RulesFault>) -> bool {
        let mut r = table(fault);
        r.push_scope();
        r.activate(&name("N"));
        add(&mut r, "k", true, AttrKind::Scoped(name("N")));
        r.pop_scope();
        r.push_scope();
        r.activate(&name("N"));
        in_force(&r, "k") == vec![0] && r.top.entries_with(&name("k")).all(|e| e.elab)
    }

    /// A level whose flag is in doubt, a level above it that `end_local_scope 1` cleared,
    /// then a local rule: its walk reaches the level in doubt, and the doubt is recorded
    /// (form w8: the second `end_local_scope` took the doubt from the level below its depth;
    /// form w12: a doubt below the top level was not recorded).
    fn doubt_below_the_top(fault: Option<RulesFault>) -> bool {
        let mut r = table(fault);
        r.push_scope();
        r.set_delimits_local(1);
        r.activate(&name("E"));
        r.push_scope();
        r.set_delimits_local(1);
        add(&mut r, "k", false, AttrKind::Local);
        r.take_doubt().is_some()
    }

    /// `ExtensionState.insert` takes the constant out of `erased`
    /// (`Lean/KeyedDeclsAttribute.lean`, lines 97-102): an entry of an erased constant added
    /// again is in force, and with it the older entry of the same constant, which the table
    /// still holds (form w10 of the run check: the constant stayed erased).
    #[test]
    fn an_entry_added_again_leaves_the_erased_set() {
        let mut r = table(None);
        r.add_rule(Some(name("k")), false, AttrKind::Global, Some(entry(0)));
        assert_eq!(r.erase(&entry(0), false, true), Erasure::Erased);
        assert!(in_force(&r, "k").is_empty());
        r.add_rule(Some(name("k")), false, AttrKind::Global, Some(entry(0)));
        assert_eq!(in_force(&r, "k"), vec![0, 0]);
    }

    #[test]
    fn a_local_entry_behind_end_local_scope_survives_the_end() {
        assert_eq!(local_behind_in(None, true), vec![0]);
        assert_eq!(local_behind_in(None, false), Vec::<usize>::new());
        assert_eq!(local_depth_two(None), vec![0]);
        assert_eq!(pushed_level_delimits(None), Vec::<usize>::new());
    }

    #[test]
    fn an_activation_behind_end_local_scope_leaves_a_doubt() {
        assert_eq!(reset_with_entry(None), [true, true]);
        assert!(reset_unknown(None));
        // At a level that delimits, an activation changes nothing the port reads: no doubt.
        let mut r = table(None);
        r.push_scope();
        r.activate(&name("E"));
        add(&mut r, "k", false, AttrKind::Local);
        assert!(r.take_doubt().is_none());
        r.pop_scope();
        assert!(in_force(&r, "k").is_empty());
        // A doubt at the outermost level decides nothing: there is no level below.
        let mut r = table(None);
        r.set_delimits_local(1);
        r.activate(&name("E"));
        add(&mut r, "k", false, AttrKind::Local);
        assert!(r.take_doubt().is_none());
    }

    #[test]
    fn a_scoped_entry_is_in_force_where_its_namespace_is_active() {
        assert_eq!(
            scoped_where_active(None),
            [vec![0], Vec::new(), vec![0], Vec::new()]
        );
    }

    #[test]
    fn an_activated_entry_is_the_newest() {
        assert_eq!(activated_order(None), vec![1, 0, 2]);
    }

    #[test]
    fn an_erasure_ends_with_its_level() {
        assert_eq!(erasure_ends(None), (Erasure::Erased, Vec::new(), vec![0]));
    }

    #[test]
    fn an_activation_keeps_the_extension_of_an_entry() {
        assert!(activation_keeps_extension(None));
    }

    #[test]
    fn a_doubt_is_recorded_below_the_top_level() {
        assert!(doubt_below_the_top(None));
    }

    /// Every planted fault of the table turns its scenario wrong, and no other.
    #[cfg(feature = "instrument-faults")]
    #[test]
    fn planted_table_faults_are_caught() {
        use RulesFault as F;
        let all = [
            F::DelimitsTopOnly,
            F::PushKeepsDelimits,
            F::ActivationAlwaysResets,
            F::ActivationNeverResets,
            F::ScopedEverywhere,
            F::ActivatedOldest,
            F::ActivationSurvivesEnd,
            F::ErasureAllLevels,
            F::ActivationForgetsExtension,
            F::DelimitsClearDoubtBelow,
            F::DoubtAtTopOnly,
        ];
        // (scenario, the faults that turn it wrong)
        let wrong = |f: F| -> Vec<&'static str> {
            let f = Some(f);
            let mut out = Vec::new();
            if local_behind_in(f, true) != vec![0] || !local_behind_in(f, false).is_empty() {
                out.push("local_behind_in");
            }
            if local_depth_two(f) != vec![0] {
                out.push("local_depth_two");
            }
            if !pushed_level_delimits(f).is_empty() {
                out.push("pushed_level_delimits");
            }
            if reset_with_entry(f) != [true, true] {
                out.push("reset_with_entry");
            }
            if !reset_unknown(f) {
                out.push("reset_unknown");
            }
            if scoped_where_active(f) != [vec![0], Vec::new(), vec![0], Vec::new()] {
                out.push("scoped_where_active");
            }
            if activated_order(f) != vec![1, 0, 2] {
                out.push("activated_order");
            }
            if erasure_ends(f) != (Erasure::Erased, Vec::new(), vec![0]) {
                out.push("erasure_ends");
            }
            if !activation_keeps_extension(f) {
                out.push("activation_keeps_extension");
            }
            if !doubt_below_the_top(f) {
                out.push("doubt_below_the_top");
            }
            out
        };
        let found: Vec<(F, Vec<&str>)> = all.iter().map(|f| (*f, wrong(*f))).collect();
        eprintln!("{found:#?}");
        let expected: Vec<(F, Vec<&str>)> = vec![
            (F::DelimitsTopOnly, vec!["local_depth_two"]),
            (F::PushKeepsDelimits, vec!["pushed_level_delimits"]),
            (
                F::ActivationAlwaysResets,
                vec!["reset_with_entry", "reset_unknown", "doubt_below_the_top"],
            ),
            (
                F::ActivationNeverResets,
                vec!["reset_with_entry", "reset_unknown", "doubt_below_the_top"],
            ),
            (
                F::ScopedEverywhere,
                vec![
                    "reset_with_entry",
                    "reset_unknown",
                    "scoped_where_active",
                    "activated_order",
                    "doubt_below_the_top",
                ],
            ),
            (F::ActivatedOldest, vec!["activated_order"]),
            (
                F::ActivationSurvivesEnd,
                // `N` stays active behind its `end`, so its next activation does nothing.
                vec!["reset_with_entry", "scoped_where_active", "activated_order"],
            ),
            (F::ErasureAllLevels, vec!["erasure_ends"]),
            (
                F::ActivationForgetsExtension,
                vec!["activation_keeps_extension"],
            ),
            (F::DelimitsClearDoubtBelow, vec!["doubt_below_the_top"]),
            (F::DoubtAtTopOnly, vec!["doubt_below_the_top"]),
        ];
        assert_eq!(found, expected);
    }
}
