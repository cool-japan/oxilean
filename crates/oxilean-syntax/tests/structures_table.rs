//! The structure table of the toolchain (`data/core.structures.jsonl`, embedded as
//! [`oxilean_syntax::grammar::embedded::CORE_STRUCTURES`]; wave W11, step S4v, third run).
//!
//! The table is computed from Lean's environment after `import Lean, Lake` by
//! `tools/lean-grammar-dump` (`grammardump structures`, `GD/Structures.lean`): every constant
//! with `isStructure` and what Lean's structure extension records for it (the direct fields in
//! constructor order, the subobject fields, the parents, the flattened fields). It holds raw
//! facts only; what the port concludes from it (rule (g) of `env::generated`:
//! `checkIfShadowingStructureField` refuses `S.f` exactly for a flattened field `f` of a
//! structure `S`) is `oxilean_syntax::env::structures` and `env::decls`.
//!
//! The always-on tests read the embedded text: the counts (pinned here, so that a regeneration
//! that moves them changes this file on purpose), the members the rule's argument names, and
//! the table's own consistency (the flattened fields recomputed from the direct fields and the
//! subobject fields as `getStructureFieldsFlattenedAux` does, `Lean/Structure.lean:247-253`).
//!
//! The live test (`structures_table_regenerates`, ignored: it needs real Lean) builds the tool,
//! runs `./run.sh structures --import Lean,Lake` and compares the output byte for byte with the
//! embedded table; then the planted gate: the same run with `--import Lean` alone (Lake's
//! structures lost) must differ from it.
//! Environment: `OXILEAN_LEAN_SYSROOT` (the pinned toolchain) and `OXILEAN_LEAN_GUARD` (the
//! machine's Lean lock and memory guard, called as `<guard> <limit_mb> <command…>`), the same
//! variables as `tools/lean-grammar-dump/run.sh`. The build and each run use a 4000 MB limit
//! (measured: 1.2 GB for the build, 1.5 GB for a run). Every output goes below
//! `std::env::temp_dir()`.

use oxilean_syntax::env::structures::{
    shipped_table_error, toolchain_structures, StructureRecord, ToolchainStructures,
};
use oxilean_syntax::grammar::embedded;
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `getStructureFieldsFlattenedAux` with the subobject fields (`Lean/Structure.lean:247-253`)
/// over the table's own records; `None` when a subobject's structure has no record.
fn flattened(table: &ToolchainStructures, rec: &StructureRecord, out: &mut Vec<String>) -> bool {
    for f in &rec.fields {
        out.push(f.clone());
        if let Some(parent) = rec.subobjects.get(f) {
            let Some(p) = table.get(parent) else {
                return false;
            };
            if !flattened(table, p, out) {
                return false;
            }
        }
    }
    true
}

#[test]
fn the_structure_table_counts_are_pinned() {
    assert_eq!(shipped_table_error(), None, "the shipped table parses");
    let table = toolchain_structures();
    assert_eq!(table.len(), 2_657);
    assert_eq!(embedded::CORE_STRUCTURES.lines().count(), 2_657);
    let with_parents = table.iter().filter(|(_, r)| !r.parents.is_empty()).count();
    assert_eq!(with_parents, 198);
    let parents: usize = table.iter().map(|(_, r)| r.parents.len()).sum();
    assert_eq!(parents, 250);
    let copied = table
        .iter()
        .flat_map(|(_, r)| r.parents.iter())
        .filter(|p| !p.subobject)
        .count();
    assert_eq!(copied, 8);
    let fields: usize = table.iter().map(|(_, r)| r.fields.len()).sum();
    assert_eq!(fields, 8_203);
    let flat: usize = table.iter().map(|(_, r)| r.flattened.len()).sum();
    assert_eq!(flat, 9_787);
    assert!(
        embedded::MANIFEST.contains("  core.structures.jsonl\n"),
        "data/MANIFEST lists the table"
    );
}

#[test]
fn the_structure_table_is_consistent() {
    let table = toolchain_structures();
    for (name, rec) in table.iter() {
        // The flattened fields are those Lean's own recursion gives from the direct fields.
        let mut out = Vec::new();
        assert!(
            flattened(table, rec, &mut out),
            "{name}: a subobject without a record"
        );
        assert_eq!(out, rec.flattened, "{name}");
        // A subobject parent is a subobject field of the same projection name; a subobject
        // field names a structure of the table.
        for p in &rec.parents {
            assert!(table.get(&p.structure).is_some(), "{name}: parent {p:?}");
            assert_eq!(
                p.subobject,
                rec.subobjects.get(&p.proj) == Some(&p.structure),
                "{name}: {p:?}"
            );
        }
        for f in rec.subobjects.keys() {
            assert!(rec.fields.contains(f), "{name}: subobject field {f}");
        }
    }
}

#[test]
fn the_structure_table_has_the_members_the_argument_names() {
    let table = toolchain_structures();
    let n = Name::dotted;
    // `class Monad m extends Applicative m, Bind m` (`Init/Prelude.lean`): `pure` and `map` are
    // inherited through subobjects; no constant `Monad.pure` exists, Lean refuses the name by
    // `checkIfShadowingStructureField` (fixture `pl_gen_field`).
    let monad = table.get(&n("Monad")).expect("Monad is a structure");
    assert_eq!(monad.fields, ["toApplicative", "toBind"]);
    assert_eq!(
        monad.flattened,
        [
            "toApplicative",
            "toFunctor",
            "map",
            "mapConst",
            "toPure",
            "pure",
            "toSeq",
            "seq",
            "toSeqLeft",
            "seqLeft",
            "toSeqRight",
            "seqRight",
            "toBind",
            "bind"
        ]
    );
    assert_eq!(monad.parents.len(), 2);
    assert!(monad.parents.iter().all(|p| p.subobject));
    assert!(table.has_flattened_field(&n("Monad"), "pure"));
    assert!(!table.has_flattened_field(&n("Monad"), "free_name"));
    // A structure without parents: its flattened fields are its fields.
    let prod = table.get(&n("Prod")).expect("Prod is a structure");
    assert_eq!(prod.fields, ["fst", "snd"]);
    assert_eq!(prod.flattened, prod.fields);
    assert!(prod.parents.is_empty());
    // Inductive types that are no structures have no record: nothing is shadowed below them
    // (the two names of the corpus the wide rule lost lie below such types).
    for c in ["List", "Nat", "Option", "Float.Model.UnpackedFloat"] {
        assert!(table.get(&n(c)).is_none(), "{c}");
        assert!(!table.has_flattened_field(&n(c), "rec"), "{c}");
    }
    // A parent that is not a subobject (copied fields): its projection is a constant and not
    // a direct field.
    let copied = table
        .iter()
        .find_map(|(name, r)| {
            r.parents
                .iter()
                .find(|p| !p.subobject)
                .map(|p| (name, r, p))
        })
        .expect("the toolchain has copied parents");
    assert!(
        !copied.1.fields.contains(&copied.2.proj),
        "{}: {:?}",
        copied.0,
        copied.2
    );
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
fn structures_table_regenerates() {
    for var in ["OXILEAN_LEAN_SYSROOT", "OXILEAN_LEAN_GUARD"] {
        assert!(
            std::env::var_os(var).is_some(),
            "set {var} (see the module documentation)"
        );
    }
    let run_sh = tool_dir().join("run.sh");
    let work = std::env::temp_dir().join(format!("oxilean-structures-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        guarded_run(&run_sh, &["build"], "4000"),
        0,
        "the tool builds"
    );

    let out = work.join("core.structures.jsonl");
    let out_s = out.to_string_lossy().into_owned();
    let code = guarded_run(
        &run_sh,
        &["structures", "--import", "Lean,Lake", "--out", &out_s],
        "4000",
    );
    eprintln!("GATE regen rc={code}");
    assert_eq!(code, 0, "the run succeeds");
    let table = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        table == embedded::CORE_STRUCTURES,
        "the regenerated table differs from data/core.structures.jsonl"
    );

    // The planted gate: without Lake the table must differ (a regeneration that loses an
    // import is caught by the byte comparison).
    let planted = work.join("planted-lean-only.jsonl");
    let planted_s = planted.to_string_lossy().into_owned();
    let code = guarded_run(
        &run_sh,
        &["structures", "--import", "Lean", "--out", &planted_s],
        "4000",
    );
    eprintln!("GATE planted-lean-only rc={code}");
    assert_eq!(code, 0, "the planted run succeeds");
    let planted_table = std::fs::read_to_string(&planted).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        planted_table != embedded::CORE_STRUCTURES,
        "the table of import Lean alone must differ from the shipped one"
    );
    let _ = std::fs::remove_dir_all(&work);
}
