//! Tests of the runner's loop (GK-B11, GK-m04): a failing input source and a panic notice end
//! the loop instead of spinning; a missing terminal is refused before the screen is touched.

use super::*;
use crate::model::Model;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn model() -> Model {
    Model::new(
        Source::Standalone {
            file: "a.lean".to_string(),
        },
        (80, 24),
    )
}

#[test]
fn a_failing_input_source_ends_the_loop() {
    let (tx, rx) = mpsc::channel();
    let mut reads = 0u32;
    // The reader of a stdin that is not a terminal: every read fails.
    input_loop(
        || {
            reads += 1;
            Err(io::Error::other("not a terminal"))
        },
        &tx,
    );
    assert_eq!(reads, 1, "a failed read must not be retried");
    drop(tx);
    let mut m = model();
    let mut draws = 0u32;
    let start = Instant::now();
    let result = pump(
        &mut m,
        &rx,
        |_| {},
        |_| {
            draws += 1;
            Ok(())
        },
    );
    assert!(start.elapsed() < Duration::from_secs(1));
    let err = result.expect_err("the loop must report why it ended");
    assert!(err.contains("terminal input failed"), "{err}");
    assert!(!m.running);
    assert_eq!(draws, 0, "nothing is drawn after the stop");
}

#[test]
fn a_stop_message_ends_the_loop_among_others() {
    let (tx, rx) = mpsc::channel();
    tx.send(Msg::Note("one".into())).expect("send");
    tx.send(Msg::Stop("ended by SIGTERM".into())).expect("send");
    tx.send(Msg::Note("never handled".into())).expect("send");
    let mut m = model();
    let mut draws = 0u32;
    let result = pump(
        &mut m,
        &rx,
        |_| {},
        |_| {
            draws += 1;
            Ok(())
        },
    );
    assert_eq!(result, Err("ended by SIGTERM".to_string()));
    assert_eq!(draws, 1);
    assert_eq!(m.flash.as_deref(), Some("one"));
}

#[test]
fn a_panic_notice_reaches_the_loop() {
    let (tx, rx) = mpsc::channel();
    terminal::set_panic_notifier(tx);
    terminal::notify_panic("boom");
    let mut m = model();
    let result = pump(&mut m, &rx, |_| {}, |_| Ok(()));
    let err = result.expect_err("a panic ends the loop");
    assert!(err.contains("a thread panicked: boom"), "{err}");
}

#[test]
fn the_loop_ends_when_every_sender_is_gone() {
    let (tx, rx) = mpsc::channel::<Msg>();
    drop(tx);
    let mut m = model();
    assert_eq!(pump(&mut m, &rx, |_| {}, |_| Ok(())), Ok(()));
}

#[test]
fn a_missing_terminal_is_refused() {
    assert_eq!(require_terminal(true, true), Ok(()));
    let e = require_terminal(false, true).expect_err("stdin");
    assert!(e.contains("standard input is not a terminal"), "{e}");
    let e = require_terminal(true, false).expect_err("stdout");
    assert!(e.contains("standard output is not a terminal"), "{e}");
}

/// GK-m04: the cursor-file watcher ends on shutdown even when the file never changes: the
/// standalone source sets the flag when it ends, and the watcher stops at its next poll.
#[test]
fn the_cursor_file_watcher_ends_on_shutdown() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("oxilean-tui-watch-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let cf = dir.join("cursor.txt");
    let target = dir.join("a.lean");
    let _ = std::fs::write(&target, "theorem t : True := trivial\n");
    let _ = std::fs::write(&cf, format!("{}:1:1\n", target.display()));
    let (tx, _rx) = mpsc::channel();
    let (app, _app_rx) = mpsc::channel();
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    let handle = std::thread::spawn(move || {
        source::watch_cursor_file(&cf, &target, &tx, &app, &flag);
    });
    // It keeps watching while nothing stops it.
    std::thread::sleep(source::CURSOR_FILE_POLL * 3);
    assert!(!handle.is_finished(), "the watcher ended on its own");
    stopped.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while !handle.is_finished() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        handle.is_finished(),
        "the watcher did not end after shutdown"
    );
    let _ = handle.join();
    let _ = std::fs::remove_dir_all(&dir);
}
