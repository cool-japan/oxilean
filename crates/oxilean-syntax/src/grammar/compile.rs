//! From grammar data to parsers: the interface of the description compiler.
//!
//! The compiler itself is task 1.4 (track `grammar`). What is fixed here is what it is given and
//! what it must provide, so that the engine, the environment and the instruments can be written
//! against it:
//!
//! * [`ParserAlgebra`]: **what a parser is** for one run of the compiler, and the native code
//!   behind the names the trees end in;
//! * [`ConstSource`]: **where the definition of a constant comes from**: a tree of the dump, a
//!   native function, or a definition evaluated from the source of the file being parsed;
//! * [`Value`]: what a tree evaluates to;
//! * [`GrammarCompiler`]: the entry points.

use super::records::{MappingRecord, ParamRecord};
use super::tree::{DescrTree, ExprTree};
use crate::name::Name;
use std::fmt;
use std::sync::Arc;

/// A function value: the result of a `lam` node, or a native function taking arguments.
pub type FnValue<P> = Arc<dyn Fn(&[Value<P>]) -> Result<Value<P>, CompileError> + Send + Sync>;

/// What a tree of the dump evaluates to. `P` is the parser type of the algebra in use.
///
/// The variants correspond to the data nodes of [`ExprTree`]; a parser-valued tree gives
/// [`Value::Parser`].
#[derive(Clone)]
pub enum Value<P> {
    /// A parser.
    Parser(P),
    /// A string (`str`, `strAppend`, `trimAscii`).
    Str(Arc<str>),
    /// A natural number (`nat`).
    Nat(u64),
    /// An integer (`int`).
    Int(i64),
    /// A name (`name`, `nameAppend`).
    Name(Name),
    /// A Boolean (`bool`).
    Bool(bool),
    /// A character (`char`).
    Char(char),
    /// A list or array of strings (`strs`).
    Strs(Arc<[Arc<str>]>),
    /// An optional string (`opt_str`).
    OptStr(Option<Arc<str>>),
    /// An optional natural number (`opt_nat`).
    OptNat(Option<u64>),
    /// A character mapping (`mapping`).
    Mapping(Arc<MappingRecord>),
    /// A native function value, by its identifier (`native`); the native code that receives it
    /// knows what to do with the identifier.
    NativeFn(Arc<str>),
    /// A native function value that closes over values of the definition it occurs in (a
    /// `native` leaf with `uses`): its identifier and the values of the `uses`, in order.
    NativeClosure(Arc<str>, Arc<[Value<P>]>),
    /// A function (`lam`; a partially applied definition).
    Fn(FnValue<P>),
    /// A `Lean.Parser.RecoveryContext` (position and stack size before a failing parser): the
    /// argument the engine applies the handler of `recover'` to when it runs. No tree of the
    /// dump denotes one.
    Recovery(crate::engine::RecoveryContext),
}

impl<P> Value<P> {
    /// The name of the variant, for messages.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Parser(_) => "parser",
            Value::Str(_) => "string",
            Value::Nat(_) => "natural number",
            Value::Int(_) => "integer",
            Value::Name(_) => "name",
            Value::Bool(_) => "Boolean",
            Value::Char(_) => "character",
            Value::Strs(_) => "list of strings",
            Value::OptStr(_) => "optional string",
            Value::OptNat(_) => "optional natural number",
            Value::Mapping(_) => "character mapping",
            Value::NativeFn(_) | Value::NativeClosure(..) => "native function",
            Value::Fn(_) => "function",
            Value::Recovery(_) => "recovery context",
        }
    }

    fn mismatch(&self, expected: &'static str) -> CompileError {
        CompileError::TypeMismatch {
            expected,
            found: self.kind_name(),
        }
    }

    /// The parser, or a type error.
    pub fn as_parser(&self) -> Result<&P, CompileError> {
        match self {
            Value::Parser(p) => Ok(p),
            other => Err(other.mismatch("parser")),
        }
    }

    /// The parser by value, or a type error.
    pub fn into_parser(self) -> Result<P, CompileError> {
        match self {
            Value::Parser(p) => Ok(p),
            other => Err(other.mismatch("parser")),
        }
    }

    /// The string, or a type error.
    pub fn as_str(&self) -> Result<&str, CompileError> {
        match self {
            Value::Str(s) => Ok(s),
            other => Err(other.mismatch("string")),
        }
    }

    /// The natural number, or a type error.
    pub fn as_nat(&self) -> Result<u64, CompileError> {
        match self {
            Value::Nat(n) => Ok(*n),
            other => Err(other.mismatch("natural number")),
        }
    }

    /// The name, or a type error.
    pub fn as_name(&self) -> Result<&Name, CompileError> {
        match self {
            Value::Name(n) => Ok(n),
            other => Err(other.mismatch("name")),
        }
    }

    /// The Boolean, or a type error.
    pub fn as_bool(&self) -> Result<bool, CompileError> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(other.mismatch("Boolean")),
        }
    }
}

impl<P> fmt::Debug for Value<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Str(s) => write!(f, "Str({s:?})"),
            Value::Nat(n) => write!(f, "Nat({n})"),
            Value::Int(n) => write!(f, "Int({n})"),
            Value::Name(n) => write!(f, "Name({n})"),
            Value::Bool(b) => write!(f, "Bool({b})"),
            Value::Char(c) => write!(f, "Char({c:?})"),
            Value::Strs(v) => write!(f, "Strs({v:?})"),
            Value::OptStr(v) => write!(f, "OptStr({v:?})"),
            Value::OptNat(v) => write!(f, "OptNat({v:?})"),
            Value::NativeFn(id) => write!(f, "NativeFn({id})"),
            Value::NativeClosure(id, values) => write!(f, "NativeClosure({id}, {values:?})"),
            Value::Recovery(r) => write!(f, "Recovery({r:?})"),
            Value::Mapping(m) => write!(f, "Mapping({})", m.name),
            Value::Parser(_) | Value::Fn(_) => f.write_str(self.kind_name()),
        }
    }
}

/// Why a tree could not be turned into a parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileError {
    /// A `ref`, `call`, `parser` or `ref` node names a constant the [`ConstSource`] does not
    /// know.
    UnknownConstant(Name),
    /// The constant is known but has no usable definition (a stub of a per-file dump, a `def` of
    /// form `missing` or `not-a-parser`).
    Unavailable(Name),
    /// A `const`, `unary` or `binary` node names an alias that is not registered (Lean:
    /// "parser '…' was not found").
    UnknownAlias(Name),
    /// The alias has no value (an [`crate::grammar::AliasRecord`] of a v1 file): what Lean's
    /// alias table holds is not known.
    AliasWithoutValue(Name),
    /// An alias is used with another number of arguments than it takes.
    AliasArity {
        /// The alias.
        alias: Name,
        /// The number of arguments it takes.
        expected: usize,
        /// The number it was given.
        found: usize,
    },
    /// A `cat` node names a category that does not exist (Lean: "unknown parser category").
    UnknownCategory(Name),
    /// A `prim` or `opaque` node, or a `native` leaf, has no native code in the algebra.
    UnknownNative(String),
    /// A tree uses one of the primitives this crate deliberately has no native code for
    /// ([`crate::grammar::natives::OMITTED_PRIMITIVES`]); no pinned dump does.
    OmittedPrimitive {
        /// The primitive.
        name: Name,
        /// Why it has no native code.
        reason: &'static str,
    },
    /// A `mapping` node names a mapping that has no record.
    UnknownMapping(Name),
    /// A native function or a definition was given another number of arguments than it takes.
    Arity {
        /// The constant.
        name: Name,
        /// The number of arguments it takes.
        expected: usize,
        /// The number it was given.
        found: usize,
    },
    /// A value of the wrong kind where another was needed.
    TypeMismatch {
        /// What was needed.
        expected: &'static str,
        /// What was found ([`Value::kind_name`]).
        found: &'static str,
    },
    /// A `param` node whose index has no argument, or a `var` node outside its `lam`.
    Unbound(String),
    /// An `expr` leaf of a v1 dump: data that was never evaluated.
    UnevaluatedExpr {
        /// The Lean text.
        pp: String,
        /// Its type.
        ty: String,
    },
    /// [`GrammarCompiler::parser_of_const`] on a constant whose type (leading or trailing
    /// parser) the [`ConstSource`] does not know.
    UnknownParserType(Name),
    /// A function value was applied after the compiler that made it was dropped (function
    /// values refer to their compiler weakly).
    CompilerDropped,
    /// The definition of a constant needs its own value (definitions are values in Lean and
    /// cannot be cyclic; recursion goes through category calls, which are by name).
    Cycle(Name),
    /// An error while evaluating the definition of `name`.
    In {
        /// The constant being evaluated.
        name: Name,
        /// The error.
        error: Box<CompileError>,
    },
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::UnknownConstant(name) => write!(f, "unknown constant '{name}'"),
            CompileError::Unavailable(name) => write!(f, "no usable definition of '{name}'"),
            CompileError::UnknownAlias(alias) => write!(f, "parser '{alias}' was not found"),
            CompileError::AliasWithoutValue(alias) => {
                write!(f, "the alias '{alias}' has no value (a format-1 dump)")
            }
            CompileError::AliasArity {
                alias,
                expected,
                found,
            } => {
                write!(
                    f,
                    "alias '{alias}' takes {expected} argument(s), {found} given"
                )
            }
            CompileError::UnknownCategory(cat) => write!(f, "unknown parser category '{cat}'"),
            CompileError::UnknownNative(id) => write!(f, "no native code for '{id}'"),
            CompileError::OmittedPrimitive { name, reason } => write!(
                f,
                "the primitive '{name}' is used, but has no native code: {reason}"
            ),
            CompileError::UnknownMapping(name) => write!(f, "unknown character mapping '{name}'"),
            CompileError::Arity {
                name,
                expected,
                found,
            } => {
                write!(f, "'{name}' takes {expected} argument(s), {found} given")
            }
            CompileError::TypeMismatch { expected, found } => {
                write!(f, "expected a {expected}, found a {found}")
            }
            CompileError::Unbound(what) => write!(f, "unbound {what}"),
            CompileError::UnevaluatedExpr { pp, ty } => {
                write!(f, "unevaluated expression of a v1 dump: {pp} : {ty}")
            }
            CompileError::UnknownParserType(name) => {
                write!(f, "the parser type of '{name}' is unknown")
            }
            CompileError::CompilerDropped => {
                f.write_str("a function value outlived the compiler that made it")
            }
            CompileError::Cycle(name) => write!(f, "the definition of '{name}' depends on itself"),
            CompileError::In { name, error } => write!(f, "in '{name}': {error}"),
        }
    }
}

impl std::error::Error for CompileError {}

/// **What a parser is, and the native code.**
///
/// A grammar is interpreted against an algebra. Two are planned:
///
/// * the **information algebra** (task 1.4), with `Parser =` [`crate::parser::ParserInfo`]: it
///   computes first tokens, tokens and kinds of every record without any parser function, which
///   is how the loader is validated against the dump (first tokens, filing and tokens equal for
///   every `parser` record);
/// * the **engine algebra** ([`crate::engine`], [`crate::native`]), with `Parser =`
///   [`crate::parser::Parser`]: for each native name it pairs the information computed by the
///   information algebra with the parser function. This is what makes every primitive defined
///   in one place: its information once, its function once.
///
/// The native names are: the primitives (`prim` nodes; the fixed list `primitives.tsv`), the
/// hand-written parsers (`opaque` nodes and `def` records of form `opaque`; `opaque.tsv`), and
/// the identifiers of `native` leaves. The node constructors of [`DescrTree`] need no separate
/// entry: they compile to applications of native or defined constants
/// ([`GrammarCompiler::compile_descr`]).
pub trait ParserAlgebra {
    /// The parser type.
    type Parser: Clone;

    /// The number of arguments the native constant `name` takes; `None` when there is no native
    /// code for it. Proof arguments do not count (they are not in the dump).
    fn native_arity(&self, name: &Name) -> Option<usize>;

    /// Applies the native constant `name` to its arguments (exactly
    /// [`ParserAlgebra::native_arity`] of them; the compiler handles partial application).
    fn apply_native(
        &self,
        name: &Name,
        args: &[Value<Self::Parser>],
    ) -> Result<Value<Self::Parser>, CompileError>;

    /// Whether the native function value `id` of a `native` leaf exists. The compiler turns the
    /// leaf into [`Value::NativeFn`] (or [`Value::NativeClosure`]) after this check, so that a missing native function is
    /// found when a grammar is loaded and not when a parser runs.
    fn has_native_fn(&self, id: &str) -> bool;
}

/// The definition of a constant, as a [`ConstSource`] gives it.
#[derive(Clone, Debug)]
pub enum ConstDef {
    /// A parser description ("c" tree): a `def` record of form `descr`, a `parser` record with
    /// `tree_form` `descr`, or a description built from a `syntax`-like command of the file
    /// being parsed.
    Descr {
        /// Whether it is a trailing description.
        trailing: bool,
        /// The tree.
        tree: Arc<DescrTree>,
    },
    /// A walked expression ("t" tree) with its parameters: a `def` record of form `expr`, or a
    /// `parser` record with `tree_form` `expr` (no parameters).
    Expr {
        /// The parameters; arguments are bound to them by index.
        params: Arc<[ParamRecord]>,
        /// The body.
        body: Arc<ExprTree>,
    },
    /// Native code: the constant is applied through [`ParserAlgebra::apply_native`].
    Native,
    /// The constant is known but has no usable definition: a `def` record of form `missing` or
    /// `not-a-parser`, or a stub of a per-file dump that no lower layer defines. The text says
    /// which.
    Unavailable(String),
}

/// The alias table as the compiler needs it.
///
/// Lean's alias table holds **values**, not names: `register_parser_alias "colGt" checkColGt`
/// stores the term `checkColGt` elaborated with its default argument (`checkColGt
/// "checkColGt"`), and `registerAlias `notFollowedBy ``notFollowedBy (notFollowedBy ·
/// "element")` a lambda. The compiler evaluates `value`; it never rebuilds a value from `decl`
/// (an alias without a value is [`CompileError::AliasWithoutValue`]).
#[derive(Clone, Debug, PartialEq)]
pub struct AliasDef {
    /// The constant the alias stands for (for messages and tools; not used to compile).
    pub decl: Name,
    /// The number of parser arguments (0, 1 or 2).
    pub arity: u8,
    /// The value of the alias as a walked expression ([`crate::grammar::AliasRecord::value`]): a
    /// parser for arity 0, a function of `arity` parsers otherwise. `None` for a v1 record.
    pub value: Option<Arc<ExprTree>>,
}

/// **Where definitions come from** (constant evaluation, injected into the compiler).
///
/// Implementations are layered by the environment: the dump of the toolchain, the dump of
/// Mathlib, and on top the definitions made so far in the file being parsed. The three origins
/// of a definition:
///
/// 1. **a tree of the dump** ([`ConstDef::Descr`], [`ConstDef::Expr`]);
/// 2. **a native function** ([`ConstDef::Native`]);
/// 3. **a definition evaluated from source**: a `syntax`, `notation`, `macro`, `infix`, …
///    command of the current file, for which [`crate::command`] builds the description Lean's
///    elaborator would build; it is given as [`ConstDef::Descr`] too, so that in-file grammar
///    and imported grammar go through the same compiler.
///
/// Rules a source built from dump files must keep (loader traps found in review):
///
/// * the key of a `parser` record is (`cat`, `decl`), not `decl`;
/// * a constant may be defined by a `parser` record instead of a `def` record (three cases in
///   the pinned dump: `Lean.Parser.Term.quot`, `Lean.Parser.Attr.grindGen`,
///   `Mathlib.Tactic.subscriptTerm`);
/// * a tree-less stub of a per-file dump never replaces a definition with a tree.
pub trait ConstSource {
    /// The definition of the constant `name`; `None` when the constant is unknown.
    fn const_def(&self, name: &Name) -> Option<ConstDef>;

    /// The alias `alias`.
    fn alias(&self, alias: &Name) -> Option<AliasDef>;

    /// Whether the category `cat` exists (checked when a `cat` node is compiled).
    fn is_category(&self, cat: &Name) -> bool;

    /// The character mapping `name` (`mapping` records).
    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>>;

    /// Whether the constant `name` is a leading parser (`Parser`, `ParserDescr`: `true`) or a
    /// trailing one (`TrailingParser`, `TrailingParserDescr`: `false`); `None` when the source
    /// does not know its type. This is what `mkParserOfConstantCore` reads from the type of the
    /// constant.
    fn leading(&self, name: &Name) -> Option<bool>;
}

/// **The description compiler**: the entry points task 1.4 implements, generic in the algebra.
///
/// # Contract
///
/// * [`GrammarCompiler::compile_descr`] is `compileParserDescrCore`. Node by node:
///
///   | node | value |
///   |---|---|
///   | `const a` | the value of alias `a` |
///   | `unary a p`, `binary a p q` | the value of alias `a` applied to the compiled arguments |
///   | `node k prec p` | `Lean.Parser.leadingNode k prec p` |
///   | `trailingNode k prec lhsPrec p` | `Lean.Parser.trailingNode k prec lhsPrec p` |
///   | `symbol v` | `Lean.Parser.symbol v` |
///   | `nonReservedSymbol v i` | `Lean.Parser.nonReservedSymbol v i` |
///   | `unicodeSymbol v a pp` | `Lean.Parser.unicodeSymbol v a pp` |
///   | `cat c prec` | `Lean.Parser.categoryParser c prec`, after checking that `c` exists |
///   | `parser d`, `ref d` | the value of the constant `d`, which must be a parser |
///   | `nodeWithAntiquot n k p` | `Lean.Parser.withCache k (Lean.Parser.nodeWithAntiquot n k p (anonymous := true))` |
///   | `sepBy p sep psep t`, `sepBy1 …` | `Lean.Parser.sepBy p sep psep t`, `Lean.Parser.sepBy1 …` |
///
///   The constants on the right are evaluated like any other constant
///   ([`GrammarCompiler::eval_const`]): from their `def` record when they have one
///   (`leadingNode`, `symbol`, `sepBy`, `nodeWithAntiquot`, …), natively otherwise
///   (`categoryParser`, `withCache`). The dump writes a record for each of them whether or not
///   a built-in parser uses it, and lists them in [`crate::grammar::DumpStats::descr_consts`].
/// * [`GrammarCompiler::eval_expr`] evaluates a "t" tree: `prim` and `opaque` through the
///   algebra, `call` and `ref` through the definition of the constant, `param` from the
///   arguments, `if` by the value of `on`, the data nodes to the [`Value`] of the same name;
///   `nameAppend` is `Name.append`, `strAppend` concatenation, `trimAscii` `String.trimAscii`.
///   An application with fewer arguments than parameters gives a [`Value::Fn`].
/// * A constant is evaluated **once** per compiler; evaluation is on demand.
/// * Nothing is looked up by a name that the trees do not contain: no rule may be keyed on the
///   name of a particular syntax.
pub trait GrammarCompiler {
    /// The parser type of the algebra in use.
    type Parser: Clone;

    /// Compiles a description to a parser.
    fn compile_descr(&self, tree: &DescrTree) -> Result<Self::Parser, CompileError>;

    /// Evaluates a walked expression; `args` are the values of the parameters of the definition
    /// the tree is the body of (empty for a `parser` record).
    fn eval_expr(
        &self,
        tree: &ExprTree,
        args: &[Value<Self::Parser>],
    ) -> Result<Value<Self::Parser>, CompileError>;

    /// The value of a constant (a parser, or a function for a definition with parameters).
    fn eval_const(&self, name: &Name) -> Result<Value<Self::Parser>, CompileError>;

    /// `mkParserOfConstantCore`: the parser a constant denotes, with whether it is a leading
    /// parser. This is what [`crate::parser::ParserEnv::eval_parser_const`] is implemented with.
    fn parser_of_const(&self, name: &Name) -> Result<(bool, Self::Parser), CompileError>;
}
