//! **The 81 primitives of `primitives.tsv` and what the engine does with each** (since W10
//! step S0a1: 74 implemented by the engine, 4 whose function is a native of the registry
//! ([`PrimitiveStatus::Native`]: `Command.commentBody`, `Command.docCommentOpen` of the family
//! `comment`, ported; `interpolatedStrNoAntiquot` of `interp`, ported since the merge of its
//! track; `Command.versoCommentBody` of `verso`), 3 omitted, none partial and none not
//! implemented; the shape is asserted by the unit test `the_table_counts_are_the_documented_ones`
//! and no native track changes it).
//!
//! Every primitive is either implemented (with the module of the engine that holds its
//! function), partly implemented (the shape is Lean's, an inner part belongs to a later step),
//! not implemented (with the step that owns it: 3c antiquotations, quotations and caches, 3d the
//! rest, 3e natives), or omitted (no tree of any dump can use it, and the compiler refuses it by
//! name: [`crate::grammar::OMITTED_PRIMITIVES`]). Phase 3b added `categoryParser` (the category
//! machinery of [`super::category`]), `withOpen`, `withOpenDecl`, `withSetOption`,
//! `withSetOptionValue` ([`super::scopes`]; owned by 3d in phase 3a's table, done in 3b because
//! the command parser needs them) and `Command.commentBody` / `Command.docCommentOpen`
//! ([`crate::native::comment`]; their rows are `Native` since W10). Phase 3c added `evalInsideQuot` ([`super::quotation`]); the
//! other primitives of 3c's scope (`withAntiquot`, `withAntiquotSuffixSplice`,
//! `withAntiquotAcceptLhs`, `tokenWithAntiquot`, `addQuotDepth`, `suppressInsideQuot`,
//! `withCache`, `withResetCache`) were already implemented in 3a and keep their rows; the category
//! antiquotation is no primitive (a `def` record, [`super::quotation`]). Phase 3d added
//! `parserOfStack` ([`super::stack_parser`]), `withFn` and `adaptCacheableContext`
//! ([`super::fnmap`]); no row of 3d is left. There is no silent
//! default: a native the engine does not implement compiles to
//! [`super::gaps::not_implemented_fn`], which records its name.
//!
//! The hand-written parsers of `opaque.tsv` are not primitives and have no row here: whether
//! one is ported is declared by the registry ([`crate::native::registry`], `NativeFunc`), which
//! replaced the lists `OPAQUE_IMPLEMENTED` and `OPAQUE_OWNER` in W10 step S0a1. The three that
//! choose between the plain and the Verso documentation comment (`Doc.Parser.ifVerso`,
//! `ifVersoModuleDocs`, `withoutVersoSyntax`) are ported (phase 3b, family `comment`); the
//! others were phase 3e's (W10's native tracks) and are ported since those merged, except the
//! `toml` family.

/// A later step of phase 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// 3b: categories, index, Pratt loop, longest match, the header, plain doc comments.
    S3b,
    /// 3c: antiquotations and quotations; parser cache and token cache with Lean's keys.
    S3c,
    /// 3d: the remaining primitives.
    S3d,
    /// 3e: natives (Verso, interpolated strings, CrossRef ids, super/subscript, …).
    S3e,
}

impl Step {
    /// `3b`, `3c`, `3d` or `3e`.
    pub fn label(self) -> &'static str {
        match self {
            Step::S3b => "3b",
            Step::S3c => "3c",
            Step::S3d => "3d",
            Step::S3e => "3e",
        }
    }
}

/// What the engine does with a primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveStatus {
    /// Implemented; `module` is the module of the engine (or of the token reader) with its
    /// function.
    Implemented {
        /// Where the function is.
        module: &'static str,
    },
    /// Lean's shape is implemented, an inner part belongs to a later step and records a gap.
    Partial {
        /// Where the function is.
        module: &'static str,
        /// The step that owns the rest.
        owner: Step,
        /// What is missing.
        missing: &'static str,
    },
    /// Not implemented: the function records [`crate::parser::EngineGap::NotImplemented`].
    NotImplemented {
        /// The step that owns it.
        owner: Step,
    },
    /// No native code at all (the compiler refuses it): [`crate::grammar::OMITTED_PRIMITIVES`].
    Omitted,
    /// The function is a native of the registry ([`crate::native::registry`]) in the family
    /// `family`; the registry declares whether it is ported (W10, decision N2.5).
    Native {
        /// The family module (`comment`, `interp`, `verso`).
        family: &'static str,
    },
}

const fn done(module: &'static str) -> PrimitiveStatus {
    PrimitiveStatus::Implemented { module }
}

const fn native(family: &'static str) -> PrimitiveStatus {
    PrimitiveStatus::Native { family }
}

const SEQ: &str = "engine::sequence";
const CHOICE: &str = "engine::choice";
const REP: &str = "engine::repetition";
const CHECKS: &str = "engine::checks";
const CTX: &str = "engine::context";
const REC: &str = "engine::recovery";
const TOK: &str = "engine::tokens";
const LEAVES: &str = "token::leaves";
const PARSER: &str = "parser (with_cache_fn, with_reset_cache_fn)";
const CAT: &str = "engine::gaps (shape), engine::category (categoryParserFnImpl)";
const SCOPES: &str = "engine::scopes";
const QUOT: &str = "engine::quotation";
const STACK: &str = "engine::stack_parser";
const FNMAP: &str = "engine::fnmap";

/// The 81 primitives in the order of `primitives.tsv` (uses in the toolchain, then Mathlib).
pub static PRIMITIVES: &[(&str, PrimitiveStatus)] = &[
    ("Lean.Parser.andthen", done(SEQ)),
    ("Lean.Parser.withAntiquot", done(CHOICE)),
    ("Lean.Parser.withCache", done(PARSER)),
    ("Lean.Parser.orelse", done(CHOICE)),
    ("Lean.Parser.atomic", done(CHOICE)),
    ("Lean.Parser.withPosition", done(CTX)),
    ("Lean.Parser.withoutPosition", done(CTX)),
    ("Lean.Parser.checkColGt", done(CHECKS)),
    ("Lean.Parser.checkNoWsBefore", done(LEAVES)),
    ("Lean.Parser.checkColGe", done(CHECKS)),
    ("Lean.Parser.node", done(SEQ)),
    ("Lean.Parser.checkPrec", done(SEQ)),
    ("Lean.Parser.categoryParser", done(CAT)),
    ("Lean.Parser.notFollowedBy", done(CHOICE)),
    ("Lean.Parser.pushNone", done(REP)),
    ("Lean.Parser.skip", done(REP)),
    ("Lean.Parser.withForbidden", done(CTX)),
    ("Lean.Parser.withForbiddens", done(CTX)),
    ("Lean.Parser.checkLinebreakBefore", done(LEAVES)),
    ("Lean.Parser.lookahead", done(CHOICE)),
    ("Lean.Parser.setExpected", done(CTX)),
    ("Lean.Parser.withoutForbidden", done(CTX)),
    ("Lean.Parser.checkWsBefore", done(LEAVES)),
    ("Lean.Parser.fieldIdx", done(LEAVES)),
    ("Lean.Parser.suppressInsideQuot", done(CTX)),
    ("Lean.Parser.symbolNoAntiquot", done(TOK)),
    ("Lean.Parser.checkColEq", done(CHECKS)),
    ("Lean.Parser.checkStackTop", done(SEQ)),
    ("Lean.Parser.manyNoAntiquot", done(REP)),
    ("Lean.Parser.tokenWithAntiquot", done(CHOICE)),
    (
        "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil",
        done(REC),
    ),
    ("Lean.Parser.Command.commentBody", native("comment")),
    ("Lean.Parser.Command.docCommentOpen", native("comment")),
    ("Lean.Parser.Command.versoCommentBody", native("verso")),
    ("Lean.Parser.checkLineEq", done(CHECKS)),
    ("Lean.Parser.identNoAntiquot", done(LEAVES)),
    ("Lean.Parser.many1NoAntiquot", done(REP)),
    ("Lean.Parser.sepBy1NoAntiquot", done(REP)),
    ("Lean.Parser.sepByNoAntiquot", done(REP)),
    ("Lean.Parser.setLhsPrec", done(SEQ)),
    ("Lean.Parser.withOpenDecl", done(SCOPES)),
    ("Lean.Parser.withSetOptionValue", done(SCOPES)),
    ("Lean.Parser.withoutInfo", done(CTX)),
    (
        "_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth",
        done(CTX),
    ),
    ("Lean.Parser.charLitNoAntiquot", done(LEAVES)),
    ("Lean.Parser.checkLhsPrec", done(SEQ)),
    ("Lean.Parser.checkNoImmediateColon", done(TOK)),
    ("Lean.Parser.errorAtSavedPos", done(SEQ)),
    ("Lean.Parser.hexnumNoAntiquot", done(LEAVES)),
    ("Lean.Parser.hygieneInfoNoAntiquot", done(TOK)),
    ("Lean.Parser.interpolatedStrNoAntiquot", native("interp")),
    ("Lean.Parser.nameLitNoAntiquot", done(LEAVES)),
    ("Lean.Parser.nonReservedSymbolNoAntiquot", done(TOK)),
    ("Lean.Parser.numLitNoAntiquot", done(LEAVES)),
    ("Lean.Parser.optionalNoAntiquot", done(REP)),
    ("Lean.Parser.parserOfStack", done(STACK)),
    ("Lean.Parser.rawCh", done(TOK)),
    ("Lean.Parser.rawIdentNoAntiquot", done(LEAVES)),
    ("Lean.Parser.recover'", done(REC)),
    ("Lean.Parser.scientificLitNoAntiquot", done(LEAVES)),
    ("Lean.Parser.strLitNoAntiquot", done(LEAVES)),
    ("Lean.Parser.trailingNodeAux", done(SEQ)),
    ("Lean.Parser.unicodeSymbolNoAntiquot", done(TOK)),
    ("Lean.Parser.withAntiquotAcceptLhs", done(CHOICE)),
    ("Lean.Parser.withAntiquotSuffixSplice", done(CHOICE)),
    ("Lean.Parser.withOpen", done(SCOPES)),
    ("Lean.Parser.withPositionAfterLinebreak", done(CTX)),
    ("Lean.Parser.withResetCache", done(PARSER)),
    ("Lean.Parser.withResultOf", done(SEQ)),
    ("Lean.Parser.withSetOption", done(SCOPES)),
    ("Lean.Parser.Parser.mk", PrimitiveStatus::Omitted),
    ("Lean.Parser.Parser.mk._flat_ctor", PrimitiveStatus::Omitted),
    ("Lean.Parser.adaptCacheableContext", done(FNMAP)),
    ("Lean.Parser.dbgTraceState", done(CTX)),
    ("Lean.Parser.eoi", done(TOK)),
    ("Lean.Parser.error", done(SEQ)),
    ("Lean.Parser.evalInsideQuot", done(QUOT)),
    ("Lean.Parser.identEq", done(LEAVES)),
    ("Lean.Parser.instInhabitedParser.default", done(REP)),
    ("Lean.Parser.withFn", done(FNMAP)),
    (
        "_private.Lean.Parser.Extension.0.Lean.Parser.mkLazyImportedParser",
        PrimitiveStatus::Omitted,
    ),
];

/// The status of the primitive `name`; `None` for a name that is not a primitive.
pub fn primitive_status(name: &str) -> Option<PrimitiveStatus> {
    PRIMITIVES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, status)| *status)
}
