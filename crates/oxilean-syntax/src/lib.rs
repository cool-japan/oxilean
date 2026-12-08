#![forbid(unsafe_code)]
//! # OxiLean syntax engine
//!
//! A Rust port of **Lean 4's parser engine**, driven by **grammar data taken from real Lean**.
//! The aim is to parse Lean and Mathlib sources into the syntax trees real Lean produces, tree
//! for tree. The reference is pinned: Lean `v4.37.0-rc1`, Mathlib4 commit `a855d08be9`.
//!
//! Lean's grammar is open: every `notation`, `syntax` and `macro` of every imported module adds
//! parsers. A fixed grammar cannot follow that. This crate therefore has the same three parts
//! as Lean:
//!
//! 1. an **engine** that knows no syntax: tokens, the parser combinators, categories with
//!    longest match and precedences, antiquotations, caches;
//! 2. the **grammar as data**: the descriptions of all parsers of an environment, dumped from
//!    real Lean by a Lean program, loaded and compiled to parsers of the engine;
//! 3. an **environment** that changes from command to command: scopes, namespaces, options, and
//!    the syntax a file itself declares.
//!
//! ## State
//!
//! Phases 1 and 2 of the port. Tasks 1.1-1.5: the shared types and interfaces, the token reader,
//! the canonical tree text, the grammar data with its compiler, and the fixtures of the engine
//! study. Tasks 2.1 and 2.2: the measuring instrument of mode G. Phase 3a: the primitives of
//! the engine ([`engine`]: Lean's `ParserFn`s of `Basic.lean` and the state operations behind
//! them, the engine algebra, the table of the 81 primitives with their owners). Phase 3b: the
//! category parser (index, Pratt loop, longest match with choice nodes), `withOpen` /
//! `withSetOption`, the module header and the command parser with Lean's recovery
//! ([`engine::EngineFrontend`]), the plain documentation comments. Phase 3c: the category
//! antiquotation, `evalInsideQuot` and the caches with Lean's keys ([`engine::quotation`]).
//! Phase 3d: the remaining primitives (`parserOfStack`, `withFn`, `adaptCacheableContext`) and
//! Lean's formatter ([`format`](mod@format)). The other hand-written parsers (3e, among them the Verso body
//! and interpolated strings) are named gaps until then. Phase 4, tasks 4.1 to
//! 4.5: the command side of the syntax-defining commands, the syntax other commands generate,
//! the parser-typed definitions of a file, the parser attributes and `register_parser_alias`
//! ([`command`]).
//!
//! * Implemented and tested: [`name`], [`syntax`], [`filemap`], [`token`] (table, trivia and the
//!   token reader, against real Lean), [`canon`], the data types and the context and cache
//!   adaptors of [`parser`], [`grammar`] (records, loader, compiler, natives, the embedded
//!   toolchain grammar [`grammar::embedded`]), the module loop of [`api`].
//! * The fixtures of task 1.5 (`tests/fixtures/study/`, loader `tests/study/mod.rs`): 49 real-Lean
//!   test files of the engine study with Lean's answers (1,436 commands with their expected
//!   trees and parser states, 526 category-parse probes, 27 token probes, 27 documentation
//!   probes; toolchain only). Checked today: the trees through [`canon`], the states against
//!   the embedded grammar, the leaves of every tree through the token reader
//!   (`tests/study_fixtures.rs`), and the primitives the port has (`tests/study_primitives.rs`).
//!   They are the inputs of the engine's gate. The 14 files of class C (Mathlib or Qq imports:
//!   464 commands, 196 category-parse probes, 40 token probes) are kept on the corpus side in the
//!   same layout (`OXILEAN_STUDY_MATHLIB_ROOT`) and checked the same way with Mathlib's layer of
//!   the grammar dump (`tests/study_mathlib.rs`).
//! * Task 2.1 (the measuring instrument of mode G): the ordered parser state of
//!   [`env`](mod@env) (`OrderedState`, the scoped index, namespaces, the parser-constant table,
//!   `StateEnv` as a `ParserEnv`) and Lean's module order and `crlfToLf` in [`module`]; checked
//!   against the gold dump and the real tables by `tests/gold_*.rs`.
//! * Task 2.2 (the context tracker of mode G): `env::context::ContextTracker` (scopes with
//!   options, `namespace` / `section` / `end`, `… in`, `open` with Lean's resolution, the
//!   namespaces declarations register, the activations of each command) and the option readers
//!   of the parser; checked against the gold dump by `tests/gold_context.rs`.
//! * Phase 3a: [`engine`], the primitives of phase 3a against real Lean (213 oracle cases in
//!   phase 3a, `tests/engine_oracle.rs`), the engine algebra on every parser record of the grammar gates,
//!   the recursion limit measured (`tests/engine_depth.rs`); a primitive not implemented yet is
//!   an outcome with a name ([`parser::EngineGap`]).
//! * Phase 3b: the category machinery, the scopes of `open … in` / `set_option … in`, the
//!   frontend (`parseHeader`, `parseCommand`, `runParserCategory`) and the toolchain
//!   environment of [`engine`], the plain doc comments of [`native`]. Checked against real Lean
//!   on 255 oracle cases (`tests/engine_oracle.rs`), on headers and commands with recovery
//!   (`tests/engine_frontend.rs`), on every header, command and category probe of the study
//!   fixtures (`tests/study_engine.rs`: 0 differences, the not-implemented items listed before
//!   the run), and on the gold dump (`context_engine` of `tests/gold_context.rs`: of 443,238
//!   commands 417,599 identical since phase 3d, 0 different, 25,639 at named gaps of phase 3e;
//!   9,308 headers identical).
//! * Phase 3c: the category antiquotation `mkCategoryAntiquotParser` (evaluated from the
//!   toolchain's `def` record), `evalInsideQuot` with `evalParserConst` and the wrapper of
//!   every builtin registration ([`engine::quotation`]); the splices, suffix splices and token
//!   antiquotations of 3a now reached in every category. Checked against real Lean on 110 cases (107 in phase 3c, 3 added by the W9 gatekeeper's fix GK-7)
//!   in `term`, `command`, `tactic` and a category of the program's own
//!   (`tests/engine_quotations.rs`), with planted faults (`tests/engine_faults.rs`), and on the
//!   gold dump with the parser cache, the token cache and both switched off (every command's row
//!   equal to the run with the caches on).
//! * Phase 3d: the dynamic quotation's parser named on the syntax stack (`parserOfStack`,
//!   [`engine::stack_parser`]), `withFn` and `adaptCacheableContext` with the ports of the
//!   toolchain's `ParserFn → ParserFn` constants ([`engine::fnmap`]; the 22 without a port, Lean
//!   code of Verso, interpolated strings and Lake's TOML, are named gaps of 3e), and Lean's
//!   formatter (`Std.Format`, `formatStx`, `String.quote`, [`format`](mod@format)) for what `dbgTraceState` and
//!   `parserOfStack` print. Checked against real Lean on 46 more oracle cases (301 in all, 302 since
//!   the case `hyg-discarded` of GK-8,
//!   `tests/engine_oracle.rs`), the list of the toolchain's function constants
//!   (`tests/engine_fn_types.rs`), the 20 remaining lines of class D (`tests/study_primitives.rs`),
//!   planted faults (`tests/engine_faults.rs`), and on the gold dump: no gap outside phase 3e
//!   (the 210 commands with a dynamic quotation parse their body: 144 more identical, 66 at a
//!   gap of 3e; no other command's row changed), and the timing gate (mean per command at most
//!   1,500 microseconds, no command over 2 seconds, with Lean's two caches on, as the crate
//!   ships; the passes with a cache switched off write their times without expecting them:
//!   measured 469 microseconds in the gate's run
//!   and 395 in an earlier one, about three quarters of it the amortized header state; the
//!   slowest command 94 and 33 milliseconds, single outliers of a shared machine, while the
//!   commands slow in both runs take 5 to 11 milliseconds; in the rerun after the W9
//!   gatekeeper's fixes, on a busy shared machine: 564 microseconds, of them 410 the header
//!   state, 119 the parse and 30 the effects, the slowest command 115 milliseconds).
//! * Phase 4, tasks 4.1 to 4.5 ([`command`]): from the tree of a syntax-defining command to its
//!   registrations, as Lean's elaborators compute them: `syntax`, syntax abbreviations,
//!   `declare_syntax_cat`, `toParserDescr`, kind names, precedences and priorities (4.1);
//!   `macro`, `elab`, `notation`, the mixfix commands and `binder_predicate`, each through the
//!   `syntax` command Lean's elaborator quotes (4.2); Mathlib's `notation3`, `scoped[NS]`,
//!   `with_weak_namespace` and `… in`, the carried command elaborated in the scope Lean gives it
//!   (4.3); the commands that generate syntax (`register_simp_attr`, `register_grind_attr`,
//!   `register_label_attr`, `name_poly_vars`, `name_power_vars`, `unsuppress_compilation … in`,
//!   4.4); parser-typed definitions evaluated from their source term to the grammar dump's `def`
//!   record, the parser attributes (`ParserAttribute.add`) and `initialize
//!   register_parser_alias` as a module effect for importers (4.5). Checked against real Lean on
//!   the commands of the study fixtures (`tests/command_study.rs`), on cases recorded from real
//!   Lean (`tests/command_macro_lean.rs`, `tests/command_in_scope_lean.rs`,
//!   `tests/command_generated_lean.rs`, `tests/command_parser_lean.rs`), and on the gold dump,
//!   one gate per task (`tests/command_gate.rs`, `tests/command_notation_gate.rs`,
//!   `tests/command_wrapped_gate.rs`, `tests/command_generated_gate.rs`,
//!   `tests/command_parser_gate.rs`) and one over all of them (`tests/command_all_gate.rs`): of
//!   the 2,933 commands of the census of phase 4 (460 + 1,839 + 552 + 36 + 46), all equal Lean's
//!   records and table deltas in every field in one pass with every handler (0 differ, 0 not
//!   implemented); the 33 `def` records of Mathlib's parser-typed definitions computed from
//!   source equal the dump's field by field (the printed type of one, `scriptParser`, is not
//!   computed: Lean's formatter).
//! * The fixes of the W9 gatekeeper (GK-1 to GK-14): the antiquotations of `fieldIdx` and of
//!   tokens from the toolchain's own definitions (`mkAntiquot`, `antiquotExpr`;
//!   [`engine::toolchain`]), the prefixes of `… in` elaborated, iterative walks and drop of deep
//!   trees, Lean's `expandFunBinders` for parser-typed definitions, the parser cache emptied by
//!   `withResetCacheFn`, a scoped `syntax` outside a namespace answered with Lean's error, record
//!   lambdas as named gaps. Verifier 1's own toolchain-only inputs are permanent tests:
//!   `tests/engine_edge_oracle.rs` (244 oracle cases of real Lean, 0 different, 2 named gaps,
//!   with `w9c_oracle_regenerates`), `tests/engine_edge_study.rs` (46 files through the engine:
//!   1,350 commands identical, 7 at gaps listed before the first run, 46 headers identical,
//!   pinned; the cache switches and key faults; the depth and size studies over
//!   `OXILEAN_W9C_BIG`), `tests/syntax_deep_trees.rs` (trees of 8,000 and 16,000 terms on a
//!   2 MiB thread, and the 100,003-character command of `OXILEAN_W9C_BIG`) and `tests/command_mini_gate.rs` (the corpus pass of the command side on the
//!   42 files of the mini corpus: 1,357 commands, 1,264 equal to Lean, every other one listed
//!   with its cause, no cause unknown; the switch `hiding_off` changes exactly 2). The engine
//!   pass over the gold dump reads every leaf's position back (GK-8, `tests/gold/positions.rs`).
//! * Declared and documented, to be implemented by their tracks: the rest of [`native`] (3e),
//!   the rest of [`module`].
//!
//! ## Modules
//!
//! | module | content |
//! |---|---|
//! | [`name`] | Lean's hierarchical names, `Name.toString` and its inverse, macro scopes |
//! | [`syntax`] | syntax trees, source information, the syntax stack |
//! | [`filemap`] | byte offsets to lines, columns and code-point offsets |
//! | [`canon`] | canonical tree text for comparison with the gold dump |
//! | [`format`](mod@format) | Lean's formatter: `Std.Format` and its pretty printer, `Syntax.formatStx`, `String.quote` (what `ToString Syntax` prints) |
//! | [`parser`] | **the cut between the modules**: `Parser`, its information, context and state, errors, category tables, the environment view `ParserEnv` |
//! | [`token`] | token table; trivia and token reader |
//! | [`engine`] | primitives, categories, longest match, antiquotations |
//! | [`grammar`] | the grammar dump (format v2) and the compiler interface |
//! | [`native`] | hand-written parsers (documentation comments, interpolated strings, …) |
//! | [`env`](mod@env) | the native environment: scoped extension, scopes, namespaces |
//! | [`command`] | effects of commands on grammar and scopes |
//! | [`module`] | header, imports, module order, the state after import |
//! | [`api`] | parsing command by command; messages |
//!
//! Each track owns its module directory. The dependencies between tracks go through the types of
//! [`name`], [`syntax`], [`parser`] and [`grammar`] only.
//!
//! ## Two ways to run the engine
//!
//! * **Mode G** (gold): the environment before each command is assembled from records of real
//!   Lean (token table, kinds, namespaces). Only the engine and the grammar are under test.
//! * **Mode N** (native): the environment is computed by this crate from the imports and from
//!   the commands of the file. This is the product.
//!
//! Both drive the same engine through [`parser::ParserEnv`] and [`api::CommandParser`].
//!
//! ## Conventions
//!
//! * **Positions are UTF-8 byte offsets** ([`syntax::BytePos`]) into the one source text;
//!   [`filemap::FileMap`] converts.
//! * A function that ports a Lean function names it in its documentation, and keeps its
//!   behaviour at the edges (including what Lean does after a `panic!`).
//! * **No rule is keyed on a particular syntax.** What a notation means is in the grammar data.
//! * No `unsafe`, no file access outside tests (the crate builds for `wasm32-unknown-unknown`),
//!   no dependency on other OxiLean crates.
//!
//! ## Environment variables
//!
//! Only tests read them; the library never does. A test that runs by default and whose variable
//! is not set prints `skipped: …` and passes, so `cargo test` needs none of them; without
//! `OXILEAN_GRAMMAR_ROOT` the grammar gate of the toolchain records (`gate_core`, not ignored)
//! measures the embedded toolchain grammar instead of a dump. **One convention for regeneration
//! tests** (W9 instrument, I4): a test that reruns real Lean on fixtures of the repository
//! (seconds per file, toolchain imports only: `tests/context_lean.rs`, `tests/canon_lean.rs`,
//! `tests/parser_info_lean.rs`, `tests/syntax_lit_lean.rs`, `tests/keyed_kinds.rs`, the engine's
//! `oracle_regenerates` and `frontend_regenerates`, `w9c_oracle_regenerates` of
//! `tests/engine_edge_oracle.rs`, `in_prefix_cases_are_what_real_lean_prints`,
//! `fun_binder_cases_elaborate_in_real_lean`, …) runs by default and is skipped without
//! `OXILEAN_LEAN_BIN`; only a rerun over the corpus or of many Lean processes (the token oracle
//! by groups, the study's messages, the canonical names of the gold dump) is `#[ignore]`.
//! **With `OXILEAN_LEAN_BIN` set, run the tests with `--test-threads=1`** (the W9 gatekeeper's
//! GK-13): the regeneration tests start one Lean process each, and several at once exceed the
//! memory the wrapper allows. Every ignored test (the corpus gates, the grammar gates of a
//! dump, and the reruns of real Lean over the corpus or many processes) panics
//! when a variable it needs is missing, or names a dump of the other format, instead of passing
//! without having run (W8 gatekeeper, R14; W8 leftovers, L2).
//! `gate_v1` is the one gate that needs a format-1 dump: it is run with `OXILEAN_GRAMMAR_ROOT`
//! naming that dump. All reports go below `OXILEAN_SYNTAX_OUT`; there is no other output
//! variable. (The grammar dump tool, `tools/lean-grammar-dump`, documents its own variables in
//! its `run.sh`.)
//!
//! **Reading the corpus gates** (GK-13): `context_engine` (`tests/gold_context.rs`) and
//! `command_all_gate` (`tests/command_all_gate.rs`) are valid only together with their
//! planted-fault passes, because a comparison of a value with itself, or of a field computed
//! from the record it is compared with, passes them (verifier 3 of W9: X_SELF_COMPARE,
//! X_FT_FROM_RECORD); each fault names exactly the expectations it breaks. The timing
//! expectations of the engine pass hold for the pass with Lean's two caches on; the three
//! cache-switch passes write their times without expecting them (amended at the merge of the
//! two W9 tracks, 2026-12-06: with a cache off the engine repeats parses that neither Lean nor
//! the crate repeats, and one command measured 1.98 s against the limit of 2 s). The command
//! pass (`tests/command/pass.rs`) attributes the dump's records to commands by line, so two
//! commands on one line can exchange records (verifier 1: W9C-R7). Since GK-8 the engine pass
//! also reads every leaf's position back against the source and gold's range
//! (`tests/gold/positions.rs`).
//!
//! | variable | meaning |
//! |---|---|
//! | `OXILEAN_LEAN_BIN` | a real `lean` binary of the pinned version (or a wrapper that runs one); the tests that hold output of Lean run it again and compare: `tests/fixtures/*.lean` with their `.out` (the tracker's fixtures `r*_*.lean`, `with_weak_namespace_choice`, `open_in_elab_tokens`, `open_in_parse_time` and `parser_const_kinds` by `tests/context_lean.rs`; `keyed_builtin_kinds` by `tests/keyed_kinds.rs`; `str_lit_decode`, Lean's literal decoders, the parser's literals and `set_option` values, by `tests/syntax_lit_lean.rs`; `parser_info.lean`, the information of every parser-typed constant, by `tests/parser_info_lean.rs`; `builtin_tokens`, the token table the module header is parsed with, by `tests/grammar_embedded.rs`; `engine/engine_prims.lean` and `engine/frontend.lean`, the engine's oracles, by `tests/engine_oracle.rs` and `tests/engine_frontend.rs`; `engine/quotations.lean`, the antiquotation and quotation oracles of phase 3c, by `tests/engine_quotations.rs`; `engine/fn_types.lean`, the toolchain's constants of type `ParserFn → ParserFn`, by `tests/engine_fn_types.rs`; `command/generated_cases`, `command/in_weak_cases` by `tests/command_generated_lean.rs`; `command/parser_attr_cases` by `tests/command_parser_lean.rs`), the token oracle (`token_fixture.*`), and the study fixtures (`tests/fixtures/study/*/messages.jsonl` by `lean --json`, `g01_options/frontdump.out` by `lean --run`) |
//! | `OXILEAN_GRAMMAR_ROOT` | the directory of a grammar dump of format 2 (the one that contains `core.jsonl` and the markers `core.READY`, `mathlib.READY`, `core.decls.READY`, `mathlib.decls.READY`; the declaration names and export aliases `<env>.declnames.tsv`, `<env>.exports.jsonl`; per-file dumps under `local/`); see [`grammar`]. The tests of a format-1 dump (`grammar_v1`) run only when the variable names one |
//! | `OXILEAN_GOLD_ROOT` | the directory of the gold parse dump (the one that contains `_FORMAT.txt`): what real Lean parses for every command of the corpus |
//! | `MATHLIB4_ROOT` | the Mathlib checkout the gold dump was made from (`mathlib4-gold`, with its packages under `.lake/packages`): the sources the leaf alignment of mode G reads (`tests/gold_leaves.rs`) |
//! | `OXILEAN_MODORDER_ROOT` | Lean's module graph of the corpus environment and the module orders Lean printed for sample files (`allroots.graph.txt`, `files/*.txt`), for `tests/gold_modorder.rs` |
//! | `OXILEAN_STUDY_MATHLIB_ROOT` | the directory of the class-C study fixtures (the 14 real-Lean tests of the engine study whose answers need Mathlib or Qq), in the layout of `tests/fixtures/study` and kept on the corpus side (nothing derived from Mathlib is in the repository); read by `tests/study_mathlib.rs` with the Mathlib layer of `OXILEAN_GRAMMAR_ROOT` (its ignored gate `gate_study_mathlib` fails without either) |
//! | `OXILEAN_STUDY_MATHLIB_GAPS` | the class-C items expected to reach a named gap of the engine, one per line (fixture and item); `study_class_c_through_the_engine` of `tests/study_engine.rs` fails on an item listed but not reached and on one reached but not listed; corpus side |
//! | `OXILEAN_STUDY_MATHLIB_FAULT_CHOICE` | the class-C items the engine fault `LongestMatchFirstOnTie` must change, exactly (`study_class_c_fault_longest_match_first_on_tie`, feature `instrument-faults`); corpus side |
//! | `OXILEAN_ENGINE_FAULT` | the engine fault `context_engine_fault` of `tests/gold_context.rs` switches on for its pass over the gold dump: `LongestMatchFirstOnTie`, `TrailingIgnoresLhsPrec` or `IndexWrongIdentBehavior`; since phase 3c also the cache switches `NoParserCache`, `NoTokenCache`, `NoCaches` and the cache faults `ParserCacheKeyWithoutQuotDepth`, `ParserCacheKeyWithoutForbidden`, `TokenCacheChecksForbidden`, `ParserCacheKeyWithoutPrec` (each also its own ignored test; compared row by row with the `context_engine` run of the same output directory); since phase 3d `ParserOfStackGap` and `SlowEngine`, since GK-8 `LeadingSpanOverToken` and `TrailingSpanShort` (each also its own ignored test) (feature `instrument-faults`) |
//! | (mini corpus) | `tests/command_mini_gate.rs` (`mini_corpus_gate`, `mini_corpus_hiding_off`, ignored) reads `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT` and `MATHLIB4_ROOT` naming the mini corpus `gate-data/w9c/mini` (42 toolchain-only files of verifier 1 of W9, the variables set by `gate-data/w9c/bin/mini_env.sh`), and the list of its differences with their causes beside it (`OXILEAN_GOLD_ROOT/../not-equal.tsv`); corpus side |
//! | `OXILEAN_COMMAND_CENSUS` | the directory of the census of the syntax-defining commands of the gold dump, written before any handler ran, one subdirectory per task (`4.1/` … `4.5/`); the command gates compare the commands they measure with the census lists by origin (`tests/command_wrapped_gate.rs` 4.3, `command_generated_gate.rs` 4.4, `command_parser_gate.rs` 4.5, `command_all_gate.rs` all five); corpus side |
//! | `OXILEAN_W9C_BIG` | the study-layout root of the depth and size inputs (`gate-data/w9c/big`, toolchain only, generated): `w9c_depth_and_size` and `w9c_big_large_stack_default_limit` of `tests/engine_edge_study.rs` and `deep_trees_big_command` of `tests/syntax_deep_trees.rs` (the 100,003-character command through every stage on a 2 MiB thread; all ignored); corpus side |
//! | `OXILEAN_SYNTAX_OUT` | a directory for the reports and regenerated outputs of long-running tests; when it is not set they write below the system's temporary directory |
//!
//! ## Planted faults
//!
//! Every gate has tests that plant a defect and assert that the gate fails (W8 gatekeeper,
//! R15), and fails exactly as recorded: a corpus fault names the expectations it breaks and
//! requires every other to hold (`Gate::assert_caught`; the deterministic counts a gate reports
//! are pinned too, `Gate::pin`, and a fault that moves any of them names them together as
//! `reported counts different from their pins`, W9 instrument, I4), the token faults pin the differing
//! oracle lines of every case group, the read-back faults the failure messages (W8 leftovers, L6).
//! Those over the corpus are `#[ignore]` like their gates; the others run by default.
//!
//! | planted fault | test | caught by |
//! |---|---|---|
//! | token reader: first match, identifier wins a tie, trailing as leading, forbidden check on a cache hit, Unicode whitespace, cache hit inside a cached token's range (`tok-cache-range`), no token cache | `src/token/tests.rs`, `planted_*_is_caught` | the token oracle of real Lean (`tests/fixtures/token_fixture.out`) |
//! | a parser record looked up by kind, a constant looked up by kind, a stub shadowing a definition | `tests/grammar_loader.rs` | the loader's lookups by (category, declaration) |
//! | a computation that copies the stored values of an unstripped dump | `tests/grammar_gate.rs`, `a_copying_computation_is_reported_as_bypassed` | the bypass check of the grammar gate |
//! | engine: `orelse` keeping the error, `many` accepting no progress, `sepBy`'s trailing rule inverted, `checkColGt` counting bytes, `node` not wrapping on failure; the token cache off (G-c) | `tests/engine_faults.rs`, `fault_*`, `cache_off_*` (feature `instrument-faults`) | the engine oracles of real Lean (`tests/fixtures/engine/engine_prims.out`), each by its listed cases |
//! | phase 3d: `parserOfStack` reading the name one element too deep, `withFn` dropping the function's result, the pretty printer ignoring the width | `tests/engine_faults.rs`, `fault_parser_of_stack_wrong_position`, `fault_with_fn_drops_result`, `fault_format_ignores_width` (feature `instrument-faults`) | the engine oracles of real Lean (`engine_prims.out`: the `R` lines, and Lean's standard error for the formatter), each by its listed cases |
//! | phase 3d, class D of the study: `withFn` dropping the function's result, the pretty printer ignoring the width | `tests/study_primitives.rs`, `fault_class_d_lines_of_phase_3d` (feature `instrument-faults`) | the 20 lines of class D of phase 3d (Lean's messages), each fault by its listed lines |
//! | phase 3d: the table of the ported `ParserFn → ParserFn` constants without `atomicFn` | `tests/engine_fn_types.rs`, `fault_the_tables_without_one_ported_id` | real Lean's list of the toolchain constants of the type (`fn_types.out`): exactly the check of the constants without a port |
//! | over the gold dump (phase 3d): `parserOfStack` a named gap again, a slow engine (1.6 ms more per command, 2.1 s more for the first) | `tests/gold_context.rs`, `fault_parser_of_stack_gap`, `fault_slow_engine` (feature `instrument-faults`) | the engine expectations "no gap outside phase 3e" and the pins; the timing gate's mean and slowest command |
//! | phase 3c: the category antiquotation tried after the category's parsers, a suffix splice that does not wrap, an antiquotation refused at quotation depth 0 (the brief's "`$` at depth 0 accepted" turned round: Lean accepts it, rule E31); the parser cache off, both caches off, the parser cache keyed without the quotation depth or without the forbidden tokens, the token cache checking the forbidden token on a hit | `tests/engine_faults.rs`, `fault_category_antiquot_after_parsers`, `fault_suffix_splice_no_wrap`, `fault_antiquot_refused_at_depth_zero`, `fault_parser_cache_key_*`, `fault_token_cache_checks_forbidden`, `parser_cache_off_*`, `caches_off_*` (feature `instrument-faults`) | the engine oracles and the quotation oracles of real Lean (`engine_prims.out`, `quotations.out`), each by its listed cases |
//! | over the gold dump (G-n): the parser cache off, the token cache off, both off (each must leave every command's row equal to the run with the caches on); the parser cache keyed without the precedence (must change rows: the fault of this gate that the dump exercises); the parser cache keyed without the quotation depth, keyed without the forbidden tokens, the token cache checking the forbidden token on a hit (these three change no command of the dump and must leave every row as it is: the depth's readers are `evalInsideQuot`, under a bootstrapping option no file sets, and the Html native parser, a gap until phase 3e; the dump never parses one parser at one position inside and outside a forbidden region with another result (measured), and takes no forbidden token from the token cache (the token-cache-off pass); the oracles `q-cache-key-depth`, `q-cache-key-forbidden` and `bypass-atom` catch them) | `tests/gold_context.rs`, `context_engine_parser_cache_off`, `context_engine_token_cache_off`, `context_engine_caches_off`, `fault_cache_key_without_prec`, `fault_cache_key_without_forbidden`, `fault_token_cache_checks_forbidden`, `fault_cache_key_without_quot_depth` (feature `instrument-faults`) | the row-by-row comparison with the `context_engine` run and the engine expectations, by name |
//! | GK-8: the leading substring of every token over the token (no parser reads it) | `tests/gold_context.rs`, `fault_leading_span_over_token` (feature `instrument-faults`) | the position rules of the engine pass over gold (`tests/gold/positions.rs`), alone |
//! | GK-8: every trailing substring one byte short | `tests/gold_context.rs`, `fault_trailing_span_short` (feature `instrument-faults`) | the position rules and, since the parsers read the trailing, the tree comparison, the end positions and the pins |
//! | GK-7: `withResetCacheFn` keeping a copy of the parser cache | `tests/engine_faults.rs`, `fault_parser_cache_kept_across_reset` (feature `instrument-faults`) | the quotation oracle `q-cache-reset-token` (`quotations.out`), alone |
//! | GK-1: `fieldIdx` wrapped by a hand-made `mkAntiquot` instead of the toolchain's definition | `tests/engine_edge_oracle.rs`, `w9c_fault_field_idx_without_antiquot` (feature `instrument-faults`) | verifier 1's oracle cases of real Lean (`tests/fixtures/w9c/oracle.out`), by the listed cases |
//! | the overlay serving the file's own constants before their declaring command (`CmdPlant.hiding_off`) | `tests/command_mini_gate.rs`, `mini_corpus_hiding_off` | the mini corpus: exactly the listed commands change |
//! | the engine algebra computing `optionalNoAntiquot`'s information itself | `tests/engine_faults.rs`, `fault_info_own_optional` (feature `instrument-faults`) | the engine variant of the grammar gate (both algebras on every record) |
//! | a token or an entry planted into a study state | `tests/study_fixtures.rs`, `state_resolution_fails_on_a_planted_token_or_entry` | the state resolution of the study fixtures |
//! | resolution by kind, private definitions | `tests/gold_state.rs`, `fault_by_kind`, `fault_private_defs` | gate 2 (token tables) |
//! | entries filed unordered | `tests/gold_order.rs`, `fault_unordered` | Lean's table order |
//! | `akind` order of choice nodes | `tests/gold_choice.rs`, `fault_choice_akind_order` | the choice order |
//! | a token missing from the table, a synthetic or moved leaf, a space before a raw character (`rawCh`), a plain doc body starting after a comment | `tests/study_faults.rs` | the leaf read-back |
//! | Verifier 1's Verso leaf edits (F1v, F4, F4b), JSX text with one more trailing space | `tests/study_fixtures.rs`, `verso_leaf_edits_are_caught`, `jsx_text_with_one_more_trailing_space_is_caught` | rules R2a and R2d of the leaf read-back |
//! | the driver reads the tree under test, peeks a kind (`peek-alias`), copies a kind into the preparation, an exception class inflated | `tests/gold_context.rs`, `fault_*` | the removal test, the ns/open comparison, the pinned class sizes |
//! | `open` resolved oldest first, options kept at the end of a scope, unscoped long single names dropped (`drop-unscoped-long-single`) | `tests/gold_faults.rs` (feature `instrument-faults`) | the ns/open and effects comparisons, the activation checks |
//! | entries filed without parser information, one token removed from one record's information | `tests/gold_context.rs`, `fault_info_absent`, `fault_info_drop_one_token` | the snapshot's token table against gold's (and never empty), each record's compiled information against its stored record (I3), the `open … in` entries against the reference (I1, `fault_info_absent` only), the pinned counts (`reported counts different from their pins`) |
//! | the command's open declarations only (enclosing `open … in` ignored), the file's constants known from the start, an empty constant table, no definition of `Lean.Parser.Term.matchAltExpr` | `tests/gold_context.rs`, `fault_dynamic_quotations` | the dynamic-quotation gate |
//! | a token another record carries dropped from one record's information, a token of another record added to one record's information | `tests/gold_context.rs`, `fault_info_drop_shared_token`, `fault_info_add_existing_token` | each record's compiled tokens against the dump's stored ones (`tests/gold/reference.rs`, W9 instrument, I3) |
//! | entries an activation adds built without information, one entry an `open … in` would add dropped from one command's scoped index | `tests/gold_context.rs`, `fault_activation_absent`, `fault_drop_activated_entry` | the `open … in` entries against the dump's scoped records (I1) |
//! | the ordered state does not decrement the counts of a removed entry's tokens | `tests/gold_faults.rs`, `fault_state_no_decrement` (feature `instrument-faults`) | the incremental state against the state rebuilt from its entries (`tests/gold/timing.rs`, I2) |
//! | header states served from the cache keyed by the header pair alone | `tests/gold_context.rs`, `fault_header_cache_by_pair` | the cached header state against a scratch build, by digest (I5) |
//! | the class-C states resolved without Mathlib's layer | `tests/study_mathlib.rs`, `fault_study_mathlib` | state resolution, token union and leaf read-back of the class-C fixtures |
//! | the record of `Lean.Parser.Term.matchAltExpr` removed | `tests/dump_v2.rs`, `planted_missing_definition_is_caught` | the check that every parser-typed constant of `checks/ptyped-<env>.tsv` has a definition |
//! | one token dropped from the compiled information of `Lean.Parser.Term.matchAltExpr` | `tests/parser_info_lean.rs`, `planted_dropped_token_is_caught` | real Lean's information of every parser-typed constant (`tests/fixtures/parser_info.out`) |
//! | the token `import` dropped from the shipped builtin token table | `tests/grammar_embedded.rs`, `builtin_token_table_fault_dropped_token_is_caught` | real Lean's token table of an empty environment (`tests/fixtures/builtin_tokens.out`) and the `builtin` tokens of `core.tokens.tsv` (W9 instrument 2, K4) |
//! | the longest match keeping the first of equally long candidates instead of a choice node | `tests/study_engine.rs`, `study_fault_longest_match_first_on_tie` and, over class C, `study_class_c_fault_longest_match_first_on_tie` (feature `instrument-faults`) | the study fixtures through the engine: exactly the listed items change (`tests/fixtures/engine/study_fault_choice.tsv`, `OXILEAN_STUDY_MATHLIB_FAULT_CHOICE`) |
//! | the engine faults `LongestMatchFirstOnTie`, `TrailingIgnoresLhsPrec`, `IndexWrongIdentBehavior` over the gold dump | `tests/gold_context.rs`, `context_engine_fault` with `OXILEAN_ENGINE_FAULT` (feature `instrument-faults`) | the engine pass over gold (`tests/gold/engine.rs`): each fault names the expectations it breaks (`engine outcome: different`, the kinds of difference, the end positions) and the moved pins (W9 instrument 2, K1) |
//! | the kind of a `syntax` command built without the current namespace | `tests/command_study.rs`, `study_fixture_fault_kind_namespace` (feature `instrument-faults`) | the kinds and trees of the study's syntax commands inside a namespace |
//! | a keyed node kind renamed | `tests/command_kinds.rs`, `keyed_kinds_fault_renamed_kind_is_missing` | the keyed kinds against the shipped grammar |
//! | `open N hiding …` activating nothing when the command under `in` is elaborated (the parse-time rule) | `src/env/context/tests.rs`, `open_in_activations_fault_hiding_activates_nothing` (feature `instrument-faults`) | real Lean's token table under each `open … in` form (`tests/fixtures/open_in_elab_tokens.out`; W9 instrument 2, K5) |
//! | the literal decoder accepting `\u{…}`, not recognising raw literals, refusing `_` in numerals | `tests/syntax_lit_lean.rs`, `decoder_faults_are_caught_by_their_cases` | real Lean's decoders on the edge texts of `tests/fixtures/str_lit_decode.lean` (W9 instrument 2, K3) |
//! | a renamed toolchain kind, a toolchain kind filed as Mathlib's, a category filed as an alias; name literals of a planted source (each scanned form) | `tests/keyed_kinds.rs`, `keyed_names_fault_*` | every name literal of `src/` and `tests/gold/` classified, and each kind, constant, category, alias and builtin kind found where its class says (W9 instrument 2, K2) |
//! | the census owning `… in` or `scoped[NS] attribute …`; `lhsPrec` dropped; kinds without the namespace; the first token of `optional(…)` dropped; macro arguments not expanded; mixfix without `prec + 1`; `scoped[NS]` relative; `notation3` without the trim; preresolution dropped; the `… in` prefixes ignored; the simproc attribute name underived, the macro's preresolution dropped, `unsuppress_compilation … in` inside a section (4.4); `leading_parser` without `withAntiquot`, an alias in force in its declaring file (4.5) | `tests/command_gate.rs`, `tests/command_notation_gate.rs`, `tests/command_wrapped_gate.rs`, `tests/command_generated_gate.rs`, `tests/command_parser_gate.rs`, `tests/command_all_gate.rs`, `command_*fault_*` (most under feature `instrument-faults`) | the command gates over gold: each fault names the fields and counts it breaks (`Gate::assert_caught`) |
//! | the priority of a parser attribute dropped, `leading_parser` without `withAntiquot`, an alias in force in its declaring file | `tests/command_parser_lean.rs`, `fault_*` (feature `instrument-faults`) | the cases recorded from real Lean (`tests/fixtures/command/parser_attr_cases.out`): each fault names the cases it changes |

// The unit tests of `token` include helpers of the integration tests (`tests/common`), which
// name this crate by its package name.
#[cfg(test)]
extern crate self as oxilean_syntax;

pub mod api;
pub mod canon;
pub mod command;
pub mod engine;
pub mod env;
pub mod filemap;
pub mod format;
pub mod grammar;
pub mod module;
pub mod name;
pub mod native;
pub mod parser;
pub mod syntax;
pub mod token;
