//! The comparisons of gates G-1, G-2 and HASH, as library functions (the
//! ignored gate tests and the `library` example call them).
//!
//! * [`g1_round_trip`]: the environment a cache loads for the dump's private
//!   header equals the replayed one, constant by constant — once through the
//!   per-constant lookup path ([`crate::loader::LoadedEnv::find`]) and once
//!   through [`crate::loader::LoadedEnv::to_environment`].
//! * [`g2_exported`]: (a) every module's exported part, derived from its own
//!   rows ([`crate::exported::derive_row`] of its record or its own copy),
//!   equals what the dump says of that module: its exported `constant` rows,
//!   the dumped exported declaration of a constant with one row, the exported
//!   `constant_copy` row of a module's copy; (b) what the loader serves for
//!   the dump's exported header ([`crate::loader::Library::dump_header`])
//!   equals the dump's exported declarations, constant by constant by
//!   `Expr.equal` (binder names and binder infos compared: the dump shares
//!   its exports exactly, gatekeeper GK-1), name set and values.
//! * [`hash_gate`]: the full structural hash of every record of the cache,
//!   and of every constant the loader serves for the dump's exported header,
//!   equals real Lean's (gatekeeper GK-2).

use std::collections::{BTreeMap, HashMap, HashSet};

use oxilean_export::RecordStore;
use oxilean_kernel::{ConstantInfo, Environment, Name};

use crate::cache::format::decl_rec;
use crate::compare::{split_decl, DeclPart, EqvComparer};
use crate::dump::DumpLevel;
use crate::error::{LibraryError, LibraryResult};
use crate::exported::{
    derive_row, exported_form, part_shape, same_kind, ExportedForm, PrivateShape,
};
use crate::hash::{HashPlant, HashReport, ProbeHash, StoreHasher};
use crate::loader::{kernel_names, module_text, part_decl_rec, Library, LoadedEnv};
use crate::tables::types::ValueVisibility;
use crate::verify::{compare_env, EnvDiff};

/// The outcome of [`g1_round_trip`].
#[derive(Debug, Clone, Default)]
pub struct G1Report {
    /// Lookup path: every constant found one at a time.
    pub lookup: EnvDiff,
    /// `to_environment` path.
    pub to_environment: EnvDiff,
    /// Declarations decoded by the lookup path.
    pub decls_decoded: u64,
}

impl G1Report {
    /// Both paths equal the replayed environment.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.lookup.equal() && self.to_environment.equal()
    }
}

/// Gate G-1 against a replayed environment.
///
/// # Errors
/// A malformed cache.
pub fn g1_round_trip(library: &Library, replayed: &Environment) -> LibraryResult<G1Report> {
    let mut loaded = library.load_level(DumpLevel::Private)?;
    let mut names: Vec<Name> = loaded.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    for n in &names {
        if loaded.find(n)?.is_none() {
            return Err(LibraryError::Invalid(format!("{n}: listed but not found")));
        }
    }
    let mut report = G1Report {
        decls_decoded: loaded.stats().decls_decoded,
        ..G1Report::default()
    };
    report.lookup = compare_env(loaded.decoded(), replayed);
    let env = loaded.to_environment()?;
    let installed: HashMap<Name, ConstantInfo> = env
        .constant_infos()
        .map(|(n, c)| (n.clone(), c.clone()))
        .collect();
    report.to_environment = compare_env(&installed, replayed);
    Ok(report)
}

/// A fault planted into gate G-2 (for the planted-fault test).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum G2Plant {
    /// No fault.
    None,
    /// The first theorem with a hidden value is recorded as exposed.
    ExposeHiddenValue,
    /// The first module's own copy (a theorem realized in several modules)
    /// whose value is hidden is recorded as exposed: the copy comparison
    /// must fail.
    ExposeHiddenCopy,
}

/// The outcome of [`g2_exported`].
#[derive(Debug, Clone, Default)]
pub struct G2Report {
    /// Modules compared.
    pub modules: u64,
    /// Derived constants compared with a dumped one.
    pub compared: u64,
    /// Compared constants that differ.
    pub differing: u64,
    /// Derived, not dumped.
    pub derived_not_dumped: u64,
    /// Dumped, not derived.
    pub dumped_not_derived: u64,
    /// Derived kind differs from `exportedKind`.
    pub kind_mismatches: u64,
    /// The loader's exported name set: size, and its differences with the
    /// dump's.
    pub loader_names: u64,
    /// Names in the loader's view, not dumped, plus dumped, not in it.
    pub loader_name_differences: u64,
    /// Constants the loader serves compared with the dumped declaration.
    pub loader_compared: u64,
    /// Of those, differing.
    pub loader_differing: u64,
    /// Names the loader resolved among several modules' copies.
    pub loader_resolved_among_copies: u64,
    /// The loader's dangling uses ([`dangling_uses`]), to compare with the
    /// dump's `dangling` table.
    pub loader_dangling: u64,
    /// Modules' own copies derived and compared with their exported
    /// `constant_copy` rows.
    pub copies_compared: u64,
    /// Of those, differing (kind, type or value).
    pub copies_differing: u64,
    /// Modules whose exported part, derived row by row from their own
    /// visibility rows, has exactly the constants of the module's dumped
    /// exported `constant` table (rows without an exclusion).
    pub modules_equal: u64,
    /// Modules where the two sets differ.
    pub modules_differing: u64,
    /// Rows of the per-module comparison (dumped exported constant rows
    /// without an exclusion, summed over modules).
    pub module_rows: u64,
    /// Derived constants per record-holding module (text).
    pub per_module: BTreeMap<String, u64>,
    /// Derived constants per derived kind.
    pub per_kind: BTreeMap<String, u64>,
    /// Constants made axioms by a hidden value.
    pub made_axioms: u64,
    /// The first differences.
    pub examples: Vec<String>,
    /// The planted fault applied (constant name), if any.
    pub planted_at: Option<String>,
}

impl G2Report {
    /// Every derived constant equals its dumped one and the sets agree.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.differing == 0
            && self.derived_not_dumped == 0
            && self.dumped_not_derived == 0
            && self.kind_mismatches == 0
            && self.loader_name_differences == 0
            && self.loader_differing == 0
            && self.loader_compared > 0
            && self.copies_differing == 0
            && self.modules_differing == 0
    }

    fn note(&mut self, s: String) {
        if self.examples.len() < 30 {
            self.examples.push(s);
        }
    }
}

/// The dumped exported declarations, by name: (record, part index).
fn exported_index(store: &RecordStore) -> HashMap<Name, (usize, usize)> {
    let mut out = HashMap::new();
    for (k, d) in store.decls.iter().enumerate() {
        for (j, p) in split_decl(d).iter().enumerate() {
            if let Some(n) = store.kernel_name(p.common().name) {
                out.insert(n.clone(), (k, j));
            }
        }
    }
    out
}

/// The outcome of [`hash_gate`].
#[derive(Debug, Clone, Default)]
pub struct HashGateReport {
    /// Every record of the cache (the private level) against the probe's
    /// private-level hash file.
    pub private: HashReport,
    /// Every derived exported constant against the probe's exported-level
    /// file, when given.
    pub exported: Option<HashReport>,
    /// The planted fault applied (constant name), if any.
    pub planted_at: Option<String>,
}

impl HashGateReport {
    /// Every compared constant has equal full hashes, and every probe
    /// constant not computed is one of `excluded` (counted by the caller:
    /// pass the expected numbers).
    #[must_use]
    pub fn passed(&self, excluded_private: u64, excluded_exported: u64) -> bool {
        let ok = |r: &HashReport, ex: u64| {
            r.compared > 0 && r.differing == 0 && r.not_in_probe == 0 && r.not_computed == ex
        };
        ok(&self.private, excluded_private)
            && self
                .exported
                .as_ref()
                .is_none_or(|e| ok(e, excluded_exported))
    }
}

/// The structural hash gate (gatekeeper GK-2, Rust part): the full hash of
/// every constant of every module of the cache, computed from the cache's
/// records ([`crate::hash`]), equals the hash real Lean computed
/// (`libraryprobe hash`) — at the private level for the records, at the
/// exported level for what the loader serves for the dump's exported header
/// ([`loader_hashes`]).
///
/// # Errors
/// A malformed cache.
pub fn hash_gate(
    library: &Library,
    private_probe: &HashMap<u64, ProbeHash>,
    exported_probe: Option<&HashMap<u64, ProbeHash>>,
    plant: HashPlant,
) -> LibraryResult<HashGateReport> {
    let meta = library.meta();
    let mut report = HashGateReport::default();
    let mut seen_private: HashSet<u64> = HashSet::new();
    for slot in 0..library.index().modules.len() {
        let mut file = library.open_module(slot)?;
        let names = kernel_names(&file.head.names)?;
        let store = file.full_store(&meta)?;
        let module_plant = if report.planted_at.is_none() {
            plant
        } else {
            HashPlant::None
        };
        let hasher = StoreHasher::new(&store, module_plant)?;
        let planted_expr = hasher.planted_at;
        for k in 0..file.head.decls.len() {
            let rec = decl_rec(&file.decl_record(k as u32)?);
            for part in split_decl(&rec) {
                let h = hasher.constant(&part)?;
                let before = report.private.differing;
                report.private.check(private_probe, &h);
                seen_private.insert(h.name);
                if planted_expr.is_some()
                    && report.planted_at.is_none()
                    && report.private.differing > before
                {
                    let local = part.common().name;
                    report.planted_at = names.get(local as usize).map(ToString::to_string);
                }
            }
        }
    }
    report.private.not_computed = private_probe
        .keys()
        .filter(|h| !seen_private.contains(h))
        .count() as u64;
    if let Some(probe) = exported_probe {
        let mut view = library.load_level(DumpLevel::Exported)?;
        report.exported = Some(loader_hashes(&mut view, probe, plant)?);
    }
    Ok(report)
}

/// The full hash of every constant a loaded environment serves
/// ([`LoadedEnv::served_part`], the record [`LoadedEnv::find`] materializes)
/// against a probe hash file; `not_computed` counts the probe's constants
/// the view lacks (the caller subtracts the excluded ones).
///
/// # Errors
/// A malformed cache.
pub fn loader_hashes(
    view: &mut LoadedEnv,
    probe: &HashMap<u64, ProbeHash>,
    plant: HashPlant,
) -> LibraryResult<HashReport> {
    let mut report = HashReport::default();
    let mut names: Vec<Name> = view.names().cloned().collect();
    names.sort_by_key(ToString::to_string);
    let mut seen: HashSet<u64> = HashSet::new();
    let mut planted = plant == HashPlant::None;
    for n in &names {
        let (store, part) = view
            .served_part(n)?
            .ok_or_else(|| LibraryError::Invalid(format!("{n}: listed but not served")))?;
        let p = if planted { HashPlant::None } else { plant };
        let hasher = StoreHasher::new(&store, p)?;
        if hasher.planted_at.is_some() {
            planted = true;
        }
        let h = hasher.constant(&part)?;
        seen.insert(h.name);
        report.check(probe, &h);
    }
    report.not_computed = probe.keys().filter(|h| !seen.contains(h)).count() as u64;
    Ok(report)
}

/// Gate G-2: `exported_store` is the dump's exported pool space.
///
/// # Errors
/// A malformed cache.
pub fn g2_exported(
    library: &Library,
    exported_store: &RecordStore,
    plant: G2Plant,
) -> LibraryResult<G2Report> {
    let meta = library.meta();
    let index = exported_index(exported_store);
    let parts: Vec<Vec<DeclPart>> = exported_store.decls.iter().map(split_decl).collect();
    let mut report = G2Report::default();
    let mut derived_names: HashSet<Name> = HashSet::new();
    let mut planted = plant == G2Plant::None;
    for slot in 0..library.index().modules.len() {
        let mut file = library.open_module(slot)?;
        let names = kernel_names(&file.head.names)?;
        let module = module_text(&file.head.module);
        let etables = file.tables(DumpLevel::Exported)?;
        // Per module: the module's own exported part.
        let dumped_rows: HashSet<Name> = etables
            .constant
            .iter()
            .filter(|r| r.excluded.is_none())
            .filter_map(|r| names.get(r.name.0 as usize).cloned())
            .collect();
        // by name: a row's position differs between the levels
        let exported_copies: HashMap<u32, &crate::tables::extra::ConstantCopyRec> = etables
            .constant_copy
            .iter()
            .map(|r| (r.name.0, r))
            .collect();
        let mut own: HashSet<Name> = HashSet::new();
        for c in &file.head.consts {
            if c.holder.is_excluded() {
                continue;
            }
            let shape = PrivateShape {
                kind: c.kind,
                unsafe_as_axiom: c.unsafe_as_axiom,
                is_unsafe: false,
            };
            if exported_form(shape, c.vis.as_ref())? != ExportedForm::Absent {
                if let Some(n) = names.get(c.name as usize) {
                    own.insert(n.clone());
                }
            }
        }
        report.module_rows += dumped_rows.len() as u64;
        if own == dumped_rows {
            report.modules_equal += 1;
        } else {
            report.modules_differing += 1;
            let d = own.symmetric_difference(&dumped_rows).count();
            report.note(format!(
                "{module}: own exported part differs from its constant table in {d} names"
            ));
        }
        let store = file.full_store(&meta)?;
        let mut cmp = EqvComparer::new_exact(&store, exported_store);
        let mut self_cmp = EqvComparer::new_exact(&store, &store);
        report.modules += 1;
        let consts = file.head.consts.clone();
        for c in &consts {
            if c.holder.is_excluded() {
                continue;
            }
            let name = names
                .get(c.name as usize)
                .cloned()
                .ok_or_else(|| LibraryError::Invalid(format!("{module}: name {}", c.name)))?;
            let mut vis = c.vis;
            // the module's own part: its copy, or its record (one row)
            let part = if let Some(k) = c.copy {
                let copy = file.copy_record(k)?;
                split_decl(&decl_rec(&copy)).into_iter().next()
            } else if let Some(slot) = c.decl {
                split_decl(&decl_rec(&file.decl_record(slot)?))
                    .into_iter()
                    .find(|p| p.common().name == c.name)
            } else {
                return Err(LibraryError::Invalid(format!(
                    "{module} {name}: a row with neither its record nor a copy"
                )));
            };
            let part = part.ok_or_else(|| {
                LibraryError::Invalid(format!("{module} {name}: not in its record"))
            })?;
            let plant_here = match plant {
                G2Plant::None => false,
                G2Plant::ExposeHiddenValue => true,
                G2Plant::ExposeHiddenCopy => {
                    c.copy.is_some() && exported_copies.contains_key(&c.name)
                }
            };
            if !planted && plant_here {
                if let (DeclPart::Thm(_), Some(v)) = (&part, vis.as_mut()) {
                    if v.visible && v.value == ValueVisibility::Hidden {
                        v.value = ValueVisibility::Exposed;
                        planted = true;
                        report.planted_at = Some(name.to_string());
                    }
                }
            }
            let Some(derived) = derive_row(&part, vis.as_ref())? else {
                continue;
            };
            if matches!(derived, DeclPart::Axiom(..)) && !matches!(part, DeclPart::Axiom(..)) {
                report.made_axioms += 1;
            }
            if let Some(ek) = vis.and_then(|v| v.exported_kind) {
                let dk = match &derived {
                    DeclPart::Axiom(..) => crate::tables::common::ConstKind::Axiom,
                    _ => part_shape(&derived).kind,
                };
                if !same_kind(dk, ek) && c.copy.is_none() {
                    report.kind_mismatches += 1;
                    report.note(format!("{name}: derived kind {dk:?}, exportedKind {ek:?}"));
                }
            }
            derived_names.insert(name.clone());
            *report.per_module.entry(module.clone()).or_insert(0) += 1;
            *report
                .per_kind
                .entry(derived.kind_label().to_string())
                .or_insert(0) += 1;
            // A module's own copy is compared with its exported `constant_copy`
            // row; a name with one row at the exported level (its other rows
            // invisible) has none, and its dumped declaration is this row's.
            let dumped_copy = match c.copy.and(exported_copies.get(&c.name)) {
                Some(r) => crate::build::copy_cdecl(r, file.head.env_idx)
                    .map(|d| split_decl(&decl_rec(&d)).into_iter().next())?,
                None => None,
            };
            if let Some(d) = dumped_copy {
                report.copies_compared += 1;
                if let Some(why) = self_cmp.part_diff(&derived, &d) {
                    report.copies_differing += 1;
                    report.note(format!("{module} {name} (copy): {why}"));
                }
                continue;
            }
            match index.get(&name) {
                Some(&(r, j)) => {
                    report.compared += 1;
                    if let Some(why) = cmp.part_diff(&derived, &parts[r][j]) {
                        report.differing += 1;
                        report.note(format!("{module} {name}: {why}"));
                    }
                }
                None => {
                    report.derived_not_dumped += 1;
                    report.note(format!("{module} {name}: derived, not dumped"));
                }
            }
        }
    }
    for n in index.keys() {
        if !derived_names.contains(n) {
            report.dumped_not_derived += 1;
            report.note(format!("{n}: dumped, not derived"));
        }
    }
    // (b) the loader, for the dump's own exported header, by value
    let mut loaded = library.load_level(DumpLevel::Exported)?;
    report.loader_names = loaded.len() as u64;
    let mut loader: Vec<Name> = loaded.names().cloned().collect();
    loader.sort_by_key(ToString::to_string);
    for n in &loader {
        let Some(&(r, j)) = index.get(n) else {
            report.loader_name_differences += 1;
            report.note(format!("{n}: in the loader's exported view, not dumped"));
            continue;
        };
        let (store, part) = loaded
            .served_part(n)?
            .ok_or_else(|| LibraryError::Invalid(format!("{n}: listed but not served")))?;
        report.loader_compared += 1;
        if let Some(why) =
            EqvComparer::new_exact(&store, exported_store).part_diff(&part, &parts[r][j])
        {
            report.loader_differing += 1;
            report.note(format!("loader {n}: {why}"));
        }
    }
    let loader_set: HashSet<&Name> = loader.iter().collect();
    for n in index.keys() {
        if !loader_set.contains(n) {
            report.loader_name_differences += 1;
            report.note(format!("{n}: dumped, not in the loader's exported view"));
        }
    }
    report.loader_resolved_among_copies = loaded.stats().resolved_among_copies;
    report.loader_dangling = dangling_uses(&mut loaded)?;
    Ok(report)
}

/// The one-constant record of a part, for callers that compare parts.
///
/// # Errors
/// As [`part_decl_rec`].
pub fn part_record(p: &DeclPart) -> LibraryResult<oxilean_export::records::DeclRec> {
    part_decl_rec(p)
}

fn used_constants(root: &oxilean_kernel::Expr, out: &mut HashSet<Name>) {
    use oxilean_kernel::Expr;
    let mut stack: Vec<&Expr> = vec![root];
    let mut seen: HashSet<*const Expr> = HashSet::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(std::ptr::from_ref(e)) {
            continue;
        }
        match e {
            Expr::Const(n, _) => {
                out.insert(n.clone());
            }
            Expr::App(f, a) => {
                stack.push(f);
                stack.push(a);
            }
            Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
                stack.push(t);
                stack.push(b);
            }
            Expr::Let(_, t, v, b) => {
                stack.push(t);
                stack.push(v);
                stack.push(b);
            }
            Expr::Proj(_, _, x) => stack.push(x),
            _ => {}
        }
    }
}

/// The dangling uses of a loaded environment: (constant, part, missing)
/// triples where a part (`type`, `value`, the recursor `rule`s) of a served
/// constant uses a constant the environment does not have (the dump's
/// `dangling` table, `Expr.getUsedConstants` + `env.find?`, for the dump's
/// own exported header).
///
/// # Errors
/// As [`LoadedEnv::decode_all`].
pub fn dangling_uses(env: &mut LoadedEnv) -> LibraryResult<u64> {
    let constants = env.constants()?;
    let mut count = 0u64;
    for ci in constants.values() {
        let mut parts: Vec<Vec<&oxilean_kernel::Expr>> = vec![vec![ci.ty()]];
        match ci {
            ConstantInfo::Definition(v) => parts.push(vec![&v.value]),
            ConstantInfo::Theorem(v) => parts.push(vec![&v.value]),
            ConstantInfo::Opaque(v) => parts.push(vec![&v.value]),
            ConstantInfo::Recursor(v) => parts.push(v.rules.iter().map(|r| &r.rhs).collect()),
            _ => {}
        }
        for part in parts {
            let mut used = HashSet::new();
            for e in part {
                used_constants(e, &mut used);
            }
            count += used.iter().filter(|n| !constants.contains_key(*n)).count() as u64;
        }
    }
    Ok(count)
}
