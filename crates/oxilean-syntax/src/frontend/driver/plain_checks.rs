//! The consumers of the plain elaboration context ([`crate::frontend::plain`], step S4n) in
//! the observer [`Effects`]: every decision of the driver that depends on what Lean's
//! elaboration does consults [`plain_elaboration`] here.
//!
//! The consumers (found from the code; each named at its call):
//! - E1, a declaration whose constants the handler enters or evaluates
//!   ([`Effects::section_var_doubt`]: its constants are not entered, a registration it makes is
//!   a gap);
//! - E2, a command whose handler registers parsers, categories, aliases or constants that a
//!   toolchain elaborator generates and elaborates (`syntax`, `declare_syntax_cat`, `macro`,
//!   `notation`, mixfix, `binder_predicate`, `elab`, Batteries' `alias`, …): the gap before
//!   the effect is applied ([`Effects::generating_not_plain`]);
//! - E3, a rule the command adds whose right side the port reads (`macro`, `notation`, mixfix,
//!   `macro_rules`, `@[macro]`): the same, with names (channel N) looked at
//!   ([`Effects::generating_not_plain`] for the definers, [`Effects::rule_not_plain`] for the
//!   rules `note_command` adds);
//! - entry 1, the consumer rule: "unknown parser" about a declared candidate that the constant
//!   table lacks and that is not certainly no parser ([`Effects::undecided_parser_name`]);
//! - entry 4, the instances every command makes, recorded after its own decisions
//!   ([`Effects::note_instances`]) and read by every decision above through
//!   [`Effects::plain`];
//! - entry 5 (a), the modifiers and attributes of a declaration whose effect evaluates a parser
//!   (`what_runs_not_text`, through [`Effects::plain_with`] in `effects.rs`); entry 5 (b), the
//!   options of the leaf's scope (`Effects::option_off_list`, read by every decision); entry
//!   5 (c) is decided inside the evaluator (`command::pdef::elab`, `single_candidate`).

use super::effects::Effects;
use super::*;
use crate::command::outcome::UnknownParser;
use crate::frontend::plain::{
    plain_elaboration, ElabDecision, PlainChecks, PlainCondition, PlainContext,
};
use crate::syntax::Preresolved;

impl Effects<'_> {
    /// The branches of the predicate the planted faults leave on.
    fn plain_checks(&self) -> PlainChecks {
        #[cfg(feature = "instrument-faults")]
        {
            PlainChecks {
                local_instances: self.frontend.fault != Some(FrontendFault::LocalInstancesIgnored),
                names: true,
                hidden_uses: true,
                foreign_rules: self.frontend.fault != Some(FrontendFault::ForeignRulesIgnored),
                foreign_instances: self.frontend.fault
                    != Some(FrontendFault::ForeignInstancesIgnored),
                what_runs: self.frontend.fault != Some(FrontendFault::WhatRunsIgnored),
                options: self.frontend.fault != Some(FrontendFault::OptionsIgnored),
            }
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            PlainChecks::default()
        }
    }

    /// The predicate for `decision` on `cmd`, with the section variables in scope at the
    /// innermost command of the top-level one (`variable … in` prefixes included).
    ///
    /// Under the opt-in Assumed ([`Frontend::assume_user_code`]) a foreign rule (entry 3) or a
    /// foreign instance (entry 4) is code from outside the toolchain the caller chose to trust:
    /// for the decisions E2 to E4, whose undecided outcome is a gap, the cause is passed over
    /// (`AssumedUserCode::ForeignRule`, `AssumedUserCode::ForeignInstance`) and the decision is
    /// taken as if no such rule or instance were in force. Not inside the predicate for E1: an
    /// undecided definition without a registration is no gap but a constant in doubt (not
    /// entered), in both modes, so the opt-in computes the same state as the plain run (S4j's
    /// rule; instance 2 of step S4n measured that passing over at E1 made 2,032 rows known
    /// without the opt-in assumed with it). A definition in doubt that REGISTERS a parser is
    /// the gap E1 (`effects.rs`): under the opt-in a foreign rule or instance makes that gap an
    /// assumed row and the registration is applied (instance 3, `pl_inst_attrp`); known rows
    /// stay the same in both modes. Every other condition is Lean's elaboration the port
    /// cannot show, never assumed.
    pub(super) fn plain(
        &mut self,
        decision: ElabDecision,
        cmd: &Syntax,
    ) -> Result<(), PlainCondition> {
        self.plain_with(decision, cmd, None)
    }

    /// [`Effects::plain`] with the modifier or attribute of a definition that is off the
    /// allow-list of entry 5 (a) ([`crate::frontend::plain::what_runs_not_text`]).
    pub(super) fn plain_with(
        &mut self,
        decision: ElabDecision,
        cmd: &Syntax,
        what_runs: Option<String>,
    ) -> Result<(), PlainCondition> {
        let mut context = PlainContext {
            vars: self.vars_here(),
            foreign_rule: self.foreign_rule(decision == ElabDecision::Generated),
            foreign_instance: self.foreign_instance(),
            what_runs,
            option: self.option_off_list.clone(),
        };
        let checks = self.plain_checks();
        let pass_over = self.frontend.assumes_user_code() && decision != ElabDecision::Definition;
        loop {
            match plain_elaboration(decision, cmd, &context, checks) {
                Err(c @ PlainCondition::ForeignRule { .. }) if pass_over => {
                    self.not_plain_gap(c, "entry 3");
                    context.foreign_rule = None;
                }
                Err(c @ PlainCondition::ForeignInstance { .. }) if pass_over => {
                    self.not_plain_gap(c, "entry 4");
                    context.foreign_instance = None;
                }
                other => return other,
            }
        }
    }

    /// The section variables in scope at the leaf being handled, with channel I decided there
    /// ([`Effects::leaf_vars`], the top of the stack the scope operations moved: rule G2-2).
    /// Where no leaf was entered yet the stack is the one before the command, and the written
    /// `… in` prefixes of the top-level command are read on top of it (no caller is in that
    /// place today: every one is reached from [`ScopeObserver::leaf`]).
    pub(super) fn vars_here(&self) -> crate::command::pdef::vars::ScopeVars {
        self.leaf_vars
            .clone()
            .unwrap_or_else(|| self.state.section_vars.at_innermost(self.top))
    }

    /// **Channel I with the class table** (step S4p, entry 2): the section variables in scope at
    /// the leaf, whose `local_instance` is decided in the leaf's scope `scope` by `isClass?` as
    /// Lean answers it when it elaborates the variables again at this command
    /// (`runTermElabM`, `Lean/Elab/Command.lean:1065-1092`; `withNewFVar`,
    /// `Lean/Meta/Basic.lean:2037-2041`): a variable whose written type's head identifier
    /// resolves, every candidate, to the same kind of thing: a constant declared only by
    /// toolchain modules that the class table shows no class whatever its arguments
    /// ([`crate::frontend::classes::ClassTable::application_is_no_class`]) is no local instance.
    /// The wide side stays for the rest: a head of the file or of a module outside the
    /// toolchain (user heads: their class declarations are not read yet), an identifier that
    /// resolves to nothing (Lean's auto-bound implicit), a dotted name with fields, every
    /// form without an identifier head; and for every head after an `attribute [class]` of
    /// the file or in an importer of a module outside the toolchain (`addClass` makes any
    /// inductive type or axiom a class, a toolchain one too, and the summaries do not record
    /// it). Real Lean: `handover/w11-s4p-work/probes/entry2/SvLocal.lean` (the local instances
    /// Lean makes) and the fixtures `pl_var_*`.
    pub(super) fn classified_vars(
        &self,
        scope: &CommandScope,
    ) -> crate::command::pdef::vars::ScopeVars {
        // Rule G2-2 (step S4w, part B): called at a leaf's entry, where the scope operations
        // before the leaf have moved the stack already (the section of `… in` with its
        // `variable` prefix, a `section` or `variable` a macro made): the variables in scope are
        // the top of the stack, and reading the written prefixes again would count them twice.
        let vars = self.state.section_vars.innermost();
        #[cfg(feature = "instrument-faults")]
        let vars = if self.frontend.fault == Some(FrontendFault::SectionVarsOuterOnly) {
            self.state.section_vars.at_innermost(self.top)
        } else {
            vars
        };
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::VarHeadsNoClass) {
            return vars.classified(&|_| true);
        }
        if self.state.class_attribute_by_hand.is_some()
            || self.state.imported_rules.outside_toolchain().is_some()
        {
            return vars;
        }
        let Some(table) = crate::frontend::classes::toolchain() else {
            return vars;
        };
        let decls = self.state.scopes.declarations();
        let graph = self.frontend.source.toolchain().graph();
        let no_class = |id: &Name| -> bool {
            let found = crate::env::resolve_global_name(
                decls,
                &scope.curr_namespace,
                &scope.open_decls,
                id,
            );
            !found.is_empty()
                && found.iter().all(|(c, fields)| {
                    let modules = decls.declaring_modules(c);
                    fields.is_empty()
                        && !modules.is_empty()
                        && modules
                            .iter()
                            .all(|m| m.as_ref().is_some_and(|m| graph.get(m).is_some()))
                        && table.application_is_no_class(c)
                })
        };
        vars.classified(&no_class)
    }

    /// **Entry 4**: the first instance from outside the toolchain in force whose conclusion is
    /// not shown harmless ([`crate::frontend::instances`]): the file's own (from its command
    /// on), else the import closure's
    /// ([`crate::frontend::cmdkinds::ImportedRules::foreign_instance`]).
    fn foreign_instance(&self) -> Option<String> {
        self.state.own_foreign_instance.clone().or_else(|| {
            self.state
                .imported_rules
                .foreign_instance()
                .map(str::to_owned)
        })
    }

    /// **Entry 4 at a command of the file**: records the structures, inductive types and
    /// classes it declares ([`FrontendState::own_user_types`], exported to importers) and the
    /// first instance it makes whose conclusion is not shown harmless
    /// ([`FrontendState::own_foreign_instance`], exported).
    pub(super) fn note_instances(&mut self, stx: &Syntax, scope: &CommandScope) {
        if self.state.class_attribute_by_hand.is_none() {
            self.state.class_attribute_by_hand =
                crate::frontend::instances::class_attribute_by_hand(stx);
        }
        let innermost = self.frontend.registry.innermost(stx);
        let mut types: Vec<Name> = Vec::new();
        for d in crate::env::context::declared_names(innermost) {
            if d.structure_like != crate::env::context::StructureLike::No && !d.name.is_anonymous()
            {
                types.push(own_decl_name(&scope.curr_namespace, &d.name));
            }
        }
        if !types.is_empty() {
            let mut set = (*self.state.own_user_types).clone();
            set.extend(types.iter().cloned());
            self.state.own_user_types = Arc::new(set);
            let mut log = (*self.state.exports).clone();
            log.note_user_types(&types);
            self.state.exports = Arc::new(log);
        }
        let found = {
            let decls = self.state.scopes.declarations();
            let own = &self.state.own_user_types;
            let imported = &self.state.imported_rules;
            let user_type = |id: &Name| -> bool {
                let found = crate::env::resolve_global_name(
                    decls,
                    &scope.curr_namespace,
                    &scope.open_decls,
                    id,
                );
                !found.is_empty()
                    && found.iter().all(|(c, fields)| {
                        fields.is_empty() && (own.contains(c) || imported.is_user_type(c))
                    })
            };
            // S4p: the toolchain class an identifier names (every candidate the same constant,
            // a class of the shipped table).
            let toolchain_class = |id: &Name| -> Option<Name> {
                let found = crate::env::resolve_global_name(
                    decls,
                    &scope.curr_namespace,
                    &scope.open_decls,
                    id,
                );
                let (first, _) = found.first()?;
                let same = found
                    .iter()
                    .all(|(c, fields)| fields.is_empty() && c == first);
                let table = crate::frontend::classes::toolchain()?;
                (same
                    && !own.contains(first)
                    && !imported.is_user_type(first)
                    && table.is_class(first))
                .then(|| first.clone())
            };
            // S4q (finding C1): a toolchain instance counts for the narrowing when a module of
            // the file's set declares it ([`crate::frontend::classes::exported_closure`]).
            let modules = &self.state.narrowing_modules;
            #[cfg(feature = "instrument-faults")]
            let closure_ignored =
                self.frontend.fault == Some(FrontendFault::NarrowingClosureIgnored);
            #[cfg(not(feature = "instrument-faults"))]
            let closure_ignored = false;
            let instance_in_force = |inst: &str| -> bool {
                closure_ignored
                    || Name::from_lean_string(inst).is_ok_and(|n| {
                        decls
                            .declaring_modules(&n)
                            .iter()
                            .any(|m| m.as_ref().is_some_and(|m| modules.contains(m)))
                    })
            };
            let var_names = self.vars_here().names;
            crate::frontend::instances::instances_not_shown_harmless(
                stx,
                &crate::frontend::instances::InstanceScope {
                    user_type: &user_type,
                    toolchain_class: &toolchain_class,
                    var_names: &var_names,
                    instance_in_force: &instance_in_force,
                    size_of_in_env: decls.contains(&Name::mk_simple("SizeOf")),
                    #[cfg(feature = "instrument-faults")]
                    erasures_ignored: self.frontend.fault
                        == Some(FrontendFault::InstanceErasureIgnored),
                    #[cfg(feature = "instrument-faults")]
                    argument_heads: self.frontend.fault
                        == Some(FrontendFault::ArgumentHeadsHarmless),
                    #[cfg(feature = "instrument-faults")]
                    class_table_ignored: self.frontend.fault
                        == Some(FrontendFault::ClassTableIgnored),
                    #[cfg(feature = "instrument-faults")]
                    size_of_dropped: self.frontend.fault
                        == Some(FrontendFault::SizeOfNarrowingDropped),
                },
            )
        };
        if found.is_empty() {
            return;
        }
        let described: Vec<String> = found
            .into_iter()
            .map(|i| format!("{i} of the file"))
            .collect();
        if self.state.own_foreign_instance.is_none() {
            self.state.own_foreign_instance = described.first().cloned();
        }
        let mut log = (*self.state.exports).clone();
        log.note_foreign_instances(&described);
        self.state.exports = Arc::new(log);
    }

    /// **Entry 3**: the first macro or elaborator rule from outside the toolchain that may be
    /// in force for a toolchain kind (`elabCommand` and the term elaborator expand the macros
    /// in force on every piece of syntax they elaborate, also on what a toolchain elaborator
    /// generated, `Lean/Elab/Command.lean` `elabCommand`, `Lean/Elab/Term.lean`
    /// `elabTermAux`; real Lean on `pl_rule_term`, `pl_rule_decl`, `pl_deriv_cmd`,
    /// `pl_deriv_clause`): a rule of the file whose kind the file did not register and no
    /// import outside the toolchain registers (or whose kind the port cannot name), or such a
    /// rule of an import ([`crate::frontend::cmdkinds::ImportedRules::foreign_rule`]). The
    /// simplest sound form: in force from the rule's command on, whatever its scope (a local
    /// rule after its `end` counts too: the wide side). Without `tactics`, a toolchain kind of
    /// `tactic` or `conv` does not count: the quotations of `Lean/Elab/Syntax.lean`,
    /// `Notation.lean`, `Macro.lean`, `MacroRules.lean` and `Mixfix.lean` hold no `by`, and the
    /// port's evaluator refuses a parser body with `by` ("parser term of kind byTactic"), so
    /// no tactic block occurs in what E1 to E3 elaborate (`pl_rule_tactic`: Lean registers). For
    /// E4 every category counts: a deriving handler may generate tactic blocks.
    fn foreign_rule(&self, tactics: bool) -> Option<String> {
        expansions::foreign_rule(
            &self.state.own_rules,
            &self.state.own_kinds,
            &self.state.imported_rules,
            tactics,
        )
    }

    /// **E4 at a command of the file** (step S4n, entry 3; finding C7): a `deriving` command or
    /// a declaration with a `deriving` clause runs toolchain handlers that elaborate commands
    /// they generate; with a foreign rule in force (any category) the state after it is
    /// undecided, whatever the measured kind answer says. Only the conditions that change WHICH
    /// commands Lean elaborates count here ([`ElabDecision::Generated`], instance 4): the
    /// toolchain's handlers generate declarations only, so instances, options and section
    /// variables change what they elaborate to, never the parser state (`pl_deriv_inst`).
    pub(super) fn generated_not_plain(&mut self, stx: &Syntax) -> Option<PlainCondition> {
        if !has_deriving(stx) {
            return None;
        }
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::E4AllConditions) {
            return self.plain(ElabDecision::Generating, stx).err();
        }
        self.plain(ElabDecision::Generated, stx).err()
    }

    /// The gap of a decision that is not plain.
    pub(super) fn not_plain_gap(&mut self, condition: PlainCondition, decision: &'static str) {
        self.set_gap(StateGapCause::ContextNotPlain {
            condition,
            decision,
        });
    }

    /// Whether the planted fault `GeneratingUnchecked` is set.
    fn generating_unchecked(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault == Some(FrontendFault::GeneratingUnchecked)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// **E2 and E3 at a command the registry handled that is not a declaration**: when its
    /// effect registers anything or it defines a rule (`macro`, `notation`, mixfix,
    /// `binder_predicate`, `elab`), the condition that makes it undecided (a rule definer's
    /// right side is read with names, channel N; every generated definition under local
    /// instances, channel I). `None`: plain, or nothing to decide.
    pub(super) fn generating_not_plain(
        &mut self,
        innermost: &Syntax,
        e: &CommandEffect,
        rule_definer: bool,
    ) -> Option<(PlainCondition, &'static str)> {
        if self.generating_unchecked()
            || innermost.is_of_kind(&Name::dotted("Lean.Parser.Command.declaration"))
        {
            return None;
        }
        if rule_definer {
            if let Err(c) = self.plain(ElabDecision::Template, innermost) {
                return Some((c, "E3"));
            }
        }
        let registers = !e.parsers.is_empty()
            || !e.categories.is_empty()
            || !e.aliases.is_empty()
            || !e.constants.is_empty();
        if registers || rule_definer {
            if let Err(c) = self.plain(ElabDecision::Generating, innermost) {
                return Some((c, "E2"));
            }
        }
        None
    }

    /// **E3 at a rule `note_command` added** (`macro_rules`, `elab_rules`, `attribute
    /// [macro k]`, a `@[macro k]` definition): the generated rule function is elaborated with
    /// the section variables (finding C2: a variable named like `mkIdent` makes Lean's
    /// `[macro]` attribute fail).
    ///
    /// Computed BEFORE the command's rules are noted (`rule_not_plain_before`): a rule is not
    /// in force for its own elaboration, so the foreign rules counted are the earlier ones.
    pub(super) fn rule_not_plain_before(&self, stx: &Syntax) -> Option<PlainCondition> {
        if self.generating_unchecked() {
            return None;
        }
        let context = PlainContext {
            vars: self.vars_here(),
            foreign_rule: self.foreign_rule(false),
            foreign_instance: self.foreign_instance(),
            what_runs: None,
            option: self.option_off_list.clone(),
        };
        plain_elaboration(ElabDecision::Template, stx, &context, self.plain_checks()).err()
    }

    /// **The consumer rule** (step S4n, entry 1; findings C3, C4): the declared constant that
    /// the item `item` of Lean's "unknown parser" error resolves to (`resolveGlobalName` in the
    /// command's scope, over the file's and the imported declarations) when the constant table
    /// lacks it and it is not certainly no parser: of the file, unless its written type rules
    /// a parser out (`not_parsers`, step S4l); of a module outside the toolchain, always (the
    /// declaration set does not hold the type); a name only the toolchain declares is no parser
    /// (the grammar data lists every parser constant of the toolchain).
    ///
    /// Asked are the name with the macro scopes it has in the command (what the template that
    /// writes the item declares has them too: step S4w, part B, entry S4w-93; real Lean:
    /// `p11_unread_item`), the constants a quotation recorded at it, and, wider than Lean, the
    /// name without its scopes.
    pub(super) fn undecided_parser_name(
        &self,
        item: &UnknownParser,
        scope: &CommandScope,
    ) -> Option<Name> {
        let plain = item.ident.erase_macro_scopes();
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::ConsumerRuleIgnored) {
            return self.section_var_doubt_name(&plain, scope);
        }
        let named = [&plain, &item.ident]
            .into_iter()
            .find_map(|id| self.undecided_constant_named(id, scope));
        let recorded = || item.recorded.iter();
        named.or_else(|| {
            recorded()
                .find(|c| self.undecided_parser_constant(c))
                .cloned()
        })
    }

    /// The consumer rule for a command whose items all name a parser the port knows (step S4w,
    /// part B, entry S4w-94; real Lean: `p11_unread_beside`), and for one the port refuses though
    /// it knows them all (an alias without its arguments: `p11_arity_alias`): an item whose name
    /// denotes an undecided constant besides. Lean then has two parsers of the name ("ambiguous
    /// parser"), or takes the constant where the port goes on to an alias
    /// (`resolveParserNameCore`, `Lean/Parser/Extension.lean`, lines 794-826). Not asked where
    /// Lean does not come to the constants of the name: a recorded parser and a category stand
    /// before them.
    pub(super) fn undecided_item(&self, command: &Syntax, scope: &CommandScope) -> Option<Name> {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::ConsumerRuleIgnored) {
            return None;
        }
        let categories = self.state.parser_ext.top().categories();
        let recorded = |p: &Preresolved| match p {
            Preresolved::Decl(c, fields) => fields.is_empty() && self.state.consts.get(c).is_some(),
            _ => false,
        };
        crate::command::macro_cmd::named_items(command)
            .into_iter()
            .filter(|id| !id.preresolved.iter().any(recorded))
            .filter(|id| !categories.contains_key(&id.val.erase_macro_scopes()))
            .find_map(|id| self.undecided_constant_named(&id.val, scope))
    }

    /// The first undecided constant among those the identifier `id` denotes in `scope`.
    fn undecided_constant_named(&self, id: &Name, scope: &CommandScope) -> Option<Name> {
        let decls = self.state.scopes.declarations();
        let (ns, opens) = (&scope.curr_namespace, &scope.open_decls);
        let found = crate::env::resolve_global_name(decls, ns, opens, id);
        found.into_iter().find_map(|(c, fields)| {
            (fields.is_empty() && self.undecided_parser_constant(&c)).then_some(c)
        })
    }

    /// Whether the port cannot tell that the declared constant `c` is, or is no, parser.
    pub(super) fn undecided_parser_constant(&self, c: &Name) -> bool {
        if self.state.consts.get(c).is_some() {
            return false;
        }
        let decls = self.state.scopes.declarations();
        let source = &self.frontend.source;
        decls.declaring_modules(c).iter().any(|m| match m {
            None => !self.state.not_parsers.contains(c),
            Some(m) => !source.is_toolchain_module(m),
        })
    }

    /// The rule of step S4m alone (the planted fault `ConsumerRuleIgnored`): only a name in
    /// doubt for its section variables.
    #[cfg(feature = "instrument-faults")]
    fn section_var_doubt_name(&self, id: &Name, scope: &CommandScope) -> Option<Name> {
        let decls = self.state.scopes.declarations();
        crate::env::resolve_global_name(decls, &scope.curr_namespace, &scope.open_decls, id)
            .into_iter()
            .find_map(|(c, f)| {
                (f.is_empty() && self.state.section_var_doubts.contains(&c)).then_some(c)
            })
    }
}

/// The full name of a declared name as written in the namespace `ns` (`_root_` dropped).
fn own_decl_name(ns: &Name, written: &Name) -> Name {
    match written.components().first() {
        Some(crate::name::NameComponent::Str(s)) if &**s == "_root_" => {
            let mut out = Name::anonymous();
            for c in written.components().iter().skip(1) {
                out = match c {
                    crate::name::NameComponent::Str(s) => Name::mk_str(&out, s),
                    crate::name::NameComponent::Num(n) => Name::mk_num(&out, *n),
                };
            }
            out
        }
        _ => ns.append(written),
    }
}

/// Whether the command is the `deriving instance` command or holds a `deriving` clause (a
/// `Lean.Parser.Command.derivingClass` node, `optDeriving` of `inductive` and `structure`).
pub(super) fn has_deriving(stx: &Syntax) -> bool {
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        let kind = t.get_kind().to_string();
        if kind == "Lean.Parser.Command.deriving" || kind == "Lean.Parser.Command.derivingClass" {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}
