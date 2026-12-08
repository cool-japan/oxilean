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
//! *Kernel overrides.* For most constants the replay installs exactly what
//! the record materializes to. Not for all: for an inductive record the
//! kernel installs the recursors **it derived** (which are not term-identical
//! to Lean's, `TODO_VERIFY.md` G11) and the `isProp` flag of its derivation
//! (the format has no such field). The cache keeps Lean's record and, for
//! each such constant, the installed form, so that the environment a cache
//! loads is the replayed one (gate G-1). The overrides are a counted, named
//! outcome of the build. TODO(G11): once the kernel derives Lean's recursor
//! terms, the recursor overrides disappear; the `isProp` ones stay.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Instant;

use oxilean_export::records::DeclRec;
use oxilean_export::{RecordStore, ReplayOutcome, Replayer, CORPUS_DECL_FUEL};
use oxilean_kernel::{ConstantInfo, Environment, Name};

use crate::cache::format::{
    c_decl, encode, CConst, CCtor, CDecl, CHints, CInductType, CQuotKind, CRecursor, CRule, CSafety,
};
use crate::cache::index::{
    encode_index, pin_of, CMeta, CacheCounts, LibraryIndex, ModuleFileEntry, SourcePins,
    TableDigest, INDEX_FILE, PIN_FILE,
};
use crate::cache::module::{
    constant_infos, encode_module_file, sha256_hex, CComp, CImport, ConstEntry, DeclEntry,
    ModuleBody, ModuleHead, OverrideRec, RecordLoc, VisEntry, FORMAT_VERSION, SAME_AS_EXPORTED,
    SAME_AS_PRIVATE,
};
use crate::cache::pools::{CopyMemo, LocalPools};
use crate::compare::{split_decl, KernelComparer};
use crate::crosscheck::{cross_check_levels, CrossCheckReport, LevelInput};
use crate::dump::{components_of, DumpDir, DumpLevel, NameComponent};
use crate::error::{LibraryError, LibraryResult};
use crate::exported::part_shape;
use crate::table_gate::{dump_table_digests, module_file_name, GLOBAL_FILE};
use crate::tables::common::ConstKind;
use crate::tables::extra::{ConstantCopyRec, HintsRec, SafetyRec};
use crate::tables::refs::NameRole;
use crate::tables::types::{ConstantRec, VisibilityRec};
use crate::tables::{TableId, TableSet, TableVisitor};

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

/// Parse `kind=count,kind=count,…` (the `--expected-overrides` argument).
///
/// # Errors
/// A malformed pair.
pub fn parse_override_counts(text: &str) -> LibraryResult<BTreeMap<String, u64>> {
    let mut out = BTreeMap::new();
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

/// Replay the private export (step 2).
fn replay(dump: &DumpDir, report: &mut BuildReport) -> LibraryResult<Replayed> {
    let mut replayer = Replayer::new().map_err(LibraryError::Replay)?;
    replayer.set_per_decl_fuel(Some(CORPUS_DECL_FUEL));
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
    if report.env_constants != report.constants {
        return Err(LibraryError::Replay(format!(
            "the replayed environment has {} constants, the records introduce {}; no cache is written",
            report.env_constants, report.constants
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

/// What makes an installed constant differ from its record: `isProp` alone
/// (an inductive type), the fields other than expressions, or an expression
/// (0: the type; then value or recursor rules).
fn override_reason(installed: &ConstantInfo, record: &ConstantInfo) -> String {
    if let (ConstantInfo::Inductive(a), ConstantInfo::Inductive(b)) = (installed, record) {
        let mut b2 = b.clone();
        b2.is_prop = a.is_prop;
        if KernelComparer::new()
            .diff(installed, &ConstantInfo::Inductive(b2))
            .is_none()
        {
            return "induct: isProp only".to_string();
        }
    }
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
/// An unreadable dump, a replay that does not verify everything, a failed
/// cross-check, or an I/O error writing the cache.
pub fn build_here(
    dump: &DumpDir,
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
    let replayed = replay(dump, &mut report)?;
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
    let cross = cross_check_levels(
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
    )?;
    lap(&mut report, "cross-check", &mut t);
    if !cross.passed() {
        return Err(LibraryError::CrossCheck(cross.render()));
    }
    report.cross_private = cross.private;
    report.cross_exported = cross.exported;
    report.cross_server = cross.server;
    let digests = dump_table_digests(
        dump,
        &[
            (DumpLevel::Private, pstore),
            (DumpLevel::Exported, &estore),
            (DumpLevel::Server, &sstore),
        ],
    )?;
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
        },
        &report,
        options.write_version.unwrap_or(FORMAT_VERSION),
    )?;
    report.module_files = index.0;
    report.cache_bytes = index.1;
    report.pin = index.2;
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

/// Copies table references from a dump space into a module's pools.
struct CopyRefs<'a> {
    pools: &'a mut LocalPools,
    src: &'a RecordStore,
    memo: &'a mut CopyMemo,
    error: Option<LibraryError>,
}

impl TableVisitor for CopyRefs<'_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, _table: TableId, idx: &mut u32, _role: NameRole) {
        match self.pools.name_from(self.src, self.memo, *idx) {
            Ok(i) => *idx = i,
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
    fn expr(&mut self, _table: TableId, idx: &mut u32) {
        match self.pools.expr_from(self.src, self.memo, *idx) {
            Ok(i) => *idx = i,
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
}

/// A module's tables at the three levels, encoded.
struct EncodedLevels {
    private: Vec<u8>,
    exported: Vec<u8>,
    exported_same: Vec<u16>,
    server: Vec<u8>,
    server_same: Vec<(u16, u8)>,
}

/// Encode a module's three levels of tables, storing a table equal at two
/// levels once (gatekeeper GK-19 (a), GK-9): an exported table equal to the
/// private one is emptied in the exported set and listed in
/// `exported_same`; a server table equal to the private one, or else to the
/// exported one, is emptied in the server set and listed in `server_same`
/// with the level it is stored at.
fn encode_levels(p: &TableSet, mut e: TableSet, mut s: TableSet) -> LibraryResult<EncodedLevels> {
    let id_of = |k: usize| u16::try_from(k).map_err(|_| LibraryError::Invalid("table id".into()));
    let mut server_same = Vec::new();
    let vs_private = p.diff_by_table(&s);
    let vs_exported = e.diff_by_table(&s);
    for (k, ((id, n, d, _), (_, n2, d2, _))) in vs_private.into_iter().zip(vs_exported).enumerate()
    {
        if n > 0 && d == 0 {
            server_same.push((id_of(k)?, SAME_AS_PRIVATE));
            s.clear_table(id);
        } else if n2 > 0 && d2 == 0 {
            server_same.push((id_of(k)?, SAME_AS_EXPORTED));
            s.clear_table(id);
        }
    }
    let mut exported_same = Vec::new();
    for (k, (id, n, d, _)) in p.diff_by_table(&e).into_iter().enumerate() {
        if n > 0 && d == 0 {
            exported_same.push(id_of(k)?);
            e.clear_table(id);
        }
    }
    Ok(EncodedLevels {
        private: encode(p)?,
        exported: encode(&e)?,
        exported_same,
        server: encode(&s)?,
        server_same,
    })
}

fn copy_tables(
    pools: &mut LocalPools,
    src: &RecordStore,
    memo: &mut CopyMemo,
    mut tables: TableSet,
) -> LibraryResult<TableSet> {
    let mut v = CopyRefs {
        pools,
        src,
        memo,
        error: None,
    };
    tables.visit_refs(&mut v);
    if let Some(e) = v.error {
        return Err(e);
    }
    Ok(tables)
}

/// The record of a constant as the kernel installed it, in a module's pools.
fn kernel_cdecl(pools: &mut LocalPools, ci: &ConstantInfo) -> LibraryResult<(CDecl, Option<bool>)> {
    fn common(p: &mut LocalPools, c: &oxilean_kernel::ConstantVal) -> LibraryResult<CConst> {
        Ok(CConst {
            name: p.kernel_name(&c.name)?,
            level_params: c
                .level_params
                .iter()
                .map(|n| p.kernel_name(n))
                .collect::<LibraryResult<_>>()?,
            ty: p.kernel_expr(&c.ty)?,
        })
    }
    fn names(p: &mut LocalPools, ns: &[Name]) -> LibraryResult<Vec<u32>> {
        ns.iter().map(|n| p.kernel_name(n)).collect()
    }
    let hints = |h: oxilean_kernel::ReducibilityHint| match h {
        oxilean_kernel::ReducibilityHint::Opaque => CHints::Opaque,
        oxilean_kernel::ReducibilityHint::Abbrev => CHints::Abbrev,
        oxilean_kernel::ReducibilityHint::Regular(k) => CHints::Regular(k),
    };
    let safety = |s: oxilean_kernel::DefinitionSafety| match s {
        oxilean_kernel::DefinitionSafety::Safe => CSafety::Safe,
        oxilean_kernel::DefinitionSafety::Unsafe => CSafety::Unsafe,
        oxilean_kernel::DefinitionSafety::Partial => CSafety::Partial,
    };
    Ok(match ci {
        ConstantInfo::Axiom(v) => (CDecl::Axiom(common(pools, &v.common)?, v.is_unsafe), None),
        ConstantInfo::Definition(v) => (
            CDecl::Defn(
                common(pools, &v.common)?,
                pools.kernel_expr(&v.value)?,
                hints(v.hints),
                safety(v.safety),
                names(pools, &v.all)?,
            ),
            None,
        ),
        ConstantInfo::Theorem(v) => (
            CDecl::Thm(
                common(pools, &v.common)?,
                pools.kernel_expr(&v.value)?,
                names(pools, &v.all)?,
            ),
            None,
        ),
        ConstantInfo::Opaque(v) => (
            CDecl::Opaque(
                common(pools, &v.common)?,
                pools.kernel_expr(&v.value)?,
                names(pools, &v.all)?,
                v.is_unsafe,
            ),
            None,
        ),
        ConstantInfo::Quotient(v) => {
            let kind = match v.kind {
                oxilean_kernel::QuotKind::Type => CQuotKind::Type,
                oxilean_kernel::QuotKind::Mk => CQuotKind::Ctor,
                oxilean_kernel::QuotKind::Lift => CQuotKind::Lift,
                oxilean_kernel::QuotKind::Ind => CQuotKind::Ind,
            };
            (CDecl::Quot(common(pools, &v.common)?, kind), None)
        }
        ConstantInfo::Inductive(v) => (
            CDecl::Inductive(
                vec![CInductType {
                    common: common(pools, &v.common)?,
                    num_params: v.num_params,
                    num_indices: v.num_indices,
                    all: names(pools, &v.all)?,
                    ctors: names(pools, &v.ctors)?,
                    num_nested: v.num_nested,
                    is_rec: v.is_rec,
                    is_reflexive: v.is_reflexive,
                    is_unsafe: v.is_unsafe,
                }],
                Vec::new(),
                Vec::new(),
            ),
            Some(v.is_prop),
        ),
        ConstantInfo::Constructor(v) => (
            CDecl::Inductive(
                Vec::new(),
                vec![CCtor {
                    common: common(pools, &v.common)?,
                    induct: pools.kernel_name(&v.induct)?,
                    cidx: v.cidx,
                    num_params: v.num_params,
                    num_fields: v.num_fields,
                    is_unsafe: v.is_unsafe,
                }],
                Vec::new(),
            ),
            None,
        ),
        ConstantInfo::Recursor(v) => {
            let mut rules = Vec::with_capacity(v.rules.len());
            for r in &v.rules {
                rules.push(CRule {
                    ctor: pools.kernel_name(&r.ctor)?,
                    nfields: r.nfields,
                    rhs: pools.kernel_expr(&r.rhs)?,
                });
            }
            (
                CDecl::Inductive(
                    Vec::new(),
                    Vec::new(),
                    vec![CRecursor {
                        common: common(pools, &v.common)?,
                        all: names(pools, &v.all)?,
                        num_params: v.num_params,
                        num_indices: v.num_indices,
                        num_motives: v.num_motives,
                        num_minors: v.num_minors,
                        rules,
                        k: v.k,
                        is_unsafe: v.is_unsafe,
                    }],
                ),
                None,
            )
        }
    })
}

/// Everything one module file is made from.
struct ModuleInput<'a> {
    env_idx: u32,
    module: Vec<CComp>,
    is_module: bool,
    imports: Vec<CImport>,
    rows: Vec<&'a ConstantRec>,
    vis: &'a HashMap<(u32, u32), &'a VisibilityRec>,
    holders: &'a HashMap<Name, (RecordLoc, bool)>,
    records: Vec<usize>,
    tables: LevelTables,
}

/// The exported and server pool spaces of the dump.
#[derive(Clone, Copy)]
struct Spaces<'a> {
    estore: &'a RecordStore,
    sstore: &'a RecordStore,
}

/// The tables of the three levels (of the dump, or of one module).
#[derive(Default)]
struct LevelTables {
    private: TableSet,
    exported: TableSet,
    server: TableSet,
}

/// What the index records beyond the modules.
struct CacheExtras {
    source: SourcePins,
    root_module: Vec<CComp>,
    digests: Vec<TableDigest>,
}

fn build_module(
    input: ModuleInput<'_>,
    replayed: &Replayed,
    spaces: Spaces<'_>,
) -> LibraryResult<(ModuleHead, ModuleBody)> {
    let pstore = &replayed.store;
    let mut pools = LocalPools::new();
    let mut memo_p = CopyMemo::default();
    let mut memo_e = CopyMemo::default();
    let mut memo_s = CopyMemo::default();
    // Declaration records.
    let mut decls: Vec<DeclEntry> = Vec::with_capacity(input.records.len());
    let mut decl_recs: Vec<CDecl> = Vec::with_capacity(input.records.len());
    let mut slot_of_name: HashMap<u32, u32> = HashMap::new();
    let mut overrides: Vec<OverrideRec> = Vec::new();
    for &k in &input.records {
        let rec: &DeclRec = &pstore.decls[k];
        let mut c = c_decl(rec);
        let (mut ns, mut es) = (Vec::new(), Vec::new());
        c.refs_mut(&mut |n| ns.push(*n), &mut |e| es.push(*e));
        let mut nmap = HashMap::new();
        for n in ns {
            nmap.insert(n, pools.name_from(pstore, &mut memo_p, n)?);
        }
        let mut emap = HashMap::new();
        for e in es {
            emap.insert(e, pools.expr_from(pstore, &mut memo_p, e)?);
        }
        c.refs_mut(
            &mut |n| *n = nmap.get(n).copied().unwrap_or(u32::MAX),
            &mut |e| *e = emap.get(e).copied().unwrap_or(u32::MAX),
        );
        let slot = u32::try_from(decls.len())
            .map_err(|_| LibraryError::Invalid("too many declarations".into()))?;
        let mut names = Vec::new();
        for n in rec.introduced_names() {
            let local = pools.name_from(pstore, &mut memo_p, n)?;
            names.push(local);
            slot_of_name.insert(local, slot);
            let kn = pstore
                .kernel_name(n)
                .ok_or_else(|| LibraryError::Invalid(format!("name index {n} out of range")))?;
            if let Some(ci) = replayed.overrides.get(kn) {
                let (decl, is_prop) = kernel_cdecl(&mut pools, ci)?;
                overrides.push(OverrideRec {
                    name: local,
                    decl,
                    is_prop,
                });
            }
        }
        decls.push(DeclEntry {
            seq: u32::try_from(k).map_err(|_| LibraryError::Invalid("too many records".into()))?,
            names,
        });
        decl_recs.push(c);
    }
    // Constant rows with visibility.
    let mut consts = Vec::with_capacity(input.rows.len());
    for r in &input.rows {
        let name = pools.name_from(pstore, &mut memo_p, r.name.0)?;
        let kn = pstore
            .kernel_name(r.name.0)
            .ok_or_else(|| LibraryError::Invalid(format!("name index {}", r.name.0)))?;
        let (holder, unsafe_as_axiom) = match (r.excluded, input.holders.get(kn)) {
            (Some(_), _) => (None, false),
            (None, Some(&(loc, u))) => (Some(loc), u),
            (None, None) => {
                return Err(LibraryError::Invalid(format!(
                    "constant row {} of module {}: {kn} has no declaration record",
                    r.pos, input.env_idx
                )))
            }
        };
        let decl = match holder {
            Some(loc) if loc.env_idx == input.env_idx => Some(loc.slot),
            _ => None,
        };
        if decl.is_some() != (r.first && r.excluded.is_none()) {
            return Err(LibraryError::Invalid(format!(
                "constant row {} of module {}: {kn}: the record is {} but the row says first = {}",
                r.pos,
                input.env_idx,
                if decl.is_some() { "here" } else { "elsewhere" },
                r.first
            )));
        }
        if let Some(slot) = decl {
            if slot_of_name.get(&name) != Some(&slot) {
                return Err(LibraryError::Invalid(format!(
                    "{kn}: declaration slot mismatch"
                )));
            }
        }
        let vis = input.vis.get(&(r.module.0, r.pos)).map(|v| VisEntry {
            visible: v.visible,
            value: v.value,
            exported_kind: v.exported_kind,
        });
        consts.push(ConstEntry {
            name,
            pos: r.pos,
            kind: r.kind,
            first: r.first,
            excluded: r.excluded,
            decl,
            vis,
            unsafe_as_axiom,
            holder,
            copy: None,
        });
    }
    let tp = copy_tables(&mut pools, pstore, &mut memo_p, input.tables.private)?;
    // Each module's own copy of a constant with rows in several modules
    // (GK-6 (2)): the private `constant_copy` rows, already in the pools.
    let mut copies: Vec<CDecl> = Vec::with_capacity(tp.constant_copy.len());
    for row in &tp.constant_copy {
        let k = u32::try_from(copies.len())
            .map_err(|_| LibraryError::Invalid("too many copies".into()))?;
        let entry = consts
            .iter_mut()
            .find(|c| c.pos == row.pos)
            .ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "constant_copy row {} of module {}: no constant row",
                    row.pos, input.env_idx
                ))
            })?;
        if entry.name != row.name.0 || entry.copy.is_some() {
            return Err(LibraryError::Invalid(format!(
                "constant_copy row {} of module {}: name or position mismatch",
                row.pos, input.env_idx
            )));
        }
        entry.copy = Some(k);
        copies.push(copy_cdecl(row, input.env_idx)?);
    }
    // A row whose record another module holds must have its own copy.
    for c in &consts {
        if let Some(h) = c.holder {
            if h.env_idx != input.env_idx && c.copy.is_none() {
                return Err(LibraryError::Invalid(format!(
                    "constant row {} of module {}: its record is in module {} and it has no copy",
                    c.pos, input.env_idx, h.env_idx
                )));
            }
        }
    }
    let te = copy_tables(
        &mut pools,
        spaces.estore,
        &mut memo_e,
        input.tables.exported,
    )?;
    let ts = copy_tables(&mut pools, spaces.sstore, &mut memo_s, input.tables.server)?;
    let enc = encode_levels(&tp, te, ts)?;
    // Body: each record encoded on its own.
    let mut expr_offsets = Vec::with_capacity(pools.exprs.len() + 1);
    let mut expr_bytes = Vec::new();
    for e in &pools.exprs {
        expr_offsets.push(offset(expr_bytes.len())?);
        expr_bytes.extend_from_slice(&encode(e)?);
    }
    expr_offsets.push(offset(expr_bytes.len())?);
    let mut decl_offsets = Vec::with_capacity(decl_recs.len() + 1);
    let mut decl_bytes = Vec::new();
    for d in &decl_recs {
        decl_offsets.push(offset(decl_bytes.len())?);
        decl_bytes.extend_from_slice(&encode(d)?);
    }
    decl_offsets.push(offset(decl_bytes.len())?);
    let head = ModuleHead {
        module: input.module,
        env_idx: input.env_idx,
        is_module: input.is_module,
        imports: input.imports,
        names: pools.names.clone(),
        levels: pools.levels.clone(),
        expr_count: u32::try_from(pools.exprs.len())
            .map_err(|_| LibraryError::Invalid("expr pool".into()))?,
        decls,
        consts,
        override_count: u32::try_from(overrides.len())
            .map_err(|_| LibraryError::Invalid("overrides".into()))?,
    };
    let body = ModuleBody {
        expr_offsets,
        expr_bytes,
        decl_offsets,
        decl_bytes,
        overrides,
        tables_private: enc.private,
        tables_exported: enc.exported,
        exported_same: enc.exported_same,
        tables_server: enc.server,
        server_same: enc.server_same,
        copies,
    };
    Ok((head, body))
}

/// The one-constant record of a `constant_copy` row (module pools).
pub(crate) fn copy_cdecl(row: &ConstantCopyRec, env_idx: u32) -> LibraryResult<CDecl> {
    let bad = |what: &str| {
        LibraryError::Invalid(format!(
            "constant_copy row {} of module {env_idx}: {what}",
            row.pos
        ))
    };
    let common = CConst {
        name: row.name.0,
        level_params: row.level_params.iter().map(|n| n.0).collect(),
        ty: row.ty.0,
    };
    let all = || -> LibraryResult<Vec<u32>> {
        Ok(row
            .all
            .as_ref()
            .ok_or_else(|| bad("no `all`"))?
            .iter()
            .map(|c| c.0)
            .collect())
    };
    let value = || row.value.map(|v| v.0).ok_or_else(|| bad("no value"));
    Ok(match row.kind {
        ConstKind::Axiom => CDecl::Axiom(common, row.is_unsafe.ok_or_else(|| bad("no isUnsafe"))?),
        ConstKind::Thm => CDecl::Thm(common, value()?, all()?),
        ConstKind::Defn => CDecl::Defn(
            common,
            value()?,
            match row.hints.as_ref().ok_or_else(|| bad("no hints"))? {
                HintsRec::Opaque => CHints::Opaque,
                HintsRec::Abbrev => CHints::Abbrev,
                HintsRec::Regular(h) => CHints::Regular(*h),
            },
            match row.safety.ok_or_else(|| bad("no safety"))? {
                SafetyRec::Safe => CSafety::Safe,
                SafetyRec::Unsafe => CSafety::Unsafe,
                SafetyRec::Partial => CSafety::Partial,
            },
            all()?,
        ),
        ConstKind::Opaque => CDecl::Opaque(
            common,
            value()?,
            all()?,
            row.is_unsafe.ok_or_else(|| bad("no isUnsafe"))?,
        ),
        k => return Err(bad(&format!("a copy of kind {k:?}"))),
    })
}

fn offset(n: usize) -> LibraryResult<u32> {
    u32::try_from(n).map_err(|_| LibraryError::Invalid("a module body over 4 GiB".into()))
}

fn write_cache(
    out_dir: &Path,
    replayed: &Replayed,
    spaces: Spaces<'_>,
    tables: LevelTables,
    extras: CacheExtras,
    report: &BuildReport,
    version: u32,
) -> LibraryResult<(u64, u64, String)> {
    let pstore = &replayed.store;
    let LevelTables {
        private: ptables,
        exported: mut etables,
        server: stables,
    } = tables;
    std::fs::create_dir_all(out_dir)
        .map_err(|e| LibraryError::io(&out_dir.display().to_string(), &e))?;
    // Modules: slot = environment index.
    let n_modules = ptables.module.len();
    let mut slot_of_pmod: HashMap<u32, usize> = HashMap::new();
    for m in &ptables.module {
        slot_of_pmod.insert(m.module.0, m.idx as usize);
    }
    let mut slot_of_emod: HashMap<u32, usize> = HashMap::new();
    for m in &etables.module {
        slot_of_emod.insert(m.module.0, m.idx as usize);
    }
    let mut slot_of_smod: HashMap<u32, usize> = HashMap::new();
    for m in &stables.module {
        slot_of_smod.insert(m.module.0, m.idx as usize);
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
                    .map_err(|_| LibraryError::Invalid("module index".into()))?,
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
    let (psets, pglobal) =
        ptables.split_by_module(n_modules, &|m| slot_of_pmod.get(&m).copied())?;
    let (esets, eglobal) =
        etables.split_by_module(n_modules, &|m| slot_of_emod.get(&m).copied())?;
    let (ssets, sglobal) =
        stables.split_by_module(n_modules, &|m| slot_of_smod.get(&m).copied())?;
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
            records: records.next().unwrap_or_default(),
            tables: LevelTables {
                private: psets.next().unwrap_or_default(),
                exported: esets.next().unwrap_or_default(),
                server: ssets.next().unwrap_or_default(),
            },
        };
        let (head, body) = build_module(input, replayed, spaces)?;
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
    let bytes = encode_index(&index, version)?;
    std::fs::write(out_dir.join(INDEX_FILE), &bytes)
        .map_err(|e| LibraryError::io(INDEX_FILE, &e))?;
    total_bytes += bytes.len() as u64;
    let pin = pin_of(&bytes);
    std::fs::write(out_dir.join(PIN_FILE), format!("{pin}\n"))
        .map_err(|e| LibraryError::io(PIN_FILE, &e))?;
    Ok((index.modules.len() as u64, total_bytes, pin))
}
