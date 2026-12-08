# Changelog

All notable changes to OxiLean will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Copyright (c) COOLJAPAN OU (Team KitaSan)

---

## [0.1.7] — Unreleased

### Added
- `oxilean-parse`: Lean's tokenizer rules. The new module `lexer::read` (`read_token`, `skip_whitespace`, `read_raw_ident`, `read_field_idx`, the character classes `is_id_first`, `is_id_rest`, `is_letter_like`, `is_sub_script_alnum`) ports Lean's token reader: at each position the identifier and the longest token of the token table are both read and the longer one wins (a tie goes to the token); `0b` / `0o` / `0x` numbers, `_` digit separators and scientific literals; after a `.` that touches the token before it, a field index or a raw identifier (so keywords are field names: `(x).end`); name literals (`TokenKind::NameLit`). `Lexer::with_env` and `Lexer::with_env_at` lex against a given token table
- `oxilean-parse`: a syntax environment, `SyntaxEnv` — one token table with longest match and one table of notations, with scopes as Lean keeps them (global, `scoped` and `local` entries; `namespace A.B` opens one level per name component; `open` resolves namespaces as Lean does). `SyntaxEnv::core()` is built from Lean's own core notation commands, kept verbatim in `notation_system/core_notations.lean`; the commands the reader cannot read yet are pinned in a test list
- Notation commands are read from source: `infix`, `infixl`, `infixr`, `prefix`, `postfix` and `notation`, with `local` / `scoped`, `(name := …)` and `(priority := …)`, Lean's translation of the mixfix forms and Lean's default precedences. Inside a file they hold for the rest of their scope (`Parser::from_source`, `Parser::from_source_with_env`; a parser built from tokens alone reports them as errors). A use of such a notation is the new node `SurfaceExpr::Notation` (`NotationApp`), which the elaborator expands with hygienic binder names (`NotationApp::expand`)
- `open A B`, `open scoped A`, `open A hiding x`, `open A renaming x → y`, `open A (x y)` and `open A in <command>`; `Decl::Open` carries them in the new field `extra: OpenExtra`. `namespace X.Y` may be closed by `end Y` and `end X`, and the name after `end` is checked as Lean checks it. A doc comment may stand before a declaration or a notation command
- Oracle tests against real Lean (`crates/oxilean-parse/tests/oracle/`): 925 terms and 551 tokenizer inputs with the output of Lean v4.37.0-rc1 checked in; two ignored tests regenerate the expected data from a Lean toolchain named by `OXILEAN_LEAN_BIN`. Where OxiLean still differs on purpose, the case is listed with its reason (72 terms, 74 tokenizer inputs) and must keep differing
- API: `Parser::with_env`, `Parser::env`, `Parser::ambiguities`, `Parser::ambiguity_count` and `Ambiguity` (two notations that match the same text equally well; the first one is taken and the tie recorded), `CommandParser::with_env`, `ReplParser::with_env`, `AstNotationKind::Infix`, `notation_system::{NotationDef, NotationItem, NotationScope, ReadCommand, NotationError, OpenDecl, read_command, expand_notation, prepare_expansion}`
- `oxilean-syntax` (new crate; no other crate uses it yet): the base of a Rust port of Lean 4's parser engine, which runs grammar data taken from real Lean instead of a grammar written by hand (pinned to Lean v4.37.0-rc1 and Mathlib `a855d08be9`). It holds Lean's `Name` with `Name.toString`, syntax trees with full source information (positions are UTF-8 byte offsets), the file map, the canonical tree text of the reference dump, Lean's token reader, the grammar dump format (version 2) with its loader and its compiler from parser descriptions, the toolchain grammar (`import Lean, Lake`: 1,217 parser records) compiled into the library, and Lean's model of the parser environment: the ordered parser state with scoped entries, namespaces and declarations with Lean's name resolution, a tracker of `namespace` / `section` / `end` / `open` / `set_option`, and Lean's module order. The engine and the command side are the next two entries. No `unsafe`, builds for `wasm32-unknown-unknown`, dependencies `serde` and `serde_json`
- `oxilean-syntax`: tests against real Lean. Checked in are Lean's answers for the token reader, names, file maps and 49 test files of our own text (the trees and parser states of 1,436 commands); `OXILEAN_LEAN_BIN` runs Lean again and compares. Corpus gates (ignored tests, run with `--ignored` and the variables listed in the crate documentation) compare with a dump of what Lean parses for the 443,238 commands of Mathlib and its packages (9,308 files): all 452,570 trees and headers are read and printed back byte for byte; the token table and the kind sets rebuilt from the grammar data equal Lean's before every command; table order and the order of choice nodes (9,785) equal Lean's; the leaves of 443,090 trees (18.9 million) are read back from the source by the token reader; the current namespace and the open declarations are equal for 443,177 commands, and the other 61 have one known cause (a namespace that exists only through a generated declaration). Every gate has tests that plant a defect and require the gate to fail
- `oxilean-syntax`: the parser engine (module `engine`), a port of Lean's own: the parser functions of `Basic.lean` (tokens, sequencing and nodes, choice and repetition, position checks, forbidden tokens, recovery), the category parser with its index, the Pratt loop and the longest match with choice nodes and merged errors (`Extension.lean`), the module header and `parseCommand` with Lean's recovery, antiquotations and quotations (the antiquotation parsers are evaluated from the toolchain's own definitions), the parser cache and the token cache with Lean's keys, `parserOfStack`, `withFn`, `adaptCacheableContext`, and Lean's formatter (module `format`). `engine::EngineFrontend` parses a file command by command in the environment the grammar data gives. Against the dump of what Lean parses for Mathlib and its packages: of 443,238 commands, 417,599 parse to Lean's tree with Lean's messages and end position, none differs, and 25,639 stop at a named gap, a hand-written parser that is not ported yet (Verso doc comments 23,494, interpolated strings 1,132, the rest parsers of Mathlib and its packages); all 9,308 file headers are identical, and every leaf's position is read back against the source. A run that reaches a gap reports "not implemented: name", never a parse result. One limit Lean does not have: nesting deeper than `parser::DEFAULT_MAX_DEPTH` (160 category levels; the deepest Mathlib command nests 37) ends with the named gap `EngineGap::DepthLimit` instead of a stack overflow, and `EngineFrontend::with_max_depth` raises it for a caller with a larger stack
- `oxilean-syntax`: the command side (module `command`). The commands that change the grammar are elaborated from their trees to Lean's parser records and table changes: `syntax`, syntax abbreviations and `declare_syntax_cat`; `macro`, `elab`, `notation`, `infix` / `infixl` / `infixr` / `prefix` / `postfix` and `binder_predicate`; Mathlib's `notation3`, `scoped[NS]`, `with_weak_namespace` and `… in`; the commands that generate syntax (`register_simp_attr`, `register_grind_attr`, `register_label_attr`, `name_poly_vars`, `name_power_vars`); and parser-typed definitions with the parser attributes and `register_parser_alias`. On the dump, the 2,933 such commands of Mathlib all equal Lean's records and table changes in every field. Not implemented, each with a named outcome and no occurrence in Mathlib: a parser attribute on a definition written as a term of `ParserDescr` constructors or on a parser without a node at its top; parser-typed definitions by equations, with `where`, `partial`, or with instance or untyped binders; and a parser-typed definition whose outcome depends on type checking (one ill-typed definition among our own test inputs, for which Lean reports a type error, stays undecided: that needs a term elaborator)
- `oxilean-syntax`: more tests against real Lean. Oracle cases recorded from Lean v4.37.0-rc1 for the engine's primitives, categories, quotations and edge inputs (213, 255, 110, 46 and 244 cases), 46 files of edge inputs through the engine (1,350 commands and 46 headers identical, 7 commands at gaps listed before the run), and a mini corpus of 42 files for the command side (1,357 commands, 1,264 equal to Lean, every other one listed with its cause). The corpus gates are valid only together with their planted-fault passes, and the crate documentation says so for each
- `tools/lean-grammar-dump/`: the Lean program that writes the grammar data (not a cargo member; it needs a Lean toolchain): the environment dump with its parser records and definitions, a list of every parser-typed constant found independently of the dump's walk (`ptyped`), and the signatures of the parser-typed functions with their defaults (`signatures`). `.lake/` is git-ignored
- Workspace dependency `serde_json` 1.0.154 (used by `oxilean-syntax` only)
- `oxilean-library` (new crate; wave E0 of the elaborator-core plan): Lean 4.37's `Init` taken from real Lean instead of rebuilt. It reads a library dump of `tools/lean-library-dump` (typed records for every table, unknown fields refused), cross-checks it against the dump's own counts and resolves every reference, replays every declaration through OxiLean's kernel and writes nothing unless all of them verify (67,292 for `Init`), and caches the result per module: one `oxicode` + zstd file per module plus a global file, each pinned by SHA-256 in an index whose own digest is the pin (`FORMAT_VERSION` 5; the `Init` cache is 60,685,268 bytes, pin `729d22b5…`). The loader (`Library::open`, `Library::load`) opens a cache under its pin and loads what a file header imports as Lean's own header processing does: the import closure and module levels of `importModulesCore`, a module's private, exported or server part, and the copy of a theorem realized in several modules that `resolveImportedEntry` keeps; constants are decoded at their first lookup. `layered` opens a library dumped over another (`Std` over `Init`) and refuses a base whose pin differs; `verify` replays a cache again and compares it constant by constant. Gates, each with planted faults: the round trip (68,748 constants, 0 differing), the exported view, the cached tables at the three `.olean` levels, the structural hash of every constant against the hash real Lean computes, and the loader against real Lean on 19 file headers. The tests run on a checked-in closure of 1,835 `Init` constants (`testdata/init-closure.pack.zst`, data exported from Lean, see the crate's `NOTICE`); the full-`Init` gates are ignored tests and subcommands of `examples/library.rs`. No `Std` cache yet (it needs `FORMAT_VERSION` 6). Dependencies: `oxilean-kernel`, `oxilean-export`, `oxicode`, `oxiarc-zstd`, `sha2`, `serde`, `serde_json`; no `unsafe`
- `oxilean-export`: the reader keeps every record of a file (`read_records`, `read_streaming_records` → `RecordStore`, `read_header`), including the `mdata` payloads and `letE`'s `nondep` flag that LeanExport writes with `--export-mdata`; the kernel's `Expr` has neither yet, and they are erased in one place, when records become kernel terms (`materialize::kernel_shape`). Expressions are kept as the file shares them
- `oxilean-export`: an export writer. `write_export` writes records back as NDJSON in LeanExport's own order (`leanexport_order`), so a file LeanExport wrote comes out byte for byte (checked on the full Lean 4.37 `Init` export with `mdata`, 7,129,530 lines); `WriteOptions { strip_mdata: true }` writes what LeanExport writes without `--export-mdata` (what `nanoda_bin` reads). `KernelRecords` turns kernel declarations, such as the constants a replay installed, into records, and `compare_stores` compares two record stores constant by constant. The example `reexport` does this from the command line
- `oxilean-export`: the header check against the exporter bundled with Lean v4.37.0-rc1 (module `header`: `check_header`, `HeaderMismatch`, `EXPORTER_NAME`, `EXPORTER_VERSION`, `LEAN_VERSION`, `LEAN_GITHASH`). `oxilean-verify --require-pinned-header` refuses (exit 2) a file whose header is not the pinned one and names each differing field
- `oxilean-verify`: the replay gate of the elaborator-core plan, `tests/replay_gate.rs` (ignored; `OXILEAN_LIBRARY_EXPORT`, `OXILEAN_LIBRARY_EXPECTED`): the full safe `Init` export with `mdata` must give exactly the declaration events computed from the export's records before any replay, 67,292 verified · 0 unsupported · 0 rejected, and four planted mutations (a theorem's value, a theorem's type, a constructor type inside its inductive record, a recursor rule) must be rejected under the mutated declaration's name
- `tools/lean-library-dump/`: the Lean program that dumps a library for OxiLean (`import Init`, and `import Std` as a layered dump over Init's): every safe constant through the toolchain's bundled LeanExport with `mdata`, and the elaborator's tables (instances, classes, reducibility, structures, matchers, equation information, simp sets, macros, docstrings, …) per module at the private, exported and server `.olean` levels, with a probe that counts what Lean itself has before the dump and the Python gates that compare the two (record shapes in its `RECORDS.md`). Not a cargo member; it needs a Lean toolchain. Its outputs are not checked in
- `tools/elab-core-gates/`: the gate scripts of the same wave (the lists, split, census and simulation of the second corpus, the replay expectation `gate/expected-replay.py`, and the drivers of the replay gate, the cache build, the G8 re-measurement, the hash vectors, the independent checker and the mutation driver of `oxilean-library`'s gates). Not a cargo member; Python and bash, some need a Lean toolchain. Every location is an argument or an environment variable (checked by `corpus/check_no_paths.py`); the data they read is kept outside the repository
- Workspace dependencies `oxiarc-zstd` 0.4.2 and `sha2` 0.11.3 (used by `oxilean-library` only)

### Changed
- BREAKING (parser): terms are read by a precedence parser driven by the notation table, with Lean's rules for precedence and for the longest match. Operators have Lean's precedences and associativity, where they had fixed numbers of OxiLean's own: `∧` is `infixr:35` and `∨` `infixr:30`; `↔` is `infix:20` and `=` `≠` `<` `>` `≤` `≥` are `infix:50`, none of them associative, so `a = b = c` is an error; `+` `-` are 65, `*` `/` `%` 70, `^` is `infixr:75`; `¬p` takes its operand at 40 and `-x` at 75 (`-a ^ b` is `-(a ^ b)`); `→` binds at 25 (`a ↔ b → c` is `a ↔ (b → c)`)
- BREAKING (parser): an argument of an application is a term at argument precedence with whitespace before it. `f ¬x`, `f fun x => x` and `f ⟨a, b⟩` are applications, glued text such as `f(x)` is not, and `∀`, `∃`, `let`, `have`, `show`, `suffices`, `match`, `if` and `by` cannot be bare arguments. A projection `e.f` / `e.1` has no whitespace around the dot and follows any term (`(f x).1`); `a . b` is not a projection, and neither is `h.0` or `h.01`. `Type u` / `Sort u` take their level only where an argument could not start, so `f Type u` applies `f` to `Type` and to `u`
- BREAKING (lexer): identifiers follow Lean. Subscripts, primes, `!` and `?` continue an identifier but do not start one, superscript and modifier letters are no identifier characters, and `λ`, `Π`, `Σ` are not letters (`λ` is `fun`). Every symbol of the core table is one token (`::`, `==`, `++`, `&&&`, `<$>`, `>>=`, `⁻¹`, `∘`, `×`, `•`, `∈`, `∉`, `⊆`, `∪`, `∩`, `∣`, …); a token without a kind of its own is `TokenKind::Symbol`. An identifier that is a token of the environment (the atom of a declared notation, such as `π`) is not an identifier in terms and not a binder name. `2.` is a scientific literal and `2..5` is `2`, `..`, `5`; `1e`, `0x` and `2.x` are errors; a natural number literal beyond 64 bits is a lexer error; `---` starts an ordinary comment
- `oxilean-elab`: the delaborator's notation tables are derived from `SyntaxEnv::core()`, so it prints Lean's symbols (`∧`, not `/\`)
- Mathlib compatibility test: declarations are parsed in the core environment plus 16 notation commands copied from Mathlib (`tests/mathlib_compat_test/assisted_env.rs`). On Mathlib `a855d08be9` (8,861 files, 272,981 declaration statements) 271,400 statements parse after normalization (99.42 %), and 261,964 parse with every identifier of the statement kept. Before the parser followed Lean's tokenizer, 272,973 parsed: the 1,569 statements now rejected are texts in which the normalizer leaves a character Lean's rules do not allow there (1,465, which Lean rejects as well) or a Mathlib notation the test environment does not hold (104: 81 declared by `notation3`, 23 by commands not among the 16)
- `Span`: the documentation says what the code does, `start` and `end` are character offsets (it said byte offsets)
- Dependencies: `toml` 0.8 → 1.2. Since `toml` 0.9, `toml::Value::from_str` reads a single TOML value, not a document, so `oxilean-build` now parses a workspace manifest into `toml::Table` (regression test `test_parse_manifest_multiline_members`); `oxilake`'s typed `toml::from_str` / `toml::to_string_pretty` needed no change
- Dependencies: `getrandom` 0.3 → 0.4. On wasm32, `oxilean-wasm` declares a single `getrandom` 0.4 with `wasm_js` instead of the 0.3 and 0.4 shims; `oxiz` no longer pulls in `getrandom` 0.3 (through `ahash`), so 0.3 left the lockfile. `num-bigint` stays at 0.4, which `num-rational` (newest release 0.4.2), `oxiz` and `egg` still require
- Lints: the workspace is clean under clippy 1.100 as well as 1.95 (`--workspace --all-features --all-targets -- -D warnings`); the fixes in `oxilean-meta`, `oxilean-std`, `oxilean-elab` and the Mathlib compatibility tests change no behaviour
- BREAKING (`oxilean-export`, `oxilean-verify`): the pin moved to the exporter bundled with Lean v4.37.0-rc1 (`bin/leanexport`, header `lean4export 3.1.0`, NDJSON format 3.1.0). `LEAN_TOOLCHAIN` is `v4.37.0-rc1` (was `v4.32.0-rc1`) and `LEAN4EXPORT_COMMIT` is Lean's githash `0b77e12952ad39077d80d8bd6b66d601f225c321` (was lean4export `3de59f10…`); the constants now live in the module `header` and are re-exported at the crate root as before. `oxilean-verify --version` names the exporter, and the `pins` of every JSON report carry the new values. Exports of other Lean versions are read and checked as before; the committed fixtures, written by the earlier pin, are unchanged
- BREAKING (`scripts/regen-corpus.sh`): the script runs the toolchain's own `bin/leanexport` instead of cloning and building lean4export. It takes `OXILEAN_LEAN_SYSROOT` and `OUT_DIR` (both required), optionally `OXILEAN_LEAN_GUARD`, `OXILEAN_LEAN_LIMIT_MB` and `MATHLIB4_ROOT` (then it also writes the Mathlib slice), and the flags `--skip-init`, `--skip-small` and `--resume`; `WORK_DIR`, `CORPUS_DIR`, `SCRATCH_DIR`, `--force` and `--fixtures-only` are gone, and it never writes into `tests/fixtures/lean4export/`. It writes `MANIFEST.tsv` and a README into `OUT_DIR`, and it is executable now, as its usage text runs it
- `oxilean-export`: the reader is split into the module directory `reader/` (no change to the public API besides the new functions above)

### Removed
- `oxilean-parse`: the earlier notation models — `NotationTable`, `NotationEntry`, `OperatorEntry`, `NotationPart`, `Fixity`, `NotationCategory`, `NotationEnv`, `NotationRegistry`, `OperatorAliasTable`, `OverloadRegistry`, `SyntaxSugarLibrary` and the types around them — and the module `notation_elaboration`. `SyntaxEnv` and `NotationDef` are the one model
- `oxilean-elab`: the module `notation` and its re-exports `expand_do_notation`, `expand_list_literal`, `Notation` and `NotationRegistry`; nothing used them

### Fixed
- npm package `@cooljapan/oxilean`: its TypeScript declarations are typed. `check` and `checkSource` return `CheckResult`, `repl` `ReplResult`, `completions` `CompletionItem[]`, `history` `string[]` and `checkIncremental` `IncrementalSummary`, all declared in the generated `oxilean_wasm.d.ts` (wasm-bindgen `typescript_custom_section` and `unchecked_return_type` in `wasm_api.rs`) where they were `any`. Fields that may be missing are typed `T | undefined`, which is what the package returns. The hand-written `crates/oxilean-wasm/oxilean.d.ts` was never in the package (the `files` list of its `package.json` left it out) and lacked `checkIncremental`, `compressShare` and `decompressShare`; it is removed, along with the workflow step that copied it

## [0.1.6] — 2026-11-27

### Highlights
- **An independent check of the Lean proof of the Riemann Hypothesis.** `oxilean-verify` re-checked the export of the compact edition of the Lean proof of RH and of GRH for Dirichlet L-functions (github.com/lsernau/grh-lean, commit `72fead10`; Lean v4.35.0, Mathlib `56a00585`): **204,583 verified · 0 unsupported · 0 rejected**, and `--compare` confirms that the five theorems prove exactly the statements of the challenge file from `propext`, `Classical.choice` and `Quot.sound` only (`compare verdict: ESTABLISHED`). Execution environment, timings and reproduction steps: [riemann_verified.en.md](riemann_verified.en.md) (日本語: [riemann_verified.md](riemann_verified.md))

### Added
- `oxilean-verify --compare <CHALLENGE.ndjson>` (with `--theorems` and `--axioms`): what `lake comparator` checks besides the kernel replay. Each target theorem must be a theorem of the input with the challenge's type and universe parameters, verified in the same run; every other declaration of the challenge must occur in the input structurally identical (binder names included, compared exactly, never by hash alone); the dependency closure of the targets may contain only permitted axioms (default `propext`, `Classical.choice`, `Quot.sound`), only verified declarations, no undeclared constant and no `unsafe` or `partial` declaration. New exit code 3: nothing rejected, but the challenge statements were not established. JSON reports gain a `compare` member
- `oxilean-verify --decl-fuel <N|2^K>` and `--decl-timeout <S|none>` override the per-declaration budget and deadline of the `--limits` preset
- `oxilean_verify::verify_stream_inspect`: `verify_stream` with each declaration handed to the callback beside its verdict. `oxilean_kernel::terms_structurally_equal`: structural equality of two terms that visits each pair of shared subterms once (what `==` decides)
- `oxilean_kernel::Reducer::whnf_core_env`: weak head normal form without unfolding the head constant (Lean's `whnf_core`)
- Kernel feature `profile-unfold` (off by default): per-declaration counts of the constants the reducer and the def-eq checker unfold and the recursors they step, printed to stderr for declarations that use a large part of their budget. A diagnostic; it changes no verdict

### Changed
- Kernel: definitional equality follows Lean's `is_def_eq_core`. Both sides are brought to weak head normal form WITHOUT unfolding the head constant, proof irrelevance is tried, and then definitions are unfolded one at a time (lazy δ reduction: the side whose head has the greater definitional height, an abbreviation before a regular definition, or both when equal — after first comparing the arguments of two applications of the same regular definition); only when neither head unfolds any more are the two compared structurally. It used to bring both sides to full weak head normal form first, which evaluated everything a definition unfolds to before anything was compared: on the compact GRH proof export, `2000000 • x` in ℝ became two million nested `Real.add`s. `exists_data._proof_1_66` took 70 s with a budget of 2^32 and a 16 GiB stack (and overflowed a 512 MiB one); it takes 72 ms under the default corpus limits. `g₂_g₃_eq_eisenstein`: 17.4 s with 2^28 → 207 ms with the default
- Kernel: proof irrelevance compares the two propositions as inferred (Lean's `is_def_eq_proof_irrel`) instead of bringing them to weak head normal form first
- Kernel: an inductive declaration closes its telescopes with the sharing-aware `subst::abstract_expr` (each shared subterm visited once per depth) instead of the inductive module's own walk, which visited a subterm once per path to it and became exponential on the large, shared field types of Mathlib-style structures. Same terms; `IsPrimeTriangle` of the GRH export: 116.5 s → 0.87 s, and the peak memory of the whole GRH check 19.7 GiB → 13.2 GiB
- Kernel: a safe declaration may use neither an `unsafe` constant nor a `partial` definition, and a partial one no unsafe constant (`check_reference_safety`, Lean's `infer_constant`); applied to every `check_constant_info` and to inductive bundles in the export replay. Lean core `Init` and Mathlib exports contain no such reference

### Fixed
- Kernel: rendering a term (`Display`, and the derived `Debug` through `Node`) writes at most `RENDER_NODE_LIMIT` (2,048) subterms and then `…`. A term is a DAG and was written as the tree it stands for: the context string of a failed `check_type` (`checking <term>`) and the `{:?}` rejection reason of the export replay ran one declaration of the GRH proof export to 24 GB before it could be reported, unbounded by the per-declaration budget or deadline
- CLI: the `oxilean` REPL ends at end of input (`oxilean < /dev/null`, an exhausted or closed pipe) instead of printing its prompt in a loop at full CPU

## [0.1.5] — 2026-11-13

### Added
- Negative fixture `ProjOutOfProp` (`tests/fixtures/lean4export/`): a definition that reads the witness out of a proof of an existential, and a closed, axiom-free proof of `False` built on that projection — two declarations Lean's own kernel rejects; expected split 5 verified · 0 unsupported · 2 rejected (exit 1)
- Positive fixture `ProjRecIndexed` (`tests/fixtures/lean4export/`): ordinary Lean — two recursive `structure`s (one nested through `List`, one recursive directly), a one-constructor family with a parameter and an index, their projections and a theorem that uses them; every declaration is one Lean's own kernel accepts; expected split 22 verified · 0 unsupported · 0 rejected (exit 0)
- Negative fixture `CtorListLie` (`tests/fixtures/lean4export/`), an export with three records edited by hand: three inductive types with two constructors whose constructor lists were cut down to the first, and four declarations that read a field out of them with a projection Lean's own kernel rejects (one of them `∀ t : Two, t = Two.mk t.0`, false of `Two.nil`); expected split 3 verified · 0 unsupported · 7 rejected (exit 1)
- Fixtures `RecRuleTruth`, `RecRuleJunk` and `RecRuleControl` (`tests/fixtures/lean4export/`), three files written by hand: a family in which one recursor rule matters, every bundle as Lean's kernel makes it (12 verified · 0 unsupported · 3 rejected, the three being declarations Lean's kernel rejects, exit 1); the same with the right-hand side of the one rule of `T.rec` changed to carry an ill-typed proof term — a negative fixture: the bundle and the seven declarations that name it or one another are refused, among them `boom : False` (7 · 0 · 8, exit 1); and an ill-typed term of the same making as the value of a theorem and of a definition, where every kernel infers its type and refuses it (3 · 0 · 2, exit 1)
- `oxilean_kernel::check_constant_infos_atomic`: checks a group of constants in order and adds them as a unit — a failure at any member takes the earlier ones out again (`check_constant_infos` leaves them). `Environment::add_constants`: adds a group only when every name is free. `oxilean_kernel::expr_util::find_mentioned_name`: the first declaration a term names — as a constant, or as the structure of a projection — for which a predicate holds, looking at each shared subterm once
- `oxilean_kernel::same_up_to_binders`: whether two terms are the same up to the names and the binder information of their binders (the equality Lean's `Expr` has; nothing is reduced). `oxilean_kernel::supplied_type_matches`: whether a type that arrived from outside is a type the kernel constructed — the same as written, or a closed term that is a type and only then definitionally equal
- Fixtures `RecNameMixedStyleTruth`, `RecNameMixedStyle` and `RecNameFlat` (`tests/fixtures/lean4export/`), three files written by hand: a mutual block as Lean's kernel makes it with records that run into the name `A.rec` (9 verified · 0 unsupported · 4 rejected, the four being declarations Lean's kernel rejects, exit 1); the same with the recursor record of `A` named with the one flat component `"A.rec"` (`«A.rec»`), which proved `False` (8 verified · 0 unsupported · 5 rejected, exit 1); and the family of `RecRuleTruth` with the record of `T.rec` named `"T.rec"` (7 verified · 0 unsupported · 8 rejected, exit 1)
- `oxilean_kernel::add_derived_family`: adds a family the kernel derived as one group, after the guard that every constant a term of it names resolves once it is in, and to the constant the derivation meant (the export replay's nested path installs through it). `oxilean_kernel::escaped_name`: a name as Lean writes it, a component that contains a `.` set in `«»`

### Changed
- BREAKING (export replay): an `inductive` record is held to the kernel's own derivation in the fields Lean's kernel computes — `isRec`, `isReflexive`, `numNested`, `all`, one `isUnsafe` flag for the whole bundle and one recursor record per type, besides `numIndices`, `cidx`, `numParams`, `numFields` and the recursors, which were compared already; on the nested path, where none of the constructor fields was looked at, all of them are. Every record is paired with the derived item of its NAME, one to one: a recursor record with the recursor Lean's kernel gives that name (`T.rec`; on the nested path `<first type>.rec_<k>` for the `k`-th auxiliary type, where the pairing used to go by the constructors a recursor's rules fire on), a rule with the constructor at its place, a constructor record with the entry of its name in its type's list. A file that differs is rejected with the field named (`the file says isRec = false and the kernel derives true from the declaration`). An export written by lean4export is unaffected: all 57,277 declarations of Lean core `Init` and every committed fixture replay as before. A program that WRITES export files must write what Lean's kernel computes
- BREAKING (export replay): a declaration that mentions a name of a rejected record — as a constant or as the structure of a projection — is rejected as `depends on rejected declaration` whether or not a constant of that name is in the environment, and one that mentions a name of an unsupported record is deferred the same way; a record that declares such a name again is rejected (`declares '…' again`)
- BREAKING (kernel): `is_rec` and `is_reflexive` of a family derived by `check_and_derive_family` / `add_inductive_family` are computed as Lean's kernel computes them — for the family as a whole, from the constructor types as written: a family is recursive when a binder type of a constructor names a type of the family, reflexive when such a binder type is written as a function type. The previous reading classified a field after reducing its type: a field of type `K T`, where the definition `K` drops its argument, did not make the family recursive (Lean: recursive), and a field of type `F T`, where `F T` unfolds to `Nat → T`, made it reflexive (Lean: not). Measured on Lean 4 v4.32.0-rc1 with declarations handed to its kernel directly; the recursors are derived as before
- BREAKING (kernel): a theorem states a proposition. `check_declaration` and `check_constant_info` refuse a theorem whose type is not in `Prop` (`type of theorem 't' is not a proposition`), as Lean's kernel does; the sort of the type is compared with `Sort 0` up to the equivalence of universe levels
- BREAKING (kernel): `Environment::add_quot` requires the `Eq` the quotient primitives assume — one universe parameter, the type `{α : Sort u} → α → α → Prop`, one constructor with one universe parameter and the type `{α : Sort u} → (a : α) → @Eq α a a` — compared as Lean's kernel compares them (up to binder names and binder information; the constructor's name and the split into parameters and indices are not looked at). It asked for an inductive type in `Prop` with one constructor
- BREAKING (kernel): an inductive declaration is read as Lean's kernel reads it. An index of a constructor's result, or of a recursive field, must not mention a type of the family; the parameters of an inductive type and of a constructor, and a constructor's fields and result, are the binders and the application of the type AS WRITTEN (a type's indices and its sort may still be behind a definition). `check_and_derive_family` / `add_inductive_family` used to unfold definitions to find all of them
- BREAKING (kernel): `Nat.pred`, `Nat.blt`, `Nat.log2`, `String.length`, `String.append` and `String.beq` are computed on literals only in an environment that declares them as the kernel's own primitives (`Environment::has_literal_primitives`, set by `init_builtin_env`). In any other environment — every environment replayed from an export — a constant of one of these names reduces by what the environment declares for it. Lean's own literal extension (`Nat.succ`, `Nat.add`, `sub`, `mul`, `div`, `mod`, `gcd`, `beq`, `ble`, `land`, `lor`, `xor`, `shiftLeft`, `shiftRight`, `pow`) is computed by name in every environment, as Lean's kernel computes it. All 57,277 declarations of Lean core `Init` replay as before
- BREAKING (export replay): a second `quot` record for a quotient primitive that an earlier `quot` record of the file declared is rejected (`declares 'Quot' again`), like a second record of any other name
- BREAKING (kernel): a recursor is not checked, it is derived. `check_constant_info` (and `check_constant_infos_atomic`) on a `ConstantInfo::Recursor` adds the recursor the KERNEL derives for the family — its type, its rules, its counts, its `k` flag — under the supplied name and universe parameter names, and no longer the supplied declaration. The supplied type and each supplied rule right-hand side are compared with the derived ones as written (up to the names and the binder information of binders) and, when they are not the same as written, type-checked — the type must be a type, a right-hand side must have the type of the derived one — before they are compared by definitional equality; they used to be compared by definitional equality alone, and installed. `verify_nested_bundle` compares the same way and returns the derived recursors under the exported universe parameter names. All 57,277 declarations of Lean core `Init` and every committed fixture replay as before
- BREAKING (kernel): the types of an inductive block are checked before any of them is a constant, as in Lean's kernel: `check_and_derive_family` / `add_inductive_family` refuse a block in which the type of a type mentions a type of the block (`the type of inductive type 'A' mentions a type of the block being declared`). They were checked in a working environment that already held them
- BREAKING (kernel): `verify_nested_bundle` requires the family the nested derivation returns to be the declared one — every declared type and constructor type as written — and refuses a declaration that names an auxiliary type of its own nesting (`T._nested_<k>`)
- BREAKING (export replay): the type of a `quot` record and the type of the axiom `Quot.sound` are compared with the kernel's canonical types as written and, failing that, type-checked before they are compared by definitional equality (`oxilean_kernel::supplied_type_matches`)
- BREAKING (export replay): a recursor record is accepted only under the name Lean's kernel gives the recursor — `T.rec`, the component `rec` under the name of a type `T` of the bundle, or `<first type>.rec_<k>` for the `k`-th auxiliary type of a nested declaration — and a record under any other name rejects its bundle with the name expected (`recursor record '«T.rec»' of inductive bundle 'T' is not named as Lean's kernel names a recursor of this declaration: the recursor of 'T' is 'T.rec', the component 'rec' under 'T'`). The kernel derives a family's recursors in the style of the record it checks — Lean's hierarchical `T.rec`, or the one flat component `"T.rec"` that this kernel's own tests write — and the rules of a mutual or nested family call the sibling recursors by name. A record named after no type of its family, which the kernel refused as `not named after a type of its family`, is now refused by this rule first. No recursor record of an export lean4export wrote is named otherwise: 0 of the 610 of Lean core `Init`, the 68 of the embedded prelude and the 66 of each `theorem-uint32` environment
- BREAKING (kernel): `check_constant_infos_atomic` holds the recursors it installed — the kernel's derivations — to the names they mention: every constant a derived recursor's type or rule names must resolve in the environment as the group leaves it, a name the derivation gives a recursor or a type of the family (a sibling recursor a rule calls) must be that constant of the family, and a group that fails is taken out again (`the recursor '«A.rec»' the kernel derived names '«C.rec»': it is not in the environment after the install; the bundle is not installed`). A group whose recursor records mix the two naming styles is refused. `Environment::add_quot` holds the canonical types of the quotient primitives to the same rule (they name the four primitives and the `Eq` it examined)

### Known differences from Lean's kernel
- Safety. The kernel reads neither `isUnsafe` nor a definition's `safety`: every declaration is checked by the rules of a safe one, so nothing is relaxed for a flag (an unsafe inductive with a non-positive occurrence and an unsafe or partial definition that refers to itself, which Lean accepts as such, are rejected). The other direction is not checked: a safe declaration that uses an unsafe or a partial one, which Lean's kernel refuses, is verified — a difference in which declarations may be used where, not a declaration verified against the typing rules
- A theorem whose type lives in a universe that is zero only after normalisation and has no parameter (`Sort (max 0 0)`, a level no Lean elaborator writes) is accepted; Lean's kernel compares that level with `0` as written and refuses the theorem, while it accepts the same statement as a definition
- A string literal is also read against `String.mk` when `String` is declared as the one-constructor type Lean had before the `String.ofList` representation; the kernel of Lean 4 v4.32 knows only `String.ofList`
- Stricter than Lean: a `quot` record is refused when a constant named `Quot` (or `Quot.mk`, `Quot.lift`, `Quot.ind`) is already declared, where Lean's kernel replaces the constant; and a nested inductive `T` is refused when the file declares a constant under this kernel's auxiliary name `T._nested_<k>`
- A recursor record that is not, as written, the recursor Lean's kernel derives, but is well typed and definitionally equal to it (a rule whose right-hand side is the kernel's up to beta, up to proof irrelevance between two well-typed proofs, or up to eta; a type with a level written in an equivalent form, `max v u` for `max u v`; a record whose universe parameter names are exchanged consistently — the record's universe parameter names are taken before the comparison), is accepted; what is installed is the kernel's own recursor either way, so no later declaration is judged differently. A comparison as written alone is not available: this kernel's derivation keeps a parameter's type as declared where Lean's kernel writes `γ : outParam (Type w)` as `γ : Type w`, so 98 of the 610 recursors of Lean core `Init` are this kernel's only up to definitional equality
- Older than 0.1.5, open (the same on 0.1.4), completeness: a universe-polymorphic nested inductive (`NU.{u} : Type u` with `mk : LU.{u} NU.{u} → NU.{u}`) is rejected (`universe parameter count mismatch for NU._nested_0: expected 1, got 0`), where Lean's kernel accepts it — the auxiliary type of the nesting is referred to without the family's universe parameters; and the nested shape `List T → Option (List T) → T` is rejected (0.1.4: `exported recursor 'T.rec' does not match the kernel-derived nested recursor`; this build: `'T.mk' is not declared with the type the kernel derives for it (a declaration must not name an auxiliary type of its own nesting)`, a message that does not fit: the declaration names no auxiliary type, the occurrence `List T` met again inside `Option (List T)` is specialized to the auxiliary type of the first one, so restoring it does not give the declared constructor type back), while `Option (List T) → List T → T` and `Option (List T) → T` verify; and a container met a second time inside the auxiliary copy of another (`T | mk : List T → Arr T → T` with `Arr α | mk : List α → Arr α`) gets a second auxiliary type, so four recursors are derived where Lean's kernel derives three and the bundle is rejected (C25 in `TODO_VERIFY.md`)
- Older than 0.1.5, open: a record that declares a name Lean's kernel gives a constant of a bundle this replay refused verifies when the bundle's own record spelled the name otherwise. In `RecNameMixedStyle` the bundle of `A` is refused (its record is `«A.rec»`), nothing of it is installed, and the later `def A.rec` is checked as the definition of a free name and verifies; Lean's replay, which keeps the kernel's own constants for the declaration, finds `A.rec` taken. The definition is well typed and every record that names the bundle is refused, so nothing false follows; 0.1.3 and 0.1.4 verify it too
- Older than 0.1.5, open: universe levels are compared by a decision of their equivalence (equal under every assignment of the parameters), where Lean's kernel compares normal forms, which do not identify every two equivalent levels. `Type (imax (max v w) (max w v))` and `Type (max v w)` are one type here and two for Lean's kernel, so a definition that needs them equal verifies here and is refused by Lean's (`declaration type mismatch`). The two levels are equal under every assignment, so nothing false follows; 0.1.3 and 0.1.4 verify it too

### Fixed
- Wrong accept: a recursor record was installed after a comparison by definitional equality alone. The kernel compared an exported recursor's type and rule right-hand sides with the ones it derives by `is_def_eq` and then added the EXPORTED recursor; neither term was ever type-checked. Proof irrelevance equates two terms whose types — read off their heads, without checking the arguments — are the same proposition, so a rule whose right-hand side carries an ill-typed proof term passed, and at a constructor iota reduced through that term to another value. For `T | mk : (b : B) → P b → T` with the rule `fun motive mk b h => mk b (B.rec (motive := fun x => P x) (P.mk B.f) (P.mk B.f) b)`, `T.rec` took `T.mk B.t (P.mk B.t)` to `mk B.t (P.mk B.f)`: `B.f = B.t` and a closed proof of `False` from no axiom verified. The same in a mutual block; and through the recursor's TYPE in a family with a proof index (`Q : (b : B) → P b → Type`, the conclusion `motive b a t` written with the ill-typed term for `a`). On the nested path the derived recursors were installed already, and the exported ones were compared the same unchecked way (a bundle verified whose record was not the kernel's). The recursor the kernel derives is now what is installed on both paths; the exported one is compared with it as written, or type-checked first and then by definitional equality, and dropped (fixtures `RecRuleTruth` / `RecRuleJunk` / `RecRuleControl`)
- Wrong accept: a mutual block whose type mentions a type of the same block (`mutual inductive C : Type …; inductive A : C → Type …`, `C` listed first, the two recursors written as for an ordinary mutual family) verified; Lean's kernel checks the types of a block before any of them is declared and refuses it ("unknown constant 'C'")
- Wrong accept: on the nested path, a constructor record that names this kernel's auxiliary type of the nesting (`b : T._nested_0 → T` beside `a : List T → T`) verified, and the family was installed with `b : List T → T`; Lean's kernel refuses the declaration ("unknown constant")
- Wrong accept (of a record, with no effect on the environment): a `quot` record whose type is ill typed and reduces to the canonical one verified
- Wrong accept: a recursor record was not tied to its type. The kernel compared an exported recursor with ANY derived recursor of the family, and the replay counted the records: in a mutual block the record of `B.rec` could be a copy of `A.rec` under `B.rec`'s name, or the two names exchanged, and a declaration that applies `B.rec` to an `A` then verified; on the nested path a record was paired with the derived recursor whose rules fire on the same constructors and gave it its name, so two recursors could be exchanged throughout a bundle; a recursor's rules were looked up by constructor name, in any order. Each record is now compared with the derived recursor of its own name, rule by rule in the constructors' order
- Wrong accept: a theorem whose type is not a proposition (`theorem t : Nat := 5`, `theorem t : Type := Nat`) verified; Lean's kernel refuses both
- Wrong accept: the quotient primitives were installed over any one-constructor `Eq` in `Prop`. With `Eq.refl : (a b : α) → Eq a b`, with a unary `Eq`, with an `Eq` over `Type u` only or with two universe parameters, the four `quot` records and everything built on them verified; Lean's kernel refuses to initialise quotients over each of these
- Wrong accept: an inductive type that occurs in an index of its own constructor verified, with the recursor the derivation gives for it supplied in the file. `inductive I : Prop → Prop | mk : I (I True → False)` passes every other condition and is inconsistent with propositional extensionality; Lean's kernel refuses the declaration ("invalid return type"), and a recursive field at such an index ("non valid occurrence")
- Wrong accept: an inductive declaration whose parameters, constructor fields or constructor result are reached only by unfolding a definition (`T : Fam` with one parameter for `Fam := Nat → Type`; `mk : Id T`; `mk : Fn T`) verified, with matching records; Lean's kernel reads these off the types as written and refuses each
- Wrong accept: in a replayed file, a constant named `Nat.pred`, `Nat.blt`, `Nat.log2`, `String.length`, `String.append` or `String.beq` was computed on literals by the reducer's rule for the builtin environment's operation of that name, whatever the file declared — an axiom, or a definition that does something else. `Nat.pred 5 = 4` checked by `Eq.refl` in a file whose `Nat.pred` is the identity (and `Nat.pred 5 = 5`, true there, did not); with `∀ n, Nat.pred n = n` by the definition that is a closed proof of `5 = 4`. Lean's kernel computes none of the six by name
- Wrong accept: a second `quot` record for a primitive verified (and was counted as one more verified declaration)
- Wrong accept: a projection out of a proof of a proposition into data type-checked. `h.1` for `h : ∃ n : Nat, True` (`Expr.proj Exists 0 h`) was given the type `Nat`; any two proofs of the existential being definitionally equal, so were their witnesses, and `0 = 1` followed from `⟨0, _⟩` and `⟨1, _⟩` — a closed proof of `False` without an axiom was reported verified. The kernel now has the side condition of Lean's `infer_proj`: when the structure's type is a proposition, the projected field's type must be a proposition, and so must the type of every earlier field a later field's type depends on. Both inference paths apply it (`TypeChecker`'s and the def-eq checker's own); structures in `Type`, proof fields of a proposition (`And`) and a proof field after a data field it does not depend on are unaffected
- Wrong reject: a projection out of a recursive or an indexed one-constructor inductive was refused (`invalid projection: … is not structure-like`), so every declaration that mentions a field of an ordinary recursive `structure` — `structure Tree where label : Nat; kids : List Tree`, and its generated `Tree.label` / `Tree.kids` — was reported rejected, with everything that depends on it (present in the published 0.1.3 and 0.1.4; a completeness bug, never a wrong accept). The kernel asked of a projection's inductive type the condition of structure eta: one constructor, no indices, not recursive. Lean's `infer_proj` asks for exactly one constructor and nothing more; the operand's type is the inductive applied to its parameters and its indices, and only the parameters instantiate the constructor's telescope. The rule now stands once, in `infer::proj_target`, and both inference paths go through it (`TypeChecker`'s and the def-eq checker's own). Structure eta, eta inside iota and unit-like equality keep the narrower condition, as in Lean: `s = S.mk s.0 s.1` still does not hold by definition for a recursive or an indexed `S`. The side condition on propositions (above) reads the sort of the operand's type past its indices, so data out of an indexed or a recursive proposition is refused as before. Measured against Lean 4 v4.32.0-rc1 on 127 probe declarations, each judged by Lean's kernel (54 of them rejected): Lean's verdict on 125, no wrong accept, and 2 reported unsupported as before (they depend on a parameterised nested inductive); on Lean's core `Init` (57,277 declarations) every declaration verifies, as before
- Wrong accept: a rejected inductive bundle stayed half installed. The export replay checked a bundle against the kernel's derivation and then added the exported types, constructors and recursors one by one; a member refused late — a constructor the type does not list, a wrong field count, a recursor that is not the derived one — left the members before it in the environment, and the cascade to dependents only followed a constant that was missing. A file whose `ctors` list names one of a type's two constructors therefore left a ONE-constructor type behind, and a projection out of it, and structure eta on it (`∀ t : Two, t = Two.mk t.0` by `rfl`, false of the other constructor), verified; a declaration that names only the type of a bundle refused at a constructor verified as well. A bundle is now added whole or not at all (`check_constant_infos_atomic`; the kernel-derived family of a nested inductive through `Environment::add_constants`), every name of a failed record joins the rejected set, and a declaration that mentions such a name is rejected before the kernel sees it. The module documentation of the replay had said "a failing bundle installs nothing" all along
- Wrong accept: `isRec` was taken from the file. The export replay installed the exported `InductiveVal` with its own `isRec`, the flag `is_structure_like` reads. A recursive one-constructor type whose record says `isRec: false` got structure eta, eta inside iota and unit-like equality: `∀ s : Str, s = Str.cons s.0 s.1` by `rfl` and a recursor application stuck on a variable both verified, which Lean's kernel rejects. `isRec`, `isReflexive`, `numNested`, `all` and the `isUnsafe` flags of a bundle are now compared with the kernel's derivation, and on the nested path `numIndices` and every constructor field as well (the path installed the derived family and never looked at the file's)
- Wrong accept: a recursor record under a name Lean's kernel never gives. The kernel derived a family's recursors in the style of the record it was asked about — hierarchical `A.rec`, or the one flat component `"A.rec"` — and the rules of a mutual family call the siblings by those names. A bundle whose record of `A.rec` was flat and whose record of `C.rec` was Lean's was installed with a `C.rec` whose rule called a hierarchical `A.rec` and an `«A.rec»` whose rule called `«C.rec»`, neither installed; a later definition of `A.rec` answered the call, a term of type `P B.t` reduced to a proof of `P B.f`, and `boom : False` verified (fixture `RecNameMixedStyle`). A single type's record under the flat name was installed under it, and the declarations that name Lean's `T.rec` were refused (fixture `RecNameFlat`). Lean's kernel takes no recursor from its input and names every recursor `T.rec`; the export replay now accepts only those names, and where the export replay installs a bundle (`check_constant_infos_atomic`, `add_derived_family`) the kernel holds every name an installed recursor mentions to the installed family (`add_inductive_family`, which adds a derivation one constant at a time, is neither atomic nor guarded)

### Security
- **Wrong accept in the published 0.1.3 and 0.1.4**: `oxilean-verify` reported as verified a closed, axiom-free proof of `False` that goes through a projection out of a proposition; Lean's kernel and `leanchecker` reject it (see Fixed; fixture `ProjOutOfProp`). Reachable from any lean4export file that carries such a projection: Lean's kernel refuses the declaration, so it gets into an environment only when added with `debug.skipKernelTC` (or written into the export by hand) — the case an independent checker exists for. Upgrading is recommended
- **Wrong accept in the published 0.1.3 and 0.1.4, from an export that was edited by hand**: a bundle `oxilean-verify` reported as REJECTED stayed half installed, and declarations that Lean's kernel rejects were reported verified against the half — a projection out of a two-constructor type and a false eta equation on it (see Fixed; fixture `CtorListLie`: 5 verified · 0 unsupported · 5 rejected on both releases, where 3 · 0 · 7 is right). The run still exits 1, because the bundle itself is rejected; a consumer that reads the verdict of one declaration out of the report is told `verified` for it. Not reachable from a file lean4export wrote: Lean's kernel builds a bundle's constructor list, counts and recursors itself. Measured on both releases; earlier versions were not measured
- **Wrong accept in the published 0.1.3 and 0.1.4, from an export that was edited by hand**: with `isRec: false` written into the record of a recursive one-constructor type, `oxilean-verify` reported the type and two declarations Lean's kernel rejects as verified (structure eta, and a recursor application stuck on a variable; see Fixed), exit 0 when the file holds nothing else that is rejected. Not reachable from a file lean4export wrote. Measured on both releases; earlier versions were not measured
- **Wrong accept in the published 0.1.3 and 0.1.4, from an export that was edited by hand**: `oxilean-verify` reported as verified a closed, axiom-free proof of `False` that goes through a recursor rule (or through a recursor's type) carrying an ill-typed proof term; the recursor record was accepted by definitional equality alone and then installed (see Fixed; fixture `RecRuleJunk`: 14 verified · 0 unsupported · 1 rejected on both releases, with `boom : False` among the verified and an honest theorem the one rejected, where 7 · 0 · 8 is right). Not reachable from a file lean4export wrote: Lean's kernel derives every recursor itself, and the ill-typed term is refused wherever a kernel infers its type (fixture `RecRuleControl`). Measured on both releases; earlier versions were not measured. Upgrading is recommended
- **Two more wrong accepts that need a hand-made export**: a mutual block whose type mentions a type of the block (measured on 0.1.3 and 0.1.4), and a nested inductive whose constructor record names this kernel's auxiliary type (measured on 0.1.4; 0.1.3 does not replay nested inductives). Lean's kernel refuses both declarations ("unknown constant"); no proof of `False` was built on either
- **Wrong accept in the published 0.1.3 and 0.1.4, from an export that was edited by hand**: `oxilean-verify` reported as verified a closed, axiom-free proof of `False` built on a mutual bundle whose recursor records were named in two styles — one of them the flat `"A.rec"`, which Lean's kernel never gives — or with one recursor record of a mutual bundle missing, and a later definition of the hierarchical `A.rec` that the installed `C.rec`'s rule called (see Fixed; fixture `RecNameMixedStyle`: 13 verified · 0 unsupported · 0 rejected, exit 0, on 0.1.3 and 0.1.4; 8 · 0 · 5, exit 1, now. With the record of `A.rec` dropped from the same file instead of renamed, 0.1.3, 0.1.4 and the 0.1.5 tree before these changes report the same 13 · 0 · 0, exit 0, `boom` among the verified; now 8 · 0 · 5, exit 1, the bundle refused for `1 recursor record(s) for 2 type(s)`)
- **Wrong accepts in the published 0.1.4 that need a hand-made export** (found by listing what Lean's kernel checks when a declaration is added and probing each condition; every reproducer was judged by Lean 4 v4.32.0-rc1's own kernel, the file replayed into an empty environment): a recursor record under a sibling's name; a theorem whose type is not a proposition (also reachable from Lean with `debug.skipKernelTC`); quotients over a misshapen `Eq`; an inductive type in an index of its own constructor (inconsistent with propositional extensionality); parameters, fields or a constructor result behind a definition; a file's own `Nat.pred` / `Nat.blt` / `Nat.log2` / `String.length` / `String.append` / `String.beq` computed by the reducer's rule (a closed proof of `5 = 4` from a file that defines `Nat.pred` as the identity); a second `quot` record (see Fixed). None is reachable from a file lean4export wrote of an environment Lean's kernel checked — Lean refuses these declarations, computes a bundle's records itself, and defines the six operations as the reducer's rules do. Measured on 0.1.4; 0.1.3 was measured on the recursor, theorem, quotient, index and literal reproducers (the same answers)

## [0.1.4] — 2026-11-12

**Lean core `Init` now verifies in full, in 34 seconds.** Nested inductives such as `Lean.Syntax` are supported (a family without parameters; see Added for the shapes that are not), the kernel works on terms as they are shared (and charges its per-declaration budget the same way), and terms carry their hash: over all 57,277 declarations of Lean 4 core's `Init` export, **57,277 verified · 0 unsupported · 0 rejected in 34 s** (0.1.3: 35,424 · 21,853 · 0 in 8 m 28 s, same machine). A 28,832-declaration Mathlib slice reports 27,523 verified · 1,309 unsupported · 0 rejected. Three kernel fixes ship with it, for bugs that are all present in the published 0.1.3; two wrong accepts (the K-like one and an open-term accept through the Rust API) make **upgrading recommended — see Security.** The MSRV is now an honest 1.89, and a hygiene pass removes `unwrap`/`expect` outside tests across the workspace. Workspace tests: 33,733 passed, 746 skipped (cargo nextest, all features, macOS); the tree before the release-prep fixes (33,727 tests) also passed on Linux.

### Added

#### Nested inductives
- Nested-to-mutual inductive elaboration (C10): a nested inductive such as `Lean.Syntax` (nested through `Array`/`List`) is specialised into an auxiliary mutual family, recursors are derived and restored over the real container, and every exported recursor is re-verified by def-eq, never trusted. On `Init`, verified rises 35,424 → 47,119 with 0 rejected (`b3c17f8`, `b3adf3f`). Scope: a family with no parameters, nested through a container that is not part of a mutual block. A nested inductive with parameters, or one nested through a mutual container, is still reported `unsupported` (`nested inductives`); and three shapes Lean's kernel accepts are rejected — a container met a second time inside another container (C25), a universe-polymorphic family (C28), and `List T` before `Option (List T)` (C29; all three in `TODO_VERIFY.md`)

#### Resource limits for small stacks (off by default)
- `oxilean_kernel::fuel::set_reduction_nesting_limit` / `reduction_nesting_limit` and `fuel::set_term_depth_limit` / `term_depth_limit` (plus `term_depth_limit_hit`): cap nested reductions and term depth for a caller with a small stack; a declaration over either limit is `unsupported` by name (new `resource limit exceeded: term depth`), never a verdict
- New `term-depth` Cargo feature on `oxilean-kernel`, `oxilean-export` and `oxilean-verify`, so the term-depth limit also covers terms built during checking
- `oxilean_export::TERM_DEPTH_LIMIT`; `oxilean-verify-wasm` sets both limits and exposes `reduction_nesting_limit()` / `term_depth_limit()` (a browser gives a module about a megabyte of stack)
- `expr::REBUILD_COST_MAX`: `rebuild_cost` saturates at 2^29 − 1, the word being shared with three flags (free variable, universe parameter, universe metavariable)

#### Test fixtures (`tests/fixtures/lean4export/`)
- Positive fixtures `CongruenceFirst`, `DeepTerm`, `NestedReduction`, `SharedSubterms`, `QuotPartialApp`, `ReductionChain` and `Syntax` (nested inductive), each exercising one of the fixes and performance changes below
- Negative fixture `KGuardCollision`: a declaration Lean's own kernel rejects; expected split 3 verified · 0 unsupported · 1 rejected (exit 1)

#### Release tooling
- `deny.toml` at the workspace root with the COOLJAPAN banned-crate list; `cargo deny check bans` passes

### Changed

#### Breaking changes
- BREAKING: `Node::rc()` is removed, replaced by `Node::as_ptr()` and `Node::ptr_eq()`. A `Node` no longer holds an `Rc<Expr>`; the cached facts (loose-bound-variable range, rebuild cost, hash) moved into the shared allocation. What `Expr` writes to a `Hasher` differs from 0.1.3; `Debug` output does not
- BREAKING: `StackCalc::{add, sub, mul}` return `Option<i64>` instead of panicking on a stack of fewer than two values, leaving the stack unchanged on failure (34 compiled copies; reachable as `oxilean_kernel::StackCalc`) (`4f99762`)
- BREAKING: the per-declaration budget constants keep their values (2^24 default, 2^26 corpus) but change unit: a unit is now one subterm a term builder reaches (shared or rebuilt), not a cloned tree node
- BREAKING: `check_constant_info` and the inductive-family entry points reject a type, value or recursor rule that is not a closed term (free variable or loose bound variable), as Lean's kernel does

#### Performance (two passes, 2026-11-11)
- `Init` goes from 31 m 51 s to 3 m 58 s after the first pass and to **34 s** after the second; the Mathlib slice from 5 m 50 s to 43 s and then to 11 s (verified 25,690 → 27,523)
- Terms carry their hash: `Name`, `Level` and every shared subterm store a structural hash computed once at construction, so cache lookups no longer walk their keys (55% of a profiled Mathlib replay)
- Pairs of terms are ordered by hash instead of by formatting both as text (27% of the same profile)
- A local's type is dropped when its binder closes, instead of being kept for every binder opened while checking a declaration
- Terms are walked as they are shared: substitution, lifting, abstraction and universe instantiation build a shared subterm once per walk, the reduction cache keeps terms of any size, and type inference remembers what it has typed. The 632 `Init` declarations that ran out of budget, and the 9,512 behind them, now verify
- `f a ≡ f b` from `a ≡ b`: two applications of one definition are compared argument by argument before the definition is unfolded, as in Lean's lazy delta reduction
- Memory: peak live heap on `Init` 2,723 MB → 2,458 MB → 995 MB (Mathlib slice 1,349 MB → 419 MB); `Expr` is 40 bytes where it was 64
- Differential vs lean4lean (`779c51f`) on `Init.Prelude`: **0 disagreements** across 1,976 joined names; net of start-up, oxilean-verify takes 1.1× lean4lean's time (it was 4.3×)
- Kernel in a Tab artifact: 168,775 B gzip / 427,912 B raw (0.1.3: 147,336 B gzip); in node 26 it replays `Init` and the Mathlib slice with the native verdicts, declaration for declaration

#### Structural sharing, Stage F
- `Name`/`Level` become Rc-newtypes with interning (`e1a11c8`): whole-value and prefix sharing collapse per-`Const` name duplication. Memory-only; no verdict moved

#### Hygiene
- `cargo formal check --layer hygiene` findings: kernel 297 → 19, workspace 346 → 68 (`930c328`, `4f99762`); `unwrap`/`expect` outside tests are removed by construction (let-else, slice patterns, invariants moved into types), and 14 `unsafe` sites gain a `SAFETY:` comment while 9 go away
- The hygiene commits add 126 + 212 tests and remove none (the kernel's suite went 3,512 → 3,655 in that commit; it has 3,742 at release)

#### Toolchain and dependencies
- MSRV bumped from 1.70 to 1.89 (`rust-version` in `[workspace.package]`): 1.70 never actually built, since the locked dependencies already required 1.89. The 202 clippy suggestions unlocked at the new MSRV (`is_multiple_of`, `div_ceil`, `repeat_n`, `is_none_or`, …) are applied
- `oxiz-solver` / `oxiz-math` 0.2.3 → 0.3.4, `oxiarc-deflate` 0.3.6 → 0.4.2, `oxicode` 0.2.4 → 0.2.6

#### Release preparation
- Workspace dependency policy: `clap`, `serde`, `serde-wasm-bindgen`, `anyhow`, `tempfile`, `criterion` and `getrandom` (0.3 and 0.4, the wasm32 `wasm_js` shims) are declared once in `[workspace.dependencies]`; minimum requirements are raised to the versions already resolved (`wasm-bindgen` 0.2.130, `js-sys` 0.3.107, `proptest` 1.12.0). The resolved dependency graph is unchanged (checked with `cargo metadata`)
- Unused dependencies removed: `oxilean-kernel` from `oxilean-build` and `oxilean-lint`; `lazy_static` from `oxilean-elab`; `serde_json` and `js-sys` from `oxilean-wasm` (and from its `wasm` feature); dev-dependencies `proptest` (`oxilean-export`) and `tempfile` (`oxilake`). `oxilean-elab`'s dev-dependency on `oxilean-std` is now path-only
- `oxilean-verify-wasm` is marked `publish = false`: it was never published to crates.io and is the wasm-pack artifact behind `web/verify-demo`
- `web/verify-demo/pkg` rebuilt for 0.1.4: 168,785 B gzip, 427,914 B raw, 41 exports (badge 165 KB)
- `oxilean-verify --help` now states that `--limits corpus` also arms the 30 s per-declaration wall-clock deadline
- Gate and build scripts run on macOS: `web/scripts/size-gate.sh`, `scripts/gate-demo-smoke.sh`, `scripts/regen-corpus.sh` and `web/verify-demo/build.sh` no longer use GNU `stat -c`; `scripts/bench-verify.sh` falls back to `sysctl -n hw.ncpu`
- User docs (`docs/USER_GUIDE.md`, `docs/FAQ.md`, `docs/TUTORIAL.md`) brought up to 0.1.4: version strings, sizes, Mathlib figures aligned with the README, and the environment-variable section corrected to what the binary reads

### Fixed
- `oxilean --help`, `-h`, `--version` and `-V` were treated as file names (`Failed to read file --help`, exit 1); they now print the help or the version and exit 0 (`-v` stays `--verbose`). `oxilean version` no longer prints the stale `Kernel SLOC: ~2,600` line; it prints `Kernel: zero external dependencies, #![forbid(unsafe_code)]`
- Wrong accept: K-like reduction checked its side condition in a nested checker that reused free-variable ids already handed out, so a bound variable could be identified with an outer local; a theorem Lean's kernel rejects was reported verified. It is now rejected and kept as the negative fixture `KGuardCollision`
- Wrong reject on point-free quotient maps: a head that reduced to a partial application lost its outer arguments, so `Quot.lift` (or a recursor) on such a major premise looked stuck (Mathlib's `Quot.map` / `Quotient.map'`, e.g. `AddCon.addGroup`, `Con.group`, `FreeGroup.instGroup`)
- Wrong reject on long reductions: a head-reduction chain was cut off at 10,000 steps and the unfinished term compared as a normal form; a declaration failing after the cap fired is now checked again with the cap lifted, under the per-declaration budget. Any other truncated reduction is reported `unsupported` (`resource limit exceeded: reduction depth or step limit`), never `rejected`. On the Mathlib slice, rejected goes 27 → 0
- `oxilean-doc` panicked at startup in every debug build (clap named a subcommand in `required_unless_present`) and the release build rejected `multi`; it now uses `subcommand_negates_reqs` with a required input (`930c328`)
- `SimpleLruCache::put` (five kernel copies) is unwind-safe: a panicking `Clone`, `Hash`, `Eq` or `Drop` can no longer leave the order list shorter than the keys (`4f99762`)

### Security
- **Wrong accept in the published 0.1.3**: K-like reduction could report as verified a theorem that Lean's kernel and `leanchecker` both reject (see Fixed). Upgrading is recommended
- **Open-term accept in the published 0.1.3**: through the Rust API, `fun (x : F) => FVar 1` was accepted as a proof of `F → F` and stored with the free variable in it; declarations must now be closed terms. `oxilean-verify` was never exposed (no export can spell a free variable), but a caller building declarations through the API was. Upgrading is recommended
- Unsound paths reachable from safe code are closed (`930c328`): `oxilean-elab` `validate_locals` (a transmuted `&str` of a per-iteration `String` used as a `HashMap` key; a use-after-free under Miri), `oxilean-runtime` `ThunkVec::get` (a `mem::zeroed::<T>()` placeholder), and `ArenaAllocator::alloc_bytes` (`size + align - 1` overflow)
- The `# Safety` contract of `PoolAllocator::deallocate` is tightened to exclude `reset` and `clear` (allocate → clear → deallocate was a use-after-free under Miri)

## [0.1.3] — 2026-07-16

Independent Lean 4 proof checker ("Kernel in a Tab"): oxilean-export NDJSON v3.1.0 reader, oxilean-verify three-bucket streaming CLI, oxilean-verify-wasm (144 KB gzip) + web/verify-demo static demo, BigNat arbitrary-precision literals, quotient and struct-eta soundness overhaul, re-derived recursors, complete universe-level definitional equality, CI/TCB gates, and fuzz infrastructure.

**First full-corpus result** — over **all 57,277 declarations** of Lean 4 core's `Init` export (v4.32.0-rc1, 345 MB NDJSON): **35,223 verified · 22,054 unsupported (named buckets) · 0 rejected** (exit 0). Every declaration got exactly one verdict; nothing was skipped silently. The unsupported bucket is dominated by a single root cause — nested inductives (`Lean.Syntax`), whose dependency cascade accounts for 98.9% of it. Overall throughput 11.8 decls/s (1 h 20 m 44 s wall, 96% CPU, peak RSS 9.98 GiB inside a 12 GiB memory cage on a 14 GiB machine) — far outside the 5×-of-lean4lean budget; root cause (unshared kernel `Expr`) and its fix (structural sharing) shipped in this same release — see **Changed → Structural sharing** below, which brings the same corpus to 11 m 28 s and 35,424 verified. Full report: `docs/reports/2026-07-15-lean-core-init.md`.

**Differential harness vs lean4lean** — on Lean core `Init.Prelude`, the harness first surfaced 20 real disagreements (all false rejections of multi-constructor `*.noConfusion`, one systematic kernel bug); after the C15 fix the re-run joins at **0 disagreements** across 1,987 declarations. See `verify/differential/RESULTS-2026-07-12.md`.

### Added

#### oxilean-export — lean4export NDJSON v3.1.0 reader
- New `oxilean-export` crate: zero-external-dependency, `#![forbid(unsafe_code)]` NDJSON v3 reader and replay engine for lean4export files (`dfe640c`, `b8d9bfd`, `ac81989`)
- Budgeted index-node reader with memory limits; supports inductive families, quotients, recursor verification, `Limits` corpus preset
- Fuzz target for the reader (`G9` partial — wired in Wave 3b)

#### oxilean-verify — streaming three-bucket proof checker CLI
- New `oxilean-verify` crate and binary: independent streaming checker emitting exactly `verified` / `unsupported (named feature)` / `rejected` per declaration; exits non-zero on any `rejected` verdict (the alarm) (`dbad39b`, `4ff55fa`)
- Hand-rolled JSON report output — no serde in the TCB; `--limits` flag for corpus-scale runs
- `docs/VERIFY.md`: three-bucket schema, exit codes, JSON report format, lean4export pins, unsupported-feature list

#### oxilean-verify-wasm — Kernel in a Tab (144 KB gzip)
- New `oxilean-verify-wasm` cdylib: kernel + export + verify + wasm-bindgen + js-sys ONLY; `wasm-bindgen` non-optional (DCE-regression class structurally impossible) (`bab8552`)
- Streaming JS API: `VerifySession::new(LimitsPreset)` / `push_chunk` / `finish(on_decl, path)` → `VerifySummary`; client-side `sha256` getter ("0 bytes uploaded")
- Artifact: raw 363 KB / **gzip 144 KB** (147,132 B; was 138 KB before the Wave-4 kernel completeness fixes) — well under 400 KB budget; 39 exports; `wasm-tools validate` VALID

#### web/verify-demo — static demo ("Kernel in a Tab")
- Static page: drop-zone for `.ndjson` export, live streaming verdicts (✓/⊘/✗), three-bucket summary, badge: "kernel: 144 KB wasm · 0 external dependencies · 0 unsafe · 0 bytes uploaded" (`bab8552`)
- Serves under `python3 -m http.server` (no COOP/COEP/SharedArrayBuffer needed); no CDN/framework/worker

#### oxilean-kernel — soundness fixes and BigNat
- Arbitrary-precision `BigNat` (`schoolbook + Karatsuba mul, Knuth-D div`): replaces `Literal::Nat(u64)` fast-path; `MAX_RESULT_BITS` guard leaves stuck terms instead of wrong ones (`654e110`, `Wave 1`)
- `Literal::Int(i64)` variant and wrapping evaluators removed from the kernel TCB (`S10`)
- Complete universe-level definitional equality: `level/order.rs` with smart constructors + full param-case-split leq (trepplein/nanoda algorithm); `imax(u,u) → u` and numeral subsumption (`a3febca`, C3)
- Definitional eta for structures (`try_eta_struct`, both orientations) + `is_def_eq_unit_like` wired into `DefEqChecker` (`d9d3674`, C1/C2)
- Quotient-type overhaul: `check_quotient_val` validates against kernel-built canonical types; `add_quot` installs four canonical QuotVals; `Quot.ind` reduction rule (`Quot.ind h (Quot.mk r a) ≡ h a`) with re-application of over-args (`2987a28`, S2/S3/S9)
- Re-derived recursors (`inductive/derive.rs`): builds IHs, correct binders, level params propagated; validates RecursorVals from exports against kernel derivation; builtin inductives go through checked `add_inductive_family` (`8049397`, S3–S6)
- `infer_const` enforces level-arity (empty list for polymorphic constants rejected, S7); `check_univ_param_hygiene_ci` gates duplicate/undeclared params/MVars at top of `check_constant_info` for all 8 variants (S8, `c328c78`)
- NatLit/StrLit ↔ constructor bridge in `DefEqChecker` (`c328c78`, C6)
- Three completeness fixes from Init.ndjson corpus replay (`0017bc3`)
- `oxilean_kernel::wall_clock::Instant`: transparent newtype over `std::time::Instant` off wasm; monotonic `AtomicU64` counter on wasm (fixes `Instant::now()` wasm panic that collapsed kernel to 22 KB stub)

#### CI and TCB gates
- CI re-enabled: `check` / `nextest` / `clippy -D warnings` / `fmt --check` / TCB-gates jobs (`d884cf4`, G1)
- `scripts/gate-zero-deps.sh`: zero-external-dep invariant for kernel, export, verify (`77a9ba0`, G2)
- `verify/allowed-deps.txt` + `scripts/gate-allow-list.sh`: full transitive runtime closure validation (`98f0863`, G3)
- `#![forbid(unsafe_code)]` gate over kernel, export, verify, verify-wasm (G4)
- WASM export-count gate: `web/scripts/export-gate.sh` (G5); size-budget gate: `web/scripts/size-gate.sh` (G6)
- Native determinism gate: `scripts/gate-determinism.sh` (G7 partial — wasm half deferred)
- Demo smoke test: `scripts/gate-demo-smoke.sh` (G8 partial)
- Root-level `[[test]]` registration for `tests/cli_test.rs` (68 tests) and `tests/perf_test.rs` (26 tests) (G10)

#### M4 (Mathlib-scale) hardening
- **File-streaming CLI.** `oxilean-verify` streams the input file (sha256 in a bounded-buffer pass + `BufReader<File>` for the engine) instead of reading it all into RAM, so a ~6 GB whole-corpus export verifies with the CLI holding O(1) memory — only the shared environment grows (`b92faf7`).
- **Per-declaration wall-clock deadline.** A backstop (`oxilean_kernel::deadline`) for reduction/def-eq loops that make progress without constructing nodes and so never exhaust the deterministic fuel — including an exponential `imax` case-split in the universe `≤` procedure (`is_leq_core`). An over-time declaration is degraded exactly like a fuel-exhausted one (a named resource-limit `unsupported`), never a hang, never a wrong verdict; the wall-clock basis is machine-dependent and disclosed (`db509da`, `b904017`).

### Fixed
- **u64 literal overflow soundness hole** (S1): `2^32 * 2^32` would silently wrap to 0 in release builds; replaced with BigNat (`654e110`)
- **Quot.ind off-by-one** (S2): `try_reduce_quot` discarded `args[mk_pos+1..]` (over-application) — now re-applies; same fix in recursor iota (`2987a28`)
- **de Bruijn capture in `instantiate`**: off-by-one with params/indices in recursor derivation (`8049397`, S5)
- **`is_prop` flag trusted from export** (S4): kernel now decides large-elimination from normalized levels; tampered `is_prop` flags rejected
- **Wrong builtin `Quot` type** (S9): `{α : Sort u} → Prop → Sort u` removed; replaced by four canonical QuotVals
- **`infer_proj_field_type` fabricated a type on telescope mismatch** (S11) — now returns typed `Err`
- **wasm DCE regression + `Instant::now` wasm panic** (V3): `std::time::Instant::now()` on `wasm32-unknown-unknown` collapsed the entire kernel path to a 22 KB stub; fixed with `wall_clock::Instant`
- **`imax(u,u)` not normalized** (C3): `def Endo.{u} : Sort u → Sort u` was spuriously REJECTED; fixed by smart constructors and complete param-case-split leq

### Changed
- `Literal::Int(i64)` removed from `Literal` enum — BREAKING: serialization tag 2 is now a hard read error; kernel is a Lean4 verifier and Lean4 has no `Int` literal in its kernel

#### Structural sharing of the kernel `Expr` (wave5)
- **`Box<Expr>` → `Rc<Expr>` → cached-header `Node` edges.** Every recursive `Expr` field is now a `Node { range: u32, cost: u32, rc: Rc<Expr> }` that caches the subterm's `looseBVarRange` and no-skip rebuild cost. Clone is an O(1) refcount bump; `Node` transparently `Deref`s to `Expr`, so match arms are untouched (`bc0bb50`, `4996a12`).
- **Materialise-once export reader.** The reader memoises each export DAG id to a single shared `Node`, so Init's 908,550,041 tree nodes are 552,915 distinct exprs (~1,643× sharing). Sharing-bomb inputs materialise as small DAGs; the per-declaration/file budgets are counted in distinct nodes (`6b75000`).
- **O(1) untouched-subtree substitution skip, fuel-exact.** `instantiate`/`lift` return a shared clone when `range <= depth`, charging the *exact* fuel a rebuild would — so per-declaration fuel, and therefore every verdict, is byte-identical to the non-sharing baseline. Pinned by three differential property tests (skip result / skip fuel / cached metadata vs recomputed) (`bb59431`).
- **Full-`Init` result:** wall **1 h 20 m 44 s → 11 m 28 s (≈7×)**, peak RSS **9.98 GiB + ~6.7 GiB swap-thrash → ≈6 GiB, no swap**; verdicts a strict superset — **35,424 verified · 21,853 unsupported · 0 rejected** (+201 verified vs 35,223, no regressions).

### Security
- TCB hardening: kernel, export, and verify each have zero external runtime dependencies, `#![forbid(unsafe_code)]`, and are independently validated by CI gates on every push
- `unsafe` block removed from `oxilean-parse` (`retain`-based eviction replaces `ptr::read`); `#![forbid(unsafe_code)]` propagated to parse, build, codegen, lint, umbrella

---

## [0.1.2] — 2026-05-03

Codegen compilation fixes and real WASM pipeline integration: 59 test compilation errors resolved, oxilean-wasm now uses the full kernel/parse/elab pipeline.

### Added
- `EvmBackend::compute_selector` and `SolidityFunction::selector` now use real keccak256 (via `tiny-keccak`) — EVM/Solidity ABI 4-byte selectors are spec-correct and interoperate with real chains
- `GroebnerBasis::reduce` — full multivariate polynomial division (Cox–Little–O'Shea §2.3); `contains` is now meaningful for ideal membership testing in `polyrith` tactic
- `SmtContext::check_sat` and `run_smt_tactic` — real SMT solving via `oxiz-solver 0.2.1` (OxiZ); returns `Sat`/`Unsat`/`Unknown` from live solver
- `WasmModule::call_function` — full WebAssembly bytecode interpreter: all 157 `WasmInstruction` variants wired, structured control flow (Block/Loop/If/Else/End), branch instructions (Br/BrIf/BrTable/Return), frame-stack call dispatch (Call/CallIndirect with locals and return-PC bookkeeping)
- `InliningPass::run_all` / `run_with_context` in `opt_copy_prop` — real fixed-point function inliner with variable-ID freshening and configurable cost threshold
- 1,041 rustdoc `broken_intra_doc_links` / HTML tag errors fixed across `oxilean-std` (math bracket escaping), `oxilean-elab`, `oxilean-parse`, `oxilean-wasm`

### Changed
- `rand` upgraded 0.9.2 → 0.9.4 (resolves RUSTSEC-2026-0097)
- `wasm-bindgen` upgraded 0.2.118 → 0.2.120; `js-sys` 0.3.95 → 0.3.97; `fastrand` 2.4.0 → 2.4.1 (was yanked)
- 5 files proactively split via `splitrs` (all were 1,945–1,985 lines, now ≤1,004 lines)
- SLOC grown to ~1,347,650 across 5,978 files
- Test suite grown to **33,091 passing** (was ~29,831 at v0.1.1)

### Fixed

- 59 test compilation errors in `oxilean-codegen` caused by private method/field visibility after splitrs refactoring, affecting modules: `core_types`, `matlab_backend`, `wasm_backend`, `elixir_backend`, `evm_backend`, `kotlin_backend`, `lua_backend`, `opt_cse`, `opt_regalloc`, `x86_64_backend`

### Changed (pipeline)

- `oxilean-wasm` now integrates with the real `oxilean-kernel` / `oxilean-parse` / `oxilean-elab` pipeline instead of mock/stub implementations

---

## [0.1.1] — 2026-03-09

Mathlib4 compatibility leap: from 4,530 to 181,890 declarations tested, achieving 99.7% parse compatibility across the entire Mathlib4 codebase.

### Added

#### Mathlib4 Compatibility Test Suite
- Expanded from 566 files / 47 categories to **7,759 files / 280+ categories**
- Expanded from 4,530 declarations to **181,890 declarations** (99.7% parse rate)
- Multi-line declaration extraction: joins indented continuation lines, strips line comments
- Summary test scanning 31 top-level recursive directories + Archive + Counterexamples
- Diagnostic test infrastructure for categorizing remaining parse failures
- 769 tests total (19 basic + 750 category/summary tests), zero warnings

#### Normalization Pipeline (normalize.rs, ~6,000 lines)
- 280+ Unicode operator replacements (category theory, analysis, algebra, set theory, etc.)
- `normalize_head_binders`: moves theorem head binders into `forall` type
- `normalize_exists_quantifier`: desugars multi-binder `exists` into nested `Exists(fun ...)`
- `normalize_psigma_binder`: wraps `PSigma x : T, body` into `PSigma (fun (x : T) -> body)`
- `normalize_bounded_quantifiers`: `ISup k < n, body` into `ISup (fun k -> body)`
- `normalize_big_prod_sum`: `BigProd` / `BigSum` with set membership
- `normalize_set_literals`, `normalize_set_builder_notation`, `normalize_singleton_sets`
- `normalize_subtype_sets`: `{ x : T // P }` into `Subtype T (fun x -> P)`
- `normalize_exists_unique`: `exists! x, P` into `ExistsUnique (fun x -> P)`
- `normalize_if_then_else_in_type`, `normalize_match_in_type`
- `normalize_dot_anonymous_fn`: `(. < .)` into `(fun x y -> x < y)`
- `normalize_star_type_suffix`: `beta*` into `beta_Star`
- `normalize_finsum_finprod`: handles `finprod`/`finsum` with `U+1DA0` marker
- `strip_universe_annotations`, `strip_attributes`, `strip_where_block`
- `replace_proof_with_sorry`: `by <tactics>` into `sorry`
- `parenthesize_dot_exprs`: `ident.field` into `(ident.field)`
- `parenthesize_bare_forall_binders`: `forall h:` into `forall (h:)`
- `strip_quantifier_binder_groups`, `strip_prop_condition_binders`
- `fix_trailing_operator_before_sorry`, `fix_forall_no_body_before_assign`
- `strip_orphan_close_brackets`, `strip_orphan_close_parens`
- `balance_parens_before_sorry`, `fix_truncated_decl`
- `^*` (fixed-points/pullback/dual) normalization

### Changed
- Test file structure reorganized: `normalize.rs`, `normalize_2.rs`, `normalize_3.rs`, `test_infra.rs`, `tests_basic.rs`, `tests_categories.rs`, `tests_summary.rs`, `types.rs`

---

## [0.1.0] — 2026-03-05

First release of OxiLean: a Lean4-inspired proof assistant kernel and toolchain
implemented in pure Rust. 1,221,710 SLOC across 11 crates and 5,380 files.

### Added

#### `oxilean-kernel` (113,179 SLOC)
- `Arena<T>` typed arena allocator with `Idx<T>` indexing
- `Name` hierarchical names (`Anonymous`, `Str`, `Num`) with `name!` macro
- `Level` universe levels (`Zero`, `Succ`, `Max`, `IMax`, `Param`)
- `Expr` core expression type with all variants (`BVar`, `FVar`, `Sort`, `Const`, `App`, `Lam`, `Pi`, `Let`, `Lit`, `Proj`)
- `BinderInfo` binder annotations (Default, Implicit, StrictImplicit, InstImplicit)
- `Literal` native literals (Nat, String)
- `FVarId` unique free variable identifiers
- Substitution engine: `instantiate`, `abstract`, `lift_bvars`
- WHNF reduction with full strategy support: beta, delta, zeta, iota, projection, and quotient reduction
- Type inference for all `Expr` variants
- Definitional equality checker with proof irrelevance
- Declaration checking for Axiom, Definition, Theorem, and Opaque declarations
- Inductive type declarations with strict positivity checking
- Recursor generation and iota-reduction rules
- Quotient types: `Quot.mk`, `Quot.lift`, `Quot.sound`
- Bootstrap types: Bool, Unit, Empty, Nat, String
- Zero external dependencies enforced
- `#![forbid(unsafe_code)]` in kernel

#### `oxilean-meta` (150,298 SLOC)
- Metavar-aware weak head normal form (WHNF) computation
- Higher-order unification engine
- Type class synthesis and instance resolution
- Tactic infrastructure and metaprogramming framework
- AST manipulation and transformation utilities

#### `oxilean-parse` (61,225 SLOC)
- UTF-8 lexer with full Unicode identifier support
- 60+ token types with precise source spans
- Pratt parser for operator precedence handling
- 27 `SurfaceExpr` variants covering the full surface syntax
- 16 `Command` variants for top-level declarations and directives
- Tactic parser supporting 40+ tactic forms
- Macro system with hygienic expansion
- Notation system for user-defined syntax extensions
- Module system with dependency graph resolution
- Pattern compiler for match expressions
- Pretty printer with configurable formatting
- Source map for diagnostic reporting
- Error recovery for resilient parsing

#### `oxilean-elab` (91,008 SLOC)
- `MetaContext` with metavar creation, assignment, and zonking
- Constraint-based unification solver
- Full expression elaboration: name resolution, implicit argument insertion, universe polymorphism
- Pattern match compilation with exhaustiveness and redundancy checking
- Declaration elaboration for def, theorem, inductive, structure, class, and instance
- Attribute system for declaration metadata
- Coercion system for automatic type conversions
- Derive system for automatic instance generation
- Parallel elaboration for independent declarations
- Termination checking for recursive definitions
- Tactic framework with core tactics: intro, apply, exact, simp, omega, ring, cases, induction, constructor, rewrite, have, let, suffices, show, assumption, contradiction, exfalso, trivial, decide, norm_num, linarith, field_simp, ring_nf, push_neg, by_contra, by_cases, ext, funext, congr, calc, rfl, symm, trans, and more

#### `oxilean-cli` (64,163 SLOC)
- Interactive REPL with line editing and history
- Multi-line input support with continuation detection
- Colorized output for types, terms, errors, and diagnostics
- File checking mode for `.oxilean` and `.lean` files
- `#check` command for type inference display
- `#eval` command for expression evaluation
- `#print` command for definition inspection

#### `oxilean-std` (413,202 SLOC)
- Core data structures: Nat, Bool, List, Option, Result
- Mathematical definitions and proof library
- Algebraic hierarchy: Semigroup, Monoid, Group, Ring, Field
- Type classes: Eq, Ord, Functor, Monad, Applicative, Decidable
- Decision procedures and certified algorithms

#### `oxilean-codegen` (240,840 SLOC)
- LCNF (lambda-lifted closure-free normal form) intermediate representation
- LCNF-based compilation pipeline with optimization passes
- Rust code generation backend

#### `oxilean-runtime` (31,115 SLOC)
- Runtime memory management and object representation
- Closure allocation and application
- I/O monad implementation
- Task scheduling and concurrency primitives

#### `oxilean-build` (25,194 SLOC)
- Multi-file project compilation
- Dependency resolution and topological ordering
- Incremental build support

#### `oxilean-lint` (17,061 SLOC)
- Static analysis passes for common errors
- Style enforcement and naming conventions
- Best practice recommendations and suggestions

#### `oxilean-wasm` (381 SLOC)
- WebAssembly bindings via `wasm-bindgen`
- `check` function for type checking expressions
- `repl` function for interactive evaluation
- `completions` function for editor integration
- `hover` function for type-on-hover information
- `format` function for source code formatting

#### Project Infrastructure
- Cargo workspace with 11 crates
- License: Apache-2.0
- Pure Rust with zero C/Fortran dependencies
- `cargo clippy` clean with zero warnings

---

[Unreleased]: https://github.com/cool-japan/oxilean/compare/v0.1.6...HEAD
[0.1.7]: https://github.com/cool-japan/oxilean/compare/v0.1.6...HEAD
[0.1.6]: https://github.com/cool-japan/oxilean/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/cool-japan/oxilean/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/cool-japan/oxilean/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/cool-japan/oxilean/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/cool-japan/oxilean/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/cool-japan/oxilean/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/cool-japan/oxilean/releases/tag/v0.1.0
