//! Driver of the library cache: cross-check a dump, build a cache, verify
//! it, run gates G-1 and G-2, and measure a lookup (gate G-3).
//!
//! ```text
//! library crosscheck <dump-dir> [--base <base-dump-dir>]…
//! library closure <dump-dir> <headers.tsv> <probe-dir> [--base <base-dump-dir>]… [--level LEVEL]
//!                 [--only NAME] [--plant-follow-private-imports]
//! library build <dump-dir> <cache-dir> [--expected-verified N] [--expected-overrides kind=N,…] [--g1]
//!               [--base <base-dump-dir> --base-cache <base-cache-dir>]…
//! library verify <cache-dir> [--pin SHA256]
//! library g2 <dump-dir> <cache-dir> [--plant-exposed | --plant-exposed-copy]
//! library tables <dump-dir> <cache-dir> [--base-cache <base-cache-dir>]
//! library size <cache-dir>
//! library hash <cache-dir> <probe-private.tsv> <excluded-private> [<probe-exported.tsv> <excluded-exported>]
//!              [--plant-binder-name | --plant-nat-literal]
//! library measure <cache-dir> <names-file> [--module MODULE] [--exact] [--full]
//! library headers <cache-dir> <headers.tsv> <probe-dir> [--only NAME] [--base-cache <base-cache-dir>]…
//!                 [--plant-follow-private-imports | --plant-binder-name]
//! ```
//!
//! *A library over bases* (`Std` over `Init`). `build` with `--base` and
//! `--base-cache` (one pair per base, lowest library first) builds the cache
//! of a layered dump: the bases' dumps are opened under the pins of the
//! dump's `bases.tsv`, each base cache must be the one built from its dump,
//! the bases' exports are replayed before the library's, and the index
//! records each base cache's pin. `--g1` then compares what a session over
//! the bases' caches and the new one loads for the library's root with the
//! replayed environment, and names the base constants the library's
//! environment resolves to a copy of its own (`G-1 replaced: …`). `headers`
//! and `tables` take the bases' caches with `--base-cache`: `headers` is then
//! the layered loader gate (a session over the caches, lowest first).
//! `verify`, `g2`, `hash` and `measure` load one library alone: they refuse
//! the cache of a library over bases and name what holds it instead (the
//! layered G-1 of its build, `tables --base-cache`, `headers --base-cache`).
//!
//! `headers` is the loader gate (gatekeeper GK-6 (4)): every header of the
//! list (`tools/lean-library-dump/gates/headers/headers.tsv`: name, header
//! file relative to the list, server flag), plus the dump's own exported
//! header when `<probe-dir>/inputs/dump-exported.lean` exists (names
//! `dump-exported`, `dump-server`), loaded by the loader and compared with
//! what `./run.sh probe-headers <probe-dir> <headers.tsv> <dump-dir>` wrote
//! from real Lean (`<probe-dir>/<name>.{modules,hash,excluded}.tsv`).
//!
//! `crosscheck` with `--base` (repeatable, lowest library first) checks a
//! layered dump (`Std` over `Init`): the bases are opened under the pins of
//! the dump's `bases.tsv` and refused when one differs.
//!
//! `closure` is gate G-L3: every header of the list (as for `headers`, with
//! the dump's own exported and server headers) gets the import closure over
//! the `module` tables of the bases' dumps and the dump (read at `--level`,
//! default `exported`), compared with the probe's `<name>.modules.tsv`
//! (modules, order, flags); no cache is needed.
//!
//! `tables` is the table round-trip gate (gatekeeper GK-5) at the three
//! levels; `verify` also recomputes the table digests the index records.
//! `measure` loads `--module` (default: the cache's root module).
//!
//! Every path is an argument; nothing is assumed about where a dump lives.
//!
//! `hash` is the structural hash gate (gatekeeper GK-2): the hash of every
//! constant computed from the cache's records against the file
//! `libraryprobe hash` wrote from real Lean; `excluded-*` is the number of
//! probe constants the cache does not hold (the excluded unsafe and partial
//! constants).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use oxilean_kernel::{ConstantInfo, Expr, Name};
use oxilean_library::build::{
    build_here, build_layered_here, BuildOptions, BuildOutput, CHECK_STACK_BYTES,
};
use oxilean_library::closure::{ClosurePlant, Header};
use oxilean_library::crosscheck::{cross_check_levels, LevelInput};
use oxilean_library::dump::{DumpDir, DumpLevel};
use oxilean_library::gates::{g1_round_trip, g2_exported, hash_gate, G2Plant};
use oxilean_library::hash::{read_probe_hashes, HashPlant};
use oxilean_library::header_gate::{header_gate, HeaderPlant};
use oxilean_library::layered::{g1_layered, open_session, session_header_gate, LayeredDump};
use oxilean_library::loader::{module_of_text, Library, LoadedEnv};
use oxilean_library::verify::verify;
use oxilean_library::{LibraryError, LibraryResult};

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

/// The flags whose next argument is their value, not a positional one.
const VALUE_FLAGS: [&str; 8] = [
    "--base",
    "--base-cache",
    "--level",
    "--expected-verified",
    "--expected-overrides",
    "--pin",
    "--module",
    "--only",
];

fn positional(args: &[String], k: usize) -> LibraryResult<PathBuf> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with("--") {
            skip = VALUE_FLAGS.contains(&a.as_str());
            continue;
        }
        out.push(a);
    }
    out.get(k)
        .map(PathBuf::from)
        .ok_or_else(|| LibraryError::Invalid(format!("missing argument {k}")))
}

/// The values of a repeatable flag, in order.
fn arg_values(args: &[String], flag: &str) -> Vec<PathBuf> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
        .collect()
}

fn crosscheck(args: &[String]) -> LibraryResult<bool> {
    let bases = arg_values(args, "--base");
    if !bases.is_empty() {
        return crosscheck_layered(args, &bases);
    }
    let dump = DumpDir::open(positional(args, 0)?)?;
    let t = Instant::now();
    let pstore = dump.read_space(DumpLevel::Private)?;
    let estore = dump.read_space(DumpLevel::Exported)?;
    let sstore = dump.read_space(DumpLevel::Server)?;
    let ptables = dump.read_tables(DumpLevel::Private)?;
    let etables = dump.read_tables(DumpLevel::Exported)?;
    let stables = dump.read_tables(DumpLevel::Server)?;
    println!("read in {:.1} s", t.elapsed().as_secs_f64());
    let r = cross_check_levels(
        &dump,
        LevelInput {
            store: &pstore,
            tables: &ptables,
        },
        LevelInput {
            store: &estore,
            tables: &etables,
        },
        LevelInput {
            store: &sstore,
            tables: &stables,
        },
    )?;
    print!("{}", r.render());
    for c in r
        .private
        .counts
        .iter()
        .chain(r.exported.counts.iter())
        .chain(r.server.counts.iter())
    {
        println!(
            "  count {}: expected {} measured {}",
            c.what, c.expected, c.measured
        );
    }
    println!("cross-check in {:.1} s", t.elapsed().as_secs_f64());
    Ok(r.passed())
}

fn print_counts(r: &oxilean_library::crosscheck::LevelReports) {
    for c in r
        .private
        .counts
        .iter()
        .chain(r.exported.counts.iter())
        .chain(r.server.counts.iter())
    {
        println!(
            "  count {}: expected {} measured {}",
            c.what, c.expected, c.measured
        );
    }
}

/// `crosscheck <dump> --base <base>…`: a layered dump, one level's space in
/// memory beside the bases' facts.
fn crosscheck_layered(args: &[String], bases: &[PathBuf]) -> LibraryResult<bool> {
    use oxilean_library::crosscheck::{cross_check_levels_layered, Layer};
    use oxilean_library::dump::kernel_name_of;
    use oxilean_library::layered::LayeredDump;
    let t = Instant::now();
    let layered = LayeredDump::open(positional(args, 0)?, bases)?;
    println!(
        "bases: {} ({} modules), pins equal to bases.tsv",
        layered
            .pins
            .iter()
            .map(|p| p.root.clone())
            .collect::<Vec<_>>()
            .join(", "),
        layered.base_modules()
    );
    let facts = layered.base_facts()?;
    println!(
        "base facts in {:.1} s: constants private {} exported {} server {}",
        t.elapsed().as_secs_f64(),
        facts.private.declared.len(),
        facts.exported.declared.len(),
        facts.server.declared.len()
    );
    let dump = &layered.dump;
    let own: Vec<Name> = dump
        .modules_txt()?
        .iter()
        .map(|m| kernel_name_of(m))
        .collect();
    let layer = Layer {
        base: &facts,
        base_modules: layered.base_modules(),
        own_modules: &own,
    };
    let pstore = dump.read_space(DumpLevel::Private)?;
    let estore = dump.read_space(DumpLevel::Exported)?;
    let sstore = dump.read_space(DumpLevel::Server)?;
    let ptables = dump.read_tables(DumpLevel::Private)?;
    let etables = dump.read_tables(DumpLevel::Exported)?;
    let stables = dump.read_tables(DumpLevel::Server)?;
    println!("read in {:.1} s", t.elapsed().as_secs_f64());
    let r = cross_check_levels_layered(
        dump,
        LevelInput {
            store: &pstore,
            tables: &ptables,
        },
        LevelInput {
            store: &estore,
            tables: &etables,
        },
        LevelInput {
            store: &sstore,
            tables: &stables,
        },
        Some(&layer),
    )?;
    print!("{}", r.render());
    print_counts(&r);
    println!(
        "cross-check {} in {:.1} s",
        if r.passed() { "PASS" } else { "FAIL" },
        t.elapsed().as_secs_f64()
    );
    Ok(r.passed())
}

/// `closure <dump> <headers.tsv> <probe-dir> [--base <base>]…`: gate G-L3.
fn closure_cmd(args: &[String]) -> LibraryResult<bool> {
    use oxilean_library::layered::{closure_gate, closure_passed, DumpGraph, LayeredDump};
    let bases = arg_values(args, "--base");
    let layered = LayeredDump::open(positional(args, 0)?, &bases)?;
    let list = positional(args, 1)?;
    let probe_dir = positional(args, 2)?;
    let only = arg_value(args, "--only");
    let level = match arg_value(args, "--level") {
        Some(l) => DumpLevel::from_label(&l)
            .ok_or_else(|| LibraryError::Invalid(format!("unknown level {l}")))?,
        None => DumpLevel::Exported,
    };
    let plant = if args.iter().any(|a| a == "--plant-follow-private-imports") {
        ClosurePlant::FollowPrivateImports
    } else {
        ClosurePlant::None
    };
    let t = Instant::now();
    let mut dumps: Vec<&DumpDir> = layered.bases.iter().collect();
    dumps.push(&layered.dump);
    let graph = DumpGraph::read(&dumps, level)?;
    println!(
        "module graph: {} modules ({} level) in {:.1} s",
        graph.len(),
        level.label(),
        t.elapsed().as_secs_f64()
    );
    let mut all = true;
    let mut ran = 0usize;
    for (name, file, server) in header_list(&list, &probe_dir)? {
        if only.as_ref().is_some_and(|o| o != &name) {
            continue;
        }
        let text = std::fs::read_to_string(&file)
            .map_err(|e| LibraryError::io(&file.display().to_string(), &e))?;
        match closure_gate(&graph, &text, server, &probe_dir.join(&name), plant) {
            Ok(r) => {
                let ok = closure_passed(&r);
                println!(
                    "{name}: modules lean {} closure {} differing {}: {}",
                    r.lean_modules,
                    r.loader_modules,
                    r.module_differences,
                    if ok { "PASS" } else { "FAIL" }
                );
                for e in &r.examples {
                    println!("  {e}");
                }
                all &= ok;
            }
            Err(e) => {
                println!("{name}: ERROR {e}");
                all = false;
            }
        }
        ran += 1;
    }
    println!(
        "G-L3: {ran} headers, {}",
        if all && ran > 0 { "PASS" } else { "FAIL" }
    );
    Ok(all && ran > 0)
}

/// `build` of a layered dump: over its bases' dumps and caches.
fn build_layered(
    args: &[String],
    out: &Path,
    options: &BuildOptions,
) -> LibraryResult<(BuildOutput, Vec<PathBuf>)> {
    let base_caches = arg_values(args, "--base-cache");
    let layered = LayeredDump::open(positional(args, 0)?, &arg_values(args, "--base"))?;
    let caches = base_caches
        .iter()
        .map(|dir| Library::open(dir, None).map(std::sync::Arc::new))
        .collect::<LibraryResult<Vec<_>>>()?;
    println!(
        "bases: {} ({} modules), dumps equal to bases.tsv; base caches {}",
        layered
            .pins
            .iter()
            .map(|p| p.root.clone())
            .collect::<Vec<_>>()
            .join(", "),
        layered.base_modules(),
        caches
            .iter()
            .map(|c| c.pin().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let output = build_layered_here(&layered, &caches, out, options)?;
    Ok((output, base_caches))
}

/// Gate G-1 of a layered build ([`g1_layered`]).
fn g1_over_bases(
    base_caches: &[PathBuf],
    out: &Path,
    env: &oxilean_kernel::Environment,
) -> LibraryResult<bool> {
    let t = Instant::now();
    let mut dirs = base_caches.to_vec();
    dirs.push(out.to_path_buf());
    let session = open_session(&dirs)?;
    let g = g1_layered(&session, env)?;
    println!(
        "G-1 layered ({}): loaded {} (of the bases' roots {}) compared {} equal {} replaced {} \
         unexplained {} missing {} extra {}",
        oxilean_library::layered::session_label(&session),
        g.loaded,
        g.base_constants,
        g.compared,
        g.equal,
        g.replaced.len(),
        g.unexplained,
        g.missing_from_env,
        g.extra_in_env
    );
    for r in &g.replaced {
        println!("G-1 replaced: {r}");
    }
    for x in &g.examples {
        println!("  G-1 example: {x}");
    }
    println!(
        "G-1 {} in {:.1} s",
        if g.passed() { "PASS" } else { "FAIL" },
        t.elapsed().as_secs_f64()
    );
    Ok(g.passed())
}

fn build(args: &[String]) -> LibraryResult<bool> {
    let out = positional(args, 1)?;
    let expected_verified = match arg_value(args, "--expected-verified") {
        Some(v) => Some(
            v.parse::<u64>()
                .map_err(|_| LibraryError::Invalid(format!("bad --expected-verified {v}")))?,
        ),
        None => None,
    };
    let g1 = args.iter().any(|a| a == "--g1");
    let expected_overrides = match arg_value(args, "--expected-overrides") {
        Some(v) => Some(oxilean_library::build::parse_override_counts(&v)?),
        None => None,
    };
    let options = BuildOptions {
        expected_verified,
        keep_env: g1,
        write_version: None,
        expected_overrides,
    };
    let t = Instant::now();
    let layered = !arg_values(args, "--base").is_empty();
    let (output, base_caches) = if layered {
        build_layered(args, &out, &options)?
    } else {
        let dump = DumpDir::open(positional(args, 0)?)?;
        (build_here(&dump, &out, &options)?, Vec::new())
    };
    let r = &output.report;
    if layered {
        println!(
            "bases: events verified {} constants {}; constant rows whose record a base holds {}; \
             tables without a module stored as the base's: {}",
            r.base_verified,
            r.base_constants,
            r.base_rows,
            if r.global_as_base.is_empty() {
                "none".to_string()
            } else {
                r.global_as_base.join(", ")
            }
        );
    }
    println!(
        "build: records {} constants {} verified {} unsupported {} rejected {} env {} overrides {:?}",
        r.decl_records, r.constants, r.verified, r.unsupported, r.rejected, r.env_constants, r.overrides
    );
    println!("override reasons: {:?}", r.override_reasons);
    print!(
        "{}{}{}",
        r.cross_private.render(),
        r.cross_exported.render(),
        r.cross_server.render()
    );
    println!(
        "cache: {} module files, {} bytes, pin {}",
        r.module_files, r.cache_bytes, r.pin
    );
    for (k, v) in &r.seconds {
        println!("  {k}: {v:.1} s");
    }
    println!("build total {:.1} s", t.elapsed().as_secs_f64());
    if let (true, Some(env)) = (layered, &output.env) {
        return g1_over_bases(&base_caches, &out, env);
    }
    if let Some(env) = output.env {
        let t = Instant::now();
        let library = Library::open(&out, Some(&r.pin))?;
        let g = g1_round_trip(&library, &env)?;
        println!(
            "G-1 lookup: compared {} differing {} missing {} extra {} per kind {:?} (decls decoded {})",
            g.lookup.compared,
            g.lookup.differing,
            g.lookup.missing_from_env,
            g.lookup.extra_in_env,
            g.lookup.per_kind,
            g.decls_decoded
        );
        println!(
            "G-1 to_environment: compared {} differing {} missing {} extra {}",
            g.to_environment.compared,
            g.to_environment.differing,
            g.to_environment.missing_from_env,
            g.to_environment.extra_in_env
        );
        for x in g
            .lookup
            .examples
            .iter()
            .chain(g.to_environment.examples.iter())
        {
            println!("  G-1 example: {x}");
        }
        println!(
            "G-1 {} in {:.1} s",
            if g.passed() { "PASS" } else { "FAIL" },
            t.elapsed().as_secs_f64()
        );
        return Ok(g.passed());
    }
    Ok(true)
}

/// The commands that load one library alone (`verify`, `g2`, `hash`,
/// `measure`) refuse the cache of a library over bases.
fn single_library(dir: &Path, command: &str) -> LibraryResult<()> {
    let library = Library::open(dir, None)?;
    match library.layer() {
        None => Ok(()),
        Some(layer) => Err(LibraryError::Invalid(format!(
            "{command}: {} is the cache of a library over {} base(s); {command} loads one library \
             alone. A layered cache is held by its build's layered G-1 (`build --base … \
             --base-cache … --g1`), by `tables --base-cache` and by `headers --base-cache`",
            dir.display(),
            layer.bases.len()
        ))),
    }
}

fn verify_cmd(args: &[String]) -> LibraryResult<bool> {
    let dir = positional(args, 0)?;
    single_library(&dir, "verify")?;
    let pin = arg_value(args, "--pin");
    let t = Instant::now();
    let r = verify(&dir, pin.as_deref())?;
    println!(
        "verify: files {} decls {} verified {} failed {}; compared {} differing {} missing {} extra {}",
        r.module_files,
        r.decls,
        r.verified,
        r.failed,
        r.diff.compared,
        r.diff.differing,
        r.diff.missing_from_env,
        r.diff.extra_in_env
    );
    println!(
        "  producer {}; kernel overrides per kind {:?}",
        r.producer, r.override_counts
    );
    println!(
        "  table digests (levels {:?}): {}",
        r.levels,
        r.tables
            .levels
            .iter()
            .map(|(l, (n, d))| format!("{l} {n} files, {d} differing"))
            .collect::<Vec<_>>()
            .join("; ")
    );
    for x in r
        .failures
        .iter()
        .chain(r.diff.examples.iter())
        .chain(r.tables.examples.iter())
    {
        println!("  {x}");
    }
    println!(
        "verify {} in {:.1} s",
        if r.passed() { "PASS" } else { "FAIL" },
        t.elapsed().as_secs_f64()
    );
    Ok(r.passed())
}

fn hash_cmd(args: &[String]) -> LibraryResult<bool> {
    let dir = positional(args, 0)?;
    single_library(&dir, "hash")?;
    let private = read_probe_hashes(&positional(args, 1)?)?;
    let count = |i: usize| -> LibraryResult<u64> {
        positional(args, i)?
            .to_string_lossy()
            .parse()
            .map_err(|_| LibraryError::Invalid(format!("argument {i}: not a count")))
    };
    let ex_private = count(2)?;
    let (exported, ex_exported) = match positional(args, 3) {
        Ok(p) => (Some(read_probe_hashes(&p)?), count(4)?),
        Err(_) => (None, 0),
    };
    let plant = if args.iter().any(|a| a == "--plant-binder-name") {
        HashPlant::BinderName
    } else if args.iter().any(|a| a == "--plant-nat-literal") {
        HashPlant::NatLiteral
    } else {
        HashPlant::None
    };
    let t = Instant::now();
    let library = Library::open(&dir, None)?;
    let r = hash_gate(&library, &private, exported.as_ref(), plant)?;
    println!("{}", r.private.render("HASH private"));
    if let Some(e) = &r.exported {
        println!("{}", e.render("HASH exported"));
    }
    println!("  planted {:?}", r.planted_at);
    let passed = r.passed(ex_private, ex_exported);
    println!(
        "HASH {} in {:.1} s",
        if passed { "PASS" } else { "FAIL" },
        t.elapsed().as_secs_f64()
    );
    Ok(passed)
}

/// `tables <dump> <cache>`: gatekeeper GK-5, the cache's tables against the
/// dump's rows, module by module, at the three levels.
fn tables_cmd(args: &[String]) -> LibraryResult<bool> {
    use oxilean_library::table_gate::{table_round_trip_over, verify_global_as_base};
    let dump = DumpDir::open(positional(args, 0)?)?;
    let dir = positional(args, 1)?;
    let t = Instant::now();
    let library = Library::open(&dir, None)?;
    let base = match arg_value(args, "--base-cache") {
        Some(dir) => Some(Library::open(Path::new(&dir), None)?),
        None => None,
    };
    let mut as_base_ok = true;
    if let Some(base) = &base {
        let (n, differing) = verify_global_as_base(&library, base)?;
        println!(
            "tables stored as the base's: {n} compared with the base's cache, {} differing {:?}",
            differing.len(),
            differing
        );
        as_base_ok = differing.is_empty();
    }
    let mut r = oxilean_library::table_gate::TableGateReport::default();
    // one level's store at a time (the private space is the large one)
    for level in DumpLevel::ALL {
        let store = dump.read_space(level)?;
        let one = table_round_trip_over(&library, base.as_ref(), &dump, &[(level, &store)])?;
        r.modules = one.modules;
        r.levels.extend(one.levels);
        r.tables.extend(one.tables);
        r.examples.extend(one.examples);
    }
    print!("{}", r.render());
    println!("TABLES in {:.1} s", t.elapsed().as_secs_f64());
    Ok(r.passed() && as_base_ok)
}

/// `size <cache>`: gatekeeper GK-19 measurements on a built cache, without
/// changing it: (a) the bytes saved by storing a table that is equal at both
/// levels once, (b) the payloads recompressed at zstd levels 9, 15 and 19
/// (bytes, compression and decompression seconds), (c) the expression records
/// several modules hold (by full structural hash), the bound of a pool shared
/// across modules.
fn size_cmd(args: &[String]) -> LibraryResult<bool> {
    use oxilean_library::cache::format::{decode, encode};
    use oxilean_library::cache::module::ModuleBody;
    use oxilean_library::tables::TableSet;
    use std::collections::HashMap;
    let dir = positional(args, 0)?;
    let library = Library::open(&dir, None)?;
    let meta = library.meta();
    let mut files: Vec<String> = library
        .index()
        .modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    files.push(library.index().global.file.clone());
    let levels = [9i32, 15, 19];
    let mut z_bytes = [0u64; 3];
    let mut z_secs = [0f64; 3];
    let mut d_secs = [0f64; 3];
    let (mut raw_total, mut file_total, mut tables_saved_raw) = (0u64, 0u64, 0u64);
    let (mut tables_equal, mut tables_nonempty) = (0u64, 0u64);
    // the server level (gatekeeper GK-9): tables stored once at another level
    let (mut server_as_private, mut server_as_exported, mut server_stored) = (0u64, 0u64, 0u64);
    let mut body_z_before = 0u64;
    let mut body_z_after = 0u64;
    let mut seen: HashMap<u64, u64> = HashMap::new();
    let (mut dup_records, mut dup_bytes, mut expr_records, mut expr_bytes) =
        (0u64, 0u64, 0u64, 0u64);
    for (k, f) in files.iter().enumerate() {
        let bytes = std::fs::read(dir.join(f)).map_err(|e| LibraryError::io(f, &e))?;
        file_total += bytes.len() as u64;
        let mut at = 12usize;
        let mut parts: Vec<Vec<u8>> = Vec::new();
        for _ in 0..2 {
            let n = bytes
                .get(at..at + 8)
                .and_then(|b| <[u8; 8]>::try_from(b).ok())
                .map(u64::from_le_bytes)
                .ok_or_else(|| LibraryError::Invalid(format!("{f}: truncated")))?;
            let n = usize::try_from(n).map_err(|_| LibraryError::Invalid("length".into()))?;
            at += 8;
            let z = bytes
                .get(at..at + n)
                .ok_or_else(|| LibraryError::Invalid(format!("{f}: truncated")))?;
            parts.push(
                oxiarc_zstd::decompress(z)
                    .map_err(|e| LibraryError::Invalid(format!("{f}: {e}")))?,
            );
            at += n;
        }
        for raw in &parts {
            raw_total += raw.len() as u64;
            for (i, &lvl) in levels.iter().enumerate() {
                let t = Instant::now();
                let z = oxiarc_zstd::compress_with_level(raw, lvl)
                    .map_err(|e| LibraryError::Invalid(format!("zstd: {e}")))?;
                z_secs[i] += t.elapsed().as_secs_f64();
                z_bytes[i] += z.len() as u64;
                let t = Instant::now();
                let _back = oxiarc_zstd::decompress(&z)
                    .map_err(|e| LibraryError::Invalid(format!("zstd: {e}")))?;
                d_secs[i] += t.elapsed().as_secs_f64();
            }
        }
        // (a) tables equal at both levels
        let mut body: ModuleBody = decode(&parts[1])?;
        for &(_, from) in &body.server_same {
            if from == oxilean_library::cache::module::SAME_AS_PRIVATE {
                server_as_private += 1;
            } else {
                server_as_exported += 1;
            }
        }
        let s: TableSet = decode(&body.tables_server)?;
        server_stored += oxilean_library::tables::TableId::ALL
            .iter()
            .filter(|&&id| s.len_of(id) > 0)
            .count() as u64;
        let p: TableSet = decode(&body.tables_private)?;
        let mut e: TableSet = decode(&body.tables_exported)?;
        // a cache of format 3 or later stores a table equal at both levels once
        for &k in &body.exported_same {
            if let Some(&id) = oxilean_library::tables::TableId::ALL.get(usize::from(k)) {
                e.copy_table_from(&p, id);
            }
        }
        body.exported_same.clear();
        let before = encode(&e)?.len() as u64;
        for &id in oxilean_library::tables::TableId::ALL {
            if p.len_of(id) + e.len_of(id) == 0 {
                continue;
            }
            tables_nonempty += 1;
            let same = p
                .diff_by_table(&e)
                .iter()
                .any(|(t, _, d, _)| *t == id && *d == 0);
            if same {
                tables_equal += 1;
                e.retain_records(&mut |t, _| t != id);
            }
        }
        body.tables_exported = encode(&e)?;
        tables_saved_raw += before - body.tables_exported.len() as u64;
        let zb = |b: &ModuleBody| -> LibraryResult<u64> {
            Ok(oxiarc_zstd::compress_with_level(&encode(b)?, 9)
                .map_err(|e| LibraryError::Invalid(format!("zstd: {e}")))?
                .len() as u64)
        };
        body_z_after += zb(&body)?;
        body_z_before += parts[1].len() as u64;
        body_z_before -= parts[1].len() as u64;
        body_z_before += oxiarc_zstd::compress_with_level(&parts[1], 9)
            .map_err(|e| LibraryError::Invalid(format!("zstd: {e}")))?
            .len() as u64;
        // (c) expression records shared across modules
        let mut mf = if k < library.index().modules.len() {
            library.open_module(k)?
        } else {
            library.open_global()?
        };
        let store = mf.full_store(&meta)?;
        let hasher = oxilean_library::hash::StoreHasher::new(&store, HashPlant::None)?;
        let mut here: HashSet<u64> = HashSet::new();
        for (i, w) in body.expr_offsets.windows(2).enumerate() {
            let len = u64::from(w[1] - w[0]);
            let h = hasher
                .expr_at(u32::try_from(i).map_err(|_| LibraryError::Invalid("idx".into()))?)?[0];
            expr_records += 1;
            expr_bytes += len;
            if !here.insert(h) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(v) = seen.entry(h) {
                v.insert(len);
            } else {
                dup_records += 1;
                dup_bytes += len;
            }
        }
    }
    println!("SIZE cache files {file_total} bytes; payloads {raw_total} bytes uncompressed");
    for (i, lvl) in levels.iter().enumerate() {
        println!(
            "  zstd {lvl}: {} bytes, compress {:.1} s, decompress {:.2} s",
            z_bytes[i], z_secs[i], d_secs[i]
        );
    }
    println!(
        "  (a) tables equal at both levels: {tables_equal} of {tables_nonempty} non-empty (module, table) pairs; exported table payload {tables_saved_raw} bytes smaller uncompressed; bodies at zstd 9: {body_z_before} -> {body_z_after} bytes"
    );
    println!(
        "  (b) server level: {server_as_private} (module, table) pairs stored once as the private table, {server_as_exported} as the exported table, {server_stored} non-empty server tables stored apart"
    );
    println!(
        "  (c) expression records {expr_records} ({expr_bytes} bytes encoded); held by an earlier module too: {dup_records} ({dup_bytes} bytes)"
    );
    Ok(true)
}

fn g2(args: &[String]) -> LibraryResult<bool> {
    let dump = DumpDir::open(positional(args, 0)?)?;
    let dir = positional(args, 1)?;
    single_library(&dir, "g2")?;
    let plant = if args.iter().any(|a| a == "--plant-exposed") {
        G2Plant::ExposeHiddenValue
    } else if args.iter().any(|a| a == "--plant-exposed-copy") {
        G2Plant::ExposeHiddenCopy
    } else {
        G2Plant::None
    };
    let t = Instant::now();
    let library = Library::open(&dir, None)?;
    let estore = dump.read_space(DumpLevel::Exported)?;
    let r = g2_exported(&library, &estore, plant)?;
    println!(
        "G-2: modules {} compared {} differing {} derived-not-dumped {} dumped-not-derived {} kind mismatches {} made axioms {} loader names {} loader differences {} planted {:?}",
        r.modules,
        r.compared,
        r.differing,
        r.derived_not_dumped,
        r.dumped_not_derived,
        r.kind_mismatches,
        r.made_axioms,
        r.loader_names,
        r.loader_name_differences,
        r.planted_at
    );
    println!(
        "  per module: {} equal, {} differing, {} dumped rows compared; copies compared {} differing {}",
        r.modules_equal, r.modules_differing, r.module_rows, r.copies_compared, r.copies_differing
    );
    println!(
        "  loader (dump's exported header) by value: compared {} differing {} resolved among copies {} dangling uses {}",
        r.loader_compared, r.loader_differing, r.loader_resolved_among_copies, r.loader_dangling
    );
    println!("  per kind {:?}", r.per_kind);
    for (m, n) in &r.per_module {
        println!("  module\t{m}\t{n}");
    }
    for x in &r.examples {
        println!("  {x}");
    }
    println!(
        "G-2 {} in {:.1} s",
        if r.passed() { "PASS" } else { "FAIL" },
        t.elapsed().as_secs_f64()
    );
    Ok(r.passed())
}

/// The constants a constant refers to: `Expr.getUsedConstants` of its type,
/// value and recursor rules, plus its inductive block (`LeanExport`'s
/// `dumpConstant` closure rule).
fn referenced(ci: &ConstantInfo) -> Vec<Name> {
    let mut out = Vec::new();
    let mut exprs: Vec<&Expr> = vec![&ci.common().ty];
    match ci {
        ConstantInfo::Definition(v) => exprs.push(&v.value),
        ConstantInfo::Theorem(v) => exprs.push(&v.value),
        ConstantInfo::Opaque(v) => exprs.push(&v.value),
        ConstantInfo::Inductive(v) => {
            out.extend(v.all.iter().cloned());
            out.extend(v.ctors.iter().cloned());
        }
        ConstantInfo::Constructor(v) => out.push(v.induct.clone()),
        ConstantInfo::Recursor(v) => {
            out.extend(v.all.iter().cloned());
            exprs.extend(v.rules.iter().map(|r| &r.rhs));
        }
        _ => {}
    }
    let mut seen: HashSet<*const Expr> = HashSet::new();
    while let Some(e) = exprs.pop() {
        if !seen.insert(std::ptr::from_ref(e)) {
            continue;
        }
        match e {
            Expr::Const(n, _) => out.push(n.clone()),
            Expr::App(f, a) => {
                exprs.push(f);
                exprs.push(a);
            }
            Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
                exprs.push(t);
                exprs.push(b);
            }
            Expr::Let(_, t, v, b) => {
                exprs.push(t);
                exprs.push(v);
                exprs.push(b);
            }
            Expr::Proj(_, _, s) => exprs.push(s),
            _ => {}
        }
    }
    out
}

fn lookup_closure(env: &mut LoadedEnv, roots: &[Name]) -> LibraryResult<(usize, usize)> {
    let mut seen: BTreeSet<Name> = BTreeSet::new();
    let mut stack: Vec<Name> = roots.to_vec();
    let mut missing = 0usize;
    while let Some(n) = stack.pop() {
        if seen.contains(&n) {
            continue;
        }
        match env.find(&n)? {
            Some(ci) => {
                let refs = referenced(ci);
                seen.insert(n);
                stack.extend(refs);
            }
            None => {
                missing += 1;
                seen.insert(n);
            }
        }
    }
    Ok((seen.len() - missing, missing))
}

fn parse_name(text: &str) -> Name {
    let mut n = Name::anonymous();
    for c in text.split('.') {
        n = match c.parse::<u64>() {
            Ok(i) => n.append_num(i),
            Err(_) => n.append_str(c.to_string()),
        };
    }
    n
}

fn measure(args: &[String]) -> LibraryResult<bool> {
    let dir = positional(args, 0)?;
    single_library(&dir, "measure")?;
    let names_file = positional(args, 1)?;
    let full = args.iter().any(|a| a == "--full");
    let text = std::fs::read_to_string(&names_file)
        .map_err(|e| LibraryError::io(&names_file.display().to_string(), &e))?;
    let roots: Vec<Name> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(parse_name)
        .collect();
    let t = Instant::now();
    let library = Library::open(&dir, None)?;
    let module = arg_value(args, "--module")
        .unwrap_or_else(|| oxilean_library::loader::module_text(&library.index().root_module));
    let mut env = library.load(&Header::non_module(&[module_of_text(&module)]))?;
    let load_s = t.elapsed().as_secs_f64();
    println!(
        "index load: {load_s:.3} s ({} modules, {} constants listed)",
        env.modules().count(),
        env.len()
    );
    let t = Instant::now();
    let (found, missing) = if args.iter().any(|a| a == "--exact") {
        let mut found = 0usize;
        for n in &roots {
            if env.find(n)?.is_some() {
                found += 1;
            }
        }
        (found, roots.len() - found)
    } else {
        lookup_closure(&mut env, &roots)?
    };
    let s = env.stats();
    println!(
        "lookup closure of {} names: {found} constants found, {missing} missing, {} decls decoded, {} bodies, {:.3} s",
        roots.len(),
        s.decls_decoded,
        s.bodies_loaded,
        t.elapsed().as_secs_f64()
    );
    if full {
        let t = Instant::now();
        env.decode_all()?;
        println!(
            "full decode: {} constants in {:.1} s",
            env.decoded().len(),
            t.elapsed().as_secs_f64()
        );
    }
    let bytes: u64 =
        library.index().modules.iter().map(|m| m.bytes).sum::<u64>() + library.index().global.bytes;
    println!("cache module files: {bytes} bytes");
    Ok(missing == 0)
}

/// The headers of a loader-gate list: (name, header file, server).
fn header_list(list: &Path, probe_dir: &Path) -> LibraryResult<Vec<(String, PathBuf, bool)>> {
    let text = std::fs::read_to_string(list)
        .map_err(|e| LibraryError::io(&list.display().to_string(), &e))?;
    let base = list.parent().unwrap_or_else(|| Path::new("."));
    let mut out = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 3 {
            return Err(LibraryError::Invalid(format!("{}: {line}", list.display())));
        }
        out.push((p[0].to_string(), base.join(p[1]), p[2] == "1"));
    }
    let dump = probe_dir.join("inputs").join("dump-exported.lean");
    if dump.exists() {
        out.push(("dump-exported".into(), dump.clone(), false));
        out.push(("dump-server".into(), dump, true));
    }
    Ok(out)
}

fn headers_cmd(args: &[String]) -> LibraryResult<bool> {
    // the libraries below the cache, lowest first: with them the gate runs over a session
    let base_caches = arg_values(args, "--base-cache");
    let session = if base_caches.is_empty() {
        None
    } else {
        let mut dirs = base_caches;
        dirs.push(positional(args, 0)?);
        Some(open_session(&dirs)?)
    };
    let library = Library::open(&positional(args, 0)?, None)?;
    let list = positional(args, 1)?;
    let probe_dir = positional(args, 2)?;
    let only = arg_value(args, "--only");
    let plant = HeaderPlant {
        closure: if args.iter().any(|a| a == "--plant-follow-private-imports") {
            ClosurePlant::FollowPrivateImports
        } else {
            ClosurePlant::None
        },
        hash: if args.iter().any(|a| a == "--plant-binder-name") {
            HashPlant::BinderName
        } else {
            HashPlant::None
        },
    };
    let mut all = true;
    let mut ran = 0usize;
    for (name, file, server) in header_list(&list, &probe_dir)? {
        if only.as_ref().is_some_and(|o| o != &name) {
            continue;
        }
        let text = std::fs::read_to_string(&file)
            .map_err(|e| LibraryError::io(&file.display().to_string(), &e))?;
        let t = Instant::now();
        let probe = probe_dir.join(&name);
        let r = match &session {
            Some(s) => session_header_gate(s, &text, server, &probe, plant),
            None => header_gate(&library, &text, server, &probe, plant),
        };
        match r {
            Ok(r) => {
                println!(
                    "{name}: {} ({:.1} s)",
                    r.render(),
                    t.elapsed().as_secs_f64()
                );
                for e in &r.examples {
                    println!("  {e}");
                }
                all &= r.passed();
            }
            Err(e) => {
                println!("{name}: ERROR {e}");
                all = false;
            }
        }
        ran += 1;
    }
    println!(
        "loader gate{}: {ran} headers, {}",
        session.as_ref().map_or(String::new(), |s| format!(
            " ({})",
            oxilean_library::layered::session_label(s)
        )),
        if all && ran > 0 { "PASS" } else { "FAIL" }
    );
    Ok(all && ran > 0)
}

fn run(args: Vec<String>) -> LibraryResult<bool> {
    let (cmd, rest) = args.split_first().ok_or_else(|| {
        LibraryError::Invalid(
            "usage: library <crosscheck|closure|build|verify|g2|tables|size|hash|measure|headers> ... \
             (build: <dump-dir> <cache-dir> [--expected-verified N] [--expected-overrides kind=N,...] [--g1]; \
             tables: <dump-dir> <cache-dir>; size: <cache-dir>; see the file's documentation)"
                .into(),
        )
    })?;
    match cmd.as_str() {
        "crosscheck" => crosscheck(rest),
        "closure" => closure_cmd(rest),
        "build" => build(rest),
        "verify" => verify_cmd(rest),
        "g2" => g2(rest),
        "tables" => tables_cmd(rest),
        "size" => size_cmd(rest),
        "hash" => hash_cmd(rest),
        "measure" => measure(rest),
        "headers" => headers_cmd(rest),
        other => Err(LibraryError::Invalid(format!("unknown command {other}"))),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let handle = std::thread::Builder::new()
        .name("library".into())
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || run(args));
    let result = match handle {
        Ok(h) => h
            .join()
            .unwrap_or_else(|_| Err(LibraryError::Invalid("the worker thread panicked".into()))),
        Err(e) => Err(LibraryError::Invalid(format!(
            "cannot start the worker thread: {e}"
        ))),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
