//! The graph modes' part of the update: building the scene when (and only when) its inputs
//! changed, the selection, and the camera.

use crate::areas::areas;
use crate::model::{DisplayMode, Model, SceneKey};
use crate::scene::nav::{self, Direction, RowRef};
use crate::scene::{flow_scene, proof_scene, Scene, SceneParams};

/// The scene parameters for the model now (of the mode's graph).
pub fn scene_params(model: &Model) -> SceneParams {
    let a = areas(model);
    let g = model.graph();
    SceneParams {
        max_text: SceneParams::cap_for(a.main.width),
        zoom: g.zoom,
        // Data-flow nodes carry no times.
        timing: model.timing && model.mode == DisplayMode::Tableau,
        flip: g.flip,
    }
}

fn build(model: &Model) -> Option<Scene> {
    let params = scene_params(model);
    match model.mode {
        DisplayMode::Tableau => model
            .traced()
            .map(|(dag, current)| proof_scene(dag, current, params)),
        DisplayMode::DataFlow => model
            .flow_dag()
            .filter(|(dag, _)| !dag.nodes.is_empty())
            .map(|(dag, current)| flow_scene(dag, current.node, params)),
        // This release has no effect-flow graph: the slot only names its state.
        DisplayMode::EffectFlow | DisplayMode::Compact | DisplayMode::Tree => None,
    }
}

/// Builds the scene if its inputs changed since the last build (snapshot, mode, flip, zoom,
/// timing, width cap). Returns whether a new scene was built.
pub fn ensure_scene(model: &mut Model) -> bool {
    if !model.mode.is_graph() {
        model.scene = None;
        model.scene_key = None;
        return false;
    }
    let key = SceneKey {
        snapshot_seq: model.snapshot_seq,
        mode: model.mode,
        params: scene_params(model),
    };
    let rebuild_anyway = crate::faults::active(crate::faults::TuiFault::RebuildEveryUpdate);
    if model.scene_key == Some(key) && !rebuild_anyway {
        return false;
    }
    model.scene = build(model);
    model.scene_key = Some(key);
    model.scene_builds += 1;
    // Keep the selection when it still exists; otherwise select the current step.
    let valid = match (&model.scene, model.graph().selection) {
        (Some(scene), Some(sel)) => scene.region_of(sel).is_some(),
        _ => false,
    };
    if !valid {
        let sel = default_selection(model);
        model.graph_mut().selection = sel;
    }
    center_on_selection(model);
    true
}

/// The current step's (data flow: the node under the cursor's) first row, else the first row
/// of the scene.
pub fn default_selection(model: &Model) -> Option<RowRef> {
    let scene = model.scene.as_ref()?;
    let current = if model.mode == DisplayMode::DataFlow {
        model.flow_dag().and_then(|(_, c)| c.node)
    } else {
        model.traced().and_then(|(_, c)| c.node)
    };
    current.and_then(|n| scene.first_row_of(n)).or_else(|| {
        scene.regions.first().map(|r| RowRef {
            node: r.node,
            row: r.row,
        })
    })
}

fn viewport(model: &Model) -> (i32, i32) {
    let a = areas(model);
    (i32::from(a.main.width), i32::from(a.main.height))
}

/// Clamps the camera: a scene smaller than the viewport is centred; a larger one may be
/// scrolled until its edge reaches the viewport's edge.
pub fn clamp_camera(model: &mut Model) {
    let Some(scene) = &model.scene else {
        return;
    };
    let (vw, vh) = viewport(model);
    let b = scene.bounds;
    let clamp = |pos: i32, start: i32, len: i32, view: i32| {
        if len <= view {
            start - (view - len) / 2
        } else {
            pos.clamp(start, start + len - view)
        }
    };
    let (cx, cy) = model.graph().camera;
    let camera = (clamp(cx, b.x, b.w, vw), clamp(cy, b.y, b.h, vh));
    model.graph_mut().camera = camera;
}

/// Centres the camera on the selected row (its box horizontally, the row vertically), or on
/// the current step, or on the roots.
pub fn center_on_selection(model: &mut Model) {
    let Some(scene) = &model.scene else {
        return;
    };
    let (vw, vh) = viewport(model);
    let target = model
        .graph()
        .selection
        .and_then(|s| {
            let region = scene.region_of(s)?;
            let b = scene.box_of(s.node)?;
            Some((b.rect.center_x(), region.rect.y))
        })
        .or_else(|| scene.boxes.first().map(|b| (b.rect.center_x(), b.rect.y)));
    if let Some((x, y)) = target {
        model.graph_mut().camera = (x - vw / 2, y - vh / 2);
    }
    clamp_camera(model);
}

/// Scrolls the camera so that the selected row is visible (no move when it already is).
pub fn reveal_selection(model: &mut Model) {
    let (vw, vh) = viewport(model);
    let Some(scene) = &model.scene else {
        return;
    };
    let Some(region) = model.graph().selection.and_then(|s| scene.region_of(s)) else {
        return;
    };
    let r = region.rect;
    let (mut cx, mut cy) = model.graph().camera;
    if r.x < cx {
        cx = r.x - 1;
    } else if r.right() > cx + vw {
        cx = r.right() - vw + 1;
    }
    if r.y < cy {
        cy = r.y - 1;
    } else if r.bottom() > cy + vh {
        cy = r.bottom() - vh + 1;
    }
    model.graph_mut().camera = (cx, cy);
    clamp_camera(model);
}

/// Moves the selection in `dir` (the nearest row there). Centres on a new box, reveals a row
/// of the same box.
pub fn navigate(model: &mut Model, dir: Direction) {
    let Some(scene) = &model.scene else {
        return;
    };
    let from = model
        .graph()
        .selection
        .and_then(|s| scene.region_of(s).copied());
    let next = match from {
        Some(f) => nav::nearest(&scene.regions, &f, dir),
        None => scene.regions.first().copied(),
    };
    if let Some(n) = next {
        let changed_box = from.is_none_or(|f| f.node != n.node);
        model.graph_mut().selection = Some(RowRef {
            node: n.node,
            row: n.row,
        });
        if changed_box {
            center_on_selection(model);
        } else {
            reveal_selection(model);
        }
    }
}

/// Scrolls the camera freely by `(dx, dy)` cells.
pub fn scroll(model: &mut Model, dx: i32, dy: i32) {
    let (cx, cy) = model.graph().camera;
    model.graph_mut().camera = (cx + dx, cy + dy);
    clamp_camera(model);
}
