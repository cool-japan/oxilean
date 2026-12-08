# oxilean-library

Lean 4's `Init` library for OxiLean, taken from real Lean rather than rebuilt: the library dump of
`tools/lean-library-dump` (Lean v4.37.0-rc1) is cross-checked, every declaration is replayed through
OxiLean's kernel, and the result is cached per module under a SHA-256 pin. A loader reads the cache
back for a file header (`module` or not, its imports with their `public`, `meta` and `all` flags) as
Lean's own header processing imports it.

## What it is

- **Reader and cross-check** (`dump`, `tables`, `crosscheck`): the record types of every table of
  `RECORDS.md`, read with unknown fields refused. The cross-check compares every count with the
  dump's own figures (each table with `MANIFEST.tsv`, the export with its line count, the pools and
  constants with the `COUNTS` line of each run, one `visibility` row per private constant row). It
  also resolves every reference, giving each constant reference a named outcome: a constant of the
  level, an excluded (unsafe) constant, a private constant the exported level drops, or an
  inherited structure field. At the exported level, the constants the declarations use and the
  level lacks must be exactly the `dangling` table. On the full `Init` dump all 269 counts agree
  (89 private, 91 exported, 89 server) and no reference is unexplained.
- **Layered dumps** (`layered`, `crosscheck::cross_check_layered`): a dump over the dumps of the
  libraries below it (Std over Init, `RECORDS.md` section 3). `LayeredDump::open(dir, bases)` reads
  `bases.tsv` and refuses a base whose root, module count or SHA-256 of `modules.txt` or
  `MANIFEST.tsv` is not the pinned one, naming the field. The layered cross-check resolves a
  reference to a base's constant by name against the base's export of the same level (outcome
  `BaseConstant`), checks that every table's `module` is an own module and the `COUNTS` line's
  `base_modules`, and serializes every record again (RESERIALIZE). On Std over Init: 275 counts
  agree (91 private, 93 exported, 91 server), 111,759 / 109,655 / 109,655 references are base
  constants, the exported level's dangling constants are exactly the table's 746, 0 records differ.
  `DumpGraph` reads the `module` tables of the bases and the dump as one module graph, and
  `closure_gate` compares the import closure (`closure::import_closure`) with real Lean's header
  processing per header: gate G-L3, 9 headers of `tools/lean-library-dump/gates/headers-std/`
  and the dump's own exported and server headers, all equal. No Std cache is built yet (one cache
  per library with the base's pin in its index comes with `FORMAT_VERSION` 6, before wave E9).
- **Cache** (`build`, `cache`): `build` replays the private export from an empty environment with
  the replay gate's settings and refuses to write anything unless every declaration verifies. The
  cache has one file per module plus a file for the records without a module, all listed in an
  index.
  - A module file holds a self-contained module-local pool. It contains the module's declaration
    records as the export has them (`mdata` and `letE`'s `nondep` kept), its table entries at the
    three levels (private, exported, server; a table equal to another level's is stored once), its
    constant rows with their visibility, its own copies of the theorems several modules realized
    (the dump's `constant_copy` rows), and its kernel overrides.
  - It is encoded with `oxicode` under an explicit configuration (`cache::format::CACHE_CONFIG`:
    little endian, variable-length integers, no limit) and compressed with `oxiarc-zstd`. A
    format-version field comes after the magic (`FORMAT_VERSION`, now 5: version 5 added each
    module's own copies, `ModuleBody::copies`).
  - **Rule:** any change of what the builder writes for the same dump (a field, the order of two
    fields, the encoding configuration, the kernel terms of the overrides, e.g. when G11 is fixed)
    bumps `FORMAT_VERSION`. The closure test pins the SHA-256 of the uncompressed payloads of the
    checked-in closure's cache, so such a change fails it until the version and the golden value
    are bumped together (GK-18).
  - `deprecated_syntax_replacement.declName` is optional in the record (Std has entries without a
    replacement); format 5 encodes a present name as the bare index it had before, so `Init`'s
    cache is unchanged (pin `729d22b5…`), and refuses an absent one by name: a cache of a library
    with such an entry needs format 6.
  - The index records its producer (`oxilean-library <version>`) and the override counts per
    kind; `verify` prints them. `build --expected-overrides induct=197,quot=4,rec=316` refuses a
    build whose counts differ, and every build writes `overrides.tsv` (name, kind, what differs)
    beside the index.
  - Its eager head carries the names and the constant and declaration index. Its lazy body is
    decompressed at the first lookup into the module and carries the expression and declaration
    records, each encoded on its own so that one constant decodes alone.
  - The SHA-256 of the index file is the pin, and the index pins every module file. Every file is
    checked against its pin before anything is decompressed, and then against the format version.
- **Kernel overrides**: for some constants the kernel installs another form than the record's. On
  `Init`:
  - 197 inductive types differ only in `isProp`, which the format does not carry;
  - 316 recursors are the kernel's own derivation (`TODO_VERIFY.md` G11; 245 differ in the type,
    71 in a rule);
  - 4 quotient primitives come from `add_quot`.

  The cache keeps Lean's record and, for those constants, the installed form, so the loaded
  environment is the replayed one. Until G11 is closed, recursors and the quotient primitives are
  served as the kernel's own terms: their loaded form is not Lean's and must not be pinned.
- **Loader** (`loader`, `closure`, `resolve`, `exported`):
  - `Library::open` opens the index under a pin. `Library::load(&Header)` computes what Lean's
    header processing loads, reads the heads of the modules loaded with data, and decodes a
    constant at its first `LoadedEnv::find`.
  - A `Header` is a file header: `Header::parse(text, in_server)` reads one as Lean's
    `HeaderSyntax.imports` makes its imports (`src/Lean/Elab/Import.lean:29-43`: without `prelude`,
    `import Init` and `meta import Init` first; outside `module` every import is public);
    `Header::module(imports, in_server)` and `Header::non_module(modules)` build one. The level is
    `processHeaderCore`'s (`Import.lean:141-160`): a `module` file imports at `.exported`, or at
    `.server` in the language server; any other file at `.private`. `Library::dump_header(level)`
    is the header each level of the dump was written with, and `Library::load_level(level)` loads
    it.
  - The rule, ported (no rule keyed on a name):
    1. The import closure (`closure::import_closure`) is Lean's `importModulesCore`
       (`src/Lean/Environment.lean:2508-2645`, its `go` at 2581-2632): per import, `needsData`,
       `importAll`, `isExported`, `needsIRTrans` and `irPhases` as Lean computes them, a module
       already met bumped and its closure walked again, a new one inserted after its imports
       (post-order: the module order `resolveImportedEntry` sees), and a `module` importer refused
       a direct import of a non-`module` file (2516-2520). `LoadedEnv::effective_modules` lists
       the result; a module loaded for its IR only contributes nothing.
    2. Each loaded module contributes its data part (`mainModule?`, 2416-2438): the private part
       under `importAll` (every constant as the kernel checked it), else the exported part. In the
       exported part a constant is derived from its private record and the dump's visibility
       record by Lean's `AddDecl` rules (`exported::derive`, the crate's one derivation): a
       theorem, definition or opaque constant whose value is hidden becomes an axiom with the same
       name, universe parameters and type; an invisible constant, or one that would become unsafe,
       is absent.
    3. A name several loaded modules declare (a theorem realized in several modules) is resolved
       among the modules' own copies, each derived for its module's part, in module order
       (`resolve`: `resolveImportedEntry` and `subsumesInfo`, 2669-2730): a later copy replaces the
       kept one when it subsumes it (a theorem with the same `all`; a theorem over a safe axiom of
       its name; an axiom over an axiom whose type passes `isPropCheap`), types compared by `==`,
       i.e. `Expr.eqv` (`src/Lean/Expr.lean:816-820`). Two copies neither of which subsumes the
       other are refused as Lean refuses them (`checkImportConflicts`, 2731-2790):
       `LibraryError::Import`.
    4. Tables (`setImportedEntries` of `mainModule?`, 2852): `LoadedEnv::tables(k)` gives module
       `k`'s entries of its data part; `LoadedEnv::server_tables(k)` the part the language server
       reads (`serverData?`, 2437-2446: the private part under `importAll`, the `.olean.server`
       part at the server level, with the declaration ranges and docstrings the exported part does
       not have).
  - The loader returns one map per load, Lean's `env.constants` (the kernel environment, the
    private scope), with each loaded module's level in `effective_modules`. The scope views a
    `module` file sees (its public and private scopes over the same constants) belong to the
    module-system unit E39 (wave E9 of the elaborator-core plan).
  - Every file is read through a `CacheSource`: `Library::open(dir, pin)` uses a `DirSource`;
    `Library::open_source(Box::new(MemorySource), pin)` opens a cache whose files are already in
    memory (a wasm32 host fetches them and `insert`s each by name; `MemorySource::from_dir` reads a
    directory once). The pins are checked the same way; the closure test loads the checked-in
    closure both ways and compares constants and tables (GK-17).

    ```rust,ignore
    let lib = Library::open(Path::new("cache"), None)?;                 // from a directory
    let mut mem = MemorySource::new();
    mem.insert("library.idx", index_bytes); /* … every module file … */
    let lib = Library::open_source(Box::new(mem), Some(pin))?;          // from memory
    let header = Header::parse("module\n\nimport Init\n", false)?;
    let mut env = lib.load(&header)?;
    let c = env.find(&name)?;                                           // decoded on demand
    ```
  - `to_environment` installs a loaded environment into a kernel `Environment`.
  - `find` needs `&mut LoadedEnv` (exclusive access: it decodes and memoizes). Wave E1's K2 lookup
    trait (the kernel's environment interface of the elaborator-core plan) replaces this surface.
- **Verify** (`verify`): replays a cache again in the export's order and compares the result,
  exactly and constant by constant, with what the cache loads.

## Gates (Lean 4.37.0-rc1 `Init`, measured)

| Gate | Result |
|---|---|
| G-1 round trip | the environment loaded for the dump's private header (a non-`module` file importing `Init`): 68,748 constants compared with the replayed environment, 0 differing, by lookup and by `to_environment` |
| G-2 exported view | per module: 678/678 modules' exported parts equal their dumped constant rows; 54,254 derived constants equal the dumped exported declarations and 261 derived copies equal the dump's exported `constant_copy` rows by `Expr.equal` (binder names and binder infos compared: the dump shares exactly); the loader, for the dump's exported header, serves 54,366 constants, all equal to the dumped exported declarations by value, 112 names resolved among copies. Planted faults: a hidden value recorded as exposed (`--plant-exposed`) and a module's own copy recorded as exposed (`--plant-exposed-copy`) each turn it red |
| LOADER (GK-6 (4)) | 19 headers (`tools/lean-library-dump/gates/headers/headers.tsv` and the dump's own exported header at `.exported` and `.server`): the loaded modules, their order and flags, and every constant's full structural hash equal real Lean's header processing (`libraryprobe header`); `find` equals the served record everywhere but the kernel overrides (517 on `import Init`). E.g. `module` + `import Init`: 678 modules (674 with data), 54,873 Lean constants = 54,351 served + 522 excluded, 111 names resolved among copies; a non-`module` `import Init`: 69,422 = 68,748 + 674. Planted faults: private imports followed (11 of 19 headers fail), a binder name changed (19 of 19) |
| G-3 lookup budget | release build, three runs: index load 0.49-0.57 s, lookup of the 1,813-constant demand closure 0.28-0.35 s, peak RSS 185 MB (2026-12-07, three streams on the machine) (budget 2 s / 400 MB) |
| TABLES (GK-5) | for every module and the global file, at the three levels, `ModuleFile::tables` equals the dump's rows of that module record by record and in order (names compared by structural hash, expressions by full hash): private 262,380 records, exported 201,009, server 246,277 (the 69,587 `visibility` rows are folded into the constant entries and compared by G-2), 0 differing; 16.3 s, 473 MB |
| RESERIALIZE (GK-4) | the cross-check serializes every table record it read again and compares it with its source line as JSON: private 262,380 (81 tables), exported 270,596 (82), server 246,277 (81) records, 0 differing |
| HASH (GK-2) | the structural hash of every constant, computed from the cache's records, equals the hash real Lean computed: private level 68,748 compared, 0 differing (the 674 probe constants not in the cache are the excluded ones); the loader's exported view 54,366 compared, 0 differing (526 excluded) |
| VERIFY | the cache replayed again: 67,292 records verified, 0 failed, 68,748 constants equal to what it loads; the table digests of the 679 files at the three levels equal the index's; a wrong pin is refused (exit 2) |

At the exported level the declarations use 1,498 constants the level does not have (the dump's
`dangling` table; re-measured through the loader for the dump's exported header: 1,498). They are
absent by Lean's design: the references are in Lean's own exported `.olean` parts, and Lean's own
exported environment lacks the constants they name (the dump finds them with
`Expr.getUsedConstants` and a failing `env.find?`, RECORDS.md section 4), so neither the dump nor
the loader lost them.

The whole cache is 60.7 MB (60,685,268 bytes in 678 module files and the global file), pin
`729d22b5…` (format 5) for the dump of 2026-12-06. A build with `--g1` takes 390-420 s (replay 301 s)
with a peak RSS of 2.74 GB (it keeps the replayed environment); a full decode of the 68,748
constants takes 4.8-5.1 s with a peak RSS of 822-958 MB (two runs, 2026-12-06/07).

Size measurements (GK-19, `library size <cache>`, on the uncompressed payloads, 108.5 MB):

| variant | bytes | compress | decompress |
|---|---|---|---|
| zstd 9 (used) | 60,666,256 | 29.0 s | 1.56 s |
| zstd 15 | 60,839,929 | 37.8 s | 1.39 s |
| zstd 19 | 60,805,163 | 36.7 s | 1.49 s |
| (a) a table equal at the private and exported levels stored once (applied, format 3) | 6,184 of 8,771 non-empty (module, table) pairs; the exported table payload 1,949,611 bytes smaller uncompressed | | |
| (b) a server table equal to another level's stored once (applied, format 4) | 7,455 pairs stored as the private table, 952 as the exported table, 0 non-empty server tables apart | | |
| (c) a pool shared across modules (reported, not applied) | 1,052,561 of 7,890,034 expression records (6,354,037 of 59,576,791 encoded bytes) are held by an earlier module too | | |

Higher zstd levels of `oxiarc-zstd` do not make the payloads smaller (the records are already
varint-encoded), so level 9 stays. (The compression times were measured on a loaded machine.)

Commands (every path an argument):

```sh
cargo run --release -p oxilean-library --example library -- build <dump> <cache> --expected-verified 67292 --g1
cargo run --release -p oxilean-library --example library -- verify <cache> [--pin SHA256]
cargo run --release -p oxilean-library --example library -- g2 <dump> <cache> [--plant-exposed | --plant-exposed-copy]
cargo run --release -p oxilean-library --example library -- tables <dump> <cache>
cargo run --release -p oxilean-library --example library -- hash <cache> \
    <gate>/const-hash/private.tsv 674 <gate>/const-hash/exported.tsv 526
cargo run --release -p oxilean-library --example library -- headers <cache> \
    tools/lean-library-dump/gates/headers/headers.tsv <gate>/headers
cargo run --release -p oxilean-library --example library -- size <cache>
cargo run --release -p oxilean-library --example library -- crosscheck <dump> [--base <base-dump>]…
cargo run --release -p oxilean-library --example library -- closure <dump> <headers.tsv> <probe-dir> \
    --base <base-dump> [--level exported|private|server] [--only NAME] [--plant-follow-private-imports]
cargo run --release -p oxilean-library --example library -- measure <cache> <names-file> --exact
```

`tools/elab-core-gates/gate/cache/run-build.sh WORKTREE DUMP_DIR WORK_DIR` runs the `build … --g1`
line above under a memory guard (`OXILEAN_MEMGUARD`), logs it to `WORK_DIR/build.out` and replaces
`WORK_DIR/cache` only when the build passes; `tools/elab-core-gates/gate/mutations/mutate_library.py`
is the mutation driver of the crate's gates (that directory's README lists the mutations).

`hash` takes the probe's files (`libraryprobe hash`, `tools/lean-library-dump/RECORDS.md` section
10) and the number of probe constants the cache does not hold. Its planted faults
(`--plant-binder-name`: a binder name changed on the way into the hasher, as a wrong cache builder
would; `--plant-nat-literal`: a Nat literal read as one more, as a wrong reader would) turn it red
and name the constants (`outParam`, `Nat.pow.match_1`, …); the closure test runs all three.

`headers` is the loader gate: `<gate>/headers` is what
`tools/lean-library-dump/run.sh probe-headers <gate>/headers <headers.tsv> <dump>` wrote from real
Lean. Its planted faults are `--plant-follow-private-imports` (the closure follows private imports
for a `module` importer) and `--plant-binder-name`.

`closure` is gate G-L3 on a layered dump: `<probe-dir>` is what `run.sh probe-headers <probe-dir>
gates/headers-std/headers.tsv <dump> <base-dump>` wrote. `--plant-follow-private-imports` turns it
red, and the mutation `closure_private_imports_layered` of
`tools/elab-core-gates/gate/mutations/mutate_library.py`
(the same fault as a code change) is red too.

## What it is not (yet)

- Full `Init` is not shipped. The cache is built locally from a dump
  (`cargo run --release -p oxilean-library --example library -- build <dump> <cache>`). A
  hash-pinned download and the `oxilean library build|verify` CLI commands are later work.
- The kernel overrides disappear when the kernel derives Lean's own recursor terms (G11). The
  `isProp` overrides stay.
- The tables are cached and read back, but nothing consumes them yet: the environment extensions
  come with the elaborator port. That they are read back unchanged is gate TABLES above
  (`src/table_gate.rs`).
- The public and private scope views of a `module` file (E39, wave E9) and the K2 lookup trait
  (wave E1) are not here; see the loader above.

## Tests

`cargo nextest run -p oxilean-library` runs the unit tests and the pipeline on a checked-in closure
of 1,835 constants (`testdata/init-closure.pack.zst`, 3.1 MB, made by `examples/make_closure.rs`
from the seed list `closure-seed.r3.txt` of the corpus, with the probe's structural hashes of
those constants and, reduced to them, real Lean's header processing of ten headers; see
`NOTICE`).

- The pipeline covers cross-check, replay, cache, the round trip, the exported view, verify and
  the loader gate (the closure holds definitions a `module` file hides, the two-module theorems
  `ite.congr_simp`, `List.take.eq_def`, `List.takeWhile.eq_def` and `Std.Slice.size.eq_1` with
  their copies, and headers whose private imports Lean does not follow).
- It also covers the planted faults: a flipped byte, a format-version-0 cache, an entry naming an
  absent constant, a visibility record that exposes a hidden value, the hash gate's binder name
  and Nat literal faults, and the loader gate's closure fault (private imports followed).

The full-`Init` gates are ignored tests (`OXILEAN_LIBRARY_DUMP=<dump>`) and subcommands of
`examples/library.rs`. The ignored test also checks, for ten (header, theorem) pairs, the served
kind and full hash of a theorem realized in several modules against real Lean
(`tools/lean-library-dump/gates/headers/expected-copies.tsv`, regenerated by
`python3 -I tools/lean-library-dump/gates/headers/expected_copies.py <gate>/headers >
tools/lean-library-dump/gates/headers/expected-copies.tsv`).

## Licence

Apache-2.0. The test data is exported from Lean 4 (Apache-2.0); see `NOTICE`.
