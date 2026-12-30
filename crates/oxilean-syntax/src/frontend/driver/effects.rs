//! The observer that applies a command's effect to the driver's snapshot ([`Effects`]): split
//! out of the driver's module by content (step S4e); see the parent module for the rules.

mod leaf;

use super::expansions::has_unknown_scope_ident;
use super::template_site::{TemplateSite, MAY_BE_GENERATED, MAY_BE_LOCAL};
use super::*;
use crate::command::cmd_macro::TemplateError;
use crate::command::env::CommandEnv;
use crate::env::context::{may_name_local, no_global_answer};

/// The kinds of command that define a command kind together with its macro (class 2 of the
/// no-handler rule): `macro`, `notation` and the mixfix commands. A kind registered by `syntax`
/// gets its meaning from a later `macro_rules` or `elab_rules`.
fn is_macro_definer(kind: &Name) -> bool {
    const MACRO_DEFINERS: [&str; 3] = [
        "Lean.Parser.Command.macro",
        "Lean.Parser.Command.notation",
        "Lean.Parser.Command.mixfix",
    ];
    MACRO_DEFINERS.iter().any(|k| *kind == Name::dotted(k))
}

/// The constants one handler of a command declared.
pub(super) struct HandlerConstants {
    /// The kind of the command the handler ran on.
    pub(super) kind: Name,
    pub(super) constants: Vec<Name>,
    /// An earlier part of the same command declares a constant (`a b` of one macro, `… in …`).
    pub(super) later_part: bool,
}

/// The observer that applies a command's scope operations to the snapshot.
pub(super) struct Effects<'a> {
    pub(super) frontend: &'a Frontend,
    /// The command's top node.
    pub(super) top: &'a Syntax,
    pub(super) state: &'a mut FrontendState,
    pub(super) step: u32,
    /// The number of the scope operation that adds entries, within the command (the tier's
    /// `activation` field: activations and registrations in the order they happen).
    pub(super) seq: u32,
    pub(super) gap: Option<StateGapCause>,
    /// The user-code causes passed over under [`Frontend::assume_user_code`] (step S4j).
    pub(super) assumed: Vec<crate::frontend::AssumedUserCode>,
    pub(super) texts: Vec<String>,
    /// The constants the handlers of this command declared, for the tracker
    /// (`ContextTracker::enter_handler_constants`).
    pub(super) declared: Vec<HandlerConstants>,
    /// How many of `declared` the tracker was handed already
    /// ([`ScopeObserver::handler_constants`]: asked after every leaf, step S4w, part 3b).
    pub(super) handed: usize,
    /// Whether a part of the command before the current leaf declares a constant, and whether
    /// one up to it does.
    pub(super) declares: (bool, bool),
    /// Entry 5 (b) of the plain elaboration context (step S4n): the first option set in the
    /// leaf command's scope that is off the allow-list ([`crate::frontend::plain::option_off_list`]),
    /// set at each leaf.
    pub(super) option_off_list: Option<String>,
    /// Channel I of the plain elaboration context at the leaf command (step S4p, entry 2):
    /// the section variables in scope with `local_instance` decided in the leaf's scope
    /// ([`Effects::classified_vars`]), set at each leaf; `None` before the first leaf (the
    /// text's answer then, the wide side).
    pub(super) leaf_vars: Option<crate::command::pdef::vars::ScopeVars>,
    /// The expander of the command (rule R-3c, step S4w, part 3c): it is handed the rules and
    /// kinds of the moment behind every operation that can change them
    /// ([`Effects::tell_expander`]).
    pub(super) expander: Option<Arc<super::expansions::Expansions>>,
}

impl Effects<'_> {
    /// The file's rules, copied to be changed (with the planted fault of the table, if one
    /// is planted: step S4w, package 9).
    pub(super) fn rules_to_change(&self) -> OwnRules {
        #[cfg(feature = "instrument-faults")]
        {
            let mut rules = (*self.state.own_rules).clone();
            rules.fault = super::faults::rules_fault(self.frontend.fault);
            rules
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            (*self.state.own_rules).clone()
        }
    }

    /// Rule R-9b: the activation of `ns`, told to the file's rules.
    fn activate_rules(&mut self, ns: &Name) {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::RulesActivationNotTold) {
            return;
        }
        let mut rules = self.rules_to_change();
        rules.activate(ns);
        self.state.own_rules = Arc::new(rules);
        self.tell_expander();
    }

    /// Rule R-9c (step S4w, package 9): a local rule the command added whose levels a flag
    /// in doubt decides is the named gap at the command.
    fn rules_doubt(&mut self, rules: &mut OwnRules) {
        if let Some(words) = rules.take_doubt() {
            self.set_gap(StateGapCause::RulesScopeInDoubt(words));
        }
    }

    /// **Rule R-3c** (step S4w, part 3c; entry S4w-41): the expander of the command reads the
    /// file's rules and kinds OF THE MOMENT, which are this observer's after its last
    /// operation. Lean reads the environment at each node (`expandMacroImpl? s.env stx`,
    /// `Lean/Elab/Command.lean`, lines 793-794), so a rule an earlier part of the command
    /// added is tried first at a later part (real Lean: `r3c_not_in`, `r3c_not_list`), and a
    /// local rule of a scope an earlier part closed is gone (`r3c_local_closed`). The planted
    /// fault `ExpanderRulesOfCommandStart` keeps the rules of before the command.
    fn tell_expander(&self) {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::ExpanderRulesOfCommandStart) {
            return;
        }
        if let Some(expander) = &self.expander {
            expander.set_moment(&self.state.own_rules, &self.state.own_kinds);
        }
    }

    /// An `[init]` declaration of the command whose code the port does not follow
    /// ([`crate::frontend::initializers`]): nothing in this file (Lean does not run it here),
    /// recorded for the summary, where the importers in which it runs read it.
    fn note_initializer(&mut self, stx: &Syntax, scope: &CommandScope) {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::InitializersIgnored) {
            return;
        }
        // The constant an identifier denotes, and the toolchain's declarations.
        let decls = self.state.scopes.declarations();
        let resolve = |id: &Syntax| crate::env::ident::constant_of(id, decls, scope);
        let toolchain = self.frontend.source.toolchain().decls().ok();
        let is_toolchain = |c: &Name| toolchain.as_ref().is_some_and(|d| d.contains_const(c));
        #[cfg(feature = "instrument-faults")]
        let lets_as_code = self.frontend.fault == Some(FrontendFault::InitializerLetsAsCode);
        #[cfg(not(feature = "instrument-faults"))]
        let lets_as_code = false;
        #[cfg(feature = "instrument-faults")]
        let stored_unchecked = self.frontend.fault == Some(FrontendFault::StoredCodeUnchecked);
        #[cfg(not(feature = "instrument-faults"))]
        let stored_unchecked = false;
        #[cfg(feature = "instrument-faults")]
        let reg_rows_ignored = self.frontend.fault == Some(FrontendFault::RegRowCallsIgnored);
        #[cfg(not(feature = "instrument-faults"))]
        let reg_rows_ignored = false;
        let findings = crate::frontend::initializers::initializer_findings(
            stx,
            &crate::frontend::initializers::Resolution {
                resolve: &resolve,
                is_toolchain: &is_toolchain,
                pure_lets: !lets_as_code,
                check_stored: !stored_unchecked,
                reg_rows: !reg_rows_ignored,
            },
        );
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::DerivingHandlerRegistrationDropped)
            && findings.stored.iter().any(|(r, _, _)| {
                // The registration whose `reg` row of the door table runs at `deriving` time
                // (`data/doors.tsv`: `registerDerivingHandler` alone).
                crate::frontend::usercode::door_table()
                    .regs
                    .iter()
                    .any(|(f, _, time)| f == r && time.split(',').any(|t| t == "deriving"))
            })
        {
            return;
        }
        let entries = findings.entries(&self.state.main_module);
        if entries.is_empty() && findings.attributes.is_empty() {
            return;
        }
        let meta = scope.is_meta || has_meta_modifier(stx);
        let mut log = (*self.state.exports).clone();
        // `initialize x : T ← e` declares `x` in the current namespace (`elabInitialize`,
        // `Lean/Elab/Declaration.lean`); without a name the declaration is anonymous here.
        let decl = stx
            .get_arg(2)
            .get_args()
            .first()
            .filter(|id| id.is_ident())
            .map(|id| scope.curr_namespace.append(id.get_id()))
            .unwrap_or_else(Name::anonymous);
        for attr in findings.attributes {
            log.note_attribute_def(crate::frontend::summary::SummaryAttributeDef {
                attr,
                decl: decl.clone(),
            });
        }
        for entry in entries {
            log.note_user_code(crate::frontend::summary::SummaryUserCode { meta, entry });
        }
        self.state.exports = Arc::new(log);
    }

    /// **Rule E at one command the tracker hands over** (step S4i, S-U3 of the W11 user-code
    /// decision; [`crate::frontend::usercode`]): RunAt, a door kind anywhere in the tree (the
    /// command's own, or an expansion the driver follows: the toolchain's macros and the
    /// file's templates) is the gap [`StateGapCause::UserCodeRunAt`]; InForce, a registration
    /// of user code the command makes (an attribute application or erasure, a rule with code
    /// or with a door on its right side, an explicit `autoParam`, `deprecated_syntax` with
    /// code; a `deriving` clause is none since step S4s, the module documentation of
    /// [`crate::frontend::usercode`]) is the gap
    /// [`StateGapCause::UserCodeInForce`] from this command on, recorded for the summary, where
    /// every importer reads it. A `variable` binder with a door is a door at its `variable`
    /// command (the gap then covers every later command, the section variables' uses among
    /// them), and a `by` default of the file at its declaring command.
    fn note_user_code(&mut self, stx: &Syntax, scope: &CommandScope) {
        if !self.frontend.ignores_doors() {
            if let Some(kind) = crate::frontend::usercode::door_kind_in(stx) {
                self.set_gap(StateGapCause::UserCodeRunAt { kind });
            }
        }
        let innermost = self.frontend.registry.innermost(stx);
        let decls = self.state.scopes.declarations();
        let resolve = |id: &Syntax| crate::env::ident::constant_of(id, decls, scope);
        let toolchain = self.frontend.source.toolchain().decls().ok();
        let own_simprocs = self.state.exports.simprocs();
        let own_simproc_unknown = self.state.exports.simproc_unknown();
        let source = &self.frontend.source;
        let imported = &self.state.imported;
        // A simproc declaration of the file or of a summary of the closure; a constant of the
        // toolchain or of the file is none otherwise; not known when a summary of the closure
        // does not record its simprocs.
        let is_simproc = |c: &Name| -> Option<bool> {
            if own_simprocs.contains(c) {
                return Some(true);
            }
            if own_simproc_unknown {
                return None;
            }
            if toolchain.as_ref().is_some_and(|d| d.contains_const(c))
                || (decls.contains(c) && !decls.imported.contains(c))
            {
                return Some(false);
            }
            let mut unknown = false;
            for m in imported.order.modules() {
                // A toolchain module's constants were answered above (`contains_const`); its
                // summary records no simprocs (`None`) and says nothing about others' constants.
                if source.is_toolchain_module(&m.module) {
                    continue;
                }
                // A module outside the toolchain without a summary: not known (step S4l,
                // entry 6; finding B-F4).
                let Some(summary) = source.summary(&m.module) else {
                    unknown = true;
                    continue;
                };
                match &summary.simprocs {
                    Some(list) if list.binary_search(c).is_ok() => return Some(true),
                    Some(_) => {}
                    None => unknown = true,
                }
            }
            (!unknown).then_some(false)
        };
        // What a `macro` command's antiquotation terms resolve to. The constant of the macro's own
        // parser is not among them yet: it is no function, and a rule that calls it is refused.
        let locals = self.body_locals(innermost, scope);
        let site = TemplateSite {
            found: decls,
            generated: decls,
            own: &[],
            curr_namespace: &scope.curr_namespace,
            open_decls: &scope.open_decls,
        };
        let macro_resolve = |id: &Name| {
            if may_name_local(&scope.curr_namespace, &locals, id, &no_global_answer) {
                return Err(MAY_BE_LOCAL);
            }
            let found = site.denoted(id);
            // Where nothing is found and a namespace of the place may hold the name, the reader
            // behind the registration records the constant in doubt: the gap that names it.
            let recorded = found.constants.is_empty() && site.in_doubt_in_a_namespace(id);
            if found.in_doubt && !recorded && !self.frontend.takes_generated_idents_as_found() {
                return Err(MAY_BE_GENERATED);
            }
            Ok(found.constants)
        };
        let categories = self.state.parser_ext.top().categories();
        let is_parser_attribute = |a: &Name| {
            a.is_atomic()
                && a.last_str()
                    .and_then(|s| s.strip_suffix("_parser"))
                    .is_some_and(|cat| categories.contains_key(&Name::mk_simple(cat)))
        };
        // A `macro` command whose right side the port's template check accepts (its closed set
        // of antiquotation terms), or that adds no rule (D3.2: exempt; see
        // `RegistrationContext::macro_template`).
        let macro_template = CommandMacro::of_macro_in(innermost, &macro_resolve).map(|m| {
            m.rules_error().is_some()
                || !matches!(
                    m.instantiable(),
                    Err(TemplateError::NotAQuotation
                        | TemplateError::Shape
                        | TemplateError::AntiquotTerm(_))
                )
        });
        let (code_as_template, door_templates_exempt) = self.frontend.template_faults();
        // A macro rule of the file or of an import in force for an attribute node's kind
        // (step S4l, entry 1: `elabAttr` expands the node's macros before it names it).
        let own_rules = self.state.own_rules.clone();
        let imported_rules = self.state.imported_rules.clone();
        let active_scopes: Option<std::collections::BTreeSet<Name>> = self
            .state
            .parser_ext
            .active_by_level()
            .last()
            .map(|s| (*s).clone());
        #[cfg(feature = "instrument-faults")]
        let attr_macros_ignored = self.frontend.fault == Some(FrontendFault::AttrMacrosIgnored);
        #[cfg(not(feature = "instrument-faults"))]
        let attr_macros_ignored = false;
        #[cfg(feature = "instrument-faults")]
        let rhs_markers_ignored = self.frontend.fault == Some(FrontendFault::RhsMarkersIgnored);
        #[cfg(not(feature = "instrument-faults"))]
        let rhs_markers_ignored = false;
        let attr_macro_in_force = |kind: &Name| {
            if attr_macros_ignored {
                return false;
            }
            let active = |ns: &Name| active_scopes.as_ref().is_some_and(|a| a.contains(ns));
            own_rules.may_have_macro(kind) || imported_rules.may_have_rules(kind, &active)
        };
        // The kinds of the category `attr` and all kinds, the parsers of every scope counted
        // (fix turn 7 of package 9 of step S4w: a rule is judged whatever is active).
        let parsers = &self.state.parser_ext;
        let scoped_kinds = |cat: &str| -> std::collections::HashSet<Name> {
            let scoped = parsers.scoped();
            let mut kinds = std::collections::HashSet::new();
            for ns in scoped.namespaces() {
                for p in scoped.entries(ns).iter() {
                    if let crate::env::scoped::ScopedItem::Parser(spec) = &p.item {
                        if spec.cat.eq_str(cat) {
                            kinds.insert(spec.decl.clone());
                        }
                    }
                }
            }
            kinds
        };
        let attr_kinds = parsers.top().tables().get(&Name::mk_simple("attr"));
        // Asked for every node of a command: the scoped ones are collected once.
        let scoped_attr_kinds = std::cell::OnceCell::new();
        let is_attr_kind = |kind: &Name| {
            attr_kinds.is_some_and(|c| c.kinds.contains(kind))
                || scoped_attr_kinds
                    .get_or_init(|| scoped_kinds("attr"))
                    .contains(kind)
        };
        let source = &self.frontend.source;
        let is_toolchain = |m: &Name| source.is_toolchain_module(m);
        let kinds = super::kinds::ValidKinds::of(self.state, &is_toolchain);
        let is_kind = crate::frontend::rules::KindTest {
            may_hold: &|n| kinds.may_hold(n),
            in_doubt: &|n| kinds.in_doubt(n),
        };
        let ctx = crate::frontend::usercode::RegistrationContext {
            module: &self.state.main_module,
            namespace: &scope.curr_namespace,
            open_decls: &scope.open_decls,
            resolve: &resolve,
            is_simproc: &is_simproc,
            macro_template,
            is_parser_attribute: &is_parser_attribute,
            code_as_template,
            door_templates_exempt,
            attr_macro_in_force: &attr_macro_in_force,
            rhs_markers_ignored,
            is_attr_kind: &is_attr_kind,
            is_kind: &is_kind,
        };
        let found = crate::frontend::usercode::registrations(innermost, &ctx);
        if found.entries.is_empty()
            && found.simprocs.is_empty()
            && found.auto_tactic_kinds.is_empty()
        {
            return;
        }
        let entries = found.entries.clone();
        let mut log = (*self.state.exports).clone();
        log.note_registrations(&found);
        self.state.exports = Arc::new(log);
        // The first entry names the gap; under [`Frontend::assume_user_code`] every one is
        // counted (step S4j).
        if !self.frontend.ignores_user_code() {
            for entry in entries {
                self.set_gap(StateGapCause::UserCodeInForce { entry });
            }
        }
    }

    /// The hatches of text evaluation the command declares (step S4h, S-U0;
    /// [`crate::frontend::text_eval::hatches_of`]), in force from this command on.
    fn note_text_hatches(&mut self, stx: &Syntax) {
        let hatches = crate::frontend::text_eval::hatches_of(stx);
        if hatches.is_empty() {
            return;
        }
        let mut log = (*self.state.exports).clone();
        for h in hatches {
            log.note_text_hatch(h);
        }
        self.state.exports = Arc::new(log);
    }

    /// What a text-evaluated constant of the file or of an import read (step S4h).
    fn text_deps_of(&self, name: &Name) -> Option<Arc<[Name]>> {
        if let Some(d) = self.state.exports.text_deps(name) {
            return Some(d.clone());
        }
        let (module, _) = self.frontend.source.summary_const_mark(name)?;
        let summary = self.frontend.source.summary(module)?;
        let deps = summary.text_eval_deps.as_ref()?;
        let i = deps.binary_search_by(|d| d.constant.cmp(name)).ok()?;
        deps.get(i).map(|d| Arc::from(d.deps.clone()))
    }

    /// **The check of step S4h, S-U0** ([`crate::frontend::text_eval`]): the constants the
    /// handler asked about (`logged`), with what each read in turn, against the hatches in
    /// force; and what the command's text-evaluated constants read, for later commands and
    /// for the summary.
    fn check_text_evaluation(&mut self, effect: &CommandEffect, mut logged: Vec<Name>) {
        use crate::command::outcome::ConstValue;
        // The constants whose value the port computed from text: the effect's descriptions,
        // parser definitions, scalars and mappings.
        let valued: Vec<Name> = effect
            .constants
            .iter()
            .filter(|c| {
                matches!(
                    c.value,
                    ConstValue::Descr { .. }
                        | ConstValue::Parser(_)
                        | ConstValue::Scalar(_)
                        | ConstValue::Mapping(_)
                )
            })
            .map(|c| c.name.clone())
            .collect();
        let registers = !effect.parsers.is_empty()
            || !effect.categories.is_empty()
            || !effect.aliases.is_empty();
        if valued.is_empty() && !registers {
            return;
        }
        logged.sort();
        logged.dedup();
        // A constant the command itself declares is used by it only through a registration
        // (a parser attribute evaluates the constant it is given).
        let used: Vec<Name> = if registers {
            let mut u = logged.clone();
            u.extend(valued.iter().cloned());
            u.sort();
            u.dedup();
            u
        } else {
            logged
                .iter()
                .filter(|n| !valued.contains(n))
                .cloned()
                .collect()
        };
        // What each constant of the command read: the names asked about and what they read.
        let mut deps: Vec<Name> = logged.clone();
        for n in &logged {
            if valued.contains(n) {
                continue;
            }
            if let Some(d) = self.text_deps_of(n) {
                deps.extend(d.iter().cloned());
            }
        }
        deps.sort();
        deps.dedup();
        if !valued.is_empty() {
            let mut log = (*self.state.exports).clone();
            for c in &valued {
                let own: Vec<Name> = deps.iter().filter(|d| *d != c).cloned().collect();
                log.note_text_deps(c.clone(), Arc::from(own));
            }
            self.state.exports = Arc::new(log);
        }
        if self.frontend.ignores_text_hatches() {
            return;
        }
        let hatches: Vec<&crate::frontend::summary::SummaryTextHatch> = self
            .state
            .imported_hatches
            .iter()
            .chain(self.state.exports.text_hatches().iter())
            .collect();
        let deps_of = |n: &Name| self.text_deps_of(n);
        if let Some((through, hatch)) =
            crate::frontend::text_eval::first_hit(&used, &deps_of, &hatches)
        {
            let constant = valued.first().cloned().unwrap_or_else(|| through.clone());
            let diff = crate::frontend::text_eval::diff(&constant, through, hatch);
            self.set_gap(StateGapCause::TextEvaluationDiffers { diff });
        }
    }

    pub(super) fn set_gap(&mut self, cause: StateGapCause) {
        if self.frontend.assumes_user_code() {
            if let Some(code) = crate::frontend::AssumedUserCode::of_cause(&cause) {
                self.assumed.push(code);
                return;
            }
        }
        self.gap.get_or_insert(cause);
    }

    /// The first attribute of an `attribute` command (`elabAttr`, `Lean/Elab/Declaration.lean`,
    /// lines 301-340: each attribute is added to, or erased from, each existing constant) that
    /// can change what the driver's state holds and that the port does not apply to an
    /// existing constant (step S4f, finding A-F5): a parser attribute `<cat>_parser` of a
    /// category in force (`ParserAttribute.add` / `erase`, `Lean/Parser/Extension.lean`:
    /// it adds or removes the constant's parser in the category), with `local`, `scoped` or
    /// `-`; and `run_parser_attribute_hooks` / `run_builtin_parser_attribute_hooks` (they run
    /// the registered hooks on the constant). The other attributes of the command either are
    /// the rule attributes the driver follows (`macro`, `command_elab`,
    /// [`crate::frontend::rules`]) or change nothing the parser reads. `None` for another
    /// command and under the planted fault `ParserAttributeCommandIgnored`.
    fn parser_attribute_of_attribute_command(&self, stx: &Syntax) -> Option<Name> {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::ParserAttributeCommandIgnored) {
            return None;
        }
        if !stx.is_of_kind(&Name::dotted("Lean.Parser.Command.attribute")) {
            return None;
        }
        let categories = self.state.parser_ext.top().categories();
        stx.get_arg(2).get_args().iter().find_map(|inst| {
            // `eraseAttr`: `"-" rawIdent`; `attrInstance`: `attrKind attr`, the attribute's
            // name its first argument (`Attr.simple`: `ident (priority)?`).
            let name = if inst.is_of_kind(&Name::dotted("Lean.Parser.Command.eraseAttr")) {
                inst.get_arg(1).get_id().erase_macro_scopes()
            } else {
                inst.get_arg(1).get_arg(0).get_id().erase_macro_scopes()
            };
            let s = name.last_str().filter(|_| name.is_atomic())?;
            let is_parser = s
                .strip_suffix("_parser")
                .is_some_and(|cat| categories.contains_key(&Name::mk_simple(cat)));
            let hooks =
                s == "run_parser_attribute_hooks" || s == "run_builtin_parser_attribute_hooks";
            (is_parser || hooks).then_some(name)
        })
    }

    /// Whether the option `hygiene` is false in `scope` (`quoteSyntax` reads it where a
    /// quotation is elaborated, `Lean/Elab/Quotation.lean`, lines 114-116: its identifiers get
    /// no macro scope). Never under the planted fault `HygieneOptionIgnored`.
    fn unhygienic(&self, scope: &CommandScope) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::HygieneOptionIgnored) {
            return false;
        }
        !scope.options.get_bool(&Name::mk_simple("hygiene"), true)
    }

    fn file_module(&self) -> u32 {
        u32::try_from(self.state.imported.order.modules().len()).unwrap_or(u32::MAX)
    }

    /// Whether a macro of the file may use the toolchain's instance `instance`: the data of its
    /// module is loaded; and in a `module` file
    ///
    /// * the instance is not private: only the private part of a module holds it for certain, which
    ///   such a file does not load;
    /// * each module whose constants the coercion runs ([`Instance::runs`]) is exported and there for
    ///   compile time. The definition of a macro is a public `meta` one, and Lean's compiler
    ///   refuses one that calls another constant (`checkMeta`,
    ///   `Lean/Compiler/LCNF/Visibility.lean`, lines 60-119): the kind keeps its syntax and has no
    ///   rule. The check goes on through constants of the file only, never into an imported one, so
    ///   what these call is not asked. The definition of a `local macro` is private, and Lean does
    ///   not ask there whether the module is exported: that gap is a cost;
    /// * where the definition is `exposed`, the module of the instance itself is exported: the body
    ///   is elaborated on the exported environment, and the search drops an instance that is not
    ///   there (`Lean/Meta/SynthInstance.lean`, lines 244-248; real Lean:
    ///   `p11_type_module_exposed`);
    /// * where `expandCoe` finds the instance, or what every coercion passes through
    ///   ([`chain`]), folded by an attribute of the file, the definition calls the instance: its
    ///   module is asked as those of the constants it runs (real Lean:
    ///   `p11_type_module_irreducible`).
    ///
    /// [`Instance::runs`]: crate::command::coercions::Instance::runs
    /// [`chain`]: crate::command::coercions::chain
    fn coercion_in_force(
        &self,
        instance: &crate::command::coercions::Instance,
        exposed: bool,
    ) -> crate::command::coercions::Force {
        use crate::command::coercions::{chain, Force};
        let order = &self.state.imported.order;
        let at_compile_time = |module: &Name| {
            order
                .get(module)
                .is_some_and(|m| m.is_exported && m.ir_phases != IrPhases::Runtime)
        };
        let unfolded = std::iter::once(instance).chain(chain());
        let folded: Vec<_> = unfolded
            .filter(|i| self.state.own_rules.is_folded(&i.name))
            .collect();
        match order.get(&instance.module) {
            Some(m) if m.has_data => {
                let usable = !self.state.scopes.declarations().is_module
                    || !is_private_name(&instance.name)
                        && instance.runs.iter().all(at_compile_time)
                        && (m.is_exported || !exposed)
                        && (folded.is_empty()
                            || at_compile_time(&instance.module)
                                && folded.iter().all(|i| at_compile_time(&i.module)));
                if usable {
                    Force::Yes
                } else {
                    Force::Maybe
                }
            }
            Some(_) => Force::Maybe,
            None => Force::No,
        }
    }

    /// **What an `attribute` command keeps folded** (step S4w, part B, entry S4w-90). `expandCoe`
    /// (`Lean/Meta/Coe.lean`, line 46) unfolds what is `reducible` or `instance_reducible`
    /// (`canUnfoldDefault`, `Lean/Meta/GetUnfoldableConst.lean`, lines 17-31), as every instance is.
    /// Without the option `allowUnsafeReducibility` (`validate`, `Lean/ReducibilityAttrs.lean`)
    /// `local irreducible` and `local implicit_reducible` alone take that from a constant of an
    /// import: until the scope ends, and for no importer. A `scoped` or a global one is Lean's
    /// error, and so is `local semireducible` unless the constant is `irreducible` already: nothing
    /// is in force (real Lean: `p11_type_module_irreducible_refused`).
    ///
    /// With the option any constant a template rests on can be folded, `Lean.Macro` as well, and for
    /// the importers too: a named gap whatever the attribute names (real Lean:
    /// `p11_macro_irreducible`). A global `implicit_reducible` alone is one only on what a coercion
    /// unfolds: it is how a plain definition is made to unfold more (Batteries does so). On an
    /// abbreviation it folds, which the port does not see: a known issue. An identifier of a
    /// template whose constant is not recorded is a gap.
    fn note_reducibility(&mut self, stx: &Syntax, scope: &CommandScope, rules: &mut OwnRules) {
        use crate::command::cmd_macro::RuleScope;
        if !stx.is_of_kind(&Name::dotted("Lean.Parser.Command.attribute")) {
            return;
        }
        let option = Name::mk_simple("allowUnsafeReducibility");
        let allowed = scope.options.get_bool(&option, false);
        let mut in_doubt = false;
        for inst in stx.get_arg(2).get_args() {
            let value = crate::frontend::usercode::attribute_name(inst.get_arg(1));
            let is = |s: &str| value.as_ref().is_some_and(|v| v.eq_str(s));
            let kind = RuleScope::of_attr_kind(inst.get_arg(0));
            let implicit = is("implicit_reducible");
            let folds = implicit || is("irreducible") || allowed && is("semireducible");
            if !folds {
                continue;
            }
            let global = allowed && implicit && kind == RuleScope::Global;
            if allowed && !global {
                in_doubt = true;
            } else if global || kind == RuleScope::Local {
                for id in stx.get_arg(4).get_args() {
                    let decls = self.state.scopes.declarations();
                    match crate::env::ident::constants_of(id, decls, scope) {
                        Some(found) if global => {
                            let unfolds = crate::command::coercions::unfolds;
                            in_doubt |= found.iter().any(|(c, _)| unfolds(c));
                        }
                        Some(found) => {
                            found.iter().for_each(|(c, _)| rules.keep_folded(c));
                        }
                        None => in_doubt = true,
                    }
                }
            }
        }
        if in_doubt {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(stx.get_kind()));
        }
    }

    /// Whether the scoped coercions of `Lean.TSyntax.Compat` are in force
    /// (`Init/Meta/Defs.lean`, lines 498-508): the namespace is active.
    fn compat_coercions(&self) -> bool {
        let compat = Name::dotted("Lean.TSyntax.Compat");
        let levels = self.state.parser_ext.active_by_level();
        levels.last().is_some_and(|a| a.contains(&compat))
    }

    /// The rule a command that registers `kind` declares with it: the template of a `macro`,
    /// the Lean code of `elab` / `binder_predicate`, the template of `notation` and mixfix
    /// commands (not instantiated for commands).
    ///
    /// The right-hand side of a `macro` is elaborated in the scope of the command (`resolve`:
    /// `resolveGlobalName` there): when it does not elaborate (an unknown identifier), Lean logs
    /// the error and adds no `macro_rules`, so the kind keeps its syntax and no rule. `variable`: the
    /// type of the variable a macro argument binds.
    fn note_definer_rules(
        &mut self,
        effect: &CommandEffect,
        definer: &Syntax,
        scope: &CommandScope,
        resolve: &crate::command::cmd_macro::Resolver<'_>,
        unhygienic: bool,
        variable: &dyn Fn(&Syntax) -> Option<crate::command::macro_types::VarType>,
    ) {
        use crate::command::cmd_macro::RuleScope;
        let curr_namespace = &scope.curr_namespace;
        let definer_kind = definer.get_kind();
        // `optional docComment >> optional Term.attributes >> Term.attrKind >> …` of `macro`,
        // `elab`, `notation` and the mixfix commands (`Lean/Parser/Syntax.lean`, lines 95-130):
        // the written kind, from which the kind of the RULE the command writes follows
        // ([`crate::frontend::rules::definer_rule_scope`]).
        // `binder_predicate` alone writes `optional Term.attrKind` (line 138): one node more.
        let attr_kind = if definer_kind == *crate::command::macro_cmd::binder_predicate_kind() {
            definer.get_arg(2).get_arg(0)
        } else {
            definer.get_arg(2)
        };
        let written = RuleScope::of_attr_kind(attr_kind);
        // `wouldBeExposed` of the rule's definition, a `meta` one and private under `local`; an
        // attribute of the command goes to its `syntax`, never to the rule.
        let exposed = written != RuleScope::Local && scope.is_exposed && scope.is_meta;
        let read = {
            let decls = self.state.scopes.declarations();
            let own: Vec<Name> = effect.constants.iter().map(|c| c.name.clone()).collect();
            let place = TemplateSite {
                found: decls,
                generated: decls,
                own: &own,
                curr_namespace,
                open_decls: &scope.open_decls,
            };
            let site = crate::command::cmd_macro::MacroSite {
                constants: &|id| place.denoted(id),
                undecided_parser: &|c| self.undecided_parser_constant(c),
                variable,
                coercions: &crate::command::coercions::InForce {
                    instance: &|instance| self.coercion_in_force(instance, exposed),
                    compat: self.compat_coercions(),
                },
            };
            CommandMacro::of_macro_at(definer, resolve, Some(&site))
        };
        let rule = if let Some(m) = read {
            if let Some(error) = m.rules_error() {
                self.texts.push(error.to_owned());
                return;
            }
            if unhygienic {
                // `set_option hygiene false` where the macro is defined: `quoteSyntax` quotes
                // its identifiers without a macro scope (`Lean/Elab/Quotation.lean`, lines
                // 114-116), which the template does not port: Lean code the port does not run
                // (step S4f, finding A-F7).
                KindRule::Opaque
            } else {
                KindRule::Template(Arc::new(m))
            }
        } else if is_macro_definer(&definer_kind)
            || definer_kind == *crate::command::macro_cmd::elab_kind()
            || definer_kind == *crate::command::macro_cmd::binder_predicate_kind()
        {
            KindRule::Opaque
        } else {
            return;
        };
        let elab = definer_kind == *crate::command::macro_cmd::elab_kind();
        let rule_scope = crate::frontend::rules::definer_rule_scope(&definer_kind, written);
        #[cfg(feature = "instrument-faults")]
        let rule_scope =
            super::faults::definer_scope_fault(self.frontend.fault, written, rule_scope);
        if rule_scope == RuleScope::Scoped && curr_namespace.is_anonymous() {
            // `scoped notation (name := X.c) ..` outside a namespace: its parser is in `X`, but
            // the `scoped macro_rules` it writes has no namespace: Lean logs the error and adds
            // no rule (`toAttributeKind`, `Lean/Elab/Attributes.lean`, line 38; real Lean:
            // `p11_scope_root`).
            self.texts
                .push(crate::command::syntax_cmd::SCOPED_OUTSIDE_NAMESPACE.to_owned());
            return;
        }
        let scope = crate::frontend::rules::rule_attr_kind(rule_scope, curr_namespace);
        // The rule is a `macro_rules` or `elab_rules` without a kind: what Lean makes of it for
        // the kind of the syntax ([`super::kinds::ValidKinds::definer_rule`]).
        let own: Vec<super::kinds::DefinerRule> = {
            let source = &self.frontend.source;
            let is_toolchain = |m: &Name| source.is_toolchain_module(m);
            let kinds = super::kinds::ValidKinds::of(self.state, &is_toolchain);
            let command = if elab { "elab_rules" } else { "macro_rules" };
            let made = |reg: &crate::command::outcome::ParserRegistration| {
                kinds.definer_rule(&reg.kind, curr_namespace, command)
            };
            effect.parsers.iter().map(made).collect()
        };
        let mut rules = self.rules_to_change();
        let mut elsewhere = None;
        for (reg, made) in effect.parsers.iter().zip(own) {
            use super::kinds::DefinerRule;
            let rule = match made {
                DefinerRule::Stands => rule.clone(),
                DefinerRule::NotFollowed => KindRule::Opaque,
                DefinerRule::Refused(error) => {
                    self.texts.push(error);
                    continue;
                }
                DefinerRule::Elsewhere(other) => {
                    elsewhere = Some(other);
                    continue;
                }
            };
            rules.note_rule(&reg.kind, rule, elab, scope.clone());
        }
        self.rules_doubt(&mut rules);
        self.state.own_rules = Arc::new(rules);
        // A rule for a kind another command registered: from here on a node of that kind may run
        // it, one that follows in the same command too.
        if let Some(other) = elsewhere {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(other));
        }
    }

    /// The compute kind Batteries' `alias` gives a description constant it declares
    /// (`Batteries/Tactic/Alias.lean`, lines 166-231): `computeKind := if isMarkedMeta env name
    /// then .meta else declMods.computeKind` (lines 183-185; `elabModifiers` reads only the
    /// command's own modifiers, so a `meta section` around the alias does not apply, as real Lean
    /// shows on `tests/fixtures/frontend/batteries_alias/use/u_meta.lean`); then `markMeta` for
    /// `.meta` and `compileDecl (logErrors := false)` (lines 206-211), or `addNoncomputable`.
    /// `None` for another command, an alias of a constant the parser never reads, and under the
    /// planted fault `AliasMetaMarkIgnored`. `meta alias` of an unmarked target and
    /// `noncomputable alias` are gaps in every file: the second leaves the alias without code
    /// anywhere; the first was answered by real Lean in a `module` file only, so outside one the
    /// gap is conservative.
    fn alias_compute_kind(
        &self,
        e: &CommandEffect,
        stx: &Syntax,
        is_module: bool,
    ) -> Option<AliasComputeKind> {
        use crate::command::outcome::ConstValue;
        use crate::grammar::DescrTree;
        if stx.get_kind() != *crate::command::pdef::decl_alias::alias_kind() {
            return None;
        }
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::AliasMetaMarkIgnored) {
            return None;
        }
        let (alias, target) = e.constants.iter().find_map(|c| match &c.value {
            ConstValue::Descr { tree, .. } => match tree.as_ref() {
                DescrTree::Ref { decl } => Some((c.name.clone(), decl.clone())),
                _ => None,
            },
            _ => None,
        })?;
        // `isMarkedMeta env target`: a toolchain constant by the shipped marks, one of the file's
        // own by `runtime_own` (a parser-typed constant of the file not declared for run time is
        // marked: `meta def`, a definition in a `meta section`, a syntax command's generated
        // `meta def`, an alias of a marked target), one of a summary by its recorded mark.
        let marked = if meta_marks::toolchain_module_of(&target).is_some() {
            meta_marks::is_marked_meta(&target)
        } else if self.state.runtime_own.contains(&target) {
            Some(false)
        } else if let Some((_, mark)) = self.frontend.source.summary_const_mark(&target) {
            mark
        } else {
            Some(true)
        };
        let modifier = stx.get_arg(0).get_arg(4).get_arg(0).get_kind().to_string();
        Some(match marked {
            Some(true) => AliasComputeKind::Meta,
            // Outside a `module` file no parser is refused for its mark (`getIRPhases` is
            // `.all`), so an unknown mark changes nothing the parser reads.
            None if !is_module => AliasComputeKind::Meta,
            None => AliasComputeKind::NoCode(format!(
                "the alias '{alias}' of '{target}', whose `meta` mark the port does not know (`computeKind` of Batteries' alias)"
            )),
            Some(false) if modifier == "Lean.Parser.Command.meta" => AliasComputeKind::NoCode(
                format!(
                    "`meta alias` '{alias}' of the run-time constant '{target}' (Lean marks it `meta`, its compilation fails silently and a syntax naming it does not register)"
                ),
            ),
            Some(false) if modifier == "Lean.Parser.Command.noncomputable" => {
                AliasComputeKind::NoCode(format!(
                    "`noncomputable alias` '{alias}' of '{target}' (`addNoncomputable`: a syntax naming it does not compile)"
                ))
            }
            Some(false) => AliasComputeKind::Runtime,
        })
    }

    /// **A declaration whose type is certainly no parser type** (step S4l, entry 2; finding A2):
    /// Lean's `isParser` (`Lean/Parser/Extension.lean:803-808`) matches the ELABORATED type of a
    /// candidate against `.const Parser`, `.const TrailingParser`, `.const ParserDescr`,
    /// `.const TrailingParserDescr`. The port reads that answer as "no" only where the written
    /// signature fixes the elaborated type's head without elaborating anything the port does
    /// not follow: binders (`def p (x : Nat) : …`: a `∀`, `Lean/Elab/DefView.lean`), an arrow
    /// or a dependent arrow (a `∀`), an application whose head is an identifier (an
    /// application), an identifier that resolves to exactly one constant, which is not one of
    /// the four (a constant: `abbrev MyP := Parser` then `def p : MyP` is `.const MyP`, real
    /// Lean `dq6_abbrev`: "unknown parser"). Of `def`, `theorem`, `abbrev`, `opaque`, `axiom`
    /// with a written name that is not private and not `_root_`. Everything else (no written
    /// type, `@Parser`, an ascription, parentheses, a notation, another declaration form) stays
    /// undecided: a dynamic quotation that may resolve to it is a door.
    fn note_not_parser(&mut self, stx: &Syntax, scope: &CommandScope) {
        let k = |s: &str| Name::dotted(s);
        if !stx.is_of_kind(&k("Lean.Parser.Command.declaration")) {
            return;
        }
        // `declModifiers`: `docComment? attributes? visibility? …` (`Lean/Parser/Command.lean`).
        if !stx.get_arg(0).get_arg(2).get_args().is_empty() {
            return;
        }
        let decl = stx.get_arg(1);
        let kind = decl.get_kind().to_string();
        let (id, sig, opt) = match kind.as_str() {
            "Lean.Parser.Command.definition" | "Lean.Parser.Command.abbrev" => {
                (decl.get_arg(1), decl.get_arg(2), true)
            }
            "Lean.Parser.Command.theorem"
            | "Lean.Parser.Command.opaque"
            | "Lean.Parser.Command.axiom" => (decl.get_arg(1), decl.get_arg(2), false),
            _ => return,
        };
        // `declId := ident (".{" … "}")?`. An identifier in the place of the node (a macro's
        // expansion, `expandDeclIdCore`) is not read here on purpose: the declaration is then
        // not noted as "certainly no parser", the wide side (a named door or an undecided
        // parser name where Lean has none).
        let name = id.get_arg(0);
        if !name.is_ident() {
            return;
        }
        // The name with the scopes of the template that wrote it: another constant than the one
        // of the same letters by hand (step S4w, part B, entry S4w-76).
        let local = name.get_id();
        if local
            .components()
            .first()
            .is_some_and(|c| matches!(c, crate::name::NameComponent::Str(s) if *s == "_root_"))
        {
            return;
        }
        // `declSig := many binder >> typeSpec`, `optDeclSig := many binder >> optType`.
        let certainly_not = if !sig.get_arg(0).get_args().is_empty() {
            true
        } else {
            let ty = if opt {
                match sig.get_arg(1).get_args().first() {
                    Some(spec) => spec.get_arg(1),
                    None => return,
                }
            } else {
                sig.get_arg(1).get_arg(1)
            };
            let decls = self.state.scopes.declarations();
            let resolves_to_other = |t: &Syntax| {
                // The type a template wrote denotes the constants recorded with it.
                let found = match t {
                    Syntax::Ident(id) if id.val.has_macro_scopes() => {
                        crate::command::pdef::decl::recorded_with(id)
                    }
                    _ => crate::env::resolve_global_name(
                        decls,
                        &scope.curr_namespace,
                        &scope.open_decls,
                        t.get_id(),
                    ),
                };
                match found.as_slice() {
                    [(c, fields)] if fields.is_empty() => ![
                        "Lean.Parser.Parser",
                        "Lean.Parser.TrailingParser",
                        "Lean.ParserDescr",
                        "Lean.TrailingParserDescr",
                    ]
                    .iter()
                    .any(|p| *c == Name::dotted(p)),
                    _ => false,
                }
            };
            if ty.is_ident() {
                resolves_to_other(ty)
            } else {
                ty.is_of_kind(&k("Lean.Parser.Term.arrow"))
                    || ty.is_of_kind(&k("Lean.Parser.Term.depArrow"))
                    || (ty.is_of_kind(&k("Lean.Parser.Term.app")) && ty.get_arg(0).is_ident())
            }
        };
        if certainly_not {
            let mut set = (*self.state.not_parsers).clone();
            set.insert(scope.curr_namespace.append(local));
            self.state.not_parsers = Arc::new(set);
        }
    }

    /// **Section variables a declaration may use** (step S4m, entry 2; finding F2 of the final
    /// check of S4l, probes `w11-s4l-final/probes/ParserShadow.lean`, `ParserVars.lean`). In
    /// Lean a section variable is a local of the declaration's elaboration (`runTermElabM`,
    /// `Lean/Elab/Command.lean`): it wins over a global for an atomic identifier and for the
    /// head of a dotted one, and a definition's constant takes as binders exactly the variables
    /// its elaborated header and value use, with the variables their types use
    /// (`withUsed` / `collectUsed`, `Lean/Elab/MutualDef.lean:595-611`, called at 1431;
    /// `removeUnused`, `Lean/Meta/CollectFVars.lean:53-66`); `include` and instance-implicit
    /// variables enter a theorem's header only (`withHeaderSecVars`, 444-489; real Lean:
    /// `pInc`, `pInst : Parser`). A constant with such a binder has a function type and is no
    /// parser (`isParser`, `Lean/Parser/Extension.lean:798-808`). The port does not elaborate,
    /// so a declaration of a scope with variables is in doubt (`Some(condition)`) when the
    /// predicate of the plain elaboration context ([`crate::frontend::plain::plain_elaboration`],
    /// E1; step S4n) does not hold: its text names a variable (channel N), a variable may be a
    /// local instance (channel I: an instance-implicit one, and since step S4n any variable
    /// whose written type the port cannot show is no class, whatever its binder, finding C1),
    /// it holds a `by` block, `‹t›` or an anonymous constructor, or a `variable` binder could
    /// not be read. A declaration in doubt enters no constant (an undecided candidate: a
    /// quotation naming it is a door, a `syntax` naming it the gap `ContextNotPlain` of the
    /// consumer rule).
    pub(super) fn section_var_doubt(
        &mut self,
        innermost: &Syntax,
    ) -> Option<crate::frontend::plain::PlainCondition> {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::SectionVarsIgnored) {
            return None;
        }
        if !innermost.is_of_kind(&Name::dotted("Lean.Parser.Command.declaration")) {
            return None;
        }
        // Step S4n: the predicate of the plain elaboration context, E1, on the declaration
        // without its modifiers (channel I: any variable that may be a local instance, not
        // only an instance-implicit one).
        self.plain(
            crate::frontend::plain::ElabDecision::Definition,
            innermost.get_arg(1),
        )
        .err()
    }

    /// The parser-typed constants a run-time declaration of a `module` file declared
    /// ([`FrontendState::runtime_own`]).
    fn note_runtime_constants(&mut self, effect: &CommandEffect) {
        use crate::command::outcome::ConstValue;
        let names: Vec<Name> = effect
            .constants
            .iter()
            .filter(|c| matches!(c.value, ConstValue::Parser(_) | ConstValue::Descr { .. }))
            .map(|c| c.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        let mut set = (*self.state.runtime_own).clone();
        set.extend(names);
        self.state.runtime_own = Arc::new(set);
    }

    fn apply(&mut self, effect: &CommandEffect, kind: &Name, meta: MetaMarks) {
        self.texts.extend(effect.errors.iter().cloned());
        if !effect.constants.is_empty()
            || !effect.categories.is_empty()
            || !effect.parsers.is_empty()
            || !effect.aliases.is_empty()
        {
            let mut log = (*self.state.exports).clone();
            log.record(
                effect,
                &ExportContext {
                    main_module: &self.state.main_module,
                    marked_meta: meta.constants,
                    meta_initializer: meta.initializer,
                    consts: &self.state.consts,
                    export_local: self.frontend.exports_local_entries(),
                    drop_handler_decls: self.frontend.drops_generated_decls(),
                },
            );
            self.state.exports = Arc::new(log);
        }
        if !effect.constants.is_empty() {
            let mut names = (*self.state.handler_consts).clone();
            names.extend(effect.constants.iter().map(|c| c.name.clone()));
            self.state.handler_consts = Arc::new(names);
            self.declared.push(HandlerConstants {
                kind: kind.clone(),
                constants: effect.constants.iter().map(|c| c.name.clone()).collect(),
                later_part: self.declares.0,
            });
            self.declares.1 = true;
        }
        if effect.constants.is_empty() && effect.categories.is_empty() && effect.parsers.is_empty()
        {
            return;
        }
        let parsers = Arc::new(self.state.parsers.with_effect(effect));
        self.state.consts = self.state.consts_with(effect);
        if let Some(view) = &self.state.export_view {
            self.state.export_view = Some(Arc::new(view.with_effect(effect)));
        }
        let mut own_consts = (*self.state.own_consts).clone();
        own_consts.apply(effect);
        self.state.own_consts = Arc::new(own_consts);
        self.state.parsers = parsers.clone();
        for cat in &effect.categories {
            insert_category(&mut self.state.parser_ext, cat);
        }
        if effect.parsers.is_empty() {
            return;
        }
        self.seq += 1;
        let file_module = self.file_module();
        let build = |spec: &EntrySpec| -> Result<Parser, ParserConstError> {
            crate::env::ParserBuilder::entry_parser(&*parsers, spec)
        };
        let mut own_kinds = (*self.state.own_kinds).clone();
        let mut own_node_kinds = (*self.state.own_node_kinds).clone();
        for reg in &effect.parsers {
            let index = self.state.own_registrations;
            self.state.own_registrations = index.saturating_add(1);
            own_kinds.insert(reg.kind.clone(), kind.clone());
            let spec = entry_spec(reg, &self.state.main_module, Some(index));
            own_node_kinds.extend(super::kinds::kinds_of_registration(&*parsers, &spec));
            let place = InFilePlace {
                step: self.step,
                activation: self.seq,
                index,
                file_module,
            };
            if let Err(e) = insert_registration(&mut self.state.parser_ext, spec, place, &build) {
                self.set_gap(StateGapCause::RegistrationNotApplied(e.to_string()));
            }
        }
        self.state.own_kinds = Arc::new(own_kinds);
        self.state.own_node_kinds = Arc::new(own_node_kinds);
    }
}

impl ScopeObserver for Effects<'_> {
    fn push_scope(&mut self) {
        self.state.parser_ext.push_scope();
        let mut rules = self.rules_to_change();
        rules.push_scope();
        self.state.own_rules = Arc::new(rules);
        // Rule G2-2 (step S4w, part B): the section variables follow the elaboration.
        if !self.section_vars_by_text() {
            self.state.section_vars.push_one();
        }
        self.tell_expander();
    }

    fn pop_scope(&mut self) {
        self.state.parser_ext.pop_scope();
        if !self.section_vars_by_text() && !self.section_vars_never_popped() {
            self.state.section_vars.pop_one();
        }
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::LocalRuleEntriesSurviveEnd) {
            return;
        }
        let mut rules = self.rules_to_change();
        rules.pop_scope();
        self.state.own_rules = Arc::new(rules);
        self.tell_expander();
    }

    fn activate(&mut self, ns: &Name) {
        // Rule R-9b (step S4w, package 9; entry S4w-45): `activateScoped` reaches every scoped
        // extension (`Lean/ScopedEnvExtension.lean`, lines 347-349): the file's scoped macro
        // and elaborator entries of the namespace come into force at this level. (The landed
        // fault below is one of the parser stack alone, as before the package.)
        self.activate_rules(ns);
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::NoScopedActivation) {
            return;
        }
        self.seq += 1;
        let step = self.step;
        let seq = self.seq;
        let parsers = self.state.parsers.clone();
        let build: &BuildParser<'_> =
            &|spec: &EntrySpec| crate::env::ParserBuilder::entry_parser(&*parsers, spec);
        let tier = |p: &Placed| EntryTier::InFile {
            step,
            activation: seq,
            module: p.module,
            index: p.index,
        };
        if let Err(e) = self.state.parser_ext.activate_scoped(ns, build, &tier) {
            match e {
                crate::env::stack::StackError::ParserNotBuilt { cat, decl, .. } => {
                    self.set_gap(StateGapCause::ScopedParserNotBuilt {
                        namespace: ns.clone(),
                        cat,
                        decl,
                    });
                }
                other => self.set_gap(StateGapCause::RegistrationNotApplied(other.to_string())),
            }
        }
    }

    fn set_delimits_local(&mut self, depth: usize) {
        self.state.parser_ext.set_delimits_local(depth);
        // Rule R-9a (step S4w, package 9; entry S4w-44): `setDelimitsLocal` reaches every
        // scoped extension (lines 343-345), the file's rules as the parser stack.
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::RulesDelimitsNotTold) {
            return;
        }
        let mut rules = self.rules_to_change();
        rules.set_delimits_local(depth);
        self.state.own_rules = Arc::new(rules);
        self.tell_expander();
    }

    fn leaf(&mut self, stx: &Syntax, scope: &CommandScope, moment: &LeafMoment<'_>) {
        // Rule G2-1 (step S4w, part B): the handlers of this leaf read the tracker as it was
        // when it reached the leaf (declarations, aliases, namespaces, with what the handlers
        // of the earlier parts declared: part 3b), not the tracker before the command. The
        // driver enters the tracker after the whole command when the observer is done.
        if !self.reads_tables_before_command() {
            self.state.scopes = moment.at.clone();
        }
        self.option_off_list = crate::frontend::plain::option_off_list(&scope.options);
        self.leaf_vars = Some(self.classified_vars(scope));
        let part = self.frontend.registry.innermost(stx);
        self.declares.0 = self.declares.1;
        self.declares.1 |= !crate::env::context::declared_names(part).is_empty();
        // The planted fault `LimitsByName` (step S4o): the limits allowed at any value again.
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::LimitsByName) {
            let mut kept = crate::parser::Options::new();
            for (name, value) in scope.options.iter() {
                let text = name.to_string();
                if !crate::frontend::plain::LIMIT_OPTION_DEFAULTS
                    .iter()
                    .any(|l| l.name == text)
                {
                    kept = kept.set(name.clone(), value.clone());
                }
            }
            self.option_off_list = crate::frontend::plain::option_off_list(&kept);
        }
        // The planted fault `SynthPendingDepthOffList` (step S4s, entry D1): the option off the
        // allow-list at every value, as before the step.
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::SynthPendingDepthOffList)
            && self.option_off_list.is_none()
            && scope
                .options
                .iter()
                .any(|(name, _)| name.to_string() == "maxSynthPendingDepth")
        {
            self.option_off_list = Some("maxSynthPendingDepth".to_owned());
        }
        // The planted fault `OwnHandlerConstantsFirst`: a dry run of the leaf's handlers on a
        // copy of the state tells what they declare; those constants then stand in the tracker
        // the handlers read.
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::OwnHandlerConstantsFirst) {
            let state = self.state.clone();
            let kept = (
                self.gap.clone(),
                self.assumed.len(),
                self.texts.len(),
                self.seq,
                self.declared.len(),
                self.declares,
            );
            self.leaf_effect(stx, scope);
            let made = self.declared.split_off(kept.4);
            *self.state = state;
            self.gap = kept.0;
            self.assumed.truncate(kept.1);
            self.texts.truncate(kept.2);
            self.seq = kept.3;
            self.declares = kept.5;
            let mut own = self.state.scopes.clone();
            for m in &made {
                own.enter_handler_constants(&m.constants, &m.kind);
            }
            self.state.scopes = own;
        }
        self.leaf_effect(stx, scope);
        // Entry 4 (step S4n): the instances and types the command declares, in force from the
        // next command on (an instance is not used by its own elaboration's decisions).
        self.note_instances(stx, scope);
        // Rule G2-2: a `variable` command adds its binders to the innermost scope, after its
        // own handlers ran (`elabVariable`, `Lean/Elab/BuiltinCommand.lean:421-440`); the
        // tracker reads the same leaf for its own list (`env::context`, `Level::variables`).
        if !self.section_vars_by_text() {
            self.state.section_vars.add_at_top(stx);
        }
        self.tell_expander();
    }

    /// Part 3b of step S4w: what the handlers of the leaf just played declared, for the
    /// tracker to enter before it elaborates the next part of the command.
    fn handler_constants(&mut self) -> Vec<crate::env::context::HandlerMade> {
        let from = std::mem::replace(&mut self.handed, self.declared.len());
        if self.frontend.hides_handler_constants() {
            return Vec::new();
        }
        self.declared[from..]
            .iter()
            .map(|made| crate::env::context::HandlerMade {
                kind: made.kind.clone(),
                constants: made.constants.clone(),
            })
            .collect()
    }
}

impl Effects<'_> {
    /// The locals the body of a macro function `innermost` sees for itself and the elements of
    /// its `mutual` block (step S4v, eighth run; real Lean: `pl_gen_selfmacro`): a body that can
    /// name one of them is not followed.
    fn body_locals(&self, innermost: &Syntax, scope: &CommandScope) -> Vec<(Name, Name)> {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::PdefLocalsIgnored) {
            return Vec::new();
        }
        crate::env::context::declaration_locals(
            &scope.curr_namespace,
            innermost,
            scope.mutual_locals.as_deref(),
        )
    }

    /// The planted fault `LeafTablesBeforeCommand`: the handlers of every leaf read the tracker
    /// before the command.
    fn reads_tables_before_command(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault == Some(FrontendFault::LeafTablesBeforeCommand)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `SectionVarsOuterOnly`: the section variables are moved by the text of
    /// the outer command, after it (the driver).
    fn section_vars_by_text(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault == Some(FrontendFault::SectionVarsOuterOnly)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `SectionVarsPushNoPop`: a scope that ends keeps its variables.
    fn section_vars_never_popped(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault == Some(FrontendFault::SectionVarsPushNoPop)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }
}

/// The `meta` marks of what a command declares: its constants (`isMarkedMeta`), and its
/// `initialize` (`meta initialize`, or any inside a `meta section`).
#[derive(Clone, Copy)]
struct MetaMarks {
    constants: bool,
    initializer: bool,
}

/// What Batteries' `alias` makes of a description constant (`Effects::alias_compute_kind`).
enum AliasComputeKind {
    /// Marked `meta` (`markMeta`): a parser anywhere.
    Meta,
    /// Not marked: for run time only in a `module` file (`getIRPhases`).
    Runtime,
    /// Lean leaves the alias without code (a failed `compileDecl` or `addNoncomputable`), or the
    /// port does not know the target's mark: the named gap, with its reason.
    NoCode(String),
}

/// Whether the declaration modifiers of a command (`declModifiers`, its first argument, as in
/// `Lean.Parser.Command.declaration` and `Lean.Parser.Command.initialize`) say `meta`.
fn has_meta_modifier(stx: &Syntax) -> bool {
    stx.get_arg(0)
        .get_arg(4)
        .get_args()
        .iter()
        .any(|k| k.get_kind().to_string() == "Lean.Parser.Command.meta")
}

/// A declaration (`Lean.Parser.Command.declaration`) whose modifiers do not mark it `meta`
/// (`declModifiers`' fifth argument, `computeKind`: `meta` or `noncomputable`): what it
/// declares is for run time only in a `module` file (`getIRPhases`, `isMarkedMeta`). The `meta
/// def` a syntax-defining command generates is marked (`Lean/Elab/Syntax.lean`, line 493).
fn is_runtime_declaration(stx: &Syntax) -> bool {
    if stx.get_kind().to_string() != "Lean.Parser.Command.declaration" {
        return false;
    }
    !has_meta_modifier(stx)
}

/// The full name a declaration command declares (`declaration`'s `declId`, in `ns`), for the
/// declarations in doubt for their section variables whose evaluation the port rejected.
fn doubt_decl_names(stx: &Syntax, ns: &Name) -> Vec<Name> {
    let id = crate::env::context::decl_id_ident(stx.get_arg(1).get_arg(1));
    if id.is_ident() {
        vec![ns.append(id.get_id())]
    } else {
        Vec::new()
    }
}

/// Whether a declaration's effect holds a constant the port evaluated (a parser, a description,
/// a scalar or a mapping value that later parser terms read), or a parser registration: the
/// definitions E1's entry 5 (a) looks at (instance 3 of step S4n: real Lean on
/// `handover/w11-s4n-work/probes6/NcScalar.lean`, a `noncomputable def n : Nat := 50` read as
/// the precedence of a later parser definition makes that definition fail to compile;
/// fixture `pl_nc_scalar`).
fn evaluates_value(e: &CommandEffect) -> bool {
    use crate::command::outcome::ConstValue;
    !e.parsers.is_empty()
        || !e.categories.is_empty()
        || e.constants.iter().any(|c| {
            matches!(
                c.value,
                ConstValue::Parser(_)
                    | ConstValue::Descr { .. }
                    | ConstValue::Scalar(_)
                    | ConstValue::Mapping(_)
            )
        })
}
