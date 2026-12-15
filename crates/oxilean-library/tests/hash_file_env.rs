//! Gate G-HASH-KERNEL through the layered environment (wave E1, step S7a;
//! decisions K1.h and K2.g): Lean's hash of the type and of the value of every
//! constant a header's environment holds, computed by the kernel's nodes
//! (`Expr::lean_hash`) on what [`FileEnv`]'s lookup returns, against Lean's own
//! `Expr.hash` (the `expr_type` / `expr_value` rows of `librarydump
//! hash-vectors`, keyed by the constant's `nameKey`; the vectors were written
//! in the environment of `import Std`).
//!
//! The gate of step S3 (`oxilean-export`, `tests/lean_hash_kernel.rs`) reads
//! the records of the exports and so cannot decide one kind of row: the value
//! of a name a base owns whose kept copy under the header is the library's
//! (in Lean 4.37 one name, `Nat.repeat.eq_def`: the vector hashes Std's copy,
//! a row of Std's `constant_copy` table and no record of `Std.ndjson`). Here
//! that row is served by the session over the caches, by Lean's import rule
//! ([`oxilean_library::resolve`]), like every other row.
//!
//! Before step S6 the kernel's terms hold no `mdata` and no `nondep` flag, so
//! the rows whose Lean term holds one differ; their number is the number of
//! step S3's gate.
//!
//! Ignored by default. Run (release, under the memory guard):
//!
//! ```text
//! OXILEAN_HASH_VECTORS=<vectors.run1.tsv> \
//! OXILEAN_HASH_CACHES=<Init cache>:<Std cache> \
//! OXILEAN_HASH_HEADER=<plain-std.lean> \
//! [OXILEAN_HASH_ROWS=Nat.repeat.eq_def] [OXILEAN_HASH_EXPECT=118861,109147] \
//! [OXILEAN_HASH_BASE_HEADER=<plain-init.lean>] [OXILEAN_HASH_OUT=<out.tsv>] \
//!   cargo test -p oxilean-library --release --test hash_file_env -- --ignored --nocapture
//! ```
//!
//! * `OXILEAN_HASH_CACHES`: the caches of the session, lowest first.
//! * `OXILEAN_HASH_ROWS`: names (separated by `,`) whose rows are printed one
//!   by one. `g_hash_kernel_file_env` asserts that each is a name of the
//!   header's resolution table whose kept copy is not the first module's, and
//!   that its type and value rows are equal.
//! * `OXILEAN_HASH_EXPECT=<types>,<values>`: the equal counts asserted.
//! * `g_hash_kernel_file_env_planted` is the planted fault: a session whose
//!   lookup skips the resolution table ([`EnvPlant::SkipResolution`]) serves
//!   the first module's copy, and the value row of every name of
//!   `OXILEAN_HASH_ROWS` must then differ from Lean's; with
//!   `OXILEAN_HASH_BASE_HEADER` (a header that does not load the library
//!   above the base) the row must differ there too, without a fault: that
//!   environment holds the base's copy and the vector is the other one.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use oxilean_export::json::{parse, JsonValue};
use oxilean_kernel::{KernelEnv, Name, NameView};
use oxilean_library::build::CHECK_STACK_BYTES;
use oxilean_library::closure::Header;
use oxilean_library::env::{EnvPlant, LibrarySession};
use oxilean_library::loader::Library;

/// One component of a `nameKey`: a string, or a number as its decimal text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Comp {
    Str(String),
    Num(String),
}

type Key = Vec<Comp>;

fn key_of_name(name: &Name) -> Key {
    let mut out = Vec::new();
    let mut cur = name.clone();
    loop {
        let next = match cur.view() {
            NameView::Anonymous => break,
            NameView::Str(p, s) => {
                out.push(Comp::Str(s.to_string()));
                p.clone()
            }
            NameView::Num(p, n) => {
                out.push(Comp::Num(n.to_string()));
                p.clone()
            }
        };
        cur = next;
    }
    out.reverse();
    out
}

fn key_of_json(text: &str) -> Option<Key> {
    let outer = parse(text.as_bytes()).ok()?;
    let inner = parse(outer.as_str()?.as_bytes()).ok()?;
    inner
        .as_array()?
        .iter()
        .map(|c| match c {
            JsonValue::Str(s) => Some(Comp::Str(s.clone())),
            JsonValue::Int(t) => Some(Comp::Num(t.clone())),
            _ => None,
        })
        .collect()
}

fn dotted(key: &Key) -> String {
    key.iter()
        .map(|c| match c {
            Comp::Str(s) | Comp::Num(s) => s.as_str(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn env_var(var: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| panic!("set {var}"))
}

/// Lean's values, keyed by part (`false` the type, `true` the value) and
/// `nameKey`, and the number of rows that did not parse.
fn read_vectors(path: &str) -> (HashMap<(bool, Key), u32>, usize) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut lean = HashMap::new();
    let mut bad = 0usize;
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(kind), Some(input), Some(value)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let is_value = match kind {
            "expr_type" => false,
            "expr_value" => true,
            _ => continue,
        };
        match (key_of_json(input), value.parse::<u32>()) {
            (Some(k), Ok(v)) => {
                lean.insert((is_value, k), v);
            }
            _ => bad += 1,
        }
    }
    (lean, bad)
}

/// The rows of one environment against the vectors.
#[derive(Default)]
struct Outcome {
    constants: usize,
    types_equal: usize,
    types_unequal: usize,
    types_no_vector: usize,
    values_equal: usize,
    values_unequal: usize,
    values_no_vector: usize,
    /// Vector rows no served constant has (types, values).
    not_served: (usize, usize),
    /// The header's resolution table, and of it the names whose kept copy
    /// is not the first module's.
    resolved: usize,
    kept_later: HashSet<String>,
    /// Per watched name: (type equal, value equal); `None` without a row.
    watched: HashMap<String, (Option<bool>, Option<bool>)>,
    storage_failure: Option<String>,
}

fn part(is_value: bool) -> &'static str {
    if is_value {
        "value"
    } else {
        "type"
    }
}

/// Hash every constant the header's environment serves through `FileEnv`.
fn run(
    session: &LibrarySession,
    header_file: &Path,
    lean: &HashMap<(bool, Key), u32>,
    watch: &[String],
    mut out: Option<&mut std::fs::File>,
) -> Outcome {
    let text = std::fs::read_to_string(header_file)
        .unwrap_or_else(|e| panic!("{}: {e}", header_file.display()));
    let header = Header::parse(&text, false).expect("header");
    let env = session.file_env(&header).expect("file environment");
    let base = Arc::clone(env.base());
    let mut o = Outcome {
        resolved: base.resolved_len(),
        ..Outcome::default()
    };
    for (n, row) in base.resolved() {
        if base.first_row(n) != Some(row) {
            o.kept_later.insert(n.to_string());
        }
    }
    let mut names: Vec<Name> = base.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let mut served: HashSet<(bool, Key)> = HashSet::with_capacity(2 * names.len());
    for n in &names {
        let found = KernelEnv::find(&env, n).unwrap_or_else(|| panic!("{n}: listed, not found"));
        o.constants += 1;
        let key = key_of_name(n);
        let label = dotted(&key);
        let mut rows = vec![(false, found.ty().lean_hash())];
        if let Some(v) = found.value() {
            rows.push((true, v.lean_hash()));
        }
        for (is_value, got) in rows {
            let k = (is_value, key.clone());
            let verdict = lean.get(&k).map(|&want| (want, want == got));
            match (is_value, verdict) {
                (false, None) => o.types_no_vector += 1,
                (false, Some((_, true))) => o.types_equal += 1,
                (false, Some((_, false))) => o.types_unequal += 1,
                (true, None) => o.values_no_vector += 1,
                (true, Some((_, true))) => o.values_equal += 1,
                (true, Some((_, false))) => o.values_unequal += 1,
            }
            if let (Some(f), Some((want, false))) = (out.as_mut(), verdict) {
                let _ = writeln!(
                    f,
                    "UNEQUAL\t{label}\t{}\tlean={want}\tkernel={got}",
                    part(is_value)
                );
            }
            if watch.contains(&label) {
                let w = o.watched.entry(label.clone()).or_default();
                let eq = verdict.map(|(_, eq)| eq);
                if is_value {
                    w.1 = eq;
                } else {
                    w.0 = eq;
                }
            }
            served.insert(k);
        }
    }
    o.not_served = (
        lean.keys().filter(|k| !k.0 && !served.contains(*k)).count(),
        lean.keys().filter(|k| k.0 && !served.contains(*k)).count(),
    );
    o.storage_failure = env.storage_failure();
    o
}

fn print(tag: &str, header: &Path, o: &Outcome, watch: &[String]) {
    println!(
        "G-HASH-KERNEL\tfile_env{tag}\t{}\tconstants={}\tresolution_table={}\tkept_copy_not_first={}",
        header.display(),
        o.constants,
        o.resolved,
        o.kept_later.len()
    );
    println!(
        "G-HASH-KERNEL\tfile_env{tag}\ttypes\tequal={}\tunequal={}\tno_vector={}",
        o.types_equal, o.types_unequal, o.types_no_vector
    );
    println!(
        "G-HASH-KERNEL\tfile_env{tag}\tvalues\tequal={}\tunequal={}\tno_vector={}",
        o.values_equal, o.values_unequal, o.values_no_vector
    );
    println!(
        "G-HASH-KERNEL\tfile_env{tag}\tvector_rows_not_served\ttypes={}\tvalues={}\tstorage_failure={}",
        o.not_served.0,
        o.not_served.1,
        o.storage_failure.as_deref().unwrap_or("none")
    );
    for name in watch {
        let (t, v) = o.watched.get(name).copied().unwrap_or_default();
        println!(
            "G-HASH-KERNEL\tfile_env{tag}\trow\t{name}\ttype_equal={t:?}\tvalue_equal={v:?}\tkept_copy_not_first={}",
            o.kept_later.contains(name)
        );
    }
}

fn libraries() -> Vec<Arc<Library>> {
    env_var("OXILEAN_HASH_CACHES")
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| Arc::new(Library::open(Path::new(d), None).expect("open a cache")))
        .collect()
}

fn watched() -> Vec<String> {
    std::env::var("OXILEAN_HASH_ROWS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

/// Run `f` on a thread with the checking stack.
fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(f)
        .expect("spawn")
        .join()
        .expect("join");
}

#[test]
#[ignore = "reads the library caches and the hash vectors of the corpus"]
fn g_hash_kernel_file_env() {
    on_big_stack(|| {
        let (lean, bad_rows) = read_vectors(&env_var("OXILEAN_HASH_VECTORS"));
        let header = PathBuf::from(env_var("OXILEAN_HASH_HEADER"));
        let watch = watched();
        let mut out = std::env::var("OXILEAN_HASH_OUT")
            .ok()
            .map(|p| std::fs::File::create(&p).unwrap_or_else(|e| panic!("{p}: {e}")));
        let session = LibrarySession::new(libraries()).expect("session");
        let o = run(&session, &header, &lean, &watch, out.as_mut());
        println!(
            "G-HASH-KERNEL\tfile_env\tvectors\ttypes={}\tvalues={}\tunparsed={bad_rows}",
            lean.keys().filter(|k| !k.0).count(),
            lean.keys().filter(|k| k.0).count()
        );
        print("", &header, &o, &watch);
        let mut ok = bad_rows == 0 && o.storage_failure.is_none();
        for name in &watch {
            let row = o.watched.get(name).copied().unwrap_or_default();
            let row_ok = row == (Some(true), Some(true)) && o.kept_later.contains(name);
            if !row_ok {
                println!("G-HASH-KERNEL\tfile_env\trow {name}: not equal, or its kept copy is the first module's");
            }
            ok &= row_ok;
        }
        if let Ok(expect) = std::env::var("OXILEAN_HASH_EXPECT") {
            let mut it = expect.split(',').map(|x| x.trim().parse::<usize>());
            let (Some(Ok(et)), Some(Ok(ev))) = (it.next(), it.next()) else {
                panic!("OXILEAN_HASH_EXPECT=<types>,<values>");
            };
            ok &= o.types_equal == et && o.values_equal == ev;
            println!("G-HASH-KERNEL\tfile_env\texpected\ttypes={et}\tvalues={ev}");
        }
        println!(
            "G-HASH-KERNEL file_env: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        assert!(ok, "G-HASH-KERNEL through FileEnv");
    });
}

#[test]
#[ignore = "reads the library caches and the hash vectors of the corpus"]
fn g_hash_kernel_file_env_planted() {
    on_big_stack(|| {
        let (lean, _) = read_vectors(&env_var("OXILEAN_HASH_VECTORS"));
        let header = PathBuf::from(env_var("OXILEAN_HASH_HEADER"));
        let watch = watched();
        assert!(!watch.is_empty(), "set OXILEAN_HASH_ROWS");
        let session = LibrarySession::planted(libraries(), EnvPlant::SkipResolution)
            .expect("planted session");
        let o = run(&session, &header, &lean, &watch, None);
        print(" planted (skip the resolution table)", &header, &o, &watch);
        let mut caught = true;
        for name in &watch {
            let (_, value) = o.watched.get(name).copied().unwrap_or_default();
            caught &= value == Some(false);
        }
        println!(
            "G-HASH-KERNEL file_env planted (skip the resolution table): {}",
            if caught { "caught" } else { "NOT CAUGHT" }
        );
        let mut control = true;
        if let Ok(base_header) = std::env::var("OXILEAN_HASH_BASE_HEADER") {
            let base_header = PathBuf::from(base_header);
            let session = LibrarySession::new(libraries()).expect("session");
            let o = run(&session, &base_header, &lean, &watch, None);
            print(" (the base's header)", &base_header, &o, &watch);
            for name in &watch {
                let (_, value) = o.watched.get(name).copied().unwrap_or_default();
                control &= value == Some(false);
            }
            println!(
                "G-HASH-KERNEL file_env under the base's header: the watched value rows {}",
                if control {
                    "differ from the vectors, as the base's copy must"
                } else {
                    "DO NOT ALL DIFFER"
                }
            );
        }
        assert!(caught, "the planted fault must change the watched rows");
        assert!(control, "the base's copy must not have the vector's hash");
    });
}
