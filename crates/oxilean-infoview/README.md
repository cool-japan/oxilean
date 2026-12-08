# oxilean-infoview

The protocol, the analyses and the transports of OxiLean's infoviews: the terminal infoview
[`oxilean-tui`](../oxilean-tui/README.md) and the side channel of `oxilean lsp`. A client of
this crate sees what the elaborator really did: every traced tactic step with its goals before
and after, the step that failed and why, and, for a declaration without a trace, the named
reason. The goals are the ones OxiLean's elaborator computed; where that differs from Lean, see
[What OxiLean elaborates today](#what-oxilean-elaborates-today).

Inspired by [lean-tui](https://codeberg.org/wvhulle/lean-tui) (MIT) and its Lean-Prism
protocol; no code of lean-tui is used.

## What it gives

- **Protocol** (`protocol`): hand-written serde types, JSON lines in both directions, one casing
  (`snake_case`), protocol version 1. The format, with an example of every message (the
  examples are the golden lines of the tests): [PROTOCOL.md](PROTOCOL.md).
- **Snapshots** (`snapshot_at(&FileElab, Position) -> Snapshot`): the declaration under the
  cursor (name, keyword, status, parameters and type, diagnostics), its proof DAG and the current
  node, the data-flow slot (the DAG of the term under the cursor, or a named state:
  `not_applicable` with its reason, `unsupported` with the construct and the cause), the
  effect-flow slot (a named state only: this release draws no effect graph and OxiLean does not
  elaborate `do`), the header as elaborated beside the header as written, and the outline of
  the file.
- **Data flow** (`flow`): for a term-mode proof, a definition or the term of an `exact` /
  `refine`, one node per construct (bindings, lambdas, `if`/`match` with their conditions,
  scrutinees and branches, results), part edges and one use edge per binding and using node;
  each node with its text, range, visible locals, type, expected type, completion, errors, or
  the elaborator's `not_elaborated` outcome with its cause. Built once per elaboration and
  declaration (`FlowGraphs`, `snapshot_cached`); a cursor move only picks the current node.
  `oxilean-tui` draws it in mode 4 (one box per node, one line per connected pair; a node used
  by several nodes is drawn once) and names the effect slot's state in mode 5.
- **Untraced declarations**: a declaration without traced tactic steps carries the named
  reason: no `by` block, not reached by the elaborator (with its first error), not processed, or
  tracing off. A cursor in a command that did not parse gets `unparsed` (its range and the
  parser's error) instead of a declaration.
- **Proof DAG** (`dag`): one node per node of Lean's info tree (dense ids: `by` blocks and their
  `by` tokens, tactics, `·`, `case` and alternative headers, parts of `intro` / `rw` /
  `cases … with`, separators), goals before and after, goal lineage (a step's parent is the
  nearest step around it that works on its goal, else the step that created that goal; edges of
  kind `focus` or `created`), orphans,
  completion, errors, the named outcome `unsupported tactic: <name>`, diagnostics and time per
  step; goal diffs per goal and hypothesis (added, changed, removed); the current node by the
  rule of Lean's language server (`goalsAt?`), with `;` and `<;>` as separators.
- **File session** (`session`, default feature): a file and its last elaboration, re-elaborated
  when it changes (modification time and size polled, debounced; std only), snapshots for any
  cursor; `SessionThread` runs one on its own thread and sends protocol messages.
- **Transports** (`transport`, default feature; std threads, no async runtime): an in-process
  client, TCP on 127.0.0.1, a Unix domain socket (Unix), a hub that sends `connected` at once,
  broadcasts, answers `ready` with the last cursor, snapshot and diagnostics, and forgets a
  closed file; one discovery record per server (`infoview-<pid>.json`, mode 0600 in a 0700
  directory; an existing directory that others can open is refused, never changed) with its
  workspace folders, endpoint and start time; a handshake check that tells live records from
  stale ones (`probe`). A TCP client is served only after it presented, in `ready`, the
  `secret` written into the record (otherwise one `error` and the connection is closed);
  every client has a bounded queue (the latest cursor, snapshot and diagnostics replace their
  unread predecessor; 64 other unread messages disconnect it). See "Session" in
  [PROTOCOL.md](PROTOCOL.md).
- **Compatibility** (`protocol::compat`): unknown message types, fields and enum values of a
  newer peer are ignored and named, never shown as something else (see "Compatibility" in
  [PROTOCOL.md](PROTOCOL.md)).

## Features

| Feature | Default | Gives | Brings in |
|---|---|---|---|
| (none) | | `protocol`: the message types and their JSON lines, `compat` | `serde`, `serde_json` only |
| `analysis` | yes | `snapshot_at` / `snapshot_cached`, `dag`, `flow`, `convert` | the elaborator: `oxilean-elab`, `oxilean-kernel`, `oxilean-parse` |
| `session` | yes | `session` (implies `analysis`) | file system and threads (std) |
| `transport` | yes | `transport` | sockets and threads (std), `getrandom` for the TCP secret |
| `planted-faults` | no | the planted faults of the gates | test machinery, not for use |

A client that only reads and writes the messages depends on the crate with
`default-features = false` and gets the wire types alone
(`cargo tree -p oxilean-infoview --no-default-features -e normal` lists `serde` and
`serde_json`). Without `session` and `transport` the crate builds for
`wasm32-unknown-unknown`.

Every public struct and enum of `protocol` is `#[non_exhaustive]`: a later protocol version may
add a field or a value without a new major version of the crate. Build values with the
constructors (`Position::new`, `Position::lsp`, `Range::new`, `ServerInfo::new`,
`ServerInstance::new`, `Diagnostic::new`, `Goal::new`, `Hypothesis::new`, …) and set the other
public fields afterwards, and give every `match` on a protocol enum a `_` arm.

## The protocol in one table

Every message is one JSON object on one line with a `type` field. Positions are 0-based lines
and UTF-16 columns (the LSP convention) plus an optional UTF-8 byte offset `byte`.

| direction | `type` | content |
|---|---|---|
| server → client | `connected` | `protocol_version`, `server` {`name`, `version`}, `file_uri`, `editor`, `mode` (`standalone` / `lsp`), `instance` {`pid`, `started_at_ms`} and `workspace_folders` (both left out when empty); the first message of every connection |
| server → client | `cursor` | `uri`, `position`, `source` (`editor`, `editor_request`, `keyboard`, `mouse`, `command_line`, `cursor_file`, `client`) |
| server → client | `snapshot` | the declaration under the cursor (header as written and as elaborated), its proof DAG and current node, the data-flow and effect-flow slots, `unparsed` for a command that did not parse, the outline |
| server → client | `diagnostics` | `uri`, `generation`, `items` (all diagnostics of the file) |
| server → client | `error` | `message` (the previous snapshot stays valid) |
| server → client | `file_focused` | `uri` (the editor shows another file) |
| server → client | `file_closed` | `uri` (the editor closed the file; its snapshot is no longer valid) |
| client → server | `ready` | optional `protocol_version`, `client`; answered with the last `cursor`, `snapshot`, `diagnostics` |
| client → server | `navigate` | `uri`, `position`: ask the editor to show it (`oxilean lsp` sends `window/showDocument`) |
| client → server | `set_cursor` | `uri`, `position`: make the snapshots follow this position |

A server answers a `ready` of another protocol version, a line that is not a message, and
(once per type) a message type it does not know, with an `error`, and keeps the connection. The
version changes only on a breaking change; additions (a message type, an optional field, an enum
value) keep it, and receivers ignore and name what they do not know ("Compatibility" in
[PROTOCOL.md](PROTOCOL.md)).

## Where the messages come from

- `oxilean lsp` (also `oxilean serve`, `oxilean --lsp`) runs the side channel by default. After
  `initialize` it writes its discovery record (with the editor's workspace folders) into
  `--infoview-dir DIR`, else `$OXILEAN_INFOVIEW_DIR`, else the
  per-user directory (`$XDG_RUNTIME_DIR/oxilean` on Unix, `$TMPDIR/oxilean` on macOS,
  `%LOCALAPPDATA%\oxilean` on Windows, else `$XDG_CACHE_HOME/oxilean` or
  `$HOME/.cache/oxilean`). `--no-infoview` turns the side channel off. The server sends a
  snapshot each time the editor's cursor moves (`oxilean/cursorMoved`, or the position of a
  hover, completion, code action, document highlight or goal request) and after every
  re-elaboration of the file in focus. A client's `navigate` becomes `window/showDocument` (when
  the editor declared `window.showDocument.support`; otherwise the client gets an `error`); the
  editor's answer is matched by its id, and a refusal or an error reaches the client that asked
  as an `error` naming the file and the reason (at most 64 requests wait for an answer, each for
  at most 120 s; `--verbose` logs the answers, and responses with an unknown id, to stderr).
- `oxilean-tui FILE` runs a file session and an in-process hub itself (standalone mode).
- Any program can do the same with a `FileSession` (or `SessionThread`) and a `Hub` with
  `listen_and_publish` (or `listen_in`, then `Listener::publish` once it knows its workspace).

A client finds a server through the discovery records. `probe_dir` checks every record of the
directory by a handshake (in parallel; a live server answers at once, the wait for a silent
endpoint is `CONNECTED_WAIT`, 5 s, and `ProbeOptions::with_wait` sets another) and says which are
live and why the others are stale. Clients never remove records; a starting `oxilean lsp`
removes those proven gone (`sweep_stale`). `connect_discovered` connects to the only live server
(an error when there is none or several; `oxilean-tui --attach` has the rules for choosing):

```rust,no_run
use oxilean_infoview::protocol::ClientMessage;
use oxilean_infoview::transport::{default_dir, ClientEvent, InfoviewClient, StreamClient};
use std::time::Duration;

let Some(dir) = default_dir() else {
    return Err(std::io::Error::other("no discovery directory"));
};
let mut client = StreamClient::connect_discovered(&dir)?;
client.send(&ClientMessage::Ready { protocol_version: Some(1), client: Some("me".into()) })?;
while let Ok(ClientEvent::Message(m)) = client.recv_timeout(Duration::from_secs(30)) {
    println!("{}", m.type_name());
}
# Ok::<(), std::io::Error>(())
```

## Editor setup

The side channel follows the editor's cursor. Editors report it with the notification
`oxilean/cursorMoved {textDocument: {uri}, position}`.

- **VS Code**: the extension in
  [`crates/oxilean-cli/src/lsp/editor/vscode/`](../oxilean-cli/src/lsp/editor/vscode/) starts
  `oxilean lsp` (`oxilean.serverPath`, `oxilean.serverArgs`, default `["lsp"]`) and sends
  `oxilean/cursorMoved` when the selection changes, debounced by
  `oxilean.infoview.debounceMs` (100 ms); `oxilean.infoview.cursorEvents: false` stops it.
- **Neovim** (0.11 or later):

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

  Without the autocommand the side channel still follows hover (`K`), document highlight and
  completion requests.

Several editor windows: every `oxilean lsp` writes its own record, so several servers share the
discovery directory; `oxilean-tui --attach` follows the one whose workspace contains its current
directory (or the only one, or the one chosen in its selector), and `oxilean-tui --list-servers`
lists them.

## Example

```rust
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use oxilean_infoview::{snapshot_at, protocol::Position};

let src = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
let (mut env, _) = environment(EnvSetup::Prelude);
let file = elaborate_source(src, &mut env, &FrontendOptions::default());
let snapshot = snapshot_at(&file, Position::lsp(1, 2));
assert_eq!(snapshot.shown_goals()[0].target, "p");
```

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

## Tests

- `tests/protocol.rs`: every message round-trips and equals the golden lines in `tests/golden/`
  (regenerate with `cargo run -p oxilean-infoview --example regen_goldens --
  crates/oxilean-infoview/tests/golden`);
- `tests/dag_fixtures.rs`: the DAG, the current node and the diffs on the step oracle's fixtures
  (`oxilean-elab/tests/fixtures/steps/`); the current node is compared with real Lean's infoview
  at every character position of the compared declarations;
- `tests/transport.rs`: TCP, Unix socket and in-process with two clients each, discovery, a
  closed file that is not replayed;
- `tests/side_channel_guard.rs`: a TCP client without the secret (or with another one) gets
  one `error` and nothing else, its `navigate` and `set_cursor` never arrive; a client that
  never reads keeps a bounded queue through 600 rounds of broadcasts (planted faults
  `NoSecretCheck`, `UnboundedQueue`);
- `tests/discovery.rs`: stale records (a dead endpoint, another server on the recorded port, a
  silent program) recognised, skipped and swept; private files;
- `tests/compat.rs`: a newer server's stream with unknown types, fields and values; a newer
  client's unknown message; every golden line decodes with nothing unknown;
- `tests/session.rs`: re-elaboration, debounce, unreadable files, the session thread.

Each gate has planted faults that must turn it red. They are test machinery: the fault enums,
`dag::with_fault` and the `fault` fields of `HubConfig`, `ProbeOptions` and `ClientOptions` exist
only with the feature `planted-faults` (switched on by the crate's own tests through a
dev-dependency); a normal build has none of them. The test targets that plant faults require the
feature (`required-features` in `Cargo.toml`), so a published package builds its other tests
without them. The golden lines and the shared step fixtures
of `oxilean-elab` are not in the published package: a test that needs them skips with a message
there (`tests/data_gate`), and fails when they are missing inside the repository.

License: Apache-2.0.
