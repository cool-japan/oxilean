//! Step 2k, the TUI side: what a newer server sends that this client does not know is named
//! once and never shown as something else; a server of another protocol version shows only
//! its errors; the server selector (opened by the link or by `s`) picks a server; switching
//! servers clears the old view; the link's waiting text is in the status bar.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{
    Mode, ServerInfo, ServerInstance, ServerMessage, Unknown, PROTOCOL_VERSION,
};
use oxilean_infoview::transport::ClientEvent;
use oxilean_tui::message::{Effect, LinkEvent, Msg};
use oxilean_tui::model::{Model, Overlay, Source};
use oxilean_tui::servers::ServerRow;
use oxilean_tui::update::update;
use support::{buffer_text, feed, load_stream, press, render};

fn attach_model() -> Model {
    Model::new(
        Source::Attach {
            endpoint: "discovery".to_string(),
        },
        (140, 45),
    )
}

fn connected(version: u32) -> ServerMessage {
    ServerMessage::Connected {
        protocol_version: version,
        server: ServerInfo::new("oxilean-lsp".to_string(), "9.9.9".to_string()),
        file_uri: Some("file:///fixtures/s10_fail_mid.lean".to_string()),
        editor: Some("vscode".to_string()),
        mode: Mode::Lsp,
        instance: None,
        workspace_folders: Vec::new(),
    }
}

fn unknown(u: Unknown) -> Msg {
    Msg::Server(ClientEvent::Unknown(u))
}

fn screen(m: &mut Model) -> String {
    buffer_text(&render(m)).join("\n")
}

fn row(pid: u32, folder: &str) -> ServerRow {
    ServerRow {
        instance: ServerInstance::new(pid, u64::from(pid)),
        age_secs: 42,
        server: "oxilean-lsp 0.1.7".to_string(),
        workspace_folders: vec![format!("file://{folder}")],
        file_uri: Some(format!("file://{folder}/Main.lean")),
        editor: Some("neovim".to_string()),
        endpoint: "unix:/x".to_string(),
    }
}

#[test]
fn unknown_parts_are_named_once() {
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(PROTOCOL_VERSION))),
    );
    let progress = Unknown::MessageType("progress".to_string());
    update(&mut m, unknown(progress.clone()));
    assert_eq!(
        m.flash.as_deref(),
        Some("newer server: message `progress` ignored")
    );
    assert!(screen(&mut m).contains("newer server: message `progress` ignored"));
    m.flash = None;
    update(&mut m, unknown(progress));
    assert_eq!(m.flash, None, "the same unknown part was named twice");
    let value = Unknown::Value {
        path: "snapshot.block.status".to_string(),
        value: "refuted".to_string(),
    };
    update(&mut m, unknown(value));
    assert!(m
        .flash
        .as_deref()
        .is_some_and(|f| f.contains("`snapshot.block.status` value `refuted` shown as unknown")));
    assert!(m.running, "an unknown part made the client quit");
}

#[test]
fn another_protocol_version_shows_only_errors() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(PROTOCOL_VERSION + 1))),
    );
    assert_eq!(m.incompatible, Some(PROTOCOL_VERSION + 1));
    let stream = load_stream("fail_mid");
    feed(&mut m, &stream[1..]);
    assert!(
        m.snapshot.is_none(),
        "a snapshot of another protocol version was shown"
    );
    assert!(m
        .server_error
        .as_deref()
        .is_some_and(|e| e.contains("nothing it sends is shown")));
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(ServerMessage::Error {
            message: "boom".to_string(),
        })),
    );
    assert_eq!(m.server_error.as_deref(), Some("boom"));
    // A server of this version again: shown.
    update(
        &mut m,
        Msg::Server(ClientEvent::Message(connected(PROTOCOL_VERSION))),
    );
    assert_eq!(m.incompatible, None);
    feed(&mut m, &stream[1..]);
    assert!(m.snapshot.is_some());
}

#[test]
fn the_selector_lists_and_picks_servers() {
    let mut m = attach_model();
    let rows = vec![row(11, "/w/b"), row(10, "/w/a")];
    update(
        &mut m,
        Msg::Link(LinkEvent::Servers {
            rows: rows.clone(),
            why: "several live servers".to_string(),
            requested: false,
        }),
    );
    assert!(matches!(m.overlay, Some(Overlay::Servers { .. })));
    let text = screen(&mut m);
    for needle in [
        "Language servers",
        "/w/b",
        "/w/a",
        "Main.lean",
        "neovim",
        "11",
        "42s",
    ] {
        assert!(text.contains(needle), "{needle} missing:\n{text}");
    }
    let e = press(&mut m, &["j", "Enter"]);
    assert!(e.contains(&Effect::PickServer(rows[1].instance)), "{e:?}");
    assert!(m.overlay.is_none());
    // `s` asks the link for the list while attached.
    let e = press(&mut m, &["s"]);
    assert!(e.contains(&Effect::ListServers), "{e:?}");
}

#[test]
fn switching_servers_clears_the_old_view() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(&mut m, Msg::Link(LinkEvent::Following(row(10, "/w/a"))));
    feed(&mut m, &load_stream("fail_mid"));
    assert!(m.snapshot.is_some());
    assert!(screen(&mut m).contains("server pid 10"));
    update(&mut m, Msg::Link(LinkEvent::Following(row(11, "/w/b"))));
    assert!(m.snapshot.is_none(), "the old server's view stayed");
    assert_eq!(m.followed.as_ref().map(ServerRow::pid), Some(11));
}

#[test]
fn after_a_lost_server_another_workspace_does_not_keep_the_old_view() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = attach_model();
    update(&mut m, Msg::Link(LinkEvent::Following(row(10, "/w/a"))));
    feed(&mut m, &load_stream("fail_mid"));
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    assert!(m.snapshot.is_some(), "the last view stays while waiting");
    // A new server of the same workspace (the reconnect): the last view stays until it sends.
    update(&mut m, Msg::Link(LinkEvent::Following(row(12, "/w/a"))));
    assert!(
        m.snapshot.is_some(),
        "a same-workspace reconnect dropped the last view"
    );
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    // The user picks a server of another workspace: the old view goes.
    update(&mut m, Msg::Link(LinkEvent::Following(row(11, "/w/b"))));
    assert!(
        m.snapshot.is_none(),
        "another workspace's server showed the old view"
    );
}

#[test]
fn waiting_is_in_the_status_bar() {
    let mut m = attach_model();
    update(
        &mut m,
        Msg::Link(LinkEvent::Waiting {
            attempt: 3,
            text: "the server for /w/a ended; waiting for a new `oxilean lsp` on /w/a".to_string(),
        }),
    );
    m.flash = None;
    let text = screen(&mut m);
    assert!(
        text.contains("waiting for a new `oxilean lsp` on /w/a"),
        "{text}"
    );
}
