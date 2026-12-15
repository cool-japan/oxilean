//! The crate's tests on the checked-in closure (`testdata/init-closure.pack.zst`,
//! 1,813 constants of Lean 4.37's `Init`, see the crate's `NOTICE`): the dump
//! pipeline end to end (cross-check, replay, cache, load at the three
//! levels, verify) and the planted faults of gate G-5.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use oxilean_kernel::Environment;
use oxilean_library::build::{build, build_here, BuildOptions, BuildReport, CHECK_STACK_BYTES};
use oxilean_library::cache::index::{open_index, INDEX_FILE, PIN_FILE};
use oxilean_library::cache::module::{sha256_hex, ModuleFile, FORMAT_VERSION};
use oxilean_library::closure::{Header, HeaderImport};
use oxilean_library::crosscheck::{
    cross_check, cross_check_levels, LevelFiles, LevelInput, LevelReports, RefOutcome,
};
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::gates::{g1_round_trip, g2_exported, hash_gate, G2Plant};
use oxilean_library::hash::{read_probe_hashes, HashPlant};
use oxilean_library::loader::{module_of_text, Library};
use oxilean_library::LibraryError;

const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/init-closure.pack.zst"
);

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory below the system temp directory.
fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("oxilean-library-{tag}-{}-{n}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Unpack the closure into a dump directory.
fn unpack(tag: &str) -> PathBuf {
    let z = std::fs::read(PACK).expect("read the pack");
    let raw = oxiarc_zstd::decompress(&z).expect("decompress the pack");
    let dir = temp_dir(tag);
    let header = b"OXLIBPACK1\n";
    assert!(raw.starts_with(header), "pack magic");
    let mut rest = &raw[header.len()..];
    let mut files = 0;
    while !rest.is_empty() {
        let nl = rest.iter().position(|&b| b == b'\n').expect("path line");
        let path = std::str::from_utf8(&rest[..nl])
            .expect("utf-8 path")
            .to_string();
        rest = &rest[nl + 1..];
        let nl = rest.iter().position(|&b| b == b'\n').expect("length line");
        let len: usize = std::str::from_utf8(&rest[..nl])
            .expect("utf-8 length")
            .parse()
            .expect("length");
        rest = &rest[nl + 1..];
        let target = dir.join(&path);
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p).expect("create parent");
        }
        std::fs::write(&target, &rest[..len]).expect("write file");
        rest = &rest[len..];
        files += 1;
    }
    assert!(files > 100, "the pack has the dump's files");
    dir
}

/// Run `f` on a thread with the checking stack.
fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(f)
        .expect("spawn")
        .join()
        .expect("join")
}

/// Unpack and build the closure cache, then run `f` on the dump directory,
/// the cache directory, the build report and the replayed environment — all
/// on one thread with the checking stack (the environment is not `Send`).
fn with_built(
    tag: &'static str,
    f: impl FnOnce(&Path, &Path, &BuildReport, &Environment) + Send + 'static,
) {
    on_big_stack(move || {
        let dump = unpack(tag);
        let cache = dump.join("cache");
        let out = build_here(
            &DumpDir::open(&dump).expect("dump"),
            &cache,
            &BuildOptions {
                expected_verified: Some(1576),
                keep_env: true,
                write_version: None,
                expected_overrides: None,
            },
        )
        .expect("the closure builds");
        let env = out.env.as_ref().expect("kept environment");
        f(&dump, &cache, &out.report, env);
        std::fs::remove_dir_all(&dump).ok();
    });
}

/// The three levels' spaces and tables of an unpacked dump, cross-checked.
fn cross_check_dump(
    dump: &DumpDir,
    edit_private: impl FnOnce(&mut oxilean_library::tables::TableSet),
) -> LevelReports {
    let p = dump.read_space(DumpLevel::Private).expect("private space");
    let e = dump
        .read_space(DumpLevel::Exported)
        .expect("exported space");
    let s = dump.read_space(DumpLevel::Server).expect("server space");
    let mut pt = dump
        .read_tables(DumpLevel::Private)
        .expect("private tables");
    edit_private(&mut pt);
    let et = dump
        .read_tables(DumpLevel::Exported)
        .expect("exported tables");
    let st = dump.read_tables(DumpLevel::Server).expect("server tables");
    cross_check_levels(
        dump,
        LevelInput {
            store: &p,
            tables: &pt,
        },
        LevelInput {
            store: &e,
            tables: &et,
        },
        LevelInput {
            store: &s,
            tables: &st,
        },
    )
    .expect("cross-check")
}

#[test]
fn closure_cross_check_passes_and_counts_match() {
    let dir = unpack("cross");
    let dump = DumpDir::open(&dir).expect("dump");
    assert_eq!(dump.root_module(), "Init");
    let pt = dump
        .read_tables(DumpLevel::Private)
        .expect("private tables");
    let et = dump
        .read_tables(DumpLevel::Exported)
        .expect("exported tables");
    let r = cross_check_dump(&dump, |_| {});
    let (rp, re, rs) = (&r.private, &r.exported, &r.server);
    assert!(r.passed(), "{}", r.render());
    assert_eq!(rp.outcome_total(RefOutcome::Unexplained), 0);
    assert_eq!(pt.constant.len(), 1839);
    assert_eq!(et.visibility.len(), 1839);
    assert_eq!(re.dangling_computed, re.dangling_table);
    // GK-4: every record of every table, serialized again, is its line.
    let tables = oxilean_library::tables::TableId::ALL.len();
    assert_eq!(rp.reserialized.len(), tables - 1, "{}", rp.render());
    assert_eq!(re.reserialized.len(), tables, "{}", re.render());
    assert_eq!(rs.reserialized.len(), tables - 1, "{}", rs.render());
    for r in [rp, re, rs] {
        assert!(
            r.reserialized.values().all(|(_, m)| *m == 0),
            "{}",
            r.render()
        );
        assert!(r.reserialized.values().map(|(l, _)| l).sum::<u64>() > 0);
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// GK-4 planted fault on real data: one instance priority changed in the
/// unpacked table file (the reader then holds a record that is not the line
/// it read, as a reader dropping the field would) fails the cross-check by
/// table, with equal counts.
#[test]
fn planted_changed_table_value_fails_the_reserialization_check() {
    let dir = unpack("reser");
    let dump = DumpDir::open(&dir).expect("dump");
    let r = cross_check_dump(&dump, |pt| {
        let first = pt.instance.first_mut().expect("an instance record");
        first.priority = first.priority.wrapping_add(1);
    });
    let rp = &r.private;
    assert!(!rp.passed());
    assert_eq!(
        rp.reserialized.get("instance").map(|(_, m)| *m),
        Some(1),
        "{}",
        rp.render()
    );
    assert!(rp.render().contains("instance: 1 of"), "{}", rp.render());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn closure_build_round_trip_exported_view_and_verify() {
    with_built("roundtrip", |dump, cache, report, env| {
        assert_eq!(report.verified, 1576);
        assert_eq!(report.constants, 1835);
        assert_eq!(report.env_constants, 1835);
        // Wave E1 (G11-OVERRIDES): the replay installs the constants Lean's
        // kernel makes, equal to their records on Lean's fields; `isProp` is
        // stored by the cache (format 6). No override of any kind.
        assert!(
            report.overrides.is_empty(),
            "no kernel override: {:?}",
            report.overrides
        );
        // G-1 on the closure.
        let library = Library::open(cache, Some(&report.pin)).expect("open under the pin");
        let g1 = g1_round_trip(&library, env).expect("g1");
        assert!(g1.passed(), "{:?} {:?}", g1.lookup, g1.to_environment);
        assert_eq!(g1.lookup.compared, 1835);
        // G-2 on the closure.
        let estore = DumpDir::open(dump)
            .expect("dump")
            .read_space(DumpLevel::Exported)
            .expect("exported space");
        let g2 = g2_exported(&library, &estore, G2Plant::None).expect("g2");
        assert!(g2.passed(), "{:?}", g2.examples);
        // make_closure: 1,627 exported constants, 8 exported `constant_copy` rows
        assert_eq!(g2.loader_compared, 1627);
        assert_eq!(g2.loader_names, 1627);
        assert_eq!(g2.copies_compared, 8);
        // a module's own copy recorded as exposed: the copy comparison fails
        let bad = g2_exported(&library, &estore, G2Plant::ExposeHiddenCopy).expect("g2");
        assert!(
            !bad.passed() && bad.copies_differing > 0,
            "{:?}",
            bad.planted_at
        );
        // verify replays the cache again (on this thread: it has the stack).
        let v = oxilean_library::verify::verify_here(cache, None).expect("verify");
        assert!(v.passed(), "{:?} {:?}", v.failures, v.diff.examples);
        assert_eq!(v.verified, 1576);
    });
}

#[test]
fn lookup_decodes_lazily_and_imports_take_the_closure() {
    with_built("lazy", |_dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let prelude = || HeaderImport {
            module: module_of_text("Init.Prelude"),
            public: false,
            meta: false,
            all: false,
        };
        // a non-`module` file: every import's private part
        let mut env = library
            .load(&Header::non_module(&[module_of_text("Init.Prelude")]))
            .expect("load Init.Prelude");
        assert_eq!(env.stats().decls_decoded, 0, "nothing decoded at load");
        assert_eq!(env.stats().bodies_loaded, 0, "no body decompressed at load");
        let nat = oxilean_kernel::Name::anonymous().append_str("Nat");
        assert!(env.find(&nat).expect("find").is_some());
        let s = env.stats();
        assert_eq!(s.bodies_loaded, 1);
        assert!(s.decls_decoded >= 1);
        // A `module` file: Init.Prelude's exported part, where a theorem
        // whose value is hidden is an axiom.
        let mut ex = library
            .load(&Header::module(vec![prelude()], false))
            .expect("load exported");
        let mut kinds: BTreeMap<&'static str, u64> = BTreeMap::new();
        let names: Vec<_> = ex.names().cloned().collect();
        for n in &names {
            let ci = ex.find(n).expect("find").expect("listed");
            *kinds
                .entry(oxilean_library::build::kind_label(ci))
                .or_insert(0) += 1;
        }
        assert!(kinds.get("axiom").copied().unwrap_or(0) > 0, "{kinds:?}");
    });
}

/// The headers whose real-Lean probe output the pack holds (reduced to the
/// closure's constants, `examples/make_closure.rs`).
const PACK_HEADERS: [&str; 10] = [
    "module-init",
    "copies-takedrop-impl",
    "copies-impl-takedrop",
    "copies-slice",
    "by-cases",
    "ne-zero",
    "module-list-lemmas-server",
    "import-all",
    "meta-import",
    "dump-exported",
];

/// The header text and server flag of a pack header
/// (`tools/lean-library-dump/gates/headers/headers.tsv`; `dump-exported` is
/// the dump's own exported header).
fn pack_header(library: &Library, name: &str) -> (String, bool) {
    if name == "dump-exported" {
        return (library.dump_header(DumpLevel::Exported).text(), false);
    }
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lean-library-dump/gates/headers");
    let list = std::fs::read_to_string(dir.join("headers.tsv")).expect("headers.tsv");
    let (file, server) = list
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .find(|p| p.len() >= 3 && p[0] == name)
        .map(|p| (p[1].to_string(), p[2] == "1"))
        .expect("a header of the list");
    (
        std::fs::read_to_string(dir.join(file)).expect("header text"),
        server,
    )
}

/// GK-6 (4): the loader gate on the closure. For every header whose probe
/// output the pack holds, the loader's module list, order and flags equal
/// real Lean's, and so do the full hashes of every constant of the closure
/// it serves: a definition hidden by a `module` file served as an axiom, a
/// theorem realized in two modules resolved in Lean's module order (the two
/// import orders give different proofs), a private import not followed. The
/// planted closure fault (private imports followed) fails the gate.
#[test]
fn loader_gate_matches_lean_header_processing() {
    use oxilean_library::closure::ClosurePlant;
    use oxilean_library::header_gate::{header_gate, HeaderPlant};
    with_built("headers", |dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let mut resolved = 0;
        let mut planted_failures = 0;
        for name in PACK_HEADERS {
            let (text, server) = pack_header(&library, name);
            let probe = dump.join("headers").join(name);
            let r = header_gate(&library, &text, server, &probe, HeaderPlant::default())
                .expect("header gate");
            assert!(r.passed(), "{name}: {}\n{:?}", r.render(), r.examples);
            assert!(r.hashes.compared > 600, "{name}: {}", r.render());
            resolved += r.resolved_among_copies;
            let plant = HeaderPlant {
                closure: ClosurePlant::FollowPrivateImports,
                ..HeaderPlant::default()
            };
            match header_gate(&library, &text, server, &probe, plant) {
                Ok(p) if p.passed() => {}
                _ => planted_failures += 1,
            }
        }
        assert!(resolved > 0, "no name resolved among copies");
        assert!(
            planted_failures >= 5,
            "the planted closure fault: {planted_failures}"
        );
        // the two orders of TakeDrop and Impl: Lean keeps different proofs
        let hash_of = |name: &str| {
            let text =
                std::fs::read_to_string(dump.join("headers").join(format!("{name}.hash.tsv")))
                    .expect("hash");
            text.lines()
                .find(|l| l.ends_with("\tList.take.eq_def"))
                .map(str::to_string)
                .expect("List.take.eq_def")
        };
        assert_ne!(
            hash_of("copies-takedrop-impl"),
            hash_of("copies-impl-takedrop")
        );
    });
}

/// G-5a: a flipped byte in a module file is refused (its SHA-256 is not the
/// index's), and so is a flipped byte in the index (not the pin).
#[test]
fn planted_flipped_byte_is_refused() {
    with_built("flip", |_dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let entry = library.index().modules[0].clone();
        let path = cache.join(&entry.file);
        let mut bytes = std::fs::read(&path).expect("read module");
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0x01;
        std::fs::write(&path, &bytes).expect("write module");
        match library.open_module(0) {
            Err(LibraryError::PinMismatch { .. }) => {}
            other => panic!("a flipped module byte must be refused, got {other:?}"),
        }
        let ipath = cache.join(INDEX_FILE);
        let mut ib = std::fs::read(&ipath).expect("read index");
        let last = ib.len() - 1;
        ib[last] ^= 0x80;
        std::fs::write(&ipath, &ib).expect("write index");
        match Library::open(cache, Some(&report.pin)) {
            Err(LibraryError::PinMismatch { .. }) => {}
            other => panic!("a flipped index byte must be refused, got {other:?}"),
        }
    });
}

/// G-5c: a cache of format version 0 is refused (index and module files),
/// even when its pins match its bytes.
#[test]
fn planted_format_version_zero_is_refused() {
    let dir = unpack("v0");
    let cache = dir.join("cache-v0");
    let (d, c) = (dir.clone(), cache.clone());
    let report = build(
        &DumpDir::open(d).expect("dump"),
        &c,
        &BuildOptions {
            expected_verified: Some(1576),
            keep_env: false,
            write_version: Some(0),
            expected_overrides: None,
        },
    )
    .expect("a version-0 cache can be written for the test");
    assert_ne!(FORMAT_VERSION, 0);
    let pin = std::fs::read_to_string(cache.join(PIN_FILE)).expect("pin");
    assert_eq!(pin.trim(), report.pin);
    match Library::open(&cache, None) {
        Err(LibraryError::FormatVersion { found: 0, .. }) => {}
        other => panic!("a version-0 index must be refused, got {other:?}"),
    }
    let index_bytes = std::fs::read(cache.join(INDEX_FILE)).expect("index");
    assert!(matches!(
        open_index(&index_bytes, &report.pin),
        Err(LibraryError::FormatVersion { found: 0, .. })
    ));
    let module = std::fs::read(cache.join("m0000.oxlib")).expect("module 0");
    assert!(matches!(
        ModuleFile::open(&module, &sha256_hex(&module), "m0000.oxlib"),
        Err(LibraryError::FormatVersion { found: 0, .. })
    ));
    std::fs::remove_dir_all(&dir).ok();
}

/// G-5b: an entry naming a constant the export does not have fails the
/// cross-check.
#[test]
fn planted_absent_constant_entry_fails_the_cross_check() {
    let dir = unpack("absent");
    let dump = DumpDir::open(&dir).expect("dump");
    let p = dump.read_space(DumpLevel::Private).expect("private space");
    let mut pt = dump
        .read_tables(DumpLevel::Private)
        .expect("private tables");
    let manifest = dump.manifest().expect("manifest");
    let counts = dump.counts(DumpLevel::Private).expect("counts");
    // A `reducibility` entry whose constant is a module name (not a constant).
    let mut row = pt.reducibility[0].clone();
    let module_name = pt.module[0].module.0;
    row.name.0 = module_name;
    pt.reducibility[0] = row;
    let r = cross_check(
        DumpLevel::Private,
        &p,
        &pt,
        &manifest,
        counts.as_ref(),
        None,
        &LevelFiles::of(&dump, DumpLevel::Private),
    );
    assert!(!r.passed());
    assert!(
        r.outcome_total(RefOutcome::Unexplained) >= 1,
        "{}",
        r.render()
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// G-5d: a visibility record that exposes a hidden value makes G-2 fail.
#[test]
fn planted_exposed_hidden_value_fails_g2() {
    with_built("expose", |dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let estore = DumpDir::open(dump)
            .expect("dump")
            .read_space(DumpLevel::Exported)
            .expect("exported space");
        let g2 = g2_exported(&library, &estore, G2Plant::ExposeHiddenValue).expect("g2");
        assert!(
            g2.planted_at.is_some(),
            "a theorem with a hidden value exists"
        );
        assert!(!g2.passed());
        assert!(g2.differing >= 1);
    });
}

/// The pack is readable by the decompressor the crate uses, and every file
/// of the unpacked dump matches its manifest row.
#[test]
fn unpacked_files_match_the_manifest() {
    let dir = unpack("manifest");
    let manifest = DumpDir::open(&dir)
        .expect("dump")
        .manifest()
        .expect("manifest");
    for (path, row) in &manifest {
        let bytes = std::fs::read(Path::new(&dir).join(path)).expect("file");
        assert_eq!(sha256_hex(&bytes), row.sha256, "{path}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// GK-2: the structural hash of every closure constant, computed from the
/// cache's records, equals real Lean's (`libraryprobe hash`, the probe's
/// lines of the closure's constants, packed by `make_closure`), at the
/// private and the exported level; a binder name changed on the way into the
/// cache and a misread Nat literal each turn it red, naming a constant.
#[test]
fn hash_gate_matches_lean_and_catches_planted_faults() {
    with_built("hash", |dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let private = read_probe_hashes(&dump.join("const-hash/private.tsv")).expect("private");
        let exported = read_probe_hashes(&dump.join("const-hash/exported.tsv")).expect("exported");
        assert_eq!(private.len(), 1835);
        assert_eq!(exported.len(), 1627);
        let r = hash_gate(&library, &private, Some(&exported), HashPlant::None).expect("hash");
        assert!(r.passed(0, 0), "{}", r.private.render("private"));
        assert_eq!(r.private.compared, 1835);
        assert_eq!(r.exported.as_ref().map(|e| e.compared), Some(1627));
        for plant in [HashPlant::BinderName, HashPlant::NatLiteral] {
            let r = hash_gate(&library, &private, Some(&exported), plant).expect("hash");
            assert!(!r.passed(0, 0), "{plant:?} not caught");
            assert!(r.private.differing >= 1, "{plant:?}");
            assert!(r.planted_at.is_some(), "{plant:?}: no constant named");
            assert!(
                r.private.examples.iter().any(|e| e.contains(':')),
                "{plant:?}: {:?}",
                r.private.examples
            );
        }
    });
}

/// Rewrite one line of a dump's table file: `edit` gets the line's JSON
/// value; the first line it changes (returns `true` for) is written back.
fn edit_table_line(
    dump_dir: &Path,
    level: &str,
    file: &str,
    edit: impl Fn(&mut serde_json::Value) -> bool,
) {
    let path = dump_dir.join(format!("tables.{level}")).join(file);
    let text = std::fs::read_to_string(&path).expect("table file");
    let mut done = false;
    let mut out = String::new();
    for line in text.lines() {
        let mut v: serde_json::Value = serde_json::from_str(line).expect("json line");
        if !done && edit(&mut v) {
            done = true;
            out.push_str(&v.to_string());
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    assert!(done, "no line of {file} edited");
    std::fs::write(&path, out).expect("write table file");
}

/// Drop the last line of a dump's table file.
fn drop_last_table_line(dump_dir: &Path, level: &str, file: &str) {
    let path = dump_dir.join(format!("tables.{level}")).join(file);
    let text = std::fs::read_to_string(&path).expect("table file");
    let mut lines: Vec<&str> = text.lines().collect();
    assert!(lines.pop().is_some(), "{file} is empty");
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    std::fs::write(&path, out).expect("write table file");
}

/// The table gate at the three levels, one level's store at a time.
fn table_gate_all(
    library: &Library,
    dump: &DumpDir,
) -> oxilean_library::table_gate::TableGateReport {
    use oxilean_library::table_gate::{table_round_trip, TableGateReport};
    let mut r = TableGateReport::default();
    for level in DumpLevel::ALL {
        let store = dump.read_space(level).expect("space");
        let one = table_round_trip(library, dump, &[(level, &store)]).expect("gate runs");
        r.modules = one.modules;
        r.levels.extend(one.levels);
        r.tables.extend(one.tables);
        r.examples.extend(one.examples);
    }
    r
}

/// GK-5: the cache's tables equal the dump's rows, module by module, at the
/// three levels, the expected side grouped from the dump's files without the
/// builder; a table that disagrees (an instance priority changed and one
/// reducibility row dropped in the dump's private files after the build:
/// the verifier's `cache_tables` mutation seen from the other side) turns
/// the gate red by table, the other levels staying green.
#[test]
fn table_round_trip_gate_passes_and_catches_planted_faults() {
    with_built("tablegate", |dump_dir, cache, _report, _env| {
        let dump = DumpDir::open(dump_dir).expect("dump");
        let library = Library::open(cache, None).expect("the cache opens");
        let ok = table_gate_all(&library, &dump);
        assert!(ok.passed(), "{}", ok.render());
        for level in DumpLevel::ALL {
            let t = dump.read_tables(level).expect("tables");
            let n = ok.levels.get(level.label()).map_or(0, |(n, _)| *n);
            // every record but the exported `visibility` rows (gated by G-2)
            assert_eq!(
                n as usize,
                t.total() - t.visibility.len(),
                "{}",
                ok.render()
            );
        }

        edit_table_line(dump_dir, "private", "instance.jsonl", |v| {
            match v.get("priority").and_then(serde_json::Value::as_u64) {
                Some(p) => {
                    v["priority"] = serde_json::Value::from(p + 1);
                    true
                }
                None => false,
            }
        });
        drop_last_table_line(dump_dir, "private", "reducibility.jsonl");
        let r = table_gate_all(&library, &dump);
        assert!(!r.passed());
        let diff = |t: &str| r.tables.get(&("private", t)).map(|(_, d)| *d);
        assert_eq!(diff("instance"), Some(1), "{}", r.render());
        assert!(
            diff("reducibility").is_some_and(|d| d >= 1),
            "{}",
            r.render()
        );
        for l in ["exported", "server"] {
            assert_eq!(r.levels.get(l).map(|(_, d)| *d), Some(0), "{}", r.render());
        }
    });
}

/// Final check, carry entry 8: `verify` recomputes the table digest of every
/// cache file and level; a cache whose tables are not its dump's (the
/// verifier's `cache_tables` mutation: an instance priority changed and one
/// reducibility row dropped in a module file's private tables, the file and
/// index pins rewritten to match) fails `verify`, naming the file.
#[test]
fn verify_catches_a_wrong_table_in_the_cache() {
    use oxilean_library::cache::format::{decode, encode};
    use oxilean_library::cache::index::encode_index;
    use oxilean_library::cache::module::encode_module_file;
    with_built("verifytables", |_dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        assert_eq!(library.index().levels, ["private", "exported", "server"]);
        assert!(library.index().table_digests.len() > library.index().modules.len());
        let v = oxilean_library::verify::verify_here(cache, None).expect("verify");
        assert!(v.passed(), "{:?}", v.tables);
        // a module file whose private tables have an instance and a reducibility row
        let slot = (0..library.index().modules.len())
            .find(|&k| {
                let t = library
                    .open_module(k)
                    .and_then(|mut m| m.tables(DumpLevel::Private))
                    .expect("tables");
                !t.instance.is_empty() && !t.reducibility.is_empty()
            })
            .expect("a module with instances and reducibility rows");
        let mut mf = library.open_module(slot).expect("module");
        let head = mf.head.clone();
        let mut body = mf.body().expect("body").clone();
        let mut t: oxilean_library::tables::TableSet =
            decode(&body.tables_private).expect("decode tables");
        t.instance.first_mut().expect("an instance").priority += 1;
        t.reducibility.pop();
        body.tables_private = encode(&t).expect("encode tables");
        let bytes = encode_module_file(&head, &body, FORMAT_VERSION).expect("encode module");
        let mut index = library.index().clone();
        let entry = &mut index.modules[slot];
        std::fs::write(cache.join(&entry.file), &bytes).expect("write module");
        entry.sha256 = sha256_hex(&bytes);
        entry.bytes = bytes.len() as u64;
        let file = entry.file.clone();
        let ib = encode_index(&index, FORMAT_VERSION).expect("encode index");
        std::fs::write(cache.join(INDEX_FILE), &ib).expect("write index");
        std::fs::write(
            cache.join(PIN_FILE),
            oxilean_library::cache::index::pin_of(&ib),
        )
        .expect("write pin");
        let v = oxilean_library::verify::verify_here(cache, None).expect("verify");
        assert!(!v.passed());
        assert_eq!(v.tables.levels.get("private").map(|(_, d)| *d), Some(1));
        assert!(
            v.tables.examples.iter().any(|e| e.contains(&file)),
            "{:?}",
            v.tables.examples
        );
        // the records and the environment still verify: only the tables differ
        assert_eq!(v.failed, 0);
        assert!(v.diff.equal());
    });
}

/// The `decl_range` and `doc_string` rows a loaded environment sees at
/// `level` (every module loaded), through the loader's table reader.
fn loader_doc_rows(library: &Library, level: DumpLevel) -> (usize, usize) {
    let mut env = library.load_level(level).expect("load");
    let n = env.modules().count();
    let (mut ranges, mut docs) = (0, 0);
    for k in 0..n {
        let t = env.server_tables(k).expect("tables");
        ranges += t.decl_range.len();
        docs += t.doc_string.len();
    }
    (ranges, docs)
}

/// GK-9: the loader reads the server level's own tables (declaration ranges
/// and docstrings, which the exported level does not have), and a server
/// table stored apart (equal to neither other level) is read back as stored
/// while `verify` names it as the one differing server table.
#[test]
fn loader_reads_server_tables_and_a_table_stored_apart() {
    use oxilean_library::cache::format::{decode, encode};
    use oxilean_library::cache::index::encode_index;
    use oxilean_library::cache::module::encode_module_file;
    use oxilean_library::tables::{TableId, TableSet};
    with_built("servertables", |_dump, cache, report, _env| {
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let (pr, pd) = loader_doc_rows(&library, DumpLevel::Private);
        let (er, ed) = loader_doc_rows(&library, DumpLevel::Exported);
        let (sr, sd) = loader_doc_rows(&library, DumpLevel::Server);
        assert!(sr > 0 && sd > 0, "server decl_range {sr}, doc_string {sd}");
        assert_eq!((er, ed), (0, 0), "the exported level has no ranges or docs");
        assert!(pr >= sr && pd >= sd, "private {pr}/{pd}, server {sr}/{sd}");
        // a module whose server decl_range is stored once with another level
        let pos = TableId::ALL
            .iter()
            .position(|&t| t == TableId::DeclRange)
            .and_then(|k| u16::try_from(k).ok())
            .expect("decl_range id");
        let slot = (0..library.index().modules.len())
            .find(|&k| {
                let mut m = library.open_module(k).expect("module");
                let body = m.body().expect("body").clone();
                body.server_same.iter().any(|&(t, _)| t == pos)
                    && m.tables(DumpLevel::Server)
                        .expect("tables")
                        .decl_range
                        .len()
                        > 1
            })
            .expect("a module with a shared server decl_range of two rows or more");
        let mut mf = library.open_module(slot).expect("module");
        let head = mf.head.clone();
        let server = mf.tables(DumpLevel::Server).expect("server tables");
        let mut body = mf.body().expect("body").clone();
        // store the server decl_range apart, one row shorter
        body.server_same.retain(|&(t, _)| t != pos);
        let mut apart: TableSet = decode(&body.tables_server).expect("decode");
        apart.copy_table_from(&server, TableId::DeclRange);
        apart.decl_range.pop();
        let want = apart.decl_range.clone();
        body.tables_server = encode(&apart).expect("encode");
        let bytes = encode_module_file(&head, &body, FORMAT_VERSION).expect("encode module");
        let mut index = library.index().clone();
        let entry = &mut index.modules[slot];
        std::fs::write(cache.join(&entry.file), &bytes).expect("write module");
        entry.sha256 = sha256_hex(&bytes);
        entry.bytes = bytes.len() as u64;
        let ib = encode_index(&index, FORMAT_VERSION).expect("encode index");
        std::fs::write(cache.join(INDEX_FILE), &ib).expect("write index");
        std::fs::write(
            cache.join(PIN_FILE),
            oxilean_library::cache::index::pin_of(&ib),
        )
        .expect("write pin");
        let reopened = Library::open(cache, None).expect("reopen");
        let mut m = reopened.open_module(slot).expect("module");
        let got = m.tables(DumpLevel::Server).expect("server tables");
        assert_eq!(got.decl_range, want, "the table stored apart is read back");
        assert_eq!(
            m.tables(DumpLevel::Private)
                .expect("private")
                .decl_range
                .len(),
            server.decl_range.len(),
            "the private level is untouched"
        );
        let v = oxilean_library::verify::verify_here(cache, None).expect("verify");
        assert!(!v.passed());
        assert_eq!(v.tables.levels.get("server").map(|(_, d)| *d), Some(1));
        assert_eq!(v.tables.levels.get("private").map(|(_, d)| *d), Some(0));
    });
}

/// GK-17: the checked-in closure's cache opened from in-memory bytes gives
/// the same constants and tables as through the directory.
#[test]
fn cache_opens_from_memory_like_from_the_directory() {
    with_built("memory", |_dump, cache, report, _env| {
        use oxilean_library::loader::MemorySource;
        let from_dir = Library::open(cache, Some(&report.pin)).expect("directory");
        let mem = MemorySource::from_dir(cache).expect("read into memory");
        let from_mem = Library::open_source(Box::new(mem), Some(&report.pin)).expect("memory");
        assert_eq!(
            from_dir.index().modules.len(),
            from_mem.index().modules.len()
        );
        let mut a = from_dir.load_level(DumpLevel::Private).expect("load dir");
        let mut b = from_mem
            .load_level(DumpLevel::Private)
            .expect("load memory");
        let ca = a.constants().expect("decode dir").clone();
        let cb = b.constants().expect("decode memory");
        assert_eq!(ca.len(), cb.len());
        assert!(ca.len() >= 1835);
        for (n, ci) in &ca {
            assert_eq!(cb.get(n), Some(ci), "{n:?}");
        }
        for slot in 0..from_dir.index().modules.len() {
            for level in DumpLevel::ALL {
                let ta = from_dir.open_module(slot).and_then(|mut m| m.tables(level));
                let tb = from_mem.open_module(slot).and_then(|mut m| m.tables(level));
                assert_eq!(ta.expect("dir tables"), tb.expect("memory tables"));
            }
        }
        // a file the source lacks is an error, not a panic
        let empty = oxilean_library::loader::MemorySource::new();
        assert!(Library::open_source(Box::new(empty), Some(&report.pin)).is_err());
    });
}

/// The SHA-256 of the uncompressed payloads (head, then body) of every
/// module file of the closure's cache, in index order, then the global file
/// (GK-18 golden value). A change of the encoding configuration, of a field
/// or of the order of two fields changes it; such a change bumps
/// `FORMAT_VERSION` and this value together.
///
/// Until wave E1 the payloads also held the kernel overrides (`build.rs`): the recursors as the
/// kernel's legacy derivation made them, so a change of that derivation changed this value
/// without a change of the format (`6ac20465…` became `3e94b9b8…` on 2026-12-08 when the binder
/// kinds of a derived recursor's type began to follow Lean's `infer_implicit`, `oxilean-kernel`,
/// `inductive/derive.rs`). Since E1 the replay installs the constants of the kernel's port of
/// Lean's `add_inductive` and `add_quot`, the build has no override (G11-OVERRIDES: 0 of every
/// kind), and format 6 stores the `isProp` bit: the value below is the format-6 payload, and the
/// legacy derivation no longer reaches it.
const GOLDEN_PAYLOAD_SHA256: &str =
    "1df5859ddc09ea6e3a36fb8ffd461fc28543b29e07d3098aaef943b09ddf0a3e";

fn payload_digest(cache: &Path) -> String {
    use sha2::{Digest, Sha256};
    let library = Library::open(cache, None).expect("open");
    let mut files: Vec<String> = library
        .index()
        .modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    files.push(library.index().global.file.clone());
    let mut h = Sha256::new();
    for f in files {
        let bytes = std::fs::read(cache.join(&f)).expect("module file");
        // magic (8) | version (4) | head length (8) | head | body length (8) | body
        let mut at = 12usize;
        for _part in 0..2 {
            let mut len = [0u8; 8];
            len.copy_from_slice(&bytes[at..at + 8]);
            let n = usize::try_from(u64::from_le_bytes(len)).expect("length");
            at += 8;
            let raw = oxiarc_zstd::decompress(&bytes[at..at + n]).expect("zstd");
            h.update((raw.len() as u64).to_le_bytes());
            h.update(&raw);
            at += n;
        }
        assert_eq!(at, bytes.len(), "{f}: trailing bytes");
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// GK-18: the payload digest is the golden value; the index records its
/// producer and the override counts; `overrides.tsv` lists every override.
#[test]
fn cache_payloads_match_the_golden_digest_and_record_the_producer() {
    with_built("golden", |_dump, cache, report, _env| {
        let digest = payload_digest(cache);
        assert_eq!(
            digest, GOLDEN_PAYLOAD_SHA256,
            "the closure cache's payloads changed"
        );
        let library = Library::open(cache, Some(&report.pin)).expect("open");
        let index = library.index();
        assert_eq!(index.producer, oxilean_library::build::producer());
        let counts: BTreeMap<String, u64> = index.override_counts.iter().cloned().collect();
        assert_eq!(counts, report.overrides);
        let tsv = std::fs::read_to_string(cache.join(oxilean_library::build::OVERRIDES_FILE))
            .expect("overrides.tsv");
        let total: u64 = report.overrides.values().sum();
        assert_eq!(
            tsv.lines().count() as u64,
            total + 1,
            "a header and one row per override"
        );
    });
}

/// GK-18: a build whose override counts are not the expected ones writes no
/// cache.
#[test]
fn a_wrong_expected_override_count_refuses_the_build() {
    on_big_stack(|| {
        let dump = unpack("overrides");
        let cache = dump.join("cache");
        let mut expected = BTreeMap::new();
        expected.insert("rec".to_string(), 1_000_000u64);
        let r = build_here(
            &DumpDir::open(&dump).expect("dump"),
            &cache,
            &BuildOptions {
                expected_verified: Some(1576),
                keep_env: false,
                write_version: None,
                expected_overrides: Some(expected),
            },
        );
        match r {
            Err(LibraryError::Replay(m)) => assert!(m.contains("kernel overrides"), "{m}"),
            other => panic!(
                "expected a refused build, got {:?}",
                other.map(|o| o.report.pin)
            ),
        }
        assert!(!cache.join(INDEX_FILE).exists());
        std::fs::remove_dir_all(&dump).ok();
    });
}

/// G11-SHAPES (wave E1, decision G11.b): per shape, the recursors the
/// kernel's port of Lean's `add_inductive` makes from the inductive
/// declaration (types and constructors only) equal the recursor records of
/// the closure's `Init.ndjson` under `Expr.equal` (`Sharing::Equal`), and the
/// four quotient primitives of Lean's `add_quot` equal their records. The
/// records are decoded from Lean's export; no expected term is written by
/// hand. One replay of the closure feeds every shape's test.
fn g11_shape_outcomes() -> &'static HashMap<String, Option<String>> {
    static OUTCOMES: OnceLock<HashMap<String, Option<String>>> = OnceLock::new();
    OUTCOMES.get_or_init(|| on_big_stack(g11_replay_closure))
}

/// Every recursor and quot record of the closure's export, held against the
/// constant of its name after the replay: `None` when equal, else the first
/// difference (or why there is no constant to hold it against).
fn g11_replay_closure() -> HashMap<String, Option<String>> {
    use oxilean_export::{
        first_difference, read_streaming, ExportDecl, Limits, Replayer, Sharing, CORPUS_DECL_FUEL,
    };
    use oxilean_kernel::ConstantInfo;
    let dump = unpack("g11-shapes");
    let mut replayer = Replayer::new().expect("replayer");
    replayer.set_per_decl_fuel(Some(CORPUS_DECL_FUEL));
    replayer.set_sharing(Sharing::Equal);
    let mut out = HashMap::new();
    let file = std::fs::File::open(dump.join("Init.ndjson")).expect("Init.ndjson");
    read_streaming(
        std::io::BufReader::new(file),
        Limits::corpus(),
        |decl: ExportDecl| {
            let entry = replayer.replay(&decl);
            let records: Vec<ConstantInfo> = match decl {
                ExportDecl::Inductive(b) => {
                    b.recs.into_iter().map(ConstantInfo::Recursor).collect()
                }
                ExportDecl::Quot(q) => vec![ConstantInfo::Quotient(q)],
                _ => Vec::new(),
            };
            for record in records {
                let verdict = if !entry.outcome.is_checked() {
                    Some(format!(
                        "its declaration was not verified: {:?}",
                        entry.outcome
                    ))
                } else {
                    match replayer.env().find(record.name()) {
                        Some(made) => first_difference(&record, made, Sharing::Equal),
                        None => Some("not in the environment after the replay".to_string()),
                    }
                };
                out.insert(record.name().to_string(), verdict);
            }
            Ok(())
        },
    )
    .expect("read the closure's export");
    std::fs::remove_dir_all(&dump).ok();
    out
}

/// The named records were replayed and each equals the kernel's constant.
fn assert_g11_shape(records: &[&str]) {
    let outcomes = g11_shape_outcomes();
    for name in records {
        match outcomes.get(*name) {
            Some(None) => {}
            Some(Some(diff)) => {
                panic!("{name}: the port's constant differs from Lean's record: {diff}")
            }
            None => panic!("{name}: no such record in the closure's export"),
        }
    }
}

macro_rules! g11_shape {
    ($test:ident, $($record:expr),+) => {
        #[test]
        fn $test() {
            assert_g11_shape(&[$($record),+]);
        }
    };
}

g11_shape!(g11_shape_enumeration_bool, "Bool.rec");
g11_shape!(g11_shape_recursive_nat, "Nat.rec");
g11_shape!(g11_shape_recursive_list, "List.rec");
g11_shape!(g11_shape_indexed_eq, "Eq.rec");
g11_shape!(g11_shape_structure_prod, "Prod.rec");
g11_shape!(g11_shape_structure_subtype, "Subtype.rec");
g11_shape!(g11_shape_prop_and, "And.rec");
g11_shape!(g11_shape_prop_or, "Or.rec");
g11_shape!(g11_shape_prop_exists, "Exists.rec");
g11_shape!(g11_shape_prop_acc, "Acc.rec");
g11_shape!(g11_shape_prop_decidable, "Decidable.rec");
g11_shape!(
    g11_shape_out_param_stripped,
    "HAdd.rec",
    "HMul.rec",
    "HAppend.rec",
    "HPow.rec"
);
g11_shape!(
    g11_shape_nested_without_parameters_syntax,
    "Lean.Syntax.rec",
    "Lean.Syntax.rec_1",
    "Lean.Syntax.rec_2"
);
g11_shape!(
    g11_shape_quotient_primitives,
    "Quot",
    "Quot.mk",
    "Quot.lift",
    "Quot.ind"
);
