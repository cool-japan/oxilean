//! The record store, the writer and the structural comparison, on small
//! exports written by hand in LeanExport's order, and on every committed
//! fixture.

use std::io::Cursor;

use oxilean_export::writer::push_json_str;
use oxilean_export::{
    compare_stores, decl_from_env, leanexport_order, read_records, read_str,
    read_streaming_records, write_export, ExportDecl, KernelRecords, Limits, RecordStore,
    ReplayOutcome, Replayer, WriteOptions,
};
use oxilean_kernel::Expr;

const META: &str = r#"{"meta":{"exporter":{"name":"lean4export","version":"3.1.0"},"format":{"version":"3.1.0"},"lean":{"githash":"0b77e12952ad39077d80d8bd6b66d601f225c321","version":"4.37.0-rc1"}}}"#;

/// `axiom Nat : Type`, `axiom z : Nat`, and
/// `def f : Nat := mdata ⟨borrowed := true⟩ (let_nondep x : Nat := z; x)`,
/// exactly as LeanExport writes them with `--export-mdata`.
fn mdata_export() -> String {
    [
        META,
        r#"{"in":1,"str":{"pre":0,"str":"Nat"}}"#,
        r#"{"il":1,"succ":0}"#,
        r#"{"ie":0,"sort":1}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":1,"type":0}}"#,
        r#"{"in":2,"str":{"pre":0,"str":"z"}}"#,
        r#"{"const":{"name":1,"us":[]},"ie":1}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":2,"type":1}}"#,
        r#"{"in":3,"str":{"pre":0,"str":"f"}}"#,
        r#"{"in":4,"str":{"pre":0,"str":"x"}}"#,
        r#"{"const":{"name":2,"us":[]},"ie":2}"#,
        r#"{"bvar":0,"ie":3}"#,
        r#"{"ie":4,"letE":{"body":3,"name":4,"nondep":true,"type":1,"value":2}}"#,
        r#"{"ie":5,"mdata":{"data":{"borrowed":"Lean.DataValue.ofBool true"},"expr":4}}"#,
        r#"{"def":{"all":[3],"hints":{"regular":1},"levelParams":[],"name":3,"safety":"safe","type":1,"value":5}}"#,
    ]
    .join("\n")
        + "\n"
}

fn records(text: &str) -> RecordStore {
    match read_records(Cursor::new(text.as_bytes())) {
        Ok((store, _)) => store,
        Err(e) => panic!("the export does not read: {e}"),
    }
}

fn write(store: &RecordStore, options: WriteOptions) -> String {
    let mut out = Vec::new();
    if let Err(e) = write_export(store, &leanexport_order(store), options, &mut out) {
        panic!("the writer failed: {e}");
    }
    match String::from_utf8(out) {
        Ok(s) => s,
        Err(e) => panic!("the writer wrote invalid UTF-8: {e}"),
    }
}

#[test]
fn records_keep_mdata_and_nondep() {
    let store = records(&mdata_export());
    assert_eq!(store.mdata_count(), 1);
    assert_eq!(store.nondep_let_count(), 1);
    assert_eq!(store.decls.len(), 3);
}

#[test]
fn the_writer_writes_a_leanexport_file_again_byte_for_byte() {
    let text = mdata_export();
    assert_eq!(write(&records(&text), WriteOptions::default()), text);
}

#[test]
fn write_then_read_gives_the_same_records() {
    let a = records(&mdata_export());
    let b = records(&write(&a, WriteOptions::default()));
    let c = compare_stores(&a, &b);
    assert!(c.is_equal(), "{c:?}");
    assert_eq!(c.compared, 3);
    assert_eq!(b.mdata_count(), 1);
    assert_eq!(b.nondep_let_count(), 1);
}

#[test]
fn stripping_mdata_is_seen_by_the_comparison() {
    // The planted fault of the round trip: the strip mode drops what the
    // records keep, and the comparison must say so, naming the constant.
    let a = records(&mdata_export());
    let stripped = write(
        &a,
        WriteOptions {
            strip_mdata: true,
            exact: false,
        },
    );
    let b = records(&stripped);
    assert_eq!(b.mdata_count(), 0);
    assert_eq!(b.nondep_let_count(), 0);
    let c = compare_stores(&a, &b);
    assert!(!c.is_equal());
    assert_eq!(c.differing.len(), 1);
    assert_eq!(c.differing[0].0.to_string(), "f");
    assert!(c.differing[0].1.contains("mdata"), "{}", c.differing[0].1);
}

#[test]
fn the_kernel_conversion_erases_mdata_and_nondep() {
    let file = match read_str(&mdata_export()) {
        Ok(f) => f,
        Err(e) => panic!("{e}"),
    };
    let Some(ExportDecl::Definition(f)) = file.decls.last() else {
        panic!("the last declaration is not a definition");
    };
    // `mdata` is gone: the value is the `let` itself.
    assert!(matches!(f.value, Expr::Let(..)), "{:?}", f.value);
}

#[test]
fn the_kernel_side_writes_what_the_strip_mode_writes() {
    let text = mdata_export();
    let mut replayer = match Replayer::new() {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    let mut checked = Vec::new();
    let (store, _) = match read_streaming_records(
        Cursor::new(text.as_bytes()),
        Limits::default(),
        |decl, span| {
            let entry = replayer.replay(&decl);
            assert!(
                matches!(entry.outcome, ReplayOutcome::Checked),
                "{}: {:?}",
                entry.name,
                entry.outcome
            );
            checked.push(span);
            Ok(())
        },
    ) {
        Ok(x) => x,
        Err(e) => panic!("{e}"),
    };
    assert_eq!(checked.len(), 3);
    let mut kr = KernelRecords::new(store.meta.clone());
    for span in &checked {
        let decl = match decl_from_env(replayer.env(), &store, &store.decls[span.first]) {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        };
        if let Err(e) = kr.add_decl(&decl) {
            panic!("{e}");
        }
    }
    let kernel = kr.finish();
    let from_kernel = write(&kernel, WriteOptions::default());
    let stripped = write(
        &store,
        WriteOptions {
            strip_mdata: true,
            exact: false,
        },
    );
    assert_eq!(from_kernel, stripped);
}

#[test]
fn a_dependency_outside_file_order_is_written_first() {
    // `z` refers to `Nat`, but the selection names `z` first: the writer
    // writes `Nat` before it, as `dumpConstant` does.
    let store = records(&mdata_export());
    let mut out = Vec::new();
    if let Err(e) = write_export(&store, &[1, 0, 2], WriteOptions::default(), &mut out) {
        panic!("{e}");
    }
    assert_eq!(String::from_utf8_lossy(&out), mdata_export());
}

#[test]
fn strings_are_escaped_as_lean_escapes_them() {
    let mut s = String::new();
    push_json_str(&mut s, "a\"b\\c\nd\re\u{1}f\u{1f}é∀");
    assert_eq!(s, "\"a\\\"b\\\\c\\nd\\re\\u0001f\\u001fé∀\"");
}

#[test]
fn every_fixture_round_trips_through_the_writer() {
    let dir = format!(
        "{}/../../tests/fixtures/lean4export",
        env!("CARGO_MANIFEST_DIR")
    );
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => panic!("cannot list {dir}: {e}"),
    };
    let mut n = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ndjson") {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => panic!("{path:?}: {e}"),
        };
        let a = records(&text);
        let b = records(&write(&a, WriteOptions::default()));
        let c = compare_stores(&a, &b);
        assert!(c.is_equal(), "{path:?}: {c:?}");
        assert_eq!(c.compared, a.decls.len(), "{path:?}");
        n += 1;
    }
    assert!(n >= 23, "only {n} fixtures found in {dir}");
}

/// `axiom Nat : Type`, `axiom p : (x : Nat) → Nat`, `axiom q : {y : Nat} → Nat`,
/// shared as the library dump shares (by `Expr.equal`): the two binder types
/// differ only in binder name and binder info, so each has its own record.
fn exact_binder_export() -> String {
    [
        META,
        r#"{"in":1,"str":{"pre":0,"str":"Nat"}}"#,
        r#"{"il":1,"succ":0}"#,
        r#"{"ie":0,"sort":1}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":1,"type":0}}"#,
        r#"{"in":2,"str":{"pre":0,"str":"p"}}"#,
        r#"{"in":3,"str":{"pre":0,"str":"x"}}"#,
        r#"{"const":{"name":1,"us":[]},"ie":1}"#,
        r#"{"forallE":{"binderInfo":"default","body":1,"name":3,"type":1},"ie":2}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":2,"type":2}}"#,
        r#"{"in":4,"str":{"pre":0,"str":"q"}}"#,
        r#"{"in":5,"str":{"pre":0,"str":"y"}}"#,
        r#"{"forallE":{"binderInfo":"implicit","body":1,"name":5,"type":1},"ie":3}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":4,"type":3}}"#,
    ]
    .join("\n")
        + "\n"
}

fn exact() -> WriteOptions {
    WriteOptions {
        strip_mdata: false,
        exact: true,
    }
}

#[test]
fn the_exact_mode_writes_an_exact_shared_file_again_byte_for_byte() {
    for text in [mdata_export(), exact_binder_export()] {
        let store = records(&text);
        assert_eq!(write(&store, exact()), text);
        assert_eq!(write(&store, WriteOptions::default()), text);
    }
}

#[test]
fn the_exact_mode_shares_records_of_equal_text_and_only_those() {
    // `w`'s type repeats the record of `z`'s type (`ie` 1 and 2): the exact
    // mode writes it once, the default mode keeps the store's two records.
    let unshared = [
        META,
        r#"{"in":1,"str":{"pre":0,"str":"Nat"}}"#,
        r#"{"il":1,"succ":0}"#,
        r#"{"ie":0,"sort":1}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":1,"type":0}}"#,
        r#"{"in":2,"str":{"pre":0,"str":"z"}}"#,
        r#"{"const":{"name":1,"us":[]},"ie":1}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":2,"type":1}}"#,
        r#"{"in":3,"str":{"pre":0,"str":"w"}}"#,
        r#"{"const":{"name":1,"us":[]},"ie":2}"#,
        r#"{"axiom":{"isUnsafe":false,"levelParams":[],"name":3,"type":2}}"#,
    ]
    .join("\n")
        + "\n";
    let store = records(&unshared);
    assert_eq!(write(&store, WriteOptions::default()), unshared);
    let shared = write(&store, exact());
    let want = unshared
        .replace("{\"const\":{\"name\":1,\"us\":[]},\"ie\":2}\n", "")
        .replace("\"name\":3,\"type\":2}", "\"name\":3,\"type\":1}");
    assert_eq!(shared, want);
    // Binder records that differ in name or info are not shared by the
    // exact mode, and are by the strip mode (alpha equivalence).
    let b = records(&exact_binder_export());
    assert_eq!(write(&b, exact()).matches("\"forallE\"").count(), 2);
    let stripped = write(
        &b,
        WriteOptions {
            strip_mdata: true,
            exact: false,
        },
    );
    assert_eq!(stripped.matches("\"forallE\"").count(), 1);
}

#[test]
fn kernel_records_in_exact_mode_keep_binder_names_and_infos_apart() {
    let text = exact_binder_export();
    let mut replayer = match Replayer::new() {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    let mut checked = Vec::new();
    let (store, _) = match read_streaming_records(
        Cursor::new(text.as_bytes()),
        Limits::default(),
        |decl, span| {
            let entry = replayer.replay(&decl);
            assert!(
                matches!(entry.outcome, ReplayOutcome::Checked),
                "{}: {:?}",
                entry.name,
                entry.outcome
            );
            checked.push(span);
            Ok(())
        },
    ) {
        Ok(x) => x,
        Err(e) => panic!("{e}"),
    };
    let build = |mut kr: KernelRecords| {
        for span in &checked {
            let decl = match decl_from_env(replayer.env(), &store, &store.decls[span.first]) {
                Ok(d) => d,
                Err(e) => panic!("{e}"),
            };
            if let Err(e) = kr.add_decl(&decl) {
                panic!("{e}");
            }
        }
        kr.finish()
    };
    // Exact: the kernel's constants are written as the dump wrote them.
    let exact_store = build(KernelRecords::new_exact(store.meta.clone()));
    assert_eq!(write(&exact_store, exact()), text);
    // Alpha: `q`'s binder type is `p`'s record (`x`, default) — what
    // LeanExport's default export writes.
    let alpha_store = build(KernelRecords::new(store.meta.clone()));
    let alpha = write(&alpha_store, WriteOptions::default());
    assert_eq!(alpha.matches("\"forallE\"").count(), 1);
    assert_eq!(
        alpha,
        write(
            &store,
            WriteOptions {
                strip_mdata: true,
                exact: false
            }
        )
    );
}
