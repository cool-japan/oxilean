//! The strength of the engine's functions (decision O2 of the landing of wave
//! E1): `verify_stream` and `verify_stream_inspect` take no strength and hold
//! the records of the constants the kernel makes itself at `Sharing::Eqv`, the
//! strength of a file LeanExport writes and of Lean's own replay;
//! `verify_stream_inspect_with` takes the strength. The committed fixture
//! `QuotPartialApp` verifies in full at `eqv` and loses 27 declarations at
//! `equal` (its `Quot` record names an arrow binder after another eqv-equal
//! occurrence).

use std::io::Cursor;
use std::path::Path;

use oxilean_export::Sharing;
use oxilean_verify::engine::verify_stream_inspect_with;
use oxilean_verify::{verify_stream, verify_stream_inspect, Summary, VerifyOptions, VERSION};

fn quot_partial_app() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/lean4export/QuotPartialApp.ndjson");
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Run `f` on a thread with a large stack, as the command-line tool does.
fn on_a_large_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(f)
        .unwrap_or_else(|e| panic!("cannot start the test thread: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the test thread panicked"))
}

fn buckets(s: &Summary) -> (usize, usize, usize) {
    (s.verified, s.unsupported, s.rejected)
}

#[test]
fn verify_stream_holds_a_leanexport_file_at_eqv() {
    let summary = on_a_large_stack(|| {
        verify_stream(
            Cursor::new(quot_partial_app()),
            VERSION,
            VerifyOptions::default(),
            |_event| {},
        )
        .unwrap_or_else(|e| panic!("the fixture is readable: {e}"))
        .summary
    });
    assert_eq!(buckets(&summary), (66, 0, 0));
}

#[test]
fn verify_stream_inspect_holds_a_leanexport_file_at_eqv() {
    let summary = on_a_large_stack(|| {
        verify_stream_inspect(
            Cursor::new(quot_partial_app()),
            VERSION,
            VerifyOptions::default(),
            |_decl, _event| {},
        )
        .unwrap_or_else(|e| panic!("the fixture is readable: {e}"))
        .summary
    });
    assert_eq!(buckets(&summary), (66, 0, 0));
}

#[test]
fn the_with_form_states_the_strength() {
    let at = |sharing: Sharing| {
        on_a_large_stack(move || {
            verify_stream_inspect_with(
                Cursor::new(quot_partial_app()),
                VERSION,
                VerifyOptions::default(),
                sharing,
                |_decl, _event| {},
            )
            .unwrap_or_else(|e| panic!("the fixture is readable: {e}"))
            .summary
        })
    };
    assert_eq!(buckets(&at(Sharing::Eqv)), (66, 0, 0));
    assert_eq!(buckets(&at(Sharing::Equal)), (39, 0, 27));
}
