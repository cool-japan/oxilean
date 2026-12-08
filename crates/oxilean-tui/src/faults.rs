//! Planted faults for the gates of this crate: each one breaks a rule on purpose, and named
//! tests must turn red under it. Off unless a test switches one on with `with_fault`, for the
//! current thread only.
//!
//! Test machinery, not API: the module is public (with `with_fault`, [`TuiFault`] and
//! [`ChoiceFault`], the latter also at `servers::ChoiceFault`) only with the feature
//! `planted-faults`, which the crate's own tests switch on through their dev-dependencies.
//! Without it (a normal build, the program, the published documentation) the module is private,
//! `with_fault` does not exist and every fault check is `false`.

#[cfg(any(test, feature = "planted-faults"))]
use std::cell::Cell;

/// A planted fault of the TUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuiFault {
    /// The layered layout places sibling subtrees without resolving their overlaps (breaks
    /// `layout_has_no_overlaps_on_fixtures` and `layout_separates_wide_siblings`).
    NoOverlapResolution,
    /// The navigation regions sit one row below the rows they stand for (breaks
    /// `regions_align_with_drawn_rows` and `selection_highlight_covers_selected_text`).
    RegionsOffByOne,
    /// The horizontal bus of an edge runs halfway between the parent and its children instead
    /// of in the free gap between the layers (breaks `edges_never_cross_a_box`).
    BusBesideParent,
    /// Edges meet every box at its centre column, over the title (breaks
    /// `edge_ports_leave_the_titles_readable`).
    PortsAtCentre,
    /// The update rebuilds the graph layout on every message instead of once per snapshot,
    /// size cap or layout setting (breaks `navigation_keys_do_not_rebuild_the_layout`).
    RebuildEveryUpdate,
    /// A `file_closed` for the file shown is ignored: the stale view stays (breaks
    /// `a_closed_file_is_no_longer_shown`).
    KeepClosedFile,
    /// A node with several parents is laid out under every parent instead of once under its
    /// primary parent (breaks `a_node_with_two_parents_is_placed_once` and
    /// `flow_nodes_with_several_parents_are_placed_once`).
    MultiParentPlacedTwice,
    /// A straight line of one bus crossing a straight line of another is drawn as a junction
    /// (breaks `crossings_drawn_as_junctions_are_caught` and `flow_edges_connect_exactly`).
    CrossingsAsJunctions,
    /// Every bus entering a box uses the same column, so lines of different buses merge
    /// (breaks `two_buses_into_one_box_enter_at_their_own_columns` and
    /// `flow_edges_connect_exactly`).
    SharedEntryColumn,
    /// The navigation regions of a data-flow box are computed from all its bindings, while the
    /// zoom draws only some of them (breaks `flow_regions_equal_the_drawn_rows`).
    FlowRegionsFromAllBindings,
    /// The data-flow legend lists every node kind, present or not (breaks
    /// `flow_legend_lists_exactly_the_kinds_present`).
    LegendListsAllKinds,
    /// Mode 5 says "not applicable" for a slot that says unsupported (breaks
    /// `effect_pane_names_the_slot_state`).
    EffectUnsupportedAsNotApplicable,
    /// The marks of a data-flow box (`✗`, `⊘`) are drawn in the box's kind colour, not in the
    /// colours the legend gives them (breaks `flow_legend_colours_are_the_box_colours`).
    FlowMarksInKindColour,
    /// The regions of a flipped scene keep the rows of the unflipped one, so navigation runs in
    /// another order than the drawing (breaks `flow_down_goes_down_on_the_screen_in_both_directions`
    /// and `flow_regions_equal_the_drawn_rows`).
    FlowRegionsNotMirrored,
    /// A long edge (over several layers) runs down in its target's column instead of its own
    /// free column, through the boxes of the layers between (breaks
    /// `flow_edges_stay_outside_the_boxes`).
    LongEdgeStraightIntoTarget,
    /// A snapshot or diagnostics message of another file than the cursor's is shown (breaks
    /// `another_files_snapshot_and_diagnostics_are_not_shown`).
    ShowOtherFile,
}

/// A planted fault of the server choice (for the gates: the unit table of `tests/servers.rs`).
/// It is carried by `servers::ChoiceContext` and `app::link::LinkConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceFault {
    /// The newest live server wins, whatever the rules say (the behaviour of the single
    /// per-user endpoint file of 0.1.7 before the per-server records).
    NewestServerWins,
}

#[cfg(any(test, feature = "planted-faults"))]
thread_local! {
    static ACTIVE: Cell<Option<TuiFault>> = const { Cell::new(None) };
}

/// Whether `fault` is planted on this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub(crate) fn active(fault: TuiFault) -> bool {
    ACTIVE.with(|a| a.get() == Some(fault))
}

/// Whether `fault` is planted on this thread: never, without the feature `planted-faults`.
#[cfg(not(any(test, feature = "planted-faults")))]
pub(crate) fn active(_fault: TuiFault) -> bool {
    false
}

/// Runs `f` with `fault` planted on this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub fn with_fault<T>(fault: TuiFault, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<TuiFault>);
    impl Drop for Reset {
        fn drop(&mut self) {
            let previous = self.0;
            ACTIVE.with(|a| a.set(previous));
        }
    }
    let previous = ACTIVE.with(|a| a.replace(Some(fault)));
    let _reset = Reset(previous);
    f()
}
