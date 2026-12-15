//! The loader gate (gatekeeper GK-6 (4)): what [`crate::loader::Library::load`]
//! gives a file header equals what real Lean's header processing gives it,
//! module by module and constant by constant, by value.
//!
//! The reference is `libraryprobe header --text FILE --out PREFIX [--server]`
//! (`tools/lean-library-dump/probe/LP/Header.lean`; `./run.sh probe-headers`
//! runs it on every header of `gates/headers/headers.tsv`): Lean parses the
//! header text with its own parser, imports it with `importModules` at the
//! level `processHeaderCore` gives it, and writes
//!
//! * `PREFIX.modules.tsv`: `env.header.modules` in order with each module's
//!   effective flags (`importAll`, `isExported`, `isMeta`, `hasData`,
//!   `irPhases`, `isModule`);
//! * `PREFIX.hash.tsv`: the structural hash of every constant of
//!   `env.constants` (full, and without binder names, and without binder
//!   names and binder infos);
//! * `PREFIX.excluded.tsv`: the constants the library leaves out by Lean's
//!   own `isUnsafe` and `isPartial`.
//!
//! [`header_gate`] parses the same header text ([`Header::parse`]), loads it,
//! and compares: the module list, order and flags; the name set (Lean's
//! constants minus the excluded ones); the full hash of every served record
//! ([`LoadedEnv::served_part`], the record [`LoadedEnv::find`] materializes);
//! and, per constant, [`LoadedEnv::find`] against the served record
//! materialized as it is, where the only allowed difference is a kernel
//! override of a declaration slot (counted, gate G11).
//!
//! `isProp` of an inductive type is not one of Lean's fields (no record and no
//! probe hash carries it), so that comparison is on Lean's fields: the
//! materialized record takes the found constant's bit. The bit itself is held
//! here to the kernel's rule on the type as it is written
//! ([`is_prop_by_rule`]), which is independent of the stored bit; the stored
//! bit is held to the replayed environment's by gate G-1 of the build.
//!
//! [`header_gate_on`] is the same gate on an environment loaded over the
//! libraries of a session (`Std` over `Init`:
//! [`crate::layered::session_header_gate`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxilean_kernel::level::normalizes_to_zero;
use oxilean_kernel::{ConstantInfo, Expr, InductiveVal};

use crate::cache::module::CComp;
use crate::closure::{ClosurePlant, EffectiveModule, Header};
use crate::compare::KernelComparer;
use crate::error::{LibraryError, LibraryResult};
use crate::gates::loader_hashes;
use crate::hash::{read_probe_hashes, HashPlant, HashReport};
use crate::loader::{module_text, Library, LoadedEnv};

/// The planted faults of the loader gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeaderPlant {
    /// A fault in the import closure.
    pub closure: ClosurePlant,
    /// A fault in the hashes of the served records.
    pub hash: HashPlant,
}

/// One row of `PREFIX.modules.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeModule {
    /// The module.
    pub module: Vec<CComp>,
    /// `importAll`.
    pub import_all: bool,
    /// `isExported`.
    pub is_exported: bool,
    /// `isMeta`.
    pub is_meta: bool,
    /// `hasData`.
    pub has_data: bool,
    /// `irPhases` (`runtime`, `comptime`, `all`).
    pub ir_phases: String,
    /// `isModule` of the main data (`None` for a module loaded for its IR).
    pub is_module: Option<bool>,
}

fn module_of_key(key: &str) -> LibraryResult<Vec<CComp>> {
    let v: Vec<serde_json::Value> = serde_json::from_str(key)
        .map_err(|e| LibraryError::Invalid(format!("module key {key}: {e}")))?;
    v.into_iter()
        .map(|c| match c {
            serde_json::Value::String(s) => Ok(CComp::Str(s)),
            serde_json::Value::Number(n) => n
                .as_u64()
                .map(CComp::Num)
                .ok_or_else(|| LibraryError::Invalid(format!("module key {key}"))),
            _ => Err(LibraryError::Invalid(format!("module key {key}"))),
        })
        .collect()
}

/// Parse `PREFIX.modules.tsv`.
///
/// # Errors
/// A malformed line.
pub fn parse_probe_modules(text: &str) -> LibraryResult<Vec<ProbeModule>> {
    let mut out = Vec::new();
    for (ln, line) in text.lines().enumerate().skip(1) {
        if line.is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        let bad = || LibraryError::Invalid(format!("modules line {}: {line}", ln + 1));
        if p.len() != 8 {
            return Err(bad());
        }
        let flag = |s: &str| match s {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(bad()),
        };
        out.push(ProbeModule {
            module: module_of_key(p[1])?,
            import_all: flag(p[2])?,
            is_exported: flag(p[3])?,
            is_meta: flag(p[4])?,
            has_data: flag(p[5])?,
            ir_phases: p[6].to_string(),
            is_module: if p[7].is_empty() {
                None
            } else {
                Some(flag(p[7])?)
            },
        });
    }
    Ok(out)
}

/// Parse `PREFIX.excluded.tsv`: the name hashes.
///
/// # Errors
/// A malformed line.
pub fn parse_probe_excluded(text: &str) -> LibraryResult<HashSet<u64>> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let h = l.split('\t').next().unwrap_or_default();
            u64::from_str_radix(h, 16)
                .map_err(|_| LibraryError::Invalid(format!("excluded line: {l}")))
        })
        .collect()
}

/// The outcome of [`header_gate`].
#[derive(Debug, Clone, Default)]
pub struct HeaderGateReport {
    /// The header as the gate parsed it.
    pub header: String,
    /// Modules Lean loaded, and the loader.
    pub lean_modules: u64,
    /// Modules the loader loaded.
    pub loader_modules: u64,
    /// Module rows that differ (module, position or a flag).
    pub module_differences: u64,
    /// Lean's constants, its excluded ones, and the loader's.
    pub lean_constants: u64,
    /// Of Lean's constants, excluded by the library.
    pub lean_excluded: u64,
    /// Constants in the loader's view.
    pub loader_constants: u64,
    /// The full hash of every served record against Lean's.
    pub hashes: HashReport,
    /// Lean's included constants the loader lacks (`hashes.not_computed`
    /// minus the excluded ones).
    pub missing: u64,
    /// Constants [`LoadedEnv::find`] compared with their served record.
    pub find_compared: u64,
    /// Of those, differing where no kernel override explains it.
    pub find_differing: u64,
    /// Of those, differing by a kernel override (G11).
    pub find_overridden: u64,
    /// Names resolved among several modules' copies.
    pub resolved_among_copies: u64,
    /// Inductive types whose served `isProp` was held to the kernel's rule
    /// on the type ([`is_prop_by_rule`]).
    pub is_prop_compared: u64,
    /// Of those, differing.
    pub is_prop_differing: u64,
    /// Inductive types whose type is not written as binders ending in a sort
    /// (the rule cannot be read off the type; not compared).
    pub is_prop_unreadable: u64,
    /// Up to 20 differences.
    pub examples: Vec<String>,
}

/// `isProp` of an inductive type by the kernel's rule, read off the type as
/// it is written: the sort after the type's `numParams + numIndices` binders
/// normalizes to zero (Lean `inductive.cpp`, `check_inductive_types`,
/// `:262-283`: `m_result_level` is the level of that sort, and
/// `m_is_not_zero = is_not_zero(m_result_level)`; OxiLean's kernel stores
/// `normalizes_to_zero(result_level)`, `inductive/lean/add_inductive.rs`).
/// `None` when the type has fewer binders or does not end in a sort as
/// written (Lean reduces to weak head normal form there; this reading does
/// not).
#[must_use]
pub fn is_prop_by_rule(v: &InductiveVal) -> Option<bool> {
    let mut ty = &v.common.ty;
    for _ in 0..(u64::from(v.num_params) + u64::from(v.num_indices)) {
        match ty {
            Expr::Pi(_, _, _, body) => ty = body,
            _ => return None,
        }
    }
    match ty {
        Expr::Sort(level) => Some(normalizes_to_zero(level)),
        _ => None,
    }
}

/// Hold the served `isProp` of `found`, when it is an inductive type, to
/// [`is_prop_by_rule`]: `(compared, differing, unreadable)` increments.
#[must_use]
pub fn hold_is_prop(found: &ConstantInfo) -> (u64, u64, u64) {
    match found {
        ConstantInfo::Inductive(v) => match is_prop_by_rule(v) {
            Some(p) if p == v.is_prop => (1, 0, 0),
            Some(_) => (1, 1, 0),
            None => (0, 0, 1),
        },
        _ => (0, 0, 0),
    }
}

impl HeaderGateReport {
    fn note(&mut self, s: String) {
        if self.examples.len() < 20 {
            self.examples.push(s);
        }
    }

    /// Whether the loader gives what Lean gives.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.module_differences == 0
            && self.lean_modules == self.loader_modules
            && self.hashes.differing == 0
            && self.hashes.not_in_probe == 0
            && self.missing == 0
            && self.find_differing == 0
            && self.is_prop_differing == 0
            && self.hashes.compared == self.loader_constants
            && self.loader_constants + self.lean_excluded == self.lean_constants
    }

    /// One line.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "{}: modules lean {} loader {} differing {}; constants lean {} (excluded {}) loader {}; \
             hash compared {} differing {} not in probe {} missing {}; find {} differing {} \
             overridden {}; resolved among copies {}; isProp by rule {} differing {} unreadable \
             {}; {}",
            short_header(&self.header),
            self.lean_modules,
            self.loader_modules,
            self.module_differences,
            self.lean_constants,
            self.lean_excluded,
            self.loader_constants,
            self.hashes.compared,
            self.hashes.differing,
            self.hashes.not_in_probe,
            self.missing,
            self.find_compared,
            self.find_differing,
            self.find_overridden,
            self.resolved_among_copies,
            self.is_prop_compared,
            self.is_prop_differing,
            self.is_prop_unreadable,
            if self.passed() { "PASS" } else { "FAIL" }
        )
    }
}

/// A header text on one line, a long import list elided.
fn short_header(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() <= 6 {
        lines.join(" / ")
    } else {
        format!("{} / … ({} lines)", lines[..4].join(" / "), lines.len())
    }
}

/// Compare a closure (`got`, its slots named by `module_of`) with Lean's
/// module rows (`want`): the module, its position and every flag; the
/// counts and up to 20 differences go into `report`.
pub fn compare_module_rows(
    module_of: &dyn Fn(usize) -> Vec<CComp>,
    got: &[EffectiveModule],
    want: &[ProbeModule],
    report: &mut HeaderGateReport,
) {
    report.lean_modules = want.len() as u64;
    report.loader_modules = got.len() as u64;
    for k in 0..got.len().max(want.len()) {
        let g = got.get(k);
        let w = want.get(k);
        let same = match (g, w) {
            (Some(g), Some(w)) => {
                let module = module_of(g.slot);
                module == w.module
                    && g.import_all == w.import_all
                    && g.is_exported == w.is_exported
                    && g.is_meta == w.is_meta
                    && g.has_data == w.has_data
                    && g.ir_phases.label() == w.ir_phases
                    && w.is_module.is_none_or(|m| m == g.is_module)
            }
            _ => false,
        };
        if !same {
            report.module_differences += 1;
            let gm = g.map(|g| format!("{} {g:?}", module_text(&module_of(g.slot))));
            let wm = w.map(|w| format!("{} {w:?}", module_text(&w.module)));
            report.note(format!("module {k}: loader {gm:?}, lean {wm:?}"));
        }
    }
}

/// `PREFIX.ext`.
#[must_use]
pub fn probe_file(prefix: &Path, ext: &str) -> PathBuf {
    let mut name = prefix.as_os_str().to_owned();
    name.push(format!(".{ext}"));
    PathBuf::from(name)
}

fn read_text(path: &Path) -> LibraryResult<String> {
    std::fs::read_to_string(path)
        .map_err(|e| LibraryError::Invalid(format!("{}: {e}", path.display())))
}

/// The loader gate on one header: `text` the header text, `in_server` the
/// probe's `--server`, `probe` its output prefix.
///
/// # Errors
/// An unreadable probe file, a malformed header, or a malformed cache. An
/// import set the loader refuses ([`LibraryError::Import`]) is an error too:
/// every header of the gate is one Lean imports.
pub fn header_gate(
    library: &Library,
    text: &str,
    in_server: bool,
    probe: &Path,
    plant: HeaderPlant,
) -> LibraryResult<HeaderGateReport> {
    let header = Header::parse(text, in_server)?;
    let env = library.load_with(&header, plant.closure)?;
    let module_of = |slot: usize| {
        library
            .index()
            .modules
            .get(slot)
            .map(|m| m.module.clone())
            .unwrap_or_default()
    };
    header_gate_on(env, &module_of, &header, probe, plant.hash)
}

/// The loader gate on a loaded environment: `env` what the loader gave
/// `header` (over one library, or over the libraries of a session),
/// `module_of` the module at a slot of its closure, `probe` the output
/// prefix of Lean's probe of the same header.
///
/// # Errors
/// An unreadable probe file or a malformed cache.
pub fn header_gate_on(
    mut env: LoadedEnv,
    module_of: &dyn Fn(usize) -> Vec<CComp>,
    header: &Header,
    probe: &Path,
    hash_plant: HashPlant,
) -> LibraryResult<HeaderGateReport> {
    let modules = parse_probe_modules(&read_text(&probe_file(probe, "modules.tsv"))?)?;
    let excluded = parse_probe_excluded(&read_text(&probe_file(probe, "excluded.tsv"))?)?;
    let mut hashes = read_probe_hashes(&probe_file(probe, "hash.tsv"))?;
    let mut report = HeaderGateReport {
        header: header.text(),
        lean_constants: hashes.len() as u64,
        lean_excluded: excluded.len() as u64,
        ..HeaderGateReport::default()
    };
    compare_module_rows(module_of, env.effective_modules(), &modules, &mut report);
    report.loader_constants = env.len() as u64;
    hashes.retain(|h, _| !excluded.contains(h));
    report.hashes = loader_hashes(&mut env, &hashes, hash_plant)?;
    report.missing = report.hashes.not_computed;
    check_find(&mut env, &mut report)?;
    report.resolved_among_copies = env.stats().resolved_among_copies;
    let examples = report.hashes.examples.clone();
    for e in examples {
        report.note(format!("hash: {e}"));
    }
    Ok(report)
}

/// [`LoadedEnv::find`] against the served record materialized as it is.
fn check_find(env: &mut LoadedEnv, report: &mut HeaderGateReport) -> LibraryResult<()> {
    let mut names: Vec<_> = env.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let mut cmp = KernelComparer::new();
    let mut served: HashMap<_, _> = HashMap::new();
    for n in &names {
        let (m, overridden) = env
            .materialize_served(n)?
            .ok_or_else(|| LibraryError::Invalid(format!("{n}: listed but not served")))?;
        served.insert(n.clone(), (m, overridden));
    }
    env.decode_all()?;
    for n in &names {
        let Some((m, overridden)) = served.get(n) else {
            continue;
        };
        let Some(found) = env.decoded().get(n) else {
            report.find_differing += 1;
            report.note(format!("{n}: listed, not found"));
            continue;
        };
        report.find_compared += 1;
        // On Lean's fields: `is_prop` is the kernel's, stored by the cache (format 6); the
        // served bit is held to the kernel's rule on the type instead.
        let (compared, differing, unreadable) = hold_is_prop(found);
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
            }
        }
    }
    Ok(())
}
