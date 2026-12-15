# lean-library-dump

Dumps the Lean library a module imports (`import Init`; `import Std` as a layered dump over Init's,
RECORDS.md section 3; Lean v4.37.0-rc1) for the OxiLean
elaborator: every safe constant through the toolchain's bundled lean4export (`LeanExport`,
format 3.1.0, `exportMData` on), and the elaborator tables LIB-2..14 of
`PLAN-elab-core.md` (instances, classes, reducibility, structures, matchers, equation
information, simp sets, macros, docstrings, …) per module, at the private, the server and the
exported `.olean` level, on the same index pools as the export. Expressions are shared by what
Lean's `Expr.equal` distinguishes (RECORDS.md 2.3), so every binder is the declaration's own. The record shapes are in
[RECORDS.md](RECORDS.md), which is the whole contract for readers.

Built like `tools/lean-grammar-dump`: a Lake package pinned to the toolchain, linked against
`libLeanExport.a` (`moreLinkArgs = ["-lLeanExport"]`), sharing LeanExport's `State`. `LD.Basic`
ports LeanExport's private `dumpName` (same record shape and index rule) so the tables can add
names to the same pool.

## Parts
- `Main.lean`, `LD/` (`librarydump dump --level private|exported|server [--modules FILE] --out DIR`):
  the dump. One environment per process. `LD/Basic.lean` `dumpConstantE` is a port of
  `LeanExport.dumpConstant` (dependencies first, the quotient package, `recursorMap`, the literal
  dependency records, field evaluation order) over the exact pool `exprIdx`.
- `probe/Probe.lean` (`libraryprobe`): independent code that counts what Lean itself has, run
  **before** the dump: per (extension, module) entry counts, constant lists, the excluded
  constants (by `isUnsafe` and `Compiler.isUnsafeRecName?`, RECORDS.md 3), every option
  declaration, an mdata census, Lean's own predicates per constant (`isInstanceCore`,
  `getReducibilityStatusCore`, `isAuxRecursor`, …), the exported-level comparison of every
  module's `.olean` exported part against its private part, the structural hash of every constant
  at three levels (`libraryprobe hash`, RECORDS.md 10), and `libraryprobe leanexport`: LeanExport's
  own export of a name list (the reference of the writer's strip mode).
- `gates/expected_export.py`: the expected export count from the probe files (G-4), written
  before the export is read.
- `gates/check_dump.py`: gates G-1 (counts and Lean's predicates, at the three levels; constant
  copies; options), G-2 (every reference resolves or is explained and counted), G-3 (exported
  level subset, per module; the made axioms reconciled per row), G-4 (counts, names, and the two
  exclusion rules as name sets), G-7 (mdata census). It only reads the dump; derived files go to
  `--out-dir`.
- `gates/check_const_hash.py`: gate CONST-HASH (GK-2): every constant of an export against the
  probe's structural hashes at full strength, the missing ones exactly the excluded list, and the
  named binder cases (`HEq.rfl`, `Classical.ofNonempty`, `Ord.toBEq`).
- `gates/check_determinism.py`: G-5, two dump runs byte-identical (SHA-256 recomputed).
- `gates/leanexport_names.py`: the dump's constant list, for `run.sh leanexport-ref`.
- `gates/not_dumped_extensions.py CENSUS_PRIVATE_TSV TABLES_TSV OUT_TSV`: the extensions with
  private-level entries that no table holds (the probe's `extension-census.private.tsv` against the
  dump's `tables.private/TABLES.tsv`, private prefixes normalized): the input of the reader survey.
- `gates/extension_readers.py NOT_DUMPED_TSV SRC_LEAN OUT_TSV`: the reader survey of the extensions
  no table holds (GK-8 (1)): per extension its defining file, the files that read it (directly or
  through an accessor of the defining file) and the decision (dumped / dump, not yet dumped / not
  needed, with the rule); exit 1 while one is undecided.
- `gates/check_table_values.py DUMP_DIR VALUES_DIR LEVEL`: gate VALUES (GK-3): every table record
  of a level, field by field, against the probe's second route (`libraryprobe values`: each
  module's `.olean` part read again, entries serialized by the probe), plus the `module` and
  `constant` tables and the state route (namespaces, scoped instances; gate STATE).
- `gates/check_docs.py DUMP_DIR VALUES_DIR LEVEL`: gate DOCS (GK-8 (2)): every constant's
  docstring assembled from the tables by a port of Lean's `findDocString?` against Lean's own
  (`libraryprobe docs`).
- `gates/source_census.py SRC_ROOT DUMP_DIR`: the census of `simp`, `instance` and
  `reducible`/`irreducible` attribute uses in the sources reconciled with the dumped tables (GK-3).
- `gates/planted_faults.py`: G-6, 18 planted faults (with `--base`/`--base-gate` on a layered dump; a
  fault without a target there is `NO_TARGET`, not a catch), at least one per gate (G-1 ×3, G-2, G-3, G-4,
  G-5, G-7, CONST-HASH, VALUES ×4, STATE ×2, DOCS ×3).
- `probe/LP/Header.lean` (`libraryprobe header --text FILE --out PREFIX [--server]`): the
  reference of `oxilean-library`'s loader gate (GK-6 (4)): Lean parses a file header with its own
  parser (`Parser.parseHeader`, `Elab.headerToImports`), imports it at the level
  `processHeaderCore` gives it, and writes the loaded modules with their effective flags
  (`PREFIX.modules.tsv`), the structural hash of every constant of the environment
  (`PREFIX.hash.tsv`) and the constants the library leaves out (`PREFIX.excluded.tsv`).
  `gates/headers/headers.tsv` lists the gate's headers (`gates/headers/*.lean`, fixed before the
  gate's first run); `gates/headers/expected_copies.py PROBE_DIR > gates/headers/expected-copies.tsv`
  writes, from the probe's output, the expectations of `oxilean-library`'s test on theorems
  realized in several modules (`gates/headers/copies-query.tsv`).
- `run.sh`: build, probe, dump, manifest. All locations come from the environment or arguments.

Layered dumps (a library over the dumps of the libraries below it, RECORDS.md section 3; Std over
Init): `run.sh probe|dump|dump-level|probe-headers … ROOT BASE_DIR…` writes `bases.tsv` and only the
root's own modules; the gates take `--base DUMP_DIR` (`check_dump.py`, `check_table_values.py`,
`check_docs.py`, `planted_faults.py` with `--base-gate`), `check_const_hash.py` takes the base gate's
hash file and the copies (`--base-hash`, `--extra`, `--copies`, `--expected-layering`, `--level`;
`--hash-rows-out` writes the export and copy hashes by name for the corpus's `env_copy` column), and
`expected_export.py` the bases' `modules.txt` (`--base-modules`). New for layered dumps:
- `gates/expected_modules.py LIB_DIR ROOT OUT [--reached FILE]`: the library's modules by Lake's rule
  from the file listing, before the dump (G-L1 (b)).
- `gates/expected_layering.py GATE_DIR OUT_JSON --base-gate DIR… --base-modules FILE…`: the four
  classes of the layered hash gate from the two probes' files alone (RECORDS.md section 10).
- `gates/check_layered.py DUMP_DIR --base DIR… --header-modules FILE --expected-modules FILE …`: G-L1
  (module ownership, `module` rows, `bases.tsv` against the given bases, the `constant` table against
  the `.olean` bytes) and G-L2 (no name in two exports; cross-library copies).
- `gates/check_g1b.py GATE_DIR BASE_GATE_DIR BASE_MODULES`: G-1b, a base module's per-module data
  equal in the base's environment and in the layered one.
- `gates/planted_faults_layered.py`: the 9 planted faults of the layered gates (G-L1 ×5, G-L2, G-2,
  CONST-HASH, G-1b); the closure gate G-L3 is `oxilean-library`'s `library closure` (its README),
  with its code mutation in `tools/elab-core-gates/gate/mutations/mutate_library.py`
  (`closure_private_imports_layered`).
- `gates/headers-std/`: the header files of Std's loader gate (`headers.tsv` as for Init).

Wave E0 parts 1c-1i (same binary, more subcommands; record shapes in RECORDS.md sections 6-9):
- `librarydump file --src FILE --out DIR --async true|false [--macro-calls true|false]
  [--main-module NAME] [-D name=value]…` (`LD/File.lean`): one toolchain-only file through Lean's
  own command loop, as the infoview oracle's recorder runs it (main module = file stem), in the
  given `Elab.async` mode, recorded in the output (async false: the oracle's mode, gate G-Y; async
  true: the mode of `lean -o`, gate G-S; RECORDS.md 6); per command the constants it added (aux
  ones included) exported with **`Expr.equal` sharing** (D12; LeanExport shares by `Expr.eqv`),
  the table entries it added, its messages, the quotation context and macro-scope counter, its
  macro expansions (with the macro declaration Lean picks), in async false every macro call
  including those in alternatives Lean undid (`LD/MacroCalls.lean`, RECORDS.md 6.3), and the
  printed signatures.
- `librarydump hash-vectors --out FILE [--texts FILE] [--name-arrays FILE] [--ids-only]` (`LD/Hash.lean`):
  Lean's own hash values (`String.hash`, `Name.hash`, `mixHash`, `mixHash32`, the `Hashable`
  instances, `Level`/`Expr` hashes) over every Init and Std name and the given texts, and the id
  kinds of wave E1 (`FVarId`/`MVarId`/`LMVarId` hashes, `.fvar`/`.mvar`/level `.mvar` hashes and data
  words, RECORDS.md 7) over 1,024 id names; `--ids-only` writes only those.
- `librarydump pp --names FILE --out FILE [--import MODULE]… [--values]` (`LD/Pp.lean`): Lean's
  pretty printer on named constants.
- `librarydump premise --src FILE --module NAME --out DIR [-D …]` (`LD/Premise.lean`): the D14
  premise check: re-elaborate one Init module, write it as `lean -o` does and compare with the
  toolchain's `.olean` parts byte for byte and constant by constant (`Expr.equal`).
- `librarydump dump --level exported --no-visibility --modules FILE --out DIR`: the exported-level
  dump of an arbitrary import set (no private run needed).
- `run_trees.sh SRCROOT OUT LIST`: real Lean's trees with positions (`goldparse --positions` of
  gold-tools-v3), one guarded process per file, resumable, gzip-compressed output (part 1h), with
  Lean's own build options from `OXILEAN_TREES_OPTIONS` (`gates/lean_build_options.py --format
  d-args` reads them from Lean's build files, gatekeeper GK-22); `run.log` counts the elaboration
  errors per file.
- `gates/`: `check_file.py` (G-1), `hash_inputs.py` + `check_hash.py` (G-2, with a Python port
  of the hash functions cited to the C and Lean sources), `check_positions.py`, `compare_gold.py`,
  `run_g3.sh` (G-3; `check_positions.py` checks every original leaf against the source bytes and
  that the leaves' `[leadingStart, trailingStop)` spans tile the file, with the known gaps named
  in `--expect-gaps FILE`, e.g. CORPUS `gate/g3/expected-gaps.txt`, and `--plant-drop-leaf N` as
  its planted fault), `macro_census.py` (1e, G-4; reads the async-false recordings and their macro
  calls), `run_macro_trace.sh` + `trace/MacroKinds.lean` + `macro_trace_check.py` (the census's
  second route through `trace.Elab.step`), `planted_faults_macros.py` (their faults),
  `run_file.sh --async true|false` (1f), `run_h1.sh` (1i),
  `premise_select.py` (1g), `check_premise.py` (1g, G-5: the verdict from `librarydump premise`'s
  files), `planted_faults_b.py` (G-7: one planted fault for each of G-1 to G-6).

Wave E1, step S2 (`e1-lean-probes`; record shapes in RECORDS.md sections 7, 11-13):
- `librarydump export-names --names FILE --import MODULE… [--level private|exported] --out DIR`
  (`LD/ExportNames.lean`): the export of a name list and its dependencies with the dump's exact
  pool (gate G12-DUMP: Lean's 16 nested inductive blocks with parameters under `import Lean`).
- `librarydump mdata-syntax --root R [--base DIR]… --out FILE` (`LD/MdataSyntax.lean`): every
  distinct `ofSyntax` value of the dump's `mdata` records as structural JSON keyed by the record's
  text (the independent source of gate G-MDATA-SYNTAX).
- `gates/edge/Edge.lean`: inductive declarations Init and Std lack (result levels that only
  normalize to zero, sorts reached through a definition, mutual blocks, a nested block with a
  parameter), dumped with `librarydump file`.
- `gates/check_export_names.py nested|ids|mdata-expected|mdata|edge`: their checks (G12-DUMP's
  counts and CONST-HASH, the id hash forms, the expected `ofSyntax` texts from the records, an
  independent parser of the record text as the second route, the edge summary).

## Running
```sh
export OXILEAN_LEAN_SYSROOT=<pinned toolchain>   # bin/lean, bin/lake, lib/lean
export OXILEAN_LEAN_GUARD=<memory guard>         # called as: <guard> <limit_mb> cmd…
./run.sh build
./run.sh probe "$GATE" Init                      # 1a: expected counts first (ROOT: the root module)
python3 gates/expected_export.py "$GATE" "$GATE/expected-export.json"
./run.sh dump "$OUT" Init                        # private, exported, server, then MANIFEST.tsv
./run.sh dump "$GATE/determinism-run2" Init      # G-5: a second run
python3 gates/check_determinism.py "$OUT" "$GATE/determinism-run2"
python3 gates/check_dump.py "$GATE" "$OUT" --report "$GATE/gates.txt" --out-dir "$GATE/check-dump"
for l in private exported server; do             # CONST-HASH (GK-2); exported/server: Init.exported.ndjson
  python3 gates/check_const_hash.py --export "$OUT/Init.ndjson" --lean-hash "$GATE/const-hash/$l.tsv" \
    --excluded "$GATE/excluded-unsafe.tsv" --out "$GATE/const-hash/check/$l" --named
done
for l in private exported server; do             # VALUES / STATE (GK-3), DOCS (GK-8 (2))
  python3 gates/check_table_values.py "$OUT" "$GATE/values" $l
done
python3 gates/check_docs.py "$OUT" "$GATE/values" private; python3 gates/check_docs.py "$OUT" "$GATE/values" server
python3 gates/planted_faults.py "$GATE" "$OUT" "$GATE/faults" "$GATE/determinism-run2"
python3 gates/not_dumped_extensions.py "$GATE/extension-census.private.tsv" "$OUT/tables.private/TABLES.tsv" "$GATE/not-dumped-extensions.tsv"
python3 gates/extension_readers.py "$GATE/not-dumped-extensions.tsv" "$OXILEAN_LEAN_SYSROOT/src/lean" "$GATE/extension-readers.tsv"
./run.sh leanexport-ref "$OUT" "$GATE/strip-check"   # LeanExport's default export of the same list
./run.sh probe-headers "$GATE/headers" gates/headers/headers.tsv "$OUT"   # the loader gate's reference
```
(`./run.sh probe-values "$GATE" Init` reruns the probe's second route alone.)
(For `exported` and `server`, `check_const_hash.py` takes `Init.exported.ndjson` and
`excluded-unsafe.<level>.tsv`.) The Rust side of CONST-HASH is `oxilean-library`'s
`library hash` (its README).

Std over Init (`$INIT` Init's dump, `$GI` its gate; the same gates with the base, then the layered ones):
```sh
./run.sh probe "$GS" Std "$INIT"                 # the canonical environment [Init, Std] (--base-root)
python3 gates/expected_modules.py "$OXILEAN_LEAN_SYSROOT/lib/lean" Std "$GS/expected-modules.txt" --reached "$GS/init-modules.txt"
python3 gates/expected_export.py "$GS" "$GS/expected-export.json" --base-modules "$INIT/modules.txt"
python3 gates/expected_layering.py "$GS" "$GS/expected-layering.json" --base-gate "$GI" --base-modules "$INIT/modules.txt"
./run.sh dump "$STD" Std "$INIT"                 # bases.tsv, the 504 own modules
python3 gates/check_dump.py "$GS" "$STD" --level all --base "$INIT" --report "$GS/check-dump/report.txt" --out-dir "$GS/check-dump"
python3 gates/check_layered.py "$STD" --base "$INIT" --header-modules "$GS/headers/plain-std.modules.tsv" \
  --expected-modules "$GS/expected-modules.txt" --olean-rows … --expected … --expected-layering "$GS/expected-layering.json"
python3 gates/check_g1b.py "$GS" "$GI" "$INIT/modules.txt"
python3 gates/planted_faults.py "$GS" "$STD" "$GS/faults" "$GS/determinism-run2" --base "$INIT" --base-gate "$GI"
python3 gates/planted_faults_layered.py "$GS" "$STD" "$INIT" "$GI" "$GS/faults-layered" --olean-rows … --header-modules … --expected …
```

Part 1c-1i commands (each Lean process under the guard; paths from the environment):
```sh
for m in false true; do                                              # 1f, both modes (GK-10), then:
  gates/run_file.sh --async $m "$OUT/file/async-$m" fixtures/*.lean
  python3 gates/check_file.py --fixtures fixtures --out "$OUT/file/async-$m" --async $m s01_term_fun …  # G-1
done
python3 gates/hash_inputs.py "$OUT/file" texts.jsonl name-arrays.jsonl s01_term_fun …
librarydump hash-vectors --out v1.tsv --texts texts.jsonl --name-arrays name-arrays.jsonl  # twice
python3 gates/check_hash.py --vectors v1.tsv --second v2.tsv --init-constants init-constants.tsv --texts texts.jsonl
GOLD_V2=… GOLD_V3=… gates/run_g3.sh "$OUT/g3" inputs.tsv                            # G-3
GOLDPARSE=… OXILEAN_TREES_OPTIONS="$(python3 gates/lean_build_options.py --lean-src … --format d-args)" \
  ./run_trees.sh "$SRC" "$OUT/trees" files.txt                                     # 1h, Lean's build options
python3 gates/macro_census.py --library … --trees … --src … --file-out "$OUT/file/async-false" --sim … --sim-needs … --plan … --out …  # 1e, G-4
gates/run_macro_trace.sh "$OUT/trace" fixtures/s0*.lean fixtures/s1[0-7]*.lean     # the census's second route
python3 gates/macro_trace_check.py --traces "$OUT/trace" --commands-tsv "$MACROS/commands.tsv" --file-out "$OUT/file/async-false" --src fixtures
python3 gates/planted_faults_macros.py --macros "$MACROS" --file-out "$OUT/file/async-false" --traces "$OUT/trace" --src fixtures \
  --check-gs ../elab-core-gates/corpus/check_gs.py --gs "$OXILEAN_CORPUS_LISTS/gs" --work "$OUT/pf-macros" --token-command Init.Conv:41
librarydump premise --src "$SRC/Init/Coe.lean" --module Init.Coe --out "$OUT/premise" -D Elab.async=true \
  -D interpreter.prefer_native=false -D linter.coreInternal=true -D pp.rawOnError=true        # 1g, per module
python3 gates/check_premise.py "$OUT/premise" Init.Coe Init.Data.Vector.Lex Init.System.CancelToken  # G-5
python3 gates/planted_faults_b.py --gate … --trees … --src "$SRC" --macros … --library … --out "$GATE/faults-b"  # G-7
```

Wave E1, step S2 (each Lean process under the guard; `$C` the corpus's `elab-core`, `$D`/`$P` the built
`librarydump`/`libraryprobe`):
```sh
$D export-names --names "$C/nested-params/names.txt" --import Lean --out "$C/nested-params/run1"   # twice (run2)
$P hash --import Lean --out "$C/nested-params/lean-hash.private.tsv"
python3 gates/check_export_names.py nested --export "$C/nested-params/run1/export.ndjson" \
  --second "$C/nested-params/run2/export.ndjson" --census "$C/nested-params/census.tsv" \
  --lean-hash "$C/nested-params/lean-hash.private.tsv" --out "$C/nested-params/check/nested"
$D hash-vectors --ids-only --out "$C/gate/hash/ids/ids.run1.tsv"                                  # twice
python3 gates/check_export_names.py ids --ids "$C/gate/hash/ids/ids.run1.tsv" --second … --vectors "$C/gate/hash/vectors.run1.tsv"
python3 gates/check_export_names.py mdata-expected --records "$INIT/Init.ndjson" --records "$INIT/Init.extra.ndjson" \
  --out "$C/mdata-syntax/expected/Init"                                                          # BEFORE the probe
$D mdata-syntax --root Init --out "$C/mdata-syntax/Init.run1.jsonl"                               # twice
$D mdata-syntax --root Std --base "$INIT" --out "$C/mdata-syntax/Std.run1.jsonl"                  # twice
python3 gates/check_export_names.py mdata --probe "$C/mdata-syntax/Init.run1.jsonl" --second … \
  --expected-texts "$C/mdata-syntax/expected/Init.texts.jsonl"
$D file --src gates/edge/Edge.lean --out "$C/edge/run1" --async false                             # twice
python3 gates/check_export_names.py edge --export "$C/edge/run1/Edge.export.ndjson" \
  --commands "$C/edge/run1/Edge.commands.jsonl" --out "$C/edge/summary"
```
Measured 2026-12-08 (machine under load): export-names 3-9 s, 1.30 GB peak RSS; probe hash of
`import Lean` 40 s, 1.86 GB; hash-vectors `--ids-only` 5-6 s, 0.69 GB; mdata-syntax Init 15-23 s,
0.89 GB, Std 13 s, 0.92 GB; the edge file 2-7 s, 0.60 GB. Building: a plain `lake build` (`./run.sh
build`) compiles several modules that import `Lean` at once and was killed at a 4,000 MB limit
(6.6 GB tree RSS); built instead one target per guarded process (`lake build LD.Hash`, …, `lake
build Main`, `lake build librarydump`, `lake build libraryprobe`), each at most 1.23 GB.

Cost on the reference machine (four runs each, 2026-12-06, exact pool): private run 37-98 s,
2.37-2.47 GB peak RSS; exported run 25-49 s, 0.79 GB; server run 16-25 s, 0.81 GB; probe 61 s,
0.51 GB. Std over Init (2026-12-07, two runs): private run 85 s, 1.80-1.87 GB; exported and server
runs 0.87-0.88 GB; the dump is about 450 MB. The outputs (Init's about 470 MB) are not checked in;
they live in the corpus directory (see its `elab-core/README.md`). The gate scripts of the corpus
lists, the replay expectation and the drivers of the Rust gates are in `tools/elab-core-gates`.
