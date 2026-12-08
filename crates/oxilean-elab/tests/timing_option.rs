//! Gate: with `FrontendOptions::timing` off, nothing is timed — no step, declaration or file
//! carries a time (the stopwatches never start, so no clock is read); with it on, the steps are
//! timed (except on `wasm32`, which has no clock).
//!
//! Planted fault: `TraceFault::TimingIgnoresOption` (the steps time themselves anyway) breaks
//! `timing_off_times_nothing`.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_elab::tactic::trace::{with_fault, TraceFault};

const SRC: &str = "theorem t (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  · exact hp\n  · exact hq\n\nexample (p : Prop) : p → p := by\n  intro h; exact h\n";

fn run(timing: bool) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.timing = timing;
    elaborate_source(SRC, &mut env, &opts)
}

/// Every time the run carries: the file's, each declaration's, each step's.
fn times(file: &FileElab) -> (usize, usize) {
    let mut timed = 0;
    let mut steps = 0;
    timed += usize::from(file.elapsed.is_some());
    for d in &file.decls {
        timed += usize::from(d.elapsed.is_some());
        for s in d.trace.iter().flat_map(|t| &t.steps) {
            steps += 1;
            timed += usize::from(s.elapsed.is_some());
        }
    }
    (timed, steps)
}

fn timing_off_violations() -> Vec<String> {
    let file = run(false);
    let (timed, steps) = times(&file);
    let mut out = Vec::new();
    if steps == 0 {
        out.push("no traced steps".to_string());
    }
    if timed != 0 {
        out.push(format!("{timed} times recorded with timing off"));
    }
    out
}

#[test]
fn timing_off_times_nothing() {
    let v = timing_off_violations();
    assert!(v.is_empty(), "{v:?}");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn timing_on_times_the_steps() {
    let file = run(true);
    let (timed, steps) = times(&file);
    assert!(steps > 0);
    assert!(timed > steps, "{timed} times for {steps} steps");
}

#[test]
fn fault_timing_ignores_option_is_caught() {
    let v = with_fault(TraceFault::TimingIgnoresOption, timing_off_violations);
    assert!(
        v.iter()
            .any(|x| x.contains("times recorded with timing off")),
        "{v:?}"
    );
}
