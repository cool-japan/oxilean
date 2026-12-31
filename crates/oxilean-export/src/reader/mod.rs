//! The streaming NDJSON reader.
//!
//! Feeds lines from any [`BufRead`], dispatches each record, interns it into
//! the dense pools of a [`RecordStore`] (names, levels, expressions,
//! declarations; 0-based per the spec), and validates the forward-reference
//! and duplicate-index discipline. Records are kept as the file writes them
//! — `mdata` payloads and `letE`'s `nondep` flag included (see
//! [`crate::records`]).
//!
//! Kernel terms are built from the records only at declaration boundaries, by
//! the budgeted, memoized materializer of [`crate::materialize`]; a
//! declaration over its budget becomes a named
//! [`ExportDecl::Oversized`](crate::ExportDecl::Oversized) instead of an
//! out-of-memory failure.
//!
//! Three ways in:
//!
//! * [`read_streaming`] / [`read`]: kernel declarations for the replay; the
//!   expression pools are kept (they are the materializer's memo keys), the
//!   declaration records are not.
//! * [`read_streaming_records`]: the same, and the whole [`RecordStore`] —
//!   declaration records included — is returned at the end, each kernel
//!   declaration naming the records it came from ([`DeclSpan`]).
//! * [`read_records`]: records only, no kernel term built.

mod parse;

use std::io::BufRead;

use crate::error::{ExportError, ExportResult, Position};
use crate::json;
use crate::model::{ExportDecl, Meta};
use crate::records::RecordStore;

use parse::Reader;

/// Default cumulative materialization budget, in expression/level tree nodes.
///
/// Materialized kernel nodes cost roughly 60–100 bytes each, so the default
/// (2^26 nodes) bounds reader-materialized memory at a few GiB even for
/// adversarial sharing. Callers with larger inputs can raise it via
/// [`Limits`].
pub const DEFAULT_MATERIALIZE_BUDGET: u64 = 1 << 26;

/// The named feature reported when the materialization budget is exceeded.
pub const BUDGET_FEATURE: &str =
    "expression materialization budget exceeded (indexed sharing expands too large)";

/// Materialization budget preset for whole-corpus reads/replays (see
/// [`Limits::corpus`]): 2^30 ≈ 1.07 billion nodes.
pub const CORPUS_MATERIALIZE_BUDGET: u64 = 1 << 30;

/// The named feature reported when a SINGLE declaration's kernel trees exceed
/// the per-declaration materialization budget
/// ([`Limits::decl_materialize_budget`]).
///
/// C22: the cumulative budget alone cannot stop one declaration from
/// legally DAG-sharing into a tree of hundreds of millions of nodes —
/// Lean core's `WellFounded.partialExtrinsicFix₃_eq_partialExtrinsicFix`
/// (Init decl #42,086 of the Lean v4.32.0-rc1 export) materializes >100M
/// nodes (≈7+ GiB) in one theorem value and OOM-killed a 12 GiB cage before
/// the kernel ever ran. The per-declaration cap turns that into this NAMED
/// unsupported bucket (checked in O(1) against the precomputed size table,
/// before any expansion work), and the replayer cascades its dependents
/// exactly like any other unsupported declaration — never a wrong verdict,
/// never an OOM.
pub const DECL_BUDGET_FEATURE: &str = "declaration materializes too large (per-declaration budget)";

/// Per-declaration materialization cap of the corpus preset (see
/// [`Limits::corpus`]): 2^25 ≈ 33.5M nodes. Materialized kernel nodes cost
/// roughly 60–100 bytes each, so one declaration is bounded at ≈2–3.4 GiB.
/// Measured on `Init.ndjson` (Lean v4.32.0-rc1): the largest declaration a
/// 14 GiB machine can actually check materializes well under this cap, while
/// the known over-budget family (`WellFounded.partialExtrinsicFix₃_eq_*`,
/// >100M nodes each) is cut off cheaply.
pub const CORPUS_DECL_MATERIALIZE_BUDGET: u64 = 1 << 25;

/// Resource limits for a read.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Cumulative cap on materialized kernel tree nodes across the whole file.
    pub materialize_budget: u64,
    /// Cap on the kernel tree nodes materialized by a SINGLE declaration
    /// record (all its types, values and recursor rule RHSes together). A
    /// declaration over this cap is surfaced as
    /// [`ExportDecl::Oversized`](crate::ExportDecl::Oversized) — a NAMED
    /// unsupported declaration ([`DECL_BUDGET_FEATURE`]) — instead of
    /// aborting the read or exhausting memory (C22).
    pub decl_materialize_budget: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            materialize_budget: DEFAULT_MATERIALIZE_BUDGET,
            // With the small budget the cumulative budget is already the
            // strongest bound; a distinct per-declaration cap only matters
            // for large corpora.
            decl_materialize_budget: DEFAULT_MATERIALIZE_BUDGET,
        }
    }
}

impl Limits {
    /// The documented whole-corpus preset for large exports.
    ///
    /// Raises the node budget to [`CORPUS_MATERIALIZE_BUDGET`] (2^30 nodes).
    /// Measured on `Init.ndjson` (Lean 4.32.0-rc1, 6,453,270 lines, 57,277
    /// declarations): the full corpus materializes 908,550,041 kernel nodes —
    /// 13.5× the default budget — and a streaming read peaked at ~8.4 GiB RSS
    /// in release mode, dominated by a few very large individual declaration
    /// terms plus the ~6.1M-entry index tables. The preset covers Init with
    /// ~18% headroom. (Those figures predate the shared materializer; see the
    /// workspace `TODO_VERIFY.md` for the current ones.)
    ///
    /// The default budget stays small on purpose: it bounds the memory a file
    /// can take. With this preset a file can take far more. Neither preset
    /// makes a verdict more certain.
    #[must_use]
    pub fn corpus() -> Self {
        Self {
            materialize_budget: CORPUS_MATERIALIZE_BUDGET,
            decl_materialize_budget: CORPUS_DECL_MATERIALIZE_BUDGET,
        }
    }
}

/// The result of fully reading an export stream.
#[derive(Debug, Clone)]
pub struct ExportFile {
    /// The parsed metadata header.
    pub meta: Meta,
    /// The declarations, in file order.
    pub decls: Vec<ExportDecl>,
    /// Per-record-type counts (for reporting).
    pub stats: ReadStats,
}

/// Counts of each record kind consumed, for three-bucket reporting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadStats {
    /// Total non-empty lines consumed (including the meta line).
    pub total_lines: usize,
    /// `Name.str` records.
    pub name_str: usize,
    /// `Name.num` records.
    pub name_num: usize,
    /// `Level.succ` records.
    pub level_succ: usize,
    /// `Level.max` records.
    pub level_max: usize,
    /// `Level.imax` records.
    pub level_imax: usize,
    /// `Level.param` records.
    pub level_param: usize,
    /// `Expr.bvar` records.
    pub expr_bvar: usize,
    /// `Expr.sort` records.
    pub expr_sort: usize,
    /// `Expr.const` records.
    pub expr_const: usize,
    /// `Expr.app` records.
    pub expr_app: usize,
    /// `Expr.lam` records.
    pub expr_lam: usize,
    /// `Expr.forallE` records.
    pub expr_forall: usize,
    /// `Expr.letE` records.
    pub expr_let: usize,
    /// `Expr.proj` records.
    pub expr_proj: usize,
    /// `Expr.natVal` literal records.
    pub expr_nat_lit: usize,
    /// `Expr.strVal` literal records.
    pub expr_str_lit: usize,
    /// `Expr.mdata` records.
    pub expr_mdata: usize,
    /// `axiom` declaration records.
    pub decl_axiom: usize,
    /// `def` declaration records.
    pub decl_def: usize,
    /// `thm` declaration records.
    pub decl_thm: usize,
    /// `opaque` declaration records.
    pub decl_opaque: usize,
    /// `quot` declaration records.
    pub decl_quot: usize,
    /// `inductive` bundle records.
    pub decl_inductive: usize,
    /// Total kernel tree nodes materialized for declarations (charged against
    /// the budget).
    pub materialized_nodes: u64,
    /// Largest node count any single declaration record materialized (for
    /// calibrating [`Limits::decl_materialize_budget`]).
    pub max_decl_materialized: u64,
    /// Declaration records skipped as [`ExportDecl::Oversized`] because they
    /// exceeded the per-declaration materialization budget.
    pub decl_oversized: usize,
}

impl ReadStats {
    /// Total number of declaration records (an inductive bundle counts once).
    #[must_use]
    pub fn total_decls(&self) -> usize {
        self.decl_axiom
            + self.decl_def
            + self.decl_thm
            + self.decl_opaque
            + self.decl_quot
            + self.decl_inductive
            + self.decl_oversized
    }
}

/// Which declaration records of a [`RecordStore`] a kernel declaration came
/// from: `first..first + len` of [`RecordStore::decls`].
///
/// One kernel declaration comes from one record member (`len == 1`), except
/// an [`ExportDecl::Oversized`] one, which stands for every member of its
/// record (a 3.0.0 `def` array can have several).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeclSpan {
    /// The first record index.
    pub first: usize,
    /// The number of records.
    pub len: usize,
}

/// Read a complete export file from any [`BufRead`] with default [`Limits`].
///
/// # Errors
/// Returns a three-bucket [`ExportError`] on the first malformed record,
/// unsupported construct, or I/O failure.
pub fn read<R: BufRead>(reader: R) -> ExportResult<ExportFile> {
    read_with_limits(reader, Limits::default())
}

/// Read a complete export file with explicit [`Limits`].
///
/// # Errors
/// See [`read`].
pub fn read_with_limits<R: BufRead>(reader: R, limits: Limits) -> ExportResult<ExportFile> {
    let mut decls = Vec::new();
    let (meta, stats) = read_streaming(reader, limits, |d| {
        decls.push(d);
        Ok(())
    })?;
    Ok(ExportFile { meta, decls, stats })
}

/// Convenience: read an export file from a string slice with default limits.
///
/// # Errors
/// See [`read`].
pub fn read_str(s: &str) -> ExportResult<ExportFile> {
    read(std::io::Cursor::new(s))
}

/// Streaming read: `on_decl` is invoked for each declaration as soon as it is
/// parsed, and declarations are NOT retained by the reader. This keeps resident
/// memory proportional to the primitive tables even for very large corpora.
///
/// # Errors
/// See [`read`]; errors returned by `on_decl` abort the read.
pub fn read_streaming<R: BufRead>(
    reader: R,
    limits: Limits,
    mut on_decl: impl FnMut(ExportDecl) -> ExportResult<()>,
) -> ExportResult<(Meta, ReadStats)> {
    let (store, stats) = drive(reader, Reader::new(limits, true, false), |d, _| on_decl(d))?;
    Ok((store.meta, stats))
}

/// Streaming read that also keeps every record: `on_decl` gets each kernel
/// declaration with the [`DeclSpan`] of the records it came from, and the
/// complete [`RecordStore`] is returned at the end.
///
/// # Errors
/// See [`read`]; errors returned by `on_decl` abort the read.
pub fn read_streaming_records<R: BufRead>(
    reader: R,
    limits: Limits,
    on_decl: impl FnMut(ExportDecl, DeclSpan) -> ExportResult<()>,
) -> ExportResult<(RecordStore, ReadStats)> {
    drive(reader, Reader::new(limits, true, true), on_decl)
}

/// Read every record of an export, building no kernel term.
///
/// # Errors
/// See [`read`].
pub fn read_records<R: BufRead>(reader: R) -> ExportResult<(RecordStore, ReadStats)> {
    drive(
        reader,
        Reader::new(Limits::default(), false, true),
        |_, _| Ok(()),
    )
}

/// Read only the header (the `meta` record, the first non-empty line) of an
/// export, with the same checks as a full read.
///
/// # Errors
/// See [`read`]; an empty input is "empty file: no meta record".
pub fn read_header<R: BufRead>(reader: R) -> ExportResult<Meta> {
    let mut r = Reader::new(Limits::default(), false, false);
    let mut line_no = 0usize;
    for line in reader.lines() {
        line_no += 1;
        let line = line.map_err(|e| {
            ExportError::malformed(Position::line_only(line_no), format!("I/O error: {e}"))
        })?;
        if line.trim().is_empty() {
            continue;
        }
        let value = json::parse(line.as_bytes()).map_err(|e| {
            ExportError::malformed(
                Position::new(line_no, e.offset),
                format!("invalid JSON: {}", e.message),
            )
        })?;
        r.parse_meta(&value, line_no)?;
        break;
    }
    r.finish(line_no).map(|(store, _)| store.meta)
}

fn drive<R: BufRead>(
    reader: R,
    mut r: Reader,
    mut on_decl: impl FnMut(ExportDecl, DeclSpan) -> ExportResult<()>,
) -> ExportResult<(RecordStore, ReadStats)> {
    let mut line_no = 0usize;
    for line in reader.lines() {
        line_no += 1;
        let line = line.map_err(|e| {
            ExportError::malformed(Position::line_only(line_no), format!("I/O error: {e}"))
        })?;
        if line.trim().is_empty() {
            continue;
        }
        r.stats.total_lines += 1;

        let value = json::parse(line.as_bytes()).map_err(|e| {
            ExportError::malformed(
                Position::new(line_no, e.offset),
                format!("invalid JSON: {}", e.message),
            )
        })?;

        if !r.has_meta() {
            r.parse_meta(&value, line_no)?;
            continue;
        }
        r.dispatch(&value, line_no)?;
        for (d, span) in r.pending.drain(..) {
            on_decl(d, span)?;
        }
    }
    r.finish(line_no)
}
