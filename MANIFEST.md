# Verify the Proof, Not the Author.

### A Manifesto for Formal Verification in the Age of AI

Formal verification was invented for one radical reason: **to replace social trust with mathematical certainty.**

You do not need to trust the reputation of a mathematician, the pedigree of an institution, or the process by which a proof was discovered. You only need to trust a small, auditable kernel. If the kernel accepts the term, the proof stands. If it rejects the term, it falls.

Yet today, the formal verification ecosystem is caught in an irony of its own making.

As Large Language Models and autonomous reasoning agents begin generating proofs, specifications, and systems code, legacy open-source communities are retreating into social gatekeeping—banning AI-assisted contributions, policing authorship, and defending workflows designed for human typing speeds and human review bandwidth.

We believe that posture is on the wrong side of history.

**The future of formal verification does not belong to craft guilds. It belongs to infrastructure.**

---

## Why a Proof Needs a Second Checker

Traditional proof assistants were engineered as interactive workbenches for human mathematicians. They rely on heavy C++ runtimes, stateful build toolchains, and unbounded resource behavior that work well on a researcher's laptop—but are a burden where a finished proof only has to be audited.

When you audit a proof that someone else—or something else—wrote, check it again on every change in CI, or check it on a machine without a network, the bottleneck is no longer human ergonomics. The bottleneck is the verifier itself:

* **Heavyweight runtimes** inflate container footprints and are hard to carry to an air-gapped machine.
* **Unbounded reduction** turns adversarial or malformed inputs into hung jobs and OOM crashes.
* **Opaque, editor-centric feedback** leaves an auditor without a report to keep, compare, and reproduce.

An independent audit requires an independent, auditable checker.

---

## The OxiLean Principles

OxiLean is built from the ground up in **Pure Rust**—with zero C/C++ dependencies—to serve as an embeddable checker for independent proof audits. Our architecture rests on four non-negotiable rules:

### 1. Minimal, Zero-Dependency TCB
Trust should be small enough to audit and portable enough to run anywhere. OxiLean's Trusted Computing Base (`oxilean-kernel` and `oxilean-export`) is pure Rust with **zero external runtime dependencies**. No C++ glue, no hidden FFI boundaries, and full compilation to **WebAssembly**—so the exact same kernel runs on a CI server, on an air-gapped machine, or inside a browser tab.

### 2. Bounded, Deterministic Execution (Three-Bucket Semantics)
An audit cannot afford a verifier that hangs, crashes, or silently cuts corners. Every declaration checked by OxiLean lands in one of three strict buckets: **`verified`**, **`unsupported`**, or **`rejected`**. Work-based fuel budgets and strict timeouts are there so that pathological inputs end as `unsupported`, by name, rather than stalling the run.

### 3. Zero-Install, Everywhere-Deployable
Verification should not require installing a gigabyte-scale toolchain just to check a single proof. Whether invoked via CLI, embedded as a Rust crate, run as a step in CI, or executed zero-install in the browser via WASM, OxiLean gives its verdicts in the same three buckets.

### 4. Verification-Gated Open Source
We explicitly **welcome contributions authored by humans, LLMs, and hybrid agentic workflows alike.** We do not ask *who*—or *what*—wrote a patch. We ask whether it passes the gate. Every change to the core is judged by relentless automated verification: independent differential testing, tens of thousands of adversarial proof mutations, strict compiler invariants, and zero-tolerance soundness checks.

---

## Let the Kernel Decide

History does not reward communities that reject the tools of the next era to protect the habits of the last one.

We are building the verification engine for a world where more and more proofs are written with the help of machines—and where truth is decided not by who holds the commit bit, but by an independent, auditable, Pure Rust kernel.

**Write it by hand. Generate it with an LLM.**
**Bring the proof. The kernel will judge.**