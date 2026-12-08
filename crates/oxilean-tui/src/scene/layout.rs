//! The layered layout of the graph modes (our own design).
//!
//! Input: box sizes, a directed acyclic graph (a node may have several parents: the proof DAG
//! of the tableau is a forest, the data-flow DAG of mode 4 is not), the roots in order, the
//! orphans, and for a node with several parents the one it is preferably placed under. Output:
//! a position per box, a waypoint column per layer crossed by a long edge, and the buses the
//! edge router draws.
//!
//! - **Layers by longest path.** A node's layer is the length of the longest path to it from a
//!   node without parents, so every edge goes down at least one layer; on a forest this is the
//!   depth below the root. Edges that would close a cycle (none in well-formed input) are
//!   dropped first, so the layout always terminates.
//! - **One place per node.** Every node is placed exactly once, under its *primary parent*: the
//!   preferred parent when it is in the layer just above, else the first such parent listed.
//!   The other edges into it are drawn, never a second box.
//! - **Waypoints for long edges.** An edge that crosses layers gets one waypoint per layer in
//!   between: a slot one cell wide, packed like a box, so the edge passes the layers in a
//!   column no box uses.
//! - **Parent-centred placement with overlap resolution.** Subtrees of the primary-parent forest
//!   (waypoints included) are laid out bottom-up. A node's children are placed left to right;
//!   each child subtree is pushed right until, on every layer they share, its left contour is
//!   at least [`SIBLING_GAP`] cells right of the right contour of the subtrees before it. The
//!   parent is centred over its first and last child. Roots are placed side by side the same
//!   way. So no two boxes (or a box and a waypoint) overlap, whatever their widths.
//! - **Layers and gaps.** Every layer is as tall as its tallest box. The gap below a layer
//!   holds a row for the stubs leaving the boxes, one row per *track* the router needs for the
//!   buses of that gap (at least one), and a row for the stubs entering the next layer: with
//!   one track the gap is [`LAYER_GAP`] rows.
//! - **Orphans apart.** Nodes that are neither reached from a root nor placed otherwise form a
//!   row [`ORPHAN_ROW_OFFSET`] rows below the layers (a blank row, then the row of the group's
//!   label, which the canvas draws one row above the orphans), [`ORPHAN_COL_GAP`] cells apart,
//!   starting at the layers' left edge; they are never beside a layered box.
//!
//! The spacing constants are derived from two quantities of this crate's own drawing (and the
//! tests hold the derivations): [`BOX_MARGIN`], the blank cell kept on each side of a box's
//! border so that it never touches another glyph, and [`ORPHAN_LABEL_ROWS`], the one row of the
//! orphan group's label.
//! - **Flip.** The layout is computed with the roots on top; flipping mirrors the layers
//!   vertically (the roots at the bottom), boxes aligned on their layer's edge nearest to the
//!   root, edges mirrored with them. The rows inside a box keep their order.
//!
//! Box sizes are display widths: the caller measures them with `unicode-width` and caps them.

use crate::faults::{self, TuiFault};

/// Rows between two layers when their gap needs one track: the row of the stubs leaving the
/// boxes above, the track, the row of the stubs entering the boxes below.
pub const LAYER_GAP: i32 = 3;
/// The blank cells kept on each side of a box's border (and of a waypoint's edge column), so a
/// border never touches another border or an edge.
pub const BOX_MARGIN: i32 = 1;
/// Cells between two sibling subtrees: the margin of the box on the left plus the margin of the
/// box on the right.
pub const SIBLING_GAP: i32 = 2 * BOX_MARGIN;
/// Rows of the orphan group's label ("unattached steps"), drawn right above the orphan row.
pub const ORPHAN_LABEL_ROWS: i32 = 1;
/// Blank rows between the bottom of the layers and the orphan group's label: one box margin.
pub const ORPHAN_LABEL_CLEARANCE: i32 = BOX_MARGIN;
/// Rows from the bottom of the layers to the orphan row: the clearance, then the label.
pub const ORPHAN_ROW_OFFSET: i32 = ORPHAN_LABEL_CLEARANCE + ORPHAN_LABEL_ROWS;
/// Cells between two orphans: they are siblings without a parent, spaced as siblings are.
pub const ORPHAN_COL_GAP: i32 = SIBLING_GAP;

/// A rectangle in scene coordinates (cells; `x` grows right, `y` grows down).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// Left column.
    pub x: i32,
    /// Top row.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    /// A rectangle.
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// One column right of the last.
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    /// One row below the last.
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    /// The column of the centre.
    pub fn center_x(&self) -> i32 {
        self.x + self.w / 2
    }
    /// The row of the centre.
    pub fn center_y(&self) -> i32 {
        self.y + self.h / 2
    }
    /// Whether the two rectangles share a cell.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
    /// Whether the cell `(x, y)` is inside.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// What the layout needs to know about the graph.
#[derive(Clone, Debug, Default)]
pub struct LayoutInput {
    /// `(width, height)` of every box.
    pub sizes: Vec<(i32, i32)>,
    /// The children of every node, in order. A node may be listed under several parents (a
    /// DAG); it is still placed once.
    pub children: Vec<Vec<usize>>,
    /// The roots, in order.
    pub roots: Vec<usize>,
    /// The orphans, in order.
    pub orphans: Vec<usize>,
    /// Per node, the parent it is preferably placed under (for example its structural parent);
    /// used when that parent is in the layer just above. Missing or empty: the first parent
    /// listed there.
    pub primary: Vec<Option<usize>>,
}

/// A slot of the arrangement: a box, or a waypoint of a long edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    /// The box of a node.
    Node(usize),
    /// Waypoint `i` (an index into [`Arrangement::waypoints`]).
    Waypoint(usize),
}

/// A waypoint: where a long edge crosses a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waypoint {
    /// The edge `(from, to)` it belongs to.
    pub edge: (usize, usize),
    /// The layer it crosses.
    pub layer: usize,
}

/// The lines in the gap below layer `gap`: from `source` to `targets`, all in the next layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bus {
    /// The layer above the gap.
    pub gap: usize,
    /// Where the lines leave.
    pub source: Slot,
    /// Where they arrive, in order.
    pub targets: Vec<Slot>,
}

/// The layout before the rows are known: layers, columns, waypoints and buses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    /// `(width, height)` of every node.
    pub sizes: Vec<(i32, i32)>,
    /// The layer of every node in the layers (orphans and unreached nodes: `None`).
    pub layers: Vec<Option<usize>>,
    /// The left column of every node in the layers.
    pub xs: Vec<Option<i32>>,
    /// The waypoints.
    pub waypoints: Vec<Waypoint>,
    /// The column of every waypoint.
    pub waypoint_xs: Vec<i32>,
    /// The buses, gap by gap.
    pub buses: Vec<Bus>,
    /// Every drawn edge `(from, to)` and the slots it passes, from `from` to `to`.
    pub chains: Vec<((usize, usize), Vec<Slot>)>,
    /// Every node placed by the packing, once per placement (the gates check that a node with
    /// several parents is placed once).
    pub placed: Vec<usize>,
    /// The orphans to place in the orphan row, in order.
    pub orphans: Vec<usize>,
    /// The number of layers.
    pub layer_count: usize,
}

/// Where every box goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    /// The rectangle of every node (`None` for a node that is not placed).
    pub rects: Vec<Option<Rect>>,
    /// The layer of every placed node (orphans: `None`).
    pub layers: Vec<Option<usize>>,
    /// The rectangle of every waypoint: one column, the height of its layer.
    pub waypoints: Vec<Rect>,
    /// The first row (unflipped) and the track count of every gap.
    pub gaps: Vec<(i32, usize)>,
    /// The bounds of everything placed.
    pub bounds: Rect,
    /// The rows taken by the layers (from row 0).
    pub layers_height: i32,
    /// Whether the layers are mirrored.
    pub flipped: bool,
    /// Every node placed by the packing (see [`Arrangement::placed`]).
    pub placed: Vec<usize>,
}

impl Placement {
    /// The rectangle of a slot.
    pub fn slot_rect(&self, slot: Slot) -> Option<Rect> {
        match slot {
            Slot::Node(n) => self.rects.get(n).copied().flatten(),
            Slot::Waypoint(w) => self.waypoints.get(w).copied(),
        }
    }

    /// Mirrors the layers vertically (orphans stay below): see the module documentation.
    pub fn mirror(&mut self) {
        let h = self.layers_height;
        for (i, r) in self.rects.iter_mut().enumerate() {
            if self.layers.get(i).copied().flatten().is_some() {
                if let Some(r) = r {
                    r.y = h - r.y - r.h;
                }
            }
        }
        for r in &mut self.waypoints {
            r.y = h - r.y - r.h;
        }
        self.flipped = !self.flipped;
        self.bounds = bounds_of(&self.all_rects());
    }

    fn all_rects(&self) -> Vec<Option<Rect>> {
        self.rects
            .iter()
            .copied()
            .chain(self.waypoints.iter().map(|r| Some(*r)))
            .collect()
    }
}

/// A laid-out subtree: x offsets relative to the subtree's own origin, and its contours.
struct Shape {
    /// `(slot index, x)` for every slot of the subtree.
    xs: Vec<(usize, i32)>,
    /// Per depth below the subtree root: (leftmost x, rightmost x + 1).
    contour: Vec<(i32, i32)>,
}

impl Shape {
    fn shift(&mut self, dx: i32) {
        for (_, x) in &mut self.xs {
            *x += dx;
        }
        for (l, r) in &mut self.contour {
            *l += dx;
            *r += dx;
        }
    }
}

/// The offset that puts `next` clear of the subtrees in `acc` (their merged right contour).
fn clearance(acc: &[(i32, i32)], next: &[(i32, i32)]) -> i32 {
    if faults::active(TuiFault::NoOverlapResolution) {
        return 0;
    }
    let mut dx = i32::MIN;
    for (a, n) in acc.iter().zip(next.iter()) {
        dx = dx.max(a.1 + SIBLING_GAP - n.0);
    }
    if dx == i32::MIN {
        0
    } else {
        dx
    }
}

fn merge_contours(acc: &mut Vec<(i32, i32)>, next: &[(i32, i32)]) {
    for (d, n) in next.iter().enumerate() {
        match acc.get_mut(d) {
            Some(a) => {
                a.0 = a.0.min(n.0);
                a.1 = a.1.max(n.1);
            }
            None => acc.push(*n),
        }
    }
}

/// Places `shapes` left to right, each clear of the ones before; returns them merged.
fn pack(mut shapes: Vec<Shape>) -> (Vec<Shape>, Vec<(i32, i32)>) {
    let mut acc: Vec<(i32, i32)> = Vec::new();
    for (i, shape) in shapes.iter_mut().enumerate() {
        if i > 0 {
            let dx = clearance(&acc, &shape.contour);
            // Never pull a subtree left of its natural place: only push right.
            if dx > 0 || faults::active(TuiFault::NoOverlapResolution) {
                shape.shift(dx);
            }
        }
        merge_contours(&mut acc, &shape.contour);
    }
    (shapes, acc)
}

/// The forest the packing works on: slot widths and the children of every slot.
struct Forest {
    widths: Vec<i32>,
    kids: Vec<Vec<usize>>,
}

fn layout_subtree(slot: usize, forest: &Forest, visiting: &mut Vec<bool>) -> Shape {
    let width = forest.widths.get(slot).copied().unwrap_or(1);
    visiting[slot] = true;
    let duplicate = faults::active(TuiFault::MultiParentPlacedTwice);
    let kids: Vec<usize> = forest
        .kids
        .get(slot)
        .map(|c| {
            c.iter()
                .copied()
                .filter(|k| duplicate || !visiting[*k])
                .collect()
        })
        .unwrap_or_default();
    // Mark the children before descending so that a malformed graph cannot recurse forever.
    for k in &kids {
        visiting[*k] = true;
    }
    if kids.is_empty() {
        return Shape {
            xs: vec![(slot, 0)],
            contour: vec![(0, width)],
        };
    }
    let shapes: Vec<Shape> = kids
        .iter()
        .map(|k| {
            visiting[*k] = false;
            layout_subtree(*k, forest, visiting)
        })
        .collect();
    let (shapes, acc) = pack(shapes);
    let center = |s: &Shape| {
        let root_x = s.xs[0].1;
        let w = forest.widths.get(s.xs[0].0).copied().unwrap_or(1);
        root_x * 2 + w
    };
    // Twice the centre, to stay in integers.
    let first = shapes.first().map_or(0, center);
    let last = shapes.last().map_or(0, center);
    let mid2 = (first + last) / 2;
    let x = (mid2 - width).div_euclid(2);
    let mut xs = vec![(slot, x)];
    for s in shapes {
        xs.extend(s.xs);
    }
    let mut contour = vec![(x, x + width)];
    contour.extend(acc);
    let mut shape = Shape { xs, contour };
    let min_left = shape.contour.iter().map(|c| c.0).min().unwrap_or(0);
    shape.shift(-min_left);
    shape
}

/// The edges of `input` without duplicates, self loops, out-of-range ends and the edges that
/// would close a cycle (found by a depth-first search from the roots, then from every node).
fn acyclic_children(input: &LayoutInput) -> Vec<Vec<usize>> {
    let n = input.sizes.len();
    let mut kids: Vec<Vec<usize>> = (0..n)
        .map(|p| {
            let mut seen = Vec::new();
            for &c in input.children.get(p).map_or(&[][..], |c| c.as_slice()) {
                if c < n && c != p && !seen.contains(&c) {
                    seen.push(c);
                }
            }
            seen
        })
        .collect();
    // 0 = unvisited, 1 = on the stack, 2 = done.
    let mut state = vec![0u8; n];
    let starts: Vec<usize> = input
        .roots
        .iter()
        .copied()
        .filter(|r| *r < n)
        .chain(0..n)
        .collect();
    for start in starts {
        if state[start] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        state[start] = 1;
        while let Some((node, i)) = stack.last().copied() {
            match kids[node].get(i).copied() {
                Some(k) => {
                    if let Some(top) = stack.last_mut() {
                        top.1 += 1;
                    }
                    match state[k] {
                        0 => {
                            state[k] = 1;
                            stack.push((k, 0));
                        }
                        1 => {
                            // A back edge: drop it.
                            kids[node].retain(|c| *c != k);
                            if let Some(top) = stack.last_mut() {
                                top.1 -= 1;
                            }
                        }
                        _ => {}
                    }
                }
                None => {
                    state[node] = 2;
                    stack.pop();
                }
            }
        }
    }
    kids
}

/// The nodes reached from the roots.
fn reached(n: usize, roots: &[usize], kids: &[Vec<usize>]) -> Vec<bool> {
    let mut seen = vec![false; n];
    let mut stack: Vec<usize> = roots.iter().copied().filter(|r| *r < n).collect();
    while let Some(v) = stack.pop() {
        if seen[v] {
            continue;
        }
        seen[v] = true;
        stack.extend(kids[v].iter().copied());
    }
    seen
}

/// Longest-path layers of the reached nodes (Kahn's order over the reached subgraph).
fn longest_path_layers(kids: &[Vec<usize>], reached: &[bool]) -> Vec<Option<usize>> {
    let n = kids.len();
    let mut indegree = vec![0usize; n];
    for (p, ks) in kids.iter().enumerate() {
        if reached[p] {
            for &k in ks {
                indegree[k] += 1;
            }
        }
    }
    let mut layer: Vec<Option<usize>> = vec![None; n];
    let mut queue: std::collections::VecDeque<usize> = (0..n)
        .filter(|v| reached[*v] && indegree[*v] == 0)
        .collect();
    for &v in &queue {
        layer[v] = Some(0);
    }
    while let Some(v) = queue.pop_front() {
        let lv = layer[v].unwrap_or(0);
        for &k in &kids[v] {
            let next = layer[k].map_or(lv + 1, |l| l.max(lv + 1));
            layer[k] = Some(next);
            indegree[k] -= 1;
            if indegree[k] == 0 {
                queue.push_back(k);
            }
        }
    }
    layer
}

/// Arranges `input`: layers, columns, waypoints and buses (see the module documentation).
pub fn arrange(input: &LayoutInput) -> Arrangement {
    let n = input.sizes.len();
    let kids = acyclic_children(input);
    let roots: Vec<usize> = input.roots.iter().copied().filter(|r| *r < n).collect();
    let reach = reached(n, &roots, &kids);
    let layers = longest_path_layers(&kids, &reach);
    // Parents in listing order (node by node, children in order).
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (p, ks) in kids.iter().enumerate() {
        if reach[p] {
            for &k in ks {
                parents[k].push(p);
            }
        }
    }
    let primary: Vec<Option<usize>> = (0..n)
        .map(|v| {
            let lv = layers[v]?;
            let above: Vec<usize> = parents[v]
                .iter()
                .copied()
                .filter(|p| layers[*p].is_some_and(|lp| lp + 1 == lv))
                .collect();
            let hint = input.primary.get(v).copied().flatten();
            hint.filter(|h| above.contains(h))
                .or_else(|| above.first().copied())
        })
        .collect();
    // The forest: real nodes first, then waypoints.
    let mut widths: Vec<i32> = input.sizes.iter().map(|s| s.0).collect();
    let mut forest_kids: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waypoints: Vec<Waypoint> = Vec::new();
    let mut chains: Vec<((usize, usize), Vec<Slot>)> = Vec::new();
    let mut buses: Vec<Bus> = Vec::new();
    let duplicate = faults::active(TuiFault::MultiParentPlacedTwice);
    for p in 0..n {
        let Some(lp) = layers[p] else {
            continue;
        };
        let mut direct: Vec<Slot> = Vec::new();
        for &c in &kids[p] {
            let Some(lc) = layers[c] else {
                continue;
            };
            if lc == lp + 1 {
                if primary[c] == Some(p) || duplicate {
                    forest_kids[p].push(c);
                }
                direct.push(Slot::Node(c));
                chains.push(((p, c), vec![Slot::Node(p), Slot::Node(c)]));
            } else {
                // A long edge: one waypoint per layer in between, chained under `p`.
                let mut chain = vec![Slot::Node(p)];
                let mut above = p;
                for layer in lp + 1..lc {
                    let w = waypoints.len();
                    waypoints.push(Waypoint {
                        edge: (p, c),
                        layer,
                    });
                    widths.push(1);
                    forest_kids.push(Vec::new());
                    let slot = n + w;
                    forest_kids[above].push(slot);
                    if above == p {
                        direct.push(Slot::Waypoint(w));
                    } else {
                        buses.push(Bus {
                            gap: layer - 1,
                            source: Slot::Waypoint(above - n),
                            targets: vec![Slot::Waypoint(w)],
                        });
                    }
                    chain.push(Slot::Waypoint(w));
                    above = slot;
                }
                buses.push(Bus {
                    gap: lc - 1,
                    source: Slot::Waypoint(above - n),
                    targets: vec![Slot::Node(c)],
                });
                chain.push(Slot::Node(c));
                chains.push(((p, c), chain));
            }
        }
        if !direct.is_empty() {
            buses.push(Bus {
                gap: lp,
                source: Slot::Node(p),
                targets: direct,
            });
        }
    }
    // The forest roots: the given roots in layer 0, then the other nodes of layer 0.
    let mut tree_roots: Vec<usize> = roots
        .iter()
        .copied()
        .filter(|r| layers[*r] == Some(0))
        .collect();
    for (v, layer) in layers.iter().enumerate() {
        if *layer == Some(0) && !tree_roots.contains(&v) {
            tree_roots.push(v);
        }
    }
    let forest = Forest {
        widths,
        kids: forest_kids,
    };
    let mut visiting = vec![false; forest.widths.len()];
    let shapes: Vec<Shape> = tree_roots
        .iter()
        .map(|r| layout_subtree(*r, &forest, &mut visiting))
        .collect();
    let (shapes, _) = pack(shapes);
    let mut xs: Vec<Option<i32>> = vec![None; n];
    let mut waypoint_xs = vec![0; waypoints.len()];
    let mut placed = Vec::new();
    for s in &shapes {
        for (slot, x) in &s.xs {
            if *slot < n {
                xs[*slot] = Some(*x);
                placed.push(*slot);
            } else if let Some(w) = waypoint_xs.get_mut(*slot - n) {
                *w = *x;
            }
        }
    }
    if crate::faults::active(crate::faults::TuiFault::LongEdgeStraightIntoTarget) {
        // The planted fault: a long edge runs down in its target's column, whatever lies in
        // the layers between.
        for (w, wp) in waypoints.iter().enumerate() {
            let (_, to) = wp.edge;
            if let (Some(x), Some(size)) = (xs.get(to).copied().flatten(), input.sizes.get(to)) {
                waypoint_xs[w] = x + size.0 / 2;
            }
        }
    }
    let layer_count = layers.iter().flatten().max().map_or(0, |m| m + 1);
    let orphans = input
        .orphans
        .iter()
        .copied()
        .filter(|o| *o < n && xs[*o].is_none())
        .collect();
    // Within a gap, buses in the order of their source column.
    let slot_x = |s: Slot| match s {
        Slot::Node(v) => xs[v].unwrap_or(0),
        Slot::Waypoint(w) => waypoint_xs[w],
    };
    buses.sort_by_key(|b| (b.gap, slot_x(b.source)));
    Arrangement {
        sizes: input.sizes.clone(),
        layers,
        xs,
        waypoints,
        waypoint_xs,
        buses,
        chains,
        placed,
        orphans,
        layer_count,
    }
}

/// The rows of an arrangement whose gap `g` needs `tracks[g]` tracks (missing: one): boxes,
/// waypoints and orphans placed, unflipped (see [`Placement::mirror`]).
pub fn finish(arr: &Arrangement, tracks: &[usize]) -> Placement {
    let n = arr.sizes.len();
    let mut layer_h = vec![0; arr.layer_count];
    for (v, l) in arr.layers.iter().enumerate() {
        if let (Some(l), Some(_)) = (l, arr.xs[v]) {
            layer_h[*l] = layer_h[*l].max(arr.sizes[v].1);
        }
    }
    let mut layer_y = vec![0; arr.layer_count];
    let mut gaps = Vec::new();
    let mut y = 0;
    for d in 0..arr.layer_count {
        layer_y[d] = y;
        y += layer_h[d];
        if d + 1 < arr.layer_count {
            let t = tracks.get(d).copied().unwrap_or(1).max(1);
            gaps.push((y, t));
            y += 2 + i32::try_from(t).unwrap_or(1);
        }
    }
    let layers_height = y;
    let mut rects: Vec<Option<Rect>> = vec![None; n];
    let mut layers: Vec<Option<usize>> = vec![None; n];
    for v in 0..n {
        if let (Some(l), Some(x)) = (arr.layers[v], arr.xs[v]) {
            let (w, h) = arr.sizes[v];
            rects[v] = Some(Rect::new(x, layer_y[l], w, h));
            layers[v] = Some(l);
        }
    }
    let waypoints: Vec<Rect> = arr
        .waypoints
        .iter()
        .zip(arr.waypoint_xs.iter())
        .map(|(w, x)| Rect::new(*x, layer_y[w.layer], 1, layer_h[w.layer].max(1)))
        .collect();
    // Orphans in a row below the layers.
    let forest_left = rects.iter().flatten().map(|r| r.x).min().unwrap_or(0);
    let mut ox = forest_left;
    let oy = if arr.layer_count == 0 {
        0
    } else {
        layers_height + ORPHAN_ROW_OFFSET
    };
    for &o in &arr.orphans {
        let (w, h) = arr.sizes[o];
        rects[o] = Some(Rect::new(ox, oy, w, h));
        ox += w + ORPHAN_COL_GAP;
    }
    let mut p = Placement {
        rects,
        layers,
        waypoints,
        gaps,
        bounds: Rect::default(),
        layers_height,
        flipped: false,
        placed: arr.placed.clone(),
    };
    p.bounds = bounds_of(&p.all_rects());
    p
}

/// Lays out `input` with edges meeting the boxes at their centre columns (the scene computes
/// the real ports, see `scene::place`), flipped when `flip`.
pub fn layout(input: &LayoutInput, flip: bool) -> Placement {
    let arr = arrange(input);
    let plan = super::edges::plan(&arr, &|_| None);
    let mut p = finish(&arr, &plan.tracks);
    if flip {
        p.mirror();
    }
    p
}

/// The smallest rectangle around every placed rectangle.
pub fn bounds_of(rects: &[Option<Rect>]) -> Rect {
    let mut it = rects.iter().flatten();
    let Some(first) = it.next() else {
        return Rect::default();
    };
    let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.right(), first.bottom());
    for rc in it {
        l = l.min(rc.x);
        t = t.min(rc.y);
        r = r.max(rc.right());
        b = b.max(rc.bottom());
    }
    Rect::new(l, t, r - l, b - t)
}

/// The pairs of placed rectangles that overlap (used by the gates).
pub fn overlaps(placement: &Placement) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let rects: Vec<(usize, Rect)> = placement
        .rects
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.map(|r| (i, r)))
        .collect();
    for (a, (i, ra)) in rects.iter().enumerate() {
        for (j, rb) in rects.iter().skip(a + 1) {
            if ra.intersects(rb) {
                out.push((*i, *j));
            }
        }
    }
    out
}

/// The nodes placed more than once by the packing (used by the gates; empty when correct).
pub fn placed_twice(placement: &Placement) -> Vec<usize> {
    let mut seen = std::collections::BTreeMap::new();
    for v in &placement.placed {
        *seen.entry(*v).or_insert(0usize) += 1;
    }
    seen.into_iter()
        .filter(|(_, c)| *c > 1)
        .map(|(v, _)| v)
        .collect()
}

#[cfg(test)]
mod tests;
