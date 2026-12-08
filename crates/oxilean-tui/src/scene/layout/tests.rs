use super::*;
use crate::faults::with_fault;

fn input(sizes: Vec<(i32, i32)>, children: Vec<Vec<usize>>, roots: Vec<usize>) -> LayoutInput {
    LayoutInput {
        sizes,
        children,
        roots,
        orphans: Vec::new(),
        primary: Vec::new(),
    }
}

/// A root with three children; the middle child has two wide children.
fn wide_tree() -> LayoutInput {
    input(
        vec![(10, 3), (8, 3), (8, 3), (8, 3), (30, 4), (30, 4)],
        vec![vec![1, 2, 3], vec![], vec![4, 5], vec![], vec![], vec![]],
        vec![0],
    )
}

#[test]
fn layout_separates_wide_siblings() {
    let p = layout(&wide_tree(), false);
    assert!(overlaps(&p).is_empty(), "{:?}", p.rects);
    let r1 = p.rects[1].expect("placed");
    let r2 = p.rects[2].expect("placed");
    let r3 = p.rects[3].expect("placed");
    assert!(r1.right() + SIBLING_GAP <= r2.x || r2.right() + SIBLING_GAP <= r1.x);
    assert!(r2.right() + SIBLING_GAP <= r3.x);
    let r4 = p.rects[4].expect("placed");
    let r5 = p.rects[5].expect("placed");
    assert!(r4.right() + SIBLING_GAP <= r5.x);
}

#[test]
fn layout_separates_wide_siblings_fails_without_resolution() {
    let p = with_fault(TuiFault::NoOverlapResolution, || {
        layout(&wide_tree(), false)
    });
    assert!(
        !overlaps(&p).is_empty(),
        "the planted fault must overlap boxes"
    );
}

#[test]
fn parent_is_centred_over_its_children() {
    let p = layout(
        &input(
            vec![(6, 3), (6, 3), (6, 3)],
            vec![vec![1, 2], vec![], vec![]],
            vec![0],
        ),
        false,
    );
    let r0 = p.rects[0].expect("placed");
    let r1 = p.rects[1].expect("placed");
    let r2 = p.rects[2].expect("placed");
    let mid = (r1.center_x() + r2.center_x()) / 2;
    assert!((r0.center_x() - mid).abs() <= 1, "{r0:?} {r1:?} {r2:?}");
    assert_eq!(r1.y, r0.bottom() + LAYER_GAP);
}

#[test]
fn flip_mirrors_layers() {
    let inp = input(vec![(6, 3), (6, 5)], vec![vec![1], vec![]], vec![0]);
    let down = layout(&inp, false);
    let up = layout(&inp, true);
    let (d0, d1) = (down.rects[0].expect("r"), down.rects[1].expect("r"));
    let (u0, u1) = (up.rects[0].expect("r"), up.rects[1].expect("r"));
    assert!(d0.y < d1.y);
    assert!(u0.y > u1.y);
    assert_eq!(u0.y, u1.bottom() + LAYER_GAP);
    assert!(overlaps(&up).is_empty());
}

#[test]
fn orphans_stand_apart_in_a_row_below_the_forest() {
    let mut inp = input(
        vec![(6, 3), (6, 3), (9, 2), (9, 2)],
        vec![vec![1], vec![], vec![], vec![]],
        vec![0],
    );
    inp.orphans = vec![2, 3];
    for flip in [false, true] {
        let p = layout(&inp, flip);
        let forest_bottom = p.rects[0]
            .expect("r")
            .bottom()
            .max(p.rects[1].expect("r").bottom());
        let o2 = p.rects[2].expect("orphan placed");
        let o3 = p.rects[3].expect("orphan placed");
        assert_eq!(o2.y, forest_bottom + ORPHAN_ROW_OFFSET);
        // The label row (drawn `ORPHAN_LABEL_ROWS` above the orphans) keeps one box margin
        // of blank rows below the layers.
        assert_eq!(
            (o2.y - ORPHAN_LABEL_ROWS) - forest_bottom,
            ORPHAN_LABEL_CLEARANCE
        );
        assert_eq!(o3.y, o2.y);
        assert_eq!(o3.x, o2.right() + ORPHAN_COL_GAP);
        assert_eq!(p.layers[2], None);
        assert!(overlaps(&p).is_empty());
    }
}

#[test]
fn several_roots_and_cycles_terminate() {
    // 0 -> 1 -> 0 (malformed) and a second root 2.
    let inp = input(
        vec![(4, 3), (4, 3), (4, 3)],
        vec![vec![1], vec![0], vec![]],
        vec![0, 2],
    );
    let p = layout(&inp, false);
    assert!(p.rects.iter().all(|r| r.is_some()));
    assert!(overlaps(&p).is_empty());
}

/// The shape of `twice` in mode 4: two sources (a parameter, a lambda) and a node both use.
fn two_parents() -> LayoutInput {
    input(
        vec![(9, 3), (12, 4), (10, 3)],
        vec![vec![2], vec![2], vec![]],
        vec![0, 1],
    )
}

#[test]
fn a_node_with_two_parents_is_placed_once() {
    let mut inp = two_parents();
    inp.primary = vec![None, None, Some(1)];
    let p = layout(&inp, false);
    assert!(placed_twice(&p).is_empty(), "{:?}", p.placed);
    assert_eq!(p.placed.iter().filter(|v| **v == 2).count(), 1);
    let r2 = p.rects[2].expect("placed");
    assert_eq!(p.layers[2], Some(1));
    // Under its primary parent: centred under node 1.
    let r1 = p.rects[1].expect("placed");
    assert!((r2.center_x() - r1.center_x()).abs() <= 1, "{r1:?} {r2:?}");
    assert!(overlaps(&p).is_empty());
}

#[test]
fn a_node_with_two_parents_is_placed_once_catches_the_planted_fault() {
    let p = with_fault(TuiFault::MultiParentPlacedTwice, || {
        layout(&two_parents(), false)
    });
    assert_eq!(placed_twice(&p), vec![2]);
}

/// 0 -> 1 -> 2 -> 3 and a long edge 0 -> 3 next to a wide box in layers 1 and 2.
fn long_edge() -> LayoutInput {
    input(
        vec![(8, 3), (30, 5), (30, 5), (8, 3)],
        vec![vec![1, 3], vec![2], vec![3], vec![]],
        vec![0],
    )
}

#[test]
fn a_long_edge_gets_a_waypoint_per_layer_clear_of_the_boxes() {
    let arr = arrange(&long_edge());
    assert_eq!(arr.layers, vec![Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!(arr.waypoints.len(), 2, "{:?}", arr.waypoints);
    let p = layout(&long_edge(), false);
    for w in &p.waypoints {
        for r in p.rects.iter().flatten() {
            assert!(!w.intersects(r), "waypoint {w:?} crosses box {r:?}");
        }
    }
    let chain = arr
        .chains
        .iter()
        .find(|(e, _)| *e == (0, 3))
        .map(|(_, c)| c.clone())
        .expect("the long edge has a chain");
    assert_eq!(chain.len(), 4);
    assert_eq!(chain.first(), Some(&Slot::Node(0)));
    assert_eq!(chain.last(), Some(&Slot::Node(3)));
}

#[test]
fn longest_path_layers_put_every_edge_downwards() {
    let arr = arrange(&long_edge());
    for ((from, to), _) in &arr.chains {
        assert!(arr.layers[*from] < arr.layers[*to], "{from}->{to}");
    }
}

/// The spacing constants are derived from the box margin and the orphan label's row (see the
/// module documentation), not chosen on their own.
#[test]
fn spacing_is_derived_from_the_box_margin() {
    assert_eq!(SIBLING_GAP, BOX_MARGIN + BOX_MARGIN);
    assert_eq!(ORPHAN_COL_GAP, SIBLING_GAP);
    assert_eq!(ORPHAN_LABEL_CLEARANCE, BOX_MARGIN);
    assert_eq!(ORPHAN_ROW_OFFSET, BOX_MARGIN + ORPHAN_LABEL_ROWS);
    // Two siblings side by side: each keeps its margin, so exactly `SIBLING_GAP` blank cells.
    let mut inp = LayoutInput {
        sizes: vec![(10, 3), (8, 3), (8, 3)],
        children: vec![vec![1, 2], vec![], vec![]],
        roots: vec![0],
        orphans: vec![],
        primary: Vec::new(),
    };
    let p = layout(&inp, false);
    let (a, b) = (p.rects[1].expect("placed"), p.rects[2].expect("placed"));
    assert_eq!(b.x - a.right(), 2 * BOX_MARGIN);
    inp.orphans = vec![];
    let _ = inp;
}
