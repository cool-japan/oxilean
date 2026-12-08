//! The alternatives `| ctor x y => tacs` of `cases … with` and `induction … with`, run as Lean's
//! `ElimApp.evalAlts` runs them (`Lean/Elab/Tactic/Induction.lean`):
//! - the head `cases h with` (the tactic up to and including `with`) is a node of its own
//!   (`mkInitialTacticInfoForInduction`), a [`StepKind::Part`] step holding the alternatives:
//!   before, the main goal; after, the goals the alternatives left;
//! - the alternatives run in the order they are written (not in constructor order); a named
//!   alternative covers its constructor, `_` every constructor not covered yet;
//! - each covered constructor's goal runs the right-hand side inside a header node on
//!   `| ctor x y =>` (`evalAlt`), a [`StepKind::AltHeader`] step: before, the alternative's goal;
//!   after, the goals its tactics left (the goal is admitted outside the header, as
//!   `closeUsingOrAdmit` does);
//! - a constructor no alternative covers is the error "alternative '…' has not been provided".
//!
//! The goals of the constructors are created by the tactic: they get keys of the tactic's run,
//! numbered in the order the alternatives take them up.

use super::leaf_intro::{span_text, sub_span};
use super::leaf_tactics::{main_goal, not_checked, tokens, LeafResult};
use super::lineage::KeySource;
use super::recorder;
use super::types::{GoalOrigin, StepKind};
use super::walker::{with_goals, LeafError, StepCtx, Walker};
use crate::tactic::functions::fresh_mvar_id;
use crate::tactic::{Goal, TacticState};
use oxilean_parse::{AltRhs, Span, TacticAlt, TacticArg, TacticCall, TacticNode};

/// The alternatives of `call`, in source order.
pub(super) fn alternatives(call: &TacticCall) -> Vec<&TacticAlt> {
    call.args
        .iter()
        .filter_map(|a| match a {
            TacticArg::Alt(alt) => Some(alt),
            _ => None,
        })
        .collect()
}

/// Whether the alternative's name `written` (`inl`, `Or.inl`) names the constructor `short`.
fn names_ctor(written: &str, short: &str) -> bool {
    written == short || written.ends_with(&format!(".{short}"))
}

/// The character span of the header `| ctor x y =>` of `alt`: from the `|` to the end of `=>`
/// (to the last name when the arrow is not found).
fn header_span(node: &TacticNode, alt: &TacticAlt) -> Span {
    let last = alt.lhs.last().map_or(alt.span.start, |t| t.span.end);
    let end = recorder::token_after(last, alt.span.end, &["=>"]).map_or(last, |s| s.end);
    sub_span(node, alt.span.start, end)
}

impl Walker<'_, '_> {
    /// Runs the alternatives of `call` (see the module documentation). `ctors` are the short
    /// names of the constructors, in order; `name_case(walker, i, alt)` gives the goals of
    /// constructor `i` with the alternative's names applied.
    pub(super) fn run_alts(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
        ctors: &[String],
        mut name_case: impl FnMut(&mut Self, usize, &TacticAlt) -> Result<Vec<Goal>, LeafError>,
    ) -> LeafResult {
        let main = main_goal(state)?.clone();
        let rest: Vec<Goal> = state.goals.iter().skip(1).cloned().collect();
        let owner = step.map(|s| s.id);
        let toks = tokens(call);
        let head_end = toks
            .iter()
            .find(|t| t.value == "with")
            .map_or(node.span.end, |t| t.span.end);
        let head_span = sub_span(node, node.span.start, head_end);
        let head_text = span_text(node, &head_span);
        let head = self.open_within(
            step,
            StepKind::Part,
            ("with", &head_text),
            &head_span,
            std::slice::from_ref(&main),
            Some(0),
        );
        let source = step.and_then(|s| {
            s.path.as_ref().map(|path| KeySource {
                decl: self.decl.clone(),
                step: path.clone(),
                run: s.run,
                origin: GoalOrigin::Step,
            })
        });
        let mut base = with_goals(state, Vec::new());
        let mut remaining: Vec<usize> = (0..ctors.len()).collect();
        let mut next_index = 0;
        let result = (|| -> Result<(), LeafError> {
            for alt in alternatives(call) {
                let written = alt.lhs.first().map_or("_", |t| t.value.as_str());
                let covered: Vec<usize> = if written == "_" {
                    std::mem::take(&mut remaining)
                } else {
                    let Some(pos) = remaining
                        .iter()
                        .position(|&i| names_ctor(written, &ctors[i]))
                    else {
                        return Err(not_checked(format!("invalid alternative name '{written}'")));
                    };
                    vec![remaining.remove(pos)]
                };
                let AltRhs::Tactics(seq) = &alt.rhs else {
                    return Err(not_checked(
                        "an alternative without tactics is not supported",
                    ));
                };
                for i in covered {
                    let mut goals = name_case(self, i, alt)?;
                    if let Some(source) = &source {
                        for g in goals.iter_mut() {
                            g.key = Some(source.key(next_index));
                            next_index += 1;
                            g.parent = main.key.clone();
                            g.mvar_id = fresh_mvar_id();
                        }
                    }
                    let span = header_span(node, alt);
                    let text = span_text(node, &span);
                    let without =
                        super::faults::active(super::faults::TraceFault::AltHeadersWithoutStep);
                    let header = (!without).then(|| {
                        self.open_within(
                            step,
                            StepKind::AltHeader,
                            (written, &text),
                            &span,
                            &goals,
                            None,
                        )
                    });
                    let inner = with_goals(&base, goals);
                    base = self
                        .close_or_admit_in(&base, inner, seq, Vec::new(), owner, header)
                        .map_err(LeafError::Fail)?;
                }
            }
            if let Some(&i) = remaining.first() {
                return Err(not_checked(format!(
                    "alternative '{}' has not been provided",
                    ctors[i]
                )));
            }
            Ok(())
        })();
        self.close_open(head, &base.goals);
        result?;
        Ok(with_goals(&base, rest))
    }
}
