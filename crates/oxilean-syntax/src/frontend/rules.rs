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
//! unless every one of the file's entries is a macro that declines it
//! ([`OwnRules::foreign_outcome`], step S4e).
//!
//! The entries are kept per scope level (step S4d, entry 2 (a)), as Lean keeps the state of
//! `macroAttribute` and `commandElabAttribute` (`KeyedDeclsAttribute`, a `ScopedEnvExtension`,
//! `Lean/KeyedDeclsAttribute.lean`, lines 63-183): a global or scoped entry is added at every
//! level, a local entry (`attribute [local command_elab k] f`) and an erasure (`attribute
//! [-command_elab] f`, every entry of the constant `f`, of any kind) at the current level, and
//! `popScope` drops the level with both. A scoped entry counts at every level (the activation of
//! its namespace is not followed: more carried rows, never a wrong state).

use crate::command::cmd_macro::{resolve_syntax_kind, rule_targets_with, CommandMacro, RuleScope};
use crate::command::macro_code::MacroCode;
use crate::command::outcome::AttrKind;
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One macro or elaborator of a kind, in the order the file declares them.
#[derive(Clone, Debug)]
pub(crate) enum KindRule {
    /// The rule of a `macro` command (`elabMacro`'s `macro_rules`), with its template.
    Template(Arc<CommandMacro>),
    /// A macro written as Lean code from the closed set of [`crate::command::macro_code`]
    /// (`@[macro k] def f : Macro := …`).
    Code(Arc<MacroCode>),
    /// A rule whose expansion or elaboration is Lean code (`elab`, `elab_rules`, `macro_rules`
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
    /// A macro given by `@[macro k]` on a definition: its compiled body, or why it is outside
    /// the closed set ([`MacroCode`]).
    pub(crate) code: Option<Arc<MacroCode>>,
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

/// What the file's own entries do with a command of a kind the file did not register
/// ([`OwnRules::foreign_outcome`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ForeignOutcome {
    /// The file has no entry of the kind.
    NoRules,
    /// The own macro entry at this position of [`OwnRules::foreign_macros`] (newest first)
    /// expands the command; the ones before it decline.
    Expands(usize),
    /// Every own entry is a macro of the closed set and declines the command
    /// (`unsupportedSyntax`): `expandMacroImpl?` goes on with the imports' and the toolchain's
    /// entries, as without the file's; the number of declining entries (each took a macro
    /// scope).
    AllDecline(usize),
    /// An own entry the port cannot run is reached: `macro_first` when it is a macro (or the
    /// port does not know whether it is one).
    Unknown {
        /// The entry reached first that the port cannot follow is a macro.
        macro_first: bool,
    },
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
/// and at the levels around it (`ScopedEnvExtension`'s state stack, `Lean/ScopedEnvExtension.lean`:
/// a global or scoped entry is added at every level, a local entry and an erasure at the
/// current one only, and `popScope` drops the current level).
#[derive(Clone, Debug, Default)]
pub(crate) struct OwnRules {
    top: Level,
    outer: Vec<Level>,
    /// Every macro and elaborator entry the file added, in order ([`AddedRule`]).
    added: Vec<AddedRule>,
    /// The file's definitions of type `Macro`, compiled where they are defined, in order
    /// (step S4e, entry 1 (b)).
    codes: Vec<(Name, Arc<MacroCode>)>,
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
    /// `realizeGlobalConstNoOverloadWithInfo`: the one constant a name resolves to.
    pub(crate) resolve: &'a dyn Fn(&Name) -> Option<Name>,
    /// Whether the file declared the constant.
    pub(crate) is_own: &'a dyn Fn(&Name) -> bool,
    /// The compiled body of an imported definition of type `Macro`.
    pub(crate) imported_code: &'a dyn Fn(&Name) -> Option<Arc<MacroCode>>,
}

/// The attribute kind of a rule declared in the namespace `curr_namespace`.
pub(crate) fn rule_attr_kind(scope: RuleScope, curr_namespace: &Name) -> AttrKind {
    match scope {
        RuleScope::Global => AttrKind::Global,
        RuleScope::Scoped => AttrKind::Scoped(curr_namespace.clone()),
        RuleScope::Local => AttrKind::Local,
    }
}

/// What a command of an own kind does when it is elaborated.
#[derive(Clone, Debug)]
pub(crate) enum OwnElaboration<'a> {
    /// No macro and no elaborator: Lean's error, no effect.
    NoElaborator,
    /// Exactly one rule, the template of a `macro` command, and nothing else that could apply.
    Template(&'a Arc<CommandMacro>),
    /// Exactly one rule, a macro written as Lean code of the closed set, and nothing else that
    /// could apply.
    Code(&'a Arc<MacroCode>),
    /// Rules the port cannot follow; `template` says whether one of them is a `macro`'s.
    Unknown {
        /// One of the rules comes from a `macro`, `notation` or mixfix command.
        macro_like: bool,
    },
}

impl OwnRules {
    /// The level a scope opens (`pushScope`): a copy of the current one.
    pub(crate) fn push_scope(&mut self) {
        self.outer.push(self.top.clone());
    }

    /// The end of a scope (`popScope`): its local entries and erasures end with it.
    pub(crate) fn pop_scope(&mut self) {
        if let Some(level) = self.outer.pop() {
            self.top = level;
        }
    }

    /// An entry added with the attribute kind `scope`: a local one at the current level
    /// (`addLocalEntry`), a global or scoped one at every level (`addEntry`, `addScopedEntry`;
    /// the port does not follow the activation of a scoped entry's namespace, so a scoped
    /// entry counts everywhere, which only carries more). `ExtensionState.insert` (lines
    /// 97-102) puts it first and takes its constant out of `erased`.
    fn add_entry(
        &mut self,
        kind: Option<&Name>,
        (rule, elab): (KindRule, bool),
        decl: Option<Name>,
        scope: &AttrKind,
    ) {
        let local = matches!(scope, AttrKind::Local);
        let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut().filter(|_| !local));
        for level in levels {
            match kind {
                Some(kind) => level.by_kind.entry(kind.clone()).or_default().push(Entry {
                    rule: rule.clone(),
                    decl: decl.clone(),
                    elab,
                }),
                None => level.unknown_targets = true,
            }
            match &decl {
                Some(d) => {
                    level.erased.remove(&(d.clone(), elab));
                }
                None => level.unknown_decls = true,
            }
        }
    }

    /// The rules after one more command of the file (`stx`, a leaf of the tracker, elaborated in
    /// the namespace `curr_namespace`): the pattern kinds, `(kind := k)` and elaborator
    /// attributes of the command ([`crate::command::cmd_macro::rule_targets`]), the named kinds resolved by
    /// [`resolve_syntax_kind`] over `is_kind` (`isValidSyntaxNodeKind`). A name that does not
    /// resolve is Lean's error ("invalid syntax node kind") only when `is_kind` is exact; the
    /// port's `is_kind` reads the active kinds, so an unresolved name is kept as an unknown
    /// target. The constants of an `attribute […] f g` command are resolved by `consts.resolve`
    /// (`realizeGlobalConstNoOverloadWithInfo`: `None` when the name is not exactly one
    /// constant); its erasures of `command_elab` and `macro` entries are applied
    /// ([`OwnRules::erase`], `consts.is_own` saying which constants the file declared), and the
    /// returned value is [`Erasure::Unknown`] when one of them cannot be followed. A `macro`
    /// entry of a constant runs its compiled body ([`AttrConsts::imported_code`] for an
    /// import's).
    pub(crate) fn note_command(
        &mut self,
        stx: &Syntax,
        curr_namespace: &Name,
        is_kind: &dyn Fn(&Name) -> bool,
        quotations_as_data: bool,
        consts: &AttrConsts<'_>,
    ) -> Option<Erasure> {
        let (resolve, is_own, imported_code) =
            (consts.resolve, consts.is_own, consts.imported_code);
        let attribute_command = stx.is_of_kind(attribute_kind());
        // `attribute "[" sepBy1 (eraseAttr <|> attrInstance) ", " "]" many1 ident`
        // (`Lean/Parser/Command.lean`): the entries are added for every constant.
        let decls: Vec<Option<Name>> = if attribute_command {
            stx.get_arg(4)
                .get_args()
                .iter()
                .map(|id| id.is_ident().then(|| resolve(id.get_id())).flatten())
                .collect()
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
        for k in &targets.explicit_kinds {
            let resolved = resolve_syntax_kind(k, curr_namespace, None, is_kind);
            adds.push((resolved, targets.rules_elab, rules_scope.clone(), None));
        }
        let attributes: Vec<(Option<Name>, bool, AttrKind)> = targets
            .attributes
            .iter()
            .map(|a| {
                let scope = rule_attr_kind(a.scope, curr_namespace);
                let resolved = resolve_syntax_kind(
                    &a.kind,
                    curr_namespace,
                    Some(&a.default_namespace),
                    is_kind,
                );
                (resolved, a.elab, scope)
            })
            .collect();
        if !attribute_command {
            for (kind, elab, scope) in &attributes {
                adds.push((kind.clone(), *elab, scope.clone(), None));
            }
        }
        for (kind, elab, scope, decl) in adds {
            self.add_rule(kind, elab, scope, decl, None);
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
                if attr.get_id().eq_str("command_elab") {
                    Some(true)
                } else if attr.get_id().eq_str("macro") {
                    Some(false)
                } else {
                    None
                }
            })
            .collect();
        // An erasure of a constant without the entry throws (`ExtensionState.erase`, lines
        // 112-115): `elabCommand` logs it and the identifiers after it are not processed.
        let mut outcome = None;
        'decls: for decl in &decls {
            for (kind, elab, scope) in &attributes {
                // `attribute [macro k] f`: the entry runs the constant's body (the file's own
                // definition, else an import's).
                let code = match decl {
                    Some(d) if !*elab => self.code_of(d).or_else(|| imported_code(d)),
                    _ => None,
                };
                self.add_rule(kind.clone(), *elab, scope.clone(), decl.clone(), code);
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
    /// [`OwnRules::added`] and in force as the macro `code` when it is compiled, else as an
    /// opaque rule.
    fn add_rule(
        &mut self,
        kind: Option<Name>,
        elab: bool,
        scope: AttrKind,
        decl: Option<Name>,
        code: Option<Arc<MacroCode>>,
    ) {
        let rule = match &code {
            Some(c) if matches!(**c, MacroCode::Code { .. }) => KindRule::Code(c.clone()),
            _ => KindRule::Opaque,
        };
        self.added.push(AddedRule {
            kind: kind.clone(),
            elab,
            scope: scope.clone(),
            code,
            template: None,
        });
        self.add_entry(kind.as_ref(), (rule, elab), decl, &scope);
    }

    /// A definition of type `Macro` of the file (`constant`), compiled where it is defined.
    pub(crate) fn note_code(&mut self, constant: Name, code: MacroCode) {
        self.codes.push((constant, Arc::new(code)));
    }

    /// The compiled body of the file's definition `constant`, the newest first.
    fn code_of(&self, constant: &Name) -> Option<Arc<MacroCode>> {
        self.codes
            .iter()
            .rev()
            .find(|(c, _)| c == constant)
            .map(|(_, code)| code.clone())
    }

    /// The file's definitions of type `Macro`, in order.
    pub(crate) fn codes(&self) -> impl Iterator<Item = (&Name, &MacroCode)> + '_ {
        self.codes.iter().map(|(n, c)| (n, &**c))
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
        self.top.erased.insert(key);
        Erasure::Erased
    }

    /// The file's own macro entries of `kind` in force, newest first (`getEntries`: the table
    /// keeps the newest entry first, `ExtensionState.insert`, lines 97-102); `None` when an
    /// entry of an unknown kind may be among them. `newest_first` is `false` only under a
    /// planted fault.
    pub(crate) fn foreign_macros(&self, kind: &Name, newest_first: bool) -> Option<Vec<&KindRule>> {
        if self.top.unknown_targets {
            return None;
        }
        let mut macros: Vec<&KindRule> = self
            .top
            .entries_with(kind)
            .filter(|e| !e.elab)
            .map(|e| &e.rule)
            .collect();
        if newest_first {
            macros.reverse();
        }
        Some(macros)
    }

    /// What the file's own entries do with the command `stx` of a kind the file did not
    /// register, in Lean's order: `elabCommand` (`Lean/Elab/Command.lean`, lines 794-860)
    /// tries every macro (`expandMacroImpl?`, `Lean/Elab/Util.lean`, lines 160-170: the
    /// entries newest first, the file's before the imports' and the toolchain's, the next one
    /// on `unsupportedSyntax`) before any elaborator. The macros of the closed set are run
    /// here with the macro scope 0 (their expansion does not depend on its value, only the
    /// names in the tree do), to decide; the driver runs the one that expands again with
    /// Lean's scope.
    pub(crate) fn foreign_outcome(
        &self,
        kind: &Name,
        stx: &Syntax,
        newest_first: bool,
    ) -> ForeignOutcome {
        let Some(macros) = self.foreign_macros(kind, newest_first) else {
            return ForeignOutcome::Unknown { macro_first: true };
        };
        let has_elab = self.top.entries_with(kind).any(|e| e.elab);
        for (i, rule) in macros.iter().enumerate() {
            let KindRule::Code(code) = rule else {
                return ForeignOutcome::Unknown { macro_first: true };
            };
            match code.run(stx, &Name::anonymous(), 0) {
                Ok(crate::command::macro_code::CodeRun::Expanded(_)) => {
                    return ForeignOutcome::Expands(i)
                }
                Ok(crate::command::macro_code::CodeRun::Unsupported) => {}
                Err(_) => return ForeignOutcome::Unknown { macro_first: true },
            }
        }
        if has_elab {
            // The imports' and the toolchain's macros come next, then the file's newest
            // elaborator: Lean code the port does not run.
            return ForeignOutcome::Unknown { macro_first: false };
        }
        if macros.is_empty() {
            ForeignOutcome::NoRules
        } else {
            ForeignOutcome::AllDecline(macros.len())
        }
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
            code: None,
            template,
        });
        self.add_entry(Some(kind), (rule, elab), None, &scope);
    }

    /// The macros the entries from `from` on add (the `@[macro k]` attributes of one
    /// definition) are `code`: recorded for the summary, and the file's own rule of each such
    /// kind becomes [`KindRule::Code`] when `code` is compiled.
    pub(crate) fn attach_code(&mut self, from: usize, code: MacroCode) {
        let code = Arc::new(code);
        for r in self.added.iter_mut().skip(from) {
            if r.elab || r.code.is_some() {
                continue;
            }
            r.code = Some(code.clone());
            if let (Some(kind), MacroCode::Code { .. }) = (&r.kind, &*code) {
                let levels = std::iter::once(&mut self.top).chain(self.outer.iter_mut());
                for level in levels {
                    if let Some(rules) = level.by_kind.get_mut(kind) {
                        if let Some(last) = rules
                            .iter_mut()
                            .rev()
                            .find(|x| matches!(x.rule, KindRule::Opaque))
                        {
                            last.rule = KindRule::Code(code.clone());
                        }
                    }
                }
            }
        }
    }

    /// Every macro and elaborator entry the file added so far, in order.
    pub(crate) fn added(&self) -> &[AddedRule] {
        &self.added
    }

    /// The ONE entry of `macroAttribute` in force for the own kind `kind`, when it is a
    /// template or code of the closed set and no entry has an unknown target; the entries of
    /// `commandElabAttribute` are not asked. `elabCommand` asks the elaborators only when no
    /// macro expands (`expandMacroImpl?` first: `Lean/Elab/Command.lean`, lines 793-809), so
    /// an elaborator entry beside the kind's one macro does not change the expansion (rule
    /// R-3c of step S4w, part 3c, reads it for an entry an earlier part of the same command
    /// added; real Lean: `r3c_elab_in`).
    pub(crate) fn sole_macro(&self, kind: &Name) -> Option<&KindRule> {
        if self.top.unknown_targets {
            return None;
        }
        let mut macros = self.top.entries_with(kind).filter(|e| !e.elab);
        let first = macros.next()?;
        match (&first.rule, macros.next()) {
            (KindRule::Template(_) | KindRule::Code(_), None) => Some(&first.rule),
            _ => None,
        }
    }

    /// How a command of the own kind `kind` is elaborated.
    pub(crate) fn elaboration(&self, kind: &Name) -> OwnElaboration<'_> {
        let rules: Vec<&KindRule> = self.top.entries(kind).collect();
        let macro_like = rules
            .iter()
            .any(|r| matches!(r, KindRule::Template(_) | KindRule::Code(_)));
        let unknown = self.top.unknown_targets;
        match rules.as_slice() {
            [] if !unknown => OwnElaboration::NoElaborator,
            [KindRule::Template(m)] if !unknown => OwnElaboration::Template(m),
            [KindRule::Code(c)] if !unknown => OwnElaboration::Code(c),
            _ => OwnElaboration::Unknown { macro_like },
        }
    }
}
