//! **The context tracker's planted faults** (feature `instrument-faults`), each a pass of the
//! context gates ([`gold::gates::measure`]) that must break exactly the expectations it names
//! (and no other). Run `context_causes` of `tests/gold_context.rs` first (the cause lists).
//!
//! * `fault_open_oldest_first`: open declarations searched oldest first;
//! * `fault_options_kept_at_end`: options not restored at `end`;
//! * `fault_drop_unscoped_long_single`: an `open` of one dotted name (two or more components)
//!   the file did not register reports `unknown namespace` (Verifier 1's fault).

mod gold;

use gold::gates::{fault, setup, Plant};
use gold::report::check;
use oxilean_syntax::env::TrackerFault;

fn tracker_fault(name: &str, f: TrackerFault, breaks: &[&str]) {
    let s = setup();
    fault(
        &s,
        name,
        Plant {
            tracker: Some(f),
            ..Plant::NONE
        },
        breaks,
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_open_oldest_first() {
    tracker_fault(
        "fault-open-oldest-first",
        TrackerFault::OpenOldestFirst,
        &[check::NS_OPEN],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_options_kept_at_end() {
    tracker_fault(
        "fault-options-kept-at-end",
        TrackerFault::OptionsKeptAtEnd,
        &[check::EFFECTS],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_drop_unscoped_long_single() {
    tracker_fault(
        "fault-drop-unscoped-long-single",
        TrackerFault::DropUnscopedLongSingle,
        &[check::NS_OPEN, check::EFFECTS, check::MISSED],
    );
}
