//! Gate G-K2-MEM (wave E1, decision K2.b): a full decode of `Init`'s cache
//! through the layered environment (`FileEnv`: `HeaderBase` construction with
//! eager validation, then every constant) costs at most 10 % more peak memory
//! and wall time than the same operation through E0's `LoadedEnv`.
//!
//! A measurement, not an assertion of this test: the test only decodes and
//! prints one line `k2-mem mode=<mode> constants=<n> open_s=<s> load_s=<s>
//! decode_s=<s> total_s=<s>`. The peak memory is taken around the process
//! (`/usr/bin/time -l`), by the measurement protocol of the design (K1.h):
//! the baseline and the changed path back to back, three runs each,
//! alternating. Ignored: it needs a local cache, named by
//! `OXILEAN_LIBRARY_CACHE` (the directory of `library.idx` and
//! `library.pin`). The mode is `OXILEAN_K2_MEM_MODE`:
//!
//! * `loaded` (default): E0's loader, the dump's private header (`import
//!   Init`, every module whole), then `LoadedEnv::decode_all`: the reference
//!   of the gate.
//! * `loaded_find`: E0's loader, every name through `LoadedEnv::find` (one
//!   declaration at a time), in name order.
//! * `file_env`: a `LibrarySession`, the `HeaderBase` of the same header
//!   (every part validated, every multiply declared name resolved:
//!   `load_s`), then `HeaderBase::decode_all` (a whole module at a time, as
//!   `LoadedEnv::decode_all`): the gate's measured path. The parts drop
//!   their files after validation and read them again to decode (the
//!   session's default).
//! * `file_env_keep`: the same with `LibrarySession::keeping_files(true)`:
//!   a part keeps its decompressed body from validation to the end, as E0's
//!   loader keeps every body it loaded.
//! * `file_env_find`: the default session, a `FileEnv`, every name through
//!   `KernelEnv::find` (one declaration at a time), in name order.
//! * `loaded_names` / `file_env_names`: the two one-at-a-time lookups for
//!   the names listed in the file `OXILEAN_K2_MEM_NAMES` only (one name per
//!   line, as `Name` prints it; a line that is no constant of the header is
//!   counted as `missing`): a sparse use.
//!
//! Run it as
//!
//! ```text
//! OXILEAN_LIBRARY_CACHE=<cache> OXILEAN_K2_MEM_MODE=loaded \
//!   cargo test --release -p oxilean-library --test k2_mem -- --ignored --nocapture
//! ```

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use std::sync::Arc;

use oxilean_kernel::{KernelEnv, Name};
use oxilean_library::build::CHECK_STACK_BYTES;
use oxilean_library::dump::DumpLevel;
use oxilean_library::env::{FileEnv, LibrarySession};
use oxilean_library::loader::Library;

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("OXILEAN_LIBRARY_CACHE").map(PathBuf::from)
}

fn mode() -> String {
    std::env::var("OXILEAN_K2_MEM_MODE").unwrap_or_else(|_| "loaded".to_string())
}

/// What one mode measured.
pub struct Measured {
    /// Constants decoded.
    pub constants: usize,
    /// Listed names that are no constant of the header.
    pub missing: usize,
    /// Seconds to load the header (closure, heads; for `FileEnv` the
    /// validation of every part too).
    pub load_s: f64,
    /// Seconds to decode.
    pub decode_s: f64,
}

/// The names of the file `OXILEAN_K2_MEM_NAMES`, looked up by their text
/// among `all`: the listed constants in file order, and the count of lines
/// that name none.
pub fn listed_names(all: &[Name]) -> (Vec<Name>, usize) {
    let path = std::env::var_os("OXILEAN_K2_MEM_NAMES")
        .map(PathBuf::from)
        .expect("set OXILEAN_K2_MEM_NAMES to a file of names");
    let text = std::fs::read_to_string(&path).expect("read the names file");
    let by_text: HashMap<String, &Name> = all.iter().map(|n| (n.to_string(), n)).collect();
    let mut out = Vec::new();
    let mut missing = 0;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match by_text.get(line) {
            Some(n) => out.push((*n).clone()),
            None => missing += 1,
        }
    }
    (out, missing)
}

/// E0's loader: the private dump header (`import Init`, every module whole),
/// then `LoadedEnv::decode_all`.
fn run_loaded(library: &Library) -> Measured {
    let t = Instant::now();
    let mut env = library.load_level(DumpLevel::Private).expect("load");
    let load_s = t.elapsed().as_secs_f64();
    let t = Instant::now();
    env.decode_all().expect("decode_all");
    Measured {
        constants: env.decoded().len(),
        missing: 0,
        load_s,
        decode_s: t.elapsed().as_secs_f64(),
    }
}

/// E0's loader, one name at a time (`names`: all of the header when `None`).
fn run_loaded_find(library: &Library, listed: bool) -> Measured {
    let t = Instant::now();
    let mut env = library.load_level(DumpLevel::Private).expect("load");
    let load_s = t.elapsed().as_secs_f64();
    let mut names: Vec<Name> = env.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let (names, missing) = if listed {
        listed_names(&names)
    } else {
        (names, 0)
    };
    let t = Instant::now();
    for n in &names {
        assert!(env.find(n).expect("find").is_some(), "{n}");
    }
    Measured {
        constants: names.len(),
        missing,
        load_s,
        decode_s: t.elapsed().as_secs_f64(),
    }
}

/// The layered environment: the base of the private dump header (validated
/// and resolved), then `HeaderBase::decode_all`.
fn run_file_env(library: &Arc<Library>, keep: bool) -> Measured {
    let t = Instant::now();
    let session = LibrarySession::new(vec![Arc::clone(library)])
        .expect("session")
        .keeping_files(keep);
    let base = session
        .header_base(&library.dump_header(DumpLevel::Private))
        .expect("header base");
    let load_s = t.elapsed().as_secs_f64();
    let t = Instant::now();
    base.decode_all().expect("decode_all");
    assert_eq!(base.storage_failure(), None);
    Measured {
        constants: base.decoded_count(),
        missing: 0,
        load_s,
        decode_s: t.elapsed().as_secs_f64(),
    }
}

/// The layered environment, one name at a time.
fn run_file_env_find(library: &Arc<Library>, listed: bool) -> Measured {
    let t = Instant::now();
    let session = LibrarySession::new(vec![Arc::clone(library)]).expect("session");
    let env: FileEnv = session
        .file_env(&library.dump_header(DumpLevel::Private))
        .expect("file env");
    let load_s = t.elapsed().as_secs_f64();
    let mut names: Vec<Name> = env.base().names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let (names, missing) = if listed {
        listed_names(&names)
    } else {
        (names, 0)
    };
    let t = Instant::now();
    for n in &names {
        assert!(env.find(n).is_some(), "{n}: {:?}", env.storage_failure());
    }
    Measured {
        constants: names.len(),
        missing,
        load_s,
        decode_s: t.elapsed().as_secs_f64(),
    }
}

fn run(dir: PathBuf, mode: String) {
    let t = Instant::now();
    let library = Arc::new(Library::open(&dir, None).expect("open cache"));
    let open_s = t.elapsed().as_secs_f64();
    let m = match mode.as_str() {
        "loaded" => run_loaded(&library),
        "loaded_find" => run_loaded_find(&library, false),
        "loaded_names" => run_loaded_find(&library, true),
        "file_env" => run_file_env(&library, false),
        "file_env_keep" => run_file_env(&library, true),
        "file_env_find" => run_file_env_find(&library, false),
        "file_env_names" => run_file_env_find(&library, true),
        other => panic!("OXILEAN_K2_MEM_MODE {other}: not a mode of this build"),
    };
    println!(
        "k2-mem mode={mode} constants={} missing={} open_s={open_s:.3} load_s={:.3} decode_s={:.3} total_s={:.3}",
        m.constants,
        m.missing,
        m.load_s,
        m.decode_s,
        t.elapsed().as_secs_f64()
    );
}

#[test]
#[ignore = "needs OXILEAN_LIBRARY_CACHE (a local Init cache); a measurement"]
fn k2_mem_full_decode() {
    let Some(dir) = cache_dir() else {
        panic!("set OXILEAN_LIBRARY_CACHE to a cache directory");
    };
    let mode = mode();
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || run(dir, mode))
        .expect("spawn")
        .join()
        .expect("join");
}
