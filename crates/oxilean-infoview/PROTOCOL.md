# The OxiLean infoview protocol (version 1)

The protocol between an infoview server (the side channel of `oxilean lsp`, or `oxilean-tui` in
its standalone mode) and its clients (the terminal infoview). The Rust types are in
`src/protocol/` of this crate; this file is the format. Every example below is a golden line of
the tests (`tests/golden/messages.jsonl`); `tests/protocol.rs` checks that this file shows each
of them.

## Framing

- One message is one JSON object on one line: UTF-8, ended by `\n` (a `\r` before it is
  ignored). A line longer than 64 MiB is refused.
- Both directions use the same framing.
- Every message has a `type` field.
- **One casing everywhere: `snake_case`**, for every field name and every enum value
  (`type`, `state`, `reason`, `status`, `place`, `kind`, `change`, `side`, `severity`, `stage`,
  `binder`, `mode`, `source`, `why`, `transport`).
- Optional fields are `null` (server messages) or may be left out (client messages: `byte` of a
  position, the fields of `ready`; `secret` is required on TCP, see "Session"). A field added after version 1 is left out when it is empty
  (`connected.instance`, `connected.workspace_folders`), so the lines of an older peer stay as
  they were. A receiver treats an absent optional field and a `null` (or, for such an added
  field, an empty `[]` / `{}`) one alike.
- Unknown message types, fields and enum values are not errors: see "Compatibility".

## Versions

`protocol_version` is `1`. The server sends it in `connected`; a client may send its own in
`ready`.

- **The version changes only on a breaking change**: a field removed or renamed, a field whose
  meaning or type changes, a field that becomes required, an enum value whose meaning changes, or
  a change of the framing, the session order or the position convention. Adding a message type,
  an optional field or an enum value is not a breaking change and keeps the version (the
  receivers of this version handle them by "Compatibility").
- **The flow slots kept version 1.** The slot states of the first drafts
  (`not_yet_produced`, `produced`) were placeholders no peer acted on; the states that replaced
  them (`present`, `not_applicable`, `unsupported`), the `effect_flow` slot without a graph,
  `signature.elaborated` and `unparsed` are new enum values and optional fields under the same
  tags, so a peer of an earlier build decodes them as `unknown` and names them. The same holds
  for the additions of the third round of fixes: the node field `after_not_run` (absent: `false`),
  the admitted reason `unsupported_tactic` (left out when false), the diagnostic severity
  `information` and the cursor place `unparsed_command`.
- **Server**: when the version in `ready` differs from its own, it answers `ready` with an
  `error` that names both versions and sends no replay for it.
- **Client** (`oxilean-tui`): when the version in `connected` differs from its own, it shows an
  error naming both versions and shows nothing else the server sends (its messages may mean
  something else); it keeps the connection and shows the server's `error` messages. A probe of
  a discovery record (see "Discovery") does not follow such a server.

## Compatibility

A receiver of this version keeps working with a peer of a later release for everything it
knows, names once what it does not know, never shows something wrong for it, and never ends a
connection because of it.

| What arrives | Client (`oxilean-tui`) | Server (`oxilean lsp`, the standalone hub) |
|---|---|---|
| a message whose `type` it does not know | ignores the line; shows "newer server: message `x` ignored" once per type | ignores the line; answers one `error` naming the type (once per type and connection); keeps the connection |
| a field it does not know | ignores the field; shows "newer server: field `cursor.color` ignored" once | ignores the field |
| an enum value it does not know | decodes it as the enum's `unknown` value and shows "unknown" (a status, a node kind, a slot state, …), never a guess; shows "newer server: `path` value `v` shown as unknown" once | the same (the client messages have no enums today) |
| a known `type` that does not decode (a required field missing, a wrong JSON type), or a line that is not JSON | malformed: shown as an error, the line is dropped | answers an `error` naming the decode failure; keeps the connection |

The server's column holds for a client it serves; a TCP client that has not presented the secret
yet is refused on any line but its `ready` (see "Session").

How the receiver finds the unknown parts (`src/protocol/compat.rs`): the line is decoded twice,
once as a JSON value and once as the typed message, and the typed message is encoded again and
compared with the value. A key the typed message does not have is an unknown field (path
`type.field.sub`, `[]` for an array element); a string that came back as `unknown` is an unknown
enum value. The fields inside an object whose tag (`status`, `state`, `reason`, `place`,
`transport`, `scope`, `outcome`) is unknown are not named one by one. Every enum of the protocol has the value
`unknown` for this; a peer of this version never sends it.

In Rust (`oxilean_infoview::protocol`) every message struct and enum is `#[non_exhaustive]`, so
that a field or a value added by a later protocol version is not a breaking change of the crate:
a Rust client builds values with the constructors (`Position::new`, `Range::new`,
`ServerInfo::new`, `Diagnostic::new`, …) and gives every `match` on a protocol enum a `_` arm,
which is where a value of a newer crate version lands.

## Positions

```json
{"line": 2, "character": 2, "byte": 73}
```

- `line`: 0-based line;
- `character`: 0-based column in UTF-16 code units (the LSP convention: a character outside the
  BMP, like `𝔸`, counts 2);
- `byte`: UTF-8 byte offset into the file. Always present in server messages; a client may leave
  it out, and the server then computes it from `line` and `character`.

A range is `{"start": position, "end": position}`, half-open.

## Session

1. The client connects (the Unix socket, or TCP on 127.0.0.1; see "Discovery").
2. The server sends `connected` at once.
3. The client sends `ready`; the server answers with the last `cursor`, the last `snapshot` and
   the last `diagnostics` it broadcast (whichever exist; a `file_closed` makes the server forget
   those of that file).
4. From then on the server broadcasts every `cursor`, `snapshot`, `diagnostics`, `file_focused`,
   `file_closed` and `error` to every client. A client may send `set_cursor` (the snapshots
   follow its position) and `navigate` (ask the editor to show a position).

A client that disconnects is dropped; the others are not affected.

**On TCP the client presents the secret.** The Unix socket (mode 0600 in a 0700 directory)
lets only the user connect; TCP on the loopback interface is open to every local account. So a
client on TCP is served only after it presented, in `ready`, the `secret` of the server's
discovery record, which only the user can read:

- before that, its `connected` names the server only (`server`, `mode`, `instance`;
  `file_uri` and `editor` are `null`, `workspace_folders` is left out), and it gets no
  broadcast;
- a `ready` with the secret is answered with a second, full `connected` (the file in focus, the
  editor, the workspace folders), then the replay of step 3, and the client is served from
  then on. A client that answers every `connected` with a `ready` (as `oxilean-tui` does) gets
  the replay twice, which changes nothing;
- a `ready` without the secret or with another one, a `navigate`, a `set_cursor`, a line of an
  unknown type or a line that is not a message gets exactly one `error`, and the server closes
  the connection. Nothing of it reaches the editor or moves the cursor.

A client on the Unix socket (and the standalone TUI's own client) needs no secret; a secret it
sends is ignored.

**A client that stops reading is not followed for ever.** Every client has a bounded queue on
the server: a newer `cursor`, `snapshot` or `diagnostics` replaces the queued one of its type
that the client has not read yet, so a slow client gets the latest of each; when 64 messages of
the other types wait unread, the server closes the connection (a client that connects again gets
the latest state by `ready`).

## Server to client

### `connected`

The first message of every connection.

```json
{"type":"connected","protocol_version":1,"server":{"name":"oxilean-lsp","version":"0.1.7"},"file_uri":"file:///work/Example.lean","editor":"vscode","mode":"lsp","instance":{"pid":4242,"started_at_ms":1796000000000},"workspace_folders":["file:///work"]}
```

- `server`: the program (`name`, `version`);
- `file_uri`: the file in focus, or `null`;
- `editor`: the editor the server follows (`vscode`, `neovim`), or `null`;
- `mode`: `standalone` (the infoview elaborates the file itself) or `lsp` (the language server
  follows the editor);
- `instance` (left out when unknown): the server process, `pid` and `started_at_ms` (milliseconds
  since the Unix epoch). It equals the `pid` and `started_at_ms` of the server's discovery record;
  a client compares them to tell the recorded server from another program on the same endpoint;
- `workspace_folders` (left out when empty): the workspace folders the editor named in
  `initialize` (file URIs), as in the discovery record.

### `cursor`

```json
{"type":"cursor","uri":"file:///work/Example.lean","position":{"line":2,"character":2,"byte":73},"source":"editor"}
```

`source`: `editor` (`oxilean/cursorMoved`), `editor_request` (the position of a hover,
completion, code action or highlight request), `keyboard`, `mouse`, `command_line`,
`cursor_file`, `client` (a client's `set_cursor`).

### `snapshot`

What the infoview shows for the cursor.

```json
{"type":"snapshot","uri":"file:///work/Example.lean","generation":1,"position":{"line":2,"character":2,"byte":73},"at":{"place":"declaration","decl":0},"block":{"decl":0,"name":"t","keyword":"theorem","status":{"status":"admitted","user_sorry":false,"proof_failed":false,"without_term":true,"elab_error":false,"unimplemented":false},"range":{"start":{"line":0,"character":0,"byte":0},"end":{"line":3,"character":10,"byte":92}},"selection":{"start":{"line":0,"character":8,"byte":8},"end":{"line":0,"character":9,"byte":9}},"signature":{"binders":[{"name":"p","binder":"explicit","type":"Prop"},{"name":"q","binder":"explicit","type":"Prop"},{"name":"hp","binder":"explicit","type":"p"},{"name":"hq","binder":"explicit","type":"q"}],"type":"p ∧ q","elaborated":{"state":"elaborated","binders":[{"name":"p","type":"Prop"},{"name":"q","type":"Prop"},{"name":"hp","type":"p"},{"name":"hq","type":"q"}],"type":"p ∧ q"}},"proof":{"state":"traced","dag":{"decl":"t","nodes":[{"id":0,"kind":"block","name":"by","text":"by\n  constructor\n  exact hp\n  exact hq","path":[0],"run":0,"range":{"start":{"line":0,"character":52,"byte":54},"end":{"line":3,"character":10,"byte":92}},"parent":null,"children":[1],"depth":0,"step_parent":null,"step_children":[1],"focus":"t@0^#0/0","works_on":["t@0^#0/0"],"produced":["t@0^#0/0"],"goals_before":[{"key":"t@0^#0/0","parent":null,"user_name":null,"hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p ∧ q","pretty":"p q : Prop\nhp : p\nhq : q\n⊢ p ∧ q","printers_agree":true}],"goals_after":[],"after_not_run":false,"diff":{"goals":[{"change":"closed","before":"t@0^#0/0","after":null,"before_index":0,"after_index":null,"hyps":[],"target":null,"user_name":null}]},"is_complete":true,"error":null,"unsupported":null,"diagnostics":[],"elapsed_us":null},{"id":1,"kind":"by_token","name":"by","text":"by","path":[0],"run":0,"range":{"start":{"line":0,"character":52,"byte":54},"end":{"line":0,"character":54,"byte":56}},"parent":0,"children":[2],"depth":1,"step_parent":0,"step_children":[2,3,4],"focus":"t@0^#0/0","works_on":["t@0^#0/0"],"produced":[],"goals_before":[{"key":"t@0^#0/0","parent":null,"user_name":null,"hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p ∧ q","pretty":"p q : Prop\nhp : p\nhq : q\n⊢ p ∧ q","printers_agree":true}],"goals_after":[],"after_not_run":false,"diff":{"goals":[{"change":"closed","before":"t@0^#0/0","after":null,"before_index":0,"after_index":null,"hyps":[],"target":null,"user_name":null}]},"is_complete":true,"error":null,"unsupported":null,"diagnostics":[],"elapsed_us":null},{"id":2,"kind":"tactic","name":"constructor","text":"constructor","path":[0],"run":0,"range":{"start":{"line":1,"character":2,"byte":59},"end":{"line":1,"character":13,"byte":70}},"parent":1,"children":[3,4],"depth":2,"step_parent":1,"step_children":[],"focus":"t@0^#0/0","works_on":["t@0^#0/0"],"produced":["t@0#0/0","t@0#0/1"],"goals_before":[{"key":"t@0^#0/0","parent":null,"user_name":null,"hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p ∧ q","pretty":"p q : Prop\nhp : p\nhq : q\n⊢ p ∧ q","printers_agree":true}],"goals_after":[{"key":"t@0#0/0","parent":"t@0^#0/0","user_name":"left","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p","pretty":"case left\np q : Prop\nhp : p\nhq : q\n⊢ p","printers_agree":true},{"key":"t@0#0/1","parent":"t@0^#0/0","user_name":"right","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"q","pretty":"case right\np q : Prop\nhp : p\nhq : q\n⊢ q","printers_agree":true}],"after_not_run":false,"diff":{"goals":[{"change":"changed","before":"t@0^#0/0","after":"t@0#0/0","before_index":0,"after_index":0,"hyps":[],"target":{"before":"p ∧ q","after":"p"},"user_name":{"before":null,"after":"left"}},{"change":"changed","before":"t@0^#0/0","after":"t@0#0/1","before_index":0,"after_index":1,"hyps":[],"target":{"before":"p ∧ q","after":"q"},"user_name":{"before":null,"after":"right"}}]},"is_complete":true,"error":null,"unsupported":null,"diagnostics":[],"elapsed_us":null},{"id":3,"kind":"tactic","name":"exact","text":"exact hp","path":[1],"run":0,"range":{"start":{"line":2,"character":2,"byte":73},"end":{"line":2,"character":10,"byte":81}},"parent":2,"children":[],"depth":3,"step_parent":1,"step_children":[],"focus":"t@0#0/0","works_on":["t@0#0/0"],"produced":[],"goals_before":[{"key":"t@0#0/0","parent":"t@0^#0/0","user_name":"left","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p","pretty":"case left\np q : Prop\nhp : p\nhq : q\n⊢ p","printers_agree":true},{"key":"t@0#0/1","parent":"t@0^#0/0","user_name":"right","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"q","pretty":"case right\np q : Prop\nhp : p\nhq : q\n⊢ q","printers_agree":true}],"goals_after":[{"key":"t@0#0/1","parent":"t@0^#0/0","user_name":"right","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"q","pretty":"case right\np q : Prop\nhp : p\nhq : q\n⊢ q","printers_agree":true}],"after_not_run":false,"diff":{"goals":[{"change":"unchanged","before":"t@0#0/1","after":"t@0#0/1","before_index":1,"after_index":0,"hyps":[],"target":null,"user_name":null},{"change":"closed","before":"t@0#0/0","after":null,"before_index":0,"after_index":null,"hyps":[],"target":null,"user_name":null}]},"is_complete":true,"error":null,"unsupported":null,"diagnostics":[],"elapsed_us":null},{"id":4,"kind":"tactic","name":"exact","text":"exact hq","path":[2],"run":0,"range":{"start":{"line":3,"character":2,"byte":84},"end":{"line":3,"character":10,"byte":92}},"parent":2,"children":[],"depth":3,"step_parent":1,"step_children":[],"focus":"t@0#0/1","works_on":["t@0#0/1"],"produced":[],"goals_before":[{"key":"t@0#0/1","parent":"t@0^#0/0","user_name":"right","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"q","pretty":"case right\np q : Prop\nhp : p\nhq : q\n⊢ q","printers_agree":true}],"goals_after":[],"after_not_run":false,"diff":{"goals":[{"change":"closed","before":"t@0#0/1","after":null,"before_index":0,"after_index":null,"hyps":[],"target":null,"user_name":null}]},"is_complete":true,"error":null,"unsupported":null,"diagnostics":[],"elapsed_us":null}],"roots":[0],"edges":[{"from":0,"to":1,"goal":"t@0^#0/0","kind":"focus"},{"from":1,"to":2,"goal":"t@0^#0/0","kind":"focus"},{"from":2,"to":3,"goal":"t@0#0/0","kind":"created"},{"from":2,"to":4,"goal":"t@0#0/1","kind":"created"}],"orphans":[]},"current":{"node":3,"shown":[{"node":3,"side":"before"}],"goals":[{"key":"t@0#0/0","parent":"t@0^#0/0","user_name":"left","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"p","pretty":"case left\np q : Prop\nhp : p\nhq : q\n⊢ p","printers_agree":true},{"key":"t@0#0/1","parent":"t@0^#0/0","user_name":"right","hyp_names":["p","q","hp","hq"],"hyps":[{"names":["p","q"],"type":"Prop"},{"names":["hp"],"type":"p"},{"names":["hq"],"type":"q"}],"target":"q","pretty":"case right\np q : Prop\nhp : p\nhq : q\n⊢ q","printers_agree":true}]}},"data_flow":{"state":"not_applicable","reason":"tactic_proof"},"effect_flow":{"state":"not_applicable","reason":"no_do_block"},"diagnostics":[{"severity":"warning","stage":"unverified","message":"unverified proof: the tactic proof ran to the end but was not checked by the kernel: OxiLean's tactics do not build proof terms yet","range":{"start":{"line":0,"character":8,"byte":8},"end":{"line":0,"character":9,"byte":9}},"decl":0,"precise":true}],"elapsed_us":null},"diagnostics_here":[],"outline":[{"index":0,"name":"t","keyword":"theorem","status":{"status":"admitted","user_sorry":false,"proof_failed":false,"without_term":true,"elab_error":false,"unimplemented":false},"range":{"start":{"line":0,"character":0,"byte":0},"end":{"line":3,"character":10,"byte":92}},"selection":{"start":{"line":0,"character":8,"byte":8},"end":{"line":0,"character":9,"byte":9}},"tactic_blocks":1,"steps":5,"errors":0,"warnings":1}],"file":{"decls":1,"errors":0,"warnings":1,"stopped_early":false,"elapsed_us":null}}
```

Fields:

- `uri`, `generation` (the elaboration it comes from, counted from 1 by the session), `position`;
- `at`: where the cursor is: `{"place": "declaration", "decl": i}` (inside declaration `i`),
  `{"place": "after_declaration", "decl": i}` (after its end, before the next one: the
  parser can end a declaration early, so declaration ranges do not tile the file),
  `{"place": "before_first_declaration"}`, or `{"place": "unparsed_command", "after": i}`
  (in the text of a command the parser did not parse, which no parsed declaration owns;
  `after` is the last parsed declaration before it, or `null`; `block` is then `null` and
  `unparsed` says which command it is);
- `block`: the declaration under the cursor, or `null`:
  - `decl` (outline index), `name` (`null` for an `example`), `keyword` (`theorem`, `def`,
    `example`, …), `status`, `range`, `selection` (where its own warnings go);
  - `signature`: its input and output as written: `binders` (`name`, `binder`: `explicit` /
    `implicit` / `instance` / `strict_implicit`, `type`) and `type`; and, when the file was
    elaborated with term information and the declaration has a header, `elaborated`:
    `{"state": "elaborated", "binders": [{"name", "type"}], "type"}` (the parameter types and
    the result type as the elaborator built them, printed readably) or
    `{"state": "not_elaborated", "cause"}` (the elaborator stopped in the header; `cause` is
    its first error there). Left out otherwise;
  - `proof`: `{"state": "traced", "dag": …, "current": …}` or
    `{"state": "untraced", "reason": …}` (below);
  - `data_flow`: the data-flow DAG of the term under the cursor, or the named reason there is
    none; `effect_flow`: the effect-flow slot, which this version only names (no graph). Both
    are tagged by `state` and never shown by absence (see "Flow slots" below);
  - `diagnostics`: every diagnostic of the declaration; `elapsed_us`.
- `diagnostics_here`: the diagnostics whose range holds the cursor (also parse errors that belong
  to no declaration);
- `unparsed`: when the cursor lies in no parsed declaration but in the text of a command the
  parser did not parse, `{"range", "message"}` (the command's text, from its keyword to the
  next command keyword, and the parser's first error in it); left out otherwise (the slots of
  a `block` say the same when the cursor is after a declaration);
- `outline`: every parsed declaration: `index`, `name`, `keyword`, `status`, `range`,
  `selection`, `tactic_blocks`, `steps`, `errors`, `warnings`;
- `file`: `decls`, `errors`, `warnings`, `stopped_early`, `elapsed_us`.

`status` is one of `checked`, `admitted` (with the flags `user_sorry`, `proof_failed`,
`without_term`, `elab_error` — a term failed to elaborate and was replaced by a sorry, as Lean's
`exceptionToSorry` does; the declaration is added and its error stays — and `unimplemented` — a
term OxiLean cannot build yet stands in, named by a diagnostic of stage `unimplemented` — and
`unsupported_tactic` — a `by` block was stopped by the named outcome "unsupported" (a tactic
OxiLean does not implement, or a term that needs a construct it does not elaborate yet) and no
step failed; the key is left out when the flag is false),
`elaborated`, `elab_error` (the input's error: Lean rejects it too), `unsupported` (valid Lean
that needs a construct OxiLean does not elaborate yet; the diagnostic's sentence names it),
`kernel_error` (kept in the protocol; OxiLean's frontend produces it for no declaration: a term
its kernel rejects is a term OxiLean built, so the declaration is `unsupported` with the
sentence "OxiLean could not check …: its kernel rejected the term …"), `no_declaration`,
`not_reached`.

`keyword` and `name` are those of the declaration inside its attributes, modifiers (`private`,
`protected`, `noncomputable`, `unsafe`, `partial`) and doc comment: `@[simp] theorem h` is
`theorem` `h`, `@[reducible] abbrev d` is `abbrev` `d`. An `example` and an anonymous `instance`
have no `name` (OxiLean's internal key of an example is on no surface). A `#`-command has the
keyword `#check`, `#eval`, … and the status `no_declaration`.

A client names the statuses with words whose claims hold whenever they are shown (the TUI:
`crates/oxilean-tui/src/view/frame.rs status_name`): `checked` (elaborated in full and accepted
by OxiLean's kernel), `admitted (…)` with the reasons `term failed` (`elab_error`), `not built yet`
(`unimplemented`), `sorry` (`user_sorry`), `proof failed` (`proof_failed`), `unsupported step`
(`unsupported_tactic`: a block stopped at a step OxiLean does not run or could not check; the steps
after it were not run) and `no proof term` (`without_term`), `elaborated`, `elaboration error`,
`unsupported`, `kernel error`, `command` (`no_declaration`) and `not reached`.

#### Untraced reasons

| `reason` | meaning |
|---|---|
| `no_tactic_blocks` | no `by` block: a term-mode proof, a definition or a command without a proof (Lean shows no tactic goals either) |
| `not_reached_by_elaborator` | the declaration has `by` blocks, but the elaborator stopped before them; `cause` is its first error (a diagnostic) |
| `not_processed` | an earlier error stopped the run |
| `tracing_off` | the elaboration did not trace tactics |

#### The proof DAG

`dag`: `decl` (the name in the goal keys), `nodes`, `roots` (the top-level `by` blocks), `edges`,
`orphans`. A node (the second node of the example):

```json
{
  "id": 1,
  "kind": "by_token",
  "name": "by",
  "text": "by",
  "path": [
    0
  ],
  "run": 0,
  "range": {
    "start": {
      "line": 0,
      "character": 52,
      "byte": 54
    },
    "end": {
      "line": 0,
      "character": 54,
      "byte": 56
    }
  },
  "parent": 0,
  "children": [
    2
  ],
  "depth": 1,
  "step_parent": 0,
  "step_children": [
    2,
    3,
    4
  ],
  "focus": "t@0^#0/0",
  "works_on": [
    "t@0^#0/0"
  ],
  "produced": [],
  "goals_before": [
    {
      "key": "t@0^#0/0",
      "parent": null,
      "user_name": null,
      "hyp_names": [
        "p",
        "q",
        "hp",
        "hq"
      ],
      "hyps": [
        {
          "names": [
            "p",
            "q"
          ],
          "type": "Prop"
        },
        {
          "names": [
            "hp"
          ],
          "type": "p"
        },
        {
          "names": [
            "hq"
          ],
          "type": "q"
        }
      ],
      "target": "p ∧ q",
      "pretty": "p q : Prop\nhp : p\nhq : q\n⊢ p ∧ q",
      "printers_agree": true
    }
  ],
  "goals_after": [],
  "diff": {
    "goals": [
      {
        "change": "closed",
        "before": "t@0^#0/0",
        "after": null,
        "before_index": 0,
        "after_index": null,
        "hyps": [],
        "target": null,
        "user_name": null
      }
    ]
  },
  "is_complete": true,
  "error": null,
  "unsupported": null,
  "diagnostics": [],
  "elapsed_us": null
}
```

- `id` equals the index; `kind` (the nodes of Lean's info tree): `block` (a whole `by` block),
  `by_token` (the `by` keyword, which holds the block's tactics), `tactic`, `focus_dot` (the `·`
  token), `case_header` (`case tag =>` / `next =>`, covering the header only), `alt_header` (the
  header `| ctor x =>` of an alternative of `cases` / `induction`), `part` (a part of a written
  tactic: one name of `intro a b`, one rule of `rw [r₁, r₂]` with its comma, the closing `]` of
  `rw`, the head `cases h with`), `separator` (`;`, the `<;>` of `t₁ <;> t₂`); `name`, `text`,
  `path` (the written path of the tactic), `run`, `range`;
- `parent` / `children` / `depth`: the goal lineage. A node's parent is the nearest node around
  it (in the step nesting) that works on its focused goal — a bullet, a header, a `by` token, a
  combinator, the written tactic of a part — else the node that created that goal; so the steps
  inside a bullet hang under the bullet. A top-level block is a root; a `by` nested in a term
  hangs under the creator of the goal its goal came from. `edges` hold one edge per goal a node
  works on (`from` → `to`, `goal`, `kind`: `focus` when `from` is the node around `to` that works
  on the goal, `created` when `from` created it). A node that is not a root and has no parent is
  in `orphans` with `why`: `no_goal` (it ran on no goal) or `creator_unknown`;
- `step_parent` / `step_children`: the syntactic nesting of the steps;
- `focus`, `works_on` (the focused goal and every goal the step closed or replaced), `produced`;
- `goals_before`, `goals_after` and `diff`;
- `after_not_run`: the goals after the step are not known, because the step did not run (a named
  outcome such as `unsupported tactic`), or it failed, or such a step stopped it. It holds for
  the step that stopped and every enclosing step up to the recovery point (a step holding a `·`,
  the step above a `by` block, a `case` / `next` header or a `cases` alternative header), and for
  the `by` token of a block it holds for. Such a node has empty `goals_after` and `diff`, and a
  snapshot whose cursor selects the `after` side of one shows no goals. Lean, which recovers from
  the error, shows the goals from before the failed step there;
- `is_complete`: no error in the step or a step nested in it (errors caught by `first`, `try`,
  `repeat`, `any_goals` aside), and every goal it created is closed, recursively, by complete
  steps;
- `error` (`kind`: `failed`, `unsupported` with `tactic`, `unsolved_goals`; `message`;
  `reported`), `unsupported` (the tactic name of the named outcome
  `unsupported tactic: <name>`), `diagnostics`, `elapsed_us`. `failed` and `unsolved_goals` are
  charged to the user's text: OxiLean holds a certificate that Lean fails at the same place
  (the `verdict` module of `oxilean-elab`). A check of OxiLean that failed without a
  certificate is a named outcome: `kind` `unsupported` with the step's own tactic, and a
  `message` naming OxiLean's limit ("OxiLean could not check this step: …", "OxiLean has goals
  left at the end of this block but cannot tell whether Lean has", …). Only a failure charged
  to the user is caught by `first`, `try`, `repeat`, `any_goals`; a named outcome stops the
  sequence (the user's text may be right, and Lean may take another branch).

A goal: `key` (stable across steps and re-elaborations: `decl@path#run/index`, `^` after the path
for the goal a `by` block starts from), `parent`, `user_name` (the case tag), `hyp_names`, `hyps`
(lines: `names`, `type`, `value`), `target`, `pretty` (as Lean's `$/lean/plainGoal` prints it),
`printers_agree`.

#### Goal diffs

`diff.goals`: one entry per goal after, then one per goal before that is gone. `change` of a
goal after: `unchanged` (same key), `changed` (its `parent` is a goal before), `added`. A goal
before that is neither kept nor the parent of a goal after is gone, and its entry says why (read
in this order; `src/dag/build.rs`, "Goals that are gone"):

| `change` | the goal before |
|---|---|
| `admitted` | it, or a goal descending from it, was admitted inside the step (the step or a step nested in it) by Lean's recovery after a reported error or after goals were left unsolved (at a `by` block, a `·`, a `case` / `next` body, an alternative, `all_goals`): not proved |
| `sorry` | it, or a goal descending from it, was admitted inside the step by the user's `sorry` / `admit`: not proved |
| `set_aside` | still open: a step after the step works on it again (the other goals at a `·`, at a `case` header, at a focusing combinator) |
| `closed` | closed by the step or the steps nested in it |

A node's diff never holds `removed` for a goal. `before` / `after` are keys, `before_index` /
`after_index` index `goals_before` / `goals_after`. `hyps`: per hypothesis name, `added` /
`changed` / `removed` with the types `before` / `after`; `target` and `user_name`:
`{"before", "after"}` when they differ.

A client shows a goal as completed only when its entry is `closed` and the node is done:
`is_complete`, no `error`, and no node of its syntactic subtree (`step_children`, recursively)
with a reported error or the named outcome `unsupported` (a failure caught by `first`, `try`,
`repeat`, `any_goals` — always one charged to the user, see `error` above — is part of a step
that succeeded and does not count).

#### The current node

`current`: `node` (the first selected node, or `null`), `shown` (every selected node with its
`side`, `before` or `after`), `goals` (the selected sides' goals, concatenated). The selection is
Lean's infoview rule: the innermost step covering the cursor, a step's trailing whitespace and
comments included; a cursor after a block that is not indented past its tactics selects the block;
the goals after when the cursor is past the step's start and no nested step ends after it; only
canonical steps are looked at (Lean's `Info.pos?`; a `by` is hanging: the next step around it
decides its indentation); the separator nodes `;` and `<;>` are selected like any step; a tactic run several
times at one place (`all_goals`, `<;>`) gives several selected nodes. Details:
`src/dag/cursor.rs`.

#### Flow slots

`data_flow` (tag `state`):

| `state` | meaning |
|---|---|
| `present` | `dag` (below) and `current`: `{"node"}`, the innermost node whose range holds the cursor, or `null` |
| `not_applicable` | `reason`: `tactic_proof` (the body is a `by` block and the cursor is on no term argument of a tactic), `no_term_under_cursor` (a command without a term body, or the cursor outside every declaration) |
| `unsupported` | `construct` (what was not analysed, in words), `cause` (below), optional `message` |

`effect_flow` (tag `state`; this version has no effect-flow graph):

| `state` | meaning |
|---|---|
| `not_applicable` | `reason`: `no_do_block` (no `do` block the parser read holds the cursor) |
| `unsupported` | `construct` (`do`, `command`), `cause`, optional `message` |

`cause`: `command_not_parsed` (the cursor is in a command the parser did not parse; `message` is
the parser's first error in it), `do_not_elaborated` (a `do` block: OxiLean does not elaborate
`do`), `not_reached_by_elaborator` (the elaborator stopped before the term; `message` is the
declaration's first error), `no_term_information` (OxiLean records no term information for the
construct), `term_info_not_recorded` (the file was elaborated without term information). A
later version may add `{"state": "present", …}` to `effect_flow`: a client of this version
decodes it as `unknown` and says so ("Compatibility"), so adding the graph is not a breaking
change.

`dag`: `scope` (`{"scope": "declaration_body"}` or `{"scope": "tactic_term", "tactic"}`: the
declaration's value, or a term argument of a tactic), `range`, `nodes`, `roots` (the nodes
without a parent: the parameters, then the term), `edges`, `errors` (error diagnostics of the
declaration that overlap the term but lie in no node, such as an error over the whole
command), `is_complete` (every root complete, no such error).

A node: `id` (dense, equal to its index), `kind`, `text` (its source), `range`, `binder`
(binding and lambda nodes: `name`, `range` of the name, `type`, `origin`: `parameter`, `fun`,
`let`, `have`, `suffices`, `pattern`, `tactic`), `parent`, `children`, `bindings` (the locals
visible there, `name`, `type`, `introduced` when the node binds it), `expr` (the elaborated
term), `type`, `expected` (each left out when it holds an unsolved metavariable), `outcome`
(tag `outcome`: `elaborated`; `not_elaborated` with `form` and `cause`, where the elaborator
stopped; `part_of_enclosing`, a later binder of a `fun x y => …`, elaborated with the `fun`;
`tactic_block`, a `by` block inside a term, whose proof OxiLean's tactics do not build),
`is_complete` (elaborated, no unsolved metavariable, no error inside, every part complete),
`errors` (the error diagnostics inside its range).

`kind`: `binding` (a parameter, a `let`, a term-mode `have`, a `suffices`; for a tactic term,
each local it uses but does not bind), `lambda` (one binder of a `fun`, or a pattern-matching
`fun`), `branch` (`if`, `match`), `condition` (the condition of an `if`), `condition_part` (an
operand of a top-level `∧`, `∨`, `&&`, `||` of a condition), `match_scrutinee`, `result` (a
value in result position), `other` (any other value that is a node: a `let` value, a `have`
proof, an argument holding a nested construct, a `by` block). A value is one node however
deep; only the constructs nested in it are nodes of their own. An `if` or `match` the
elaborator stopped in is one `not_elaborated` node with no parts; a construct it never reached
has no node.

An edge: `from`, `to`, `kind` (`part`: from a construct to a part, labelled by the part's role:
`body`, `value`, `proof`, `if`, `then`, `else`, `match`, `| pattern =>`, `fn`, `arg k`, …;
`use`: from a binding or lambda node to a node that uses its name, labelled by the name),
`label`, `order` (the edges leaving a node: parts in source order, then uses), `uses`. There is
**one `use` edge per binding and using node**, the using node being the innermost node that
holds the reference, with `uses` counting the references (a name used twice in one application
is one edge with `uses: 2`).

The examples (`tests/golden/flow.jsonl`: the fixture, the cursor byte, and the slot or the
signature there):

```json
{"byte":658,"data_flow":{"current":{"node":2},"dag":{"edges":[{"from":1,"kind":"part","label":"body","order":0,"to":2,"uses":1},{"from":0,"kind":"use","label":"f","order":0,"to":2,"uses":2},{"from":1,"kind":"use","label":"x","order":1,"to":2,"uses":1}],"errors":[],"is_complete":true,"nodes":[{"binder":{"name":"f","origin":"parameter","range":{"end":{"byte":611,"character":12,"line":18},"start":{"byte":610,"character":11,"line":18}},"type":"Nat → Nat"},"bindings":[{"introduced":true,"name":"f","type":"Nat → Nat"}],"children":[],"errors":[],"expected":null,"expr":null,"id":0,"is_complete":true,"kind":"binding","outcome":{"outcome":"elaborated"},"parent":null,"range":{"end":{"byte":611,"character":12,"line":18},"start":{"byte":610,"character":11,"line":18}},"text":"f","type":"Nat → Nat"},{"binder":{"name":"x","origin":"fun","range":{"end":{"byte":651,"character":7,"line":19},"start":{"byte":650,"character":6,"line":19}},"type":"Nat"},"bindings":[{"introduced":false,"name":"f","type":"Nat → Nat"},{"introduced":true,"name":"x","type":"Nat"}],"children":[2],"errors":[],"expected":"Nat → Nat","expr":"fun x => f (f x)","id":1,"is_complete":true,"kind":"lambda","outcome":{"outcome":"elaborated"},"parent":null,"range":{"end":{"byte":662,"character":18,"line":19},"start":{"byte":646,"character":2,"line":19}},"text":"fun x => f (f x)","type":null},{"binder":null,"bindings":[{"introduced":false,"name":"f","type":"Nat → Nat"},{"introduced":false,"name":"x","type":"Nat"}],"children":[],"errors":[],"expected":"Nat","expr":"f (f x)","id":2,"is_complete":true,"kind":"result","outcome":{"outcome":"elaborated"},"parent":1,"range":{"end":{"byte":662,"character":18,"line":19},"start":{"byte":655,"character":11,"line":19}},"text":"f (f x)","type":"Nat"}],"range":{"end":{"byte":662,"character":18,"line":19},"start":{"byte":646,"character":2,"line":19}},"roots":[0,1],"scope":{"scope":"declaration_body"}},"state":"present"},"example":"present: the graph of s01 `twice`, cursor on the inner `f x`","fixture":"s01_term_fun"}
{"byte":440,"data_flow":{"current":{"node":0},"dag":{"edges":[{"from":1,"kind":"use","label":"hp","order":0,"to":0,"uses":1}],"errors":[],"is_complete":true,"nodes":[{"binder":null,"bindings":[{"introduced":false,"name":"p","type":"Prop"},{"introduced":false,"name":"q","type":"Prop"},{"introduced":false,"name":"hp","type":"p"},{"introduced":false,"name":"hq","type":"q"}],"children":[],"errors":[],"expected":"p","expr":"hp","id":0,"is_complete":true,"kind":"result","outcome":{"outcome":"elaborated"},"parent":null,"range":{"end":{"byte":442,"character":29,"line":10},"start":{"byte":440,"character":27,"line":10}},"text":"hp","type":"p"},{"binder":{"name":"hp","origin":"parameter","range":{"end":{"byte":374,"character":38,"line":9},"start":{"byte":372,"character":36,"line":9}},"type":"p"},"bindings":[{"introduced":true,"name":"hp","type":"p"}],"children":[],"errors":[],"expected":null,"expr":null,"id":1,"is_complete":true,"kind":"binding","outcome":{"outcome":"elaborated"},"parent":null,"range":{"end":{"byte":374,"character":38,"line":9},"start":{"byte":372,"character":36,"line":9}},"text":"hp","type":"p"}],"range":{"end":{"byte":442,"character":29,"line":10},"start":{"byte":440,"character":27,"line":10}},"roots":[0,1],"scope":{"scope":"tactic_term","tactic":"exact"}},"state":"present"},"example":"present: the graph of the term of an `exact` (s17 `refine_nested`)","fixture":"s17_term_in_tactic"}
{"byte":154,"data_flow":{"reason":"tactic_proof","state":"not_applicable"},"example":"not_applicable: a tactic proof, cursor on a tactic","fixture":"s03_intro_exact_apply"}
{"byte":105,"data_flow":{"reason":"no_term_under_cursor","state":"not_applicable"},"example":"not_applicable: a structure has no term","fixture":"s16_structures"}
{"byte":377,"data_flow":{"cause":"not_reached_by_elaborator","construct":"declaration body","message":"not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution","state":"unsupported"},"example":"unsupported: the elaborator stopped before the body","fixture":"s01_term_fun"}
{"byte":232,"data_flow":{"cause":"command_not_parsed","construct":"command","message":"parse error: expected declaration, but got )","state":"unsupported"},"example":"unsupported: the command did not parse","fixture":"v08_parse_errors"}
{"byte":399,"effect_flow":{"cause":"do_not_elaborated","construct":"do","state":"unsupported"},"example":"unsupported: a `do` block (OxiLean does not elaborate `do`)","fixture":"s13_do_io"}
{"byte":658,"effect_flow":{"reason":"no_do_block","state":"not_applicable"},"example":"not_applicable: no `do` block","fixture":"s01_term_fun"}
{"byte":232,"effect_flow":{"cause":"command_not_parsed","construct":"command","message":"parse error: expected declaration, but got )","state":"unsupported"},"example":"unsupported: the command did not parse","fixture":"v08_parse_errors"}
{"byte":627,"example":"the header as written and as elaborated","fixture":"s18_term_forms","signature":{"binders":[{"binder":"explicit","name":"f","type":"Nat → Nat"},{"binder":"explicit","name":"g","type":"Nat → Nat"}],"elaborated":{"binders":[{"name":"f","type":"Nat → Nat"},{"name":"g","type":"Nat → Nat"}],"state":"elaborated","type":"Nat → Nat"},"type":"Nat → Nat"}}
{"byte":377,"example":"a header the elaborator stopped in","fixture":"s01_term_fun","signature":{"binders":[{"binder":"explicit","name":"n","type":"Nat"}],"elaborated":{"cause":"OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution","state":"not_elaborated"},"type":"∃ m, m = n + 1"}}
```

### `diagnostics`

All diagnostics of a file, replacing the previous set.

```json
{"type":"diagnostics","uri":"file:///work/Example.lean","generation":1,"items":[{"severity":"warning","stage":"unverified","message":"unverified proof: the tactic proof ran to the end but was not checked by the kernel: OxiLean's tactics do not build proof terms yet","range":{"start":{"line":0,"character":8,"byte":8},"end":{"line":0,"character":9,"byte":9}},"decl":0,"precise":true}]}
```

A diagnostic: `severity` (`error`, `warning`, `information`: the answer of a `#`-command, `e : T` for
`#check e`, or the sentence that OxiLean does not run one; it never makes a command fail, and a peer
that does not know it shows it as unknown), `stage` (`parse`, `elaboration`, `kernel`,
`tactic`, `sorry`, `unverified`, `unimplemented`), `message`, `range`, `decl` (outline index, `null` for a parse
error outside every declaration), `precise`, and for stage `tactic` the `tactic` reference
(`node`, `path`, `tactic`, `error`).

### `error`

```json
{"type":"error","message":"/work/Example.lean: No such file or directory (os error 2)"}
```

The previous snapshot stays valid (for example while an editor saves by renaming).

### `file_focused`

```json
{"type":"file_focused","uri":"file:///work/Other.lean"}
```

### `file_closed`

```json
{"type":"file_closed","uri":"file:///work/Other.lean"}
```

The editor closed the file. When it is the file in focus, its cursor, snapshot and diagnostics
are no longer valid: a client stops showing them, and a later `ready` gets none of them (the
server forgets them). `oxilean lsp` sends it on `textDocument/didClose` of the file in focus.

## Client to server

### `ready`

```json
{"type":"ready","protocol_version":1,"client":"oxilean-tui 0.1.7"}
```

On a TCP endpoint, with the secret of the discovery record:

```json
{"type":"ready","protocol_version":1,"client":"oxilean-tui 0.1.7","secret":"6f78696c65616e2d696e666f766965772d6578616d706c652d7365637265742e"}
```

Every field is optional: `{"type":"ready"}` is a valid message (on the Unix socket). `secret` is
required on TCP (see "Session").

### `navigate`

Ask the editor to show a position.

```json
{"type":"navigate","uri":"file:///work/Example.lean","position":{"line":2,"character":2}}
```

### `set_cursor`

Move the cursor the snapshots are made for.

```json
{"type":"set_cursor","uri":"file:///work/Example.lean","position":{"line":2,"character":2,"byte":73}}
```

## Discovery

Every server writes its own **discovery record**, `infoview-<pid>.json`, into a per-user
directory; several servers (one per editor window) live side by side. The directory, first match
wins:

1. `$OXILEAN_INFOVIEW_DIR` (when set and not empty);
2. on Unix, `$XDG_RUNTIME_DIR/oxilean`;
3. on macOS, `$TMPDIR/oxilean` (per user on macOS);
4. on Windows, `%LOCALAPPDATA%\oxilean`;
5. `$XDG_CACHE_HOME/oxilean`, else `$HOME/.cache/oxilean`.

On Unix the directory gets mode 0700, the record and the socket mode 0600 (the record is created
with that mode, never readable by others in between). A record is written to a temporary name and
renamed. `oxilean lsp` listens from its start and writes its record once it handled `initialize`
(the record then has the editor's workspace folders); it removes the record when it stops, only
if the record still names that process. Content:

```json
{
  "protocol_version": 1,
  "pid": 4242,
  "started_at_ms": 1796000000000,
  "server": {"name": "oxilean-lsp", "version": "0.1.7"},
  "workspace_folders": ["file:///home/me/proofs"],
  "endpoint": {"transport": "unix", "path": "/run/user/1000/oxilean/infoview-4242.sock"}
}
```

`workspace_folders` are the editor's `workspaceFolders`, else its `rootUri`, else its `rootPath`
(as a file URI); empty when the editor named none.

A record of a TCP endpoint also has `"secret"`: 64 hexadecimal digits (32 random bytes from the
operating system) that a client presents in `ready` (see "Session"). A Unix socket's record has
none. Clients never print it (`oxilean-tui --list-servers` leaves it out).

**Live and stale records.** A client checks every record by a handshake, all records in
parallel: it connects and waits for `connected` (5 s in production, `CONNECTED_WAIT`; a live
server sends it at once), then compares `connected.instance` with the record's `pid` and
`started_at_ms`. A record is **stale** when the endpoint refuses the connection (the server is
gone), when nothing or something other than `connected` arrives within the wait (another program
took the port), when another server process answers (another server took the port), or when the
record cannot be read or names an endpoint kind the client does not know. A live server of
another protocol version is not followed either; `oxilean-tui` names it while it waits ("pid N
speaks protocol 2; this oxilean-tui speaks protocol 1"). Stale records are skipped: they never make
attaching fail or hang beyond one wait. **Clients never remove records.** A starting
`oxilean lsp` removes the records proven gone (the endpoint refuses, or another server process
answers), in a thread of its own; a record whose endpoint only stays silent is left (it may be a
hung server).

**Which server a client follows** (`oxilean-tui --attach`): an explicit choice (`--server PID`,
`--workspace PATH`) first; otherwise the live server whose workspace folders contain the current
directory (the most specific folder wins); otherwise the only live server; otherwise the client
asks (a selector of the live servers). When the followed server ends, the client follows only a
new server with the same workspace folders and says it waits for one. `oxilean-tui
--list-servers [--json]` prints the records, live and stale, and that choice.

or `"endpoint": {"transport": "tcp", "host": "127.0.0.1", "port": 50123}` with its `"secret"`.
TCP listens on the loopback interface only, and a client refuses a non-loopback host. The Unix
socket is `infoview-<pid>.sock` in the same directory and is what a server on Unix uses. It falls
back to TCP only when the socket cannot be used: a path longer than the platform's limit (103
bytes on macOS, 107 elsewhere), or a failed bind; on a platform without Unix sockets TCP is the
only choice. The fallback is never silent: `oxilean lsp` writes the reason to its standard error
and, after `initialize`, shows it to the user (`window/showMessage`); `oxilean lsp --verbose`
names the endpoint kind in every case. Client and server have been tested on Unix only; on
Windows the file modes are not set (the secret still guards the TCP endpoint).

A record whose server accepts connections but never answers is not removed automatically; a
client skips it, and it can be removed by hand (`rm` the `infoview-<pid>.json` file named by
`oxilean-tui --list-servers`).
