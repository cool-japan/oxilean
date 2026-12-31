//! The layered library environment (wave E1, decision K2.b): Lean's `SMap`
//! over the cached libraries, implementing the kernel's `KernelEnv` and
//! `KernelEnvMut`.
//!
//! * [`ModulePart`]: one module's constants at one `.olean` part, decoded
//!   lazily, shared by every environment that loads `(module, part)`.
//! * [`HeaderBase`]: the constants of one header (Lean's `map₁`): its modules
//!   in Lean's module order, an index of every name, and Lean's resolution
//!   of the names several modules declare. Immutable and shared. Building one
//!   validates every part it loads ([`validate`]).
//! * [`FileEnv`]: one file's environment (`map₁` and the persistent `map₂` of
//!   the file's own constants); a clone costs the same whatever the file has
//!   declared.
//! * [`LibrarySession`]: the opened caches of a process, the parts by
//!   `(module, part)` and the bases by import closure.
//! * [`gate`]: the layered environment against real Lean's header probes
//!   (gate G-K2-RESOLVE).
//!
//! Lean's sources: `SMap` (`src/Lean/Data/SMap.lean:36-74`), the kernel
//! environment's `constants` (`src/Lean/Environment.lean:223`),
//! `finalizeImport` (`:2796-2862`, where `map₁` is filled, `:2839`), the
//! kernel's surface (`src/kernel/environment.h:59-103`).
//!
//! What is not here: state folded over the loaded modules (docstrings, simp
//! sets, instances, namespaces) belongs to the environment extensions of the
//! elaborator core; this module only gives the modules in order
//! ([`HeaderBase::modules`]) and the rule for sharing such state
//! ([`HeaderBase::is_prefix_of`]).

pub mod base;
pub mod file_env;
pub mod gate;
mod literals;
pub mod part;
pub mod session;
pub mod validate;

pub use base::{EnvPlant, HeaderBase, ModuleFlags, Row};
pub use file_env::FileEnv;
pub use part::{ModuleName, ModulePart, PartCounts, PartKind};
pub use session::{HeaderKey, LibrarySession};

#[cfg(test)]
mod tests;
