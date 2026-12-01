//! **The information of every native constant, written once.**
//!
//! A native constant is a parser-typed constant whose definition is not a tree of the dump:
//! the primitives (`primitives.tsv`, the `prim` nodes) and the hand-written parsers (`opaque.tsv`,
//! the `opaque` nodes and the `def` records of form `opaque`). For each of them this module has
//!
//! * a [`NativeSpec`]: its parameters in Lean order (proof parameters omitted, as in the dump),
//!   and their kinds;
//! * its **information** ([`native_info`]): first tokens, collected tokens and kinds, ported from
//!   the `info` field of the Lean definition (`Lean/Parser/Basic.lean`, `Types.lean`,
//!   `Extension.lean`, `Term.lean`, `Command.lean`, `StrInterpolation.lean`,
//!   `DocString/Parser.lean`, `Data/Html/Syntax.lean`; Mathlib and ProofWidgets for the
//!   package-side ones).
//!
//! # How the engine reuses it
//!
//! The engine's algebra (`Parser = Parser { info, func }`) must not write the information of a
//! primitive again (review-arch F3). It implements [`crate::grammar::ParserAlgebra`] like this:
//!
//! ```text
//! native_arity(name)       = grammar::native_spec(name).map(NativeSpec::arity)
//! apply_native(name, args) = Parser { info: grammar::native_info(name, args)?,   // this module
//!                                     func: <its own function for the same name>(args)? }
//! has_native_fn(id)        = grammar::native_function(id).is_some() && <it has the function>
//! ```
//!
//! [`native_info`] is generic over the parser type through [`HasInfo`], which is implemented for
//! [`ParserInfo`] and for [`crate::parser::Parser`], so the engine passes its own arguments
//! unchanged. The information algebra of this crate ([`crate::grammar::InfoAlgebra`]) is the
//! same table with no function.
//!
//! The ids of the function-valued `native` leaves of dump v2 are in [`NATIVE_FUNCTIONS`].

use super::combinators::{self as comb, default_info};
use super::compile::{CompileError, Value};
use crate::name::Name;
use crate::parser::{FirstTokens, ParserInfo};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Access to the information of a parser value, for [`native_info`].
pub trait HasInfo {
    /// The static information.
    fn parser_info(&self) -> &ParserInfo;
}

impl HasInfo for ParserInfo {
    fn parser_info(&self) -> &ParserInfo {
        self
    }
}

impl HasInfo for crate::parser::Parser {
    fn parser_info(&self) -> &ParserInfo {
        &self.info
    }
}

/// Where a native constant comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeOrigin {
    /// A primitive of `primitives.tsv` (the `prim` nodes).
    Primitive,
    /// A hand-written parser of `opaque.tsv` (the `opaque` nodes, `def` records of form
    /// `opaque`).
    Opaque,
}

/// The kind of value a parameter takes (the [`Value`] variant it must be).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    /// `Parser` ([`Value::Parser`]).
    Parser,
    /// `String`, `Token` ([`Value::Str`]).
    Str,
    /// `Nat` ([`Value::Nat`]).
    Nat,
    /// `Int` ([`Value::Int`]).
    Int,
    /// `Bool` ([`Value::Bool`]).
    Bool,
    /// `Char` ([`Value::Char`]).
    Char,
    /// `Name`, `SyntaxNodeKind` ([`Value::Name`]).
    Name,
    /// `List String`, `Array Token` ([`Value::Strs`]).
    Strs,
    /// `Mathlib.Tactic.Superscript.Mapping` ([`Value::Mapping`]).
    Mapping,
    /// A function (`Syntax → Bool`, `Char → Bool`, `ParserFn → ParserFn`, …): a
    /// [`Value::NativeFn`] or a [`Value::Fn`].
    Function,
}

impl ParamKind {
    fn accepts<P>(self, value: &Value<P>) -> bool {
        matches!(
            (self, value),
            (ParamKind::Parser, Value::Parser(_))
                | (ParamKind::Str, Value::Str(_))
                | (ParamKind::Nat, Value::Nat(_))
                | (ParamKind::Int, Value::Int(_))
                | (ParamKind::Bool, Value::Bool(_))
                | (ParamKind::Char, Value::Char(_))
                | (ParamKind::Name, Value::Name(_))
                | (ParamKind::Strs, Value::Strs(_))
                | (ParamKind::Mapping, Value::Mapping(_))
                | (ParamKind::Function, Value::NativeFn(_) | Value::Fn(_))
        )
    }

    fn name(self) -> &'static str {
        match self {
            ParamKind::Parser => "parser",
            ParamKind::Str => "string",
            ParamKind::Nat => "natural number",
            ParamKind::Int => "integer",
            ParamKind::Bool => "Boolean",
            ParamKind::Char => "character",
            ParamKind::Name => "name",
            ParamKind::Strs => "list of strings",
            ParamKind::Mapping => "character mapping",
            ParamKind::Function => "function",
        }
    }
}

/// One parameter of a native constant.
///
/// Default values of Lean's signature are not part of it: every call in the dump is elaborated
/// with all its arguments, and alias values ([`crate::grammar::AliasRecord::value`]) carry
/// theirs, so the information of a native is never computed from a default typed in here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeParam {
    /// The Lean name of the parameter.
    pub name: &'static str,
    /// Its kind.
    pub kind: ParamKind,
}

/// A native constant: name, origin and parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeSpec {
    /// The constant, in `Name.toString` form.
    pub name: &'static str,
    /// Primitive or hand-written parser.
    pub origin: NativeOrigin,
    /// The parameters in Lean order, proofs omitted.
    pub params: &'static [NativeParam],
}

impl NativeSpec {
    /// The number of parameters (proofs not counted).
    pub fn arity(&self) -> usize {
        self.params.len()
    }
}

const fn param(name: &'static str, kind: ParamKind) -> NativeParam {
    NativeParam { name, kind }
}

use NativeOrigin::{Opaque, Primitive};
use ParamKind as K;

const P: NativeParam = param("p", K::Parser);
const Q: NativeParam = param("q", K::Parser);
const NO_PARAMS: &[NativeParam] = &[];
const ONE_PARSER: &[NativeParam] = &[P];
const TWO_PARSERS: &[NativeParam] = &[P, Q];

const fn prim(name: &'static str, params: &'static [NativeParam]) -> NativeSpec {
    NativeSpec {
        name,
        origin: Primitive,
        params,
    }
}

const fn opaque(name: &'static str, params: &'static [NativeParam]) -> NativeSpec {
    NativeSpec {
        name,
        origin: Opaque,
        params,
    }
}

/// The error-message parameter of a position check.
const MSG: &[NativeParam] = &[param("errorMsg", K::Str)];

/// Every native constant with an information function: 78 of the 81 primitives of
/// `primitives.tsv` (see [`OMITTED_PRIMITIVES`] for the other three) and the 13 hand-written
/// parsers of `opaque.tsv`.
pub static NATIVES: &[NativeSpec] = &[
    // Sequence, choice, repetition.
    prim("Lean.Parser.andthen", TWO_PARSERS),
    prim("Lean.Parser.orelse", TWO_PARSERS),
    prim("Lean.Parser.atomic", ONE_PARSER),
    prim("Lean.Parser.lookahead", ONE_PARSER),
    prim("Lean.Parser.notFollowedBy", &[P, param("msg", K::Str)]),
    prim("Lean.Parser.pushNone", NO_PARAMS),
    prim("Lean.Parser.skip", NO_PARAMS),
    prim("Lean.Parser.manyNoAntiquot", ONE_PARSER),
    prim("Lean.Parser.many1NoAntiquot", ONE_PARSER),
    prim("Lean.Parser.optionalNoAntiquot", ONE_PARSER),
    prim(
        "Lean.Parser.sepByNoAntiquot",
        &[
            P,
            param("sep", K::Parser),
            param("allowTrailingSep", K::Bool),
        ],
    ),
    prim(
        "Lean.Parser.sepBy1NoAntiquot",
        &[
            P,
            param("sep", K::Parser),
            param("allowTrailingSep", K::Bool),
        ],
    ),
    prim(
        "Lean.Parser.recover'",
        &[param("parser", K::Parser), param("handler", K::Function)],
    ),
    prim(
        "Lean.Parser.errorAtSavedPos",
        &[param("msg", K::Str), param("delta", K::Bool)],
    ),
    prim("Lean.Parser.error", &[param("msg", K::Str)]),
    prim("Lean.Parser.eoi", NO_PARAMS),
    prim(
        "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil",
        &[param("pred", K::Function)],
    ),
    // Node construction.
    prim("Lean.Parser.node", &[param("n", K::Name), P]),
    prim("Lean.Parser.trailingNodeAux", &[param("n", K::Name), P]),
    prim("Lean.Parser.withResultOf", &[P, param("f", K::Function)]),
    // Categories and precedence.
    prim(
        "Lean.Parser.categoryParser",
        &[param("catName", K::Name), param("prec", K::Nat)],
    ),
    prim("Lean.Parser.checkPrec", &[param("prec", K::Nat)]),
    prim("Lean.Parser.checkLhsPrec", &[param("prec", K::Nat)]),
    prim("Lean.Parser.setLhsPrec", &[param("prec", K::Nat)]),
    prim(
        "Lean.Parser.checkStackTop",
        &[param("p", K::Function), param("msg", K::Str)],
    ),
    prim("Lean.Parser.checkNoImmediateColon", NO_PARAMS),
    prim(
        "Lean.Parser.parserOfStack",
        &[param("offset", K::Nat), param("prec", K::Nat)],
    ),
    // Position and whitespace.
    prim("Lean.Parser.withPosition", ONE_PARSER),
    prim("Lean.Parser.withPositionAfterLinebreak", ONE_PARSER),
    prim("Lean.Parser.withoutPosition", ONE_PARSER),
    prim("Lean.Parser.checkColGt", MSG),
    prim("Lean.Parser.checkColGe", MSG),
    prim("Lean.Parser.checkColEq", MSG),
    prim("Lean.Parser.checkLineEq", MSG),
    prim("Lean.Parser.checkWsBefore", MSG),
    prim("Lean.Parser.checkNoWsBefore", MSG),
    prim("Lean.Parser.checkLinebreakBefore", MSG),
    // Context.
    prim("Lean.Parser.withForbidden", &[param("tk", K::Str), P]),
    prim("Lean.Parser.withForbiddens", &[param("tks", K::Strs), P]),
    prim("Lean.Parser.withoutForbidden", ONE_PARSER),
    prim("Lean.Parser.suppressInsideQuot", ONE_PARSER),
    prim(
        "_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth",
        &[param("i", K::Int), P],
    ),
    prim("Lean.Parser.withOpen", ONE_PARSER),
    prim("Lean.Parser.withOpenDecl", ONE_PARSER),
    prim("Lean.Parser.withSetOption", ONE_PARSER),
    prim("Lean.Parser.withSetOptionValue", ONE_PARSER),
    prim(
        "Lean.Parser.adaptCacheableContext",
        &[param("f", K::Function), P],
    ),
    prim(
        "Lean.Parser.evalInsideQuot",
        &[param("declName", K::Name), P],
    ),
    // Antiquotations.
    prim(
        "Lean.Parser.withAntiquot",
        &[param("antiquotP", K::Parser), P],
    ),
    prim(
        "Lean.Parser.withAntiquotAcceptLhs",
        &[param("antiquotP", K::Parser), P],
    ),
    prim(
        "Lean.Parser.withAntiquotSuffixSplice",
        &[param("kind", K::Name), P, param("suffix", K::Parser)],
    ),
    prim("Lean.Parser.tokenWithAntiquot", ONE_PARSER),
    // Cache, information, error messages.
    prim("Lean.Parser.withCache", &[param("parserName", K::Name), P]),
    prim("Lean.Parser.withResetCache", ONE_PARSER),
    prim("Lean.Parser.setExpected", &[param("expected", K::Strs), P]),
    prim("Lean.Parser.withoutInfo", ONE_PARSER),
    prim("Lean.Parser.dbgTraceState", &[param("label", K::Str), P]),
    prim("Lean.Parser.withFn", &[param("f", K::Function), P]),
    prim("Lean.Parser.instInhabitedParser.default", NO_PARAMS),
    // Tokens.
    prim("Lean.Parser.symbolNoAntiquot", &[param("sym", K::Str)]),
    prim(
        "Lean.Parser.nonReservedSymbolNoAntiquot",
        &[param("sym", K::Str), param("includeIdent", K::Bool)],
    ),
    prim(
        "Lean.Parser.unicodeSymbolNoAntiquot",
        &[
            param("sym", K::Str),
            param("asciiSym", K::Str),
            param("preserveForPP", K::Bool),
        ],
    ),
    prim("Lean.Parser.identNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.rawIdentNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.identEq", &[param("id", K::Name)]),
    prim("Lean.Parser.numLitNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.strLitNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.charLitNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.nameLitNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.scientificLitNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.hexnumNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.fieldIdx", NO_PARAMS),
    prim("Lean.Parser.hygieneInfoNoAntiquot", NO_PARAMS),
    prim("Lean.Parser.interpolatedStrNoAntiquot", ONE_PARSER),
    prim(
        "Lean.Parser.rawCh",
        &[param("c", K::Char), param("trailingWs", K::Bool)],
    ),
    prim("Lean.Parser.Command.commentBody", NO_PARAMS),
    prim("Lean.Parser.Command.versoCommentBody", NO_PARAMS),
    prim(
        "Lean.Parser.Command.docCommentOpen",
        &[param("sym", K::Str)],
    ),
    // Hand-written parsers of the toolchain.
    opaque("Lean.Doc.Parser.ifVerso", TWO_PARSERS),
    opaque("Lean.Doc.Parser.ifVersoModuleDocs", TWO_PARSERS),
    opaque("Lean.Doc.Parser.withoutVersoSyntax", ONE_PARSER),
    opaque("Lean.Html.Syntax.content", NO_PARAMS),
    opaque(
        "Lean.Html.Syntax.rawSymbol",
        &[
            param("sym", K::Str),
            param("trailingWs", K::Bool),
            param("expected", K::Strs),
        ],
    ),
    // Hand-written parsers of the packages.
    opaque("ProofWidgets.Jsx.jsxText", NO_PARAMS),
    opaque("Mathlib.CrossRef.stacksTagNoAntiquot", NO_PARAMS),
    opaque("Mathlib.CrossRef.wikidataIdNoAntiquot", NO_PARAMS),
    opaque("Mathlib.CrossRef.lmfdbIdNoAntiquot", NO_PARAMS),
    opaque("Mathlib.CrossRef.pibaseIdNoAntiquot", NO_PARAMS),
    opaque("Mathlib.CrossRef.dlmfIdNoAntiquot", NO_PARAMS),
    opaque("Mathlib.CrossRef.oeisIdNoAntiquot", NO_PARAMS),
    opaque(
        "Mathlib.Tactic.Superscript.scriptParser",
        &[
            param("m", K::Mapping),
            param("antiquotName", K::Str),
            param("errorMsg", K::Str),
            P,
            param("many", K::Bool),
            param("kind", K::Name),
        ],
    ),
];

/// The primitives of `primitives.tsv` that have no entry in [`NATIVES`], with the reason. They
/// do not occur in any tree of the pinned dumps (format 2: 0 uses in core, Mathlib and every
/// per-file dump, `uses_*` of `primitives.tsv`). A tree that uses one fails to compile with
/// [`CompileError::OmittedPrimitive`], which names it.
pub const OMITTED_PRIMITIVES: &[(&str, &str)] = &[
    (
        "Lean.Parser.Parser.mk",
        "takes a ParserInfo as data, which no tree can express",
    ),
    (
        "Lean.Parser.Parser.mk._flat_ctor",
        "takes a ParserInfo as data, which no tree can express",
    ),
    (
        "_private.Lean.Parser.Extension.0.Lean.Parser.mkLazyImportedParser",
        "the lazy parser of an imported registration: built by the environment, not by a tree",
    ),
];

/// A function-valued `native` leaf of dump v2 (`Syntax → Bool`, `Char → Bool`,
/// `Syntax → Syntax`): its id, its Lean type and the Lean text of the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeFunction {
    /// The id of the leaf (the constant name, or `<definition>#<k>`).
    pub id: &'static str,
    /// The Lean type.
    pub ty: &'static str,
    /// The Lean value, for the person who writes the function.
    pub source: &'static str,
}

/// The function values of the toolchain grammar. The engine provides a function for each id;
/// the information of a parser never depends on them (they are arguments of `checkStackTop`,
/// `withResultOf` and `skipUntil`, whose information does not read them).
pub static NATIVE_FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        id: "Lean.Parser.Term.isIdent",
        ty: "Lean.Syntax → Bool",
        source: "Lean.Parser.Term.isIdent",
    },
    NativeFunction {
        id: "Lean.Parser.Term.isIdentOrDotIdentOrProj",
        ty: "Lean.Syntax → Bool",
        source: "Lean.Parser.Term.isIdentOrDotIdentOrProj",
    },
    NativeFunction {
        id: "Lean.Parser.many1Unbox#0",
        ty: "Lean.Syntax → Lean.Syntax",
        source: "fun stx => if (stx.getNumArgs == 1) = true then stx.getArg 0 else stx",
    },
    NativeFunction {
        id: "Lean.Parser.Command.declId#0",
        ty: "Char → Bool",
        source: "fun c => c.isWhitespace || decide (c ∈ [',', '}'])",
    },
    NativeFunction {
        id: "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWsOrDelim#0",
        ty: "Char → Bool",
        source: "fun c => c.isWhitespace || c == '(' || c == ')' || c == ':' || c == '{' || c == '}' || c == '|'",
    },
];

/// The function value of a `native` leaf, by id.
pub fn native_function(id: &str) -> Option<&'static NativeFunction> {
    NATIVE_FUNCTIONS.iter().find(|f| f.id == id)
}

fn index() -> &'static HashMap<String, &'static NativeSpec> {
    static INDEX: OnceLock<HashMap<String, &'static NativeSpec>> = OnceLock::new();
    INDEX.get_or_init(|| NATIVES.iter().map(|s| (s.name.to_owned(), s)).collect())
}

/// The native constant `name`.
pub fn native_spec(name: &Name) -> Option<&'static NativeSpec> {
    index().get(&name.to_string()).copied()
}

/// Typed access to the arguments of a native constant.
struct Args<'a, P> {
    name: &'a Name,
    spec: &'static NativeSpec,
    values: &'a [Value<P>],
}

impl<P: HasInfo> Args<'_, P> {
    fn mismatch(&self, i: usize, found: &Value<P>) -> CompileError {
        CompileError::In {
            name: self.name.clone(),
            error: Box::new(CompileError::TypeMismatch {
                expected: self.spec.params[i].kind.name(),
                found: found.kind_name(),
            }),
        }
    }

    fn check(&self) -> Result<(), CompileError> {
        if self.values.len() != self.spec.arity() {
            return Err(CompileError::Arity {
                name: self.name.clone(),
                expected: self.spec.arity(),
                found: self.values.len(),
            });
        }
        for (i, (param, value)) in self.spec.params.iter().zip(self.values).enumerate() {
            if !param.kind.accepts(value) {
                return Err(self.mismatch(i, value));
            }
        }
        Ok(())
    }

    fn p(&self, i: usize) -> Result<&ParserInfo, CompileError> {
        match &self.values[i] {
            Value::Parser(p) => Ok(p.parser_info()),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn s(&self, i: usize) -> Result<&str, CompileError> {
        match &self.values[i] {
            Value::Str(s) => Ok(s),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn b(&self, i: usize) -> Result<bool, CompileError> {
        match &self.values[i] {
            Value::Bool(b) => Ok(*b),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn n(&self, i: usize) -> Result<&Name, CompileError> {
        match &self.values[i] {
            Value::Name(n) => Ok(n),
            other => Err(self.mismatch(i, other)),
        }
    }
}

/// **The information of the native constant `name` applied to `args`** (all of its
/// parameters, proofs omitted; partial application is the compiler's business).
///
/// The arguments are checked against the [`NativeSpec`] (number and kinds) before the
/// information is computed, so that a grammar that applies a native wrongly fails when it is
/// compiled. `P` is the parser type of the caller's algebra.
pub fn native_info<P: HasInfo>(name: &Name, args: &[Value<P>]) -> Result<ParserInfo, CompileError> {
    let spec = native_spec(name).ok_or_else(|| CompileError::UnknownNative(name.to_string()))?;
    let a = Args {
        name,
        spec,
        values: args,
    };
    a.check()?;
    let info = match spec.name {
        // `andthenInfo`, `orelseInfo`.
        "Lean.Parser.andthen" => ParserInfo::andthen(a.p(0)?, a.p(1)?),
        "Lean.Parser.orelse" => ParserInfo::orelse(a.p(0)?, a.p(1)?),
        // `withFn f p` and `adaptCacheableContext f p` (= `withFn`) keep `p.info`; so do the
        // other wrappers that are written with them.
        "Lean.Parser.atomic"
        | "Lean.Parser.lookahead"
        | "Lean.Parser.many1NoAntiquot"
        | "Lean.Parser.withPosition"
        | "Lean.Parser.withPositionAfterLinebreak"
        | "Lean.Parser.withoutPosition"
        | "Lean.Parser.withoutForbidden"
        | "Lean.Parser.suppressInsideQuot"
        | "Lean.Parser.withOpen"
        | "Lean.Parser.withOpenDecl"
        | "Lean.Parser.withSetOption"
        | "Lean.Parser.withSetOptionValue"
        | "Lean.Parser.tokenWithAntiquot"
        | "Lean.Parser.withResetCache"
        | "Lean.Doc.Parser.withoutVersoSyntax" => a.p(0)?.clone(),
        "Lean.Parser.withForbidden"
        | "Lean.Parser.withForbiddens"
        | "_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth"
        | "Lean.Parser.adaptCacheableContext"
        | "Lean.Parser.evalInsideQuot"
        | "Lean.Parser.withCache"
        | "Lean.Parser.setExpected"
        | "Lean.Parser.dbgTraceState"
        | "Lean.Parser.withFn" => a.p(1)?.clone(),
        // `recover' parser handler`: `info := parser.info`.
        "Lean.Parser.recover'" => a.p(0)?.clone(),
        // `{ fn := … }`: the default information.
        "Lean.Parser.notFollowedBy"
        | "Lean.Parser.errorAtSavedPos"
        | "Lean.Parser.pushNone"
        | "Lean.Parser.eoi"
        | "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil"
        | "Lean.Parser.categoryParser"
        | "Lean.Parser.checkNoImmediateColon"
        | "Lean.Parser.parserOfStack"
        | "Lean.Parser.checkColGt"
        | "Lean.Parser.checkColEq"
        | "Lean.Parser.checkLineEq"
        | "Lean.Parser.rawIdentNoAntiquot"
        | "Lean.Parser.rawCh"
        | "Lean.Parser.instInhabitedParser.default"
        | "Lean.Html.Syntax.rawSymbol" => default_info(),
        // `withoutInfo p = { fn := p.fn }`.
        "Lean.Parser.withoutInfo" => default_info(),
        // `epsilonInfo`.
        "Lean.Parser.skip"
        | "Lean.Parser.error"
        | "Lean.Parser.checkPrec"
        | "Lean.Parser.checkLhsPrec"
        | "Lean.Parser.setLhsPrec"
        | "Lean.Parser.checkStackTop"
        | "Lean.Parser.checkColGe"
        | "Lean.Parser.checkWsBefore"
        | "Lean.Parser.checkNoWsBefore"
        | "Lean.Parser.checkLinebreakBefore" => ParserInfo::epsilon(),
        // `noFirstTokenInfo`, `withResultOfInfo` (the same function), `optionalInfo`.
        "Lean.Parser.manyNoAntiquot" => ParserInfo::no_first_token(a.p(0)?),
        "Lean.Parser.withResultOf" => ParserInfo::no_first_token(a.p(0)?),
        "Lean.Parser.optionalNoAntiquot" => ParserInfo::optional(a.p(0)?),
        // `sepByInfo p sep`, `sepBy1Info p sep`.
        "Lean.Parser.sepByNoAntiquot" => ParserInfo::sep_by(a.p(0)?, a.p(1)?),
        "Lean.Parser.sepBy1NoAntiquot" => ParserInfo::sep_by1(a.p(0)?, a.p(1)?),
        // `nodeInfo n p`.
        "Lean.Parser.node" | "Lean.Parser.trailingNodeAux" => {
            ParserInfo::node(a.n(0)?.clone(), a.p(1)?)
        }
        // `orelseInfo antiquotP.info p.info`.
        "Lean.Parser.withAntiquot" | "Lean.Parser.withAntiquotAcceptLhs" => {
            ParserInfo::orelse(a.p(0)?, a.p(1)?)
        }
        // `andthenInfo p.info suffix.info`.
        "Lean.Parser.withAntiquotSuffixSplice" => ParserInfo::andthen(a.p(1)?, a.p(2)?),
        // Tokens: the symbol is trimmed with `trimAscii` first.
        "Lean.Parser.symbolNoAntiquot" => comb::symbol_no_antiquot(a.s(0)?),
        "Lean.Parser.nonReservedSymbolNoAntiquot" => comb::non_reserved_symbol(a.s(0)?, a.b(1)?),
        "Lean.Parser.unicodeSymbolNoAntiquot" => comb::unicode_symbol(a.s(0)?, a.s(1)?),
        // `docCommentOpen sym`: `symbolInfo sym`, not trimmed.
        "Lean.Parser.Command.docCommentOpen" => ParserInfo::symbol(a.s(0)?),
        // `mkAtomicInfo k`.
        "Lean.Parser.identNoAntiquot" | "Lean.Parser.identEq" => ParserInfo::atomic("ident"),
        "Lean.Parser.numLitNoAntiquot" => ParserInfo::atomic("num"),
        "Lean.Parser.strLitNoAntiquot" => ParserInfo::atomic("str"),
        "Lean.Parser.charLitNoAntiquot" => ParserInfo::atomic("char"),
        "Lean.Parser.nameLitNoAntiquot" => ParserInfo::atomic("name"),
        "Lean.Parser.scientificLitNoAntiquot" => ParserInfo::atomic("scientific"),
        "Lean.Parser.hexnumNoAntiquot" => ParserInfo::atomic("hexnum"),
        "Lean.Parser.interpolatedStrNoAntiquot" => ParserInfo::atomic("interpolatedStr"),
        "Mathlib.CrossRef.stacksTagNoAntiquot" => ParserInfo::atomic("stacksTag"),
        "Mathlib.CrossRef.wikidataIdNoAntiquot" => ParserInfo::atomic("wikidataId"),
        "Mathlib.CrossRef.lmfdbIdNoAntiquot" => ParserInfo::atomic("lmfdbId"),
        "Mathlib.CrossRef.pibaseIdNoAntiquot" => ParserInfo::atomic("pibaseId"),
        "Mathlib.CrossRef.dlmfIdNoAntiquot" => ParserInfo::atomic("dlmfId"),
        "Mathlib.CrossRef.oeisIdNoAntiquot" => ParserInfo::atomic("oeisId"),
        // `fieldIdx = withAntiquot (mkAntiquot "fieldIdx" `fieldIdx) {mkAtomicInfo "fieldIdx"}`.
        "Lean.Parser.fieldIdx" => {
            comb::literal_with_antiquot("fieldIdx", &Name::mk_simple("fieldIdx"), "fieldIdx")
        }
        // `nodeInfo hygieneInfoKind epsilonInfo`.
        "Lean.Parser.hygieneInfoNoAntiquot" => {
            ParserInfo::node(Name::mk_simple("hygieneInfo"), &ParserInfo::epsilon())
        }
        // `node `Lean.Parser.Command.commentBody { fn := … }`.
        "Lean.Parser.Command.commentBody" => ParserInfo::node(
            Name::dotted("Lean.Parser.Command.commentBody"),
            &default_info(),
        ),
        // `node `Lean.Parser.Command.versoCommentBody { documentInfo with the kind
        // parseFailure added }`.
        "Lean.Parser.Command.versoCommentBody" => ParserInfo::node(
            Name::dotted("Lean.Parser.Command.versoCommentBody"),
            &comb::with_kinds(&default_info(), verso_document_kinds()),
        ),
        // `ifVerso`, `ifVersoModuleDocs`: `orelseInfo ifVerso.info ifNotVerso.info`.
        "Lean.Doc.Parser.ifVerso" | "Lean.Doc.Parser.ifVersoModuleDocs" => {
            ParserInfo::orelse(a.p(0)?, a.p(1)?)
        }
        "Lean.Html.Syntax.content" => html_content(),
        // `withAntiquot (mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText) { fn := … }`.
        "ProofWidgets.Jsx.jsxText" => ParserInfo::orelse(
            &comb::mk_antiquot(
                "jsxText",
                &Name::dotted("ProofWidgets.Jsx.jsxText"),
                true,
                false,
            ),
            &default_info(),
        ),
        "Mathlib.Tactic.Superscript.scriptParser" => script_parser(&a)?,
        other => return Err(CompileError::UnknownNative(other.to_owned())),
    };
    Ok(info)
}

/// `scriptParser m antiquotName errorMsg p many kind` (`Mathlib/Util/Superscript.lean`):
/// `node kind { firstTokens := .tokens tokens, collectTokens := (tokens ++ ·) }` with
/// `tokens = "$" :: (m.toNormal keys as strings, sorted)`.
fn script_parser<P: HasInfo>(a: &Args<'_, P>) -> Result<ParserInfo, CompileError> {
    let Value::Mapping(mapping) = &a.values[0] else {
        return Err(a.mismatch(0, &a.values[0]));
    };
    let mut keys: Vec<String> = mapping
        .to_normal
        .iter()
        .map(|[special, _]| special.to_string())
        .collect();
    keys.sort();
    let tokens: Vec<Arc<str>> = std::iter::once(Arc::from("$"))
        .chain(keys.iter().map(|k| Arc::from(k.as_str())))
        .collect();
    Ok(comb::node_with(
        a.n(5)?.clone(),
        FirstTokens::Tokens(tokens.clone()),
        tokens,
    ))
}

/// `Lean.Html.Syntax.content = contentWith contentItemFn` (`Lean/Data/Html/Syntax.lean`):
///
/// ```text
/// info := orelseInfo antiquotP.info <| nodeInfo contentKind <| noFirstTokenInfo <|
///   andthenInfo (elementWith skip).info <| andthenInfo interpMany.info <|
///   andthenInfo interp.info <| andthenInfo comment.info text.info
/// ```
fn html_content() -> ParserInfo {
    let html = |s: &str| Name::dotted(&format!("Lean.Html.Syntax.{s}"));
    // `rawSymbol`: `{ fn := … }`.
    let raw = default_info;
    // `parseFirstMany kind …`, `text`, `comment`: `nodeInfo kind {}`.
    let leaf = |kind: &str| ParserInfo::node(html(kind), &default_info());
    // `interpWith kind openSym trailingWs = node kind (rawSymbol openSym >> termParser >>
    // rawSymbol "}")`.
    let interp_with =
        |kind: &str| ParserInfo::node(html(kind), &comb::seq(&[raw(), comb::term_parser(), raw()]));
    let interp = interp_with("interp");
    let interp_many = interp_with("interpMany");
    // `attrVal = node attrValKind (strLit <|> interp true)`.
    let attr_val = ParserInfo::node(
        html("attrVal"),
        &ParserInfo::orelse(&comb::str_lit(), &interp),
    );
    // `attr = node attrKind ((attrName >> optional (rawSymbol "=" >> attrVal)) <|> interpMany
    // true <|> interp true)`.
    let attr = ParserInfo::node(
        html("attr"),
        &comb::alt(&[
            comb::seq(&[
                leaf("attrName"),
                comb::optional(&comb::seq(&[raw(), attr_val])),
            ]),
            interp_many.clone(),
            interp.clone(),
        ]),
    );
    // `elementWith content = node elementKind (rawSymbol "<" >> tagName >> many (ppSpace >>
    // attr) >> (rawSymbol "/>" <|> (rawSymbol ">" >> content >> rawSymbol "</" >> tagName >>
    // rawSymbol ">")))`, with `content := skip` and `ppSpace = skip`.
    let element_skip = ParserInfo::node(
        html("element"),
        &comb::seq(&[
            raw(),
            leaf("tagName"),
            comb::many(&comb::seq(&[ParserInfo::epsilon(), attr])),
            ParserInfo::orelse(
                &raw(),
                &comb::seq(&[raw(), ParserInfo::epsilon(), raw(), leaf("tagName"), raw()]),
            ),
        ]),
    );
    let items = comb::seq(&[
        element_skip,
        interp_many,
        interp,
        leaf("comment"),
        leaf("text"),
    ]);
    let antiquot = comb::mk_antiquot("content", &html("content"), true, false);
    ParserInfo::orelse(
        &antiquot,
        &ParserInfo::node(html("content"), &ParserInfo::no_first_token(&items)),
    )
}

/// `Lean.Doc.Parser.documentKinds` with `Lean.Doc.parseFailureKind`: the kinds of
/// `versoCommentBody` besides its own (`Lean/DocString/Parser.lean`, `Syntax.lean`).
fn verso_document_kinds() -> Vec<Name> {
    const PARSER: &[&str] = &[
        "document",
        "headerMarker",
        "listMarker",
        "emphDelimiter",
        "boldDelimiter",
        "codeDelimiter",
        "codeBlockFence",
        "directiveDelimiter",
        "inlineMathMarker",
        "displayMathMarker",
        "ArgVal.str",
        "ArgVal.ident",
        "ArgVal.num",
        "Arg.anon",
        "Arg.named",
        "Arg.named_no_paren",
        "Arg.flag_on",
        "Arg.flag_off",
        "LinkTarget.url",
        "LinkTarget.ref",
        "Inline.text",
        "Inline.emph",
        "Inline.bold",
        "Inline.code",
        "Inline.inline_math",
        "Inline.display_math",
        "Inline.link",
        "Inline.image",
        "Inline.footnote",
        "Inline.linebreak",
        "Inline.role",
        "ListItem.item",
        "DescItem.item",
        "Block.para",
        "Block.ul",
        "Block.ol",
        "Block.dl",
        "Block.blockquote",
        "Block.codeblock",
        "Block.directive",
        "Block.header",
        "Block.link_ref",
        "Block.footnote_ref",
        "Block.metadata_block",
        "Block.command",
    ];
    const LITERAL: &[&str] = &[
        "versoText",
        "versoRef",
        "versoLinkUrl",
        "versoLinkRefUrl",
        "versoImageAlt",
        "versoCode",
        "versoCodeLine",
        "versoCodeBlock",
    ];
    PARSER
        .iter()
        .chain(LITERAL)
        .map(|k| Name::dotted(&format!("Lean.Doc.Parser.{k}")))
        .chain(std::iter::once(Name::dotted(
            "Lean.Doc.Parser.parseFailure",
        )))
        .collect()
}
