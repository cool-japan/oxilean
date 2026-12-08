# oxilean-elab

[![Crates.io](https://img.shields.io/crates/v/oxilean-elab.svg)](https://crates.io/crates/oxilean-elab)
[![Docs.rs](https://docs.rs/oxilean-elab/badge.svg)](https://docs.rs/oxilean-elab)

> **Elaborator for the OxiLean theorem prover**

The elaborator translates surface syntax (from the parser) into kernel-checked terms. It handles type inference, implicit argument insertion, unification, pattern match compilation, and tactic execution. This crate is **untrusted** -- the kernel independently verifies all produced terms.

118,016 SLOC -- elaboration pipeline (570 source files, 3,631 tests passing); what it elaborates today, and what not, is listed in the root README's section "What OxiLean elaborates today".

## Architecture

```
Surface AST (from oxilean-parse)
    |
    v
+------------------------------------------+
|              Elaborator                   |
|                                           |
|  +---------------+    +---------------+   |
|  |  Meta-vars    |<---|  Unification  |   |
|  | (metavar.rs)  |    |  (unify.rs)   |   |
|  +------+--------+    +-------+-------+   |
|         |                     |           |
|  +------v---------------------v------+    |
|  |    Expression Elaboration         |    |
|  |      (elab_expr.rs)               |    |
|  +------+----------------------------+    |
|         |                                 |
|  +------v----------------------------+    |
|  |    Declaration Elaboration        |    |
|  |      (elab_decl.rs)               |    |
|  +------+----------------------------+    |
|         |                                 |
|  +------v----------------------------+    |
|  |       Tactic Engine               |    |
|  |     (tactic/mod.rs)               |    |
|  +-----------------------------------+    |
+------------------------------------------+
    |
    v
Kernel Expr terms -> sent to oxilean-kernel for verification
```

## Module Overview

| Module | Status | Description |
|--------|--------|-------------|
| `metavar` | Implemented | Metavariable context and assignment tracking |
| `unify`, `solver` | Implemented | Higher-order unification and constraint solving |
| `elab_expr`, `elaborate` | Implemented | Expression elaboration |
| `elab_decl`, `command_elab` | Implemented | Declaration and command elaboration |
| `pattern_match`, `equation`, `mutual` | Implemented | Pattern match compilation, equations, mutual recursion |
| `tactic`, `tactic_auto`, `metaprog` | Implemented | Tactic engine, core tactics, auto search, user-defined tactics |
| `meta_bridge` | Implemented | Bridge to the `oxilean-meta` tactic implementations (omega, polyrith, cc, simp, ...) |
| `typeclass`, `instance`, `coercion`, `derive` | Implemented | Type classes, instances, coercions, `deriving` |
| `frontend` | Implemented | One source text to checked declarations: `elaborate_source` (used by `oxilean check`, the LSP, `oxilake check`, the build executor and the WASM `check`) and the prelude environment |

## Frontend

`frontend::elaborate_source(source, &mut env, &FrontendOptions) -> FileElab` parses every
command of a source (with `Parser::from_source`, so notation applies to the rest of the file),
elaborates it, kernel-checks it and adds it to `env`. Per command it records the name, kind,
span (characters, UTF-8 bytes and an LSP range), elaborated type, status (`Checked`,
`ElabError`, `Unsupported`, `KernelError`, ...), the tactic blocks written in it and the time
taken. `ElabError` is the input's error (Lean rejects it too: "Unknown identifier", "Invalid
field", a type mismatch); valid Lean that needs a construct OxiLean does not elaborate yet is
`Unsupported`, with a sentence naming the construct (`elaborate::missing_core`: a notation
whose type class the prelude lacks, a constant of Lean's library, a declaration of the file
OxiLean did not elaborate, an auto-bound implicit argument of the header); no message shows a
`Debug` rendering. A declaration whose statement failed is not traced and shows no goal; a
header with several errors reports each (`frontend::recover`), as Lean does for each unknown
field of `gk11_unknown_field`. Diagnostics carry the range of the expression an elaboration error came from when the
elaborator knows it (`elaborate_decl_located`), else the command's range. The info tree has
one `CommandInfo` per command at its byte range. The function reads no file.

With `FrontendOptions::trace_tactics` (on by default; off for the legacy pipelines) every
command's `by` blocks are run by the traced tactic evaluator (`elaborate_decl_traced`, see
[Traced tactic steps](#traced-tactic-steps)) and the command gets a `trace: Option<DeclTrace>`.
A failing step and a block left with unsolved goals become diagnostics at the step's range
(`DiagnosticCause::Tactic(TacticDiagnostic)`: step index, written path, tactic name, error);
the declaration's own "has tactic errors" error is then not reported again. Each step is a
`TacticInfo` node (goals before and after, `GoalInfo::view` the rendered goal) under the
command's `CommandInfo`, nested as the steps are; `info_tree::query_at` lists the innermost
node first and `hover_info` shows the innermost tactic's goals. `frontend::steps_at_byte(decl,
byte)` gives the steps whose range holds a byte offset (innermost last) and
`frontend::unsupported_steps(trace)` counts the steps that are the named outcome `unsupported
tactic: <name>`.

With `FrontendOptions::term_info` (off by default; the language server and the infoview sessions
of `oxilean lsp` turn it on) the info tree also holds what Lean's info tree holds for terms
(`info_tree::terms`, recorded by `elaborate::term_info` through the builder on `ElabContext`):
a `TermInfo` per elaborated term (byte range, expression, type, expected type, local context,
and the expression and types printed by the goal printer `tactic::trace::pp`), a `BinderInfo`
per binder name (`fun`, `∀`, `let`, `have`, `suffices`, the declaration's parameters and its
declared name, match pattern variables, hypotheses a tactic introduces), a `RefInfo` per name
that refers to a local or a constant (with the range of its definition when it is in the file),
and a scope `Context` per binder. A term the elaborator cannot build (the missing elaborator
core: a `match` on several scrutinees, an unknown name, …) is a `NotElaborated` node naming
the cause, with no type invented; nothing is recorded for `do` elements. Terms written inside a
tactic are moved below that tactic's `TacticInfo`. `info_tree::hover_info_in`,
`info_tree::find_definition` and `info_tree::references_at` answer the editor's hover,
go-to-definition and references from these records (a local is identified by its binder, so a
shadowing local is not the one it shadows). Recording changes nothing else: the declarations,
diagnostics and the rest of the tree are the same with it on and off
(`tests/term_info_off.rs`).

Every failure carries a `verdict::Blame` (module `verdict`): `User(Certificate)` only when it is
certain that real Lean reports an error at the same place (`CertKind`: an unknown name, a field the
type does not have, two types that certainly differ, goals left by tactics whose goals are Lean's,
a goal shape Lean's tactic rejects, a duplicate name, a written `sorry`, or a message class of
`ConfirmedClass` checked against Lean's records); a certificate is built only inside that module.
Everything else is `Limit(Limit)`, a named outcome of a `LimitKind`, and the user's text may be
right; a rejection by OxiLean's kernel is one. `verdict::present` writes the surface text
(`FrontendDiagnostic::message`): `not elaborated: …` for a declaration-level limit, `unverified
proof: …` for a tactic proof without a proof term, `parse error: …`. `tests/no_false_accusation.rs`
checks over every fixture, without a pin, that no error is charged to the user where Lean reports
none.

Proofs that are not there are admitted as Lean 4.37 admits them (module `admit`): the
elaborator puts an application of the axiom `sorryAx` in their place, with Lean's term form
(`sorryAx (∀ tag : Lean.Name, T) synthetic tag`, the tag naming the source range), and the
declaration is kernel-checked and added, so later commands can use it. There are three reasons,
told apart by type (`admit::AdmitReason`, read off the declaration's final term like Lean's
`hasSorry`), never by message text:
- the user's term or tactic `sorry` (or `admit`): `DeclStatus::Admitted` with `user_sorry`, and
  Lean's warning "declaration uses `sorry`" (`DiagnosticCause::UsesSorry`) at the declaration's
  name (or the `example` keyword) when the declaration has no error;
- a failing step or unsolved goals: the errors are reported as above and the block is admitted
  (`proof_failed`; no second message, as in Lean);
- a `by` block whose steps all succeeded and left no goal: the tactic engine builds no proof
  terms yet, so the proof is admitted (`without_term`) with ONE diagnostic of OxiLean's own,
  `DiagnosticCause::Unverified` ("the tactic proof ran to the end but was not checked by the
  kernel …"), a warning (a decision procedure's certificate, from omega, linarith, polyrith, is
  still reconstructed into a checked term where it can be).

`DeclStatus::Checked` stays reserved for declarations the kernel checked in full.
`FileElab::admitted_counts()` gives the counts per reason, and `FileElab::first_blocker()` is the
one rule for callers that promise verification (`oxilean check`, the build step, `oxilake
check`): the first error, `Unverified` diagnostic, or use of a constant whose proof was not
checked (`CheckBlocker::UnverifiedDependency`, also across files that share an environment), in
source order; the user's own `sorry` alone is no blocker, as in Lean. The LSP analysis and the
WebAssembly `check` show these diagnostics and do not fail on them. Admitting needs the
frontend's session (opened by `elaborate_source` unless a legacy pipeline is chosen) and
`sorryAx` / `Lean.Name` in the environment; without them, nothing is admitted (the term `sorry`
is an unknown name, and a solved tactic proof fails its command with the placeholder's error).

A command whose term fails to elaborate is still declared, as Lean's `exceptionToSorry` does
(`frontend/recover.rs`, checked against real Lean 4.37): the failing body becomes a synthetic
sorry (`AdmitReason::ElabError`), the error is reported once at the term and no "declaration
uses `sorry`" warning follows, and later commands can use the declaration; a definition whose
type failed is declared with the type `sorry`; a theorem whose type failed is not declared
(Lean's kernel does not have it either). The declaration still counts as failed. An error of a
term inside a tactic is reported at the term (`exact fooHyp` at `fooHyp`).

No producer emits the bare constant `sorry`: a term OxiLean cannot build yet (the fall-through
of a match guard, a derived instance without a combinator, a termination proof, a tactic proof
without a term outside a session) is a labelled `sorryAx` naming its `admit::Placeholder`
(`AdmitReason::Unimplemented`, a diagnostic of cause `Unimplemented` that blocks verification).

A `namespace` or `section` block is not a command of its own: each command inside it is
elaborated and recorded on its own (a command in `namespace Foo` declares `Foo.<name>`).
`variable` and `open` declare nothing; a later `def`, `theorem` or `axiom` takes the section
variables it uses as leading binders, as Lean 4.37 does (those its statement mentions, for a
definition also its body, the variables their types mention, and the instance-implicit ones
that depend only on taken ones). The legacy pipelines (`LegacyPipeline`, used only by the
equivalence recorders) keep the old behaviour, where a block was one command.

`frontend::environment(EnvSetup::Prelude)` gives a clone of the prelude (built once per
thread): the kernel builtins plus Lean's logical core (`True`, `False`, `And`, `Or`, `Iff`,
`Exists` as kernel-checked inductive types; `And.left`, `Iff.mp`, ...; `Not`, `Ne`, `rfl`,
`False.elim`, `absurd`, `Or.elim`, `trivial`; `sorryAx` and the inductive `Lean.Name` that
admitted proofs are made of), with the signatures Lean 4.37 prints (pinned in
`tests/fixtures/prelude/`), and the std helpers (omega, cc, polyrith).

## Key Concepts

### Meta-variables

Meta-variables (`?m`) represent "holes" in partially-constructed terms. The elaborator creates metavariables for:
- Implicit arguments (`{alpha : Type}` -> insert `?alpha`)
- User-written holes (`_`)
- Tactic goals

Metavariables are **never** sent to the kernel: when a declaration is finished, the solved ones
are substituted, and one that nothing solved is the error `ImplicitArgFailed("could not
determine an implicit argument in the … of '…'")`. Binders are closed the same way: the free
variable a `fun`, `∀`, `let`, `have` or `do` binding opened is abstracted back to its de Bruijn
index when the binder closes.

### Unification

The term elaborator solves metavariables by first-order unification
(`unify::unify_meta_aware`; `?m =? t` with `?m` not in `t` assigns `?m := t`), at two points of
an application `f a₁ … aₙ`:

1. against the expected type, *before* the arguments, when the result type of `f` does not
   depend on its explicit arguments (Lean's propagation of the expected type: the motive of
   `Exists.intro w h` comes from `∃ x, p x`);
2. for each argument, the type of the argument against the domain of its parameter.

The `unify` module also has a pattern (Miller) unifier and a constraint solver with
postponement; the term elaborator does not call them yet. Universe levels of the constants a
declaration uses are read off the finished term (`(α : Sort u)` filled by `Nat : Type` gives
`u := 1`).

### Implicit Argument Insertion

When applying `f : {alpha : Type} -> alpha -> alpha` to an argument `a`:
1. Create metavariable `?alpha` for the implicit parameter
2. Apply: `f ?alpha a`
3. Unification determines `?alpha` from context

### Tactic Engine

Tactics operate on a `TacticState` containing goals:

```rust,ignore
pub struct TacticState {
    goals: Vec<Goal>,                    // open goals
    pub solved: Vec<Name>,               // names of solved goals
    pub certificate: Option<oxilean_meta::ProofCertificate>,
}

pub struct Goal {
    pub name: Name,
    pub mvar_id: u64,                          // the hole to fill
    pub hypotheses: Vec<(Name, Expr)>,         // local hypotheses
    pub local_ctx: Vec<(Name, Expr, Option<Expr>)>,
    pub target: Expr,                          // what needs to be proved
    pub tag: Option<String>,
}
```

Each goal also carries the free variable every hypothesis name stands for (`fvars`: `intro h`
instantiates the bound variable with a fresh free variable, so no goal shows a loose `#0`), and,
inside a trace, a stable key and the key of the goal it came from (`key`, `parent`, see below).

`tactic::eval_tactic(state, text, env)` runs a tactic given as text: the text is read as a `by`
block; one tactic call goes to the leaf dispatcher `eval_tactic_leaf`, anything else (`first`,
`try`, `repeat`, `all_goals`, `any_goals`, `case`, `next`, `<;>`, `·`, parentheses, sequences)
runs on the traced evaluator's walker, so every combinator has one implementation.

### Traced tactic steps

`tactic::trace` runs a `by` block as Lean does and records every step (`DeclTrace`, a list of
`TraceStep`): its written path (the oracle's notion: the position of the tactic in its block's
sequence, a nested block's tactics under it), source span and byte range, text, tactic name,
the run (a tactic inside `all_goals`, `<;>` or `repeat` runs more than once), the goals before
(`goals_before[0]` the focused one) and after, or its error, and the time taken. The walker owns
the combinators and the Lean-specific structure (`case`, `next`, `first`, `try`, `repeat`,
`all_goals`, `any_goals`, `<;>`, `·`, `have … := by`, nested `by` in terms); leaf tactics are
structured (`intro`, `intros`, `rename_i`, `exact`, `apply`, `refine`, `constructor`, `left`,
`right`, `exists`, `cases`, `rcases`, `obtain`, `induction`, `have`, `show`, `specialize`,
`assumption`, `rfl`, `sorry`, `rw`, `rewrite`, with Lean's case tags and hypothesis names) and fall back to the
leaf dispatcher. Failures follow Lean: an error inside `·`, `case`, `next` or a nested `by`
is reported there, the goal is admitted and the block continues; at the top of a sequence it
stops the rest. A tactic the engine does not know is the step error `unsupported tactic:
<name>`: it stops its sequence and produces no goals. Lean's `repeat` has no bound (it runs until its tactic
fails); the engine stops after 512 rounds in which the tactic never failed and reports that
as the step's error (Lean itself does not finish such a proof). A goal created from an applied
binder is shown as Lean's `instantiateMVars` leaves it, head-beta-reduced (`refine ⟨0, ?_⟩` on
`∃ n, n = n` gives `⊢ 0 = 0`), and a metavariable that became a goal prints by its tag
(`?w`). Goals are rendered by a Lean-style printer (`trace::pp`:
notation with Lean's precedences, `∀`/`∃`/`fun` binders opened under their names, field
notation, list literals); `GoalView` carries the text, hypothesis names and types, the target, whether the
printers agree with Lean's by construction (`printers_agree`), and the goal's `GoalKey`
(declaration, step path, run, index: independent of any global counter) and parent key.

An `ElabContext` with an info-tree builder (`set_info_builder`) adds the steps of each `by`
block it elaborates as `TacticInfo` nodes.

### Core Tactics

| Tactic | Description |
|--------|-------------|
| `intro` | Introduce Pi binders as local hypotheses |
| `exact` | Provide an exact proof term |
| `assumption` | Search local context for a matching hypothesis |
| `apply` | Apply a lemma, generating subgoals for remaining arguments |
| `cases` | Case split on an inductive term |
| `induction` | Structural induction with induction hypotheses |
| `rfl` / `refl` | Prove `a = a` by reflexivity |
| `rewrite` / `rw` | Rewrite using an equality proof |
| `simp` | Simplification engine with oriented rewrite lemmas |

## Dependencies

- `oxilean-kernel` -- for `Expr`, `Name`, `Level`, `Environment` types
- `oxilean-parse` -- for surface AST types

## Testing

```bash
cargo test -p oxilean-elab
```

`tests/step_oracle.rs` compares the traced steps with real Lean's infoview records
(`tests/fixtures/steps/`): per written tactic the path, byte range, runs, goal counts, case
tags, hypothesis names, the target text where the printers agree, and the error flag. The
compared declarations, the declarations whose `by` blocks are not reached (with the reason),
the unsupported counts and the totals are pinned by name in `tests/step_oracle/pins.rs`, and
each expectation has a planted fault (`tactic::trace::TraceFault`) that turns it red. Every
declaration OxiLean elaborated is also compared with Lean's messages (errors and warnings, by
severity and byte range, the `Unverified` diagnostic being the one counted extra), its name
range with Lean's selection range, and the admitted declarations with their reasons are pinned
by name (`pins::ADMITTED`); no kernel error `unknown constant: sorry` is allowed. The nodes of
Lean's info tree that are not written tactics (the `by` token, `case` and alternative headers,
the parts of `intro` / `rw` / `cases … with`, the separators) are compared by kind and range,
their counts pinned (`pins::NEW_NODES`); the Lean errors compared and not compared are pinned
(`pins::LEAN_ERRORS`), and the declarations kept after a term error whose types need the missing
elaborator core are listed (`pins::ELAB_ERROR_NOT_COMPARED`). `examples/trace_dump.rs` prints the
trace of a file as JSON lines.

`tests/term_oracle.rs` compares the term information (`FrontendOptions::term_info`) with real
Lean's term records of the same fixtures (`<name>.terms.jsonl`, written by
`tools/infoview-oracle/Recorder.lean`): every binder (name, range, pattern variable or not),
the locals in scope at every term Lean records, and every reference to a local or to a constant
of the file (name, range, definition range). Each oracle element gets one outcome, pinned per
fixture and per cause in `tests/term_oracle/pins.tsv`; an element of a supported construct must
match (no `mismatch`, `missing` or `extra` outcome is allowed), the others are named
(`not elaborated: <cause>`, `no command: …`, a `do` block, a structure's fields, a name a tactic
reads itself, …). Three planted faults (`TermScopeNotClosed`, `TermPatternWholeRange`,
`TermRefShadowed`) must turn it red.

## License

Copyright COOLJAPAN OU (Team KitaSan). Apache-2.0 -- See [LICENSE](../../LICENSE) for details.
