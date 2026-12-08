//! The current node: which steps the infoview shows for a cursor position, and which of their
//! goals, by the rule of Lean's language server (the oracle README, "Which node the infoview
//! shows").
//!
//! Applied to the step tree of a declaration (the steps nested as they ran):
//! - A step covers the cursor at byte `p` when `start ≤ p` and `p < end + max 1 trailing`
//!   (`trailing`: the whitespace and comments after the step), or when the step's trailing
//!   text reaches the end of the file.
//! - Only canonical steps (`TraceStep::canonical`, Lean's `Info.pos?`) are looked at; the
//!   others pass the results of the steps nested in them through.
//! - The tree is walked bottom-up. A covering step replaces the results of the steps nested in
//!   it only when there are none, or when the cursor is at or after its end and every nested
//!   result is *indented* (its step starts in a column right of the cursor's). The result of a
//!   `by` (a block or its `by` token) is *hanging*: the next canonical step around it decides
//!   its indentation instead (indented when the cursor's column is at most that step's). So the
//!   innermost covering step wins, and a cursor on an empty line after a block shows the block.
//! - The goals shown are the goals **after** the step when the cursor is after its start and no
//!   nested step (other than a `by` block nested in a term, which is skipped with everything
//!   inside it) ends after the cursor; otherwise the goals **before**.
//! - A result exactly at the end of its step's trailing text has priority 0, others 1; only the
//!   results of the highest priority are kept. Several can remain (a tactic run once per goal by
//!   `all_goals` or `<;>`); their goals are shown one after the other.
//! - Separator tokens (`;`, the `<;>` of `t₁ <;> t₂`) are steps of their own in the trace, as
//!   in Lean.
//! - The header of `next x =>` has no trailing text: Lean's `next` is the macro
//!   `` `(tactic| case%$nextTk _ $args* =>%$arrowTk $tac) `` (`Init/Tactics.lean`), and
//!   `evalCase` records the header as `mkNullNode #[caseTk, arr]`, whose tokens carry the
//!   synthetic source information of `%$` (positions without trailing whitespace). So the
//!   indentation before a body on the next line belongs to the whole `next` step, whose goals
//!   before are the case goals with inaccessible names (`h✝`). A `case tag =>` header is the
//!   user's own tokens and keeps its trailing text (both measured: `r2_binder_goals`).

use super::faults::{self, AnalysisFault};
use crate::convert;
use crate::protocol::{Current, Goal, ShownNode, Side};
use oxilean_elab::tactic::trace::{DeclTrace, StepKind};
use oxilean_parse::PositionMap;

/// The length of the whitespace and comments (`-- …` to the end of the line, nested `/- … -/`)
/// starting at byte `from` of `text`.
pub fn trailing_len(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let mut i = from.min(bytes.len());
    loop {
        let start = i;
        while i < bytes.len() && (bytes[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        if bytes[i..].starts_with(b"--") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes[i..].starts_with(b"/-") {
            let mut depth = 0usize;
            while i < bytes.len() {
                if bytes[i..].starts_with(b"/-") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"-/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        }
        if i == start {
            return i - from.min(bytes.len());
        }
    }
}

/// The column (in characters) of byte offset `byte`.
fn char_column(map: &PositionMap, byte: usize) -> usize {
    let line = map.line_of_byte(byte);
    let start = map.line_start_byte(line).unwrap_or(0);
    map.text()
        .get(start..byte.max(start))
        .map_or(0, |s| s.chars().count())
}

/// One selected step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    node: usize,
    use_after: bool,
    indented: bool,
    hanging_by: bool,
    priority: u8,
}

struct Tree<'a> {
    trace: &'a DeclTrace,
    map: &'a PositionMap,
    /// The nested steps of every step.
    children: Vec<Vec<usize>>,
    /// Byte range of each step: (start, end).
    ranges: Vec<(usize, usize)>,
    cursor: usize,
}

impl Tree<'_> {
    fn step(&self, i: usize) -> Option<&oxilean_elab::tactic::trace::TraceStep> {
        self.trace.steps.get(i)
    }

    fn canonical(&self, i: usize) -> bool {
        self.step(i).is_some_and(|s| {
            s.canonical
                && !unelaborated_by(s)
                && !(s.kind == StepKind::ByToken
                    && s.parent
                        .and_then(|p| self.step(p))
                        .is_some_and(unelaborated_by))
        })
    }

    /// The header of a `next` (see the module documentation): no trailing text.
    fn without_trailing(&self, i: usize) -> bool {
        self.step(i)
            .is_some_and(|s| s.kind == StepKind::CaseHeader && s.name == "next")
    }

    /// A `by` block nested in a term (Lean's `(by $_)` node, skipped by `hasNestedTactic`).
    fn is_nested_block(&self, i: usize) -> bool {
        self.step(i)
            .is_some_and(|s| s.kind == StepKind::Block && s.parent.is_some() && s.canonical)
    }

    /// A `by`: a block or its `by` token (Lean's `isByBlock`).
    fn is_by(&self, i: usize) -> bool {
        self.step(i)
            .is_some_and(|s| matches!(s.kind, StepKind::Block | StepKind::ByToken))
    }

    /// Lean's `hasNestedTactic`: a canonical step nested in `i` (not a nested `by` and not
    /// inside one) with another range that ends after the cursor.
    fn has_nested_tactic(&self, i: usize, outer: (usize, usize)) -> bool {
        if self.is_nested_block(i) {
            return false;
        }
        let range = self.ranges[i];
        if self.canonical(i) && range.1 > self.cursor && range != outer {
            return true;
        }
        self.children[i]
            .iter()
            .any(|&c| self.has_nested_tactic(c, outer))
    }

    /// When the cursor lies inside step `i`'s own text (up to its end) and the latest step
    /// nested in `i` that starts at or before the cursor has unknown goals after it: the
    /// outermost step below `i` on the way to that step whose goals after are unknown.
    fn stopped_inside(&self, i: usize, not_run: &[bool]) -> Option<usize> {
        let marked = |c: usize| not_run.get(c).copied().unwrap_or(false);
        if faults::active(AnalysisFault::NoStoppedInside)
            || marked(i)
            || self.cursor > self.ranges[i].1
        {
            return None;
        }
        // (start, node, the outermost marked node on the path below `i`).
        let mut latest: Option<(usize, usize, Option<usize>)> = None;
        let mut stack: Vec<(usize, Option<usize>)> =
            self.children[i].iter().map(|&c| (c, None)).collect();
        while let Some((c, outer)) = stack.pop() {
            let outer = outer.or(Some(c).filter(|&c| marked(c)));
            let start = self.ranges[c].0;
            if start <= self.cursor && latest.is_none_or(|(s, _, _)| start >= s) {
                latest = Some((start, c, outer));
            }
            stack.extend(self.children[c].iter().map(|&g| (g, outer)));
        }
        latest
            .filter(|&(_, c, _)| marked(c))
            .and_then(|(_, _, outer)| outer)
    }

    /// The hit of Lean's `tacticSeq1Indented` inside the parenthesized step `i` (`( … )`), when
    /// it covers the cursor.
    fn paren_content_hit(&self, i: usize) -> Option<Hit> {
        let step = self.step(i)?;
        let (pos, tail) = self.ranges[i];
        let text = self.map.text();
        let written = text.get(pos..tail)?;
        if step.kind != StepKind::Tactic || !written.starts_with('(') || !written.ends_with(')') {
            return None;
        }
        let inner = &written[1..written.len() - 1];
        let start = pos + 1 + (inner.len() - inner.trim_start().len());
        let end = pos + 1 + inner.trim_end().len();
        if end <= start {
            return None;
        }
        let trail = trailing_len(text, end);
        let p = self.cursor;
        if !(start <= p && p < end + trail.max(1)) {
            return None;
        }
        Some(Hit {
            node: i,
            use_after: p > start
                && !self.children[i]
                    .iter()
                    .any(|&c| self.has_nested_tactic(c, (start, end))),
            indented: char_column(self.map, start) > char_column(self.map, p),
            hanging_by: false,
            priority: if p == end + trail { 0 } else { 1 },
        })
    }

    fn collect(&self, i: usize) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self.children[i]
            .iter()
            .flat_map(|&c| self.collect(c))
            .collect();
        if !self.canonical(i) {
            return hits;
        }
        let (pos, tail) = self.ranges[i];
        let hover_col = char_column(self.map, self.cursor);
        let col = char_column(self.map, pos);
        for h in &mut hits {
            if h.hanging_by {
                h.hanging_by = false;
                h.indented = hover_col <= col;
            }
        }
        let text = self.map.text();
        let trail = if self.without_trailing(i) {
            0
        } else {
            trailing_len(text, tail)
        };
        let at_eof = tail + trail == text.len();
        let p = self.cursor;
        let covers = pos <= p && (p < tail + trail.max(1) || at_eof);
        if !covers {
            return hits;
        }
        let outermost = faults::active(AnalysisFault::OutermostStep);
        // Lean's `paren` holds a `tacticSeq1Indented` over its content, whose goals after are
        // the paren's: inside the content, with no nested step covering the cursor, that node
        // is the hit (its range gives the priority), not the paren (S2-07 of round 3: the run
        // of `repeat (constructor; exact hp)` that fails at `constructor` shows its goals at the
        // end of `exact hp` together with the other runs, as in Lean).
        if hits.is_empty() && !outermost {
            if let Some(hit) = self.paren_content_hit(i) {
                return vec![hit];
            }
        }
        if hits.is_empty() || outermost || (p >= tail && hits.iter().all(|h| h.indented)) {
            hits = vec![Hit {
                node: i,
                use_after: p > pos
                    && !self.children[i]
                        .iter()
                        .any(|&c| self.has_nested_tactic(c, (pos, tail))),
                indented: col > hover_col,
                hanging_by: self.is_by(i),
                priority: if p == tail + trail { 0 } else { 1 },
            }];
        }
        hits
    }
}

/// What the cursor at byte `cursor` selects among the steps of `trace` (see the module
/// documentation). `goals_of` gives the protocol goals of a step side.
pub fn current_at(map: &PositionMap, trace: &DeclTrace, cursor: usize) -> Current {
    let n = trace.steps.len();
    let mut children = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for s in &trace.steps {
        match s.parent.filter(|&p| p < n) {
            Some(p) => children[p].push(s.id),
            None => roots.push(s.id),
        }
    }
    let ranges: Vec<(usize, usize)> = trace
        .steps
        .iter()
        .map(|s| {
            let b = convert::step_bytes(map, s);
            (b.start, b.end.max(b.start))
        })
        .collect();
    let tree = Tree {
        trace,
        map,
        children,
        ranges,
        cursor,
    };
    let hits: Vec<Hit> = roots.iter().flat_map(|&r| tree.collect(r)).collect();
    let best = hits.iter().map(|h| h.priority).max();
    let not_run = trace.after_not_run();
    // On a later step inside a block that a failure stopped, the cursor selects the After side
    // of the step around it that recovers (`case left =>` with `exact hq; exact hp`, `exact hq`
    // failed: on `exact hp`, which did not run, the whole `case` step). Lean selects the body's
    // `tacticSeq` there; the step shown is the stopped step holding the body (S2-04 of round 3).
    let shown: Vec<ShownNode> = hits
        .iter()
        .filter(|h| Some(h.priority) == best)
        .map(|h| {
            let node = match h.use_after {
                true => tree.stopped_inside(h.node, &not_run).unwrap_or(h.node),
                false => h.node,
            };
            ShownNode {
                node,
                side: if h.use_after {
                    Side::After
                } else {
                    Side::Before
                },
            }
        })
        .collect();
    // The goals after a step that did not run, or that a failure stopped, are not known: none
    // are shown (S2-04 of round 3). When the cursor selects several runs of one step (`all_goals
    // constructor`) and one of them stopped, no goal is shown either: the goals of the other
    // runs alone would be a part of the state presented as the whole.
    let unknown_after = shown
        .iter()
        .any(|s| s.side == Side::After && not_run.get(s.node).copied().unwrap_or(false));
    let goals: Vec<Goal> = if unknown_after {
        Vec::new()
    } else {
        shown
            .iter()
            .flat_map(|s| {
                let step = &trace.steps[s.node];
                match s.side {
                    Side::Before => convert::goals(&step.goals_before),
                    Side::After => convert::goals(&step.goals_after),
                    // Never built here (the side is chosen above).
                    Side::Unknown => Vec::new(),
                }
            })
            .collect()
    };
    Current {
        node: shown.first().map(|s| s.node),
        shown,
        goals,
    }
}

/// A `by` alone (Lean's partial syntax: the block's tactics cut by a comment that never ends)
/// is not elaborated: Lean's info tree has no node on it, so no goal is shown there.
fn unelaborated_by(step: &oxilean_elab::tactic::trace::TraceStep) -> bool {
    matches!(step.kind, StepKind::Block | StepKind::ByToken)
        && step.error.as_ref().is_some_and(|e| {
            e.message
                .starts_with(oxilean_elab::tactic::trace::BY_NOT_ELABORATED)
        })
}
