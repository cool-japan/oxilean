//! The scene of a graph mode: every box with its content and place, the routed edges, the
//! edge labels and the navigation regions. A scene is built once per new snapshot, resize or
//! change of the layout settings (flip, zoom, timing), never per frame; drawing only copies the
//! visible part.
//!
//! - [`content`]: what a box shows (title, mark, rows), wrapped to the width cap;
//! - [`flow`]: the boxes and the scene of mode 4 (data flow);
//! - [`layout`]: the layered layout (a forest or a DAG);
//! - [`edges`]: the edge routing;
//! - [`nav`]: the navigation regions and the direction rule.

pub mod content;
pub mod edges;
pub mod flow;
pub mod layout;
pub mod nav;
pub mod units;

use crate::faults::{self, TuiFault};
use crate::text;
use content::{proof_box, BoxContent, BoxOptions, BoxState, Line, RowKind, Zoom};
use edges::{EdgeGrid, PortRoom};
use layout::{LayoutInput, Rect, Slot};
use nav::{Region, RowRef};
use oxilean_infoview::protocol::{Current, ProofDag, StepErrorKind};
use std::collections::BTreeMap;
use units::Units;

pub use flow::flow_scene;

/// The narrowest text width a box may be capped to.
pub const MIN_TEXT_WIDTH: usize = 12;
/// The widest text inside a box when the viewport is large.
pub const MAX_TEXT_WIDTH: usize = 44;

/// What a scene is built with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneParams {
    /// The widest text inside a box.
    pub max_text: usize,
    /// The zoom level.
    pub zoom: Zoom,
    /// Whether times are shown.
    pub timing: bool,
    /// Whether the layers are mirrored (roots at the bottom).
    pub flip: bool,
}

impl SceneParams {
    /// The width cap for a viewport `width` cells wide: at most [`MAX_TEXT_WIDTH`], at most
    /// half the viewport, at least [`MIN_TEXT_WIDTH`].
    pub fn cap_for(width: u16) -> usize {
        (usize::from(width) / 2)
            .saturating_sub(4)
            .clamp(MIN_TEXT_WIDTH, MAX_TEXT_WIDTH)
    }
}

/// One placed box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneBox {
    /// What it shows.
    pub content: BoxContent,
    /// Where it is.
    pub rect: Rect,
    /// The first content line of every row, relative to the first line inside the border.
    pub row_offsets: Vec<i32>,
    /// Whether it is (one of) the step(s) under the cursor.
    pub current: bool,
}

impl SceneBox {
    /// The scene row where row `index`'s first line is drawn.
    pub fn row_y(&self, index: usize) -> i32 {
        self.rect.y + 1 + self.row_offsets.get(index).copied().unwrap_or(0)
    }
}

/// A label drawn beside an edge (data flow: what flows along it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeLabel {
    /// Column of the first cell.
    pub x: i32,
    /// Row.
    pub y: i32,
    /// The text.
    pub line: Line,
}

/// A laid-out graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scene {
    /// The boxes, in node order (only the placed ones).
    pub boxes: Vec<SceneBox>,
    /// For every node, its index in `boxes`.
    pub node_box: Vec<Option<usize>>,
    /// The edges.
    pub edges: EdgeGrid,
    /// The edge labels.
    pub labels: Vec<EdgeLabel>,
    /// Edge labels that found no free place beside their line (not drawn).
    pub labels_dropped: usize,
    /// The selectable rows.
    pub regions: Vec<Region>,
    /// The index of every region by its row.
    pub region_index: BTreeMap<RowRef, usize>,
    /// The bounds of everything.
    pub bounds: Rect,
    /// Where the label of the orphan row goes (above its first box), when there are orphans.
    pub orphan_label: Option<(i32, i32)>,
    /// What it was built with.
    pub params: Option<SceneParams>,
    /// The nodes the packing placed more than once (empty when correct; the gates check it).
    pub placed_twice: Vec<usize>,
    /// The drawn units of the tableau's proof DAG (`None` for a data-flow scene, whose boxes
    /// are its nodes).
    pub units: Option<Units>,
}

impl Scene {
    /// The box of `node`.
    pub fn box_of(&self, node: usize) -> Option<&SceneBox> {
        self.node_box
            .get(node)
            .copied()
            .flatten()
            .and_then(|i| self.boxes.get(i))
    }

    /// Rebuilds [`Scene::region_index`] from the regions.
    pub fn index_regions(&mut self) {
        self.region_index = self
            .regions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    RowRef {
                        node: r.node,
                        row: r.row,
                    },
                    i,
                )
            })
            .collect();
    }

    /// The region of a row (an index lookup).
    pub fn region_of(&self, row: RowRef) -> Option<&Region> {
        self.region_index
            .get(&row)
            .and_then(|i| self.regions.get(*i))
    }

    /// The node whose box stands for `node`: its unit's representative in a tableau scene
    /// (a node that is not drawn: its nearest drawn ancestor's), else `node` itself.
    pub fn drawn_node(&self, node: usize) -> Option<usize> {
        match &self.units {
            Some(u) => u.rep_of(node),
            None => Some(node),
        }
    }

    /// The first selectable row of `node`'s box (see [`Scene::drawn_node`]), preferring a
    /// goal (data flow: the type row).
    pub fn first_row_of(&self, node: usize) -> Option<RowRef> {
        let node = self.drawn_node(node)?;
        let mine: Vec<&RowRef> = self
            .region_index
            .range(
                RowRef {
                    node,
                    row: RowKind::Expr(0),
                }..=RowRef {
                    node,
                    // The last kind in order: every row of the node.
                    row: RowKind::Box,
                },
            )
            .map(|(k, _)| k)
            .collect();
        mine.iter()
            .find(|r| matches!(r.row, RowKind::Goal(_)))
            .or_else(|| mine.first())
            .map(|r| **r)
    }

    /// The text `y` copies for a row.
    pub fn copy_text(&self, row: RowRef) -> Option<String> {
        self.box_of(row.node).and_then(|b| {
            if row.row == RowKind::Box {
                return Some(b.content.title.clone());
            }
            b.content
                .rows
                .iter()
                .find(|r| r.kind == row.row)
                .map(|r| r.copy.clone())
        })
    }
}

/// The ports of a box drawn at `rect` (only its columns matter) for a scene flipped or not:
/// the lines leave from the border facing the next layer and enter at the border facing the
/// previous one; entering lines may spread over the free part of that border.
fn port_room(content: &BoxContent, rect: &Rect, flip: bool) -> PortRoom {
    let p = ports_of(content, rect);
    let top_min =
        (rect.x + 3 + i32::try_from(title_cells(content, rect.w)).unwrap_or(0)).min(p.top);
    let top_max = (rect.right() - 2).max(p.top);
    let bottom_max = match time_label(content) {
        Some(label) => {
            let w = i32::try_from(text::width(&label)).unwrap_or(0);
            let limit = rect.right() - 2 - w;
            if limit > rect.x {
                limit
            } else {
                rect.right() - 2
            }
        }
        None => rect.right() - 2,
    }
    .max(p.bottom);
    let bottom_min = (rect.x + 1).min(p.bottom);
    if faults::active(TuiFault::PortsAtCentre) {
        return PortRoom::column(rect.center_x());
    }
    if flip {
        PortRoom {
            exit: p.top,
            entry: p.bottom,
            entry_min: bottom_min,
            entry_max: bottom_max,
        }
    } else {
        PortRoom {
            exit: p.bottom,
            entry: p.top,
            entry_min: top_min,
            entry_max: top_max,
        }
    }
}

/// Places the boxes, routes the edges and builds the regions. `labels` are drawn beside the
/// line from `from` to `to`, next to the box `to`, where the cells are free.
/// Lays out and routes boxes: the boxes `contents` (one per node of `input`), the edges of
/// `input`, the labels of edges `labels` (keyed by `(from, to)`), the boxes of `current`
/// highlighted. Both scenes ([`proof_scene`], [`flow_scene`]) are built with it.
pub fn place(
    contents: Vec<BoxContent>,
    input: LayoutInput,
    params: SceneParams,
    current: &[usize],
    labels: &BTreeMap<(usize, usize), Line>,
) -> Scene {
    let arr = layout::arrange(&input);
    let slots = contents.iter().map(|c| c.node + 1).max().unwrap_or(0);
    let mut content_at: Vec<Option<usize>> = vec![None; slots.max(arr.sizes.len())];
    for (i, c) in contents.iter().enumerate() {
        if let Some(s) = content_at.get_mut(c.node) {
            *s = Some(i);
        }
    }
    let ports = |slot: Slot| -> Option<PortRoom> {
        let Slot::Node(v) = slot else {
            return None;
        };
        let content = contents.get(content_at.get(v).copied().flatten()?)?;
        let x = arr.xs.get(v).copied().flatten()?;
        let (w, h) = arr.sizes.get(v).copied()?;
        Some(port_room(content, &Rect::new(x, 0, w, h), params.flip))
    };
    let plan = edges::plan(&arr, &ports);
    let mut placement = layout::finish(&arr, &plan.tracks);
    let mut routed = edges::route(&placement, &plan);
    let (placed_labels, dropped) = place_labels(&arr, &plan, &placement, &routed, labels);
    let mut placed_labels = placed_labels;
    if params.flip {
        placement.mirror();
        routed.mirror(placement.layers_height);
        for l in &mut placed_labels {
            l.y = placement.layers_height - 1 - l.y;
        }
    }
    let mut boxes = Vec::new();
    let mut node_box = vec![None; slots];
    let mut regions = Vec::new();
    let shift = i32::from(faults::active(TuiFault::RegionsOffByOne));
    for content in contents {
        let node = content.node;
        let Some(Some(rect)) = placement.rects.get(node).copied() else {
            continue;
        };
        let mut row_offsets = Vec::new();
        let mut off = 0;
        // The planted fault: the rows of the unflipped box.
        let region_y = if params.flip && faults::active(TuiFault::FlowRegionsNotMirrored) {
            placement.layers_height - rect.y - rect.h
        } else {
            rect.y
        };
        for row in &content.rows {
            row_offsets.push(off);
            if row.kind.selectable() {
                regions.push(Region {
                    node,
                    row: row.kind,
                    rect: Rect::new(
                        rect.x + 1,
                        region_y + 1 + off + shift,
                        rect.w - 2,
                        i32::try_from(row.lines.len()).unwrap_or(1),
                    ),
                });
            }
            off += i32::try_from(row.lines.len()).unwrap_or(1);
        }
        if !content.rows.is_empty() && !content.rows.iter().any(|r| r.kind.selectable()) {
            // The title row and the notes below it (a box with notes only).
            regions.push(Region {
                node,
                row: RowKind::Box,
                rect: Rect::new(rect.x + 1, region_y + shift, rect.w - 2, 1 + off.max(0)),
            });
        }
        if node < node_box.len() {
            node_box[node] = Some(boxes.len());
        }
        boxes.push(SceneBox {
            current: current.contains(&node),
            content,
            rect,
            row_offsets,
        });
    }
    let orphan_label = input
        .orphans
        .iter()
        .filter_map(|o| placement.rects.get(*o).copied().flatten())
        .map(|r| (r.x, r.y))
        .min_by_key(|(x, y)| (*y, *x));
    let mut scene = Scene {
        boxes,
        node_box,
        edges: routed,
        labels: placed_labels,
        labels_dropped: dropped,
        regions,
        region_index: BTreeMap::new(),
        bounds: placement.bounds,
        orphan_label,
        params: Some(params),
        placed_twice: layout::placed_twice(&placement),
        units: None,
    };
    scene.index_regions();
    scene
}

/// Places every label in the row next to its target's border (unflipped coordinates), right of
/// the entering line, else left of it, where no edge, box or other label is.
fn place_labels(
    arr: &layout::Arrangement,
    plan: &edges::RoutePlan,
    placement: &layout::Placement,
    grid: &EdgeGrid,
    labels: &BTreeMap<(usize, usize), Line>,
) -> (Vec<EdgeLabel>, usize) {
    let mut out: Vec<EdgeLabel> = Vec::new();
    let mut dropped = 0;
    let boxes: Vec<Rect> = placement
        .rects
        .iter()
        .flatten()
        .copied()
        .chain(placement.waypoints.iter().copied())
        .collect();
    for ((from, to), chain) in &arr.chains {
        let Some(line) = labels.get(&(*from, *to)).filter(|l| !l.is_empty()) else {
            continue;
        };
        let Some(target) = placement.rects.get(*to).copied().flatten() else {
            continue;
        };
        let Some(last_source) = chain.len().checked_sub(2).and_then(|i| chain.get(i)) else {
            continue;
        };
        let Some(x) = plan
            .buses
            .iter()
            .filter(|b| b.source == *last_source)
            .flat_map(|b| b.targets.iter())
            .find(|(t, _)| *t == Slot::Node(*to))
            .map(|(_, x)| *x)
        else {
            continue;
        };
        let y = target.y - 1;
        let w = i32::try_from(content::line_width(line)).unwrap_or(0);
        let free = |x0: i32| {
            (x0..x0 + w).all(|cx| {
                grid.at(cx, y).is_none()
                    && boxes.iter().all(|r| !r.contains(cx, y))
                    && out
                        .iter()
                        .all(|l| l.y != y || cx < l.x - 1 || cx > l.x + label_width(l))
            })
        };
        // Right of its line, else left of it; never touching another line, so the label is
        // read with its own line only.
        let right = x + 1;
        let left = x - w;
        let at = [
            (right, grid.at(right + w, y).is_none()),
            (left, grid.at(left - 1, y).is_none()),
        ]
        .into_iter()
        .find(|(x0, clear)| *clear && free(*x0))
        .map(|(x0, _)| x0);
        match at {
            Some(x0) => out.push(EdgeLabel {
                x: x0,
                y,
                line: line.clone(),
            }),
            None => dropped += 1,
        }
    }
    (out, dropped)
}

fn label_width(l: &EdgeLabel) -> i32 {
    i32::try_from(content::line_width(&l.line)).unwrap_or(0)
}

/// The cells the title of `content` may use in a box of width `w`: the borders, a space on each
/// side and two border cells kept free for every edge port (`╭ title ─┴─╮`).
pub fn title_room(content: &BoxContent, w: i32) -> usize {
    let ports = i32::try_from(content.ports_in.max(1)).unwrap_or(1);
    usize::try_from(w - 4 - 2 * ports).unwrap_or(0)
}

/// The cells the title takes in the box: icon, mark, text and badge.
pub(crate) fn title_text_cells(content: &BoxContent) -> usize {
    let icon = content.icon.as_ref().map_or(0, |(i, _)| text::width(i) + 1);
    let badge = content.badge.as_ref().map_or(0, |b| text::width(b) + 1);
    text::width(content.mark.glyph()) + icon + text::width(&content.title) + badge
}

/// The width the title of `content` takes in a box of width `w`.
pub fn title_cells(content: &BoxContent, w: i32) -> usize {
    title_text_cells(content).min(title_room(content, w))
}

/// The time label on the bottom border (` 1.2ms `), if any.
pub fn time_label(content: &BoxContent) -> Option<String> {
    content.time.as_ref().map(|t| format!(" {t} "))
}

/// Where edges meet the box `content` drawn at `rect`: on the top border, the centre column
/// unless the title covers it (then the first free column after the title); on the bottom
/// border, the centre column unless the time label covers it (then the column before it).
pub fn ports_of(content: &BoxContent, rect: &Rect) -> edges::Ports {
    let center = rect.center_x();
    if faults::active(TuiFault::PortsAtCentre) {
        return edges::Ports {
            top: center,
            bottom: center,
        };
    }
    let title_end = rect.x + 2 + i32::try_from(title_cells(content, rect.w)).unwrap_or(0);
    let top = center.max(title_end + 1).min(rect.right() - 2);
    let bottom = match time_label(content) {
        Some(label) => {
            let w = i32::try_from(text::width(&label)).unwrap_or(0);
            let limit = rect.right() - 2 - w;
            if limit > rect.x {
                center.min(limit)
            } else {
                center
            }
        }
        None => center,
    };
    edges::Ports { top, bottom }
}

/// The size of the box of `content` with text at most `max_text` wide.
pub fn size_of(content: &BoxContent, max_text: usize) -> (i32, i32) {
    // The title needs two more cells per entering bus than its text: the free port cells (see
    // `title_room`).
    let title = title_text_cells(content) + 2 * content.ports_in.max(1);
    let time = content.time.as_ref().map_or(0, |t| text::width(t) + 2);
    let inner = title
        .max(content.content_width())
        .max(time)
        .min(max_text)
        .max(3);
    let w = i32::try_from(inner + 4).unwrap_or(i32::MAX);
    let h = i32::try_from(content.line_count().max(1) + 2).unwrap_or(i32::MAX);
    (w, h)
}

/// The scene of a proof DAG (the semantic tableau): one box per drawn unit
/// ([`units::Units`]: a written tactic with all its runs, a block, a part of a run with several
/// parts, an alternative's header), placed under its primary parent unit.
pub fn proof_scene(dag: &ProofDag, current: &Current, params: SceneParams) -> Scene {
    let n = dag.nodes.len();
    let units = Units::of(dag);
    let mut shown: Vec<usize> = current
        .shown
        .iter()
        .filter_map(|s| units.rep_of(s.node))
        .collect();
    shown.dedup();
    let parents: Vec<Vec<usize>> = (0..n)
        .map(|v| {
            if units.is_rep(v) {
                units.lineage_parents(dag, v)
            } else {
                Vec::new()
            }
        })
        .collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &v in &units.reps {
        if let Some(&p) = parents[v].first() {
            if p < n {
                children[p].push(v);
            }
        }
    }
    let root_blocks: Vec<usize> = dag.roots.iter().filter_map(|r| units.rep_of(*r)).collect();
    let mut roots: Vec<usize> = Vec::new();
    let mut orphans: Vec<usize> = Vec::new();
    for &v in &units.reps {
        if !parents[v].is_empty() {
            continue;
        }
        if root_blocks.contains(&v) {
            if !roots.contains(&v) {
                roots.push(v);
            }
        } else {
            orphans.push(v);
        }
    }
    let opts = BoxOptions {
        max_text: params.max_text,
        zoom: params.zoom,
        timing: params.timing,
    };
    let contents: Vec<BoxContent> = units
        .reps
        .iter()
        .map(|&v| {
            let members = units.members_of(v);
            let nodes: Vec<&oxilean_infoview::protocol::Node> =
                members.iter().filter_map(|m| dag.nodes.get(*m)).collect();
            let unsupported = nodes.iter().any(|node| {
                node.unsupported.is_some()
                    || node
                        .error
                        .as_ref()
                        .is_some_and(|e| matches!(e.kind, StepErrorKind::Unsupported { .. }))
            });
            let reported = nodes
                .iter()
                .any(|node| node.error.as_ref().is_some_and(|e| e.reported));
            let done = members.iter().all(|m| content::is_done(dag, *m));
            let state = if unsupported {
                BoxState::Unsupported
            } else if reported {
                BoxState::Error
            } else if shown.contains(&v) {
                BoxState::Current
            } else if done {
                BoxState::Complete
            } else if children[v].is_empty() {
                BoxState::Open
            } else {
                BoxState::Inactive
            };
            // Other units it works on goals of: further parents of its runs, and the sources
            // of the lineage edges into its runs that are not its parents.
            let mut also: Vec<usize> = parents[v].iter().skip(1).copied().collect();
            for e in &dag.edges {
                if !members.contains(&e.to) {
                    continue;
                }
                if let Some(u) = units.lineage_unit(dag, e.from) {
                    if u != v && parents[v].first() != Some(&u) && !also.contains(&u) {
                        also.push(u);
                    }
                }
            }
            also.sort_unstable();
            let also_titles: Vec<String> = also
                .iter()
                .filter_map(|u| dag.nodes.get(*u))
                .map(|k| format!("`{}`", text::truncate(&content::node_title(k), 24)))
                .collect();
            proof_box(dag, members, state, &also_titles, opts)
        })
        .collect();
    let mut sizes = vec![(0, 0); n];
    for c in &contents {
        if let Some(s) = sizes.get_mut(c.node) {
            *s = size_of(c, params.max_text);
        }
    }
    let mut scene = place(
        contents,
        LayoutInput {
            sizes,
            children,
            roots,
            orphans,
            primary: Vec::new(),
        },
        params,
        &shown,
        &BTreeMap::new(),
    );
    scene.units = Some(units);
    scene
}
