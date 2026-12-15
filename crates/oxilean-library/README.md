# oxilean-library

Lean 4's `Init` and `Std` libraries for OxiLean, taken from real Lean rather than rebuilt: the library
dump of `tools/lean-library-dump` (Lean v4.37.0-rc1) is cross-checked, every declaration is replayed
through OxiLean's kernel, and the result is cached per module under a SHA-256 pin, one cache per
library (Std's over Init's, with Init's pin in its index). A loader reads the caches back for a file
header (`module` or not, its imports with their `public`, `meta` and `all` flags) as Lean's own header
processing imports it, and the layered environment (`env`) serves that header's constants to the
kernel.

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
  and the dump's own exported and server headers, all equal. The cache of such a dump is built over its bases' caches (below, *A library over its
  bases*).
- **Cache** (`build`, `cache`): `build` replays the private export from an empty environment with
  the replay gate's settings and refuses to write anything unless every declaration verifies. The
  cache has one file per module plus a file for the records without a module, all listed in an
  index.
  - A module file holds a self-contained module-local pool. It contains the module's declaration
    records as the export has them (`mdata` and `letE`'s `nondep` kept), its table entries at the
    three levels (private, exported, server; a table equal to another level's is stored once), its
    constant rows with their visibility, its own copies of the theorems several modules realized
    (the dump's `constant_copy` rows), the installed `isProp` bit of each inductive type, and its
    kernel overrides (none for Lean's libraries).
  - It is encoded with `oxicode` under an explicit configuration (`cache::format::CACHE_CONFIG`:
    little endian, variable-length integers, no limit) and compressed with `oxiarc-zstd`. A
    format-version field comes after the magic (`FORMAT_VERSION`, now 6: version 5 added each
    module's own copies, `ModuleBody::copies`; version 6 (wave E1, G11) the `isProp` bit of every
    inductive type, `DeclEntry::props`, an `OverrideRec` without `is_prop`, and an optional
    `deprecated_syntax_replacement.declName`).
  - **Rule:** any change of what the builder writes for the same dump (a field, the order of two
    fields, the encoding configuration, the kernel terms of the overrides)
    bumps `FORMAT_VERSION`. The closure test pins the SHA-256 of the uncompressed payloads of the
    checked-in closure's cache, so such a change fails it until the version and the golden value
    are bumped together (GK-18).
  - `deprecated_syntax_replacement.declName` is optional in the record (Std has entries without a
    replacement); format 6 encodes it as an option, so a row without a replacement has an
    encoding (format 5 kept a present name as a bare index and refused an absent one).
  - The index records its producer (`oxilean-library <version>`) and the override counts per
    kind; `verify` prints them. `build --expected-overrides none` (or `kind=N,…`) refuses a
    build whose counts differ, and every build writes `overrides.tsv` (name, kind, what differs)
    beside the index.
  - Its eager head carries the names and the constant and declaration index. Its lazy body is
    decompressed at the first lookup into the module and carries the expression and declaration
    records, each encoded on its own so that one constant decodes alone.
  - The SHA-256 of the index file is the pin, and the index pins every module file. Every file is
    checked against its pin before anything is decompressed, and then against the format version.
- **Kernel overrides**: the replay installs the constants Lean's kernel makes (the kernel's port
  of Lean's `add_inductive` and `add_quot`, wave E1, `TODO_VERIFY.md` G11) and holds every record
  of them to the installed constant first; the build compares again on Lean's fields, and a
  constant that differs would be an override (the cache keeps Lean's record and the installed
  form). On `Init` there is none of any kind (gate G11-OVERRIDES, `--expected-overrides none`;
  before wave E1: 197 inductive types differing in `isProp`, 316 recursors, 4 quotient
  primitives). `isProp` is not one of Lean's fields: the kernel computes it, the cache stores the
  installed bit per inductive type, and the decoder sets it.
- **A library over its bases** (`build::build_layered_here`, `cache::index::LayerInfo`; wave E1 step
  S7a): one cache per library. `library build <dump> <cache> --base <base-dump> --base-cache
  <base-cache>` replays the bases' private exports and then the library's into one environment
  (nothing is written unless every event of both verifies) and writes the library's modules only.
  - The index of a library over bases is the index every cache has, followed in the same compressed
    payload by a layer record: per base its root module, the pin of its cache, its module count and
    the SHA-256 of its dump's `MANIFEST.tsv` (the rows of `bases.tsv`, which `LayeredDump::open` held
    the base dumps to). A library without a base has no layer record, so `Init`'s index, its pin and
    every byte of its cache are what they were, and `FORMAT_VERSION` stays 6. `Library::open` reads
    both; `Library::layer()` gives the record. A layered index opened as a single library by code
    that knows only the first part is refused (`cache::index::open_index`).
  - Module files are found by name. A module's file is named after its environment index
    (`m0678.oxlib` is Std's first module: the dump's `module.idx` continues after the base's 678), so
    the files of two libraries never have the same name, and a record's holder
    (`RecordLoc::env_idx`) names the module the same way in every library.
  - A constant row whose name a base declares and for which the library's export has no record (a
    theorem of the base realized again in a module above it: `Nat.repeat.eq_def` in
    `Std.Data.Iterators.Lemmas.Producers.Repeat`) has the holder `Holder::Base` and is served from
    the module's own copy (the dump's `constant_copy` row), as Lean serves it. `Holder` is encoded as
    the option of a record location it was, so a cache without such rows has the same bytes.
  - The process tables (records without a module: `option`, `builtin_simproc`,
    `builtin_simproc_decl`) that equal the lowest base's are not written again; the layer record
    lists them with their counts and digests, and `tables --base-cache` compares them with the
    base's cache (`table_gate::verify_global_as_base`).
  - A session (`env::LibrarySession::new`, lowest library first) refuses a library whose base is
    not below it in the session under the pin the library was built over, naming both pins; the
    builder refuses a base cache that was not built from the base dump `bases.tsv` pins.
  - Gate G-1 of a layered build (`layered::g1_layered`, `build … --g1`): every constant the session
    loads for a non-`module` file importing the library equals the replayed environment's, except
    the base constants the library's environment resolves to a copy in one of its own modules; they
    are listed (`Std` over `Init`: `Nat.repeat.eq_def: value`, one name) and anything else fails.
- **Layered environment** (`env`, wave E1 decision K2): `env::ModulePart` is one module at one part
  (private, exported or server), decoded on demand and shared by every header that loads that
  (module, part); `env::HeaderBase` is what one header loads, validated when it is built, with
  Lean's resolution of the names several loaded modules declare (`resolve`); `env::FileEnv` is a
  header base plus a persistent overlay of the file's own declarations, implements the kernel's
  `KernelEnv` and `KernelEnvMut`, and clones in O(1); `env::LibrarySession` shares parts and bases
  per process over one or several libraries. An error at construction names the module and the
  file; a decode failure after construction is latched and reported by the checker as an
  environment storage failure. `LoadedEnv` stays the loader's own surface and builds a
  `HeaderBase` (`into_header_base`).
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
  - `find` needs `&mut LoadedEnv` (exclusive access: it decodes and memoizes). The kernel reads a
    library through `env::FileEnv` (above), whose lookup takes `&self`.
- **Verify** (`verify`): replays a cache again in the export's order and compares the result,
  exactly and constant by constant, with what the cache loads.

## Gates (Lean 4.37.0-rc1 `Init`, measured)

| Gate | Result |
|---|---|
| G-1 round trip | the environment loaded for the dump's private header (a non-`module` file importing `Init`): 68,748 constants compared with the replayed environment, 0 differing, by lookup and by `to_environment` |
| G-2 exported view | per module: 678/678 modules' exported parts equal their dumped constant rows; 54,254 derived constants equal the dumped exported declarations and 261 derived copies equal the dump's exported `constant_copy` rows by `Expr.equal` (binder names and binder infos compared: the dump shares exactly); the loader, for the dump's exported header, serves 54,366 constants, all equal to the dumped exported declarations by value, 112 names resolved among copies. Planted faults: a hidden value recorded as exposed (`--plant-exposed`) and a module's own copy recorded as exposed (`--plant-exposed-copy`) each turn it red |
| LOADER (GK-6 (4)) | 19 headers (`tools/lean-library-dump/gates/headers/headers.tsv` and the dump's own exported header at `.exported` and `.server`): the loaded modules, their order and flags, and every constant's full structural hash equal real Lean's header processing (`libraryprobe header`); `find` equals the served record everywhere (on Lean's fields; 0 kernel overrides since wave E1, 517 before). E.g. `module` + `import Init`: 678 modules (674 with data), 54,873 Lean constants = 54,351 served + 522 excluded, 111 names resolved among copies; a non-`module` `import Init`: 69,422 = 68,748 + 674. Planted faults: private imports followed (11 of 19 headers fail), a binder name changed (19 of 19) |
| G-3 lookup budget | release build, three runs: index load 0.49-0.57 s, lookup of the 1,813-constant demand closure 0.28-0.35 s, peak RSS 185 MB (2026-12-07, three streams on the machine) (budget 2 s / 400 MB) |
| TABLES (GK-5) | for every module and the global file, at the three levels, `ModuleFile::tables` equals the dump's rows of that module record by record and in order (names compared by structural hash, expressions by full hash): private 262,380 records, exported 201,009, server 246,277 (the 69,587 `visibility` rows are folded into the constant entries and compared by G-2), 0 differing; 16.3 s, 473 MB |
| RESERIALIZE (GK-4) | the cross-check serializes every table record it read again and compares it with its source line as JSON: private 262,380 (81 tables), exported 270,596 (82), server 246,277 (81) records, 0 differing |
| HASH (GK-2) | the structural hash of every constant, computed from the cache's records, equals the hash real Lean computed: private level 68,748 compared, 0 differing (the 674 probe constants not in the cache are the excluded ones); the loader's exported view 54,366 compared, 0 differing (526 excluded) |
| VERIFY | the cache replayed again: 67,292 records verified, 0 failed, 68,748 constants equal to what it loads; the table digests of the 679 files at the three levels equal the index's; a wrong pin is refused (exit 2) |

### `Std` over `Init` (wave E1 step S7a, measured 2026-12-08)

| Gate | Result |
|---|---|
| Build | `Init`'s export replayed first (67,292 events verified, 68,748 constants), then `Std`'s: 51,084 events verified, 0 unsupported, 0 rejected, 52,456 constants, 0 kernel overrides; the environment has 121,204 constants. 504 module files and the global file, 41,539,939 bytes, pin `f8459ee3…` over `Init`'s `739e23f1…` (wave E1's build as 0.1.7, 2026-12-08); a second build gives the same pin. A build by another crate version has other pins (the index names the producer, and a layered index its base's pin); no `Std` cache was built by 0.1.8 yet. 39 constant rows (24 names) have their record in `Init` and are served from the module's own copy; 9 process tables are stored as `Init`'s |
| G-1 layered | a non-`module` file importing `Std`: 121,204 constants loaded (68,748 of them `Init`'s), all compared with the replayed environment, 121,203 equal, 1 replaced by a copy in a module of `Std` (`Nat.repeat.eq_def: value`), 0 unexplained, 0 missing, 0 extra |
| TABLES | every module of `Std` and the global file at the three levels against the dump's rows: private 198,827 records, exported 150,532, server 187,994, 0 differing; the 9 tables stored as the base's equal `Init`'s cache |
| LOADER | 9 headers over the two caches (`tools/lean-library-dump/gates/headers-std/headers.tsv` and `Std`'s dump's own exported header at `.exported` and `.server`): modules, order, flags and every constant's full structural hash equal real Lean's header processing; e.g. a non-`module` `import Std`: 1,182 modules, 122,321 Lean constants = 121,204 served + 1,117 excluded, 170 names resolved among copies; `module` + `import Std`: 98,040 = 97,154 + 886, 161 names. `Init`'s 19 headers pass over the two caches as on `Init`'s alone |
| G-K2-RESOLVE (Std half) | `FileEnv::find` under the 9 headers returns the constant whose structural hash is Lean's for every name, the resolution tables have 170, 155, 170, 161, 161, 161, 109, 162 and 162 names; `Nat.repeat.eq_def` is `Std`'s copy under `import Std` and `Init`'s under `import Init`. Planted: a lookup that skips the table serves another copy for exactly 12 names under `import Std` |
| G-K2-SHARE (Std half) | two headers hold the same part for every (module, part) they share and different parts where the part differs: `module` + `import Init` against `module` + `import Std` share 677 parts and differ in one, `Init.Data.Iterators.Lemmas.Monadic.Basic` (loaded for its IR only under the first, with its exported part under the second). Planted: parts keyed by name only |
| G-HASH-KERNEL through `FileEnv` | Lean's `Expr.hash` of every constant's type and value under `import Std` (`librarydump hash-vectors`): types 118,861 equal, 2,343 unequal; values 109,147 equal, 8,148 unequal (the unequal ones hold `mdata` or a `nondep` `let`, which the kernel's terms do not carry before step S6); the value of `Nat.repeat.eq_def` is equal, as `Std`'s copy (it was the one unequal named row while the gate read the records) |

At the exported level the declarations use 1,498 constants the level does not have (the dump's
`dangling` table; re-measured through the loader for the dump's exported header: 1,498). They are
absent by Lean's design: the references are in Lean's own exported `.olean` parts, and Lean's own
exported environment lacks the constants they name (the dump finds them with
`Expr.getUsedConstants` and a failing `env.find?`, RECORDS.md section 4), so neither the dump nor
the loader lost them.

The whole cache is 60.9 MB (60,902,708 bytes in 678 module files and the global file), pin
`739e23f1…` (format 6, 2026-12-08; format 5 was 60,685,268 bytes, pin `729d22b5…`) for the dump
of 2026-12-06. The pin covers the index, which names the producer (`oxilean-library` and its crate
version): built by 0.1.8 (2026-12-14) the same dump gives the same 678 module files byte for byte and
pin `5e90b26d…`, the index differing only in the producer string. A build with `--g1` takes 390-420 s (replay 301 s)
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
# a library over its base (Std over Init): the caches are given lowest first
cargo run --release -p oxilean-library --example library -- build <Std dump> <Std cache> \
    --base <Init dump> --base-cache <Init cache> --expected-verified 51084 --expected-overrides none --g1
cargo run --release -p oxilean-library --example library -- tables <Std dump> <Std cache> --base-cache <Init cache>
cargo run --release -p oxilean-library --example library -- headers <Std cache> \
    tools/lean-library-dump/gates/headers-std/headers.tsv <gate-Std>/headers --base-cache <Init cache> [--only NAME]
```

`verify`, `g2`, `hash` and `measure` load one library alone and refuse the cache of a library over
bases with a message that says so; such a cache is held by its build's layered G-1, by `tables
--base-cache` and by `headers --base-cache` (the loader gate compares every constant's structural
hash with real Lean's per header).

`tools/elab-core-gates/gate/cache/run-build.sh WORKTREE DUMP_DIR WORK_DIR` runs the `build … --g1`
line above under a memory guard (`OXILEAN_MEMGUARD`), logs it to `WORK_DIR/build.out` and replaces
`WORK_DIR/cache` only when the build passes; `run-build-layered.sh` does the same for a library
over a base and `run-headers-layered.sh` runs the loader gate one header per process; `tools/elab-core-gates/gate/mutations/mutate_library.py`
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
- The tables are cached and read back, but nothing consumes them yet: the environment extensions
  come with the elaborator port. That they are read back unchanged is gate TABLES above
  (`src/table_gate.rs`).
- The public and private scope views of a `module` file (E39, wave E9) are not here; see the loader
  above.
- `verify`, `g2`, `hash` and `measure` on the cache of a library over bases (see the commands).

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

`tests/two_libraries.rs` runs the layered pipeline on a second checked-in pack
(`testdata/init-std-closure.pack.zst`, 1,372,477 bytes, made by `make_closure --over`: two reduced
dumps, `Init` with 212 constants and `Std` over it with 10, and
the probes of eight headers; see `NOTICE`). The seeds hold a constant of `Std` that uses `Init`,
the base's theorem `Nat.repeat.eq_def` with its copy in a module of `Std`, a base theorem with two
rows inside `Std`, a theorem of `Std` realized in two of its modules, a module of `Init` whose part
rises under `Std` and a private import. The test builds both caches, checks the layer record, the
rows served from a module's copy, the layered G-1, the tables, the loader gate and the layered
environment on the headers, the part sharing across the two libraries, and the refusals (another
base, a base row without its copy), with their planted faults.

The whole-library gates of the layered environment are ignored tests of `tests/k2_env.rs`
(`OXILEAN_LIBRARY_CACHE`, `OXILEAN_K2_PROBES`; for a library over bases also
`OXILEAN_K2_BASE_CACHES`, lowest first, and `OXILEAN_K2_HEADERS`), `tests/k2_replay.rs`,
`tests/k2_clone.rs`, `tests/k2_mem.rs` and `tests/hash_file_env.rs` (`OXILEAN_HASH_VECTORS`,
`OXILEAN_HASH_CACHES`, `OXILEAN_HASH_HEADER`).

The full-`Init` gates are ignored tests (`OXILEAN_LIBRARY_DUMP=<dump>`) and subcommands of
`examples/library.rs`. The ignored test also checks, for ten (header, theorem) pairs, the served
kind and full hash of a theorem realized in several modules against real Lean
(`tools/lean-library-dump/gates/headers/expected-copies.tsv`, regenerated by
`python3 -I tools/lean-library-dump/gates/headers/expected_copies.py <gate>/headers >
tools/lean-library-dump/gates/headers/expected-copies.tsv`).

## Licence

Apache-2.0. The test data is exported from Lean 4 (Apache-2.0); see `NOTICE`.
