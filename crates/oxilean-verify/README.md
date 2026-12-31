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
| `unsupported` | A named missing feature; the checker conservatively skips | 0 (with count) |
| `rejected` | The checker decided the proof is **wrong** — alarm | 1 |

`rejected` is the alarm: it means "we checked it and it is not a proof."
A non-zero exit on any `rejected` verdict makes the checker CI-friendly.

`unsupported` always carries a named reason (e.g.,
`"resource limit exceeded: term depth"`) so that the gap can be tracked and
closed. (Nested inductives are supported since 0.1.4 when the family has no
parameters; a nested inductive with parameters, or one nested through a mutual
container, is still the named gap `"nested inductives"`; and three shapes
without parameters that Lean's kernel accepts are `rejected`, false alarms
tracked as C25, C28 and C29 in the workspace's `TODO_VERIFY.md`.)

## Result: the Lean proof of the Riemann Hypothesis (0.1.6)

*(Note, 0.1.8: the figures are those of the run of 2026-11-27 with 0.1.6. What it
proves is being re-confirmed with the repaired kernel.)*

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
# over it is not accepted: it is `unsupported`)
oxilean-verify --limits corpus path/to/Init.ndjson

# machine-readable JSON report to a file (`--json -` writes it to stdout;
# add --json-full for a per-declaration list)
oxilean-verify --json report.json path/to/export.ndjson

# check, like `lake comparator`, that the export proves the statements of a
# challenge export from permitted axioms only (exit 3 when it does not)
oxilean-verify --limits corpus --compare challenge.ndjson solution.ndjson

# raise the per-declaration budget, deadline and stack for very heavy proofs
oxilean-verify --limits corpus --decl-fuel 2^30 --decl-timeout 1800 \
  --stack-size 16384 --compare challenge.ndjson solution.ndjson

# refuse (exit 2) a file not written by the pinned exporter of the pinned Lean
oxilean-verify --require-pinned-header path/to/Init.ndjson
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
`Lean.ConstTrie`, `Lean.PrefixTreeNode`) and their dependents.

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

A per-declaration rejection is not an `Err`. It arrives as a
`Verdict::Rejected` event and is counted in `report.summary`. `Err` means the
file itself could not be read: it is broken, uses an unsupported format, or
hit an I/O error.

The same `verify_stream` function is used by the CLI and by
`oxilean-verify-wasm` — the browser demo and the native binary drive identical
code paths.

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
oxilean-verify = "0.1.8"
```

- Size: 3,302 SLOC in 9 source files under `src/`; 71 tests (5 more, ignored, form the replay gate: `tests/replay_gate.rs`, the replay and its four planted mutations)
- License: Apache-2.0
- Edition: 2021
- Rust version: 1.89+

See `docs/VERIFY.md` for the full three-bucket schema, exit codes, JSON report
format, and unsupported-feature list.

Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.
