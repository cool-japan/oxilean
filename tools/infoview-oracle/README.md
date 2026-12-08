# infoview-oracle

What real Lean shows in the infoview, step by step, for our own `.lean` fixtures. The records are the
correctness oracle of OxiLean's infoview work (`oxilean-tui`, the elaborator's traced tactics and
`TacticInfo`): OxiLean's per-step goals are compared with them.

The fixtures and their records live in `crates/oxilean-elab/tests/fixtures/steps/` (its `README.md`
lists what each file covers). This directory holds the tools:

| file | what it does |
|---|---|
| `Recorder.lean` | Elaborates one file with Lean's own frontend and writes one JSON line per declaration, command, tactic node, written tactic and message (format below); with a second argument, also the term records (binders, scopes, references) into that file. |
| `regen.sh` | Reruns the recorder on the fixtures, one Lean process per file, and stores `<name>.steps.jsonl` and `<name>.terms.jsonl` next to each `<name>.lean`; `--check` regenerates into a temporary directory and compares both files byte for byte. |
| `check_records.py` | Gate over the stored records, without Lean: positions recomputed from the source bytes (UTF-8 bytes, lines, UTF-16 columns), records cross-checked with each other, the server's cursor rule, `MANIFEST.tsv` (the intended messages of every fixture), topic coverage, the term records (ranges, names, definitions, counts), and the fixture directory's `README.md` (its per-fixture table, totals and counts must equal the records). `--self-test` plants faults that must be caught. |
| `server_crosscheck.py` | Starts the real language server (`lean --server`) on a fixture and asks `$/lean/plainGoal` at every cursor position (every character start but the line feed of a CRLF pair); the answers must equal what the records predict, goal lists compared in order. |

Pinned Lean: v4.37.0-rc1, the version of the repository's other Lean oracles.

## Running

From the repository root. `OXILEAN_LEAN_BIN` names the pinned `lean`, or a wrapper that runs one under a
memory guard; there is no default, and the scripts that need Lean refuse to start without it.

```sh
# regenerate every record (about 3 s per fixture; one Lean process per file)
OXILEAN_LEAN_BIN=… tools/infoview-oracle/regen.sh
# only some fixtures, or only the missing ones (resume after an interruption)
OXILEAN_LEAN_BIN=… tools/infoview-oracle/regen.sh s10_fail_mid.lean
OXILEAN_LEAN_BIN=… tools/infoview-oracle/regen.sh --missing
# regeneration gate: Lean must print the stored records again (exit 1 on any difference)
OXILEAN_LEAN_BIN=… tools/infoview-oracle/regen.sh --check

# record gate (no Lean) and its planted faults
python3 tools/infoview-oracle/check_records.py
python3 tools/infoview-oracle/check_records.py --self-test

# cursor rule against the real server (about 4 s per fixture)
OXILEAN_LEAN_BIN=… OXILEAN_LEAN_GUARD=… python3 tools/infoview-oracle/server_crosscheck.py s07_structure_combinators.lean
```

The recorder can also be run by hand: `LEAN_SYSROOT=$(lean --print-prefix) lean --run
tools/infoview-oracle/Recorder.lean FILE.lean [FILE.terms.jsonl] > FILE.steps.jsonl`. `LEAN_SYSROOT` matters when `lean` is a
wrapper: the recorder finds the toolchain's `.olean` files through it.

`server_crosscheck.py` needs the server's standard input. A memory guard that starts its command in the
background (a non-interactive shell then gives the command `/dev/null` as stdin) cannot carry it, so the
script takes the guard separately: `OXILEAN_LEAN_GUARD` is called as `$OXILEAN_LEAN_GUARD 4000 <command>
[args…]` (the convention of `tools/lean-grammar-dump/run.sh`), and the guarded command is `bash -c 'exec
<lean> --server < <fifo>'`, with `<lean>` the `bin/lean` under `$OXILEAN_LEAN_BIN --print-prefix`.
Without `OXILEAN_LEAN_GUARD` the server is started directly.

Exit codes of the scripts: 0 done or no difference; 1 a gate found a difference; 2 usage or environment;
3 `regen.sh`: the recorder found a violated invariant (it says which on stderr); 75 and 137 are passed
through from a memory guard (no room to start, or killed).

## How the recorder works

1. `Lean.Elab.IO.processCommands` (the frontend loop) elaborates the file after `processHeader`, with
   info trees enabled and `Elab.async false`, so every command's info tree is complete when the loop
   returns. One info tree per command (end of input included).
2. Every `TacticInfo` node of every tree is a **step**. The steps form the tree of tactic nodes: a step's
   parent is its nearest `TacticInfo` ancestor. They are numbered in pre-order, per file.
3. Every syntax node of the command's own source whose kind belongs to the `tactic` parser category is a
   **written tactic** (record `tactic`). A written tactic is linked to the steps that ran it: steps with
   the same kind and the same source range, the outermost such step of each run.
4. Goals are printed exactly as the server prints them for the infoview: `Widget.goalToInteractive` on
   each goal, run in the step's context with the metavariable context before (or after) the tactic. The
   `pretty` text is what `$/lean/plainGoal` returns for that goal.
5. The cursor rule is not reimplemented: the recorder calls `InfoTree.goalsAt?` (the function the server
   calls) at every character start of every command and records, per step, the byte positions where it
   is selected with its goals before or after (see "Which node the infoview shows").
6. Messages are the frontend's messages after elaboration. Each is assigned to the innermost step and the
   innermost written tactic containing its start.

The run fails with exit 3 when a recorded invariant does not hold: an info-tree hole (an unfinished
snapshot), a different number of info trees and commands, or a `goalsAt?` result that matches no step or
more than one step (results are matched to steps by object identity, so this cannot happen by accident).
`INFOVIEW_ORACLE_PLANT=ambiguous` or `=unmatched` plants such a fault on purpose (the first step's
identity is duplicated or removed); the run must then exit 3.

## Which node the infoview shows (the server's rule)

From `Lean/Elab/InfoTree/Util.lean` (`InfoTree.goalsAt?`) and
`Lean/Server/FileWorker/RequestHandling.lean` (`findGoalsAt?`, `getInteractiveGoals`, `handlePlainGoal`):

- Only `TacticInfo` nodes with an original source range count.
- A node covers the cursor at byte `p` when `start ≤ p` and `p < end + max 1 trailing` (`trailing` = the
  whitespace and comments after the node), or the node reaches the end of the file.
- Among the covering nodes, the innermost wins: the nodes are collected bottom-up, and an enclosing node
  replaces the inner results only when the cursor is at or after its end and all inner results are
  "indented" relative to the cursor (a `by` block whose tactics are indented past the cursor column
  counts as indented iff the cursor is not indented past the enclosing tactic). This is what makes a
  cursor on an empty line after a block show the block's state.
- The goals shown are the node's goals **after** when the cursor is after the node's start and no nested
  tactic node (other than a nested `by` in a term) ends after the cursor; otherwise its goals **before**.
- A result at exactly the end of the node's trailing whitespace has priority 0, others 1; only the
  highest priority survives. Several results can survive (for example on a tactic run once per goal by
  `all_goals` or `<;>`); the server then concatenates their goals.
- The server applies this per snapshot of its incremental elaboration. The recorder applies it to the
  whole command tree. `server_crosscheck.py` measured no difference: on all 131 fixtures, at every one of
  86,022 cursor positions (re-measured 2026-12-08 by the release fixer of round 3), the server's `$/lean/plainGoal` answer equals the records' prediction, goal
  lists compared in order. Two defects the cross-check found on files without a final newline and with
  CRLF line ends (`v14_crlf_bom`) were fixed: the recorder merged the end-of-file position into the
  previous interval, where an interval's end excludes it (it is now its own interval `[size, size]`),
  and the cross-check asked for the position between CR and LF, which is no cursor position (Lean's
  server, working on the CRLF-normalized text, reads that column as the start of the next line).
- The file is read as Lean's frontend reads it: `crlfToLf` of its bytes. Every byte offset in the
  records is an offset into the file's own bytes; the `text` of a step or tactic is the normalized text
  (no carriage returns).

## Record format (version 1)

JSON lines, UTF-8, keys in the order given here, one record per line, in this order: `file`, then `decl`
and `cmd` by command index, then every `step`, every `tactic`, every `msg`, and `summary` last.

A **range** is `{"byte": [s, e], "start": {"line": L, "character": C}, "end": {…}}`: UTF-8 byte offsets
`[s, e)` into the file, and 0-based lines with UTF-16 columns (the LSP convention).

### `file`
`rec`, `format` (1), `file` (base name), `lean` (version string), `bytes` (size), `lines` (number of
`\n` plus one).

### `decl` (a declaration command) and `cmd` (any other command)
- `decl`: `rec`, `cmd` (command index, dense over `decl` and `cmd`), `kind` (`theorem`, `definition`,
  `structure`, `inductive`, `instance`, `abbrev`, `example`, …), `name` (full name with the enclosing
  namespaces; `null` for an anonymous `instance` or an `example`; `"[anonymous]"` when the declaration's
  identifier did not parse, for example `def 名前` in `v13`: CJK letters are no identifier characters in
  Lean, and its constant binder then lies at the keyword), `elab_names` (the names the
  elaborator declared, from the info tree's parent-declaration contexts), `range` (the whole command),
  `selection` (the declared identifier, or `null`).
- `cmd`: `rec`, `cmd`, `kind` (the full syntax kind, for example `Lean.Parser.Command.namespace` or
  `Lean.Parser.Command.eoi`), `range`.

### `step` (one `TacticInfo` node)
| key | meaning |
|---|---|
| `id` | dense per file, pre-order |
| `cmd` | command index |
| `decl` | the declaration being elaborated (from the context), or `null` |
| `path`, `parent`, `depth` | index path from the command's first root step (`[0]`, `[0,0]`, `[0,1]`, …); parent id or `null`; `len(path) - 1` |
| `tactic` | the written tactic this step is a run of, or `null` (structural and expansion nodes) |
| `kind`, `elaborator` | syntax kind of the node; the elaborator or macro that ran it |
| `text` | source text of the range (canonical nodes), or the reprinted syntax (others) |
| `canonical` | the node has an original source range; non-canonical nodes come from macro expansion |
| `range` | the node's range (`null` when not canonical) |
| `trail_end` | byte where the node's trailing whitespace and comments end |
| `synthetic_byte` | `[s, e]` of a non-canonical node's synthetic position, else `null` |
| `n_before`, `n_after` | number of goals before and after |
| `goals_before`, `goals_after` | goal objects (below); an object `{"print_error": …}` if printing failed |
| `error`, `error_msgs` | the step owns error messages (innermost canonical step containing the message start); their ids |
| `error_inside` | an error message starts inside the range (ends included) |
| `shown` | the infoview selects this node at some cursor position |
| `cursor_before`, `cursor_after` | byte intervals `[x, y)` of the cursor positions where the infoview shows this node's goals before / after; an interval holds the character starts from `x` below `y` (`y` is the end of the last one); a cursor at the very end of the file is `[size, size]` |

A **goal object**: `goal` (a number per metavariable, dense per file in order of first appearance: the same
number is the same goal, which gives the lineage), `user_name` (the case tag, or `null`), `hyp_names`
(hypothesis names in display order, implementation-detail locals hidden, inaccessible names with `✝`),
`hyps` (groups as displayed: `names`, `type`, and when present `value`, `is_type: true`,
`instance: true`), `target` (the type after `⊢`), `pretty` (the whole goal as `$/lean/plainGoal` prints
it).

### `tactic` (a written tactic)
`id` (dense, pre-order of the source), `cmd`, `decl` (the command's declaration name), `path` / `parent` /
`depth` (nesting by syntactic containment among written tactics: the tactics inside a `·`, `case`, `next`,
`have … := by`, `first`, `try`, `repeat`, `all_goals`, a `by` nested in a term, or the operands of `<;>`
are its children), `kind`, `text`, `range`, `runs` (the steps that ran it, in order: several under
`all_goals`, `any_goals`, `<;>`, `repeat`), `ran` (`runs` is not empty; `false` when Lean never ran it,
for example after an earlier failure in the same sequence), `error` / `error_msgs` (the tactic owns error
messages: innermost written tactic containing the message start), `error_inside`.

### `msg`
`id`, `severity` (`error`, `warning`, `information`), `range` (the full range), `display_end` (where the
diagnostic the server publishes ends: a range over several lines is cut at the start of the next line
unless the message keeps its full range), `step` and `tactic` (owners as above, or `null`),
`unsolved_goals` (the message is an "unsolved goals" error), `silent`, `text`.

### `summary`
`commands`, `decls`, `steps`, `canonical_steps`, `shown_steps`, `tactics`, `tactics_ran`,
`tactics_not_run`, `errors`, `warnings`, `infos`, `holes`, `multi_result_positions` (cursor positions
where more than one node is shown), `ambiguous_matches`, `unmatched_results`, `trees`. A `warning` record
`{"rec":"warning","text":…}` follows `file` only when the number of info trees and commands differ (the
run then fails).

## Term records (`<name>.terms.jsonl`, format version 1)

Written when the recorder gets a second argument (`regen.sh` always passes one). The step records are not
affected by it. JSON lines, keys in the order given, records in this order: `file`, every `binder`, every
`scope`, every `ref`, `summary`. Ranges as above. Only info-tree nodes whose syntax has an original
position count (as in the server's `findReferences`). `cmd` is the index of the command holding the
range and `decl` that command's declaration name (`null` for other commands); `in_tactic` says whether
the range lies inside a written tactic.

- `file`: `rec`, `format` (1), `file`, `lean`, `bytes`.
- `binder` (a `TermInfo` with `isBinder`), one per range, name and kind, sorted by range: `cmd`, `decl`,
  `name`, `kind` (`local`: a local variable, named as the infoview names it, with `✝` for an inaccessible
  name; `const`: a declared constant, at its identifier or at the `example` / `instance` keyword),
  `range`, `pattern` (a local bound by a pattern: the patterns of a `match` alternative, also of an
  equation-style definition, an anonymous constructor or tuple written as a `fun` binder, the pattern
  of `let ⟨…⟩ :=`; also the names of a destructuring tactic `have ⟨hp, _⟩ := h`, which Lean
  elaborates as a term-level match although it lies inside a tactic, and the patterns of a tactic
  `match` alternative), `in_tactic`, `type` (a local's type printed by `ppExpr` with the metavariables
  instantiated, else `null`). The auxiliary local of a declaration's own name (for recursion) is an
  implementation detail and is left out.
- `scope` (a non-binder `TermInfo`: a term the source writes), one per range and list of names, sorted
  by range: `cmd`, `decl`, `range`, `kind` (the syntax kind), `in_tactic`, `locals` (the names of the
  term's local context in order, as the infoview names them, implementation details left out). A range
  with several lists is a term Lean elaborated several times in different contexts (the shared type of
  `(p q : Prop)`: once per name); all lists are kept.
- `ref` (a use of a local or of a constant declared in the same file), computed by the server's own
  `Lean.Server.findModuleRefs` (go-to-definition and find-references), sorted by range: `cmd`, `decl`,
  `kind` (`local` / `const`), `name` (the source text of the range), `const` (the constant's full name,
  or `null`), `range`, `in_tactic`, `def` (the range of the definition, or `null` when the local has no
  binder in the source: a hypothesis made by `specialize`, the `this` of an anonymous `have`).
- `summary`: `binders`, `local_binders`, `pattern_binders`, `scopes`, `multi_scope_ranges` (despite the
  name: the number of scope records beyond the first on a range; `check_records.py` computes the number
  of ranges with more than one local context itself), `refs`, `local_refs`, `const_refs`.

## What Lean does, as recorded (observed on the fixtures)

- A `by` block gives structural steps besides the written tactics: `byTactic` (the whole block), `by`
  (the keyword: a cursor on it shows the goal of the block), `tacticSeq` and `tacticSeq1Indented`. Their
  goals before and after are the block's.
- `·` gives a `cdot` step (before: all goals; after: the remaining goals, the focused one done) with a
  `cdotTk` child (the dot: before all goals, after only the focused goal) and the inner sequence.
- `case tag =>` gives a `case` step (before: all goals; after: the others) with a child step covering
  `case tag =>` whose goal has no case tag any more (`user_name` `null`): inside the block the goal is
  shown untagged.
- A failing tactic: an error message owned by it; its `goals_after` equal its `goals_before` (the same
  goal numbers); the later tactics of the same sequence are not run (`ran: false`, no step); there is no
  "unsolved goals" error for what is left; a cursor on a tactic that did not run shows the enclosing
  sequence's state after, which is the state at the failure.
- A failure inside `·`, `case` or a nested `have … := by` stays inside it: the bullet or `case` still
  closes its goal (error recovery), the nested `have` still adds its hypothesis, and the outer block goes
  on.
- Combinators keep the steps of failed attempts: an alternative of `first` that fails, a `try` whose tactic
  fails and the last round of `repeat` leave steps whose goals after equal their goals before, with no
  message.
- `t₁ <;> t₂` and `have` are macros: their expansion (`focus`, `all_goals`, `refine`, `case body`, …) gives
  non-canonical steps; the written operands link to the canonical steps inside it.
- Term-mode proofs and `do` programs have no steps: the infoview's tactic goal is empty there (`plainGoal`
  answers nothing; term goals are another request).
- `unsolved goals` errors start at the `by` keyword of the block, or at the `·` of a bullet.
