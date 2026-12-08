//! The transports: std threads only, no async runtime.
//!
//! - [`Hub`]: the server side shared by every transport. It sends `Connected` to a client at
//!   once, broadcasts every [`crate::protocol::ServerMessage`] to all clients, answers `Ready`
//!   with the last cursor, snapshot and diagnostics, and passes `Navigate` / `SetCursor` to the
//!   application ([`Incoming`]).
//! - [`InProcessClient`]: a client in the same process (the TUI's standalone mode).
//!   Every client has a bounded queue ([`queue`]); a TCP client is served only once it
//!   presented the secret of the discovery record.
//! - [`listen_tcp`]: TCP on 127.0.0.1 only; [`listen_unix`]: a Unix domain socket (Unix);
//!   [`listen_in`]: the platform's choice; [`listen_and_publish`]: the same, with the server's
//!   record published in the discovery directory.
//! - [`StreamClient`]: the client over TCP or a Unix socket; it decodes by the compatibility
//!   rule ([`crate::protocol::compat`]).
//! - [`discovery`]: the per-user directory and one record file per server.
//! - [`probe`]: which recorded servers are alive (a handshake per record), stale records.
//!
//! On a stream, every message is one JSON line (UTF-8, `'\n'`-terminated, at most
//! [`crate::protocol::MAX_LINE_BYTES`]).

pub mod client;
pub mod conn;
pub mod discovery;
pub mod hub;
pub mod probe;
pub mod queue;
pub mod server;

pub use client::{ClientEvent, ClientOptions, InProcessClient, InfoviewClient, StreamClient};
pub use discovery::{default_dir, list_records, write_record, DiscoveryRecord, Endpoint};
#[cfg(any(test, feature = "planted-faults"))]
pub use hub::TransportFault;
pub use hub::{ClientId, Hub, HubConfig, Incoming, Trust};
#[cfg(any(test, feature = "planted-faults"))]
pub use probe::ProbeFault;
pub use probe::{
    live_servers, probe_dir, sweep_stale, ProbeOptions, ServerEntry, ServerState, StaleReason,
    CONNECTED_WAIT,
};
pub use queue::{ClientQueue, QueueStats, CLIENT_QUEUE_LIMIT};
#[cfg(unix)]
pub use server::listen_unix;
pub use server::{listen_and_publish, listen_in, listen_tcp, Listener};
