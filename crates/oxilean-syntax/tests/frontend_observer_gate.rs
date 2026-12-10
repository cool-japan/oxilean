//! **G-OBS** (W11 S2b): the observer path of mode N gives the same registrations as the
//! wrapper path on every command of the command census (2,933 commands of tasks 4.1 to 4.5,
//! the five `owned-<task>.tsv` lists of `OXILEAN_COMMAND_CENSUS`).
//!
//! The wrapper path is the one `tests/command_all_gate.rs` measures against Lean's records (every
//! census command equal in every field): `Registry::all_with_parser` handles the whole command,
//! the wrappers (`… in`, `with_weak_namespace`, `scoped[NS]`) included. The observer path is
//! mode N's: the context tracker elaborates the command (`ContextTracker::elaborate_with`,
//! Lean's order of scopes, `expandNamespacedDeclaration` included) and every leaf it reports
//! is handled by its own handler in the leaf's scope. The two outcomes (label, parser
//! registrations, categories, in order) must be equal; local registrations the observer path
//! removes again within the command (a level that delimits local entries ends with it: the
//! section of `… in`) are counted, not compared (the wrapper path reports them, Lean drops
//! them at the section's end).
//!
//! Variables: `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT`, `MATHLIB4_ROOT`,
//! `OXILEAN_SYNTAX_OUT` (output under `command/`), `OXILEAN_COMMAND_CENSUS`.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use gold::gates::setup;
use gold::table::{write_list, Table};
use oxilean_syntax::command::Registry;
use pass::{run_pass, CmdPlant, ObserverTally, PassSpec, PdefSpec};
use std::cell::RefCell;
use std::collections::HashSet;

/// The census lists and their sizes (`tests/command_all_gate.rs`, `TASKS`).
const TASKS: [(&str, u64); 5] = [
    ("4.1", 460),
    ("4.2", 1839),
    ("4.3", 552),
    ("4.4", 36),
    ("4.5", 46),
];
/// Every census command is compared, and every one is equal (written before the first run:
/// the design's expectation, W11 M-section "Cross-check that makes the observer safe").
const CENSUS_OWNED: u64 = 460 + 1839 + 552 + 36 + 46;

fn census_dir() -> std::path::PathBuf {
    let dir = std::env::var("OXILEAN_COMMAND_CENSUS").unwrap_or_else(|_| {
        panic!("OXILEAN_COMMAND_CENSUS must name the census directory (with 4.1/ … 4.5/)")
    });
    std::path::PathBuf::from(dir)
}

fn census_origins(rel: &str) -> Vec<String> {
    let path = census_dir().join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("key\t"))
        .map(|l| {
            let mut f = l.split('\t');
            format!("{}\t{}", f.next().unwrap_or(""), f.next().unwrap_or(""))
        })
        .collect()
}

fn census_not_computable() -> HashSet<(String, String)> {
    let path = census_dir()
        .join("4.5")
        .join("not-computable-before-measuring.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .skip(1)
        .map(|l| {
            let mut f = l.split('\t');
            (
                f.next().unwrap_or("").to_owned(),
                f.next().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

/// The pass with the observer comparison; `tally` may carry a planted tracker fault.
fn observe(name: &str, tally: ObserverTally) -> ObserverTally {
    let s = setup();
    let out_dir = gold::out_dir("command");
    let mut measured: HashSet<String> = HashSet::new();
    for (task, n) in TASKS {
        let list = census_origins(&format!("{task}/owned-{task}.tsv"));
        assert_eq!(list.len() as u64, n, "census list of task {task}");
        measured.extend(list);
    }
    let mut rows = Table::create(
        &out_dir,
        &format!("{name}-files"),
        &["file", "owned", "equal"],
    );
    let mut diffs = Table::create(
        &out_dir,
        &format!("{name}-differences"),
        &["file", "i", "line", "field", "lean", "ours"],
    );
    let registry = Registry::all_with_parser();
    let pdef = PdefSpec {
        measured,
        not_computable: census_not_computable(),
        every_file: false,
    };
    let tally = RefCell::new(tally);
    let spec = PassSpec {
        registry: &registry,
        owner: "all",
        file_filter: None,
        pdef: Some(&pdef),
        observer: Some(&tally),
    };
    let _ = run_pass(&s, &spec, CmdPlant::default(), &mut rows, &mut diffs);
    let tally = tally.into_inner();
    write_list(&out_dir, &format!("{name}-observer-diffs"), &tally.diffs);
    eprintln!(
        "G-OBS {name}: compared {}, equal {}, local registrations removed within the command {}",
        tally.compared, tally.equal, tally.local_removed
    );
    for d in tally.diffs.iter().take(20) {
        eprintln!("G-OBS {name} differs: {d}");
    }
    tally
}

/// **G-OBS**: every census command compared, every one equal.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT, OXILEAN_COMMAND_CENSUS"]
fn g_obs_observer_path_equals_wrapper_path() {
    let t = observe("g-obs", ObserverTally::default());
    assert_eq!(t.compared, CENSUS_OWNED, "census commands compared");
    assert_eq!(t.equal, CENSUS_OWNED, "census commands equal");
}

/// FAULT: the observer is given the outermost scope for every leaf
/// (`TrackerFault::LeafOuterScope`): the commands whose leaf runs in a scope a wrapper sets up
/// (`scoped[NS]` through `with_weak_namespace`, `… in`) differ (written before the first run:
/// at least one command differs).
#[test]
#[cfg(feature = "instrument-faults")]
#[ignore = "corpus gate fault: needs the gate's variables"]
fn g_obs_fault_leaf_outer_scope_is_caught() {
    let t = observe(
        "g-obs-fault-leaf-outer-scope",
        ObserverTally {
            tracker_fault: Some(oxilean_syntax::env::TrackerFault::LeafOuterScope),
            ..ObserverTally::default()
        },
    );
    assert_eq!(t.compared, CENSUS_OWNED, "census commands compared");
    assert!(t.equal < CENSUS_OWNED, "the fault turns commands different");
}

/// FAULT: `scoped[NS] cmd` elaborated as written (`TrackerFault::ScopedNsUnchanged`, the
/// tracker before W11 S2b instance 4): the 320 census commands whose `scoped[NS]` makes a
/// notation `scoped` register it globally (measured by the first run of G-OBS before the fix,
/// 2,613 of 2,933 equal, every difference `Scoped` against `Global`).
#[test]
#[cfg(feature = "instrument-faults")]
#[ignore = "corpus gate fault: needs the gate's variables"]
fn g_obs_fault_scoped_ns_unchanged_is_caught() {
    let t = observe(
        "g-obs-fault-scoped-ns-unchanged",
        ObserverTally {
            tracker_fault: Some(oxilean_syntax::env::TrackerFault::ScopedNsUnchanged),
            ..ObserverTally::default()
        },
    );
    assert_eq!(t.compared, CENSUS_OWNED, "census commands compared");
    assert_eq!(
        t.equal,
        CENSUS_OWNED - 320,
        "census commands equal under the fault"
    );
}
