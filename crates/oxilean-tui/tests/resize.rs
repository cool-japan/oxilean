//! GK-B09: drawing never writes outside the frame, whatever the model's (lagging) size.
//!
//! The terminal can shrink twice before the event loop has handled the first resize: the frame
//! then has the newest size while the model still has an older, larger one. Every mode and
//! every overlay is drawn on `TestBackend`s smaller than (and equal to) the model's size; none
//! may panic. The tmux sequence that found the panic is kept in `scripts/resize_check.sh`.

mod data_gate;
mod support;

use oxilean_tui::model::{DisplayMode, Model, Overlay};
use oxilean_tui::view::view;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use support::*;

fn overlays() -> Vec<Option<Overlay>> {
    vec![
        None,
        Some(Overlay::Help),
        Some(Overlay::Legend),
        Some(Overlay::Outline { highlighted: 0 }),
        Some(Overlay::Servers {
            rows: Vec::new(),
            highlighted: 0,
            why: "two servers".to_string(),
        }),
        Some(Overlay::Message {
            title: "error".to_string(),
            text: "a long message ".repeat(40),
        }),
    ]
}

fn draw_on(model: &mut Model, w: u16, h: u16) {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap_or_else(|e| panic!("{e}"));
    let mut targets = Vec::new();
    term.draw(|f| targets = view(model, f))
        .unwrap_or_else(|e| panic!("{e}"));
    for t in &targets {
        assert!(
            t.area.x < w.max(1) && t.area.y < h.max(1),
            "click target {t:?} outside the {w}x{h} frame"
        );
    }
}

#[test]
fn every_mode_and_overlay_draws_on_a_frame_smaller_than_the_model() {
    if crate::data_gate::absent() {
        return;
    }
    let streams = [
        "fail_mid",
        "structure",
        "flow_term",
        "flow_effect",
        "not_reached",
    ];
    let model_sizes = [(140u16, 45u16), (139, 44), (20, 5), (1, 1)];
    let frame_sizes = [
        (140u16, 45u16),
        (139, 44),
        (138, 43),
        (20, 5),
        (1, 1),
        (0, 0),
    ];
    let mut drawn = 0usize;
    for stream in streams {
        let base = model_at(stream, 1);
        for mode in DisplayMode::ALL {
            for overlay in overlays() {
                for (mw, mh) in model_sizes {
                    let mut m = base.clone();
                    m.mode = mode;
                    m.overlay = overlay.clone();
                    let _ = oxilean_tui::update::update(
                        &mut m,
                        oxilean_tui::message::Msg::Resize(mw, mh),
                    );
                    for (fw, fh) in frame_sizes {
                        if fw > mw || fh > mh {
                            continue;
                        }
                        draw_on(&mut m, fw, fh);
                        drawn += 1;
                    }
                }
            }
        }
    }
    // 5 streams x 5 modes x 6 overlays x the size pairs with frame <= model.
    assert!(drawn >= 5 * 5 * 6 * 10, "drew {drawn} frames");
}
