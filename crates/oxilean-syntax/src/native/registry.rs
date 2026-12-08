//! **The one registration point of the natives** (wave W10, decision N2 of the native design).
//!
//! A native is one declaration ([`NativeDef`]) in the module of its family: its specification
//! (name, origin, parameters), its Lean source, its information function and its function. The
//! families are collected once in [`FAMILIES`] (every family module exists from step 0 on; a
//! track only fills its own module). The engine ([`crate::engine::native_fn`]) and the
//! information side ([`crate::grammar::native_info`]) both ask this registry, after the
//! primitives the engine implements itself ([`crate::grammar::NATIVES`]); the status table
//! ([`crate::engine::table`]) and the tests read their numbers from it.
//!
//! A native that is not ported yet is [`NativeFunc::NotPorted`]: it compiles (its information is
//! available), and a run that reaches it records the named gap of its constant
//! ([`crate::engine::gaps::not_implemented_fn`]). A native ported in part is
//! [`NativeFunc::Partial`]: every Lean sub-function it does not have yet records
//! [`crate::parser::EngineGap::NotImplementedPart`] with the native's name and the part's.
//!
//! # Helpers (W10 step S0c2)
//!
//! A family also lists its **helpers** ([`HelperDef`], [`Family::helpers`]): the Lean functions
//! it ports that are no constant of the grammar data and no native, which an oracle case can
//! still name (decision N5.2 point 1: `Lean.Doc.Parser.documentFn`, the private
//! `_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn'`, the functions of
//! `Mathlib/Util/Superscript.lean`). A helper is its Lean name (`Name.toString` form; the
//! mangled name of a private function), its Lean source and a builder from the arguments to a
//! value. **Only the replay of the oracle cases asks for a helper** ([`helper_def`], used by
//! the case language of `tests/native/harness/expr.rs`): the grammar compiler and the engine
//! never look into this table (the port's own code calls its Rust functions directly), so a
//! helper can change nothing a grammar parses. The closure rules are [`helper_problems`]: a
//! helper name is declared once, and is neither a native, a function map, a primitive of
//! [`crate::grammar::NATIVES`], a function value of the engine nor a record of the grammar
//! data (the compiler would answer for that name: two answers for one name).
//!
//! How a track declares one (in its family module):
//!
//! ```text
//! static HELPERS: &[HelperDef] = &[HelperDef {
//!     name: "Lean.Doc.Parser.documentFn",
//!     lean: "Lean/DocString/Parser.lean:2148",
//!     build: |a| Ok(fn_value(document_fn(block_ctxt(a, 0)?))),
//! }];
//! pub static FAMILY: Family = Family { name: "verso", natives: NATIVES, fn_maps: FN_MAPS, helpers: HELPERS };
//! ```
//!
//! Every function an oracle case names must be declared: a case that still replays as "no
//! port" after its function is ported is a failure of the step, counted by the family's replay
//! test.
//!
//! # Character predicates (W10 step S0e)
//!
//! An oracle case can pass a predicate `Char → Bool` to a function of the token reader
//! (`takeWhileFn Char.isAlpha`, `satisfyFn Lean.Doc.Parser.isRefNameChar "…"`) and to a helper
//! (`expectFn Char.isDigit "digit"`). There is **one** reading of such a value,
//! [`char_predicate`] ([`FnArgs::char_pred`] for the argument of a helper or a native), and
//! three sources:
//!
//! * the predicates of Lean's `Char` ([`CHAR_PREDICATES`]: `Char.isWhitespace`, `Char.isAlpha`,
//!   `Char.isDigit`, with Lean's definitions of `Init/Data/Char/Basic.lean`), which a case
//!   names directly;
//! * the function values of the grammar data ([`crate::engine::functions::char_predicate`]: the
//!   private predicates of `Lean.Html.Syntax` among them), which a case names by their id;
//! * **a predicate a family ports and declares**: a [`HelperDef`] whose builder takes no
//!   argument and returns the predicate as a value ([`predicate`]). It is a helper like any
//!   other (declared once; no native, function map, function value or record: the closure
//!   rules of [`helper_problems`], which also refuse a helper named like a predicate of
//!   [`CHAR_PREDICATES`]), found by the replay of the oracle cases only; the port's own code
//!   calls its Rust function directly.
//!
//! ```text
//! // Lean/DocString/Parser.lean:129-131 (`public def isRefNameChar : Char → Bool`)
//! fn is_ref_name_char(c: char) -> bool { !matches!(c, '[' | ']' | '^' | '\\' | '\n' | '\t') }
//! static HELPERS: &[HelperDef] = &[
//!     HelperDef {
//!         name: "Lean.Doc.Parser.isRefNameChar",
//!         lean: "Lean/DocString/Parser.lean:129-131",
//!         build: |a| predicate(a, is_ref_name_char),
//!     },
//!     HelperDef {
//!         name: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn",
//!         lean: "Lean/DocString/Parser.lean:77-81",
//!         build: |a| Ok(fn_value(expect_fn(a.char_pred(0)?, a.s(1)?))),
//!     },
//! ];
//! ```

use crate::engine::gaps::not_implemented_fn;
pub use crate::engine::recovery::CharPredicate;
use crate::grammar::{
    CompileError, MappingRecord, NativeOrigin, NativeParam, NativeSpec, ParamKind, Value,
};
use crate::name::Name;
use crate::parser::{Parser, ParserFn, ParserInfo, Prec};
use crate::token::classes::{is_alpha, is_digit, is_whitespace};
use crate::token::Token;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock};

/// What an information function sees of the arguments: parsers reduced to their information,
/// all other values as they are. Implemented by the grammar's argument view for every
/// `P: HasInfo` ([`crate::grammar::native_info`]), so the information algebra and the engine
/// algebra use the same function. The arguments are checked against the native's
/// [`NativeSpec`] before an information function sees them.
pub trait InfoArgs {
    /// The number of arguments.
    fn len(&self) -> usize;
    /// Whether there is no argument.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The information of the parser argument `i`.
    fn parser(&self, i: usize) -> Result<&ParserInfo, CompileError>;
    /// The string argument `i`.
    fn str(&self, i: usize) -> Result<&str, CompileError>;
    /// The name argument `i`.
    fn name(&self, i: usize) -> Result<&Name, CompileError>;
    /// The Boolean argument `i`.
    fn bool(&self, i: usize) -> Result<bool, CompileError>;
    /// The natural-number argument `i`.
    fn nat(&self, i: usize) -> Result<u64, CompileError>;
    /// The integer argument `i`.
    fn int(&self, i: usize) -> Result<i64, CompileError>;
    /// The character argument `i`.
    fn chr(&self, i: usize) -> Result<char, CompileError>;
    /// The list-of-strings argument `i`.
    fn strs(&self, i: usize) -> Result<Vec<Token>, CompileError>;
    /// The character-mapping argument `i`.
    fn mapping(&self, i: usize) -> Result<&MappingRecord, CompileError>;
}

/// The engine's typed view of the arguments of a native: parsers with their functions (checked
/// against the native's [`NativeSpec`] by the information side before the function is built).
///
/// A helper's builder runs while an oracle case is evaluated, before any parser state exists;
/// what the Lean function prints on standard error while it computes its value (a failed
/// `assert!`'s panic line) goes to the optional sink ([`FnArgs::with_stderr`],
/// [`FnArgs::lean_stderr`]), which the replay adds to the case's
/// [`ParserState::lean_stderr`](crate::parser::ParserState::lean_stderr) (the merge of the
/// family `script`, the shared edit request of step P1: `mkMapping`'s assertions,
/// `Mathlib/Util/Superscript.lean:53-56`). Without a sink (the grammar compiler, the engine)
/// the lines are dropped.
pub struct FnArgs<'a> {
    name: &'a Name,
    values: &'a [Value<Parser>],
    stderr: Option<&'a std::cell::RefCell<Vec<String>>>,
}

impl<'a> FnArgs<'a> {
    /// The arguments `values` of the native `name`.
    pub fn new(name: &'a Name, values: &'a [Value<Parser>]) -> FnArgs<'a> {
        FnArgs {
            name,
            values,
            stderr: None,
        }
    }

    /// The arguments `values` of `name`, with a sink for the lines the Lean function prints on
    /// standard error while it is evaluated.
    pub fn with_stderr(
        name: &'a Name,
        values: &'a [Value<Parser>],
        sink: &'a std::cell::RefCell<Vec<String>>,
    ) -> FnArgs<'a> {
        FnArgs {
            name,
            values,
            stderr: Some(sink),
        }
    }

    /// Records `text` as printed on Lean's standard error (one entry, possibly of several
    /// lines, as [`ParserState::lean_stderr`](crate::parser::ParserState::lean_stderr) holds
    /// them); dropped without a sink.
    pub fn lean_stderr(&self, text: &str) {
        if let Some(sink) = self.stderr {
            sink.borrow_mut().push(text.to_owned());
        }
    }

    /// The native's name.
    pub fn native(&self) -> &Name {
        self.name
    }

    /// The number of arguments.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether there is no argument.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The argument `i` as it is.
    pub fn get(&self, i: usize) -> Result<&'a Value<Parser>, CompileError> {
        self.values.get(i).ok_or_else(|| CompileError::Arity {
            name: self.name.clone(),
            expected: i + 1,
            found: self.values.len(),
        })
    }

    /// The parser argument `i`.
    pub fn parser(&self, i: usize) -> Result<&'a Parser, CompileError> {
        self.get(i)?.as_parser()
    }

    /// The function of the parser argument `i`.
    pub fn p(&self, i: usize) -> Result<ParserFn, CompileError> {
        Ok(self.parser(i)?.func.clone())
    }

    /// The string argument `i`.
    pub fn s(&self, i: usize) -> Result<&'a str, CompileError> {
        self.get(i)?.as_str()
    }

    /// The Boolean argument `i`.
    pub fn b(&self, i: usize) -> Result<bool, CompileError> {
        self.get(i)?.as_bool()
    }

    /// The name argument `i`.
    pub fn n(&self, i: usize) -> Result<Name, CompileError> {
        Ok(self.get(i)?.as_name()?.clone())
    }

    /// The natural-number argument `i` as an offset (saturating; a natural beyond 64 bits,
    /// [`Value::BigNat`], saturates too).
    pub fn offset(&self, i: usize) -> Result<usize, CompileError> {
        Ok(NatArg::from_value(self.get(i)?)?.word())
    }

    /// The natural-number argument `i` with its exact value ([`NatArg`]): for a port that
    /// prints the number where Lean prints it.
    pub fn nat_arg(&self, i: usize) -> Result<NatArg, CompileError> {
        NatArg::from_value(self.get(i)?)
    }

    /// The natural-number argument `i` as a precedence (saturating; a natural beyond 64 bits
    /// saturates too).
    pub fn prec(&self, i: usize) -> Result<Prec, CompileError> {
        match self.get(i)? {
            Value::BigNat(_) => Ok(Prec::MAX),
            v => Ok(Prec::try_from(v.as_nat()?).unwrap_or(Prec::MAX)),
        }
    }

    /// The integer argument `i`.
    pub fn int(&self, i: usize) -> Result<i64, CompileError> {
        match self.get(i)? {
            Value::Int(n) => Ok(*n),
            other => Err(CompileError::TypeMismatch {
                expected: "integer",
                found: other.kind_name(),
            }),
        }
    }

    /// The character argument `i`.
    pub fn ch(&self, i: usize) -> Result<char, CompileError> {
        match self.get(i)? {
            Value::Char(c) => Ok(*c),
            other => Err(CompileError::TypeMismatch {
                expected: "character",
                found: other.kind_name(),
            }),
        }
    }

    /// The list-of-strings argument `i`.
    pub fn strs(&self, i: usize) -> Result<Vec<Token>, CompileError> {
        match self.get(i)? {
            Value::Strs(v) => Ok(v.iter().cloned().collect()),
            other => Err(CompileError::TypeMismatch {
                expected: "list of strings",
                found: other.kind_name(),
            }),
        }
    }

    /// The character-mapping argument `i`.
    pub fn mapping(&self, i: usize) -> Result<&'a MappingRecord, CompileError> {
        match self.get(i)? {
            Value::Mapping(m) => Ok(m),
            other => Err(CompileError::TypeMismatch {
                expected: "character mapping",
                found: other.kind_name(),
            }),
        }
    }

    /// The structure-instance argument `i`: its fields in the written order (a field the
    /// instance does not give is absent; the native's port applies Lean's default in its own
    /// type, which mirrors Lean's `structure` declaration).
    pub fn structure(&self, i: usize) -> Result<&'a StructFields, CompileError> {
        self.get(i)?.as_struct()
    }

    /// The field `name` of the structure-instance argument `i`; `None` when not given.
    pub fn field(&self, i: usize, name: &str) -> Result<Option<&'a Value<Parser>>, CompileError> {
        self.get(i)?.field(name)
    }

    /// The optional argument `i` (`none`: `None`).
    pub fn option(&self, i: usize) -> Result<Option<&'a Value<Parser>>, CompileError> {
        self.get(i)?.as_opt()
    }

    /// The list argument `i`: a list value, or a list of strings (each a string value).
    pub fn list(&self, i: usize) -> Result<Vec<Value<Parser>>, CompileError> {
        match self.get(i)? {
            Value::Strs(v) => Ok(v.iter().map(|s| Value::Str(s.clone())).collect()),
            other => Ok(other.as_list()?.to_vec()),
        }
    }

    /// The constructor-application argument `i`: the constructor's name as written (the
    /// anonymous name for `⟨…⟩`) and its arguments.
    pub fn ctor(&self, i: usize) -> Result<(&'a Name, &'a [Value<Parser>]), CompileError> {
        self.get(i)?.as_ctor()
    }

    /// The character predicate `Char → Bool` of the argument `i` (W10 step S0e): a predicate of
    /// Lean's `Char` ([`CHAR_PREDICATES`]), a function value of the grammar data
    /// ([`crate::engine::functions::char_predicate`]) or a predicate a family declares
    /// ([`predicate`]); anything else is an error that names the value ([`char_predicate`]).
    pub fn char_pred(&self, i: usize) -> Result<CharPredicate, CompileError> {
        char_predicate(self.get(i)?)
    }

    /// The function-valued argument `i` (a native function id, a closure or a function).
    pub fn function(&self, i: usize) -> Result<&'a Value<Parser>, CompileError> {
        match self.get(i)? {
            v @ (Value::NativeFn(_) | Value::NativeClosure(..) | Value::Fn(_)) => Ok(v),
            other => Err(CompileError::TypeMismatch {
                expected: "function",
                found: other.kind_name(),
            }),
        }
    }
}

/// The fields of a structure-instance argument ([`Value::Struct`]): by name, in the written
/// order.
pub type StructFields = [(std::sync::Arc<str>, Value<Parser>)];

/// A parameter of a native's specification.
pub const fn param(name: &'static str, kind: ParamKind) -> NativeParam {
    NativeParam { name, kind }
}

/// The specification of a primitive of `primitives.tsv` whose function is in [`crate::native`].
pub const fn primitive(name: &'static str, params: &'static [NativeParam]) -> NativeSpec {
    NativeSpec {
        name,
        origin: NativeOrigin::Primitive,
        params,
    }
}

/// The specification of a hand-written parser of `opaque.tsv`.
pub const fn opaque(name: &'static str, params: &'static [NativeParam]) -> NativeSpec {
    NativeSpec {
        name,
        origin: NativeOrigin::Opaque,
        params,
    }
}

/// The information function of a native.
pub type InfoFn = fn(&dyn InfoArgs) -> Result<ParserInfo, CompileError>;

/// The builder of a native's function.
pub type FnBuilder = fn(&FnArgs<'_>) -> Result<ParserFn, CompileError>;

/// The function of a native.
#[derive(Clone, Copy)]
pub enum NativeFunc {
    /// Ported: builds the function from the arguments (a compile error only for arguments of the
    /// wrong kind, which the spec check has already excluded).
    Ported(FnBuilder),
    /// Ported in part (a native that one agent run cannot port whole): the builder is the port so
    /// far; every Lean sub-function it does not have yet is a stub that records
    /// [`crate::parser::EngineGap::NotImplementedPart`] with `part` one of `pending` (the Lean
    /// names of the missing sub-functions). The gap's name is the native's, so the corpus class
    /// and the outcome column stay as they are; the part is reported in its own column.
    Partial {
        /// The port so far.
        builder: FnBuilder,
        /// The Lean names of the sub-functions not ported yet.
        pending: &'static [&'static str],
    },
    /// Not ported yet: the function is the named gap of the native
    /// ([`crate::engine::gaps::not_implemented_fn`]), recorded at run time when a run reaches
    /// it; loading never fails because of it.
    NotPorted,
}

impl std::fmt::Debug for NativeFunc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NativeFunc::Ported(_) => f.write_str("Ported"),
            NativeFunc::Partial { pending, .. } => {
                f.debug_struct("Partial").field("pending", pending).finish()
            }
            NativeFunc::NotPorted => f.write_str("NotPorted"),
        }
    }
}

/// `Lean.Parser.AntiquotBehavior` of the `withAntiquotFn` that applies the antiquotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntiquotBehavior {
    /// `AntiquotBehavior.default`.
    Default,
    /// `AntiquotBehavior.acceptLhs`.
    AcceptLhs,
}

/// An antiquotation that the native's Lean body builds with `mkAntiquot` (decision N4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AntiquotUse {
    /// The first argument of `mkAntiquot` (`""` = a native argument).
    pub name: &'static str,
    /// The kind, `Name.toString` form.
    pub kind: &'static str,
    /// Lean's default `true` written out.
    pub anonymous: bool,
    /// Lean's default `false` written out.
    pub is_pseudo_kind: bool,
    /// The `antiquotBehavior` of the `withAntiquotFn` / `withAntiquot`.
    pub behavior: AntiquotBehavior,
    /// True only where Lean's information expression contains the antiquotation's information
    /// (`withAntiquot`, `orelseInfo antiquotP.info`).
    pub in_info: bool,
    /// The Lean line of the `mkAntiquot` call.
    pub lean: &'static str,
}

/// One native constant of the dump (an `opaque.tsv` row or a primitive whose function is in
/// [`crate::native`]).
#[derive(Debug)]
pub struct NativeDef {
    /// Name, origin, parameters.
    pub spec: NativeSpec,
    /// The Lean source: `file:lines` at the pinned version.
    pub lean: &'static str,
    /// The information function.
    pub info: InfoFn,
    /// The function.
    pub func: NativeFunc,
    /// The antiquotations its Lean body builds with `mkAntiquot`.
    pub antiquots: &'static [AntiquotUse],
}

/// A constant of type `ParserFn → ParserFn` (the function values `withFn f p` takes).
#[derive(Debug)]
pub struct FnMapDef {
    /// The constant's name.
    pub id: &'static str,
    /// The Lean source.
    pub lean: &'static str,
    /// The port; `None`: the named gap of `id` at run time.
    pub func: Option<fn(ParserFn) -> ParserFn>,
}

/// The builder of a helper: from the arguments a case applies it to (none for a constant) to
/// the value the Lean function returns, in the value model of the grammar ([`Value`]): a
/// `ParserFn` or a `Parser` as [`Value::Parser`] ([`fn_value`]), a string, a number, a Boolean,
/// a structure, …. A function the model cannot hold has no helper; its cases go through a
/// caller.
pub type HelperBuilder = fn(&FnArgs<'_>) -> Result<Value<Parser>, CompileError>;

/// A Lean function of a family that is **no constant of the grammar data and no native**, but
/// that an oracle case can name (W10 step S0c2; decision N5.2 point 1 (a), (b)). Asked for by
/// the replay of the oracle cases only ([`helper_def`]); never by the grammar compiler or the
/// engine.
pub struct HelperDef {
    /// The Lean name, `Name.toString` form; for a private function its mangled name
    /// (`_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn'`).
    pub name: &'static str,
    /// The Lean source: `file:line` at the pinned version.
    pub lean: &'static str,
    /// The port, applied to the case's arguments.
    pub build: HelperBuilder,
}

impl std::fmt::Debug for HelperDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HelperDef")
            .field("name", &self.name)
            .field("lean", &self.lean)
            .finish()
    }
}

/// A `ParserFn` as a value: the parser with that function and the default information (what
/// the case language makes of a `ParserFn`-level expression, `tests/engine/expr.rs`).
pub fn fn_value(f: ParserFn) -> Value<Parser> {
    Value::Parser(Parser::from_fn(move |c, s| f(c, s)))
}

/// A character predicate as a plain Rust function: the port of a Lean `Char → Bool` (W10 step
/// S0e; what a family passes to [`predicate`] and what [`CHAR_PREDICATES`] lists).
pub type CharFn = fn(char) -> bool;

/// **The predicates of Lean's `Char`** an oracle case may name (W10 step S0e): the Lean name,
/// the Lean source at the pinned version and the port ([`crate::token::classes`]). All three
/// are ASCII tests in Lean: `Char.isWhitespace` is space, tab, carriage return and line feed;
/// `Char.isAlpha` is `isUpper || isLower` (`'A'..'Z'`, `'a'..'z'`); `Char.isDigit` is
/// `'0'..'9'`. `tests/native_harness.rs` compares each with real Lean over every Unicode
/// scalar value (`tests/native/harness/fixtures/char_predicates/`).
pub const CHAR_PREDICATES: &[(&str, &str, CharFn)] = &[
    (
        "Char.isWhitespace",
        "Init/Data/Char/Basic.lean:97-98",
        is_whitespace,
    ),
    (
        "Char.isAlpha",
        "Init/Data/Char/Basic.lean:121-122 (isUpper :105-106, isLower :113-114)",
        is_alpha,
    ),
    (
        "Char.isDigit",
        "Init/Data/Char/Basic.lean:129-130",
        is_digit,
    ),
];

/// The predicate `name` of Lean's `Char` ([`CHAR_PREDICATES`]).
pub fn lean_char_predicate(name: &str) -> Option<CharFn> {
    CHAR_PREDICATES
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, _, f)| *f)
}

/// **The value of a predicate a family declares** (W10 step S0e): what the builder of its
/// [`HelperDef`] returns, `build: |a| predicate(a, is_ref_name_char)`. The value carries the
/// declared name (the one the case resolved, [`FnArgs::native`]) and the Rust function; a
/// predicate applied to arguments is an arity error (a case passes a predicate, it does not
/// call one).
pub fn predicate(args: &FnArgs<'_>, func: CharFn) -> Result<Value<Parser>, CompileError> {
    if !args.is_empty() {
        return Err(CompileError::Arity {
            name: args.native().clone(),
            expected: 0,
            found: args.len(),
        });
    }
    Ok(Value::CharPred(
        Arc::from(args.native().to_string().as_str()),
        func,
    ))
}

/// **The `Char → Bool` function a value denotes** (W10 step S0e; the one reading for the
/// functions of the token reader in the case language and for the argument of a helper,
/// [`FnArgs::char_pred`]): a declared predicate ([`Value::CharPred`], [`predicate`]), a
/// predicate of Lean's `Char` by its name ([`CHAR_PREDICATES`]), or a function value of the
/// grammar data by its id ([`crate::engine::functions::char_predicate`]). Anything else is
/// [`CompileError::UnknownNative`] with the value written out.
pub fn char_predicate<P>(value: &Value<P>) -> Result<CharPredicate, CompileError> {
    let unknown = |what: &str| {
        CompileError::UnknownNative(format!(
            "{value:?} as Char → Bool: {what} (known: the predicates of Lean's Char {:?}, the \
             Char → Bool function values of the grammar data, and the predicates a family \
             declares as helpers)",
            CHAR_PREDICATES
                .iter()
                .map(|(n, _, _)| *n)
                .collect::<Vec<_>>()
        ))
    };
    let of_fn = |func: CharFn| -> CharPredicate { Arc::new(func) };
    match value {
        Value::CharPred(_, func) => Ok(of_fn(*func)),
        Value::NativeFn(id) => match lean_char_predicate(id) {
            Some(func) => Ok(of_fn(func)),
            None => crate::engine::functions::char_predicate(value)
                .map_err(|_| unknown("no character predicate of that name")),
        },
        Value::NativeClosure(..) => crate::engine::functions::char_predicate(value)
            .map_err(|_| unknown("no character predicate of that name")),
        _ => Err(unknown("not a function value")),
    }
}

/// **A natural-number argument as the ports take it** (Lean's `Nat`, which has no bound; the
/// merge of the native family `verso`, 2026-12-08: the case `v1b-ci-huge-nat` passes
/// `checkIndent 123456789012345678901234567890`). [`NatArg::word`] is the value saturated at
/// the machine word, for comparisons with columns, positions, stack sizes and counts of an
/// input: none of these reaches the word, so a natural beyond it compares as Lean's does
/// (`column ≥ N` is false for such an `N`). [`fmt::Display`] prints the exact decimal value, as
/// Lean prints a `Nat` (`s!"indentation at {col}"`); [`NatArg::pred`] is Lean's `n - 1`.
/// One machine word plus a tag: as wide as `usize` in an `Option` (the contexts of Verso that
/// hold one sit in the frames of its recursion, whose size decision N3.5 pins).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NatArg {
    /// A value that fits the machine word.
    Word(usize),
    /// The exact value beyond the word (its [`NatArg::word`] is `usize::MAX`).
    Beyond(Arc<crate::syntax::lit::Nat>),
}

impl NatArg {
    /// The natural `n` (exact).
    pub fn from_nat(n: crate::syntax::lit::Nat) -> NatArg {
        match n.to_u64().and_then(|v| usize::try_from(v).ok()) {
            Some(word) => NatArg::Word(word),
            None => NatArg::Beyond(Arc::new(n)),
        }
    }

    /// The natural of a value ([`Value::Nat`] or [`Value::BigNat`]), or a type error.
    pub fn from_value(v: &Value<Parser>) -> Result<NatArg, CompileError> {
        match v {
            Value::BigNat(n) => Ok(NatArg::from_nat((**n).clone())),
            v => {
                let n = v.as_nat()?;
                Ok(match usize::try_from(n) {
                    Ok(word) => NatArg::Word(word),
                    Err(_) => NatArg::from_nat(crate::syntax::lit::Nat::from(n)),
                })
            }
        }
    }

    /// The value saturated at the machine word.
    pub fn word(&self) -> usize {
        match self {
            NatArg::Word(w) => *w,
            NatArg::Beyond(_) => usize::MAX,
        }
    }

    /// Whether the value does not fit the machine word.
    pub fn is_beyond_word(&self) -> bool {
        matches!(self, NatArg::Beyond(_))
    }

    /// Lean's `n - 1` (truncated at zero).
    pub fn pred(&self) -> NatArg {
        match self {
            NatArg::Beyond(n) => NatArg::from_nat(n.sub(&crate::syntax::lit::Nat::from(1u64))),
            NatArg::Word(w) => NatArg::Word(w.saturating_sub(1)),
        }
    }
}

impl From<usize> for NatArg {
    fn from(word: usize) -> NatArg {
        NatArg::Word(word)
    }
}

impl fmt::Display for NatArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NatArg::Beyond(n) => write!(f, "{n}"),
            NatArg::Word(w) => write!(f, "{w}"),
        }
    }
}

/// The natives of one family, declared in that family's module.
#[derive(Debug)]
pub struct Family {
    /// `comment`, `interp`, `crossref`, `script`, `html`, `verso`, `verso_quot` or `toml`.
    pub name: &'static str,
    /// Its natives.
    pub natives: &'static [NativeDef],
    /// Its function maps.
    pub fn_maps: &'static [FnMapDef],
    /// Its helpers: the Lean functions it ports that an oracle case can name and that are no
    /// constant of the grammar data ([`HelperDef`]).
    pub helpers: &'static [HelperDef],
}

/// Every family. Written once by step 0 with all eight modules; tracks never edit it.
pub static FAMILIES: &[&Family] = &[
    &super::comment::FAMILY,
    &super::interp::FAMILY,
    &super::crossref::FAMILY,
    &super::script::FAMILY,
    &super::html::FAMILY,
    &super::verso::FAMILY,
    &super::verso_quot::FAMILY,
    &super::toml::FAMILY,
];

/// Every native of [`FAMILIES`] with its family's name, in declaration order.
pub fn natives() -> impl Iterator<Item = (&'static str, &'static NativeDef)> {
    FAMILIES
        .iter()
        .flat_map(|f| f.natives.iter().map(move |d| (f.name, d)))
}

/// Every function map of [`FAMILIES`], in declaration order.
pub fn fn_maps() -> impl Iterator<Item = &'static FnMapDef> {
    FAMILIES.iter().flat_map(|f| f.fn_maps.iter())
}

/// Every helper of [`FAMILIES`] with its family's name, in declaration order.
pub fn helpers() -> impl Iterator<Item = (&'static str, &'static HelperDef)> {
    FAMILIES
        .iter()
        .flat_map(|f| f.helpers.iter().map(move |d| (f.name, d)))
}

/// The registry's helper `name` (`Name.toString` form; a mangled name for a private function).
/// For the replay of the oracle cases only: the grammar compiler and the engine do not call it.
pub fn helper_def(name: &str) -> Option<&'static HelperDef> {
    helpers().map(|(_, d)| d).find(|d| d.name == name)
}

/// The helper `name` among `families` (the lookup of [`helper_def`] over another list: the
/// harness's tests declare a test family).
pub fn helper_among(families: &[&'static Family], name: &str) -> Option<&'static HelperDef> {
    families
        .iter()
        .flat_map(|f| f.helpers.iter())
        .find(|d| d.name == name)
}

/// **The closure rules of the helpers** (gate G-REG, step S0c2): what is wrong with the helpers
/// of `families`, empty when closed. A helper name is declared once; it is not a native and not
/// a function map of `families`; and it is none of the names `answered` knows (the caller
/// passes what else answers for a name: the primitives of [`crate::grammar::NATIVES`], the
/// engine's function values and function maps, the records of the grammar data), given with
/// what the name is there. Since S0e a declared character predicate is a helper too
/// ([`predicate`]), under the same rules, and no helper is named like a predicate of Lean's
/// `Char` ([`CHAR_PREDICATES`], which [`char_predicate`] answers for itself).
pub fn helper_problems(
    families: &[&Family],
    answered: &dyn Fn(&str) -> Option<&'static str>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for family in families {
        for helper in family.helpers {
            let name = helper.name;
            if !seen.insert(name) {
                problems.push(format!("{name}: a helper declared twice"));
            }
            for other in families {
                if other.natives.iter().any(|d| d.spec.name == name) {
                    problems.push(format!(
                        "{name}: a helper ({}) and a native ({})",
                        family.name, other.name
                    ));
                }
                if other.fn_maps.iter().any(|d| d.id == name) {
                    problems.push(format!(
                        "{name}: a helper ({}) and a function map ({})",
                        family.name, other.name
                    ));
                }
            }
            if let Some(what) = answered(name) {
                problems.push(format!("{name}: a helper ({}) and {what}", family.name));
            }
            if lean_char_predicate(name).is_some() {
                problems.push(format!(
                    "{name}: a helper ({}) and a predicate of Lean's Char \
                     (registry::CHAR_PREDICATES)",
                    family.name
                ));
            }
            if helper.lean.is_empty() {
                problems.push(format!("{name}: a helper without its Lean source"));
            }
        }
    }
    problems
}

/// The names declared more than once across `families` (natives and function maps each), in
/// order of their second declaration. The registry is closed only when this is empty for
/// [`FAMILIES`] (the unit test `registry_is_closed`).
pub fn duplicate_names(families: &[&Family]) -> Vec<&'static str> {
    let mut seen = std::collections::BTreeSet::new();
    let mut seen_maps = std::collections::BTreeSet::new();
    let mut twice = Vec::new();
    for family in families {
        for def in family.natives {
            if !seen.insert(def.spec.name) {
                twice.push(def.spec.name);
            }
        }
        for map in family.fn_maps {
            if !seen_maps.insert(map.id) {
                twice.push(map.id);
            }
        }
    }
    twice
}

fn index() -> &'static HashMap<&'static str, &'static NativeDef> {
    static INDEX: OnceLock<HashMap<&'static str, &'static NativeDef>> = OnceLock::new();
    INDEX.get_or_init(|| natives().map(|(_, d)| (d.spec.name, d)).collect())
}

fn fn_map_index() -> &'static HashMap<&'static str, &'static FnMapDef> {
    static INDEX: OnceLock<HashMap<&'static str, &'static FnMapDef>> = OnceLock::new();
    INDEX.get_or_init(|| fn_maps().map(|d| (d.id, d)).collect())
}

/// The registry's native `name` (`Name.toString` form).
pub fn native_def(name: &str) -> Option<&'static NativeDef> {
    index().get(name).copied()
}

/// The family of the registry's native `name`.
pub fn family_of(name: &str) -> Option<&'static str> {
    natives().find(|(_, d)| d.spec.name == name).map(|(f, _)| f)
}

/// The registry's function map `id`.
pub fn fn_map_def(id: &str) -> Option<&'static FnMapDef> {
    fn_map_index().get(id).copied()
}

/// The information of the registry's native `name` applied to `args` (already checked against
/// its specification by the caller).
pub fn info(name: &Name, args: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    let def = native_def(&name.to_string())
        .ok_or_else(|| CompileError::UnknownNative(name.to_string()))?;
    (def.info)(args)
}

/// The function of the registry's native `name` applied to `args`: the builder of a `Ported` or
/// `Partial` native, the named gap of a `NotPorted` one.
pub fn function(name: &Name, args: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    let def = native_def(&name.to_string())
        .ok_or_else(|| CompileError::UnknownNative(name.to_string()))?;
    match def.func {
        NativeFunc::Ported(builder) | NativeFunc::Partial { builder, .. } => builder(args),
        NativeFunc::NotPorted => Ok(not_implemented_fn(name.clone())),
    }
}

/// Whether the registry's native `name` is `Ported`; `None`: not a registry native.
pub fn ported(name: &str) -> Option<bool> {
    native_def(name).map(|d| matches!(d.func, NativeFunc::Ported(_)))
}

/// The registry's natives that are `NotPorted`.
pub fn not_ported_names() -> impl Iterator<Item = &'static str> {
    natives()
        .filter(|(_, d)| matches!(d.func, NativeFunc::NotPorted))
        .map(|(_, d)| d.spec.name)
}

/// The character predicates of the registry (W10 step S0e; gate G-REG for a declared
/// predicate, with its planted faults).
#[cfg(test)]
mod predicate_tests {
    use super::*;
    use crate::grammar::native_function;

    const HTML_TAG_CHAR: &str =
        "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar";

    fn is_own_char(c: char) -> bool {
        c == 'x'
    }

    fn own(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
        predicate(a, is_own_char)
    }

    const fn declared(name: &'static str, lean: &'static str) -> HelperDef {
        HelperDef {
            name,
            lean,
            build: own,
        }
    }

    /// What else answers for a name here: the function values of the grammar data (the whole
    /// list of `registry_helpers_are_closed` is in `src/engine/tests.rs`).
    fn answered(name: &str) -> Option<&'static str> {
        native_function(name).map(|_| "a native function value of the grammar")
    }

    /// Gate G-REG for a declared predicate. Expected, written before the first run: a
    /// predicate with a name of its own is closed; declared twice, named like a predicate of
    /// Lean's `Char`, named like a function value of the grammar data (`Char.isAlpha` is both)
    /// and without its Lean source are each reported as exactly that problem.
    #[test]
    fn a_declared_predicate_is_closed_like_a_helper() {
        static OWN: Family = Family {
            name: "test",
            natives: &[],
            fn_maps: &[],
            helpers: &[declared("Test.Family.isOwnChar", "Test.lean:1")],
        };
        static TWICE: Family = Family {
            name: "test",
            natives: &[],
            fn_maps: &[],
            helpers: &[
                declared("Test.Family.isOwnChar", "Test.lean:1"),
                declared("Test.Family.isOwnChar", "Test.lean:2"),
            ],
        };
        static CLASHES: Family = Family {
            name: "test",
            natives: &[],
            fn_maps: &[],
            helpers: &[
                declared("Char.isDigit", "Test.lean:1"),
                declared("Char.isAlpha", "Test.lean:2"),
                declared(HTML_TAG_CHAR, "Test.lean:3"),
                declared("Test.Family.noSource", ""),
            ],
        };
        assert_eq!(helper_problems(&[&OWN], &answered), Vec::<String>::new());
        assert_eq!(
            helper_problems(&[&TWICE], &answered),
            ["Test.Family.isOwnChar: a helper declared twice"]
        );
        let char_rule = "a predicate of Lean's Char (registry::CHAR_PREDICATES)";
        assert_eq!(
            helper_problems(&[&CLASHES], &answered),
            [
                format!("Char.isDigit: a helper (test) and {char_rule}"),
                "Char.isAlpha: a helper (test) and a native function value of the grammar"
                    .to_owned(),
                format!("Char.isAlpha: a helper (test) and {char_rule}"),
                format!(
                    "{HTML_TAG_CHAR}: a helper (test) and a native function value of the grammar"
                ),
                "Test.Family.noSource: a helper without its Lean source".to_owned(),
            ]
        );
        // The registry's own families are closed under the new rule too.
        assert!(helpers().all(|(_, d)| lean_char_predicate(d.name).is_none()));
        // The lookup finds the declaration like any helper.
        assert!(helper_among(&[&OWN], "Test.Family.isOwnChar").is_some());
        assert!(helper_def("Test.Family.isOwnChar").is_none());
    }

    /// Expected, written before the first run: the one reading answers for the three
    /// predicates of Lean's `Char`, for a function value of the grammar data and for a
    /// declared predicate, also through [`FnArgs::char_pred`]; a declared predicate applied to
    /// an argument is an arity error; a `Syntax → Bool` function value, an unknown id and a
    /// value that is no function are errors that name the value.
    #[test]
    fn the_predicate_of_a_value() {
        let native = |id: &str| Value::<Parser>::NativeFn(Arc::from(id));
        let holds = |v: &Value<Parser>, c: char| -> bool {
            match char_predicate(v) {
                Ok(f) => f(c),
                Err(e) => panic!("{v:?}: {e}"),
            }
        };
        for (name, yes, no) in [
            ("Char.isDigit", "0459", "a /:٣"),
            ("Char.isAlpha", "azAZ", "0 _é[`{@"),
            ("Char.isWhitespace", " \t\r\n", "a\u{c}\u{b}\u{a0}\u{2003}"),
        ] {
            for c in yes.chars() {
                assert!(holds(&native(name), c), "{name} {c:?}");
            }
            for c in no.chars() {
                assert!(!holds(&native(name), c), "{name} {c:?}");
            }
        }
        assert_eq!(CHAR_PREDICATES.len(), 3);
        // A function value of the grammar data.
        assert!(holds(&native(HTML_TAG_CHAR), 'a'));
        assert!(!holds(&native(HTML_TAG_CHAR), '/'));
        // A declared predicate.
        let name = Name::dotted("Test.Family.isOwnChar");
        let value = match own(&FnArgs::new(&name, &[])) {
            Ok(v) => v,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(
            value.as_char_pred().map(|(n, _)| n.to_owned()),
            Ok("Test.Family.isOwnChar".to_owned())
        );
        assert_eq!(value.kind_name(), "character predicate");
        assert_eq!(format!("{value:?}"), "CharPred(Test.Family.isOwnChar)");
        assert!(holds(&value, 'x') && !holds(&value, 'y'));
        assert_eq!(
            own(&FnArgs::new(&name, &[Value::Nat(1)])).err(),
            Some(CompileError::Arity {
                name: name.clone(),
                expected: 0,
                found: 1
            })
        );
        // Through the arguments of a helper.
        let helper = Name::dotted("Test.Family.takes");
        let values = [
            native("Char.isDigit"),
            value.clone(),
            native(HTML_TAG_CHAR),
            Value::Str(Arc::from("abc")),
            native("Lean.Parser.Term.isIdent"),
            native("No.such.predicate"),
        ];
        let args = FnArgs::new(&helper, &values);
        for (i, c, want) in [(0, '7', true), (1, 'x', true), (2, '>', false)] {
            match args.char_pred(i) {
                Ok(f) => assert_eq!(f(c), want, "argument {i}"),
                Err(e) => panic!("argument {i}: {e}"),
            }
        }
        for (i, named) in [
            (3, "Str(\"abc\") as Char → Bool: not a function value"),
            (4, "NativeFn(Lean.Parser.Term.isIdent) as Char → Bool"),
            (5, "NativeFn(No.such.predicate) as Char → Bool"),
        ] {
            match args.char_pred(i) {
                Err(CompileError::UnknownNative(e)) => assert!(e.starts_with(named), "{e}"),
                Err(other) => panic!("argument {i}: {other}"),
                Ok(_) => panic!("argument {i} read as a predicate"),
            }
        }
        assert!(matches!(
            args.char_pred(6),
            Err(CompileError::Arity { expected: 7, .. })
        ));
    }

    /// The code lines of `text` that write the predicate value form.
    fn char_pred_uses(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|line| {
                let code = line.trim_start();
                !code.starts_with("//") && code.contains("CharPred(")
            })
            .collect()
    }

    fn char_pred_users(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                .path();
            if path.is_dir() {
                char_pred_users(root, &path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                if !char_pred_uses(&text).is_empty() {
                    let relative = path.strip_prefix(root).unwrap_or(&path);
                    out.push(
                        relative
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                }
            }
        }
    }

    /// Gate G-REG: **a declared predicate is never reached by the grammar compiler or the
    /// engine**. The engine's reading of a `Char → Bool` value refuses the value form, the
    /// accessor of function-valued arguments (what a native of the grammar reads) refuses it,
    /// and no source file outside the family modules writes the form besides its definition
    /// (`grammar/compile.rs`) and this registry. Planted faults of the scan: a line of code
    /// that matches the form is seen; a comment and the type `CharPredicate` are not.
    #[test]
    fn neither_the_compiler_nor_the_engine_takes_a_declared_predicate() {
        let name = Name::dotted("Test.Family.isOwnChar");
        let value = match own(&FnArgs::new(&name, &[])) {
            Ok(v) => v,
            Err(e) => panic!("{e}"),
        };
        assert!(crate::engine::functions::char_predicate(&value).is_err());
        let values = [value];
        assert_eq!(
            FnArgs::new(&name, &values).function(0).err(),
            Some(CompileError::TypeMismatch {
                expected: "function",
                found: "character predicate"
            })
        );
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut users = Vec::new();
        char_pred_users(&src, &src, &mut users);
        users.sort();
        let family_dirs: Vec<String> = FAMILIES
            .iter()
            .map(|f| format!("native/{}/", f.name))
            .collect();
        users.retain(|u| !family_dirs.iter().any(|d| u.starts_with(d.as_str())));
        assert_eq!(
            users,
            ["grammar/compile.rs", "native/registry.rs"],
            "source files outside the family modules that write the predicate value form"
        );
        assert_eq!(
            char_pred_uses(
                "    Value::CharPred(name, f) => run(f),\n    // Value::CharPred(name, f)\n    \
                 let p: CharPredicate = q;\n"
            ),
            ["    Value::CharPred(name, f) => run(f),"]
        );
    }
}
