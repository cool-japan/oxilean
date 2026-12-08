# oxilean-tui

A terminal infoview for OxiLean. It runs beside any editor, follows the cursor and draws the
proof under it: every tactic step with its goals, the step that failed and why, and the reason a
declaration has no trace. The goals are the ones OxiLean's elaborator computed; where that
differs from Lean, see [What OxiLean elaborates today](#what-oxilean-elaborates-today).

Inspired by [lean-tui](https://codeberg.org/wvhulle/lean-tui) (MIT) and its Lean-Prism
protocol; no code of lean-tui is used.

The data comes from the protocol crate [`oxilean-infoview`](../oxilean-infoview/README.md).

## Running it

```sh
cargo install oxilean-tui oxilean-cli   # the binaries `oxilean-tui` and `oxilean`

# Standalone: elaborate a file and follow it (re-elaborated when the file changes).
oxilean-tui Proofs.lean --line 12 --col 5          # 1-based line and column (characters)
oxilean-tui Proofs.lean --cursor-file cursor.txt   # cursor.txt holds `path:line:col`, watched

# Attached: follow the cursor of `oxilean lsp` in your editor.
oxilean-tui --attach                 # chooses among the recorded servers (see below)
oxilean-tui --attach --server 4242   # the server with this process id
oxilean-tui --attach --workspace ~/proofs   # the server whose workspace contains this path
oxilean-tui --attach 127.0.0.1:7781  # or `tcp:PORT`, `PORT`, `unix:/path/to/socket`,
                                     # a socket path, or a discovery directory
oxilean-tui --list-servers           # the recorded servers, live and stale, and the choice
```

| Option | Meaning |
|---|---|
| `FILE` | The `.lean` file to elaborate and show (standalone mode) |
| `--line N`, `--col N` | Initial cursor, 1-based, the column in characters |
| `--cursor-file PATH` | A file holding `path:line:col` (1-based); the cursor follows it when it changes |
| `--attach [ENDPOINT]` | Follow `oxilean lsp` through its side channel (conflicts with `FILE`) |
| `--server PID` | With `--attach`: follow the server of this process (wait until it is live) |
| `--workspace PATH` | With `--attach`: follow the server whose workspace folders contain `PATH` |
| `--infoview-dir DIR` | The discovery directory (default below) |
| `--list-servers [--json]` | Print the recorded servers and the one `--attach` would follow from here, then exit |
| `--mode MODE` | First display mode: `compact`, `tableau` (default), `tree`, `data-flow`, `effect-flow`, or `1`-`5` |
| `--light` | Start with the light theme |

`--attach` without an endpoint reads the discovery directory (`--infoview-dir`, else
`$OXILEAN_INFOVIEW_DIR`, else `$XDG_RUNTIME_DIR/oxilean` (Unix), `$TMPDIR/oxilean` (macOS),
`%LOCALAPPDATA%\oxilean` (Windows), else `$XDG_CACHE_HOME/oxilean` or `$HOME/.cache/oxilean`).
Every `oxilean lsp` (one per editor window) writes its own record there with its workspace
folders. The TUI checks the records by a handshake (stale ones are skipped, never waited on for
more than 5 s in all) and follows:

1. the server named by `--server PID` or `--workspace PATH`;
2. otherwise the live server whose workspace folders contain the current directory (the most
   specific folder wins);
3. otherwise the only live server;
4. otherwise it shows the **server selector** (workspace folder, file in focus, editor, process
   id, age); `j`/`k` and Enter choose. `s` opens it at any time while attached.

A server whose side channel fell back to TCP (it says so in the editor) serves only a client
that presents the secret of its discovery record: the TUI reads it from the record, also for an
explicit TCP endpoint (`--attach 127.0.0.1:7781`), whose record it looks up in the discovery
directory; without a record that names the endpoint it says so and does not connect. A snapshot
or diagnostics of another file than the cursor's is never shown.

The server followed is in the frame's bottom line (`server pid N · folder`). When it ends, the
last view stays with a banner, and the status bar says the TUI waits for a new server on the same
workspace folders; a new server there (a restarted editor) is followed by itself, a server of
another workspace is not. Without any server the TUI says what it waits for and checks again
once a second. When the editor closes the file shown, the view says so and waits for the next
cursor.

A newer `oxilean lsp` may send what this TUI does not know: an unknown message is ignored, an
unknown field is ignored, an unknown value (a status, a node kind) is shown as unknown, and the
status bar names each once ("newer server: message `x` ignored"); the TUI never quits for it.
A server of another protocol version shows an error naming both versions, and nothing else it
sends is shown.

## Editor setup

`oxilean-tui --attach` follows the cursor that the editor reports to `oxilean lsp` with the
notification `oxilean/cursorMoved {textDocument: {uri}, position}`. The positions of hover,
completion, code action, document highlight and goal requests move it too.

### VS Code

The extension in [`crates/oxilean-cli/src/lsp/editor/vscode/`](../oxilean-cli/src/lsp/editor/vscode/)
starts `oxilean lsp` and sends `oxilean/cursorMoved` on every selection change, debounced. Its
settings:

```json
{
  "oxilean.serverPath": "oxilean",
  "oxilean.serverArgs": ["lsp"],
  "oxilean.infoview.cursorEvents": true,
  "oxilean.infoview.debounceMs": 100
}
```

Open a `.lean` file, then run `oxilean-tui --attach` in a terminal (the integrated terminal
works). `g` or Enter in the TUI makes VS Code show the selected step (`window/showDocument`).

### Neovim

Neovim 0.11 or later:

```lua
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

Then run `oxilean-tui --attach` in another terminal (or a `:terminal` split). Without the
autocommand the TUI still follows hover (`K`), document highlight and completion requests.

### Other editors, and several editor windows

Any LSP client that starts `oxilean lsp` works: hover moves the TUI's cursor, and sending
`oxilean/cursorMoved` makes it follow every move. `g` (goto) needs an editor that declares
`window.showDocument` support; when the editor refuses or cannot show the file, the TUI shows the
editor's reason.

Several editor windows (or editors) each run their own `oxilean lsp`, and each server writes its
own discovery record. Start `oxilean-tui --attach` inside the project folder of the window you
want to follow; from elsewhere, the selector asks (or pass `--workspace PATH` / `--server PID`;
`oxilean-tui --list-servers` shows the process ids). One terminal per window, each started in its
folder, follows each window.

## Display modes

| Key | Mode | What it shows |
|-----|------|---------------|
| `1` | Compact | Before / Current / After columns, coloured by the step's diff |
| `2` | Semantic tableau (default) | One box per written tactic (all its runs in one box, `×N`), with the parts of a multi-part run and the alternatives' headers: hypotheses, then goals, or why the goals are gone; in a layered tree |
| `3` | Compact tree | The written tactics as a tree (a bullet is the parent of its tactics) beside the state at the cursor |
| `4` | Data flow | The data-flow DAG of the term under the cursor (a term proof, a definition, the term argument of a tactic): one box per node, one line per pair of connected nodes; see below. Without a graph, the slot's named state (`not applicable: tactic proof`, `unsupported: …` with the cause, the parse error of a command that did not parse) |
| `5` | Effect flow | The effect slot's state in plain words: what is under the cursor and why there is no graph (`no do block here`, `do blocks are not elaborated by OxiLean yet`, the parse error). This release draws no effect-flow graph |

The default mode is the semantic tableau, and the mode never changes by itself. When the mode
has nothing for the code under the cursor and another mode has, the status bar and the panel
say which (`term code here: mode 4 (data flow) shows its graph`).

### Mode 4, data flow

- **Boxes.** The title on the top border: the node kind's icon in the kind's colour (`≔`
  binding, `λ` lambda, `⋔` branch, `?` condition, `¿` part of a condition, `⊳` match
  scrutinee, `⇒` result, `◇` other value, `·` a kind of a newer server), `✗` for an error in
  the node, `⊘` when OxiLean did not elaborate it, the source text cut to the box by display
  width, and `n→` when lines leave the box to `n` > 1 boxes. Inside: the whole text when the
  title cut it; the visible bindings `name : type` (`+` marks the ones the node introduces);
  `✓` when complete, then `⊢ expected type` (or `: type`); why the node was not elaborated;
  the errors in it (warnings `⚠`; only diagnostics of severity *error* count as errors).
- **Frames** are coloured by node kind; the node under the cursor (or the selected one's) has
  a thick frame. The legend (`L`) lists only the kinds in the graph, with the boxes' colours and
  icons.
- **Lines.** One line per pair of boxes, labelled with the part (`body`, `arg 1`, `cond`, …)
  and, in the accent colour, the names used (`f×2`: used twice). A node used by several boxes
  is drawn once; lines over several layers run in a column of their own; crossing lines cross
  (`│`) without joining, and every line entering a box has its own column.
- **Header.** What the graph is of (the declaration body, or the term of a tactic), its node
  count and completeness, the declaration header as elaborated (or as written, with the
  elaborator's error when it stopped in the header), and the errors outside every node.
- **Keys.** `t`: top-down (inputs on top) / bottom-up; `z` / `Z`: all bindings / only the
  introduced ones / titles only; `h`/`j`/`k`/`l` and the arrows move over the drawn rows in
  the order they are drawn, in both directions; `y` copies the row; `g`/Enter goes to the
  node's range (Navigate when attached, a cursor move when standalone); the mouse selects a row
  and scrolls. Mode 4 keeps its own flip, zoom, camera and selection.

## Keys

Every key is in one table (`src/keys.rs`): dispatch, the help overlay (`?`) and the status bar
read it.

Everywhere:

| Key | Action |
|---|---|
| `?` | Help |
| `q`, Ctrl-C | Quit |
| `Esc` | Close the overlay / dismiss the error banner |
| `]`, `[` | Next / previous display mode |
| `1` … `5` | Display mode 1 to 5 |
| `n`, `p` | Cursor to the next / previous tactic step |
| `N`, `P` | Cursor to the next / previous declaration |
| `+`, `-` | Cursor one line down / up |
| `f` | Declarations of the file (`j`/`k` move, Enter jumps, `Esc`/`f` closes) |
| `g`, Enter | Goto: the editor shows the selection (attached) / the cursor moves there (standalone) |
| `y` | Copy the selected hypothesis, goal or error (OSC 52) |
| `e` | Full message of the selected error |
| `F` | Follow the editor's cursor / stay (manual: the editor's moves are held back) |
| `i`, `o`, `d` | Input pane (parameters), output pane (type), diagnostics pane |
| `m` | Time per step |
| `T` | Light / dark theme |
| `s` | Language servers: the selector of the live servers, to choose the one to follow (attached) |
| `L` | Legend (colours and marks) |

Semantic tableau and data flow: `h`/`j`/`k`/`l` or the arrows select the row to the left /
below / above / to the right, `t` flips the graph, `z` / `Z` zoom out / in, Shift-arrows (and
the mouse wheel, Shift-wheel sideways) scroll, `c` centres on the selection. Effect flow has no
keys of its own.
Compact: `j`/`k` or ↓/↑ select a row, `b` / `a` hide or show the Before / After column.
With the cursor in a command that did not parse, every mode says so and shows the parse error.
Compact tree: `j`/`k` or ↓/↑ select a step, `h`/`l` or ←/→ scroll the steps.
The mouse selects rows and declarations.

## What the marks mean

In the semantic tableau:

- `✓ goal closed`: the step closed its goal and is done: no error, and no step inside it failed
  or is unsupported (a failure caught by `first` / `try` / `repeat` / `any_goals` does not
  count). Otherwise the box says what became of the goal: `goal closed; a step inside it is not
  complete`, `goal admitted after an error` or `goal admitted by sorry` (not proved),
  `N goals set aside, still open` (a later step works on them).
- `run k of N`: a tactic that ran several times (`all_goals`, `<;>`, `repeat`) is one box; its
  runs are listed when they differ. In mode 1 the Before and After columns show every run.
- `✗`: the step failed, with its message; `~`: a failure caught by `try` / `first` /
  `repeat` / `any_goals`.
- `⊘ unsupported tactic: X`: a tactic OxiLean does not implement (a named outcome, not a goal).
- The header gives the declaration's kind, its name and its status. Kind and name are those of
  the declaration inside its attributes, modifiers and doc comment (`@[simp] theorem h1` is
  `theorem h1`); an `example` or an `instance` without a name shows the line it starts on
  (`example line 15`), and the declaration list (`f`) leaves its name column empty. Each status
  word claims something that holds whenever it is shown:
  - `✓ checked`: elaborated in full and accepted by OxiLean's kernel; Lean accepts it.
  - `◐ admitted (no proof term)`: every tactic ran without an error; the kernel did not check
    the proof (OxiLean's tactics build no proof term).
  - `◐ admitted (sorry)`: the text contains `sorry`; Lean gives the same warning.
  - `◐ admitted (proof failed)` / `(term failed)`: an error Lean reports too, in a step or in a
    term inside the block.
  - `◐ admitted (not built yet)`: a term inside the block is something OxiLean does not
    elaborate; the user's text may be right.
  - `◐ admitted (unsupported step)`: the block stopped at a step OxiLean does not run or could
    not check; the steps after it were not run; the user's text may be right.
  - `⊘ unsupported`: OxiLean could not elaborate or check the declaration (the message says
    what); the user's text may be right.
  - `✗ elaboration error`: every error shown is one Lean reports too.
  - `elaborated` (the kernel was not asked), `command` (it declares nothing: `open`, `#check`,
    …), `not reached` (elaboration stopped before it).
- A declaration without a trace shows its named reason (no `by` block, not reached by the
  elaborator with its first error, not processed, tracing off) and its diagnostics.

In the data-flow graph, `✗` is an error in the node, `⊘` a node OxiLean did not elaborate (the
row names the form and the cause), `✓` a node complete with its parts, `+` a binding the node
introduces. The input (`i`) and output (`o`) panes show the elaborated header where the
elaborator produced it; their titles say `elaborated` or `as written`.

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

## Architecture

A pure model / message / update / view core in the library, and a thin binary:
`update(&mut Model, Msg) -> Vec<Effect>` handles keys, mouse, resizes and server messages, and
builds the graph layout only when a snapshot, the size cap or a layout setting changes;
`view(&Model, &mut Frame)` only draws. The binary runs one event loop over a std channel fed by
an input thread and the source thread (a file session plus an in-process hub when standalone, a
link thread when attached that checks the discovery records, chooses the server
(`src/servers.rs`), connects and reconnects). A panic hook restores the terminal. ratatui with
its crossterm backend; no async runtime.

The graph layout is our own and serves both graphs: layers (by depth for the proof tree, by
longest path for the data-flow DAG), subtrees packed by their contours so that no boxes
overlap, the parent centred over its children (in a DAG every node is placed once, under its
structural parent; an edge over several layers gets a one-column waypoint in each layer it
crosses), a width cap with display-width-aware wrapping, orphan steps in a labelled row below
the tree, and box-drawing edges whose buses run on their own tracks in the gap between layers.
The layout, the routing and the navigation regions are computed once per snapshot, resize or
layout setting; a frame only copies the visible part, and a node or a row is found by index.

## Tests

`cargo test -p oxilean-tui` runs the unit tests and the integration tests below. The planted
faults (`src/faults.rs`: `TuiFault`, `ChoiceFault`) are test machinery: they exist only with the
feature `planted-faults`, which the crate's own tests switch on through a dev-dependency; the
program has no option to plant one. The test targets that plant faults (`flow`, `scene`, `servers`,
`update`) require the feature, so a published package builds its other tests without them. The golden screens and the recorded streams (and the shared
step fixtures of `oxilean-elab`) are not in the published package: a test that needs them skips
with a message there (`tests/data_gate`), and fails when they are missing inside the repository.

- `tests/large_file_budget.rs`: a generated file of 1,982 lines and 180 declarations (the shape
  of the verification's `v18_big`): the first screen (elaboration, snapshot, one frame) in under
  1 s and every snapshot in under 50 ms in an optimised build (the budgets are multiplied by 8
  in the unoptimised default test profile), and the growth of the resident set under 64 MiB.

- `tests/golden.rs`: every mode and screen at 140×45 on ratatui's `TestBackend`, text and the
  style of every cell, against `tests/golden/`. They are fed from protocol streams recorded from
  the file session on the step fixtures (`tests/streams/`, checked against the session by
  `tests/streams.rs`). `OXILEAN_TUI_BLESS=1` rewrites both.
- `tests/update.rs`: keys, follow / manual, reconnect, `Navigate` vs a local move, `Ready` on
  every connect, a file closed in the editor, the layout built once per snapshot.
- `tests/scene.rs`: no overlaps, the width cap, orphans apart, edges outside boxes and off the
  titles, regions aligned with the drawn rows, every row reachable, moves in their direction;
  each check also runs with a planted fault (`src/faults.rs`) that it must catch.
- `tests/flow.rs`: modes 4 and 5. Goldens of the data-flow graphs of the term fixtures (moved
  selection, bottom-up, zoomed, legend, help, placeholders, the header panes) and of mode 5 in
  every slot state, including a state of a newer server; on every graph of the streams under
  every zoom, width and direction: no overlaps, the cap, edges outside boxes, off the titles and
  connecting exactly their own boxes, a node with two parents placed once, regions equal to the
  drawn rows, every row reachable, moves in the drawn order; the legend lists exactly the kinds
  present in the boxes' colours. Each check has its planted fault.
- `tests/attach.rs`: `--attach` against a real hub over TCP, including a server that stops and
  a new one on the same workspace.
- `tests/servers.rs`: the choice of the server as a table over 0, 1 and 2 live servers, the
  current directory and every command-line choice, the reconnect rule, nested folders; the
  planted fault "newest server wins" must break it.
- `tests/servers_view.rs`: unknown parts of a newer server named once, another protocol version,
  the selector, switching servers, the waiting note. `tests/list_servers.rs`: `--list-servers`.

## The library

The crate is published for the program `oxilean-tui`. Its library (`oxilean_tui::…`) is the
program's implementation, public so that the integration tests can drive the update and the
view; it carries no stability promise, and any item can change in any release. Use the protocol
crate [`oxilean-infoview`](../oxilean-infoview/README.md) to read the infoview's data from a
program.

License: Apache-2.0.
