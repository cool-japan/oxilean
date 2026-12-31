//! The constants of one header: Lean's `map₁`, the imported side of the
//! environment's `SMap` (`src/Lean/Data/SMap.lean:36-41`; built by
//! `finalizeImport`, `src/Lean/Environment.lean:2796-2862`, where
//! `privateBase.constants := { map₁ := privImported }`).
//!
//! A [`HeaderBase`] is immutable and shared (`Arc`) by every file with the
//! same import closure. It holds the header's modules in Lean's module order
//! with their effective flags, each as a shared [`ModulePart`]; an index from
//! every name to the first module that declares it (the module index Lean
//! reports for the name); and Lean's resolution of the names several loaded
//! modules declare (`resolveImportedEntry`: the last copy that subsumes the
//! kept one, ported in [`crate::resolve`] over the records).
//!
//! Building a base validates every part it loads ([`ModulePart::validate`]),
//! as Lean reads its imports eagerly, and resolves every multiply declared
//! name, so a pair of copies neither of which subsumes the other is an error
//! of the construction ([`LibraryError::Import`], Lean's
//! `throwAlreadyImported`). Constants are decoded at their first lookup; a
//! failure of that decoding after validation (a defect of the decoder, or a
//! cache file that changed or went away under the session) is kept: the base
//! holds the first such cause for good ([`HeaderBase::storage_failure`]) and
//! the lookup answers `None`. The kernel accepts nothing over the base from
//! then on, also not what a later, successful lookup would serve
//! (`oxilean_kernel::env::refuse_storage_failure`); a new session starts
//! afresh.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use oxilean_export::RecordStore;
use oxilean_kernel::{ConstantInfo, LiteralFacts, Name};

use crate::closure::{DataPart, EffectiveModule, GlobalLevel, IrPhases};
use crate::compare::DeclPart;
use crate::error::{LibraryError, LibraryResult};
use crate::exported::ExportedForm;
use crate::loader::PartSource;
use crate::resolve::{resolve_imported_entry_with, Candidate, ResolvePlant};

use super::literals::PrivateForms;
use super::part::ModulePart;

/// A fault planted into the layered environment by the tests of the K2 gates
/// (wave E1, decision K2.f): what a wrong implementation would do. Never set
/// outside a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnvPlant {
    /// No fault.
    #[default]
    None,
    /// G-K2-RESOLVE (1): a lookup that skips the resolution table and serves
    /// the first module's copy.
    SkipResolution,
    /// G-K2-RESOLVE (2): subsumption by strict equality of the types
    /// (`Expr.equal`: binder names and binder infos compared) instead of
    /// Lean's `Expr.eqv`.
    StrictSubsumption,
    /// G-K2-SHARE: the session keys its parts by the module's name only.
    PartsByNameOnly,
    /// G-K2-CORRUPT: a base built without validating its parts.
    SkipValidation,
    /// G-K2-REPLAY: an `add_checked` that drops the first constructor of
    /// every group it is given.
    DropConstructor,
}

/// The effective flags a header gives a module (Lean's `EffectiveImport`,
/// `src/Lean/Environment.lean`; [`EffectiveModule`] without the library
/// slot).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleFlags {
    /// `importAll`.
    pub import_all: bool,
    /// `isExported`.
    pub is_exported: bool,
    /// `isMeta` of the import that discovered the module.
    pub is_meta: bool,
    /// `hasData`: the `.olean` parts are loaded.
    pub has_data: bool,
    /// `needsIRTrans`.
    pub needs_ir_trans: bool,
    /// `irPhases`.
    pub ir_phases: IrPhases,
    /// The module is a `module` file.
    pub is_module: bool,
}

impl ModuleFlags {
    /// The flags of a module of an import closure.
    #[must_use]
    pub fn of(m: &EffectiveModule) -> Self {
        Self {
            import_all: m.import_all,
            is_exported: m.is_exported,
            is_meta: m.is_meta,
            has_data: m.has_data,
            needs_ir_trans: m.needs_ir_trans,
            ir_phases: m.ir_phases,
            is_module: m.is_module,
        }
    }

    /// The part `mainModule?` reads under these flags
    /// ([`EffectiveModule::data_part`]).
    #[must_use]
    pub fn data_part(&self) -> DataPart {
        if !self.has_data {
            DataPart::IrOnly
        } else if !self.is_module {
            DataPart::Whole
        } else if self.import_all {
            DataPart::Private
        } else {
            DataPart::Exported
        }
    }
}

/// Where a name is: a module of the header (its position in the header's
/// module order) and a slot of that module's part.
pub type Row = (u32, u32);

/// One name of the index.
#[derive(Debug, Clone, Copy)]
struct IndexEntry {
    /// The first module, in the header's order, that declares the name.
    module: u32,
    /// The name's slot in that module's part.
    slot: u32,
    /// Several loaded modules declare the name: the constant served is the
    /// one of the resolution table.
    resolved: bool,
}

/// `privFind?`: the part and slot of the first declaration of a name in
/// module order.
pub(crate) type FirstRow<'a> = dyn Fn(&Name) -> Option<(Arc<ModulePart>, u32)> + 'a;

/// `resolveImportedEntry` (`src/Lean/Environment.lean:2707-2715`) with the
/// conflict check of `checkImportConflicts` (`:2731-2789`), over the rows of
/// one name in module order: the index of the row whose copy is kept.
///
/// `rows` are the parts (with their slot) that declare the name, in module
/// order; `first_row` is `privFind?` (`finalizeImport`, `:2816`): the
/// first declaration of a name in module order, unresolved.
///
/// # Errors
/// A malformed record; [`LibraryError::Import`] when neither of two copies
/// subsumes the other.
pub(crate) fn resolve_rows(
    rows: &[(&ModulePart, u32)],
    first_row: &FirstRow<'_>,
    plant: ResolvePlant,
) -> LibraryResult<usize> {
    let mut candidates = Vec::with_capacity(rows.len());
    let mut modules = Vec::with_capacity(rows.len());
    for (part, slot) in rows {
        candidates.push(part.candidate(*slot)?);
        modules.push(part.text().to_string());
    }
    let mut find = |n: &Name| -> LibraryResult<Option<Candidate>> {
        match first_row(n) {
            Some((part, slot)) => Ok(Some(part.candidate(slot)?)),
            None => Ok(None),
        }
    };
    resolve_imported_entry_with(&candidates, &modules, &mut find, plant)
}

/// The constants of one header: see the module documentation.
#[derive(Debug)]
pub struct HeaderBase {
    level: GlobalLevel,
    /// The header's modules in Lean's module order (per header, plan A9).
    modules: Vec<(Arc<ModulePart>, ModuleFlags)>,
    /// Every name, with the first module that declares it.
    index: HashMap<Name, IndexEntry>,
    /// The names several loaded modules declare: the row of Lean's kept copy.
    resolution: HashMap<Name, Row>,
    quot_initialized: bool,
    /// The first decode failure met after validation.
    failure: OnceLock<String>,
    /// What the literals stand on, judged at the first question.
    literal_facts: OnceLock<LiteralFacts>,
    plant: EnvPlant,
}

// A base is shared between the files (and threads) of a process.
const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<HeaderBase>();
    shared::<ModulePart>();
};

impl HeaderBase {
    /// The base of a header without imports: no module, no constant, and the
    /// quotient primitives not yet declared.
    #[must_use]
    pub fn empty() -> Self {
        Self::empty_with(EnvPlant::None)
    }

    /// [`HeaderBase::empty`] with a planted fault (the tests of the K2
    /// gates).
    #[must_use]
    pub fn empty_with(plant: EnvPlant) -> Self {
        Self {
            level: GlobalLevel::Private,
            modules: Vec::new(),
            index: HashMap::new(),
            resolution: HashMap::new(),
            quot_initialized: false,
            failure: OnceLock::new(),
            literal_facts: OnceLock::new(),
            plant,
        }
    }

    /// The fault planted into this base (`EnvPlant::None` outside a test).
    #[must_use]
    pub fn plant(&self) -> EnvPlant {
        self.plant
    }

    /// Build the base of a header from its modules in Lean's module order
    /// (`importModulesCore`'s `moduleNames`), each with the part its flags
    /// select: validate every part, index every name by the first module
    /// that declares it, and resolve every name several modules declare.
    ///
    /// `has_imports`: the header has an import; Lean then takes the quotient
    /// primitives as declared (`quotInit := !imports.isEmpty`,
    /// `src/Lean/Environment.lean:2841`).
    ///
    /// # Errors
    /// A part that does not validate; a row without its record;
    /// [`LibraryError::Import`] for two copies of a name neither of which
    /// subsumes the other.
    pub fn build(
        level: GlobalLevel,
        has_imports: bool,
        modules: Vec<(Arc<ModulePart>, ModuleFlags)>,
        plant: EnvPlant,
    ) -> LibraryResult<Self> {
        if u32::try_from(modules.len()).is_err() {
            return Err(LibraryError::Invalid("too many modules".into()));
        }
        for (part, _) in &modules {
            if plant == EnvPlant::SkipValidation {
                part.skip_validation();
            } else {
                part.validate()?;
            }
        }
        let total: usize = modules.iter().map(|(p, _)| p.len()).sum();
        let mut index: HashMap<Name, IndexEntry> = HashMap::with_capacity(total);
        let mut several: HashMap<Name, Vec<Row>> = HashMap::new();
        for (m, (part, _)) in modules.iter().enumerate() {
            for (s, name) in part.names().iter().enumerate() {
                let row = (m as u32, s as u32);
                match index.entry(name.clone()) {
                    Entry::Vacant(v) => {
                        v.insert(IndexEntry {
                            module: row.0,
                            slot: row.1,
                            resolved: false,
                        });
                    }
                    Entry::Occupied(mut o) => {
                        let first = (o.get().module, o.get().slot);
                        o.get_mut().resolved = true;
                        several
                            .entry(name.clone())
                            .or_insert_with(|| vec![first])
                            .push(row);
                    }
                }
            }
        }
        let resolve_plant = if plant == EnvPlant::StrictSubsumption {
            ResolvePlant::StrictTypeEquality
        } else {
            ResolvePlant::None
        };
        let first_row = |n: &Name| -> Option<(Arc<ModulePart>, u32)> {
            let e = index.get(n)?;
            let (part, _) = modules.get(e.module as usize)?;
            Some((Arc::clone(part), e.slot))
        };
        // In name order, so that the conflict reported for a header with
        // several is always the same one.
        let mut names: Vec<(String, &Name)> = several.keys().map(|n| (n.to_string(), n)).collect();
        names.sort();
        let mut resolution: HashMap<Name, Row> = HashMap::with_capacity(several.len());
        for (_, name) in names {
            let rows = &several[name];
            let parts: Vec<(&ModulePart, u32)> = rows
                .iter()
                .filter_map(|&(m, s)| modules.get(m as usize).map(|(p, _)| (&**p, s)))
                .collect();
            let kept = resolve_rows(&parts, &first_row, resolve_plant)?;
            resolution.insert(name.clone(), rows[kept]);
        }
        Ok(Self {
            level,
            modules,
            index,
            resolution,
            quot_initialized: has_imports,
            failure: OnceLock::new(),
            literal_facts: OnceLock::new(),
            plant,
        })
    }

    /// The level the header imports at.
    #[must_use]
    pub fn global_level(&self) -> GlobalLevel {
        self.level
    }

    /// The header's modules in Lean's module order (`env.header.modules`),
    /// each with its part and its effective flags; modules loaded for their
    /// IR only included (their part has no constant).
    #[must_use]
    pub fn modules(&self) -> &[(Arc<ModulePart>, ModuleFlags)] {
        &self.modules
    }

    /// Whether this base's module list is an exact prefix of `other`'s, with
    /// equal parts and equal flags: the only case in which state folded over
    /// the modules of one environment (docstrings, simp sets, instances,
    /// namespaces; plan A9) may be continued for the other.
    #[must_use]
    pub fn is_prefix_of(&self, other: &HeaderBase) -> bool {
        self.modules.len() <= other.modules.len()
            && self
                .modules
                .iter()
                .zip(&other.modules)
                .all(|((a, fa), (b, fb))| fa == fb && (Arc::ptr_eq(a, b) || a.same_part(b)))
    }

    /// The number of constants.
    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether the base has no constant.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Whether the base declares `name` (without decoding it).
    #[must_use]
    pub fn contains(&self, name: &Name) -> bool {
        self.index.contains_key(name)
    }

    /// The constants of the base (without decoding them), in no order.
    pub fn names(&self) -> impl Iterator<Item = &Name> {
        self.index.keys()
    }

    /// The module index Lean reports for a name: the first module, in the
    /// header's order, that declares it (`resolveImportedEntry` returns the
    /// kept copy with the first module's index).
    #[must_use]
    pub fn module_index(&self, name: &Name) -> Option<u32> {
        self.index.get(name).map(|e| e.module)
    }

    /// The row of the first module that declares a name.
    #[must_use]
    pub fn first_row(&self, name: &Name) -> Option<Row> {
        self.index.get(name).map(|e| (e.module, e.slot))
    }

    /// The row whose constant the base serves for a name: Lean's kept copy
    /// when several modules declare it, else its one row.
    #[must_use]
    pub fn served_row(&self, name: &Name) -> Option<Row> {
        let e = self.index.get(name)?;
        if e.resolved && self.plant != EnvPlant::SkipResolution {
            self.resolution.get(name).copied()
        } else {
            Some((e.module, e.slot))
        }
    }

    /// The names several loaded modules declare, each with the row of the
    /// kept copy (Lean's resolution table), in no order.
    pub fn resolved(&self) -> impl Iterator<Item = (&Name, Row)> {
        self.resolution.iter().map(|(n, r)| (n, *r))
    }

    /// The number of names several loaded modules declare.
    #[must_use]
    pub fn resolved_len(&self) -> usize {
        self.resolution.len()
    }

    /// The part and slot of a row.
    #[must_use]
    pub fn part_of(&self, row: Row) -> Option<(&Arc<ModulePart>, u32)> {
        self.modules.get(row.0 as usize).map(|(p, _)| (p, row.1))
    }

    /// The record the base serves for a name, in a store of its own, with
    /// the served constant in it (`None`: not a constant of the base): what
    /// the gates hash against real Lean's environment of the header.
    ///
    /// # Errors
    /// An unreadable file or a malformed record.
    pub fn served_part(&self, name: &Name) -> LibraryResult<Option<(RecordStore, DeclPart)>> {
        let Some((part, slot)) = self.served_row(name).and_then(|r| self.part_of(r)) else {
            return Ok(None);
        };
        let c = part.candidate(slot)?;
        Ok(Some((c.store, c.part)))
    }

    /// The record the base serves for a name materialized as it is (no
    /// kernel override), and whether the module stores a kernel override for
    /// it (a declaration record served as it is: [`HeaderBase::find`] then
    /// serves the kernel's own form): what the gates compare
    /// [`HeaderBase::find`] with.
    ///
    /// # Errors
    /// An unreadable file, a malformed record, or what the materializer
    /// refuses.
    pub fn materialize_served(&self, name: &Name) -> LibraryResult<Option<(ConstantInfo, bool)>> {
        let Some((part, slot)) = self.served_row(name).and_then(|r| self.part_of(r)) else {
            return Ok(None);
        };
        let (source, form, decl) = part.served_record(slot)?;
        let ci = part
            .materialize(&decl)?
            .into_iter()
            .find(|c| c.name() == name)
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its served record")))?;
        let overridden = match (source, form) {
            (PartSource::Record(_), ExportedForm::Same) => part.has_override(slot)?,
            _ => false,
        };
        Ok(Some((ci, overridden)))
    }

    /// Lean's `Environment.find?` on the imported constants
    /// (`SMap.find?` on `map₁`, `src/Lean/Data/SMap.lean:60-62`): the
    /// constant, decoded at its first lookup.
    ///
    /// A decode failure (after the validation of the construction: a defect
    /// of the decoder, or a cache file that changed under the session) is
    /// kept as the base's storage failure and the lookup answers `None`.
    #[must_use]
    pub fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        let (part, slot) = self.served_row(name).and_then(|r| self.part_of(r))?;
        match part.get(slot) {
            Ok(ci) => Some(ci),
            Err(e) => {
                self.latch(part, &e);
                None
            }
        }
    }

    fn latch(&self, part: &ModulePart, e: &LibraryError) {
        // the first cause is kept
        let _ = self.failure.set(format!("{}: {e}", part.text()));
    }

    /// [`HeaderBase::find`]'s record of a failure, for the module at
    /// `module`.
    pub(super) fn latch_in(&self, module: u32, e: &LibraryError) {
        if let Some((part, _)) = self.modules.get(module as usize) {
            self.latch(part, e);
        }
    }

    /// What the literals stand on in this header, and which of its operations
    /// the kernel computes on them. Judged once, at the first question, over
    /// the declarations as their modules make them.
    #[must_use]
    pub fn literal_facts(&self) -> &LiteralFacts {
        self.literal_facts
            .get_or_init(|| LiteralFacts::judge(&PrivateForms::new(self)))
    }

    /// The first decode failure a lookup met, if any.
    #[must_use]
    pub fn storage_failure(&self) -> Option<&str> {
        self.failure.get().map(String::as_str)
    }

    /// [`HeaderBase::storage_failure`] as an error.
    ///
    /// # Errors
    /// [`LibraryError::Storage`] with the first cause.
    pub fn check_storage(&self) -> LibraryResult<()> {
        match self.storage_failure() {
            Some(cause) => Err(LibraryError::Storage(cause.to_string())),
            None => Ok(()),
        }
    }

    /// Whether the quotient primitives count as declared
    /// (`quotInit := !imports.isEmpty`).
    #[must_use]
    pub fn quot_initialized(&self) -> bool {
        self.quot_initialized
    }

    /// Decode every constant of every part, a whole module at a time (the
    /// module's records shared across its declarations).
    ///
    /// # Errors
    /// The first decode failure, which is also kept as the base's storage
    /// failure.
    pub fn decode_all(&self) -> LibraryResult<()> {
        for (part, _) in &self.modules {
            if let Err(e) = part.decode_all() {
                self.latch(part, &e);
                return Err(e);
            }
        }
        Ok(())
    }

    /// The number of constants decoded so far, over the base's parts (a
    /// part shared with another base counts what either decoded).
    #[must_use]
    pub fn decoded_count(&self) -> usize {
        self.modules.iter().map(|(p, _)| p.decoded_count()).sum()
    }
}
