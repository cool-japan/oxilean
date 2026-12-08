//! The file session: re-elaboration on change (debounced), the last elaboration kept while the
//! file is unreadable, snapshots for any cursor, and the session thread's messages.

mod common;

use oxilean_infoview::protocol::{CursorSource, Position, ProofState, ServerMessage};
use oxilean_infoview::session::{
    FileSession, PollOutcome, SessionEvent, SessionOptions, SessionThread,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const V1: &str = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
const V2: &str = "theorem t (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  exact hp\n  exact hq\n";

fn scratch_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oxiv-session-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        panic!("{}: {e}", dir.display());
    }
    let path = dir.join("Test.lean");
    if let Err(e) = std::fs::write(&path, text) {
        panic!("{}: {e}", path.display());
    }
    path
}

fn options(debounce_ms: u64) -> SessionOptions {
    SessionOptions {
        frontend: common::options(),
        debounce: Duration::from_millis(debounce_ms),
        poll_interval: Duration::from_millis(20),
        ..SessionOptions::default()
    }
}

fn goals_at(session: &FileSession, line: u32, character: u32) -> Vec<String> {
    session
        .snapshot(Position::lsp(line, character))
        .shown_goals()
        .iter()
        .map(|g| g.target.clone())
        .collect()
}

#[test]
fn reelaborates_after_the_debounce() {
    let path = scratch_file("debounce", V1);
    let mut s = match FileSession::open(&path, options(100)) {
        Ok(s) => s,
        Err(e) => panic!("{e}"),
    };
    assert_eq!(s.generation(), 1);
    assert_eq!(goals_at(&s, 1, 2), vec!["p".to_string()]);
    let t0 = Instant::now();
    assert_eq!(s.poll_at(t0), PollOutcome::Unchanged);
    if let Err(e) = std::fs::write(&path, V2) {
        panic!("{e}");
    }
    // Changed, but not yet stable for the debounce time.
    assert_eq!(s.poll_at(t0), PollOutcome::Pending);
    assert_eq!(
        s.poll_at(t0 + Duration::from_millis(50)),
        PollOutcome::Pending
    );
    assert_eq!(s.generation(), 1, "elaborated before the debounce ran out");
    assert_eq!(
        s.poll_at(t0 + Duration::from_millis(150)),
        PollOutcome::Reelaborated(2)
    );
    assert_eq!(goals_at(&s, 1, 2), vec!["p ∧ q".to_string()]);
    let snap = s.snapshot(Position::lsp(2, 2));
    assert_eq!(snap.generation, 2);
    assert!(snap
        .uri
        .as_deref()
        .is_some_and(|u| u.starts_with("file:///") && u.ends_with("/Test.lean")));
    // Another text of the same length: elaborated again (the size alone does not decide).
    let same_len = V2.replace("hq\n", "hq ");
    if let Err(e) = std::fs::write(&path, &same_len) {
        panic!("{e}");
    }
    let t1 = Instant::now();
    let first = s.poll_at(t1);
    assert!(matches!(first, PollOutcome::Pending), "{first:?}");
    assert_eq!(
        s.poll_at(t1 + Duration::from_millis(150)),
        PollOutcome::Reelaborated(3)
    );
    // The same text written again (a touch): no new elaboration.
    if let Err(e) = std::fs::write(&path, &same_len) {
        panic!("{e}");
    }
    let t2 = Instant::now();
    let first = s.poll_at(t2);
    assert!(
        matches!(first, PollOutcome::Pending | PollOutcome::Unchanged),
        "{first:?}"
    );
    assert_eq!(
        s.poll_at(t2 + Duration::from_millis(150)),
        PollOutcome::Unchanged
    );
    assert_eq!(s.generation(), 3);
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
}

#[test]
fn keeps_the_last_elaboration_while_the_file_is_missing() {
    let path = scratch_file("missing", V1);
    let mut s = match FileSession::open(&path, options(0)) {
        Ok(s) => s,
        Err(e) => panic!("{e}"),
    };
    if let Err(e) = std::fs::remove_file(&path) {
        panic!("{e}");
    }
    let first = s.poll();
    assert!(matches!(first, PollOutcome::Error(_)), "{first:?}");
    // Reported once, not on every poll.
    assert_eq!(s.poll(), PollOutcome::Unchanged);
    assert_eq!(s.generation(), 1);
    assert_eq!(goals_at(&s, 1, 2), vec!["p".to_string()]);
    if let Err(e) = std::fs::write(&path, V2) {
        panic!("{e}");
    }
    assert_eq!(s.poll(), PollOutcome::Reelaborated(2));
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
}

#[test]
fn editor_buffer_session() {
    let mut s = FileSession::from_source("file:///work/Buffer.lean", V1, options(0));
    assert_eq!(s.poll(), PollOutcome::Unchanged);
    assert_eq!(s.set_source(V1), 1, "the same text elaborated again");
    assert_eq!(s.set_source(V2), 2);
    assert_eq!(goals_at(&s, 1, 2), vec!["p ∧ q".to_string()]);
    match s.diagnostics_message() {
        ServerMessage::Diagnostics {
            uri, generation, ..
        } => {
            assert_eq!(uri, "file:///work/Buffer.lean");
            assert_eq!(generation, 2);
        }
        other => panic!("{other:?}"),
    }
}

fn next_message(t: &SessionThread) -> ServerMessage {
    match t.events().recv_timeout(Duration::from_secs(20)) {
        Ok(SessionEvent::Message(m)) => m,
        Err(e) => panic!("no session event: {e}"),
    }
}

#[test]
fn session_thread_follows_file_and_cursor() {
    let path = scratch_file("thread", V1);
    let t = match SessionThread::spawn(&path, options(40), Position::lsp(1, 2)) {
        Ok(t) => t,
        Err(e) => panic!("{e}"),
    };
    assert!(matches!(
        next_message(&t),
        ServerMessage::Diagnostics { generation: 1, .. }
    ));
    match next_message(&t) {
        ServerMessage::Snapshot(s) => {
            assert_eq!(s.generation, 1);
            assert!(matches!(
                s.block.as_ref().map(|b| &b.proof),
                Some(ProofState::Traced { .. })
            ));
        }
        other => panic!("{other:?}"),
    }
    t.set_cursor(Position::lsp(0, 0), CursorSource::Keyboard);
    assert!(matches!(
        next_message(&t),
        ServerMessage::Cursor {
            source: CursorSource::Keyboard,
            ..
        }
    ));
    assert!(matches!(next_message(&t), ServerMessage::Snapshot(_)));
    if let Err(e) = std::fs::write(&path, V2) {
        panic!("{e}");
    }
    assert!(matches!(
        next_message(&t),
        ServerMessage::Diagnostics { generation: 2, .. }
    ));
    match next_message(&t) {
        ServerMessage::Snapshot(s) => assert_eq!(s.generation, 2),
        other => panic!("{other:?}"),
    }
    t.shutdown();
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
}

#[test]
fn session_thread_refuses_a_missing_file() {
    let path = std::env::temp_dir().join(format!("oxiv-none-{}/Nope.lean", std::process::id()));
    assert!(SessionThread::spawn(&path, options(0), Position::lsp(0, 0)).is_err());
}
