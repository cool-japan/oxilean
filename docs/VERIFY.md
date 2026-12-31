# `oxilean-verify` — an independent Lean 4 proof checker

`oxilean-verify` reads [`lean4export`](https://github.com/leanprover/lean4export)
NDJSON files and checks every declaration in them with the `oxilean-kernel` type
checker. It is a separate kernel in Rust; its construction of inductive types and
of the quotient is ported from Lean's C++ kernel
([`crates/oxilean-kernel/NOTICE`](../crates/oxilean-kernel/NOTICE)).

Its entire value is that its trusted computing base is small and auditable. The
dependency closure a reviewer must read is exactly two crates:

* [`oxilean-kernel`](../crates/oxilean-kernel) — the CiC type checker (the TCB;
  zero external runtime dependencies, `#![forbid(unsafe_code)]`).
* [`oxilean-export`](../crates/oxilean-export) — the lean4export NDJSON reader
  (depends only on the kernel; also zero external deps, also `forbid(unsafe)`).

`oxilean-verify` itself adds **no** further external dependencies: argument
parsing, JSON output, and even the input SHA-256 fingerprint are hand-rolled in
this crate, and the crate is `#![forbid(unsafe_code)]`. There is no `clap` and no
`serde`.

---

## Results

* **The Lean proof of the Riemann Hypothesis and of GRH for Dirichlet
  L-functions, compact edition** (lsernau/grh-lean `72fead10`, Lean v4.35.0):
  204,583 verified · 0 unsupported · 0 rejected, `--compare` ESTABLISHED
  (run of 2026-11-27 with 0.1.6, which has soundness faults that 0.1.8 repairs;
  the same answer with 0.1.8 on 2026-12-31).
  Environment, timings, reproduction: [`riemann_verified.en.md`](../riemann_verified.en.md)
  (日本語: [`riemann_verified.md`](../riemann_verified.md)).
* **Lean core `Init`** and a **Mathlib slice**: see the
  [README](../README.md#result-on-lean-core-init--re-measured-2026-11-11).

---

## What a verdict is worth

`verified` says that this kernel accepted the declaration. It is worth as much
as the kernel, and the kernel has had faults: versions up to 0.1.7 report wrong
declarations as `verified`, closed proofs of false statements without an axiom
among them (*Security* under 0.1.8 in the [CHANGELOG](../CHANGELOG.md)). 0.1.8
repairs the faults known at its release. That does not show that none is left.

* **A file whose source you do not trust:** use the current version, and do not
  rest on this checker alone. Let a second kernel check the same export: Lean's
  own (`leanchecker`) or another independent one. No option, `--limits default`
  and `--compare` included, turns this checker into a guarantee.
* **A verdict that others can reproduce:** state the file's SHA-256, the version
  and the options. The per-declaration budget counts work and gives the same
  result on another machine. A wall-clock deadline does not: leave it off with
  `--limits default` or `--decl-timeout none`.

---

## The three buckets, always

Every declaration lands in **exactly one** of three buckets. They are wired
separately everywhere — CLI, JSON report, and library API — and are never summed
into a single figure. This is how every serious checker in this field reports,
and it is what makes the numbers usable by someone else.

| Bucket          | Meaning                                                               |
|-----------------|-----------------------------------------------------------------------|
| **verified**    | We checked it, and this kernel accepts it.                            |
| **unsupported** | We do not implement a feature it needs. We say which one, by name.    |
| **rejected**    | We checked it and we say it is **not** a proof.                        |

### `rejected` is an alarm

> If `rejected` is ever non-zero, either we have a kernel bug or we have found
> something in Lean, and we need to know *instantly* which conversation we are
> in. If `unsupported` and `rejected` are ever summed into one figure, that alarm
> is silently disabled.

So the buckets are wired separately from day one, and **the CLI exits non-zero on
any rejection** (see exit codes below). A rejection is never merged with an
unsupported feature, and — crucially — a *broken input file* is never reported as
a rejection either: "this file is broken" and "this proof is wrong" are different
conversations and travel on different channels.

The `unsupported` list is published, with reasons, in the JSON report's
`unsupported_features` array. Every checker has one; publishing it is what invites
the community to close it *with* you.

---

## Exit codes (product-critical)

| Code | Meaning                                                                        |
|------|-------------------------------------------------------------------------------|
| `0`  | The run completed and **zero** declarations were rejected.                    |
| `1`  | The run completed and **at least one** declaration was **rejected** (alarm).  |
| `2`  | A usage error, an I/O error, or **malformed export input**.                   |
| `3`  | With `--compare`: nothing was rejected, but the comparison did **not** establish the challenge statements (see [Comparing with a challenge](#comparing-with-a-challenge---compare)). |

Exit `2` covers a *broken file* — invalid JSON, a spec violation, a bad index
reference, a materialization-budget blowout, a missing file, a bad flag, or (with
`--require-pinned-header`) a header that is not the pinned one. **A
malformed export file is not a rejection.** It is reported on stderr with a
message that says the file is broken, and it never trips the exit-`1` alarm.

Under `--fail-fast`, the run stops at the first rejected declaration and exits
`1`.

---

## Command-line usage

```
oxilean-verify [OPTIONS] <FILE.ndjson>...
```

| Option            | Effect                                                                        |
|-------------------|-------------------------------------------------------------------------------|
| `--json <PATH>`   | Write a machine-readable JSON report to `PATH` (`-` writes it to stdout).      |
| `--json-full`     | Include a full per-declaration `decls` array in the JSON report.              |
| `--quiet`, `-q`   | Suppress the per-declaration stream; print only the summary line.            |
| `--no-color`      | Disable ANSI colour. The `NO_COLOR` environment variable does the same.      |
| `--limits <P>`    | Materialization budget preset: `default` (small) or `corpus` (large, for whole-corpus exports such as Lean core / Mathlib). The preset also sets the **per-declaration resource budget** and, for `corpus`, a wall-clock deadline (see below). It bounds the resources a file can take; it does not make a verdict more certain. |
| `--stack-size <MiB>` | Stack size of the verification thread, in MiB (default **512**).           |
| `--fail-fast`     | Stop at the first rejected declaration.                                      |
| `--require-pinned-header` | Refuse (exit 2) a file whose header was not written by the pinned exporter of the pinned Lean (`bin/leanexport` of Lean v4.37.0-rc1, `oxilean_export::check_header`), naming each differing field; checked before any declaration. |
| `--sharing <S>`   | How the input shares its terms, which decides how strictly a record of a constant the kernel makes itself (a recursor, a constructor, a quotient primitive) is held against the kernel's own constant: `eqv` (**default**; a file written by LeanExport, which shares terms by `Expr.eqv`) compares up to binder names and infos, the strength of Lean's own replay; `equal` (a library dump written by this workspace's dump tool, which shares by `Expr.equal`) compares with `Expr.equal`, binder names and infos included, which is stricter than Lean's replay. Either way the kernel installs its own constants, never the record's. |
| `--decl-fuel <N>` | Per-declaration resource budget in units of kernel work (`N` or `2^K`), overriding the preset's (2^24 / 2^26). |
| `--decl-timeout <S>` | Per-declaration wall-clock deadline in seconds, or `none`, overriding the preset's (none / 30 s). |
| `--compare <CHALLENGE>` | Also check that the single input proves the statements of a challenge export, from permitted axioms only (see below). |
| `--theorems <A,B,…>` | With `--compare`: the target theorems (default: the challenge's theorems whose proof mentions `sorryAx`). |
| `--axioms <A,B,…>` | With `--compare`: the permitted axioms (default: `propext,Classical.choice,Quot.sound`). A name permits only the axiom the challenge declares under it, or one of these three as Lean states it. |
| `--version`, `-V` | Print the version, the pinned exporter (`lean4export 3.1.0`, bundled with Lean) and its commit / Lean toolchain / NDJSON format. |
| `--help`, `-h`    | Print help.                                                                   |

When `--json -` is used, stdout carries **only** the JSON report; the
human-readable stream and summary are routed to stderr so machine output stays
pure.

### Deep reduction chains: the verification thread

Verification always runs on a dedicated thread created with
`std::thread::Builder::stack_size` (default 512 MiB, `--stack-size` to change).
Deep Lean-core reduction chains legitimately recurse far beyond the 8 MiB OS
default; reserving a large stack up front (the memory is *reserved*, not
committed — untouched pages cost nothing) means no `ulimit -s` incantation is
ever needed.

### One declaration can never OOM the process

Each `--limits` preset carries a deterministic **per-declaration resource
budget**, measured in units of kernel work: 2^24 for `default`, 2^26 for
`corpus`. A unit is one subterm that one of the kernel's term builders —
substitution, lifting, abstraction, universe instantiation, a clone — reaches,
whether it rebuilds the subterm or shares it; every node the kernel allocates
is charged one. On a 2023 laptop core a unit is a few tens of nanoseconds, so
the two budgets are about half a second and two seconds of work, and they bound
the nodes one declaration can have live at 16.8 and 67 million (80 bytes each).
The heaviest declaration of Lean core `Init` takes 6.7 million units.

A declaration that exhausts its budget is reported as **unsupported** with the
named feature `resource limit exceeded: per-declaration clone-fuel budget` —
never as verified and never as rejected. Once the budget runs out the kernel's
answers are cut answers (reduction goes stuck, definitional equality decides
only syntactic equality), so nothing is concluded from them: every check ends by
asking whether the budget is spent, and a declaration for which it is is not
added to the environment. The cutoff is deterministic:
the same declaration with the same budget always lands in the same bucket. (The
feature string keeps the name the unit had through 0.1.3, when it counted cloned
nodes of terms held as trees.)

The `corpus` preset also arms a wall-clock deadline of 30 seconds per
declaration, for work that charges nothing (a universe-level comparison can
take exponential time without building a term). A declaration still running
then is reported under the same named feature, on the same terms: the clock is
read once more when the check ends, and a declaration whose time is over is
unsupported whatever the check answered, a refusal included. (In 0.1.5 to 0.1.7
this was not so: a check that ran past its wall-clock limit, `--decl-timeout` or
the 30 seconds of this preset, could accept a proof it should have refused; by
runs with either, 0.1.7 reported a file with a proof of `False` verified. See
the CHANGELOG under 0.1.8. Leaving the deadline off closes that fault only; the
others listed there need no deadline, so no option makes those versions fit for
a file you do not trust.) Unlike the budget this limit depends on the machine, and
so two runs of a file may differ in what is `unsupported`; no declaration of
Lean core `Init` or of the Mathlib slice the README reports comes within a
factor of a hundred of it.

The reducer has two limits of its own: a cap on the *nesting depth* of
reduction (a stack guard) and a cap on the *length* of one head-reduction chain
(10,000 steps). The second is what lets definitional equality give up on a
reduction that is going nowhere and try another route. A reduction cut short by
either cap is not a normal form, so a failure that follows it is not a verdict
on the proof. A declaration can be accepted although a cap fired: what a cut
reduction returns is still equal to the term it began with. `--json-full` names
those (`accepted_at_limit`). Where a cut reduction would decide the shape of a
recursor — whether a constructor's field is recursive — the block is not
accepted, and is unsupported.

The kernel does not compute `Nat.pow` or `Nat.shiftLeft` with a result of more
than 2^24 bits (Lean's goes up to 128 MiB, and refuses the declaration beyond).
The operation stays stuck, and a declaration of any kind that fails after it is
**unsupported**, not rejected: under `resource limit exceeded: reduction depth or
step limit` or, where unfolding the operation spends it first, under the budget.
One that is accepted all the same is not named under
`accepted_at_limit`.

When the chain cap fired and an axiom, definition, theorem or opaque constant
then failed, the checker repeats the check under a fresh budget with that cap
lifted. The budget bounds the chain
instead — every head-reduction step charges it — so a long chain of cheap steps
(a `decide` proof iterating `Nat.rec` tens of thousands of times) runs to its
normal form, and the declaration is verified, rejected, or reported as over
budget on its merits. A declaration that fails after the nesting-depth guard
fired is reported as **unsupported** with the named feature
`resource limit exceeded: reduction depth or step limit` — again never as
rejected, and deterministically. The chain cap leads to that verdict too where
the check is not repeated: for an inductive block and a `quot` record, and for a
library user who arms no budget at all (with no budget nothing else would stop a
runaway chain).

An operation on literal numbers is computed only where the kernel has proved, against the file's own definition, that the
constant is that operation; any other declaration under such a name is reduced by its definition and named in a line
`not computed` before the summary.

### A small stack: two limits the command-line tool does not set

The kernel is recursive. A reduction nested inside another — the major premise
of a recursor, the structure of a projection, an argument of a literal
operation — holds a frame of the native stack until it is done, and so does
every level of a term while the term is walked: to substitute into it, to infer
its type, to compare it with another, to release it. `oxilean-verify` runs on
the thread described above and limits neither; how deep it goes is a matter of
the stack it was given.

A caller that cannot give the kernel such a stack — a WebAssembly module runs
on its host's, about a megabyte in a browser, which it can neither enlarge nor
measure — sets two limits on its thread before it reads a file. Both are off by
default.

| Limit | Set with | What is over it | Reported as `unsupported` with |
|---|---|---|---|
| nesting of reductions | `oxilean_kernel::fuel::set_reduction_nesting_limit` | a reduction that would nest deeper is not started; its term comes back unreduced | `resource limit exceeded: reduction depth or step limit` |
| depth of terms | `oxilean_kernel::fuel::set_term_depth_limit` | a declaration with a deeper term is not read into memory; a term that grows deeper while a declaration is checked spends that declaration's budget | `resource limit exceeded: term depth` |

Neither is ever a verdict. A term returned unreduced is equal to its normal form
but is not one, so an answer read off it is a cut answer: the kernel may refuse
on it or leave a rule unapplied, and a question whose "no" would grant something
(is this field recursive? is this type a proposition?) does not answer "no" on
it. A term over the depth limit spends the budget, and nothing is accepted on a
spent budget. A failure that follows a limit is reported as that limit, never as
`rejected`. Both are deterministic — they
depend on the terms, not on how much stack happened to be free. The two
fixtures `NestedReduction` and `DeepTerm` each carry a false theorem that Lean's
kernel rejects; the tests replay them under every limit from zero up and
require that it is never verified and that no sound declaration is ever
rejected.

The depth limit has two halves. The reader knows the depth of every expression
of a file from its tables and refuses a declaration with one too deep, in any
build. A term that is BUILT too deep — an argument a recursion adds to at every
step is hundreds of levels deep after hundreds of steps — is only noticed by a
kernel that tracks the depth of its terms: the `term-depth` feature of
`oxilean-kernel` (forwarded by `oxilean-export` and `oxilean-verify`). It costs
four bytes per shared subterm, which is why it is not on by default.

The WebAssembly build (`oxilean-verify-wasm`) has the feature on and sets both
limits: 256 nested reductions, terms 512 deep. Measured under node 26 (V8, 984 KB
of stack by default, as in Chrome), a level of nested reduction takes 0.80 KB of
the engine's stack and a level of a term being compared 0.86 KB; the deepest
combinations the limits allow ran in 312 KB, and Lean core `Init` and the
Mathlib slice replay with half the engine's stack and half the module's own.
Under these limits `Init` of v4.32.0-rc1 and a Mathlib slice exported by Lean 4.37
(28,524 declarations) get, declaration for declaration, the verdicts of the native
tool (`Init` keeps its verdicts down to a limit of 64 nested reductions, and needs
terms between 256 and 512 deep). Of `Init` of
v4.37.0-rc1 two of 67,292 declarations are unsupported under them, a theorem with
a term more than 512 deep and its one dependent. What the limits cost is
evaluation by structural
recursion more than about 250 steps deep, and terms more than 512 levels deep —
a list literal of more than about 500 elements: `unsupported` in a browser,
checked by the command-line tool.

### Comparing with a challenge (`--compare`)

Checking every declaration of an export says that every declaration of the
export is well typed. It does not say *which* statements were proved, nor
*from what*: a theorem named `riemannHypothesis` proves the Riemann
Hypothesis only if its type is the statement one meant and every definition
that statement mentions is the one one meant, and a proof that uses an axiom
beyond Lean's three standard ones (`sorryAx`, say) proves nothing. Lean's
`lake comparator` answers both questions, and the `--compare` modes of
`con-leche` and `con-ron` answer the first. `--compare` answers both, over the
declarations the kernel checks in the same run:

* a **challenge** export is the export of a file that states the target
  theorems with `sorry`; apart from the targets and `sorryAx` it holds exactly
  what the statements depend on. One that leaves out a constant below a
  target's statement is refused (exit code 2): the input could give it any
  meaning;
* each **target** must be a *theorem* of the input, verified, with the
  challenge's type and universe parameters;
* every **other challenge declaration** must occur in the input under the same
  name and be structurally identical — kind, universe parameters, type, value,
  hints, inductive structure, binder names and annotations — compared exactly
  with `oxilean_kernel::terms_structurally_equal`, never by hash alone;
* the **dependency closure** of the targets in the input (through types,
  values, constructors, recursor rules and what a literal stands on) may
  contain only permitted axioms. A permitted axiom is a statement and not a
  name: the challenge declares it, identically, or it is `propext`,
  `Classical.choice` or `Quot.sound` with the statement, and the types below
  the statement, that Lean's library gives it. An axiom named with `--axioms`
  that is neither is reported as `statement not compared`. A challenge may
  state one of the three otherwise than Lean; then a line of the report, and
  the member `axioms_unlike_lean` of its JSON, say that the axiom is the
  challenge's own. The closure holds only verified declarations, no constant
  the input does not declare, and no `unsafe` or `partial` declaration.

The result is printed after the summary line and, with `--json`, written as a
`compare` member of the report. It ends with `compare verdict: ESTABLISHED` or
`NOT ESTABLISHED` (exit code 3 when nothing was rejected).

What this does not establish: that the statements say what a reader takes them
to say. That is a matter of reading the challenge's source.

### Example transcript

Mirroring the *Kernel in a Tab* demo (engineering brief §6):

```
$ oxilean-verify Mathlib.Analysis.SpecialFunctions.Log.Basic.ndjson

✓  Real.log_le_sub_one_of_pos                    1.2 ms
✓  Real.add_pow_le_pow_mul_pow_of_sq_le_sq       4.8 ms
✓  Real.exp_log                                  0.9 ms
⊘  Real.exp_approx        unsupported: Nat literal reduction
✓  Real.log_nonneg                               0.7 ms

1204 verified · 3 unsupported · 0 rejected
```

* `✓` (U+2713) — verified, with the per-declaration check time right-aligned.
* `⊘` (U+2298) — unsupported, with the **named** missing feature.
* `✗` (U+2717) — rejected, with the kernel's rejection reason.

The summary line separates the three counts with a middle dot (U+00B7) and never
merges them.

---

## JSON report schema

The JSON writer is hand-rolled and **deterministic**: the same run produces
byte-identical output (modulo the genuinely non-deterministic wall-time fields).
Field order is stable and is exactly as listed here. Durations are emitted as
integer milliseconds/microseconds — no floating point — so reports are exact and
platform-independent.

```json
{
  "tool": {
    "name": "oxilean-verify",
    "version": "0.2.0"
  },
  "pins": {
    "lean4export_commit": "0b77e12952ad39077d80d8bd6b66d601f225c321",
    "lean_toolchain": "v4.37.0-rc1",
    "reader_format_version": "3.1.0",
    "file_format_version": "3.1.0",
    "file_lean_version": "4.32.0-rc1",
    "file_lean_githash": "b4812ae53eea93439ad5dce5a5c26591c31cb697"
  },
  "input": {
    "path": "simple_add.ndjson",
    "sha256": "22744c60...0277d6be",
    "size_bytes": 36629,
    "format_version": "3.1.0"
  },
  "totals": {
    "verified": 23,
    "unsupported": 0,
    "rejected": 0,
    "wall_ms": 4
  },
  "unsupported_features": [],
  "rejected": [],
  "unrecognised_operations": [],
  "accepted_at_limit": { /* present only with --json-full */ },
  "decls": [ /* present only with --json-full */ ]
}
```

(The example reads a committed fixture written by the earlier pin, lean4export
`3de59f10` on Lean v4.32.0-rc1, so its `file_*` pins differ from the build
pins.)

### Field reference

| Path                              | Type          | Meaning |
|-----------------------------------|---------------|---------|
| `tool.name` / `tool.version`      | string        | This binary's name and `CARGO_PKG_VERSION`. |
| `pins.lean4export_commit`         | string        | The `lean4export` git commit the reader targets. |
| `pins.lean_toolchain`             | string        | The Lean toolchain the reader targets. |
| `pins.reader_format_version`      | string        | The NDJSON format version the reader targets. |
| `pins.file_format_version`        | string \| null| The `format` version read from *this file's* `meta` record. |
| `pins.file_lean_version`          | string \| null| The Lean version *this file* was produced with. |
| `pins.file_lean_githash`          | string \| null| The Lean git hash *this file* was produced with. |
| `input.path`                      | string        | The input path as given (a summary string for multiple files). |
| `input.sha256`                    | string \| null| Lowercase hex SHA-256 of the file bytes (single-file runs). |
| `input.size_bytes`                | integer \| null | File size in bytes (single-file runs). |
| `input.format_version`            | string \| null| Same as `pins.file_format_version`, surfaced next to the file. |
| `totals.verified` / `.unsupported` / `.rejected` | integer | The three-bucket counts, kept separate. |
| `totals.wall_ms`                  | integer       | Total wall time for the run, in whole milliseconds. |
| `unsupported_features[].feature`  | string        | The named missing capability. |
| `unsupported_features[].count`    | integer       | **Exact** number of declarations deferred for this feature. |
| `unsupported_features[].decls_capped` | boolean   | `true` if the `decls` sample was truncated. |
| `unsupported_features[].decls`    | string[]      | Up to 32 declaration names (a sample; `count` is always exact). |
| `rejected[].name` / `.reason`     | string        | Each rejected declaration and the kernel's reason. |
| `unrecognised_operations[]`       | array         | `{name, reason}` for each declaration that bears the name of an operation the kernel computes on literal numbers and was not shown to be that operation. It is reduced by its own definition; every verdict stands. Empty for an export of Lean's library. |
| `accepted_at_limit.count`         | integer       | Present only with `--json-full`: verified declarations during whose check the reducer stopped a reduction at one of its own caps (steps or nesting; not a literal result too large to compute). |
| `accepted_at_limit.decls[]`       | array         | `{name, limit}` for each of them; `limit` is the named feature. The budget and the deadline never occur here: no declaration is verified with one of them spent. |
| `decls[]`                         | array         | Present only with `--json-full`: `{name, kind, verdict, micros, detail}` per declaration. |

The `null` values in `pins`/`input` appear when the file could not be read to its
header (for example, when `--fail-fast` stops the run early); the build-time pins
are always present.

---

## Provenance pins

Every report records both classes of provenance (engineering brief §2, §7 —
*"record both in every report"*):

* **Build-time pins** — the tool version and the `lean4export` commit and Lean
  toolchain that *this checker's reader* is built against. Constant per binary.
* **Per-file pins** — the NDJSON `format` version and the exact Lean
  githash/version that *this particular input file* was produced with, read from
  its `meta` record.

Current pins (since 2026-12-06; until then lean4export `3de59f10` on Lean
v4.32.0-rc1):

* `lean4export` commit: `0b77e12952ad39077d80d8bd6b66d601f225c321` (the exporter
  ships with Lean since v4.37, `bin/leanexport`, so it is Lean's githash)
* Lean toolchain: `v4.37.0-rc1` (`leanprover/lean4:v4.37.0-rc1`)
* NDJSON format version: `3.1.0` (major version `3` required; `3.0.0` exports are
  also accepted — see the reader's discrepancy notes)

---

## The library cache (`oxilean-library`)

The elaborator's `Init` comes from a cache built by `oxilean-library` from a library dump of real
Lean (`tools/lean-library-dump`): every declaration is replayed through the same kernel and
checked before anything is written, and every file is pinned by SHA-256 (the index file's digest
is the pin). Two checks of that cache belong to this document:

* `library verify <cache> [--pin SHA256]` replays the cache again in the export's order and
  compares the result, constant by constant and exactly, with what the cache loads. It also
  recomputes the digest of every module's tables at the three `.olean` levels (private, exported,
  server) and compares it with the digests the index records: a table changed after the build is
  named, even when every declaration still verifies. A wrong pin is refused (exit 2).
* The loader (`Library::load`) takes a file header (`module` or not, each import's `public`,
  `meta` and `all` flags, in the language server or not) and loads what Lean's own header
  processing loads: the import closure and module levels of `importModulesCore`, each module's
  private or exported part, and a theorem realized in several modules resolved as
  `resolveImportedEntry` resolves it. Its gate compares that with real Lean on 19 headers, module
  by module and constant by constant by full structural hash. In the language server (the server
  level), a module's tables are the `.olean.server` part's (declaration ranges and docstrings,
  which the exported part does not have); its constants are the exported part's.

The figures, commands and pins are in `crates/oxilean-library/README.md`.

The replay gate of that dump is a test of this crate (`tests/replay_gate.rs`, ignored; run it with
`OXILEAN_LIBRARY_EXPORT` and `OXILEAN_LIBRARY_EXPECTED`, or logged through
`tools/elab-core-gates/gate/replay/run-gate.sh`): the full safe `Init` export must give exactly
the declaration events that `tools/elab-core-gates/gate/expected-replay.py` computed from the
export's records before any replay (67,292 verified, 0 unsupported, 0 rejected), and four planted
mutations must be rejected under the mutated declaration's name. The scripts that write the gates'
expectations and drive them are listed in `tools/elab-core-gates/README.md`.

---

## Library API

The verify engine is UI-free and reusable (the WASM front-end drives it the same
way the CLI does):

```rust
use oxilean_verify::{verify_stream, Verdict, VerifyOptions};
use std::io::BufReader;

let file = std::fs::File::open("simple_add.ndjson")?;
let report = verify_stream(
    BufReader::new(file),
    oxilean_verify::VERSION,
    VerifyOptions::default(),
    |event| {
        // event: { name, kind, verdict, index }
        match &event.verdict {
            Verdict::Verified { micros }       => { /* ✓ */ }
            Verdict::Unsupported { feature }   => { /* ⊘ */ }
            Verdict::Rejected { reason }       => { /* ✗ — the alarm */ }
        }
    },
)?;
// report.summary: { verified, unsupported, rejected, total, wall_micros }
// report.pins:    environment pins (build-time + per-file)
```

`verify_stream` (and `verify_stream_inspect`, which also hands the callback the
declaration) holds the records of the constants the kernel makes itself at
`Sharing::Eqv`, the strength of a file LeanExport writes; to state another
strength — `Sharing::Equal` for a library dump of this workspace's dump tool —
call `oxilean_verify::engine::verify_stream_inspect_with`. The browser verifier
states `Sharing::Eqv` through that form.

`verify_stream` returns `Err(VerifyError)` **only** when the file cannot be read
to completion (malformed input, a reader-unsupported construct, or I/O). A
per-declaration rejection is *not* an error — it is a `Verdict::Rejected` event
reflected in the returned `Summary`.

---

*Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.*
