//! The gates of the layered library environment (wave E1, decision K2.f):
//! G-K2-RESOLVE, G-K2-SHARE and G-K2-CORRUPT, with their planted faults.
//!
//! Each gate is here twice:
//!
//! * on the checked-in closure (`testdata/init-closure.pack.zst`, 1,813
//!   constants of Lean 4.37's `Init` with the header probes of ten headers),
//!   run by `cargo test`;
//! * on a whole cache (`#[ignore]`: the cache directory in
//!   `OXILEAN_LIBRARY_CACHE`, the directory of real Lean's header probes in
//!   `OXILEAN_K2_PROBES`, the header list in `OXILEAN_K2_HEADERS` or the
//!   repository's `tools/lean-library-dump/gates/headers/headers.tsv`).
//!
//! *The Std halves* (step S7a) are the same whole-cache tests on the cache of
//! a library over bases: `OXILEAN_LIBRARY_CACHE` is `Std`'s cache,
//! `OXILEAN_K2_BASE_CACHES` the caches below it, lowest first, separated by
//! `:` (`Init`'s), `OXILEAN_K2_PROBES` the probes of
//! `tools/lean-library-dump/gates/headers-std/headers.tsv`, which
//! `OXILEAN_K2_HEADERS` names (several lists separated by `:` when a pair of
//! G-K2-SHARE takes one header of each). Every session is then over the
//! bases and the cache, and the fixture of the resolution faults is a name a
//! base owns whose kept copy is the library's.
//!
//! A corrupted or mutated cache is never written: it is the real cache seen
//! through a [`CacheSource`] that replaces one module file and the index,
//! under a new pin.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use oxilean_kernel::{
    AxiomVal, ConstantInfo, ConstantVal, EnvError, Expr, KernelEnv, KernelEnvMut, Level, Name,
};
use oxilean_library::build::{build_here, BuildOptions, CHECK_STACK_BYTES};
use oxilean_library::cache::format::{decode, encode, CDecl, CExpr};
use oxilean_library::cache::index::{encode_layered_index, open_layered_index, pin_of, INDEX_FILE};
use oxilean_library::cache::module::{
    encode_module_file, sha256_hex, ModuleBody, ModuleFile, ModuleHead,
};
use oxilean_library::closure::Header;
use oxilean_library::compare::KernelComparer;
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::env::gate::{base_gate, BaseGateReport};
use oxilean_library::env::{EnvPlant, FileEnv, HeaderBase, LibrarySession, Row};
use oxilean_library::hash::{ConstHash, HashPlant, StoreHasher};
use oxilean_library::loader::{module_of_text, CacheSource, Library, PartSource};
use oxilean_library::LibraryError;

const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/init-closure.pack.zst"
);

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory below the system temp directory.
fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("oxilean-k2-{tag}-{}-{n}", std::process::id()));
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
    dir
}

/// Unpack the closure, build its cache, and run `f` on the dump directory
/// and the opened cache, on a thread with the checking stack.
fn with_closure(tag: &'static str, f: impl FnOnce(&Path, Arc<Library>) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || {
            let dump = unpack(tag);
            let cache = dump.join("cache");
            let out = build_here(
                &DumpDir::open(&dump).expect("dump"),
                &cache,
                &BuildOptions {
                    expected_verified: Some(1576),
                    keep_env: false,
                    write_version: None,
                    expected_overrides: None,
                },
            )
            .expect("the closure builds");
            let library = Arc::new(Library::open(&cache, Some(&out.report.pin)).expect("open"));
            f(&dump, library);
            std::fs::remove_dir_all(&dump).ok();
        })
        .expect("spawn")
        .join()
        .expect("join");
}

/// The caches of `OXILEAN_K2_BASE_CACHES` (lowest first, separated by `:`):
/// the libraries below a cache under test that was built over bases.
fn base_libraries() -> &'static [Arc<Library>] {
    static BASES: OnceLock<Vec<Arc<Library>>> = OnceLock::new();
    BASES.get_or_init(|| {
        std::env::var("OXILEAN_K2_BASE_CACHES")
            .unwrap_or_default()
            .split(':')
            .filter(|d| !d.is_empty())
            .map(|d| Arc::new(Library::open(Path::new(d), None).expect("open a base cache")))
            .collect()
    })
}

/// The libraries of a session on `library`: the bases below it when it was
/// built over bases, then the library.
fn libraries_of(library: &Arc<Library>) -> Vec<Arc<Library>> {
    let mut all = if library.layer().is_some() {
        base_libraries().to_vec()
    } else {
        Vec::new()
    };
    all.push(Arc::clone(library));
    all
}

fn session(library: &Arc<Library>, plant: EnvPlant) -> LibrarySession {
    LibrarySession::planted(libraries_of(library), plant)
        .expect("session")
        .keeping_files(true)
}

// ---------------------------------------------------------------------
// a cache seen with one module file replaced
// ---------------------------------------------------------------------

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

/// The format version a cache file was written with.
fn version_of(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[8..12].try_into().expect("version bytes"))
}

/// `library` with the file of `module` replaced by `edit` of its bytes, under
/// the pin of the index that names the new file (so the file passes its
/// SHA-256 check: what is wrong with it is for the validation to find).
fn with_file(library: &Library, module: &str, edit: impl FnOnce(&[u8]) -> Vec<u8>) -> Arc<Library> {
    let slot = library
        .module_slot(&module_of_text(module))
        .unwrap_or_else(|| panic!("{module}: not a module of the cache"));
    let mut index = library.index().clone();
    let file = index.modules[slot].file.clone();
    let bytes = library.source().read(&file).expect("module file");
    let new = edit(&bytes);
    index.modules[slot].sha256 = sha256_hex(&new);
    index.modules[slot].bytes = new.len() as u64;
    let old_index = library.source().read(INDEX_FILE).expect("index");
    // the layer record (the bases and their pins) of a library over bases stays
    let index_bytes = encode_layered_index(&index, library.layer(), version_of(&old_index))
        .expect("encode index");
    let pin = pin_of(&index_bytes);
    assert!(open_layered_index(&index_bytes, &pin).is_ok());
    let mut files = HashMap::new();
    files.insert(file, new);
    files.insert(INDEX_FILE.to_string(), index_bytes);
    let source = Replaced {
        base: Arc::clone(library.source()),
        files,
    };
    Arc::new(Library::open_source(Box::new(source), Some(&pin)).expect("open the replaced cache"))
}

/// `library` with the head and body of `module` edited and written again.
fn with_records(
    library: &Library,
    module: &str,
    edit: impl FnOnce(&mut ModuleHead, &mut ModuleBody),
) -> Arc<Library> {
    with_file(library, module, |bytes| {
        let mut file = ModuleFile::open(bytes, &sha256_hex(bytes), module).expect("module file");
        let mut body = file.body().expect("body").clone();
        let mut head = file.head.clone();
        edit(&mut head, &mut body);
        encode_module_file(&head, &body, version_of(bytes)).expect("encode module")
    })
}

/// `library` with one byte of the compressed body of `module` flipped.
fn with_flipped_body_byte(library: &Library, module: &str) -> Arc<Library> {
    with_file(library, module, |bytes| {
        // magic (8), version (4), head length (8), head, body length (8), body
        let head_len = u64::from_le_bytes(bytes[12..20].try_into().expect("head length")) as usize;
        let body_at = 20 + head_len + 8;
        let body_len = bytes.len() - body_at;
        assert!(body_len > 64, "a body to corrupt");
        let mut out = bytes.to_vec();
        out[body_at + body_len / 2] ^= 0x5a;
        out
    })
}

fn expr_at(body: &ModuleBody, k: u32) -> CExpr {
    let a = body.expr_offsets[k as usize] as usize;
    let b = body.expr_offsets[k as usize + 1] as usize;
    decode(&body.expr_bytes[a..b]).expect("expression record")
}

/// Append an expression record to a module's pool.
fn push_expr(head: &mut ModuleHead, body: &mut ModuleBody, e: &CExpr) -> u32 {
    body.expr_bytes.extend(encode(e).expect("encode"));
    body.expr_offsets.push(body.expr_bytes.len() as u32);
    head.expr_count += 1;
    head.expr_count - 1
}

/// `library` with the last expression record of `module` that has a child
/// rewritten to name an expression that does not exist.
fn with_index_out_of_range(library: &Library, module: &str) -> Arc<Library> {
    with_records(library, module, |head, body| {
        let n = head.expr_count;
        let (k, mut e) = (0..n)
            .rev()
            .map(|k| (k, expr_at(body, k)))
            .find(|(_, e)| matches!(e, CExpr::App(..)))
            .expect("an application record");
        if let CExpr::App(f, _) = &mut e {
            *f = n + 7;
        }
        // the records before `k` unchanged, `k` replaced, the ones after it
        // moved
        let a = body.expr_offsets[k as usize] as usize;
        let b = body.expr_offsets[k as usize + 1] as usize;
        let new = encode(&e).expect("encode");
        let delta = new.len() as i64 - (b - a) as i64;
        body.expr_bytes.splice(a..b, new);
        for o in &mut body.expr_offsets[k as usize + 1..] {
            *o = (i64::from(*o) + delta) as u32;
        }
    })
}

// ---------------------------------------------------------------------
// G-K2-RESOLVE
// ---------------------------------------------------------------------

/// The headers whose real-Lean probe output the pack holds.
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

fn headers_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lean-library-dump/gates/headers")
}

/// The header list: (name, header file, server).
fn header_list(list: &Path) -> Vec<(String, PathBuf, bool)> {
    let text = std::fs::read_to_string(list).expect("header list");
    let base = list.parent().expect("the list's directory");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            assert!(p.len() >= 3, "{l}");
            (p[0].to_string(), base.join(p[1]), p[2] == "1")
        })
        .collect()
}

/// The text and server flag of a header of the pack.
fn pack_header(library: &Library, name: &str) -> (String, bool) {
    if name == "dump-exported" {
        return (library.dump_header(DumpLevel::Exported).text(), false);
    }
    let (_, file, server) = header_list(&headers_dir().join("headers.tsv"))
        .into_iter()
        .find(|(n, _, _)| n == name)
        .expect("a header of the list");
    (std::fs::read_to_string(file).expect("header text"), server)
}

/// The hash of the record a base serves for a name.
fn served_hash(base: &HeaderBase, name: &Name) -> ConstHash {
    let (store, part) = base
        .served_part(name)
        .expect("served part")
        .expect("a constant of the base");
    StoreHasher::new(&store, HashPlant::None)
        .expect("hasher")
        .constant(&part)
        .expect("hash")
}

/// The resolution table of a base, by name.
fn table(base: &HeaderBase) -> Vec<(String, Row)> {
    let mut t: Vec<(String, Row)> = base.resolved().map(|(n, r)| (n.to_string(), r)).collect();
    t.sort();
    t
}

/// A multiply declared theorem of `base` whose kept copy is a later
/// module's own copy with a `∀` type: (name, the kept row, that module, the
/// copy's index in it).
///
/// The copy is one of `library`'s own modules. When `library` was built over
/// bases, the names a base owns come first (the first row is in a module of
/// a base): the fixture then crosses the libraries.
fn pick_later_copy(library: &Library, base: &HeaderBase) -> (Name, Row, String, u32) {
    let in_library = |row: Row| {
        base.part_of(row)
            .is_some_and(|(part, _)| library.module_slot(part.module()).is_some())
    };
    let mut names: Vec<(bool, String, &Name, Row)> = base
        .resolved()
        .map(|(n, r)| {
            let owned_here = base.first_row(n).is_some_and(in_library);
            (owned_here, n.to_string(), n, r)
        })
        .collect();
    names.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    for (_, _, name, row) in names {
        if base.first_row(name) == Some(row) {
            continue;
        }
        let (part, slot) = base.part_of(row).expect("the kept row's part");
        let Some(PartSource::Copy(k)) = part.slot_source(slot) else {
            continue;
        };
        let Some(slot_in_library) = library.module_slot(part.module()) else {
            continue;
        };
        let mut file = library.open_module(slot_in_library).expect("module file");
        let body = file.body().expect("body");
        let CDecl::Thm(c, _, _) = &body.copies[k as usize] else {
            continue;
        };
        if matches!(expr_at(body, c.ty), CExpr::ForallE(_)) {
            return (name.clone(), row, part.text().to_string(), k);
        }
    }
    panic!("no multiply declared theorem with a later copy of a ∀ type");
}

/// The fixture of planted fault (2): the copy `k` of `module`, a real record
/// of a multiply declared theorem, with the name of its type's first binder
/// replaced by another name of the module's pool.
fn with_binder_name_mutated(library: &Library, module: &str, k: u32) -> Arc<Library> {
    with_records(library, module, |head, body| {
        let (ty, own_name) = match &body.copies[k as usize] {
            CDecl::Thm(c, _, _) => (c.ty, c.name),
            other => panic!("not a theorem: {other:?}"),
        };
        let CExpr::ForallE(mut b) = expr_at(body, ty) else {
            panic!("not a ∀ type");
        };
        assert_ne!(b.name, own_name, "the binder is named like the theorem");
        b.name = own_name;
        let new = push_expr(head, body, &CExpr::ForallE(b));
        if let CDecl::Thm(c, _, _) = &mut body.copies[k as usize] {
            c.ty = new;
        }
    })
}

/// The fixture of planted fault (3): the same copy with its type replaced by
/// the type of its first binder (another expression of the record).
fn with_type_mutated(library: &Library, module: &str, k: u32) -> Arc<Library> {
    with_records(library, module, |_head, body| {
        let ty = match &body.copies[k as usize] {
            CDecl::Thm(c, _, _) => c.ty,
            other => panic!("not a theorem: {other:?}"),
        };
        let CExpr::ForallE(b) = expr_at(body, ty) else {
            panic!("not a ∀ type");
        };
        if let CDecl::Thm(c, _, _) = &mut body.copies[k as usize] {
            c.ty = b.ty;
        }
    })
}

/// Planted faults (2) and (3) of G-K2-RESOLVE on a header of `library`.
/// Returns what was shown, for the log.
fn resolution_fixture_faults(library: &Arc<Library>, header: &Header) -> String {
    let plain = session(library, EnvPlant::None);
    let base = plain.header_base(header).expect("the header's base");
    assert!(base.resolved_len() > 0, "no multiply declared name");
    // On the real records the strict rule changes nothing: no two copies
    // differ at `Expr.equal` without differing at `Expr.eqv`.
    let strict = session(library, EnvPlant::StrictSubsumption);
    let strict_base = strict
        .header_base(header)
        .expect("strict subsumption on the real records");
    assert_eq!(table(&base), table(&strict_base));

    let (name, row, module, k) = pick_later_copy(library, &base);
    let original = served_hash(&base, &name);

    // (2) one binder name mutated in the later copy
    let mutated = with_binder_name_mutated(library, &module, k);
    let lean_rule = session(&mutated, EnvPlant::None)
        .header_base(header)
        .expect("Lean's rule accepts copies that differ in a binder name");
    assert_eq!(
        lean_rule.served_row(&name),
        Some(row),
        "Lean keeps the later copy"
    );
    let kept = served_hash(&lean_rule, &name);
    assert_ne!(kept.full[0], original.full[0], "the mutated type is served");
    assert_eq!(kept.nn[0], original.nn[0], "only a binder name differs");
    let env = FileEnv::new(lean_rule);
    assert!(env.find(&name).is_some());
    assert_eq!(env.storage_failure(), None);
    let strict_err = match session(&mutated, EnvPlant::StrictSubsumption).header_base(header) {
        Err(LibraryError::Import(m)) => m,
        other => panic!("strict subsumption must raise `already imported`: {other:?}"),
    };
    assert!(strict_err.contains(&name.to_string()), "{strict_err}");

    // (3) neither copy subsumes the other
    let conflicting = with_type_mutated(library, &module, k);
    let conflict = match session(&conflicting, EnvPlant::None).header_base(header) {
        Err(LibraryError::Import(m)) => m,
        other => panic!("two copies with different types must be refused: {other:?}"),
    };
    assert!(conflict.contains(&name.to_string()), "{conflict}");
    format!(
        "fixture {name} (copy {k} of {module}): binder name mutated -> Lean's rule keeps the \
         later copy, strict rule: import failed: {strict_err}; type mutated -> import failed: \
         {conflict}"
    )
}

/// G-K2-RESOLVE on the closure: under every header whose probe the pack
/// holds, the base's modules, names, served records and lookups are Lean's;
/// a lookup that skips the resolution table is caught.
#[test]
fn layered_environment_serves_what_lean_serves() {
    with_closure("resolve", |dump, library| {
        let mut resolved = 0;
        let mut skipping_caught = 0;
        for name in PACK_HEADERS {
            let (text, server) = pack_header(&library, name);
            let probe = dump.join("headers").join(name);
            let r = base_gate(&session(&library, EnvPlant::None), &text, server, &probe)
                .expect("base gate");
            assert!(r.passed(), "{name}: {}\n{:?}", r.render(), r.examples);
            assert!(r.hashes.compared > 600, "{name}: {}", r.render());
            resolved += r.resolved;
            // the same through parts that drop their files
            let dropping = LibrarySession::new(vec![Arc::clone(&library)]).expect("session");
            let d = base_gate(&dropping, &text, server, &probe).expect("base gate");
            assert!(d.passed(), "{name} (dropping): {}", d.render());
            // planted fault (1): the lookup skips the resolution table
            let p = base_gate(
                &session(&library, EnvPlant::SkipResolution),
                &text,
                server,
                &probe,
            )
            .expect("base gate");
            if !p.passed() {
                assert!(p.resolved_differing > 0, "{name}: {}", p.render());
                skipping_caught += 1;
            }
        }
        assert!(resolved > 0, "no name resolved among copies");
        assert!(
            skipping_caught >= 2,
            "the skipped resolution table was caught under {skipping_caught} headers"
        );
    });
}

/// The gate holds the `isProp` bit of every inductive type it serves to the
/// kernel's rule on the type (the bit is no field of Lean's, so the record
/// comparison leaves it out). Planted fault: the stored bit of one inductive
/// type flipped in a module file.
#[test]
fn the_gate_holds_is_prop_to_the_kernels_rule() {
    with_closure("isprop", |dump, library| {
        let name = "module-init";
        let (text, server) = pack_header(&library, name);
        let probe = dump.join("headers").join(name);
        let r = base_gate(&session(&library, EnvPlant::None), &text, server, &probe)
            .expect("base gate");
        assert!(r.passed(), "{}", r.render());
        assert!(r.is_prop_compared > 0, "{}", r.render());
        assert_eq!(r.is_prop_differing, 0, "{}", r.render());
        // the first module of the closure that stores a bit: flip it
        let module = library
            .index()
            .modules
            .iter()
            .enumerate()
            .find(|(slot, _)| {
                let file = library.open_module(*slot).expect("module file");
                file.head.decls.iter().any(|d| !d.props.is_empty())
            })
            .map(|(_, m)| oxilean_library::loader::module_text(&m.module))
            .expect("a module with an inductive type");
        let flipped = with_records(&library, &module, |head, _body| {
            let d = head
                .decls
                .iter_mut()
                .find(|d| !d.props.is_empty())
                .expect("a stored bit");
            d.props[0] = !d.props[0];
        });
        let p = base_gate(&session(&flipped, EnvPlant::None), &text, server, &probe)
            .expect("base gate");
        assert_eq!(p.is_prop_differing, 1, "{module}: {}", p.render());
        assert!(!p.passed(), "the flipped bit passed: {}", p.render());
        // nothing else sees it: the record comparison is on Lean's fields
        assert_eq!(p.find_differing, 0, "{}", p.render());
        assert_eq!(p.hashes.differing, 0, "{}", p.render());
    });
}

/// The lookups of the layered environment equal E0's loader's, name by
/// name, and what the loader decoded stays decoded in the base made of it.
#[test]
fn layered_environment_equals_the_lazy_loader() {
    with_closure("loader", |_dump, library| {
        let (text, server) = pack_header(&library, "copies-takedrop-impl");
        let header = Header::parse(&text, server).expect("header");
        let mut loaded = library.load(&header).expect("load");
        let env = session(&library, EnvPlant::None)
            .file_env(&header)
            .expect("file env");
        assert_eq!(loaded.len(), env.base().len());
        let mut names: Vec<Name> = loaded.names().cloned().collect();
        names.sort_by_key(ToString::to_string);
        let mut cmp = KernelComparer::new();
        for n in &names {
            let a = loaded.find(n).expect("find").expect("listed").clone();
            let b = env.find(n).expect("a constant of the base");
            assert_eq!(cmp.diff(&a, b), None, "{n}");
            assert!(env.contains(n));
        }
        assert!(!env.contains(&Name::str("no.such.constant")));
        assert!(env.find(&Name::str("no.such.constant")).is_none());
        assert_eq!(env.storage_failure(), None, "an absent name is no failure");
        assert!(env.quot_initialized(), "a header with imports");
        // the loader as the builder of the base
        let decoded = loaded.stats().constants_decoded;
        assert!(decoded > 0);
        let base = loaded.into_header_base().expect("base of the loaded view");
        assert_eq!(base.decoded_count() as u64, decoded);
        assert_eq!(base.len(), names.len());
        for n in &names {
            assert!(base.find(n).is_some(), "{n}");
        }
    });
}

/// G-K2-RESOLVE planted faults (2) and (3), on a fixture mutated from a
/// real record of the closure.
#[test]
fn resolution_faults_on_a_mutated_real_record() {
    with_closure("mutate", |_dump, library| {
        let header = Header::non_module(&[
            module_of_text("Init.Data.List.TakeDrop"),
            module_of_text("Init.Data.List.Impl"),
        ]);
        println!("{}", resolution_fixture_faults(&library, &header));
    });
}

// ---------------------------------------------------------------------
// G-K2-SHARE
// ---------------------------------------------------------------------

/// The parts two bases have in common: (keys both load with one shared
/// part, modules both load whose parts are distinct objects, of those the
/// modules loaded at different parts).
fn shared_parts(a: &HeaderBase, b: &HeaderBase) -> (usize, usize, usize) {
    let by_module: HashMap<&[oxilean_library::cache::module::CComp], _> =
        a.modules().iter().map(|(p, _)| (p.module(), p)).collect();
    let (mut same, mut distinct, mut other_part) = (0, 0, 0);
    for (p, _) in b.modules() {
        let Some(q) = by_module.get(p.module()) else {
            continue;
        };
        if Arc::ptr_eq(p, q) {
            same += 1;
        } else {
            distinct += 1;
            if p.kind() != q.kind() {
                other_part += 1;
            }
        }
    }
    (same, distinct, other_part)
}

/// Every module of a base holds the part its flags select.
fn parts_match_flags(base: &HeaderBase) -> usize {
    base.modules()
        .iter()
        .filter(|(p, f)| p.kind() != f.data_part())
        .count()
}

/// G-K2-SHARE on the closure, with its planted fault.
#[test]
fn parts_and_bases_are_shared() {
    with_closure("share", |_dump, library| {
        let takedrop_impl =
            Header::parse(&pack_header(&library, "copies-takedrop-impl").0, false).expect("header");
        let impl_takedrop =
            Header::parse(&pack_header(&library, "copies-impl-takedrop").0, false).expect("header");
        let plain = Header::non_module(&[
            module_of_text("Init.Data.List.TakeDrop"),
            module_of_text("Init.Data.List.Impl"),
        ]);
        let s = session(&library, EnvPlant::None);
        let a = s.header_base(&takedrop_impl).expect("base");
        let b = s.header_base(&impl_takedrop).expect("base");
        let c = s.header_base(&plain).expect("base");
        // one base per import closure
        assert!(Arc::ptr_eq(
            &a,
            &s.header_base(&takedrop_impl).expect("base")
        ));
        assert!(!Arc::ptr_eq(&a, &b), "another module order, another base");
        // the two orders load the same parts: every one shared
        assert_eq!(a.modules().len(), b.modules().len());
        assert_eq!(shared_parts(&a, &b), (a.modules().len(), 0, 0));
        // the non-`module` file loads the private parts: none shared
        let (same, distinct, other_part) = shared_parts(&a, &c);
        assert_eq!(same, 0);
        assert_eq!(distinct, other_part);
        assert!(other_part > 0);
        for base in [&a, &b, &c] {
            assert_eq!(parts_match_flags(base), 0);
        }
        // a part is decoded once for all its bases
        let n = a.names().next().expect("a constant").clone();
        let before = b.decoded_count();
        assert!(a.find(&n).is_some());
        assert!(b.decoded_count() > before);
        // prefixes (plan A9): only an exact prefix with equal flags
        let prelude = s
            .header_base(&Header::non_module(&[module_of_text("Init.Prelude")]))
            .expect("base");
        assert!(a.is_prefix_of(&a));
        assert!(!c.is_prefix_of(&prelude));
        assert!(!prelude.is_prefix_of(&a), "another part of Init.Prelude");
        assert!(!a.is_prefix_of(&b) && !b.is_prefix_of(&a));
        // the same part of Init.Prelude, first in both: a prefix only when
        // the two headers give the module the same flags
        assert!(Arc::ptr_eq(&prelude.modules()[0].0, &c.modules()[0].0));
        assert_eq!(
            prelude.is_prefix_of(&c),
            prelude.modules()[0].1 == c.modules()[0].1,
            "{:?} / {:?}",
            prelude.modules()[0].1,
            c.modules()[0].1
        );
        // the first modules of a base, with its flags: a prefix by
        // construction; with one flag changed: none
        let k = c.modules().len() / 2;
        assert!(k > 0);
        let mut first: Vec<_> = c.modules()[..k].to_vec();
        let half = HeaderBase::build(c.global_level(), true, first.clone(), EnvPlant::None)
            .expect("the first modules of a base");
        assert!(half.is_prefix_of(&c) && !c.is_prefix_of(&half));
        first[k - 1].1.is_meta = !first[k - 1].1.is_meta;
        let other_flags = HeaderBase::build(c.global_level(), true, first, EnvPlant::None)
            .expect("the first modules of a base");
        assert!(!other_flags.is_prefix_of(&c));
        // the same header in another session over the same cache: other
        // objects, the same parts
        let c2 = session(&library, EnvPlant::None)
            .header_base(&plain)
            .expect("base");
        assert!(!Arc::ptr_eq(&c, &c2));
        assert_eq!(shared_parts(&c, &c2).0, 0);
        assert!(c.is_prefix_of(&c2) && c2.is_prefix_of(&c));
        drop((half, other_flags, c2));
        let (parts, bases) = s.shared_counts().expect("counts");
        assert_eq!(bases, 4);
        assert!(parts >= a.modules().len() + c.modules().len());
        drop((a, b, c, prelude));
        assert_eq!(s.shared_counts().expect("counts"), (0, 0));

        // planted fault: parts keyed by the module's name only
        let p = session(&library, EnvPlant::PartsByNameOnly);
        let a = p.header_base(&takedrop_impl).expect("base");
        match p.header_base(&plain) {
            Ok(c) => {
                let (same, _, _) = shared_parts(&a, &c);
                assert!(same > 0, "the planted fault shares parts across part kinds");
                assert!(parts_match_flags(&c) > 0, "the planted fault is caught");
            }
            // a wrong part can also fail to resolve: caught as well
            Err(e) => println!("planted: {e}"),
        }
    });
}

// ---------------------------------------------------------------------
// G-K2-CORRUPT
// ---------------------------------------------------------------------

/// G-K2-CORRUPT on a cache, with its planted fault: returns the two causes.
fn corrupt_gate(library: &Arc<Library>, header: &Header, module: &str, probe: &Name) -> String {
    assert!(session(library, EnvPlant::None).header_base(header).is_ok());
    let mut out = String::new();
    let cases: [(&str, Arc<Library>); 2] = [
        (
            "one byte of the compressed body flipped",
            with_flipped_body_byte(library, module),
        ),
        (
            "one expression index out of range",
            with_index_out_of_range(library, module),
        ),
    ];
    for (what, corrupt) in &cases {
        // the construction fails, with the cause
        let cause = match session(corrupt, EnvPlant::None).header_base(header) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("{what}: the base was built"),
        };
        let file = &corrupt.index().modules
            [corrupt.module_slot(&module_of_text(module)).expect("slot")]
        .file;
        assert!(cause.contains(file.as_str()), "{what}: {cause}");
        // and so through the dropping session and the loader as builder (of a library over
        // bases: the session's loader, the library's own knows its own modules only)
        let dropping = LibrarySession::new(libraries_of(corrupt)).expect("session");
        assert!(dropping.header_base(header).is_err());
        let lazy = if corrupt.layer().is_some() {
            dropping.load(header)
        } else {
            corrupt.load(header)
        };
        assert!(lazy
            .expect("the lazy view does not validate")
            .into_header_base()
            .is_err());
        // planted fault: no validation at construction
        let planted = match session(corrupt, EnvPlant::SkipValidation).header_base(header) {
            Ok(base) => base,
            // a module that holds copies of names several modules declare: the resolution
            // reads them when the base is built, validated or not
            Err(e) => {
                assert!(e.to_string().contains(file.as_str()), "{what}: {e}");
                out.push_str(&format!(
                    "{what}: construction fails: {cause}; planted (no validation): the \
                     construction still fails, reading the module's copies for the resolution \
                     table: {e}\n"
                ));
                continue;
            }
        };
        let env = FileEnv::new(planted);
        let found = env.find(probe).is_some();
        out.push_str(&format!(
            "{what}: construction fails: {cause}; planted (no validation): base built, lookup \
             of {probe} {}, storage failure {:?}\n",
            if found { "answers" } else { "answers none" },
            env.storage_failure()
        ));
    }
    out
}

/// G-K2-CORRUPT on the closure.
#[test]
fn corrupt_parts_fail_the_construction() {
    with_closure("corrupt", |_dump, library| {
        let header = Header::non_module(&[module_of_text("Init.Prelude")]);
        let out = corrupt_gate(&library, &header, "Init.Prelude", &Name::str("Nat"));
        println!("{out}");
        // the flipped byte breaks every lookup of the module
        assert!(
            out.lines()
                .next()
                .is_some_and(|l| l.contains("answers none") && l.contains("Some(")),
            "{out}"
        );
    });
}

// ---------------------------------------------------------------------
// the overlay
// ---------------------------------------------------------------------

fn axiom(name: &Name) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: name.clone(),
            level_params: vec![],
            ty: Expr::Sort(Level::zero()),
        },
        is_unsafe: false,
    })
}

/// A file's own constants: checked, then added; local first; a name the
/// environment holds is refused and nothing is added.
#[test]
fn the_overlay_takes_checked_constants() {
    let mut env = FileEnv::empty();
    assert!(!env.quot_initialized(), "no import: `Quot` is not declared");
    let p = Name::str("p");
    assert!(env.find(&p).is_none());
    let checked = oxilean_kernel::check::check(&env, axiom(&p)).expect("check");
    env.add_checked(checked).expect("add");
    assert!(env.is_local(&p) && env.contains(&p) && env.find(&p).is_some());
    assert_eq!(env.local_len(), 1);
    // a clone is a snapshot
    let snapshot = env.clone();
    let q = Name::str("q");
    let checked = oxilean_kernel::check::check(&env, axiom(&q)).expect("check");
    env.add_checked(checked).expect("add");
    assert!(env.contains(&q) && !snapshot.contains(&q));
    // a name twice
    let again = oxilean_kernel::check::check(&snapshot, axiom(&q)).expect("check");
    assert!(matches!(
        env.add_checked(again),
        Err(EnvError::DuplicateDeclaration(ref n)) if *n == q
    ));
    assert_eq!(env.local_len(), 2);
    env.mark_quot_initialized();
    assert!(env.quot_initialized() && !snapshot.quot_initialized());
}

/// A name of the base is refused by the overlay.
#[test]
fn the_overlay_refuses_a_name_of_the_base() {
    with_closure("overlay", |_dump, library| {
        let header = Header::non_module(&[module_of_text("Init.Prelude")]);
        let mut env = session(&library, EnvPlant::None)
            .file_env(&header)
            .expect("file env");
        let nat = Name::str("Nat");
        let checked = oxilean_kernel::check::check(&FileEnv::empty(), axiom(&nat)).expect("check");
        assert!(matches!(
            env.add_checked(checked),
            Err(EnvError::DuplicateDeclaration(ref n)) if *n == nat
        ));
        assert_eq!(env.local_len(), 0);
        assert!(!env.is_local(&nat) && env.find(&nat).is_some_and(ConstantInfo::is_inductive));
    });
}

// ---------------------------------------------------------------------
// the gates on a whole cache
// ---------------------------------------------------------------------

fn env_path(var: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {var}"))
}

/// The opened cache of `OXILEAN_LIBRARY_CACHE`, the header list and the
/// probe directory; `f` runs on a thread with the checking stack.
fn with_cache(
    f: impl FnOnce(Arc<Library>, Vec<(String, PathBuf, bool)>, PathBuf) + Send + 'static,
) {
    let cache = env_path("OXILEAN_LIBRARY_CACHE");
    let probes = env_path("OXILEAN_K2_PROBES");
    let lists: Vec<PathBuf> = match std::env::var("OXILEAN_K2_HEADERS") {
        Ok(v) => v.split(':').map(PathBuf::from).collect(),
        Err(_) => vec![headers_dir().join("headers.tsv")],
    };
    let mut headers: Vec<(String, PathBuf, bool)> =
        lists.iter().flat_map(|l| header_list(l)).collect();
    let dump = probes.join("inputs").join("dump-exported.lean");
    if dump.exists() {
        headers.push(("dump-exported".into(), dump.clone(), false));
        headers.push(("dump-server".into(), dump, true));
    }
    std::thread::Builder::new()
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || {
            let library = Arc::new(Library::open(&cache, None).expect("open the cache"));
            f(library, headers, probes);
        })
        .expect("spawn")
        .join()
        .expect("join");
}

fn gate_on(
    library: &Arc<Library>,
    plant: EnvPlant,
    header: &(String, PathBuf, bool),
    probes: &Path,
) -> BaseGateReport {
    let text = std::fs::read_to_string(&header.1).expect("header text");
    base_gate(
        &session(library, plant),
        &text,
        header.2,
        &probes.join(&header.0),
    )
    .unwrap_or_else(|e| panic!("{}: {e}", header.0))
}

/// G-K2-RESOLVE on a whole cache: every header of the list. With
/// `OXILEAN_K2_ONLY` only the named header.
#[test]
#[ignore = "needs OXILEAN_LIBRARY_CACHE and OXILEAN_K2_PROBES"]
fn g_k2_resolve() {
    with_cache(|library, headers, probes| {
        let only = std::env::var("OXILEAN_K2_ONLY").ok();
        let mut all = true;
        let mut ran = 0;
        for h in &headers {
            if only.as_ref().is_some_and(|o| o != &h.0) {
                continue;
            }
            let t = std::time::Instant::now();
            let r = gate_on(&library, EnvPlant::None, h, &probes);
            println!(
                "G-K2-RESOLVE {}: {} ({:.1} s)",
                h.0,
                r.render(),
                t.elapsed().as_secs_f64()
            );
            for e in &r.examples {
                println!("  {e}");
            }
            all &= r.passed();
            ran += 1;
        }
        println!(
            "G-K2-RESOLVE: {ran} headers, {}",
            if all { "PASS" } else { "FAIL" }
        );
        assert!(all && ran > 0);
    });
}

/// G-K2-RESOLVE planted faults on a whole cache, under the header named by
/// `OXILEAN_K2_ONLY` (default `plain-init`).
#[test]
#[ignore = "needs OXILEAN_LIBRARY_CACHE and OXILEAN_K2_PROBES"]
fn g_k2_resolve_planted() {
    with_cache(|library, headers, probes| {
        let only = std::env::var("OXILEAN_K2_ONLY").unwrap_or_else(|_| "plain-init".into());
        let h = headers
            .iter()
            .find(|h| h.0 == only)
            .expect("the header of the planted faults");
        // (1) the lookup skips the resolution table
        let r = gate_on(&library, EnvPlant::SkipResolution, h, &probes);
        println!(
            "planted (1) skip the resolution table, {}: {}",
            h.0,
            r.render()
        );
        for e in &r.examples {
            println!("  {e}");
        }
        assert!(!r.passed() && r.resolved_differing > 0);
        // (2) on the real records the strict rule changes nothing ...
        let r = gate_on(&library, EnvPlant::StrictSubsumption, h, &probes);
        println!(
            "planted (2) strict subsumption on the real records, {}: {}",
            h.0,
            r.render()
        );
        assert!(r.passed(), "the count of equal-but-not-eqv copies is not 0");
        // ... so (2) and (3) are shown on a fixture mutated from a real record
        let text = std::fs::read_to_string(&h.1).expect("header text");
        let header = Header::parse(&text, h.2).expect("header");
        println!(
            "planted (2), (3): {}",
            resolution_fixture_faults(&library, &header)
        );
    });
}

/// G-K2-SHARE on a whole cache: the pairs of `OXILEAN_K2_SHARE` (`a:b`
/// separated by commas; default the four pairs of the Init gate).
#[test]
#[ignore = "needs OXILEAN_LIBRARY_CACHE and OXILEAN_K2_PROBES"]
fn g_k2_share() {
    with_cache(|library, headers, _probes| {
        let pairs = std::env::var("OXILEAN_K2_SHARE").unwrap_or_else(|_| {
            "plain-init:plain-list-basic,plain-init:module-init,\
             module-init:module-list-lemmas,plain-init:import-all"
                .into()
        });
        let header_of = |name: &str| {
            let h = headers
                .iter()
                .find(|h| h.0 == name)
                .unwrap_or_else(|| panic!("{name}: not a header of the list"));
            Header::parse(&std::fs::read_to_string(&h.1).expect("header text"), h.2)
                .expect("header")
        };
        let mut planted_caught = 0;
        for pair in pairs.split(',') {
            let (a, b) = pair.split_once(':').expect("a:b");
            let s = session(&library, EnvPlant::None);
            let (ba, bb) = (
                s.header_base(&header_of(a)).expect("base"),
                s.header_base(&header_of(b)).expect("base"),
            );
            let (same, distinct, other_part) = shared_parts(&ba, &bb);
            let wrong = parts_match_flags(&ba) + parts_match_flags(&bb);
            println!(
                "G-K2-SHARE ({a}, {b}): modules {} and {}; common (module, part) keys with one \
                 shared part {same}; modules of both whose parts are distinct objects {distinct}, \
                 of those loaded at different parts {other_part}; parts not of their flags {wrong}; {}",
                ba.modules().len(),
                bb.modules().len(),
                if distinct == other_part && wrong == 0 { "PASS" } else { "FAIL" }
            );
            assert_eq!(distinct, other_part, "a common key with two parts");
            assert_eq!(wrong, 0);
            // planted fault: parts keyed by the module's name only
            let p = session(&library, EnvPlant::PartsByNameOnly);
            let pa = p.header_base(&header_of(a)).expect("base");
            let line =
                match p.header_base(&header_of(b)) {
                    Ok(pb) => {
                        let (same, distinct, _) = shared_parts(&pa, &pb);
                        let wrong = parts_match_flags(&pa) + parts_match_flags(&pb);
                        if wrong > 0 {
                            planted_caught += 1;
                        }
                        format!(
                        "shared {same}, distinct {distinct}, parts not of their flags {wrong}: {}",
                        if wrong > 0 { "caught" } else { "not visible on this pair" }
                    )
                    }
                    Err(e) => {
                        planted_caught += 1;
                        format!("the second base is refused ({e}): caught")
                    }
                };
            println!("  planted (parts keyed by name only): {line}");
        }
        assert!(planted_caught > 0, "the planted fault was never caught");
    });
}

/// A name from its dotted text (a numeric component is a number).
fn name_of_text(text: &str) -> Name {
    let mut n = Name::anonymous();
    for c in text.split('.') {
        n = match c.parse::<u64>() {
            Ok(i) => n.append_num(i),
            Err(_) => n.append_str(c.to_string()),
        };
    }
    n
}

/// G-K2-CORRUPT on a whole cache: the module `OXILEAN_K2_CORRUPT` (default
/// `Init.Prelude`) under the first header of the list, the lookup after the
/// planted fault of the constant `OXILEAN_K2_CORRUPT_PROBE` (default `Nat`).
#[test]
#[ignore = "needs OXILEAN_LIBRARY_CACHE and OXILEAN_K2_PROBES"]
fn g_k2_corrupt() {
    with_cache(|library, headers, _probes| {
        let module = std::env::var("OXILEAN_K2_CORRUPT").unwrap_or_else(|_| "Init.Prelude".into());
        let h = &headers[0];
        let header = Header::parse(&std::fs::read_to_string(&h.1).expect("header text"), h.2)
            .expect("header");
        let probe = std::env::var("OXILEAN_K2_CORRUPT_PROBE").unwrap_or_else(|_| "Nat".into());
        let out = corrupt_gate(&library, &header, &module, &name_of_text(&probe));
        print!("G-K2-CORRUPT under {}, module {module}:\n{out}", h.0);
    });
}
