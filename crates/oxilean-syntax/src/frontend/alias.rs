//! **Which parser aliases of imported modules are in force** (the initializer rule, design W11
//! M4): a port of what `runInitAttrForMod` (`Lean/Compiler/InitAttr.lean`, lines 192-233, Lean
//! v4.37.0-rc1) decides for the `initialize register_parser_alias …` of an imported module.
//!
//! A parser alias of a module outside the toolchain is registered by an `initialize` of that
//! module (`registerAliasCore`, `Lean/Parser/Extension.lean`, lines 187-191: only while
//! initializers run); the parser extension's state reads the alias table after the imported
//! modules' initializers ran (`ParserExtension.mkInitial`, lines 401-407). Whether the
//! initializer runs in the importing file:
//!
//! ```text
//! initRuntime := Elab.inServer.get opts || mod.irPhases != .runtime        -- line 195
//! for (decl, initDecl) in modEntries do
//!   if !initRuntime && getIRPhases env decl == .runtime then continue      -- lines 225-226
//! ```
//!
//! `getIRPhases` of the initializer's declaration is `.comptime` when it is marked `meta`
//! (written in a `meta section` or as `meta initialize`), else the module's `irPhases`
//! (`Lean/Compiler/MetaAttr.lean`, lines 79-96). So an alias of an imported module `M` is in
//! force iff `Elab.inServer` is set, or `M`'s `irPhases` (as [`crate::module::import_modules`]
//! computes them: `.all` in a file that is not a `module`, `.comptime` below a `meta import`,
//! `.all` under `import all`) are not `.runtime`, or the initializer is `meta`
//! ([`alias_in_force`]). A module the file does not import at all registers nothing.
//!
//! The builtin aliases of the toolchain (`builtin_initialize`, `data/core.aliases.jsonl`) are
//! registered by the `lean` process itself and are always in force.
//!
//! [`AliasesInForce`] is that table for one file: an alias name of a summary resolves to the
//! entry of the module whose initializer registered it, never to a same-named alias of another
//! summary. Two initializers that both run and register the same name make Lean's
//! `registerAliasCore` throw ("alias `x` has already been declared"): the import fails
//! ([`AliasesInForce::duplicates`]).
//!
//! Lean compiles an imported parser registration with the alias table of the importing file
//! (`mkLazyImportedParser env opts s.aliases …`, `Lean/Parser/Extension.lean`, line 397): the
//! registrations and constants whose compilation reaches an alias of the source that differs in
//! the file ([`AliasesInForce::differing`]) are compiled with this table (`super::imported`,
//! step S4b).

use super::layered::ModuleSource;
use crate::engine::core_env::compile_alias;
use crate::engine::toolchain::ToolchainApp;
use crate::env::{EntrySpec, ParserBuilder};
use crate::grammar::{AliasDef, AliasRecord, ConstSource};
use crate::module::{ImportedModule, IrPhases, ModuleOrder};
use crate::name::Name;
use crate::parser::{AliasEntry, Parser, ParserConst, ParserConstError, ParserFn};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// `Elab.inServer` (`Lean/CoreM.lean`, line 48): the option the language server sets.
pub fn in_server_option() -> Name {
    Name::dotted("Elab.inServer")
}

/// Whether the alias an imported module's initializer registers is in force in the importing
/// file (see the [module documentation](self)): `module` is the module as the file's order has
/// it, `meta_initializer` whether the `initialize` is `meta`, `in_server` the option
/// `Elab.inServer`. `None` when the answer depends on whether the initializer is `meta` and the
/// summary does not say.
///
/// ```
/// use oxilean_syntax::frontend::alias::alias_in_force;
/// use oxilean_syntax::module::{ImportedModule, IrPhases};
/// use oxilean_syntax::name::Name;
///
/// let module = |ir_phases| ImportedModule {
///     module: Name::dotted("My.Alias"),
///     import_all: false,
///     is_exported: true,
///     has_data: true,
///     needs_ir_trans: false,
///     ir_phases,
/// };
/// // `public import My.Alias` in a `module` file: a plain `initialize` does not run ...
/// assert_eq!(alias_in_force(&module(IrPhases::Runtime), Some(false), false), Some(false));
/// // ... a `meta initialize` does, and so does any under `meta import` (compile time).
/// assert_eq!(alias_in_force(&module(IrPhases::Runtime), Some(true), false), Some(true));
/// assert_eq!(alias_in_force(&module(IrPhases::Comptime), Some(false), false), Some(true));
/// // The language server runs every initializer.
/// assert_eq!(alias_in_force(&module(IrPhases::Runtime), Some(false), true), Some(true));
/// ```
pub fn alias_in_force(
    module: &ImportedModule,
    meta_initializer: Option<bool>,
    in_server: bool,
) -> Option<bool> {
    let init_runtime = in_server || module.ir_phases != IrPhases::Runtime;
    if init_runtime {
        return Some(true);
    }
    meta_initializer
}

/// An alias a summary of a [`ModuleSource`] registers, with its value evaluated.
#[derive(Clone)]
pub struct SummaryAliasEntry {
    /// The module whose initializer registers it.
    pub module: Name,
    /// Whether the initializer is `meta`; `None` when the producer of the summary does not know.
    pub meta_initializer: Option<bool>,
    /// The record.
    pub record: AliasRecord,
    /// The evaluated value (an error when it does not evaluate).
    pub entry: Result<AliasEntry<Parser>, String>,
}

impl std::fmt::Debug for SummaryAliasEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummaryAliasEntry")
            .field("module", &self.module)
            .field("alias", &self.record.alias)
            .field("meta_initializer", &self.meta_initializer)
            .finish_non_exhaustive()
    }
}

impl SummaryAliasEntry {
    /// The entry of `record`, registered by `module`, its value evaluated by `parsers`.
    pub fn new(
        module: Name,
        meta_initializer: Option<bool>,
        record: AliasRecord,
        parsers: &crate::engine::core_env::CoreParsers,
    ) -> SummaryAliasEntry {
        let entry = compile_alias(parsers.compiler(), &record);
        SummaryAliasEntry {
            module,
            meta_initializer,
            record,
            entry,
        }
    }
}

/// **The aliases of summaries in force in one file** (see the [module documentation](self)).
#[derive(Clone, Debug, Default)]
pub struct AliasesInForce {
    in_force: HashMap<Name, Arc<SummaryAliasEntry>>,
    shadowed: HashSet<Name>,
    /// `(module, alias)`: aliases taken as in force although the rule needs to know whether the
    /// initializer is `meta` and the summary does not say (a summary made from the grammar
    /// dump's records).
    pub unknown: Vec<(Name, Name)>,
    /// Aliases registered by more than one initializer that runs (or by one that runs and the
    /// toolchain's builtin initialisation), with the modules in order: Lean's import throws
    /// "alias `x` has already been declared" at the second.
    pub duplicates: Vec<(Name, Vec<Name>)>,
    /// Aliases in force whose value does not evaluate (a defect of the summary or the compiler).
    pub failures: Vec<String>,
}

impl AliasesInForce {
    /// The aliases in force in a file whose module order is `order`, over the summaries of
    /// `source`.
    pub fn of_order(source: &dyn ModuleSource, order: &ModuleOrder, in_server: bool) -> Self {
        let mut table = AliasesInForce::default();
        let base = source.toolchain().parsers();
        let mut registered: HashMap<Name, Vec<Name>> = HashMap::new();
        for e in source.summary_aliases() {
            let name = e.record.alias.clone();
            table.shadowed.insert(name.clone());
            let Some(module) = order.get(&e.module) else {
                continue;
            };
            let in_force = match alias_in_force(module, e.meta_initializer, in_server) {
                Some(b) => b,
                None => {
                    table.unknown.push((e.module.clone(), name.clone()));
                    true
                }
            };
            if !in_force {
                continue;
            }
            registered
                .entry(name.clone())
                .or_default()
                .push(e.module.clone());
            if let Err(msg) = &e.entry {
                table.failures.push(msg.clone());
            }
            table
                .in_force
                .entry(name)
                .or_insert_with(|| Arc::new(e.clone()));
        }
        // In the file's module order (the order initializers run in).
        let position = |m: &Name| order.modules().iter().position(|x| x.module == *m);
        let mut dups: Vec<(Name, Vec<Name>)> = registered
            .into_iter()
            .filter_map(|(alias, mut modules)| {
                let builtin = base.alias(&alias).is_some();
                if modules.len() < 2 && !builtin {
                    return None;
                }
                modules.sort_by_key(|m| position(m));
                Some((alias, modules))
            })
            .collect();
        dups.sort_by(|a, b| a.0.cmp(&b.0));
        // The entry in force is the first registration (the second one throws).
        for (alias, modules) in &dups {
            if let Some(first) = modules.first() {
                if let Some(e) = source
                    .summary_aliases()
                    .iter()
                    .find(|e| e.record.alias == *alias && e.module == *first)
                {
                    table.in_force.insert(alias.clone(), Arc::new(e.clone()));
                }
            }
        }
        table.duplicates = dups;
        table
    }

    /// The aliases a summary of the source registers whose resolution in this file differs from
    /// the one of `shared` (the source's grammar, which holds every summary's alias): not in
    /// force here, or in force with another module's entry (`mkLazyImportedParser` compiles
    /// imported parsers with the file's table, module `frontend::imported`).
    pub fn differing(&self, shared: &dyn ConstSource) -> HashSet<Name> {
        self.shadowed
            .iter()
            .filter(|n| self.def(n, shared) != shared.alias(n))
            .cloned()
            .collect()
    }

    /// `true` when no summary of the source registers an alias (the table changes nothing).
    pub fn is_empty(&self) -> bool {
        self.shadowed.is_empty()
    }

    /// The modules whose initializers register an alias in force, by alias.
    pub fn in_force(&self) -> impl Iterator<Item = (&Name, &Name)> {
        self.in_force.iter().map(|(a, e)| (a, &e.module))
    }

    /// The alias `name` as the parser reads it: an alias of a summary in force, else (for a
    /// name no summary registers) the alias of `base`.
    pub fn get<'a>(
        &'a self,
        name: &Name,
        base: &'a dyn ParserBuilder,
    ) -> Option<&'a AliasEntry<Parser>> {
        if let Some(e) = self.in_force.get(name) {
            return e.entry.as_ref().ok();
        }
        if self.shadowed.contains(name) {
            return None;
        }
        base.alias(name)
    }

    /// The alias `name` when the `lean` process registers it and no summary
    /// ([`ParserBuilder::builtin_alias`]).
    pub fn builtin<'a>(
        &'a self,
        name: &Name,
        base: &'a dyn ParserBuilder,
    ) -> Option<&'a AliasEntry<Parser>> {
        (!self.shadowed.contains(name))
            .then(|| base.alias(name))
            .flatten()
    }

    /// The alias `name` as a compiler reads it (the same rule as [`AliasesInForce::get`]).
    pub fn def(&self, name: &Name, base: &dyn ConstSource) -> Option<AliasDef> {
        if let Some(e) = self.in_force.get(name) {
            return Some(AliasDef {
                decl: e.record.decl.clone(),
                arity: e.record.arity,
                value: e.record.value.clone().map(Arc::new),
            });
        }
        if self.shadowed.contains(name) {
            return None;
        }
        base.alias(name)
    }
}

/// A parser builder whose aliases are those in force in one file.
pub(crate) struct AliasView {
    pub(crate) base: Arc<dyn ParserBuilder>,
    pub(crate) aliases: Arc<AliasesInForce>,
    /// Imported parsers compiled with the file's table (module `frontend::imported`).
    pub(crate) imported: Option<Arc<super::imported::ImportedCompile>>,
}

impl ParserBuilder for AliasView {
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
        let shared = || self.base.entry_parser(spec);
        match &self.imported {
            Some(imported) => imported.entry_parser(spec, &shared),
            None => shared(),
        }
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.aliases.get(alias, &*self.base)
    }

    fn builtin_alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.aliases.builtin(alias, &*self.base)
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        if let Some(r) = self
            .imported
            .as_ref()
            .and_then(|i| i.parser_of_const(decl_name))
        {
            return r;
        }
        self.base.eval_parser_const(decl_name)
    }

    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        self.base.toolchain_parser(app)
    }
}
