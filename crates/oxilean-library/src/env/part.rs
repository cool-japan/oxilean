//! One module's part: the constants a loaded module contributes, decoded
//! lazily and shared by every environment that loads the same `(module,
//! part)` (wave E1, decision K2.b; plan A9: a module is keyed by its name
//! *and* the part it is loaded at, because a header can raise a module from
//! its exported part to its private one).
//!
//! A part has one **slot** per `constant` row of the module that its part
//! kind contributes ([`crate::closure::DataPart`]: every included row at the
//! private part and for a non-`module` file, the visible rows at the
//! exported part, none for a module loaded for its IR only). A slot's
//! constant is the row's own record — the module's own copy when the name
//! has rows in several modules, else the declaration record that holds it —
//! in the form the part gives it ([`crate::exported`]: as it is, or an axiom
//! where the value is hidden). Which slot an environment serves for a name
//! several of its modules declare is the header's matter
//! ([`super::HeaderBase`], Lean's `resolveImportedEntry`).
//!
//! Decoding happens under the part's mutex and is stored in the slot's
//! `OnceLock`; later lookups borrow the constant without locking. A
//! declaration record served as it is goes through the cache's decoder
//! (`ModuleFile::decode_decl`, `ModuleFile::decode_all`), which installs the
//! kernel's own form of the record's constants, and fills the slot of every
//! constant of the record; subterms are shared as the cache's decoder shares
//! them (inside one declaration at a lookup, across the module at a whole
//! decode). There is no sharing between modules.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use oxilean_export::{Meta, RecordStore};
use oxilean_kernel::{ConstantInfo, Name};

use crate::cache::format::{c_decl, decl_rec, CDecl, CName};
use crate::cache::index::ModuleFileEntry;
use crate::cache::module::{CComp, ConstEntry, ModuleFile, VisEntry};
use crate::closure::DataPart;
use crate::compare::{split_decl, DeclPart};
use crate::dump::DumpLevel;
use crate::error::{LibraryError, LibraryResult};
use crate::exported::{derive, exported_form, part_shape, ExportedForm, PrivateShape};
use crate::loader::{kernel_names, module_text, part_decl_rec, CacheSource, PartSource};
use crate::resolve::Candidate;
use crate::tables::TableSet;

use super::validate::{validate_module, Validated};

/// A module's name, as the cache stores it.
pub type ModuleName = Vec<CComp>;

/// Which `.olean` part of a module a [`ModulePart`] holds: Lean's
/// `ImportedModule.mainModule?` (`src/Lean/Environment.lean:2416-2438`).
pub type PartKind = DataPart;

/// One contributing `constant` row.
#[derive(Debug, Clone, Copy)]
struct SlotRow {
    /// The row's position among the module's constant rows.
    row: u32,
    /// The constant's index in the module's name pool.
    name_idx: u32,
    /// Where the row's own record is (`None`: the row has neither its
    /// record nor a copy in this file, an error at its first use).
    source: Option<PartSource>,
    /// The row's exported-level visibility.
    vis: Option<VisEntry>,
}

/// The slots a declaration record fills.
#[derive(Debug)]
struct DeclSlots {
    /// The record's index among the export's declaration records.
    seq: u32,
    /// The slots whose row's record this is, in the record's name order.
    slots: Box<[u32]>,
}

/// What a part has read and decoded so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartCounts {
    /// Times the module's body was decompressed.
    pub bodies_loaded: u64,
    /// Declaration records decoded to kernel constants.
    pub decls_decoded: u64,
    /// Slots filled.
    pub constants_decoded: u64,
}

/// The mutable side of a part: the opened module file (its pools) and the
/// candidates validation computed.
struct PartDecoder {
    /// The module file, opened when a slot needs it (`None`: not read, or
    /// dropped again; see [`ModulePart::open`]).
    file: Option<ModuleFile>,
    /// The candidate of every slot served from a copy, computed when the
    /// part was validated (`resolveImportedEntry` compares these).
    copies: HashMap<u32, (RecordStore, DeclPart)>,
    /// What validation read.
    validated: Option<Validated>,
    /// A decode failure planted by a test (gate G-K2-CORRUPT).
    #[cfg(test)]
    planted_failure: Option<String>,
}

/// One module's part: see the module documentation.
pub struct ModulePart {
    key: (ModuleName, PartKind),
    text: String,
    file_name: String,
    sha256: String,
    env_idx: u32,
    is_module: bool,
    meta: Meta,
    source: Option<Arc<dyn CacheSource>>,
    keep_file: bool,
    names: Box<[Name]>,
    slots: Box<[OnceLock<ConstantInfo>]>,
    rows: Box<[SlotRow]>,
    decls: Box<[DeclSlots]>,
    decoder: Mutex<PartDecoder>,
    validated: AtomicBool,
    filled: AtomicUsize,
    bodies_loaded: AtomicU64,
    decls_decoded: AtomicU64,
    /// At the exported part, every included row of the module by its name,
    /// made when a constant is asked for as the module declares it.
    all_rows: OnceLock<HashMap<Name, SlotRow>>,
}

impl std::fmt::Debug for ModulePart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModulePart")
            .field("module", &self.text)
            .field("part", &self.key.1)
            .field("slots", &self.slots.len())
            .field("decoded", &self.decoded_count())
            .field("validated", &self.is_validated())
            .finish()
    }
}

/// The kernel name of index `idx` of a module's name pool (index `k + 1` is
/// `names[k]`), built from its prefix chain alone.
fn pool_name(names: &[CName], idx: u32) -> Option<Name> {
    let mut chain: Vec<&CName> = Vec::new();
    let mut i = idx;
    while i != 0 {
        let n = names.get(i as usize - 1)?;
        let (CName::Str(p, _) | CName::Num(p, _)) = n;
        if *p >= i {
            return None;
        }
        chain.push(n);
        i = *p;
    }
    let mut out = Name::anonymous();
    for n in chain.into_iter().rev() {
        out = match n {
            CName::Str(_, s) => out.append_str(s.clone()),
            CName::Num(_, k) => out.append_num(*k),
        };
    }
    Some(out)
}

/// Where the own record of a constant row is: a row whose record a base
/// library holds is served from its own copy.
fn row_source(c: &ConstEntry, env_idx: u32) -> Option<PartSource> {
    match (c.copy, c.holder.record()) {
        (Some(i), _) => Some(PartSource::Copy(i)),
        (None, Some(h)) if h.env_idx == env_idx => Some(PartSource::Record(h.slot)),
        _ => None,
    }
}

impl ModulePart {
    /// Open the part `kind` of the module `entry` of a cache: read the
    /// module file through `source` (SHA-256 against the index, format
    /// version, head) and lay out the slots. Nothing of the body is read; a
    /// module loaded for its IR only ([`DataPart::IrOnly`]) has no slot and
    /// its file is not read at all.
    ///
    /// `keep_file`: keep the opened file (and, once a lookup loaded it, its
    /// decompressed body) for the part's lifetime, as E0's loader did. When
    /// `false` the file is dropped after [`ModulePart::validate`] and
    /// whenever every slot is decoded, and read again through `source` (its
    /// SHA-256 checked again) when a later lookup needs it.
    ///
    /// # Errors
    /// An unreadable file, a pin mismatch, another format version, or a
    /// malformed head.
    pub fn open(
        source: Arc<dyn CacheSource>,
        entry: &ModuleFileEntry,
        kind: PartKind,
        meta: &Meta,
        keep_file: bool,
    ) -> LibraryResult<Self> {
        let mut part = Self {
            key: (entry.module.clone(), kind),
            text: module_text(&entry.module),
            file_name: entry.file.clone(),
            sha256: entry.sha256.clone(),
            env_idx: entry.env_idx,
            is_module: entry.is_module,
            meta: meta.clone(),
            source: None,
            keep_file,
            names: Box::default(),
            slots: Box::default(),
            rows: Box::default(),
            decls: Box::default(),
            decoder: Mutex::new(PartDecoder {
                file: None,
                copies: HashMap::new(),
                validated: None,
                #[cfg(test)]
                planted_failure: None,
            }),
            validated: AtomicBool::new(false),
            filled: AtomicUsize::new(0),
            bodies_loaded: AtomicU64::new(0),
            decls_decoded: AtomicU64::new(0),
            all_rows: OnceLock::new(),
        };
        if kind == DataPart::IrOnly {
            // no `.olean` data is loaded: nothing to read, nothing to validate
            part.validated = AtomicBool::new(true);
            return Ok(part);
        }
        let bytes = source.read(&entry.file)?;
        let file = ModuleFile::open(&bytes, &entry.sha256, &entry.file)?;
        drop(bytes);
        let pool = kernel_names(&file.head.names)?;
        let head = &file.head;
        let mut names = Vec::new();
        let mut rows = Vec::new();
        let mut slot_of: HashMap<(u32, u32), u32> = HashMap::new();
        for (k, c) in head.consts.iter().enumerate() {
            // the dump leaves excluded (unsafe, partial) constants out
            if c.holder.is_excluded() {
                continue;
            }
            let form = match kind {
                DataPart::Private | DataPart::Whole => ExportedForm::Same,
                DataPart::Exported => {
                    let shape = PrivateShape {
                        kind: c.kind,
                        unsafe_as_axiom: c.unsafe_as_axiom,
                        // an included constant is never unsafe
                        is_unsafe: false,
                    };
                    exported_form(shape, c.vis.as_ref())?
                }
                DataPart::IrOnly => ExportedForm::Absent,
            };
            if form == ExportedForm::Absent {
                continue;
            }
            let name = pool
                .get(c.name as usize)
                .cloned()
                .ok_or_else(|| LibraryError::Invalid(format!("{}: name {}", file.label, c.name)))?;
            let source = row_source(c, head.env_idx);
            let slot = u32::try_from(rows.len())
                .map_err(|_| LibraryError::Invalid(format!("{}: too many rows", file.label)))?;
            if let Some(PartSource::Record(ds)) = source {
                slot_of.insert((ds, c.name), slot);
            }
            rows.push(SlotRow {
                row: k as u32,
                name_idx: c.name,
                source,
                vis: c.vis,
            });
            names.push(name);
        }
        part.decls = head
            .decls
            .iter()
            .enumerate()
            .map(|(ds, d)| DeclSlots {
                seq: d.seq,
                slots: d
                    .names
                    .iter()
                    .filter_map(|n| slot_of.get(&(ds as u32, *n)).copied())
                    .collect(),
            })
            .collect();
        part.slots = (0..rows.len()).map(|_| OnceLock::new()).collect();
        part.names = names.into_boxed_slice();
        part.rows = rows.into_boxed_slice();
        part.source = Some(source);
        part.decoder = Mutex::new(PartDecoder {
            file: Some(file),
            copies: HashMap::new(),
            validated: None,
            #[cfg(test)]
            planted_failure: None,
        });
        Ok(part)
    }

    /// `(module, part)`: what the part is shared by.
    #[must_use]
    pub fn key(&self) -> &(ModuleName, PartKind) {
        &self.key
    }

    /// The module.
    #[must_use]
    pub fn module(&self) -> &[CComp] {
        &self.key.0
    }

    /// The part kind.
    #[must_use]
    pub fn kind(&self) -> PartKind {
        self.key.1
    }

    /// The module's name as text (`Init.Data.List.Basic`).
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The SHA-256 of the module file, as the library index pins it.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The module's index in its library's environment.
    #[must_use]
    pub fn env_idx(&self) -> u32 {
        self.env_idx
    }

    /// Whether the module is a `module` file.
    #[must_use]
    pub fn is_module(&self) -> bool {
        self.is_module
    }

    /// The number of slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the part contributes no constant.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The constant of every slot, by slot.
    #[must_use]
    pub fn names(&self) -> &[Name] {
        &self.names
    }

    /// Whether two parts are the same part of the same file: equal key and
    /// equal SHA-256 (two sessions over one cache).
    #[must_use]
    pub fn same_part(&self, other: &ModulePart) -> bool {
        self.key == other.key && self.sha256 == other.sha256
    }

    /// The number of declaration records of the module file.
    #[must_use]
    pub fn decl_count(&self) -> usize {
        self.decls.len()
    }

    /// A declaration record of the module file: its index among the export's
    /// declaration records and the slots whose row's record it is, in the
    /// record's name order.
    #[must_use]
    pub fn decl(&self, decl_slot: u32) -> Option<(u32, &[u32])> {
        self.decls
            .get(decl_slot as usize)
            .map(|d| (d.seq, &*d.slots))
    }

    /// Where the own record of a slot's row is.
    #[must_use]
    pub fn slot_source(&self, slot: u32) -> Option<PartSource> {
        self.rows.get(slot as usize).and_then(|r| r.source)
    }

    /// The position of a slot's row among the module's constant rows.
    #[must_use]
    pub fn slot_row(&self, slot: u32) -> Option<u32> {
        self.rows.get(slot as usize).map(|r| r.row)
    }

    /// The number of slots decoded so far.
    #[must_use]
    pub fn decoded_count(&self) -> usize {
        self.filled.load(Ordering::Acquire)
    }

    /// Whether [`ModulePart::validate`] has passed.
    #[must_use]
    pub fn is_validated(&self) -> bool {
        self.validated.load(Ordering::Acquire)
    }

    /// What the part has read and decoded so far.
    #[must_use]
    pub fn counts(&self) -> PartCounts {
        PartCounts {
            bodies_loaded: self.bodies_loaded.load(Ordering::Relaxed),
            decls_decoded: self.decls_decoded.load(Ordering::Relaxed),
            constants_decoded: self.decoded_count() as u64,
        }
    }

    /// A slot's constant if it is decoded already (no decoding, no lock).
    #[must_use]
    pub fn decoded(&self, slot: u32) -> Option<&ConstantInfo> {
        self.slots.get(slot as usize).and_then(OnceLock::get)
    }

    fn lock(&self) -> LibraryResult<MutexGuard<'_, PartDecoder>> {
        self.decoder.lock().map_err(|_| {
            LibraryError::Invalid(format!(
                "{}: a panic left the part's decoder unusable",
                self.text
            ))
        })
    }

    /// A finding in the module's file, with the module's name.
    fn named(&self, e: LibraryError) -> LibraryError {
        match e {
            LibraryError::Invalid(m) => LibraryError::Invalid(format!("module {}: {m}", self.text)),
            other => other,
        }
    }

    fn row(&self, slot: u32) -> LibraryResult<(SlotRow, &Name)> {
        match (self.rows.get(slot as usize), self.names.get(slot as usize)) {
            (Some(r), Some(n)) => Ok((*r, n)),
            _ => Err(LibraryError::NotFound(format!(
                "{}: slot {slot} of its {:?} part",
                self.text, self.key.1
            ))),
        }
    }

    /// The module file with its pools, read again when it was dropped.
    fn file<'d>(&self, dec: &'d mut PartDecoder) -> LibraryResult<&'d mut ModuleFile> {
        if dec.file.is_none() {
            let source = self.source.as_ref().ok_or_else(|| {
                LibraryError::Invalid(format!("{}: loaded without its data", self.text))
            })?;
            let bytes = source.read(&self.file_name)?;
            dec.file = Some(ModuleFile::open(&bytes, &self.sha256, &self.file_name)?);
        }
        let file = dec
            .file
            .as_mut()
            .ok_or_else(|| LibraryError::Invalid(format!("{}: file not open", self.text)))?;
        if !file.body_loaded() {
            self.bodies_loaded.fetch_add(1, Ordering::Relaxed);
        }
        Ok(file)
    }

    /// Drop the opened file when the part does not keep it and no slot is
    /// left to decode.
    fn settle(&self, dec: &mut PartDecoder) {
        if !self.keep_file && self.decoded_count() == self.slots.len() {
            dec.file = None;
        }
    }

    fn fill(&self, slot: u32, ci: ConstantInfo) {
        if let Some(cell) = self.slots.get(slot as usize) {
            if cell.set(ci).is_ok() {
                self.filled.fetch_add(1, Ordering::AcqRel);
            }
        }
    }

    /// The constant `name` (pool index `name_idx`) of a record of the
    /// module's pools.
    fn part_named(pool: &[CName], decl: &CDecl, name_idx: u32, name: &Name) -> Option<DeclPart> {
        let parts = split_decl(&decl_rec(decl));
        if let Some(p) = parts.iter().find(|p| p.common().name == name_idx) {
            return Some(p.clone());
        }
        parts
            .into_iter()
            .find(|p| pool_name(pool, p.common().name).as_ref() == Some(name))
    }

    /// The own record of a slot's row (its copy, or the declaration record
    /// that holds it), its source, and the row's constant in it.
    fn own_part(
        &self,
        dec: &mut PartDecoder,
        slot: u32,
    ) -> LibraryResult<(CDecl, PartSource, DeclPart)> {
        let (row, name) = self.row(slot)?;
        self.own_part_of(dec, &row, name)
    }

    /// [`ModulePart::own_part`] of a row, whether the part has a slot for it
    /// or not.
    fn own_part_of(
        &self,
        dec: &mut PartDecoder,
        row: &SlotRow,
        name: &Name,
    ) -> LibraryResult<(CDecl, PartSource, DeclPart)> {
        let file = self.file(dec)?;
        let (decl, source) = match row.source {
            Some(PartSource::Copy(k)) => (file.copy_record(k)?, PartSource::Copy(k)),
            Some(PartSource::Record(ds)) => (file.decl_record(ds)?, PartSource::Record(ds)),
            None => {
                return Err(LibraryError::Invalid(format!(
                    "{name}: the row of {} has neither its record nor a copy",
                    self.text
                )))
            }
        };
        let part =
            Self::part_named(&file.head.names, &decl, row.name_idx, name).ok_or_else(|| {
                LibraryError::Invalid(format!("{name}: not in its record in {}", self.text))
            })?;
        Ok((decl, source, part))
    }

    /// Every included row of the module, by name.
    fn all_rows(&self, dec: &mut PartDecoder) -> LibraryResult<&HashMap<Name, SlotRow>> {
        if let Some(rows) = self.all_rows.get() {
            return Ok(rows);
        }
        let file = self.file(dec)?;
        let pool = kernel_names(&file.head.names)?;
        let mut rows = HashMap::new();
        for (k, c) in file.head.consts.iter().enumerate() {
            if c.holder.is_excluded() {
                continue;
            }
            let name = pool
                .get(c.name as usize)
                .cloned()
                .ok_or_else(|| LibraryError::Invalid(format!("{}: name {}", file.label, c.name)))?;
            rows.insert(
                name,
                SlotRow {
                    row: k as u32,
                    name_idx: c.name,
                    source: row_source(c, file.head.env_idx),
                    vis: c.vis,
                },
            );
        }
        Ok(self.all_rows.get_or_init(|| rows))
    }

    /// The constant `name` as the module declares it, whatever this part
    /// makes of it: with its value where the exported part hides it, and also
    /// when the exported part has no such constant. `None`: the module does
    /// not declare it, or it is unsafe or partial (the dump leaves those out).
    ///
    /// The constant is not kept: this is for a judgement made once
    /// ([`super::HeaderBase::literal_facts`]).
    ///
    /// # Errors
    /// An unreadable file or a malformed record.
    pub fn private_form(&self, name: &Name) -> LibraryResult<Option<ConstantInfo>> {
        if self.key.1 == DataPart::IrOnly {
            return Ok(None);
        }
        let mut dec = self.lock()?;
        let Some(row) = self.all_rows(&mut dec)?.get(name).copied() else {
            return Ok(None);
        };
        let (decl, source, _) = self.own_part_of(&mut dec, &row, name)?;
        let file = self.file(&mut dec)?;
        let constants = match source {
            PartSource::Record(ds) => file.decode_decl(ds, &self.meta)?,
            PartSource::Copy(_) => file.materialize_record(&decl, &self.meta)?,
        };
        self.settle(&mut dec);
        constants
            .into_iter()
            .find(|c| c.name() == name)
            .map(Some)
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its own record")))
    }

    /// The form the part kind gives a row's own constant (Lean's
    /// `OLeanLevel.exported` transformation, [`crate::exported`]).
    fn served_form(&self, row: &SlotRow, part: &DeclPart) -> LibraryResult<ExportedForm> {
        Ok(match self.key.1 {
            DataPart::Private | DataPart::Whole => ExportedForm::Same,
            DataPart::Exported => exported_form(part_shape(part), row.vis.as_ref())?,
            DataPart::IrOnly => ExportedForm::Absent,
        })
    }

    fn served_locked(
        &self,
        dec: &mut PartDecoder,
        slot: u32,
    ) -> LibraryResult<(PartSource, ExportedForm, CDecl)> {
        let (row, name) = self.row(slot)?;
        let (decl, source, part) = self.own_part(dec, slot)?;
        let form = self.served_form(&row, &part)?;
        let derived = derive(&part, form).ok_or_else(|| {
            LibraryError::Invalid(format!(
                "{name}: in the view of {} by its head, absent by its record",
                self.text
            ))
        })?;
        let served = if form == ExportedForm::Same && matches!(source, PartSource::Record(_)) {
            decl
        } else {
            c_decl(&part_decl_rec(&derived)?)
        };
        Ok((source, form, served))
    }

    /// What a slot serves: where its row's own record is, the form the part
    /// kind gives it, and the record in the module's pools (a declaration
    /// record served as it is stays whole; else the one-constant record
    /// [`crate::exported::derive`] made).
    ///
    /// # Errors
    /// A malformed record, or a row that is in the part by the head and
    /// absent by its record.
    pub fn served_record(&self, slot: u32) -> LibraryResult<(PartSource, ExportedForm, CDecl)> {
        let mut dec = self.lock()?;
        self.served_locked(&mut dec, slot)
    }

    fn candidate_of_locked(
        &self,
        dec: &mut PartDecoder,
        decl: &CDecl,
        name: &Name,
    ) -> LibraryResult<Candidate> {
        let (store, d) = self.file(dec)?.record_store(decl, &self.meta)?;
        let part = split_decl(&decl_rec(&d))
            .into_iter()
            .find(|p| store.kernel_name(p.common().name) == Some(name))
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its served record")))?;
        Ok(Candidate { store, part })
    }

    /// The constant `name` of a record of the module's pools, in a store of
    /// its own: what `resolveImportedEntry` compares and the hash gates hash.
    ///
    /// # Errors
    /// A malformed record, or a record without that constant.
    pub fn candidate_of(&self, decl: &CDecl, name: &Name) -> LibraryResult<Candidate> {
        let mut dec = self.lock()?;
        self.candidate_of_locked(&mut dec, decl, name)
    }

    /// The served record of a slot as a candidate
    /// ([`ModulePart::served_record`], [`ModulePart::candidate_of`]).
    ///
    /// # Errors
    /// As those two.
    pub fn candidate(&self, slot: u32) -> LibraryResult<Candidate> {
        let mut dec = self.lock()?;
        if let Some((store, part)) = dec.copies.get(&slot) {
            return Ok(Candidate {
                store: store.clone(),
                part: part.clone(),
            });
        }
        self.candidate_locked(&mut dec, slot)
    }

    fn candidate_locked(&self, dec: &mut PartDecoder, slot: u32) -> LibraryResult<Candidate> {
        let (_, name) = self.row(slot)?;
        let (_, _, decl) = self.served_locked(dec, slot)?;
        self.candidate_of_locked(dec, &decl, name)
    }

    /// A record of the module's pools materialized as it is (no kernel
    /// override: those belong to declaration slots).
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn materialize(&self, decl: &CDecl) -> LibraryResult<Vec<ConstantInfo>> {
        let mut dec = self.lock()?;
        self.file(&mut dec)?.materialize_record(decl, &self.meta)
    }

    /// Whether the module stores a kernel override for the constant of a
    /// slot.
    ///
    /// # Errors
    /// A slot out of range, or a malformed body.
    pub fn has_override(&self, slot: u32) -> LibraryResult<bool> {
        let (row, _) = self.row(slot)?;
        let mut dec = self.lock()?;
        let overrides = self.file(&mut dec)?.overrides()?;
        Ok(overrides.iter().any(|o| o.name == row.name_idx))
    }

    /// The module's table records of a level.
    ///
    /// # Errors
    /// A malformed body.
    pub fn tables(&self, level: DumpLevel) -> LibraryResult<TableSet> {
        let mut dec = self.lock()?;
        self.file(&mut dec)?.tables(level)
    }

    /// Drop the opened module file (its pools and decompressed body) of a
    /// part that does not keep it. The file is read again when a lookup or a
    /// record-level call needs it. A part drops its file by itself after
    /// [`ModulePart::validate`] and when a lookup decoded its last constant;
    /// the record-level calls ([`ModulePart::served_record`],
    /// [`ModulePart::candidate`], [`ModulePart::materialize`],
    /// [`ModulePart::tables`], ...) leave it open, so that a caller making
    /// many of them does not read the file once per call.
    pub fn release_file(&self) {
        if self.keep_file {
            return;
        }
        if let Ok(mut dec) = self.decoder.lock() {
            dec.file = None;
        }
    }

    /// Fill, from the constants of declaration record `decl_slot` as the
    /// cache's decoder installed them, every slot whose row's record it is
    /// and whose form is "as it is".
    fn install(
        &self,
        dec: &mut PartDecoder,
        decl_slot: u32,
        constants: Vec<ConstantInfo>,
    ) -> LibraryResult<()> {
        let Some(d) = self.decls.get(decl_slot as usize) else {
            return Ok(());
        };
        if d.slots.is_empty() {
            return Ok(());
        }
        // At the exported part a constant of the record may be served as an
        // axiom (a hidden value): its form is decided on the record's part.
        let parts: Option<Vec<DeclPart>> = if self.key.1 == DataPart::Exported {
            let file = self.file(dec)?;
            Some(split_decl(&decl_rec(&file.decl_record(decl_slot)?)))
        } else {
            None
        };
        for ci in constants {
            let Some(&slot) = d
                .slots
                .iter()
                .find(|&&s| self.names.get(s as usize) == Some(ci.name()))
            else {
                continue;
            };
            if self.decoded(slot).is_some() {
                continue;
            }
            let same = match &parts {
                None => true,
                Some(parts) => {
                    let (row, _) = self.row(slot)?;
                    match parts.iter().find(|p| p.common().name == row.name_idx) {
                        Some(p) => self.served_form(&row, p)? == ExportedForm::Same,
                        None => false,
                    }
                }
            };
            if same {
                self.fill(slot, ci);
            }
        }
        Ok(())
    }

    fn decode_slot(&self, dec: &mut PartDecoder, slot: u32) -> LibraryResult<()> {
        #[cfg(test)]
        if let Some(cause) = &dec.planted_failure {
            return Err(LibraryError::Invalid(cause.clone()));
        }
        let (row, name) = self.row(slot)?;
        let (_, source, part) = self.own_part(dec, slot)?;
        let form = self.served_form(&row, &part)?;
        let derived = derive(&part, form).ok_or_else(|| {
            LibraryError::Invalid(format!(
                "{name}: in the view of {} by its head, absent by its record",
                self.text
            ))
        })?;
        match (source, form) {
            (PartSource::Record(ds), ExportedForm::Same) => {
                // the kernel's own form of the record's constants
                let constants = self.file(dec)?.decode_decl(ds, &self.meta)?;
                self.decls_decoded.fetch_add(1, Ordering::Relaxed);
                self.install(dec, ds, constants)?;
            }
            _ => {
                let rec = c_decl(&part_decl_rec(&derived)?);
                let cs = self.file(dec)?.materialize_record(&rec, &self.meta)?;
                let ci = cs.into_iter().find(|c| c.name() == name).ok_or_else(|| {
                    LibraryError::Invalid(format!("{name}: not in its served record"))
                })?;
                self.fill(slot, ci);
            }
        }
        Ok(())
    }

    /// A slot's constant, decoded at its first lookup: a declaration record
    /// served as it is goes through the cache's decoder (the kernel's own
    /// form of an inductive type, a recursor or a quotient primitive), any
    /// other row is its derived one-constant record materialized.
    ///
    /// # Errors
    /// A slot out of range, an unreadable file, a malformed record, or what
    /// the materializer refuses.
    pub fn get(&self, slot: u32) -> LibraryResult<&ConstantInfo> {
        if let Some(ci) = self.decoded(slot) {
            return Ok(ci);
        }
        let (_, name) = self.row(slot)?;
        {
            let mut dec = self.lock()?;
            if self.decoded(slot).is_none() {
                self.decode_slot(&mut dec, slot)?;
            }
            self.settle(&mut dec);
        }
        self.decoded(slot)
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its served record")))
    }

    /// Decode every slot: the declaration records served as they are the
    /// whole module at once (the module's records shared across its
    /// declarations), the other rows one by one.
    ///
    /// # Errors
    /// As [`ModulePart::get`].
    pub fn decode_all(&self) -> LibraryResult<()> {
        if self.decoded_count() == self.slots.len() {
            return Ok(());
        }
        let mut dec = self.lock()?;
        #[cfg(test)]
        if let Some(cause) = &dec.planted_failure {
            return Err(LibraryError::Invalid(cause.clone()));
        }
        let records_left = self
            .decls
            .iter()
            .any(|d| d.slots.iter().any(|&s| self.decoded(s).is_none()));
        if records_left {
            let per_slot = self.file(&mut dec)?.decode_all(&self.meta)?;
            for (ds, constants) in per_slot.into_iter().enumerate() {
                self.decls_decoded.fetch_add(1, Ordering::Relaxed);
                self.install(&mut dec, ds as u32, constants)?;
            }
        }
        for slot in 0..self.slots.len() as u32 {
            if self.decoded(slot).is_none() {
                self.decode_slot(&mut dec, slot)?;
            }
        }
        self.settle(&mut dec);
        Ok(())
    }

    /// Validate the part ([`super::validate`]): decompress the body, run
    /// every check the decoder would run except building kernel terms, and
    /// keep the candidate of every slot served from a copy (the records
    /// `resolveImportedEntry` compares). Done once per part; the file is
    /// dropped afterwards unless the part keeps it.
    ///
    /// # Errors
    /// The first failed check, or a row that has neither its record nor a
    /// copy in the file.
    pub fn validate(&self) -> LibraryResult<()> {
        if self.is_validated() {
            return Ok(());
        }
        let mut dec = self.lock()?;
        if self.is_validated() {
            return Ok(());
        }
        let validated = validate_module(self.file(&mut dec)?).map_err(|e| self.named(e))?;
        let mut record_rows = 0usize;
        for (slot, row) in self.rows.iter().enumerate() {
            let name = &self.names[slot];
            match row.source {
                None => {
                    return Err(LibraryError::Invalid(format!(
                        "{name}: the row of {} has neither its record nor a copy",
                        self.text
                    )))
                }
                Some(PartSource::Record(_)) => record_rows += 1,
                Some(PartSource::Copy(_)) => {
                    let c = self.candidate_locked(&mut dec, slot as u32)?;
                    dec.copies.insert(slot as u32, (c.store, c.part));
                }
            }
        }
        let placed: usize = self.decls.iter().map(|d| d.slots.len()).sum();
        if placed != record_rows {
            return Err(LibraryError::Invalid(format!(
                "{}: {} constant rows are not among the names of their declaration records",
                self.text,
                record_rows.saturating_sub(placed)
            )));
        }
        dec.validated = Some(validated);
        if !self.keep_file {
            dec.file = None;
        }
        self.validated.store(true, Ordering::Release);
        Ok(())
    }

    /// What [`ModulePart::validate`] read (`None`: not validated, or a part
    /// without data).
    #[must_use]
    pub fn validation(&self) -> Option<Validated> {
        self.decoder.lock().ok().and_then(|d| d.validated)
    }

    /// Mark the part validated without validating it: the planted fault of
    /// gate G-K2-CORRUPT ([`super::EnvPlant::SkipValidation`]).
    pub(crate) fn skip_validation(&self) {
        self.validated.store(true, Ordering::Release);
    }

    /// Make every later decode of the part fail with `cause`, as a defect of
    /// the decoder met after validation would (gate G-K2-CORRUPT).
    #[cfg(test)]
    pub(crate) fn plant_decode_failure(&self, cause: &str) {
        if let Ok(mut dec) = self.decoder.lock() {
            dec.planted_failure = Some(cause.to_string());
        }
    }
}
