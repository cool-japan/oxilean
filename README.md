# OxiLean

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.89%2B-orange.svg)](https://www.rust-lang.org/)
[![Docs.rs](https://docs.rs/oxilean-kernel/badge.svg)](https://docs.rs/oxilean-kernel)
[![Crates.io](https://img.shields.io/crates/v/oxilean-kernel.svg)](https://crates.io/crates/oxilean-kernel)
[![npm](https://img.shields.io/npm/v/@cooljapan/oxilean)](https://www.npmjs.com/package/@cooljapan/oxilean)

**The Pure Rust Formal Verification Engine Built for Independent Proof Auditing, High-Assurance AI Safety, and Zero-Install Execution.**

> *Verify the proof, not the author.*

OxiLean is an independent, zero-C++ Lean 4 proof checker and verification stack engineered in **Pure Rust**. It checks again what a Lean toolchain has exported: for an **independent audit** of a proof, as a step in **CI**, on an **offline or air-gapped** machine, or in a **browser tab** without an install. Its Trusted Computing Base (TCB) is two crates without external dependencies, and the command line bounds the work on each declaration by a fuel budget.

OxiLean is an auditing and verification tool. Harnesses for training models or raising their capabilities are out of its scope.

All OxiLean crates are 100% Apache-2.0 and depend on no downstream tool under another licence (BUSL-1.1).

> **Security: update to 0.1.8.** Versions up to 0.1.7 can report a wrong declaration as `verified`. 0.1.8 repairs the faults known at its release; they are listed under *Security* in the [changelog](CHANGELOG.md). Check again what an older version verified if you do not trust the source of the file.

[WASM Demo (Kernel in a Tab)](#kernel-in-a-tab-wasm-225-kb-gzip) · [npm: @cooljapan/oxilean](https://www.npmjs.com/package/@cooljapan/oxilean) · [Read the Manifesto](MANIFEST.md) · [Verification Benchmarks](#oxilean-verify--independent-lean-4-proof-checker) · [Sponsor on GitHub](https://github.com/sponsors/cool-japan)

---

### Measured Results — Zero C++, Zero External TCB Dependencies

| Metric | Result | What Was Checked |
| :--- | :--- | :--- |
| **Lean proof of RH / GRH, compact edition** ([lsernau/grh-lean](https://github.com/lsernau/grh-lean) `72fead10`) | **204,583 verified** (`0 unsupported`, `0 rejected`) | Confirmed with 0.1.8 on 2026-12-31, first run with 0.1.6 on 2026-11-27, each over every declaration of the export — the proof and the Mathlib and Lean core beneath it. `--compare` reported that the five theorems prove exactly the challenge statements, from `propext`, `Classical.choice` and `Quot.sound` only. 0.1.6 has soundness faults that 0.1.8 repairs; the repaired kernel gives the same answer |
| **Lean 4 Core Library (`Init`)** | **57,277 / 57,277 (100%)** | Every declaration of Lean 4's foundational library verified in about 54 s of CPU time (user time) on one thread (Apple M3; Lean v4.32.0-rc1 export, 0.1.8, 2026-12-31) |
| **Mutation Testing vs Lean's Kernel** | **63,409 pairs / no verdict contradicted** | Each theorem's proof checked against another theorem's statement, by OxiLean and by Lean's own kernel (Lean 4.37.0-rc1's `Init` and a Mathlib slice, 2026-12-31; 3,046 pairs stand in both): the same 468 accepted; 62,915 rejected, of which Lean rejects 62,900 and gave no answer on 15; 26 declined as `unsupported`, of which Lean rejects 17 and gave no answer on 9. This is the result of one experiment with real proofs under exchanged statements. It is not a property of the checker, and it did not find the faults repaired in 0.1.8: 0.1.7 gives the same verdicts on these pairs, so the run does not tell the repaired version from the faulty one |
| **TCB Footprint** | **0 external runtime crates** | Pure Rust (`oxilean-kernel` + `oxilean-export`), `#![forbid(unsafe_code)]` — zero FFI, zero C/C++ |
| **Deployment Target** | **Native CLI · Rust Crate · WebAssembly** | Runs in a terminal, as a CI step, inside a Rust program, or in a browser tab |

The RH / GRH check was run with a seventh, independent kernel, beside the six that Andrew Sutherland reports accepting the same export (Lean's default and paranoid kernels, nanoda, lean4lean, con-leche and con-ron; exports and logs at [math.mit.edu/~drew/shortgrh](https://math.mit.edu/~drew/shortgrh/)). Verification report — environment, timings, reproduction: [riemann_verified.en.md](riemann_verified.en.md) · 日本語: [riemann_verified.md](riemann_verified.md)

---

### Why a Second Checker Beside Lean's Toolchain?

Proof assistants are built for writing proofs. OxiLean's checker is built for **auditing finished ones**, separately from the toolchain that produced them:

* **Built for Audits and CI:** Use it as a Rust library (`oxilean_verify::verify_stream`) or as a subprocess (`--json` report, exit codes), without a C++ runtime or a gigabyte toolchain cache — start-up takes about 5 ms, where Lean's `leanchecker` takes about 200 ms (Apple M3, 0.1.4 tree, 2026-11-11). Its input is the kernel-level export a Lean toolchain writes (lean4export NDJSON): elaboration and export still happen in Lean, wherever that runs, and the check needs no Lean binary.
* **Offline and Air-Gapped:** `oxilean-verify` reads local files and opens no network connection. Carry the binary and the export to the machine; nothing else is needed there.
* **Bounded and Reproducible:** The command line bounds the work on every declaration by a deterministic **fuel budget** (in the library: `VerifyOptions::per_decl_fuel`), so the same file, version and budget give the same verdicts on another machine. `--decl-timeout` (30 s in the `corpus` preset) adds a wall-clock deadline, which depends on the machine: for reproducible verdicts leave it off (`--limits default`, or `--decl-timeout none`). A declaration that exhausts either is not accepted: the report lists it by name, as a rule under `unsupported`, and the run moves on to the next one.
* **Three Buckets, Counted Apart:** Every check resolves to `verified`, `unsupported` (as does whatever depends on the declaration), or `rejected`. A feature that is not implemented is `unsupported`, by name. What a `verified` is worth depends on the kernel behind it: see [Three-bucket semantics](#three-bucket-semantics-never-a-guess).
* **Zero-Install Browser Verification:** Compile the exact same Pure Rust kernel to WASM (~225 KB gzipped) and verify exported proofs client-side, with 0 bytes uploaded; under node it replayed all of Lean core `Init` (v4.32.0-rc1) in 54 s with the native binary's verdicts (0.1.4 tree, 2026-11-11; [details](#kernel-in-a-tab-wasm-225-kb-gzip)).

---

### Human or AI? The Kernel Doesn't Care.

Unlike legacy ecosystems that reject AI-assisted engineering, **OxiLean is Verification-Gated Open Source**. Patches, benchmarks, and formalizations authored with LLMs or autonomous agents are explicitly welcome.

We enforce a strict boundary:
* **Peripheral layers** (tooling, integrations, the surface parser and elaborator) can change quickly: no verdict of `oxilean-verify` rests on them.
* **The TCB (`oxilean-kernel` / `oxilean-export`)** is protected by the same gates for human and machine contributors alike — the kernel test suite with its negative fixtures (wrong proofs that Lean's kernel rejects and that must stay rejected), zero clippy warnings, and the zero-dependency, `forbid(unsafe_code)` and allow-list gates (`scripts/gate-*.sh`), all run before each release — and is measured beyond them: cargo-fuzz targets on the export reader and replay, a differential run against lean4lean (0 disagreements), and the 63,409-mutant run against Lean's own kernel. None of these found the faults repaired in 0.1.8: they are evidence, not a proof that the kernel is sound.

## Overview

OxiLean is also a **memory-safe, high-performance Interactive Theorem Prover (ITP)** written entirely in Rust with zero C/Fortran dependencies. Inspired by Lean 4, it brings formal verification to the Rust ecosystem with:

- **Zero-dependency kernel** -- Trusted Computing Base with zero external crate dependencies
- **1.63M+ lines of Rust** in the repository (7,007 source files; 1.60M in the 21 crates of the table below)
- **36,378 tests passing** -- comprehensive test suite with zero warnings (171 ignored)
- **WASM support** -- Runs in the browser with no server required; on npm as [`@cooljapan/oxilean`](https://www.npmjs.com/package/@cooljapan/oxilean) ([usage](#wasm--npm))
- **Tactics** -- `oxilean check`, `oxilean lsp` and `oxilean-tui` run `intro`, `apply`, `exact`, `cases`, `induction`, `rw` and the other tactics listed in [What OxiLean elaborates today](#what-oxilean-elaborates-today); every other tactic is the named outcome `unsupported tactic: X`. Tactics build no proof terms yet: a tactic proof that runs to the end is admitted (as Lean admits `sorry`), and `oxilean check`, the build and `oxilake check` fail on it with "unverified proof", while the user's own `sorry` only warns, as in Lean
- **Terminal infoview** -- [`oxilean-tui`](crates/oxilean-tui/README.md) shows the proof under the cursor (every tactic step with its goals before and after, the step that failed and why) beside any editor, standalone or following `oxilean lsp`; its protocol crate is [`oxilean-infoview`](crates/oxilean-infoview/README.md)
- **Interactive REPL** -- Theorem proving from the command line
- **oxilean-verify** -- Independent Lean 4 proof checker over lean4export files ("Kernel in a Tab"); its run over the Lean proof of the Riemann Hypothesis, made with 0.1.6 and confirmed with the repaired kernel of 0.1.8 on 2026-12-31, is recorded in a [report](riemann_verified.en.md)

## What OxiLean elaborates today

`oxilean check`, `oxilean lsp` and the terminal infoview `oxilean-tui` run OxiLean's own
elaborator on `.lean` files, and the goals they show are the ones it computed. That elaborator
is not Lean's: the core of Lean's elaborator (type classes and instance resolution,
metavariables with postponement, `match` compilation, `do`, Lean's printer) is being ported in
later releases. What it does today:

**Errors.** OxiLean charges an error to you only when it holds a certificate that real Lean
reports an error at the same place: an unknown name, two types that certainly differ, goals left
after tactics whose goals are Lean's, a goal a tactic cannot work on, a name declared twice, or
another message class checked against Lean's records. The message is then Lean's own text
(`Type mismatch`, `Unknown identifier`, `unsolved goals`, ``Tactic `apply` failed``, …). Where
OxiLean cannot check something, it does not guess: it says what it could not do (a *named
outcome*: `not elaborated: …`, `OxiLean could not check …`, `unsupported tactic: X`), and your
text may well be right. A rejection by OxiLean's own kernel is such a named outcome too.

**What the status words mean** (the outline, the TUI header, `oxilean check`):

- `checked`: OxiLean elaborated the declaration in full and its kernel accepted it.
- `admitted (no proof term)`: every tactic ran without an error, but OxiLean's tactics build no
  proof term yet, so no kernel checked the proof (the warning `unverified proof: …`).
- `admitted (sorry)`: the text contains `sorry`; Lean warns the same.
- `admitted (proof failed)` / `admitted (term failed)`: a step, or a term inside the proof, has
  an error that Lean reports too.
- `admitted (unsupported step)`: the proof stopped at a step OxiLean does not run or could not
  check; the steps after it were not run. Your proof may be right.
- `admitted (not built yet)`: a term inside the proof is one OxiLean does not elaborate yet.
- `unsupported`: OxiLean could not elaborate or check the declaration; the diagnostic says
  what. Your text may be right, unless an error charged to you is shown beside it (a failed
  step before an `all_goals` that Lean's kernel then rejects).
- `elaboration error`: every error shown is one Lean reports too.
- `command`: the command declares nothing (`open`, `#check`, `attribute`, …).
- `elaborated` (the kernel was not asked) and `not reached` (elaboration stopped earlier) are
  the rare remaining ones.

**Tactics.** These run, with Lean's goals in the cases the gates compare: `intro`, `intros`,
`rename_i`, `assumption`, `rfl`, `sorry`, `admit`, `skip`, `trace_state`, `trivial`,
`constructor`, `left`, `right`, `exact`, `apply`, `refine`, `exists`, `have`, `show`,
`specialize`, `cases`, `induction`, `rcases`, `obtain`, `rw`, `rewrite`, `contradiction`,
`exfalso`, and the combinators `<;>`, `·`, `case`, `next`, `first`, `try`, `repeat`,
`all_goals`, `any_goals`, `( … )`. Every other tactic (`simp`, `omega`, `decide`, `subst`,
`calc`, …) is the named outcome `unsupported tactic: X`, published as an error; the tactics
after it in its sequence do not run. A tactic name that does not exist (`frobnicate`) gets the
same outcome, where Lean reports a parse error. `rw` closes the rewritten goal by `rfl` up to the literal equations of `Nat`
(`0 = Nat.zero`, `2 = Nat.succ (Nat.succ Nat.zero)`). After a step that failed or did not run, no goal is shown
(the editor's goal request answers nothing there, the TUI says `step failed: no goal is
shown` or `step not run: no goal is shown`). When an `all_goals` fails on its last goal after
an earlier run left goals open, Lean's kernel rejects the declaration ("declaration has
metavariables"); OxiLean shows the step's error and names the declaration as not checked, at
its name.

**No proof terms from tactics.** A tactic proof that runs to the end is `admitted (no proof
term)`, and `oxilean check` exits with an error on a file that has one.

**Not elaborated** (the declaration is `unsupported`, with a diagnostic naming the construct):

- `structure`, `class`, `inductive` and `instance` declarations. Nothing of them is added, and a
  declaration that uses one says ``uses `T` (line N), which OxiLean did not elaborate``.
  `mutual … end` and `deriving instance` are not read by the present parser: one error says
  so, and the next command is read.
- the operators `+ * % ≤ < > ++` (Lean elaborates them through type classes), numerals at a
  type class, `h ▸ e`, a term `match`, `do`, recursion;
- universe parameters (`universe u`, `Sort u`); numeral levels (`Type 1`) are elaborated;
- some definitions written without a type, such as `def f (x : Nat) := x`: the message speaks
  of an implicit argument OxiLean could not determine;
- names that are not in OxiLean's own prelude: Lean's library is not loaded (`List.length`,
  `Classical.em`);
- a definition Lean's compiler would reject: one not marked `noncomputable` whose value uses
  `Classical.choice`, a `noncomputable` definition or an axiom that is no proposition;
- attributes: `@[…]` and `attribute […]` are not applied (an unknown name in `attribute` is
  Lean's error).
- a `variable` command one of whose binders does not elaborate (`[Inhabited α]`): none of its
  binders is added, and a declaration that uses one says so.

**Commands.** `#check e` answers as Lean does (an information message). `#eval`, `#print` and
`#reduce` are not run: an information message says so, and they never make `oxilean check`
fail; `oxilean check` prints that message without a file position. `namespace`, `section` and
`end` are commands of their own; a command inside them that does not parse is one error, and
the commands around it keep their scope. After a parse error Lean still elaborates the part of
the command before it; OxiLean drops the whole command.

**Goal text** is OxiLean's printer, not Lean's: the successor case of `cases n` / `induction n`
shows `m.succ` where Lean shows `m + 1`, `Unit.unit` stands for `()`, `Prod.mk a b` for
`(a, b)`, a proof inside a type is printed where Lean prints `⋯`, and long targets are not
broken into lines. Term-mode positions show no expected type (`oxilean-tui`'s mode 4 shows
each node's expected type).

**Syntax the present parser does not read** (a parse error at its place; the next declaration
is read): equation-style definitions, `(· + 1)` (its message shows an internal text,
`got <error: …>`), `s!`, structure instances (`{ x := 1 }`),
`@f`, `<|`, dependent arrows (`(n : Nat) → P n`), a `where` clause after a definition. Its
messages are not Lean's words. It accepts some spellings that Lean rejects: `fun x -> e`,
`lemma`, a tab, `@[-simp]`, and `@[reducible]` on an `abbrev`. Lean's linter warnings (an unused
variable) are not given. The parser is being replaced by a port of Lean's parser engine
(`oxilean-syntax`).

**Positions.** `oxilean check` prints `file:line:col: severity: message` with the line counted
from 1 and the column from 0 in characters (code points). The position `oxilean-tui` shows
beside a diagnostic counts the column in UTF-16 units, so a character outside the Basic
Multilingual Plane counts twice there (its `--col` takes characters).

**`oxilean-tui`'s mode 5** (effect flow) draws no graph in this release; it names the reason.
What the gates measure, against records of real Lean v4.37.0-rc1 on the 131 files of
`crates/oxilean-elab/tests/fixtures/steps/`: 1,189 of the 1,296 written tactics equal Lean's
record in hypothesis names, case tags and the number and order of goals; 68 are the named
outcome `unsupported tactic`, 38 did not run after one, and 1 is a pinned difference. 2,019 goal
targets are compared as text and all are equal; 160 are not compared. Hypothesis types are
compared by the language-server gate: at every character position of the 131 files,
OxiLean's `oxilean/plainGoal` equals Lean's `$/lean/plainGoal` at 14,725 of the 19,266
positions where either shows goals. At 425 the goals differ, all in the printer: `m.succ` for
`m + 1` (311), other notation Lean prints and OxiLean does not (80), a proof printed where Lean
prints `⋯` (23), a long goal not broken into lines (6), and 5 more of the `m.succ` kind at the
first character of a step that failed or did not run (the goals before it). At 4,103 only Lean shows goals: 2,703
after a step that failed or did not run (OxiLean shows none there), 1,312 in declarations
OxiLean did not elaborate, 88 in commands its parser did not read. At 13 only OxiLean shows goals
(after a tab, which Lean rejects). Every class is pinned with its cause. This is a measurement
of OxiLean against Lean on these files, not a claim about other files.

Not examined: Windows (the side channel then uses TCP only, and file modes are no-ops), the TCP
side channel used from a second user account, and the VS Code extension inside a real VS Code
window (it is tested by its unit tests and a scripted client). A discovery record of a server
that accepts connections but never answers is not removed automatically: the client skips it,
and you can delete the file `infoview-<pid>.json` in the discovery directory by hand.

Two questions are open, and this is how the code behaves today: a named outcome (`unsupported
tactic: X`, `not elaborated: …`) is published as an error, in the editor and by `oxilean check`;
and `oxilean check` exits with status 1 on a file with a tactic proof that has no proof term
(`admitted (no proof term)`, a warning).

## oxilean-verify — Independent Lean 4 Proof Checker

`oxilean-verify` is a **separate checker for Lean 4's kernel rules, written in
Rust**, that reads Lean's own export format (lean4export NDJSON) and checks
every declaration again — no Lean binary, no olean loading, no C++. Its
construction of inductive types and of the quotient is ported from Lean's C++
kernel ([`crates/oxilean-kernel/NOTICE`](crates/oxilean-kernel/NOTICE)), so a
fault in those parts of Lean's kernel can be in this one too. Its Trusted
Computing Base is exactly two crates, **`oxilean-kernel` +
`oxilean-export`**, both with **zero external runtime dependencies** and
**`#![forbid(unsafe_code)]`** (checked by `scripts/gate-zero-deps.sh`,
`gate-forbid-unsafe.sh` and `gate-allow-list.sh`, run locally as release gates).
The CLI crate `oxilean-verify` itself is in the same zero-dep, no-unsafe
regime — argument parsing and JSON reporting are hand-rolled.

### Result on the Lean proof of RH / GRH (compact edition) — 2026-11-27

> **Note (0.1.8).** The figures below are those of the run of 2026-11-27, made with `oxilean-verify`
> 0.1.6. That version has the faults listed under *Security* for 0.1.8 in the [changelog](CHANGELOG.md).
> On 2026-12-31 the same export was checked again with 0.1.8, the repaired kernel, with the same answer:
> 204,583 verified · 0 unsupported · 0 rejected, `compare verdict: ESTABLISHED`
> ([report](riemann_verified.en.md), §6.5).

The compact edition of the Lean proof of the Riemann Hypothesis and of the
Generalized Riemann Hypothesis for Dirichlet L-functions
([lsernau/grh-lean](https://github.com/lsernau/grh-lean), commit `72fead10`;
Lean v4.35.0, Mathlib `56a00585`), checked from the export Andrew Sutherland
published (5.17 GB, SHA-256 `ab7b4223…115b`, identical to the published value):

```
204583 verified · 0 unsupported · 0 rejected
  ✓  target riemannHypothesis                        statement identical to the challenge; proof verified
  ✓  target riemannZeta_eq_zero_re                   statement identical to the challenge; proof verified
  ✓  target LFunction_ne_zero_of_half_lt_re          statement identical to the challenge; proof verified
  ✓  target LFunction_eq_zero_re                     statement identical to the challenge; proof verified
  ✓  target LFunction_eq_zero_re_of_isPrimitive      statement identical to the challenge; proof verified
  statement closure: 52172 of 52173 challenge records identical in the solution (0 differ, 0 missing; sorryAx excluded)
  target closure: 204579 declaration records; 0 not verified; 0 unsafe/partial; 0 constants undeclared
  axioms used by the targets: Classical.choice, Quot.sound, propext (permitted: propext, Classical.choice, Quot.sound)
compare verdict: ESTABLISHED — the solution proves the 5 challenge statement(s) from the permitted axioms
```

- **Command:** `oxilean-verify --limits corpus --decl-fuel 2^30 --decl-timeout 1800 --stack-size 16384 --compare challenge.ndjson compact-solution.ndjson`
- **Time and memory:** 35 min 38 s on one thread, peak 13.2 GiB (Intel Xeon
  Gold 5315Y, 8 vCPUs, 44 GiB, Ubuntu 22.04, rustc 1.100.0).
- **Under the default limits** (budget 2^26, 30 s per declaration): 204,425 verified · 158
  unsupported · 0 rejected — eight heavy declarations over the budget and the
  ones that depend on them; still no rejection.
- **What `--compare` checks** (as `lake comparator` does besides the kernel
  replay): each target is a theorem with the challenge's exact statement;
  every other declaration of the challenge — `riemannZeta`,
  `DirichletCharacter.LFunction`, `Complex`, `Real` and everything below them
  — occurs identically in the solution; and the targets depend on permitted
  axioms and verified declarations only.

| Checker (same export) | Implementation | Accepted | Wall clock | Peak memory |
|---|---|---:|---:|---:|
| Lean default kernel (`leanchecker --from-export`) | C++ | all | 33 min 05 s | 7.0 GiB |
| lean4lean | Lean | 204,580 | 28 min 39 s | 6.9 GiB |
| con-leche | — | 204,583 | 1 min 53 s (parallel) | 13.7 GiB |
| con-ron | — | 204,583 | 1 min 16 s (parallel) | 7.5 GiB |
| **OxiLean `oxilean-verify`** | **Rust** | **204,583** | **35 min 38 s (1 thread)** | **13.2 GiB** |

The other checkers' figures are from Sutherland's logs, on a different machine
(192 cores, 1.5 TB). Full report — environment, timings, the slowest
declarations, reproduction steps, and the five kernel and CLI changes the
check led to: **[riemann_verified.en.md](riemann_verified.en.md)**
(日本語: [riemann_verified.md](riemann_verified.md)).

### Three-bucket semantics (never a guess)

Every declaration gets exactly one verdict; nothing is skipped silently:

| Verdict | Meaning | Exit code |
|---|---|---|
| `verified` | checked by OxiLean's kernel and accepted | `0` (when nothing was rejected) |
| `unsupported` | a **named** missing feature or limit (e.g. a per-declaration resource limit); the checker declines rather than guess | `0` (counted + named in the report) |
| `rejected` | **the alarm**: we checked it and it is *not* a proof | `1` |
| — broken input file, bad flag, I/O error | "this file is broken" is a different conversation than "this proof is wrong" | `2` |

A limit or a missing feature is meant to end as `unsupported`, not as a verdict on the proof. A bug in
the checker can still give a wrong verdict, in either direction:

- **Wrong accepts.** Versions up to 0.1.7 reported wrong declarations as `verified`, closed proofs of
  false statements without an axiom among them. 0.1.8 repairs the faults known at its release
  (*Security* in the [changelog](CHANGELOG.md)). That does not show that none is left.
- **Wrong rejects.** Some declarations that Lean's kernel accepts are rejected: `partial` or `unsafe` mutual
  groups, and a proof that needs eta for a proof of a structure like `And` in a recursor step (*Known differences
  from Lean's kernel* under 0.1.8 in the changelog names more; those on inductive types are gone in 0.2.0).
  This list is not complete.

So a `verified` is the answer of one kernel. For a file whose source you do not trust, do
not rest on this checker alone: let a second kernel check the same export, Lean's own (`leanchecker`)
or another independent one.

Up to 0.1.8, three nested-inductive shapes that Lean's kernel accepts were rejected
(C25, C28 and C29 in `TODO_VERIFY.md`; *Known differences* under 0.1.5 and 0.1.8 in
[CHANGELOG.md](CHANGELOG.md)), a completeness gap, not a wrong accept. Since
0.2.0 inductive blocks go through a port of Lean's `add_inductive`
instead, and Lean v4.37.0-rc1's own exports of the three shapes verify in full
at `--sharing equal` and `eqv` (measured 2026-12-15; fixtures
`tests/fixtures/lean4export/NestedShapes.*`, pinned by `oxilean-export`'s
`tests/replay_nested_shapes.rs`). The kernel's legacy nested path
(`inductive::nested`), which the replay no longer uses, still rejects them.

### Result on Lean core (`Init`) — re-measured 2026-11-11

Over **all 57,277 declarations** of Lean 4 core's `Init` export
(v4.32.0-rc1, 6,453,270 NDJSON lines, 345 MB), in one process, one pass,
`--limits corpus`, on the 0.1.4 development tree:

```
57277 verified · 0 unsupported · 0 rejected      (exit status 0)
```

| bucket | count | share |
|---|---:|---:|
| **verified** | 57,277 | 100% |
| **unsupported** (named buckets) | 0 | 0% |
| **rejected** | 0 | 0% |

Qualifiers that must travel with the number:

- **What it does not say: that every Lean file verifies.** On a
  28,832-declaration slice of Mathlib the same build reports
  **27,523 verified · 1,309 unsupported · 0 rejected**: four nested inductive
  types that kernel could not un-nest (the four of this kind in the Lean 4.37
  slice verify since 0.2.0), and the 1,305 declarations that depend on one of
  them. The checker still declines rather than guess.
- **The default limits are enough.** Both corpora get the same verdicts
  without `--limits corpus`. The heaviest declaration of `Init` uses
  40% of the default per-declaration budget.
- **What changed since 0.1.3.** Nested inductives such as `Lean.Syntax` are
  supported (not every nested shape at that time; the four Mathlib types above
  were among those that were not), and the
  per-declaration budget is charged for the work the kernel does, not for the
  size a shared term would have as a tree (see
  [What's New in v0.1.4](#whats-new-in-v014)). In 0.1.3, one
  nested-inductive type (`Lean.Syntax`) and its dependency cascade accounted
  for most of an unsupported bucket of 21,853.
- **What "0 rejected" means.** *Nothing in Lean core was mis-flagged, and the
  checker found no incorrect proof.* How it treats wrong proofs was measured
  separately, in one experiment: 63,409 proofs, each checked against the
  statement of another theorem, with Lean's own kernel as the reference (Lean
  4.37.0-rc1 exports, 2026-12-31; the first run of this kind is described in
  [What's New in v0.1.4](#whats-new-in-v014)). That experiment did not find the
  faults repaired in 0.1.8.

This table is a history of builds and is kept as it was measured.
All four rows were measured on the same machine: Apple M3, 24 GB, macOS, one
verification thread. Load average was ≈4–5 during the first two runs, ≈3–4
during the third and ≈3–6 during the fourth.

| build | verified · unsupported · rejected | wall | peak RSS |
|---|---|---:|---:|
| 0.1.3 (crates.io) | 35,424 · 21,853 · 0 | 8 m 28 s | 3.5 GiB |
| 0.1.4 tree, 2026-11-04 (`86227a8`) | 47,119 · 10,158 · 0 | 33 m 05 s | 2.1 GiB |
| 0.1.4 tree, 2026-11-11, first performance pass (`0524489`) | 47,133 · 10,144 · 0 | 3 m 58 s | 2.5 GiB |
| 0.1.4 tree, 2026-11-11, second pass | 57,277 · 0 · 0 | **34 s** | 0.9 GiB |

The fourth row's wall time was measured on the build just before its last
change (the two stack limits described under
[Kernel in a Tab](#kernel-in-a-tab-wasm-225-kb-gzip)). The final build gives the
same report, declaration for declaration, and executes 0.3% more
instructions over the run (536.1 billion against 534.3); by the
time it was built the machine was busy with other work (load average
≈8–25), and its four runs took 36–52 s.

Most of the 33 minutes went into the keys of the kernel's caches, not into
checking. In a profile of a Mathlib replay, 55% of the run was hashing the
terms that key the reduction and def-eq caches — each hash walked its whole
term — and 27% was formatting terms as text to put a pair of them in a fixed
order. Terms now carry their hash (see
[What's New in v0.1.4](#whats-new-in-v014)). On a 1,016-declaration
export that every build verifies in full, 0.1.3 takes 3.01 s and 60 MB of peak
RSS; the 0.1.4 tree took 2.48 s and 35 MB before that change, 0.46 s and
30 MB after it, and takes 0.13 s and 16 MB after the second pass.

The second pass removed the 632 declarations that ran out of budget, and the
9,512 behind them. They were not hard. A proof term of a few thousand shared
nodes stands for millions of nodes as a tree, and the kernel walked the tree —
substituting, typing and comparing a shared subterm once per path to it — and
charged its budget for the tree as well. It now works on the term as it is
shared. The declarations the first pass already verified took 161 s of that
run and take 16 s of this one.

Peak RSS in the third row is higher than in the second although that build
needed less memory: RSS also counts pages the allocator keeps after they are
freed. Measured with a counting allocator, the peak live heap of the `Init`
run went from 2,723 MB to 2,458 MB across the first pass and to
995 MB across the second; what is live at the peak is now the
environment itself.

**Structural sharing (wave5, 2026-07-16; measured on the 0.1.3 kernel on a 14 GiB
Linux box).** The kernel `Expr` moved from a deep
`Box` tree to reference-counted, cached-header `Node` edges (`Box<Expr>` →
`Rc<Expr>` → a `Node` caching each subterm's `looseBVarRange` and rebuild-cost),
and the export reader now materialises the shared DAG **once** (Init's
908,550,041 tree nodes are 552,915 distinct exprs, a ~1,643× factor) instead of
re-expanding it per parent. Full-`Init` wall fell from **1 h 20 m 44 s to
11 m 28 s (≈7×, ~83 decls/s)** and peak RSS from **9.98 GiB + ~6.7 GiB of
swap-thrash to ≈6 GiB with no swap** — the verdicts are a strict superset of the
pre-sharing 35,223 (the +201 is exactly explained: with clones now O(1) refcount
bumps the deterministic per-declaration fuel stops over-charging shared
subterms, and the untouched-subtree substitution skip charges the *same* fuel a
rebuild would, so declarations that previously hit the resource limit now
verify — nothing regresses, `rejected` stays 0). Stage F (0.1.4) adds
`Name`/`Level` interning on top. It only affects memory and moved no verdict.
The lean4lean comparison below was re-measured on 2026-11-11. Full report of
the pre-sharing 0.1.3 run,
with the follower attribution table and the reproduction command:
[`docs/reports/2026-07-15-lean-core-init.md`](docs/reports/2026-07-15-lean-core-init.md).

### Kernel in a Tab (WASM, ~225 KB gzip)

The same checker compiles to a **~225 KB gzipped** WASM artifact
(`oxilean-verify-wasm`: kernel + export + verify + wasm-bindgen only):

- 0.1.4 tree, measured 2026-11-11: 168,775 B (`gzip -9`), 427,912 B raw.
  Built the way the demo is built (`wasm-pack --release`, then `wasm-opt -Oz`).
  It was 169,956 B before the performance work of that day and 161,375 B
  after its first pass.
- Committed demo build (`web/verify-demo/pkg/`, rebuilt from 0.1.8, 2026-12-31):
  230,040 B (`gzip -9`), 602,823 B raw. The build committed before it,
  of 0.1.4, was 168,785 B and 427,914 B raw. It lacks the repairs of 0.1.5 to
  0.1.8: do not rely on a copy of it.
- 0.1.3, measured the same way: 147,336 B.

Run under node 26, the build of 2026-11-11 replayed all of Lean core `Init` and the Mathlib
slice with the verdicts of the native binary, declaration for declaration
(57,277 · 0 · 0 and 27,523 · 1,309 · 0), in 1.3× and 1.6× the native binary's
time measured beside it (54 s and 20 s, on a busy
machine).

A browser gives a module about a megabyte of stack, which the module can
neither enlarge nor measure, and the kernel is recursive. So this build sets
two limits the native tool does not have — 256 reductions nested inside one
another, terms 512 levels deep — and reports a declaration over either as
`unsupported`, by name, where it would otherwise overflow the stack. Neither
corpus has such a declaration; a proof that evaluates a structural recursion
more than about 250 steps deep, or a list literal of more than about 500
elements, is one. See
[`docs/VERIFY.md`](docs/VERIFY.md#a-small-stack-two-limits-the-command-line-tool-does-not-set).

The artifact runs entirely client-side: drop an `.ndjson` export on the page,
watch the verdicts stream in, and **0 bytes are uploaded**.

```bash
cd web/verify-demo
./build.sh            # optional: rebuild pkg/ (the committed pkg/ is the 0.1.8 build)
python3 -m http.server 8000
# open http://localhost:8000
```

No CDN, no framework, no server round-trips. The browser demo and the native
binary run the same `verify_stream` code.

To use OxiLean from JavaScript or TypeScript without building anything,
install [`@cooljapan/oxilean`](https://www.npmjs.com/package/@cooljapan/oxilean)
from npm. That package is the parser and elaborator (`oxilean-wasm`; see
[WASM / npm](#wasm--npm)), not this checker, which is built from source as above.

### Differential testing vs lean4lean

`verify/differential/` runs oxilean-verify and
[lean4lean](https://github.com/digama0/lean4lean) over the same declarations
and joins per-declaration verdicts by name. On `Init.Prelude` the harness
first surfaced **20 real disagreements** (all oxilean false-rejections of
multi-constructor `*.noConfusion` — one systematic kernel bug, since fixed);
the post-fix re-run joins at **0 disagreements** across 1,987 declarations.
Caveats recorded in the harness README for those runs: lean4lean `master`
pinned Lean v4.29.0 vs our v4.32.0-rc1 corpus (declaration-set skew lands in
ONLY-ONE-SIDE, not DISAGREE), and lean4lean's default `replayFromImports` path
segfaulted on that toolchain, so the harness drives it with `--fresh`.

The differential was run again on 2026-11-11 against the 0.1.4 tree, after
each of the two performance passes, with lean4lean `779c51f` built on the
corpus's own toolchain (v4.32.0-rc1): **0 disagreements** across
1,976 joined names. 1,810 agree; the other 166 are
on one side only — 162 auxiliary constants the export does not carry, and the
four `Quot` constants, which lean4lean reports as one.

Throughput on the same `Init.Prelude` set, measured that day on one machine
(Apple M3) with that one toolchain. Wall clock is end to end, the median of
nine runs; start-up is the same command on a module with no declarations.

| checker | wall | start-up | checking |
|---|---:|---:|---:|
| Lean's own kernel (`leanchecker Init.Prelude`) | 254 ms | 200 ms | ~54 ms |
| lean4lean `779c51f` (`--fresh`; 1,975 constants) | 535 ms | 398 ms | ~137 ms |
| oxilean-verify, 0.1.4 tree before the performance work (1,814 declarations) | 598 ms | ~5 ms | ~593 ms |
| oxilean-verify, after the first performance pass | 208 ms | ~5 ms | ~203 ms |
| oxilean-verify, 0.1.4 tree | **159 ms** | ~5 ms | **~154 ms** |

This table is a measurement of that day and is kept as it was.
The first four rows were measured together; the last was measured later the
same day with the other two checkers run again beside it (`leanchecker`
256 ms with 207 ms of start-up, lean4lean 553 ms with
417 ms). Net of start-up, oxilean-verify takes 1.1× lean4lean's time
on this set and 3.2× the C++ kernel's; before the performance work it was
4.3× and 11.0×. Its figure includes reading the 3.7 MB export. End to end it
is the first to finish, having no Lean runtime to load. That is inside the 5×
budget.

The numbers recorded during the 0.1.3 cycle, on another machine and before
structural sharing, were ~3,280 decls/s for lean4lean against ~376 (0.1.2) and
~398 (0.1.3) for oxilean-verify, about 8× slower:
[`RESULTS-2026-07-12.md`](verify/differential/RESULTS-2026-07-12.md).

### Pins

| what | pin |
|---|---|
| lean4export | Lean's bundled exporter (`bin/leanexport`, header `lean4export 3.1.0`), githash `0b77e12952ad39077d80d8bd6b66d601f225c321` |
| Lean | `v4.37.0-rc1` (githash `0b77e12952ad39077d80d8bd6b66d601f225c321`) |
| NDJSON format | `3.1.0` |

(Until 2026-12-06 the pin was the external lean4export `3de59f10` on Lean v4.32.0-rc1; the
committed fixtures and the Mathlib slice of the differential runs above were written by it.)

`oxilean-verify --version` prints the pins. Full schema, exit codes, JSON
report format, and the unsupported-feature list: [`docs/VERIFY.md`](docs/VERIFY.md).

## Built on OxiLean: cargo-formal

> **A separate downstream product, under BUSL-1.1.** cargo-formal is not part of OxiLean. It depends on
> OxiLean; no OxiLean crate depends on it.

**[cargo-formal](https://crates.io/crates/cargo-formal)** — the `cargo formal`
subcommand (alias `cargo keisiki`) — is formal verification for Rust crates
with the ergonomics of `cargo test`, and it is **built on OxiLean**: its
theorem layer runs on `oxilean-kernel` + `oxilean-export`, linked in process
next to the Pure-Rust SMT solver [OxiZ](https://github.com/cool-japan/oxiz).
It reports one verdict per layer — L0 hygiene, L1 bounded safety, L2 function
contracts, L3 theorems, L4 audit — never folds one layer's verdict into
another's, and says as precisely what it could not check as what it could.
(The kernel hygiene figures under [What's New in v0.1.4](#whats-new-in-v014)
were measured with `cargo formal check --layer hygiene`.)

```bash
cargo install cargo-formal --locked
cargo formal setup
cargo formal check
```

- **Released** on crates.io: 0.1.0 on 2026-11-14, 0.1.1 on 2026-12-14.
- **License: BUSL-1.1** (source-available, not open source). Evaluation and
  other non-production use are free; production use needs an active
  sponsorship that covers the tool; the license becomes Apache-2.0 on
  2030-01-01. OxiLean itself is, and stays, Apache-2.0.
- cargo-formal 0.1.0 and 0.1.1 pin `oxilean-kernel` and `oxilean-export` to
  exactly 0.1.5, a version with the faults that 0.1.8 repairs (*Security* in
  the [changelog](CHANGELOG.md)). An exact pin does not take up 0.1.8: that
  needs a release of cargo-formal.

## Architecture

```
                         +-----------------------+
                         |     oxilean-wasm      |  Browser / JS bindings
                         +-----------+-----------+
                                     |
+----------------+  +----------------+  +----------------+  +----------------+
|  oxilean-cli   |  | oxilean-build  |  | oxilean-codegen|  |  oxilean-lint  |
|  (REPL, check) |  | (project mgmt) |  | (LCNF compile) |  | (static anal.) |
+-------+--------+  +-------+--------+  +-------+--------+  +-------+--------+
        |                    |                   |                    |
        +--------------------+-------------------+--------------------+
                             |
               +-------------+-------------+
               |        oxilean-std        |  Standard library
               +-------------+-------------+
                             |
               +-------------+-------------+
               |       oxilean-runtime     |  Memory, closures, I/O
               +-------------+-------------+
                             |
               +-------------+-------------+
               |        oxilean-elab       |  Elaborator
               +-------------+-------------+
                             |
               +-------------+-------------+
               |        oxilean-meta       |  Unification, tactics,
               |                           |  type class synthesis
               +-------------+-------------+
                             |
               +-------------+-------------+
               |       oxilean-parse       |  Lexer, parser, AST
               +-------------+-------------+
                             |
        +--------------------+--------------------+
        |          oxilean-kernel (TCB)           |
        |    Type checking core -- ZERO deps      |
        +-----------------------------------------+
```

**Layer summary**: kernel (TCB) -> meta -> parse -> elab -> infoview -> cli / tui; elab -> build / codegen / runtime / lint / std -> wasm

## Workspace Crates

| Crate | SLOC | Tests | Description |
|-------|-----:|------:|-------------|
| `oxilean-kernel` | 151,074 | 3,978 | Trusted Computing Base -- type checking core (zero external deps, `#![forbid(unsafe_code)]`) |
| `oxilean-export` | 13,126 | 176 | lean4export NDJSON v3.1.0 reader, record store, writer + replay (TCB, zero external deps) |
| `oxilean-verify` | 6,636 | 105 | Independent Lean 4 proof checker CLI (three-bucket verdicts) |
| `oxilean-library` | 18,819 | 87 | Lean 4.37's `Init` and `Std` as dumped by real Lean: cross-checked, replayed through the kernel and cached per module under a SHA-256 pin (`Std`'s cache layered over `Init`'s), with a loader that follows Lean's header processing |
| `oxilean-verify-wasm` | 509 | 7 | "Kernel in a Tab" WASM bindings (~225 KB gzip) |
| `oxilean-meta` | 163,140 | 5,426 | Metavar-aware WHNF, unification, type class synthesis, tactics |
| `oxilean-parse` | 83,690 | 2,580 | Concrete syntax to abstract syntax parser |
| `oxilean-syntax` | 144,400 | 919 | Port of Lean 4's parser engine, run on grammar data taken from real Lean (in progress: all 443,238 commands of Mathlib and its packages parse to the tree real Lean builds, with Lean's messages; a whole `.lean` file is read from its text alone when its imports are toolchain modules; a file with other imports is read on top of the summaries of its imports: of those 443,238 commands, 3,558 are so far read from text alone in a known state, each with Lean's tree, and the rest are behind named gaps (mostly user code in force); no other crate uses it, apart from the tests of `oxilean-parse`) |
| `oxilean-elab` | 130,390 | 3,692 | Surface syntax to kernel terms elaborator |
| `oxilean-infoview` | 12,018 | 90 | Infoview protocol and snapshots shared by `oxilean lsp` and `oxilean-tui`: wire messages, the proof DAG and data-flow DAG at a cursor, the side-channel transport |
| `oxilean-cli` | 72,186 | 2,255 | Command-line interface with REPL and language server (`oxilean lsp`) |
| `oxilean-std` | 442,730 | 7,977 | Standard library (mathematics, logic, data structures) |
| `oxilean-codegen` | 248,329 | 4,755 | LCNF-based compilation and optimization code generator |
| `oxilean-runtime` | 35,716 | 1,187 | Memory management, closures, I/O, task scheduling |
| `oxilean-build` | 30,627 | 795 | Project compilation and dependency management |
| `oxilean-lint` | 22,529 | 434 | Static analysis and lint rules |
| `oxilean-doc` | 2,726 | 102 | Documentation generation |
| `oxilake` | 2,735 | 65 | Lake-style project/package tooling |
| `oxilean-tui` | 16,831 | 258 | Terminal infoview: the proof under the cursor, standalone or following `oxilean lsp` (no stability promise for its library) |
| `oxilean-wasm` | 2,210 | 67 | WebAssembly bindings (browser support) |
| `oxilean` (umbrella) | 22 | 0 | Facade crate re-exporting the workspace |
| workspace `tests/` | — | 1,364 | Root integration suites (incl. Mathlib compat harness) |
| doc tests (`cargo test --doc`) | — | 230 | Doctests across the workspace (198 run + 32 ignored) |
| **Total** | **1,600,443** | **36,549** | **21 crates** (36,378 run + 171 ignored; the sums of the rows above). The repository holds 7,007 Rust files with 1,638,074 lines of Rust code, `tools/` and the root tests included (tokei) |

> Fun fact: The COCOMO cost estimate for this codebase is **$66M+**.

## Feature Status

### Type Theory

- Universe hierarchy: `Prop : Type 0 : Type 1 : ...`
- Dependent types: `Pi (x : A), B`
- Inductive types: `Nat`, `List`, `Eq`, etc.
- Proof irrelevance: two proofs of the same proposition are definitionally equal
- Universe polymorphism: definitions can be polymorphic over universe levels

### Tactics

The tactics `oxilean check`, `oxilean lsp` and `oxilean-tui` run, and what they do not do yet,
are listed in [What OxiLean elaborates today](#what-oxilean-elaborates-today).

### CLI

- **REPL mode**: interactive theorem proving shell
- **File checking**: `oxilean check <file>` for `.oxilean` and `.lean` files
- **REPL commands**: `:type`, `:check`, `:env`, `:clear`, `:help`, `:quit`

### Mathlib4 Compatibility

OxiLean includes a **syntax compatibility test suite** that parses real Lean 4 / Mathlib4 declarations after applying automated normalization. This measures how much of Mathlib4's surface syntax OxiLean can handle. It reads the statement of each declaration; the proof or value is replaced by `sorry`.

Measured with OxiLean 0.1.7 on Mathlib4 commit `a855d08be9` (2026-11-29):

- **8,861 Mathlib4 source files** parsed across 280+ categories
- **272,981 declarations** tested -- **99.4% parse compatibility** (271,400 parsed OK after normalization); for 261,964 of them (96.0% of all declarations) every identifier of the original statement is still present in the normalized text
- The 99.4% is a **parse** number (surface syntax accepted by the parser, with the proofs replaced, so it says nothing about `by` blocks), **not** a verification number -- kernel-verification results live in the [oxilean-verify section](#oxilean-verify--independent-lean-4-proof-checker) above and are measured on lean4export corpora, not Mathlib source
- The parser reads tokens by Lean's rules and takes operator precedences from Lean's own core notation table. Notation that Mathlib declares itself is not read from the Mathlib sources yet; the normalizer stands in for it
- Categories span all 28+ top-level Mathlib directories: Algebra, Analysis, CategoryTheory, Combinatorics, Data, FieldTheory, Geometry, GroupTheory, LinearAlgebra, Logic, MeasureTheory, NumberTheory, Order, Probability, RingTheory, SetTheory, Topology, and more

**Track 1** (parser compat): Reads `.lean` files from a local Mathlib4 checkout, normalizes syntax (`=>` to `->`, Unicode shorthand, head binders to `forall`, 280+ Unicode operators, etc.), and parses with OxiLean. The normalization pipeline handles quantifier binders, set-builder notation, subscript indexing, proof replacement, and more.

**Track 2** (curated theorems): 320 tests on hand-adapted Mathlib4 theorems (`tests/mathlib_theorems_test/`) check that each statement parses; 22 of them also check that `elaborate_decl` accepts the declaration. This is not proof checking: most proofs there are `sorry`, and tactic proofs build no proof terms yet (see [What OxiLean elaborates today](#what-oxilean-elaborates-today)).

To run these tests locally, create `.env.mathlib` in the project root:

```bash
# .env.mathlib
MATHLIB4_ROOT=/path/to/mathlib4/Mathlib
```

```bash
# Run mathlib compat tests (ignored by default in normal test runs)
cargo test --test mathlib_compat_test -- --ignored --nocapture
cargo test --test mathlib_theorems_test
```

### WASM / npm

Published on npm as [`@cooljapan/oxilean`](https://www.npmjs.com/package/@cooljapan/oxilean)
(the `oxilean-wasm` crate): the OxiLean parser and elaborator for JavaScript and
TypeScript, with no server. It is not the
[Kernel in a Tab](#kernel-in-a-tab-wasm-225-kb-gzip) checker, which is built from source.

```bash
npm install @cooljapan/oxilean
```

```typescript
import { WasmOxiLean, checkSource, getVersion } from '@cooljapan/oxilean';

const ox = new WasmOxiLean();
const result = ox.check('theorem foo : True := trivial');
console.log(result.success);      // true
console.log(result.declarations); // [{ name: "foo", kind: "theorem", ty: "True" }]
ox.free();
```

`check` runs the elaboration frontend of `oxilean check`: every declaration is parsed,
elaborated and kernel-checked in the prelude environment (the kernel builtins plus Lean's
logical core: `True`, `trivial`, `And`, `Or`, `Exists`, …), each seeing the ones before it.
A parse error makes `success` false; a declaration that does not elaborate or that the
kernel rejects is reported in `warnings`, with its line and UTF-16 column. Independent
checking of real Lean proofs is done by
[oxilean-verify](#oxilean-verify--independent-lean-4-proof-checker).

Full API: `check`, `checkIncremental`, `repl`, `completions`, `hoverInfo`, `format`,
`sessionId`, `history`, `clearHistory`, `version`, and the functions `checkSource`,
`getVersion`, `compressShare` and `decompressShare`.

The npm package is the wasm-pack `bundler` build (webpack, Vite and other bundlers).
`crates/oxilean-wasm/build-wasm.sh` also builds the `web` (no bundler) and `nodejs`
targets from source. See [oxilean-wasm README](crates/oxilean-wasm/README.md) for details.

## What's New in v0.1.6

- **An independent check of the Lean proof of the Riemann Hypothesis.**
  `oxilean-verify` re-checked the compact edition of the Lean proof of RH and
  of GRH for Dirichlet L-functions — every one of its 204,583 declarations,
  Mathlib and Lean core included — and confirmed with the new `--compare` that
  its five theorems prove exactly the challenge statements, from `propext`,
  `Classical.choice` and `Quot.sound` only. See
  [Result on the Lean proof of RH / GRH](#result-on-the-lean-proof-of-rh--grh-compact-edition--2026-11-27)
  and the full report, [riemann_verified.en.md](riemann_verified.en.md)
  (日本語: [riemann_verified.md](riemann_verified.md)). *(Note, 0.1.8: 0.1.6
  has faults that 0.1.8 repairs; the same export, checked again with 0.1.8 on
  2026-12-31, gives the same answer.)*
- **`--compare <CHALLENGE.ndjson>`** (with `--theorems`, `--axioms`): what
  `lake comparator` checks besides the kernel replay — each target is a
  theorem of the input with the challenge's statement, every other
  declaration of the challenge occurs identically, and the targets' closure
  holds only permitted axioms, verified declarations and no `unsafe` /
  `partial` one. New exit code 3: nothing rejected, statements not
  established.
- **Definitional equality follows Lean's `is_def_eq_core`.** Both sides are
  brought to weak head normal form *without unfolding the head constant*,
  proof irrelevance is tried, and definitions are then unfolded one at a time
  (lazy δ reduction, the side with the greater definitional height first,
  arguments of two applications of the same definition compared before it is
  unfolded). The kernel used to bring both sides to full weak head normal form
  first: on the GRH export it evaluated `2000000 • x` in ℝ as two million
  nested `Real.add`s, which overflowed the stack, ran out of memory at 33 GB,
  or spent the whole budget, on proofs Lean's kernel checks in a second. `exists_data._proof_1_66`: 70 s with a budget of 2^32 and a 16 GiB
  stack → **72 ms** under the default limits; `g₂_g₃_eq_eisenstein`: 17.4 s →
  **207 ms** (times from the run of the report). Proof irrelevance now compares the two propositions as inferred.
- **Inductive declarations close their telescopes with the sharing-aware
  abstraction.** The inductive module had its own `abstract_fvar` that walked
  a term once per path to each subterm; Mathlib-style structures with large
  shared field types made it exponential. `IsPrimeTriangle`: 116.5 s →
  **0.87 s**; peak memory on the GRH export 19.7 GiB → 13.2 GiB.
- **Term rendering is bounded** (2,048 subterms, then `…`). An error message
  that rendered a shared proof term as a tree ran one declaration to 24 GB
  before it could be reported.
- **A safe declaration may use no `unsafe` constant and no `partial`
  definition** (Lean's `infer_constant`), for every declaration and every
  inductive bundle.
- **`--decl-fuel <N|2^K>` / `--decl-timeout <S|none>`** override the
  per-declaration budget and deadline of the `--limits` preset.
- Kernel feature `profile-unfold` (off by default): per-declaration counts of
  what the kernel unfolds, the diagnostic that found the two problems above.
- Tests: 33,954 passing across the workspace (779 ignored), 4,055 of them in
  `oxilean-kernel`, `oxilean-export` and `oxilean-verify`; zero clippy
  warnings.
- Not re-measured on 0.1.6: the Lean core `Init` and Mathlib-slice figures in
  the oxilean-verify section above were measured on the 0.1.4 tree (those two
  exports are regenerated with `scripts/regen-corpus.sh`). The GRH export,
  which contains 52,173 declarations of Mathlib and Lean core of its own,
  verifies in full on 0.1.6.

## What's New in v0.1.4

- **Lean core `Init` verifies in full** (2026-11-11, second performance pass):
  **57,277 verified · 0 unsupported · 0 rejected in 34 s**, where the
  first pass of that day left 10,144 unsupported and took 3 m 58 s. The
  Mathlib slice goes from 25,690 verified in 43 s to **27,523 in
  11 s**. Every declaration verified before is verified after;
  `rejected` stays 0 on both. Both corpora now get the same verdicts under the
  default limits.
  - **The budget is charged for work done.** A substitution that shared an
    untouched subterm was charged what rebuilding it would have cost — its
    size as a tree. A proof term of a few thousand shared nodes stands for
    millions of tree nodes, so 632 declarations of `Init` spent the corpus
    budget in a tenth of a second and were cut off. A unit is now one subterm
    a term builder reaches; every node the kernel allocates is still charged.
    Over `Init` a declaration takes a median of 2,254 units and at
    most 6,655,688; the budgets are unchanged (2^24 and 2^26).
  - **Terms are walked as they are shared.** Substitution, lifting,
    abstraction and universe instantiation rebuilt a shared subterm once per
    path to it; they now build it once per walk. The reduction cache kept a
    term only if it was small as a tree, and compared keys by walking them; it
    now keeps terms of any size. Type inference remembers what it has typed,
    as Lean's kernel does.
  - **`f a ≡ f b` from `a ≡ b`.** Two applications of one definition are
    compared argument by argument before the definition is unfolded — the
    first step of Lean's lazy delta reduction. Unfolding first does not end in
    reasonable time when `f` recurses on something stuck (`x % USize.size`).
  - **Memory.** Peak live heap on `Init` falls from 2,458 MB to
    995 MB, and on the Mathlib slice from 1,213 MB to 419 MB.
  - **Checked against Lean's own kernel on wrong proofs.** For every theorem
    of both corpora, its proof was checked against the statement of another
    theorem, by this kernel and by Lean's (`Environment.addDeclCore`). Of
    59,710 such mutants this kernel accepts 430 — statements that happen to be
    definitionally equal — and Lean's kernel accepts exactly those; it rejects
    59,118 and Lean's kernel rejects every one; for 162 it gives no verdict (a
    resource limit, or a dependency on a nested inductive) where Lean rejects.
    No disagreement on any verdict given.
  - **A declaration must be a closed term.** `check_constant_info` and the
    inductive-family entry points refuse a type, value or recursor rule that
    contains a free variable or a loose bound variable, as Lean's kernel does.
    No export can spell a free variable, so `oxilean-verify` was never
    exposed; a caller building declarations through the Rust API was (also in
    0.1.3: `fun (x : F) => FVar 1` was accepted as a proof of `F → F` and
    stored with the free variable in it).
  - **Two limits for a caller with a small stack**, both off by default:
    `fuel::set_reduction_nesting_limit` and `fuel::set_term_depth_limit` (the
    second needs the new `term-depth` feature to cover terms built during
    checking). What is over one is `unsupported`, by name — the new
    `resource limit exceeded: term depth` among them — never a verdict. The
    wasm build sets both; see [Kernel in a Tab](#kernel-in-a-tab-wasm-225-kb-gzip).
  - **Public API.** `expr::REBUILD_COST_MAX` (new): `rebuild_cost` saturates
    at 2^29 − 1, the word being shared with three flags (contains a free
    variable, a universe parameter, a universe metavariable).
    `oxilean_export::TERM_DEPTH_LIMIT` (new). The budget constants keep their
    values and change their unit.
- **Performance, first pass** (2026-11-11). Checking Lean core `Init` takes **3 m 58 s**
  where it took 31 m 51 s, and a 28,832-declaration slice of Mathlib **43 s**
  where it took 5 m 50 s. The Mathlib report is identical before and after; on
  `Init`, six more declarations verify and nothing else moves.
  - **Terms carry their hash.** `Name`, `Level` and every shared subterm store
    a hash of their structure, computed once, when they are built, from their
    children's. The reduction and def-eq caches are keyed by terms, and every
    lookup used to hash its key by walking it — as a tree, so a subterm shared
    by many parents was hashed once per path to it. That was 55% of a profiled
    Mathlib replay.
  - **Pairs of terms are ordered by hash.** The equivalence manager formatted
    both terms of every pair as text to put them in a fixed order: another 27%
    of the same profile.
  - **A local's type is dropped when its binder closes.** The reducer and the
    def-eq checker kept the type of every binder opened while checking a
    declaration — up to 16,745 of them for one declaration, none still in
    scope — and copied them all into the nested checker of each K-like or
    structure-eta step. This is what brings the six `Init` declarations under
    the per-declaration budget.
  - **Memory.** Peak live heap falls by a tenth — 2,723 MB to 2,458 MB on
    `Init`, 1,349 MB to 1,213 MB on the Mathlib slice — and the bytes
    allocated over a run by two thirds. `Expr` is 40 bytes where it was 64,
    and the wasm artifact is 5% smaller.
  - **Against other checkers**, on `Init.Prelude` with one toolchain on one
    machine: net of start-up, 1.5× lean4lean's time where it was 4.3×. See
    [Differential testing vs lean4lean](#differential-testing-vs-lean4lean).
  - **Public API change.** `Node::rc()` is replaced by `Node::as_ptr()` and
    `Node::ptr_eq()`: a `Node` no longer holds an `Rc<Expr>`, because the
    facts cached about a subterm (its loose-bound-variable range, its rebuild
    cost, and now its hash) moved from the edge into the shared allocation.
    What `Expr` writes to a `Hasher` also differs from 0.1.3; `Debug` output
    does not.
- **Three kernel fixes** (2026-11-11), found while checking an external report
  against Mathlib. All three are also in the published 0.1.3.
  - **A wrong accept.** K-like reduction checks its side condition in a nested
    checker. That checker opened binders with free-variable ids the surrounding
    checker had already handed out, so a bound variable could be identified with
    an outer local and the condition could pass when it should not. A theorem
    that Lean's kernel and `leanchecker` both reject was reported as verified.
    It is now rejected; the declaration is kept as the negative fixture
    `KGuardCollision`.
  - **A wrong reject on point-free quotient maps.** A head that reduced to a
    partial application lost its outer arguments, so `Quot.lift` (or a
    recursor) whose major premise is one of them looked stuck. Mathlib's
    `Quot.map` / `Quotient.map'` are written that way; `AddCon.addGroup`,
    `Con.group`, `FreeGroup.instGroup` and `Quot.congr_mk` were among the
    declarations rejected.
  - **A wrong reject on long reductions.** A head-reduction chain was cut off
    after 10,000 steps and the unfinished term compared as if it were a normal
    form, so a valid `decide` proof over a longer chain was rejected. A
    declaration that fails after the cap fired is now checked again with the
    cap lifted, under the per-declaration budget. A failure that follows any
    other truncated reduction is reported as unsupported (`resource limit
    exceeded: reduction depth or step limit`), never as rejected.
  - On a 28,832-declaration slice of Mathlib (`v4.32.0-rc1`; every declaration
    of the `Order`, `Data`, `Logic`, `Algebra`, `GroupTheory` and `Control`
    modules that `Mathlib.GroupTheory.Congruence.Defs` imports, with their
    dependencies), rejected goes from **27 to 0**. On Lean core `Init`, eight
    declarations move from unsupported to verified (47,119 → 47,127) and
    rejected stays 0.
- **Nested inductives**: a nested inductive (for example `Lean.Syntax`, nested
  through `Array`/`List`) is specialised into an auxiliary mutual family.
  Recursors are derived on that family and restored over the real container,
  and every exported recursor is re-verified by def-eq, never trusted. On Lean
  core `Init`, verified rises from **35,424 to 47,119 (82.3%)**, still with
  **0 rejected**. This covers a family without parameters, nested through a
  container that is not part of a mutual block; any other nested inductive is
  still reported `unsupported` (`nested inductives`). Within that scope three
  shapes Lean's kernel accepts are rejected (C25, C28 and C29 in
  `TODO_VERIFY.md`).
- **Structural sharing, Stage F**: `Name`/`Level` Rc-newtype interning. It is
  memory-only and moved no verdict. Peak RSS on full `Init` falls from 3.5 GiB
  to 2.1 GiB (same machine; see the table above).
- **Hygiene**, as reported by `cargo formal check --layer hygiene`:
  - The kernel goes from 297 findings to 19, and the workspace from 346 to 68.
  - Three unsound paths reachable from safe code were closed:
    `oxilean-elab`'s `validate_locals`, and `oxilean-runtime`'s `ThunkVec::get`
    and `ArenaAllocator::alloc_bytes`.
  - The `# Safety` contract of `PoolAllocator::deallocate` was tightened.
  - `StackCalc::{add, sub, mul}` now return `Option<i64>` instead of panicking.
    This is a public signature change.
- **Dependencies**: OxiZ 0.3.4, plus current oxicode and oxiarc.
- **MSRV is now 1.89** (it was declared 1.70, which never built: the locked
  dependencies already required 1.89); the clippy suggestions it unlocks are applied.
- **`deny.toml`** with the COOLJAPAN banned-crate list at the workspace root;
  `cargo deny check bans` passes.
- **`oxilean --help`, `-h`, `--version` and `-V` work.** They were treated as
  file names (`Failed to read file --help`, exit 1); they now print the help or
  the version and exit 0 (`-v` stays `--verbose`). `oxilean version` no longer
  prints the stale `Kernel SLOC: ~2,600` line.
- **Demo rebuilt for 0.1.4**: the committed `web/verify-demo/pkg/` is the 0.1.4
  build (168,785 B gzip).

## What's New in v0.1.3

- **oxilean-verify** — independent Lean 4 proof checker: streaming three-bucket CLI (`verified` / `unsupported (named)` / `rejected` = alarm) over lean4export NDJSON v3.1.0; TCB = `oxilean-kernel` + `oxilean-export`, zero external runtime deps, `#![forbid(unsafe_code)]`
- **First full-corpus result** — Lean core `Init` (all 57,277 declarations): **35,424 verified · 21,853 unsupported (named) · 0 rejected**, exit 0 ([report](docs/reports/2026-07-15-lean-core-init.md))
- **Structural sharing (wave5)** — kernel `Expr` as reference-counted, cached-header `Node` edges + materialise-once export reader: full-`Init` wall **1 h 20 m → 11 m 28 s (≈7×)**, peak RSS **9.98 GiB + swap-thrash → ≈6 GiB, no swap**, verdicts a strict superset (0 rejected). Plus a per-declaration wall-clock deadline and a file-streaming CLI so a whole-corpus export (Mathlib, ~6 GB) verifies without loading it into RAM
- **Kernel in a Tab** — `oxilean-verify-wasm` at **144 KB gzip** + static browser demo (`web/verify-demo`), all checking client-side, 0 bytes uploaded
- **Differential harness vs lean4lean** — found 20 real disagreements (one systematic `noConfusion` kernel bug), fixed: post-fix re-run joins at **0 disagreements** ([results](verify/differential/RESULTS-2026-07-12.md))
- **Kernel soundness overhaul** — arbitrary-precision `BigNat` literals (u64-overflow hole closed), quotients re-checked against kernel-built canonical types, recursors re-derived (never trusted from the export), kernel-decided large elimination, complete universe-level def-eq
- **CI/TCB gates + fuzzing** — zero-deps / forbid-unsafe / allow-list gates, WASM export & size gates, three cargo-fuzz targets with a weekly CI workflow

## Quick Start

The latest release is **0.1.8** (on crates.io; tag `v0.1.8`). This branch is the development of 0.2.0,
which is not released; the steps below build it from source.

```bash
# Clone the repository
git clone https://github.com/cool-japan/oxilean
cd oxilean

# Build the project
cargo build --release

# Run the REPL
cargo run --bin oxilean

# Check a file (put the path of your own file here)
cargo run --bin oxilean -- check path/to/File.lean

# Run tests
cargo test --workspace
```

From JavaScript or TypeScript, without a Rust toolchain: `npm install @cooljapan/oxilean`
([npm](https://www.npmjs.com/package/@cooljapan/oxilean); usage under [WASM / npm](#wasm--npm)).

## Development

### Prerequisites

- Rust 1.89 or later
- No external (non-Rust) dependencies required

### Running Tests

```bash
# All tests (36,378 tests; 171 ignored)
cargo test --workspace

# With cargo-nextest (recommended; about 6 minutes, 354 s measured for the 0.1.7 workspace)
cargo nextest run --no-fail-fast

# Kernel tests only
cargo test -p oxilean-kernel

# With verbose output
cargo test --workspace -- --nocapture
```

### Code Policies

- **Pure Rust** -- zero C/Fortran dependencies
- **No unwrap()** -- all error handling is explicit
- **No warnings** -- `cargo clippy` must pass cleanly
- **No `unsafe`** in the kernel
- **Workspace-managed versions** -- version set once in root `Cargo.toml`
- `cargo fmt` mandatory before commits

## Documentation

- [TODO.md](TODO.md) -- Master task list
- [CHANGELOG.md](CHANGELOG.md) -- Version history and release notes
- [CONTRIBUTING.md](CONTRIBUTING.md) -- Contribution guidelines

## Contributing

Contributions are welcome! This project follows:

- **Commit discipline**: one logical change per commit
- **Testing**: all new functions must have tests
- **Documentation**: public APIs must be documented

See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## Sponsorship

OxiLean is developed and maintained by **COOLJAPAN OU (Team KitaSan)**.

If you find OxiLean useful, please consider sponsoring the project to support continued development of the Pure Rust ecosystem.

[![Sponsor](https://img.shields.io/badge/Sponsor-%E2%9D%A4-red?logo=github)](https://github.com/sponsors/cool-japan)

**[https://github.com/sponsors/cool-japan](https://github.com/sponsors/cool-japan)**

Your sponsorship helps us:
- Maintain and improve the COOLJAPAN ecosystem
- Keep the entire ecosystem (OxiBLAS, OxiFFT, SciRS2, etc.) 100% Pure Rust
- Provide long-term support and security updates

**Supporting OxiLean through the products built on it.** OxiLean is
Apache-2.0 and will stay so. To keep developing it we rely on
support for the products built on it,
[cargo-formal](https://crates.io/crates/cargo-formal) first among them. We
would be delighted if more individuals and companies became supporters
(sponsors) of any of these products, cargo-formal included.
A sponsorship that covers cargo-formal is also what its BUSL-1.1 license asks
for production use, so supporting the tool you use and supporting OxiLean are
the same step.

## License

Copyright (c) COOLJAPAN OU (Team KitaSan). Licensed under [Apache-2.0](LICENSE).

## Related Projects (COOLJAPAN Ecosystem)

- [OxiZ](https://github.com/cool-japan/oxiz) -- Pure Rust SMT solver
- [Legalis-RS](https://github.com/cool-japan/legalis-rs) -- Law-as-Code framework
- [SciRS2](https://github.com/cool-japan/scirs) -- Scientific computing library
- [OxiBLAS](https://github.com/cool-japan/oxiblas) -- Pure Rust BLAS
- [OxiFFT](https://github.com/cool-japan/oxifft) -- Pure Rust FFT

## Acknowledgments

- Inspired by [Lean 4](https://github.com/leanprover/lean4)
- `oxilean-tui`: Inspired by [lean-tui](https://codeberg.org/wvhulle/lean-tui) (MIT); no code of lean-tui is used.
- Built by [COOLJAPAN OU (Team KitaSan)](https://github.com/cool-japan)

---

**v0.2.0** (unreleased) | Under active development
