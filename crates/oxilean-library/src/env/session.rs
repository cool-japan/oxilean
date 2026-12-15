//! The libraries of a process and what its files share (wave E1, decision
//! K2.b): one [`LibrarySession`] per CLI run, language server or wasm host.
//!
//! A session holds the opened caches, lowest library first (`Init`, then
//! `Std` over it, ...). Over their union it is the module graph Lean's
//! header processing walks ([`crate::closure::import_closure`], the port of
//! `importModulesCore`): a module is found by its **name**, in whichever
//! library has it; nothing of one library names a slot of another (plan A9).
//!
//! Two things are shared, both weakly (they are freed with their last user):
//!
//! * the parts, by `(module name, part kind)`: two headers that load the
//!   same part of a module hold the same [`ModulePart`], validated once and
//!   decoded once;
//! * the bases, by import closure: two files whose headers give the same
//!   modules with the same flags at the same level hold the same
//!   [`HeaderBase`].

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use crate::cache::module::{CComp, CImport};
use crate::closure::{
    import_closure, ClosurePlant, EffectiveModule, GlobalLevel, Header, ModuleGraph,
};
use crate::error::{LibraryError, LibraryResult};
use crate::loader::{module_text, Library, LoadedEnv};

use super::base::{EnvPlant, HeaderBase, ModuleFlags};
use super::file_env::FileEnv;
use super::part::{ModuleName, ModulePart, PartKind};

/// What identifies a base: the level the header imports at, whether it has
/// an import, and its import closure (each module's slot in the session and
/// its effective flags, in Lean's module order). Two header texts with the
/// same closure share a base.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HeaderKey {
    level: GlobalLevel,
    has_imports: bool,
    modules: Vec<(usize, ModuleFlags)>,
}

impl HeaderKey {
    fn of(header: &Header, modules: &[EffectiveModule]) -> Self {
        Self {
            level: header.global_level(),
            has_imports: !header.imports.is_empty(),
            modules: modules
                .iter()
                .map(|m| (m.slot, ModuleFlags::of(m)))
                .collect(),
        }
    }
}

/// The libraries of a process: see the module documentation.
#[derive(Debug)]
pub struct LibrarySession {
    /// The opened caches, lowest library first.
    sources: Vec<Arc<Library>>,
    /// The session slot of each library's first module (a module's session
    /// slot is its library's offset plus its slot in that library).
    offsets: Vec<usize>,
    /// The session slot of every module, by name.
    slot_of_module: HashMap<ModuleName, usize>,
    bases: Mutex<HashMap<HeaderKey, Weak<HeaderBase>>>,
    parts: Mutex<HashMap<(ModuleName, PartKind), Weak<ModulePart>>>,
    keep_files: bool,
    plant: EnvPlant,
}

const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<LibrarySession>();
};

fn locked<'a, T>(m: &'a Mutex<T>, what: &str) -> LibraryResult<MutexGuard<'a, T>> {
    m.lock()
        .map_err(|_| LibraryError::Invalid(format!("a panic left the session's {what} unusable")))
}

/// Every base of a library over bases is one of the libraries below it in
/// the session, opened under the pin the library was built over (wave E0
/// decision D2.5: "each base's pin checked").
fn check_bases(lib: &Library, below: &[Arc<Library>]) -> LibraryResult<()> {
    let Some(layer) = lib.layer() else {
        return Ok(());
    };
    let own = module_text(&lib.index().root_module);
    for b in &layer.bases {
        let root = module_text(&b.root_module);
        let Some(base) = below
            .iter()
            .find(|l| l.index().root_module == b.root_module)
        else {
            return Err(LibraryError::Invalid(format!(
                "library {own} was built over {root} (pin {}), which is not a library below it \
                 in the session",
                b.pin
            )));
        };
        if base.pin() != b.pin {
            return Err(LibraryError::Invalid(format!(
                "library {own} was built over {root} under the pin {}, the session's {root} has \
                 the pin {}",
                b.pin,
                base.pin()
            )));
        }
    }
    Ok(())
}

impl LibrarySession {
    /// A session over opened caches, lowest library first.
    ///
    /// # Errors
    /// A module that two of the libraries have (a module belongs to one
    /// library); a library over bases ([`Library::layer`]) one of whose
    /// bases is not an earlier library of the session under the pin the
    /// library was built over.
    pub fn new(sources: Vec<Arc<Library>>) -> LibraryResult<Self> {
        Self::planted(sources, EnvPlant::None)
    }

    /// [`LibrarySession::new`] with a planted fault (the tests of the K2
    /// gates).
    ///
    /// # Errors
    /// As [`LibrarySession::new`].
    pub fn planted(sources: Vec<Arc<Library>>, plant: EnvPlant) -> LibraryResult<Self> {
        let mut offsets = Vec::with_capacity(sources.len());
        let mut slot_of_module = HashMap::new();
        let mut next = 0usize;
        for (k, lib) in sources.iter().enumerate() {
            check_bases(lib, &sources[..k])?;
            offsets.push(next);
            for (k, m) in lib.index().modules.iter().enumerate() {
                if slot_of_module.insert(m.module.clone(), next + k).is_some() {
                    return Err(LibraryError::Invalid(format!(
                        "module {} is in two libraries of the session",
                        module_text(&m.module)
                    )));
                }
            }
            next += lib.index().modules.len();
        }
        Ok(Self {
            sources,
            offsets,
            slot_of_module,
            bases: Mutex::new(HashMap::new()),
            parts: Mutex::new(HashMap::new()),
            keep_files: false,
            plant,
        })
    }

    /// A session over one cache directory, opened under `pin` (or under the
    /// `library.pin` file beside its index).
    ///
    /// # Errors
    /// As [`Library::open`].
    pub fn open(dir: &Path, pin: Option<&str>) -> LibraryResult<Self> {
        Self::new(vec![Arc::new(Library::open(dir, pin)?)])
    }

    /// Whether a part keeps its module file open (and, once a lookup loaded
    /// it, its decompressed body) for its lifetime, as E0's loader did.
    /// Default `false`: a part drops its file after validation and when all
    /// of its constants are decoded, and reads it again when a later lookup
    /// needs it. `true` trades memory for the second decompression.
    #[must_use]
    pub fn keeping_files(mut self, keep: bool) -> Self {
        self.keep_files = keep;
        self
    }

    /// The opened caches, lowest library first.
    #[must_use]
    pub fn libraries(&self) -> &[Arc<Library>] {
        &self.sources
    }

    /// The name of the module at a session slot (a slot of
    /// [`LibrarySession::closure`]).
    #[must_use]
    pub fn module_name(&self, slot: usize) -> Option<&[CComp]> {
        let (lib, local) = self.locate(slot)?;
        lib.index().modules.get(local).map(|m| m.module.as_slice())
    }

    /// The library and the slot in it of a session slot.
    fn locate(&self, slot: usize) -> Option<(&Library, usize)> {
        let k = self
            .offsets
            .partition_point(|&o| o <= slot)
            .checked_sub(1)?;
        let lib = self.sources.get(k)?;
        let local = slot - self.offsets[k];
        (local < lib.index().modules.len()).then_some((&**lib, local))
    }

    /// The import closure of a header over the session's libraries, in
    /// Lean's module order; a module's `slot` is its session slot.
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

    /// The shared part of a module of a closure, opened at its first use.
    fn part(&self, m: &EffectiveModule) -> LibraryResult<Arc<ModulePart>> {
        let (lib, local) = self
            .locate(m.slot)
            .ok_or_else(|| LibraryError::NotFound(format!("module slot {}", m.slot)))?;
        let entry = lib
            .index()
            .modules
            .get(local)
            .ok_or_else(|| LibraryError::NotFound(format!("module slot {}", m.slot)))?;
        let kind = m.data_part();
        // planted fault of G-K2-SHARE: one part per module name, whatever
        // part the header loads
        let key_kind = if self.plant == EnvPlant::PartsByNameOnly {
            PartKind::Whole
        } else {
            kind
        };
        let key = (entry.module.clone(), key_kind);
        let mut parts = locked(&self.parts, "part table")?;
        if let Some(p) = parts.get(&key).and_then(Weak::upgrade) {
            return Ok(p);
        }
        let part = Arc::new(ModulePart::open(
            Arc::clone(lib.source()),
            entry,
            kind,
            &lib.meta(),
            self.keep_files,
        )?);
        parts.insert(key, Arc::downgrade(&part));
        Ok(part)
    }

    fn parts_of(&self, modules: &[EffectiveModule]) -> LibraryResult<Vec<Arc<ModulePart>>> {
        let parts = modules
            .iter()
            .map(|m| self.part(m))
            .collect::<LibraryResult<Vec<_>>>()?;
        // forget the parts nothing holds any more
        locked(&self.parts, "part table")?.retain(|_, w| w.strong_count() > 0);
        Ok(parts)
    }

    /// What Lean's header processing gives `header`, as E0's lazy loader
    /// serves it ([`LoadedEnv`]: nothing validated, a constant decoded at its
    /// lookup), over the session's shared parts.
    /// [`LoadedEnv::into_header_base`] makes a base of it.
    ///
    /// # Errors
    /// As [`LibrarySession::closure`], or an unreadable or malformed module
    /// file.
    pub fn load(&self, header: &Header) -> LibraryResult<LoadedEnv> {
        self.load_with(header, ClosurePlant::None)
    }

    /// [`LibrarySession::load`] with a planted closure fault.
    ///
    /// # Errors
    /// As [`LibrarySession::load`].
    pub fn load_with(&self, header: &Header, plant: ClosurePlant) -> LibraryResult<LoadedEnv> {
        let modules = self.closure(header, plant)?;
        let parts = self.parts_of(&modules)?;
        Ok(LoadedEnv::assemble(header.clone(), modules, parts))
    }

    /// The base of a header: Lean's imported constants for it (`map₁`),
    /// every part validated, every name several modules declare resolved.
    /// Files whose headers have the same import closure get the same base.
    ///
    /// # Errors
    /// As [`LibrarySession::closure`]; a module file that does not validate
    /// (with that cause); [`LibraryError::Import`] for two copies of a name
    /// neither of which subsumes the other.
    pub fn header_base(&self, header: &Header) -> LibraryResult<Arc<HeaderBase>> {
        let modules = self.closure(header, ClosurePlant::None)?;
        let key = HeaderKey::of(header, &modules);
        if let Some(b) = locked(&self.bases, "base table")?
            .get(&key)
            .and_then(Weak::upgrade)
        {
            return Ok(b);
        }
        let parts = self.parts_of(&modules)?;
        let base = Arc::new(HeaderBase::build(
            key.level,
            key.has_imports,
            parts
                .into_iter()
                .zip(modules.iter().map(ModuleFlags::of))
                .collect(),
            self.plant,
        )?);
        let mut bases = locked(&self.bases, "base table")?;
        bases.retain(|_, w| w.strong_count() > 0);
        // two files that raced for the same header share the first base
        if let Some(b) = bases.get(&key).and_then(Weak::upgrade) {
            return Ok(b);
        }
        bases.insert(key, Arc::downgrade(&base));
        Ok(base)
    }

    /// The environment of a file right after its header.
    ///
    /// # Errors
    /// As [`LibrarySession::header_base`].
    pub fn file_env(&self, header: &Header) -> LibraryResult<FileEnv> {
        Ok(FileEnv::new(self.header_base(header)?))
    }

    /// The number of parts and of bases the session shares right now.
    ///
    /// # Errors
    /// A session a panic left unusable.
    pub fn shared_counts(&self) -> LibraryResult<(usize, usize)> {
        let parts = locked(&self.parts, "part table")?
            .values()
            .filter(|w| w.strong_count() > 0)
            .count();
        let bases = locked(&self.bases, "base table")?
            .values()
            .filter(|w| w.strong_count() > 0)
            .count();
        Ok((parts, bases))
    }
}

/// The union of the session's libraries as the graph `importModulesCore`
/// walks: a module is found by name.
impl ModuleGraph for LibrarySession {
    fn slot(&self, module: &[CComp]) -> Option<usize> {
        self.slot_of_module.get(module).copied()
    }
    fn imports(&self, slot: usize) -> &[CImport] {
        self.locate(slot)
            .and_then(|(lib, local)| lib.index().modules.get(local))
            .map_or(&[][..], |m| m.imports.as_slice())
    }
    fn is_module(&self, slot: usize) -> bool {
        self.locate(slot)
            .and_then(|(lib, local)| lib.index().modules.get(local))
            .is_some_and(|m| m.is_module)
    }
}
