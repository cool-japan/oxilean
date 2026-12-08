//! Spatial navigation over the rows of the graph modes.
//!
//! Every selectable row of every box (hypotheses, goals, errors) is a [`Region`] in scene
//! coordinates, built from the same row offsets the boxes are drawn with. A move in a direction
//! picks, among the regions strictly ahead, the one with the smallest cost
//! `gap + 2 · offset`, where `gap` is the distance along the direction and `offset` the
//! distance across it (0 when the two overlap across the direction). Every region of the half
//! plane ahead is a candidate, so a row is never unreachable just because nothing lines up
//! with it.

use super::content::RowKind;
use super::layout::Rect;

/// A direction of movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// `h` / ←.
    Left,
    /// `l` / →.
    Right,
    /// `k` / ↑.
    Up,
    /// `j` / ↓.
    Down,
}

/// A selectable row of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Region {
    /// The node of the box.
    pub node: usize,
    /// The row.
    pub row: RowKind,
    /// Where it is (scene coordinates).
    pub rect: Rect,
}

/// A selected row: a node and a row of its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowRef {
    /// The node.
    pub node: usize,
    /// The row.
    pub row: RowKind,
}

fn overlap(a0: i32, a1: i32, b0: i32, b1: i32) -> i32 {
    // Distance between the intervals [a0, a1) and [b0, b1); 0 when they overlap.
    if a1 <= b0 {
        b0 - a1 + 1
    } else if b1 <= a0 {
        a0 - b1 + 1
    } else {
        0
    }
}

/// The region nearest to `from` in direction `dir`, if any.
pub fn nearest(regions: &[Region], from: &Region, dir: Direction) -> Option<Region> {
    let f = from.rect;
    let mut best: Option<(i32, i32, Region)> = None;
    for r in regions {
        if r.node == from.node && r.row == from.row {
            continue;
        }
        let c = r.rect;
        let (ahead, gap, across) = match dir {
            Direction::Down => (
                c.y >= f.bottom(),
                c.y - f.bottom(),
                overlap(f.x, f.right(), c.x, c.right()),
            ),
            Direction::Up => (
                c.bottom() <= f.y,
                f.y - c.bottom(),
                overlap(f.x, f.right(), c.x, c.right()),
            ),
            Direction::Right => (
                c.x >= f.right(),
                c.x - f.right(),
                overlap(f.y, f.bottom(), c.y, c.bottom()),
            ),
            Direction::Left => (
                c.right() <= f.x,
                f.x - c.right(),
                overlap(f.y, f.bottom(), c.y, c.bottom()),
            ),
        };
        if !ahead {
            continue;
        }
        let cost = gap + 2 * across;
        // Ties go to the region nearer along the direction, then to the earlier region.
        let better = match &best {
            None => true,
            Some((b_cost, b_gap, _)) => cost < *b_cost || (cost == *b_cost && gap < *b_gap),
        };
        if better {
            best = Some((cost, gap, *r));
        }
    }
    best.map(|(_, _, r)| r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(node: usize, i: usize, x: i32, y: i32, w: i32) -> Region {
        Region {
            node,
            row: RowKind::Goal(i),
            rect: Rect::new(x, y, w, 1),
        }
    }

    #[test]
    fn down_prefers_the_row_below_in_the_same_column() {
        let a = region(0, 0, 0, 0, 10);
        let b = region(0, 1, 0, 1, 10);
        let c = region(1, 0, 20, 1, 10);
        let got = nearest(&[a, b, c], &a, Direction::Down).expect("a row below");
        assert_eq!(got, b);
    }

    #[test]
    fn sideways_moves_to_the_neighbour_box() {
        let a = region(0, 0, 0, 5, 10);
        let b = region(1, 0, 14, 4, 10);
        let c = region(2, 0, 30, 5, 10);
        assert_eq!(nearest(&[a, b, c], &a, Direction::Right), Some(b));
        assert_eq!(nearest(&[a, b, c], &b, Direction::Left), Some(a));
        assert_eq!(nearest(&[a, b, c], &a, Direction::Left), None);
    }

    #[test]
    fn falls_back_to_the_nearest_region_of_the_half_plane() {
        let a = region(0, 0, 0, 0, 4);
        let far_below_right = region(1, 0, 20, 10, 4);
        assert_eq!(
            nearest(&[a, far_below_right], &a, Direction::Down),
            Some(far_below_right)
        );
        assert_eq!(nearest(&[a, far_below_right], &a, Direction::Up), None);
    }
}
