# oxilean-verify

Independent Lean 4 proof checker — streaming three-bucket verdict engine and
product CLI.

> **Security.** Versions up to 0.1.7 can report a wrong declaration as `verified`. Use 0.1.8 or later;
> the faults are listed under *Security* for 0.1.8 in the
> [changelog](https://github.com/cool-japan/oxilean/blob/master/CHANGELOG.md). For a file whose source
> you do not trust, let a second kernel check the same export as well.

## Purpose

`oxilean-verify` reads a lean4export `.ndjson` file and classifies each
declaration into exactly one of three buckets:

| Verdict | Meaning | CLI exit code |
|---|---|---|
| `verified` | Lean's proof is accepted by the oxilean-kernel | 0 (all verified) |
| `unsupported` | A named missing feature or limit; no verdict on the proof, and the declaration is not added to the environment | 0 (with count) |
| `rejected` | The checker decided the proof is **wrong** — alarm | 1 |

`rejected` is the alarm: it means "we checked it and it is not a proof."
A non-zero exit on any `rejected` verdict makes the checker CI-friendly.

`unsupported` always carries a named reason (e.g.,
`"resource limit exceeded: term depth"`) so that the gap can be tracked and
closed. (Since 0.2.0 every inductive block goes through the kernel's
port of Lean's `add_inductive`, nested inductives with parameters included, so
`"nested inductives"` is no longer reported.)

`--sharing eqv|equal` says how the file shares its terms, which decides how
strictly a record of a constant the kernel makes itself (a recursor, a
constructor, a quotient primitive) is held against the kernel's constant:
`eqv` (the default) up to binder names and infos, `equal` by `Expr.equal`. A
file written by LeanExport (Lean's bundled `bin/leanexport`, or lean4export)
shares terms by `Expr.eqv`, and Lean's own replay compares these records at
that strength, so `eqv` is Lean's strength; either way the kernel installs its
own constants, never the record's. `equal` is stricter than Lean's replay: it is
for a library dump written by this workspace's dump tool, which shares by
`Expr.equal`; a LeanExport file held at `equal` can lose declarations to a
binder name. (`oxilean-export`'s `Replayer` keeps `Sharing::Equal` as its own
default: the library and its caches read only library dumps.)

## Result: the Lean proof of the Riemann Hypothesis (0.1.6)

*(Note, 0.1.8: the figures are those of the run of 2026-11-27 with 0.1.6, which has
faults that 0.1.8 repairs. The same export, checked again with 0.1.8 on 2026-12-31,
gives the same answer.)*

On the export of the compact edition of the Lean proof of RH and of GRH for
Dirichlet L-functions (github.com/lsernau/grh-lean, commit `72fead10`, Lean
v4.35.0): **204,583 verified · 0 unsupported · 0 rejected**, and `--compare`
reported that the five theorems prove exactly the challenge's statements from
`propext`, `Classical.choice` and `Quot.sound` only
(`compare verdict: ESTABLISHED`). Environment, timings and reproduction steps:
[riemann_verified.en.md](https://github.com/cool-japan/oxilean/blob/master/riemann_verified.en.md).

Literals and arithmetic are not taken on trust: `5 : Nat` needs the file's `Nat` to be the natural numbers, and the
operations the kernel computes on literals (`Nat.add`, `Nat.mul`, `Nat.gcd`, …) are computed only where it has proved,
against the definition in the file, that the constant is that operation. One that is not shows up as
`not computed` before the summary and under `unrecognised_operations` in the JSON report; it is reduced by its own
definition. An export of Lean's library has none.

## TCB story

The dependency closure is the TCB for the verification product:

| crate | role |
|---|---|
| `oxilean-kernel` | zero-external-dep proof-checking TCB |
| `oxilean-export` | lean4export NDJSON reader |

No clap, serde, tokio, or any other external crate appears in the release
build. Argument parsing and JSON output are hand-rolled in this crate.
`#![forbid(unsafe_code)]`.

## Usage

```bash
# verify a lean4export file, print streaming verdicts, exit 1 on any rejected
oxilean-verify path/to/Mathlib.Something.ndjson

# run on a large corpus with adjusted memory/time limits
# (`corpus` also arms a 30 s per-declaration wall-clock deadline; a declaration
# over it is `unsupported`, never `verified` or `rejected`, whatever the kernel
# answered)
oxilean-verify --limits corpus path/to/Init.ndjson

# machine-readable JSON report to a file (`--json -` writes it to stdout;
# add --json-full for a per-declaration list and the names of the declarations
# verified although the reducer stopped at one of its own caps)
oxilean-verify --json report.json path/to/export.ndjson

# check, like `lake comparator`, that the export proves the statements of a
# challenge export from permitted axioms only (exit 3 when it does not)
oxilean-verify --limits corpus --compare challenge.ndjson solution.ndjson

# raise the per-declaration budget, deadline and stack for very heavy proofs
oxilean-verify --limits corpus --decl-fuel 2^30 --decl-timeout 1800 \
  --stack-size 16384 --compare challenge.ndjson solution.ndjson

# refuse (exit 2) a file not written by the pinned exporter of the pinned Lean
oxilean-verify --require-pinned-header path/to/Init.ndjson

# a file written by LeanExport shares terms by Expr.eqv: the default, stated
oxilean-verify --limits corpus --sharing eqv path/to/Mathlib.slice.ndjson

# a library dump of this workspace's dump tool shares terms by Expr.equal
oxilean-verify --limits corpus --sharing equal path/to/library-dump/Init.ndjson
```

## Pins

The reader is pinned to the exporter bundled with Lean v4.37.0-rc1
(`bin/leanexport`, githash `0b77e12952ad39077d80d8bd6b66d601f225c321`,
header `lean4export 3.1.0`, NDJSON format 3.1.0); `--version` prints them and
every JSON report records them (`pins.lean4export_commit` is that githash).
Files from other Lean versions are checked the same way unless
`--require-pinned-header` is given. Re-measured on the pin (2026-12-06,
`--limits corpus`): the full safe `Init` export (every safe constant, with
`mdata`) **67,292 verified · 0 unsupported · 0 rejected** in 1 m 42 s; the
Mathlib slice (the 13,005 non-internal declarations of Mathlib's `Order`,
`Data`, `Logic`, `Algebra`, `GroupTheory` and `Control` modules imported by
`Mathlib.GroupTheory.Congruence.Defs`, with dependencies: 28,524 records)
**27,744 · 780 · 0** in 45 s — the 780 are four nested inductives with
parameters (`Lean.PersistentHashMap.Node`, `Lean.PersistentArrayNode`,
`Lean.ConstTrie`, `Lean.PrefixTreeNode`) and their dependents. Since 0.2.0
the slice verifies in full at the default strength (`--sharing eqv`):
**28,524 · 0 · 0** (measured again on 2026-12-15); held at
`--sharing equal` it gives 2,648 · 0 · 25,876 (exit 1): 125 records refused
for a binder name or info (124 recursor records, in a rule or the type, and
the `Quot` record), and 25,751 declarations that depend on them. The `Init`
export above is a library dump of this workspace's dump tool; since 0.2.0 it
is checked at `--sharing equal`.

## Library API

```rust
use std::fs::File;
use std::io::BufReader;

use oxilean_verify::cli::LimitsPreset;
use oxilean_verify::{verify_stream, Verdict, VerifyOptions, VERSION};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let reader = BufReader::new(File::open("export.ndjson")?);
    let options = VerifyOptions {
        // The CLI's default per-declaration budget.
        per_decl_fuel: LimitsPreset::Default.decl_fuel(),
        ..VerifyOptions::default()
    };
    let report = verify_stream(reader, VERSION, options, |event| match &event.verdict {
        Verdict::Verified { .. } => {}
        Verdict::Unsupported { feature } => println!("{}: unsupported ({feature})", event.name),
        Verdict::Rejected { reason } => println!("{}: REJECTED: {reason}", event.name),
    })?;
    let s = &report.summary;
    println!(
        "{} verified · {} unsupported · {} rejected",
        s.verified, s.unsupported, s.rejected
    );
    Ok(())
}
```

`verify_stream` (and `verify_stream_inspect`) hold the records of the
constants the kernel makes itself at `Sharing::Eqv`, the strength of a
LeanExport file; `oxilean_verify::engine::verify_stream_inspect_with` takes the
strength (`Sharing::Equal` for a library dump of this workspace's dump tool).

A per-declaration rejection is not an `Err`. It arrives as a
`Verdict::Rejected` event and is counted in `report.summary`. `Err` means the
file itself could not be read: it is broken, uses an unsupported format, or
hit an I/O error.

The same engine (`verify_stream_inspect_with`, under `verify_stream`) is used
by the CLI and by `oxilean-verify-wasm` — the browser demo and the native
binary drive identical code paths, both at `Sharing::Eqv` unless `--sharing
equal` is given to the CLI.

## Cargo features

| Feature | Default | Effect |
|---|---|---|
| `term-depth` | off | Forwards to `oxilean-kernel/term-depth` and `oxilean-export/term-depth`: the kernel tracks term depth so a limit on it can be enforced (a term over it is `unsupported`, never `rejected`). Used by `oxilean-verify-wasm` on `wasm32`. |

The per-declaration budget keeps its values (2^24 default, 2^26 `corpus`) but,
since 0.1.4, its unit is one subterm a term builder reaches (shared or
rebuilt), not a cloned tree node.

## Crate details

```toml
[dependencies]
oxilean-verify = "0.2.0"
```

- Size: 3,686 SLOC in 9 source files under `src/` (tokei, 2026-12-31); 100 tests (5 more, ignored, form the replay gate: `tests/replay_gate.rs`, the replay and its four planted mutations)
- License: Apache-2.0
- Edition: 2021
- Rust version: 1.89+

See `docs/VERIFY.md` for the full three-bucket schema, exit codes, JSON report
format, and unsupported-feature list.

Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.
