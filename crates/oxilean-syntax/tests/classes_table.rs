//! The class table of the plain elaboration context (`data/core.classes.jsonl`, embedded as
//! [`oxilean_syntax::grammar::embedded::CORE_CLASSES`]; wave W11, step S4p).
//!
//! The table is computed from Lean's environment after `import Lean, Lake` by
//! `tools/lean-grammar-dump` (`grammardump classes`, `GD/Classes.lean`): every class with its
//! out- and semi-out-parameter positions (`classExtension`), every instance of
//! `instanceExtension` (global and scoped, erased ones left out) with its priority, the heads of
//! its conclusion's arguments at instances transparency and the premises of its stored
//! `synthOrder`, the default instances (`defaultInstanceExtension`), and the reducible type
//! formers that may unfold to a class. It holds raw facts only; what the port derives from it
//! (the top-open positions, the narrowed classes) is the crate-private `frontend::classes`.
//!
//! The always-on test reads the embedded text: one record per line, the record types and their
//! counts (pinned here, so that a regeneration that moves them changes this file on purpose),
//! the members the rule of `frontend::instances` names in its argument.
//!
//! The live test (`classes_table_regenerates`, ignored: it needs real Lean) builds the tool,
//! runs `./run.sh classes --import Lean,Lake` and compares the output byte for byte with the
//! embedded table; then the planted gate: the same run with `--import Lean` alone (Lake's
//! classes and instances lost) must differ from it.
//! Environment: `OXILEAN_LEAN_SYSROOT` (the pinned toolchain) and `OXILEAN_LEAN_GUARD` (the
//! machine's Lean lock and memory guard, called as `<guard> <limit_mb> <command…>`), the same
//! variables as `tools/lean-grammar-dump/run.sh`. The build runs with a 7000 MB limit, each run
//! with 6000 MB. Every output goes below `std::env::temp_dir()`.

use oxilean_syntax::grammar::embedded;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The `type` field of every record, counted.
fn record_counts(text: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let value: serde_json::Value =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", i + 1));
        let kind = value
            .get("type")
            .and_then(|t| t.as_str())
            .unwrap_or_else(|| panic!("line {}: no type", i + 1));
        *out.entry(kind.to_owned()).or_insert(0) += 1;
    }
    out
}

/// The record of a class by name.
fn class_record(name: &str) -> Option<serde_json::Value> {
    embedded::CORE_CLASSES
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| {
            v.get("type").and_then(|t| t.as_str()) == Some("class")
                && v.get("name").and_then(|t| t.as_str()) == Some(name)
        })
}

#[test]
fn the_class_table_counts_are_pinned() {
    let counts = record_counts(embedded::CORE_CLASSES);
    let get = |k: &str| counts.get(k).copied().unwrap_or(0);
    assert_eq!(get("class"), 447);
    assert_eq!(get("instance"), 11_468);
    assert_eq!(get("default_instance"), 47);
    assert_eq!(counts.len(), 4, "four record types: {counts:?}");
    assert!(get("reducible_type") > 0);
    assert!(
        embedded::MANIFEST.contains("  core.classes.jsonl\n"),
        "data/MANIFEST lists the table"
    );
}

#[test]
fn the_class_table_has_the_members_the_argument_names() {
    // `HAndThen`'s third parameter is an out-parameter (`Init/Prelude.lean`).
    let hand_then = class_record("HAndThen").expect("HAndThen is a class");
    assert_eq!(hand_then["out"], serde_json::json!([2]));
    // `class Coe (α : semiOutParam (Sort u)) (β : Sort v)` (`Init/Coe.lean`): the first
    // parameter is a semi-out-parameter.
    let coe = class_record("Coe").expect("Coe is a class");
    assert_eq!(coe["semi_out"], serde_json::json!([0]));
    assert_eq!(coe["out"], serde_json::json!([]));
    // `SizeOf (α : Sort u)` and `Repr (α : Type u)` have one explicit parameter.
    for c in ["SizeOf", "Repr", "Inhabited"] {
        let r = class_record(c).unwrap_or_else(|| panic!("{c} is a class"));
        assert_eq!(r["params"], serde_json::json!(["e"]), "{c}");
        assert_eq!(r["out"], serde_json::json!([]), "{c}");
    }
    // The only variable-headed `SizeOf` instance is `instSizeOfDefault` (`Init/SizeOf.lean`).
    let var_headed: Vec<String> = embedded::CORE_CLASSES
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["type"] == "instance" && v["class"] == "SizeOf" && v["concl"][0]["h"] == "v")
        .filter_map(|v| v["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(var_headed, vec!["instSizeOfDefault".to_owned()]);
}

/// The dump tool's directory, relative to this crate.
fn tool_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lean-grammar-dump")
}

/// Runs `bash <script> <args…>` with `OXILEAN_LEAN_LIMIT_MB = limit`; a run the guard refused
/// (exit 75: the Lean lock was busy or the machine had no room) is repeated after a pause, up to
/// three hours. Returns the exit code.
fn guarded_run(script: &Path, args: &[&str], limit: &str) -> i32 {
    for _ in 0..540 {
        let status = Command::new("bash")
            .arg(script)
            .args(args)
            .env("OXILEAN_LEAN_LIMIT_MB", limit)
            .status()
            .unwrap_or_else(|e| panic!("{}: {e}", script.display()));
        match status.code() {
            Some(75) => std::thread::sleep(std::time::Duration::from_secs(20)),
            Some(code) => return code,
            None => panic!("{} was killed by a signal", script.display()),
        }
    }
    panic!(
        "{}: the guard refused for three hours (exit 75)",
        script.display()
    );
}

#[test]
#[ignore = "builds and runs tools/lean-grammar-dump against the pinned Lean (OXILEAN_LEAN_SYSROOT, OXILEAN_LEAN_GUARD)"]
fn classes_table_regenerates() {
    for var in ["OXILEAN_LEAN_SYSROOT", "OXILEAN_LEAN_GUARD"] {
        assert!(
            std::env::var_os(var).is_some(),
            "set {var} (see the module documentation)"
        );
    }
    let run_sh = tool_dir().join("run.sh");
    let work = std::env::temp_dir().join(format!("oxilean-classes-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        guarded_run(&run_sh, &["build"], "7000"),
        0,
        "the tool builds"
    );

    let out = work.join("core.classes.jsonl");
    let out_s = out.to_string_lossy().into_owned();
    let code = guarded_run(
        &run_sh,
        &["classes", "--import", "Lean,Lake", "--out", &out_s],
        "6000",
    );
    eprintln!("GATE regen rc={code}");
    assert_eq!(code, 0, "the run succeeds");
    let table = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        table == embedded::CORE_CLASSES,
        "the regenerated table differs from data/core.classes.jsonl"
    );

    // The planted gate: without Lake the table must differ (a regeneration that loses an
    // import is caught by the byte comparison).
    let planted = work.join("planted-lean-only.jsonl");
    let planted_s = planted.to_string_lossy().into_owned();
    let code = guarded_run(
        &run_sh,
        &["classes", "--import", "Lean", "--out", &planted_s],
        "6000",
    );
    eprintln!("GATE planted-lean-only rc={code}");
    assert_eq!(code, 0, "the planted run succeeds");
    let planted_table = std::fs::read_to_string(&planted).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        planted_table != embedded::CORE_CLASSES,
        "the table of import Lean alone must differ from the shipped one"
    );
    let _ = std::fs::remove_dir_all(&work);
}
