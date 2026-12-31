//! What the kernel checker asks of an environment, separated from where the
//! constants live (wave E1, decision K2.b).
//!
//! Lean's kernel reads its environment through a small surface
//! (`src/kernel/environment.h:59-103`): `find`, `is_quot_initialized`, and
//! for insertion `add_core` and `mark_quot_initialized`. [`KernelEnv`] is that
//! read surface, object-safe, so the checker holds a `&dyn KernelEnv`;
//! [`KernelEnvMut`] is the insertion surface, which only accepts constants
//! that passed the checker ([`Checked`]). The kernel's own [`Environment`]
//! implements both (the builtin environment and the replay's environment);
//! the library's layered environment (`oxilean-library`, `FileEnv`) is the
//! other implementation. [`Extending`] is the kernel-local overlay on which
//! the port of Lean's inductive construction adds the types and
//! constructors of a block before it checks the next part, as Lean's
//! `add_inductive_fn` does on its own copy of the environment.

use std::collections::HashMap;

use super::types::{EnvError, Environment};
use crate::declaration::{
    instantiate_level_params, ConstantInfo, ConstructorVal, InductiveVal, QuotVal, RecursorVal,
};
use crate::error::KernelError;
use crate::literals::LiteralFacts;
use crate::reduce::ReducibilityHint;
use crate::{Expr, Level, Name};

/// What Lean's kernel asks of its environment (`src/kernel/environment.h:59-103`).
///
/// [`KernelEnv::find`], [`KernelEnv::quot_initialized`] and
/// [`KernelEnv::literal_facts`] are required; every other lookup is provided
/// on top of `find`, so all implementations answer them alike.
pub trait KernelEnv {
    /// Lean `environment::find` (`src/kernel/environment.cpp:73`).
    fn find(&self, name: &Name) -> Option<&ConstantInfo>;
    /// Lean `environment::is_quot_initialized` (`src/kernel/environment.cpp:65`).
    fn quot_initialized(&self) -> bool;
    /// OxiLean only: what the literals stand on in this environment, and
    /// which of its operations are computed on them. Lean's kernel goes by the
    /// names (`src/kernel/type_checker.cpp`, `reduce_nat`); this one by the
    /// declarations, and only by this answer.
    ///
    /// It has no default, and no value says more than the declarations it was
    /// made from: [`LiteralFacts::none`] for an environment that does not
    /// look, a value an environment keeps and tells of every constant it adds
    /// ([`LiteralFacts::declared`]), or [`LiteralFacts::judge`] of constants
    /// that are all there. It must be the facts of THIS environment, as `find`
    /// must find its constants.
    fn literal_facts(&self) -> &LiteralFacts;
    /// OxiLean only: the first storage failure this environment met while
    /// serving a [`KernelEnv::find`] (a lazily decoded body that failed after
    /// validation, `oxilean-library`'s `FileEnv`). `None` for every in-memory
    /// environment. Lean has no such state because it loads imports eagerly;
    /// `find` itself stays Lean-shaped (`Option`).
    ///
    /// An implementation records the failure BEFORE `find` answers `None`,
    /// and keeps it for good, also when the same lookup would succeed later:
    /// some question of the kernel may have read that `None` as "not
    /// declared" and granted something on it (a field that does not unfold is
    /// "not recursive", a name that is not found is "not unsafe"). The kernel
    /// therefore accepts nothing over an environment with a storage failure
    /// ([`refuse_storage_failure`], the last question of [`crate::check::check()`],
    /// [`crate::inductive::lean::add_inductive()`] and
    /// [`crate::env::quot_lean::quot_constants`]), and names it in place of
    /// an unknown constant ([`unknown_constant`]). A caller that decides
    /// something with a [`crate::TypeChecker`] of its own asks it too.
    fn storage_failure(&self) -> Option<String> {
        None
    }
    /// Whether `name` is declared.
    fn contains(&self, name: &Name) -> bool {
        self.find(name).is_some()
    }
    /// A definition's (or theorem's, or opaque constant's) value and its
    /// reducibility hint.
    fn get_defn(&self, name: &Name) -> Option<(Expr, ReducibilityHint)> {
        let ci = self.find(name)?;
        let val = ci.value()?;
        Some((val.clone(), ci.reducibility_hint()))
    }
    /// Whether `name` is an inductive type.
    fn is_inductive(&self, name: &Name) -> bool {
        self.find(name).is_some_and(ConstantInfo::is_inductive)
    }
    /// Whether `name` is a constructor.
    fn is_constructor(&self, name: &Name) -> bool {
        self.find(name).is_some_and(ConstantInfo::is_constructor)
    }
    /// Whether `name` is a recursor.
    fn is_recursor(&self, name: &Name) -> bool {
        self.find(name).is_some_and(ConstantInfo::is_recursor)
    }
    /// Whether `name` is one of the quotient primitives.
    fn is_quotient(&self, name: &Name) -> bool {
        self.find(name).is_some_and(ConstantInfo::is_quotient)
    }
    /// Whether `name` is a structure-like inductive type.
    fn is_structure_like(&self, name: &Name) -> bool {
        self.find(name).is_some_and(ConstantInfo::is_structure_like)
    }
    /// The inductive type `name`.
    fn get_inductive_val(&self, name: &Name) -> Option<&InductiveVal> {
        self.find(name).and_then(ConstantInfo::to_inductive_val)
    }
    /// The constructor `name`.
    fn get_constructor_val(&self, name: &Name) -> Option<&ConstructorVal> {
        self.find(name).and_then(ConstantInfo::to_constructor_val)
    }
    /// The recursor `name`.
    fn get_recursor_val(&self, name: &Name) -> Option<&RecursorVal> {
        self.find(name).and_then(ConstantInfo::to_recursor_val)
    }
    /// The quotient primitive `name`.
    fn get_quotient_val(&self, name: &Name) -> Option<&QuotVal> {
        self.find(name).and_then(ConstantInfo::to_quotient_val)
    }
    /// The type of the constant `name`.
    fn get_type(&self, name: &Name) -> Option<&Expr> {
        self.find(name).map(ConstantInfo::ty)
    }
    /// The universe parameters of the constant `name`.
    fn get_level_params(&self, name: &Name) -> Option<&[Name]> {
        self.find(name).map(ConstantInfo::level_params)
    }
    /// The type of the constant `name` with its universe parameters replaced
    /// by `levels` (unchanged when either list is empty).
    fn instantiate_const_type(&self, name: &Name, levels: &[Level]) -> Option<Expr> {
        let ci = self.find(name)?;
        let params = ci.level_params();
        if params.is_empty() || levels.is_empty() {
            return Some(ci.ty().clone());
        }
        Some(instantiate_level_params(ci.ty(), params, levels))
    }
}

/// The error the checker gives for a constant `env` does not declare: the
/// environment's storage failure when it has one (so the user sees the
/// corruption, not a missing name; K2.b), else Lean's unknown constant
/// (`type_checker.cpp` `infer_constant` through `environment::get`).
///
/// The storage cause travels as `KernelError::Other` until wave E1's step S6
/// gives it a variant of its own (a new variant now would break exhaustive
/// matches on `KernelError` outside the kernel).
#[must_use]
pub fn unknown_constant(env: &dyn KernelEnv, name: &Name) -> KernelError {
    match refuse_storage_failure(env) {
        Err(cause) => cause,
        Ok(()) => KernelError::UnknownConstant(name.clone()),
    }
}

/// Refuse when `env` has met a storage failure ([`KernelEnv::storage_failure`]).
///
/// Asked before a declaration is accepted, after the last lookup made for it:
/// with a failure present, a lookup of this declaration or of an earlier one
/// answered "not declared" for a constant that is declared, and what was
/// concluded from that is not known. The error is not a verdict on the
/// declaration.
///
/// # Errors
/// [`KernelError::Other`] with the environment's cause.
#[allow(clippy::result_large_err)]
pub fn refuse_storage_failure(env: &dyn KernelEnv) -> Result<(), KernelError> {
    match env.storage_failure() {
        Some(cause) => Err(KernelError::Other(format!(
            "environment storage failure: {cause}"
        ))),
        None => Ok(()),
    }
}

/// The last question of a check against `env`: refuse to accept when the
/// budget is spent ([`crate::fuel::is_spent`]) or a constant of `env` could
/// not be read. The entry points that take an in-memory [`Environment`], which
/// has no storage to fail, ask the budget alone.
#[allow(clippy::result_large_err)]
pub(crate) fn refuse_if_unfinished(env: &dyn KernelEnv) -> Result<(), KernelError> {
    crate::fuel::refuse_if_spent()?;
    refuse_storage_failure(env)
}

/// Insertion of checked constants: Lean `environment::add_core`
/// (`src/kernel/environment.cpp:148`) and `environment::mark_quot_initialized`
/// (`:69`).
pub trait KernelEnvMut: KernelEnv {
    /// Add the constants of `c`, all of them or none: a name this environment
    /// already declares, or one that occurs twice in `c`, refuses the whole
    /// value and leaves the environment as it was.
    fn add_checked(&mut self, c: Checked) -> Result<(), EnvError>;
    /// Record that the quotient primitives are installed.
    fn mark_quot_initialized(&mut self);
}

/// Constants that passed the kernel checker against some `&dyn KernelEnv`.
/// Only the kernel builds one (the constructor is `pub(crate)`); every crate
/// can read it and hand it to a [`KernelEnvMut`].
#[derive(Clone, Debug)]
pub struct Checked {
    constants: Vec<ConstantInfo>,
}

impl Checked {
    /// Wrap constants the kernel has checked or constructed itself.
    pub(crate) fn new(constants: Vec<ConstantInfo>) -> Self {
        Self { constants }
    }
    /// The checked constants, in the order they are to be added.
    #[must_use]
    pub fn constants(&self) -> &[ConstantInfo] {
        &self.constants
    }
    /// The checked constants, by value.
    #[must_use]
    pub fn into_constants(self) -> Vec<ConstantInfo> {
        self.constants
    }
}

impl KernelEnv for Environment {
    // Each method names the inherent one by its path: inherent methods take
    // precedence over this trait's, so these never call themselves.
    fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        Environment::find(self, name)
    }
    fn quot_initialized(&self) -> bool {
        Environment::quot_initialized(self)
    }
    fn literal_facts(&self) -> &LiteralFacts {
        Environment::literal_facts(self)
    }
    fn contains(&self, name: &Name) -> bool {
        Environment::contains(self, name)
    }
}

impl KernelEnvMut for Environment {
    fn add_checked(&mut self, c: Checked) -> Result<(), EnvError> {
        self.insert_checked(c.into_constants())
    }
    fn mark_quot_initialized(&mut self) {
        self.set_quot_initialized();
    }
}

/// A kernel-local overlay over a base environment: the constants added to it
/// first, then the base. The port of Lean's `add_inductive_fn`
/// (`src/kernel/inductive.cpp`), which works on its own copy `m_env` and calls
/// `add_core` for the types and then the constructors before it checks the
/// next part, does that here; what it added becomes the [`Checked`] value
/// (`Extending::into_checked`). Never `&mut Environment`.
pub struct Extending<'a> {
    base: &'a dyn KernelEnv,
    local: Vec<ConstantInfo>,
    index: HashMap<Name, usize>,
    quot_initialized: bool,
}

impl<'a> Extending<'a> {
    /// An empty overlay over `base`.
    #[must_use]
    pub fn new(base: &'a dyn KernelEnv) -> Self {
        Self {
            base,
            local: Vec::new(),
            index: HashMap::new(),
            quot_initialized: false,
        }
    }
    /// The environment below the overlay.
    #[must_use]
    pub fn base(&self) -> &'a dyn KernelEnv {
        self.base
    }
    /// The constants added to the overlay, in the order they were added.
    #[must_use]
    pub fn local(&self) -> &[ConstantInfo] {
        &self.local
    }
    /// Lean `environment::check_name` (`src/kernel/environment.cpp:106-113`)
    /// followed by `environment::add_core` (`:148`): add `ci` unless its name
    /// is declared already, in the overlay or in the base.
    // Called by the port of `add_inductive_fn` (`inductive/lean/add_inductive.rs`).
    pub(crate) fn add_core(&mut self, ci: ConstantInfo) -> Result<(), EnvError> {
        let name = ci.name().clone();
        if self.index.contains_key(&name) || self.base.contains(&name) {
            return Err(EnvError::DuplicateDeclaration(name));
        }
        self.index.insert(name, self.local.len());
        self.local.push(ci);
        Ok(())
    }
    /// What was added to the overlay, as checked constants.
    // Called by the port of `add_inductive_fn` (`inductive/lean/mod.rs`).
    pub(crate) fn into_checked(self) -> Checked {
        Checked::new(self.local)
    }
}

impl KernelEnv for Extending<'_> {
    fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        match self.index.get(name) {
            Some(&i) => self.local.get(i),
            None => self.base.find(name),
        }
    }
    fn quot_initialized(&self) -> bool {
        self.quot_initialized || self.base.quot_initialized()
    }
    /// The base's: a literal, or an operation on literals, that a constant of
    /// this very overlay would have to carry does not stand yet.
    fn literal_facts(&self) -> &LiteralFacts {
        self.base.literal_facts()
    }
    fn storage_failure(&self) -> Option<String> {
        self.base.storage_failure()
    }
}

impl KernelEnvMut for Extending<'_> {
    fn add_checked(&mut self, c: Checked) -> Result<(), EnvError> {
        let constants = c.into_constants();
        for (i, ci) in constants.iter().enumerate() {
            let name = ci.name();
            if self.contains(name) || constants[..i].iter().any(|e| e.name() == name) {
                return Err(EnvError::DuplicateDeclaration(name.clone()));
            }
        }
        for ci in constants {
            self.index.insert(ci.name().clone(), self.local.len());
            self.local.push(ci);
        }
        Ok(())
    }
    fn mark_quot_initialized(&mut self) {
        self.quot_initialized = true;
    }
}
