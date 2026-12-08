//! `oxilean-infoview`: the protocol, the analyses and the transports of OxiLean's infoviews
//! (the terminal infoview `oxilean-tui` and the side channel of `oxilean lsp`).
//!
//! # What is here
//!
//! - [`protocol`]: hand-written serde types, exchanged as JSON lines in both directions, with a
//!   protocol version ([`PROTOCOL_VERSION`]). One casing everywhere: `snake_case`.
//! - [`snapshot_at`]: the [`Snapshot`] of an elaborated file
//!   ([`oxilean_elab::frontend::FileElab`]) for one cursor position: the declaration under the
//!   cursor (name, kind, status, parameters and type, diagnostics), its proof DAG and the
//!   current node, the data-flow slot (the DAG of the term under the cursor, or its named
//!   state), the effect-flow slot (its named state: this release has no effect graph), the
//!   elaborated header, and the outline of the file.
//! - [`flow`]: the data-flow DAG of a term (built from the parsed term and the elaborator's
//!   term information), the states of both flow slots, and the elaborated header; built once
//!   per elaboration and declaration ([`flow::FlowGraphs`], [`snapshot_cached`]).
//! - [`dag`]: the proof DAG built from the traced tactic steps (goal lineage, orphans,
//!   completion), goal diffs, and the current node by Lean's infoview rule.
//! - [`session`] (feature `session`, default): a file, its last elaboration, re-elaboration
//!   when it changes, snapshots for any cursor.
//! - [`transport`] (feature `transport`, default): an in-process channel, TCP on 127.0.0.1, a
//!   Unix domain socket (Unix), one discovery record per server, and the handshake check of
//!   the records.
//!
//! # Features
//!
//! | feature | default | gives | brings in |
//! |---|---|---|---|
//! | (none) | | [`protocol`]: the wire format only | `serde`, `serde_json` |
//! | `analysis` | yes | [`snapshot_at`], [`dag`], [`flow`], `convert` | the elaborator (`oxilean-elab`, `oxilean-kernel`, `oxilean-parse`) |
//! | `session` | yes | [`session`] (implies `analysis`) | file system, threads |
//! | `transport` | yes | [`transport`] | sockets, threads, `getrandom` (the TCP secret) |
//! | `planted-faults` | no | the planted faults of the gates | test machinery, not for use |
//!
//! A client that only reads and writes the messages (`default-features = false`) builds the
//! wire types alone. Without `session` and `transport` the crate has no file system, thread or
//! network code and builds for `wasm32-unknown-unknown`.
//!
//! # The protocol in brief
//!
//! Every message is one JSON object on one line, with a `type` field.
//!
//! | direction | `type` | content |
//! |---|---|---|
//! | server → client | `connected` | `protocol_version`, `server` {`name`, `version`}, `file_uri`, `editor`, `mode` (`standalone` / `lsp`) |
//! | server → client | `cursor` | `uri`, `position`, `source` |
//! | server → client | `snapshot` | the [`Snapshot`] fields |
//! | server → client | `diagnostics` | `uri`, `generation`, `items` |
//! | server → client | `error` | `message` |
//! | server → client | `file_focused` | `uri` |
//! | server → client | `file_closed` | `uri` |
//! | client → server | `ready` | optional `protocol_version`, `client` |
//! | client → server | `navigate` | `uri`, `position` |
//! | client → server | `set_cursor` | `uri`, `position` |
//!
//! A server sends `connected` as the first message of every connection, at once. It answers
//! `ready` with the last `cursor`, `snapshot` and `diagnostics` it broadcast (or an `error` when
//! the client's protocol version differs); a `file_closed` makes it forget those of that file. Positions are 0-based lines and UTF-16 columns (the
//! LSP convention) plus UTF-8 byte offsets (`byte`; a client may leave it out).
//!
//! `PROTOCOL.md` in the crate has the full format with an example of every message (the
//! examples are the golden lines of the tests).
//!
//! ```
//! use oxilean_infoview::protocol::{decode_line, encode_line, ClientMessage, Position};
//!
//! let msg = ClientMessage::SetCursor {
//!     uri: "file:///work/a.lean".into(),
//!     position: Position::lsp(3, 4),
//! };
//! let line = encode_line(&msg).expect("encodable");
//! assert_eq!(
//!     line,
//!     "{\"type\":\"set_cursor\",\"uri\":\"file:///work/a.lean\",\"position\":{\"line\":3,\"character\":4}}\n"
//! );
//! let back: ClientMessage = decode_line(&line).expect("decodable");
//! assert_eq!(back, msg);
//! ```
//!
//! # A snapshot
//!
//! ```
//! use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
//! use oxilean_infoview::{snapshot_at, protocol::{Position, ProofState}};
//!
//! let src = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
//! let (mut env, _) = environment(EnvSetup::Prelude);
//! let file = elaborate_source(src, &mut env, &FrontendOptions::default());
//! // The cursor at the start of `exact`: the goal before it.
//! let snap = snapshot_at(&file, Position::lsp(1, 2));
//! let block = snap.block.expect("a declaration under the cursor");
//! assert_eq!(block.name.as_deref(), Some("t"));
//! match block.proof {
//!     ProofState::Traced { dag, current } => {
//!         assert_eq!(current.goals.len(), 1);
//!         assert_eq!(current.goals[0].target, "p");
//!         assert!(dag.nodes.iter().any(|n| n.name == "exact"));
//!     }
//!     ProofState::Untraced { reason } => panic!("not traced: {reason:?}"),
//!     // `ProofState` is `#[non_exhaustive]`: `Unknown` (a newer peer's state) and states added
//!     // later land here.
//!     other => panic!("another proof state: {other:?}"),
//! }
//! ```
//!
//! # The proof DAG
//!
//! Nodes are the traced steps (dense ids equal to their index), with their text, range, goals
//! before and after, the goal diff, completion, error, the named outcome
//! `unsupported tactic: <name>`, diagnostics and time. `parent` / `children` follow the goal
//! lineage: a step's parent is the step that created the goal it works on; orphans are listed
//! with the reason. The exact definitions are in [`dag::build`].
//!
//! # The current node
//!
//! The steps the infoview shows for a cursor are chosen by the rule of Lean's language server
//! (innermost covering step, trailing whitespace included, the indentation rule for a cursor
//! after a block, before/after by position, several results for a tactic run at one place more
//! than once). The rule is in [`dag::cursor`]; the gate compares it with real Lean at every
//! character position of the compared fixtures.
//!
//! # Declarations without a trace
//!
//! A declaration without traced steps carries the named reason ([`protocol::UntracedReason`]):
//! no `by` block (a term proof: Lean shows no tactic goals either), not reached by the
//! elaborator (with the declaration's first error), not processed (an earlier error stopped the
//! run), or tracing switched off. Nothing is keyed on a declaration name or a message text.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "analysis")]
pub mod convert;
#[cfg(feature = "analysis")]
pub mod dag;
mod faults;
#[cfg(feature = "analysis")]
pub mod flow;
pub mod protocol;
#[cfg(feature = "session")]
pub mod session;
#[cfg(feature = "analysis")]
pub mod snapshot;
#[cfg(feature = "transport")]
pub mod transport;

pub use protocol::{ClientMessage, ServerMessage, Snapshot, PROTOCOL_VERSION};
#[cfg(feature = "analysis")]
pub use snapshot::{snapshot_at, snapshot_cached, snapshot_with};
