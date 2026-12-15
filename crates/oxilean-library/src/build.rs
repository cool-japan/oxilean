//! `oxilean library build`: from a dump directory to a pinned, per-module
//! cache, after the kernel has checked every declaration.
//!
//! 1. Read the dump's manifest, its `COUNTS` lines and the three levels' tables.
//! 2. Replay the private export through `oxilean-export`'s [`Replayer`] from
//!    an empty environment, with the replay gate's settings (corpus limits,
//!    [`CORPUS_DECL_FUEL`], a 512 MiB checking stack). Anything not verified
//!    — or a verified count other than the expected one, when given — and no
//!    cache is written.
//! 3. Cross-check the three levels ([`crate::crosscheck`]); a failure writes
//!    no cache either. Digest every module's tables per level from the
//!    dump's table files ([`crate::table_gate::dump_table_digests`]), for
//!    `verify`.
//! 4. Write one file per module ([`crate::cache::module`]): the module's
//!    declaration records (as the export has them, `mdata` and `nondep`
//!    kept), its table entries at the three levels (a table equal at two
//!    levels stored once), its constant rows with their exported-level
//!    visibility, and its **kernel overrides**.
//!
//! *Kernel overrides.* The replay installs the constants Lean's kernel makes
//! (wave E1, G11: the port of Lean's `add_inductive` and `add_quot`), and
//! holds every record of them to the installed constant on Lean's fields
//! first, so the installed constant is, on Lean's fields, what its record
//! materializes to. The build compares again, constant by constant, on
//! Lean's fields; a constant that differs is an **override**: the cache keeps
//! Lean's record and the installed form, so that the environment a cache
//! loads is the replayed one (gate G-1). Overrides are a counted, named
//! outcome of the build, and the expected count is 0 of every kind
//! (`--expected-overrides none`).
//!
//! *`isProp`.* `InductiveVal::is_prop` is not one of Lean's fields (no record
//! carries it): the kernel computes it (`normalizes_to_zero` of the type's
//! result level, `inductive.cpp:262-283`). It is not compared; the cache
//! stores the installed bit of every inductive type
//! ([`crate::cache::module::DeclEntry::props`], format 6), and the decoder
//! sets it.
//!
//! *A library over bases* ([`build_layered_here`]; wave E0 decision D2.5,
//! wave E1 step S7a: `Std` over `Init`). A layered dump
//! ([`crate::layered::LayeredDump`]) holds its own modules only and its export
//! is not self-contained, so step 2 replays the bases' private exports first,
//! lowest first, into the same environment, and refuses the build unless every
//! event of the bases and of the library verifies. The cache is the library's
//! alone: its own directory, index and pin. Its index names every base by
//! root module and by the pin of the base's cache
//! ([`crate::cache::index::LayerInfo`]); a module file names nothing of
//! another library's files: a constant row whose name a base owns has the
//! holder [`crate::cache::module::Holder::Base`] and is served from the module's own copy (the
//! dump's `constant_copy` row). The tables of the records without a module
//! that equal the lowest base's (Lean's built-in simprocs and options) are
//! not written again: the index lists them "as the base's".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use oxilean_export::{RecordStore, ReplayOutcome, Replayer, CORPUS_DECL_FUEL};
use oxilean_kernel::{ConstantInfo, Environment, Name};

use crate::cache::format::encode;
use crate::cache::index::{
    encode_layered_index, pin_of, BaseRef, CMeta, CacheCounts, GlobalAsBase, LayerInfo,
    LibraryIndex, ModuleFileEntry, SourcePins, TableDigest, INDEX_FILE, PIN_FILE,
};
use crate::cache::module::{
    constant_infos, encode_module_file, sha256_hex, CComp, CImport, ModuleBody, ModuleHead,
    RecordLoc, FORMAT_VERSION,
};
use crate::cache::pools::{CopyMemo, LocalPools};
use crate::compare::{split_decl, KernelComparer};
use crate::crosscheck::{cross_check_levels_layered, CrossCheckReport, Layer, LevelInput};
use crate::dump::{components_of, kernel_name_of, DumpDir, DumpLevel, NameComponent};
use crate::error::{LibraryError, LibraryResult};
use crate::exported::part_shape;
use crate::layered::{BaseFacts, LayeredDump, BASES_FILE};
use crate::loader::{module_text, Library};
use crate::table_gate::{
    dump_table_digests_without, global_tables_as_base, module_file_name, GLOBAL_FILE,
};
use crate::tables::types::{ConstantRec, VisibilityRec};
use crate::tables::TableId;

mod module;

pub(crate) use module::copy_cdecl;
use module::{build_module, copy_tables, encode_levels, offset, LevelTables, ModuleInput, Spaces};

/// The stack of the checking thread (the replay gate's and the CLI's).
pub const CHECK_STACK_BYTES: usize = 512 << 20;

/// Options of a build.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// The verified count the replay must give (from `expected-replay.json`).
    pub expected_verified: Option<u64>,
    /// Keep the replayed environment in the output (for gate G-1).
    pub keep_env: bool,
    /// The format version to write ([`FORMAT_VERSION`] when `None`; another
    /// value only for the planted-fault tests).
    pub write_version: Option<u32>,
    /// The kernel overrides per kind the replay must give (gatekeeper
    /// GK-18); a different count refuses the build. `None`: not checked.
    pub expected_overrides: Option<BTreeMap<String, u64>>,
}

/// The producer string an index records.
#[must_use]
pub fn producer() -> String {
    format!("oxilean-library {}", env!("CARGO_PKG_VERSION"))
}

/// Parse `kind=count,kind=count,…` (the `--expected-overrides` argument);
/// `none` is no override of any kind (the expectation for Lean's libraries
/// since wave E1).
///
/// # Errors
/// A malformed pair.
pub fn parse_override_counts(text: &str) -> LibraryResult<BTreeMap<String, u64>> {
    let mut out = BTreeMap::new();
    if text == "none" {
        return Ok(out);
    }
    for pair in text.split(',').filter(|p| !p.is_empty()) {
        let (k, v) = pair
            .split_once('=')
            .ok_or_else(|| LibraryError::Invalid(format!("override count {pair}: no '='")))?;
        let n = v
            .parse::<u64>()
            .map_err(|_| LibraryError::Invalid(format!("override count {pair}: not a number")))?;
        out.insert(k.to_string(), n);
    }
    Ok(out)
}

/// What a build measured.
#[derive(Debug, Clone, Default)]
pub struct BuildReport {
    /// Declaration records replayed.
    pub decl_records: u64,
    /// Constants they introduce.
    pub constants: u64,
    /// Verified / unsupported / rejected.
    pub verified: u64,
    /// Unsupported.
    pub unsupported: u64,
    /// Rejected.
    pub rejected: u64,
    /// Constants in the replayed environment.
    pub env_constants: u64,
    /// Kernel overrides, per kind of constant.
    pub overrides: BTreeMap<String, u64>,
    /// Kernel overrides, per kind and what differs.
    pub override_reasons: BTreeMap<String, u64>,
    /// The private-level cross-check.
    pub cross_private: CrossCheckReport,
    /// The exported-level cross-check.
    pub cross_exported: CrossCheckReport,
    /// The server-level cross-check.
    pub cross_server: CrossCheckReport,
    /// Module files written (without the file of records without a module).
    pub module_files: u64,
    /// Bytes of all cache files (index included).
    pub cache_bytes: u64,
    /// The pin (SHA-256 of the index file).
    pub pin: String,
    /// Seconds per phase.
    pub seconds: BTreeMap<String, f64>,
    /// A layered build: the events of the bases' exports, all verified.
    pub base_verified: u64,
    /// A layered build: the constants of the environment after the bases'
    /// exports.
    pub base_constants: u64,
    /// A layered build: the constant rows whose record a base holds
    /// ([`crate::cache::module::Holder::Base`]), each served from its module's own copy.
    pub base_rows: u64,
    /// A layered build: the tables of the records without a module that are
    /// not written because they equal the lowest base's, as `level table
    /// (records)`.
    pub global_as_base: Vec<String>,
}

/// The file listing every kernel override (name, kind, reason), written
/// beside the index.
pub const OVERRIDES_FILE: &str = "overrides.tsv";

/// A build's output: its report and, on request, the replayed environment.
pub struct BuildOutput {
    /// The report.
    pub report: BuildReport,
    /// The replayed environment (with [`BuildOptions::keep_env`]).
    pub env: Option<Environment>,
}

/// Build the cache on a thread of its own with the checking stack.
///
/// # Errors
/// As [`build_here`], or a thread that could not start or panicked.
pub fn build(dump: &DumpDir, out_dir: &Path, options: &BuildOptions) -> LibraryResult<BuildReport> {
    let dump = dump.clone();
    let out_dir = out_dir.to_path_buf();
    let mut options = options.clone();
    options.keep_env = false;
    let handle = std::thread::Builder::new()
        .name("oxilean-library-build".into())
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || build_here(&dump, &out_dir, &options).map(|o| o.report))
        .map_err(|e| LibraryError::Invalid(format!("cannot start the build thread: {e}")))?;
    handle
        .join()
        .map_err(|_| LibraryError::Invalid("the build thread panicked".into()))?
}

/// The replay's result.
struct Replayed {
    store: RecordStore,
    overrides: HashMap<Name, ConstantInfo>,
    /// Why each override differs from its record, in replay order.
    override_rows: Vec<(Name, &'static str, String)>,
    env: Environment,
}

/// Replay the private export (step 2), after the private exports of `bases`
/// (lowest first; none for a dump that is not layered).
fn replay(dump: &DumpDir, bases: &[DumpDir], report: &mut BuildReport) -> LibraryResult<Replayed> {
    let mut replayer = Replayer::new().map_err(LibraryError::Replay)?;
    replayer.set_per_decl_fuel(Some(CORPUS_DECL_FUEL));
    for base in bases {
        let mut verified = 0u64;
        let mut failures: Vec<String> = Vec::new();
        let mut failed = 0u64;
        // the base's records are its own cache's: only the environment is kept
        base.stream_space(DumpLevel::Private, |decl, _| {
            let entry = replayer.replay(&decl);
            if entry.outcome.is_checked() {
                verified += 1;
            } else {
                failed += 1;
                if failures.len() < 20 {
                    failures.push(entry.name.to_string());
                }
            }
            Ok(())
        })?;
        if failed > 0 {
            return Err(LibraryError::Replay(format!(
                "base {}: {verified} verified, {failed} not verified; no cache is written. \
                 First: {}",
                base.root_module(),
                failures.join("; ")
            )));
        }
        report.base_verified += verified;
    }
    report.base_constants = replayer.env().constant_infos().count() as u64;
    let mut overrides: HashMap<Name, ConstantInfo> = HashMap::new();
    let mut override_rows: Vec<(Name, &'static str, String)> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut next_record = 0usize;
    let store = dump.stream_space(DumpLevel::Private, |decl, span| {
        if span.first != next_record {
            return Err(LibraryError::Replay(format!(
                "declaration records out of order: record {} after {next_record}",
                span.first
            )));
        }
        next_record = span.first + span.len;
        let entry = replayer.replay(&decl);
        report.decl_records += 1;
        match entry.outcome {
            ReplayOutcome::Checked => report.verified += 1,
            ReplayOutcome::Unsupported { feature } => {
                report.unsupported += 1;
                if failures.len() < 20 {
                    failures.push(format!("{}: unsupported ({feature})", entry.name));
                }
                return Ok(());
            }
            ReplayOutcome::Rejected { reason } => {
                report.rejected += 1;
                if failures.len() < 20 {
                    failures.push(format!("{}: rejected ({reason})", entry.name));
                }
                return Ok(());
            }
        }
        for ci in constant_infos(decl) {
            report.constants += 1;
            let ci = on_leans_fields(replayer.env().find(ci.name()), ci);
            match replayer.env().find(ci.name()) {
                // A fresh comparer per constant: its memo holds node
                // addresses of `ci`, which is dropped after this iteration.
                Some(installed) if KernelComparer::new().diff(installed, &ci).is_none() => {}
                Some(installed) => {
                    let reason = override_reason(installed, &ci);
                    *report.override_reasons.entry(reason.clone()).or_insert(0) += 1;
                    override_rows.push((ci.name().clone(), kind_label(installed), reason));
                    overrides.insert(ci.name().clone(), installed.clone());
                }
                None => {
                    return Err(LibraryError::Replay(format!(
                        "{} was verified but is not in the environment",
                        ci.name()
                    )))
                }
            }
        }
        Ok(())
    })?;
    if report.unsupported > 0 || report.rejected > 0 {
        return Err(LibraryError::Replay(format!(
            "{} verified, {} unsupported, {} rejected; no cache is written. First: {}",
            report.verified,
            report.unsupported,
            report.rejected,
            failures.join("; ")
        )));
    }
    if next_record != store.decls.len() {
        return Err(LibraryError::Replay(format!(
            "{next_record} of {} declaration records replayed",
            store.decls.len()
        )));
    }
    let env = replayer.env().clone();
    report.env_constants = env.constant_infos().count() as u64;
    if report.env_constants != report.base_constants + report.constants {
        return Err(LibraryError::Replay(format!(
            "the replayed environment has {} constants, the bases gave {} and the records \
             introduce {}; no cache is written",
            report.env_constants, report.base_constants, report.constants
        )));
    }
    for ci in overrides.values() {
        *report
            .overrides
            .entry(kind_label(ci).to_string())
            .or_insert(0) += 1;
    }
    Ok(Replayed {
        store,
        overrides,
        override_rows,
        env,
    })
}

/// `record` with the installed constant's `is_prop` when both are inductive
/// types: `is_prop` is not one of Lean's fields (no record carries it), so a
/// comparison on Lean's fields leaves it out.
pub(crate) fn on_leans_fields(
    installed: Option<&ConstantInfo>,
    record: ConstantInfo,
) -> ConstantInfo {
    match (installed, record) {
        (Some(ConstantInfo::Inductive(a)), ConstantInfo::Inductive(mut b)) => {
            b.is_prop = a.is_prop;
            ConstantInfo::Inductive(b)
        }
        (_, record) => record,
    }
}

/// What makes an installed constant differ from its record (on Lean's
/// fields): the fields other than expressions, or an expression (0: the
/// type; then value or recursor rules).
fn override_reason(installed: &ConstantInfo, record: &ConstantInfo) -> String {
    let why = KernelComparer::new()
        .diff(installed, record)
        .unwrap_or_default();
    let what = why.rsplit(": ").next().unwrap_or("");
    format!("{}: {what}", kind_label(installed))
}

/// A short kind label of a constant.
#[must_use]
pub fn kind_label(ci: &ConstantInfo) -> &'static str {
    match ci {
        ConstantInfo::Axiom(_) => "axiom",
        ConstantInfo::Definition(_) => "defn",
        ConstantInfo::Theorem(_) => "thm",
        ConstantInfo::Opaque(_) => "opaque",
        ConstantInfo::Quotient(_) => "quot",
        ConstantInfo::Inductive(_) => "induct",
        ConstantInfo::Constructor(_) => "ctor",
        ConstantInfo::Recursor(_) => "rec",
    }
}

/// Build the cache on the current thread (which needs the checking stack;
/// see [`build`]).
///
/// # Errors
/// An unreadable dump, a layered dump (it is built over its bases:
/// [`build_layered_here`]), a replay that does not verify everything, a failed
/// cross-check, or an I/O error writing the cache.
pub fn build_here(
    dump: &DumpDir,
    out_dir: &Path,
    options: &BuildOptions,
) -> LibraryResult<BuildOutput> {
    if dump.root().join(BASES_FILE).exists() {
        return Err(LibraryError::Invalid(format!(
            "{}: a layered dump ({BASES_FILE}); its cache is built over its bases' dumps and \
             caches",
            dump.root().display()
        )));
    }
    build_with(dump, None, out_dir, options)
}

/// The bases of a layered build.
struct LayerInput<'a> {
    /// The bases' dumps, lowest first.
    dumps: &'a [DumpDir],
    /// What the cross-check and the constant rows need of them.
    facts: &'a BaseFacts,
    /// The number of their modules.
    base_modules: u32,
    /// The index's rows of them.
    refs: Vec<BaseRef>,
    /// The cache of the lowest base (it holds the process tables).
    lowest: &'a Library,
}

/// Build the cache of a library over its bases on the current thread (which
/// needs the checking stack): `layered` the library's dump with its bases'
/// dumps ([`LayeredDump::open`] has held each to its row of `bases.tsv`),
/// `base_caches` the bases' caches in the same order. See the module
/// documentation. A dump without a base is built as [`build_here`] builds it.
///
/// # Errors
/// As [`build_here`]; a base cache that was not built from the base dump the
/// library's dump pins (another root module, another `MANIFEST.tsv`, another
/// number of modules); an event of a base's export that does not verify.
pub fn build_layered_here(
    layered: &LayeredDump,
    base_caches: &[Arc<Library>],
    out_dir: &Path,
    options: &BuildOptions,
) -> LibraryResult<BuildOutput> {
    if layered.bases.is_empty() {
        return build_here(&layered.dump, out_dir, options);
    }
    if base_caches.len() != layered.bases.len() {
        return Err(LibraryError::Invalid(format!(
            "{} base dump(s), {} base cache(s)",
            layered.bases.len(),
            base_caches.len()
        )));
    }
    let mut refs = Vec::with_capacity(base_caches.len());
    for ((pin, dump), cache) in layered.pins.iter().zip(&layered.bases).zip(base_caches) {
        let root = comps(dump.root_components().to_vec());
        let index = cache.index();
        let what = if index.root_module != root {
            Some(format!(
                "its root module is {}",
                module_text(&index.root_module)
            ))
        } else if index.source.manifest_sha256 != pin.manifest_sha256 {
            Some(format!(
                "it was built from the dump with MANIFEST.tsv {}, {BASES_FILE} pins {}",
                index.source.manifest_sha256, pin.manifest_sha256
            ))
        } else if index.modules.len() as u64 != pin.modules {
            Some(format!(
                "it has {} modules, {BASES_FILE} pins {}",
                index.modules.len(),
                pin.modules
            ))
        } else {
            None
        };
        if let Some(what) = what {
            return Err(LibraryError::Invalid(format!(
                "the cache given for the base {}: {what}; no cache is written",
                dump.root_module()
            )));
        }
        refs.push(BaseRef {
            root_module: root,
            pin: cache.pin().to_string(),
            modules: pin.modules,
            manifest_sha256: pin.manifest_sha256.clone(),
        });
    }
    let facts = layered.base_facts()?;
    let base_modules = u32::try_from(layered.base_modules())
        .map_err(|_| LibraryError::Invalid("the bases' module count".into()))?;
    let lowest: &Library = base_caches
        .first()
        .ok_or_else(|| LibraryError::Invalid("no base cache".into()))?;
    build_with(
        &layered.dump,
        Some(LayerInput {
            dumps: &layered.bases,
            facts: &facts,
            base_modules,
            refs,
            lowest,
        }),
        out_dir,
        options,
    )
}

fn build_with(
    dump: &DumpDir,
    layer: Option<LayerInput<'_>>,
    out_dir: &Path,
    options: &BuildOptions,
) -> LibraryResult<BuildOutput> {
    let mut report = BuildReport::default();
    let mut t = Instant::now();
    let lap = |report: &mut BuildReport, what: &str, t: &mut Instant| {
        report
            .seconds
            .insert(what.to_string(), t.elapsed().as_secs_f64());
        *t = Instant::now();
    };
    let manifest = dump.manifest()?;
    let ptables = dump.read_tables(DumpLevel::Private)?;
    let etables = dump.read_tables(DumpLevel::Exported)?;
    let stables = dump.read_tables(DumpLevel::Server)?;
    lap(&mut report, "read tables", &mut t);
    let replayed = replay(dump, layer.as_ref().map_or(&[], |l| l.dumps), &mut report)?;
    lap(&mut report, "replay", &mut t);
    if let Some(expected) = options.expected_verified {
        if expected != report.verified {
            return Err(LibraryError::Replay(format!(
                "verified {} declarations, expected {expected}; no cache is written",
                report.verified
            )));
        }
    }
    if let Some(expected) = &options.expected_overrides {
        if expected != &report.overrides {
            return Err(LibraryError::Replay(format!(
                "kernel overrides per kind {:?}, expected {expected:?}; no cache is written",
                report.overrides
            )));
        }
    }
    let estore = dump.read_space(DumpLevel::Exported)?;
    let sstore = dump.read_space(DumpLevel::Server)?;
    lap(&mut report, "read exported and server", &mut t);
    let pstore = &replayed.store;
    let own_modules: Vec<Name> = match &layer {
        Some(_) => dump
            .modules_txt()?
            .iter()
            .map(|m| kernel_name_of(m))
            .collect(),
        None => Vec::new(),
    };
    let layer_view = layer.as_ref().map(|l| Layer {
        base: l.facts,
        base_modules: u64::from(l.base_modules),
        own_modules: &own_modules,
    });
    let cross = cross_check_levels_layered(
        dump,
        LevelInput {
            store: pstore,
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
        layer_view.as_ref(),
    )?;
    lap(&mut report, "cross-check", &mut t);
    if !cross.passed() {
        return Err(LibraryError::CrossCheck(cross.render()));
    }
    report.cross_private = cross.private;
    report.cross_exported = cross.exported;
    report.cross_server = cross.server;
    let levels = [
        (DumpLevel::Private, pstore),
        (DumpLevel::Exported, &estore),
        (DumpLevel::Server, &sstore),
    ];
    // The tables without a module that the lowest base's cache holds already.
    let as_base: Vec<GlobalAsBase> = match &layer {
        Some(l) => global_tables_as_base(dump, &levels, l.lowest)?,
        None => Vec::new(),
    };
    report.global_as_base = as_base
        .iter()
        .map(|g| format!("{} {} ({})", g.level, g.table, g.records))
        .collect();
    let digests = dump_table_digests_without(dump, &levels, &as_base)?;
    lap(&mut report, "table digests", &mut t);
    let source = SourcePins {
        files: manifest
            .iter()
            .map(|(p, r)| (p.clone(), r.sha256.clone()))
            .collect(),
        manifest_sha256: sha256_hex(
            &std::fs::read(dump.root().join("MANIFEST.tsv"))
                .map_err(|e| LibraryError::io("MANIFEST.tsv", &e))?,
        ),
    };
    let root_module = comps(dump.root_components().to_vec());
    let index = write_cache(
        out_dir,
        &replayed,
        Spaces {
            estore: &estore,
            sstore: &sstore,
        },
        LevelTables {
            private: ptables,
            exported: etables,
            server: stables,
        },
        CacheExtras {
            source,
            root_module,
            digests,
            layer: layer.as_ref().map(|l| CacheLayer {
                base_modules: l.base_modules,
                base_declared: &l.facts.private.declared,
                info: LayerInfo {
                    bases: l.refs.clone(),
                    global_as_base: as_base,
                },
            }),
        },
        &report,
        options.write_version.unwrap_or(FORMAT_VERSION),
    )?;
    report.module_files = index.module_files;
    report.cache_bytes = index.bytes;
    report.pin = index.pin;
    report.base_rows = index.base_rows;
    lap(&mut report, "write cache", &mut t);
    Ok(BuildOutput {
        report,
        env: if options.keep_env {
            Some(replayed.env)
        } else {
            None
        },
    })
}

pub(crate) fn comps(c: Vec<NameComponent>) -> Vec<CComp> {
    c.into_iter()
        .map(|x| match x {
            NameComponent::Str(s) => CComp::Str(s),
            NameComponent::Num(n) => CComp::Num(n),
        })
        .collect()
}

/// What the index records beyond the modules.
struct CacheExtras<'a> {
    source: SourcePins,
    root_module: Vec<CComp>,
    digests: Vec<TableDigest>,
    layer: Option<CacheLayer<'a>>,
}

/// What a layered cache is written with.
struct CacheLayer<'a> {
    /// The number of the bases' modules: the environment index of the
    /// library's first module.
    base_modules: u32,
    /// The constants of the bases' private exports.
    base_declared: &'a HashSet<Name>,
    /// The index's layer record.
    info: LayerInfo,
}

/// What [`write_cache`] wrote.
struct Written {
    module_files: u64,
    bytes: u64,
    pin: String,
    base_rows: u64,
}

fn write_cache(
    out_dir: &Path,
    replayed: &Replayed,
    spaces: Spaces<'_>,
    tables: LevelTables,
    extras: CacheExtras<'_>,
    report: &BuildReport,
    version: u32,
) -> LibraryResult<Written> {
    let pstore = &replayed.store;
    let LevelTables {
        private: ptables,
        exported: mut etables,
        server: stables,
    } = tables;
    std::fs::create_dir_all(out_dir)
        .map_err(|e| LibraryError::io(&out_dir.display().to_string(), &e))?;
    // Modules: slot = environment index, less the bases' modules (a layered
    // dump's first module has the environment index of their number).
    let n_modules = ptables.module.len();
    let base_modules = extras.layer.as_ref().map_or(0, |l| l.base_modules);
    let slot_of_idx = |idx: u32| -> LibraryResult<usize> {
        idx.checked_sub(base_modules)
            .map(|s| s as usize)
            .filter(|s| *s < n_modules)
            .ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "module index {idx}: not one of the {n_modules} modules after the bases' \
                     {base_modules}"
                ))
            })
    };
    let mut slot_of_pmod: HashMap<u32, usize> = HashMap::new();
    let mut slots_seen: HashSet<usize> = HashSet::new();
    for m in &ptables.module {
        let s = slot_of_idx(m.idx)?;
        if !slots_seen.insert(s) {
            return Err(LibraryError::Invalid(format!(
                "module index {}: two modules",
                m.idx
            )));
        }
        slot_of_pmod.insert(m.module.0, s);
    }
    let mut slot_of_emod: HashMap<u32, usize> = HashMap::new();
    for m in &etables.module {
        slot_of_emod.insert(m.module.0, slot_of_idx(m.idx)?);
    }
    let mut slot_of_smod: HashMap<u32, usize> = HashMap::new();
    for m in &stables.module {
        slot_of_smod.insert(m.module.0, slot_of_idx(m.idx)?);
    }
    let visibility = std::mem::take(&mut etables.visibility);
    let vis: HashMap<(u32, u32), &VisibilityRec> = visibility
        .iter()
        .map(|v| ((v.module.0, v.pos), v))
        .collect();
    let module_rows = ptables.module.clone();
    let constant_rows = ptables.constant.clone();
    // Which module holds each declaration record: the first module of its
    // constants (`constant` rows with `first` and no exclusion).
    let mut slot_of_const: HashMap<&Name, usize> = HashMap::new();
    for r in &constant_rows {
        if r.first && r.excluded.is_none() {
            if let (Some(n), Some(&s)) =
                (pstore.kernel_name(r.name.0), slot_of_pmod.get(&r.module.0))
            {
                slot_of_const.insert(n, s);
            }
        }
    }
    let mut records: Vec<Vec<usize>> = vec![Vec::new(); n_modules];
    for (k, d) in pstore.decls.iter().enumerate() {
        let mut slot: Option<usize> = None;
        for n in d.introduced_names() {
            let kn = pstore
                .kernel_name(n)
                .ok_or_else(|| LibraryError::Invalid(format!("name index {n}")))?;
            let s = *slot_of_const.get(kn).ok_or_else(|| {
                LibraryError::Invalid(format!("{kn}: no first, unexcluded constant row"))
            })?;
            if slot.is_some_and(|x| x != s) {
                return Err(LibraryError::Invalid(format!(
                    "declaration record {k} spans two modules"
                )));
            }
            slot = Some(s);
        }
        let s = slot
            .ok_or_else(|| LibraryError::Invalid(format!("declaration record {k} has no name")))?;
        records[s].push(k);
    }
    // Where every record is, with the shape facts the exported level needs.
    let mut holders: HashMap<Name, (RecordLoc, bool)> = HashMap::new();
    for (s, recs) in records.iter().enumerate() {
        for (slot, &k) in recs.iter().enumerate() {
            let loc = RecordLoc {
                env_idx: u32::try_from(s)
                    .ok()
                    .and_then(|s| s.checked_add(base_modules))
                    .ok_or_else(|| LibraryError::Invalid("module index".into()))?,
                slot: u32::try_from(slot).map_err(|_| LibraryError::Invalid("slot".into()))?,
            };
            for part in split_decl(&pstore.decls[k]) {
                if let Some(n) = pstore.kernel_name(part.common().name) {
                    holders.insert(n.clone(), (loc, part_shape(&part).unsafe_as_axiom));
                }
            }
        }
    }
    let mut rows: Vec<Vec<&ConstantRec>> = vec![Vec::new(); n_modules];
    for r in &constant_rows {
        let s = *slot_of_pmod
            .get(&r.module.0)
            .ok_or_else(|| LibraryError::Invalid("constant row of an unknown module".into()))?;
        rows[s].push(r);
    }
    let (psets, mut pglobal) =
        ptables.split_by_module(n_modules, &|m| slot_of_pmod.get(&m).copied())?;
    let (esets, mut eglobal) =
        etables.split_by_module(n_modules, &|m| slot_of_emod.get(&m).copied())?;
    let (ssets, mut sglobal) =
        stables.split_by_module(n_modules, &|m| slot_of_smod.get(&m).copied())?;
    // The tables the lowest base's cache holds are not written again.
    for g in extras.layer.iter().flat_map(|l| &l.info.global_as_base) {
        let id = TableId::from_stem(&g.table)
            .ok_or_else(|| LibraryError::Invalid(format!("no table {}", g.table)))?;
        let set = match DumpLevel::from_label(&g.level) {
            Some(DumpLevel::Private) => &mut pglobal,
            Some(DumpLevel::Exported) => &mut eglobal,
            Some(DumpLevel::Server) => &mut sglobal,
            None => return Err(LibraryError::Invalid(format!("no level {}", g.level))),
        };
        if set.len_of(id) as u64 != g.records {
            return Err(LibraryError::Invalid(format!(
                "{} {}: {} records without a module, {} said to be the base's",
                g.level,
                g.table,
                set.len_of(id),
                g.records
            )));
        }
        set.clear_table(id);
    }
    let mut base_rows = 0u64;
    let mut entries: Vec<ModuleFileEntry> = Vec::with_capacity(n_modules);
    let mut total_bytes = 0u64;
    let mut psets = psets.into_iter();
    let mut esets = esets.into_iter();
    let mut ssets = ssets.into_iter();
    let mut records = records.into_iter();
    let mut rows = rows.into_iter();
    let mut sorted_rows = module_rows.clone();
    sorted_rows.sort_by_key(|m| m.idx);
    for m in &sorted_rows {
        let module = comps(components_of(pstore, m.module.0)?);
        let imports = m
            .imports
            .iter()
            .map(|i| {
                Ok(CImport {
                    module: comps(components_of(pstore, i.module.0)?),
                    public: i.public,
                    meta: i.meta,
                    all: i.all,
                })
            })
            .collect::<LibraryResult<Vec<_>>>()?;
        let input = ModuleInput {
            env_idx: m.idx,
            module: module.clone(),
            is_module: m.is_module,
            imports: imports.clone(),
            rows: rows.next().unwrap_or_default(),
            vis: &vis,
            holders: &holders,
            base_declared: extras.layer.as_ref().map(|l| l.base_declared),
            records: records.next().unwrap_or_default(),
            tables: LevelTables {
                private: psets.next().unwrap_or_default(),
                exported: esets.next().unwrap_or_default(),
                server: ssets.next().unwrap_or_default(),
            },
        };
        let (head, body) = build_module(input, replayed, spaces)?;
        base_rows += head.consts.iter().filter(|c| c.holder.in_base()).count() as u64;
        let bytes = encode_module_file(&head, &body, version)?;
        let file = module_file_name(m.idx);
        std::fs::write(out_dir.join(&file), &bytes).map_err(|e| LibraryError::io(&file, &e))?;
        total_bytes += bytes.len() as u64;
        entries.push(ModuleFileEntry {
            module,
            env_idx: m.idx,
            file,
            sha256: sha256_hex(&bytes),
            bytes: bytes.len() as u64,
            is_module: m.is_module,
            imports,
            constants: u32::try_from(head.consts.len()).unwrap_or(u32::MAX),
            decls: u32::try_from(head.decls.len()).unwrap_or(u32::MAX),
        });
    }
    // The records without a module.
    let mut pools = LocalPools::new();
    let tp = copy_tables(&mut pools, pstore, &mut CopyMemo::default(), pglobal)?;
    let te = copy_tables(&mut pools, spaces.estore, &mut CopyMemo::default(), eglobal)?;
    let ts = copy_tables(&mut pools, spaces.sstore, &mut CopyMemo::default(), sglobal)?;
    let enc = encode_levels(&tp, te, ts)?;
    let mut expr_offsets = vec![0u32];
    let mut expr_bytes = Vec::new();
    for e in &pools.exprs {
        expr_bytes.extend_from_slice(&encode(e)?);
        expr_offsets.push(offset(expr_bytes.len())?);
    }
    let head = ModuleHead {
        module: Vec::new(),
        env_idx: u32::MAX,
        is_module: false,
        imports: Vec::new(),
        names: pools.names.clone(),
        levels: pools.levels.clone(),
        expr_count: offset(pools.exprs.len())?,
        decls: Vec::new(),
        consts: Vec::new(),
        override_count: 0,
    };
    let body = ModuleBody {
        expr_offsets,
        expr_bytes,
        decl_offsets: vec![0],
        decl_bytes: Vec::new(),
        overrides: Vec::new(),
        tables_private: enc.private,
        tables_exported: enc.exported,
        exported_same: enc.exported_same,
        tables_server: enc.server,
        server_same: enc.server_same,
        copies: Vec::new(),
    };
    let bytes = encode_module_file(&head, &body, version)?;
    let file = GLOBAL_FILE.to_string();
    std::fs::write(out_dir.join(&file), &bytes).map_err(|e| LibraryError::io(&file, &e))?;
    total_bytes += bytes.len() as u64;
    let global = ModuleFileEntry {
        module: Vec::new(),
        env_idx: u32::MAX,
        file,
        sha256: sha256_hex(&bytes),
        bytes: bytes.len() as u64,
        is_module: false,
        imports: Vec::new(),
        constants: 0,
        decls: 0,
    };
    let index = LibraryIndex {
        meta: CMeta::of(&pstore.meta),
        source: extras.source,
        modules: entries,
        global,
        counts: CacheCounts {
            decl_records: report.decl_records,
            constants: report.constants,
            overrides: replayed.overrides.len() as u64,
            verified: report.verified,
            unsupported: report.unsupported,
            rejected: report.rejected,
        },
        producer: producer(),
        override_counts: report
            .overrides
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
        root_module: extras.root_module,
        levels: DumpLevel::ALL
            .iter()
            .map(|l| l.label().to_string())
            .collect(),
        table_digests: extras.digests,
    };
    // `overrides.tsv` beside the index (not pinned, not read by the loader):
    // every override with its kind and what differs from the record
    let mut tsv = String::from("name\tkind\treason\n");
    for (n, k, r) in &replayed.override_rows {
        tsv.push_str(&format!("{n}\t{k}\t{r}\n"));
    }
    std::fs::write(out_dir.join(OVERRIDES_FILE), tsv)
        .map_err(|e| LibraryError::io(OVERRIDES_FILE, &e))?;
    let bytes = encode_layered_index(&index, extras.layer.as_ref().map(|l| &l.info), version)?;
    std::fs::write(out_dir.join(INDEX_FILE), &bytes)
        .map_err(|e| LibraryError::io(INDEX_FILE, &e))?;
    total_bytes += bytes.len() as u64;
    let pin = pin_of(&bytes);
    std::fs::write(out_dir.join(PIN_FILE), format!("{pin}\n"))
        .map_err(|e| LibraryError::io(PIN_FILE, &e))?;
    Ok(Written {
        module_files: index.modules.len() as u64,
        bytes: total_bytes,
        pin,
        base_rows,
    })
}
