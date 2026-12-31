# oxilean-export

lean4export NDJSON v3.1.0 reader, writer and replay engine, feeding the
oxilean-verify trusted computing base (TCB).

> **Security.** Versions up to 0.1.7 can replay a wrong declaration as accepted. Use 0.1.8 or later; the faults are
> listed under *Security* for 0.1.8 in the
> [changelog](https://github.com/cool-japan/oxilean/blob/master/CHANGELOG.md).

## Purpose

`oxilean-export` parses the NDJSON output of Lean's exporter — since Lean
v4.37 the toolchain's own `bin/leanexport` (sources `src/LeanExport*.lean` of
the Lean repository), which writes the lean4export format 3.1.0 — and replays
each declaration into the `oxilean-kernel` checker. It is the intake layer of
the independent Lean 4 proof checker ("Kernel in a Tab").

It also keeps every record of a file (`read_records`, `read_streaming_records`
→ `RecordStore`), including the `mdata` payloads and `letE`'s `nondep` flag
that LeanExport writes with `--export-mdata`, and writes records back
(`write_export`) in LeanExport's own order: a file LeanExport wrote comes out
byte for byte (checked on the full Lean 4.37 `Init` export, 7,129,530 lines).
`KernelRecords` turns kernel declarations — for instance the constants a
replay installed — into records, so OxiLean can write its own export for an
external checker, and `compare_stores` compares two stores constant by
constant. The kernel's `Expr` has no `mdata` and no `nondep` yet: one
function, `materialize::kernel_shape`, erases them. An `mdata` value is kept as LeanExport's text
(Lean's `repr` of the `DataValue`, not decoded): the source positions inside a
`Syntax` value (`ofSyntax`: `_recApp`, `_patWithRef`, whose `SourceInfo`
`Expr.equal` ignores) stay inside that text, and nothing reads them yet.

## TCB story

This crate is inside the TCB. Its dependency closure is intentionally minimal:

| crate | role |
|---|---|
| `oxilean-kernel` | the only runtime dependency |

Zero external crates from crates.io appear in the release build.
`#![forbid(unsafe_code)]`.

Every record of the export format (names `str`/`num`, levels
`succ`/`max`/`imax`/`param`, expressions `bvar`/`sort`/`const`/`app`/`lam`/
`forallE`/`letE`/`proj`/`natVal`/`strVal`/`mdata`, declarations `axiom`/`def`/
`thm`/`opaque`/`quot`/`inductive`) is represented as a typed Rust value
(`records.rs`); no `unsafe` pointer casts, no transmutes, no
`from_utf8_unchecked`.

## Usage

```rust
use std::fs::File;
use std::io::BufReader;

use oxilean_export::{replay_streaming, ReplayLimits};

let reader = BufReader::new(File::open("export.ndjson")?);
let run = replay_streaming(reader, ReplayLimits::corpus())?; // generous limits for full-corpus runs
println!("{} decls replayed", run.stats.decls_replayed);
for entry in &run.report.entries {
    // entry.name, entry.kind, entry.outcome (ReplayOutcome)
}
```

`replay_streaming` drives a streaming NDJSON parser — it does NOT buffer the
entire file in memory. Index-node objects are budgeted; pathological inputs that
exceed the budget return a typed error rather than panicking or OOMing.

Records and the writer:

```rust
use oxilean_export::{compare_stores, leanexport_order, read_records, write_export, WriteOptions};

let (store, _stats) = read_records(BufReader::new(File::open("Init.ndjson")?))?;
let out = std::io::BufWriter::new(File::create("copy.ndjson")?);
// The order LeanExport started the declarations in: the copy is the same file.
write_export(&store, &leanexport_order(&store), WriteOptions::default(), out)?;
// `WriteOptions { strip_mdata: true }` writes what LeanExport writes without
// `--export-mdata` (what `nanoda_bin` reads).
```

The example `reexport` does this from the command line, and with `--kernel`
writes the constants a replay installed (`cargo run --release -p
oxilean-export --example reexport -- IN OUT [--strip-mdata] [--kernel KOUT]
[--compare]`).

## Cargo features

| Feature | Default | Effect |
|---|---|---|
| `term-depth` | off | Forwards to `oxilean-kernel/term-depth`: the kernel tracks term depth so `oxilean_kernel::fuel::set_term_depth_limit` can be enforced. A term over the limit is reported as the named unsupported feature `TERM_DEPTH_LIMIT` (`"resource limit exceeded: term depth"`), never a rejection. |

0.1.4 also replayed nested inductives without parameters (via the kernel's
nested-to-mutual elaboration) and counts the per-declaration budget in subterms
reached by a term builder; new fixtures live under the workspace's
`tests/fixtures/lean4export/`.

Since 0.2.0 the replay adds every inductive block through the
kernel's port of Lean's `add_inductive` (`oxilean_kernel::inductive::lean`,
nested inductives with parameters included) and the quotient primitives
through the port of `add_quot` (`oxilean_kernel::env::quot_lean`); every
other declaration goes through `oxilean_kernel::check::check` and is added by
`KernelEnvMut::add_checked`. Every record of a constant the kernel makes is
held against that constant at the strength the file's sharing allows
(`Sharing::Equal`, the replay's default, by `Expr.equal`, for a library dump;
`Sharing::Eqv`, up to binder names and infos, for a file LeanExport wrote,
which shares terms by `Expr.eqv`: the strength of Lean's own replay, and the
default of `oxilean-verify`, whose input is such a file). The files of Lean 4
the replay, the reader and the writer follow are named in the crate's `NOTICE`. `NESTED_INDUCTIVES` is no longer reported (the constant is kept).
`Replayer<E: KernelEnvMut = Environment>` replays into any environment that
implements the kernel's traits (`Replayer::with_env`; `oxilean-library`'s
`FileEnv` is one).

## Format pin

| Property | Value |
|---|---|
| Exporter | `bin/leanexport` bundled with the Lean toolchain; header `exporter = lean4export 3.1.0` |
| Lean toolchain | v4.37.0-rc1, githash `0b77e12952ad39077d80d8bd6b66d601f225c321` (`LEAN_GITHASH`; `LEAN4EXPORT_COMMIT` is the same value) |
| lean4export format | NDJSON v3.1.0 (major 3 required; 3.0.0 record shapes accepted) |
| Record kinds | `str`, `num`; `succ`, `max`, `imax`, `param`; `bvar`, `sort`, `const`, `app`, `lam`, `forallE`, `letE`, `proj`, `natVal`, `strVal`, `mdata`; `axiom`, `def`, `thm`, `opaque`, `quot`, `inductive` |

Files of other Lean versions are read the same way; `check_header` says
whether a header is the pinned one, and `oxilean-verify
--require-pinned-header` refuses one that is not. The committed fixtures
under `tests/fixtures/lean4export/` were written by the earlier pin (the
external lean4export at `3de59f10`, Lean v4.32.0-rc1) and stay as they are.

See `docs/VERIFY.md` for the full format specification and unsupported-feature
list.

## Crate details

```toml
[dependencies]
oxilean-export = "0.2.0"
```

- Size: 5,694 SLOC in 18 source files under `src/` (tokei, 2026-12-31); 173 tests (3 more, ignored: the writer round trip on a full export, `tests/writer_round_trip.rs`; G11 on `Init` and `Std`, `tests/g11_terms.rs`; G-HASH-KERNEL, `tests/lean_hash_kernel.rs`)
- License: Apache-2.0
- Edition: 2021
- Rust version: 1.89+
- No build scripts; no proc macros; no C dependencies

Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.
