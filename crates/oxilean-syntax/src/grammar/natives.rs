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
//!   `Extension.lean`).
//!
//! This module holds the primitives the engine implements itself ([`NATIVES`]). Every other
//! native (the hand-written parsers of `opaque.tsv` and the four primitives whose function is in
//! [`crate::native`]) is declared once, with its specification and information, in its family
//! module of the registry ([`crate::native::registry`], W10 decision N2): [`native_spec`] and
//! [`native_info`] ask the registry for every name this table does not have.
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
use crate::parser::ParserInfo;
use std::collections::HashMap;
use std::sync::OnceLock;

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
    /// [`Value::NativeFn`], a [`Value::NativeClosure`] or a [`Value::Fn`].
    Function,
    /// `ParserFn` (W10, the merge of `html`: `contentWith (itemFn : ParserFn)`,
    /// `Lean/Data/Html/Syntax.lean:509`): a parser function is a [`Value::Parser`] where an
    /// expression of the parser-function level gives one (the case language's
    /// `registry::fn_value`, a helper such as `contentItemFn`), or a function value
    /// ([`Value::NativeFn`], [`Value::NativeClosure`], [`Value::Fn`]) where the grammar data names
    /// a native function.
    ParserFn,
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
                | (
                    ParamKind::Function,
                    Value::NativeFn(_) | Value::NativeClosure(..) | Value::Fn(_)
                )
                | (
                    ParamKind::ParserFn,
                    Value::Parser(_) | Value::NativeFn(_) | Value::NativeClosure(..) | Value::Fn(_)
                )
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
            ParamKind::ParserFn => "parser function",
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

use NativeOrigin::Primitive;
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

/// The error-message parameter of a position check.
const MSG: &[NativeParam] = &[param("errorMsg", K::Str)];

/// The primitives the engine implements itself, with their information: 74 of the 81
/// primitives of `primitives.tsv`. The other seven: the four whose function is a hand-written
/// parser of [`crate::native`] (`Command.commentBody`, `Command.docCommentOpen`,
/// `Command.versoCommentBody`, `interpolatedStrNoAntiquot`) are declared in the registry
/// ([`crate::native::registry`]), the three of [`OMITTED_PRIMITIVES`] nowhere. The 77
/// hand-written parsers of `opaque.tsv` (13 reached from registered parsers; 64 more since the
/// dump has a `def` record for every parser-typed constant of the toolchain, W9: the Verso
/// grammar of `Lean/DocString/Syntax.lean`, `Lean/Data/Html/Syntax.lean`, Lake's TOML grammar)
/// are all in the registry (W10 steps S0a1, S0a2): this table and the registry together have
/// `78 + 77` entries (the ignored test `tests/grammar_natives.rs`).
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
    prim(
        "Lean.Parser.rawCh",
        &[param("c", K::Char), param("trailingWs", K::Bool)],
    ),
    // `Command.commentBody`, `Command.docCommentOpen` (family `comment`),
    // `Command.versoCommentBody` (`verso`), `interpolatedStrNoAntiquot` (`interp`) and every
    // hand-written parser of `opaque.tsv`: the registry (`crate::native::registry`, W10 S0a1,
    // S0a2).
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
    // W9: the definitions no registered parser reaches.
    NativeFunction {
        id: "Char.isWhitespace",
        ty: "Char → Bool",
        source: "Char.isWhitespace (`skipUntilWs`)",
    },
    NativeFunction {
        id: "Char.isAlpha",
        ty: "Char → Bool",
        source: "Char.isAlpha (`Lean.Html.Syntax.tagName`)",
    },
    NativeFunction {
        id: "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar",
        ty: "Char → Bool",
        source: "fun c => !isAsciiWhitespace c && c.toNat != 0x0000 && c ∉ ['/', '>']",
    },
    NativeFunction {
        id: "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameFirstChar",
        ty: "Char → Bool",
        source: "fun c => isAttrNameChar c && c != '{'",
    },
    NativeFunction {
        id: "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameChar",
        ty: "Char → Bool",
        source: "fun c => !isControl c && c ∉ [' ', '\"', '\\'', '>', '/', '='] && !isNonCharacter c",
    },
    NativeFunction {
        id: "Lake.Toml.numeralOfKind#0",
        ty: "Lean.Syntax → Bool",
        source: "fun x => x.isOfKind kind (closes over the parameter `kind`: a `NativeClosure`)",
    },
];

/// The function value of a `native` leaf, by id.
pub fn native_function(id: &str) -> Option<&'static NativeFunction> {
    NATIVE_FUNCTIONS.iter().find(|f| f.id == id)
}

/// Whether the id of a `native` leaf names a **lambda of a record** (`<owner>#<k>`: the `def`,
/// `parser` or alias record it is in, and its number in the record; see
/// [`crate::grammar::ExprTree::Native`]), as opposed to a constant (its name).
///
/// The dump carries no code for such a lambda. Decision of the W9 gatekeeper (fix GK-11): a
/// lambda the crate has no function for ([`NATIVE_FUNCTIONS`]) is accepted by both algebras;
/// the information of the native that receives it does not depend on it (`withFn f p` keeps
/// `p`'s information; the predicates and maps of the other natives do not enter the
/// information), and the engine's function of that native is the named gap of the lambda's id
/// (`crate::engine::algebra::native_fn`), the not-implemented outcome when a run reaches it.
/// A constant id that is in none of the tables is still
/// [`crate::grammar::CompileError::UnknownNative`].
pub fn is_record_lambda(id: &str) -> bool {
    match id.rsplit_once('#') {
        Some((owner, k)) => {
            !owner.is_empty() && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

/// The Lean type of the function values of [`PARSER_FN_MAPS`].
const PARSER_FN_ENDO: &str = "Lean.Parser.ParserFn → Lean.Parser.ParserFn";

const fn parser_fn_map(id: &'static str, source: &'static str) -> NativeFunction {
    NativeFunction {
        id,
        ty: PARSER_FN_ENDO,
        source,
    }
}

/// **Phase 3d**: the toolchain constants of type `ParserFn → ParserFn` that the engine ports
/// (`crate::engine::fnmap`): the function values `withFn f p` can take as a constant. Not ids of
/// the dump (no record of the dumps uses `withFn`): every constant of that type in the
/// environment of `import Lean, Lake` is listed by real Lean in
/// `tests/fixtures/engine/fn_types.out`, and a unit test requires each id here to be one of
/// them. The others of that list (the Verso helpers of `Lean.Doc.Parser`, `interpolatedStrFn`,
/// Lake's TOML functions) are declared by their families in the registry
/// ([`crate::native::registry::FnMapDef`], W10 S0a2; the unit test `registry_is_closed` requires
/// this table and the registry's function maps together to be exactly real Lean's list): a
/// `native` leaf naming one is accepted by both algebras, and `withFn f p` with one keeps `p`'s
/// information and, while the family has no port of it, records the gap named `f`. A `native`
/// leaf naming a lambda (`<record>#<k>`, code the dump does not carry) is the named gap of the
/// lambda ([`is_record_lambda`]). A `native` leaf with an id of this table is accepted by both
/// algebras ([`parser_fn_map_function`]); the information of `withFn f p` is `p`'s whatever `f`
/// is.
pub static PARSER_FN_MAPS: &[NativeFunction] = &[
    parser_fn_map("Lean.Parser.atomicFn", "Lean.Parser.atomicFn (Basic.lean)"),
    parser_fn_map(
        "Lean.Parser.lookaheadFn",
        "Lean.Parser.lookaheadFn (Basic.lean)",
    ),
    parser_fn_map("Lean.Parser.many1Fn", "Lean.Parser.many1Fn (Basic.lean)"),
    parser_fn_map(
        "Lean.Parser.manyAux",
        "partial def Lean.Parser.manyAux (Basic.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.manyAux._unsafe_rec",
        "the implementation of the partial def Lean.Parser.manyAux",
    ),
    parser_fn_map("Lean.Parser.manyFn", "Lean.Parser.manyFn (Basic.lean)"),
    parser_fn_map(
        "Lean.Parser.optionalFn",
        "Lean.Parser.optionalFn (Basic.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.withOpenDeclFn",
        "Lean.Parser.withOpenDeclFn (Extension.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.withOpenFn",
        "Lean.Parser.withOpenFn (Extension.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.withResetCacheFn",
        "Lean.Parser.withResetCacheFn (Types.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.withSetOptionFn",
        "Lean.Parser.withSetOptionFn (Extension.lean)",
    ),
    parser_fn_map(
        "Lean.Parser.withSetOptionValueFn",
        "Lean.Parser.withSetOptionValueFn (Extension.lean)",
    ),
];

/// A function value of [`PARSER_FN_MAPS`], by id.
pub fn parser_fn_map_function(id: &str) -> Option<&'static NativeFunction> {
    PARSER_FN_MAPS.iter().find(|f| f.id == id)
}

fn index() -> &'static HashMap<String, &'static NativeSpec> {
    static INDEX: OnceLock<HashMap<String, &'static NativeSpec>> = OnceLock::new();
    INDEX.get_or_init(|| NATIVES.iter().map(|s| (s.name.to_owned(), s)).collect())
}

/// The native constant `name`: one of [`NATIVES`], else a native of the registry
/// ([`crate::native::registry::native_def`], W10).
pub fn native_spec(name: &Name) -> Option<&'static NativeSpec> {
    let text = name.to_string();
    index()
        .get(&text)
        .copied()
        .or_else(|| crate::native::registry::native_def(&text).map(|d| &d.spec))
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
        | "Lean.Parser.withResetCache" => a.p(0)?.clone(),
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
        | "Lean.Parser.instInhabitedParser.default" => default_info(),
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
        // `mkAtomicInfo k`.
        "Lean.Parser.identNoAntiquot" | "Lean.Parser.identEq" => ParserInfo::atomic("ident"),
        "Lean.Parser.numLitNoAntiquot" => ParserInfo::atomic("num"),
        "Lean.Parser.strLitNoAntiquot" => ParserInfo::atomic("str"),
        "Lean.Parser.charLitNoAntiquot" => ParserInfo::atomic("char"),
        "Lean.Parser.nameLitNoAntiquot" => ParserInfo::atomic("name"),
        "Lean.Parser.scientificLitNoAntiquot" => ParserInfo::atomic("scientific"),
        "Lean.Parser.hexnumNoAntiquot" => ParserInfo::atomic("hexnum"),
        // `fieldIdx = withAntiquot (mkAntiquot "fieldIdx" `fieldIdx) {mkAtomicInfo "fieldIdx"}`.
        "Lean.Parser.fieldIdx" => {
            comb::literal_with_antiquot("fieldIdx", &Name::mk_simple("fieldIdx"), "fieldIdx")
        }
        // `nodeInfo hygieneInfoKind epsilonInfo`.
        "Lean.Parser.hygieneInfoNoAntiquot" => {
            ParserInfo::node(Name::mk_simple("hygieneInfo"), &ParserInfo::epsilon())
        }
        // Every other native is declared in the registry (`crate::native::registry`, W10): its
        // family's information function, on the arguments checked above.
        _ => crate::native::registry::info(name, &a)?,
    };
    Ok(info)
}

impl<P: HasInfo> Args<'_, P> {
    /// The argument `i` (an arity error past the end; [`Args::check`] has run before).
    fn value(&self, i: usize) -> Result<&Value<P>, CompileError> {
        self.values.get(i).ok_or_else(|| CompileError::Arity {
            name: self.name.clone(),
            expected: i + 1,
            found: self.values.len(),
        })
    }
}

/// The registry's information functions see the grammar's argument view: parsers reduced to
/// their information ([`HasInfo`]), the other values as they are.
impl<P: HasInfo> crate::native::registry::InfoArgs for Args<'_, P> {
    fn len(&self) -> usize {
        self.values.len()
    }

    fn parser(&self, i: usize) -> Result<&ParserInfo, CompileError> {
        match self.value(i)? {
            Value::Parser(p) => Ok(p.parser_info()),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn str(&self, i: usize) -> Result<&str, CompileError> {
        match self.value(i)? {
            Value::Str(s) => Ok(s),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn name(&self, i: usize) -> Result<&Name, CompileError> {
        match self.value(i)? {
            Value::Name(n) => Ok(n),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn bool(&self, i: usize) -> Result<bool, CompileError> {
        match self.value(i)? {
            Value::Bool(b) => Ok(*b),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn nat(&self, i: usize) -> Result<u64, CompileError> {
        match self.value(i)? {
            Value::Nat(n) => Ok(*n),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn int(&self, i: usize) -> Result<i64, CompileError> {
        match self.value(i)? {
            Value::Int(n) => Ok(*n),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn chr(&self, i: usize) -> Result<char, CompileError> {
        match self.value(i)? {
            Value::Char(c) => Ok(*c),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn strs(&self, i: usize) -> Result<Vec<crate::token::Token>, CompileError> {
        match self.value(i)? {
            Value::Strs(v) => Ok(v.iter().cloned().collect()),
            other => Err(self.mismatch(i, other)),
        }
    }

    fn mapping(&self, i: usize) -> Result<&super::MappingRecord, CompileError> {
        match self.value(i)? {
            Value::Mapping(m) => Ok(m),
            other => Err(self.mismatch(i, other)),
        }
    }
}
