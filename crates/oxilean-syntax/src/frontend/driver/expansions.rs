//! The macro step of `elabCommand` the driver gives the tracker ([`Expansions`]): split out of
//! the driver's module by content (step S4e); see the parent module for the rules.
//!
//! **The premise of the rules of the moment** (rule R-3c, step S4w, part 3c; worded in part
//! 3e): the OBSERVER's rules of the moment are Lean's entries in force at the node. Two
//! failures of that premise are known and open: a `local` rule behind `end_local_scope`
//! (entry S4w-44) and a `scoped` macro attribute given by code (entry S4w-45).

use super::*;
use crate::env::context::TextRead;

/// The macro step of `elabCommand` for the file's own command macros
/// ([`crate::command::cmd_macro`]): the commands of a kind whose only rule is the template of a
/// `macro` command are expanded, each expansion with a fresh macro scope in the command's
/// context ([`crate::frontend::hygiene`]): Lean's scope 3 for the top-level command, the driver's counter
/// for an expansion inside an expansion.
pub(super) struct Expansions {
    #[cfg(feature = "instrument-faults")]
    pub(super) disabled: bool,
    /// **The file's rules and command kinds OF THE MOMENT** (rule R-3c, step S4w, part 3c):
    /// the observer's, handed over behind every operation that can change them
    /// ([`Expansions::set_moment`]; a leaf, a scope pushed or popped), so that a node of the
    /// command is answered from the entries in force where the tracker reaches it, as
    /// `expandMacroImpl?` reads `macroAttribute.getEntries env` of that node's environment
    /// (`Lean/Elab/Util.lean`, lines 160-170; `Lean/Elab/Command.lean`, lines 793-794). Before
    /// the first operation: the state before the command. Real Lean: `r3c_not_in`,
    /// `r3c_not_list` (an earlier part's newer rule), `r3c_local_closed` (a local rule of a
    /// section an earlier part closed).
    pub(super) moment: std::sync::Mutex<Moment>,
    /// The file's rules at the command's start: what a kind's one macro was before the
    /// earlier parts ([`Expansions::own_elaboration`]).
    pub(super) start: Arc<OwnRules>,
    /// The planted fault `CodeMacrosNotRun`.
    #[cfg(feature = "instrument-faults")]
    pub(super) code_disabled: bool,
    /// The planted fault `ImportedTemplatesNotRun`.
    #[cfg(feature = "instrument-faults")]
    pub(super) templates_disabled: bool,
    /// The imports' rules (`None` under the fault `ImportedRulesIgnored`): their macros written
    /// as Lean code of the closed set are run ([`crate::frontend::cmdkinds::ImportedRules::imported_macro`]).
    pub(super) imported: Option<Arc<crate::frontend::cmdkinds::ImportedRules>>,
    /// The file's own entries for a kind it did not register are not tried (the planted fault
    /// `ForeignRulesIgnored`).
    pub(super) foreign_ignored: bool,
    /// `false` under the planted fault `ForeignMacrosOldestFirst`.
    pub(super) newest_first: bool,
    /// The command nodes `elabCommand` began so far in the command ([`ElabStep::Command`]):
    /// from the second on, a node is nested in the command (an expansion, or a rewrite of the
    /// tracker: `… in`, `mutual`, `expandNamespacedDeclaration`, …), and the leaves before it
    /// may have added or erased entries. Since part 3c of step S4w the rules read here are
    /// those of the moment ([`Expansions::moment`]); the check stays as it was (a named gap
    /// for a nested node of a kind the file did not register that has entries of the file).
    pub(super) commands: AtomicU64,
    /// The planted fault `NestedForeignUnchecked`: the nested-node check is off.
    #[cfg(feature = "instrument-faults")]
    pub(super) nested_unchecked: bool,
    /// The planted fault `ExpanderStartTemplateKept` (part 3e).
    #[cfg(feature = "instrument-faults")]
    pub(super) start_template_kept: bool,
    /// An earlier part of the command may have added a rule (an attribute, `macro_rules`, …):
    /// [`CommandExpander::rewrites`] reads this (step S4v, eighth run; real Lean:
    /// `pl_gen_rwsame`).
    pub(super) rules_added: std::sync::atomic::AtomicBool,
    /// The gap [`CommandExpander::expand_first`] found (read by the driver after the command).
    pub(super) gap: std::sync::Mutex<Option<StateGapCause>>,
    /// The quotation context (`<main module>.<idx>._hygCtx`, or the main module when the
    /// command has no source text); a carried command elaborated by `elabCommandTopLevel` has
    /// its own while it runs ([`ElabStep::TopLevelBegin`]).
    pub(super) quot_ctx: std::sync::Mutex<Name>,
    /// The quotation contexts `withInitQuotContext` gives the carried commands of the
    /// command's source that `elabCommandTopLevel` elaborates, by their source positions
    /// (computed by the driver in elaboration order, [`top_level_contexts`]).
    pub(super) carried_ctxs: Vec<(CarriedKey, Name)>,
    /// What an `elabCommandTopLevel` that began saved: the context and counter it restores
    /// (`None`: a carried command without source text, which changes nothing).
    pub(super) top_levels: std::sync::Mutex<Vec<Option<(Name, u64)>>>,
    /// The file is a `module` file (`#with_exporting` changes what a module file's command
    /// sees: not followed, [`CommandExpander::carried`] leaves it a leaf).
    pub(super) is_module: bool,
    /// The planted fault `CarriersNotFollowed`.
    #[cfg(feature = "instrument-faults")]
    pub(super) carriers_disabled: bool,
    /// Lean's `nextMacroScope` in the command ([`crate::frontend::hygiene::UNKNOWN_SCOPE`] once a step
    /// the port does not count has run).
    pub(super) next_scope: AtomicU64,
    /// The planted fault `MacroScopeNestedOffByOne`.
    #[cfg(feature = "instrument-faults")]
    pub(super) nested_off_by_one: bool,
    /// The number of expansions run so far in the command (the planted fault applies from the
    /// second on).
    pub(super) depth: AtomicU64,
    /// The planted fault `ImportedRulesAtTopOnly`.
    #[cfg(feature = "instrument-faults")]
    pub(super) imported_at_top_only: bool,
    /// The planted fault `ToolchainMacrosNotExpanded`.
    #[cfg(feature = "instrument-faults")]
    pub(super) toolchain_macros_disabled: bool,
}

impl CommandExpander for Expansions {
    fn expand(&self, stx: &Syntax, scope: &CommandScope) -> Option<Syntax> {
        self.expand_in(stx, scope, &std::collections::BTreeSet::new())
    }

    /// The file's own macro entries of a kind it did not register, newest first, before the
    /// imports' and the toolchain's (`expandMacroImpl?`, `Lean/Elab/Util.lean`, lines 160-170):
    /// each one tried takes a macro scope (`withFreshMacroScope`); the first that expands gives
    /// the expansion. When an entry the port cannot run is reached, nothing is expanded here
    /// ([`OwnRules::foreign_outcome`] names the gap in the driver).
    fn expand_first(
        &self,
        stx: &Syntax,
        _scope: &CommandScope,
        _active: &std::collections::BTreeSet<Name>,
    ) -> Option<Syntax> {
        let kind = stx.get_kind();
        if self.foreign_ignored || self.own_kinds().contains_key(&kind) {
            return None;
        }
        let rules = self.rules();
        // The planted faults that skip the file's macros leave the imports' question asked.
        #[cfg(feature = "instrument-faults")]
        if self.disabled || self.code_disabled {
            self.imported_rules_question(&kind, _active);
            return None;
        }
        let outcome = rules.foreign_outcome(&kind, stx, self.newest_first);
        #[cfg(feature = "instrument-faults")]
        let nested = !self.nested_unchecked && self.commands.load(Ordering::Relaxed) > 1;
        #[cfg(not(feature = "instrument-faults"))]
        let nested = self.commands.load(Ordering::Relaxed) > 1;
        if outcome == crate::frontend::rules::ForeignOutcome::NoRules {
            // No entry of the file is in force at this node. Where the command's START had
            // one (an earlier part erased it, or closed its scope), the landed gap of the
            // nested node stays: rule R-3c never makes a part more known than it was (real
            // Lean: `u_fun_foreign_in`, whose `… in` erases the entry: printed).
            let gone = nested
                && self.start.foreign_outcome(&kind, stx, self.newest_first)
                    != crate::frontend::rules::ForeignOutcome::NoRules;
            if gone {
                self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
                self.forget_scopes();
                return None;
            }
            self.imported_rules_question(&kind, _active);
            return None;
        }
        if nested {
            // Entries the leaves before it in the command may have changed: not known.
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
            self.forget_scopes();
            return None;
        }
        let tried = match outcome {
            crate::frontend::rules::ForeignOutcome::Expands(i) => i + 1,
            crate::frontend::rules::ForeignOutcome::AllDecline(n) => n,
            crate::frontend::rules::ForeignOutcome::NoRules => return None,
            crate::frontend::rules::ForeignOutcome::Unknown { .. } => {
                self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
                self.forget_scopes();
                return None;
            }
        };
        let macros = rules.foreign_macros(&kind, self.newest_first)?;
        for rule in macros.into_iter().take(tried) {
            let KindRule::Code(code) = rule else {
                return None;
            };
            let scope = self.fresh_scope(stx);
            match code.run(stx, &self.quot_ctx(), scope).ok()? {
                CodeRun::Expanded(s) => return Some(s),
                CodeRun::Unsupported => {}
            }
        }
        // Every own entry declined: the imports' entries come next.
        self.imported_rules_question(&kind, _active);
        None
    }

    fn elab_step(&self, step: ElabStep<'_>) {
        match step {
            ElabStep::Command(_) => {
                self.commands.fetch_add(1, Ordering::Relaxed);
                self.take_scopes(1);
            }
            ElabStep::MacrosTried { kind, expanding } => {
                let decls = crate::frontend::cmdkinds::toolchain_macro_decls(kind);
                let tried = match expanding {
                    None => Some(decls.len()),
                    Some(decl) => decls
                        .iter()
                        .position(|d| *d == Name::dotted(decl))
                        .map(|i| i + 1),
                };
                match tried {
                    Some(n) => self.take_scopes(u64::try_from(n).unwrap_or(u64::MAX)),
                    None => self.forget_scopes(),
                }
            }
            ElabStep::Elaborated(kind) => {
                if !adds_no_rule(kind) {
                    self.rules_added.store(true, Ordering::Relaxed);
                }
                if !crate::frontend::hygiene::elaborator_takes_no_scope(kind) {
                    self.forget_scopes();
                }
            }
            // `withInitQuotContext` (`Lean/Elab/Command.lean`, lines 894-912) of
            // `elabCommandTopLevel` (lines 925-930) on a carried command.
            ElabStep::TopLevelBegin(cmd) => {
                let key = carried_key(cmd);
                let ctx = self
                    .carried_ctxs
                    .iter()
                    .find(|(k, _)| key.is_some() && *k == key)
                    .map(|(_, c)| c.clone());
                let saved = match ctx {
                    Some(ctx) => {
                        let old_ctx = self.quot_ctx();
                        if let Ok(mut q) = self.quot_ctx.lock() {
                            *q = ctx;
                        }
                        let old_scope = self.next_scope.swap(
                            crate::frontend::hygiene::FIRST_FRONTEND_MACRO_SCOPE + 1,
                            Ordering::Relaxed,
                        );
                        Some((old_ctx, old_scope))
                    }
                    None => None,
                };
                if let Ok(mut t) = self.top_levels.lock() {
                    t.push(saved);
                }
            }
            ElabStep::TopLevelEnd => {
                let saved = self
                    .top_levels
                    .lock()
                    .ok()
                    .and_then(|mut t| t.pop())
                    .flatten();
                if let Some((ctx, scope)) = saved {
                    if let Ok(mut q) = self.quot_ctx.lock() {
                        *q = ctx;
                    }
                    self.next_scope.store(scope, Ordering::Relaxed);
                }
            }
        }
    }

    /// The carriers the step decides on ([`crate::frontend::decisions::Decision::Carrier`]):
    /// `#with_exporting` only outside `module` files (in a module file it changes what the
    /// carried command sees, which the port does not follow: the leaf's named gap).
    fn carried<'s>(&self, stx: &'s Syntax) -> Option<(&'s Syntax, bool)> {
        #[cfg(feature = "instrument-faults")]
        if self.carriers_disabled {
            return None;
        }
        let found = crate::frontend::decisions::carried(stx)?;
        if self.is_module && stx.get_kind() == Name::dotted("Lean.Parser.Command.withExporting") {
            return None;
        }
        Some(found)
    }

    fn rewrites(&self, stx: &Syntax, read: TextRead) -> Option<String> {
        let added = self.rules_added.load(Ordering::Relaxed);
        // An attribute of a declaration (`@[macro k] def f`) adds a rule for what follows it.
        if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.declaration"))
            && !stx.get_arg(0).get_arg(1).is_none()
        {
            self.rules_added.store(true, Ordering::Relaxed);
        }
        if added {
            return Some("a rule an earlier part of the same command may have added".to_string());
        }
        let foreign = match &self.imported {
            Some(imported) => foreign_rule(
                &self.rules(),
                &self.own_kinds(),
                imported,
                read == TextRead::Definition,
            ),
            None => None,
        };
        if foreign.is_some() {
            return foreign;
        }
        // For the parents the header (`optDeclSig`) and the `extends` clause: a macro in a binder
        // or an argument leaves the head of a parent as it is written, but can bind the local the
        // head then names (an auto-bound `h` it makes up: `extends h.Foo` is a field of `h`; real
        // Lean: `pl_gen_parentauto`). The fields come after the parents (`withParents`, then
        // `withFields`, `Lean/Elab/Structure.lean:1527-1528`; `pl_gen_fieldmac`).
        let structure = stx.get_arg(1);
        let header = [structure.get_arg(2), structure.get_arg(3)];
        let parts = if read == TextRead::Parents
            && structure.is_of_kind(&Name::dotted("Lean.Parser.Command.structure"))
        {
            &header[..]
        } else {
            std::slice::from_ref(&stx)
        };
        parts.iter().flat_map(|p| p.top_down(false)).find_map(|t| {
            let kind = t.get_kind();
            self.is_from_outside(&kind).then(|| {
                format!("a use of `{kind}`, whose macro or elaborator is not the toolchain's")
            })
        })
    }

    fn refused_block(&self, elems: &[Syntax]) {
        let may_expand = |e: &Syntax| {
            let kind = e.get_kind();
            kind != Name::dotted("Lean.Parser.Command.declaration")
                && (self.is_from_outside(&kind)
                    || !crate::frontend::cmdkinds::toolchain_macro_decls(&kind).is_empty()
                    || self.rules_added.load(Ordering::Relaxed)
                    || self.imported.as_ref().is_some_and(|i| {
                        foreign_rule(&self.rules(), &self.own_kinds(), i, false).is_some()
                    }))
        };
        if elems.iter().any(may_expand) {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(Name::dotted(
                "Lean.Parser.Command.mutual",
            )));
            self.forget_scopes();
        }
    }

    fn expand_in(
        &self,
        stx: &Syntax,
        _scope: &CommandScope,
        active: &std::collections::BTreeSet<Name>,
    ) -> Option<Syntax> {
        self.expand_entries(stx, active)
    }
}

/// The source positions of a carried command (`None` without source text).
pub(super) type CarriedKey = Option<(crate::syntax::BytePos, crate::syntax::BytePos)>;

/// The key of a carried command: its canonical source range.
pub(super) fn carried_key(cmd: &Syntax) -> CarriedKey {
    Some((cmd.get_pos(true)?, cmd.get_tail_pos(true)?))
}

/// The quotation contexts of the carried commands of `stx`'s source that `elabCommandTopLevel`
/// elaborates (`#guard_msgs in`, `#guard_panic in`), in elaboration order (a carrier's own
/// command first, then what it carries; `C₁ in C₂`: `C₁`, then `C₂`), each from
/// `withInitQuotContext` with the hash of the carried command's text and the contexts used so
/// far, which it extends (`usedQuotCtxts`, `Lean/Elab/Command.lean`, lines 894-905).
pub(super) fn top_level_contexts(
    main_module: &Name,
    stx: &Syntax,
    source: &str,
    used: &mut std::collections::BTreeSet<u64>,
    out: &mut Vec<(CarriedKey, Name)>,
) {
    if let Some((cmd, top_level)) = crate::frontend::decisions::carried(stx) {
        if top_level {
            if let Some((ctx, now)) =
                crate::frontend::hygiene::init_quot_context(main_module, cmd, source, used)
            {
                *used = now;
                out.push((carried_key(cmd), ctx));
            }
        }
        top_level_contexts(main_module, cmd, source, used, out);
    } else if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.in")) {
        top_level_contexts(main_module, stx.get_arg(0), source, used, out);
        top_level_contexts(main_module, stx.get_arg(2), source, used, out);
    }
}

/// Whether the elaborator of the command kind adds no macro or elaborator rule: the kinds the
/// decision table says have no effect, are carriers, or are followed by the tracker (the
/// attributes of a `declaration` are read by [`CommandExpander::rewrites`]; `attribute` adds
/// rules). Every other kind may add one.
fn adds_no_rule(kind: &Name) -> bool {
    use crate::frontend::decisions::Decision;
    match crate::frontend::decisions::decision(kind) {
        Some(Decision::NoEffect(_) | Decision::Carrier { .. }) => true,
        Some(Decision::Tracker(_)) => *kind != Name::dotted("Lean.Parser.Command.attribute"),
        _ => false,
    }
}

/// The first macro or elaborator rule from outside the toolchain that may be in force for a
/// toolchain kind (the rule's scope and its uses:
/// [`super::plain_checks`]'s `foreign_rule`, which calls this).
pub(super) fn foreign_rule(
    rules: &OwnRules,
    own_kinds: &HashMap<Name, Name>,
    imported: &crate::frontend::cmdkinds::ImportedRules,
    tactics: bool,
) -> Option<String> {
    for r in rules.added() {
        match &r.kind {
            None => return Some("a rule of the file whose kind is not named".to_owned()),
            Some(k) => {
                if own_kinds.contains_key(k)
                    || imported.registered_outside_toolchain(k)
                    || (!tactics && imported.is_toolchain_tactic_kind(k))
                {
                    continue;
                }
                return Some(format!("a rule of the file on `{k}`"));
            }
        }
    }
    imported.foreign_rule(tactics).map(str::to_owned)
}

/// The file's own rules and command kinds at one moment of a command ([`Expansions::moment`]).
pub(super) type Moment = (Arc<OwnRules>, Arc<HashMap<Name, Name>>);

impl Expansions {
    /// The observer's rules and kinds after its last operation (rule R-3c).
    pub(super) fn set_moment(&self, rules: &Arc<OwnRules>, own_kinds: &Arc<HashMap<Name, Name>>) {
        let moment = (rules.clone(), own_kinds.clone());
        match self.moment.lock() {
            Ok(mut m) => *m = moment,
            Err(e) => *e.into_inner() = moment,
        }
    }

    /// The file's rules of the moment.
    fn rules(&self) -> Arc<OwnRules> {
        match self.moment.lock() {
            Ok(m) => m.0.clone(),
            Err(e) => e.into_inner().0.clone(),
        }
    }

    /// The file's own command kinds of the moment.
    fn own_kinds(&self) -> Arc<HashMap<Name, Name>> {
        match self.moment.lock() {
            Ok(m) => m.1.clone(),
            Err(e) => e.into_inner().1.clone(),
        }
    }

    /// How a node of the own kind `kind` is elaborated by the rules of the moment `rules`
    /// (rule R-3c). A kind of the file is expanded only where its ONE macro of the command's
    /// start (a template or code of the closed set) is still its one entry of
    /// `macroAttribute` in force: a macro rule an earlier part of the command added beside it
    /// makes it `Unknown`, the node stays a leaf and the leaf names `MacroNotExpanded` (the
    /// port holds no form of a `macro_rules` rule it could match or run). An ELABORATOR entry
    /// that an earlier part added beside that macro does not change the answer:
    /// `elabCommand` asks the elaborators only when no macro expands
    /// (`Lean/Elab/Command.lean`, lines 793-809; real Lean: `r3c_elab_in`). The rule never
    /// answers MORE than the rules of the command's start did: where the two differ in any
    /// other way (an entry of the start is gone, a first macro came), the answer is `Unknown`.
    fn own_elaboration<'a>(&'a self, rules: &'a OwnRules, kind: &Name) -> OwnElaboration<'a> {
        let start = self.start.elaboration(kind);
        let now = rules.elaboration(kind);
        // The planted fault `ExpanderStartTemplateKept`: the start's template is kept where
        // the moment has no entry for the kind.
        #[cfg(feature = "instrument-faults")]
        if self.start_template_kept
            && matches!(
                (&start, &now),
                (OwnElaboration::Template(_), OwnElaboration::NoElaborator)
            )
        {
            return start;
        }
        let same = match (&start, &now) {
            (OwnElaboration::Template(a), OwnElaboration::Template(b)) => Arc::ptr_eq(a, b),
            (OwnElaboration::Code(a), OwnElaboration::Code(b)) => Arc::ptr_eq(a, b),
            (OwnElaboration::NoElaborator, OwnElaboration::NoElaborator)
            | (OwnElaboration::Unknown { .. }, OwnElaboration::Unknown { .. }) => true,
            (OwnElaboration::Template(a), OwnElaboration::Unknown { .. }) => {
                matches!(rules.sole_macro(kind), Some(KindRule::Template(b)) if Arc::ptr_eq(a, b))
            }
            (OwnElaboration::Code(a), OwnElaboration::Unknown { .. }) => {
                matches!(rules.sole_macro(kind), Some(KindRule::Code(b)) if Arc::ptr_eq(a, b))
            }
            _ => false,
        };
        if same {
            start
        } else {
            OwnElaboration::Unknown { macro_like: true }
        }
    }

    /// Whether the file or an import from outside the toolchain registered the kind.
    fn is_from_outside(&self, kind: &Name) -> bool {
        self.own_kinds().contains_key(kind)
            || self
                .imported
                .as_ref()
                .is_some_and(|i| i.registered_outside_toolchain(kind))
    }

    /// The imports' entries for a command node of `kind` that the file did not register, asked
    /// where the node is elaborated, nested or not (`elabCommand` tries the macro entries and
    /// then the elaborator entries of the environment for every command it elaborates,
    /// `Lean/Elab/Command.lean`, lines 774-851; findings A-F1, B3 and B4 of the S4d review):
    /// for a toolchain kind, an import's macro or elaborator in force; for a kind the port
    /// follows by hand ([`crate::frontend::ported`]) registered by its declaring module, an
    /// entry in force of any other module. The port does not run them here: the named gap
    /// (`MacroNotExpanded` when a macro is tried first, else `ElabCommandEffectUnknown`), with
    /// the macro scope counter unknown. A kind an import registered otherwise is the driver's
    /// (its leaf and [`CommandExpander::expand_in`]). The rules are those in force when the node
    /// is elaborated (`active`: the tracker's namespaces of the moment), so entries a command
    /// adds while it is elaborated can be asked here later ("live rules", the step after S4f).
    fn imported_rules_question(&self, kind: &Name, active: &std::collections::BTreeSet<Name>) {
        #[cfg(feature = "instrument-faults")]
        if self.imported_at_top_only && self.commands.load(Ordering::Relaxed) > 1 {
            return;
        }
        let Some(imported) = self.imported.as_ref() else {
            return;
        };
        let in_force = |ns: &Name| active.contains(ns);
        #[cfg(feature = "instrument-faults")]
        let ported_asked = !self.imported_at_top_only;
        #[cfg(not(feature = "instrument-faults"))]
        let ported_asked = true;
        let asked = match imported.registered_by_import(kind) {
            None => imported.may_have_rules(kind, &in_force),
            Some(module) => {
                ported_asked
                    && crate::frontend::ported::declaring_module(kind).as_ref() == Some(module)
                    && imported.may_have_rules_besides(kind, &in_force, module)
            }
        };
        if !asked {
            return;
        }
        let macro_first =
            imported.classify(kind, &in_force) == crate::frontend::cmdkinds::ImportedClass::Macro;
        self.set_gap(if macro_first {
            StateGapCause::MacroNotExpanded(kind.clone())
        } else {
            StateGapCause::ElabCommandEffectUnknown(kind.clone())
        });
        self.forget_scopes();
    }

    /// The quotation context in force.
    fn quot_ctx(&self) -> Name {
        self.quot_ctx
            .lock()
            .map(|q| q.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// [`CommandExpander::expand_in`]: the file's own entries of an own kind, else the
    /// imports' macro of the kind.
    fn expand_entries(
        &self,
        stx: &Syntax,
        active: &std::collections::BTreeSet<Name>,
    ) -> Option<Syntax> {
        #[cfg(feature = "instrument-faults")]
        if self.disabled {
            return None;
        }
        let kind = stx.get_kind();
        // The file's own rules are the newest; the imports' come after them (an import's macro
        // of a kind the file did not register: the file's own entries of such a kind were
        // tried first, `CommandExpander::expand_first`).
        // The rules of the moment (rule R-3c, `Expansions::own_elaboration`).
        let own_kind = self.own_kinds().contains_key(&kind);
        let rules = self.rules();
        let elaboration = if own_kind {
            self.own_elaboration(&rules, &kind)
        } else {
            OwnElaboration::NoElaborator
        };
        let code = match elaboration {
            OwnElaboration::Template(template) => {
                let scope = self.fresh_scope(stx);
                return template.expand(stx, &self.quot_ctx(), scope).ok();
            }
            OwnElaboration::Code(code) => code.clone(),
            OwnElaboration::NoElaborator if !own_kind => {
                let in_force = |ns: &Name| active.contains(ns);
                // No entry of the file or of an import for the kind is in force: the
                // toolchain's macro is the one `expandMacroImpl?` runs.
                let import_entries = self.imported.as_ref().is_some_and(|i| {
                    i.registered_by_import(&kind).is_some() || i.may_have_rules(&kind, &in_force)
                });
                if crate::frontend::toolchain_macros::is_ported(&kind) && !import_entries {
                    return self.toolchain_expansion(stx);
                }
                match self
                    .imported
                    .as_ref()?
                    .imported_macro(&kind, &in_force)
                    .ok()?
                {
                    ImportedMacro::Code(code) => code.clone(),
                    ImportedMacro::Template(template) => {
                        #[cfg(feature = "instrument-faults")]
                        if self.templates_disabled {
                            return None;
                        }
                        // `quoteSyntax`'s names take the quotation context and scope of the
                        // expansion (the importer's), as for the file's own templates.
                        let scope = self.fresh_scope(stx);
                        return template.expand(stx, &self.quot_ctx(), scope).ok();
                    }
                }
            }
            _ => return None,
        };
        // `expandMacroImpl?` runs the macro under `withFreshMacroScope`; the closed set makes
        // no name, so the scope only advances the counter.
        #[cfg(feature = "instrument-faults")]
        if self.code_disabled {
            return None;
        }
        let scope = self.fresh_scope(stx);
        match code.run(stx, &self.quot_ctx(), scope).ok()? {
            CodeRun::Expanded(s) => Some(s),
            // Declined: the driver answers Lean's outcome when no other entry is left
            // (`Effects`), else the named gap.
            CodeRun::Unsupported => None,
        }
    }

    /// The hand port of a toolchain macro ([`crate::frontend::toolchain_macros`]), run as
    /// `expandMacroImpl?` runs the toolchain's entry: under `withFreshMacroScope`
    /// (`Lean/Elab/Util.lean`, line 163), in the quotation context of the command; or of a
    /// toolchain elaborator that elaborates its quotation (`register_linter_set`), whose
    /// quotation takes the command's own macro scope. The macro's
    /// error and a shape the port does not expand leave the command a leaf (the driver names
    /// the gap `MacroNotExpanded`).
    fn toolchain_expansion(&self, stx: &Syntax) -> Option<Syntax> {
        #[cfg(feature = "instrument-faults")]
        if self.toolchain_macros_disabled {
            return None;
        }
        // An elaborator's quotation takes the macro scope `elabCommand` took for the command
        // (`ElabStep::Command`); a macro's, `expandMacroImpl?`'s fresh one.
        let scope = if crate::frontend::toolchain_macros::is_elaborator(&stx.get_kind()) {
            self.current_scope()
        } else {
            self.fresh_scope(stx)
        };
        crate::frontend::toolchain_macros::expand(stx, &self.quot_ctx(), scope).ok()
    }

    /// The macro scope in force: the one the last `withFreshMacroScope` took (the counter's
    /// value before it), [`crate::frontend::hygiene::UNKNOWN_SCOPE`] when the counter is
    /// unknown.
    fn current_scope(&self) -> u64 {
        let s = self.next_scope.load(Ordering::Relaxed);
        if s == crate::frontend::hygiene::UNKNOWN_SCOPE {
            s
        } else {
            s.saturating_sub(1)
        }
    }

    /// Records the first gap of the command found while expanding.
    fn set_gap(&self, cause: StateGapCause) {
        if let Ok(mut gap) = self.gap.lock() {
            gap.get_or_insert(cause);
        }
    }

    /// The macro scope of an expansion: `expandMacroImpl?`'s `withFreshMacroScope` for the
    /// entry that runs (`Lean/Elab/Util.lean`, line 163), Lean's `nextMacroScope` as the steps
    /// before it in the command took them ([`ElabStep`]); [`crate::frontend::hygiene::UNKNOWN_SCOPE`]
    /// once a step the port does not count has run.
    fn fresh_scope(&self, _stx: &Syntax) -> u64 {
        let depth = self.depth.fetch_add(1, Ordering::Relaxed);
        let scope = self.next_scope.load(Ordering::Relaxed);
        self.take_scopes(1);
        #[cfg(feature = "instrument-faults")]
        if self.nested_off_by_one && depth >= 1 && scope != crate::frontend::hygiene::UNKNOWN_SCOPE
        {
            return scope + 1;
        }
        let _ = depth;
        scope
    }

    /// `n` scopes taken (nothing once the counter is unknown).
    fn take_scopes(&self, n: u64) {
        // One command is elaborated by one thread: a load and a store suffice.
        let s = self.next_scope.load(Ordering::Relaxed);
        if s != crate::frontend::hygiene::UNKNOWN_SCOPE {
            let next = s
                .saturating_add(n)
                .min(crate::frontend::hygiene::UNKNOWN_SCOPE - 1);
            self.next_scope.store(next, Ordering::Relaxed);
        }
    }

    /// A step whose scopes the port does not count: the counter is unknown for the rest of
    /// the command.
    fn forget_scopes(&self) {
        self.next_scope
            .store(crate::frontend::hygiene::UNKNOWN_SCOPE, Ordering::Relaxed);
    }
}

/// Whether an identifier of `stx` carries the scope [`crate::frontend::hygiene::UNKNOWN_SCOPE`].
pub(super) fn has_unknown_scope_ident(stx: &Syntax) -> bool {
    if stx.is_ident() {
        return crate::frontend::hygiene::has_unknown_scope(stx.get_id());
    }
    stx.get_args().iter().any(has_unknown_scope_ident)
}
