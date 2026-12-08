//! Gate G-e: golden snapshots at 140×45 on ratatui's `TestBackend` for every mode and screen,
//! fed from the recorded streams (`tests/streams/`) plus key sequences. A golden holds the
//! text, the style of every cell and the legend of the styles, so colours (diffs, states, the
//! light theme) are pinned as well as the layout. `OXILEAN_TUI_BLESS=1` rewrites them.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{Mode, ServerInfo, ServerMessage};
use oxilean_infoview::transport::ClientEvent;
use oxilean_tui::message::{LinkEvent, Msg};
use oxilean_tui::model::{Model, Source};
use oxilean_tui::update::update;
use support::{golden, model, model_at, press, HEIGHT, WIDTH};

fn at(name: &str, n: usize, keys: &[&str]) -> Model {
    let mut m = model_at(name, n);
    press(&mut m, keys);
    m
}

// ---- mode 2, the semantic tableau (the default) ----

#[test]
fn tableau_failed_step() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_failed_step", &mut at("fail_mid", 1, &[]));
}

#[test]
fn tableau_flipped() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_flipped", &mut at("fail_mid", 1, &["t"]));
}

#[test]
fn tableau_zoom_goals() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_zoom_goals", &mut at("fail_mid", 1, &["z"]));
}

#[test]
fn tableau_zoom_titles() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_zoom_titles", &mut at("fail_mid", 1, &["z", "z"]));
}

#[test]
fn tableau_navigated_with_times() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "tableau_navigated_with_times",
        &mut at("timed", 1, &["m", "k", "k", "h", "j"]),
    );
}

#[test]
fn tableau_scrolled() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "tableau_scrolled",
        &mut at("combinators", 2, &["S-Right", "S-Right", "S-Down"]),
    );
}

#[test]
fn tableau_bullets() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_bullets", &mut at("structure", 1, &[]));
}

#[test]
fn tableau_several_runs() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_several_runs", &mut at("structure", 3, &[]));
}

#[test]
fn tableau_caught_failures() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_caught_failures", &mut at("combinators", 2, &[]));
}

#[test]
fn tableau_unsupported_tactic() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_unsupported_tactic", &mut at("unsupported", 1, &[]));
}

#[test]
fn tableau_unicode() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_unicode", &mut at("unicode", 1, &[]));
}

#[test]
fn tableau_no_step_at_cursor() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_no_step_at_cursor", &mut at("intro", 5, &[]));
}

#[test]
fn tableau_light_theme() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_light_theme", &mut at("fail_mid", 1, &["T"]));
}

// ---- mode 1, compact ----

#[test]
fn compact_failed_step() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_failed_step", &mut at("fail_mid", 1, &["1"]));
}

#[test]
fn compact_without_before_selected() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "compact_without_before_selected",
        &mut at("fail_mid", 1, &["1", "b", "j", "j"]),
    );
}

#[test]
fn compact_without_after() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_without_after", &mut at("intro", 1, &["1", "a"]));
}

#[test]
fn compact_unsolved_goals() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_unsolved_goals", &mut at("unsolved", 1, &["1"]));
}

#[test]
fn compact_several_runs() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_several_runs", &mut at("combinators", 3, &["1"]));
}

#[test]
fn compact_no_step_at_cursor() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_no_step_at_cursor", &mut at("intro", 5, &["1"]));
}

// ---- mode 3, compact tree ----

#[test]
fn tree_bullets() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tree_bullets", &mut at("structure", 1, &["3"]));
}

#[test]
fn tree_nested_failure_with_times() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "tree_nested_failure_with_times",
        &mut at("timed", 1, &["3", "m", "j"]),
    );
}

#[test]
fn tree_case() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tree_case", &mut at("nested", 3, &["3"]));
}

// ---- modes 4 and 5: the slots ----

#[test]
fn data_flow_slot() {
    if crate::data_gate::absent() {
        return;
    }
    golden("data_flow_slot", &mut at("fail_mid", 1, &["4"]));
}

#[test]
fn effect_flow_slot() {
    if crate::data_gate::absent() {
        return;
    }
    golden("effect_flow_slot", &mut at("fail_mid", 1, &["5"]));
}

// ---- declarations without a trace, and cursors outside declarations ----

#[test]
fn untraced_not_reached_tableau() {
    if crate::data_gate::absent() {
        return;
    }
    golden("untraced_not_reached_tableau", &mut at("fail_mid", 3, &[]));
}

#[test]
fn untraced_not_reached_compact() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "untraced_not_reached_compact",
        &mut at("not_reached", 1, &["1"]),
    );
}

#[test]
fn untraced_no_tactic_blocks() {
    if crate::data_gate::absent() {
        return;
    }
    golden("untraced_no_tactic_blocks", &mut at("term", 1, &[]));
}

#[test]
fn untraced_checked_term_proof() {
    if crate::data_gate::absent() {
        return;
    }
    golden("untraced_checked_term_proof", &mut at("term", 2, &[]));
}

/// GK-B05: on the header of `or_swap_term` (`s01_term_fun.lean --line 6 --col 3`), mode 1
/// names that declaration (not the one before it).
#[test]
fn term_header_compact() {
    if crate::data_gate::absent() {
        return;
    }
    golden("term_header_compact", &mut at("term", 3, &["1"]));
}

/// GK-B05: the same position in mode 4 names `or_swap_term` too.
#[test]
fn term_header_data_flow() {
    if crate::data_gate::absent() {
        return;
    }
    golden("term_header_data_flow", &mut at("term", 3, &["4"]));
}

/// GK-B01: g7 of `p10_simp2.lean` (`theorem g7 … := by simp`, cursor on line 1), from a real
/// stream: the tableau shows the legacy engine's outcome `unsupported tactic: simp`.
#[test]
fn tableau_g7_unsupported_simp() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_g7_unsupported_simp", &mut at("simp", 1, &[]));
}

#[test]
fn tableau_nested_have() {
    if crate::data_gate::absent() {
        return;
    }
    golden("tableau_nested_have", &mut at("have", 1, &[]));
}

#[test]
fn compact_cases_alternative() {
    if crate::data_gate::absent() {
        return;
    }
    golden("compact_cases_alternative", &mut at("cases", 1, &["1"]));
}

#[test]
fn untraced_term_sorry_tree() {
    if crate::data_gate::absent() {
        return;
    }
    golden("untraced_term_sorry_tree", &mut at("unsolved", 2, &["3"]));
}

#[test]
fn untraced_structure_command() {
    if crate::data_gate::absent() {
        return;
    }
    golden("untraced_structure_command", &mut at("structures", 1, &[]));
}

#[test]
fn before_first_declaration() {
    if crate::data_gate::absent() {
        return;
    }
    golden("before_first_declaration", &mut at("fail_mid", 4, &[]));
}

#[test]
fn after_declaration() {
    if crate::data_gate::absent() {
        return;
    }
    golden("after_declaration", &mut at("intro", 3, &[]));
}

// ---- overlays, panes, banner ----

#[test]
fn help_overlay() {
    if crate::data_gate::absent() {
        return;
    }
    golden("help_overlay", &mut at("fail_mid", 1, &["?"]));
}

#[test]
fn legend_overlay() {
    if crate::data_gate::absent() {
        return;
    }
    golden("legend_overlay", &mut at("fail_mid", 1, &["L"]));
}

#[test]
fn outline_selector() {
    if crate::data_gate::absent() {
        return;
    }
    golden(
        "outline_selector",
        &mut at("structures", 2, &["f", "k", "k"]),
    );
}

#[test]
fn error_overlay() {
    if crate::data_gate::absent() {
        return;
    }
    // Select the failed step's error row (below the goals of the current box), then `e`.
    let mut m = at(
        "fail_mid",
        1,
        &[
            "1", "j", "j", "j", "j", "j", "j", "j", "j", "j", "j", "j", "j", "j", "j", "e",
        ],
    );
    golden("error_overlay", &mut m);
}

#[test]
fn error_banner() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(ServerMessage::Error {
            message: "/fixtures/s10_fail_mid.lean: No such file or directory (os error 2)"
                .to_string(),
        })),
    );
    golden("error_banner", &mut m);
}

#[test]
fn diagnostics_pane() {
    if crate::data_gate::absent() {
        return;
    }
    golden("diagnostics_pane", &mut at("unsolved", 1, &["d"]));
}

#[test]
fn input_output_panes() {
    if crate::data_gate::absent() {
        return;
    }
    golden("input_output_panes", &mut at("fail_mid", 1, &["i", "o"]));
}

#[test]
fn manual_mode_holding() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["F"]);
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(ServerMessage::Cursor {
            uri: "file:///fixtures/s10_fail_mid.lean".to_string(),
            position: oxilean_infoview::protocol::Position::lsp(11, 4),
            source: oxilean_infoview::protocol::CursorSource::Editor,
        })),
    );
    golden("manual_mode_holding", &mut m);
}

// ---- connection hints ----

fn attach_model() -> Model {
    Model::new(
        Source::Attach {
            endpoint: "the discovery directory $XDG_RUNTIME_DIR/oxilean".to_string(),
        },
        (WIDTH, HEIGHT),
    )
}

fn connected(mode: Mode, editor: Option<&str>) -> ServerMessage {
    ServerMessage::Connected {
        protocol_version: oxilean_infoview::PROTOCOL_VERSION,
        server: ServerInfo::new("oxilean-lsp".to_string(), "0.1.7".to_string()),
        file_uri: Some("file:///work/Proofs.lean".to_string()),
        editor: editor.map(str::to_string),
        mode,
        instance: None,
        workspace_folders: Vec::new(),
    }
}

#[test]
fn hint_searching() {
    if crate::data_gate::absent() {
        return;
    }
    golden("hint_searching", &mut attach_model());
}

#[test]
fn hint_no_server() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Link(LinkEvent::Searching {
            attempt: 3,
            error: Some("Connection refused (os error 61)".to_string()),
        }),
    );
    golden("hint_no_server", &mut m);
}

#[test]
fn hint_awaiting_cursor_vscode() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(Mode::Lsp, Some("vscode")))),
    );
    golden("hint_awaiting_cursor_vscode", &mut m);
}

#[test]
fn hint_awaiting_cursor_neovim() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(Mode::Lsp, Some("Neovim")))),
    );
    golden("hint_awaiting_cursor_neovim", &mut m);
}

#[test]
fn hint_server_stopped() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(Mode::Lsp, None))),
    );
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    update(
        &mut m,
        Msg::Link(LinkEvent::Searching {
            attempt: 2,
            error: Some("Connection refused (os error 61)".to_string()),
        }),
    );
    golden("hint_server_stopped", &mut m);
}

#[test]
fn hint_standalone_elaborating() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(Mode::Standalone, None))),
    );
    golden("hint_standalone_elaborating", &mut m);
}

#[test]
fn connection_lost_keeps_the_view() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    golden("connection_lost_keeps_the_view", &mut m);
}

// ---- the harness itself catches a changed cell (planted fault of gate G-e) ----

#[test]
fn golden_catches_a_changed_cell_or_style() {
    if crate::data_gate::absent() {
        return;
    }
    if support::bless() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    let buf = support::render(&mut m);
    let good = support::golden_text("tableau_failed_step", &buf);
    support::check_golden("tableau_failed_step", &good);
    // One character of the text changed.
    let text_fault = good.replacen("hp : p", "hp : q", 1);
    assert_ne!(text_fault, good);
    let r = std::panic::catch_unwind(|| support::check_golden("tableau_failed_step", &text_fault));
    assert!(r.is_err(), "a changed character must fail the golden");
    // One style changed: the same text, the current box drawn like the others.
    let mut m2 = model_at("fail_mid", 1);
    m2.theme = oxilean_tui::theme::ThemeKind::Light;
    let buf2 = support::render(&mut m2);
    let style_fault = support::golden_text("tableau_failed_step", &buf2);
    assert_eq!(
        support::buffer_text(&buf2),
        support::buffer_text(&buf),
        "the same text"
    );
    let r = std::panic::catch_unwind(|| support::check_golden("tableau_failed_step", &style_fault));
    assert!(r.is_err(), "changed colours must fail the golden");
}

/// GK-m03: edge labels the router finds no free cell for are counted on screen. Four sources
/// feed one box through four adjacent ports, each edge with a long label: the labels that fit
/// are drawn, the others are named by the note in the viewport's last row.
#[test]
fn scene_dropped_edge_labels() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_tui::scene::content::{BoxContent, BoxState, Mark, Seg, Zoom};
    use oxilean_tui::scene::layout::LayoutInput;
    use oxilean_tui::scene::{place, SceneParams};
    use oxilean_tui::theme::{Role, Theme};
    use std::collections::BTreeMap;
    let boxed = |node: usize, title: &str, ports_in: usize| BoxContent {
        node,
        title: title.to_string(),
        mark: Mark::None,
        state: BoxState::Inactive,
        rows: Vec::new(),
        time: None,
        icon: None,
        badge: None,
        ports_in,
    };
    let contents = vec![
        boxed(0, "a", 1),
        boxed(1, "b", 1),
        boxed(2, "c", 1),
        boxed(3, "d", 1),
        boxed(4, "f a b c d", 4),
    ];
    let params = SceneParams {
        max_text: 60,
        zoom: Zoom::Full,
        timing: false,
        flip: false,
    };
    let sizes = contents
        .iter()
        .map(|c| oxilean_tui::scene::size_of(c, params.max_text))
        .collect();
    let input = LayoutInput {
        sizes,
        children: vec![vec![4], vec![4], vec![4], vec![4], vec![]],
        roots: vec![0, 1, 2, 3],
        orphans: vec![],
        primary: Vec::new(),
    };
    let labels: BTreeMap<(usize, usize), Vec<Seg>> = (0..4)
        .map(|k| {
            (
                (k, 4),
                vec![Seg::new(
                    format!("argument {} of the call", k + 1),
                    Role::Dim,
                )],
            )
        })
        .collect();
    let scene = place(contents, input, params, &[], &labels);
    assert!(
        scene.labels_dropped > 0,
        "no label dropped: the golden shows nothing"
    );
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 80, 12));
    let b = scene.bounds;
    let camera = (b.x - (80 - b.w) / 2, b.y - (12 - b.h) / 2);
    let area = buf.area;
    let _ = oxilean_tui::view::canvas::draw_scene_at(
        &scene,
        &Theme::dark(),
        &mut buf,
        area,
        camera,
        None,
    );
    let text = support::golden_text("scene_dropped_edge_labels", &buf);
    assert!(text.contains("not shown: no free cell"), "{text}");
    support::check_golden("scene_dropped_edge_labels", &text);
}

/// GK-m03: a goal list longer than its column ends in `+N more` (mode 1, s08's `repeat`
/// position, at 140x45: the Before column of the three runs does not fit).
#[test]
fn compact_cut_list_more() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = at("combinators", 2, &["1"]);
    let text = support::buffer_text(&support::render(&mut m)).join("\n");
    assert!(text.contains(" more"), "{text}");
    golden("compact_cut_list_more", &mut m);
}
