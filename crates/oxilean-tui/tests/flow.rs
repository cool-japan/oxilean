//! Gates G-l, G-m and G-n for modes 4 and 5.
//!
//! - G-l: goldens at 140×45 (the mechanism of `golden.rs`): mode 4 on the term fixtures of the
//!   flow streams with key sequences (selection moved, flipped, zoomed, legend, placeholder),
//!   mode 5 for every slot state.
//! - G-m: the data-flow layout on every graph of the streams under every parameter set (no
//!   overlaps, the width cap, a multi-parent node placed once, edges outside boxes and
//!   connecting exactly their own boxes) and the navigation (regions equal the drawn rows,
//!   every drawn row reachable, in both `t` directions).
//! - G-n: every check also runs with its planted fault and must catch it.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{
    decode_server_line, DataFlowDag, DataFlowSlot, Decoded, FlowCurrent, ServerMessage,
};
use oxilean_infoview::transport::ClientEvent;
use oxilean_tui::faults::{with_fault, TuiFault};
use oxilean_tui::message::Msg;
use oxilean_tui::model::{DisplayMode, Model};
use oxilean_tui::scene::content::{line_text, Zoom};
use oxilean_tui::scene::flow::{connections, kind_description, kinds_present, KINDS};
use oxilean_tui::scene::nav::{nearest, Direction, Region};
use oxilean_tui::scene::{flow_scene, Scene, SceneParams, MAX_TEXT_WIDTH};
use oxilean_tui::theme::{Theme, ThemeKind};
use oxilean_tui::update::update;
use oxilean_tui::view::canvas::draw_scene_at;
use ratatui::buffer::Buffer;
use std::collections::BTreeSet;
use support::{golden, load_stream, model, model_at, press, stream_path};

/// The streams of 3b with data-flow graphs.
const FLOW_STREAMS: &[&str] = &["flow_term", "flow_forms", "flow_tactic_term"];

fn at(name: &str, n: usize, keys: &[&str]) -> Model {
    let mut m = model_at(name, n);
    press(&mut m, keys);
    m
}

// ---- G-l: mode 4 goldens ----

#[test]
fn flow_twice() {
    if crate::data_gate::absent() {
        return;
    }
    // A node with two parents (the result uses `f` and `x`), part and use edges together.
    golden("flow_twice", &mut at("flow_term", 1, &["4"]));
}

#[test]
fn flow_twice_selection_moved() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_twice_selection_moved",
        &mut at("flow_term", 1, &["4", "k", "k", "l"]),
    );
}

#[test]
fn flow_twice_bottom_up() {
    if crate::data_gate::absent() {
        return;
    }
    golden("flow_twice_bottom_up", &mut at("flow_term", 1, &["4", "t"]));
}

#[test]
fn flow_or_swap() {
    if crate::data_gate::absent() {
        return;
    }
    golden("flow_or_swap", &mut at("flow_term", 2, &["4"]));
}

#[test]
fn flow_or_swap_bottom_up_moved() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_or_swap_bottom_up_moved",
        &mut at("flow_term", 2, &["4", "t", "j", "h"]),
    );
}

#[test]
fn flow_compose() {
    if crate::data_gate::absent() {
        return;
    }
    // A long edge (the parameter `f` used three layers down).
    golden("flow_compose", &mut at("flow_forms", 1, &["4"]));
}

#[test]
fn flow_compose_zoom_types() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_compose_zoom_types",
        &mut at("flow_forms", 1, &["4", "z"]),
    );
}

#[test]
fn flow_compose_zoom_titles() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_compose_zoom_titles",
        &mut at("flow_forms", 1, &["4", "z", "z"]),
    );
}

#[test]
fn flow_compose_no_current_node() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_compose_no_current_node",
        &mut at("flow_forms", 5, &["4"]),
    );
}

#[test]
fn flow_max_of_not_elaborated() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_max_of_not_elaborated",
        &mut at("flow_forms", 4, &["4"]),
    );
}

#[test]
fn flow_max_of_legend() {
    if crate::data_gate::absent() {
        return;
    }
    golden("flow_max_of_legend", &mut at("flow_forms", 4, &["4", "L"]));
}

#[test]
fn flow_shadow_help() {
    if crate::data_gate::absent() {
        return;
    }
    golden("flow_shadow_help", &mut at("flow_forms", 3, &["4", "?"]));
}

#[test]
fn flow_tactic_term() {
    if crate::data_gate::absent() {
        return;
    }
    golden("flow_tactic_term", &mut at("flow_tactic_term", 1, &["4"]));
}

#[test]
fn flow_header_panes_elaborated() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_header_panes_elaborated",
        &mut at("flow_term", 2, &["4", "i", "o"]),
    );
}

#[test]
fn flow_header_panes_not_elaborated() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_header_panes_not_elaborated",
        &mut at("flow_term", 3, &["4", "i", "o"]),
    );
}

#[test]
fn flow_placeholder_unsupported() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_placeholder_unsupported",
        &mut at("flow_term", 3, &["4"]),
    );
}

#[test]
fn flow_placeholder_tactic_proof() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_placeholder_tactic_proof",
        &mut at("flow_effect_state", 4, &["4"]),
    );
}

#[test]
fn flow_placeholder_unparsed() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "flow_placeholder_unparsed",
        &mut at("flow_effect", 3, &["4"]),
    );
}

#[test]
fn tableau_hint_names_mode_4() {
    if crate::data_gate::absent() {
        return;
    }
    // The default mode stays the tableau; in term code the status bar names mode 4.
    golden("tableau_hint_names_mode_4", &mut at("flow_term", 1, &[]));
}

// ---- G-l: mode 5 goldens, one per slot state ----

#[test]
fn effect_not_applicable_no_do_block() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "effect_not_applicable_no_do_block",
        &mut at("flow_term", 1, &["5"]),
    );
}

#[test]
fn effect_not_applicable_tactic_proof() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "effect_not_applicable_tactic_proof",
        &mut at("flow_effect_state", 4, &["5"]),
    );
}

#[test]
fn effect_unsupported_do_not_elaborated() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "effect_unsupported_do_not_elaborated",
        &mut at("flow_effect", 1, &["5"]),
    );
}

#[test]
fn effect_unsupported_command_not_parsed() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "effect_unsupported_command_not_parsed",
        &mut at("flow_cut", 1, &["5"]),
    );
}

#[test]
fn effect_unparsed_command() {
    if crate::data_gate::absent() {
        return;
    }
    golden("effect_unparsed_command", &mut at("flow_effect", 3, &["5"]));
}

/// A model fed stream `name` up to its `n`-th snapshot, where that snapshot's `path` value
/// (a JSON pointer) is replaced by a value of a newer server, decoded by the protocol's
/// compatibility rule.
fn with_newer_value(name: &str, n: usize, pointer: &str, value: &str) -> Model {
    let text = std::fs::read_to_string(stream_path(name)).unwrap_or_default();
    let mut m = model();
    let mut seen = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut v: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
        let is_snap = v.get("type").and_then(|t| t.as_str()) == Some("snapshot");
        if is_snap {
            seen += 1;
            if seen == n {
                if let Some(slot) = v.pointer_mut(pointer) {
                    *slot = serde_json::Value::String(value.to_string());
                }
            }
        }
        if let Decoded::Message { message, unknown } = decode_server_line(&v.to_string()) {
            for u in unknown {
                update(&mut m, Msg::Server(ClientEvent::Unknown(u)));
            }
            update(&mut m, Msg::Server(ClientEvent::Message(message)));
        }
        if seen == n && is_snap {
            break;
        }
    }
    assert_eq!(seen, n, "stream {name} has fewer than {n} snapshots");
    m
}

#[test]
fn effect_unknown_state() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = with_newer_value(
        "flow_effect",
        1,
        "/block/effect_flow/state",
        "drawn_by_a_newer_server",
    );
    press(&mut m, &["5"]);
    golden("effect_unknown_state", &mut m);
}

// ---- G-m: the data-flow layout and navigation on every graph of the streams ----

fn graphs() -> Vec<(String, DataFlowDag, FlowCurrent)> {
    let mut out = Vec::new();
    for name in FLOW_STREAMS {
        for (i, m) in load_stream(name).into_iter().enumerate() {
            if let ServerMessage::Snapshot(s) = m {
                if let Some(DataFlowSlot::Present { dag, current }) = s.block.map(|b| b.data_flow) {
                    out.push((format!("{name}#{i}"), dag, current));
                }
            }
        }
    }
    assert!(out.len() >= 8, "the streams hold {} graphs", out.len());
    out
}

fn params() -> Vec<SceneParams> {
    let mut out = Vec::new();
    for zoom in [Zoom::Full, Zoom::Goals, Zoom::Titles] {
        for flip in [false, true] {
            for max_text in [MAX_TEXT_WIDTH, 16] {
                out.push(SceneParams {
                    max_text,
                    zoom,
                    timing: false,
                    flip,
                });
            }
        }
    }
    out
}

fn scenes() -> Vec<(String, DataFlowDag, Scene)> {
    let mut out = Vec::new();
    for (label, dag, current) in graphs() {
        for p in params() {
            out.push((
                format!("{label} {:?} flip={} max={}", p.zoom, p.flip, p.max_text),
                dag.clone(),
                flow_scene(&dag, current.node, p),
            ));
        }
    }
    out
}

/// Boxes over the width cap, overlapping boxes, labels on boxes.
fn layout_fault(s: &Scene) -> Option<String> {
    let cap =
        i32::try_from(s.params.map_or(MAX_TEXT_WIDTH, |p| p.max_text) + 4).unwrap_or(i32::MAX);
    for (i, a) in s.boxes.iter().enumerate() {
        if a.rect.w > cap {
            return Some(format!("box {i} is {} wide", a.rect.w));
        }
        for b in &s.boxes[i + 1..] {
            let apart = a.rect.right() <= b.rect.x
                || b.rect.right() <= a.rect.x
                || a.rect.bottom() <= b.rect.y
                || b.rect.bottom() <= a.rect.y;
            if !apart {
                return Some(format!("{:?} overlaps {:?}", a.rect, b.rect));
            }
        }
    }
    for l in &s.labels {
        let w = i32::try_from(line_text(&l.line).chars().count()).unwrap_or(0);
        if s.edges.at(l.x - 1, l.y).is_some() && s.edges.at(l.x + w, l.y).is_some() {
            return Some(format!(
                "label {:?} between two lines: whose is it?",
                line_text(&l.line)
            ));
        }
        for b in &s.boxes {
            if l.y >= b.rect.y
                && l.y < b.rect.bottom()
                && l.x < b.rect.right()
                && l.x + w > b.rect.x
            {
                return Some(format!(
                    "label {:?} on box {:?}",
                    line_text(&l.line),
                    b.rect
                ));
            }
        }
    }
    None
}

#[test]
fn flow_layout_has_no_overlaps_and_respects_the_cap() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, _, s) in scenes() {
        if let Some(e) = layout_fault(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_overlaps_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::NoOverlapResolution, || {
        scenes().iter().any(|(_, _, s)| layout_fault(s).is_some())
    });
    assert!(caught, "overlapping flow boxes must be caught");
}

fn edge_in_box(s: &Scene) -> Option<String> {
    for (x, y, g) in s.edges.cells() {
        for b in &s.boxes {
            let r = b.rect;
            if x > r.x && x < r.right() - 1 && y > r.y && y < r.bottom() - 1 {
                return Some(format!("edge {g} at ({x},{y}) inside {r:?}"));
            }
        }
    }
    None
}

#[test]
fn flow_edges_stay_outside_the_boxes() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, _, s) in scenes() {
        if let Some(e) = edge_in_box(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_edges_in_boxes_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // (BusBesideParent, planted first, does not trip on these graphs: every gap row of a
    // layered DAG lies between the layers, so a track computed from the parent's bottom stays
    // in the gap. The fault that matters for a DAG is a long edge through the layers between.)
    let caught = with_fault(TuiFault::LongEdgeStraightIntoTarget, || {
        scenes().iter().any(|(_, _, s)| edge_in_box(s).is_some())
    });
    assert!(caught, "an edge drawn through a flow box must be caught");
}

/// A line meeting a box inside its title (the title would be cut by the line).
fn port_in_title(s: &Scene) -> Option<String> {
    for a in &s.edges.attaches {
        let Some(b) = s.box_of(a.node) else { continue };
        if a.y != b.rect.y {
            continue;
        }
        let title_end = b.rect.x
            + 2
            + i32::try_from(oxilean_tui::scene::title_cells(&b.content, b.rect.w)).unwrap_or(0);
        if a.x <= title_end {
            return Some(format!(
                "port at column {} in the title of node {} (ends at {title_end})",
                a.x, a.node
            ));
        }
    }
    None
}

#[test]
fn flow_ports_leave_the_titles_readable() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, _, s) in scenes() {
        if let Some(e) = port_in_title(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_ports_in_titles_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::PortsAtCentre, || {
        scenes().iter().any(|(_, _, s)| port_in_title(s).is_some())
    });
    assert!(
        caught,
        "a line entering a flow box through its title must be caught"
    );
}

/// Every box's lines reach exactly the boxes its edges go to: no line of another box merged in,
/// no crossing drawn as a junction.
fn wrong_connection(dag: &DataFlowDag, s: &Scene) -> Option<String> {
    let conns = connections(dag);
    let flip = s.params.is_some_and(|p| p.flip);
    for b in &s.boxes {
        let v = b.content.node;
        let want: BTreeSet<usize> = conns
            .keys()
            .filter(|(f, _)| *f == v)
            .map(|(_, t)| *t)
            .collect();
        let exit_row = if flip { b.rect.y } else { b.rect.bottom() - 1 };
        let exits: Vec<_> = s
            .edges
            .attaches
            .iter()
            .filter(|a| a.node == v && a.y == exit_row)
            .collect();
        if want.is_empty() {
            continue;
        }
        let mut got = BTreeSet::new();
        for a in &exits {
            for (x, y) in s.edges.reached_from(a) {
                for t in s.edges.attaches.iter().filter(|t| t.x == x && t.y == y) {
                    let Some(tb) = s.box_of(t.node) else { continue };
                    let entry_row = if flip {
                        tb.rect.bottom() - 1
                    } else {
                        tb.rect.y
                    };
                    if t.y != entry_row {
                        return Some(format!("{v} reaches the exit of {}", t.node));
                    }
                    got.insert(t.node);
                }
            }
        }
        if got != want {
            return Some(format!("{v} reaches {got:?}, its edges go to {want:?}"));
        }
    }
    None
}

#[test]
fn flow_edges_connect_exactly() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, dag, s) in scenes() {
        if let Some(e) = wrong_connection(&dag, &s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_edges_connect_exactly_catches_merged_entries() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::SharedEntryColumn, || {
        scenes()
            .iter()
            .any(|(_, dag, s)| wrong_connection(dag, s).is_some())
    });
    assert!(caught, "two buses entering one column must be caught");
}

#[test]
fn flow_nodes_with_several_parents_are_placed_once() {
    if crate::data_gate::absent() {
        return;
    }
    let multi = scenes()
        .into_iter()
        .filter(|(_, dag, _)| {
            let c = connections(dag);
            dag.nodes
                .iter()
                .any(|n| c.keys().filter(|(_, t)| *t == n.id).count() > 1)
        })
        .collect::<Vec<_>>();
    assert!(!multi.is_empty(), "a stream has a node with two parents");
    for (label, dag, s) in &multi {
        assert!(
            s.placed_twice.is_empty(),
            "{label}: placed twice {:?}",
            s.placed_twice
        );
        assert_eq!(s.boxes.len(), dag.nodes.len(), "{label}: one box per node");
    }
}

#[test]
fn flow_nodes_with_several_parents_placed_twice_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::MultiParentPlacedTwice, || {
        graphs().iter().any(|(_, dag, current)| {
            !flow_scene(dag, current.node, params()[0])
                .placed_twice
                .is_empty()
        })
    });
    assert!(caught, "a node laid out under both parents must be caught");
}

/// The selectable rows a box draws, and the text drawn where each region is.
fn region_mismatch(s: &Scene) -> Option<String> {
    let drawn: BTreeSet<(usize, String)> = s
        .boxes
        .iter()
        .flat_map(|b| {
            b.content
                .rows
                .iter()
                .filter(|r| r.kind.selectable())
                .map(move |r| (b.content.node, format!("{:?}", r.kind)))
        })
        .collect();
    let regions: BTreeSet<(usize, String)> = s
        .regions
        .iter()
        .map(|r| (r.node, format!("{:?}", r.row)))
        .collect();
    if drawn != regions || regions.len() != s.regions.len() {
        return Some(format!(
            "regions {:?} are not the drawn rows {:?}",
            regions.difference(&drawn).collect::<Vec<_>>(),
            drawn.difference(&regions).collect::<Vec<_>>()
        ));
    }
    let b = s.bounds;
    let w = u16::try_from(b.w.max(1)).unwrap_or(u16::MAX);
    let h = u16::try_from(b.h.max(1)).unwrap_or(u16::MAX);
    let area = ratatui::layout::Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    draw_scene_at(
        s,
        &Theme::of(ThemeKind::Dark),
        &mut buf,
        area,
        (b.x, b.y),
        None,
    );
    for r in &s.regions {
        let sb = s.box_of(r.node)?;
        let row = sb.content.rows.iter().find(|row| row.kind == r.row)?;
        let expected = row.lines.first().map(line_text).unwrap_or_default();
        let y = u16::try_from(r.rect.y - b.y).ok()?;
        let x0 = u16::try_from(r.rect.x - b.x).ok()?;
        let mut text = String::new();
        for x in x0..x0 + u16::try_from(r.rect.w).ok()? {
            if let Some(c) = buf.cell((x, y)) {
                text.push_str(c.symbol());
            }
        }
        if text.trim() != expected.trim() {
            return Some(format!(
                "node {} row {:?}: drawn {:?}, row {:?}",
                r.node,
                r.row,
                text.trim(),
                expected.trim()
            ));
        }
    }
    None
}

#[test]
fn flow_regions_equal_the_drawn_rows() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, _, s) in scenes() {
        if let Some(e) = region_mismatch(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_regions_from_all_bindings_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::FlowRegionsFromAllBindings, || {
        scenes()
            .iter()
            .any(|(_, _, s)| region_mismatch(s).is_some())
    });
    assert!(caught, "regions counted from all bindings must be caught");
}

fn reachable(regions: &[Region], start: &Region) -> BTreeSet<(usize, String)> {
    let key = |r: &Region| (r.node, format!("{:?}", r.row));
    let mut seen = BTreeSet::from([key(start)]);
    let mut todo = vec![*start];
    while let Some(r) = todo.pop() {
        for d in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            if let Some(n) = nearest(regions, &r, d) {
                if seen.insert(key(&n)) {
                    todo.push(n);
                }
            }
        }
    }
    seen
}

#[test]
fn flow_every_drawn_row_is_reachable_in_both_directions() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, _, s) in scenes() {
        let Some(first) = s.regions.first() else {
            continue;
        };
        assert_eq!(
            reachable(&s.regions, first).len(),
            s.regions.len(),
            "{label}: not every row reachable"
        );
        for r in &s.regions {
            assert!(
                reachable(&s.regions, r).contains(&(first.node, format!("{:?}", first.row))),
                "{label}: no way back from {r:?}"
            );
        }
    }
}

/// Where a region's row is drawn (the box's own row offsets, not the region).
fn drawn_y(s: &Scene, r: &Region) -> Option<i32> {
    let b = s.box_of(r.node)?;
    let i = b.content.rows.iter().position(|row| row.kind == r.row)?;
    Some(b.row_y(i))
}

/// A move whose target is not drawn in the move's direction from its start.
fn order_fault(s: &Scene) -> Option<String> {
    for r in &s.regions {
        let y = drawn_y(s, r)?;
        if let Some(n) = nearest(&s.regions, r, Direction::Down) {
            if drawn_y(s, &n)? <= y {
                return Some(format!("down from {r:?} went to {n:?}"));
            }
        }
        if let Some(n) = nearest(&s.regions, r, Direction::Up) {
            if drawn_y(s, &n)? >= y {
                return Some(format!("up from {r:?} went to {n:?}"));
            }
        }
    }
    None
}

#[test]
fn flow_down_goes_down_on_the_screen_in_both_directions() {
    if crate::data_gate::absent() {
        return;
    }
    // The row order of navigation is the order of the drawing, top-down or bottom-up.
    for (label, _, s) in scenes() {
        if let Some(e) = order_fault(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn flow_regions_not_mirrored_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::FlowRegionsNotMirrored, || {
        let all = scenes();
        let order = all.iter().any(|(_, _, s)| order_fault(s).is_some());
        let rows = all.iter().any(|(_, _, s)| region_mismatch(s).is_some());
        order && rows
    });
    assert!(
        caught,
        "bottom-up regions in the top-down order must be caught"
    );
}

#[test]
fn keys_move_the_selection_over_drawn_rows_and_flip_keeps_it() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = at("flow_term", 2, &["4"]);
    let start = m.flow.selection;
    assert!(start.is_some(), "mode 4 selects the node under the cursor");
    press(&mut m, &["k"]);
    let moved = m.flow.selection;
    assert_ne!(moved, start, "k moves the selection");
    press(&mut m, &["t"]);
    assert_eq!(m.flow.selection, moved, "t keeps the selected row");
    let scene = m.scene.clone().unwrap_or_default();
    assert!(moved.is_some_and(|s| scene.region_of(s).is_some()));
    // The tableau's state is its own.
    assert!(!m.tableau.flip);
    assert!(m.flow.flip);
}

#[test]
fn copy_and_goto_use_the_selected_node() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_infoview::protocol::ClientMessage;
    use oxilean_tui::message::Effect;
    let mut m = at("flow_term", 1, &["4"]);
    let effects = press(&mut m, &["y"]);
    let copied = effects.iter().find_map(|e| match e {
        Effect::Copy(t) => Some(t.clone()),
        _ => None,
    });
    let sel = m.flow.selection;
    let scene = m.scene.clone().unwrap_or_default();
    assert_eq!(copied, sel.and_then(|s| scene.copy_text(s)));
    // Standalone: goto moves the cursor to the node's range (never a navigate).
    let (dag, _) = m
        .flow_dag()
        .map(|(d, c)| (d.clone(), c))
        .unwrap_or_else(|| {
            panic!("a graph");
        });
    let node = sel.map(|s| s.node).unwrap_or(0);
    let effects = press(&mut m, &["g"]);
    let start = dag.nodes[node].range.start;
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::Send(ClientMessage::Navigate { .. }))),
        "standalone goto never navigates"
    );
    assert!(
        effects.iter().any(|e| matches!(e,
            Effect::MoveCursor { position, .. }
                if position.line == start.line && position.character == start.character)),
        "goto sends the cursor to the node: {effects:?}"
    );
}

// ---- G-m / G-n: the legend lists exactly the kinds present ----

fn legend_kinds(m: &Model) -> Vec<String> {
    let lines = oxilean_tui::view::overlays::legend_lines(m);
    let texts: Vec<String> = lines.iter().map(line_text).collect();
    KINDS
        .iter()
        .filter(|k| texts.iter().any(|t| t.contains(kind_description(**k))))
        .map(|k| format!("{k:?}"))
        .collect()
}

#[test]
fn flow_legend_lists_exactly_the_kinds_present() {
    if crate::data_gate::absent() {
        return;
    }
    for (name, n) in [("flow_term", 1), ("flow_term", 2), ("flow_forms", 4)] {
        let m = at(name, n, &["4"]);
        let (dag, _) = m
            .flow_dag()
            .unwrap_or_else(|| panic!("{name}#{n}: a graph"));
        let present: Vec<String> = kinds_present(dag)
            .iter()
            .map(|k| format!("{k:?}"))
            .collect();
        assert_eq!(legend_kinds(&m), present, "{name}#{n}");
        assert!(present.len() < KINDS.len());
    }
}

#[test]
fn flow_legend_listing_absent_kinds_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::LegendListsAllKinds, || {
        let m = at("flow_term", 1, &["4"]);
        let dag = m.flow_dag().map(|(d, _)| d.clone());
        let present: BTreeSet<_> = dag
            .iter()
            .flat_map(|d| d.nodes.iter().map(|n| format!("{:?}", n.kind)))
            .collect();
        legend_kinds(&m).iter().any(|k| !present.contains(k))
    });
    assert!(caught, "a legend listing absent kinds must be caught");
}

// ---- G-m / G-n: mode 5 names the slot's state ----

fn effect_text(m: &Model) -> String {
    oxilean_tui::view::flow::effect_lines(m)
        .map(|(_, l)| oxilean_tui::view::flow::plain_text(&l))
        .unwrap_or_default()
}

fn effect_cases() -> Vec<(Model, &'static str, &'static str)> {
    vec![
        (
            at("flow_term", 1, &["5"]),
            "no `do` block here",
            "not applicable",
        ),
        (
            at("flow_effect_state", 4, &["5"]),
            "no `do` block here",
            "not applicable",
        ),
        (
            at("flow_effect", 1, &["5"]),
            "`do` blocks are not elaborated by OxiLean yet",
            "unsupported",
        ),
        (
            at("flow_cut", 1, &["5"]),
            "the parse error: parse error",
            "unsupported",
        ),
        (
            at("flow_effect", 3, &["5"]),
            "a command that did not parse",
            "unparsed",
        ),
        (
            {
                let mut m = with_newer_value(
                    "flow_effect",
                    1,
                    "/block/effect_flow/state",
                    "drawn_by_a_newer_server",
                );
                press(&mut m, &["5"]);
                m
            },
            "does not know",
            "unknown",
        ),
    ]
}

#[test]
fn effect_pane_names_the_slot_state() {
    if crate::data_gate::absent() {
        return;
    }
    for (m, phrase, state) in effect_cases() {
        let t = effect_text(&m);
        assert!(t.contains(phrase), "{state}: {t}");
        if state != "not applicable" {
            assert!(
                !t.contains("not applicable"),
                "{state} shown as not applicable: {t}"
            );
        }
        assert_eq!(m.mode, DisplayMode::EffectFlow);
        assert!(m.scene.is_none(), "mode 5 draws no graph");
    }
}

#[test]
fn effect_unsupported_shown_as_not_applicable_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::EffectUnsupportedAsNotApplicable, || {
        effect_cases().into_iter().any(|(m, phrase, state)| {
            let t = effect_text(&m);
            !t.contains(phrase) || (state != "not applicable" && t.contains("not applicable"))
        })
    });
    assert!(
        caught,
        "an unsupported slot shown as not applicable must be caught"
    );
}

#[test]
fn an_unknown_effect_state_is_named_once() {
    if crate::data_gate::absent() {
        return;
    }
    let m = with_newer_value(
        "flow_effect",
        1,
        "/block/effect_flow/state",
        "drawn_by_a_newer_server",
    );
    assert_eq!(m.unknown_seen.len(), 1, "{:?}", m.unknown_seen);
    assert!(m
        .flash
        .as_deref()
        .is_some_and(|f| f.contains("drawn_by_a_newer_server")));
}

#[test]
fn the_mode_never_switches_by_itself() {
    if crate::data_gate::absent() {
        return;
    }
    // Term code with the tableau empty: the mode stays, the status bar names mode 4.
    let m = at("flow_term", 1, &[]);
    assert_eq!(m.mode, DisplayMode::Tableau);
    assert!(oxilean_tui::view::flow::content_hint(&m).is_some_and(|h| h.contains("mode 4")));
    // And a new snapshot of a do block in mode 4 keeps mode 4.
    let m = at("flow_effect", 1, &["4"]);
    assert_eq!(m.mode, DisplayMode::DataFlow);
}

// ---- the legend's colours are the colours the boxes use ----

/// The foreground of the first cell of `text` in row `y` of `buf`, by columns.
fn find_in_row(buf: &Buffer, y: u16, text: &str) -> Option<u16> {
    let w = buf.area.width;
    let mut row = String::new();
    let mut cols = Vec::new();
    for x in 0..w {
        if let Some(c) = buf.cell((x, y)) {
            for _ in 0..c.symbol().len() {
                cols.push(x);
            }
            row.push_str(c.symbol());
        }
    }
    row.find(text).and_then(|i| cols.get(i).copied())
}

fn fg_at(buf: &Buffer, x: u16, y: u16) -> Option<ratatui::style::Color> {
    buf.cell((x, y)).map(|c| c.fg)
}

/// Every kind's legend glyph has the colour of the frames of that kind, and the marks of the
/// boxes have the colours of their legend rows.
fn legend_colour_fault(name: &str, n: usize) -> Option<String> {
    use oxilean_tui::scene::flow::kind_icon;
    let mut m = at(name, n, &["4"]);
    let buf = support::render(&mut m);
    let scene = m.scene.clone()?;
    let main = oxilean_tui::areas::areas(&m).main;
    let (cx, cy) = m.flow.camera;
    let (dag, _) = m.flow_dag()?;
    let dag = dag.clone();
    let to_screen = |x: i32, y: i32| -> Option<(u16, u16)> {
        let sx = i32::from(main.x) + x - cx;
        let sy = i32::from(main.y) + y - cy;
        let inside = sx >= i32::from(main.x)
            && sx < i32::from(main.x + main.width)
            && sy >= i32::from(main.y)
            && sy < i32::from(main.y + main.height);
        if !inside {
            return None;
        }
        Some((u16::try_from(sx).ok()?, u16::try_from(sy).ok()?))
    };
    let mut frame = std::collections::BTreeMap::new();
    let mut marks = Vec::new();
    for b in &scene.boxes {
        let node = dag.node(b.content.node)?;
        if let Some((x, y)) = to_screen(b.rect.x, b.rect.y + 1) {
            frame.insert(
                format!("{:?}", node.kind),
                (kind_icon(node.kind), fg_at(&buf, x, y)),
            );
        }
        if let Some((x0, y)) = to_screen(b.rect.x, b.rect.y) {
            for dx in 0..u16::try_from(b.rect.w).unwrap_or(0) {
                if let Some(c) = buf.cell((x0 + dx, y)) {
                    if c.symbol() == "✗" || c.symbol() == "⊘" {
                        marks.push((c.symbol().to_string(), c.fg));
                    }
                }
            }
        }
    }
    press(&mut m, &["L"]);
    let legend = support::render(&mut m);
    let legend_fg = |desc: &str| -> Option<ratatui::style::Color> {
        (0..legend.area.height).find_map(|y| {
            find_in_row(&legend, y, desc).and_then(|x| fg_at(&legend, x.checked_sub(4)?, y))
        })
    };
    for k in kinds_present(&dag) {
        let (_, box_fg) = frame.get(&format!("{k:?}"))?;
        let lfg = legend_fg(kind_description(k));
        if lfg != *box_fg {
            return Some(format!("{k:?}: legend {lfg:?}, frames {box_fg:?}"));
        }
    }
    for (glyph, fg) in marks {
        let desc = if glyph == "✗" {
            "an error inside the node"
        } else {
            "not elaborated by OxiLean"
        };
        let lfg = legend_fg(desc);
        if lfg != Some(fg) {
            return Some(format!("{glyph}: legend {lfg:?}, box {fg:?}"));
        }
    }
    None
}

#[test]
fn flow_legend_colours_are_the_box_colours() {
    if crate::data_gate::absent() {
        return;
    }
    for (name, n) in [
        ("flow_term", 1),
        ("flow_term", 2),
        ("flow_forms", 1),
        ("flow_forms", 4),
    ] {
        if let Some(e) = legend_colour_fault(name, n) {
            panic!("{name}#{n}: {e}");
        }
    }
}

#[test]
fn flow_marks_in_kind_colour_are_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::FlowMarksInKindColour, || {
        legend_colour_fault("flow_forms", 4).is_some()
    });
    assert!(caught, "a mark drawn in the kind colour must be caught");
}

// ---- mode 4 names an unknown slot state ----

#[test]
fn data_flow_pane_names_an_unknown_state() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = with_newer_value(
        "flow_term",
        1,
        "/block/data_flow/state",
        "drawn_by_a_newer_server",
    );
    press(&mut m, &["4"]);
    assert!(m.scene.is_none(), "no graph is guessed");
    let text = oxilean_tui::view::flow::data_flow_lines(&m)
        .map(|(_, l)| oxilean_tui::view::flow::plain_text(&l))
        .unwrap_or_default();
    assert!(
        text.contains("unknown") || text.contains("does not know"),
        "{text}"
    );
    assert!(m
        .unknown_seen
        .iter()
        .any(|u| u.describe().contains("drawn_by_a_newer_server")));
}
