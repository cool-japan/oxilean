//! Gate G-m for the data-flow boxes: the expression cap by display width (CJK, astral text),
//! the zoom rule, the severity filter, the connections.

use super::*;
use crate::scene::content::{line_width, BoxOptions, Zoom};
use crate::scene::{title_room, MAX_TEXT_WIDTH};
use oxilean_infoview::protocol::{FlowNode, Position, Range, VisibleBinding};

fn node(text: &str, bindings: Vec<VisibleBinding>) -> FlowNode {
    let p = Position::new(0, 0, None);
    let mut n = FlowNode::new(0, FlowNodeKind::Result, text, Range::new(p, p));
    n.bindings = bindings;
    n.ty = Some("Nat".to_string());
    n
}

fn binding(name: &str, introduced: bool) -> VisibleBinding {
    VisibleBinding::new(name, Some("Nat".to_string()), introduced)
}

fn opts(zoom: Zoom, max_text: usize) -> BoxOptions {
    BoxOptions {
        max_text,
        zoom,
        timing: false,
    }
}

const ONE: FlowBoxInfo = FlowBoxInfo {
    targets: 1,
    sources: 1,
};

#[test]
fn titles_are_cut_by_display_width_on_cjk_and_astral_text() {
    for text in [
        "証明の項の式が長いのでタイトルを表示幅で切る必要がある証明の項",
        "𝔸𝔹ℂ𝔻𝔼𝔽𝔾ℍ𝕀𝕁𝕂𝕃𝕄ℕ𝕆ℙℚℝ𝕊𝕋𝕌𝕍𝕎𝕏𝕐ℤ𝔸𝔹ℂ𝔻𝔼𝔽𝔾ℍ𝕀𝕁𝕂𝕃𝕄ℕ𝕆ℙℚℝ𝕊𝕋𝕌𝕍𝕎𝕏𝕐ℤ",
        "fun (x : 自然数) => 𝓕 x (𝓖 x) ∧ 証明 x 𝔸 ∨ 長い名前の関数 x x x x",
    ] {
        for max in [MAX_TEXT_WIDTH, 16, 12] {
            let c = flow_box(&node(text, Vec::new()), ONE, opts(Zoom::Full, max));
            let (w, _) = size_of(&c, max);
            assert!(
                w <= i32::try_from(max + 4).unwrap_or(0),
                "{text}: width {w}"
            );
            let room = title_room(&c, w);
            let cut = crate::text::truncate(&c.title, room);
            assert!(
                crate::text::width(&cut) <= room,
                "{text}: title over its room"
            );
            // The whole text is in the rows, each line within the cap.
            let exprs: Vec<_> = c
                .rows
                .iter()
                .filter(|r| matches!(r.kind, RowKind::Expr(_)))
                .collect();
            assert!(
                !exprs.is_empty(),
                "{text} at {max}: a cut title shows the text in full"
            );
            let joined: String = exprs
                .iter()
                .flat_map(|r| r.lines.iter())
                .map(crate::scene::content::line_text)
                .collect::<Vec<_>>()
                .join("");
            assert_eq!(
                joined.split_whitespace().collect::<String>(),
                text.split_whitespace().collect::<String>(),
                "{text}: nothing of the text is lost"
            );
            for r in &c.rows {
                for l in &r.lines {
                    assert!(line_width(l) <= max, "{text}: row over the cap");
                }
            }
        }
    }
}

#[test]
fn a_title_that_fits_gets_no_expression_row() {
    let c = flow_box(
        &node("f x", Vec::new()),
        ONE,
        opts(Zoom::Full, MAX_TEXT_WIDTH),
    );
    assert!(c.rows.iter().all(|r| !matches!(r.kind, RowKind::Expr(_))));
}

#[test]
fn zoom_draws_all_then_introduced_then_no_bindings() {
    let n = node(
        "g a b",
        vec![binding("a", false), binding("b", true), binding("c", false)],
    );
    let hyps = |zoom| {
        flow_box(&n, ONE, opts(zoom, MAX_TEXT_WIDTH))
            .rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Hyp(_)))
            .map(|r| r.copy.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(hyps(Zoom::Full), vec!["a : Nat", "b : Nat", "c : Nat"]);
    assert_eq!(hyps(Zoom::Goals), vec!["b : Nat"]);
    assert!(hyps(Zoom::Titles).is_empty());
    assert_eq!(drawn_bindings(&n, Zoom::Goals), vec![1]);
}

#[test]
fn only_error_diagnostics_mark_a_node_as_failed() {
    use oxilean_infoview::protocol::{Diagnostic, Stage};
    let mut n = node("h", Vec::new());
    let d = |severity| Diagnostic::new(severity, Stage::Elaboration, "m", n.range);
    n.errors = vec![d(Severity::Warning)];
    let c = flow_box(&n, ONE, opts(Zoom::Full, MAX_TEXT_WIDTH));
    assert_eq!(c.mark, Mark::None, "a warning is not an error");
    n.errors.push(d(Severity::Error));
    let c = flow_box(&n, ONE, opts(Zoom::Full, MAX_TEXT_WIDTH));
    assert_eq!(c.mark, Mark::Error);
}

#[test]
fn several_targets_get_a_badge_counting_boxes() {
    let two = FlowBoxInfo {
        targets: 2,
        sources: 0,
    };
    let c = flow_box(
        &node("x", Vec::new()),
        two,
        opts(Zoom::Full, MAX_TEXT_WIDTH),
    );
    assert_eq!(c.badge.as_deref(), Some("2→"));
    let c = flow_box(
        &node("x", Vec::new()),
        ONE,
        opts(Zoom::Full, MAX_TEXT_WIDTH),
    );
    assert_eq!(c.badge, None);
}

#[test]
fn bare_nodes_and_stray_edges_never_drop_the_graph() {
    use crate::scene::SceneParams;
    use oxilean_infoview::protocol::{DataFlowDag, FlowEdge, FlowScope};
    let mut bare = node("?", Vec::new());
    bare.id = 1;
    bare.kind = FlowNodeKind::Unknown;
    bare.ty = None;
    bare.expected = None;
    bare.is_complete = false;
    bare.outcome = FlowOutcome::Unknown;
    bare.bindings = vec![VisibleBinding::new("z", None, true)];
    let first = node("a", Vec::new());
    let edge = |from, to| {
        FlowEdge::new(
            from,
            to,
            oxilean_infoview::protocol::FlowEdgeKind::Unknown,
            "e",
        )
    };
    let range = first.range;
    let mut dag = DataFlowDag::new(
        FlowScope::Unknown,
        range,
        vec![first, bare],
        vec![0, 7],
        vec![edge(0, 1), edge(1, 9), edge(4, 0), edge(1, 1)],
    );
    dag.is_complete = false;
    let s = flow_scene(
        &dag,
        Some(1),
        SceneParams {
            max_text: MAX_TEXT_WIDTH,
            zoom: Zoom::Full,
            timing: false,
            flip: false,
        },
    );
    assert_eq!(s.boxes.len(), 2, "every node is drawn");
    let b = s.box_of(1).map(|b| b.content.clone());
    let copies: Vec<String> = b
        .iter()
        .flat_map(|c| {
            c.rows
                .iter()
                .map(|r| crate::view::flow::plain_text(&r.lines))
        })
        .collect();
    assert!(
        copies.iter().any(|t| t.contains("type not recorded")),
        "{copies:?}"
    );
    assert!(
        copies.iter().any(|t| t.contains("no type recorded")),
        "{copies:?}"
    );
    assert!(
        copies.iter().any(|t| t.contains("outcome unknown")),
        "{copies:?}"
    );
    assert_eq!(
        connections(&dag).len(),
        1,
        "stray and self edges are left out"
    );
}
