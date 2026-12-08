# oxilean-syntax

A Rust port of Lean 4's parser engine. The grammar is not written in this crate: it is data,
dumped from real Lean (the toolchain and Mathlib), and the engine runs it the way Lean runs its
own parsers. The pinned versions are Lean v4.37.0-rc1 and Mathlib `a855d08be9`.

## State

Phases 1 and 2 of the engine-port plan are done (tasks 1.1-1.5, 2.1 and 2.2, with the fixes of
the W8 gatekeeper). Phase 3a, the primitives of the engine, is written: Lean's parser functions
of `Basic.lean` (tokens, sequencing and nodes, choice and repetition, position checks, forbidden
tokens, recovery) with the state operations behind them, checked against real Lean on 213 oracle
cases of our own (`tests/engine_oracle.rs`), the engine algebra (the grammar gates give the same
1,217 / 1,821 / 1,431 records through it), planted faults the oracles catch, and a measured
recursion limit. Phase 3b, the category parser and the command parser, is written: the index,
the Pratt loop and the longest match with choice nodes and merged errors (`Extension.lean`),
`withOpen` / `withSetOption`, the module header and `parseCommand` with Lean's recovery, and the
plain documentation comments. It is checked against real Lean on 255 oracle cases, on headers
and commands with recovery, on every header, command and category probe of the study fixtures
(0 differences; the not-implemented items were listed before the run), and on the gold dump:
since phase 3d, of 443,238 commands 417,599 parse to Lean's tree with Lean's messages and end,
0 differ, and 25,639 reach a named gap of step 3e (Verso doc comments 23,494, interpolated
strings 1,132, the rest hand-written parsers of Mathlib and its packages); all 9,308 headers are
identical. Phase 3c, antiquotations and quotations, is written: the category antiquotation
`mkCategoryAntiquotParser` (evaluated from the toolchain's own definition), the splices and
suffix splices, `evalInsideQuot` around every builtin registration, and the parser cache and
token cache with Lean's keys. It is checked against real Lean on 107 further oracle cases (110 since the W9 gatekeeper's fixes) in
`term`, `command`, `tactic` and a category of the program's own (antiquotations leading,
trailing, inside `sepBy`, `many` and `optional`, nested quotations, the bootstrapping option),
with planted faults, and on the gold dump with each cache switched off (every command the same
as with the caches on; a parser-cache key planted without the precedence changes 33 commands,
while keys without the quotation depth or the forbidden tokens and a token cache that checks
the forbidden token change none of the dump: the quotation oracles catch those three). Phase 3d,
the remaining primitives, is written: `parserOfStack` (the dynamic quotation `` `(p| …) ``, whose
parser is named on the syntax stack), `withFn` and `adaptCacheableContext` with the ports of the
toolchain's `ParserFn → ParserFn` constants, and Lean's formatter (`Std.Format`, `formatStx`,
`String.quote`) for what `dbgTraceState` and `parserOfStack` print. It is checked against real
Lean on 46 further oracle cases and on the remaining study lines of primitives, with planted
faults, and on the gold dump: the 210 commands with a dynamic quotation now parse their body
(144 of them identical to Lean, 66 reaching a hand-written parser of 3e; no other command
changes), no command stops at a gap outside step 3e, and the timing gate holds with the caches
on (469 µs per
command in the gate's run, 395 µs in an earlier one, about three quarters of it the amortized
header state and 76 to 94 µs the parse; the slowest command 33 and 94 ms in the two runs, single
outliers of a shared machine, while the commands slow in both runs take 5 to 11 ms; in the rerun
after the W9 gatekeeper's fixes, on a busy shared machine, 564 µs per command, of them 410 µs the
header state, 119 µs the parse and 30 µs the effects, the slowest command 115 ms; the plan's
limits are 1,500 µs and 2 s). The hand-written parsers of step 3e are named gaps
until then: a run that reaches one reports "not implemented: name", never a parse result.

The fixes of the W9 gatekeeper (GK-1 to GK-14) port what verifier 1's own inputs showed missing
(the antiquotations of `fieldIdx` and of tokens taken from the toolchain's definitions, the
prefixes of `… in`, Lean's `expandFunBinders`, the parser cache emptied by `withResetCacheFn`,
Lean's error for a scoped `syntax` outside a namespace, deep trees without recursion) and keep
those inputs as tests: 244 oracle cases of real Lean (`tests/engine_edge_oracle.rs`), 46 files
through the engine (1,350 commands and 46 headers identical, 7 commands at gaps listed before the
run; `tests/engine_edge_study.rs`), and the command side's corpus pass on a mini corpus of 42
files (1,357 commands, 1,264 equal to Lean, every other one listed with its cause;
`tests/command_mini_gate.rs`). The engine pass over the gold dump now also reads every leaf's
position back against the source and gold's range (one class of exceptions read from the data:
4 commands where `hygieneInfo` in a dropped alternative took a token's trailing whitespace, as
real Lean does).

Phase 4, the command side, is written for tasks 4.1 to 4.5 (module `command`). Task 4.1 elaborates
`syntax`, syntax abbreviations and `declare_syntax_cat` from their trees, with Lean's
`toParserDescr`, kind names, precedences and priorities. Task 4.2 elaborates `macro`, `elab`,
`notation`, the mixfix commands (`infix`, `infixl`, `infixr`, `prefix`, `postfix`) and
`binder_predicate` by building the `syntax` command Lean's elaborator quotes and registering it with
the handlers of task 4.1; `macro_rules` and `elab_rules` have no parser effect. Task 4.3 ports
Mathlib's `notation3` elaborator and the wrappers `scoped[NS]` (its eight `macro_rules`),
`with_weak_namespace` and `… in`, which elaborate the carried command in the scope Lean gives it.
Task 4.4 elaborates the commands that generate syntax (`register_simp_attr`, `register_grind_attr`,
`register_label_attr`, `name_poly_vars`, `name_power_vars`, `unsuppress_compilation … in`). Task 4.5
evaluates the parser-typed definitions of a file from their source term to the grammar dump's `def`
record, with the parser attributes (`ParserAttribute.add`) and `initialize register_parser_alias`
as a module effect for importers.
The checks: the commands of the study fixtures (`tests/command_study.rs`), 54 cases recorded from
real Lean (`tests/command_macro_lean.rs`), what survives `… in` and the scope its prefixes give,
recorded from real Lean v4.37.0-rc1 (`tests/command_in_scope_lean.rs`), the generated syntax and
the parser attributes recorded from real Lean (`tests/command_generated_lean.rs`,
`tests/command_parser_lean.rs`), and corpus gates over the gold dump, one per task
(`tests/command_gate.rs` 460, `command_notation_gate.rs` 1,839, `command_wrapped_gate.rs` 552,
`command_generated_gate.rs` 36, `command_parser_gate.rs` 46) and one over all of them
(`tests/command_all_gate.rs`): the 2,933 commands all equal Lean's parser records and table deltas
in every field, and the 33 `def` records of Mathlib's parser-typed definitions computed from
source equal the dump's field by field (the printed type of one, `scriptParser`, is not computed:
Lean's formatter). Not implemented, with a named outcome and no occurrence in the gold dump: a
parser attribute on a definition written as a term of `ParserDescr` constructors or on a parser
without a node at its top, and parser-typed definitions by equations, with `where`, `partial`, or
with instance or untyped binders.

- Phase 2, the environment model, implemented and checked against the gold parse dump of the
  pinned Mathlib (443,238 commands of 9,308 files): the ordered parser-extension state with
  incremental category tables and token table (`env::OrderedState`), scoped registrations and
  their activation (`ScopedIndex`, `StateEnv`, `activate_scoped`), the module order of an import
  header (`module`), the declarations and namespaces of the environment and the file
  (`env::decls`, `resolveId`, `resolveGlobalName`, `resolveNamespace`, export aliases), and the
  context tracker (`env::ContextTracker`: namespaces, sections, open declarations, options, the
  declarations each command adds). The corpus gates (run with `--ignored`, see the variables in
  the crate documentation): token tables and kind sets of every command, table order against
  Lean's, choice order, the leaves of every tree read back from the source, the namespace and
  open declarations of every command, the parse-time `open … in`, the parser names of every
  `` `(p| …) `` quotation, and planted faults that each gate must catch, each by the expectations
  it names.

- Implemented and tested: `name` (Lean's `Name`, `Name.toString` with its escaping, the readers),
  `syntax` (the syntax tree, source information, the syntax stack), `filemap` (positions, lines and
  columns with Lean's `FileMap` conventions), `token` (the token trie, trivia and the token reader,
  checked against real Lean), `canon` (the canonical tree text of the gold dump, read and printed),
  `parser` (first-token lattice, parser information, parser state, error value, the context and
  cache adaptors), `grammar` (the dump format, the loader, the compiler from descriptions and
  walked definitions, the parser information of every native constant) and the module loop of
  `api`.
- The grammar gate: for every parser record of the pinned toolchain, Mathlib and per-file dumps,
  the first tokens, filing and tokens computed from the record equal what real Lean stored. The
  dump has a definition for every parser-typed constant of the toolchain, and the information
  compiled for each of the 631 `Parser`/`TrailingParser` constants equals real Lean's
  (`tests/parser_info_lean.rs`).
- The fixtures of the engine study (task 1.5) in `tests/fixtures/study/`: 49 real-Lean test files,
  our own text, with Lean's answers to them (expected trees and parser states of 1,436 commands,
  526 category-parse probes, 27 token probes, 27 documentation probes, the output of direct calls
  of parser functions). Their trees read through `canon`, their states resolve against the
  shipped grammar, and the leaves of every tree read back through the token reader; they are the
  inputs of the engine's gate. `MANIFEST.tsv` there says where each file comes from and how it is
  regenerated (`OXILEAN_LEAN_BIN` reruns real Lean on them). The 14 files that need Mathlib or
  Qq (class C) are kept outside the repository and checked the same way with Mathlib's grammar
  (`tests/study_mathlib.rs`, `OXILEAN_STUDY_MATHLIB_ROOT`).
- The toolchain grammar (`import Lean, Lake`, format 2) is shipped in `data/` and compiled into the
  library (`grammar::embedded`), with the builtin token table the module header is parsed with
  (`core.builtin-tokens.txt`, dumped from the toolchain and equal to what real Lean prints) and
  the signatures of its parser-typed constants (`core.signatures.jsonl`: parameters with their
  defaults, scalar values), which the evaluator of parser-typed definitions reads;
  Mathlib's grammar is not shipped.
- Declared and documented, to be implemented by later tasks: the rest of the hand-written
  parsers of `native` (3e) and the rest of the module layer
  (the environment model is implemented, see above; the mode-G driver gives every entry the
  parser information and the engine's function the compiler computes from its record).
  The rustdoc of every module says what belongs there.
- The record types in `grammar` are the specification of the grammar dump, format version 2.

The crate does not depend on any other OxiLean crate, performs no file access outside of its tests
and builds for `wasm32-unknown-unknown`.

## Licence

Apache-2.0. The algorithms are ported from Lean 4 and the shipped grammar data is extracted from the
Lean 4 toolchain (Apache-2.0); the dump tool also extracts Mathlib 4's grammar, which is not shipped.
See `NOTICE`.
