# OxiLean Frequently Asked Questions

Answers to common questions about OxiLean.

## Table of Contents

1. [General Questions](#general-questions)
2. [Lean 4 Compatibility](#lean-4-compatibility)
3. [Performance Characteristics](#performance-characteristics)
4. [Kernel Soundness](#kernel-soundness)
5. [Comparison with Other Provers](#comparison-with-other-provers)
6. [WASM Support](#wasm-support)
7. [IDE Integration](#ide-integration)
8. [Advanced Topics](#advanced-topics)

---

## General Questions

### Q: What is OxiLean?

A: OxiLean is a pure Rust implementation of an Interactive Theorem Prover (ITP) based on the Calculus of Inductive Constructions (CiC). It's designed to be:

- **Memory-safe** -- Written in Rust with no unsafe code in the kernel
- **Zero-dependency** -- Trusted Computing Base has zero external dependencies
- **WASM-first** -- Can run entirely in the browser via oxilean-wasm bindings
- **Cargo-integrated** -- Proof libraries can be distributed as Rust crates

### Q: Why another theorem prover?

A: OxiLean fills several niches:

1. **Pure Rust** -- 1,600,443 SLOC across 21 crates, all in Rust with no C/Fortran dependencies
2. **Rust integration** -- Proofs as first-class Cargo items
3. **WASM capability** -- Run proofs in browsers via oxilean-wasm bindings
4. **Pedagogical** -- Clear, auditable design for learning ITP implementation

### Q: Is OxiLean production-ready?

A: OxiLean (latest release 0.1.8; 0.2.0 is in development) has these parts; what the elaborator does not do yet is listed in the [README](../README.md#what-oxilean-elaborates-today):

- Type checker and kernel (134,422 SLOC in `src/`)
- Lexer and parser (oxilean-parse)
- Elaborator (oxilean-elab)
- Tactic framework with 20+ tactics implemented
- Standard library (443K SLOC, oxilean-std)
- WASM bindings (oxilean-wasm)
- Code generation (oxilean-codegen)
- Build system (oxilean-build)
- Linter (oxilean-lint)
- Metaprogramming support (oxilean-meta)
- CLI (oxilean-cli)

OxiLean is suitable for educational and research use. Mathlib4 syntax compatibility stands at 99.4% (271,400 of 272,981 declarations parsed OK after normalization across 8,861 Mathlib4 source files, Mathlib4 commit `a855d08be9`; this is a **parse** number, not a verification number), and 320 tests on hand-adapted Mathlib4 theorems check that they parse (22 of them also that they elaborate). Neither is proof checking: tactic proofs build no proof terms yet, so the kernel does not check them (see the README section "What OxiLean elaborates today").

### Q: Can I use OxiLean for real proofs?

A: Yes, for educational and research purposes. OxiLean supports:

- **Educational proofs** -- Learning formal verification
- **Research** -- Experimenting with ITP design
- **Theorem proving** -- 320 tests on hand-adapted Mathlib4 theorems (parse; 22 also elaborated; tactic proofs build no proof terms yet); 99.4% of 272,981 Mathlib4 declarations parse after normalization (parse, not verification)
- **Formalization projects** -- Standard library with 443K SLOC

### Q: What's the difference between OxiLean and Lean 4?

OxiLean is NOT a Lean fork. Key differences:

| Aspect | OxiLean | Lean 4 |
|--------|---------|--------|
| Kernel deps | 0 | 200+ |
| SLOC (kernel) | 134K | 50,000+ |
| Total SLOC | 1,600,443 | N/A |
| Target platforms | WASM, Native | Native |
| Tactic system | 20+ tactics | Complex |
| Standard library | 443K SLOC | 10,000+ items |
| Mathlib4 compat | 99.4% parse (272,981 decls) | Native |

OxiLean's design is inspired by Lean 4, but diverges significantly for portability.

### Q: Is OxiLean a fork of Coq?

A: No. OxiLean is a separate implementation in Rust, with parts ported from Lean 4. However, it shares:

- **Theory** -- Both implement variants of CiC
- **Inspiration** -- Both have similar design philosophies
- **Ecosystem** -- Both support tactics and modules

### Q: Can I import Lean proofs into OxiLean?

A: **Not directly.** You would need to:

1. Manually translate Lean syntax to OxiLean syntax
2. Use an automated translator (not yet built)
3. Export Lean to a standard format (LEX, not yet standardized)

The proof *content* could transfer, but requires rewriting.

---

## Lean 4 Compatibility

### Q: Can I run Lean 4 code in OxiLean?

A: **Not as-is.** However, many proofs can be ported with manual effort:

```lean
-- Lean 4
theorem add_comm : forall n m : Nat, n + m = m + n := by omega

-- Can be ported to OxiLean as:
theorem add_comm : forall n m : Nat, n + m = m + n := by
  intro n m
  omega
```

Key porting considerations:

1. **Syntax differences** -- Use OxiLean's surface syntax
2. **Tactic differences** -- OxiLean has 20+ tactics implemented
3. **Library differences** -- Standard library differs
4. **Universe polymorphism** -- OxiLean uses simpler universe system

### Q: What is OxiLean's Lean 4 compatibility status?

A: OxiLean achieves high compatibility with Lean 4:

- Core CiC theory -- complete
- Tactics -- 20+ implemented
- Pattern matching -- complete
- Type classes -- complete
- Module system -- complete
- Elaboration system -- complete
- Mathlib4 declarations -- 99.4% parse compatibility (271,400/272,981 after normalization; parse, not verification)
- Curated theorems -- 320 tests on hand-adapted Mathlib4 theorems (parse; 22 also elaborated)

### Q: Can I use OxiLean libraries in Lean 4?

A: **No direct support**, but potential export formats:

1. **Proof certificates** -- Export proofs in a neutral format
2. **Kernel import** -- Lean 4 could import verified terms
3. **Explicit translation** -- Hand-translate definitions

---

## Performance Characteristics

### Q: How fast is OxiLean?

OxiLean performance depends on proof complexity:

| Task | Time | Notes |
|------|------|-------|
| Simple proof | <1ms | `trivial`, `rfl` |
| Arithmetic (omega) | 1-10ms | Small problems |
| Induction | 10-100ms | Linear depth |
| Simplification (simp) | 10-500ms | Depends on lemmas |
| Large proofs | 1-10s | Complex elaboration |

**Benchmarking:**

```bash
oxilean check --profile myproof.oxilean
# Shows timing breakdown
```

### Q: Why is OxiLean slower than Lean 4?

Main reasons:

1. **Less optimization** -- Lean has years of performance work
2. **Simpler kernel** -- Less aggressive reduction
3. **Pure Rust** -- No LLVM/C optimization
4. **No caching** -- Fresh evaluation each run

Performance improvements planned:

- Memoization in reduction
- Faster unification
- Better tactic evaluation
- Kernel-level optimizations

### Q: Can OxiLean scale to large formalizations?

Currently: **Small to medium proofs** (< 10K lines)

Future improvements needed:

1. **Incremental checking** -- Check only changed definitions
2. **Parallel proofs** -- Use Rust's parallelism
3. **Smart caching** -- Remember intermediate results
4. **Module boundaries** -- Separate compilation

Expected capacity at scale:

- 100K lines of proofs -- with incremental checking
- 1M lines -- with parallel checking + caching
- 10M lines -- requires architectural changes

### Q: How does WASM performance compare?

WASM execution in browsers:

- **Time overhead** -- 10-50% vs native (depends on browser)
- **Memory overhead** -- 2-5x for WASM runtime
- **Startup time** -- 0.5-2s for module loading

Optimizations:

- Compile to WebAssembly optimized format
- Use `wasm-opt` for binary size
- Lazy load standard library
- Cache compiled module

### Q: Should I use OxiLean or Lean 4?

**Use Lean 4 if:**
- You need a large, mature ecosystem
- You need advanced tactics beyond OxiLean's set
- You're doing large-scale formalization
- You need professional community support

**Use OxiLean if:**
- You want to understand ITP internals
- You need WASM deployment
- You prefer pure Rust with zero C/Fortran dependencies
- You're doing educational or research projects
- You want minimal dependencies

---

## Kernel Soundness

### Q: How sound is OxiLean's kernel?

It is not proved sound, and it has had soundness faults: versions up to 0.1.7 accept wrong declarations, closed
proofs of false statements without an axiom among them. 0.1.8 repairs the faults known at its release (see
*Security* in [CHANGELOG.md](../CHANGELOG.md)). What the kernel is built to give:

1. **Type correctness** -- If a term typechecks, it has the declared type
2. **No false proofs** -- No proof of `False` without an axiom
3. **No undefined behavior** -- No `unsafe` code in kernel
4. **Deterministic** -- Same input and same limits, same output, unless a wall-clock deadline is set

**What stands behind it:**

OxiLean does NOT have formal proofs of soundness (unlike some ITPs). Points 1 and 2 rest on:

1. **Code review** -- The kernel can be read; it has no external dependency
2. **Testing** -- The test suite with its wrong proofs that must stay rejected, and comparison runs against Lean's own kernel and lean4lean
3. **Design** -- Standard CiC implementation

None of these is a proof. If a result matters, let a second kernel check it too.

### Q: What can break OxiLean's soundness?

**Cannot break soundness:**
- Parser bugs -- only cause parse errors
- Elaborator bugs -- only cause elaboration failure
- Tactic bugs -- only cause tactic failure
- Library bugs -- unsoundness won't propagate through kernel

**Can break soundness:**
- Kernel bugs -- core issue
- Unsound axioms -- user-added (user's responsibility)
- Unsafe code in kernel -- doesn't exist per `#![forbid(unsafe_code)]`

### Q: Can I add axioms?

Yes, but carefully:

```oxilean
-- Safe axiom: Classical logic
axiom excluded_middle : forall (p : Prop), p \/ ~p

-- Unsafe axiom: Breaks soundness
-- axiom false : False  -- Don't do this!

-- Combination axiom: can lead to contradiction
axiom magic : forall a : Type, a
-- This is unsound and will compile, but that's your fault
```

**Best practices:**
1. Document all axioms
2. Minimize axiom count
3. Verify axiom consistency
4. Use standard axioms (classical logic, function extensionality)

### Q: How does OxiLean handle universe levels?

OxiLean implements:

1. **Universe hierarchy** -- Prop : Type 0 : Type 1 : ...
2. **Universe polymorphism** -- Functions over universe levels
3. **Universe unification** -- Solver for universe constraints
4. **IMax** -- Impredicative universe multiplication

**Soundness implications:**

- **Type safety** -- Cannot apply Type n to Type m rules incorrectly
- **Consistency** -- Universe hierarchy prevents self-application paradoxes
- **Predicativity** -- Prop is impredicative; Type u is predicative

### Q: What about proof irrelevance?

OxiLean implements **proof irrelevance** for Prop:

```oxilean
-- Any two proofs of P are equal (P : Prop)
theorem proof_irrel : forall (p q : P), p = q := ...

-- False for Type:
-- theorem type_irrel : forall (x y : Type), x = y := ...  -- WRONG
```

This is sound because:

1. **Prop is definitional** -- Proofs don't affect computation
2. **Values matter** -- Two proofs of a type are distinct

---

## Comparison with Other Provers

### Q: How does OxiLean compare to Coq?

| Feature | OxiLean | Coq |
|---------|---------|-----|
| Logic | CiC | CiC |
| Kernel SLOC | 134K | 50K |
| Tactics | 20+ | ~200 |
| Library size | 443K SLOC | 10K+ items |
| WASM support | Native (oxilean-wasm) | Requires port |
| Learning curve | Easier | Harder |
| Production use | Education/Research | Yes |
| Performance | Moderate | Excellent |

### Q: How does OxiLean compare to Agda?

| Feature | OxiLean | Agda |
|---------|---------|------|
| Logic | CiC | MLTT + axioms |
| Dependent types | Yes | Yes (stronger) |
| Termination checking | Yes | Yes (more flexible) |
| Proof mode | Tactics | Mixed |
| WASM support | Yes | No |
| Learning curve | Medium | Hard |

### Q: How does OxiLean compare to Isabelle?

| Feature | OxiLean | Isabelle |
|---------|---------|----------|
| Logic | CiC | HOL |
| Automation | Limited | Excellent |
| Proof language | OxiLean syntax | Isar |
| Dependency count | 0 | Many |
| Performance | Good | Excellent |
| Production proofs | Education/Research | Yes |
| Beginner friendly | Yes | No |

### Q: Should I learn OxiLean or Lean 4?

**Lean 4 is better if:**
- You want to do large-scale formalization
- You need an active community
- You want professional support
- You're learning theorem proving

**OxiLean is better if:**
- You want to understand ITP design
- You prefer minimal dependencies
- You need WASM deployment
- You're curious about Rust
- You want a pure Rust, zero C/Fortran dependency toolchain

**Recommendation:** Learn Lean 4 for practical skills, study OxiLean to understand implementation.

---

## WASM Support

### Q: Can OxiLean run in a browser?

**Yes.** The oxilean-wasm crate is published on npm as
[`@cooljapan/oxilean`](https://www.npmjs.com/package/@cooljapan/oxilean)
(`npm install @cooljapan/oxilean`). Its `WasmOxiLean` class provides:

- `check()` -- Parse, elaborate and kernel-check each declaration in the prelude environment, as `oxilean check` does
- `checkIncremental()` -- Re-examine only the declarations whose text changed since the last call; the examination is textual (`sorry`, a missing body, ...), it does not elaborate
- `repl()` -- Interactive read-eval-print loop
- `completions()` -- Code completion suggestions
- `hoverInfo()` -- Hover text at a position
- `format()` -- Code formatting

```typescript
import { WasmOxiLean } from '@cooljapan/oxilean';

const ox = new WasmOxiLean();
const result = ox.check('theorem t : True := trivial');
console.log(result.success, result.declarations, result.warnings);
ox.free();
```

The package is the wasm-pack `bundler` build (webpack, Vite and other bundlers).
To check Lean proofs in a browser, see Kernel in a Tab in the
[README](../README.md#kernel-in-a-tab-wasm-225-kb-gzip).

### Q: What does WASM OxiLean enable?

1. **Online IDE** -- Prove theorems in browser
2. **Interactive tutorials** -- No installation needed
3. **Collaborative proofs** -- Real-time shared proving
4. **Educational platform** -- Browser-based learning
5. **Lightweight verification** -- For client-side validation

### Q: What's the WASM binary size?

- **npm package** (`oxilean-wasm`: parser and elaborator) -- about 2 MB, about 0.6 MB gzipped
- **Kernel in a Tab** (`oxilean-verify-wasm`: kernel, export reader and checker) -- about 600 KB, about 225 KB gzipped

### Q: Can I use OxiLean via a service?

Potential deployment options:

1. **Cloud service** -- oxilean.cloud or similar
2. **API** -- REST/gRPC interface
3. **IDE plugin** -- VS Code, Vim integration via LSP

---

## IDE Integration

### Q: Does OxiLean have LSP support?

**Yes.** `oxilean lsp` (also `oxilean serve` and `oxilean --lsp`) is a language server on
stdio. Every open file is elaborated by the same frontend as `oxilean check`, again after each
change, and every range is in LSP units (0-based lines, UTF-16 columns). It provides:

- diagnostics from the parser, the elaborator, the tactics and the kernel, with real ranges;
- hover with the type of the term, binder or name under the cursor (the expected type too when
  it differs, or why the term was not elaborated), else the tactic state (goals before and
  after the step under the cursor), else the help of the keyword under the cursor;
- go to definition, references and document highlights from the elaborator's term information:
  a local is found by its binder (a local that shadows another is a different symbol), a
  constant of the same file by its declared name; nothing is guessed from the spelling;
- completion, signature help, document and workspace symbols, formatting, code actions,
  semantic tokens and inlay hints;
- `oxilean/plainGoal` (the result shape of Lean's `$/lean/plainGoal`: `{rendered, goals}`, or
  `null` outside a tactic proof, and where the goals are not known: after a step that failed or
  did not run, also when the cursor selects several runs of one step and one of them failed) and `oxilean/tacticState` (the selected steps with their goals
  before and after and the diff between them);
- the notification `oxilean/cursorMoved {textDocument: {uri}, position}`;
- an infoview side channel for `oxilean-tui --attach`: every server writes its own discovery
  record with the editor's workspace folders (in `$OXILEAN_INFOVIEW_DIR`, else the per-user
  runtime directory; `--infoview-dir DIR` sets it, `--no-infoview` turns the side channel off)
  and sends the goals at the editor's cursor to every attached client. The cursor comes from `oxilean/cursorMoved` and from the positions of
  hover, document highlight, completion, code action and goal requests. The side channel is a
  Unix socket only you can open; where it cannot be (a socket path that is too long, a system
  without Unix sockets) the server falls back to TCP on 127.0.0.1 and tells you so in the
  editor, and a TCP client must present the secret of the discovery record (`oxilean-tui`
  does). An attached client can ask the editor to show only open documents and files of the
  workspace folders.

### Q: Can I use OxiLean in VS Code?

**Yes.** The extension in `crates/oxilean-cli/src/lsp/editor/vscode/` starts `oxilean lsp`
and sends the cursor to the server on every selection change (debounced). Its settings:

```json
{
  "oxilean.serverPath": "oxilean",
  "oxilean.serverArgs": ["lsp"],
  "oxilean.maxDiagnostics": 100,
  "oxilean.checkOnSave": true,
  "oxilean.semanticTokens": true,
  "oxilean.inlayHints": true,
  "oxilean.infoview.cursorEvents": true,
  "oxilean.infoview.debounceMs": 100
}
```

### Q: What about Vim/Neovim?

Neovim 0.11 or later, with the cursor sent to the server so that `oxilean-tui --attach`
follows the editor:

```lua
vim.filetype.add({ extension = { oxilean = 'oxilean' } })

vim.lsp.config('oxilean', {
  cmd = { 'oxilean', 'lsp' },
  filetypes = { 'lean', 'oxilean' },
  root_markers = { 'lakefile.lean', 'lakefile.toml', '.git' },
})
vim.lsp.enable('oxilean')

-- Send the cursor (debounced, 100 ms) as `oxilean/cursorMoved`.
local cursor_timer = vim.uv.new_timer()
vim.api.nvim_create_autocmd({ 'CursorMoved', 'CursorMovedI' }, {
  pattern = { '*.lean', '*.oxilean' },
  callback = function(args)
    local client = vim.lsp.get_clients({ bufnr = args.buf, name = 'oxilean' })[1]
    if not client then
      return
    end
    local params = vim.lsp.util.make_position_params(0, client.offset_encoding)
    cursor_timer:stop()
    cursor_timer:start(100, 0, vim.schedule_wrap(function()
      client:notify('oxilean/cursorMoved', params)
    end))
  end,
})
```

Then run `oxilean-tui --attach` in another terminal. Without the autocommand the infoview still
follows hover, document highlight and completion requests.

Vim with vim-lsp:

```vim
call lsp#register_server({
    \ 'name': 'oxilean',
    \ 'cmd': ['oxilean', 'lsp'],
    \ 'allowlist': ['lean', 'oxilean'],
    \ })
```

### Q: I have several editor windows open. Which one does `oxilean-tui --attach` follow?

Each window starts its own `oxilean lsp`, and each server writes its own discovery record with
the window's workspace folders. `oxilean-tui --attach` follows:

1. the server named by `--server PID` or `--workspace PATH`;
2. otherwise the server whose workspace folders contain the terminal's current directory (the
   most specific folder wins);
3. otherwise the only server running;
4. otherwise it shows a selector (workspace folder, file in focus, editor, process id, age);
   `s` reopens it at any time.

So start one `oxilean-tui --attach` per window, each in its project folder.
`oxilean-tui --list-servers` (or `--list-servers --json`) prints the servers, live and stale,
and the one `--attach` would follow from the current directory. When the followed window closes,
the TUI says it waits for a new server on the same folder and follows it when the window comes
back; it does not jump to another window's server. Records of servers that crashed are skipped
by the TUI and removed by the next `oxilean lsp` that starts.

### Q: Can I debug proofs?

There is no `oxilean debug` command. To follow a proof step by step, use the terminal infoview
[`oxilean-tui`](../crates/oxilean-tui/README.md):

- every tactic step with its goals before and after and the diff between them (modes 1-3);
  `n` / `p` move the cursor to the next / previous step;
- the step that failed and its message, and the named outcome `unsupported tactic: X` for a
  tactic OxiLean does not run;
- the time of every step (`m`);
- `oxilean-tui FILE --line N --col M` standalone, or `oxilean-tui --attach` beside `oxilean lsp`
  in your editor.

```bash
oxilean-tui MyProof.lean --line 42 --col 3
```

What OxiLean's elaborator runs today, and where its goals differ from Lean's, is listed in
the README section "What OxiLean elaborates today".

---

## Advanced Topics

### Q: How do I contribute to OxiLean?

OxiLean welcomes contributions:

1. **Report bugs** -- Use GitHub issues
2. **Submit patches** -- Pull requests welcome
3. **Write documentation** -- Help improve guides
4. **Add examples** -- Contribute formalized proofs
5. **Optimize code** -- Performance improvements

See [CONTRIBUTING.md](../CONTRIBUTING.md) for details.

### Q: Can I embed OxiLean in my project?

Yes! OxiLean is designed for embedding:

```toml
[dependencies]
oxilean-kernel = "0.1"
```

```rust
use oxilean_kernel::{Environment, Expr, Level, Name};

let mut env = Environment::new();
let ty = Expr::Sort(Level::zero()); // Prop
// ... type check expressions against env
```

### Q: How is OxiLean licensed?

OxiLean is licensed under **Apache 2.0**.

### Q: Can I use OxiLean for formal verification?

**Yes**, for educational and research purposes. OxiLean provides:

1. **Kernel** -- CiC implementation with 134K SLOC (see [Kernel Soundness](#kernel-soundness) for what a verdict is worth)
2. **Tactic framework** -- 20+ tactics for proof construction
3. **Standard library** -- 443K SLOC of formalized mathematics
4. **Mathlib4 compatibility** -- 99.4% parse compatibility (271,400/272,981 declarations after normalization; a parse number, not verification)

For industrial-grade formal verification, Lean 4 or Coq remain more established choices.

### Q: How does universe polymorphism work?

OxiLean implements universe variables and constraints:

```oxilean
universe u v

def map {a : Sort u} {b : Sort v} (f : a -> b) : List a -> List b :=
  sorry

-- Uses constraints: u+1 <= v if needed
```

The system automatically:

1. **Generates constraints** -- From type checking
2. **Solves constraints** -- Finds consistent assignments
3. **Produces universe expressions** -- Complex level terms

### Q: What's the IMax operator?

IMax (implicit max) ensures impredicativity:

```
IMax(Prop, u) = Prop    -- stays at Prop
IMax(Type u, Type v) = Type (max u v)
```

This ensures:

- `Prop -> Prop : Prop` (impredicative)
- `Type 0 -> Type 0 : Type 1` (predicative)

### Q: How does proof search work?

OxiLean supports proof search with:

1. **Hint databases** -- Lemmas to try
2. **Backtracking** -- Try alternatives
3. **Depth limiting** -- Prevent infinite search
4. **Timeout** -- Stop after time limit

Example:

```oxilean
theorem something : goal := by
  auto                    -- Try automatic proof search
  auto [lemma1, lemma2]   -- With specific lemmas
  auto using hint_db      -- Using hint database
```

### Q: Can I define custom tactics?

Yes. OxiLean supports custom tactic definitions:

```oxilean
tactic my_simp : goal -> option goal :=
  fun g => ... -- tactic implementation

theorem test : P := by
  my_simp
```

### Q: What about metaprogramming?

OxiLean supports metaprogramming via the oxilean-meta crate:

1. **Macros** -- Generate code
2. **Tactic combinators** -- Build tactics from tactics
3. **Reflection** -- Manipulate expressions
4. **Elaborator hooks** -- Custom elaboration

---

## Getting Help

### Where can I get help?

1. **Documentation** -- Read guides in `/docs`
2. **Examples** -- Study `EXAMPLES.md`
3. **GitHub Issues** -- Ask questions on GitHub
4. **Discussion Forum** -- (Coming soon)
5. **Discord** -- (To be created)

### How do I report bugs?

1. Open GitHub issue with:
   - **Title** -- Clear description
   - **Minimal example** -- Reproduces issue
   - **Expected vs actual** -- What went wrong
   - **OxiLean version** -- Output of `oxilean --version`

### Where's the best place to learn?

1. Start with **TUTORIAL.md** -- Guided lessons
2. Read **USER_GUIDE.md** -- Complete reference
3. Study **EXAMPLES.md** -- Working code
4. Browse **source code** -- Understand implementation

---

**Last updated:** December 2026
**OxiLean version:** 0.2.0 (unreleased)
**Status:** All phases complete
