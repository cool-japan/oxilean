//! The view through which the parser reads the environment.

use super::context::OpenDecl;
use super::tables::{AliasEntry, ParserCategory};
use super::Parser;
use crate::name::{Name, NameView};
use crate::syntax::Syntax;
use crate::token::TokenTable;
use std::fmt;
use std::sync::Arc;

/// A shared, immutable environment view. Cloning it is how a **snapshot** is taken: the module
/// loop keeps the `EnvRef` it had before a command to be able to parse from that point again.
pub type EnvRef = Arc<dyn ParserEnv>;

/// A parser obtained from a constant (`mkParserOfConstantCore`: the pair `Bool × Parser`).
#[derive(Clone, Debug)]
pub struct ParserConst {
    /// `true` for a leading parser (`Parser`, `ParserDescr`), `false` for a trailing one
    /// (`TrailingParser`, `TrailingParserDescr`).
    pub leading: bool,
    /// The parser.
    pub parser: Parser,
}

/// The type of a parser constant: `Parser`, `TrailingParser`, `ParserDescr` or
/// `TrailingParserDescr` (what `mkParserOfConstantAux` dispatches on,
/// `Lean/Parser/Extension.lean`).
///
/// ```
/// use oxilean_syntax::frontend::{FileConfig, Frontend};
/// use oxilean_syntax::name::Name;
/// use oxilean_syntax::parser::{ParserConstType, ParserEnv};
/// use std::sync::atomic::AtomicU64;
/// use std::sync::Arc;
/// let frontend = Frontend::toolchain().expect("shipped data");
/// let out = frontend.parse_file("import Lean\n", &FileConfig::plain("A.lean"));
/// let env = out.header.after.env(Arc::new(AtomicU64::new(0)));
/// // `Lean.Parser.Term.app : TrailingParser`.
/// assert_eq!(
///     env.parser_const_type(&Name::dotted("Lean.Parser.Term.app")),
///     Some(ParserConstType { is_descr: false, leading: false })
/// );
/// assert_eq!(env.parser_const_type(&Name::dotted("Nat.add")), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParserConstType {
    /// `true` for `ParserDescr` / `TrailingParserDescr`.
    pub is_descr: bool,
    /// `true` for a leading parser (`Parser`, `ParserDescr`).
    pub leading: bool,
}

/// Why a constant could not be turned into a parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParserConstError {
    /// No constant of this name is known to the environment view.
    Unknown(Name),
    /// The constant exists but its type is none of `Parser`, `TrailingParser`, `ParserDescr`,
    /// `TrailingParserDescr` (Lean: "unexpected parser type at '…'").
    NotAParser(Name),
    /// The constant is a parser, but building it failed (a description that refers to an
    /// unknown category or alias, a definition this implementation cannot evaluate, …).
    Failed {
        /// The constant.
        decl_name: Name,
        /// What went wrong.
        message: String,
    },
}

impl fmt::Display for ParserConstError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParserConstError::Unknown(name) => write!(f, "unknown parser constant '{name}'"),
            ParserConstError::NotAParser(name) => write!(f, "unexpected parser type at '{name}'"),
            ParserConstError::Failed { decl_name, message } => {
                write!(f, "failed to build the parser '{decl_name}': {message}")
            }
        }
    }
}

impl std::error::Error for ParserConstError {}

/// `Lean.Parser.ParserResolution`: what an identifier names when it is used as a parser
/// (`parserOfStack`, dynamic quotations `` `(kind| …) ``).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParserResolution {
    /// `category cat`: a syntax category.
    Category(Name),
    /// `parser decl isDescr`: a parser constant; `is_descr` tells a description from a compiled
    /// parser.
    Parser {
        /// The constant.
        decl_name: Name,
        /// `true` for `ParserDescr`/`TrailingParserDescr`.
        is_descr: bool,
    },
    /// `alias`: a parser alias, by its alias name (Lean stores the value; here it is looked up
    /// with [`ParserEnv::alias`]).
    Alias(Name),
}

/// **The environment as the parser engine sees it.**
///
/// The engine ([`crate::engine`], [`crate::native`]) reads the environment through this trait
/// and through nothing else. There are two implementations:
///
/// * the native one of [`crate::env`], whose state is built by this crate's own module loop and
///   command effects (mode N), and
/// * the instrument's one, which is assembled from gold records of real Lean: it answers with
///   the categories, tokens and namespaces Lean had at a given command (mode G).
///
/// Both must be able to answer every method, which is why the trait asks for *results* (the
/// category as it is now, the token table as it is now) and never for the mechanics that
/// produced them (state stacks, entries, activation order).
///
/// # Contract
///
/// * **Immutable.** An object never changes what it answers. An environment that differs (after
///   a command, or inside `open … in`) is another object. This makes an [`EnvRef`] a snapshot
///   and makes results safe to cache per object.
/// * **Cheap to derive.** [`ParserEnv::activate_scoped`] is called while parsing (`open … in`);
///   implementations must share the unchanged parts.
/// * **Ordered state.** The categories returned must have their lists in Lean's order (see
///   [`crate::parser::PrattParsingTables`]); an implementation built from records must reproduce
///   the order, not only the set.
/// * **Options, current namespace and open declarations are not here.** They are values of the
///   [`crate::parser::ParserModuleContext`] next to the environment, as in Lean, because they
///   change inside a command without a change of the environment.
pub trait ParserEnv: Send + Sync {
    /// The syntax category `name` (`(parserExtension.getState env).categories.find? name`), with
    /// its tables as they are in this environment. `None` when there is no such category.
    fn category(&self, name: &Name) -> Option<&ParserCategory>;

    /// The names of all categories, in the order of [`Name`] (for messages and checks).
    fn category_names(&self) -> Vec<Name>;

    /// The token table of this environment (`(parserExtension.getState env).tokens`). The parser
    /// context takes its `tokens` from here when a command starts and after
    /// [`ParserEnv::activate_scoped`].
    fn token_table(&self) -> TokenTable;

    /// `isValidSyntaxNodeKind env kind`: `kind` is a registered syntax node kind.
    fn is_syntax_node_kind(&self, kind: &Name) -> bool;

    /// The parser alias `alias` (`parserAliasesRef` and its two companion tables). Lean keeps
    /// aliases in a global table filled by module initialisers, so the set depends on the
    /// imports like the rest of the environment.
    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>>;

    /// `env.contains declName` for a parser constant: the environment has a declaration of this
    /// name (as opposed to the parser being only built into the binary). Used by
    /// `evalInsideQuot`.
    fn contains_parser_const(&self, decl_name: &Name) -> bool;

    /// The type of the parser constant `decl_name`, when the environment has it among its
    /// parser-typed constants (the `ty` of the dump's `const` records). The default: not known.
    fn parser_const_type(&self, decl_name: &Name) -> Option<ParserConstType> {
        let _ = decl_name;
        None
    }

    /// `evalParserConst`/`mkParserOfConstantCore`: the parser a constant denotes.
    ///
    /// The implementation decides how the constant is evaluated: from its tree in the grammar
    /// dump, as a native function of this crate, or from a definition made in the file being
    /// parsed ([`crate::grammar::ConstSource`]). Results are to be cached; the engine calls this
    /// on hot paths (`ParserDescr.parser`, `parserOfStack`).
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError>;

    /// The parser of a toolchain definition applied to arguments
    /// ([`crate::engine::toolchain`]): `mkAntiquot` for the antiquotation of `fieldIdx`,
    /// `antiquotExpr` for `tokenAntiquotFn`, `mkCategoryAntiquotParser kind` for the
    /// antiquotation parser `categoryParserFnImpl` hands to `prattParser`, each evaluated from
    /// the toolchain's `def` record.
    ///
    /// The default is the named gap of the definition
    /// ([`crate::engine::toolchain::toolchain_gap_fn`]) for an environment that cannot evaluate
    /// the toolchain's definitions; the engine asks only on the inputs that reach such a parser
    /// (after a `$` or a `%`).
    fn toolchain_parser(&self, app: &crate::engine::toolchain::ToolchainApp) -> super::ParserFn {
        crate::engine::toolchain::toolchain_gap_fn(app)
    }

    /// `resolveParserNameCore env currNamespace openDecls ident`: what the identifier `ident`
    /// names as a parser. In Lean's order of attempts:
    ///
    /// 1. a pre-resolved declaration of `ident` (without field part) that is a parser constant
    ///    gives exactly that parser;
    /// 2. the name without macro scopes, if it is a category, gives that category;
    /// 3. the global-name resolutions of the name (current namespace, open declarations,
    ///    `_root_`) that are parser constants, all of them (more than one makes the use
    ///    ambiguous);
    /// 4. the name without macro scopes, if it is an alias, gives that alias;
    /// 5. otherwise the empty list.
    fn resolve_parser_name(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution>;

    /// Called by `parserOfStackFn` ([`crate::engine::stack_parser`]) when the identifier of a
    /// dynamic quotation resolved to exactly one parser constant, just before
    /// `evalParserConst` evaluates it (`Lean/Parser/Extension.lean:846-853`): Lean evaluates
    /// that constant **while it parses the command**. The default does nothing; the
    /// environment of the mode-N driver records the constant there (the door table's
    /// condition `quot-parser-decl`, step S4k).
    fn note_parser_of_stack_eval(&self, decl_name: &Name) {
        let _ = decl_name;
    }

    /// Called by `parserOfStackFn` ([`crate::engine::stack_parser`]) for every identifier it
    /// resolves, whatever the resolution gave (step S4l, entry 2; finding A2 of the review of
    /// S4i to S4k): Lean's `isParser` (`Lean/Parser/Extension.lean:803-808`) asks the
    /// environment for the ELABORATED type of every candidate of the resolution, which the
    /// port's constant table does not hold for every constant. The default does nothing; the
    /// environment of the mode-N driver records the candidates whose class it cannot decide
    /// ([`crate::env::StateEnv::with_stack_evals`]).
    fn note_parser_of_stack_candidates(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) {
        let _ = (curr_namespace, open_decls, ident);
    }

    /// `env.isNamespace ns` (`Lean/Namespace.lean`): `ns` is a registered namespace.
    fn is_namespace(&self, ns: &Name) -> bool;

    /// `parserExtension.activateScoped env ns`: the environment with the scoped entries of the
    /// namespace `ns` activated in the current scope (the tokens, kinds, categories and parsers
    /// registered with `scoped` in `ns`, in their registration order). `None` when `ns` is
    /// already active, or has no effect, so that the environment is unchanged.
    fn activate_scoped(&self, ns: &Name) -> Option<EnvRef>;

    /// `ResolveName.resolveNamespace env currNamespace openDecls id`: the namespaces the
    /// identifier `id` can denote, as `open id` resolves it.
    ///
    /// The list has first the resolution through the enclosing namespaces, if there is one: with
    /// current namespace `a.b.c` the candidates `a.b.c.id`, `a.b.id`, `a.id`, then `id` itself
    /// with a leading `_root_` removed, the first that is a namespace
    /// (`resolveNamespaceUsingScope?`). Then, for every `OpenDecl.Simple { ns, except }` in list
    /// order, `ns ++ id` if it is a namespace and `id` is not hidden
    /// (`resolveNamespaceUsingOpenDecls`). An empty list means "unknown namespace".
    fn resolve_namespace(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        id: &Name,
    ) -> Vec<Name> {
        resolve_namespace(&|ns| self.is_namespace(ns), curr_namespace, open_decls, id)
    }
}

/// `withOpenDeclFnCore` (`Lean/Parser/Extension.lean`): the identifiers whose namespaces an open
/// declaration activates for the parser of what follows it (`open … in`, `withOpenDecl`). Only
/// `openSimple` (its identifiers) and `openScoped` (the identifiers after `scoped`) activate;
/// `openOnly`, `openHiding` and `openRenaming` activate nothing at parse time (real Lean:
/// `open Foo hiding x in` followed by a scoped token of `Foo` is `expected token`). Anything
/// else gives nothing.
pub fn parse_time_open_ids(open_decl: &Syntax) -> Vec<Name> {
    fn idents(stx: &Syntax, out: &mut Vec<Name>) {
        match stx {
            Syntax::Ident(i) => out.push(i.val.clone()),
            Syntax::Node(n) => n.args.iter().for_each(|a| idents(a, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Syntax::Node(n) = open_decl {
        let at = if n.kind == Name::dotted("Lean.Parser.Command.openSimple") {
            Some(0)
        } else if n.kind == Name::dotted("Lean.Parser.Command.openScoped") {
            Some(1)
        } else {
            None
        };
        if let Some(arg) = at.and_then(|i| n.args.get(i)) {
            idents(arg, &mut out);
        }
    }
    out
}

/// `withNamespaces` of `withOpenDeclFnCore` (`Lean/Parser/Extension.lean`): the open
/// declarations the parser of what follows `open_decl` sees, and the namespaces whose scoped
/// entries it activates, in order. The identifiers of [`parse_time_open_ids`] are resolved one
/// after the other (`resolveNamespace` against the open declarations as extended so far); for
/// `openSimple` each namespace found is pushed as a simple open declaration (newest first),
/// for `openScoped` the open declarations stay as they are.
pub fn parse_time_open(
    open_decl: &Syntax,
    is_namespace: &dyn Fn(&Name) -> bool,
    curr_namespace: &Name,
    open_decls: &[OpenDecl],
) -> (Vec<OpenDecl>, Vec<Name>) {
    let add_simple = matches!(open_decl, Syntax::Node(n)
        if n.kind == Name::dotted("Lean.Parser.Command.openSimple"));
    let mut decls: Vec<OpenDecl> = open_decls.to_vec();
    let mut activated = Vec::new();
    for id in parse_time_open_ids(open_decl) {
        for ns in resolve_namespace(is_namespace, curr_namespace, &decls, &id) {
            if add_simple {
                decls.insert(
                    0,
                    OpenDecl::Simple {
                        ns: ns.clone(),
                        except: Vec::new(),
                    },
                );
            }
            activated.push(ns);
        }
    }
    (decls, activated)
}

/// `Lean.ResolveName.resolveNamespace env ns openDecls id`: the namespaces `id` can denote, with
/// `is_namespace` as `env.isNamespace`. The one implementation of the crate (the default of
/// [`ParserEnv::resolve_namespace`] and the context tracker's `open` both call it).
///
/// First the scope search (`resolveNamespaceUsingScope?`): with current namespace `a.b` the
/// candidates `a.b.id`, `a.id`, then `id` with a leading `_root_` removed (so `_root_` alone
/// denotes the anonymous namespace, which is a namespace once registered); the first that is a
/// namespace, at most one. Then, **in list order (newest first)**, `ns ++ id` for every simple
/// open declaration `ns` that does not hide `id` and for which it is a namespace
/// (`resolveNamespaceUsingOpenDecls`). Duplicates are kept, as in Lean. An empty list means
/// "unknown namespace".
pub fn resolve_namespace(
    is_namespace: &dyn Fn(&Name) -> bool,
    curr_namespace: &Name,
    open_decls: &[OpenDecl],
    id: &Name,
) -> Vec<Name> {
    let mut found = Vec::new();
    let mut scope = curr_namespace.clone();
    loop {
        match scope.view() {
            NameView::Str(prefix, _) => {
                let candidate = scope.append(id);
                if is_namespace(&candidate) {
                    found.push(candidate);
                    break;
                }
                scope = prefix.clone();
            }
            NameView::Anonymous => {
                let candidate = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
                if is_namespace(&candidate) {
                    found.push(candidate);
                }
                break;
            }
            // A numeric component: `unreachable!` in Lean, which then answers `none`.
            NameView::Num(..) => break,
        }
    }
    for decl in open_decls {
        if let OpenDecl::Simple { ns, except } = decl {
            let candidate = ns.append(id);
            if is_namespace(&candidate) && !except.contains(id) {
                found.push(candidate);
            }
        }
    }
    found
}

/// The environment that knows nothing: no category, alias, constant, namespace or token. For
/// running a token function on a text outside any environment (as
/// [`crate::token::ident::identifier_name`] does).
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyEnv;

impl ParserEnv for EmptyEnv {
    fn category(&self, _name: &Name) -> Option<&ParserCategory> {
        None
    }

    fn category_names(&self) -> Vec<Name> {
        Vec::new()
    }

    fn token_table(&self) -> TokenTable {
        TokenTable::new()
    }

    fn is_syntax_node_kind(&self, _kind: &Name) -> bool {
        false
    }

    fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
        None
    }

    fn contains_parser_const(&self, _decl_name: &Name) -> bool {
        false
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        Err(ParserConstError::Unknown(decl_name.clone()))
    }

    fn resolve_parser_name(
        &self,
        _curr_namespace: &Name,
        _open_decls: &[OpenDecl],
        _ident: &Syntax,
    ) -> Vec<ParserResolution> {
        Vec::new()
    }

    fn is_namespace(&self, _ns: &Name) -> bool {
        false
    }

    fn activate_scoped(&self, _ns: &Name) -> Option<EnvRef> {
        None
    }
}
