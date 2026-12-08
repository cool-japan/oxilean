//! **What a handler reads of the environment, and how its registrations enter it** (C-b).
//!
//! * [`CommandEnv`]: the questions the elaborators of syntax commands ask (`resolveParserName`,
//!   `getParserAliasInfo`, `leadingIdentBehavior`, `env.contains`, the current namespace, the
//!   open declarations, the main module, and the scope `C₂` of `C₁ in C₂` is elaborated in).
//!   [`ModuleContextEnv`] answers them from a parser context; [`super::scope::ScopeEnv`] is the
//!   same environment in another scope (`with_weak_namespace`, `… in`).
//! * [`realize`]: what `ParserAttribute.add` computes from a registration (the compiled parser,
//!   its tokens in Lean's `collectTokens []` order, its kinds).
//! * [`table_delta`]: the tokens and `category:decl` entries a registration adds to an
//!   environment (what the next command's `tok_add` / `akind_add` show).
//! * [`insert_registration`]: how a registration enters [`OrderedState`] (tier
//!   [`EntryTier::InFile`]) and, for a scoped one, the [`ScopedIndex`] (`addScopedEntry`: the
//!   entry is stored for its namespace and is in force at once if the namespace is active).
//! * [`LocalEntries`]: **the hook for removing `local` entries.** Every local registration is
//!   recorded with the scope depth it was made at; at `end` of that scope the entries returned
//!   by [`LocalEntries::end_scope`] are to be removed from the state ([`OrderedState::remove`]).
//!   Calling it from the `end` command is task 5.1.

use super::outcome::{
    not_implemented, AttrKind, CategoryRegistration, HandlerResult, ParserRegistration,
};
use super::pdef::ConstInfo;
use crate::env::{
    ActiveParser, CategoryDecl, Declarations, EntryKey, EntryScope, EntrySpec, EntryTier,
    OrderedState, Placed, ScopedIndex, ScopedItem, StateError,
};
use crate::grammar::{CompileError, GrammarCompiler};
use crate::name::Name;
use crate::parser::{
    AliasValue, LeadingIdentBehavior, OpenDecl, Options, Parser, ParserConstError, ParserEnv,
    ParserInfo, ParserModuleContext, ParserResolution,
};
use crate::syntax::Syntax;
use std::collections::BTreeSet;
use std::sync::Arc;

/// `Lean.Parser.ParserAliasInfo` with the arity of the alias value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliasInfo {
    /// `declName`.
    pub decl_name: Name,
    /// 0, 1 or 2 (`AliasValue.const`, `unary`, `binary`).
    pub arity: u8,
    /// `stackSz?`.
    pub stack_sz: Option<usize>,
    /// `autoGroupArgs`.
    pub auto_group_args: bool,
}

/// A category as the syntax commands read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryInfo {
    /// `declName`.
    pub decl_name: Name,
    /// `behavior`.
    pub behavior: LeadingIdentBehavior,
}

/// The scope a command inside `… in` is elaborated in: the innermost scope after `section C₁
/// end_local_scope 1` (`expandInCmd`, `Lean/Elab/BuiltinCommand.lean`, lines 555-566), for each
/// `C₁` of a chain `C₁ in C₁' in … C₂`, outermost first.
#[derive(Clone, Debug, PartialEq)]
pub struct InScope {
    /// `getCurrNamespace` there.
    pub curr_namespace: Name,
    /// `getOpenDecls` there (newest first).
    pub open_decls: Arc<[OpenDecl]>,
    /// The options of the scope (no elaborator of a syntax-defining command reads them; kept
    /// for completeness).
    pub options: Options,
}

/// One step from a command's scope to the scope of a command nested in it: the prefix `C₁` of
/// `C₁ in C₂` (`section C₁`, see [`InScope`]), or `with_weak_namespace ns` (the current
/// namespace becomes `ns`, already resolved; task 4.4, C-q).
#[derive(Clone, Debug)]
pub enum ScopeStep {
    /// A prefix of `… in`.
    Prefix(Syntax),
    /// `withWeakNamespace ns`.
    Weak(Name),
}

/// The scope after a list of steps (outermost first), as a caller computes it
/// ([`ModuleContextEnv::with_in_scope`]).
pub type InScopeFn<'a> = dyn Fn(&[ScopeStep]) -> InScope + 'a;

/// What the evaluator of task 4.5 knows about a constant, as a caller layers it
/// ([`ModuleContextEnv::with_consts`]; without it, the toolchain's signatures only).
pub type ConstInfoFn<'a> = dyn Fn(&Name) -> Option<ConstInfo> + 'a;

/// **The environment as the elaborators of syntax commands read it.**
pub trait CommandEnv {
    /// `env.mainModule`.
    fn main_module(&self) -> &Name;

    /// `getCurrNamespace`.
    fn curr_namespace(&self) -> &Name;

    /// `getOpenDecls` (newest first).
    fn open_decls(&self) -> Arc<[OpenDecl]>;

    /// `Parser.resolveParserName` (`resolveParserNameCore`, `Lean/Parser/Extension.lean`, line
    /// 794) with the given current namespace and open declarations, over this environment's
    /// constants, categories and aliases.
    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution>;

    /// `Parser.resolveParserName` in the current namespace with the open declarations.
    fn resolve_parser_name(&self, ident: &Syntax) -> Vec<ParserResolution> {
        self.resolve_parser_name_in(self.curr_namespace(), &self.open_decls(), ident)
    }

    /// The scope `C₂` of `C₁ in … in C₂` is elaborated in, from this environment's scope:
    /// `section`, then `C₁` elaborated, for each prefix `C₁` in order (the scope commands are
    /// those of the context tracker, [`crate::env::context`]). An environment that cannot
    /// elaborate scope commands answers "not implemented".
    fn scope_after_prefixes(&self, prefixes: &[Syntax]) -> HandlerResult<InScope> {
        let steps: Vec<ScopeStep> = prefixes.iter().cloned().map(ScopeStep::Prefix).collect();
        self.scope_after_steps(&steps)
    }

    /// The scope after the steps (`… in` prefixes and `with_weak_namespace`s, outermost
    /// first), from this environment's scope. An environment that cannot elaborate scope
    /// commands answers "not implemented".
    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        let _ = steps;
        not_implemented("`… in`: this environment does not elaborate scope commands")
    }

    /// The alias `alias` (`None`: not a registered alias, `getParserAliasInfo` then gives the
    /// default `{}`).
    fn alias_info(&self, alias: &Name) -> Option<AliasInfo>;

    /// `getParserCategory? env cat`.
    fn category(&self, cat: &Name) -> Option<CategoryInfo>;

    /// `env.contains name` with exporting off (every constant of the file, private ones
    /// included, and every imported one).
    fn contains(&self, name: &Name) -> bool;

    /// The declarations `resolveGlobalName` reads (protected names, `export` aliases, private
    /// names), when the environment has them (task 4.5: the identifiers of a term). `None`:
    /// resolution sees [`CommandEnv::contains`] only.
    fn declarations(&self) -> Option<&dyn Declarations> {
        None
    }

    /// What the evaluator of parser-typed definitions knows about the constant `name` (task
    /// 4.5, [`super::pdef::ConstInfo`]): its signature, its scalar value, that it is a
    /// character mapping, or that it is a constant of the file no handler produced. `None`:
    /// nothing is known.
    fn const_info(&self, name: &Name) -> Option<ConstInfo> {
        let _ = name;
        None
    }

    /// Whether the scope of the command has section variables (`variable`), which
    /// `runTermElabM` puts into the local context of every definition (task 4.5: `withCache` of
    /// `leading_parser`, [`super::pdef::vars`]). `None`: the environment does not know.
    fn section_variables(&self) -> Option<bool> {
        None
    }

    /// The planted fault of the handlers (fault tests only).
    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<super::CommandFault> {
        None
    }
}

/// [`CommandEnv`] over a parser context: the environment snapshot answers resolution, aliases
/// and categories; `contains` is the given predicate (the declarations of the file and of its
/// imports, which the parser's environment does not hold); `in_scope`, when given, elaborates
/// the prefixes of `… in` (the caller's context tracker, [`super::scope::tracker_scope`]).
pub struct ModuleContextEnv<'a> {
    /// The parser context of the command.
    pub context: &'a ParserModuleContext,
    /// The module being elaborated.
    pub main_module: Name,
    /// `env.contains`.
    pub contains: &'a dyn Fn(&Name) -> bool,
    /// The scope after the prefixes of `… in` ([`CommandEnv::scope_after_prefixes`]).
    pub in_scope: Option<&'a InScopeFn<'a>>,
    /// The declarations of the file and its imports ([`CommandEnv::declarations`]).
    pub declarations: Option<&'a dyn Declarations>,
    /// The constants the evaluator of task 4.5 reads ([`CommandEnv::const_info`]).
    pub consts: Option<&'a ConstInfoFn<'a>>,
    /// Whether the scope has section variables ([`CommandEnv::section_variables`]).
    pub section_vars: Option<bool>,
    /// The planted fault.
    #[cfg(feature = "instrument-faults")]
    fault: Option<super::CommandFault>,
}

impl<'a> ModuleContextEnv<'a> {
    /// The environment of a command parsed with `context` in `main_module`.
    pub fn new(
        context: &'a ParserModuleContext,
        main_module: Name,
        contains: &'a dyn Fn(&Name) -> bool,
    ) -> ModuleContextEnv<'a> {
        ModuleContextEnv {
            context,
            main_module,
            contains,
            in_scope: None,
            declarations: None,
            consts: None,
            section_vars: None,
            #[cfg(feature = "instrument-faults")]
            fault: None,
        }
    }

    /// The environment that knows whether the scope has section variables.
    pub fn with_section_variables(mut self, vars: bool) -> ModuleContextEnv<'a> {
        self.section_vars = Some(vars);
        self
    }

    /// The environment with the declarations `resolveGlobalName` reads.
    pub fn with_declarations(mut self, declarations: &'a dyn Declarations) -> ModuleContextEnv<'a> {
        self.declarations = Some(declarations);
        self
    }

    /// The environment with what the evaluator of task 4.5 knows about constants.
    pub fn with_consts(mut self, consts: &'a ConstInfoFn<'a>) -> ModuleContextEnv<'a> {
        self.consts = Some(consts);
        self
    }

    /// The environment with the elaborator of the prefixes of `… in`.
    pub fn with_in_scope(mut self, in_scope: &'a InScopeFn<'a>) -> ModuleContextEnv<'a> {
        self.in_scope = Some(in_scope);
        self
    }

    /// The environment with a planted fault of the handlers.
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: Option<super::CommandFault>) -> ModuleContextEnv<'a> {
        self.fault = fault;
        self
    }
}

impl CommandEnv for ModuleContextEnv<'_> {
    fn main_module(&self) -> &Name {
        &self.main_module
    }

    fn curr_namespace(&self) -> &Name {
        &self.context.curr_namespace
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.context.open_decls.clone()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        self.context
            .env
            .resolve_parser_name(curr_namespace, open_decls, ident)
    }

    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        match self.in_scope {
            Some(f) => Ok(f(steps)),
            None => not_implemented("`… in`: no elaborator of scope commands was given"),
        }
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        alias_info_of(&*self.context.env, alias)
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.context.env.category(cat).map(|c| CategoryInfo {
            decl_name: c.decl_name.clone(),
            behavior: c.behavior,
        })
    }

    fn contains(&self, name: &Name) -> bool {
        (self.contains)(name)
    }

    fn declarations(&self) -> Option<&dyn Declarations> {
        self.declarations
    }

    fn const_info(&self, name: &Name) -> Option<ConstInfo> {
        match self.consts {
            Some(f) => f(name),
            None => super::pdef::core_const_info(name),
        }
    }

    fn section_variables(&self) -> Option<bool> {
        self.section_vars
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<super::CommandFault> {
        self.fault
    }
}

/// The alias information a parser environment holds.
pub fn alias_info_of(env: &dyn ParserEnv, alias: &Name) -> Option<AliasInfo> {
    env.alias(alias).map(|a| AliasInfo {
        decl_name: a.decl_name.clone(),
        arity: match a.value {
            AliasValue::Const(_) => 0,
            AliasValue::Unary(_) => 1,
            AliasValue::Binary(_) => 2,
        },
        stack_sz: a.stack_sz,
        auto_group_args: a.auto_group_args,
    })
}

/// `ParserAttribute.add`, the part that depends on the compiled parser: compiles the
/// registration's description. The caller's compiler decides where referenced constants come
/// from ([`crate::grammar::ConstSource`]).
pub fn realize<C: GrammarCompiler>(
    compiler: &C,
    reg: &ParserRegistration,
) -> Result<C::Parser, CompileError> {
    compiler.compile_descr(&reg.tree)
}

/// What a registration adds to an environment's tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableDelta {
    /// Tokens that were not in the token table (sorted).
    pub tokens: BTreeSet<String>,
    /// `category:decl` entries that were not in the category's kinds (`addLeadingParser` and
    /// `addTrailingParser` insert the declaration name).
    pub kinds: BTreeSet<String>,
    /// Categories added.
    pub categories: BTreeSet<String>,
}

/// The change one parser registration makes to `env`'s tables, given whether it is in force
/// (a scoped registration whose namespace is not active changes nothing until it is
/// activated). `info` is the compiled parser ([`realize`]).
pub fn table_delta(
    env: &dyn ParserEnv,
    reg: &ParserRegistration,
    info: &ParserInfo,
    in_force: bool,
) -> TableDelta {
    let mut delta = TableDelta::default();
    if !in_force {
        return delta;
    }
    let table = env.token_table();
    for token in info.tokens() {
        if !table.contains(&token) {
            delta.tokens.insert(token.to_string());
        }
    }
    let known = env
        .category(&reg.cat)
        .is_some_and(|c| c.kinds.contains(&reg.decl));
    if !known {
        delta.kinds.insert(format!("{}:{}", reg.cat, reg.decl));
    }
    delta
}

/// The change a category declaration makes: the category itself.
pub fn category_delta(env: &dyn ParserEnv, cat: &CategoryRegistration) -> TableDelta {
    let mut delta = TableDelta::default();
    if env.category(&cat.name).is_none() {
        delta.categories.insert(cat.name.to_string());
    }
    delta
}

/// Whether a registration of this kind is in force right after the command, given the active
/// namespaces (`addEntryFn`: global and local entries always, scoped ones when their namespace
/// is active).
pub fn in_force(attr_kind: &AttrKind, active: &dyn Fn(&Name) -> bool) -> bool {
    match attr_kind {
        AttrKind::Global | AttrKind::Local => true,
        AttrKind::Scoped(ns) => active(ns),
    }
}

/// The entry specification of an in-file registration.
pub fn entry_spec(
    reg: &ParserRegistration,
    reg_module: &Name,
    reg_index: Option<u32>,
) -> EntrySpec {
    EntrySpec {
        cat: reg.cat.clone(),
        decl: reg.decl.clone(),
        leading: reg.leading,
        prio: reg.prio,
        scope: reg.attr_kind.entry_scope(),
        reg_module: reg_module.clone(),
        reg_index: match reg.attr_kind {
            AttrKind::Local => None,
            _ => reg_index,
        },
        builtin: false,
    }
}

/// Where an in-file registration goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InFilePlace {
    /// The number of the command.
    pub step: u32,
    /// The place among the command's registrations.
    pub index: u32,
    /// The position of the file in the module order (after every imported module).
    pub file_module: u32,
}

/// **Enters a registration into the state** (`ParserAttribute.add` → `parserExtension.add entry
/// attrKind`):
///
/// * global and local: inserted at [`EntryTier::InFile`] `{ step, activation: 0, module: 0,
///   index }`; a local one is recorded in `locals` at `depth` (the hook of task 5.1);
/// * scoped in `ns`: added to the [`ScopedIndex`] at the end of `ns`'s list, and inserted at the
///   same tier when `ns` is active in `state`.
///
/// `build` compiles the parser the state files (the engine's parser of the description).
#[allow(clippy::too_many_arguments)]
pub fn insert_registration(
    state: &mut OrderedState,
    scoped: &mut ScopedIndex,
    locals: &mut LocalEntries,
    depth: usize,
    spec: EntrySpec,
    place: InFilePlace,
    build: &dyn Fn(&EntrySpec) -> Result<Parser, ParserConstError>,
) -> Result<(), InsertError> {
    let tier = EntryTier::InFile {
        step: place.step,
        activation: 0,
        module: 0,
        index: place.index,
    };
    let active = match &spec.scope {
        EntryScope::Scoped(ns) => {
            scoped.add_in_file(
                ns.clone(),
                Placed {
                    item: ScopedItem::Parser(Arc::new(spec.clone())),
                    module: place.file_module,
                    index: place.index,
                },
            );
            state.active_scopes().contains(ns)
        }
        EntryScope::Global => true,
        EntryScope::Local => {
            locals.record(depth, (spec.cat.clone(), spec.decl.clone()));
            true
        }
    };
    if !active {
        return Ok(());
    }
    let parser = build(&spec).map_err(InsertError::Parser)?;
    state
        .insert(
            tier,
            ActiveParser {
                cat: spec.cat.clone(),
                decl: spec.decl.clone(),
                leading: spec.leading,
                prio: spec.prio,
                parser,
            },
        )
        .map_err(InsertError::State)
}

/// Adds a declared category to the state (`addParserCategory`: a global entry).
pub fn insert_category(state: &mut OrderedState, cat: &CategoryRegistration) {
    state.add_category(
        cat.name.clone(),
        CategoryDecl {
            decl_name: cat.decl_name.clone(),
            behavior: cat.behavior,
        },
    );
}

/// Why [`insert_registration`] failed.
#[derive(Clone, Debug)]
pub enum InsertError {
    /// The parser could not be built.
    Parser(ParserConstError),
    /// The state refused the entry.
    State(StateError),
}

/// **The local-entry hook**: the `local` registrations of each open scope.
#[derive(Clone, Debug, Default)]
pub struct LocalEntries {
    by_depth: Vec<Vec<EntryKey>>,
}

impl LocalEntries {
    /// No local entry.
    pub fn new() -> LocalEntries {
        LocalEntries::default()
    }

    /// Records a local registration made at scope depth `depth` (0: the outermost scope).
    pub fn record(&mut self, depth: usize, key: EntryKey) {
        if self.by_depth.len() <= depth {
            self.by_depth.resize_with(depth + 1, Vec::new);
        }
        self.by_depth[depth].push(key);
    }

    /// The local registrations made at `depth` or deeper, in registration order, forgotten
    /// here: what the `end` that closes scope `depth` removes (`stateStackModify` added them to
    /// the top state only).
    pub fn end_scope(&mut self, depth: usize) -> Vec<EntryKey> {
        if depth >= self.by_depth.len() {
            return Vec::new();
        }
        self.by_depth
            .split_off(depth)
            .into_iter()
            .flatten()
            .collect()
    }

    /// The number of recorded entries.
    pub fn len(&self) -> usize {
        self.by_depth.iter().map(Vec::len).sum()
    }

    /// No recorded entry.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
