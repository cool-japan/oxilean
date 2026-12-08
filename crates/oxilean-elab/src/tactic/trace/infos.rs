//! A trace's steps as `TacticInfo` nodes of an info tree: one node per step, nested as the steps
//! are (a combinator's node holds the nodes of the tactics it ran), with the goals before and
//! after the step ([`GoalInfo::from_view`], which keeps the rendered goal).
//!
//! The frontend adds them under each command's `CommandInfo`
//! (`frontend::tactics::push_tactic_infos`); an [`crate::ElabContext`] with an info-tree builder
//! (`ElabContext::set_info_builder`) adds the steps of each `by` block it elaborates.

use super::types::{DeclTrace, GoalView, TraceStep};
use crate::info_tree::{GoalInfo, InfoTreeBuilder, TacticStateInfo};

fn state_info(goals: &[GoalView]) -> TacticStateInfo {
    TacticStateInfo::with_goals(goals.iter().map(GoalInfo::from_view).collect())
}

/// Adds the steps of `trace` to `builder` under its current node; `range_of` gives a step's
/// source range (start, end) in the builder's offsets.
pub fn push_trace_infos(
    builder: &mut InfoTreeBuilder,
    trace: &DeclTrace,
    range_of: &dyn Fn(&TraceStep) -> (usize, usize),
) {
    fn add(
        builder: &mut InfoTreeBuilder,
        trace: &DeclTrace,
        range_of: &dyn Fn(&TraceStep) -> (usize, usize),
        parent: Option<usize>,
    ) {
        for step in trace.children(parent) {
            let (start, end) = range_of(step);
            builder.push_tactic_info(
                start,
                end,
                state_info(&step.goals_before),
                state_info(&step.goals_after),
            );
            add(builder, trace, range_of, Some(step.id));
            builder.close_frame();
        }
    }
    add(builder, trace, range_of, None);
}
