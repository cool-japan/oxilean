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
//! study. Tasks 2.1 and 2.2: the measuring instrument of mode G. The engine itself is not
//! written yet.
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
//!   They are the inputs of the engine's gate.
//! * Task 2.1 (the measuring instrument of mode G): the ordered parser state of
//!   [`env`](mod@env) (`OrderedState`, the scoped index, namespaces, the parser-constant table,
//!   `StateEnv` as a `ParserEnv`) and Lean's module order and `crlfToLf` in [`module`]; checked
//!   against the gold dump and the real tables by `tests/gold_*.rs`.
//! * Task 2.2 (the context tracker of mode G): `env::context::ContextTracker` (scopes with
//!   options, `namespace` / `section` / `end`, `… in`, `open` with Lean's resolution, the
//!   namespaces declarations register, the activations of each command) and the option readers
//!   of the parser; checked against the gold dump by `tests/gold_context.rs`.
//! * Declared and documented, to be implemented by their tracks: [`engine`], [`native`],
//!   [`command`], the rest of [`module`].
//!
//! ## Modules
//!
//! | module | content |
//! |---|---|
//! | [`name`] | Lean's hierarchical names, `Name.toString` and its inverse, macro scopes |
//! | [`syntax`] | syntax trees, source information, the syntax stack |
//! | [`filemap`] | byte offsets to lines, columns and code-point offsets |
//! | [`canon`] | canonical tree text for comparison with the gold dump |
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
//! is not set prints `skipped: …` and passes, so `cargo test` needs none of them; the grammar
//! gate of the toolchain records (`gate_core`, not ignored) then measures the embedded toolchain
//! grammar instead of a dump. Every `#[ignore]` test (the gold and grammar gates, and the tests
//! that rerun real Lean) panics when a variable it needs is missing, or names a dump of the
//! other format, instead of passing without having run (W8 gatekeeper, R14; W8 leftovers, L2).
//! `gate_v1` is the one gate that needs a format-1 dump: it is run with `OXILEAN_GRAMMAR_ROOT`
//! naming that dump. All reports go below `OXILEAN_SYNTAX_OUT`; there is no other output
//! variable. (The grammar dump tool, `tools/lean-grammar-dump`, documents its own variables in
//! its `run.sh`.)
//!
//! | variable | meaning |
//! |---|---|
//! | `OXILEAN_LEAN_BIN` | a real `lean` binary of the pinned version (or a wrapper that runs one); the tests that hold output of Lean run it again and compare: `tests/fixtures/*.lean` with their `.out` (the tracker's fixtures `r*_*.lean`, `open_in_parse_time` and `parser_const_kinds` by `tests/context_lean.rs`), the token oracle (`token_fixture.*`), and the study fixtures (`tests/fixtures/study/*/messages.jsonl` by `lean --json`, `g01_options/frontdump.out` by `lean --run`) |
//! | `OXILEAN_GRAMMAR_ROOT` | the directory of a grammar dump of format 2 (the one that contains `core.jsonl` and the markers `core.READY`, `mathlib.READY`, `core.decls.READY`, `mathlib.decls.READY`; the declaration names and export aliases `<env>.declnames.tsv`, `<env>.exports.jsonl`; per-file dumps under `local/`); see [`grammar`]. The tests of a format-1 dump (`grammar_v1`) run only when the variable names one |
//! | `OXILEAN_GOLD_ROOT` | the directory of the gold parse dump (the one that contains `_FORMAT.txt`): what real Lean parses for every command of the corpus |
//! | `MATHLIB4_ROOT` | the Mathlib checkout the gold dump was made from (`mathlib4-gold`, with its packages under `.lake/packages`): the sources the leaf alignment of mode G reads (`tests/gold_leaves.rs`) |
//! | `OXILEAN_MODORDER_ROOT` | Lean's module graph of the corpus environment and the module orders Lean printed for sample files (`allroots.graph.txt`, `files/*.txt`), for `tests/gold_modorder.rs` |
//! | `OXILEAN_SYNTAX_OUT` | a directory for the reports and regenerated outputs of long-running tests; when it is not set they write below the system's temporary directory |

//!
//! ## Planted faults
//!
//! Every gate has tests that plant a defect and assert that the gate fails (W8 gatekeeper,
//! R15), and fails exactly as recorded: a corpus fault names the expectations it breaks and
//! requires every other to hold (`Gate::assert_caught`), the token faults pin the differing
//! oracle lines of every case group, the read-back faults the failure messages (W8 leftovers, L6).
//! Those over the corpus are `#[ignore]` like their gates; the others run by default.
//!
//! | planted fault | test | caught by |
//! |---|---|---|
//! | token reader: first match, identifier wins a tie, trailing as leading, forbidden check on a cache hit, Unicode whitespace, cache hit inside a cached token's range (`tok-cache-range`), no token cache | `src/token/tests.rs`, `planted_*_is_caught` | the token oracle of real Lean (`tests/fixtures/token_fixture.out`) |
//! | a parser record looked up by kind, a constant looked up by kind, a stub shadowing a definition | `tests/grammar_loader.rs` | the loader's lookups by (category, declaration) |
//! | a computation that copies the stored values of an unstripped dump | `tests/grammar_gate.rs`, `a_copying_computation_is_reported_as_bypassed` | the bypass check of the grammar gate |
//! | a token or an entry planted into a study state | `tests/study_fixtures.rs`, `state_resolution_fails_on_a_planted_token_or_entry` | the state resolution of the study fixtures |
//! | resolution by kind, private definitions | `tests/gold_state.rs`, `fault_by_kind`, `fault_private_defs` | gate 2 (token tables) |
//! | entries filed unordered | `tests/gold_order.rs`, `fault_unordered` | Lean's table order |
//! | `akind` order of choice nodes | `tests/gold_choice.rs`, `fault_choice_akind_order` | the choice order |
//! | a token missing from the table, a synthetic or moved leaf, a space before a raw character (`rawCh`), a plain doc body starting after a comment | `tests/study_faults.rs` | the leaf read-back |
//! | Verifier 1's Verso leaf edits (F1v, F4, F4b), JSX text with one more trailing space | `tests/study_fixtures.rs`, `verso_leaf_edits_are_caught`, `jsx_text_with_one_more_trailing_space_is_caught` | rules R2a and R2d of the leaf read-back |
//! | the driver reads the tree under test, peeks a kind (`peek-alias`), copies a kind into the preparation, an exception class inflated | `tests/gold_context.rs`, `fault_*` | the removal test, the ns/open comparison, the pinned class sizes |
//! | `open` resolved oldest first, options kept at the end of a scope, unscoped long single names dropped (`drop-unscoped-long-single`) | `tests/gold_faults.rs` (feature `instrument-faults`) | the ns/open and effects comparisons, the activation checks |
//! | entries filed without parser information, one token removed from one record's information | `tests/gold_context.rs`, `fault_info_absent`, `fault_info_drop_one_token` | the snapshot's token table against gold's (and never empty) |
//! | the command's open declarations only (enclosing `open … in` ignored), the file's constants known from the start, an empty constant table | `tests/gold_context.rs`, `fault_dynamic_quotations` | the dynamic-quotation gate |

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
pub mod grammar;
pub mod module;
pub mod name;
pub mod native;
pub mod parser;
pub mod syntax;
pub mod token;
