//! The gate of the layered environment on one header (wave E1, decision
//! K2.f, gate G-K2-RESOLVE): what [`LibrarySession::header_base`] gives a
//! file header equals what real Lean's header processing gives it, module by
//! module and constant by constant, and what [`super::FileEnv`]'s lookup returns is
//! that constant.
//!
//! The reference is the header probe of the loader gate
//! ([`crate::header_gate`]: `libraryprobe header`, Lean's own `importModules`
//! on the header text): `PREFIX.modules.tsv`, `PREFIX.hash.tsv`,
//! `PREFIX.excluded.tsv`. [`base_gate`] compares
//!
//! * the base's module list, order, flags and part kinds with Lean's
//!   `env.header.modules`;
//! * the name set (Lean's constants minus the ones the library leaves out);
//! * the full structural hash of the record the base serves for every name
//!   with Lean's hash of that constant in the header's environment — for a
//!   name several loaded modules declare this is the test of the resolution
//!   table (Lean's kept copy differs between headers);
//! * the constant `FileEnv`'s lookup returns with that served record
//!   materialized as it is, where the only allowed difference is a kernel
//!   override of a declaration record (an inductive type, a recursor, a
//!   quotient primitive: counted);
//! * the `isProp` bit of every inductive type the lookup returns with the
//!   kernel's rule on the type as it is written
//!   ([`crate::header_gate::is_prop_by_rule`]): the bit is not one of Lean's
//!   fields, so the comparison above leaves it out.
//!
//! The planted faults are those of the session
//! ([`LibrarySession::planted`], [`super::EnvPlant`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use oxilean_kernel::{ConstantInfo, KernelEnv, Name};

use crate::closure::Header;
use crate::compare::KernelComparer;
use crate::error::{LibraryError, LibraryResult};
use crate::hash::{read_probe_hashes, HashPlant, HashReport, StoreHasher};
use crate::header_gate::{parse_probe_excluded, parse_probe_modules, probe_file, ProbeModule};
use crate::loader::module_text;

use super::{HeaderBase, LibrarySession};

/// The outcome of [`base_gate`].
#[derive(Debug, Clone, Default)]
pub struct BaseGateReport {
    /// The header as the gate parsed it.
    pub header: String,
    /// Modules Lean loaded.
    pub lean_modules: u64,
    /// Modules of the base.
    pub base_modules: u64,
    /// Module rows that differ (module, position, a flag, or the part kind).
    pub module_differences: u64,
    /// Lean's constants.
    pub lean_constants: u64,
    /// Of Lean's constants, left out by the library.
    pub lean_excluded: u64,
    /// Constants of the base.
    pub base_constants: u64,
    /// The full hash of every served record against Lean's.
    pub hashes: HashReport,
    /// Lean's included constants the base lacks.
    pub missing: u64,
    /// Constants whose lookup was compared with their served record.
    pub find_compared: u64,
    /// Of those, differing where no kernel override explains it, or not
    /// found.
    pub find_differing: u64,
    /// Of those, differing by a kernel override.
    pub find_overridden: u64,
    /// Names several loaded modules declare (the base's resolution table).
    pub resolved: u64,
    /// Of those, the names whose kept copy is not the first module's.
    pub resolved_kept_later: u64,
    /// Of those, the names whose served record or lookup differs from
    /// Lean's constant.
    pub resolved_differing: u64,
    /// Inductive types whose `isProp` was held to the kernel's rule on the
    /// type.
    pub is_prop_compared: u64,
    /// Of those, differing.
    pub is_prop_differing: u64,
    /// Inductive types whose type is not written as binders ending in a
    /// sort (not compared).
    pub is_prop_unreadable: u64,
    /// The base's storage failure after the lookups, if any.
    pub storage_failure: Option<String>,
    /// Up to 20 differences.
    pub examples: Vec<String>,
}

impl BaseGateReport {
    fn note(&mut self, s: String) {
        if self.examples.len() < 20 {
            self.examples.push(s);
        }
    }

    /// Whether the base gives what Lean gives.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.module_differences == 0
            && self.lean_modules == self.base_modules
            && self.hashes.differing == 0
            && self.hashes.not_in_probe == 0
            && self.missing == 0
            && self.find_differing == 0
            && self.is_prop_differing == 0
            && self.resolved_differing == 0
            && self.storage_failure.is_none()
            && self.hashes.compared == self.base_constants
            && self.find_compared == self.base_constants
            && self.base_constants + self.lean_excluded == self.lean_constants
    }

    /// One line.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "modules lean {} base {} differing {}; constants lean {} (excluded {}) base {}; \
             hash compared {} differing {} not in probe {} missing {}; find {} differing {} \
             overridden {}; resolution table {} (kept copy not the first module's: {}) \
             differing {}; isProp by rule {} differing {} unreadable {}; storage failure {}; {}",
            self.lean_modules,
            self.base_modules,
            self.module_differences,
            self.lean_constants,
            self.lean_excluded,
            self.base_constants,
            self.hashes.compared,
            self.hashes.differing,
            self.hashes.not_in_probe,
            self.missing,
            self.find_compared,
            self.find_differing,
            self.find_overridden,
            self.resolved,
            self.resolved_kept_later,
            self.resolved_differing,
            self.is_prop_compared,
            self.is_prop_differing,
            self.is_prop_unreadable,
            self.storage_failure.as_deref().unwrap_or("none"),
            if self.passed() { "PASS" } else { "FAIL" }
        )
    }
}

fn read_text(path: &Path) -> LibraryResult<String> {
    std::fs::read_to_string(path)
        .map_err(|e| LibraryError::Invalid(format!("{}: {e}", path.display())))
}

fn compare_modules(base: &HeaderBase, want: &[ProbeModule], report: &mut BaseGateReport) {
    let got = base.modules();
    report.lean_modules = want.len() as u64;
    report.base_modules = got.len() as u64;
    for k in 0..got.len().max(want.len()) {
        let same = match (got.get(k), want.get(k)) {
            (Some((part, f)), Some(w)) => {
                part.module() == w.module.as_slice()
                    && f.import_all == w.import_all
                    && f.is_exported == w.is_exported
                    && f.is_meta == w.is_meta
                    && f.has_data == w.has_data
                    && f.ir_phases.label() == w.ir_phases
                    && w.is_module.is_none_or(|m| m == f.is_module)
                    && part.kind() == f.data_part()
            }
            _ => false,
        };
        if !same {
            report.module_differences += 1;
            let g = got
                .get(k)
                .map(|(p, f)| format!("{} {:?} {f:?}", p.text(), p.kind()));
            let w = want
                .get(k)
                .map(|w| format!("{} {w:?}", module_text(&w.module)));
            report.note(format!("module {k}: base {g:?}, lean {w:?}"));
        }
    }
}

/// The gate on one header: `text` the header text, `in_server` the probe's
/// `--server`, `probe` its output prefix. See the module documentation.
///
/// The session should keep its module files
/// ([`LibrarySession::keeping_files`]) or the gate reads every file twice.
///
/// # Errors
/// An unreadable probe file, a malformed header, a cache that does not
/// validate, or an import set the session refuses
/// ([`LibraryError::Import`]): every header of the gate is one Lean imports.
pub fn base_gate(
    session: &LibrarySession,
    text: &str,
    in_server: bool,
    probe: &Path,
) -> LibraryResult<BaseGateReport> {
    let modules = parse_probe_modules(&read_text(&probe_file(probe, "modules.tsv"))?)?;
    let excluded = parse_probe_excluded(&read_text(&probe_file(probe, "excluded.tsv"))?)?;
    let mut hashes = read_probe_hashes(&probe_file(probe, "hash.tsv"))?;
    let header = Header::parse(text, in_server)?;
    let mut report = BaseGateReport {
        header: header.text(),
        lean_constants: hashes.len() as u64,
        lean_excluded: excluded.len() as u64,
        ..BaseGateReport::default()
    };
    let env = session.file_env(&header)?;
    let base = env.base();
    compare_modules(base, &modules, &mut report);
    report.base_constants = base.len() as u64;
    report.resolved = base.resolved_len() as u64;
    hashes.retain(|h, _| !excluded.contains(h));

    let mut names: Vec<Name> = base.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let resolved: HashSet<&Name> = base.resolved().map(|(n, _)| n).collect();
    let mut bad_resolved: HashSet<Name> = HashSet::new();
    for (n, row) in base.resolved() {
        if base.first_row(n) != Some(row) {
            report.resolved_kept_later += 1;
        }
    }

    // the served records against Lean's hashes, and materialized as they are
    let mut seen: HashSet<u64> = HashSet::new();
    let mut served: HashMap<&Name, (ConstantInfo, bool)> = HashMap::with_capacity(names.len());
    for n in &names {
        let (store, part) = base
            .served_part(n)?
            .ok_or_else(|| LibraryError::Invalid(format!("{n}: listed but not served")))?;
        let h = StoreHasher::new(&store, HashPlant::None)?.constant(&part)?;
        seen.insert(h.name);
        let before = (report.hashes.differing, report.hashes.not_in_probe);
        report.hashes.check(&hashes, &h);
        if before != (report.hashes.differing, report.hashes.not_in_probe) && resolved.contains(n) {
            bad_resolved.insert(n.clone());
        }
        let m = base
            .materialize_served(n)?
            .ok_or_else(|| LibraryError::Invalid(format!("{n}: listed but not served")))?;
        served.insert(n, m);
    }
    report.hashes.not_computed = hashes.keys().filter(|h| !seen.contains(h)).count() as u64;
    report.missing = report.hashes.not_computed;

    // the lookups against the served records
    let mut cmp = KernelComparer::new();
    for n in &names {
        let Some((m, overridden)) = served.get(n) else {
            continue;
        };
        report.find_compared += 1;
        let Some(found) = KernelEnv::find(&env, n) else {
            report.find_differing += 1;
            report.note(format!("find {n}: listed, not found"));
            if resolved.contains(n) {
                bad_resolved.insert(n.clone());
            }
            continue;
        };
        // On Lean's fields, as the header gate compares (`header_gate.rs`): `is_prop` is the
        // kernel's, stored by the cache as a bit (format 6); no record carries it, so the
        // materialized record takes the found constant's before the comparison. That leaves
        // the bit itself uncompared here (and the lazy loader serves the same parts, so its
        // equality says nothing of the bit): it is held to the kernel's rule on the type
        // below, to the replayed environment's bit by gate G-1 of every cache build, and to
        // Lean's rule over the records by G11-ISPROP.
        let (compared, differing, unreadable) = crate::header_gate::hold_is_prop(found);
        report.is_prop_compared += compared;
        report.is_prop_differing += differing;
        report.is_prop_unreadable += unreadable;
        if differing > 0 {
            report.note(format!(
                "isProp {n}: served bit differs from the rule on the type"
            ));
        }
        let m = crate::build::on_leans_fields(Some(found), m.clone());
        if let Some(why) = cmp.diff(found, &m) {
            if *overridden {
                report.find_overridden += 1;
            } else {
                report.find_differing += 1;
                report.note(format!("find {n}: {why}"));
                if resolved.contains(n) {
                    bad_resolved.insert(n.clone());
                }
            }
        }
    }
    report.resolved_differing = bad_resolved.len() as u64;
    report.storage_failure = env.storage_failure();
    let examples = report.hashes.examples.clone();
    for e in examples {
        report.note(format!("hash: {e}"));
    }
    let mut bad: Vec<String> = bad_resolved.iter().map(ToString::to_string).collect();
    bad.sort();
    for n in bad {
        report.note(format!("resolution: {n}"));
    }
    Ok(report)
}
