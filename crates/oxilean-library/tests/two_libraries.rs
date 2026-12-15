//! A library over a base on the checked-in two-library closure (wave E1,
//! step S7a; decisions D2.5 of wave E0 and K2.g): `Std` over `Init`.
//!
//! `testdata/init-std-closure.pack.zst` holds two reduced dumps, `Init/` and
//! `Std/` (made by `examples/make_closure.rs --over`, see `NOTICE`), the
//! second a layered dump whose `bases.tsv` pins the first. Its seeds cross
//! the boundary between the libraries:
//!
//! * a constant of `Std` that uses constants of `Init`;
//! * `Nat.repeat.eq_def`, the constant `Init` owns that the environment of
//!   `import Std` resolves to the copy of a module of `Std`, and `Id.run.eq_1`,
//!   which `Init` owns and two modules of `Std` realize again;
//! * a name with two rows inside `Std` (`Option.orElse.eq_1`);
//! * constants of `Init.Data.Iterators.Lemmas.Monadic.Basic`, the module a
//!   `module` file reaches without data through `Init` and with data
//!   through `Std`;
//! * constants of modules reached through a private import only
//!   (`Init.Data.Iterators.Lemmas.Basic`, `Std.Time.Zoned.Database.PosixTz`).
//!
//! The tests build the cache of each library (the second over the first),
//! and run on them the layered G-1, the layered loader gate, the gates
//! G-K2-RESOLVE and G-K2-SHARE of the layered environment against real
//! Lean's header processing (the probes of the pack), and the planted
//! faults: a lookup that skips the resolution table, parts keyed by name
//! only, a session over another base, a base row without its copy.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use oxilean_kernel::{Environment, KernelEnv, Name};
use oxilean_library::build::{
    build_here, build_layered_here, BuildOptions, BuildReport, CHECK_STACK_BYTES,
};
use oxilean_library::cache::index::{encode_layered_index, open_layered_index, pin_of, INDEX_FILE};
use oxilean_library::cache::module::{
    encode_module_file, sha256_hex, CComp, Holder, ModuleBody, ModuleFile, ModuleHead,
};
use oxilean_library::closure::Header;
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::env::gate::base_gate;
use oxilean_library::env::{EnvPlant, HeaderBase, LibrarySession};
use oxilean_library::hash::HashPlant;
use oxilean_library::header_gate::HeaderPlant;
use oxilean_library::layered::{
    g1_layered, session_dump_header, session_header_gate, session_label, LayeredDump,
};
use oxilean_library::loader::{module_of_text, module_text, CacheSource, Library};
use oxilean_library::table_gate::{table_round_trip_over, verify_global_as_base};

const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/init-std-closure.pack.zst"
);

/// The other closure of the crate (one library): a cache of `Init` built
/// from another dump, for the test of the base's pin.
const OTHER_PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/init-closure.pack.zst"
);

/// The declaration records of the two reduced dumps (`make_closure --over`
/// printed them when the pack was made): one replay event each.
const INIT_EVENTS: u64 = 144;
const STD_EVENTS: u64 = 8;
/// The constants of the two closures.
const INIT_CONSTANTS: u64 = 212;
const STD_CONSTANTS: u64 = 10;
/// The constant rows of `Std`'s reduced dump whose name has no first row in
/// it (the record is `Init`'s): two of `Id.run.eq_1`, one of
/// `Nat.repeat.eq_def` (counted in the dump's `constant` table).
const BASE_ROWS: u64 = 3;
/// The tables without a module of the reduced dumps, with their rows, the
/// same in both libraries at every level (counted in the dumps' files).
const PROCESS_TABLES: [(&str, u64); 3] = [
    ("builtin_simproc", 36),
    ("builtin_simproc_decl", 39),
    ("option", 700),
];

/// The constant `Init` owns that the environment of `import Std` resolves to
/// a copy of a module of `Std` whose value differs.
const REPLACED: &str = "Nat.repeat.eq_def";

/// The headers of an importer of `Std` whose real-Lean probe output the pack
/// holds (`Std/headers/`), and of an importer of `Init` (`Init/headers/`).
const STD_HEADERS: [&str; 6] = [
    "plain-std",
    "prelude-std",
    "module-std",
    "module-std-server",
    "module-prelude-std",
    "dump-exported",
];
const INIT_HEADERS: [&str; 2] = ["plain-init", "module-init"];

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory below the system temp directory.
fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("oxilean-two-{tag}-{}-{n}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Unpack a pack into a directory.
fn unpack(pack: &str, dir: &Path) {
    let z = std::fs::read(pack).expect("read the pack");
    let raw = oxiarc_zstd::decompress(&z).expect("decompress the pack");
    let header = b"OXLIBPACK1\n";
    assert!(raw.starts_with(header), "pack magic");
    let mut rest = &raw[header.len()..];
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
    }
}

fn options(events: u64, keep_env: bool) -> BuildOptions {
    BuildOptions {
        expected_verified: Some(events),
        keep_env,
        write_version: None,
        expected_overrides: Some(std::collections::BTreeMap::new()),
    }
}

/// The two caches of the pack.
struct Two {
    /// The directory the pack was unpacked into (`Init/`, `Std/`).
    dir: PathBuf,
    init: Arc<Library>,
    std: Arc<Library>,
    /// The report of the build of `Std`'s cache.
    report: BuildReport,
    /// The environment that build replayed (`Init`'s export, then `Std`'s).
    env: Environment,
}

impl Two {
    fn session(&self, plant: EnvPlant) -> LibrarySession {
        LibrarySession::planted(vec![Arc::clone(&self.init), Arc::clone(&self.std)], plant)
            .expect("session")
            .keeping_files(true)
    }

    fn probe(&self, library: &str, header: &str) -> PathBuf {
        self.dir.join(library).join("headers").join(header)
    }
}

/// Build the cache of `Std`'s closure over `Init`'s cache into `out`.
fn build_std(dir: &Path, init: &Arc<Library>, out: &Path) -> (BuildReport, Environment) {
    let layered = LayeredDump::open(dir.join("Std"), &[dir.join("Init")]).expect("layered dump");
    let built = build_layered_here(
        &layered,
        std::slice::from_ref(init),
        out,
        &options(STD_EVENTS, true),
    )
    .expect("the closure of Std builds over Init's cache");
    (built.report, built.env.expect("the replayed environment"))
}

/// Unpack the pack, build the two caches, and run `f` on a thread with the
/// checking stack.
fn with_two(tag: &'static str, f: impl FnOnce(&Two) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || {
            let dir = temp_dir(tag);
            unpack(PACK, &dir);
            let init_cache = dir.join("cache-Init");
            let built = build_here(
                &DumpDir::open(dir.join("Init")).expect("dump"),
                &init_cache,
                &options(INIT_EVENTS, false),
            )
            .expect("the closure of Init builds");
            let init =
                Arc::new(Library::open(&init_cache, Some(&built.report.pin)).expect("open Init"));
            let std_cache = dir.join("cache-Std");
            let (report, env) = build_std(&dir, &init, &std_cache);
            let std = Arc::new(Library::open(&std_cache, Some(&report.pin)).expect("open Std"));
            f(&Two {
                dir: dir.clone(),
                init,
                std,
                report,
                env,
            });
            std::fs::remove_dir_all(&dir).ok();
        })
        .expect("spawn")
        .join()
        .expect("join");
}

fn gates_dir(list: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/lean-library-dump/gates")
        .join(list)
}

/// The text and server flag of a header of the pack: of the list of
/// `library` (`Init`: `gates/headers`, `Std`: `gates/headers-std`), or the
/// dump's own exported header.
fn pack_header(two: &Two, library: &str, name: &str) -> (String, bool) {
    if name == "dump-exported" {
        // of a library over a base: the modules of both, the base's first
        let header = if library == "Std" {
            session_dump_header(&two.session(EnvPlant::None), DumpLevel::Exported)
        } else {
            two.init.dump_header(DumpLevel::Exported)
        };
        return (header.text(), false);
    }
    let dir = gates_dir(if library == "Std" {
        "headers-std"
    } else {
        "headers"
    });
    let list = std::fs::read_to_string(dir.join("headers.tsv")).expect("header list");
    let row = list
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .find(|p| p[0] == name)
        .unwrap_or_else(|| panic!("{name}: not a header of the list"));
    (
        std::fs::read_to_string(dir.join(row[1])).expect("header text"),
        row[2] == "1",
    )
}

fn name(text: &str) -> Name {
    let mut n = Name::anonymous();
    for c in text.split('.') {
        n = match c.parse::<u64>() {
            Ok(i) => n.append_num(i),
            Err(_) => n.append_str(c.to_string()),
        };
    }
    n
}

/// The cache of `Std` is built over `Init`'s: every event of both exports
/// verifies, no kernel override, the base's records are not written again,
/// the index names the base by its pin, and what the session loads for
/// `import Std` is the replayed environment up to the one named constant.
#[test]
fn the_cache_of_a_library_over_its_base() {
    with_two("build", |two| {
        let r = &two.report;
        assert_eq!((r.base_verified, r.verified), (INIT_EVENTS, STD_EVENTS));
        assert_eq!((r.unsupported, r.rejected), (0, 0));
        assert_eq!(
            (r.base_constants, r.constants),
            (INIT_CONSTANTS, STD_CONSTANTS)
        );
        assert_eq!(r.env_constants, INIT_CONSTANTS + STD_CONSTANTS);
        assert!(r.overrides.is_empty(), "{:?}", r.overrides);
        // rows whose record the base holds: served from the module's own copy
        assert_eq!(r.base_rows, BASE_ROWS);
        // the tables without a module are Lean's own: the same in both libraries, stored once
        let mut as_base = r.global_as_base.clone();
        as_base.sort();
        let mut want: Vec<String> = DumpLevel::ALL
            .iter()
            .flat_map(|l| {
                PROCESS_TABLES
                    .iter()
                    .map(move |(t, n)| format!("{} {t} ({n})", l.label()))
            })
            .collect();
        want.sort();
        assert_eq!(as_base, want);
        let layer = two.std.layer().expect("a layer record");
        assert_eq!(layer.bases.len(), 1);
        assert_eq!(layer.bases[0].pin, two.init.pin());
        assert_eq!(module_text(&layer.bases[0].root_module), "Init");
        assert_eq!(
            layer.bases[0].modules,
            two.init.index().modules.len() as u64
        );
        assert!(two.init.layer().is_none());
        // a module file of Std has the environment index of the dump: after the base's
        let first = &two.std.index().modules[0];
        assert_eq!(u64::from(first.env_idx), layer.bases[0].modules);
        // every row of a base's record is in the third state, with a copy and no slot
        let mut base_rows = 0u64;
        for slot in 0..two.std.index().modules.len() {
            let file = two.std.open_module(slot).expect("module file");
            for c in &file.head.consts {
                if c.holder == Holder::Base {
                    base_rows += 1;
                    assert!(c.copy.is_some() && c.decl.is_none());
                }
            }
        }
        assert_eq!(base_rows, r.base_rows);

        // the layered G-1
        let session = two.session(EnvPlant::None);
        assert_eq!(session_label(&session), "Std over Init");
        let g1 = g1_layered(&session, &two.env).expect("G-1");
        assert!(g1.passed(), "{g1:?}");
        assert_eq!(g1.loaded, INIT_CONSTANTS + STD_CONSTANTS);
        assert_eq!(g1.base_constants, INIT_CONSTANTS);
        assert_eq!(g1.replaced, vec![format!("{REPLACED}: value")]);
        assert_eq!(g1.equal + 1, g1.compared);

        // the tables: the library's own against its dump, the tables stored
        // "as the base's" against the base's cache
        let (tables, differing) =
            verify_global_as_base(&two.std, &two.init).expect("as the base's");
        assert_eq!(tables as usize, layer.global_as_base.len());
        assert_eq!(tables as usize, 3 * PROCESS_TABLES.len());
        assert!(differing.is_empty(), "{differing:?}");
        let dump = DumpDir::open(two.dir.join("Std")).expect("dump");
        for level in DumpLevel::ALL {
            let store = dump.read_space(level).expect("space");
            let t = table_round_trip_over(&two.std, Some(&two.init), &dump, &[(level, &store)])
                .expect("table round trip");
            assert!(t.passed(), "{}", t.render());
        }

        // the build is deterministic: the same pin again
        let again = two.dir.join("cache-Std-again");
        let (report, _) = build_std(&two.dir, &two.init, &again);
        assert_eq!(report.pin, two.report.pin);
    });
}

/// The layered loader gate and G-K2-RESOLVE on every header of the pack:
/// modules, order, flags, every constant's full hash and every lookup equal
/// real Lean's header processing, through the lazy loader and through the
/// layered environment; with the planted faults.
#[test]
fn headers_over_two_libraries_load_what_lean_loads() {
    with_two("headers", |two| {
        let session = two.session(EnvPlant::None);
        let skipping = two.session(EnvPlant::SkipResolution);
        let mut resolved = 0;
        let cases = STD_HEADERS
            .iter()
            .map(|h| ("Std", *h))
            .chain(INIT_HEADERS.iter().map(|h| ("Init", *h)));
        for (library, header) in cases {
            let (text, server) = pack_header(two, library, header);
            let probe = two.probe(library, header);
            // the lazy loader over the session
            let l = session_header_gate(&session, &text, server, &probe, HeaderPlant::default())
                .unwrap_or_else(|e| panic!("{header}: {e}"));
            assert!(l.passed(), "{header}: {}\n{:?}", l.render(), l.examples);
            assert!(l.hashes.compared > 0, "{header}: {}", l.render());
            // planted: a binder name changed on the way into the hasher
            let planted = HeaderPlant {
                hash: HashPlant::BinderName,
                ..HeaderPlant::default()
            };
            let p = session_header_gate(&session, &text, server, &probe, planted)
                .unwrap_or_else(|e| panic!("{header}: {e}"));
            assert!(
                !p.passed() && p.hashes.differing > 0,
                "{header}: {}",
                p.render()
            );
            // the layered environment
            let b = base_gate(&session, &text, server, &probe)
                .unwrap_or_else(|e| panic!("{header}: {e}"));
            assert!(b.passed(), "{header}: {}\n{:?}", b.render(), b.examples);
            assert_eq!(b.hashes.compared, l.hashes.compared, "{header}");
            resolved += b.resolved;
            if header == "plain-std" {
                // the whole of both closures; the names with rows in several modules
                // (`Id.run.eq_1`, `Nat.repeat.eq_def`, `Option.orElse.eq_1`: counted in the
                // dumps' `constant` tables); and the planted fault (1)
                assert_eq!(b.base_constants, INIT_CONSTANTS + STD_CONSTANTS);
                assert_eq!(b.resolved, 3, "{}", b.render());
                let s = base_gate(&skipping, &text, server, &probe).expect("base gate");
                assert!(!s.passed(), "{}", s.render());
                assert!(
                    s.examples.iter().any(|e| e.contains(REPLACED)),
                    "{:?}",
                    s.examples
                );
            }
            if header == "plain-init" {
                assert_eq!(b.base_constants, INIT_CONSTANTS);
                // the base's headers load the same from the base's cache alone
                let alone = LibrarySession::new(vec![Arc::clone(&two.init)]).expect("session");
                let a = base_gate(&alone, &text, server, &probe).expect("base gate");
                assert!(a.passed(), "{}", a.render());
                assert_eq!(a.hashes.compared, b.hashes.compared);
            }
        }
        assert!(resolved > 0, "no name resolved among copies");
    });
}

fn base_of(two: &Two, session: &LibrarySession, library: &str, header: &str) -> Arc<HeaderBase> {
    let (text, server) = pack_header(two, library, header);
    session
        .header_base(&Header::parse(&text, server).expect("header"))
        .unwrap_or_else(|e| panic!("{header}: {e}"))
}

/// Which copy an environment keeps of the constant the base owns and a
/// module of the library realizes again: Lean's import rule over the
/// libraries of the session, per header.
#[test]
fn a_base_constant_resolves_to_the_librarys_copy() {
    with_two("resolve", |two| {
        let session = two.session(EnvPlant::None);
        let n = name(REPLACED);
        // `import Std`: several loaded modules declare it, the kept copy is a
        // module of Std's, the first row is Init's
        let over = base_of(two, &session, "Std", "plain-std");
        let (_, kept) = over
            .resolved()
            .find(|(m, _)| **m == n)
            .expect("a name of the resolution table");
        let first = over.first_row(&n).expect("first row");
        assert_ne!(kept, first);
        let module_of = |row| {
            let (part, _) = over.part_of(row).expect("part");
            module_text(part.module())
        };
        assert!(module_of(kept).starts_with("Std."), "{}", module_of(kept));
        assert!(
            module_of(first).starts_with("Init."),
            "{}",
            module_of(first)
        );
        // `import Init` in the same session: Init's own record, no table entry
        let under = base_of(two, &session, "Init", "plain-init");
        assert!(under.resolved().all(|(m, _)| *m != n));
        let std_value = over
            .find(&n)
            .and_then(|c| c.value().cloned())
            .expect("value");
        let init_value = under
            .find(&n)
            .and_then(|c| c.value().cloned())
            .expect("value");
        assert_ne!(std_value.lean_hash(), init_value.lean_hash());
        // the replayed environment has Init's record
        let replayed = two.env.find(&n).and_then(|c| c.value()).expect("value");
        assert_eq!(replayed.lean_hash(), init_value.lean_hash());
        // through `FileEnv`'s lookup as well
        let (text, server) = pack_header(two, "Std", "plain-std");
        let env = session
            .file_env(&Header::parse(&text, server).expect("header"))
            .expect("file environment");
        let found = KernelEnv::find(&env, &n)
            .and_then(|c| c.value())
            .expect("value");
        assert_eq!(found.lean_hash(), std_value.lean_hash());
        // planted fault: the lookup skips the resolution table
        let skipping = two.session(EnvPlant::SkipResolution);
        let planted = base_of(two, &skipping, "Std", "plain-std");
        let served = planted
            .find(&n)
            .and_then(|c| c.value().cloned())
            .expect("value");
        assert_eq!(served.lean_hash(), init_value.lean_hash());
    });
}

/// The parts two bases have in common: (one shared object, distinct
/// objects, of those at different part kinds).
fn shared_parts(a: &HeaderBase, b: &HeaderBase) -> (usize, usize, Vec<String>) {
    let by_module: HashMap<&[CComp], _> =
        a.modules().iter().map(|(p, _)| (p.module(), p)).collect();
    let (mut same, mut distinct, mut other_part) = (0, 0, Vec::new());
    for (p, _) in b.modules() {
        let Some(q) = by_module.get(p.module()) else {
            continue;
        };
        if Arc::ptr_eq(p, q) {
            same += 1;
        } else {
            distinct += 1;
            if p.kind() != q.kind() {
                other_part.push(module_text(p.module()));
            }
        }
    }
    (same, distinct, other_part)
}

fn parts_not_of_their_flags(base: &HeaderBase) -> usize {
    base.modules()
        .iter()
        .filter(|(p, f)| p.kind() != f.data_part())
        .count()
}

/// G-K2-SHARE across the libraries: a `module` file importing `Init` and one
/// importing `Std` share every part of `Init` except the module whose part
/// rises under `Std`; with the planted fault.
#[test]
fn parts_are_shared_across_the_libraries() {
    with_two("share", |two| {
        let session = two.session(EnvPlant::None);
        let init = base_of(two, &session, "Init", "module-init");
        let over = base_of(two, &session, "Std", "module-std");
        let (same, distinct, other_part) = shared_parts(&init, &over);
        assert_eq!(same + distinct, init.modules().len());
        assert_eq!(other_part, ["Init.Data.Iterators.Lemmas.Monadic.Basic"]);
        assert_eq!(distinct, 1);
        // the non-`module` files: every part of Init shared
        let plain_init = base_of(two, &session, "Init", "plain-init");
        let plain_std = base_of(two, &session, "Std", "plain-std");
        assert_eq!(
            shared_parts(&plain_init, &plain_std),
            (plain_init.modules().len(), 0, Vec::new())
        );
        for base in [&init, &over, &plain_init, &plain_std] {
            assert_eq!(parts_not_of_their_flags(base), 0);
        }
        // planted fault: parts keyed by the module's name only
        let planted = two.session(EnvPlant::PartsByNameOnly);
        let a = base_of(two, &planted, "Init", "module-init");
        let (text, server) = pack_header(two, "Std", "module-std");
        match planted.header_base(&Header::parse(&text, server).expect("header")) {
            Ok(b) => {
                let (same, _, _) = shared_parts(&a, &b);
                assert_eq!(
                    same,
                    a.modules().len(),
                    "the planted fault shares every part"
                );
                assert!(
                    parts_not_of_their_flags(&b) > 0,
                    "the planted fault is caught"
                );
            }
            // a wrong part can also fail to resolve: caught as well
            Err(e) => println!("planted: {e}"),
        }
    });
}

/// A session opens a library only over the base it was built over: the
/// base's root module and the pin of its cache.
#[test]
fn a_session_refuses_another_base() {
    with_two("pin", |two| {
        let refused = |libraries: Vec<Arc<Library>>| {
            LibrarySession::new(libraries)
                .err()
                .map(|e| e.to_string())
                .expect("a session that must be refused")
        };
        // no base, and the base above the library
        let alone = refused(vec![Arc::clone(&two.std)]);
        assert!(alone.contains("Init"), "{alone}");
        let reversed = refused(vec![Arc::clone(&two.std), Arc::clone(&two.init)]);
        assert!(reversed.contains("Init"), "{reversed}");
        // another cache of Init (the crate's one-library closure: another dump)
        let dir = temp_dir("other-init");
        unpack(OTHER_PACK, &dir);
        let cache = dir.join("cache");
        let built = build_here(
            &DumpDir::open(&dir).expect("dump"),
            &cache,
            &BuildOptions::default(),
        )
        .expect("the other closure builds");
        let other = Arc::new(Library::open(&cache, Some(&built.report.pin)).expect("open"));
        assert_ne!(other.pin(), two.init.pin());
        let wrong = refused(vec![Arc::clone(&other), Arc::clone(&two.std)]);
        assert!(
            wrong.contains(other.pin()) && wrong.contains(two.init.pin()),
            "{wrong}"
        );
        // the tables stored "as the base's" are held to the base's cache: against the other
        // cache (264 and 168 rows of the builtin simprocs where the pack's `Init` has 36 and
        // 39) the check names them
        let (_, differing) = verify_global_as_base(&two.std, &other).expect("as the base's");
        for table in ["private builtin_simproc", "private builtin_simproc_decl"] {
            assert!(differing.iter().any(|d| d == table), "{differing:?}");
        }
        // and the builder refuses that cache as the base of Std's dump
        let layered =
            LayeredDump::open(two.dir.join("Std"), &[two.dir.join("Init")]).expect("layered dump");
        let out = dir.join("cache-Std");
        let e = build_layered_here(&layered, &[other], &out, &options(STD_EVENTS, false))
            .err()
            .map(|e| e.to_string())
            .expect("a base cache of another dump");
        assert!(e.contains("MANIFEST.tsv"), "{e}");
        assert!(!out.join(INDEX_FILE).exists(), "no cache is written");
        // the right base is accepted
        assert!(LibrarySession::new(vec![Arc::clone(&two.init), Arc::clone(&two.std)]).is_ok());
        std::fs::remove_dir_all(&dir).ok();
    });
}

/// A cache with some files replaced.
#[derive(Debug)]
struct Replaced {
    base: Arc<dyn CacheSource>,
    files: HashMap<String, Vec<u8>>,
}

impl CacheSource for Replaced {
    fn read(&self, file: &str) -> oxilean_library::LibraryResult<Vec<u8>> {
        match self.files.get(file) {
            Some(b) => Ok(b.clone()),
            None => self.base.read(file),
        }
    }
}

/// `library` with the head and body of `module` edited and written again,
/// under the pin of the index that names the new file (so the file passes
/// its SHA-256 check: what is wrong with it is for the validation to find).
fn with_records(
    library: &Library,
    module: &str,
    edit: impl FnOnce(&mut ModuleHead, &mut ModuleBody),
) -> Arc<Library> {
    let slot = library
        .module_slot(&module_of_text(module))
        .unwrap_or_else(|| panic!("{module}: not a module of the cache"));
    let mut index = library.index().clone();
    let name = index.modules[slot].file.clone();
    let bytes = library.source().read(&name).expect("module file");
    let version = u32::from_le_bytes(bytes[8..12].try_into().expect("version bytes"));
    let mut file = ModuleFile::open(&bytes, &sha256_hex(&bytes), module).expect("module file");
    let mut body = file.body().expect("body").clone();
    let mut head = file.head.clone();
    edit(&mut head, &mut body);
    let new = encode_module_file(&head, &body, version).expect("encode module");
    index.modules[slot].sha256 = sha256_hex(&new);
    index.modules[slot].bytes = new.len() as u64;
    let index_bytes = encode_layered_index(&index, library.layer(), version).expect("encode index");
    let pin = pin_of(&index_bytes);
    assert!(open_layered_index(&index_bytes, &pin).is_ok());
    let mut files = HashMap::new();
    files.insert(name, new);
    files.insert(INDEX_FILE.to_string(), index_bytes);
    let source = Replaced {
        base: Arc::clone(library.source()),
        files,
    };
    Arc::new(Library::open_source(Box::new(source), Some(&pin)).expect("open the replaced cache"))
}

/// A row whose record a base holds is served from the module's own copy: a
/// module file whose such row has no copy is refused when its part is built,
/// not at a lookup.
#[test]
fn a_base_row_without_its_copy_is_refused() {
    with_two("base-row", |two| {
        // the module of Std that holds a copy of the replaced constant
        let session = two.session(EnvPlant::None);
        let over = base_of(two, &session, "Std", "plain-std");
        let n = name(REPLACED);
        let (_, kept) = over
            .resolved()
            .find(|(m, _)| **m == n)
            .expect("a name of the resolution table");
        let module = module_text(over.part_of(kept).expect("part").0.module());
        drop((over, session));
        let broken = with_records(&two.std, &module, |head, _body| {
            let row = head
                .consts
                .iter_mut()
                .find(|c| c.holder == Holder::Base)
                .expect("a row of a base's record");
            row.copy = None;
        });
        let session = LibrarySession::new(vec![Arc::clone(&two.init), broken])
            .expect("the base's pin is unchanged")
            .keeping_files(true);
        let (text, server) = pack_header(two, "Std", "plain-std");
        let e = session
            .header_base(&Header::parse(&text, server).expect("header"))
            .err()
            .map(|e| e.to_string())
            .expect("a module file with a base row without its copy");
        assert!(e.contains("a base library's"), "{e}");
    });
}
