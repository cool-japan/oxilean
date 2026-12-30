//! The effect of a leaf command: its handler, the rules of the imports and of the file, and the
//! decisions about the toolchain's kinds.

use super::*;

impl Effects<'_> {
    /// The effect of a leaf command ([`ScopeObserver::leaf`] without step S4n's entry 4).
    pub(super) fn leaf_effect(&mut self, stx: &Syntax, scope: &CommandScope) {
        let registry = &self.frontend.registry;
        let kind = stx.get_kind();
        // An expansion that ran with an unknown macro scope (step S4d, entry 1): a command of
        // it that registers syntax or declares a name under a hygienic name of that scope.
        if has_unknown_scope_ident(stx)
            && (registry.handles(stx)
                || crate::env::context::declared_names(stx)
                    .iter()
                    .any(|d| crate::frontend::hygiene::has_unknown_scope(&d.name)))
        {
            self.set_gap(StateGapCause::MacroScopeUnknown(kind.clone()));
        }
        self.note_user_code(stx, scope);
        self.note_not_parser(registry.innermost(stx), scope);
        self.note_initializer(registry.innermost(stx), scope);
        self.note_text_hatches(registry.innermost(stx));
        // E4 (step S4n, entry 3): toolchain handlers that elaborate generated commands
        // (`deriving`) under a rule from outside the toolchain.
        if let Some(c) = self.generated_not_plain(stx) {
            self.not_plain_gap(c, "E4");
        }
        // The planted fault of step S4s, entry 0: a `deriving` clause counted as unknown again
        // (the command's half is in `toolchain_kind`).
        if self.deriving_counted_unknown()
            && kind != Name::from_parts(&["Lean", "Parser", "Command", "deriving"])
            && super::super::plain_checks::has_deriving(stx)
        {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(Name::from_parts(
                &["Lean", "Parser", "Command", "derivingClass"],
            )));
        }
        // The file's rules for a kind it did not register: the observer's rules of the MOMENT
        // (since step S4w, parts 3b and 3c, the leaves of a command are played one by one, so
        // a rule an earlier part of the same command added is among them, as Lean reads the
        // environment at each node): `elabCommand` tries the file's macros and its newer
        // elaborators before the toolchain's.
        let foreign =
            if self.state.own_kinds.contains_key(&kind) || self.frontend.ignores_foreign_rules() {
                None
            } else {
                self.state
                    .own_rules
                    .may_have_rules(&kind)
                    .then(|| StateGapCause::ElabCommandEffectUnknown(kind.clone()))
            };
        let mut rules = self.rules_to_change();
        #[cfg(feature = "instrument-faults")]
        {
            rules.erasure_any_attribute =
                self.frontend.fault == Some(FrontendFault::ErasureAnyAttribute);
        }
        let added_before = rules.added().len();
        // E3 (step S4n): the context of the rules this command may add, before they are noted.
        let rule_context = self.rule_not_plain_before(stx);
        let erasure;
        {
            let source = &self.frontend.source;
            let is_toolchain = |m: &Name| source.is_toolchain_module(m);
            let kinds = super::super::kinds::ValidKinds::of(self.state, &is_toolchain);
            let test = crate::frontend::rules::KindTest {
                may_hold: &|n| kinds.may_hold(n),
                in_doubt: &|n| kinds.in_doubt(n),
            };
            let (ns, as_data) = (&scope.curr_namespace, self.quotations_as_data());
            erasure = self.with_attr_consts(scope, |consts| {
                rules.note_command(stx, ns, &test, as_data, consts)
            });
        }
        self.note_reducibility(stx, scope, &mut rules);
        // A leaf nested in the command (inside `… in`, an expansion, …) that adds an entry for
        // a kind the tracker takes apart (`open`, `namespace`, …, or a kind the port cannot
        // name): the tracker elaborates a later node of the same command of that kind by its
        // own port, which reads no entry of the file, so its effect is not known. (A later
        // node the EXPANDER is asked about is answered from the rules of the moment: rule
        // R-3c, `Effects::tell_expander`.)
        let added_kinds: Vec<Option<Name>> = rules.added()[added_before..]
            .iter()
            .map(|r| r.kind.clone())
            .collect();
        let taken_apart = added_kinds.iter().find_map(|k| match k {
            None => Some(kind.clone()),
            Some(k) if crate::env::context::takes_apart(k) => Some(k.clone()),
            Some(_) => None,
        });
        self.rules_doubt(&mut rules);
        self.state.own_rules = Arc::new(rules);
        // E3 (step S4n): a rule this command added (`macro_rules`, `elab_rules`, `attribute
        // [macro k]`, `@[macro k]`) whose function Lean elaborates in a context the port cannot
        // show is plain.
        if !added_kinds.is_empty() {
            if let Some(c) = rule_context {
                self.not_plain_gap(c, "E3");
            }
        }
        if let Some(k) = taken_apart {
            if !stx.struct_eq(self.top) && !self.frontend.ignores_foreign_rules() {
                self.set_gap(StateGapCause::ElabCommandEffectUnknown(k));
            }
        }
        // An erasure of an entry the port cannot place (a builtin or imported elaborator,
        // `attribute [-command_elab] Lean.Elab.Command.elabNamespace`): what any later command
        // of the erased kind does is not known.
        if let Some(attr) = self.parser_attribute_of_attribute_command(stx) {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(attr));
        }
        if erasure == Some(crate::frontend::rules::Erasure::Unknown) {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind.clone()));
        }
        if let Some(cause) = foreign {
            self.set_gap(cause);
            return;
        }
        let rebound = self
            .frontend
            .rebound(&registry.innermost(stx).get_kind(), &*self.state);
        if registry.handles(stx) && !rebound {
            // `withExporting`: only a `module` file has a public part to read from.
            let export_view = self.state.export_view.clone().filter(|_| {
                elaborated_exporting_in(registry.innermost(stx), scope.is_public)
                    && !self.frontend.ignores_exporting()
            });
            let mut env = self.state.env(Arc::new(AtomicU64::new(0)));
            if let Some(view) = &export_view {
                env = view.env(env);
            }
            let context = ParserModuleContext {
                env: Arc::new(env),
                options: scope.options.clone(),
                curr_namespace: scope.curr_namespace.clone(),
                open_decls: scope.open_decls.clone(),
            };
            let decls = self.state.scopes.declarations().clone();
            let handler_consts = self.state.handler_consts.clone();
            let contains = |n: &Name| decls.contains(n) || handler_consts.contains(n);
            let own_consts = self.state.own_consts.clone();
            let consts = move |n: &Name| {
                own_consts
                    .get(n)
                    .or_else(|| crate::command::pdef::core_const_info(n))
            };
            let public_decls = export_view.as_ref().map(|v| v.decls(&decls));
            let public_contains = |n: &Name| {
                !is_private_name(n)
                    && (public_decls.as_ref().is_some_and(|d| d.contains(n))
                        || handler_consts.contains(n))
            };
            let mut handler_env =
                ModuleContextEnv::new(&context, self.state.main_module.clone(), &contains)
                    .with_declarations(&decls)
                    .with_consts(&consts)
                    .with_section_variable_names(self.vars_here());
            handler_env.mutual_locals = scope.mutual_locals.clone();
            if export_view.is_some() {
                handler_env = handler_env.with_exporting(&public_contains);
            }
            if decls.is_module && !self.frontend.ignores_own_visibility() {
                handler_env = handler_env.with_module_scope(scope.is_public);
            }
            // `getIRPhases` (`Lean/Compiler/MetaAttr.lean`, lines 79-96): an imported constant
            // (`getModuleIdxFor?` is `some`) is `.comptime` when marked `meta`, else the
            // `irPhases` of its module; one of the file's own is `.runtime` unless marked.
            let runtime_own = self.state.runtime_own.clone();
            let imported = self.state.imported.clone();
            let ignores_marks = self.frontend.ignores_meta_marks();
            let ignores_summary_marks = self.frontend.ignores_summary_marks();
            let source = self.frontend.source.clone();
            let runtime_only = move |n: &Name| match meta_marks::toolchain_module_of(n) {
                Some(module) => {
                    let phases = if ignores_marks {
                        imported.order.get(module).map(|m| m.ir_phases)
                    } else {
                        meta_marks::toolchain_ir_phases(n, &imported.order)
                    };
                    phases == Some(IrPhases::Runtime)
                }
                None if runtime_own.contains(n) => true,
                // A constant of a summary: `.comptime` when the summary marks it `meta`, else its
                // module's `irPhases`. A summary that does not say (made from the grammar
                // dump's records, which have no `isMarkedMeta`) is not refused.
                None => match source.summary_const_mark(n) {
                    Some((module, mark)) => {
                        let marked = match mark {
                            Some(m) => m && !ignores_summary_marks,
                            None => true,
                        };
                        !marked
                            && imported.order.get(module).map(|m| m.ir_phases)
                                == Some(IrPhases::Runtime)
                    }
                    None => false,
                },
            };
            if decls.is_module && !self.frontend.ignores_meta_check() {
                handler_env = handler_env.with_runtime_only(&runtime_only);
            }
            // The modules of the environment: the file and its import closure.
            let order = self.state.imported.clone();
            let main_module = self.state.main_module.clone();
            let has_module = move |m: &Name| *m == main_module || order.order.get(m).is_some();
            handler_env = handler_env.with_modules(&has_module);
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::NoDescrEvaluation) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::PdefDescrNotEvaluated));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::PdefLocalsIgnored) {
                handler_env =
                    handler_env.with_fault(Some(crate::command::CommandFault::PdefLocalsIgnored));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::NoMappingValues) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::PdefMappingNotEvaluated));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::AmbiguousNamesResolved) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::AmbiguousNameFirstOfKind));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::ValueTypesUnchecked) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::PdefValueTypeUnchecked));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::AliasOfDescrDropped) {
                handler_env =
                    handler_env.with_fault(Some(crate::command::CommandFault::AliasOfDescrDropped));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::AliasNameUnchecked) {
                handler_env =
                    handler_env.with_fault(Some(crate::command::CommandFault::AliasNameUnchecked));
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::CategoryDeclsUnchecked) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::CategoryDeclsUnchecked));
            }
            // Every constant the handler asks about (step S4h, S-U0: what its evaluation from
            // text reads, at any depth; [`crate::frontend::text_eval`]).
            let looked_up: crate::frontend::text_eval::NameLog =
                std::cell::RefCell::new(Vec::new());
            let recording = crate::frontend::text_eval::RecordingEnv::new(&handler_env, &looked_up);
            let doubt = self.section_var_doubt(registry.innermost(stx));
            match registry.handle(&recording, stx) {
                Some(Outcome::Registered(e)) | Some(Outcome::NoParserEffect(e)) => {
                    let innermost = registry.innermost(stx);
                    // Entry 5 (a) (step S4n, instance 3): a definition whose constant the port
                    // evaluates (a parser, a description, a scalar, a mapping) or that registers a parser, with a
                    // modifier or attribute off the allow-list: Lean may run other code.
                    let doubt = match doubt {
                        Some(d) => Some(d),
                        None if evaluates_value(&e)
                            && innermost
                                .is_of_kind(&Name::dotted("Lean.Parser.Command.declaration")) =>
                        {
                            let is_parser_attr = |n: &Name| {
                                crate::command::pdef::attr::parser_attribute_category(&recording, n)
                                    .is_some()
                            };
                            // Without a modifier off the list the predicate is the one
                            // `section_var_doubt` already answered (`None`): asked again only
                            // with one (so the planted fault `SectionVarsIgnored` stays what it
                            // says).
                            crate::frontend::plain::what_runs_not_text(innermost, &is_parser_attr)
                                .and_then(|what_runs| {
                                    self.plain_with(
                                        crate::frontend::plain::ElabDecision::Definition,
                                        innermost.get_arg(1),
                                        Some(what_runs),
                                    )
                                    .err()
                                })
                        }
                        None => None,
                    };
                    // Section variables the declaration may use (step S4m, entry 2): its
                    // constants are not entered (undecided), a registration it makes is a gap.
                    let e = match doubt {
                        None => e,
                        Some(why) => {
                            // A registration of a definition in doubt: the gap from here on,
                            // and the effect still applied (the port's best reading, as after
                            // E2's gap). Under the opt-in a foreign rule or instance makes the
                            // gap an assumed row, whose state must be the one the assumption
                            // gives: the registration applied (step S4n, instance 3: skipping
                            // it made 4 assumed rows of the corpus differ from Lean,
                            // `pl_inst_attrp`).
                            if !e.parsers.is_empty() || !e.categories.is_empty() {
                                self.not_plain_gap(why, "E1");
                                #[cfg(feature = "instrument-faults")]
                                if self.frontend.fault == Some(FrontendFault::E1RegistrationSkipped)
                                {
                                    return;
                                }
                                e
                            } else {
                                let mut e = e;
                                let mut doubts = (*self.state.section_var_doubts).clone();
                                doubts.extend(e.constants.drain(..).map(|c| c.name));
                                self.state.section_var_doubts = Arc::new(doubts);
                                e
                            }
                        }
                    };
                    // E2 / E3 (step S4n): a command whose effect a toolchain elaborator
                    // generates and elaborates, or that defines a rule, in a context the port
                    // cannot show is plain: the state is the gap from here on; the effect is
                    // still applied (the port's best reading of the later text, as after every
                    // other gap, so the trees of the commands after it stay what Lean's would
                    // be when the context did not change the effect).
                    let definer = innermost.get_kind();
                    let rule_definer = is_macro_definer(&definer)
                        || definer == *crate::command::macro_cmd::elab_kind()
                        || definer == *crate::command::macro_cmd::binder_predicate_kind();
                    if let Some((c, d)) = self.generating_not_plain(innermost, &e, rule_definer) {
                        self.not_plain_gap(c, d);
                    }
                    if let Some(name) = self.undecided_item(innermost, scope) {
                        self.not_plain_gap(
                            crate::frontend::plain::PlainCondition::UndecidedParserName { name },
                            "entry 1",
                        );
                    }
                    let mut runtime_decl = !scope.is_meta && is_runtime_declaration(innermost);
                    match self.alias_compute_kind(&e, innermost, decls.is_module) {
                        None => {}
                        Some(AliasComputeKind::Meta) => runtime_decl = false,
                        Some(AliasComputeKind::Runtime) => runtime_decl = decls.is_module,
                        Some(AliasComputeKind::NoCode(why)) => {
                            self.set_gap(StateGapCause::CommandNotImplemented(
                                crate::command::outcome::NotImplemented(why),
                            ));
                            return;
                        }
                    }
                    if decls.is_module && runtime_decl {
                        self.note_runtime_constants(&e);
                    }
                    let meta = MetaMarks {
                        constants: !runtime_decl,
                        initializer: scope.is_meta || has_meta_modifier(innermost),
                    };
                    self.apply(&e, &innermost.get_kind(), meta);
                    let ns = scope.curr_namespace.clone();
                    #[cfg(feature = "instrument-faults")]
                    let unscoped = self.frontend.fault == Some(FrontendFault::MacroTermsUnscoped);
                    #[cfg(not(feature = "instrument-faults"))]
                    let unscoped = false;
                    let idents_unchecked = self.frontend.takes_generated_idents_as_found();
                    let locals = self.body_locals(innermost, scope);
                    let own: Vec<Name> = e.constants.iter().map(|c| c.name.clone()).collect();
                    // Asked through `recording`: what the template reads is read by the command.
                    let site = TemplateSite {
                        found: recording.declarations().unwrap_or(&decls),
                        generated: &decls,
                        own: &own,
                        curr_namespace: &ns,
                        open_decls: &scope.open_decls,
                    };
                    let resolve = |id: &Name| {
                        // The definition itself and the elements of its block are locals of the
                        // body (step S4v, eighth run): not followed.
                        if may_name_local(&ns, &locals, id, &no_global_answer) {
                            return Err(MAY_BE_LOCAL);
                        }
                        let found = site.denoted(id);
                        if found.constants.is_empty() && !idents_unchecked {
                            // Step S4t (finding B1 of the S4b review): the identifier of a
                            // macro's term is read as unknown; every candidate of
                            // `resolveGlobalName` (`ns'' ++ id` for each prefix of the current
                            // namespace, and `id`) Lean may have generated is a doubt.
                            let mut p = ns.clone();
                            loop {
                                decls.record_absent(
                                    &p.append(id),
                                    crate::env::generated::AbsentSite::MacroIdent,
                                );
                                if p.is_anonymous() {
                                    break;
                                }
                                p = p.get_prefix();
                            }
                        }
                        if found.constants.is_empty() && unscoped {
                            let lean = Name::mk_simple("Lean").append(id);
                            return Ok(site.denoted(&lean).constants);
                        }
                        if found.in_doubt && !idents_unchecked {
                            return Err(MAY_BE_GENERATED);
                        }
                        Ok(found.constants)
                    };
                    let unhygienic = self.unhygienic(scope);
                    self.note_definer_rules(&e, innermost, scope, &resolve, unhygienic, &|arg| {
                        crate::command::macro_arg::variable_type(&recording, arg)
                    });
                    if e.parsers.is_empty() {
                        self.note_rule_without_parser(&recording, innermost, &ns);
                    }
                    let logged = looked_up.take();
                    self.check_text_evaluation(&e, logged);
                }
                // A declaration in doubt for its section variables that the port's evaluation
                // rejects (it resolved a variable's name globally, or not at all): Lean
                // elaborated it with the variables (no error); its name is undecided.
                Some(Outcome::ElabError(_)) if doubt.is_some() => {
                    // With a parser attribute (`<cat>_parser`), Lean may have registered a
                    // parser the port did not (step S4n, instance 3; `pl_var_attrp`, the wide
                    // side: there Lean refuses the parser type): the gap from here on.
                    let parser_attr = !crate::command::pdef::attr::parser_attrs(
                        &recording,
                        registry.innermost(stx),
                    )
                    .is_empty();
                    #[cfg(feature = "instrument-faults")]
                    let parser_attr = parser_attr
                        && self.frontend.fault != Some(FrontendFault::E1RegistrationSkipped);
                    if let (true, Some(why)) = (parser_attr, doubt.clone()) {
                        self.not_plain_gap(why, "E1");
                    }
                    let names = doubt_decl_names(registry.innermost(stx), &scope.curr_namespace);
                    let mut doubts = (*self.state.section_var_doubts).clone();
                    doubts.extend(names);
                    self.state.section_var_doubts = Arc::new(doubts);
                }
                Some(Outcome::ElabError(m)) => {
                    // "unknown parser" for a name that resolves to a declaration in doubt for
                    // its section variables (step S4m, entry 2): Lean may have a parser there.
                    // The consumer rule (step S4n, entry 1; it covers S4m's section-variable
                    // doubts, S4l's undecided classes and the imported candidates).
                    // Any other refusal may come from what the port took an item for (an alias
                    // that wants arguments, step S4w, part B, entry S4w-94) where Lean takes the
                    // undecided constant before it: the items are asked as in a command that
                    // succeeds.
                    let undecided = match &m.unknown_parser {
                        Some(item) => self.undecided_parser_name(item, scope),
                        None => self.undecided_item(registry.innermost(stx), scope),
                    };
                    if let Some(name) = undecided {
                        self.not_plain_gap(
                            crate::frontend::plain::PlainCondition::UndecidedParserName { name },
                            "entry 1",
                        );
                        return;
                    }
                    let m = m.text;
                    // Step S4r, instance 2 (`command::pdef::accept`, "Where the gap goes"): a
                    // definition whose evaluation the port rejects is still added by Lean, with
                    // `sorry` (`exceptionToSorry`); whether a parser attribute on it, an
                    // `attribute` command, a `syntax` or a later definition that evaluates it
                    // registers depends on Lean's compiler dropping the `sorry` with an unused
                    // argument (`_redArg`), which the port does not run (`pl_val_err`): the
                    // gap from here on, never a claimed "registers nothing". Lean logs an
                    // error at the definition itself (`logException` of `exceptionToSorry`,
                    // `Lean/Elab/Term/TermElabM.lean:1392`), so the evaluator's error stays
                    // among the command's messages, in its own wording (step S4r, instance 3).
                    #[cfg(feature = "instrument-faults")]
                    let skipped = self.frontend.fault == Some(FrontendFault::ElabErrorDeclKnown);
                    #[cfg(not(feature = "instrument-faults"))]
                    let skipped = false;
                    if !skipped
                        && registry
                            .innermost(stx)
                            .is_of_kind(&Name::dotted("Lean.Parser.Command.declaration"))
                    {
                        let cause = StateGapCause::CommandNotImplemented(
                            crate::command::outcome::NotImplemented(format!(
                                "a definition the port's evaluation rejects ({m}): Lean adds it with `sorry`, and whether what evaluates it registers depends on Lean's compiler (step S4r)"
                            )),
                        );
                        self.texts.push(m);
                        self.set_gap(cause);
                        return;
                    }
                    self.texts.push(m);
                    let definer = registry.innermost(stx);
                    self.note_rule_without_parser(&recording, definer, &scope.curr_namespace);
                }
                Some(Outcome::NotImplemented(r)) => {
                    self.set_gap(StateGapCause::CommandNotImplemented(r))
                }
                None => self.set_gap(StateGapCause::CommandNotImplemented(
                    crate::command::outcome::NotImplemented(format!("no handler for {kind}")),
                )),
            }
            return;
        }
        // The command was parsed by a parser in force: one of the file's own registrations, or
        // one of the imports (the toolchain's, global or scoped).
        let Some(definer) = self.state.own_kinds.get(&kind).cloned() else {
            // A kind of the imports: the toolchain's (class 1, `data/core.cmdkinds.jsonl`) or a
            // module summary's (classes 2 and 3), with the rules the imports add
            // ([`crate::frontend::cmdkinds`]).
            if self.frontend.ignores_imported_rules() {
                return;
            }
            let parser_ext = &self.state.parser_ext;
            let active = |ns: &Name| {
                parser_ext
                    .active_by_level()
                    .last()
                    .is_some_and(|a| a.contains(ns))
            };
            let class = self.state.imported_rules.classify(&kind, &active);
            match class {
                ImportedClass::Toolchain => self.toolchain_kind(&kind),
                ImportedClass::NoElaborator => self.texts.push(no_elaborator_message(&kind)),
                ImportedClass::Macro => {
                    self.set_gap(StateGapCause::MacroNotExpanded(kind));
                }
                ImportedClass::Elab => {
                    if !self.frontend.measured_no_effect.contains(&kind) {
                        self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
                    }
                }
                ImportedClass::Unknown(_) => {
                    self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind))
                }
            }
            return;
        };
        let not_expanded = match self.state.own_rules.elaboration(&kind) {
            // `elabCommand`'s last case: Lean's error, nothing else happens.
            OwnElaboration::NoElaborator => {
                self.texts.push(no_elaborator_message(&kind));
                return;
            }
            // A template the tracker did not expand (it cannot be instantiated, or the macro
            // was defined in this very command).
            OwnElaboration::Template(_) => true,
            OwnElaboration::Unknown { macro_like } => macro_like || is_macro_definer(&definer),
        };
        if not_expanded {
            self.set_gap(StateGapCause::MacroNotExpanded(kind));
        } else if !self.frontend.measured_no_effect.contains(&kind) {
            // Case 3 of the no-handler rule: Lean code elaborates the command; a measured list
            // ([`Frontend::with_measured_no_effect`]) may say it leaves the parser state alone.
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
        }
    }
}

impl Effects<'_> {
    /// A command of a toolchain kind that no rule of the imports or of the file and no handler
    /// took: the kind's decision ([`crate::frontend::decisions`], design M2 class 1 as
    /// corrected by step S4f).
    fn toolchain_kind(&mut self, kind: &Name) {
        use crate::frontend::decisions::Decision;
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::ToolchainDecisionsIgnored) {
            return;
        }
        match crate::frontend::decisions::decision(kind) {
            // Followed by the tracker or the driver, or without parser effect by its source.
            Some(Decision::Tracker(_) | Decision::NoEffect(_)) => {}
            // A handler's kind the registry did not take (its handler is bound elsewhere, or
            // the shape is not the handler's): the handler's rule is not applied.
            Some(Decision::Handler(_)) => self.set_gap(StateGapCause::CommandNotImplemented(
                crate::command::outcome::NotImplemented(format!(
                    "no handler took the command of {kind}"
                )),
            )),
            // `elabCommand`'s last case: Lean's error, nothing else happens.
            Some(Decision::NoElaborator(_)) => self.texts.push(no_elaborator_message(kind)),
            // A carrier the tracker did not take apart (no expander, or `#with_exporting` in a
            // `module` file): its carried command is not followed.
            Some(Decision::Carrier { .. } | Decision::Gap(_) | Decision::ElabExpanded(_))
            | None => self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind.clone())),
            // The `deriving` command (step S4s, entry 0): the rule of the text, no parser
            // effect (its instances are read by `frontend::instances`, a foreign rule is the
            // E4 check before this); the planted fault counts it as unknown again.
            Some(Decision::Deriving(_)) => {
                if self.deriving_counted_unknown() {
                    self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind.clone()));
                }
            }
            // A door of the table (step S4i): code taken from the command runs.
            Some(Decision::Door(_)) => {
                if !self.frontend.ignores_doors() {
                    self.set_gap(StateGapCause::UserCodeRunAt { kind: kind.clone() });
                }
            }
            Some(Decision::MacroNotExpanded(_) | Decision::Expanded(_)) => {
                self.set_gap(StateGapCause::MacroNotExpanded(kind.clone()))
            }
        }
    }

    /// The planted fault `DerivingCountedUnknown` (step S4s, entry 0).
    fn deriving_counted_unknown(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.frontend.fault == Some(FrontendFault::DerivingCountedUnknown)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }
}
