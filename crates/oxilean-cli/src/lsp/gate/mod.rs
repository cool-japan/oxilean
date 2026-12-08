//! The language-server gate (G-j, G-k): tests that drive the shipped server loop
//! (`run_server_with_io`, the production dispatcher, the side channel) over pipes, on the step
//! fixtures of `oxilean-elab` (real Lean's records next to each source), with a planted fault
//! for every check. `show_document_tests` (step 2k): the editor's answers to
//! `window/showDocument` and the discovery record of a running server. `term_tests` (step 3a):
//! hover, go-to-definition, references and highlight from the term information.
//! `plain_goal_tests`: `oxilean/plainGoal` at every position of every step fixture against
//! real Lean, every difference in a pinned, named class; the tactic hover against plainGoal.
//! `side_channel_tests`: what reaches a side-channel client and the editor through the side
//! channel (another file's elaboration, `navigate` URIs, the TCP fallback and its secret).

mod diagnostics_tests;
mod harness;
mod oracle;
mod plain_goal_tests;
mod show_document_tests;
mod side_channel_tests;
mod term_tests;
mod tests;
