//! `oxilean-tui`: a terminal infoview for OxiLean. It runs next to any editor, follows the
//! cursor, and draws the proof under it.
//!
//! # This library is the program
//!
//! The crate is published for the binary `oxilean-tui`. Its library is the program's
//! implementation, public so that the integration tests can drive the update and the view; it
//! carries no stability promise: any item can change in any release, including a patch release.
//! A program that wants the infoview's data should use the protocol crate `oxilean-infoview`,
//! whose wire format has a version and a compatibility rule.
//!
//! The data comes from [`oxilean_infoview`]: either the TUI elaborates a file itself
//! (standalone: the file session, re-elaborated when the file changes) or it follows
//! `oxilean lsp` through the side channel (`--attach`). Inspired by
//! [lean-tui](https://codeberg.org/wvhulle/lean-tui); no code of lean-tui is used.
//!
//! # Architecture
//!
//! A pure core in the library, a thin binary:
//!
//! - [`model`]: everything the TUI knows;
//! - [`message`]: the inputs ([`message::Msg`]) and the effects ([`message::Effect`]);
//! - [`update`]: `update(&mut Model, Msg) -> Vec<Effect>`; it also builds the graph scene,
//!   once per snapshot, resize or layout setting;
//! - [`view`]: `view(&Model, &mut Frame) -> Vec<ClickTarget>`, drawing only;
//! - [`scene`]: what the graph modes draw: box contents, the layered layout, edge routing,
//!   navigation regions;
//! - [`keys`]: every key binding in one table (dispatch, help and status bar);
//! - [`app`]: the runner: command line, terminal (panic hook, restore), sources, event loop.
//!
//! # Display modes
//!
//! 1. Compact: Before / Current / After columns, coloured by the step's diff.
//! 2. Semantic tableau (the default): every step a box in a layered tree.
//! 3. Compact tree: a steps sidebar beside the current state.
//! 4. Data flow: the data-flow DAG of the term under the cursor, or the slot's named state.
//! 5. Effect flow: the effect slot's named state (this release has no effect graph).
//!
//! A declaration without a trace shows its named reason and diagnostics; a tactic OxiLean does
//! not run shows the named outcome `unsupported tactic: X` and the steps after it in its
//! sequence are not run. The goals shown are the ones OxiLean's elaborator computed; where they
//! are known to differ from Lean's (printing, constructs that need the elaborator core that
//! OxiLean does not have yet), the README section "What OxiLean elaborates today" names them.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod app;
pub mod areas;
#[cfg(any(test, feature = "planted-faults"))]
pub mod faults;
#[cfg(not(any(test, feature = "planted-faults")))]
mod faults;
pub mod keys;
pub mod message;
pub mod model;
pub mod scene;
pub mod servers;
pub mod state;
pub mod text;
pub mod theme;
pub mod update;
pub mod view;

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The line `oxilean-tui --version` prints.
pub fn version_line() -> String {
    format!(
        "oxilean-tui {VERSION} (infoview protocol {})",
        oxilean_infoview::PROTOCOL_VERSION
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_line_names_the_protocol() {
        let line = super::version_line();
        assert!(line.starts_with("oxilean-tui "));
        assert!(line.contains("protocol"));
    }
}
