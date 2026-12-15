# elab-core-gates

The gate scripts of wave E0 of the elaborator-core port (plan `PLAN-elab-core.md`): the lists, the
split, the census and the simulation of the second corpus (step 4), the expectation of the `Init`
replay gate (section 5.3), the drivers of the replay gate, of the cache build and of the G8
re-measurement, the hash-vector repeat run, the independent checker run and the mutation driver of
the library gates. They sit beside `tools/lean-library-dump`, whose gates check the dump itself.

What is here is code only. The data they read and the results they are compared with (the dumps,
the trees, the pinned lists, the recordings, the pins) stay in the corpus directory outside the
repository, and the salt of the sealed split is never stored anywhere: it is read from the
environment by `corpus/split_corpus.py` and from nowhere else.

Not cargo members. They need `python3` (standard library only) and `bash`; the drivers of the Rust
gates need a worktree that builds, and the hash and checker runs need the pinned Lean toolchain
(v4.37.0-rc1) and the tools built by `tools/lean-library-dump/run.sh build`.

## Rules every script keeps
- **No built-in location.** Every input and output is an argument or an environment variable, and
  a script called without them prints its usage text and exits 2. No script names a machine path,
  the corpus directory or a lock or guard script by its path; the memory guard, the Lean lock and
  the cargo lock are passed in (`OXILEAN_GUARD`, `OXILEAN_MEMGUARD`, `OXILEAN_LEAN_GUARD`,
  `OXILEAN_CARGOLOCK`, `--memguard`, `--cargolock`). `corpus/check_no_paths.py` checks this, and
  `corpus/run_gates.sh` runs it over every script of this directory (with a planted fault).
- **Writes only below the output it is given.** The pinned lists are only read.
- **One Lean environment per process.** The drivers start one Lean-class process per file or per
  configuration, each under the guard they are given.
- A script refers to a sibling by its place beside it (`corpus/run_gates.sh` calls `run_gs.sh`,
  the readers import `gs_common.py`, `corpus/sim/macro_features.py` imports from `..`), so the
  sub-directories below are part of the interface.

## Scripts

### `corpus/`: the second corpus (plan D14, G-S; wave E0 step 4)
| Script | Gate | What it does | Arguments, environment | Reads | Writes |
|---|---|---|---|---|---|
| `run_gates.sh` | G-1 to G-4 of step 4, no-location check | Rebuilds every list into `OUT_DIR` and compares byte for byte with the pinned lists; runs `check_gs.py`, `check_olean_reader.py`, `check_attribution.py`, `check_grind_attribute.py`, `h1_census.py`, `sim/macro_features.py`, the simulation from a clean copy of its inputs, the split with dummy salts (stable, salt-dependent, refuses a missing or empty salt, salt in no output), and `check_no_paths.py` over this directory with a planted path. Prints `ALL GATES PASS` or `SOME GATE FAILED` | `OUT_DIR`; `OXILEAN_CORPUS_LISTS` (the pinned lists: `gs/`, `gs-r2/`, `work/`, `h1/`, `h1-sample/`, `sim/inputs/`, `sim/out/`), `OXILEAN_LEAN_LIB`, `OXILEAN_LEAN_SRC`, `OXILEAN_LEAN_TESTS`, `OXILEAN_LIBRARY`, `OXILEAN_TREES`, `OXILEAN_MACROS`, `OXILEAN_ROUTE2`; optional `OXILEAN_GUARD`, `OXILEAN_STD_LIBRARY` with `OXILEAN_COPY_HASHES_INIT` and `OXILEAN_COPY_HASHES_STD` (then `gs-r2/` too) | the variables' directories | `OUT_DIR` (recreated) |
| `run_gs.sh` | G-1 | Reproduces `gs/` and the reader's `work/*.tsv` | `OUT_DIR`; `OXILEAN_LEAN_LIB`, `OXILEAN_LEAN_SRC`, `OXILEAN_LIBRARY`, `OXILEAN_TREES`; optional `OXILEAN_GUARD`, `PRELUDE_READING` | toolchain `.olean` files, the Init dump, the trees, `d15_oos.tsv` | `OUT_DIR/gs/`, `OUT_DIR/work/` |
| `olean_reader.py` | G-2 input | Per-module constants (kind, unsafe or partial exclusion, `first`) and the `extern` / `implemented_by` entries of every Init and Std module, read from the `.olean` bytes without running Lean (ports, see `NOTICE`) | `--lib-dir DIR --root R… --out FILE [--attr-out FILE] [--only-prefix P]` | `lib/lean` of the toolchain | the TSV files |
| `build_gs_lists.py` | G-1, G-2 | The candidate lists: `modules.tsv`, `declarations.tsv` (with the `grind_attribute` status and `measurable` columns), `exclusions.tsv`, `notes.tsv`, `macro_commands.tsv`, `facts.json`; with `--std-library` Std's rows from Std's layered dump and the copy columns (`gs-r2/`) | see its usage text (`--library --trees --src-lean --lean-lib --std-consts --attr-entries --d15 --out`, or `--std-library --copy-hashes ×2`) | the dumps, the trees, Lean's sources | `--out` |
| `gs_common.py` | — | Shared readers (name keys, trees, JSON lines); imported, not run | — | — | — |
| `d15_oos.tsv` | input of G-1/G-2 | The D15 table, written by hand from the plan: the module prefixes, tokens, config items and builtin kinds of the tactics D15 does not port | — | — | — |
| `check_gs.py` | G-2 | Counts against the numbers written before the first run, the three readings of the exclusion rule, identities, exact macro and tactic cross-checks. `RESULT PASS` or exit 1 | `--gs DIR --macros-tsv FILE [--literal-gs DIR] [--readings-json FILE]` | the lists, the macro census | stdout |
| `module_readings.py` | G-2 | The counts of the three readings (per command; module level with every reason; module level without the grind attribute) | `--gs DIR [--json FILE]` | `declarations.tsv` | stdout, `--json` |
| `check_olean_reader.py` | G-2 | The reader's Init rows equal the dump's `constant` table row by row; its Std names equal the independent route 2; with `--std-library` its Std rows equal Std's `constant` table | `--library DIR --reader-out FILE --std-names FILE [--init-names FILE] [--std-library DIR]` | the dumps, the reader's output, route 2 | stdout |
| `check_attribution.py` | G-2 | Second route for the Std declaration positions: on Init the `.ilean` definitions equal the dump's `decl_range` | `--library DIR --lean-lib DIR --src-lean DIR` | the Init dump, `.ilean` files | stdout |
| `check_grind_attribute.py` | G-2 | Second route for the grind-attribute status: counts by node-kind name in the trees equal the builder's count | `--trees DIR --gs DIR --src-lean DIR` | the trees, the lists | stdout |
| `h1_census.py` | G-1 (H1) | Census of Lean's own tests by reading the files; `files.txt` is the 3,577 files of `tests/elab`, the split's H1 input | `--tests DIR --out DIR [--sample-trees DIR]` | Lean's `tests/` | `--out` |
| `split_corpus.py` | G-3 (sealing) | The sealed split (SHA-256 of salt, 0x00, name; 50 % of the modules and 30 % of H1 sealed). The salt comes only from `OXILEAN_SEAL_SALT`; refuses a missing or empty salt (exit 3); prints counts only | `--modules FILE --declarations FILE [--h1-list FILE] --out-dev DIR --out-sealed DIR [--p-modules P] [--p-h1 P]`; `OXILEAN_SEAL_SALT` | the lists | the two directories |
| `planted_faults_gs.py` | faults of G-1 to G-3 | Ten damaged copies of an input or a script; each named gate must turn red (`CAUGHT`) | `--library --trees --lean-lib --src-lean --macros-tsv --route2 --lists DIR --work DIR` (`--lists`: the pinned `gs/` and `work/`) | as above | `--work` (recreated), `planted-faults-gs.txt` there |
| `check_no_paths.py` | no built-in location | Fails on any line (except `#!`) that names a machine path, the corpus directory or its fixed parts, or a lock or guard script by its path | `[--list] FILE…` | the files | stdout; exit 1 on a hit |

### `corpus/sim/`: the yardstick simulation with the macro census (step 4d, G-4)
| Script | Gate | What it does | Arguments | Reads | Writes |
|---|---|---|---|---|---|
| `simulate_rev.py` | G-4 | The plan's yardstick simulation (milestone counts 48 / 61 / 70 / 82 / 85 / 97) extended by the macros the commands reach; checks the inputs against their `MANIFEST.sha256` and that the base reproduces the plan's numbers | `--inputs DIR --out DIR [--no-pin-check]` | the pinned inputs | `counts.tsv`, `predicted.json`, `margins.tsv`, `changes.tsv`, `macro_features.tsv`, `summary.json` |
| `simulate_rev.base.py` | input of the macro census | The plan's base simulation, unchanged except that its paths are arguments; its output is what `tools/lean-library-dump/gates/macro_census.py --sim` reads | `ANALYSIS_JSON OUT_JSON` | `analysis.json` | `OUT_JSON` |
| `macro_features.py` | G-1 (sim input) | The node kinds a reached macro produces, from its defining command's tree (`macro_expansions.tsv`) | `--census FILE --trees DIR --out FILE` | census, trees | `--out` |
| `planted_faults_sim.py` | faults of G-4 | Five faults (a feature map, a D6 milestone, an input without its pin, the plan's numbers, a census row); each must move the counts or fail the run | `--inputs DIR --work DIR` | the pinned inputs | `--work` |

### `gate/`: the replay expectation and the drivers of the library and verifier gates
| Script | Gate | What it does | Arguments, environment | Reads | Writes |
|---|---|---|---|---|---|
| `expected-replay.py` | replay gate (plan 5.3), Std's E1 expectation | The expected outcome of replaying an export through `oxilean-verify` (one verdict per declaration event), computed from the export's records and real Lean's name lists, never from the Rust reader; checks C1 to C4 (export names = full list minus the excluded unsafe list, no unsafe record, per-kind counts, no constant introduced twice) | `EXPORT FULL_LIST EXCLUDED EXPECTED_EXPORT OUT_JSON OUT_NAMES [--base-modules FILE]… [--base-replay JSON]… [--blocks FILE] [--nested]` | the export, the probe's lists | `OUT_JSON`, `OUT_NAMES` |
| `replay/run-gate.sh` | replay gate (plan 5.3) | Runs the ignored tests of `crates/oxilean-verify/tests/replay_gate.rs` in release mode under the guard and the cargo lock, logged | `LOG_DIR [test-filter]`; `OXILEAN_WORKTREE`, `OXILEAN_LIBRARY_EXPORT`, `OXILEAN_LIBRARY_EXPECTED`, `OXILEAN_MEMGUARD`, `OXILEAN_CARGOLOCK` | the export, `expected-replay.json` | `LOG_DIR/gate-run[-FILTER].log` |
| `replay/run-g8.sh` | G8 of `TODO_VERIFY.md` | The release `oxilean-verify` CLI on the Init 4.37 export, the Mathlib slice (both with `--require-pinned-header`), the Init 4.32 export and a 4.32 file that the pinned header must refuse; resumable (`.done` markers) | `OUT_DIR`; `OXILEAN_VERIFY_BIN`, `OXILEAN_MEMGUARD`, `OXILEAN_G8_INIT`, `OXILEAN_G8_SLICE`, `OXILEAN_G8_INIT432`, `OXILEAN_G8_NAT432` | the exports | `OUT_DIR/NAME.{json,out,err,done}` |
| `replay/nanoda/run-nanoda.sh` | independent checker (plan M0 row) | `nanoda_bin` on each configuration (default: `leanexport-default`, `oxilean-kernel`, `oxilean-strip`, `oxilean-kernel-dropped-lp`), one at a time under the Lean lock; resumable | `CONFIG_DIR OUT_DIR [CONFIG…]`; `OXILEAN_NANODA`, `OXILEAN_LEAN_GUARD` | `CONFIG_DIR/CONFIG.json` | `OUT_DIR/CONFIG.{out,err,done}` |
| `replay/tools/pp.py` | diagnosis | Prints one inductive type, constructor or recursor of an export as text | `EXPORT NAME` | the export | stdout |
| `replay/tools/startkeys.py` | diagnosis | For each declaration up to a line, the earliest declaration whose pool records it uses (where a module's records start) | `EXPORT MAXLINE` | the export | stdout |
| `cache/run-build.sh` | cache build with G-1 (`oxilean-library`) | Builds the cache from a dump with `examples/library build … --expected-verified N --expected-overrides O --g1` under the guard; the cache replaces `WORK_DIR/cache` only when the build passes | `WORKTREE DUMP_DIR WORK_DIR [EXPECTED_VERIFIED [EXPECTED_OVERRIDES]]` (defaults 67292 and `none`: 0 overrides of every kind, gate G11-OVERRIDES); `OXILEAN_MEMGUARD` | the dump, the worktree's `target/release/examples/library` | `WORK_DIR/cache/`, `WORK_DIR/build.out` |
| `cache/run-build-layered.sh` | cache of a library over a base, with the layered G-1 (`oxilean-library`, wave E1 step S7a) | Builds the cache of a layered dump (Std over Init) with `examples/library build … --base BASE_DUMP --base-cache BASE_CACHE --expected-verified N --expected-overrides O --g1` under the guard: the base's export is replayed before the library's in one environment, the new index carries the base's pin, the base's cache is only read; the cache replaces `WORK_DIR/cache` only when the build and the layered G-1 pass | `WORKTREE DUMP_DIR WORK_DIR EXPECTED_VERIFIED BASE_DUMP_DIR BASE_CACHE_DIR [EXPECTED_OVERRIDES]` (Std 4.37: 51084, `none`); `OXILEAN_MEMGUARD` | the layered dump, the base's dump and cache, the worktree's `target/release/examples/library` | `WORK_DIR/cache/`, `WORK_DIR/build.out` (a NEW directory beside the base's) |
| `cache/run-headers-layered.sh` | loader gate of a library with or over bases (`oxilean-library`) | Runs `examples/library headers CACHE HEADERS_TSV PROBE_DIR --only NAME [--base-cache BASE]…` once per header of the list (and for the dump's own exported and server headers when the probe directory has them), each in its own process under the guard; resumable (`NAME.exit`), a run the guard refuses or kills is run again by the next call | `WORKTREE OUT_DIR HEADERS_TSV PROBE_DIR CACHE_DIR [BASE_CACHE_DIR…]`; `OXILEAN_MEMGUARD` | the caches, the header list, the probe's files (`run.sh probe-headers`) | `OUT_DIR/NAME.{out,exit}` |
| `cache/contiguity.py` | diagnosis (cache layout) | Whether each module's first-introduced pool records form one contiguous range of the export | `DUMP_DIR OUT_TSV` | the dump | `OUT_TSV`, one summary line |
| `hash/run_twice.sh` | G-2 of part 1f (hash vectors) | Two `librarydump hash-vectors` runs under the Lean guard; the gate compares them byte for byte and with the pin (`tools/lean-library-dump/gates/check_hash.py`) | `LIBRARYDUMP_BIN INPUT_DIR OUT_DIR` (`INPUT_DIR`: `texts.jsonl`, `name-arrays.jsonl`); `OXILEAN_LEAN_SYSROOT`, `OXILEAN_LEAN_GUARD` | the inputs | `OUT_DIR/vectors.run{1,2}.tsv`, `time.*`, `stdout.*`, `stderr.*` |
| `mutations/mutate_library.py` | GK-4, GK-5, GK-6, GK-18, G-L3 | The permanent mutation driver of `oxilean-library`'s gates: patches an rsync copy of the worktree (never the worktree), builds it with its own target directory and runs the gate commands that must turn red (`priority_reader`, `cache_tables`, `golden_config`, `golden_order`, `loader_hidden_defn`, `order`, `closure_private_imports`, `closure_private_imports_layered`). A patch that misses or a failed build is a driver failure (exit 3), a command stopped by the guard or a lock gives no verdict (exit 75) | `NAME…` or `--list`; `--source`, `--work`, `--log-dir`, `--dump`, `--headers`, `--cargolock`, `--memguard`, `--cache`, `--layered-dump`, `--layered-headers`, each also from its environment variable (`--help`) | the worktree, the dumps, the header probe | `--work`, `--log-dir` |

## Typical runs
```sh
# the corpus gates (about 3 minutes), the faults of the lists (about 4 minutes) and of the simulation
OXILEAN_CORPUS_LISTS=… OXILEAN_LEAN_LIB=… OXILEAN_LEAN_SRC=… OXILEAN_LEAN_TESTS=… OXILEAN_LIBRARY=… \
OXILEAN_TREES=… OXILEAN_MACROS=… OXILEAN_ROUTE2=… OXILEAN_GUARD="<memory guard> 6000" \
OXILEAN_STD_LIBRARY=… OXILEAN_COPY_HASHES_INIT=… OXILEAN_COPY_HASHES_STD=… \
  tools/elab-core-gates/corpus/run_gates.sh "$OUT/run_gates"
python3 -I tools/elab-core-gates/corpus/planted_faults_gs.py --library … --trees … --lean-lib … --src-lean … \
  --macros-tsv …/macro-sources.tsv --route2 … --lists "$OXILEAN_CORPUS_LISTS" --work "$OUT/pf-gs"
python3 -I tools/elab-core-gates/corpus/sim/planted_faults_sim.py --inputs "$OXILEAN_CORPUS_LISTS/sim/inputs" --work "$OUT/pf-sim"

# the replay expectation of Init, then the gate itself (the 8,000 MB class)
python3 -I tools/elab-core-gates/gate/expected-replay.py Init.ndjson init-constants.tsv excluded-unsafe.tsv \
  expected-export.json "$OUT/expected-replay.json" "$OUT/expected-replay.names.tsv"
OXILEAN_WORKTREE=. OXILEAN_LIBRARY_EXPORT=…/Init.ndjson OXILEAN_LIBRARY_EXPECTED=…/expected-replay.json \
OXILEAN_MEMGUARD=<memory guard> OXILEAN_CARGOLOCK=<cargo lock> tools/elab-core-gates/gate/replay/run-gate.sh "$OUT"

# the cache with G-1 (the worktree's release example `library` must be built first)
OXILEAN_MEMGUARD=<memory guard> tools/elab-core-gates/gate/cache/run-build.sh . <Init dump> "$OUT/cache-work"

# the cache of Std over Init's (a new directory beside Init's), then the loader gate on the Std headers and,
# over the two caches, on Init's headers again
OXILEAN_MEMGUARD=<memory guard> tools/elab-core-gates/gate/cache/run-build-layered.sh . <Std dump> "$OUT/cache-work-Std" \
  51084 <Init dump> "$OUT/cache-work/cache"
OXILEAN_MEMGUARD=<memory guard> tools/elab-core-gates/gate/cache/run-headers-layered.sh . "$OUT/headers-Std" \
  tools/lean-library-dump/gates/headers-std/headers.tsv <Std header probes> "$OUT/cache-work-Std/cache" "$OUT/cache-work/cache"
```
The gates' expected results are pinned on the corpus side: run a gate into a fresh output
directory and compare, never over the pinned files.
