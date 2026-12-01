# oxilean-syntax

A Rust port of Lean 4's parser engine. The grammar is not written in this crate: it is data,
dumped from real Lean (the toolchain and Mathlib), and the engine runs it the way Lean runs its
own parsers. The pinned versions are Lean v4.37.0-rc1 and Mathlib `a855d08be9`.

## State

Phases 1 and 2 of the engine-port plan are done (tasks 1.1-1.5, 2.1 and 2.2, with the fixes of
the W8 gatekeeper); the engine itself (phase 3) is next.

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
  the first tokens, filing and tokens computed from the record equal what real Lean stored.
- The fixtures of the engine study (task 1.5) in `tests/fixtures/study/`: 49 real-Lean test files,
  our own text, with Lean's answers to them (expected trees and parser states of 1,436 commands,
  526 category-parse probes, 27 token probes, 27 documentation probes, the output of direct calls
  of parser functions). Their trees read through `canon`, their states resolve against the
  shipped grammar, and the leaves of every tree read back through the token reader; they are the
  inputs of the engine's gate. `MANIFEST.tsv` there says where each file comes from and how it is
  regenerated (`OXILEAN_LEAN_BIN` reruns real Lean on them).
- The toolchain grammar (`import Lean, Lake`, format 2) is shipped in `data/` and compiled into the
  library (`grammar::embedded`); Mathlib's grammar is not shipped.
- Declared and documented, to be implemented by later tasks: the engine, the hand-written parsers
  of `native`, the command layer and the rest of the module layer (the environment model is
  implemented, see above; the mode-G driver gives every entry the parser information the
  compiler computes from its record, with a stand-in parser function until the engine exists).
  The rustdoc of every module says what belongs there.
- The record types in `grammar` are the specification of the grammar dump, format version 2.

The crate does not depend on any other OxiLean crate, performs no file access outside of its tests
and builds for `wasm32-unknown-unknown`.

## Licence

Apache-2.0. The algorithms are ported from Lean 4 and the shipped grammar data is extracted from the
Lean 4 toolchain (Apache-2.0); the dump tool also extracts Mathlib 4's grammar, which is not shipped.
See `NOTICE`.
