//! Opening a cache under its pin and loading what a file header imports.
//!
//! [`Library::open`] checks the index file against the pin (the caller's, or
//! `library.pin`) and decodes it. [`Library::load`] takes a [`Header`] (a file
//! header: `module` or not, its imports with their `public`, `meta` and `all`
//! flags, in the language server or not), computes the import closure Lean's
//! header processing computes ([`crate::closure`]: `importModulesCore`,
//! `src/Lean/Environment.lean:2508-2645`), opens the files of the modules
//! loaded with data (each against its SHA-256 in the index, then its format
//! version) and decodes their heads only. A constant's records are decoded at
//! its first lookup ([`LoadedEnv::find`]).
//!
//! *Constants* (`finalizeImport`, `src/Lean/Environment.lean:2796-2862`): each
//! loaded module contributes its data part (`mainModule?`): the private part
//! under `importAll`, every constant as the kernel checked it (kernel
//! overrides applied, see [`crate::build`]); else the exported part, a
//! visible constant as it is and an axiom where its value is hidden
//! ([`crate::exported`]). A name several loaded modules declare is resolved
//! among their own copies in module order ([`crate::resolve`]:
//! `resolveImportedEntry`). The result is the kernel environment
//! (`env.constants`, the private scope): one map per load. Constants the dump
//! leaves out (unsafe and partial, `RECORDS.md` section 3) are not in it.
//!
//! *Tables*: [`LoadedEnv::tables`] gives a module's entries at its data part
//! (`setImportedEntries` of `mainModule?`), [`LoadedEnv::server_tables`] at
//! the part the language server reads (`serverData?`, the `.olean.server`
//! part at the server level, gatekeeper GK-9).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxilean_export::records::DeclRec;
use oxilean_export::{Meta, RecordStore};
use oxilean_kernel::{ConstantInfo, Environment, Name};

use crate::cache::format::{c_decl, decl_rec, CDecl, CName};
use crate::cache::index::{open_index, LibraryIndex, INDEX_FILE, PIN_FILE};
use crate::cache::module::{CComp, CImport, ModuleFile};
use crate::closure::{
    import_closure, ClosurePlant, DataPart, EffectiveModule, GlobalLevel, Header, HeaderImport,
    ModuleGraph,
};
use crate::compare::{split_decl, DeclPart};
use crate::dump::DumpLevel;
use crate::error::{LibraryError, LibraryResult};
use crate::exported::{derive, exported_form, part_shape, ExportedForm, PrivateShape};
use crate::resolve::{resolve_imported_entry, Candidate};
use crate::tables::TableSet;

/// Where the files of a cache come from (gatekeeper GK-17): the loader reads
/// every file through this, so a cache can be opened from a directory
/// ([`DirSource`]) or from bytes already in memory ([`MemorySource`], e.g.
/// fetched by a wasm32 host).
pub trait CacheSource: std::fmt::Debug + Send + Sync {
    /// The bytes of the cache file `file` (a name relative to the cache).
    ///
    /// # Errors
    /// A missing or unreadable file.
    fn read(&self, file: &str) -> LibraryResult<Vec<u8>>;
}

/// A cache directory on a file system.
#[derive(Debug, Clone)]
pub struct DirSource {
    dir: PathBuf,
}

impl DirSource {
    /// The cache in `dir`.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }
}

impl CacheSource for DirSource {
    fn read(&self, file: &str) -> LibraryResult<Vec<u8>> {
        let path = self.dir.join(file);
        std::fs::read(&path).map_err(|e| LibraryError::io(&path.display().to_string(), &e))
    }
}

/// A cache held in memory: file name → bytes.
#[derive(Debug, Clone, Default)]
pub struct MemorySource {
    files: HashMap<String, Vec<u8>>,
}

impl MemorySource {
    /// An empty source.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add (or replace) one file.
    pub fn insert(&mut self, file: impl Into<String>, bytes: Vec<u8>) {
        self.files.insert(file.into(), bytes);
    }

    /// Every file of a cache directory, read into memory (for tests and
    /// hosts that copy a cache once).
    ///
    /// # Errors
    /// An unreadable directory or file.
    pub fn from_dir(dir: &Path) -> LibraryResult<Self> {
        let mut out = Self::new();
        let rd =
            std::fs::read_dir(dir).map_err(|e| LibraryError::io(&dir.display().to_string(), &e))?;
        for entry in rd {
            let entry = entry.map_err(|e| LibraryError::io(&dir.display().to_string(), &e))?;
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let bytes = std::fs::read(&path)
                        .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
                    out.insert(name, bytes);
                }
            }
        }
        Ok(out)
    }
}

impl CacheSource for MemorySource {
    fn read(&self, file: &str) -> LibraryResult<Vec<u8>> {
        self.files
            .get(file)
            .cloned()
            .ok_or_else(|| LibraryError::NotFound(format!("cache file {file} is not in memory")))
    }
}

/// An opened cache.
#[derive(Debug)]
pub struct Library {
    source: Box<dyn CacheSource>,
    dir: PathBuf,
    index: LibraryIndex,
    pin: String,
    slot_of_module: HashMap<Vec<CComp>, usize>,
}

/// The kernel names of a module's name pool (index `k + 1` is `names[k]`).
///
/// # Errors
/// A prefix index that is not smaller than the name's own index.
pub fn kernel_names(names: &[CName]) -> LibraryResult<Vec<Name>> {
    let mut out: Vec<Name> = Vec::with_capacity(names.len() + 1);
    out.push(Name::anonymous());
    for (k, n) in names.iter().enumerate() {
        let (p, name) = match n {
            CName::Str(p, s) => (*p, s.clone()),
            CName::Num(p, _) => (*p, String::new()),
        };
        let pre = out
            .get(p as usize)
            .filter(|_| (p as usize) <= k)
            .cloned()
            .ok_or_else(|| {
                LibraryError::Invalid(format!("name {}: prefix {p} not before it", k + 1))
            })?;
        out.push(match n {
            CName::Str(..) => pre.append_str(name),
            CName::Num(_, i) => pre.append_num(*i),
        });
    }
    Ok(out)
}

/// The text of a module name (`Init.Data.List.Basic`).
#[must_use]
pub fn module_text(m: &[CComp]) -> String {
    m.iter()
        .map(|c| match c {
            CComp::Str(s) => s.clone(),
            CComp::Num(n) => n.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A module name from its text (string components only).
#[must_use]
pub fn module_of_text(text: &str) -> Vec<CComp> {
    text.split('.').map(|s| CComp::Str(s.to_string())).collect()
}

impl Library {
    /// Open the cache in `dir` under `pin` (when `None`, the pin is read from
    /// `library.pin` beside the index).
    ///
    /// # Errors
    /// An unreadable file, a pin mismatch, another format version, or a
    /// malformed index.
    pub fn open(dir: &Path, pin: Option<&str>) -> LibraryResult<Self> {
        let mut lib = Self::open_source(Box::new(DirSource::new(dir)), pin)?;
        lib.dir = dir.to_path_buf();
        Ok(lib)
    }

    /// Open a cache from any [`CacheSource`] under a pin (or under the
    /// `library.pin` file of the source), checking it as [`Library::open`]
    /// does.
    ///
    /// # Errors
    /// As [`Library::open`].
    pub fn open_source(source: Box<dyn CacheSource>, pin: Option<&str>) -> LibraryResult<Self> {
        let pin = match pin {
            Some(p) => p.to_string(),
            None => String::from_utf8(source.read(PIN_FILE)?)
                .map_err(|_| LibraryError::Invalid(format!("{PIN_FILE} is not UTF-8")))?
                .trim()
                .to_string(),
        };
        let bytes = source.read(INDEX_FILE)?;
        let index = open_index(&bytes, &pin)?;
        let slot_of_module = index
            .modules
            .iter()
            .enumerate()
            .map(|(k, m)| (m.module.clone(), k))
            .collect();
        Ok(Self {
            source,
            dir: PathBuf::new(),
            index,
            pin,
            slot_of_module,
        })
    }

    /// The index.
    #[must_use]
    pub fn index(&self) -> &LibraryIndex {
        &self.index
    }

    /// The pin the cache was opened under.
    #[must_use]
    pub fn pin(&self) -> &str {
        &self.pin
    }

    /// The cache directory (empty when the cache was opened from another
    /// source).
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The export header.
    #[must_use]
    pub fn meta(&self) -> Meta {
        self.index.meta.meta()
    }

    /// The slot of a module.
    #[must_use]
    pub fn module_slot(&self, module: &[CComp]) -> Option<usize> {
        self.slot_of_module.get(module).copied()
    }

    /// Open one module file: SHA-256 against the index, format version, head.
    ///
    /// # Errors
    /// An unreadable file, a pin mismatch, another version, a malformed head.
    pub fn open_module(&self, slot: usize) -> LibraryResult<ModuleFile> {
        let entry = self
            .index
            .modules
            .get(slot)
            .ok_or_else(|| LibraryError::NotFound(format!("module slot {slot}")))?;
        let bytes = self.source.read(&entry.file)?;
        ModuleFile::open(&bytes, &entry.sha256, &entry.file)
    }

    /// Open the file of the records without a module.
    ///
    /// # Errors
    /// As [`Library::open_module`].
    pub fn open_global(&self) -> LibraryResult<ModuleFile> {
        let entry = &self.index.global;
        let bytes = self.source.read(&entry.file)?;
        ModuleFile::open(&bytes, &entry.sha256, &entry.file)
    }

    /// The import closure of a header, in Lean's module order
    /// ([`crate::closure::import_closure`]).
    ///
    /// # Errors
    /// As [`crate::closure::import_closure`].
    pub fn closure(
        &self,
        header: &Header,
        plant: ClosurePlant,
    ) -> LibraryResult<Vec<EffectiveModule>> {
        import_closure(self, header, plant)
    }

    /// The header the dump's level was written with (`tools/lean-library-dump`,
    /// `LD/Run.lean`): at the private level a non-`module` file importing the
    /// root module; at the exported and server levels a `module` file with a
    /// `public import` of every module of the cache, in environment order
    /// (in the language server at the server level).
    #[must_use]
    pub fn dump_header(&self, level: DumpLevel) -> Header {
        match level {
            DumpLevel::Private => Header::non_module(std::slice::from_ref(&self.index.root_module)),
            DumpLevel::Exported | DumpLevel::Server => Header::module(
                self.index
                    .modules
                    .iter()
                    .map(|m| HeaderImport {
                        module: m.module.clone(),
                        public: true,
                        meta: false,
                        all: false,
                    })
                    .collect(),
                level == DumpLevel::Server,
            ),
        }
    }

    /// Load what Lean's header processing of `header` gives: the import
    /// closure ([`Library::closure`]), each loaded module's data part, and
    /// the constants of the kernel environment (`env.constants`, the private
    /// scope), decoded on demand. See [`LoadedEnv`].
    ///
    /// # Errors
    /// As [`Library::closure`], or a malformed module file.
    pub fn load(&self, header: &Header) -> LibraryResult<LoadedEnv> {
        self.load_with(header, ClosurePlant::None)
    }

    /// [`Library::load`] of the dump's own header of a level
    /// ([`Library::dump_header`]).
    ///
    /// # Errors
    /// As [`Library::load`].
    pub fn load_level(&self, level: DumpLevel) -> LibraryResult<LoadedEnv> {
        self.load(&self.dump_header(level))
    }

    /// [`Library::load`] with a planted closure fault (the loader gate's
    /// planted-fault tests).
    ///
    /// # Errors
    /// As [`Library::load`].
    pub fn load_with(&self, header: &Header, plant: ClosurePlant) -> LibraryResult<LoadedEnv> {
        let modules = self.closure(header, plant)?;
        let mut env = LoadedEnv {
            header: header.clone(),
            meta: self.meta(),
            modules: modules.clone(),
            files: Vec::new(),
            file_names: Vec::new(),
            file_module: Vec::new(),
            file_of_module: vec![None; modules.len()],
            module_texts: Vec::new(),
            lookup: HashMap::new(),
            served: HashMap::new(),
            decoded: HashMap::new(),
            decoded_slots: HashSet::new(),
            stats: LoadStats::default(),
        };
        for (pos, m) in modules.iter().enumerate() {
            if m.data_part() == DataPart::IrOnly {
                continue;
            }
            let file = self.open_module(m.slot)?;
            let names = kernel_names(&file.head.names)?;
            let f = env.files.len();
            for (k, c) in file.head.consts.iter().enumerate() {
                // the dump leaves excluded (unsafe, partial) constants out
                if c.holder.is_none() {
                    continue;
                }
                let form = match m.data_part() {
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
                let name = names.get(c.name as usize).cloned().ok_or_else(|| {
                    LibraryError::Invalid(format!("{}: name {}", file.label, c.name))
                })?;
                env.lookup.entry(name).or_default().push(Row { file: f, k });
            }
            env.module_texts.push(module_text(&file.head.module));
            env.file_of_module[pos] = Some(f);
            env.file_module.push(pos);
            env.files.push(file);
            env.file_names.push(names);
        }
        Ok(env)
    }
}

impl ModuleGraph for Library {
    fn slot(&self, module: &[CComp]) -> Option<usize> {
        self.module_slot(module)
    }
    fn imports(&self, slot: usize) -> &[CImport] {
        self.index
            .modules
            .get(slot)
            .map_or(&[][..], |m| m.imports.as_slice())
    }
    fn is_module(&self, slot: usize) -> bool {
        self.index.modules.get(slot).is_some_and(|m| m.is_module)
    }
}

/// One `constant` row of a loaded module that contributes its constant:
/// the file (position in [`LoadedEnv::modules`]) and the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Row {
    file: usize,
    k: usize,
}

/// Where the part a [`LoadedEnv`] serves for a name comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartSource {
    /// A declaration record of the file (its slot).
    Record(u32),
    /// The file's own copy ([`crate::cache::module::ConstEntry::copy`]).
    Copy(u32),
}

/// The record a [`LoadedEnv`] serves for a name, after the module's data part
/// and `resolveImportedEntry` chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedRecord {
    /// The file (position in [`LoadedEnv::modules`]) whose part is kept.
    pub file: usize,
    /// Where in that file.
    pub source: PartSource,
    /// The form its data part gives it.
    pub form: ExportedForm,
    /// The record in the file's pools: for [`ExportedForm::Same`] of a
    /// declaration record the whole record (an inductive record has several
    /// constants), else the one-constant record [`crate::exported::derive`]
    /// made of the part.
    pub decl: CDecl,
    /// Candidates `resolveImportedEntry` chose among (1: no choice).
    pub candidates: usize,
}

/// What a loaded environment has decoded so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadStats {
    /// Declaration records decoded.
    pub decls_decoded: u64,
    /// Module bodies decompressed.
    pub bodies_loaded: u64,
    /// Constants decoded.
    pub constants_decoded: u64,
    /// Names resolved among several modules' copies.
    pub resolved_among_copies: u64,
}

/// The environment Lean's header processing gives a header, decoded on
/// demand: the loaded modules in Lean's order with their effective flags
/// ([`LoadedEnv::effective_modules`]), the constants of the kernel
/// environment (`env.constants`; one map per load: the public and private
/// scope views of a `module` file are built on top of it by the module
/// system unit, E39), and each module's table records at the part its flags
/// select ([`LoadedEnv::tables`], [`LoadedEnv::server_tables`]).
///
/// A module contributes the constants of its data part
/// ([`EffectiveModule::data_part`]): the private part under `importAll` (all
/// its constants as checked), else the exported part (a visible constant as
/// it is, an axiom where its value is hidden, [`crate::exported`]); a module
/// loaded for its IR only contributes none. A name several loaded modules
/// declare (a theorem realized in several modules) is resolved among the
/// modules' own copies by [`crate::resolve::resolve_imported_entry`], in
/// module order.
#[derive(Debug)]
pub struct LoadedEnv {
    header: Header,
    meta: Meta,
    modules: Vec<EffectiveModule>,
    files: Vec<ModuleFile>,
    file_names: Vec<Vec<Name>>,
    file_module: Vec<usize>,
    file_of_module: Vec<Option<usize>>,
    module_texts: Vec<String>,
    lookup: HashMap<Name, Vec<Row>>,
    served: HashMap<Name, ServedRecord>,
    decoded: HashMap<Name, ConstantInfo>,
    decoded_slots: HashSet<(usize, u32)>,
    stats: LoadStats,
}

impl LoadedEnv {
    /// The header.
    #[must_use]
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// The level the header imports at.
    #[must_use]
    pub fn global_level(&self) -> GlobalLevel {
        self.header.global_level()
    }

    /// Every loaded module in Lean's order (`env.header.modules`), with its
    /// effective flags; modules loaded for their IR only included.
    #[must_use]
    pub fn effective_modules(&self) -> &[EffectiveModule] {
        &self.modules
    }

    /// The number of constants in the view.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lookup.len()
    }

    /// Whether the view is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lookup.is_empty()
    }

    /// Whether the view has a constant (without decoding it).
    #[must_use]
    pub fn contains(&self, name: &Name) -> bool {
        self.lookup.contains_key(name)
    }

    /// The constants of the view (without decoding them).
    pub fn names(&self) -> impl Iterator<Item = &Name> {
        self.lookup.keys()
    }

    /// The constants decoded so far, by name.
    #[must_use]
    pub fn decoded(&self) -> &HashMap<Name, ConstantInfo> {
        &self.decoded
    }

    /// What has been decoded so far.
    #[must_use]
    pub fn stats(&self) -> LoadStats {
        self.stats
    }

    /// The files of the modules loaded with data, in Lean's order.
    pub fn modules(&self) -> impl Iterator<Item = &ModuleFile> {
        self.files.iter()
    }

    /// The effective flags of a loaded file (position in
    /// [`LoadedEnv::modules`]).
    ///
    /// # Errors
    /// A position out of range.
    pub fn file_module(&self, file: usize) -> LibraryResult<EffectiveModule> {
        self.file_module
            .get(file)
            .and_then(|&m| self.modules.get(m))
            .copied()
            .ok_or_else(|| LibraryError::NotFound(format!("loaded module {file}")))
    }

    /// The table level of a module's data part, for the environment's own
    /// extension entries (`setImportedEntries` of `mainModule?`).
    fn table_level(m: &EffectiveModule) -> DumpLevel {
        match m.data_part() {
            // a non-`module` file has one part, which is everything
            DataPart::Private | DataPart::Whole => DumpLevel::Private,
            DataPart::Exported | DataPart::IrOnly => DumpLevel::Exported,
        }
    }

    /// The table records of a loaded file at its data part: what Lean's
    /// extension states are built from (`setImportedEntries` of
    /// `mainModule?`, `src/Lean/Environment.lean:2852`): the private part's
    /// entries under `importAll`, else the exported part's.
    ///
    /// # Errors
    /// A malformed body.
    pub fn tables(&mut self, file: usize) -> LibraryResult<TableSet> {
        let level = Self::table_level(&self.file_module(file)?);
        self.tables_at(file, level)
    }

    /// The table records of a loaded file as the language server reads them
    /// (`serverData?`, `src/Lean/Environment.lean:2437-2446`, used at 2854-2862): the private
    /// part under `importAll`, the server part at the server level, else the
    /// exported part.
    ///
    /// # Errors
    /// A malformed body.
    pub fn server_tables(&mut self, file: usize) -> LibraryResult<TableSet> {
        let m = self.file_module(file)?;
        let level = if m.data_part() == DataPart::Whole || m.import_all {
            DumpLevel::Private
        } else if self.global_level() >= GlobalLevel::Server {
            DumpLevel::Server
        } else {
            DumpLevel::Exported
        };
        self.tables_at(file, level)
    }

    fn tables_at(&mut self, file: usize, level: DumpLevel) -> LibraryResult<TableSet> {
        let f = self
            .files
            .get_mut(file)
            .ok_or_else(|| LibraryError::NotFound(format!("loaded module {file}")))?;
        let loaded = f.body_loaded();
        let t = f.tables(level)?;
        if !loaded {
            self.stats.bodies_loaded += 1;
        }
        Ok(t)
    }

    fn note_body(&mut self, file: usize) {
        if self.files.get(file).is_some_and(|f| !f.body_loaded()) {
            self.stats.bodies_loaded += 1;
        }
    }

    /// The part of a row's own record (its copy, or the declaration record
    /// that holds it), in the file's pools, as a one-part record for the
    /// candidate, plus its source.
    fn own_part(&mut self, row: Row, name: &Name) -> LibraryResult<(CDecl, PartSource, DeclPart)> {
        self.note_body(row.file);
        let env_idx = self.files[row.file].head.env_idx;
        let c = self.files[row.file].head.consts[row.k].clone();
        let (decl, source) = match (c.copy, c.holder) {
            (Some(k), _) => (self.files[row.file].copy_record(k)?, PartSource::Copy(k)),
            (None, Some(h)) if h.env_idx == env_idx => {
                self.stats.decls_decoded += 1;
                (
                    self.files[row.file].decl_record(h.slot)?,
                    PartSource::Record(h.slot),
                )
            }
            _ => {
                return Err(LibraryError::Invalid(format!(
                    "{name}: the row of {} has neither its record nor a copy",
                    self.module_texts[row.file]
                )))
            }
        };
        let names = &self.file_names[row.file];
        let part = split_decl(&decl_rec(&decl))
            .into_iter()
            .find(|p| names.get(p.common().name as usize) == Some(name))
            .ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "{name}: not in its record in {}",
                    self.module_texts[row.file]
                ))
            })?;
        Ok((decl, source, part))
    }

    /// The form a row's data part gives its own part.
    fn row_form(&self, row: Row, part: &DeclPart) -> LibraryResult<ExportedForm> {
        let m = self.file_module(row.file)?;
        Ok(match m.data_part() {
            DataPart::Private | DataPart::Whole => ExportedForm::Same,
            DataPart::Exported => exported_form(
                part_shape(part),
                self.files[row.file].head.consts[row.k].vis.as_ref(),
            )?,
            DataPart::IrOnly => ExportedForm::Absent,
        })
    }

    /// What a row serves: its own part, derived for its data part
    /// ([`crate::exported::derive`]), as a record of the file's pools (a
    /// declaration record served as it is stays whole).
    fn row_served(
        &mut self,
        row: Row,
        name: &Name,
    ) -> LibraryResult<(PartSource, ExportedForm, CDecl)> {
        let (decl, source, part) = self.own_part(row, name)?;
        let form = self.row_form(row, &part)?;
        let derived = derive(&part, form).ok_or_else(|| {
            LibraryError::Invalid(format!(
                "{name}: in the view of {} by its head, absent by its record",
                self.module_texts[row.file]
            ))
        })?;
        let served = if form == ExportedForm::Same && matches!(source, PartSource::Record(_)) {
            decl
        } else {
            c_decl(&part_decl_rec(&derived)?)
        };
        Ok((source, form, served))
    }

    /// A served record of a file as a candidate: the named part in a store of
    /// its own.
    fn candidate_of(&mut self, file: usize, decl: &CDecl, name: &Name) -> LibraryResult<Candidate> {
        let (store, d) = self.files[file].record_store(decl, &self.meta)?;
        let part = split_decl(&decl_rec(&d))
            .into_iter()
            .find(|p| store.kernel_name(p.common().name) == Some(name))
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its served record")))?;
        Ok(Candidate { store, part })
    }

    /// The record the environment serves for a name (`None`: not in the
    /// view): the module's data part and Lean's `resolveImportedEntry`
    /// applied. [`LoadedEnv::find`] materializes exactly this record; the
    /// header gate hashes it.
    ///
    /// # Errors
    /// A malformed record, or two modules' parts that neither subsumes
    /// ([`LibraryError::Import`]).
    pub fn served_record(&mut self, name: &Name) -> LibraryResult<Option<ServedRecord>> {
        if let Some(s) = self.served.get(name) {
            return Ok(Some(s.clone()));
        }
        let Some(rows) = self.lookup.get(name).cloned() else {
            return Ok(None);
        };
        let first = rows
            .first()
            .copied()
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: no row")))?;
        let served = if rows.len() == 1 {
            let (source, form, decl) = self.row_served(first, name)?;
            ServedRecord {
                file: first.file,
                source,
                form,
                decl,
                candidates: 1,
            }
        } else {
            let mut cands = Vec::with_capacity(rows.len());
            let mut meta = Vec::with_capacity(rows.len());
            let mut mods = Vec::with_capacity(rows.len());
            for &r in &rows {
                let (source, form, decl) = self.row_served(r, name)?;
                cands.push(self.candidate_of(r.file, &decl, name)?);
                meta.push((r.file, source, form, decl));
                mods.push(self.module_texts[r.file].clone());
            }
            let mut find = |n: &Name| -> LibraryResult<Option<Candidate>> {
                // `privFind?`: the first declaration of a name in module order
                match self.lookup.get(n).and_then(|r| r.first()).copied() {
                    Some(r) => {
                        let (_, _, decl) = self.row_served(r, n)?;
                        Ok(Some(self.candidate_of(r.file, &decl, n)?))
                    }
                    None => Ok(None),
                }
            };
            let w = resolve_imported_entry(&cands, &mods, &mut find)?;
            self.stats.resolved_among_copies += 1;
            let (file, source, form, decl) = meta.swap_remove(w);
            ServedRecord {
                file,
                source,
                form,
                decl,
                candidates: rows.len(),
            }
        };
        self.served.insert(name.clone(), served.clone());
        Ok(Some(served))
    }

    /// The served record of a name in a store of its own, with the served
    /// part: what the header gate hashes.
    ///
    /// # Errors
    /// As [`LoadedEnv::served_record`].
    pub fn served_part(&mut self, name: &Name) -> LibraryResult<Option<(RecordStore, DeclPart)>> {
        let Some(s) = self.served_record(name)? else {
            return Ok(None);
        };
        let c = self.candidate_of(s.file, &s.decl, name)?;
        Ok(Some((c.store, c.part)))
    }

    /// The served record of a name materialized as it is (no kernel
    /// override), and whether its declaration slot has a kernel override:
    /// the header gate's check of [`LoadedEnv::find`].
    ///
    /// # Errors
    /// As [`LoadedEnv::served_record`], or what the materializer refuses.
    pub fn materialize_served(
        &mut self,
        name: &Name,
    ) -> LibraryResult<Option<(ConstantInfo, bool)>> {
        let Some(s) = self.served_record(name)? else {
            return Ok(None);
        };
        let cs = self.files[s.file].materialize_record(&s.decl, &self.meta)?;
        let ci = cs
            .into_iter()
            .find(|c| c.name() == name)
            .ok_or_else(|| LibraryError::Invalid(format!("{name}: not in its served record")))?;
        let overridden = match (s.source, s.form) {
            (PartSource::Record(_), ExportedForm::Same) => {
                let names = &self.file_names[s.file];
                self.files[s.file]
                    .overrides()?
                    .iter()
                    .any(|o| names.get(o.name as usize) == Some(name))
            }
            _ => false,
        };
        Ok(Some((ci, overridden)))
    }

    /// Look a constant up, decoding it at the first lookup: the materialized
    /// [`LoadedEnv::served_record`] (a declaration record served as it is
    /// goes through [`ModuleFile::decode_decl`], so the kernel's own form of
    /// an inductive type, a recursor or a quotient primitive is served: the
    /// overrides of [`crate::build`]).
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn find(&mut self, name: &Name) -> LibraryResult<Option<&ConstantInfo>> {
        if !self.decoded.contains_key(name) {
            let Some(s) = self.served_record(name)? else {
                return Ok(None);
            };
            match (s.source, s.form) {
                (PartSource::Record(slot), ExportedForm::Same) => {
                    self.decode_slot(s.file, slot)?;
                }
                _ => {
                    let cs = self.files[s.file].materialize_record(&s.decl, &self.meta)?;
                    let ci = cs.into_iter().find(|c| c.name() == name).ok_or_else(|| {
                        LibraryError::Invalid(format!("{name}: not in its served record"))
                    })?;
                    self.stats.constants_decoded += 1;
                    self.decoded.insert(name.clone(), ci);
                }
            }
        }
        Ok(self.decoded.get(name))
    }

    /// Whether a constant of a decoded slot is served from that slot as it is.
    fn served_from(&mut self, name: &Name, file: usize, slot: u32) -> LibraryResult<bool> {
        if !self.lookup.contains_key(name) {
            return Ok(false);
        }
        Ok(self.served_record(name)?.is_some_and(|s| {
            s.file == file && s.source == PartSource::Record(slot) && s.form == ExportedForm::Same
        }))
    }

    fn decode_slot(&mut self, file: usize, slot: u32) -> LibraryResult<()> {
        if !self.decoded_slots.insert((file, slot)) {
            return Ok(());
        }
        self.note_body(file);
        let constants = self.files[file].decode_decl(slot, &self.meta)?;
        self.stats.decls_decoded += 1;
        self.install(file, slot, constants)
    }

    fn install(
        &mut self,
        file: usize,
        slot: u32,
        constants: Vec<ConstantInfo>,
    ) -> LibraryResult<()> {
        for ci in constants {
            let name = ci.name().clone();
            if self.served_from(&name, file, slot)? {
                self.stats.constants_decoded += 1;
                self.decoded.insert(name, ci);
            }
        }
        Ok(())
    }

    /// Decode every constant of the view: the declaration records served as
    /// they are a whole module at a time (the module's records shared across
    /// its declarations), the others one by one.
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn decode_all(&mut self) -> LibraryResult<()> {
        for f in 0..self.files.len() {
            let n = self.files[f].head.decls.len();
            if (0..n).all(|s| self.decoded_slots.contains(&(f, s as u32))) {
                continue;
            }
            self.note_body(f);
            let per_slot = self.files[f].decode_all(&self.meta)?;
            for (s, constants) in per_slot.into_iter().enumerate() {
                let slot = s as u32;
                if self.decoded_slots.insert((f, slot)) {
                    self.stats.decls_decoded += 1;
                    self.install(f, slot, constants)?;
                }
            }
        }
        let mut rest: Vec<Name> = self
            .lookup
            .keys()
            .filter(|n| !self.decoded.contains_key(*n))
            .cloned()
            .collect();
        rest.sort_by_key(ToString::to_string);
        for n in rest {
            if self.find(&n)?.is_none() {
                return Err(LibraryError::Invalid(format!("{n}: listed but not found")));
            }
        }
        Ok(())
    }

    /// Every constant of the view, decoded (see [`LoadedEnv::decode_all`]).
    ///
    /// # Errors
    /// As [`LoadedEnv::decode_all`].
    pub fn constants(&mut self) -> LibraryResult<&HashMap<Name, ConstantInfo>> {
        self.decode_all()?;
        Ok(&self.decoded)
    }

    /// The view as a kernel environment, installed without checking (the
    /// cache is trusted under its pin, plan D7): the constants of declaration
    /// records in the export's declaration order, then the others (served
    /// from a module's own copy or as an axiom) in module order. The
    /// quotient primitives are installed through `Environment::add_quot`, as
    /// the replay does.
    ///
    /// # Errors
    /// As [`LoadedEnv::decode_all`], or what the environment refuses.
    pub fn to_environment(&mut self) -> LibraryResult<Environment> {
        self.decode_all()?;
        let mut order: Vec<(u64, Vec<Name>)> = Vec::new();
        let mut placed: HashSet<Name> = HashSet::new();
        for (f, file) in self.files.iter().enumerate() {
            for (slot, d) in file.head.decls.iter().enumerate() {
                let names: Vec<Name> = d
                    .names
                    .iter()
                    .filter_map(|&n| self.file_names[f].get(n as usize).cloned())
                    .filter(|n| {
                        self.served.get(n).is_some_and(|s| {
                            s.file == f
                                && s.source == PartSource::Record(slot as u32)
                                && s.form == ExportedForm::Same
                        })
                    })
                    .collect();
                placed.extend(names.iter().cloned());
                order.push((u64::from(d.seq), names));
            }
        }
        let mut rest: Vec<(usize, usize, Name)> = self
            .lookup
            .iter()
            .filter(|(n, _)| !placed.contains(*n))
            .filter_map(|(n, rows)| rows.first().map(|r| (r.file, r.k, n.clone())))
            .collect();
        rest.sort_by_key(|a| (a.0, a.1));
        for (_, _, n) in rest {
            order.push((u64::MAX, vec![n]));
        }
        order.sort_by_key(|(seq, _)| *seq);
        let mut env = Environment::new();
        for (_, names) in order {
            let mut batch = Vec::new();
            for n in names {
                let Some(ci) = self.decoded.get(&n) else {
                    continue;
                };
                if ci.is_quotient() {
                    if !env.quot_initialized() {
                        env.add_quot()
                            .map_err(|e| LibraryError::Invalid(format!("add_quot: {e}")))?;
                    }
                } else {
                    batch.push(ci.clone());
                }
            }
            if !batch.is_empty() {
                env.add_constants(batch)
                    .map_err(|e| LibraryError::Invalid(format!("add_constants: {e}")))?;
            }
        }
        Ok(env)
    }
}

/// The record of a one-constant part (an axiom, a definition, a theorem, an
/// opaque constant or a quotient primitive).
///
/// # Errors
/// A part of an inductive record.
pub fn part_decl_rec(p: &DeclPart) -> LibraryResult<DeclRec> {
    Ok(match p {
        DeclPart::Axiom(c, u) => DeclRec::Axiom {
            common: c.clone(),
            is_unsafe: *u,
        },
        DeclPart::Defn(d) => DeclRec::Defn(d.clone()),
        DeclPart::Thm(d) => DeclRec::Thm(d.clone()),
        DeclPart::Opaque(d) => DeclRec::Opaque(d.clone()),
        DeclPart::Quot(c, k) => DeclRec::Quot {
            common: c.clone(),
            kind: *k,
        },
        DeclPart::Induct(_) | DeclPart::Ctor(_) | DeclPart::Rec(_) => {
            return Err(LibraryError::Invalid(
                "a part of an inductive record is not a record of its own".into(),
            ))
        }
    })
}
