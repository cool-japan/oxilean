# oxilean-verify-wasm — *Kernel in a Tab*

WebAssembly bindings for [`oxilean-verify`](../oxilean-verify), the independent
Pure-Rust Lean 4 proof checker. This crate exists **only** to run the checker in
a browser tab: a static page reads a dropped `lean4export` `.ndjson`/`.export`
file in slices, streams each slice in, and gets one verdict per declaration back
— **verified**, **unsupported**, or **rejected** (the three buckets of the
engineering brief §7, kept strictly separate). Nothing is uploaded; the bytes
never leave the page's WebAssembly memory.

> **Security.** A build of a version up to 0.1.7 can report a wrong declaration as verified. Until 0.1.8 the
> build committed in `web/verify-demo/pkg/` was of 0.1.4: do not rely on a copy of it. Build from 0.1.8 or
> later. The faults are listed under *Security* for 0.1.8 in the workspace's `CHANGELOG.md`.

## The dependency closure is the product

The entire runtime dependency closure a reviewer must trust is:

| crate | role |
|---|---|
| `oxilean-kernel` | the trusted computing base — zero external deps, no `unsafe` |
| `oxilean-export` | the `lean4export` NDJSON reader + replay |
| `oxilean-verify` | the reusable streaming verify engine |
| `wasm-bindgen`, `js-sys` | JS glue codegen + the per-decl callback bridge |

`wasm-bindgen` is **not** feature-gated: this crate has no non-wasm build, so
dead-code elimination cannot strip the exports (the 0.1.2 "DCE ate the crate"
regression class is structurally impossible for this artifact).

`#![forbid(unsafe_code)]`.

## The strength it states

A file written by LeanExport (Lean's bundled `bin/leanexport`, or lean4export)
shares terms by `Expr.eqv`, so a record of a constant the kernel makes itself
(a recursor, a constructor, a quotient primitive) can carry the binder names of
another occurrence of the same term. The session holds such records against
the kernel's own constants at `Sharing::Eqv` — up to binder names and infos,
the strength of Lean's own replay and the native tool's default — and states
it (`PAGE_SHARING`, passed to `oxilean_verify::engine::verify_stream_inspect_with`)
instead of relying on a default. The kernel installs its own constants, never
the record's. The committed fixture `QuotPartialApp` gives 66 · 0 · 0 in the
page's call (39 · 0 · 27 at `Sharing::Equal`); both are native tests of this
crate.

## Two limits the native tool does not have

The kernel is recursive: a reduction nested inside another, and every level of
a term it walks, holds a frame of the native stack. The native tool runs on a
thread whose stack it chooses (512 MiB). A browser gives a module about a
megabyte, which can be neither enlarged nor measured, and running out of it is
an exception thrown through the module, not a verdict. This build therefore
sets two limits on the kernel:

| limit | value | over it, a declaration is `unsupported` with |
|---|---|---|
| reductions nested inside one another | 256 (`reduction_nesting_limit()`) | `resource limit exceeded: reduction depth or step limit` |
| depth of a term | 512 (`term_depth_limit()`) | `resource limit exceeded: term depth` |

Both are deterministic and neither is ever a rejection. Lean core `Init` of
v4.32.0-rc1 (57,277 declarations) and a Mathlib slice exported by Lean 4.37
(28,524 declarations) replay under them with the verdicts of the native tool,
declaration for declaration. Of `Init` of
v4.37.0-rc1, 67,290 of 67,292 declarations are verified: one theorem
(`String.fromUTF8Lossy_surrogate_append`) rests on a proof term more than 512
levels deep, and both are `unsupported` here.
What they cost: a proof that evaluates a structural recursion more than about
250 steps deep, or mentions a term more than 512 levels deep (a list literal
of more than about 500 elements), is `unsupported` here and checked by the
native tool. Sizing, measured under node 26 (V8, 984 KB of stack, as in
Chrome): 0.80 KB per nested reduction, 0.86 KB per level of a term being
compared; the deepest combinations the limits allow ran in 312 KB. See
`docs/VERIFY.md`.

## Artifact

The 0.1.8 build in `web/verify-demo/pkg/` is 230,040 B gzip -9
(602,823 B raw) with 41 exports. The 0.1.4 build (wasm-pack 0.15.0,
wasm-bindgen 0.2.130, wasm-opt 126) was 168,785 B (427,914 B raw) with 41. This crate
enables the kernel's `term-depth` feature for `wasm32` only (a native build of
the workspace does not pick it up through this crate). 509 SLOC in one source
file (tokei, 2026-12-31); 6 tests (since 0.2.0; 4 before), two of them the
page's own engine call on a committed fixture; one more, ignored, writes the
page's verdicts by name for export files you give it. Rust version: 1.89+.

## Build

```bash
wasm-pack build crates/oxilean-verify-wasm --release --target web \
  --out-dir pkg --out-name oxilean_verify
```

The npm package name is `@cooljapan/oxilean-verify` (see `Cargo.toml`
`[package.metadata.wasm-pack]`). Nothing is published from CI.

## JS API

```js
import init, { VerifySession, LimitsPreset } from "./pkg/oxilean_verify.js";
await init();

const session = new VerifySession(LimitsPreset.Default);
session.push_chunk(textSliceOfTheFile);   // once per File slice, in order
// ...
const summary = session.finish((decl) => {
  // decl.name, decl.kind, decl.verdict ("verified"|"unsupported"|"rejected"),
  // decl.detail (feature or reason), decl.ms
}, "Mathlib.Something.export");

// summary.verified · summary.unsupported · summary.rejected · summary.total
// summary.pins_json — the deterministic JSON report, built in the page
```

`reduction_nesting_limit()` and `term_depth_limit()` return the two limits of
the section above, for a page that wants to show them.

Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.
