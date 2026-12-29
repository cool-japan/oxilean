//! **[`StateEnv`]: the ordered state as the engine sees it** (the implementation of
//! [`ParserEnv`]).
//!
//! The state does not compile parsers itself: the parsers of the registrations, the alias table
//! and the evaluation of parser constants come from a [`ParserBuilder`], so that the same state
//! serves the information algebra (instruments) and the engine algebra (parsing).

use super::decls::FileDecls;
use super::names::{resolve_global_name, ConstTable, Declarations, NamespaceSet};
use super::scoped::{activate, EntrySpec, Placed, ScopedIndex};
use super::state::OrderedState;
use super::EntryTier;
use crate::engine::toolchain::ToolchainApp;
use crate::name::Name;
use crate::parser::{
    AliasEntry, EnvRef, OpenDecl, Parser, ParserCategory, ParserConst, ParserConstError,
    ParserConstType, ParserEnv, ParserFn, ParserResolution,
};
use crate::syntax::{Preresolved, Syntax};
use crate::token::TokenTable;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Where the parsers of an environment come from.
pub trait ParserBuilder: Send + Sync {
    /// The parser of a registration (compiled from its record, or from the file's definition).
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError>;
    /// The parser alias `alias`.
    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>>;
    /// The parser alias `alias` as a parser NAME finds it, one the `lean` process registers
    /// itself. `resolveParserNameCore` (`Lean/Parser/Extension.lean`, lines 820-823) does not ask
    /// the table of aliases but `aliasExtension` (lines 775-776), a copy of it made when the
    /// environment is created (`mkEmptyEnvironment`), before the initializers of the imports run
    /// (`finalizeImport`): `syntax "a " x : term` never finds an alias `x` an import registered,
    /// while `x(term)` does (`getUnaryAlias`). Real Lean: `p11_alias_use` (step S4w, part B, entry
    /// S4w-79). The default knows no import.
    fn builtin_alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.alias(alias)
    }
    /// `evalParserConst`: the parser a constant denotes.
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError>;
    /// The parser of a toolchain definition applied to arguments
    /// ([`ParserEnv::toolchain_parser`]). The default is the named gap of the definition (a
    /// builder that cannot evaluate the toolchain's definitions); a builder with a compiler over
    /// the toolchain grammar evaluates the `def` record
    /// ([`crate::engine::toolchain::ToolchainParsers`]).
    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        crate::engine::toolchain::toolchain_gap_fn(app)
    }
}

/// The environment of the parser at one point of a file: the ordered state, the scoped index,
/// the namespaces and the parser constants, with the [`ParserBuilder`] that makes the parsers.
///
/// A clone shares every part and is a snapshot ([`EnvRef`] after `Arc::new`).
#[derive(Clone)]
pub struct StateEnv {
    /// The parser extension state.
    pub state: OrderedState,
    /// The scoped registrations per namespace.
    pub scoped: Arc<ScopedIndex>,
    /// The registered namespaces.
    pub namespaces: NamespaceSet,
    /// The parser-typed constants.
    pub consts: Arc<ConstTable>,
    /// The main module of the file (`env.mainModule`, for private names).
    pub main_module: Name,
    /// The modules imported with `import all` (for private names of other modules).
    pub import_all_modules: Arc<[Name]>,
    /// The declarations of the environment, when the caller has them ([`FileDecls`]); without
    /// them only the parser-typed constants are known.
    pub decls: Option<FileDecls>,
    builder: Arc<dyn ParserBuilder>,
    open_in_seq: u32,
    activation_failures: Arc<AtomicU64>,
    stack_evals: Arc<Mutex<Vec<StackEval>>>,
}

/// A parser constant `parserOfStackFn` evaluated while a command was parsed
/// ([`StateEnv::with_stack_evals`]): the constant and the module that declares it (`None`: the
/// file being parsed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackEval {
    /// The constant.
    pub decl_name: Name,
    /// Its module ([`ParserConstInfo::module`](super::ParserConstInfo)); `None` for a
    /// constant of the file. For a candidate the table does not have (step S4l), the module
    /// that declares it, or `None` for the file's own (or an environment without declarations).
    pub module: Option<Name>,
    /// Whether the constant table has the constant: `true` for the constant `parserOfStackFn`
    /// evaluates, `false` for a candidate of the resolution whose class the port cannot decide
    /// (step S4l, [`crate::parser::ParserEnv::note_parser_of_stack_candidates`]).
    pub known: bool,
    /// Whether the constant is a `ParserDescr` / `TrailingParserDescr`: its value is one the
    /// port evaluates from the text (a `syntax` / `notation` description or a written
    /// description), not compiled code; a value the port cannot evaluate is a gap of the parse
    /// itself.
    pub is_descr: bool,
}

impl std::fmt::Debug for StateEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateEnv")
            .field("entries", &self.state.len())
            .field("own_namespaces", &self.namespaces.own_len())
            .field("consts", &self.consts.len())
            .field("main_module", &self.main_module)
            .finish_non_exhaustive()
    }
}

impl StateEnv {
    /// An environment from its parts.
    pub fn new(
        state: OrderedState,
        scoped: Arc<ScopedIndex>,
        namespaces: NamespaceSet,
        consts: Arc<ConstTable>,
        main_module: Name,
        builder: Arc<dyn ParserBuilder>,
    ) -> StateEnv {
        StateEnv {
            state,
            scoped,
            namespaces,
            consts,
            main_module,
            import_all_modules: Arc::from(Vec::new()),
            decls: None,
            builder,
            open_in_seq: 0,
            activation_failures: Arc::new(AtomicU64::new(0)),
            stack_evals: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Records every parser constant `parserOfStackFn` evaluates through this environment, or
    /// one derived from it (`open … in`), into `log` (step S4k: Lean evaluates the constant a
    /// dynamic quotation names while it parses the command, `Lean/Parser/Extension.lean:794-864`).
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::parser::InputContext;
    /// use std::sync::atomic::AtomicU64;
    /// use std::sync::{Arc, Mutex};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let config = FileConfig::plain("A.lean");
    /// let input = InputContext::new("def x := 1\n", "A.lean");
    /// let header = frontend.header(&input, &config);
    /// let log = Arc::new(Mutex::new(Vec::new()));
    /// let _env = header
    ///     .after
    ///     .env(Arc::new(AtomicU64::new(0)))
    ///     .with_stack_evals(log.clone());
    /// assert!(log.lock().expect("log").is_empty());
    /// ```
    pub fn with_stack_evals(mut self, log: Arc<Mutex<Vec<StackEval>>>) -> StateEnv {
        self.stack_evals = log;
        self
    }

    /// Counts the activations of [`ParserEnv::activate_scoped`] that failed because a scoped
    /// parser could not be built in `counter` (shared with every environment derived from this
    /// one), so that a caller can report them: such an activation leaves the environment
    /// unchanged.
    pub fn with_activation_failures(mut self, counter: Arc<AtomicU64>) -> StateEnv {
        self.activation_failures = counter;
        self
    }

    /// The number of failed activations counted so far (see
    /// [`StateEnv::with_activation_failures`]).
    pub fn activation_failures(&self) -> u64 {
        self.activation_failures.load(Ordering::Relaxed)
    }

    /// The builder of the parsers.
    pub fn builder(&self) -> &Arc<dyn ParserBuilder> {
        &self.builder
    }
}

/// `mkPrivateNameCore module n`: `_private.<module>.0.<n>`.
pub fn mk_private_name(module: &Name, name: &Name) -> Name {
    let header = Name::mk_simple("_private").append(module);
    Name::mk_num(&header, 0).append(name)
}

/// The declarations of the environment: those of [`StateEnv::decls`] when set (every constant,
/// `protected` flags, `export` aliases), else the parser-typed constants only.
impl Declarations for StateEnv {
    fn contains(&self, name: &Name) -> bool {
        match &self.decls {
            Some(d) => d.contains(name) || self.consts.contains(name),
            None => self.consts.contains(name),
        }
    }

    fn contains_decl(&self, name: &Name) -> bool {
        match &self.decls {
            Some(d) => d.contains_decl(name) || self.consts.contains(name),
            None => self.consts.contains(name),
        }
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.decls.as_ref().is_some_and(|d| d.is_protected(name))
    }

    fn note_absent(&self, name: &Name, site: crate::env::generated::AbsentSite) {
        if let Some(d) = &self.decls {
            d.record_absent(name, site);
        }
    }

    /// Step S4v, sixth run: a constant of an imported module (never one of the file's own
    /// declarations or parser-typed constants).
    fn contains_imported(&self, name: &Name) -> bool {
        match &self.decls {
            Some(d) => d.contains_imported(name),
            None => self.consts.contains(name),
        }
    }

    fn note_redeclared(&self, name: &Name, held: &Name, site: crate::env::generated::AbsentSite) {
        if let Some(d) = &self.decls {
            d.record_redeclared(name, held, site);
        }
    }

    fn is_lower_bound(&self) -> bool {
        self.decls.as_ref().is_some_and(|d| d.generated.is_some())
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        match &self.decls {
            Some(d) => d.aliases(alias, skip_protected),
            None => Vec::new(),
        }
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        match &self.decls {
            Some(d) => d.rev_aliases(target),
            None => Vec::new(),
        }
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        if let Some(d) = &self.decls {
            return d.private_candidates(name);
        }
        let mut out = vec![mk_private_name(&self.main_module, name)];
        out.extend(
            self.import_all_modules
                .iter()
                .map(|m| mk_private_name(m, name)),
        );
        out
    }
}

impl ParserEnv for StateEnv {
    fn category(&self, name: &Name) -> Option<&ParserCategory> {
        self.state.tables().get(name).map(|c| &**c)
    }

    fn category_names(&self) -> Vec<Name> {
        self.state.categories().keys().cloned().collect()
    }

    fn token_table(&self) -> TokenTable {
        self.state.token_table()
    }

    fn is_syntax_node_kind(&self, kind: &Name) -> bool {
        self.state.has_kind(kind)
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.builder.alias(alias)
    }

    fn contains_parser_const(&self, decl_name: &Name) -> bool {
        self.consts.contains(decl_name)
    }

    fn parser_const_type(&self, decl_name: &Name) -> Option<ParserConstType> {
        self.consts.get(decl_name).map(|c| ParserConstType {
            is_descr: c.is_descr,
            leading: c.leading,
        })
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        if !self.consts.contains(decl_name) {
            return Err(ParserConstError::Unknown(decl_name.clone()));
        }
        self.builder.eval_parser_const(decl_name)
    }

    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        self.builder.toolchain_parser(app)
    }

    /// `resolveParserNameCore`, with the global step over the parser-typed constants of the
    /// environment (see [`Declarations`] for [`StateEnv`]).
    fn resolve_parser_name(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        let Syntax::Ident(id) = ident else {
            return Vec::new();
        };
        let is_parser = |name: &Name| self.consts.get(name).map(|c| c.is_descr);
        for pre in &id.preresolved {
            if let Preresolved::Decl(n, fields) = pre {
                if fields.is_empty() {
                    if let Some(is_descr) = is_parser(n) {
                        return vec![ParserResolution::Parser {
                            decl_name: n.clone(),
                            is_descr,
                        }];
                    }
                }
            }
        }
        let erased = id.val.erase_macro_scopes();
        if self.state.categories().contains_key(&erased) {
            return vec![ParserResolution::Category(erased)];
        }
        // Step S4v (finding B-F1): a candidate the resolution passes over may be a constant Lean
        // generated; in Lean it stops `resolveGlobalName` at its level and, as no parser,
        // leaves `unknown parser` (`Lean/Parser/Extension.lean:794-825`).
        let noting = crate::env::names::NotingDecls {
            inner: self,
            site: crate::env::generated::AbsentSite::ParserName,
        };
        let decls: &dyn Declarations = &noting;
        let resolved: Vec<ParserResolution> =
            resolve_global_name(decls, curr_namespace, open_decls, &id.val)
                .into_iter()
                .filter(|(_, fields)| fields.is_empty())
                .filter_map(|(name, _)| {
                    is_parser(&name).map(|is_descr| ParserResolution::Parser {
                        decl_name: name,
                        is_descr,
                    })
                })
                .collect();
        if !resolved.is_empty() {
            return resolved;
        }
        if self.builder.builtin_alias(&erased).is_some() {
            return vec![ParserResolution::Alias(erased)];
        }
        Vec::new()
    }

    /// Records the candidates of the resolution whose class the port cannot decide (step S4l,
    /// entry 2), as evaluations not in the table (`known: false`) with the declaring module:
    /// Lean's `resolveParserNameCore` (`Lean/Parser/Extension.lean:794-825`) keeps the
    /// candidates whose elaborated type is a parser type (`isParser`, lines 803-808), and the
    /// constant table holds only the constants whose declaration the port read as one. A
    /// candidate outside the table is certainly not a parser only where the port knows the
    /// environment completely: a constant of the toolchain (the grammar data list every parser
    /// constant of the toolchain; the driver skips it by its module). Every other candidate (a
    /// constant of the file or of a module outside the toolchain, declared with a type the port
    /// did not read as a parser type, with no written type, by `opaque`, `abbrev`, `instance`,
    /// a declaration in doubt for its section variables (step S4m), ...) is recorded, and the
    /// driver makes the command a door. **The limit** (finding F3 of the final check of S4l;
    /// the open group R3 of the S4d review): candidates come only from the port's declaration
    /// set (`resolve_global_name` over `env::context::decls::declared_names`, which records the
    /// written name and the members of structure-like types). Constants Lean generates that
    /// the set lacks, such as `where` and `let rec` auxiliaries (`f.g` of `def f … where g :
    /// Parser := ident`, added by `Lean/Elab/MutualDef.lean`), are never candidates: the port
    /// then answers Lean's "unknown parser" with a known state although Lean evaluates the
    /// auxiliary there (R3, not repaired here). The candidates are those of each step that may
    /// decide Lean's answer: the
    /// pre-resolved declarations (step 1, taken before a category), then, when the name is no
    /// category, the global resolutions without field part (step 3). Without the declarations
    /// of the environment (`decls` is `None`) the identifier itself is recorded.
    fn note_parser_of_stack_candidates(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) {
        let Syntax::Ident(id) = ident else {
            return;
        };
        let mut undecided: Vec<(Name, Option<Name>)> = Vec::new();
        let mut note = |n: &Name| {
            if self.consts.contains(n) {
                return;
            }
            match &self.decls {
                Some(d) => {
                    for m in d.declaring_modules(n) {
                        undecided.push((n.clone(), m));
                    }
                }
                None => undecided.push((n.clone(), None)),
            }
        };
        for pre in &id.preresolved {
            if let Preresolved::Decl(n, fields) = pre {
                if fields.is_empty() {
                    note(n);
                }
            }
        }
        let erased = id.val.erase_macro_scopes();
        if !self.state.categories().contains_key(&erased) {
            if self.decls.is_none() {
                note(&id.val);
            }
            for (n, fields) in resolve_global_name(self, curr_namespace, open_decls, &id.val) {
                if fields.is_empty() {
                    note(&n);
                }
            }
        }
        if undecided.is_empty() {
            return;
        }
        if let Ok(mut log) = self.stack_evals.lock() {
            for (decl_name, module) in undecided {
                log.push(StackEval {
                    decl_name,
                    module,
                    known: false,
                    is_descr: false,
                });
            }
        }
    }

    /// Records the constant with its module ([`StateEnv::with_stack_evals`]).
    fn note_parser_of_stack_eval(&self, decl_name: &Name) {
        let info = self.consts.get(decl_name);
        let eval = StackEval {
            decl_name: decl_name.clone(),
            module: info.and_then(|i| i.module.clone()),
            known: info.is_some(),
            is_descr: info.is_some_and(|i| i.is_descr),
        };
        if let Ok(mut log) = self.stack_evals.lock() {
            log.push(eval);
        }
    }

    fn is_namespace(&self, ns: &Name) -> bool {
        let found = self.namespaces.contains(ns);
        if !found {
            // Step S4t: a namespace the port's set lacks that Lean may have registered.
            if let Some(decls) = &self.decls {
                decls.record_absent(ns, crate::env::generated::AbsentSite::Namespace);
            }
        }
        found
    }

    /// `activateScoped` for an `open … in` inside a command: the scoped registrations of `ns`
    /// enter at the [`EntryTier::OpenIn`] tier of this activation.
    fn activate_scoped(&self, ns: &Name) -> Option<EnvRef> {
        if self.state.active_scopes().contains(ns) || self.scoped.entries(ns).is_empty() {
            return None;
        }
        let mut next = self.clone();
        let seq = self.open_in_seq;
        next.open_in_seq += 1;
        let builder = self.builder.clone();
        let build = |spec: &EntrySpec| builder.entry_parser(spec);
        let tier = |p: &Placed| EntryTier::OpenIn {
            seq,
            module: p.module,
            index: p.index,
        };
        // A registration whose parser cannot be built leaves the environment unchanged: the
        // engine sees no activation rather than a partial one.
        match activate(&mut next.state, &self.scoped, ns, &build, &tier) {
            Ok(Some(_)) => Some(Arc::new(next)),
            Ok(None) => None,
            Err(_) => {
                self.activation_failures.fetch_add(1, Ordering::Relaxed);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::scoped::ScopedItem;
    use crate::env::state::CategoryDecl;
    use crate::env::{EntryScope, ParserConstInfo};
    use crate::parser::{LeadingIdentBehavior, ParserInfo};

    struct Symbols;

    impl ParserBuilder for Symbols {
        fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
            Ok(Parser::new(
                ParserInfo::symbol(&spec.decl.to_string()),
                Arc::new(|_, _| {}),
            ))
        }
        fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
            None
        }
        fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
            Err(ParserConstError::Unknown(decl_name.clone()))
        }
    }

    #[test]
    fn open_in_activation_is_a_new_snapshot() {
        let ns = Name::mk_simple("N");
        let mut scoped = ScopedIndex::new();
        scoped.add_imported(
            ns.clone(),
            Placed {
                item: ScopedItem::Parser(Arc::new(EntrySpec {
                    cat: Name::mk_simple("term"),
                    decl: Name::mk_simple("tok"),
                    leading: true,
                    prio: 1000,
                    scope: EntryScope::Scoped(ns.clone()),
                    reg_module: Name::dotted("M"),
                    reg_index: Some(0),
                    builtin: false,
                })),
                module: 1,
                index: 0,
            },
        );
        let mut state = OrderedState::new();
        state.add_category(
            Name::mk_simple("term"),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        let mut consts = ConstTable::new();
        consts.insert(
            Name::dotted("P.p"),
            ParserConstInfo {
                module: Some(Name::dotted("M")),
                is_descr: true,
                leading: true,
            },
        );
        let env = StateEnv::new(
            state,
            Arc::new(scoped),
            NamespaceSet::default(),
            Arc::new(consts),
            Name::dotted("F"),
            Arc::new(Symbols),
        );
        assert!(!env.token_table().contains("tok"));
        let inner = env.activate_scoped(&ns).expect("N has entries");
        assert!(inner.token_table().contains("tok"));
        assert!(!env.token_table().contains("tok"));
        assert!(inner.category(&Name::mk_simple("term")).is_some());
        assert!(env.activate_scoped(&Name::mk_simple("Other")).is_none());
        // `p` resolves through the open declaration `P`.
        let ident = Syntax::mk_ident(Name::mk_simple("p"));
        let open = [OpenDecl::Simple {
            ns: Name::mk_simple("P"),
            except: vec![],
        }];
        assert_eq!(
            env.resolve_parser_name(&Name::anonymous(), &open, &ident),
            vec![ParserResolution::Parser {
                decl_name: Name::dotted("P.p"),
                is_descr: true
            }]
        );
        assert_eq!(
            mk_private_name(&Name::dotted("A.B"), &Name::mk_simple("x")).to_string(),
            "_private.A.B.0.x"
        );
    }

    struct Failing;

    impl ParserBuilder for Failing {
        fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
            Err(ParserConstError::Unknown(spec.decl.clone()))
        }
        fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
            None
        }
        fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
            Err(ParserConstError::Unknown(decl_name.clone()))
        }
    }

    /// A scoped entry whose parser cannot be built: no activation, and the failure is counted
    /// in the shared counter (W8 gatekeeper, R18).
    #[test]
    fn a_failed_activation_is_counted() {
        let ns = Name::mk_simple("N");
        let mut scoped = ScopedIndex::new();
        scoped.add_imported(
            ns.clone(),
            Placed {
                item: ScopedItem::Parser(Arc::new(EntrySpec {
                    cat: Name::mk_simple("term"),
                    decl: Name::mk_simple("tok"),
                    leading: true,
                    prio: 1000,
                    scope: EntryScope::Scoped(ns.clone()),
                    reg_module: Name::dotted("M"),
                    reg_index: Some(0),
                    builtin: false,
                })),
                module: 1,
                index: 0,
            },
        );
        let counter = Arc::new(AtomicU64::new(0));
        let env = StateEnv::new(
            OrderedState::new(),
            Arc::new(scoped),
            NamespaceSet::default(),
            Arc::new(ConstTable::new()),
            Name::dotted("F"),
            Arc::new(Failing),
        )
        .with_activation_failures(counter.clone());
        assert!(env.activate_scoped(&ns).is_none());
        assert_eq!(env.activation_failures(), 1);
        assert_eq!(counter.load(Ordering::Relaxed), 1);
        assert!(env.activate_scoped(&Name::mk_simple("Other")).is_none());
        assert_eq!(env.activation_failures(), 1);
    }
}
