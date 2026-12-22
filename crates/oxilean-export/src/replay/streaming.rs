//! Corpus-scale streaming replay with explicit limits, and the stateless
//! entry points of the historical Wave-3b seam.

use oxilean_kernel::wall_clock::Instant;
use std::io::BufRead;
use std::time::Duration;

use oxilean_kernel::Name;

use super::compare::Sharing;
use super::{ReplayEntry, ReplayOutcome, ReplayReport, Replayer};
use crate::error::ExportResult;
use crate::model::Meta;
use crate::reader::{read_streaming, Limits, ReadStats};

// ---------------------------------------------------------------------------
// Corpus-scale streaming replay with explicit limits.
// ---------------------------------------------------------------------------

/// Resource limits for a streaming replay.
///
/// The default is the untrusted-input configuration: the reader's default
/// materialization budget, no time budget, and the [`DEFAULT_DECL_FUEL`]
/// per-declaration resource budget.
#[derive(Debug, Clone, Copy)]
pub struct ReplayLimits {
    /// Reader limits (the cumulative expression-materialization node budget).
    pub read: Limits,
    /// Optional **advisory** per-declaration wall-clock budget. Checked after
    /// each declaration completes — it cannot preempt the kernel mid-check
    /// (kernel-side fuel is tracked separately) — and over-budget declarations
    /// are recorded in [`ReplayStats::over_time_budget`] with their true
    /// outcome unchanged.
    pub per_decl_time_budget: Option<Duration>,
    /// Optional **hard, deterministic** per-declaration resource budget, in
    /// units of kernel work (see [`Replayer::set_per_decl_fuel`] and
    /// [`RESOURCE_LIMIT`](crate::replay::RESOURCE_LIMIT)). `None` = unlimited.
    pub per_decl_fuel: Option<u64>,
}

/// The default per-declaration budget for untrusted input
/// (`ReplayLimits::default()`): 2^24 ≈ 16.8M units of kernel work (see
/// `oxilean_kernel::fuel`) — about half a second on a 2023 laptop core.
///
/// A unit is a subterm one of the kernel's term builders reaches; every
/// node the kernel allocates is charged one, so a declaration can have at
/// most this many nodes of its own live at once (72 bytes each: 1.2 GiB,
/// and what the caches' tables add), and in practice a small part of that —
/// most units are subterms shared, not allocated.
///
/// Calibration (2026-11-11): the heaviest declaration of Lean core `Init`,
/// the `omega` certificate `Array.extract_append._proof_1_1`, takes 6.7M
/// units, and no declaration of `Init` or of the Mathlib slice takes more
/// than half this budget.
pub const DEFAULT_DECL_FUEL: u64 = 1 << 24;

/// The per-declaration budget of the corpus preset
/// ([`ReplayLimits::corpus`]): 2^26 ≈ 67M units of kernel work — about two
/// seconds on a 2023 laptop core, ten times the heaviest declaration of
/// Lean core `Init` (see [`DEFAULT_DECL_FUEL`]). A declaration that runs
/// through all of it is cut off with at most 67M nodes of its own
/// (4.8 GiB at 72 bytes each); the ones observed doing so
/// (a `List.foldl` over 200,000 elements evaluated by the kernel) peaked
/// at 0.5 GiB.
pub const CORPUS_DECL_FUEL: u64 = 1 << 26;

impl Default for ReplayLimits {
    /// The untrusted-input configuration: default reader budget, no time
    /// budget, [`DEFAULT_DECL_FUEL`] as the per-declaration resource budget.
    fn default() -> Self {
        Self {
            read: Limits::default(),
            per_decl_time_budget: None,
            per_decl_fuel: Some(DEFAULT_DECL_FUEL),
        }
    }
}

impl ReplayLimits {
    /// The documented whole-corpus preset: [`Limits::corpus`] for the node
    /// budget (large trusted exports like `Init.ndjson`), no time budget,
    /// [`CORPUS_DECL_FUEL`] as the per-declaration resource budget.
    #[must_use]
    pub fn corpus() -> Self {
        Self {
            read: Limits::corpus(),
            per_decl_time_budget: None,
            per_decl_fuel: Some(CORPUS_DECL_FUEL),
        }
    }
}

/// Timing statistics from a streaming replay.
#[derive(Debug, Clone, Default)]
pub struct ReplayStats {
    /// Number of declarations replayed.
    pub decls_replayed: usize,
    /// The slowest declaration and its wall-clock time, if any were replayed.
    pub max_decl_time: Option<(Name, Duration)>,
    /// Declarations that exceeded [`ReplayLimits::per_decl_time_budget`]
    /// (empty when no budget was set).
    pub over_time_budget: Vec<(Name, Duration)>,
}

/// The result of a full streaming replay.
#[derive(Debug, Clone)]
pub struct ReplayRun {
    /// The parsed metadata header.
    pub meta: Meta,
    /// Reader statistics (record counts, materialized nodes).
    pub read_stats: ReadStats,
    /// The per-declaration replay report.
    pub report: ReplayReport,
    /// Replay timing statistics.
    pub stats: ReplayStats,
}

/// Replay an export straight from a reader under explicit [`ReplayLimits`],
/// without retaining declarations (resident memory stays proportional to the
/// reader's primitive index tables plus the kernel environment).
///
/// This is the corpus-scale entry point: for whole-library exports pass
/// [`ReplayLimits::corpus`] (see [`Limits::corpus`] for the measured
/// `Init.ndjson` numbers that motivate the preset).
///
/// # Errors
/// Returns the reader's three-bucket [`crate::ExportError`] on malformed
/// input, an unsupported *reader* construct (e.g. the node budget), or I/O
/// failure. Kernel verdicts are never errors — they are the three buckets in
/// [`ReplayRun::report`].
pub fn replay_streaming<R: BufRead>(reader: R, limits: ReplayLimits) -> ExportResult<ReplayRun> {
    replay_streaming_with(reader, limits, Sharing::Equal)
}

/// [`replay_streaming`] with the strength at which the records of the
/// kernel's own constants (recursors, quotient primitives, the counts and
/// flags of inductive types) are compared: the input's [`Sharing`]. A
/// LeanExport file shares expressions by `Expr.eqv` and is replayed with
/// [`Sharing::Eqv`]; a library dump with [`Sharing::Equal`] (the default of
/// [`replay_streaming`]).
///
/// # Errors
/// As [`replay_streaming`].
pub fn replay_streaming_with<R: BufRead>(
    reader: R,
    limits: ReplayLimits,
    sharing: Sharing,
) -> ExportResult<ReplayRun> {
    let mut report = ReplayReport::default();
    let mut stats = ReplayStats::default();
    let mut replayer = match Replayer::new() {
        Ok(r) => r,
        Err(e) => {
            report.entries.push(ReplayEntry {
                name: Name::str("<init>"),
                kind: "init",
                outcome: ReplayOutcome::Rejected {
                    reason: format!("replayer init failed: {e}"),
                },
            });
            // Still consume the stream so reader errors surface consistently.
            let (meta, read_stats) = read_streaming(reader, limits.read, |_| Ok(()))?;
            return Ok(ReplayRun {
                meta,
                read_stats,
                report,
                stats,
            });
        }
    };

    replayer.set_per_decl_fuel(limits.per_decl_fuel);
    replayer.set_sharing(sharing);
    let (meta, read_stats) = read_streaming(reader, limits.read, |decl| {
        let started = Instant::now();
        let entry = replayer.replay(&decl);
        let elapsed = started.elapsed();
        stats.decls_replayed += 1;
        let is_new_max = stats
            .max_decl_time
            .as_ref()
            .is_none_or(|(_, best)| elapsed > *best);
        if is_new_max {
            stats.max_decl_time = Some((entry.name.clone(), elapsed));
        }
        if let Some(budget) = limits.per_decl_time_budget {
            if elapsed > budget {
                stats.over_time_budget.push((entry.name.clone(), elapsed));
            }
        }
        report.entries.push(entry);
        Ok(())
    })?;

    Ok(ReplayRun {
        meta,
        read_stats,
        report,
        stats,
    })
}

/// The (historical) Wave-3b seam.
///
/// These entry points were introduced as `TODO(wave3b)` stubs when only
/// axiom/def/thm/opaque replay existed; the bodies are now the real
/// implementations (the module name is kept for API stability):
///
/// * [`replay_quot`](crate::replay::wave3b::replay_quot) — holds each
///   exported record against the primitive of its name Lean's `add_quot`
///   makes, and installs the four `Quot` primitives with the first record
///   that is accepted.
/// * [`replay_inductive`](crate::replay::wave3b::replay_inductive) — adds the
///   block through the port of Lean's `add_inductive`, holds every record
///   against the constant the kernel made, and installs the kernel's
///   constants.
///
/// Both are *stateless* (no dependency cascade); [`Replayer`] applies the
/// cascade on top of the same logic.
pub mod wave3b {
    use super::super::inductive::replay_inductive_core;
    use super::super::quot::replay_quot_core;
    use super::super::{no_verdict_feature, render_kernel_error, SeamFailure};
    use super::{ReplayOutcome, Sharing};
    use crate::model::ExportDecl;
    use oxilean_kernel::env::{KernelEnv, KernelEnvMut};

    /// Map a stateless seam result onto an outcome (no cascade: an
    /// `UnknownConstant` failure is a plain rejection here). A failure
    /// reached at a resource limit, or over a storage failure of `env`, is a
    /// named unsupported verdict, as in the stateful replayer.
    fn stateless_outcome(env: &dyn KernelEnv, res: Result<(), SeamFailure>) -> ReplayOutcome {
        let failure = match res {
            Ok(()) => return ReplayOutcome::Checked,
            Err(failure) => failure,
        };
        if let Some(feature) = no_verdict_feature(env) {
            return ReplayOutcome::Unsupported { feature };
        }
        match failure {
            SeamFailure::Kernel(e) => ReplayOutcome::Rejected {
                reason: render_kernel_error(&e),
            },
            SeamFailure::Reason(reason) => ReplayOutcome::Rejected { reason },
        }
    }

    /// Replay a `quot` record: make the four quotient primitives Lean's
    /// `add_quot` makes, hold the record against the primitive of its name at
    /// the strength `sharing`, and install the four if they are not there yet
    /// and the record is accepted. (Stateless: it keeps
    /// no memory of the records it has seen, so a second record for a
    /// primitive is held against it like the first; [`super::Replayer`]
    /// rejects it.) Records are compared at [`Sharing::Equal`].
    #[must_use]
    pub fn replay_quot<E: KernelEnvMut>(env: &mut E, decl: &ExportDecl) -> ReplayOutcome {
        replay_quot_with(env, decl, Sharing::Equal)
    }

    /// [`replay_quot`] at the strength `sharing`.
    #[must_use]
    pub fn replay_quot_with<E: KernelEnvMut>(
        env: &mut E,
        decl: &ExportDecl,
        sharing: Sharing,
    ) -> ReplayOutcome {
        oxilean_kernel::fuel::clear_reduction_limit();
        match decl {
            ExportDecl::Quot(qv) => {
                let res = replay_quot_core(env, qv, sharing);
                stateless_outcome(&*env, res)
            }
            other => ReplayOutcome::Rejected {
                reason: format!(
                    "replay_quot called on non-quot declaration '{}'",
                    other.primary_name()
                ),
            },
        }
    }

    /// Replay an `inductive` bundle through the port of Lean's
    /// `add_inductive`: hold every record against the constant the kernel
    /// made, at the strength `sharing`, and install the kernel's constants.
    #[must_use]
    pub fn replay_inductive<E: KernelEnvMut>(env: &mut E, decl: &ExportDecl) -> ReplayOutcome {
        replay_inductive_with(env, decl, Sharing::Equal)
    }

    /// [`replay_inductive`] at the strength `sharing`.
    #[must_use]
    pub fn replay_inductive_with<E: KernelEnvMut>(
        env: &mut E,
        decl: &ExportDecl,
        sharing: Sharing,
    ) -> ReplayOutcome {
        oxilean_kernel::fuel::clear_reduction_limit();
        match decl {
            ExportDecl::Inductive(b) => {
                let res = replay_inductive_core(env, b, sharing);
                stateless_outcome(&*env, res)
            }
            other => ReplayOutcome::Rejected {
                reason: format!(
                    "replay_inductive called on non-inductive declaration '{}'",
                    other.primary_name()
                ),
            },
        }
    }
}
