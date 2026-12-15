//! # oxilean-library
//!
//! Lean 4.37's `Init`, as real Lean dumped it (`tools/lean-library-dump`),
//! cross-checked against the dump's own counts, replayed through OxiLean's
//! kernel, and cached per module under a SHA-256 pin.
//!
//! * [`dump`] reads a dump directory; [`tables`] holds its table records;
//!   [`crosscheck`] checks every reference and count; [`layered`] opens a
//!   library's dump over its bases' dumps (`Std` over `Init`), checks the
//!   bases' pins, and computes the import closure over the dumps' module
//!   tables.
//! * [`build`] replays the private export and writes the cache
//!   ([`cache`]): one file per module plus a pinned index.
//! * [`loader`] opens a cache under its pin and loads what a file header
//!   imports ([`closure`]: Lean's import closure and module levels;
//!   [`resolve`]: which copy of a theorem several modules realized is kept),
//!   decoding a constant at its first lookup.
//! * [`env`](mod@env) is the layered environment the kernel and the elaborator read
//!   (Lean's `SMap`): [`env::ModulePart`], one module's constants at one
//!   `.olean` part, shared by every header that loads it;
//!   [`env::HeaderBase`], the validated and resolved constants of one
//!   header; [`env::FileEnv`], a file's own constants over them
//!   (`KernelEnv`, `KernelEnvMut`); [`env::LibrarySession`], what the files
//!   of a process share.
//! * [`exported`] derives a module's exported part from its checked private
//!   constants and the dump's visibility record (Lean's `AddDecl` rules).
//! * [`verify`] replays a cache again and compares it with the pin.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod build;
pub mod cache;
pub mod closure;
pub mod compare;
pub mod crosscheck;
pub mod dump;
pub mod env;
pub mod error;
pub mod exported;
pub mod gates;
pub mod hash;
pub mod header_gate;
pub mod layered;
pub mod loader;
pub mod resolve;
pub mod table_gate;
pub mod tables;
pub mod verify;

pub use error::{LibraryError, LibraryResult};
