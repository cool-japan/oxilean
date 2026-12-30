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
//! * [`insert_registration`]: how a registration enters the parser extension's state stack
//!   ([`ParserStateStack`], tier [`EntryTier::InFile`]): `addCore` by its attribute kind, so a
//!   global entry enters every scope's state, a scoped one the scoped index (and the states
//!   where its namespace is active), and a `local` one the innermost scope's state, which the
//!   `end` of that scope pops (`addLocalEntry`; this replaced the earlier hook `LocalEntries`).

use super::outcome::{
    not_implemented, AttrKind, CategoryRegistration, HandlerResult, ParserRegistration,
};
use super::pdef::vars::ScopeVars;
use super::pdef::ConstInfo;
use crate::env::context::Visibility;
use crate::env::stack::{ParserStateStack, StackError, StackReport};
use crate::env::{CategoryDecl, Declarations, EntrySpec, EntryTier};
use crate::grammar::{CompileError, GrammarCompiler};
use crate::name::Name;
use crate::parser::{
    AliasValue, LeadingIdentBehavior, OpenDecl, Options, Parser, ParserConstError, ParserConstType,
    ParserEnv, ParserInfo, ParserModuleContext, ParserResolution,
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
    /// `getSyntaxKindOfParserAlias?`: the node kind it was registered with.
    pub kind: Option<Name>,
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

    /// The type of the parser constant `name` (`Parser`, `TrailingParser`, `ParserDescr`,
    /// `TrailingParserDescr`), when the environment has it among its parser-typed constants;
    /// `None` for any other constant or when the environment does not know.
    fn parser_const_type(&self, name: &Name) -> Option<ParserConstType> {
        let _ = name;
        None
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

    /// [`CommandEnv::contains`] asked for a new declaration's own name
    /// (`checkNotAlreadyDeclared`, step S4v): the same answer, but no read of the constant's
    /// value, so a wrapper that records the constants a handler reads (the text evaluation's
    /// dependencies) does not record it.
    fn contains_new_name(&self, name: &Name) -> bool {
        self.contains(name)
    }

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

    /// Whether a section variable may win over the constant `name` where a definition of the
    /// command names it by an identifier (`resolveLocalName`, `Lean/ResolveName.lean`, line 477:
    /// a variable of the name, or of a prefix of it, before every constant). `true` wherever the
    /// environment has variables, or does not know, and cannot say their names.
    fn section_variable_may_be(&self, name: &Name) -> bool {
        let _ = name;
        self.section_variables() != Some(false)
    }

    /// `Some` when the command is an element of a `mutual` block, whose declarations are
    /// elaborated in the current namespace whatever their names (`expandMutualElement`,
    /// `Lean/Elab/Declaration.lean:252-270`: no `expandNamespacedDeclaration` for an element):
    /// the local declarations of the block's elements (short name, full user name).
    fn mutual_locals(&self) -> Option<Arc<[(Name, Name)]>> {
        None
    }

    /// Runs `ask`, whose questions look for a name Lean may have generated
    /// ([`Declarations::note_absent`]) and read no value: an environment that records what a
    /// handler reads (`frontend::text_eval`) does not record them, or a definition would
    /// depend on every constant its body names, evaluated or not (`dq_user_detect`; step S4w, part
    /// B, entry S4w-100). The default runs it; an environment that wraps another hands it on.
    fn without_reading(&self, ask: &mut dyn FnMut()) {
        ask();
    }

    /// Whether the declaration of the category `cat` is hidden by the module system where the
    /// command is elaborated: `isExporting` holds (a non-local `syntax` of a `module` file,
    /// `Lean/Elab/Syntax.lean`, line 432) and `cat.declName` is a constant only without exporting
    /// (`!(← hasConst cat.declName) && (← withoutExporting <| hasConst cat.declName)`, lines
    /// 94 and 434), so that Lean answers "unknown category `cat`, must be imported publicly".
    /// `false` when exporting is off or the environment does not know.
    fn category_needs_public_import(&self, cat: &Name) -> bool {
        let _ = cat;
        false
    }

    /// `Visibility.isInferredPublic` where a declaration the command adds is elaborated
    /// (`Lean/Elab/DeclModifiers.lean`, lines 84-85, under `elabDeclaration`'s
    /// `withExporting (isExporting := scope.isPublic)`, `Lean/Elab/Declaration.lean`, line 162):
    /// whether a declaration with the written `visibility` keeps its name (otherwise it is
    /// `mkPrivateName env n`). The default is a file that is not a `module`: everything but
    /// `private` is public.
    fn infers_public(&self, visibility: Visibility) -> bool {
        visibility != Visibility::Private
    }

    /// `getIRPhases env parser == .runtime` (`Lean/Compiler/MetaAttr.lean`, lines 75-91): in a
    /// `module` file, a parser constant that is not marked `meta` (`isMarkedMeta`) and whose
    /// module is imported for run time only (`irPhases`: not `import all`, no `meta import` on
    /// the way), or one of the file's own declarations not marked `meta`; `elabParserName?`
    /// then throws "must be marked or imported as `meta`" (`Lean/Elab/Syntax.lean`, lines
    /// 100-101). `false` in a file that is not a `module` (`.all`) or when the environment does
    /// not know.
    fn parser_runtime_only(&self, parser: &Name) -> bool {
        let _ = parser;
        false
    }

    /// Whether the environment holds the module `module` (the file itself or one of its
    /// imports); `None` when the environment does not say. A hand port of a function of a
    /// module outside the toolchain (Mathlib's `mkMapping`) applies only to the constant of that
    /// module (finding A-F5 of the S4b review): a constant of the same name in an environment
    /// without the module is another function.
    fn has_module(&self, module: &Name) -> Option<bool> {
        let _ = module;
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
    /// The section variables ([`CommandEnv::section_variable_may_be`]), when they are known.
    pub section_var_names: Option<ScopeVars>,
    /// `env.contains` with exporting on (`Environment.isExporting`: the public part of the
    /// environment), when the command is elaborated with exporting on; `None`: exporting off.
    pub exporting: Option<&'a dyn Fn(&Name) -> bool>,
    /// In a `module` file, whether the scope is public (`Scope.isPublic`, a `public section`);
    /// `None` for a file that is not a `module` ([`CommandEnv::infers_public`]).
    pub module_scope_public: Option<bool>,
    /// Whether a parser constant's IR phases are run time only
    /// ([`CommandEnv::parser_runtime_only`]); `None`: the environment does not know.
    pub runtime_only: Option<&'a dyn Fn(&Name) -> bool>,
    /// Whether the environment holds a module ([`CommandEnv::has_module`]); `None`: the
    /// environment does not know.
    pub modules: Option<&'a dyn Fn(&Name) -> bool>,
    /// The local declarations of the `mutual` block of the command
    /// ([`CommandEnv::mutual_locals`]).
    pub mutual_locals: Option<Arc<[(Name, Name)]>>,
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
            section_var_names: None,
            exporting: None,
            module_scope_public: None,
            runtime_only: None,
            modules: None,
            mutual_locals: None,
            #[cfg(feature = "instrument-faults")]
            fault: None,
        }
    }

    /// The environment of a command of a `module` file whose scope is public (`is_public`: inside
    /// a `public section`) or not: a declaration it adds without `public` is private outside a
    /// `public section` ([`CommandEnv::infers_public`]).
    ///
    /// ```
    /// use oxilean_syntax::command::{CommandEnv, ModuleContextEnv};
    /// use oxilean_syntax::env::context::Visibility;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("module\n", &FileConfig::plain("A.lean"));
    /// let context = out.header.after.module_context();
    /// let contains = |_: &Name| false;
    /// let env = ModuleContextEnv::new(&context, Name::mk_simple("A"), &contains);
    /// assert!(env.infers_public(Visibility::Regular)); // not known to be a module
    /// let env = env.with_module_scope(false);
    /// assert!(!env.infers_public(Visibility::Regular));
    /// assert!(env.infers_public(Visibility::Public));
    /// ```
    pub fn with_module_scope(mut self, is_public: bool) -> ModuleContextEnv<'a> {
        self.module_scope_public = Some(is_public);
        self
    }

    /// The environment that knows which parser constants are for run time only
    /// ([`CommandEnv::parser_runtime_only`]).
    ///
    /// ```
    /// use oxilean_syntax::command::env::check_parser_meta;
    /// use oxilean_syntax::command::ModuleContextEnv;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("module\n", &FileConfig::plain("A.lean"));
    /// let context = out.header.after.module_context();
    /// let contains = |_: &Name| false;
    /// let runtime = |n: &Name| n.to_string() == "myp";
    /// let env = ModuleContextEnv::new(&context, Name::mk_simple("A"), &contains)
    ///     .with_runtime_only(&runtime);
    /// assert!(check_parser_meta(&env, &Name::mk_simple("myp")).is_err());
    /// assert!(check_parser_meta(&env, &Name::mk_simple("q")).is_ok());
    /// ```
    pub fn with_runtime_only(
        mut self,
        runtime_only: &'a dyn Fn(&Name) -> bool,
    ) -> ModuleContextEnv<'a> {
        self.runtime_only = Some(runtime_only);
        self
    }

    /// The environment that knows which modules it holds ([`CommandEnv::has_module`]).
    ///
    /// ```
    /// use oxilean_syntax::command::{CommandEnv, ModuleContextEnv};
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("import Lean\n", &FileConfig::plain("A.lean"));
    /// let context = out.header.after.module_context();
    /// let contains = |_: &Name| false;
    /// let env = ModuleContextEnv::new(&context, Name::mk_simple("A"), &contains);
    /// assert_eq!(env.has_module(&Name::mk_simple("Lean")), None);
    /// let modules = |m: &Name| m.to_string() == "Lean";
    /// let env = env.with_modules(&modules);
    /// assert_eq!(env.has_module(&Name::mk_simple("Lean")), Some(true));
    /// assert_eq!(env.has_module(&Name::dotted("Mathlib.Util.Superscript")), Some(false));
    /// ```
    pub fn with_modules(mut self, modules: &'a dyn Fn(&Name) -> bool) -> ModuleContextEnv<'a> {
        self.modules = Some(modules);
        self
    }

    /// The environment of a command elaborated with exporting on (`withExporting`), where
    /// `public_contains` is `env.contains` of the public part. The parser context's environment
    /// is the caller's: it must already resolve names in the public part.
    ///
    /// ```
    /// use oxilean_syntax::command::env::check_category_public;
    /// use oxilean_syntax::command::ModuleContextEnv;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "module\nimport Lean.Data.Json.Elab\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    /// let context = out.header.after.module_context();
    /// // `Lean.Data.Json.Elab` is imported without `public`: its category `json` is a
    /// // constant of the private part only.
    /// let contains = |n: &Name| n.to_string() == "Lean.Parser.Category.json";
    /// let public_contains = |_: &Name| false;
    /// let env = ModuleContextEnv::new(&context, Name::mk_simple("A"), &contains);
    /// let json = Name::mk_simple("json");
    /// assert!(check_category_public(&env, &json).is_ok()); // exporting off
    /// let env = env.with_exporting(&public_contains);
    /// assert!(check_category_public(&env, &json).is_err());
    /// ```
    pub fn with_exporting(
        mut self,
        public_contains: &'a dyn Fn(&Name) -> bool,
    ) -> ModuleContextEnv<'a> {
        self.exporting = Some(public_contains);
        self
    }

    /// The environment that knows whether the scope has section variables, and not which.
    pub fn with_section_variables(mut self, vars: bool) -> ModuleContextEnv<'a> {
        self.section_vars = Some(vars);
        self.section_var_names = None;
        self
    }

    /// The environment that knows the section variables of the scope.
    pub fn with_section_variable_names(mut self, vars: ScopeVars) -> ModuleContextEnv<'a> {
        self.section_vars = Some(vars.any);
        self.section_var_names = Some(vars);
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

    fn parser_const_type(&self, name: &Name) -> Option<ParserConstType> {
        self.context.env.parser_const_type(name)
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

    fn section_variable_may_be(&self, name: &Name) -> bool {
        match &self.section_var_names {
            Some(vars) => vars.may_name(name),
            None => self.section_vars != Some(false),
        }
    }

    fn mutual_locals(&self) -> Option<Arc<[(Name, Name)]>> {
        self.mutual_locals.clone()
    }

    fn category_needs_public_import(&self, cat: &Name) -> bool {
        let Some(public_contains) = self.exporting else {
            return false;
        };
        self.category(cat)
            .is_some_and(|c| !public_contains(&c.decl_name) && (self.contains)(&c.decl_name))
    }

    fn parser_runtime_only(&self, parser: &Name) -> bool {
        self.runtime_only.is_some_and(|f| f(parser))
    }

    fn has_module(&self, module: &Name) -> Option<bool> {
        self.modules.map(|f| f(module))
    }

    fn infers_public(&self, visibility: Visibility) -> bool {
        match self.module_scope_public {
            Some(is_public) => visibility.is_inferred_public(is_public, true),
            None => visibility.is_inferred_public(false, false),
        }
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<super::CommandFault> {
        self.fault
    }
}

/// The check of `elabSyntax` and `elabParserName?` on a category under exporting
/// (`Lean/Elab/Syntax.lean`, lines 93-95 and 433-436): "unknown category `cat`, must be
/// imported publicly" when [`CommandEnv::category_needs_public_import`] holds.
///
/// ```
/// use oxilean_syntax::command::env::check_category_public;
/// use oxilean_syntax::command::ModuleContextEnv;
/// use oxilean_syntax::frontend::{FileConfig, Frontend};
/// use oxilean_syntax::name::Name;
/// let frontend = Frontend::toolchain().expect("shipped data");
/// let text = "module\nimport Lean.Data.Json.Elab\n";
/// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
/// let context = out.header.after.module_context();
/// // `Lean.Data.Json.Elab` is imported without `public`: its category `json` is a
/// // constant of the private part only.
/// let contains = |n: &Name| n.to_string() == "Lean.Parser.Category.json";
/// let public_contains = |_: &Name| false;
/// let env = ModuleContextEnv::new(&context, Name::mk_simple("A"), &contains);
/// let json = Name::mk_simple("json");
/// assert!(check_category_public(&env, &json).is_ok()); // exporting off
/// let env = env.with_exporting(&public_contains);
/// assert!(check_category_public(&env, &json).is_err());
/// ```
pub fn check_category_public(env: &dyn CommandEnv, cat: &Name) -> HandlerResult<()> {
    if env.category_needs_public_import(cat) {
        return super::outcome::elab_error(format!(
            "unknown category `{cat}`, must be imported publicly"
        ));
    }
    Ok(())
}

/// The check of `elabParserName?` on a parser constant (`Lean/Elab/Syntax.lean`, lines
/// 99-101): "Declaration `p` must be marked or imported as `meta` to be used as parser" when
/// [`CommandEnv::parser_runtime_only`] holds (see [`ModuleContextEnv::with_runtime_only`] for an
/// example).
pub fn check_parser_meta(env: &dyn CommandEnv, parser: &Name) -> HandlerResult<()> {
    if env.parser_runtime_only(parser) {
        let shown = const_name_shown(env, parser);
        return super::outcome::elab_error(format!(
            "Declaration `{shown}` must be marked or imported as `meta` to be used as parser"
        ));
    }
    Ok(())
}

/// The name `MessageData.ofConstName c` shows (`ppConstNameWithInfos`, `delabConst`,
/// `Lean/PrettyPrinter/Delaborator/Builtins.lean`, lines 90-115, with `pp.fullNames` and
/// `pp.privateNames` off): the shortest name that resolves to `c` alone in the current namespace
/// and open declarations ([`crate::env::names::unresolve_name_global`]); a constant the
/// environment does not hold as itself, without its private prefix; otherwise one that cannot
/// be referred to, inaccessible (the macro scope `_delabConst`, which the formatter's
/// `sanitizeNames` shows as `c✝`). Without the environment's declarations: the name without its
/// private prefix.
fn const_name_shown(env: &dyn CommandEnv, c0: &Name) -> String {
    let Some(decls) = env.declarations() else {
        return super::names::private_to_user_name(c0).to_string();
    };
    let open = env.open_decls();
    if let Some(c) =
        crate::env::names::unresolve_name_global(decls, env.curr_namespace(), &open, c0)
    {
        return c.to_string();
    }
    let erased = c0.erase_macro_scopes();
    let user = super::names::private_to_user_name(&erased);
    if !decls.contains(c0) {
        // `mkPrivateName env (privateToUserName c) == c`: private to this module.
        if user != erased && super::names::mk_private_name(env.main_module(), &user) == erased {
            return user.to_string();
        }
        return c0.to_string();
    }
    format!("{user}\u{271d}")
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
        kind: a.kind.clone(),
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
    /// The number of the scope operation within the command that adds the entry (activations
    /// and registrations counted together, in the order they happen; 0 when the caller does
    /// not count them).
    pub activation: u32,
    /// The place among the file's registrations.
    pub index: u32,
    /// The position of the file in the module order (after every imported module).
    pub file_module: u32,
}

/// **Enters a registration into the state stack** (`ParserAttribute.add` →
/// `parserExtension.add entry attrKind` → `ScopedEnvExtension.addCore`,
/// `Lean/ScopedEnvExtension.lean:289-293`) at [`EntryTier::InFile`] `{ step, activation,
/// module: 0, index }`:
///
/// * global: into every scope's state ([`ParserStateStack::add_entry`]);
/// * scoped in `ns`: at the end of `ns`'s list in the scoped index (place `(file_module,
///   index)`), and into the states where `ns` is active ([`ParserStateStack::add_scoped_entry`]);
/// * local: into the innermost scope's state, and below it across levels whose
///   `delimitsLocal` is off ([`ParserStateStack::add_local_entry`]); popped with the scope.
///
/// `build` compiles the parser the state files (the engine's parser of the description).
pub fn insert_registration(
    stack: &mut ParserStateStack,
    spec: EntrySpec,
    place: InFilePlace,
    build: &dyn Fn(&EntrySpec) -> Result<Parser, ParserConstError>,
) -> Result<StackReport, StackError> {
    let tier = EntryTier::InFile {
        step: place.step,
        activation: place.activation,
        module: 0,
        index: place.index,
    };
    stack.add_core(
        Arc::new(spec),
        (place.file_module, place.index),
        tier,
        build,
    )
}

/// Adds a declared category to every scope's state (`addParserCategory`,
/// `Lean/Parser/Extension.lean:430-434`: a global entry, [`ParserStateStack::add_category`]).
pub fn insert_category(stack: &mut ParserStateStack, cat: &CategoryRegistration) {
    stack.add_category(
        cat.name.clone(),
        CategoryDecl {
            decl_name: cat.decl_name.clone(),
            behavior: cat.behavior,
        },
    );
}
