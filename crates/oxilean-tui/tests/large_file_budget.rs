//! Time and memory budget on a large file (GK-T01).
//!
//! The first verification ran the TUI on `v18_big`, a generated file of about 2,000 lines with 180
//! declarations (150 indices, five templates: `∧` with nested bullets, an implication chain, `∨`
//! by cases, nested `have … := by`, and a `match` definition with an `↔` proof), whose real-Lean
//! records (6 MB) are not stored. It measured, in a release build: first screen 0.091 s, a snapshot
//! at any position at most 8.9 ms, a cursor move at most 37 ms, a peak RSS of 48 MB.
//!
//! This test generates a file of the same shape and asserts the budget the verification set: the
//! first screen (elaboration, the snapshot at the cursor, one frame drawn) in under 1 s, every
//! snapshot in under 50 ms. Those budgets hold for an optimised build (`cargo nextest run
//! --release`). The default test profile is unoptimised and runs about 25 times slower (first
//! screen 2.25 s measured on the verification machine, against 0.091 s in release), and nextest
//! runs other tests beside it, so there the budgets are multiplied by [`UNOPTIMISED_FACTOR`]: the
//! gate still catches a slowdown of an order of magnitude in the default run. Memory: the growth of
//! the process's resident set while the session is built and every snapshot is taken stays under
//! [`RSS_GROWTH_BUDGET_KB`] (read with `ps`, so on Unix only; elsewhere that part is skipped with a
//! message).

mod support;

use oxilean_infoview::protocol::{CursorSource, Position, ServerMessage};
use oxilean_infoview::session::{FileSession, SessionOptions};
use std::time::{Duration, Instant};
use support::{feed, model, render};

/// The first screen: elaboration, the snapshot at the cursor and one drawn frame (optimised build).
const FIRST_SCREEN_BUDGET: Duration = Duration::from_secs(1);
/// One snapshot at a cursor position (optimised build).
const SNAPSHOT_BUDGET: Duration = Duration::from_millis(50);
/// The budgets' factor in an unoptimised build (`debug_assertions` on: the default test profile).
const UNOPTIMISED_FACTOR: u32 = 8;

/// `budget`, multiplied by [`UNOPTIMISED_FACTOR`] in an unoptimised build.
fn scaled(budget: Duration) -> Duration {
    if cfg!(debug_assertions) {
        budget * UNOPTIMISED_FACTOR
    } else {
        budget
    }
}
/// Growth of the resident set while the session is built and every snapshot is taken (KiB).
const RSS_GROWTH_BUDGET_KB: u64 = 64 * 1024;

const DOC: &str =
    "generated declaration,\n    kept small and logic only;\n    part of the size test. -/\n";

/// A file of the shape of `v18_big`: 150 indices, the five templates in turn.
fn big_source() -> String {
    let mut s = String::from(
        "-- About 2,000 lines with 150 declarations (generated, logic only plus some Nat).\n\n",
    );
    for i in 0..150 {
        let mut decl = |kind: &str, body: &str| {
            s.push_str(&format!(
                "/-- `big_{kind}_{i}`: {DOC}{}\n",
                body.replace("{i}", &i.to_string())
            ));
        };
        match i % 5 {
            0 => decl(
                "and",
                "theorem big_and_{i} (a b c d : Prop) (ha : a) (hb : b) (hc : c) (hd : d) :\n    \
                 (a ∧ b) ∧ (c ∧ d) := by\n  constructor\n  · constructor\n    · exact ha\n    \
                 · exact hb\n  · constructor\n    · exact hc\n    · exact hd\n",
            ),
            1 => decl(
                "imp",
                "theorem big_imp_{i} (p q r s : Prop) (h1 : p → q) (h2 : q → r) (h3 : r → s) : \
                 p → s := by\n  intro hp\n  apply h3\n  apply h2\n  apply h1\n  exact hp\n",
            ),
            2 => decl(
                "or",
                "theorem big_or_{i} (p q : Prop) (h : p ∨ q) : q ∨ p := by\n  cases h with\n  \
                 | inl hp =>\n    right\n    exact hp\n  | inr hq =>\n    left\n    exact hq\n",
            ),
            3 => decl(
                "have",
                "theorem big_have_{i} (p q r : Prop) (hp : p) (hpq : p → q) (hqr : q → r) : \
                 r ∧ p := by\n  have hq : q := by\n    apply hpq\n    exact hp\n  have hr : r := by\n    \
                 exact hqr hq\n  constructor\n  · exact hr\n  · exact hp\n",
            ),
            _ => {
                decl(
                    "fn",
                    "def big_fn_{i} (x y : Nat) : Nat :=\n  match x with\n  | 0 => y\n  \
                     | n + 1 => n + y + {i}\n",
                );
                decl(
                    "iff",
                    "theorem big_iff_{i} (p q : Prop) (h : p ↔ q) : q ↔ p := by\n  constructor\n  \
                     · intro hq\n    exact h.mpr hq\n  · intro hp\n    exact h.mp hp\n",
                );
            }
        }
    }
    s
}

/// The resident set of this process in KiB (`ps`, Unix), or `None` where it cannot be read.
fn rss_kb() -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[test]
fn a_file_of_the_v18_shape_stays_within_the_time_and_memory_budget() {
    let src = big_source();
    let lines = src.lines().count();
    let decls = src.matches("\ntheorem ").count() + src.matches("\ndef ").count();
    assert!(
        (1_900..=2_100).contains(&lines) && decls == 180,
        "the generated file must have the shape of v18 (about 2,000 lines, 180 declarations): \
         {lines} lines, {decls} declarations"
    );
    let rss_before = rss_kb();

    // First screen: elaborate, snapshot at line 1000, draw one frame.
    let uri = "file:///big/v18_shape.lean".to_string();
    let started = Instant::now();
    let mut opts = SessionOptions::default();
    opts.frontend.timing = false;
    let session = FileSession::from_source(uri.clone(), src.clone(), opts);
    let cursor = Position::lsp(999, 4);
    let snap = session.snapshot(cursor);
    let mut m = model();
    feed(
        &mut m,
        &[
            session.diagnostics_message(),
            ServerMessage::Cursor {
                uri: uri.clone(),
                position: snap.position,
                source: CursorSource::Keyboard,
            },
            ServerMessage::Snapshot(Box::new(snap)),
        ],
    );
    let _ = render(&mut m);
    let first_screen = started.elapsed();
    eprintln!("first screen: {first_screen:?} ({lines} lines, {decls} declarations)");
    assert!(
        first_screen < scaled(FIRST_SCREEN_BUDGET),
        "first screen took {first_screen:?}, budget {:?}",
        scaled(FIRST_SCREEN_BUDGET)
    );
    let traced = session
        .file()
        .decls
        .iter()
        .filter(|d| d.trace.is_some())
        .count();
    assert!(
        traced >= 140,
        "the tactic proofs of the generated file must be traced (else the budget measures nothing): \
         {traced} traced declarations"
    );

    // Every snapshot: at the start and at column 4 of every line.
    let mut worst = Duration::ZERO;
    let mut worst_at = (0, 0);
    let mut count = 0usize;
    for line in 0..lines as u32 {
        for character in [0u32, 4] {
            let t = Instant::now();
            let s = session.snapshot(Position::lsp(line, character));
            let took = t.elapsed();
            count += 1;
            if took > worst {
                worst = took;
                worst_at = (line, character);
            }
            drop(s);
        }
    }
    eprintln!("{count} snapshots, slowest {worst:?} at {worst_at:?}");
    assert!(
        worst < scaled(SNAPSHOT_BUDGET),
        "the snapshot at {worst_at:?} took {worst:?}, budget {:?}",
        scaled(SNAPSHOT_BUDGET)
    );

    match (rss_before, rss_kb()) {
        (Some(before), Some(after)) => {
            let growth = after.saturating_sub(before);
            eprintln!("resident set: {before} KiB -> {after} KiB (+{growth} KiB)");
            assert!(
                growth < RSS_GROWTH_BUDGET_KB,
                "the resident set grew by {growth} KiB, budget {RSS_GROWTH_BUDGET_KB} KiB"
            );
        }
        _ => eprintln!("resident set not readable with `ps` on this platform: memory part skipped"),
    }
}
