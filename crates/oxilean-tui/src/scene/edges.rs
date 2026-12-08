//! Edge routing for the graph modes (our own design).
//!
//! Every [`Bus`](super::layout::Bus) of the arrangement (one source and its targets in the next layer) is drawn in
//! the gap between the two layers: a stub from the source's border to the bus's *track* row, a
//! horizontal line across the targets' columns, and a stub down to every target. A long edge
//! passes the layers in between through its waypoint columns, which no box uses.
//!
//! - **Tracks.** Buses of the same gap whose horizontal lines would touch get different tracks,
//!   so two buses never share a horizontal cell. When a source's stub is in the same column as
//!   a stub entering a target of another bus, the source's bus takes the higher track, so the
//!   two stubs never share a cell either. The gap is as tall as its tracks need (see the
//!   layout).
//! - **Glyphs.** Every cell records which of its four sides each bus connects. The glyph comes
//!   from the union, so a bus's branches merge into `┬ ┴ ├ ┤ ┼` and single bends are rounded
//!   (`╭ ╮ ╰ ╯`). Where a straight vertical line of one bus crosses a straight horizontal line
//!   of another, the cell is a crossing, drawn `│` (the horizontal line passes under it), never
//!   a junction: a junction always means the lines are connected.
//! - **Flip.** Edges are routed with the roots on top and mirrored with the layers.
//!
//! Edges use only the gap rows, the rows of a source's own column below it, and waypoint
//! columns, so they never cross a box.

use super::layout::{Arrangement, Placement, Rect, Slot};
use std::collections::{BTreeMap, BTreeSet};

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;
const VERTICAL: u8 = UP | DOWN;
const HORIZONTAL: u8 = LEFT | RIGHT;

/// The glyph for a cell whose connected sides are `bits`.
pub fn glyph(bits: u8) -> char {
    match bits {
        b if b == UP | DOWN => '│',
        b if b == LEFT | RIGHT => '─',
        b if b == DOWN | RIGHT => '╭',
        b if b == DOWN | LEFT => '╮',
        b if b == UP | RIGHT => '╰',
        b if b == UP | LEFT => '╯',
        b if b == UP | DOWN | RIGHT => '├',
        b if b == UP | DOWN | LEFT => '┤',
        b if b == DOWN | LEFT | RIGHT => '┬',
        b if b == UP | LEFT | RIGHT => '┴',
        b if b == UP | DOWN | LEFT | RIGHT => '┼',
        UP | DOWN => '│',
        LEFT | RIGHT => '─',
        _ => ' ',
    }
}

/// Where an edge meets a box border: the border glyph there is replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attach {
    /// Column.
    pub x: i32,
    /// Row (on the box border).
    pub y: i32,
    /// The glyph (`┬` on a bottom border, `┴` on a top border).
    pub glyph: char,
    /// The node whose border it is.
    pub node: usize,
    /// The bus it belongs to (an index into [`RoutePlan::buses`]).
    pub bus: usize,
}

/// The sides one bus connects in one cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Cell {
    /// `(bus, sides)` per bus passing the cell.
    parts: Vec<(usize, u8)>,
}

impl Cell {
    fn union(&self) -> u8 {
        self.parts.iter().fold(0, |a, (_, b)| a | b)
    }

    /// A straight vertical line of one bus over a straight horizontal line of another.
    fn is_crossing(&self) -> bool {
        let mut v = false;
        let mut h = false;
        for (_, b) in &self.parts {
            match *b {
                VERTICAL => v = true,
                HORIZONTAL => h = true,
                _ => return false,
            }
        }
        v && h && !crate::faults::active(crate::faults::TuiFault::CrossingsAsJunctions)
    }

    fn glyph(&self) -> char {
        if self.is_crossing() {
            '│'
        } else {
            glyph(self.union())
        }
    }
}

/// The routed edges of a scene: connected sides per cell, and the border attachments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EdgeGrid {
    cells: BTreeMap<(i32, i32), Cell>,
    /// The border attachments.
    pub attaches: Vec<Attach>,
}

impl EdgeGrid {
    fn add(&mut self, bus: usize, x: i32, y: i32, bits: u8) {
        let cell = self.cells.entry((x, y)).or_default();
        match cell.parts.iter_mut().find(|(b, _)| *b == bus) {
            Some((_, s)) => *s |= bits,
            None => cell.parts.push((bus, bits)),
        }
    }

    fn vertical(&mut self, bus: usize, x: i32, y0: i32, y1: i32) {
        let (a, b) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        for y in a..=b {
            let mut bits = 0;
            if y > a {
                bits |= UP;
            }
            if y < b {
                bits |= DOWN;
            }
            self.add(bus, x, y, bits);
        }
    }

    fn horizontal(&mut self, bus: usize, y: i32, x0: i32, x1: i32) {
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        for x in a..=b {
            let mut bits = 0;
            if x > a {
                bits |= LEFT;
            }
            if x < b {
                bits |= RIGHT;
            }
            self.add(bus, x, y, bits);
        }
    }

    /// Every cell with its glyph.
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32, char)> + '_ {
        self.cells
            .iter()
            .filter(|(_, c)| c.union() != 0)
            .map(|((x, y), c)| (*x, *y, c.glyph()))
    }

    /// The glyph at a cell, if any edge passes there.
    pub fn at(&self, x: i32, y: i32) -> Option<char> {
        self.cells
            .get(&(x, y))
            .filter(|c| c.union() != 0)
            .map(Cell::glyph)
    }

    /// The number of cells used.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether there are no edges.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Mirrors the grid vertically within rows `0..height` (with the layers).
    pub fn mirror(&mut self, height: i32) {
        let flip = |bits: u8| {
            let mut out = bits & HORIZONTAL;
            if bits & UP != 0 {
                out |= DOWN;
            }
            if bits & DOWN != 0 {
                out |= UP;
            }
            out
        };
        self.cells = std::mem::take(&mut self.cells)
            .into_iter()
            .map(|((x, y), mut c)| {
                for (_, b) in &mut c.parts {
                    *b = flip(*b);
                }
                ((x, height - 1 - y), c)
            })
            .collect();
        for a in &mut self.attaches {
            a.y = height - 1 - a.y;
            a.glyph = match a.glyph {
                '┬' => '┴',
                '┴' => '┬',
                g => g,
            };
        }
    }

    /// The attachments reached from the attachment `start` by following the drawn lines
    /// (straight through crossings), `start` excluded: what a reader of the screen sees as
    /// connected to it. Used by the gates.
    pub fn reached_from(&self, start: &Attach) -> BTreeSet<(i32, i32)> {
        let attach_at: BTreeMap<(i32, i32), &Attach> =
            self.attaches.iter().map(|a| ((a.x, a.y), a)).collect();
        // The first cell outside the border.
        let first = [(start.x, start.y + 1, UP), (start.x, start.y - 1, DOWN)];
        let mut seen: BTreeSet<(i32, i32, u8)> = BTreeSet::new();
        let mut todo: Vec<(i32, i32, u8)> = Vec::new();
        for (x, y, from) in first {
            if self
                .cells
                .get(&(x, y))
                .is_some_and(|c| c.union() & from != 0)
            {
                todo.push((x, y, from));
            }
        }
        let mut out = BTreeSet::new();
        while let Some((x, y, from)) = todo.pop() {
            if !seen.insert((x, y, from)) {
                continue;
            }
            let Some(cell) = self.cells.get(&(x, y)) else {
                continue;
            };
            let bits = cell.union();
            let exits = if cell.is_crossing() {
                // Straight on.
                if from & VERTICAL != 0 {
                    VERTICAL & !from
                } else {
                    HORIZONTAL & !from
                }
            } else {
                bits & !from
            };
            for (side, dx, dy, back) in [
                (UP, 0, -1, DOWN),
                (DOWN, 0, 1, UP),
                (LEFT, -1, 0, RIGHT),
                (RIGHT, 1, 0, LEFT),
            ] {
                if exits & side == 0 {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if let Some(a) = attach_at.get(&(nx, ny)) {
                    if (a.x, a.y) != (start.x, start.y) {
                        out.insert((a.x, a.y));
                    }
                    continue;
                }
                if self
                    .cells
                    .get(&(nx, ny))
                    .is_some_and(|c| c.union() & back != 0)
                {
                    todo.push((nx, ny, back));
                }
            }
        }
        out
    }
}

/// Where the edges meet a box: the column on its top border and the column on its bottom
/// border (scene coordinates). Without ports, edges meet the boxes at their centre column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ports {
    /// The column on the top border (the border with the title).
    pub top: i32,
    /// The column on the bottom border (the border with the time).
    pub bottom: i32,
}

/// The columns of a box's borders that edges may use, facing the gap: the column the lines
/// leave from, the preferred column a line enters at, and the range entering lines may be
/// spread over when several buses enter the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortRoom {
    /// Where the lines leave.
    pub exit: i32,
    /// Where one entering line enters.
    pub entry: i32,
    /// The leftmost column an entering line may use.
    pub entry_min: i32,
    /// The rightmost column an entering line may use.
    pub entry_max: i32,
}

impl PortRoom {
    /// A slot one column wide.
    pub fn column(x: i32) -> Self {
        Self {
            exit: x,
            entry: x,
            entry_min: x,
            entry_max: x,
        }
    }

    /// `k` entry columns: two cells apart (one when the room is too narrow), as near to the
    /// preferred column as the room allows; when even adjacent columns do not fit, the last
    /// ones share the rightmost column.
    pub fn spread(&self, k: usize) -> Vec<i32> {
        let k_i = i32::try_from(k).unwrap_or(i32::MAX);
        let room = self.entry_max - self.entry_min;
        let step = if crate::faults::active(crate::faults::TuiFault::SharedEntryColumn) {
            0
        } else if (k_i - 1) * 2 <= room {
            2
        } else {
            1
        };
        let width = (k_i - 1) * step;
        let start = (self.entry - width / 2)
            .min(self.entry_max - width)
            .max(self.entry_min);
        (0..k_i)
            .map(|i| (start + i * step).min(self.entry_max))
            .collect()
    }
}

/// One bus with its columns and its track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusPlan {
    /// The layer above the gap.
    pub gap: usize,
    /// Where the lines leave.
    pub source: Slot,
    /// The column the lines leave from.
    pub exit: i32,
    /// The targets and the columns the lines enter them.
    pub targets: Vec<(Slot, i32)>,
    /// The track (1 = the row nearest to the source's layer).
    pub track: usize,
}

impl BusPlan {
    fn span(&self) -> (i32, i32) {
        let lo = self
            .targets
            .iter()
            .map(|t| t.1)
            .min()
            .unwrap_or(self.exit)
            .min(self.exit);
        let hi = self
            .targets
            .iter()
            .map(|t| t.1)
            .max()
            .unwrap_or(self.exit)
            .max(self.exit);
        (lo, hi)
    }
}

/// The buses with their tracks, and the track count of every gap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutePlan {
    /// The buses.
    pub buses: Vec<BusPlan>,
    /// Per gap, the number of tracks (at least one).
    pub tracks: Vec<usize>,
}

/// Plans the tracks of every bus of `arr` (see the module documentation). `ports` gives the
/// columns of a box (`None`: the centre column); a waypoint is its own column. The columns are
/// the ones of the borders that face the gap: bottom for the source, top for the target, or
/// the other way round when the caller plans a flipped scene (see `scene::place`).
pub fn plan(arr: &Arrangement, ports: &dyn Fn(Slot) -> Option<PortRoom>) -> RoutePlan {
    let room = |slot: Slot| -> PortRoom {
        match slot {
            Slot::Waypoint(w) => PortRoom::column(arr.waypoint_xs.get(w).copied().unwrap_or(0)),
            // Without given ports: the centre column, entering lines spread over the border
            // between the corners.
            Slot::Node(v) => ports(slot).unwrap_or_else(|| {
                let x = arr.xs.get(v).copied().flatten().unwrap_or(0);
                let w = arr.sizes.get(v).map_or(1, |s| s.0);
                let c = x + w / 2;
                PortRoom {
                    exit: c,
                    entry: c,
                    entry_min: (x + 1).min(c),
                    entry_max: (x + w - 2).max(c),
                }
            }),
        }
    };
    let mut buses: Vec<BusPlan> = arr
        .buses
        .iter()
        .map(|b| BusPlan {
            gap: b.gap,
            source: b.source,
            exit: room(b.source).exit,
            targets: b.targets.iter().map(|t| (*t, room(*t).entry)).collect(),
            track: 1,
        })
        .collect();
    // A target entered by several buses: every bus gets a column of its own (in the order of
    // the sources' columns), so lines of different buses never merge into one.
    let mut incoming: BTreeMap<Slot, Vec<(i32, usize, usize)>> = BTreeMap::new();
    for (b, bus) in buses.iter().enumerate() {
        for (k, (t, _)) in bus.targets.iter().enumerate() {
            incoming.entry(*t).or_default().push((bus.exit, b, k));
        }
    }
    for (slot, mut ins) in incoming {
        if ins.len() < 2 {
            continue;
        }
        ins.sort();
        let cols = room(slot).spread(ins.len());
        for ((_, b, k), x) in ins.iter().zip(cols) {
            buses[*b].targets[*k].1 = x;
        }
    }
    let gaps = arr.layer_count.saturating_sub(1);
    let mut tracks = vec![1; gaps];
    for (g, gap_tracks) in tracks.iter_mut().enumerate() {
        let ids: Vec<usize> = (0..buses.len()).filter(|i| buses[*i].gap == g).collect();
        // `a` must be above `b` when `a` leaves in a column where a line enters a target of
        // `b` that is not a target of `a`.
        let above = |a: &BusPlan, b: &BusPlan| {
            b.targets
                .iter()
                .any(|(t, x)| *x == a.exit && !a.targets.iter().any(|(u, _)| u == t))
        };
        let mut assigned: Vec<Option<usize>> = vec![None; ids.len()];
        let mut remaining: Vec<usize> = (0..ids.len()).collect();
        while !remaining.is_empty() {
            // The first bus (in column order) none of whose required predecessors is waiting;
            // on a cycle, the first one.
            let pick = remaining
                .iter()
                .position(|&i| {
                    !remaining
                        .iter()
                        .any(|&j| j != i && above(&buses[ids[j]], &buses[ids[i]]))
                })
                .unwrap_or(0);
            let i = remaining.remove(pick);
            let me = &buses[ids[i]];
            let floor = (0..ids.len())
                .filter_map(|j| {
                    assigned[j]
                        .filter(|_| above(&buses[ids[j]], me))
                        .map(|t| t + 1)
                })
                .max()
                .unwrap_or(1);
            let (lo, hi) = me.span();
            let mut t = floor;
            loop {
                let clash = (0..ids.len()).any(|j| {
                    assigned[j] == Some(t) && {
                        let (l2, h2) = buses[ids[j]].span();
                        !(hi + 1 < l2 || h2 + 1 < lo)
                    }
                });
                if !clash {
                    break;
                }
                t += 1;
            }
            assigned[i] = Some(t);
        }
        for (k, id) in ids.iter().enumerate() {
            let t = assigned[k].unwrap_or(1);
            buses[*id].track = t;
            *gap_tracks = (*gap_tracks).max(t);
        }
    }
    RoutePlan { buses, tracks }
}

/// Routes the planned buses on an unflipped placement (see the module documentation).
pub fn route(placement: &Placement, plan: &RoutePlan) -> EdgeGrid {
    let mut grid = EdgeGrid::default();
    for (id, bus) in plan.buses.iter().enumerate() {
        let Some(src) = placement.slot_rect(bus.source) else {
            continue;
        };
        let Some(&(gap_top, _)) = placement.gaps.get(bus.gap) else {
            continue;
        };
        let targets: Vec<(Slot, Rect, i32)> = bus
            .targets
            .iter()
            .filter_map(|(t, x)| placement.slot_rect(*t).map(|r| (*t, r, *x)))
            .collect();
        if targets.is_empty() {
            continue;
        }
        let entry_row = targets
            .iter()
            .map(|(_, r, _)| r.y - 1)
            .min()
            .unwrap_or(gap_top);
        let row = if crate::faults::active(crate::faults::TuiFault::BusBesideParent) {
            (src.bottom() + entry_row) / 2
        } else {
            gap_top + i32::try_from(bus.track).unwrap_or(1)
        };
        // A waypoint is a vertical line through its layer.
        if let Slot::Waypoint(_) = bus.source {
            grid.vertical(id, bus.exit, src.y - 1, src.bottom());
        }
        grid.vertical(id, bus.exit, src.bottom(), row);
        let lo = targets
            .iter()
            .map(|t| t.2)
            .min()
            .unwrap_or(bus.exit)
            .min(bus.exit);
        let hi = targets
            .iter()
            .map(|t| t.2)
            .max()
            .unwrap_or(bus.exit)
            .max(bus.exit);
        if lo < hi {
            grid.horizontal(id, row, lo, hi);
        }
        for (_, r, x) in &targets {
            grid.vertical(id, *x, row, r.y - 1);
        }
        // The stubs reach the borders: connect them outward and mark the box borders.
        grid.add(id, bus.exit, src.bottom(), UP);
        if let Slot::Node(n) = bus.source {
            grid.attaches.push(Attach {
                x: bus.exit,
                y: src.bottom() - 1,
                glyph: '┬',
                node: n,
                bus: id,
            });
        }
        for (slot, r, x) in &targets {
            grid.add(id, *x, r.y - 1, DOWN);
            if let Slot::Node(n) = slot {
                grid.attaches.push(Attach {
                    x: *x,
                    y: r.y,
                    glyph: '┴',
                    node: *n,
                    bus: id,
                });
            }
        }
    }
    grid
}

#[cfg(test)]
mod tests;
