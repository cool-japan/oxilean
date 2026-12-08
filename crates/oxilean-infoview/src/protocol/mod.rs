//! The protocol: hand-written serde types, exchanged as JSON lines in both directions.
//!
//! - [`messages`]: [`ServerMessage`] (server to client) and [`ClientMessage`] (client to
//!   server), [`PROTOCOL_VERSION`], [`encode_line`] / [`decode_line`];
//! - [`snapshot`]: the [`Snapshot`] (the declaration under the cursor, its proof DAG, the
//!   current node, the flow slots, the outline);
//! - [`flow`]: the data-flow DAG and the states of the two flow slots;
//! - [`types`]: positions, ranges, goals, diagnostics, statuses;
//! - [`compat`]: the compatibility rule (unknown message types, fields and enumeration values
//!   from a newer peer), applied by [`decode_server_line`] / [`decode_client_line`].
//!
//! One casing everywhere: `snake_case`, for field names and enum values. Every message is a JSON
//! object with a `type` field. `PROTOCOL.md` in the crate has an example of every message.

pub mod compat;
pub mod flow;
pub mod messages;
pub mod snapshot;
pub mod types;

pub use compat::{decode_client_line, decode_server_line, Decoded, Unknown};
pub use flow::*;
pub use messages::*;
pub use snapshot::*;
pub use types::*;
