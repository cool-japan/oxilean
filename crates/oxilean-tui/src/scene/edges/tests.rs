use super::super::layout::{arrange, finish, layout, Arrangement, LayoutInput};
use super::*;

#[test]
fn glyphs_merge_sides() {
    assert_eq!(glyph(UP | DOWN), '│');
    assert_eq!(glyph(DOWN | LEFT | RIGHT), '┬');
    assert_eq!(glyph(UP | RIGHT), '╰');
    assert_eq!(glyph(UP | DOWN | LEFT | RIGHT), '┼');
}

fn routed(input: &LayoutInput, flip: bool) -> (Placement, EdgeGrid) {
    let arr = arrange(input);
    let plan = plan(&arr, &|_| None);
    let mut p = finish(&arr, &plan.tracks);
    let mut grid = route(&p, &plan);
    if flip {
        p.mirror();
        grid.mirror(p.layers_height);
    }
    (p, grid)
}

fn two_children() -> LayoutInput {
    LayoutInput {
        sizes: vec![(7, 3), (7, 3), (7, 3)],
        children: vec![vec![1, 2], vec![], vec![]],
        roots: vec![0],
        ..LayoutInput::default()
    }
}

#[test]
fn edges_stay_in_the_gap_and_reach_both_children() {
    let (p, grid) = routed(&two_children(), false);
    let rects: Vec<Rect> = p.rects.iter().flatten().copied().collect();
    for (x, y, _) in grid.cells() {
        assert!(
            rects.iter().all(|r| !r.contains(x, y)),
            "edge cell ({x},{y}) inside a box"
        );
    }
    let r0 = p.rects[0].expect("r");
    let r1 = p.rects[1].expect("r");
    let r2 = p.rects[2].expect("r");
    assert_eq!(grid.at(r0.center_x(), r0.bottom()), Some('│'));
    assert_eq!(grid.at(r1.center_x(), r1.y - 1), Some('│'));
    assert_eq!(grid.at(r2.center_x(), r2.y - 1), Some('│'));
    let mid = r0.bottom() + 1;
    assert_eq!(grid.at(r0.center_x(), mid), Some('┴'));
    assert_eq!(grid.at(r1.center_x(), mid), Some('╭'));
    assert_eq!(grid.at(r2.center_x(), mid), Some('╮'));
    assert_eq!(grid.attaches.len(), 3);
}

#[test]
fn flipped_edges_go_up() {
    let input = LayoutInput {
        sizes: vec![(7, 3), (7, 3)],
        children: vec![vec![1], vec![]],
        roots: vec![0],
        ..LayoutInput::default()
    };
    let (p, grid) = routed(&input, true);
    let r0 = p.rects[0].expect("r");
    let r1 = p.rects[1].expect("r");
    assert!(r1.bottom() < r0.y);
    for y in r1.bottom()..r0.y {
        assert_eq!(grid.at(r0.center_x(), y), Some('│'), "row {y}");
    }
    assert!(grid.attaches.iter().any(|a| a.y == r0.y && a.glyph == '┴'));
}

#[test]
fn layout_and_route_agree_on_the_gap_rows() {
    let p = layout(&two_children(), false);
    let (q, _) = routed(&two_children(), false);
    assert_eq!(p.rects, q.rects);
}

/// Every edge leaving `node` reaches exactly the entry attachments of its own targets: the
/// connectivity a reader of the screen sees.
fn connected_with(
    arr: &Arrangement,
    plan: &RoutePlan,
    grid: &EdgeGrid,
    node: usize,
) -> Result<(), String> {
    let Some(start) = grid.attaches.iter().find(|a| {
        a.node == node
            && plan
                .buses
                .get(a.bus)
                .is_some_and(|b| b.source == Slot::Node(node))
    }) else {
        return Err(format!("{node} has no exit"));
    };
    let mut want = BTreeSet::new();
    for ((from, to), chain) in &arr.chains {
        if *from != node || chain.len() < 2 {
            continue;
        }
        let last_source = chain[chain.len() - 2];
        for a in &grid.attaches {
            if a.node == *to
                && plan
                    .buses
                    .get(a.bus)
                    .is_some_and(|b| b.source == last_source)
            {
                want.insert((a.x, a.y));
            }
        }
    }
    let reached = grid.reached_from(start);
    if reached == want {
        Ok(())
    } else {
        Err(format!("from {node}: reached {reached:?}, wanted {want:?}"))
    }
}

fn check_all(input: &LayoutInput, flip: bool) -> Result<(), String> {
    let arr = arrange(input);
    let plan = plan(&arr, &|_| None);
    let mut p = finish(&arr, &plan.tracks);
    let mut grid = route(&p, &plan);
    if flip {
        p.mirror();
        grid.mirror(p.layers_height);
    }
    for (node, targets) in input.children.iter().enumerate() {
        if !targets.is_empty() {
            connected_with(&arr, &plan, &grid, node)?;
        }
    }
    Ok(())
}

/// Two buses whose spans overlap in one gap: 0 -> {2, 4} and 1 -> {3}, placed so that the
/// horizontal lines would share cells.
fn crossing_buses() -> LayoutInput {
    LayoutInput {
        sizes: vec![(5, 3), (5, 3), (5, 3), (5, 3), (5, 3)],
        children: vec![vec![2, 4], vec![3, 4], vec![], vec![], vec![]],
        roots: vec![0, 1],
        // 3 and 4 are placed under 1, 2 under 0: the line from 0 to 4 passes 1's lines.
        primary: vec![None, None, Some(0), Some(1), Some(1)],
        orphans: Vec::new(),
    }
}

#[test]
fn overlapping_buses_get_their_own_tracks_and_stay_unconnected() {
    // 0 -> 2, 0 -> 3 crosses 1 -> 4 when the children are interleaved by the packing.
    let input = LayoutInput {
        sizes: vec![(5, 3), (5, 3), (5, 3), (5, 3), (5, 3)],
        children: vec![vec![2, 3], vec![4], vec![], vec![], vec![]],
        roots: vec![0, 1],
        primary: vec![None, None, Some(0), Some(0), Some(1)],
        orphans: Vec::new(),
    };
    for input in [input, crossing_buses()] {
        for flip in [false, true] {
            if let Err(e) = check_all(&input, flip) {
                panic!("flip={flip}: {e}");
            }
        }
    }
}

#[test]
fn a_cross_edge_crosses_without_a_junction() {
    // 0 -> {2, 3}, 1 -> 2 where 1 sits right of 0 and 2 is under 0: 1's bus crosses 0's
    // stub into 3 or 0's bus, never joining it.
    let input = LayoutInput {
        sizes: vec![(5, 3), (5, 3), (5, 3), (5, 3)],
        children: vec![vec![2, 3], vec![2], vec![], vec![]],
        roots: vec![0, 1],
        primary: vec![None, None, Some(0), Some(0)],
        orphans: Vec::new(),
    };
    for flip in [false, true] {
        check_all(&input, flip).unwrap_or_else(|e| panic!("flip={flip}: {e}"));
    }
}

#[test]
fn crossings_drawn_as_junctions_are_caught() {
    use crate::faults::{with_fault, TuiFault};
    let input = crossing_buses();
    let arr = arrange(&input);
    let plan = plan(&arr, &|_| None);
    let grid = route(&finish(&arr, &plan.tracks), &plan);
    assert!(
        grid.cells.values().any(|c| c.is_crossing()),
        "the input must make two lines cross"
    );
    assert!(check_all(&input, false).is_ok());
    let bad = with_fault(TuiFault::CrossingsAsJunctions, || {
        check_all(&input, false).is_err()
    });
    assert!(
        bad,
        "a crossing drawn as a junction must connect unrelated lines"
    );
}

#[test]
fn long_edges_pass_the_layers_in_their_own_column() {
    let input = LayoutInput {
        sizes: vec![(8, 3), (30, 5), (30, 5), (8, 3)],
        children: vec![vec![1, 3], vec![2], vec![3], vec![]],
        roots: vec![0],
        ..LayoutInput::default()
    };
    for flip in [false, true] {
        let (p, grid) = routed(&input, flip);
        for (x, y, g) in grid.cells() {
            for r in p.rects.iter().flatten() {
                assert!(
                    !(x > r.x && x < r.right() - 1 && y > r.y && y < r.bottom() - 1),
                    "flip={flip}: edge {g} at ({x},{y}) inside {r:?}"
                );
            }
        }
        check_all(&input, flip).unwrap_or_else(|e| panic!("flip={flip}: {e}"));
    }
}

#[test]
fn two_buses_into_one_box_enter_at_their_own_columns() {
    let input = LayoutInput {
        sizes: vec![(5, 3), (9, 3), (11, 3)],
        children: vec![vec![2], vec![2], vec![]],
        roots: vec![0, 1],
        ..LayoutInput::default()
    };
    let arr = arrange(&input);
    let wide = |slot: Slot| match slot {
        Slot::Node(2) => {
            let x = arr.xs[2].unwrap_or(0);
            Some(PortRoom {
                exit: x + 5,
                entry: x + 5,
                entry_min: x + 1,
                entry_max: x + 9,
            })
        }
        _ => None,
    };
    let plan = plan(&arr, &wide);
    let cols: Vec<i32> = plan
        .buses
        .iter()
        .flat_map(|b| b.targets.iter().map(|t| t.1))
        .collect();
    assert_eq!(cols.len(), 2);
    assert_ne!(cols[0], cols[1]);
    let p = finish(&arr, &plan.tracks);
    let grid = route(&p, &plan);
    for n in 0..2 {
        connected_with(&arr, &plan, &grid, n).unwrap_or_else(|e| panic!("{e}"));
    }
    let shared = crate::faults::with_fault(crate::faults::TuiFault::SharedEntryColumn, || {
        let plan = super::plan(&arr, &wide);
        let p = finish(&arr, &plan.tracks);
        let grid = route(&p, &plan);
        (0..2).any(|n| connected_with(&arr, &plan, &grid, n).is_err())
    });
    assert!(
        shared,
        "two buses merged into one entry column must be caught"
    );
}
