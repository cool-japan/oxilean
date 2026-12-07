//! Gates G-1 and G-2 on the full `Init` dump. Ignored: they need a local
//! dump of Lean 4.37's `Init` (`tools/lean-library-dump`), named by the
//! environment variable `OXILEAN_LIBRARY_DUMP`. Run them with
//!
//! ```text
//! OXILEAN_LIBRARY_DUMP=<dump-dir> cargo nextest run -p oxilean-library --run-ignored only
//! ```
//!
//! The release driver `examples/library.rs` runs the same gates faster.

use std::path::PathBuf;

use oxilean_kernel::Name;
use oxilean_library::build::{build_here, BuildOptions, CHECK_STACK_BYTES};
use oxilean_library::closure::Header;
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::gates::{g1_round_trip, g2_exported, G2Plant};
use oxilean_library::hash::{parse_probe_hashes, HashPlant, StoreHasher};
use oxilean_library::loader::Library;
use oxilean_library::table_gate::{table_round_trip, TableGateReport};

fn dump_dir() -> Option<PathBuf> {
    std::env::var_os("OXILEAN_LIBRARY_DUMP").map(PathBuf::from)
}

fn cache_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oxilean-library-full-{tag}-{}", std::process::id()));
    if d.exists() {
        std::fs::remove_dir_all(&d).expect("clear");
    }
    d
}

/// G-1: the cache-loaded environment equals the replayed one, constant by
/// constant (68,748 constants, 67,292 records verified); then G-2 on the same
/// cache.
#[test]
#[ignore = "needs OXILEAN_LIBRARY_DUMP (a local Init dump)"]
fn full_init_round_trip_and_exported_view() {
    let Some(dump) = dump_dir() else {
        panic!("set OXILEAN_LIBRARY_DUMP to a dump directory");
    };
    let cache = cache_dir("g1");
    let c = cache.clone();
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || {
            let d = DumpDir::open(&dump).expect("dump");
            let out = build_here(
                &d,
                &c,
                &BuildOptions {
                    expected_verified: Some(67_292),
                    keep_env: true,
                    write_version: None,
                    expected_overrides: None,
                },
            )
            .expect("build");
            assert_eq!(out.report.constants, 68_748);
            let env = out.env.as_ref().expect("env");
            let library = Library::open(&c, Some(&out.report.pin)).expect("open");
            let g1 = g1_round_trip(&library, env).expect("g1");
            assert!(
                g1.passed(),
                "{:?} {:?}",
                g1.lookup.examples,
                g1.to_environment.examples
            );
            assert_eq!(g1.lookup.compared, 68_748);
            let estore = d.read_space(DumpLevel::Exported).expect("exported");
            let g2 = g2_exported(&library, &estore, G2Plant::None).expect("g2");
            assert!(g2.passed(), "{:?}", g2.examples);
            // the probe's dump-exported header: 54,892 constants, 526 excluded
            assert_eq!(g2.loader_compared, 54_366);
            // the dump's exported `constant_copy` rows (112 names, 261 rows)
            assert_eq!(g2.copies_compared, 261);
            assert_eq!(g2.modules_equal, 678);
            let planted = g2_exported(&library, &estore, G2Plant::ExposeHiddenValue).expect("g2");
            assert!(!planted.passed());
            let copy = g2_exported(&library, &estore, G2Plant::ExposeHiddenCopy).expect("g2");
            assert!(!copy.passed() && copy.copies_differing > 0);
            // GK-5: the cached tables are the dump's rows, at the three levels
            let mut tables = TableGateReport::default();
            for level in DumpLevel::ALL {
                let store = d.read_space(level).expect("space");
                let one = table_round_trip(&library, &d, &[(level, &store)]).expect("table gate");
                tables.levels.extend(one.levels);
                tables.tables.extend(one.tables);
                tables.examples.extend(one.examples);
            }
            assert!(tables.passed(), "{}", tables.render());
            assert_eq!(tables.levels.len(), 3, "{}", tables.render());
            // GK-9: the loader's server level has Init's ranges and docstrings
            let mut rows = Vec::new();
            for level in DumpLevel::ALL {
                let mut view = library.load_level(level).expect("load");
                let n = view.modules().count();
                let (mut ranges, mut docs) = (0usize, 0usize);
                for k in 0..n {
                    let t = view.server_tables(k).expect("tables");
                    ranges += t.decl_range.len();
                    docs += t.doc_string.len();
                }
                eprintln!("loader {level:?}: decl_range {ranges}, doc_string {docs}");
                rows.push((level, ranges, docs));
            }
            for (level, ranges, docs) in &rows {
                match level {
                    DumpLevel::Exported => assert_eq!((*ranges, *docs), (0, 0)),
                    _ => assert!(*ranges > 0 && *docs > 0, "{level:?}: {ranges} / {docs}"),
                }
            }
            realized_theorems_as_lean_imports_them(&library);
        })
        .expect("spawn")
        .join()
        .expect("join");
    std::fs::remove_dir_all(&cache).ok();
}

fn name(text: &str) -> Name {
    text.split('.')
        .fold(Name::anonymous(), |n, c| n.append_str(c.to_string()))
}

/// The header gate's files (`tools/lean-library-dump/gates/headers`).
fn headers_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/lean-library-dump/gates/headers")
}

/// Theorems realized in several modules: what each header's environment
/// serves for them equals what real Lean's does, by kind and full hash
/// (`gates/headers/expected-copies.tsv`, regenerated from the header probe by
/// `python3 -I gates/headers/expected_copies.py <probe-dir> >
/// gates/headers/expected-copies.tsv` after `./run.sh probe-headers
/// <probe-dir>`): a header whose closure lacks the module holding the record
/// still sees the constant through its own module's copy, an exposed copy
/// later in module order replaces a hidden one, and a module importer sees
/// an axiom where every loaded copy hides the value.
fn realized_theorems_as_lean_imports_them(library: &Library) {
    let dir = headers_dir();
    let list = std::fs::read_to_string(dir.join("headers.tsv")).expect("headers.tsv");
    let files: std::collections::HashMap<&str, (&str, bool)> = list
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            (p.len() >= 3).then(|| (p[0], (p[1], p[2] == "1")))
        })
        .collect();
    let expected = std::fs::read_to_string(dir.join("expected-copies.tsv")).expect("expected");
    let mut checked = 0usize;
    for line in expected
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let p: Vec<&str> = line.splitn(3, '\t').collect();
        assert_eq!(p.len(), 3, "{line}");
        let (file, server) = files.get(p[0]).copied().expect("a header of the list");
        let text = std::fs::read_to_string(dir.join(file)).expect("header text");
        let header = Header::parse(&text, server).expect("header");
        let mut env = library.load(&header).expect("load");
        let n = name(p[1]);
        if p[2] == "absent" {
            assert!(!env.contains(&n), "{line}: served, Lean has none");
        } else {
            let want = parse_probe_hashes(p[2]).expect("hash line");
            let (store, part) = env.served_part(&n).expect("served").expect(p[1]);
            let got = StoreHasher::new(&store, HashPlant::None)
                .expect("hasher")
                .constant(&part)
                .expect("hash");
            let w = want.get(&got.name).expect("same name hash");
            assert!(
                got.diff(&w.hash).is_none(),
                "{line}: {:?}",
                got.diff(&w.hash)
            );
            assert!(env.find(&n).expect("find").is_some());
        }
        checked += 1;
    }
    assert_eq!(checked, 10);
}
