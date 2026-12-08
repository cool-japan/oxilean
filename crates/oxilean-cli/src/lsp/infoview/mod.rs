//! The infoview side of the language server.
//!
//! - [`elaborations`]: every open document elaborated through the frontend (one infoview file
//!   session per URI).
//! - [`goals`]: `oxilean/plainGoal`, `oxilean/tacticState` and the tactic hover, from the
//!   snapshot and the info tree of the elaboration.
//! - [`side_channel`]: the infoview protocol served next to the language server for
//!   `oxilean-tui --attach`.
//! - [`bridge`]: conversions between the server's JSON and the protocol's serde types.

pub mod bridge;
pub mod elaborations;
pub mod goals;
pub mod side_channel;

pub use elaborations::Elaborations;
pub use side_channel::{SideChannel, SideChannelOptions};
