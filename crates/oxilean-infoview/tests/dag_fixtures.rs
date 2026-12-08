//! Gate G-b: the proof DAG, the current node and the goal diffs on the T1 fixtures
//! (`oxilean-elab/tests/fixtures/steps/`, with real Lean's records).
//!
//! The expectations, each by name (a violation names the one it breaks):
//! - `node-count`: in every fixture, every traced declaration's DAG has one node per traced
//!   step, with dense ids equal to the index;
//! - `lineage`: a node's parent is the nearest enclosing step (in the step nesting) that works
//!   on its focused goal, else the creator of that goal (the step with the goal key's written
//!   path, run and origin), `children` is the inverse of `parent`, every edge's goal is worked
//!   on by its target and was produced by its source (a `created` edge) or worked on by an
//!   enclosing source (a `focus` edge), roots are the top-level blocks, and the
//!   orphans are exactly the nodes without a parent that are not roots;
//! - `cursor-oracle`: at every character position of the declarations the step gate compares
//!   (`oxilean-elab/tests/step_oracle/pins.rs`, `COMPARED`), the goals the snapshot shows
//!   (count, case tags, hypothesis names, in order) are the goals real Lean's infoview shows
//!   there, except at the pinned number of positions;
//! - `cursor-chosen`: hand-chosen positions select the expected node and side (including lines
//!   with characters outside the BMP);
//! - `diff`: hand-checked goal diffs (intro, constructor, cases, a failed `exact`);
//! - `untraced`: every declaration without a trace carries a named reason derived from its
//!   status and its `by` blocks, never from its name; declarations the elaborator did not reach
//!   carry their first error;
//! - `counts`: the totals pinned below.
//!
//! - `bullet-nesting`: every step inside a bullet `· …` (in the step nesting) has the bullet
//!   among its lineage ancestors;
//!
//! Planted faults (`dag::faults`): `OutermostStep` breaks `cursor-oracle` and `cursor-chosen`,
//! `ParentFromSyntax` breaks `lineage`, `DiffWithoutHyps` breaks `diff`,
//! `BulletChildrenAsSiblings` breaks `bullet-nesting`.

mod common;
mod data_gate;

#[allow(dead_code)]
#[path = "../../oxilean-elab/tests/step_oracle/pins.rs"]
mod pins;

use common::{elaborate, find, fixture_names, oracle, source, Oracle, ShownGoal};
use oxilean_elab::frontend::FileElab;
use oxilean_elab::tactic::trace::{GoalOrigin, StepKind};
use oxilean_infoview::dag::{with_fault, AnalysisFault};
use oxilean_infoview::protocol::{
    ChangeKind, EdgeKind, Position, ProofDag, ProofState, Side, UntracedReason,
};
use oxilean_infoview::snapshot::block_at;
use oxilean_infoview::snapshot_at;

/// A broken expectation.
#[derive(Debug)]
struct Violation {
    expectation: &'static str,
    detail: String,
}

fn violation(expectation: &'static str, detail: String) -> Violation {
    Violation {
        expectation,
        detail,
    }
}

fn expectations(v: &[Violation]) -> Vec<&'static str> {
    let mut e: Vec<&'static str> = v.iter().map(|x| x.expectation).collect();
    e.dedup();
    e
}

struct Fixture {
    name: String,
    src: String,
    file: FileElab,
}

fn fixtures() -> Vec<Fixture> {
    fixture_names()
        .into_iter()
        .map(|name| {
            let src = source(&name);
            let file = elaborate(&src);
            Fixture { name, src, file }
        })
        .collect()
}

fn dag_of(file: &FileElab, index: usize) -> Option<ProofDag> {
    let decl = &file.decls[index];
    let byte = decl.bytes.start;
    match block_at(file, index, byte, true)?.proof {
        ProofState::Traced { dag, .. } => Some(dag),
        _ => None,
    }
}

/// `node-count` and `lineage`, with the totals (nodes, edges, orphans).
fn check_dags(fixtures: &[Fixture], out: &mut Vec<Violation>) -> (usize, usize, usize) {
    let (mut nodes, mut edges, mut orphans) = (0, 0, 0);
    for f in fixtures {
        for (i, decl) in f.file.decls.iter().enumerate() {
            let Some(trace) = decl.trace.as_ref().filter(|t| !t.steps.is_empty()) else {
                continue;
            };
            let Some(dag) = dag_of(&f.file, i) else {
                out.push(violation(
                    "node-count",
                    format!("{} decl {i}: no DAG", f.name),
                ));
                continue;
            };
            let label = format!("{} {}", f.name, trace.decl);
            if dag.nodes.len() != trace.steps.len() {
                out.push(violation(
                    "node-count",
                    format!(
                        "{label}: {} nodes, {} steps",
                        dag.nodes.len(),
                        trace.steps.len()
                    ),
                ));
                continue;
            }
            for (k, n) in dag.nodes.iter().enumerate() {
                if n.id != k || trace.steps[k].id != k {
                    out.push(violation(
                        "node-count",
                        format!("{label}: node {k} has id {}", n.id),
                    ));
                }
            }
            nodes += dag.nodes.len();
            edges += dag.edges.len();
            orphans += dag.orphans.len();
            for (k, step) in trace.steps.iter().enumerate() {
                let node = &dag.nodes[k];
                let expected_parent = if step.kind == StepKind::Block {
                    if step.parent.is_none() {
                        None
                    } else {
                        // A nested block hangs under the creator of the goal its goal came from.
                        let came_from = step.goals_before.first().and_then(|g| g.parent.clone());
                        came_from.and_then(|key| {
                            trace
                                .steps
                                .iter()
                                .filter(|s| {
                                    s.path.as_deref() == Some(key.step.as_slice())
                                        && s.run == key.run
                                        && (s.kind == StepKind::Block)
                                            == (key.origin == GoalOrigin::Block)
                                })
                                .filter(|s| {
                                    key.origin == GoalOrigin::Block
                                        || s.goals_after.iter().any(|g| g.key == key)
                                })
                                .map(|s| s.id)
                                .max()
                        })
                    }
                } else {
                    // The nearest enclosing step that works on the focused goal, else its creator.
                    let focus = step
                        .focus_before
                        .clone()
                        .or_else(|| step.goals_before.first().map(|g| g.key.clone()));
                    focus.as_ref().and_then(|key| {
                        let mut at = step.parent;
                        while let Some(a) = at {
                            if works_on_keys(&trace.steps[a]).contains(key) {
                                return Some(a);
                            }
                            at = trace.steps[a].parent;
                        }
                        let holding = trace
                            .steps
                            .iter()
                            .filter(|s| s.id != k && creates(s, key))
                            .filter(|s| {
                                !matches!(key.origin, GoalOrigin::Step)
                                    || s.goals_after.iter().any(|g| &g.key == key)
                            })
                            .map(|s| s.id)
                            .max();
                        // A goal consumed inside the step that made it (the goal of an
                        // alternative): the written tactic's run.
                        holding.or_else(|| {
                            trace
                                .steps
                                .iter()
                                .find(|s| {
                                    s.id != k
                                        && s.kind == StepKind::Tactic
                                        && key.origin == GoalOrigin::Step
                                        && creates(s, key)
                                })
                                .map(|s| s.id)
                        })
                    })
                };
                if node.parent != expected_parent {
                    out.push(violation(
                        "lineage",
                        format!(
                            "{label}: node {k} ({:?}) parent {:?}, the creator of its goal is {:?}",
                            step.text, node.parent, expected_parent
                        ),
                    ));
                }
                if let Some(p) = node.parent {
                    if !dag.nodes[p].children.contains(&k) {
                        out.push(violation(
                            "lineage",
                            format!("{label}: node {k} missing from the children of {p}"),
                        ));
                    }
                }
                for &c in &node.children {
                    if dag.nodes[c].parent != Some(k) {
                        out.push(violation(
                            "lineage",
                            format!(
                                "{label}: child {c} of {k} has parent {:?}",
                                dag.nodes[c].parent
                            ),
                        ));
                    }
                }
                let is_root = dag.roots.contains(&k);
                let is_orphan = dag.orphans.iter().any(|o| o.node == k);
                if is_root != (step.kind == StepKind::Block && step.parent.is_none()) {
                    out.push(violation(
                        "lineage",
                        format!("{label}: node {k} root {is_root}"),
                    ));
                }
                if node.parent.is_none() && !is_root && !is_orphan {
                    out.push(violation(
                        "lineage",
                        format!("{label}: node {k} has no parent and is not listed as an orphan"),
                    ));
                }
                if node.parent.is_some() && is_orphan {
                    out.push(violation(
                        "lineage",
                        format!("{label}: node {k} has a parent and is listed as an orphan"),
                    ));
                }
            }
            for e in &dag.edges {
                let to = &dag.nodes[e.to];
                let from = &dag.nodes[e.from];
                let worked = to.works_on.contains(&e.goal)
                    || (to.kind == oxilean_infoview::protocol::NodeKind::Block);
                let source = match e.kind {
                    EdgeKind::Created => from.produced.contains(&e.goal),
                    EdgeKind::Focus => {
                        from.works_on.contains(&e.goal)
                            && step_ancestors(trace, e.to).contains(&e.from)
                    }
                    // The builder never makes one (Unknown, or a kind of a newer version).
                    _ => false,
                };
                if !worked || !source {
                    out.push(violation(
                        "lineage",
                        format!(
                            "{label}: edge {} -> {} on {} is not a lineage edge",
                            e.from, e.to, e.goal
                        ),
                    ));
                }
            }
        }
    }
    (nodes, edges, orphans)
}

/// The keys a step works on, computed from the trace: its focused goal and every goal before it
/// that is gone after it (a bullet's `·` only its focused goal).
fn works_on_keys(
    step: &oxilean_elab::tactic::trace::TraceStep,
) -> Vec<oxilean_elab::tactic::trace::GoalKey> {
    let mut out = Vec::new();
    if let Some(f) = step
        .focus_before
        .clone()
        .or_else(|| step.goals_before.first().map(|g| g.key.clone()))
    {
        out.push(f);
    }
    if step.kind == StepKind::FocusDot {
        return out;
    }
    for g in &step.goals_before {
        if !step.goals_after.iter().any(|a| a.key == g.key) && !out.contains(&g.key) {
            out.push(g.key.clone());
        }
    }
    out
}

/// Whether `s` is of the source the key names (its written path and run, and the kind its
/// origin names).
fn creates(
    s: &oxilean_elab::tactic::trace::TraceStep,
    key: &oxilean_elab::tactic::trace::GoalKey,
) -> bool {
    s.path.as_deref() == Some(key.step.as_slice())
        && s.run == key.run
        && match key.origin {
            GoalOrigin::Block => s.kind == StepKind::Block,
            GoalOrigin::Part(i) => s.kind == StepKind::Part && s.part == Some(i),
            GoalOrigin::Step => matches!(
                s.kind,
                StepKind::Tactic | StepKind::FocusDot | StepKind::CaseHeader | StepKind::AltHeader
            ),
        }
}

/// The steps enclosing step `i` in the step nesting, innermost first.
fn step_ancestors(trace: &oxilean_elab::tactic::trace::DeclTrace, i: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = trace.steps.get(i).and_then(|s| s.parent);
    while let Some(a) = at {
        out.push(a);
        at = trace.steps.get(a).and_then(|s| s.parent);
    }
    out
}

/// `bullet-nesting`: every step inside a bullet (in the step nesting) has the bullet among its
/// lineage ancestors too, so the tableau shows one branch per bullet.
fn check_bullets(fixtures: &[Fixture], out: &mut Vec<Violation>) -> usize {
    let mut checked = 0;
    for f in fixtures {
        for (i, decl) in f.file.decls.iter().enumerate() {
            let Some(trace) = decl.trace.as_ref().filter(|t| !t.steps.is_empty()) else {
                continue;
            };
            let Some(dag) = dag_of(&f.file, i) else {
                continue;
            };
            for step in &trace.steps {
                for b in step_ancestors(trace, step.id) {
                    // The bullet: the run of `· tacs` (Lean's `cdot` node), which holds the `·`
                    // token step and the tactics.
                    if trace.steps[b].kind != StepKind::Tactic || trace.steps[b].name != "·" {
                        continue;
                    }
                    checked += 1;
                    let mut at = dag.nodes[step.id].parent;
                    let mut found = false;
                    while let Some(a) = at {
                        if a == b {
                            found = true;
                            break;
                        }
                        at = dag.nodes[a].parent;
                    }
                    if !found {
                        out.push(violation(
                            "bullet-nesting",
                            format!(
                                "{} {}: node {} ({:?}) is inside the bullet {b} but not below it in the lineage",
                                f.name, trace.decl, step.id, step.text
                            ),
                        ));
                    }
                }
            }
        }
    }
    checked
}

/// The compared declarations of one fixture, as (start, end of region) byte intervals: from the
/// declaration's start to the next declaration's start (the trailing text belongs to it, as in
/// Lean's server, which answers from the command whose end is after the cursor).
fn compared_regions(name: &str, o: &Oracle) -> Vec<(String, usize, usize)> {
    let mut decls = o.decls.clone();
    decls.sort_by_key(|d| d.bytes.0);
    let mut out = Vec::new();
    for (k, d) in decls.iter().enumerate() {
        let label = Oracle::label(d);
        if !pins::COMPARED
            .iter()
            .any(|(f, n)| *f == name && *n == label)
        {
            continue;
        }
        let end = decls.get(k + 1).map_or(o.size + 1, |n| n.bytes.0);
        out.push((label, d.bytes.0, end));
    }
    out
}

fn oxi_goals(file: &FileElab, p: usize) -> Vec<ShownGoal> {
    let snap = snapshot_at(file, Position::new(0, 0, Some(p)));
    snap.shown_goals()
        .iter()
        .map(|g| (g.user_name.clone(), g.hyp_names.clone()))
        .collect()
}

/// The classes of positions where OxiLean's goals differ from Lean's, by the name of the
/// innermost OxiLean step at the position, with the pinned number of positions.
///
/// Measured 2026-12-06 (step 2j), first run after the back end gained Lean's nodes (the `by`
/// token, the parts of `intro` and `rw`, the head and the alternative headers of `cases … with`,
/// the separators, the `case` header holding its body): 3799 positions compared, 0 differ.
/// Before (step 2i) 112 differed: `intro` 22, `cases` 32, `rw` 10, `have` 48, each a node of
/// Lean's info tree the trace did not have.
const CURSOR_DIFFERS: &[(&str, usize)] = &[];

/// Positions compared by `cursor-oracle` (the step gate's `COMPARED` declarations): 3799 in the
/// `s` fixtures and 296 in `gk10_combinators` `t1`-`t3` (added to `COMPARED` with GK-M01..M03),
/// re-measured 2026-12-06; at every one of them the goals shown equal Lean's (no class in
/// `CURSOR_DIFFERS`).
const CURSOR_COMPARED: usize = 4095;

/// Positions of the compared declarations where the cursor selects the After side of a step that
/// did not run or that a failure stopped (`Node::after_not_run`): OxiLean shows no goals there
/// (S2-04 of round 3, the orchestrator's decision), while Lean, which recovers from the error,
/// shows the goals from before the step. Not compared with Lean; OxiLean must show none.
/// Measured 2026-12-08 (tui-r3-fix4): 69 positions, `s10_fail_mid` `fail_mid` 20,
/// `s11_fail_nested` 19 (`fail_in_bullet` 8, `fail_in_have` 8, `fail_in_case` 3),
/// `gk10_combinators` `t2` 18 (`any_goals exact foo_u` fails on every goal; Lean shows no goal
/// there either) and `t1` 12 (`all_goals constructor`, one of its three runs fails; Lean shows
/// the three goals, the failed run's unchanged). Before, 51 of them showed Lean's goals.
const CURSOR_NOT_RUN: usize = 69;

/// Whether the snapshot at byte `p` selects the After side of a step that did not run.
fn after_not_run_at(file: &FileElab, p: usize) -> bool {
    let snap = snapshot_at(file, Position::new(0, 0, Some(p)));
    let Some(block) = snap.block else {
        return false;
    };
    let ProofState::Traced { dag, current } = &block.proof else {
        return false;
    };
    current
        .shown
        .iter()
        .any(|s| s.side == Side::After && dag.nodes.get(s.node).is_some_and(|n| n.after_not_run))
}

/// The name of the innermost OxiLean step covering byte `p`.
fn innermost_step_name(file: &FileElab, p: usize) -> Option<String> {
    let snap = snapshot_at(file, Position::new(0, 0, Some(p)));
    let block = snap.block?;
    let decl = file.decls.get(block.decl)?;
    oxilean_elab::frontend::steps_at_byte(decl, p)
        .last()
        .map(|s| s.name.clone())
}

/// `cursor-oracle`: every character position of the compared declarations. Returns (positions
/// compared, positions that differ per class).
fn check_cursor_oracle(
    fixtures: &[Fixture],
    out: &mut Vec<Violation>,
) -> (usize, Vec<(String, usize)>) {
    let mut compared = 0;
    let mut not_run = 0;
    let mut per_class: Vec<(String, usize)> = Vec::new();
    for f in fixtures {
        let o = oracle(&f.name);
        for (label, start, end) in compared_regions(&f.name, &o) {
            let mut p = start;
            while p < end && p <= f.src.len() {
                if f.src.is_char_boundary(p) {
                    compared += 1;
                    let lean = o.goals_at(p);
                    let oxi = oxi_goals(&f.file, p);
                    if after_not_run_at(&f.file, p) {
                        not_run += 1;
                        if std::env::var_os("INFOVIEW_PROBE").is_some() {
                            eprintln!("NOTRUN {} {label} byte {p}", f.name);
                        }
                        if !oxi.is_empty() {
                            out.push(violation(
                                "cursor-oracle",
                                format!(
                                    "{} {label} byte {p}: goals shown after a step that did not run: {oxi:?}",
                                    f.name
                                ),
                            ));
                        }
                    } else if lean != oxi {
                        let class = innermost_step_name(&f.file, p).unwrap_or_default();
                        if std::env::var_os("INFOVIEW_PROBE").is_some() {
                            eprintln!(
                                "DIFF {} {label} byte {p}: Lean {lean:?}, OxiLean {oxi:?}",
                                f.name
                            );
                        }
                        match per_class.iter_mut().find(|(c, _)| *c == class) {
                            Some(e) => e.1 += 1,
                            None => per_class.push((class.clone(), 1)),
                        }
                        let pinned = CURSOR_DIFFERS.iter().any(|(c, _)| *c == class);
                        if !pinned {
                            out.push(violation(
                                "cursor-oracle",
                                format!(
                                    "{} {label} byte {p} (innermost step {class:?}): Lean {lean:?}, OxiLean {oxi:?}",
                                    f.name
                                ),
                            ));
                        }
                    }
                }
                p += 1;
            }
        }
    }
    for (class, count) in &per_class {
        let limit = CURSOR_DIFFERS
            .iter()
            .find(|(c, _)| c == class)
            .map_or(0, |(_, n)| *n);
        if *count > limit {
            out.push(violation(
                "cursor-oracle",
                format!("{count} positions differ under `{class}`, pinned {limit}"),
            ));
        }
    }
    if fixtures.len() > 1 && not_run != CURSOR_NOT_RUN {
        out.push(violation(
            "cursor-oracle",
            format!("{not_run} positions after a step that did not run, pinned {CURSOR_NOT_RUN}"),
        ));
    }
    if compared != CURSOR_COMPARED {
        out.push(violation(
            "cursor-oracle",
            format!("{compared} positions compared, pinned {CURSOR_COMPARED}"),
        ));
    }
    (compared, per_class)
}

/// The first violations of `v`, for a failure message.
fn show(v: &[Violation]) -> String {
    v.iter()
        .take(60)
        .map(|x| format!("[{}] {}", x.expectation, x.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

fn fixture<'a>(fx: &'a [Fixture], name: &str) -> &'a Fixture {
    fx.iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("fixture {name} missing"))
}

fn snap_at(f: &Fixture, byte: usize) -> oxilean_infoview::Snapshot {
    snapshot_at(&f.file, Position::new(0, 0, Some(byte)))
}

fn tags(goals: &[oxilean_infoview::protocol::Goal]) -> Vec<Option<String>> {
    goals.iter().map(|g| g.user_name.clone()).collect()
}

/// One hand-chosen position: the node's text and side expected, and the case tags shown.
struct Chosen {
    fixture: &'static str,
    /// The text to find, its occurrence, and the offset into it.
    needle: &'static str,
    nth: usize,
    offset: usize,
    /// The start of the selected node's text, and its side (`None`: no node).
    node: Option<(&'static str, Side)>,
    /// The case tags of the goals shown.
    tags: &'static [Option<&'static str>],
}

const CHOSEN: &[Chosen] = &[
    // The failing `exact hp` of s10 `fail_mid` (line 7): its goals before.
    Chosen {
        fixture: "s10_fail_mid",
        needle: "exact hp\n  exact hr",
        nth: 0,
        offset: 0,
        node: Some(("exact hp", Side::Before)),
        tags: &[Some("right.left"), Some("right.right")],
    },
    // Inside the failing `exact hp`: the goals after a failed step are not shown (S2-04 of round
    // 3, the orchestrator's decision; Lean, recovering from the error, shows the goals at it).
    Chosen {
        fixture: "s10_fail_mid",
        needle: "exact hp\n  exact hr",
        nth: 0,
        offset: 3,
        node: Some(("exact hp", Side::After)),
        tags: &[],
    },
    // `exact hr` never ran: the cursor on it selects the enclosing block's After side, which a
    // failure stopped: no goals are shown (S2-04 of round 3; Lean shows its
    // `tacticSeq1Indented` there, with the goals at the failure).
    Chosen {
        fixture: "s10_fail_mid",
        needle: "exact hr",
        nth: 0,
        offset: 2,
        node: Some(("by\n  constructor", Side::After)),
        tags: &[],
    },
    // A line with characters outside the BMP: `exact h𝔹` after `constructor; exact h𝔸; `.
    Chosen {
        fixture: "s09_unicode",
        needle: "exact h𝔹",
        nth: 0,
        offset: 0,
        node: Some(("exact h𝔹", Side::Before)),
        tags: &[Some("right")],
    },
    // The space after `constructor;`: the separator shows the state after `constructor`.
    Chosen {
        fixture: "s09_unicode",
        needle: "; exact h𝔸",
        nth: 0,
        offset: 1,
        node: Some((";", Side::After)),
        tags: &[Some("left"), Some("right")],
    },
    // The `<;>` after a comment with a crab: the state after `constructor`.
    Chosen {
        fixture: "s09_unicode",
        needle: "<;> exact hp",
        nth: 0,
        offset: 0,
        node: Some(("<;>", Side::Before)),
        tags: &[Some("left"), Some("right")],
    },
    // Inside `exact hq` of `case right => exact hq`: the goals after it (none), not the header.
    Chosen {
        fixture: "s07_structure_combinators",
        needle: "case right => exact hq",
        nth: 0,
        offset: 16,
        node: Some(("exact hq", Side::After)),
        tags: &[],
    },
    // On the `case right =>` header: the selected goal without its tag (the header holds the
    // body, which ends after the cursor, so the goals before it).
    Chosen {
        fixture: "s07_structure_combinators",
        needle: "case right => exact hq",
        nth: 0,
        offset: 5,
        node: Some(("case right =>", Side::Before)),
        tags: &[None],
    },
    // The empty line after `imp_trans`: the block's goals after (the cursor is not indented
    // past the block's tactics, so the block replaces them).
    Chosen {
        fixture: "s03_intro_exact_apply",
        needle: "exact hp\n\ntheorem imp_self_intros",
        nth: 0,
        offset: 9,
        node: Some(("by\n  intro hpq", Side::After)),
        tags: &[],
    },
    // A term-mode proof: no node, no goals.
    Chosen {
        fixture: "s01_term_fun",
        needle: "fun ⟨hp",
        nth: 0,
        offset: 1,
        node: None,
        tags: &[],
    },
];

/// `cursor-chosen`.
fn check_chosen(fx: &[Fixture], out: &mut Vec<Violation>) {
    for c in CHOSEN {
        let f = fixture(fx, c.fixture);
        let byte = find(&f.src, c.needle, c.nth) + c.offset;
        let snap = snap_at(f, byte);
        let what = format!("{} {:?}+{}", c.fixture, c.needle, c.offset);
        let (node, side) = match snap.block.as_ref().map(|b| &b.proof) {
            Some(ProofState::Traced { dag, current }) => (
                current.node.map(|n| dag.nodes[n].text.clone()),
                current.shown.first().map(|s| s.side),
            ),
            _ => (None, None),
        };
        let got = node.as_deref().zip(side);
        let want = c.node;
        let same = match (got, want) {
            (Some((text, s)), Some((prefix, w))) => text.starts_with(prefix) && s == w,
            (None, None) => true,
            _ => false,
        };
        if !same {
            out.push(violation(
                "cursor-chosen",
                format!("{what}: node {got:?}, expected {want:?}"),
            ));
        }
        let want_tags: Vec<Option<String>> = c.tags.iter().map(|t| t.map(str::to_string)).collect();
        if tags(snap.shown_goals()) != want_tags {
            out.push(violation(
                "cursor-chosen",
                format!(
                    "{what}: tags {:?}, expected {want_tags:?}",
                    tags(snap.shown_goals())
                ),
            ));
        }
        // The protocol position: UTF-16 columns differ from code points after `𝔸`.
        if c.needle == "exact h𝔹" {
            let line_start = f.src[..byte].rfind('\n').map_or(0, |i| i + 1);
            let points = f.src[line_start..byte].chars().count() as u32;
            let units = f.src[line_start..byte].encode_utf16().count() as u32;
            if snap.position.character != units || units == points {
                out.push(violation(
                    "cursor-chosen",
                    format!(
                        "{what}: column {} (UTF-16 {units}, code points {points})",
                        snap.position.character
                    ),
                ));
            }
        }
    }
}

/// The DAG node of a declaration whose text starts with `text`.
fn node_by_text<'a>(dag: &'a ProofDag, text: &str) -> Option<&'a oxilean_infoview::protocol::Node> {
    dag.nodes.iter().find(|n| n.text.starts_with(text))
}

fn decl_dag(f: &Fixture, name: &str) -> Option<ProofDag> {
    let i = f
        .file
        .decls
        .iter()
        .position(|d| d.name.as_deref() == Some(name))?;
    dag_of(&f.file, i)
}

/// `diff`: hand-checked diffs.
fn check_diffs(fx: &[Fixture], out: &mut Vec<Violation>) {
    let mut fail = |what: &str, detail: String| {
        out.push(violation("diff", format!("{what}: {detail}")));
    };
    // intro hpq hqr hp: one goal changed, three hypotheses added, the target changed.
    let s03 = fixture(fx, "s03_intro_exact_apply");
    match decl_dag(s03, "imp_trans")
        .as_ref()
        .and_then(|d| node_by_text(d, "intro"))
    {
        Some(n) => {
            let d = &n.diff.goals;
            let ok = d.len() == 1
                && d[0].change == ChangeKind::Changed
                && d[0]
                    .hyps
                    .iter()
                    .map(|h| (h.name.as_str(), h.change, h.after.as_deref()))
                    .collect::<Vec<_>>()
                    == vec![
                        ("hpq", ChangeKind::Added, Some("p → q")),
                        ("hqr", ChangeKind::Added, Some("q → r")),
                        ("hp", ChangeKind::Added, Some("p")),
                    ]
                && d[0]
                    .target
                    .as_ref()
                    .map(|t| (t.before.as_str(), t.after.as_str()))
                    == Some(("(p → q) → (q → r) → p → r", "r"));
            if !ok {
                fail("imp_trans intro", format!("{d:?}"));
            }
        }
        None => fail("imp_trans intro", "no node".to_string()),
    }
    // constructor on ↔: two goals changed from the one before, tagged mp / mpr.
    match decl_dag(s03, "iff_constructor")
        .as_ref()
        .and_then(|d| node_by_text(d, "constructor"))
    {
        Some(n) => {
            let d = &n.diff.goals;
            let shape: Vec<(ChangeKind, Option<String>, Option<String>)> = d
                .iter()
                .map(|g| {
                    (
                        g.change,
                        g.user_name.as_ref().and_then(|t| t.after.clone()),
                        g.target.as_ref().map(|t| t.after.clone()),
                    )
                })
                .collect();
            let want = vec![
                (
                    ChangeKind::Changed,
                    Some("mp".to_string()),
                    Some("p → q".to_string()),
                ),
                (
                    ChangeKind::Changed,
                    Some("mpr".to_string()),
                    Some("q → p".to_string()),
                ),
            ];
            if shape != want
                || d.iter()
                    .any(|g| !g.hyps.is_empty() || g.before != d[0].before)
            {
                fail("iff_constructor constructor", format!("{d:?}"));
            }
        }
        None => fail("iff_constructor constructor", "no node".to_string()),
    }
    // rcases h with ⟨hp, hq⟩: h removed, hp and hq added.
    let s04 = fixture(fx, "s04_cases_rcases_obtain");
    match decl_dag(s04, "and_swap_rcases")
        .as_ref()
        .and_then(|d| node_by_text(d, "rcases"))
    {
        Some(n) => {
            let d = &n.diff.goals;
            let hyps: Vec<(&str, ChangeKind)> = d
                .first()
                .map(|g| g.hyps.iter().map(|h| (h.name.as_str(), h.change)).collect())
                .unwrap_or_default();
            let want = vec![
                ("hp", ChangeKind::Added),
                ("hq", ChangeKind::Added),
                ("h", ChangeKind::Removed),
            ];
            if d.len() != 1 || d[0].change != ChangeKind::Changed || hyps != want {
                fail("and_swap_rcases rcases", format!("{d:?}"));
            }
        }
        None => fail("and_swap_rcases rcases", "no node".to_string()),
    }
    // The failed `exact hp` of s10: its goals after are not known, so it has no goals after and
    // no diff (S2-04 of round 3; before, the goals after a failure were the goals at it, a diff
    // of two unchanged goals).
    let s10 = fixture(fx, "s10_fail_mid");
    match decl_dag(s10, "fail_mid").as_ref().and_then(|d| {
        d.nodes
            .iter()
            .find(|n| n.text == "exact hp" && n.error.is_some())
    }) {
        Some(n) => {
            let d = &n.diff.goals;
            let ok = n.after_not_run && d.is_empty() && n.goals_after.is_empty();
            if !ok {
                fail("fail_mid exact hp", format!("{d:?}"));
            }
        }
        None => fail("fail_mid exact hp", "no failed node".to_string()),
    }
    // `case right => exact hq` on [left, right]: `left` unchanged, `right` closed (`closed`: the
    // goal is gone, no admission in the step, no later step works on it; Lean's record of the
    // step has goals after [left]).
    let s07 = fixture(fx, "s07_structure_combinators");
    match decl_dag(s07, "case_tags").as_ref().and_then(|d| {
        d.nodes.iter().find(|n| {
            n.kind == oxilean_infoview::protocol::NodeKind::Tactic
                && n.text.starts_with("case right")
        })
    }) {
        Some(n) => {
            let d = &n.diff.goals;
            let shape: Vec<(ChangeKind, Option<usize>, Option<usize>)> = d
                .iter()
                .map(|g| (g.change, g.before_index, g.after_index))
                .collect();
            let want = vec![
                (ChangeKind::Unchanged, Some(0), Some(0)),
                (ChangeKind::Closed, Some(1), None),
            ];
            let tags_before = tags(&n.goals_before);
            if shape != want
                || tags_before != vec![Some("left".to_string()), Some("right".to_string())]
            {
                fail("case_tags case right", format!("{tags_before:?} {d:?}"));
            }
        }
        None => fail("case_tags case right", "no node".to_string()),
    }
}

/// Untraced declarations by reason: (no `by` block, not reached by the elaborator, not
/// processed).
fn check_untraced(fx: &[Fixture], out: &mut Vec<Violation>) -> (usize, usize, usize) {
    let (mut no_blocks, mut not_reached, mut not_processed) = (0, 0, 0);
    for f in fx {
        for (i, decl) in f.file.decls.iter().enumerate() {
            let Some(block) = block_at(&f.file, i, decl.bytes.start, true) else {
                out.push(violation(
                    "untraced",
                    format!("{} decl {i}: no block", f.name),
                ));
                continue;
            };
            let traced = decl.trace.as_ref().is_some_and(|t| !t.steps.is_empty());
            match (&block.proof, traced) {
                (ProofState::Traced { .. }, true) => {}
                (ProofState::Untraced { reason }, false) => match reason {
                    UntracedReason::NoTacticBlocks if decl.tactic_blocks.is_empty() => {
                        no_blocks += 1
                    }
                    UntracedReason::NotReachedByElaborator { cause: Some(c) }
                        if !decl.tactic_blocks.is_empty()
                            && c.decl == Some(i)
                            && c.severity == oxilean_infoview::protocol::Severity::Error =>
                    {
                        not_reached += 1
                    }
                    UntracedReason::NotProcessed => not_processed += 1,
                    other => out.push(violation(
                        "untraced",
                        format!("{} decl {i} ({:?}): reason {other:?}", f.name, decl.name),
                    )),
                },
                (proof, _) => out.push(violation(
                    "untraced",
                    format!("{} decl {i}: traced {traced}, proof {proof:?}", f.name),
                )),
            }
            // The step gate's pinned not-elaborated declarations carry the named reason.
            let label = decl.name.clone().unwrap_or_default();
            if pins::NOT_ELABORATED
                .iter()
                .any(|(fx_name, d, _)| *fx_name == f.name && *d == label)
                && !matches!(
                    block.proof,
                    ProofState::Untraced {
                        reason: UntracedReason::NotReachedByElaborator { cause: Some(_) }
                    }
                )
            {
                out.push(violation(
                    "untraced",
                    format!(
                        "{} {label}: pinned as not elaborated, proof {:?}",
                        f.name, block.proof
                    ),
                ));
            }
        }
    }
    (no_blocks, not_reached, not_processed)
}

/// The totals: DAG nodes, lineage edges, orphans, over every fixture family (re-measured
/// 2026-12-06 by `pin_breakdown_by_family`; the earlier pin covered the `s` fixtures only, the
/// `gk`, `p`, `r` and `v` fixtures were added later). By family: `s` (269, 231, 6), `gk`
/// (627, 518, 3), `p` (369, 288, 0), `r` (44, 37, 0), `v` (607, 435, 112). The 121 orphans are
/// exactly the tactic records that Lean's server runs on no goal (`n_before` 0 in the
/// `.steps.jsonl` records, `;`/`skip` pairs included): `v15_long_line wide_tactics` 112 (56
/// `;` + 56 `skip`), `s08_first_try_repeat repeat_split` 6, `gk12_misc` `m5`/`m17`/`m18` 3.
/// Fixer round 3 (`tui-r3-parse`): the `r3_` fixtures make `r` (109, 83, 0).
/// Fixer round 3 (`tui-r3-parse2`): its five `r3_` fixtures make `r` (154, 117, 0).
/// Round 3e (`tui-r3-fix1`): the `r3e_` acceptance fixtures add (258, 192, 7); without them the
/// totals are the earlier pin's. Their 7 orphans are again the written tactics Lean's server
/// runs on no goal: `r3e_tactic_sites` 5 (`tag_none` `case nope`, `then_none` `<;>`,
/// `next_none` `next`, `focus_none` `·`, `extra_exact`), `r3e_d1b_blame_wrong` `w13` 1,
/// `r3e_cut_no_goals` `first | skip` 1 (its inner `skip`s are its children); Lean's two other
/// records there with no goal are its own expansions (`focus … with_annotate_state`, `case _`).
/// Round 3 (`tui-r3-fix2`): the class fixtures `r3f_*` add (107, 91, 0) (`r3f_other_eliminators`
/// 39, `r3f_cases_literal` 37, `r3f_section_vars` 15, `r3f_repeat_ok` 8, `r3f_scopes_nested`
/// 8 nodes); steps 4-6 moved no count of the earlier fixtures (per fixture with
/// `INFOVIEW_PROBE=fixtures`).
/// Round 3 (`tui-r3-fix3`): the class fixtures `r3g_*` add (83, 60, 0); no earlier fixture
/// moved (measured with them set aside: (2391, 1872, 128)).
/// `tui-r3-parse3`: (2477, 1934, 128). `v10_unterminated_string also_fine`, read since S2-03
/// (the unterminated string before it no longer swallows the file), adds its `by`, `exact` and
/// the term step (3 nodes, 2 edges); the `r3h_*` fixtures add none (measured with them set
/// aside: the same totals).
/// `tui-r3-fix4`: (2547, 1995, 128). The `r3i_*` fixtures add (70, 61, 0): `r3i_not_run`
/// (37, 31), `r3i_repeat_runs` (30, 28), `r3i_guillemets` (3, 2); no earlier fixture moved
/// (per fixture with `INFOVIEW_PROBE=fixtures`).
/// `tui-r3-release`: (2678, 2121, 128). The `r3j_*` fixtures (`r3j_failed_run`,
/// `r3j_aborted_runs`, `r3j_compiler_noncomputable`) add (131, 126, 0); the step, term and
/// plainGoal gates show no earlier fixture moved with the release fixer's changes.
const TOTALS: (usize, usize, usize) = (2678, 2121, 128);
/// Declarations without a traced block, by reason (no `by` block, not reached by the
/// elaborator, not processed), over every family: `s` (32, 24, 0) (the 24 of the step gate's
/// `NOT_ELABORATED`, and the term-mode declarations), `gk` (21, 2, 0), `p` (7, 2, 0), `v`
/// (17, 3, 0). Compared with Lean's records outside `s`: of the 52, 48 agree (no block where
/// Lean recorded no tactic step, not reached where it recorded some); the other 4 are commands
/// Lean records no declaration for (`gk13_private`'s `private` head and `a9`, two
/// `p14_decl_heads` `open … in` commands).
/// Fixer round 3 (`tui-r3-parse`): `gk` (23, 2, 0), `r` (18, 3, 0), `s` (33, 24, 0), `v`
/// (18, 3, 0). A term-mode body after `have`/`suffices` on the next line is read as Lean reads
/// it (`gk04`, `s18`: no `by` block left in the body), `v11 area` is cut at its `where` clause,
/// and the `r3_` fixtures add 18 declarations without a block and 3 not reached
/// (`r3_binder_notations` `e6`, `e7`, `e15`).
/// Fixer round 3 (`tui-r3-parse2`): `r` (59, 4, 0), `s` (34, 24, 0). Its five `r3_` fixtures add
/// 41 declarations without a block and one not reached (`r3_scope_errors` `Geo.len_self`, whose
/// statement needs `List.length`); in `s16_structures` the commands of `namespace Point … end
/// Point` around a command that does not parse stay commands (flat scopes), so the term-mode
/// `Point.add` is one more declaration without a block.
/// Round 3e (`tui-r3-fix1`): the `r3e_` fixtures add (147, 1, 0) before `r3e_duplicate_name`: their term-mode and
/// statement-only declarations (`r3e_d1a` 45, `r3e_d3` 24, `r3e_d5` 22, `r3e_d4` 14, …) and
/// `r3e_distinct_tactics` `r3`, which the step gate pins in `NOT_ELABORATED`; with
/// `r3e_duplicate_name` (8 declarations without a `by` block) (155, 1, 0).
/// Round 3 (`tui-r3-fix2`): the `r3f_` fixtures add 84 declarations without a `by` block (their
/// term-mode and statement-only declarations, structures, classes, inductives, `variable`s).
/// Round 3 (`tui-r3-fix3`): the `r3g_` fixtures add 38 declarations without a `by` block (their
/// term-mode declarations and `#`-commands); no earlier fixture moved.
/// `tui-r3-parse3`: (460, 36, 0). 2 more declarations without a `by` block among the earlier
/// fixtures, commands no declaration was read from before S2-02 (the `instance … where` fields
/// with binders, the `do` blocks by Lean's layout; (420, 36, 0) measured with the `r3h_*`
/// fixtures set aside); the `r3h_*` fixtures add 40 (their declarations without a `by` block).
/// `tui-r3-fix4`: the `r3i_*` fixtures add 76 declarations without a `by` block
/// (`r3i_prelude_soundness` 23, `r3i_export_names` 22, `r3i_pairs` 16, `r3i_let_fun` 10,
/// `r3i_guillemets` 5).
/// `tui-r3-release`: the `r3j_*` fixtures add 14 declarations without a `by` block.
const UNTRACED: (usize, usize, usize) = (550, 36, 0);
/// (step, enclosing bullet) pairs checked by `bullet-nesting`: `s` 39, `gk` 110, `p` 32,
/// `v` 113 (re-measured 2026-12-06 over every family). Fixer round 3 (`tui-r3-parse2`): `r` 8
/// (the bullets of `r3_scope_errors` `Geo.and_swap` and `r3_error_position` `U.ok9`).
/// Round 3e (`tui-r3-fix1`): + 10, `r3e_d1b_blame_wrong` 4, `r3e_d5_status` 4,
/// `r3e_tactic_sites` 2.
/// Round 3 (`tui-r3-fix2`): + 16, the bullets of `r3f_other_eliminators`.
/// `tui-r3-fix4`: + 4, the bullets of `r3i_not_run`.
/// `tui-r3-release`: + 7, the steps inside the two bullets of `r3j_aborted_runs`.
const BULLET_PAIRS: usize = 339;

/// Every expectation.
fn check_all(fx: &[Fixture]) -> Vec<Violation> {
    let mut v = Vec::new();
    let totals = check_dags(fx, &mut v);
    if totals != TOTALS {
        v.push(violation(
            "counts",
            format!("nodes, edges, orphans {totals:?}, pinned {TOTALS:?}"),
        ));
    }
    let bullets = check_bullets(fx, &mut v);
    if bullets != BULLET_PAIRS {
        v.push(violation(
            "counts",
            format!("(step, enclosing bullet) pairs {bullets}, pinned {BULLET_PAIRS}"),
        ));
    }
    check_cursor_oracle(fx, &mut v);
    check_chosen(fx, &mut v);
    check_diffs(fx, &mut v);
    let untraced = check_untraced(fx, &mut v);
    if untraced != UNTRACED {
        v.push(violation(
            "counts",
            format!("untraced (no blocks, not reached, not processed) {untraced:?}, pinned {UNTRACED:?}"),
        ));
    }
    v
}

#[test]
fn gate_b_dag_cursor_diff_on_the_fixtures() {
    if crate::data_gate::absent() {
        return;
    }
    let fx = fixtures();
    let v = check_all(&fx);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), show(&v));
}

#[test]
fn planted_outermost_step_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let fx = fixtures();
    let v = with_fault(AnalysisFault::OutermostStep, || check_all(&fx));
    let e = expectations(&v);
    assert!(
        e.contains(&"cursor-oracle"),
        "cursor-oracle not broken: {e:?}"
    );
    assert!(
        e.contains(&"cursor-chosen"),
        "cursor-chosen not broken: {e:?}"
    );
}

#[test]
fn planted_parent_from_syntax_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let fx = fixtures();
    let v = with_fault(AnalysisFault::ParentFromSyntax, || check_all(&fx));
    assert!(
        expectations(&v).contains(&"lineage"),
        "lineage not broken: {:?}",
        expectations(&v)
    );
}

#[test]
fn planted_bullet_children_as_siblings_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let fx = fixtures();
    let v = with_fault(AnalysisFault::BulletChildrenAsSiblings, || check_all(&fx));
    assert!(
        expectations(&v).contains(&"bullet-nesting"),
        "bullet-nesting not broken: {:?}",
        expectations(&v)
    );
}

#[test]
fn planted_diff_without_hyps_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let fx = fixtures();
    let v = with_fault(AnalysisFault::DiffWithoutHyps, || check_all(&fx));
    assert!(
        expectations(&v).contains(&"diff"),
        "diff not broken: {:?}",
        expectations(&v)
    );
}

/// The pinned counts per fixture family (`gk`, `p`, `r`, `s`, `v`), printed when
/// `INFOVIEW_PROBE` is set (to re-derive the pins above), per fixture when it is `fixtures`;
/// does nothing otherwise.
#[test]
fn pin_breakdown_by_family() {
    if crate::data_gate::absent() {
        return;
    }
    let Some(probe) = std::env::var_os("INFOVIEW_PROBE") else {
        return;
    };
    let per_fixture = probe == "fixtures";
    let fx = fixtures();
    let mut by: std::collections::BTreeMap<String, [usize; 8]> = Default::default();
    for f in &fx {
        let one = std::slice::from_ref(f);
        let mut v = Vec::new();
        let (n, e, o) = check_dags(one, &mut v);
        let b = check_bullets(one, &mut v);
        let (c, _) = check_cursor_oracle(one, &mut v);
        let (u0, u1, u2) = check_untraced(one, &mut v);
        let family: String = if per_fixture {
            f.name.clone()
        } else {
            f.name
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect()
        };
        let row = by.entry(family).or_default();
        for (k, x) in [n, e, o, b, c, u0, u1, u2].into_iter().enumerate() {
            row[k] += x;
        }
    }
    for (family, row) in &by {
        eprintln!(
            "{family}: nodes {} edges {} orphans {} bullet pairs {} cursor {} untraced ({}, {}, {})",
            row[0], row[1], row[2], row[3], row[4], row[5], row[6], row[7]
        );
    }
}
