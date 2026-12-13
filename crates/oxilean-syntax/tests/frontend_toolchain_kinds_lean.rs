//! **The decision for every toolchain command kind** (wave W11, step S4f, entry 1), checked
//! against real Lean.
//!
//! A toolchain command kind keeps the state known without being followed only when the Lean
//! source of its elaborator shows that it changes nothing the driver's state holds (the
//! crate-private table `frontend::decisions`). The fixtures (`tests/fixtures/frontend/
//! toolchain_kinds/`, toolchain imports only):
//! * `t_carriers`: the carriers whose elaborator elaborates a carried command in place
//!   (`#guard_msgs in`, `#time`, `#with_exporting`, `#info_trees in`): a carried `syntax`, a
//!   carried `namespace` that activates scoped syntax, a carrier under `open … in`, and a
//!   carried macro use whose `syntax (name := k)` takes Lean's hygienic name: under
//!   `#guard_msgs in` (`elabCommandTopLevel`: the carried command's own quotation context and
//!   counter, `…3995548903._hygCtx._hyg.3`), under `#time` (`elabCommand`: the outer context,
//!   `_hyg.4`) and under two `#guard_msgs in` (the same text again: `usedQuotCtxts` gives the
//!   next index, `…3995548904…`); real Lean's trees, the state known throughout;
//! * `t_lake`: Lake's `package` under `open Lake DSL`, whose elaborator only the `lake` binary
//!   holds: Lean's "elaboration function … has not been implemented", the state known;
//! * `t_runners` (`run_cmd`), `t_eval` (`#eval` of a `CommandElabM` action): code the user
//!   wrote that registers syntax; the named gap `ElabCommandEffectUnknown` at the command;
//! * `t_simp_like` (`declare_simp_like_tactic`), `t_sym_attr` (`register_sym_simp_attr`, whose
//!   kind carries `_root_`): toolchain macros that register syntax and that the port does not
//!   expand; the named gap `MacroNotExpanded`.
//!
//! Real Lean answered every file with `goldparse` of `gold-tools-v2` (`gold/<id>.jsonl`) and with
//! `lean` (`lean/<id>.txt`); the generator is `handover/w11-s4f-work/tk/gen-tk.sh` of the corpus
//! directory, and [`toolchain_kind_fixtures_regenerate`] runs `lean` again when
//! `OXILEAN_LEAN_BIN` is set, and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set (with the
//! toolchain's `lib/lean` in the caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/toolchain_kinds")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every fixture compared tree by tree, with the command whose own gap is expected and its
/// cause.
const FILES: &[(&str, Option<(usize, &str)>)] = &[
    ("t_carriers", None),
    ("t_lake", None),
    // Step S4i: `run_cmd` and `#eval` are `kind … C` rows of the door table (they evaluate code
    // the user wrote): `UserCodeRunAt` at the same commands (until S4i
    // `ElabCommandEffectUnknown`).
    ("t_runners", Some((2, "UserCodeRunAt"))),
    ("t_eval", Some((1, "UserCodeRunAt"))),
    ("t_simp_like", Some((0, "MacroNotExpanded"))),
    ("t_sym_attr", Some((0, "MacroNotExpanded"))),
];

/// One difference between the driver and real Lean.
type Difference = (String, String);

fn run(frontend: &Frontend, id: &str) -> FileOutput {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

fn cause_name(cause: &StateGapCause) -> &'static str {
    match cause {
        StateGapCause::MacroScopeUnknown(_) => "MacroScopeUnknown",
        StateGapCause::MacroNotExpanded(_) => "MacroNotExpanded",
        StateGapCause::ElabCommandEffectUnknown(_) => "ElabCommandEffectUnknown",
        StateGapCause::UserCodeInForce { .. } => "UserCodeInForce",
        StateGapCause::UserCodeRunAt { .. } => "UserCodeRunAt",
        _ => "other",
    }
}

/// Compares one run with its gold file: the trees up to the expected gap and the gaps.
fn compare(id: &str, run: &FileOutput, expected: Option<(usize, &str)>, out: &mut Vec<Difference>) {
    let records: Vec<serde_json::Value> = read(&dir().join("gold").join(format!("{id}.jsonl")))
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    let gap = expected.map(|(g, _)| g);
    if commands.len() != ran.len() && gap.is_none() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        let gap_expected = gap.is_some_and(|g| i >= g);
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree && gap.is_none_or(|g| i <= g) {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        if step.after.unknown.is_some() != gap_expected {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
    if let Some((g, name)) = expected {
        let cause = ran
            .get(g)
            .and_then(|c| c.after.unknown.as_ref())
            .map(|g| g.cause.clone());
        if cause.as_ref().map(cause_name) != Some(name) {
            out.push((
                id.to_owned(),
                format!("the gap: {cause:?}, expected {name}"),
            ));
        }
    }
}

fn differences(frontend: &Frontend) -> Vec<Difference> {
    let mut out = Vec::new();
    for (id, expected) in FILES {
        compare(id, &run(frontend, id), *expected, &mut out);
    }
    out
}

/// **The gate**: every fixture read from text gives real Lean's trees; a code runner and an
/// unexpanded toolchain macro are named gaps; Lake's `package` gives Lean's message.
#[test]
fn toolchain_kinds_equal_real_lean() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let d = differences(&frontend);
    assert!(d.is_empty(), "{d:#?}");
    let lake = run(&frontend, "t_lake");
    let messages: Vec<_> = lake
        .commands
        .iter()
        .flat_map(|c| c.effect_messages.iter())
        .collect();
    assert!(
        messages.iter().any(|m| m.to_string().contains(
            "elaboration function for `Lake.DSL.packageCommand` has not been implemented"
        )),
        "{messages:?}"
    );
}

/// The planted fault `ToolchainDecisionsIgnored` (the class-1 rule before step S4f): the code
/// runners and the unexpanded toolchain macros keep the state known, so their files have no
/// gap where one is expected and later trees differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_toolchain_decisions_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::ToolchainDecisionsIgnored);
    let d = differences(&frontend);
    eprintln!("ToolchainDecisionsIgnored: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    // Step S4i (entry 2 (e)): `#eval`, `run_cmd` and their relatives (`t_eval`, `t_runners`)
    // have a `kind … C` row of the door table; the table decides them (rule E's RunAt on the
    // command's tree, before the hand decisions this fault switches off), so they are no
    // longer catchers of this fault.
    assert_eq!(
        files.into_iter().collect::<Vec<_>>(),
        vec!["t_simp_like", "t_sym_attr"]
    );
}

/// The planted fault `CarriersNotFollowed`: the carried commands are not elaborated, so the
/// syntax and namespaces they register are missing (a gap at the first carrier, where Lean's
/// state is known).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_carriers_not_followed_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::CarriersNotFollowed);
    let d = differences(&frontend);
    eprintln!("CarriersNotFollowed: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(files.into_iter().collect::<Vec<_>>(), vec!["t_carriers"]);
}

/// The regeneration: real Lean answers every file with the recorded output.
#[test]
fn toolchain_kind_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let out = std::env::temp_dir().join(format!("oxilean-w11-tkinds-{}", std::process::id()));
    let strip = |text: &str| -> Vec<serde_json::Value> {
        text.lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).expect("JSON");
                if let Some(s) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
                    s.remove("seconds");
                }
                v
            })
            .collect()
    };
    for id in FILES.iter().map(|(id, _)| *id) {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        // `#time` prints the time it took: those lines are not compared.
        let text = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.starts_with("time: "))
            .collect::<Vec<_>>()
            .join("\n");
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc=") && !l.starts_with("time: "))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
        let Some(goldparse) = &goldparse else {
            continue;
        };
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(&out)
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(format!("{id}.lean"))
            .current_dir(dir().join("use"))
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{id}: goldparse failed");
        let fresh = read(&out.join(format!("{id}.jsonl")));
        let recorded = read(&dir().join("gold").join(format!("{id}.jsonl")));
        assert!(
            strip(&fresh) == strip(&recorded),
            "{id}: goldparse's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

/// The planted fault `DoorKindIgnored` (step S4i) on the code runners: since the door table
/// decides `#eval`, `run_cmd` and their relatives (entry 2 (e)), the fault that takes RunAt as
/// empty keeps the state known after them, so `t_eval` and `t_runners`, which left the catchers
/// of `ToolchainDecisionsIgnored`, differ under it.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_door_kind_ignored_is_caught_by_runners() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::DoorKindIgnored);
    let d = differences(&frontend);
    eprintln!("DoorKindIgnored: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    for id in ["t_eval", "t_runners"] {
        assert!(files.contains(id), "{id} not caught: {files:?}");
    }
}
