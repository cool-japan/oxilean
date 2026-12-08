//! `oxilean library verify`: replay a cache again and compare it with what
//! it loads under its pin.
//!
//! The cache is opened under the pin (every module file checked against its
//! SHA-256 in the index), every declaration record is replayed through the
//! kernel in the export's order with the build's settings, and the
//! environment the replay produces is compared, constant by constant and
//! exactly, with the environment the cache loads at the private level
//! ([`compare_env`], the comparison gate G-1 uses as well). Then every
//! table digest the index records (one per cache file and level, computed by
//! the build from the dump's table files) is recomputed from the tables the
//! cache serves ([`crate::table_gate::verify_table_digests`]): a cache whose
//! tables differ from its dump fails here.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use oxilean_export::{ExportDecl, ReplayOutcome, Replayer, CORPUS_DECL_FUEL};
use oxilean_kernel::{ConstantInfo, Environment, Name};

use crate::build::{kind_label, CHECK_STACK_BYTES};
use crate::compare::KernelComparer;
use crate::dump::DumpLevel;
use crate::error::{LibraryError, LibraryResult};
use crate::loader::Library;
use crate::table_gate::{verify_table_digests, DigestReport};

/// The outcome of comparing loaded constants with an environment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvDiff {
    /// Constants compared (present on both sides).
    pub compared: u64,
    /// Constants that differ.
    pub differing: u64,
    /// In the loaded view, not in the environment.
    pub missing_from_env: u64,
    /// In the environment, not in the loaded view.
    pub extra_in_env: u64,
    /// Compared constants per kind.
    pub per_kind: BTreeMap<String, u64>,
    /// The first differences (at most 20).
    pub examples: Vec<String>,
}

impl EnvDiff {
    /// `true` when both sides have the same constants, all equal.
    #[must_use]
    pub fn equal(&self) -> bool {
        self.differing == 0 && self.missing_from_env == 0 && self.extra_in_env == 0
    }

    fn note(&mut self, s: String) {
        if self.examples.len() < 20 {
            self.examples.push(s);
        }
    }
}

/// Compare loaded constants with an environment, constant by constant,
/// exactly.
#[must_use]
pub fn compare_env(loaded: &HashMap<Name, ConstantInfo>, env: &Environment) -> EnvDiff {
    let mut d = EnvDiff::default();
    let mut cmp = KernelComparer::new();
    let mut names: Vec<&Name> = loaded.keys().collect();
    names.sort_by_key(|n| n.to_string());
    for n in names {
        let Some(a) = loaded.get(n) else { continue };
        match env.find(n) {
            Some(b) => {
                d.compared += 1;
                *d.per_kind.entry(kind_label(a).to_string()).or_insert(0) += 1;
                if let Some(why) = cmp.diff(a, b) {
                    d.differing += 1;
                    d.note(why);
                }
            }
            None => {
                d.missing_from_env += 1;
                d.note(format!("{n}: loaded, not in the environment"));
            }
        }
    }
    for (n, _) in env.constant_infos() {
        if !loaded.contains_key(n) {
            d.extra_in_env += 1;
            d.note(format!("{n}: in the environment, not loaded"));
        }
    }
    d
}

/// The outcome of [`verify`].
#[derive(Debug, Clone, Default)]
pub struct VerifyReport {
    /// Module files opened (each against its SHA-256).
    pub module_files: u64,
    /// Declaration records replayed.
    pub decls: u64,
    /// Verified.
    pub verified: u64,
    /// Not verified (unsupported or rejected), with the first few.
    pub failed: u64,
    /// The first failures.
    pub failures: Vec<String>,
    /// The comparison of the replayed environment with the cache.
    pub diff: EnvDiff,
    /// The writer the index records (GK-18).
    pub producer: String,
    /// The kernel overrides per kind the index records (GK-18).
    pub override_counts: Vec<(String, u64)>,
    /// The levels whose tables the index says it holds.
    pub levels: Vec<String>,
    /// The table digests recomputed from the cache.
    pub tables: DigestReport,
}

impl VerifyReport {
    /// `true` when every record verified, the environments are equal and
    /// every table digest of every level the index names matches.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failed == 0 && self.diff.equal() && self.tables.passed(&self.levels)
    }
}

/// Replay the declarations of a cache in the export's order.
///
/// # Errors
/// A malformed module file.
pub fn replay_cache(library: &Library, report: &mut VerifyReport) -> LibraryResult<Environment> {
    let meta = library.meta();
    let mut all: Vec<(u32, ExportDecl)> = Vec::new();
    for slot in 0..library.index().modules.len() {
        let mut file = library.open_module(slot)?;
        report.module_files += 1;
        all.extend(file.export_decls(&meta)?);
    }
    all.sort_by_key(|(seq, _)| *seq);
    let mut replayer = Replayer::new().map_err(LibraryError::Replay)?;
    replayer.set_per_decl_fuel(Some(CORPUS_DECL_FUEL));
    for (_, decl) in all {
        let entry = replayer.replay(&decl);
        report.decls += 1;
        match entry.outcome {
            ReplayOutcome::Checked => report.verified += 1,
            ReplayOutcome::Unsupported { feature } => {
                report.failed += 1;
                if report.failures.len() < 20 {
                    report
                        .failures
                        .push(format!("{}: unsupported ({feature})", entry.name));
                }
            }
            ReplayOutcome::Rejected { reason } => {
                report.failed += 1;
                if report.failures.len() < 20 {
                    report
                        .failures
                        .push(format!("{}: rejected ({reason})", entry.name));
                }
            }
        }
    }
    Ok(replayer.env().clone())
}

/// Verify a cache on the current thread (which needs the checking stack).
///
/// # Errors
/// An unreadable or malformed cache, or a pin mismatch.
pub fn verify_here(dir: &Path, pin: Option<&str>) -> LibraryResult<VerifyReport> {
    let library = Library::open(dir, pin)?;
    let mut report = VerifyReport {
        producer: library.index().producer.clone(),
        override_counts: library.index().override_counts.clone(),
        levels: library.index().levels.clone(),
        ..VerifyReport::default()
    };
    let env = replay_cache(&library, &mut report)?;
    let mut loaded = library.load_level(DumpLevel::Private)?;
    report.diff = compare_env(loaded.constants()?, &env);
    drop(loaded);
    report.tables = verify_table_digests(&library)?;
    Ok(report)
}

/// Verify a cache on a thread of its own with the checking stack.
///
/// # Errors
/// As [`verify_here`], or a thread that could not start or panicked.
pub fn verify(dir: &Path, pin: Option<&str>) -> LibraryResult<VerifyReport> {
    let dir = dir.to_path_buf();
    let pin = pin.map(str::to_string);
    let handle = std::thread::Builder::new()
        .name("oxilean-library-verify".into())
        .stack_size(CHECK_STACK_BYTES)
        .spawn(move || verify_here(&dir, pin.as_deref()))
        .map_err(|e| LibraryError::Invalid(format!("cannot start the verify thread: {e}")))?;
    handle
        .join()
        .map_err(|_| LibraryError::Invalid("the verify thread panicked".into()))?
}
