//! Mode 4, data flow: the boxes of a data-flow DAG and its scene.
//!
//! # What a box shows
//!
//! - **Title** (on the top border): the node kind's icon in the kind's colour, the term's source
//!   text on one line, cut to the box width by display width; before it `✗` when the node has
//!   an error and `⊘` when the elaborator did not elaborate it; after it `n→` when edges leave
//!   it to `n` > 1 other boxes.
//! - **Rows**, in this order in both orientations of `t`:
//!   1. the whole source text, wrapped, when the title had to cut it;
//!   2. the visible bindings `name : type`, the ones the node introduces marked `+` (zoom
//!      *full*: all of them; zoom *types*: only the introduced ones and a count of the others;
//!      zoom *titles*: none);
//!   3. the type row: `✓` when the node and its parts are complete, then `⊢ expected type`
//!      (or `: type` when only the inferred type is known);
//!   4. what the elaborator could not do (`⊘ not elaborated: form: cause`) and the error
//!      diagnostics in the node (severity *error* only; warnings get `⚠`).
//! - **Frame**: the kind's colour; thick for the node under the cursor.
//!
//! # Edges
//!
//! One line per pair of boxes, whatever the number of edges between them: a `part` edge
//! (a construct and one of its parts) and a `use` edge (a binding and a node using its name)
//! between the same two nodes are drawn once, labelled with both (`body x`). A use label says
//! how often the name is used when more than once (`f×2`). The `n→` mark counts the boxes
//! edges go to, not the edges.

use super::content::{
    message_row, note, BoxContent, BoxOptions, BoxState, ContentRow, Line, Mark, RowKind, Seg, Zoom,
};
use super::layout::LayoutInput;
use super::{place, size_of, Scene, SceneParams};
use crate::text;
use crate::theme::Role;
use oxilean_infoview::protocol::{
    DataFlowDag, FlowEdgeKind, FlowNode, FlowNodeKind, FlowOutcome, Severity,
};
use std::collections::BTreeMap;

/// Every node kind, in the legend's order.
pub const KINDS: [FlowNodeKind; 9] = [
    FlowNodeKind::Binding,
    FlowNodeKind::Lambda,
    FlowNodeKind::Branch,
    FlowNodeKind::Condition,
    FlowNodeKind::ConditionPart,
    FlowNodeKind::MatchScrutinee,
    FlowNodeKind::Result,
    FlowNodeKind::Other,
    FlowNodeKind::Unknown,
];

/// The icon of a node kind (one cell wide).
pub fn kind_icon(kind: FlowNodeKind) -> &'static str {
    match kind {
        FlowNodeKind::Binding => "≔",
        FlowNodeKind::Lambda => "λ",
        FlowNodeKind::Branch => "⋔",
        FlowNodeKind::Condition => "?",
        FlowNodeKind::ConditionPart => "¿",
        FlowNodeKind::MatchScrutinee => "⊳",
        FlowNodeKind::Result => "⇒",
        FlowNodeKind::Other => "◇",
        // Unknown, or a kind of a newer protocol crate.
        _ => "·",
    }
}

/// The colour role of a node kind: the boxes and the legend use this one mapping.
pub fn kind_role(kind: FlowNodeKind) -> Role {
    match kind {
        FlowNodeKind::Binding => Role::FlowBinding,
        FlowNodeKind::Lambda => Role::FlowLambda,
        FlowNodeKind::Branch => Role::FlowBranch,
        FlowNodeKind::Condition => Role::FlowCondition,
        FlowNodeKind::ConditionPart => Role::FlowConditionPart,
        FlowNodeKind::MatchScrutinee => Role::FlowScrutinee,
        FlowNodeKind::Result => Role::FlowResult,
        FlowNodeKind::Other => Role::FlowOther,
        _ => Role::FlowUnknown,
    }
}

/// What a node kind stands for, in the legend.
pub fn kind_description(kind: FlowNodeKind) -> &'static str {
    match kind {
        FlowNodeKind::Binding => "binding: a parameter, let, have or suffices",
        FlowNodeKind::Lambda => "lambda: one binder of a fun",
        FlowNodeKind::Branch => "branch: an if or a match",
        FlowNodeKind::Condition => "condition of an if",
        FlowNodeKind::ConditionPart => "part of a condition (an operand of ∧ ∨ && ||)",
        FlowNodeKind::MatchScrutinee => "scrutinee of a match",
        FlowNodeKind::Result => "result: the value the term evaluates to",
        FlowNodeKind::Other => "any other value (an argument, a let value, a by block)",
        _ => "a kind this oxilean-tui does not know (newer server)",
    }
}

/// The kinds present in `dag`, in the legend's order.
pub fn kinds_present(dag: &DataFlowDag) -> Vec<FlowNodeKind> {
    if crate::faults::active(crate::faults::TuiFault::LegendListsAllKinds) {
        return KINDS.to_vec();
    }
    KINDS
        .iter()
        .copied()
        .filter(|k| dag.nodes.iter().any(|n| n.kind == *k))
        .collect()
}

/// One drawn line between two boxes: every edge from `from` to `to`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    /// The labels of the part edges.
    pub parts: Vec<String>,
    /// The labels and counts of the use edges.
    pub uses: Vec<(String, usize)>,
    /// The labels of edges of a kind this client does not know.
    pub unknown: Vec<String>,
    /// The smallest `order` among the edges (orders the targets of a box).
    pub order: usize,
}

impl Connection {
    /// The label drawn next to the line: part labels, then use labels (`f×2`), then unknown
    /// ones (`?label`).
    pub fn label(&self) -> Line {
        let mut out: Line = Vec::new();
        let mut push = |s: String, role: Role| {
            if !out.is_empty() {
                out.push(Seg::new(" ", Role::Dim));
            }
            out.push(Seg::new(s, role));
        };
        for p in &self.parts {
            push(p.clone(), Role::Dim);
        }
        for (u, n) in &self.uses {
            let s = if *n > 1 {
                format!("{u}×{n}")
            } else {
                u.clone()
            };
            push(s, Role::UseLabel);
        }
        for u in &self.unknown {
            push(format!("?{u}"), Role::FlowUnknown);
        }
        out
    }
}

/// The connections of `dag`, by `(from, to)`: one per pair of distinct nodes.
pub fn connections(dag: &DataFlowDag) -> BTreeMap<(usize, usize), Connection> {
    let n = dag.nodes.len();
    let mut out: BTreeMap<(usize, usize), Connection> = BTreeMap::new();
    for e in &dag.edges {
        if e.from >= n || e.to >= n || e.from == e.to {
            continue;
        }
        let c = out.entry((e.from, e.to)).or_insert_with(|| Connection {
            order: e.order,
            ..Connection::default()
        });
        c.order = c.order.min(e.order);
        match e.kind {
            FlowEdgeKind::Part => c.parts.push(e.label.clone()),
            FlowEdgeKind::Use => c.uses.push((e.label.clone(), e.uses)),
            // Unknown, or a kind of a newer protocol crate.
            _ => c.unknown.push(e.label.clone()),
        }
    }
    out
}

/// What a flow box needs besides its node.
#[derive(Clone, Copy, Debug)]
pub struct FlowBoxInfo {
    /// The number of boxes edges go to from this one.
    pub targets: usize,
    /// The number of boxes edges come from.
    pub sources: usize,
}

fn type_row(node: &FlowNode, max: usize) -> ContentRow {
    let mut line: Line = Vec::new();
    let mut copy = String::new();
    if node.is_complete {
        line.push(Seg::new("✓ ", Role::Complete));
    }
    match (&node.expected, &node.ty) {
        (Some(e), _) => {
            line.push(Seg::new("⊢ ", Role::Separator));
            line.push(Seg::new(e.clone(), Role::Goal));
            copy = e.clone();
        }
        (None, Some(t)) => {
            line.push(Seg::new(": ", Role::Separator));
            line.push(Seg::new(t.clone(), Role::Goal));
            copy = t.clone();
        }
        (None, None) if node.is_complete => {
            line.push(Seg::new("complete", Role::Complete));
            copy = "complete".to_string();
        }
        (None, None) => {
            line.push(Seg::new("(no type recorded)", Role::Dim));
        }
    }
    ContentRow {
        kind: RowKind::Goal(0),
        lines: crate::view::wrap_line(&line, max, 2),
        copy,
    }
}

fn binding_row(
    index: usize,
    b: &oxilean_infoview::protocol::VisibleBinding,
    max: usize,
) -> ContentRow {
    let mut line: Line = vec![Seg::new(if b.introduced { "+" } else { " " }, Role::Added)];
    line.push(Seg::new(
        b.name.clone(),
        if b.introduced {
            Role::Added
        } else {
            Role::HypName
        },
    ));
    let copy = match &b.ty {
        Some(t) => {
            line.push(Seg::new(" : ", Role::Separator));
            line.push(Seg::new(t.clone(), Role::Goal));
            format!("{} : {t}", b.name)
        }
        None => {
            line.push(Seg::new(" (type not recorded)", Role::Dim));
            b.name.clone()
        }
    };
    ContentRow {
        kind: RowKind::Hyp(index),
        lines: crate::view::wrap_line(&line, max, 3),
        copy,
    }
}

/// The bindings a box draws at `zoom`: their indices in `node.bindings`.
pub fn drawn_bindings(node: &FlowNode, zoom: Zoom) -> Vec<usize> {
    match zoom {
        Zoom::Full => (0..node.bindings.len()).collect(),
        Zoom::Goals => (0..node.bindings.len())
            .filter(|i| node.bindings[*i].introduced)
            .collect(),
        Zoom::Titles => Vec::new(),
    }
}

/// The content of data-flow node `node` (see the module documentation).
pub fn flow_box(node: &FlowNode, info: FlowBoxInfo, opts: BoxOptions) -> BoxContent {
    let max = opts.max_text;
    let title = text::collapse_whitespace(&node.text);
    let badge = (info.targets > 1).then(|| format!("{}→", info.targets));
    let not_elaborated = matches!(node.outcome, FlowOutcome::NotElaborated { .. });
    let errors: Vec<&oxilean_infoview::protocol::Diagnostic> = node
        .errors
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let mark = match (errors.is_empty(), not_elaborated) {
        (false, true) => Mark::ErrorNotElaborated,
        (true, true) => Mark::NotElaborated,
        (false, false) => Mark::Error,
        (true, false) => Mark::None,
    };
    let role = kind_role(node.kind);
    let mut content = BoxContent {
        node: node.id,
        title: title.clone(),
        mark,
        state: BoxState::Kind(role),
        rows: Vec::new(),
        time: None,
        icon: Some((kind_icon(node.kind).to_string(), role)),
        badge,
        ports_in: info.sources.max(1),
    };
    if opts.zoom == Zoom::Titles {
        return content;
    }
    let mut rows = Vec::new();
    // The whole text when the title cannot hold it in the widest box the cap allows.
    let (w, _) = size_of(&content, max);
    if super::title_text_cells(&content) > super::title_room(&content, w) {
        for (i, l) in text::wrap(&title, max, 2).into_iter().enumerate() {
            rows.push(ContentRow {
                kind: RowKind::Expr(i),
                lines: vec![vec![Seg::new(l, Role::Plain)]],
                copy: title.clone(),
            });
        }
    }
    let drawn = drawn_bindings(node, opts.zoom);
    for (k, &i) in drawn.iter().enumerate() {
        rows.push(binding_row(k, &node.bindings[i], max));
    }
    let hidden = node.bindings.len() - drawn.len();
    if hidden > 0 {
        rows.push(note(
            &format!("({hidden} more in scope: zoom in with Z)"),
            Role::Dim,
            max,
        ));
    }
    rows.push(type_row(node, max));
    let mut errs = 0;
    match &node.outcome {
        FlowOutcome::NotElaborated { form, cause } => {
            rows.push(message_row(
                errs,
                "⊘ ",
                &format!("not elaborated: {form}: {cause}"),
                Role::Unsupported,
                max,
            ));
            errs += 1;
        }
        FlowOutcome::TacticBlock => {
            rows.push(note(
                "a by block: its steps are in modes 1-3",
                Role::Dim,
                max,
            ));
        }
        FlowOutcome::PartOfEnclosing => {
            rows.push(note("elaborated with the enclosing fun", Role::Dim, max));
        }
        FlowOutcome::Elaborated => {}
        // Unknown, or an outcome of a newer protocol crate.
        _ => {
            rows.push(note(
                "outcome unknown to this oxilean-tui (newer server)",
                Role::Dim,
                max,
            ));
        }
    }
    for d in &errors {
        rows.push(message_row(
            errs,
            "✗ ",
            text::first_line(&d.message),
            Role::Error,
            max,
        ));
        if let Some(r) = rows.last_mut() {
            r.copy = d.message.clone();
        }
        errs += 1;
    }
    for d in node
        .errors
        .iter()
        .filter(|d| d.severity == Severity::Warning)
    {
        rows.push(message_row(
            errs,
            "⚠ ",
            text::first_line(&d.message),
            Role::Warning,
            max,
        ));
        errs += 1;
    }
    content.rows = rows;
    content
}

/// The scene of a data-flow graph: one box per node, one line per connected pair, the box of
/// `current` framed thick. A node is placed under its structural parent when that parent is in
/// the layer just above (see the layout); nodes in a cycle (none in well-formed input) stand
/// apart.
pub fn flow_scene(dag: &DataFlowDag, current: Option<usize>, params: SceneParams) -> Scene {
    let n = dag.nodes.len();
    let conns = connections(dag);
    let mut children: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut sources = vec![0usize; n];
    for ((from, to), c) in &conns {
        children[*from].push((c.order, *to));
        sources[*to] += 1;
    }
    let children: Vec<Vec<usize>> = children
        .into_iter()
        .map(|mut v| {
            v.sort();
            v.into_iter().map(|(_, t)| t).collect()
        })
        .collect();
    let mut roots: Vec<usize> = dag
        .roots
        .iter()
        .copied()
        .filter(|r| *r < n && sources[*r] == 0)
        .collect();
    for (v, count) in sources.iter().enumerate() {
        if *count == 0 && !roots.contains(&v) {
            roots.push(v);
        }
    }
    // Nodes no root reaches (only in a cycle) stand apart.
    let mut reached = vec![false; n];
    let mut stack = roots.clone();
    while let Some(v) = stack.pop() {
        if !reached[v] {
            reached[v] = true;
            stack.extend(children[v].iter().copied());
        }
    }
    let orphans: Vec<usize> = (0..n).filter(|v| !reached[*v]).collect();
    let opts = BoxOptions {
        max_text: params.max_text,
        zoom: params.zoom,
        timing: false,
    };
    let contents: Vec<BoxContent> = dag
        .nodes
        .iter()
        .map(|node| {
            let info = FlowBoxInfo {
                targets: children.get(node.id).map_or(0, Vec::len),
                sources: sources.get(node.id).copied().unwrap_or(0),
            };
            flow_box(node, info, opts)
        })
        .collect();
    let sizes = contents
        .iter()
        .map(|c| size_of(c, params.max_text))
        .collect();
    let labels: BTreeMap<(usize, usize), Line> =
        conns.iter().map(|(k, c)| (*k, c.label())).collect();
    let mut scene = place(
        contents,
        LayoutInput {
            sizes,
            children,
            roots,
            orphans,
            primary: dag.nodes.iter().map(|node| node.parent).collect(),
        },
        params,
        &current.into_iter().collect::<Vec<_>>(),
        &labels,
    );
    if crate::faults::active(crate::faults::TuiFault::FlowRegionsFromAllBindings) {
        scene.regions = regions_from_all_bindings(&scene, dag);
        scene.index_regions();
    }
    scene
}

/// The planted fault's regions: one row per binding of the node, whatever the zoom draws.
fn regions_from_all_bindings(scene: &Scene, dag: &DataFlowDag) -> Vec<super::nav::Region> {
    let mut out = Vec::new();
    for b in &scene.boxes {
        let Some(node) = dag.nodes.get(b.content.node) else {
            continue;
        };
        let mut y = b.rect.y + 1;
        let exprs = b
            .content
            .rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Expr(_)))
            .count();
        y += i32::try_from(exprs).unwrap_or(0);
        for i in 0..node.bindings.len() {
            out.push(super::nav::Region {
                node: node.id,
                row: RowKind::Hyp(i),
                rect: super::layout::Rect::new(b.rect.x + 1, y, b.rect.w - 2, 1),
            });
            y += 1;
        }
        out.push(super::nav::Region {
            node: node.id,
            row: RowKind::Goal(0),
            rect: super::layout::Rect::new(b.rect.x + 1, y, b.rect.w - 2, 1),
        });
    }
    out
}

#[cfg(test)]
mod tests;
