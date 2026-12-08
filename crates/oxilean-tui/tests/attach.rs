//! `--attach` against a real hub over TCP (2a's transport): discovery, `Connected`, the
//! state replayed on `Ready`, `Navigate` and `SetCursor` reaching the server, a server that
//! stops (the TUI waits for a server of the same workspace and says so) and one that comes back
//! (the TUI reconnects by itself). Every file lives below `std::env::temp_dir()`.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, Mode, Position, ServerInfo, ServerInstance, ServerMessage,
};
use oxilean_infoview::transport::{
    listen_tcp, ClientEvent, DiscoveryRecord, Hub, HubConfig, Incoming,
};
use oxilean_tui::app::cli::AttachTarget;
use oxilean_tui::app::link::start_attach;
use oxilean_tui::app::source::Backend;
use oxilean_tui::message::{Effect, LinkEvent, Msg};
use oxilean_tui::model::{Connection, Model, Source};
use oxilean_tui::update::update;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("oxilean-tui-attach-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn server_info() -> ServerInfo {
    ServerInfo::new("fake-lsp".to_string(), "test".to_string())
}

/// A server process of the test (a made-up process id: the record and `Connected` name the
/// same instance, which is all the handshake compares).
fn instance(n: u32) -> ServerInstance {
    ServerInstance::new(990_000 + n, 1_000 + u64::from(n))
}

fn hub(instance: ServerInstance) -> (Hub, Receiver<Incoming>) {
    let mut config = HubConfig::new(server_info(), Mode::Lsp);
    config.file_uri = Some("file:///fixtures/s10_fail_mid.lean".to_string());
    config.editor = Some("neovim".to_string());
    config.instance = Some(instance);
    Hub::new(config)
}

/// Feeds the TUI's messages into `model` (as the event loop does) until `done` holds; the
/// effects are carried out against `backend`.
fn pump(
    model: &mut Model,
    rx: &Receiver<Msg>,
    backend: &Backend,
    done: impl Fn(&Model, &Msg) -> bool,
) -> Msg {
    let start = Instant::now();
    loop {
        let left = WAIT
            .checked_sub(start.elapsed())
            .unwrap_or_else(|| panic!("timed out; connection {:?}", model.connection));
        let msg = match rx.recv_timeout(left) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => {
                panic!("timed out; connection {:?}", model.connection)
            }
            Err(RecvTimeoutError::Disconnected) => panic!("the link stopped"),
        };
        let copy = msg.clone();
        for e in update(model, msg) {
            match e {
                Effect::Send(m) => backend.send(m),
                Effect::MoveCursor {
                    uri,
                    position,
                    source,
                } => backend.move_cursor(uri, position, source),
                Effect::ListServers => backend.list_servers(),
                Effect::PickServer(i) => backend.pick_server(i),
                Effect::Copy(_) | Effect::Quit => {}
            }
        }
        if done(model, &copy) {
            return copy;
        }
    }
}

fn incoming(rx: &Receiver<Incoming>, want: impl Fn(&ClientMessage) -> bool) -> ClientMessage {
    let start = Instant::now();
    loop {
        let left = WAIT
            .checked_sub(start.elapsed())
            .unwrap_or_else(|| panic!("no such client message"));
        match rx.recv_timeout(left) {
            Ok(i) if want(&i.message) => return i.message,
            Ok(_) => {}
            Err(e) => panic!("no such client message: {e}"),
        }
    }
}

#[test]
fn attach_follows_reconnects_and_navigates() {
    if crate::data_gate::absent() {
        return;
    }
    let dir = temp_dir("discovery");
    let first = instance(1);
    let (hub, from_tui) = hub(first);
    // The state the server has before the TUI comes: a cursor and its snapshot.
    let stream = support::load_stream("fail_mid");
    for m in &stream[1..4] {
        hub.broadcast(m.clone());
    }
    let mut listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("listen: {e}"));
    let record = DiscoveryRecord::new(
        server_info(),
        first,
        Vec::new(),
        listener.endpoint().clone(),
    );
    listener
        .publish(&dir, &record)
        .unwrap_or_else(|e| panic!("publish: {e}"));

    let (tx, rx) = std::sync::mpsc::channel();
    let backend =
        start_attach(AttachTarget::discovery(dir.clone()), tx).unwrap_or_else(|e| panic!("{e}"));
    let mut model = Model::new(
        Source::Attach {
            endpoint: dir.display().to_string(),
        },
        (140, 45),
    );
    // Connected → Ready → the hub replays the cursor and the snapshot.
    pump(&mut model, &rx, &backend, |m, _| m.snapshot.is_some());
    assert!(
        matches!(&model.connection, Connection::Connected { editor: Some(e), .. } if e == "neovim")
    );
    assert!(model.is_lsp());
    assert!(model.traced().is_some());

    // g: the editor is asked to show the selection.
    let effects = support::press(&mut model, &["g"]);
    for e in effects {
        if let Effect::Send(m) = e {
            backend.send(m);
        }
    }
    let nav = incoming(&from_tui, |m| matches!(m, ClientMessage::Navigate { .. }));
    let ClientMessage::Navigate { uri, .. } = nav else {
        panic!("{nav:?}");
    };
    assert_eq!(uri, "file:///fixtures/s10_fail_mid.lean");

    // n: a cursor move of the TUI becomes SetCursor.
    let effects = support::press(&mut model, &["n"]);
    for e in effects {
        if let Effect::MoveCursor {
            uri,
            position,
            source,
        } = e
        {
            backend.move_cursor(uri, position, source);
        }
    }
    incoming(&from_tui, |m| matches!(m, ClientMessage::SetCursor { .. }));

    // The editor moves: the server's cursor and snapshot are shown.
    hub.broadcast(ServerMessage::Cursor {
        uri: "file:///fixtures/s10_fail_mid.lean".to_string(),
        position: Position::lsp(10, 4),
        source: CursorSource::Editor,
    });
    hub.broadcast(stream[7].clone());
    let seq = model.snapshot_seq;
    pump(&mut model, &rx, &backend, |m, _| m.snapshot_seq > seq);
    assert!(
        model.traced().is_none(),
        "the not-reached declaration has no trace"
    );

    // The server stops: the view stays, the link waits for a server of the same workspace.
    listener.shutdown();
    pump(&mut model, &rx, &backend, |m, _| {
        matches!(m.connection, Connection::Lost { .. })
    });
    assert!(model.snapshot.is_some(), "the last view stays");
    pump(&mut model, &rx, &backend, |_, msg| {
        matches!(msg, Msg::Link(LinkEvent::Waiting { .. }))
    });
    assert!(
        model
            .link_note
            .as_deref()
            .is_some_and(|n| n.contains("waiting for a new `oxilean lsp`")),
        "{:?}",
        model.link_note
    );

    // A new server process of the same (empty) workspace comes up on another port: the link
    // finds its record and reconnects.
    let second = instance(2);
    let (hub2, _from_tui2) = self::hub(second);
    for m in &stream[1..4] {
        hub2.broadcast(m.clone());
    }
    hub2.broadcast(ServerMessage::Cursor {
        uri: "file:///fixtures/s10_fail_mid.lean".to_string(),
        position: Position::lsp(10, 4),
        source: CursorSource::Editor,
    });
    hub2.broadcast(stream[7].clone());
    let hub = hub2;
    let mut listener2 = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("listen: {e}"));
    let record2 = DiscoveryRecord::new(
        server_info(),
        second,
        Vec::new(),
        listener2.endpoint().clone(),
    );
    listener2
        .publish(&dir, &record2)
        .unwrap_or_else(|e| panic!("publish: {e}"));
    pump(&mut model, &rx, &backend, |m, _| {
        matches!(m.connection, Connection::Connected { .. })
    });
    // Ready again on the new connection: the hub replays its state (the snapshot of 10:4).
    let seq = model.snapshot_seq;
    pump(&mut model, &rx, &backend, |m, _| m.snapshot_seq > seq);
    listener2.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn attach_without_a_server_keeps_searching_with_the_reason() {
    let dir = temp_dir("none");
    let (tx, rx) = std::sync::mpsc::channel();
    let backend =
        start_attach(AttachTarget::discovery(dir.clone()), tx).unwrap_or_else(|e| panic!("{e}"));
    let mut model = Model::new(
        Source::Attach {
            endpoint: dir.display().to_string(),
        },
        (140, 45),
    );
    let first = pump(&mut model, &rx, &backend, |_, m| matches!(m, Msg::Link(_)));
    let Msg::Link(LinkEvent::Waiting { attempt, text }) = first else {
        panic!("{first:?}");
    };
    assert_eq!(attempt, 1);
    assert!(text.contains("no infoview server"), "{text}");
    // The second check comes about a second later.
    let second = pump(&mut model, &rx, &backend, |_, m| matches!(m, Msg::Link(_)));
    assert!(matches!(
        second,
        Msg::Link(LinkEvent::Waiting { attempt: 2, .. })
    ));
    assert!(matches!(
        model.connection,
        Connection::Searching { attempt: 2, .. }
    ));
    // The hint names the reason.
    let text = support::buffer_text(&support::render(&mut model)).join("\n");
    assert!(text.contains("no infoview server"), "{text}");
    drop(backend);
    let _ = ClientEvent::Disconnected;
}
