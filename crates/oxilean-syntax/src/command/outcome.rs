//! **What a command handler returns** (C-b): the registrations a command makes, "no parser
//! effect", Lean's elaboration error, or "not implemented: reason".

use crate::env::EntryScope;
use crate::grammar::{DefRecord, DescrTree, ExprTree};
use crate::name::Name;
use crate::parser::{LeadingIdentBehavior, Prec, Prio};
use crate::syntax::{Preresolved, Syntax};
use std::fmt;
use std::sync::Arc;

/// `Lean.AttributeKind` of a registration, with the namespace of a `scoped` one (the current
/// namespace when the attribute is applied, `ScopedEnvExtension.add`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AttrKind {
    /// `global` (no keyword).
    Global,
    /// `scoped`, in the namespace.
    Scoped(Name),
    /// `local`.
    Local,
}

impl AttrKind {
    /// The scope of the entry in the environment model.
    pub fn entry_scope(&self) -> EntryScope {
        match self {
            AttrKind::Global => EntryScope::Global,
            AttrKind::Scoped(ns) => EntryScope::Scoped(ns.clone()),
            AttrKind::Local => EntryScope::Local,
        }
    }

    /// The `attr_kind` field of the grammar dump (`global`, `scoped`, `local`).
    pub fn dump_name(&self) -> &'static str {
        match self {
            AttrKind::Global => "global",
            AttrKind::Scoped(_) => "scoped",
            AttrKind::Local => "local",
        }
    }

    /// The namespace of a scoped registration.
    pub fn namespace(&self) -> Option<&Name> {
        match self {
            AttrKind::Scoped(ns) => Some(ns),
            _ => None,
        }
    }
}

/// A parser registration: `@[attrKind <cat>_parser prio] def decl : (Trailing)ParserDescr :=
/// tree` (`ParserAttribute.add`). Its tokens and kinds are what compiling `tree` gives
/// ([`super::env::realize`]).
///
/// Task 4.5: a parser attribute on a definition of type `Parser` or `TrailingParser`
/// (`@[term_parser] def p := leading_parser …`) registers `tree` = [`DescrTree::Parser`]` {
/// decl }`: `mkParserOfConstant` evaluates the constant, which the same command declares
/// ([`ConstValue::Parser`]); `kind`, `prec` and `lhs_prec` are those of the node at the top of
/// its value ([`super::pdef::top_node`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ParserRegistration {
    /// The category (`catName`).
    pub cat: Name,
    /// The constant registered (`declName`).
    pub decl: Name,
    /// The node kind of the parser (`stxNodeKind`): the `kind` of the outer node of `tree`.
    pub kind: Name,
    /// Leading (`ParserDescr`) or trailing (`TrailingParserDescr`).
    pub leading: bool,
    /// The precedence of the node.
    pub prec: Prec,
    /// The precedence of the left operand of a trailing parser.
    pub lhs_prec: Option<Prec>,
    /// The priority of the attribute.
    pub prio: Prio,
    /// The attribute kind.
    pub attr_kind: AttrKind,
    /// The description, outer node included.
    pub tree: Arc<DescrTree>,
}

/// A syntax category declared by `declare_syntax_cat` (`registerParserCategory`: a global
/// entry of the parser extension, and the parser attribute `<cat>_parser`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRegistration {
    /// The category name, as written.
    pub name: Name,
    /// `Lean.Parser.Category.<name>`.
    pub decl_name: Name,
    /// The leading identifier behaviour.
    pub behavior: LeadingIdentBehavior,
    /// The attribute that registers parsers in it (`<name>_parser`).
    pub attr_name: Name,
}

/// What a declared constant is, as far as the parser can use it.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
    /// A `ParserDescr` (`trailing: false`) or `TrailingParserDescr` value.
    Descr {
        /// Whether it is a trailing description.
        trailing: bool,
        /// The value.
        tree: Arc<DescrTree>,
    },
    /// A `Lean.Parser.Category` value (`declare_syntax_cat`): not a parser.
    Category,
    /// Task 4.5: a definition of type `Parser` or `TrailingParser` (or a function into them),
    /// evaluated from its source ([`super::pdef`]).
    Parser(Arc<ParserDef>),
    /// Task 4.5: a definition of type `Nat`, `String`, `Name` (`SyntaxNodeKind`) or `Bool` with a
    /// literal value, as the leaf an argument naming it becomes (`nat`/`str`/`name`/`bool` with
    /// `sym` the constant, `GD.Walk.closedScalar`).
    Scalar(ExprTree),
    /// Task 4.5: a structure whose fields are exactly `toNormal` and `toSpecial` (a character
    /// mapping type, `GD.Walk.isMappingType`): an argument of this type is written as a
    /// `mapping` leaf.
    MappingType,
    /// Mode N: a definition whose value is a character mapping built by a mapping constructor
    /// the crate ports by hand (`def m := mkMapping "…" "…"`,
    /// [`crate::native::script::mapping_constructor`]): the record an argument naming the
    /// constant reads (the grammar dump's `mapping` record of the constant).
    Mapping(Arc<crate::grammar::MappingRecord>),
}

/// The class of a parser-typed constant (`GD.Walk.classify` of the grammar dump): a primitive of
/// `primitives.txt`, a combinator definition the dump walks, or a hand-written parser (native
/// code, `opaque.tsv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParserClass {
    /// `prim`.
    Prim,
    /// `comb`.
    Comb,
    /// `opaque`.
    Opaque,
}

/// The binder of a parameter (`Lean.BinderInfo`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Binder {
    /// `(x : T)`.
    Default,
    /// `{x : T}`.
    Implicit,
    /// `⦃x : T⦄`.
    StrictImplicit,
    /// `[x : T]`.
    InstImplicit,
}

/// The default of a parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamDefault {
    /// `optParam T v`: `v` as the walk of the grammar dump writes it, the earlier parameters as
    /// `param` leaves.
    Value(ExprTree),
    /// `optParam T v` with `v` outside the vocabulary of the walk (its text).
    Unwalkable(String),
    /// `autoParam T tac`: the tactic, as Lean prints its syntax.
    Tactic(String),
}

/// One parameter of a parser-typed constant.
#[derive(Clone, Debug, PartialEq)]
pub struct SigParam {
    /// Its name.
    pub name: String,
    /// Its binder.
    pub binder: Binder,
    /// Its type produces a parser (the walk walks its argument as a parser).
    pub parser: bool,
    /// Its type is a proposition (the walk omits its argument).
    pub proof: bool,
    /// Its type, as printed (full names, no `optParam` / `autoParam`).
    pub ty: String,
    /// Its default.
    pub default: Option<ParamDefault>,
}

/// **The signature of a parser-typed constant**: what elaborating an application of it needs
/// (its parameters with their defaults) and what the walk writes for it (its class, its arity).
#[derive(Clone, Debug, PartialEq)]
pub struct ParserSig {
    /// The constant.
    pub name: Name,
    /// Its class.
    pub class: ParserClass,
    /// Its result type is `TrailingParser` (otherwise `Parser`).
    pub trailing: bool,
    /// Its parameters (`arityOf`: every leading binder of its type).
    pub params: Arc<[SigParam]>,
}

/// **A parser-typed definition evaluated from its source** (task 4.5): the `def` record the
/// grammar dump writes for it (form `expr` with `params`, `body`, `refs`; or `opaque` with
/// `reason`, `type_pp`; `line` and `end_line` are left to the caller, which knows the range of
/// the command) and its signature for the later commands of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct ParserDef {
    /// The record.
    pub record: DefRecord,
    /// The signature.
    pub sig: ParserSig,
    /// `unsafe def`: the kernel refuses a safe definition that uses the constant.
    pub is_unsafe: bool,
}

/// **A parser alias registered by `register_parser_alias`** inside `initialize` (task 4.5): a
/// *module* effect. `Parser.registerAlias` (`Lean/Parser/Extension.lean`, line 241) runs when
/// the module's initializers run, that is in every file that imports the module, never in the
/// file that declares it (`registerAliasCore` throws unless `initializing`). Fields as the
/// `alias` records of the grammar dump.
#[derive(Clone, Debug, PartialEq)]
pub struct AliasRegistration {
    /// The alias (`aliasName`: the identifier as written, or the string given).
    pub alias: Name,
    /// The constant (`declName`, resolved).
    pub decl: Name,
    /// `kind?` (the resolved constant, unless `(kind := …)` names another).
    pub kind: Name,
    /// The value: the constant elaborated as a `ParserAliasValue` (`call`/`prim`/`opaque` with
    /// `partial` for a function, `ref` for a parser).
    pub value: ExprTree,
    /// 0 (`const`), 1 (`unary`) or 2 (`binary`).
    pub arity: u8,
    /// `stackSz?` (`{}`: `some 1`).
    pub stack_size: Option<u64>,
    /// `autoGroupArgs` (`{}`: `true`).
    pub auto_group_args: bool,
    /// Whether the alias is in force in the declaring file after the command: never in Lean
    /// (the initializer runs only in importers); `true` only under the planted fault
    /// `CommandFault::AliasInDeclaringFile`.
    pub in_force_here: bool,
}

/// A constant the command adds to the environment.
#[derive(Clone, Debug, PartialEq)]
pub struct DeclaredConst {
    /// The full name (private names in their `_private.<module>.0` form).
    pub name: Name,
    /// Its value.
    pub value: ConstValue,
}

/// The effect of a command that changes what the parser reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandEffect {
    /// Categories added, in order.
    pub categories: Vec<CategoryRegistration>,
    /// Parsers registered, in order.
    pub parsers: Vec<ParserRegistration>,
    /// Constants declared, in order.
    pub constants: Vec<DeclaredConst>,
    /// Namespaces registered by the declarations (`registerNamePrefixes`), in order.
    pub namespaces: Vec<Name>,
    /// Task 4.5: parser aliases the module registers for its importers (no effect in this
    /// file, [`AliasRegistration`]).
    pub aliases: Vec<AliasRegistration>,
    /// Task 4.5: the errors Lean logs while the rest of the command's effect stands. Lean
    /// elaborates each attribute of a declaration (`Term.elabAttrs`, `Lean/Elab/Attributes.lean`)
    /// and applies each (`applyAttributesCore`, `Lean/Elab/Term/TermElabM.lean`) under its own
    /// `logException` / `withLogging`: an attribute Lean rejects is logged and dropped, the
    /// definition and the other attributes stay (checked against real Lean,
    /// `tests/fixtures/command/parser_attr_cases.lean`).
    pub errors: Vec<String>,
}

/// The reason a handler gives for a command it does not treat.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotImplemented(pub String);

impl fmt::Display for NotImplemented {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not implemented: {}", self.0)
    }
}

/// The message of an elaboration error, with what the program reads of the error beside it: no
/// reader takes a message apart (step S4w, part B, entry S4w-93).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElabMessage {
    /// The message (Lean's, or the name of the Lean check).
    pub text: String,
    /// The error is Lean's "unknown parser declaration/category/alias": the item it is about.
    pub unknown_parser: Option<UnknownParser>,
}

/// An item of a syntax-defining command that names no parser the port knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownParser {
    /// The identifier as it stands in the command, with the macro scopes the message leaves out:
    /// a macro's template that declares the name declares it with them.
    pub ident: Name,
    /// The constants a quotation recorded at the identifier (`Syntax.Preresolved.decl`), which
    /// Lean asks first (`resolveParserNameCore`, `Lean/Parser/Extension.lean`, line 794).
    pub recorded: Vec<Name>,
}

impl ElabMessage {
    /// The error of the item `ident` that names no parser; `shown` is the name in the message.
    pub fn unknown_parser(ident: &Syntax, shown: &Name) -> ElabMessage {
        let recorded = match ident {
            Syntax::Ident(node) => node.preresolved.as_slice(),
            _ => &[],
        };
        let constant = |p: &Preresolved| match p {
            Preresolved::Decl(name, fields) if fields.is_empty() => Some(name.clone()),
            _ => None,
        };
        ElabMessage {
            text: format!("unknown parser declaration/category/alias `{shown}`"),
            unknown_parser: Some(UnknownParser {
                ident: ident.get_id().clone(),
                recorded: recorded.iter().filter_map(constant).collect(),
            }),
        }
    }
}

impl From<String> for ElabMessage {
    fn from(text: String) -> ElabMessage {
        ElabMessage {
            text,
            unknown_parser: None,
        }
    }
}

impl From<&str> for ElabMessage {
    fn from(text: &str) -> ElabMessage {
        text.to_owned().into()
    }
}

impl fmt::Display for ElabMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The result of a command handler.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The command registers parsers or categories (and declares constants).
    Registered(CommandEffect),
    /// The command registers no parser and no category; it may declare constants (a syntax
    /// abbreviation declares its `ParserDescr`) and with them namespaces. `parsers` and
    /// `categories` of the effect are empty.
    NoParserEffect(CommandEffect),
    /// Lean's elaborator rejects the command (the message is Lean's, or names the Lean check):
    /// nothing is registered.
    ElabError(ElabMessage),
    /// The handler does not treat the command.
    NotImplemented(NotImplemented),
}

impl Outcome {
    /// The registrations, when there are any.
    pub fn effect(&self) -> Option<&CommandEffect> {
        match self {
            Outcome::Registered(effect) => Some(effect),
            _ => None,
        }
    }

    /// The constants the command declares.
    pub fn constants(&self) -> &[DeclaredConst] {
        match self {
            Outcome::Registered(effect) => &effect.constants,
            Outcome::NoParserEffect(effect) => &effect.constants,
            _ => &[],
        }
    }

    /// A short name of the outcome, for tables.
    pub fn label(&self) -> &'static str {
        match self {
            Outcome::Registered(_) => "registered",
            Outcome::NoParserEffect(_) => "no-parser-effect",
            Outcome::ElabError(_) => "elab-error",
            Outcome::NotImplemented(_) => "not-implemented",
        }
    }
}

/// Why a step of a handler stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandlerError {
    /// Lean throws here (the message says which check).
    Elab(ElabMessage),
    /// The port does not cover this input.
    NotImplemented(String),
}

impl HandlerError {
    /// The outcome of a handler that stopped with this error.
    pub fn into_outcome(self) -> Outcome {
        match self {
            HandlerError::Elab(m) => Outcome::ElabError(m),
            HandlerError::NotImplemented(m) => Outcome::NotImplemented(NotImplemented(m)),
        }
    }
}

impl fmt::Display for HandlerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandlerError::Elab(m) => write!(f, "elaboration error: {m}"),
            HandlerError::NotImplemented(m) => write!(f, "not implemented: {m}"),
        }
    }
}

/// The result type of handler steps.
pub type HandlerResult<T> = Result<T, HandlerError>;

/// Shorthand for an elaboration error.
pub fn elab_error<T>(msg: impl Into<ElabMessage>) -> HandlerResult<T> {
    Err(HandlerError::Elab(msg.into()))
}

/// Shorthand for "not implemented".
pub fn not_implemented<T>(msg: impl Into<String>) -> HandlerResult<T> {
    Err(HandlerError::NotImplemented(msg.into()))
}
