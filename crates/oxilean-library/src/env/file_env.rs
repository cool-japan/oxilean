//! One file's environment: Lean's `SMap` of constants
//! (`src/Lean/Data/SMap.lean:36-41`: `map₁`, the imported constants, a map
//! built once; `map₂`, the file's own, a persistent map), as
//! `Kernel.Environment.constants` uses it (`src/Lean/Environment.lean:223`).
//!
//! `map₁` is the shared [`HeaderBase`] of the file's header; `map₂` is a
//! persistent hash map (`imbl::HashMap`), so cloning a [`FileEnv`] (once per
//! command, per tactic block, per `try`) costs the same whatever the file
//! has declared. The overlay is only looked up, never iterated for an
//! output, so its iteration order is not Lean's `PersistentHashMap`'s and
//! need not be.

use std::borrow::Cow;
use std::sync::Arc;

use oxilean_kernel::literals::{concerns, Declarations};
use oxilean_kernel::{
    Checked, ConstantInfo, EnvError, KernelEnv, KernelEnvMut, LiteralFacts, Name,
};

use super::base::{EnvPlant, HeaderBase};
use super::literals::PrivateForms;

/// One file's environment: the constants of its header and its own.
///
/// It implements the kernel's [`KernelEnv`] (the checker reads through it)
/// and [`KernelEnvMut`] (checked constants go into the overlay).
#[derive(Debug, Clone)]
pub struct FileEnv {
    base: Arc<HeaderBase>,
    overlay: imbl::HashMap<Name, Arc<ConstantInfo>>,
    quot_initialized: bool,
    /// What the literals stand on, once the file itself has declared a
    /// constant they can stand on or an operation on them (`Init`'s first
    /// modules do); the header's until then.
    literal_facts: Option<Arc<LiteralFacts>>,
}

/// The constants the judgement on literals reads: the file's own, then those
/// of the header as their modules declare them.
struct OwnThenHeader<'e> {
    overlay: &'e imbl::HashMap<Name, Arc<ConstantInfo>>,
    header: PrivateForms<'e>,
}

impl Declarations for OwnThenHeader<'_> {
    fn constant(&self, name: &Name) -> Option<Cow<'_, ConstantInfo>> {
        match self.overlay.get(name) {
            Some(ci) => Some(Cow::Borrowed(&**ci)),
            None => self.header.constant(name),
        }
    }
}

// A file's environment moves between the threads of a language server.
const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<FileEnv>();
};

impl FileEnv {
    /// The environment of a file right after its header: the base's
    /// constants and no own one.
    #[must_use]
    pub fn new(base: Arc<HeaderBase>) -> Self {
        let quot_initialized = base.quot_initialized();
        Self {
            base,
            overlay: imbl::HashMap::new(),
            quot_initialized,
            literal_facts: None,
        }
    }

    /// The environment of a file without imports: no constant at all.
    #[must_use]
    pub fn empty() -> Self {
        Self::new(Arc::new(HeaderBase::empty()))
    }

    /// The header's constants.
    #[must_use]
    pub fn base(&self) -> &Arc<HeaderBase> {
        &self.base
    }

    /// The number of constants the file itself declared.
    #[must_use]
    pub fn local_len(&self) -> usize {
        self.overlay.len()
    }

    /// Whether the file itself declared `name` (Lean's `SMap.find?'` on
    /// `map₂` only).
    #[must_use]
    pub fn is_local(&self, name: &Name) -> bool {
        self.overlay.contains_key(name)
    }

    /// A clone that copies the overlay entry by entry instead of sharing it:
    /// the planted fault of gate G-K2-CLONE (what a file environment without
    /// a persistent map would cost). Never used outside that gate's test.
    #[doc(hidden)]
    #[must_use]
    pub fn clone_rebuilding_overlay(&self) -> Self {
        let mut overlay = imbl::HashMap::new();
        for (name, ci) in &self.overlay {
            overlay.insert(name.clone(), Arc::new((**ci).clone()));
        }
        Self {
            base: Arc::clone(&self.base),
            overlay,
            quot_initialized: self.quot_initialized,
            literal_facts: self.literal_facts.clone(),
        }
    }
}

impl KernelEnv for FileEnv {
    /// Lean's `SMap.find?` (`src/Lean/Data/SMap.lean:60-62`), in the order
    /// `Environment.find?` gives a kernel lookup: the file's own constants,
    /// then the imported ones (Lean's kept copy of a name several modules
    /// declare, else the name's one declaration), decoded at this lookup if
    /// it is their first.
    fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        match self.overlay.get(name) {
            Some(ci) => Some(&**ci),
            None => self.base.find(name),
        }
    }

    fn quot_initialized(&self) -> bool {
        self.quot_initialized
    }

    /// The first decode failure a lookup of the base met (K2.b), by this
    /// file's environment or another over the same base: the checker reports
    /// it in place of an unknown constant, and accepts nothing any more.
    fn storage_failure(&self) -> Option<String> {
        self.base.storage_failure().map(str::to_string)
    }

    fn literal_facts(&self) -> &LiteralFacts {
        match &self.literal_facts {
            Some(own) => own,
            None => self.base.literal_facts(),
        }
    }

    /// Whether `name` is declared, without decoding it.
    fn contains(&self, name: &Name) -> bool {
        self.overlay.contains_key(name) || self.base.contains(name)
    }
}

impl KernelEnvMut for FileEnv {
    /// Lean `environment::add_core` (`src/kernel/environment.cpp:148`) into
    /// `map₂`: all the constants or none. A name the base or the overlay
    /// holds, or one that occurs twice in `c`, refuses the group (the
    /// kernel's `check_name`, `src/kernel/environment.cpp:106-109`).
    fn add_checked(&mut self, c: Checked) -> Result<(), EnvError> {
        let mut constants = c.into_constants();
        if self.base.plant() == EnvPlant::DropConstructor {
            // planted fault of G-K2-REPLAY
            if let Some(k) = constants.iter().position(ConstantInfo::is_constructor) {
                constants.remove(k);
            }
        }
        for (i, ci) in constants.iter().enumerate() {
            let name = ci.name();
            if self.contains(name) || constants[..i].iter().any(|earlier| earlier.name() == name) {
                return Err(EnvError::DuplicateDeclaration(name.clone()));
            }
        }
        let concerned: Vec<Name> = constants
            .iter()
            .map(ConstantInfo::name)
            .filter(|name| concerns(name))
            .cloned()
            .collect();
        for ci in constants {
            self.overlay.insert(ci.name().clone(), Arc::new(ci));
        }
        if !concerned.is_empty() {
            let mut facts = self.literal_facts().clone();
            facts.declared(
                &concerned,
                &OwnThenHeader {
                    overlay: &self.overlay,
                    header: PrivateForms::new(&self.base),
                },
            );
            self.literal_facts = Some(Arc::new(facts));
        }
        Ok(())
    }

    fn mark_quot_initialized(&mut self) {
        self.quot_initialized = true;
    }
}
