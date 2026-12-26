//! **A module's summary from its own source** ([`ModuleSummary::of_run`], task 5.3, design W11
//! M4): what the driver's run over a module's file gives the files that import it, by Lean's
//! export rules.
//!
//! * **Parser extension entries**: the categories and the global and scoped parser
//!   registrations of the file, in the order the commands made them; never the local ones
//!   (`addLocalEntry` changes the state stack only and never reaches `newEntries`,
//!   `Lean/ScopedEnvExtension.lean`, lines 262-290; `exportEntriesFn`, lines 155-170, exports
//!   `newEntries` at every `.olean` level).
//! * **Parser-typed constants**: the descriptions (`ParserDescr`, `TrailingParserDescr`) and the
//!   parser-typed definitions the command handlers declared, private names in their `_private.`
//!   form, with their definitions (what an importer's `mkParserOfConstant` evaluates) and their
//!   `meta` mark (`isMarkedMeta`: a declaration with the `meta` modifier, one inside a `meta
//!   section`, or a definition a syntax command generates; `Lean/Compiler/MetaAttr.lean`). The
//!   constant records hold the constants whose type is a parser type, as the grammar dump's
//!   `const` records do (a function into `Parser` has a definition and no `const` record).
//! * **Character mappings**: the `mapping` record of every definition whose value a hand-ported
//!   mapping constructor builds (`def m := mkMapping "…" "…"`, Mathlib's
//!   `Mathlib/Util/Superscript.lean:50-58`, [`crate::native::script::mapping_constructor`]),
//!   under the constant's name with the module as `module`. The grammar dump writes a record
//!   only for a mapping a parser of the dumped environment names; the summary has every
//!   mapping the module defines (an importer can name any of them).
//! * **Parser aliases** of the module's `initialize register_parser_alias …`, with whether the
//!   `initialize` is `meta` (the initializer rule of [`super::alias`] reads it).
//! * **Namespaces**: the namespaces the file registered itself (the context tracker's own
//!   namespaces).
//! * **Declarations**: the file's own constants with their `protected` flag, `exported` unless
//!   the name is a private name (the tracker names a declaration of a `module` file private by
//!   default, `applyVisibility`): the declarations the tracker follows and the constants the
//!   command handlers declared (a syntax command's generated definition, whose name an
//!   importer's `mkUnusedBaseName` must avoid: `Lean/Elab/Util.lean`, lines 197-200 and
//!   230-241); and the file's `export` aliases.
//! * **Status**: [`SummaryStatus::Partial`] with the first command whose effect is not known
//!   ([`super::FrontendState::unknown`]), or [`SummaryStatus::Assumed`] when that is
//!   [`super::StateGapCause::UserCodeAssumed`] (step S4j: a run under
//!   [`super::Frontend::assume_user_code`], [`super::summary::ModuleSummary::assumed_user_code`]).
//!
//! # Not here
//!
//! * The namespace export rule of `Lean/Namespace.lean`, lines 23-58 (a name already imported
//!   through a public import is not exported again; names registered only on asynchronous
//!   branches, theorem bodies, are not exported): step S5 of the design. The summary's
//!   namespaces are every namespace the tracker registered for the file.
//! * The order of the `export` aliases: the tracker keeps them by alias (Lean's alias
//!   extension is a map whose fold order the port does not follow); they are written sorted.

use super::driver::FileOutput;
use super::exporting::is_private_name;
use super::summary::{
    ModuleSummary, SummaryAlias, SummaryCategory, SummaryCommandRule, SummaryConst, SummaryDecl,
    SummaryExport, SummaryExportSet, SummaryImport, SummaryParser, SummaryScope, SummaryStatus,
};
use crate::command::cmd_macro::CommandMacro;
use crate::command::outcome::{AttrKind, CommandEffect, ConstValue};
use crate::env::{ConstTable, Declarations};
use crate::grammar::{AliasRecord, DefRecord, DescrTree, MappingRecord, Tree};
use crate::name::Name;

/// What the commands of a file exported so far (the part of a summary the driver collects
/// command by command).
#[derive(Clone, Debug, Default)]
pub(crate) struct ExportLog {
    categories: Vec<SummaryCategory>,
    parsers: Vec<SummaryParser>,
    consts: Vec<SummaryConst>,
    defs: Vec<DefRecord>,
    aliases: Vec<SummaryAlias>,
    /// The character mappings the file's definitions built (`def m := mkMapping "…" "…"`).
    mappings: Vec<MappingRecord>,
    /// The constants the command handlers declared, in order (every one, whatever its type:
    /// the summary's declarations hold them, see [`ModuleSummary::of_run`]).
    handler_decls: Vec<Name>,
    /// The entries of user code of the file's `[init]` declarations ([`super::initializers`]):
    /// the initializers whose code the port does not follow and the functions they store.
    user_code: Vec<crate::frontend::summary::SummaryUserCode>,
    /// The hatches of text evaluation the file's commands declared so far, in order
    /// ([`crate::frontend::summary::TextEvalHatch`], step S4h).
    text_hatches: Vec<crate::frontend::summary::SummaryTextHatch>,
    /// What each text-evaluated constant of the file read (its own lookups and theirs).
    text_deps: std::collections::BTreeMap<Name, std::sync::Arc<[Name]>>,
    /// The simproc declarations of the file (step S4i).
    simprocs: Vec<Name>,
    /// The attributes the file's initializers register, with the registering declaration
    /// (step S4i, decision D4.1).
    attributes_defined: Vec<crate::frontend::summary::SummaryAttributeDef>,
    /// The node kinds of the `by` defaults of the file's binders and fields (step S4i).
    auto_tactic_kinds: std::collections::BTreeSet<Name>,
    /// The structures, inductive types and classes of the file (step S4n, entry 4).
    user_types: std::collections::BTreeSet<Name>,
    /// The instances of the file whose conclusion is not shown harmless (step S4n, entry 4).
    foreign_instances: Vec<String>,
    /// The number of parser extension entries exported so far (the next `reg_index`).
    entries: u32,
}

/// What [`ExportLog::record`] needs to know about the command besides its effect.
pub(crate) struct ExportContext<'a> {
    /// `env.mainModule`.
    pub(crate) main_module: &'a Name,
    /// The constants the command declares are marked `meta`.
    pub(crate) marked_meta: bool,
    /// The command is a `meta initialize` or inside a `meta section`.
    pub(crate) meta_initializer: bool,
    /// The parser-typed constants of the file before the command (the module of an alias's
    /// constant).
    pub(crate) consts: &'a ConstTable,
    /// The planted fault `ExportLocalEntries`: local registrations are exported too.
    pub(crate) export_local: bool,
    /// The planted fault `NoGeneratedDecls`: the constants the handlers declared are left out
    /// of the summary's declarations.
    pub(crate) drop_handler_decls: bool,
}

fn descr_ty(trailing: bool) -> Name {
    Name::dotted(if trailing {
        "Lean.TrailingParserDescr"
    } else {
        "Lean.ParserDescr"
    })
}

fn parser_ty(trailing: bool) -> Name {
    Name::dotted(if trailing {
        "Lean.Parser.TrailingParser"
    } else {
        "Lean.Parser.Parser"
    })
}

impl ExportLog {
    /// Records an attribute an initializer of the file registers (step S4i).
    pub(crate) fn note_attribute_def(
        &mut self,
        def: crate::frontend::summary::SummaryAttributeDef,
    ) {
        self.attributes_defined.push(def);
    }

    /// Records an entry of user code of an `[init]` declaration.
    pub(crate) fn note_user_code(&mut self, entry: crate::frontend::summary::SummaryUserCode) {
        self.user_code.push(entry);
    }

    /// Records what a command registers of user code (step S4i, rule E): its entries, simproc
    /// declarations and the tactic kinds of its `by` defaults.
    pub(crate) fn note_registrations(&mut self, r: &crate::frontend::usercode::Registrations) {
        for entry in &r.entries {
            self.user_code
                .push(crate::frontend::summary::SummaryUserCode {
                    meta: false,
                    entry: entry.clone(),
                });
        }
        self.simprocs.extend(r.simprocs.iter().cloned());
        self.auto_tactic_kinds
            .extend(r.auto_tactic_kinds.iter().cloned());
    }

    /// Records the structures, inductive types and classes a command declares (step S4n).
    pub(crate) fn note_user_types(&mut self, types: &[Name]) {
        self.user_types.extend(types.iter().cloned());
    }

    /// Records the instances a command makes whose conclusion is not shown harmless (step S4n).
    pub(crate) fn note_foreign_instances(&mut self, instances: &[String]) {
        self.foreign_instances.extend(instances.iter().cloned());
    }

    /// The simproc declarations of the file so far.
    pub(crate) fn simprocs(&self) -> &[Name] {
        &self.simprocs
    }

    /// Records a hatch of text evaluation a command of the file declares.
    pub(crate) fn note_text_hatch(&mut self, hatch: crate::frontend::summary::SummaryTextHatch) {
        if !self.text_hatches.contains(&hatch) {
            self.text_hatches.push(hatch);
        }
    }

    /// The hatches of text evaluation the file declared so far.
    pub(crate) fn text_hatches(&self) -> &[crate::frontend::summary::SummaryTextHatch] {
        &self.text_hatches
    }

    /// Records what the text-evaluated constant `constant` read.
    pub(crate) fn note_text_deps(&mut self, constant: Name, deps: std::sync::Arc<[Name]>) {
        self.text_deps.insert(constant, deps);
    }

    /// What the file's text-evaluated constant `constant` read, when it is one.
    pub(crate) fn text_deps(&self, constant: &Name) -> Option<&std::sync::Arc<[Name]>> {
        self.text_deps.get(constant)
    }

    /// Adds what `effect` exports.
    pub(crate) fn record(&mut self, effect: &CommandEffect, cx: &ExportContext<'_>) {
        for c in &effect.categories {
            self.categories.push(SummaryCategory {
                name: c.name.clone(),
                decl: c.decl_name.clone(),
                behavior: c.behavior,
                reg_index: Some(self.entries),
            });
            self.entries = self.entries.saturating_add(1);
        }
        if !cx.drop_handler_decls {
            self.handler_decls
                .extend(effect.constants.iter().map(|c| c.name.clone()));
        }
        for c in &effect.constants {
            match &c.value {
                ConstValue::Descr { trailing, tree } => {
                    self.consts.push(SummaryConst {
                        name: c.name.clone(),
                        ty: descr_ty(*trailing),
                        meta: Some(cx.marked_meta),
                    });
                    self.defs.push(DefRecord {
                        name: c.name.clone(),
                        form: "descr".to_owned(),
                        trailing: Some(*trailing),
                        tree: Some((**tree).clone()),
                        params: None,
                        body: None,
                        reason: None,
                        type_pp: None,
                        refs: None,
                        error: None,
                        module: cx.main_module.clone(),
                        package: String::new(),
                        file: String::new(),
                        line: None,
                        end_line: None,
                    });
                }
                ConstValue::Parser(def) => {
                    if def.sig.params.is_empty() {
                        self.consts.push(SummaryConst {
                            name: c.name.clone(),
                            ty: parser_ty(def.sig.trailing),
                            meta: Some(cx.marked_meta),
                        });
                    }
                    let mut record = def.record.clone();
                    record.module = cx.main_module.clone();
                    self.defs.push(record);
                }
                ConstValue::Mapping(record) => self.mappings.push((**record).clone()),
                ConstValue::Category | ConstValue::Scalar(_) | ConstValue::MappingType => {}
            }
        }
        for reg in &effect.parsers {
            let scope = match &reg.attr_kind {
                AttrKind::Global => SummaryScope::Global,
                AttrKind::Scoped(ns) => SummaryScope::Scoped(ns.clone()),
                // A local entry is never exported.
                AttrKind::Local if cx.export_local => SummaryScope::Global,
                AttrKind::Local => continue,
            };
            let origin = match &*reg.tree {
                DescrTree::Parser { .. } => "parser",
                _ => "descr",
            };
            self.parsers.push(SummaryParser {
                cat: reg.cat.clone(),
                decl: reg.decl.clone(),
                kind: Some(reg.kind.clone()),
                leading: reg.leading,
                prec: Some(reg.prec),
                lhs_prec: reg.lhs_prec,
                prio: reg.prio,
                origin: origin.to_owned(),
                scope,
                reg_index: self.entries,
                decl_module: cx.main_module.clone(),
                file: String::new(),
                line: None,
                refs: Vec::new(),
                tree_form: "descr".to_owned(),
                tree: Tree::Descr((*reg.tree).clone()),
            });
            self.entries = self.entries.saturating_add(1);
        }
        for a in &effect.aliases {
            let decl_module = match cx.consts.get(&a.decl).and_then(|i| i.module.clone()) {
                Some(m) => m,
                None => cx.main_module.clone(),
            };
            self.aliases.push(SummaryAlias {
                record: AliasRecord {
                    alias: a.alias.clone(),
                    arity: a.arity,
                    decl: a.decl.clone(),
                    decl_module,
                    kind: Some(a.kind.clone()),
                    stack_size: a.stack_size.and_then(|n| u32::try_from(n).ok()),
                    auto_group_args: a.auto_group_args,
                    new_here: true,
                    value: Some(a.value.clone()),
                },
                meta_initializer: Some(cx.meta_initializer),
            });
        }
    }
}

impl ModuleSummary {
    /// **The summary of `module` from the driver's run over its file** (see the
    /// [module documentation](self)). The module is the run's own `env.mainModule`
    /// ([`super::FileConfig::main_module`]): run the file with the module's name so that its
    /// private names and declarations are the ones its importers see.
    ///
    /// ```
    /// use oxilean_syntax::frontend::summary::ModuleSummary;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    ///
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let mut config = FileConfig::plain("My/Tok.lean");
    /// config.main_module = Name::dotted("My.Tok");
    /// let text = "import Lean\nsyntax \"w11tok\" : term\nlocal syntax \"w11loc\" : term\n";
    /// let out = frontend.parse_file(text, &config);
    /// let summary = ModuleSummary::of_run(&out);
    /// assert_eq!(summary.module, Name::dotted("My.Tok"));
    /// // The global registration is exported, the local one is not.
    /// assert_eq!(summary.parsers.len(), 1);
    /// assert!(summary.status == Default::default());
    /// ```
    pub fn of_run(out: &FileOutput) -> ModuleSummary {
        let last = out.commands.last().map_or(&out.header.after, |c| &c.after);
        let header = &out.header.after.imported;
        let mut s = ModuleSummary::new(last.main_module.clone(), header.is_module);
        s.imports = header.imports.iter().map(SummaryImport::from).collect();
        let log = &last.exports;
        s.categories = log.categories.clone();
        s.parsers = log.parsers.clone();
        s.consts = log.consts.clone();
        s.defs = log.defs.clone();
        s.aliases = log.aliases.clone();
        s.mappings = log.mappings.clone();
        let mut namespaces: Vec<Name> = last.scopes.namespaces().own().cloned().collect();
        namespaces.retain(|n| !n.is_anonymous());
        namespaces.sort();
        s.namespaces = namespaces;
        let decls = last.scopes.declarations();
        // The tracker's declarations, and the constants the command handlers declared (the
        // definitions a `syntax`, `notation`, `macro`, … command generates, which the tracker
        // does not see): every one is a constant of the module's environment, which the
        // importers' `env.contains` reads (`mkUnusedBaseName` through `Macro.hasDecl`,
        // `Lean/Elab/Util.lean`, lines 197-200, 230-241).
        let mut names: Vec<&Name> = decls.own.names().collect();
        names.extend(log.handler_decls.iter());
        names.sort();
        names.dedup();
        s.decls = names
            .into_iter()
            .map(|n| SummaryDecl {
                name: n.clone(),
                protected: decls.is_protected(n),
                exported: !is_private_name(n),
            })
            .collect();
        let mut exports: Vec<SummaryExport> = decls
            .own
            .alias_pairs()
            .map(|(alias, target)| SummaryExport {
                alias: alias.clone(),
                target: target.clone(),
            })
            .collect();
        exports.sort_by(|a, b| (&a.alias, &a.target).cmp(&(&b.alias, &b.target)));
        s.exports = exports;
        // Seventh run of S4v: the targets Lean may have given an alias besides the port's
        // (`env::context::open`), for the importers' enumeration of what Lean can ask.
        let (possible, sets) = decls
            .own
            .possible_aliases_for_summary(crate::env::generated::EXPANDED_TOUCHED_NAMES);
        let pair = |(alias, target)| SummaryExport { alias, target };
        s.possible_exports = possible.into_iter().map(pair).collect();
        // Step S4w: an alias with more of them than are listed.
        let set = |(alias, targets)| SummaryExportSet { alias, targets };
        s.possible_export_sets = sets.into_iter().map(set).collect();
        // The macro and elaborator entries: the global and scoped ones are the attributes'
        // `newEntries` (`ScopedEnvExtension`, no `exportEntry?`: exported at every level).
        s.command_rules = Some(
            last.own_rules
                .added()
                .iter()
                .filter_map(|r| {
                    let scope = match &r.scope {
                        AttrKind::Global => SummaryScope::Global,
                        AttrKind::Scoped(ns) => SummaryScope::Scoped(ns.clone()),
                        AttrKind::Local => return None,
                    };
                    Some(SummaryCommandRule {
                        kind: r.kind.clone(),
                        elab: r.elab,
                        scope,
                        code: r.code.as_deref().cloned(),
                        template: r.template.as_deref().map(CommandMacro::record),
                    })
                })
                .collect(),
        );
        s.macro_codes = Some(
            last.own_rules
                .codes()
                .map(
                    |(constant, code)| crate::frontend::summary::SummaryMacroCode {
                        constant: constant.clone(),
                        code: code.clone(),
                    },
                )
                .collect(),
        );
        s.user_code = Some(log.user_code.clone());
        let mut simprocs = log.simprocs.clone();
        simprocs.sort();
        simprocs.dedup();
        s.simprocs = Some(simprocs);
        s.attributes_defined = Some(log.attributes_defined.clone());
        s.auto_tactic_kinds = Some(log.auto_tactic_kinds.iter().cloned().collect());
        s.user_types = Some(log.user_types.iter().cloned().collect());
        s.foreign_instances = Some(log.foreign_instances.clone());
        s.instance_namespaces = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.instance_namespaces());
        s.aux_names = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.written_aux_names());
        s.extending = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.extending_names());
        if let Some(g) = last.scopes.declarations().generated.as_ref() {
            let (names, patterns) =
                g.touched_for_summary(crate::env::generated::EXPANDED_TOUCHED_NAMES);
            s.touched = Some(names);
            s.touched_patterns = patterns;
        }
        s.parentless = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.parentless_names());
        s.parentless_extra = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.parentless_extra_names());
        s.decl_kinds = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.kind_entries());
        s.decl_structs = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.struct_entries());
        s.rewritten = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.rewritten_names());
        s.variable_let_recs = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .and_then(|g| g.variable_let_rec_names());
        s.stored_tactics = last
            .scopes
            .declarations()
            .generated
            .as_ref()
            .map(|g| g.stored_tactic());
        s.text_eval_hatches = Some(log.text_hatches.clone());
        s.text_eval_deps = Some(
            log.text_deps
                .iter()
                .map(
                    |(constant, deps)| crate::frontend::summary::SummaryTextDeps {
                        constant: constant.clone(),
                        deps: deps.to_vec(),
                    },
                )
                .collect(),
        );
        // `mkLazyImportedParser` in every importer evaluates the compiled constants with the
        // hatches in force at the end of the module (an `implemented_by` / `extern` cannot be
        // added from another module, `Lean/Attributes.lean`, line 327; a `csimp` lemma changes
        // only code compiled after it, `Lean/Compiler/CSimpAttr.lean`, lines 98-100).
        let hatches: Vec<&crate::frontend::summary::SummaryTextHatch> = last
            .imported_hatches
            .iter()
            .chain(log.text_hatches.iter())
            .collect();
        s.text_eval_differs = log.text_deps.iter().find_map(|(constant, deps)| {
            std::iter::once(constant)
                .chain(deps.iter())
                .find_map(|through| {
                    hatches
                        .iter()
                        .find(|h| h.applies_to(through))
                        .map(|h| (through, *h))
                })
                .map(|(through, hatch)| crate::frontend::summary::TextEvalDiff {
                    constant: constant.clone(),
                    through: through.clone(),
                    hatch: hatch.clone(),
                })
        });
        s.assumed_user_code = last.assumes_user_code;
        s.status = match &last.unknown {
            None => SummaryStatus::Complete,
            Some(crate::frontend::StateGap {
                command_index,
                cause: crate::frontend::StateGapCause::UserCodeAssumed { first, .. },
            }) => SummaryStatus::Assumed {
                first_command: *command_index,
                entry: first.summary_text(),
            },
            Some(gap) => SummaryStatus::Partial {
                command_index: gap.command_index,
                cause: gap.cause.summary_text(),
            },
        };
        s
    }
}
