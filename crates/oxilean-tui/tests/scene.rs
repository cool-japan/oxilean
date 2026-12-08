//! Gates G-f and G-g for the graph modes: the layout (no overlaps, the width cap, orphans
//! apart, edges outside boxes), the navigation regions (aligned with the drawn rows, every
//! row reachable, moves go in their direction), checked on every proof of the recorded
//! streams, at every zoom, flipped and not. Each check also runs once with its planted fault
//! and must catch it.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{Current, ProofDag, ProofState, ServerMessage};
use oxilean_tui::faults::{with_fault, TuiFault};
use oxilean_tui::scene::content::{line_text, RowKind, Zoom};
use oxilean_tui::scene::layout::Rect;
use oxilean_tui::scene::nav::{nearest, Direction, Region};
use oxilean_tui::scene::{proof_scene, Scene, SceneParams, MAX_TEXT_WIDTH};
use oxilean_tui::theme::{Theme, ThemeKind};
use oxilean_tui::view::canvas::draw_scene_at;
use ratatui::buffer::Buffer;
use std::collections::BTreeSet;
use support::{load_stream, STREAMS};

/// Every traced proof of the streams, with a label.
fn proofs() -> Vec<(String, ProofDag, Current)> {
    let mut out = Vec::new();
    for spec in STREAMS {
        for (i, m) in load_stream(spec.name).into_iter().enumerate() {
            if let ServerMessage::Snapshot(s) = m {
                if let Some(ProofState::Traced { dag, current }) = s.block.map(|b| b.proof) {
                    out.push((format!("{}#{i}", spec.name), dag, current));
                }
            }
        }
    }
    assert!(
        out.len() >= 15,
        "the streams hold {} traced proofs",
        out.len()
    );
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

/// Every scene of every proof under every parameter set.
fn scenes() -> Vec<(String, Scene)> {
    let mut out = Vec::new();
    for (label, dag, current) in proofs() {
        for p in params() {
            out.push((
                format!("{label} {:?} flip={} max={}", p.zoom, p.flip, p.max_text),
                proof_scene(&dag, &current, p),
            ));
        }
    }
    out
}

fn overlapping_boxes(scene: &Scene) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, a) in scene.boxes.iter().enumerate() {
        for b in scene.boxes.iter().skip(i + 1) {
            if a.rect.intersects(&b.rect) {
                out.push((a.content.node, b.content.node));
            }
        }
    }
    out
}

fn first_overlap(scenes: &[(String, Scene)]) -> Option<String> {
    scenes.iter().find_map(|(label, s)| {
        let o = overlapping_boxes(s);
        (!o.is_empty()).then(|| format!("{label}: boxes {o:?} overlap"))
    })
}

#[test]
fn layout_has_no_overlaps_on_fixtures() {
    if crate::data_gate::absent() {
        return;
    }
    let found = first_overlap(&scenes());
    assert!(found.is_none(), "{found:?}");
}

#[test]
fn layout_has_no_overlaps_catches_the_planted_fault() {
    if crate::data_gate::absent() {
        return;
    }
    let found = with_fault(TuiFault::NoOverlapResolution, || first_overlap(&scenes()));
    assert!(
        found.is_some(),
        "the layout without overlap resolution must overlap somewhere"
    );
}

#[test]
fn edges_never_cross_a_box() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        for (x, y, g) in s.edges.cells() {
            let inside = s.boxes.iter().find(|b| {
                x > b.rect.x && x < b.rect.right() - 1 && y > b.rect.y && y < b.rect.bottom() - 1
            });
            assert!(
                inside.is_none(),
                "{label}: edge {g} at ({x},{y}) inside box {:?}",
                inside.map(|b| b.content.node)
            );
        }
        for a in &s.edges.attaches {
            let on_border = s.boxes.iter().any(|b| {
                (a.y == b.rect.y || a.y == b.rect.bottom() - 1)
                    && a.x > b.rect.x
                    && a.x < b.rect.right() - 1
            });
            assert!(
                on_border,
                "{label}: attach at ({},{}) is not on a box border",
                a.x, a.y
            );
        }
    }
}

#[test]
fn edge_ports_leave_the_titles_readable() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        for b in &s.boxes {
            let title_end = b.rect.x
                + 2
                + i32::try_from(oxilean_tui::scene::title_cells(&b.content, b.rect.w)).unwrap_or(0);
            for a in &s.edges.attaches {
                if a.y == b.rect.y && a.x > b.rect.x && a.x < b.rect.right() - 1 {
                    assert!(
                        a.x > title_end,
                        "{label}: an edge meets box {} inside its title",
                        b.content.node
                    );
                }
            }
        }
    }
}

#[test]
fn boxes_respect_the_width_cap() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        let cap = s.params.map_or(MAX_TEXT_WIDTH, |p| p.max_text);
        for b in &s.boxes {
            // The text width plus the two borders and the two padding cells.
            assert!(
                usize::try_from(b.rect.w).unwrap_or(usize::MAX) <= cap + 4,
                "{label}: box {} is {} wide (cap {cap})",
                b.content.node,
                b.rect.w
            );
            for row in &b.content.rows {
                for l in &row.lines {
                    let w = oxilean_tui::text::width(&line_text(l));
                    assert!(
                        w <= cap,
                        "{label}: a line of box {} is {w} cells (cap {cap})",
                        b.content.node
                    );
                }
            }
        }
    }
}

#[test]
fn orphans_are_placed_apart_from_the_tree() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_tui::scene::units::Units;
    let mut seen = 0;
    let mut merged = 0;
    for (label, dag, current) in proofs() {
        if dag.orphans.is_empty() {
            continue;
        }
        let units = Units::of(&dag);
        // The units drawn as orphans: no lineage parent, not a root block.
        let orphan_units: BTreeSet<usize> = units
            .reps
            .iter()
            .copied()
            .filter(|r| units.lineage_parents(&dag, *r).is_empty() && !dag.roots.contains(r))
            .collect();
        for p in params() {
            let s = proof_scene(&dag, &current, p);
            // Every orphan step is drawn: in its own orphan box, or as a run of a unit drawn
            // in the tree (a later run of a written tactic whose first run has a parent).
            for o in &dag.orphans {
                let drawn = s.drawn_node(o.node).and_then(|n| s.box_of(n));
                assert!(
                    drawn.is_some(),
                    "{label}: orphan step {} is not drawn",
                    o.node
                );
                if s.drawn_node(o.node)
                    .is_some_and(|n| !orphan_units.contains(&n))
                {
                    merged += 1;
                }
            }
            let tree: Vec<Rect> = s
                .boxes
                .iter()
                .filter(|b| !orphan_units.contains(&b.content.node))
                .map(|b| b.rect)
                .collect();
            let orphans: Vec<Rect> = s
                .boxes
                .iter()
                .filter(|b| orphan_units.contains(&b.content.node))
                .map(|b| b.rect)
                .collect();
            assert_eq!(
                orphans.len(),
                orphan_units.len(),
                "{label}: every orphan unit is drawn"
            );
            if orphans.is_empty() {
                continue;
            }
            let tree_bottom = tree.iter().map(Rect::bottom).max().unwrap_or(0);
            let tree_top = tree.iter().map(|r| r.y).min().unwrap_or(0);
            for o in &orphans {
                // Below the tree (above it when flipped), never beside a tree box.
                assert!(
                    o.y >= tree_bottom || o.bottom() <= tree_top,
                    "{label} flip={}: orphan at {o:?} is inside the tree's rows",
                    p.flip
                );
            }
            assert!(
                s.orphan_label.is_some(),
                "{label}: the orphan group is labelled"
            );
            seen += 1;
        }
    }
    assert!(seen + merged > 0, "a stream has orphan steps");
}

/// For every region, the text drawn at its place equals the first line of its row.
fn misaligned_region(scene: &Scene) -> Option<String> {
    let b = scene.bounds;
    let w = u16::try_from(b.w.max(1)).unwrap_or(u16::MAX);
    let h = u16::try_from(b.h.max(1)).unwrap_or(u16::MAX);
    let area = ratatui::layout::Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    draw_scene_at(
        scene,
        &Theme::of(ThemeKind::Dark),
        &mut buf,
        area,
        (b.x, b.y),
        None,
    );
    for r in &scene.regions {
        let Some(sb) = scene.box_of(r.node) else {
            return Some(format!("region of node {} without a box", r.node));
        };
        if r.row == RowKind::Box {
            // The title row and every note line below it: the title is drawn on the region's
            // first row, and the region is as tall as the box's rows plus the title.
            let lines: usize = sb.content.rows.iter().map(|row| row.lines.len()).sum();
            if usize::try_from(r.rect.h).ok() != Some(lines + 1) || r.rect.y != sb.rect.y {
                return Some(format!(
                    "box region of node {} at {:?}, box at {:?} with {lines} lines",
                    r.node, r.rect, sb.rect
                ));
            }
            let y = u16::try_from(r.rect.y - b.y).ok()?;
            let mut drawn = String::new();
            for x in 0..w {
                if let Some(c) = buf.cell((x, y)) {
                    drawn.push_str(c.symbol());
                }
            }
            let head: String = sb.content.title.chars().take(4).collect();
            if !drawn.contains(head.trim()) {
                return Some(format!(
                    "node {} box region: title {:?} not on row {:?}",
                    r.node, sb.content.title, drawn
                ));
            }
            continue;
        }
        let Some(row) = sb.content.rows.iter().find(|row| row.kind == r.row) else {
            return Some(format!(
                "region {:?} of node {} without a row",
                r.row, r.node
            ));
        };
        let expected = row.lines.first().map(line_text).unwrap_or_default();
        let y = u16::try_from(r.rect.y - b.y).ok()?;
        let x0 = u16::try_from(r.rect.x - b.x).ok()?;
        let mut drawn = String::new();
        for x in x0..x0 + u16::try_from(r.rect.w).ok()? {
            if let Some(c) = buf.cell((x, y)) {
                drawn.push_str(c.symbol());
            }
        }
        if drawn.trim() != expected.trim() {
            return Some(format!(
                "node {} row {:?}: drawn {:?}, row {:?}",
                r.node,
                r.row,
                drawn.trim(),
                expected.trim()
            ));
        }
    }
    None
}

#[test]
fn regions_align_with_drawn_rows() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        if let Some(e) = misaligned_region(&s) {
            panic!("{label}: {e}");
        }
    }
}

#[test]
fn regions_align_with_drawn_rows_catches_the_planted_fault() {
    if crate::data_gate::absent() {
        return;
    }
    let caught = with_fault(TuiFault::RegionsOffByOne, || {
        scenes().iter().any(|(_, s)| misaligned_region(s).is_some())
    });
    assert!(caught, "regions one row off must be caught");
}

fn reachable(regions: &[Region], start: &Region) -> BTreeSet<(usize, String)> {
    let key = |r: &Region| (r.node, format!("{:?}", r.row));
    let mut seen = BTreeSet::new();
    let mut todo = vec![*start];
    seen.insert(key(start));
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
fn every_row_is_reachable_from_every_row() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        let Some(first) = s.regions.first() else {
            continue;
        };
        let all = reachable(&s.regions, first).len();
        assert_eq!(
            all,
            s.regions.len(),
            "{label}: {} of {} rows reachable from the first",
            all,
            s.regions.len()
        );
        // And back: from every row, the first row is reachable.
        for r in &s.regions {
            let back = reachable(&s.regions, r);
            assert!(
                back.contains(&(first.node, format!("{:?}", first.row))),
                "{label}: no way back from {r:?}"
            );
        }
    }
}

#[test]
fn moves_go_in_their_direction() {
    if crate::data_gate::absent() {
        return;
    }
    for (label, s) in scenes() {
        for r in &s.regions {
            for d in [
                Direction::Up,
                Direction::Down,
                Direction::Left,
                Direction::Right,
            ] {
                let Some(n) = nearest(&s.regions, r, d) else {
                    continue;
                };
                let ok = match d {
                    Direction::Down => n.rect.y >= r.rect.bottom(),
                    Direction::Up => n.rect.bottom() <= r.rect.y,
                    Direction::Right => n.rect.x >= r.rect.right(),
                    Direction::Left => n.rect.right() <= r.rect.x,
                };
                assert!(ok, "{label}: {d:?} from {r:?} went to {n:?}");
            }
        }
    }
}

#[test]
fn down_inside_a_box_takes_the_next_row() {
    if crate::data_gate::absent() {
        return;
    }
    // Within one box, `j` from a row goes to the row right below it.
    for (label, s) in scenes() {
        for b in &s.boxes {
            let mine: Vec<&Region> = s
                .regions
                .iter()
                .filter(|r| r.node == b.content.node)
                .collect();
            for pair in mine.windows(2) {
                let got = nearest(&s.regions, pair[0], Direction::Down);
                assert_eq!(
                    got.as_ref(),
                    Some(pair[1]),
                    "{label}: box {}",
                    b.content.node
                );
            }
        }
    }
}

fn edge_in_a_box(scenes: &[(String, Scene)]) -> bool {
    scenes.iter().any(|(_, s)| {
        s.edges.cells().any(|(x, y, _)| {
            s.boxes.iter().any(|b| {
                x > b.rect.x && x < b.rect.right() - 1 && y > b.rect.y && y < b.rect.bottom() - 1
            })
        })
    })
}

/// A layout the recorded proofs no longer have since a written tactic is one box (GK-M11):
/// a short box beside a tall one in a layer, the short one feeding a box placed under the tall
/// one, so its line must cross the layer below the tall box, not beside it.
fn short_beside_tall() -> Vec<(String, Scene)> {
    use oxilean_tui::scene::content::{BoxContent, BoxState, ContentRow, Mark, Seg};
    use oxilean_tui::scene::layout::LayoutInput;
    use oxilean_tui::scene::place;
    use oxilean_tui::theme::Role;
    let boxed = |node: usize, rows: usize, ports_in: usize| BoxContent {
        node,
        title: format!("step {node}"),
        mark: Mark::None,
        state: BoxState::Inactive,
        rows: (0..rows)
            .map(|i| ContentRow {
                kind: RowKind::Goal(i),
                lines: vec![vec![Seg::new(format!("⊢ goal {i}"), Role::Goal)]],
                copy: String::new(),
            })
            .collect(),
        time: None,
        icon: None,
        badge: None,
        ports_in,
    };
    let mut out = Vec::new();
    for flip in [false, true] {
        let params = SceneParams {
            max_text: MAX_TEXT_WIDTH,
            zoom: Zoom::Full,
            timing: false,
            flip,
        };
        let contents = vec![
            boxed(0, 1, 1),
            boxed(1, 1, 1),
            boxed(2, 10, 1),
            boxed(3, 1, 2),
        ];
        let sizes = contents
            .iter()
            .map(|c| oxilean_tui::scene::size_of(c, params.max_text))
            .collect();
        let input = LayoutInput {
            sizes,
            children: vec![vec![1, 2], vec![3], vec![3], vec![]],
            roots: vec![0],
            orphans: vec![],
            primary: vec![None, None, None, Some(2)],
        };
        out.push((
            format!("short beside tall flip={flip}"),
            place(
                contents,
                input,
                params,
                &[],
                &std::collections::BTreeMap::new(),
            ),
        ));
    }
    out
}

#[test]
fn edges_never_cross_a_box_catches_the_planted_fault() {
    if crate::data_gate::absent() {
        return;
    }
    let all = || {
        let mut s = scenes();
        s.extend(short_beside_tall());
        s
    };
    assert!(!edge_in_a_box(&all()));
    assert!(with_fault(TuiFault::BusBesideParent, || edge_in_a_box(
        &all()
    )));
}

fn port_in_a_title(scenes: &[(String, Scene)]) -> bool {
    scenes.iter().any(|(_, s)| {
        s.boxes.iter().any(|b| {
            let title_end = b.rect.x
                + 2
                + i32::try_from(oxilean_tui::scene::title_cells(&b.content, b.rect.w)).unwrap_or(0);
            s.edges
                .attaches
                .iter()
                .any(|a| a.y == b.rect.y && a.x > b.rect.x && a.x <= title_end)
        })
    })
}

#[test]
fn edge_ports_leave_the_titles_readable_catches_the_planted_fault() {
    if crate::data_gate::absent() {
        return;
    }
    assert!(!port_in_a_title(&scenes()));
    assert!(with_fault(TuiFault::PortsAtCentre, || port_in_a_title(
        &scenes()
    )));
}

/// The text of the cells drawn with the selection style, row by row.
fn highlighted_text(m: &mut oxilean_tui::model::Model) -> Vec<String> {
    let buf = support::render(m);
    let sel_bg = Theme::of(m.theme).selection().bg;
    let mut rows = Vec::new();
    for y in 0..buf.area.height {
        let mut s = String::new();
        for x in 0..buf.area.width {
            if let Some(c) = buf.cell((x, y)) {
                if Some(c.bg) == sel_bg {
                    s.push_str(c.symbol());
                }
            }
        }
        if !s.trim().is_empty() {
            rows.push(s.trim().to_string());
        }
    }
    rows
}

fn highlight_is_on_the_selected_text() -> Result<(), String> {
    let mut m = support::model_at("fail_mid", 1);
    for keys in [&[][..], &["k"][..], &["k", "k"][..], &["k", "h"][..]] {
        support::press(&mut m, keys);
        support::render(&mut m);
        let sel = m.tableau.selection.ok_or("no selection")?;
        let scene = m.scene.as_ref().ok_or("no scene")?;
        let b = scene.box_of(sel.node).ok_or("selected box not found")?;
        let expected = if sel.row == RowKind::Box {
            // The box itself: its title row is highlighted first.
            b.content.title.clone()
        } else {
            b.content
                .rows
                .iter()
                .find(|r| r.kind == sel.row)
                .and_then(|r| r.lines.first())
                .map(line_text)
                .ok_or("selected row not found")?
        };
        let got = highlighted_text(&mut m);
        let first = got.first().map(String::as_str).unwrap_or_default();
        let ok = if sel.row == RowKind::Box {
            first.contains(expected.trim())
        } else {
            first == expected.trim()
        };
        if !ok {
            return Err(format!("highlight {got:?}, selected row {expected:?}"));
        }
    }
    Ok(())
}

#[test]
fn selection_highlight_covers_selected_text() {
    if crate::data_gate::absent() {
        return;
    }
    if let Err(e) = highlight_is_on_the_selected_text() {
        panic!("{e}");
    }
}

#[test]
fn selection_highlight_covers_selected_text_catches_the_planted_fault() {
    assert!(with_fault(TuiFault::RegionsOffByOne, highlight_is_on_the_selected_text).is_err());
}
