//! **The context tracker's planted faults** (feature `instrument-faults`), each a pass of the
//! context gates ([`gold::gates::measure`]) that must break exactly the expectations it names
//! (and no other). Run `context_causes` of `tests/gold_context.rs` first (the cause lists).
//!
//! * `fault_open_oldest_first`: open declarations searched oldest first;
//! * `fault_options_kept_at_end`: options not restored at `end`;
//! * `fault_drop_unscoped_long_single`: an `open` of one dotted name (two or more components)
//!   the file did not register reports `unknown namespace` (Verifier 1's fault);
//! * `fault_state_no_decrement` (the snapshot timing pass, [`gold::timing`]): the ordered state
//!   does not decrement the counts of a removed entry's tokens.

mod gold;

use gold::gates::{fault, setup, Plant};
use gold::report::check;
use oxilean_syntax::env::{StateFault, TrackerFault};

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
        &[check::NS_OPEN, gold::table::PINS_MOVED],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_options_kept_at_end() {
    tracker_fault(
        "fault-options-kept-at-end",
        TrackerFault::OptionsKeptAtEnd,
        &[check::EFFECTS, gold::table::PINS_MOVED],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_drop_unscoped_long_single() {
    tracker_fault(
        "fault-drop-unscoped-long-single",
        TrackerFault::DropUnscopedLongSingle,
        &[
            check::NS_OPEN,
            check::EFFECTS,
            check::MISSED,
            gold::table::PINS_MOVED,
        ],
    );
}

/// I2 (W8 leftovers check, F2): removing an entry does not decrement its tokens' counts. The
/// comparison of the incremental state with the one rebuilt from the active entries fails
/// itself (not only the pinned sum of the token tables).
#[test]
#[ignore = "a planted fault of the snapshot timing pass over the whole gold dump"]
fn fault_state_no_decrement() {
    let s = setup();
    gold::timing::snapshot_timing(
        &s,
        "fault-state-no-decrement",
        Plant {
            state: Some(StateFault::NoDecrement),
            ..Plant::NONE
        },
    )
    .assert_caught(&[
        gold::timing::names::REBUILT_DIFFERENT,
        gold::timing::names::TOKENS,
    ]);
}
