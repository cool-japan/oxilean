//! # oxilean-export — the lean4export NDJSON reader
//!
//! This crate reads the [lean4export] NDJSON format and converts it into
//! `oxilean_kernel` types, feeding the oxilean-verify trusted computing base.
//! Per the engineering brief: *"The reader is a week of work. The checking is
//! the project."* — so this crate stays lean, auditable, and depends on nothing
//! but the kernel.
//!
//! ## Pins
//!
//! This reader targets the exporter bundled with the pinned Lean toolchain
//! (see [`header`]):
//!
//! * **Lean toolchain:** `leanprover/lean4:v4.37.0-rc1`, githash
//!   `0b77e12952ad39077d80d8bd6b66d601f225c321` — the exporter is the
//!   toolchain's own `bin/leanexport` (`src/lean/LeanExport*.lean` at that
//!   commit), header `exporter = lean4export 3.1.0`.
//! * **NDJSON format version:** `3.1.0` (major version `3` is required; the
//!   reader also accepts `3.0.0` exports, which differ in a few record shapes —
//!   see the discrepancy notes below). Exports of other Lean versions are
//!   read the same way; [`check_header`] tells whether a header is the pinned
//!   one.
//!
//! ## Records, the writer, and the kernel boundary
//!
//! The reader keeps every record of the file in a [`RecordStore`]
//! ([`read_records`], [`read_streaming_records`]), including `mdata`
//! payloads and `letE`'s `nondep` flag, which the kernel's `Expr` does not
//! have yet. Those two are erased in exactly one place, when records become
//! kernel terms (`materialize::kernel_shape`; wave E1 of the elaborator-core
//! plan adds them to the kernel). [`write_export`] writes records back as
//! NDJSON in LeanExport's own order, [`KernelRecords`] turns kernel
//! declarations into records, and [`compare_stores`] compares two stores
//! constant by constant.
//!
//! ## Pipeline
//!
//! 1. [`read`] / [`read_str`] stream the NDJSON, one record per line, from any
//!    [`std::io::BufRead`]. Records are dispatched and interned into dense,
//!    Vec-based index tables (names, levels, expressions), with the
//!    forward-reference and duplicate-index discipline enforced.
//! 2. Declarations are surfaced as kernel-typed [`ExportDecl`] values.
//! 3. [`replay_file`] / [`replay_streaming`] drive an `oxilean_kernel`
//!    [`oxilean_kernel::Environment`] from those declarations, starting from
//!    an **empty** environment (a true checker: every constant — inductives,
//!    constructors, kernel-re-derived recursors, the four quotient
//!    primitives — must come from the export itself). See [`replay`].
//!
//! ## Error taxonomy
//!
//! Every failure is one of three buckets ([`ExportError`]): malformed input
//! (the file is broken), an unsupported-but-valid construct (carrying a *named*
//! feature), or an internal invariant violation. The reader never panics; this
//! is enforced by the `fuzz_ndjson_parse` fuzz target.
//!
//! ## Spec ⇄ fixture discrepancies (fixtures are ground truth)
//!
//! * The spec documents the `inductive` record with keys `types`/`ctors`/`recs`
//!   (format 3.1.0). The 3.0.0 fixtures instead use
//!   `inductiveVals`/`constructorVals`/`recursorVals`. The reader accepts both.
//! * The spec shows `{"thm": {...}}` and `{"def": {...}}` as single objects. In
//!   3.0.0 exports these payloads are single-element arrays
//!   (`{"thm": [{...}]}`), used to carry mutual groups. The reader accepts an
//!   object *or* an array of member objects for `def`/`thm`/`opaque`.
//! * The spec pins format 3.1.0, but the `Nat.add_succ` fixture is a valid
//!   3.0.0 export. Major version `3` is what the reader validates.
//!
//! [lean4export]: https://github.com/leanprover/lean4export

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::all)]

pub mod error;
pub mod header;
pub mod json;
pub mod kernel_records;
pub mod materialize;
pub mod model;
pub mod records;
pub mod records_compare;
pub mod replay;
pub mod writer;

mod convert;
mod reader;

pub use error::{ExportError, ExportResult, Position};
pub use header::{
    check_header, HeaderMismatch, EXPORTER_NAME, EXPORTER_VERSION, LEAN4EXPORT_COMMIT,
    LEAN_GITHASH, LEAN_TOOLCHAIN, LEAN_VERSION, NDJSON_FORMAT_MAJOR, NDJSON_FORMAT_VERSION,
};
pub use kernel_records::{decl_from_env, KernelRecords};
pub use model::{ExportDecl, InductiveBundle, Meta, OversizedVal};
pub use reader::{
    read, read_header, read_records, read_str, read_streaming, read_streaming_records,
    read_with_limits, DeclSpan, ExportFile, Limits, ReadStats, BUDGET_FEATURE,
    CORPUS_DECL_MATERIALIZE_BUDGET, CORPUS_MATERIALIZE_BUDGET, DECL_BUDGET_FEATURE,
    DEFAULT_MATERIALIZE_BUDGET,
};
pub use records::RecordStore;
pub use records_compare::{compare_stores, StoreComparison};
pub use replay::{
    first_difference, limit_reached, replay_decl, replay_file, replay_file_with, replay_streaming,
    replay_streaming_with, ReplayEntry, ReplayLimits, ReplayOutcome, ReplayReport, ReplayRun,
    ReplayStats, Replayer, Sharing, CORPUS_DECL_FUEL, DEFAULT_DECL_FUEL, DEFERRED_DEPENDENCY,
    NESTED_INDUCTIVES, REDUCTION_LIMIT, RESOURCE_LIMIT, STORAGE_FAILURE, TERM_DEPTH_LIMIT,
};
pub use writer::{leanexport_order, write_export, WriteOptions, WriteStats};
