//! **The parser engine**: the port of the primitives of `Lean/Parser/Basic.lean` (phase 3a), of
//! the category machinery of `Lean/Parser/Extension.lean` and the command and module parser of
//! `Lean/Parser/Module.lean` (phase 3b), of the category antiquotation and the parsers
//! inside quotations (phase 3c), and of the parser named on the syntax stack, `withFn` and
//! `adaptCacheableContext` (phase 3d).
//!
//! # What is here
//!
//! One module per responsibility, each primitive in one place, in Lean's order and with Lean's
//! names in snake case:
//!
//! | module | Lean | rules |
//! |---|---|---|
//! | [`sequence`] | `checkStackTopFn`, `andthenFn`, `nodeFn`, `trailingNodeFn`, `errorFn`, `errorAtSavedPosFn`, `checkPrecFn`, `checkLhsPrecFn`, `setLhsPrecFn`, `withResultOfFn`, `many1Unbox` | E6-E8, E21, E36, E37, E43, E46 |
//! | [`choice`] | `mergeOrElseErrors`, `orelseFnCore` (error merging, antiquotation choice), `atomicFn`, `lookaheadFn`, `notFollowedByFn`, `tokenAntiquotFn`, `tokenWithAntiquot`, `withAntiquotFn`, `withAntiquotSuffixSpliceFn` | E9-E12, E16 |
//! | [`repetition`] | `optionalFn`, `manyAux`, `manyFn`, `many1Fn`, `sepByFnAux`, `sepByFn`, `sepBy1Fn`, `pushNone`, `skip` | E13-E15, E17 |
//! | [`checks`] | `checkColEqFn`, `checkColGeFn`, `checkColGtFn`, `checkLineEqFn` | E19 |
//! | [`context`] | `dbgTraceStateFn` (its trace printed with Lean's syntax formatter, [`crate::format`]), `addQuotDepth`, `suppressInsideQuot`, `withPosition`, `withPositionAfterLinebreak`, `withoutPosition`, `withForbidden`, `mergeForbiddenTks`, `withForbiddens`, `withoutForbidden`, `setExpectedFn` | E18-E20, E40, E42, E44 |
//! | [`recovery`] | `RecoveryContext`, `recoverFn`, `Command.skipUntil` | E17, E30 |
//! | [`tokens`] | the token primitives on top of [`crate::token`] (`symbolNoAntiquot`, `rawCh`, `hygieneInfoFn`, `checkNoImmediateColon`, `eoiFn`, …) | E0-E5, E18, E20 |
//! | [`functions`] | the function values of `native` leaves (`Syntax → Bool`, `Syntax → Syntax`, `Char → Bool`) | |
//! | [`gaps`] | the not-implemented outcome, the depth guard, `categoryParser`'s shape | decisions (a), (b) |
//! | [`category`] (3b) | `indexed`, `runLongestMatchParser`, `longestMatchStep`, `longestMatchFn`, `leadingParserAux`, `leadingParser`, `trailingLoop`, `prattParser`, `categoryParserFnImpl` (with the category antiquotation of [`quotation`] tried first at a `$`, `withAntiquotFn … acceptLhs`) | E-g, E-h |
//! | [`quotation`] (3c) | `mkCategoryAntiquotParser` (evaluated from its `def` record), `evalParserConst`, `evalInsideQuot`, the `evalInsideQuot` wrapper of `addBuiltinParser` | E-l, E-m |
//! | [`toolchain`] (W9 fixes GK-1, GK-2) | the parsers of the toolchain's `def` records a primitive or a hand-written parser function applies (`mkAntiquot`, `antiquotExpr`, `mkCategoryAntiquotParser`), asked for from the environment at run time and evaluated from the records | |
//! | [`stack_parser`] (3d) | `parserOfStackFn`, `parserOfStack` (the dynamic quotation `` `(p| …) ``: the identifier on the stack resolved by `resolveParserName` and run) | E-q |
//! | [`fnmap`] (3d) | `withFn`, `adaptCacheableContext`, the ports of the toolchain's `ParserFn → ParserFn` constants a grammar can pass to `withFn` (the others of real Lean's list: the named gap of the constant, phase 3e) | E-q |
//! | [`scopes`] (3b) | `withNamespaces`, `withOpenDeclFnCore`, `withOpenFn`, `withOpenDeclFn`, `withSetOptionValueFnCore`, `withSetOptionFn`, `withSetOptionValueFn` (the token table is replaced, the token cache is not reset) | E-i |
//! | [`frontend`] (3b) | [`EngineFrontend`]: `parseHeader`, `parseCommand` with its recovery loop, `mkErrorMessage`, `runParserCategory`, `ParserState.toErrorMsg` | E-j |
//! | [`core_env`] (3b) | the toolchain environment (every parser of `import Lean, Lake` in Lean's order, scoped registrations, constants, namespaces) and the engine's compiler over it | |
//! | [`algebra`] | [`EngineAlgebra`]: [`crate::grammar::ParserAlgebra`] with `Parser =` [`crate::parser::Parser`] | |
//! | [`table`] | the 81 primitives with what the engine does with each (since W10: 74 implemented, 4 natives of the registry, 3 omitted) | E-k |
//! | [`faults`] | planted faults (unit tests and the feature `instrument-faults` only) | |
//!
//! The token reader (`tokenFn` with the token cache and the forbidden check, `peekToken`,
//! `satisfyFn`, `takeWhile*`, `strAux`, `chFn`, `rawFn`, `pickNonNone`, the whitespace checks,
//! the literal and identifier readers) is [`crate::token`]; the state, the context and the
//! parser cache are [`crate::parser`] (with `keepTop`, `keepNewError`, `keepPrevError`,
//! `keepLatest`, `replaceLongest` and the debug check of `withCacheFn`). The plain documentation
//! comments (`commentBody`, `docCommentOpen`, `ifVerso`, `ifVersoModuleDocs`,
//! `withoutVersoSyntax`) are [`crate::native::comment`]; the Verso body is
//! [`crate::native::verso`], ported (until the merge of that W10 track it was a named gap of 3e).
//! After phase 3d the open primitives were the two of 3e (`Command.versoCommentBody`,
//! `interpolatedStrNoAntiquot`); with the hand-written parsers of `opaque.tsv` (3e) they were the
//! only gaps left, and all are ported since the W10 merges except the `toml` family. Since W10 step S0a1 the four primitives whose function is a native (those two
//! and the two comment primitives) have the status `Native` with their family, and every
//! native's function is declared once in the registry ([`crate::native::registry`]), which
//! [`native_fn`] asks after the engine's own primitives. Since the merge of the W10 track
//! `interp`, `interpolatedStrNoAntiquot` is ported ([`crate::native::interp`]).
//!
//! The gates of phase 3b: `tests/engine_oracle.rs` (255 cases against real Lean, 301 since
//! phase 3d),
//! `tests/engine_frontend.rs` (headers and commands with recovery against real Lean),
//! `tests/study_engine.rs` (every header, command and category probe of the study fixtures,
//! 0 differences outside the gaps listed before the run), `tests/engine_faults.rs` (planted
//! faults), and over the gold dump the pass `context_engine` of `tests/gold_context.rs`
//! (443,238 commands, all identical since the last W10 merge, 0 different, 0 at a named gap;
//! at the end of phase 3d it had been 417,599 identical and the rest named gaps of phase 3e).
//! Phase 3c adds `tests/engine_quotations.rs` (107 cases against real Lean in `term`,
//! `command`, `tactic` and a category of the program's own: antiquotations, splices, quotations,
//! `evalInsideQuot`, the caches), its planted faults in `tests/engine_faults.rs`, and the cache
//! passes of `tests/gold_context.rs` (parser cache off, token cache off, both off, each compared
//! row by row with the run with caches on; and three planted cache faults). Phase 3d adds the
//! oracle cases of `parserOfStack`, `withFn`, `adaptCacheableContext` and of what
//! `dbgTraceState` prints (46 cases), their planted faults, `tests/engine_fn_types.rs` (the
//! function values against real Lean's list of the toolchain's constants), and over the gold
//! dump the gates "no gap outside phase 3e" and the timing gate (mean per command, slowest
//! command) of `context_engine`.
//!
//! # How a grammar becomes parsers
//!
//! The compiler of [`crate::grammar`] is generic in the algebra. With [`EngineAlgebra`] every
//! native constant gets its **information** from [`crate::grammar::native_info`] (written once,
//! shared with the information algebra) and its **function** from [`algebra::native_fn`]. The
//! `def` records of the dump (`leadingNode`, `symbol`, `ident`, `sepBy`, `nodeWithAntiquot`,
//! `mkAntiquot`, …) are trees over the primitives and need no code here.
//!
//! # Decision (a): recursion depth
//!
//! **Lean has no depth limit of its own.** Measured with the pinned toolchain (files and outputs
//! in the work directory of phase 3a): `parseCommand` on `#check (…(1)…)` parses 128,000 nested
//! parentheses under `lean --run`, and the frontend (`lean file.lean`) parses 200,000 (only
//! the elaborator stops, with "maximum recursion depth has been reached"). Lean's limit is its
//! stack and memory.
//!
//! The engine recurses on the Rust stack, so it cannot match that on a default thread stack
//! (2 MiB on the test platforms, 1 MiB on `wasm32`). The choice is **both**:
//!
//! * an **explicit depth limit with its own outcome**: category parsers run behind
//!   [`gaps::depth_guard_fn`]; at [`crate::parser::ParserState::max_depth`] nesting levels the
//!   run records [`crate::parser::EngineGap::DepthLimit`] (counted by name, never as a parse
//!   result) instead of overflowing the stack. The default,
//!   [`crate::parser::DEFAULT_MAX_DEPTH`] = 160, fits a default thread stack with the stack use
//!   per level measured by `tests/engine_depth.rs` on the real chain of one level (phase 3b:
//!   the category parser of the toolchain environment with its Pratt loop and longest match,
//!   six shapes of nesting): at most 5,956 bytes per level in a debug build and 3,597 in a
//!   release build (a 2 MiB stack holds 352 and 583 levels), so 160 levels use 45 % and 27 % of
//!   it; the test requires at most half. A level of a hand-written parser's own recursion
//!   ([`crate::native::guard::native_depth_guard`], the same counter) may cost more: the rule
//!   for native levels (decision N3.5 of the native design, amended at the merge of the family
//!   `verso_quot`, 2026-12-08) is that 160 levels of the deepest native recursion stay inside a
//!   2 MiB stack in a debug build, with the margin measured and written down (the Verso
//!   quotation `role`: at most 8,566 bytes per level, 160 levels 65 % of 2 MiB,
//!   `tests/native_verso_quot.rs`); no weight per native level and no lower limit, which would
//!   stop where Lean does not. Twice the default nesting on a 2 MiB thread ends with
//!   the named gap, not a crash (also tested). (Phase 3a measured 2,720 / 2,128 bytes on the
//!   chain of 3a primitives alone and had the default at 256; the real chain costs more.)
//! * a **bigger thread stack where there is one to give**: a driver that runs the engine on a
//!   thread with a stack of `n` bytes may raise `max_depth` in proportion (the measured bytes
//!   per level are printed by the depth test), and a caller with a smaller stack (1 MiB on
//!   `wasm32`) lowers it in proportion. The library itself never spawns threads (it also runs
//!   on `wasm32`).
//!
//! [`crate::engine::EngineFrontend::with_max_depth`] sets the limit of every run of a
//! frontend; [`crate::parser::ParserState::deepest`] and
//! [`crate::api::CommandOutput::deepest`] report the nesting a run reached.
//!
//! # Decision (b): "not implemented" is an outcome with a name
//!
//! A native the engine does not implement compiles to [`gaps::not_implemented_fn`]. When a run
//! reaches it, the state records [`crate::parser::EngineGap::NotImplemented`] with the
//! constant's name in [`crate::parser::ParserState::gap`] and fails like an error (one
//! `missing`, an error that says "not implemented: name") so that control unwinds. It never
//! panics. The gap is **sticky**: no backtracking clears it (`restore`, `orelse`, `atomic`,
//! `optional`, `many`, recovery), so a run that touched an unimplemented primitive is counted as
//! not implemented even when an alternative succeeded afterwards (the conservative count). A
//! native ported in part (W10, `NativeFunc::Partial` of [`crate::native::registry`]) records
//! [`crate::parser::EngineGap::NotImplementedPart`] in a sub-function it does not have yet: the
//! gap's name is the native's, its part ([`crate::parser::EngineGap::part`]) is reported apart.
//! Callers look at the gap first: the module loop reports it in
//! [`crate::api::CommandOutput::gap`], the comparison of the gold gates classifies such a
//! command as `Outcome::NotImplemented` and counts it by the gap's name
//! ([`crate::parser::EngineGap::name`]), apart from parse results and parse failures.
//!
//! # Points of Lean's behaviour that are easy to lose
//!
//! * The state carries over between the candidates of a longest match: the token cache and the
//!   recovered errors are those the previous candidate left (review-modes F2).
//! * The token table is a value of the context. `open … in` replaces it together with the
//!   environment view; the token cache is not reset by that.
//! * Errors of alternatives merge by [`crate::parser::ParserState::merge_errors`] and
//!   [`choice::merge_or_else_errors`]; the order of merging is visible in messages.
//! * A parser that fails leaves at least one syntax on the stack (`missing`); `node` wraps also
//!   on failure.
//! * `recover'` keeps only the position and the stack of the handler's run: its caches and
//!   `lhsPrec` are dropped, also on success.

pub mod algebra;
pub mod category;
pub mod checks;
pub mod choice;
pub mod context;
pub mod core_env;
pub mod faults;
pub mod fnmap;
pub mod frontend;
pub mod functions;
pub mod gaps;
pub mod quotation;
pub mod recovery;
pub mod repetition;
pub mod scopes;
pub mod sequence;
pub mod stack_parser;
pub mod table;
pub mod tokens;
pub mod toolchain;

#[cfg(test)]
mod tests;

pub use algebra::{native_fn, EngineAlgebra};
pub use frontend::EngineFrontend;
pub use recovery::RecoveryContext;
pub use table::{primitive_status, PrimitiveStatus, Step, PRIMITIVES};
