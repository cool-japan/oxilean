//! Planted faults of the transports and of the decoder, for the gates: each one breaks a rule on
//! purpose, and a named test must turn red under it.
//!
//! Test machinery, not API. A fault is carried by an options value (`HubConfig`,
//! `ClientOptions`, `ProbeOptions`) or passed to a `*_with` function; those fields and functions
//! exist, and the enums below are public (at `transport::TransportFault`,
//! `transport::ProbeFault`, `transport::discovery::RecordFault`, `protocol::compat::DecodeFault`),
//! only with the feature `planted-faults`, which the crate's own tests and the gates of other
//! crates switch on through their dev-dependencies. Without it (a normal build, the published
//! documentation) none of them exists and every fault check is `false`. The faults of the
//! analyses are in `dag::faults`.

/// A planted fault of the transports (for the transport gate only).
#[cfg(feature = "transport")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportFault {
    /// The hub does not send `Connected` when a client connects.
    NoConnectedOnAccept,
    /// The hub ignores `Ready`.
    IgnoreReady,
    /// The hub keeps a closed file's cursor, snapshot and diagnostics and replays them.
    ReplayClosedFile,
    /// A client's queue has no bound: nothing is replaced, nobody is disconnected.
    UnboundedQueue,
    /// A pending (TCP) client is served without the secret, as a trusted one.
    NoSecretCheck,
}

/// A planted fault of the checks (for the discovery gate only).
#[cfg(feature = "transport")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeFault {
    /// The server process in `Connected` is not compared with the record: another server on
    /// the recorded port passes as the recorded one.
    IgnoreIdentity,
}

/// A planted fault of the record writer (for the discovery gate only).
#[cfg(all(feature = "transport", any(test, feature = "planted-faults")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordFault {
    /// The record is written readable by everyone (mode 0644).
    WorldReadable,
}

/// A planted fault of the decoder (for the protocol gate only).
#[cfg(any(test, feature = "planted-faults"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeFault {
    /// An unknown message type is malformed (which a client treats as the end of the
    /// connection) instead of ignored.
    UnknownTypeFatal,
}
