//! Replay: drive an `oxilean_kernel` [`Environment`] from parsed declarations.
//!
//! Replay is a **true checker**: the environment starts *empty* and every
//! constant must be introduced by the export file itself (lean4export emits
//! the full transitive closure of a declaration, so a valid export is
//! self-contained). Nothing is pre-seeded and nothing is trusted:
//!
//! * Axioms, definitions, theorems and opaques go through the kernel's
//!   `check::check` (Lean's `add_axiom` / `add_definition` / `add_theorem` /
//!   `add_opaque` up to `add_core`) and are added by
//!   `KernelEnvMut::add_checked`.
//! * `inductive` bundles go through the kernel's port of Lean's
//!   `add_inductive` (`oxilean_kernel::inductive::lean`, decision G11 of wave
//!   E1): the declaration of the block — universe parameters, number of
//!   parameters, each type with its constructors (names and types), the
//!   unsafe flag — is made from the records, as Lean's replay makes it, and
//!   the kernel checks it and constructs the rest: the counts and flags of
//!   the types and constructors and the recursors (on a nested block, the
//!   auxiliary recursors `<first type>.rec_<i>` too). Every record of the
//!   bundle is then held against the constant of its name the kernel made
//!   (`replay::compare`), at the strength the input's sharing allows
//!   ([`Sharing`]): `Expr.equal` for a library dump (the default, fail
//!   closed), up to binder names and infos for a LeanExport file, whose
//!   expressions are shared by `Expr.eqv`. **The record is never
//!   installed**: what goes into the environment is the kernel's constant.
//!   A bundle is installed **whole or not at all**.
//! * A `thm` record must state a proposition: the kernel refuses a theorem
//!   whose type is not in `Prop`, as Lean's does.
//! * `quot` records: with the first one that is accepted the kernel adds the
//!   four `#QUOT` primitives as Lean's `add_quot` makes them
//!   (`oxilean_kernel::env::quot_lean`; `Eq` must be the inductive type
//!   they assume); each record is held against the primitive of its name at
//!   the input's [`Sharing`], once per primitive, and never installed.
//! * The `Quot.sound` **axiom** (a plain axiom record in exports) is validated
//!   against the kernel's canonical soundness type — an export cannot smuggle
//!   an arbitrary assertion under that trusted name — and then checked and
//!   added like any other axiom.
//!
//! ## What is installed
//!
//! A term of the file is in the environment — and reaches definitional
//! equality, weak-head reduction or iota — only after the kernel
//! type-checked it: the type of an axiom; the type and the value of a
//! definition, a theorem and an opaque constant; an inductive type; a
//! constructor's type. Where the kernel derives a term itself — a recursor
//! (its type and its rules, on the ordinary and on the nested path) and the
//! quotient primitives — its own term is installed, and the file's record is
//! compared with it and dropped.
//!
//! The constants of an inductive block name each other (a recursor's rules
//! call the recursors of the block by name); since the kernel makes them
//! all under Lean's names and installs them as one group, a record cannot
//! steer what they name.
//!
//! ## Three buckets
//!
//! Every declaration lands in exactly one bucket ([`ReplayOutcome`]):
//!
//! * `Checked` — the kernel accepted it.
//! * `Unsupported { feature }` — no verdict, with a named feature: a
//!   declaration that ran into a
//!   resource limit ([`RESOURCE_LIMIT`], [`REDUCTION_LIMIT`],
//!   [`TERM_DEPTH_LIMIT`], or [`DECL_BUDGET_FEATURE`](crate::DECL_BUDGET_FEATURE)
//!   when the reader would not materialize it) — a limit is never a verdict
//!   on the proof — or that was checked over an environment that could not
//!   read one of its constants ([`STORAGE_FAILURE`]); plus [`DEFERRED_DEPENDENCY`] for declarations that only
//!   fail because they depend on an unsupported one.
//! * `Rejected { reason }` — the kernel judged it ill-typed (or it depends on
//!   a rejected declaration; the reason names the root cause).
//!
//! ## What a failed record leaves behind
//!
//! Nothing of its own. A record that is not `Checked` adds none of its
//! declarations to the environment — an inductive bundle refused at its
//! last recursor adds neither its types nor its constructors — and every
//! name it declares joins the replayer's set of rejected (or deferred)
//! names. (The kernel's four quotient primitives are installed together, by
//! the first `quot` record that is accepted; a refused one installs nothing.
//! Once they are there they stay, whatever becomes of the `quot` records
//! after it, and the name of a refused one is still in the rejected or
//! deferred set.) A later record that mentions
//! such a name, as a constant or as the structure of a projection, is not
//! handed to the kernel at all: it "depends on rejected declaration" (or on
//! an unsupported one) whether or not a constant of that name is present.
//! A later record that declares such a name again is rejected: a name is
//! declared once in a Lean environment. The same holds for a name a record
//! declared and was accepted for — the kernel refuses a second constant of
//! a name, and a second `quot` record for a primitive an earlier `quot`
//! record declared is refused by the replayer (the kernel has installed all
//! four primitives by then and could not tell) — and that name then joins
//! the rejected set, with the same consequence for the records after it.
//!
//! ## Corpus-scale replay
//!
//! [`replay_streaming`] replays straight from a reader without retaining
//! declarations, under explicit [`ReplayLimits`] (reader node budget + an
//! optional advisory per-declaration time budget). See
//! [`crate::Limits::corpus`] for the documented whole-corpus preset.

mod compare;
mod inductive;
mod quot;
mod streaming;

use std::collections::HashSet;

use oxilean_kernel::check::check;
use oxilean_kernel::env::{refuse_storage_failure, KernelEnv, KernelEnvMut};
use oxilean_kernel::expr_util::find_dependency;
use oxilean_kernel::{ConstantInfo, EnvError, Environment, Expr, KernelError, Name};

use crate::model::{ExportDecl, InductiveBundle};
use crate::reader::ExportFile;

pub use compare::{first_difference, same_term, Sharing};
pub use streaming::{
    replay_streaming, replay_streaming_with, wave3b, ReplayLimits, ReplayRun, ReplayStats,
    CORPUS_DECL_FUEL, DEFAULT_DECL_FUEL,
};

use inductive::replay_inductive_core;
use quot::{replay_quot_core, validate_quot_sound_axiom};

/// The outcome of replaying one declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayOutcome {
    /// The kernel accepted (type-checked and added) the declaration.
    Checked,
    /// The declaration is valid but this kernel version cannot replay it yet.
    /// Carries the named feature that is missing.
    Unsupported {
        /// A stable, named feature string.
        feature: &'static str,
    },
    /// The kernel rejected the declaration. Carries a human-readable reason.
    Rejected {
        /// Rendered kernel error.
        reason: String,
    },
}

impl ReplayOutcome {
    /// `true` if the kernel accepted the declaration.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        matches!(self, ReplayOutcome::Checked)
    }

    /// `true` if the declaration was deferred as unsupported.
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        matches!(self, ReplayOutcome::Unsupported { .. })
    }

    /// `true` if the kernel rejected the declaration.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        matches!(self, ReplayOutcome::Rejected { .. })
    }
}

/// A per-declaration replay result.
#[derive(Debug, Clone)]
pub struct ReplayEntry {
    /// The declaration's primary name.
    pub name: Name,
    /// The declaration kind label (`"axiom"`, `"def"`, ...).
    pub kind: &'static str,
    /// The outcome.
    pub outcome: ReplayOutcome,
}

/// The full replay report: one entry per declaration, in file order, plus a
/// three-bucket summary.
#[derive(Debug, Clone, Default)]
pub struct ReplayReport {
    /// Per-declaration entries.
    pub entries: Vec<ReplayEntry>,
}

impl ReplayReport {
    /// Number of declarations the kernel accepted.
    #[must_use]
    pub fn checked(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.outcome.is_checked())
            .count()
    }

    /// Number of declarations deferred as unsupported.
    #[must_use]
    pub fn unsupported(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.outcome.is_unsupported())
            .count()
    }

    /// Number of declarations the kernel rejected.
    #[must_use]
    pub fn rejected(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.outcome.is_rejected())
            .count()
    }
}

/// The named feature reported when a declaration is deferred only because it
/// depends on another *unsupported* declaration.
pub const DEFERRED_DEPENDENCY: &str = "dependency on an unsupported declaration";

/// The named feature once reported for nested inductive types the kernel
/// could not un-nest. Since wave E1 the replay adds every inductive block
/// through the port of Lean's `add_inductive`, which eliminates every nested
/// occurrence Lean's kernel does, so no replay reports it any more; the
/// constant is kept because reports and callers name it.
pub const NESTED_INDUCTIVES: &str = "nested inductives";

/// The named feature reported when a declaration exceeded the deterministic
/// per-declaration resource budget ([`Replayer::set_per_decl_fuel`], measured
/// in units of kernel work — the subterms its term builders reach; see
/// `oxilean_kernel::fuel`). The string is part of the report format and
/// keeps the name the unit had when it counted cloned nodes.
///
/// This is a **named unsupported** verdict, never a rejection and never an
/// acceptance: a declaration during whose check the fuel budget was used up,
/// or the wall-clock deadline ([`Replayer::set_per_decl_time_budget`])
/// passed, is not added to the environment and gets this verdict, whatever
/// the check answered: a refusal the kernel reached before it looked at the
/// clock is reported so too. (A record that depends on an earlier failed one
/// has that one's verdict; it is not checked.) It means "this build refused
/// to spend more resources", not "this is not a proof". For the fuel budget
/// it is
/// deterministic: the same declaration with the same budget always lands in
/// the same bucket; for the deadline it depends on the machine.
pub const RESOURCE_LIMIT: &str = "resource limit exceeded: per-declaration clone-fuel budget";

/// Named unsupported feature: the kernel's reducer stopped a reduction at one
/// of its own limits and the declaration then failed to check.
///
/// The reducer caps the NESTING depth of reduction (a stack guard) and the
/// LENGTH of one head-reduction chain. A reduction cut short by either cap
/// returns a term that is not a normal form, so a comparison that fails
/// afterwards says nothing about the proof. A [`Replayer`] with a
/// per-declaration budget repeats an axiom, definition, theorem or opaque
/// constant that failed so with the chain cap lifted — the budget bounds the
/// chain instead (see `oxilean_kernel::fuel`) — so for those only the
/// nesting-depth guard leads here under a budget; with no budget, and for an
/// inductive block or a quotient record (which have no second attempt), the
/// chain cap does too. A declaration of any kind is also reported so when it
/// failed after `Nat.pow` or `Nat.shiftLeft` of two literals was left stuck
/// because the result is too large for this kernel
/// (`oxilean_kernel::bignat::MAX_RESULT_BITS`, 2^24 bits; Lean's kernel
/// computes up to 128 MiB). Like [`RESOURCE_LIMIT`] this is a **named
/// unsupported** verdict, never a rejection, and it is deterministic.
pub const REDUCTION_LIMIT: &str = "resource limit exceeded: reduction depth or step limit";

/// Named unsupported feature: a term of the declaration, or one built while
/// checking it, is deeper than the checking thread allows
/// (`oxilean_kernel::fuel::set_term_depth_limit`).
///
/// The kernel walks terms by recursion, so the deepest term it holds decides
/// how much native stack it needs. Where that stack is small and cannot be
/// enlarged — a WebAssembly build runs on its host's, about a megabyte in a
/// browser — the kernel is given a limit on the depth of its terms (the
/// WebAssembly build of `oxilean-verify` sets 512; the command-line tool
/// sets none), and a declaration over it is not checked further. Like
/// [`RESOURCE_LIMIT`] this is a **named unsupported** verdict, never a
/// rejection, and it is deterministic: it depends on the terms, not on how
/// much stack happened to be free.
pub const TERM_DEPTH_LIMIT: &str = "resource limit exceeded: term depth";

/// Named unsupported feature: the environment the record is checked against
/// could not read one of its constants
/// (`oxilean_kernel::KernelEnv::storage_failure`: a library's cache file that
/// is damaged or no longer there).
///
/// Such an environment answers "not declared" for a constant that is, so
/// nothing is accepted over it and no refusal over it is a verdict on the
/// declaration. The failure stays with the environment: every later record is
/// reported so too, until the library is opened again. The in-memory
/// [`Environment`] never has one, so a replay of a file into an empty
/// environment ([`Replayer::new`], the command line) never reports it.
pub const STORAGE_FAILURE: &str =
    "environment storage failure: a constant of the library could not be read";

/// A stateful replayer: a kernel environment `E` (by default an initially
/// **empty** [`Environment`]; any [`KernelEnvMut`] with
/// [`Replayer::with_env`]) plus the bookkeeping needed for honest
/// three-bucket reporting:
///
/// * `deferred` — names whose declarations were *unsupported* (e.g. nested
///   inductives). A later declaration that mentions a deferred name is
///   reported as `Unsupported` ([`DEFERRED_DEPENDENCY`]) rather than as a
///   rejection, and its own name joins the set (the cascade).
/// * `rejected` — names whose declarations the kernel *rejected*. A later
///   declaration that mentions a rejected name is reported as `Rejected`
///   with a reason naming the root cause, and its own name joins the set.
///
/// A declaration is looked at for such a name **before** the kernel sees
/// it (`Replayer::blocked_by_an_earlier_failure`), so the cascade does not
/// depend on the name being absent from the environment; a failure with
/// `KernelError::UnknownConstant` on a name of either set is mapped the
/// same way.
///
/// This keeps `Rejected` meaning exactly "the kernel could not verify this"
/// and `Unsupported` meaning "valid Lean this build cannot replay yet".
pub struct Replayer<E: KernelEnvMut = Environment> {
    env: E,
    deferred: HashSet<Name>,
    rejected: HashSet<Name>,
    /// The quotient primitives a `quot` record of this file has declared.
    /// The kernel installs all four at the first record it accepts, so the
    /// environment cannot say which of them the file has already declared; a
    /// second
    /// record for one of these names is rejected like a second record of
    /// any other name.
    quot_records: HashSet<Name>,
    /// Deterministic per-declaration resource budget, in units of kernel work
    /// (`None` = unlimited). See [`RESOURCE_LIMIT`].
    per_decl_fuel: Option<u64>,
    /// Wall-clock per-declaration deadline (`None` = none). Backstop for
    /// reduction/def-eq loops that make no metered progress; an expired
    /// declaration is not accepted and is reported as [`RESOURCE_LIMIT`].
    /// Machine-dependent: which declarations get that verdict varies.
    per_decl_time_budget: Option<std::time::Duration>,
    /// The strength at which records of the kernel's own constants are
    /// compared ([`Sharing`]; default [`Sharing::Equal`]).
    sharing: Sharing,
}

impl Replayer<Environment> {
    /// Create a replayer over a fresh, **empty** environment.
    ///
    /// The environment is deliberately not seeded with any builtin constants:
    /// a lean4export file re-declares everything it uses (including `Nat`,
    /// `Eq`, ...), so pre-seeded constants would collide with — and worse,
    /// would have to be *trusted instead of checked* against — the export's
    /// own declarations.
    ///
    /// # Errors
    /// Currently infallible; the `Result` is kept for API stability.
    pub fn new() -> Result<Self, String> {
        Ok(Self::with_env(Environment::new()))
    }
}

impl<E: KernelEnvMut> Replayer<E> {
    /// A replayer over the environment `env` (wave E1, K2.e): the
    /// declarations it accepts are added to `env` through
    /// [`KernelEnvMut::add_checked`]. `env` may already hold declarations a
    /// file depends on (a library's cache, an earlier file of a chain).
    #[must_use]
    pub fn with_env(env: E) -> Self {
        Self {
            env,
            deferred: HashSet::new(),
            rejected: HashSet::new(),
            quot_records: HashSet::new(),
            per_decl_fuel: None,
            per_decl_time_budget: None,
            sharing: Sharing::Equal,
        }
    }

    /// Set the strength at which the records of the kernel's own constants
    /// are compared: [`Sharing::Eqv`] for a LeanExport file, whose
    /// expressions are shared by `Expr.eqv`; [`Sharing::Equal`] (the
    /// default) otherwise.
    pub fn set_sharing(&mut self, sharing: Sharing) {
        self.sharing = sharing;
    }

    /// The strength set by [`Self::set_sharing`].
    #[must_use]
    pub fn sharing(&self) -> Sharing {
        self.sharing
    }

    /// Set the deterministic per-declaration resource budget, in units of
    /// kernel work — the subterms the kernel's term builders reach, see
    /// `oxilean_kernel::fuel` (`None` = unlimited, the default).
    ///
    /// When a declaration exhausts the budget the kernel stops reducing and
    /// comparing, the declaration is not added to the environment, and it is
    /// reported as *unsupported* with the named feature [`RESOURCE_LIMIT`]:
    /// neither checked nor rejected. One declaration can therefore never OOM
    /// the process.
    pub fn set_per_decl_fuel(&mut self, fuel: Option<u64>) {
        self.per_decl_fuel = fuel;
    }

    /// Set the wall-clock per-declaration deadline (`None` = none, the default).
    ///
    /// This is a non-deterministic backstop for declarations whose reduction or
    /// def-eq loops make progress without constructing nodes (so the
    /// deterministic fuel never catches them). An over-time declaration is
    /// treated exactly like a fuel-exhausted one: not added, and reported as
    /// [`RESOURCE_LIMIT`]. Because it is wall-clock based, WHICH declarations
    /// hit it is machine-dependent.
    ///
    /// The deadline is the thread's (`oxilean_kernel::deadline`) and stays
    /// armed after the last declaration: a caller that goes on using the
    /// kernel on this thread calls `set_deadline(None)` first.
    pub fn set_per_decl_time_budget(&mut self, budget: Option<std::time::Duration>) {
        self.per_decl_time_budget = budget;
    }

    /// Borrow the underlying environment (e.g. to inspect checked constants).
    #[must_use]
    pub fn env(&self) -> &E {
        &self.env
    }

    /// The underlying environment, with every declaration accepted so far.
    #[must_use]
    pub fn into_env(self) -> E {
        self.env
    }

    /// Arm the per-declaration budgets for one attempt at a declaration:
    /// fuel, deadline, cleared latches, the reducer's chain cap on.
    fn arm_budgets(&self) {
        oxilean_kernel::fuel::set_budget(self.per_decl_fuel);
        oxilean_kernel::deadline::set_deadline(self.per_decl_time_budget);
    }

    /// Replay one declaration.
    pub fn replay(&mut self, decl: &ExportDecl) -> ReplayEntry {
        self.arm_budgets();
        let name = decl.primary_name();
        let kind = decl.kind_label();
        let outcome = match self.blocked_by_an_earlier_failure(decl) {
            Some(outcome) => outcome,
            None => self.replay_unblocked(decl, &name),
        };
        ReplayEntry {
            name,
            kind,
            outcome,
        }
    }

    /// The outcome of a record that names a declaration this replay has
    /// already failed on, or `None` when it names none — the record then
    /// goes to the kernel.
    ///
    /// Two ways of naming one:
    ///
    /// * **Declaring it again.** A name of the rejected or of the deferred
    ///   set that the record itself declares: rejected. A failed record
    ///   leaves nothing in the environment, so the kernel would not see the
    ///   clash; and a file in which a name is declared twice is not the
    ///   export of a Lean environment.
    /// * **Mentioning it** in a type, a value or a recursor rule — as a
    ///   constant, as the structure a projection reads, or by a literal,
    ///   which stands on `Nat` or on `String` and its parts. A rejected name
    ///   makes the record "depends on rejected declaration" (rejected); a
    ///   deferred one, with no rejected name beside it, makes it a
    ///   [`DEFERRED_DEPENDENCY`] (unsupported). This holds **whether or not
    ///   a constant of that name is in the environment**: the verdict on a
    ///   dependent must not rest on every failing path having cleaned up
    ///   after itself.
    ///
    /// Every name the record declares joins the set its outcome belongs to.
    /// With both sets empty — every record so far was checked — no term is
    /// walked.
    fn blocked_by_an_earlier_failure(&mut self, decl: &ExportDecl) -> Option<ReplayOutcome> {
        if self.rejected.is_empty() && self.deferred.is_empty() {
            return None;
        }
        let own = declared_names(decl);
        let again = own
            .iter()
            .find(|n| self.rejected.contains(*n) || self.deferred.contains(*n));
        if let Some(n) = again {
            let reason = format!(
                "declares '{n}' again: an earlier record of this file declared it and was not accepted"
            );
            self.reject_all(&own);
            return Some(ReplayOutcome::Rejected { reason });
        }
        let mut rejected_dep: Option<&Name> = None;
        let mut deferred_dep = false;
        for term in declared_terms(decl) {
            rejected_dep = find_dependency(term, |n| {
                if self.rejected.contains(n) {
                    return true;
                }
                deferred_dep = deferred_dep || self.deferred.contains(n);
                false
            });
            if rejected_dep.is_some() {
                break;
            }
        }
        if let Some(n) = rejected_dep {
            let reason = format!("depends on rejected declaration '{n}'");
            self.reject_all(&own);
            return Some(ReplayOutcome::Rejected { reason });
        }
        if deferred_dep {
            self.defer_all(&own);
            return Some(ReplayOutcome::Unsupported {
                feature: DEFERRED_DEPENDENCY,
            });
        }
        None
    }

    /// Hand a record that names no failed declaration to the kernel.
    fn replay_unblocked(&mut self, decl: &ExportDecl, name: &Name) -> ReplayOutcome {
        match decl {
            ExportDecl::Axiom(v) => self.check(|| ConstantInfo::Axiom(v.clone()), name),
            ExportDecl::Definition(v) => self.check(|| ConstantInfo::Definition(v.clone()), name),
            ExportDecl::Theorem(v) => self.check(|| ConstantInfo::Theorem(v.clone()), name),
            ExportDecl::Opaque(v) => self.check(|| ConstantInfo::Opaque(v.clone()), name),
            ExportDecl::Quot(v) => {
                // The first record of a primitive's name is held against the
                // installed primitive; a second one declares the name again.
                let res = if self.quot_records.contains(name) {
                    Err(SeamFailure::Reason(format!(
                        "declares '{name}' again: an earlier quot record of this file declared it"
                    )))
                } else {
                    replay_quot_core(&mut self.env, v, self.sharing)
                };
                if res.is_ok() {
                    self.quot_records.insert(name.clone());
                }
                self.finish_group(std::slice::from_ref(&v.common.name), res)
            }
            ExportDecl::Inductive(bundle) => {
                let names: Vec<Name> = bundle_names(bundle);
                let res = replay_inductive_core(&mut self.env, bundle, self.sharing);
                self.finish_group(&names, res)
            }
            // C22: the reader refused to materialize this declaration (its
            // kernel trees exceed the per-declaration budget). Defer every
            // name it would have introduced so dependents cascade as
            // DEFERRED_DEPENDENCY — exactly like any other named-unsupported
            // declaration, and never a rejection.
            ExportDecl::Oversized(v) => {
                self.defer_all(&v.names);
                ReplayOutcome::Unsupported { feature: v.feature }
            }
        }
    }

    /// Check a declaration (`oxilean_kernel::check::check`), add it
    /// ([`KernelEnvMut::add_checked`]) and map the result to a [`ReplayOutcome`],
    /// cascading deferrals/rejections for unknown constants whose declarations
    /// were themselves unsupported/rejected.
    ///
    /// `make` builds the declaration to check; it is called once per attempt.
    ///
    /// A second attempt is made in exactly one situation: the first one
    /// FAILED, the reducer's chain cap had fired during it, and the budget is
    /// not spent. The cap cuts a head-reduction chain off after a fixed
    /// number of steps, which is what lets definitional equality give up on a
    /// reduction that is going nowhere — but the chain it cut may instead be
    /// a long, cheap computation the proof depends on (a `decide` proof
    /// iterating `Nat.rec` tens of thousands of times), and then the failure
    /// says nothing about the proof. The second attempt runs under a fresh
    /// budget with the cap lifted, so the budget alone bounds the chain. Its
    /// result is the declaration's result: checked, a genuine rejection, or a
    /// named resource limit. Nothing was added to the environment by the
    /// failed first attempt, so the second starts from the same state.
    ///
    /// The other conditions only save that work: with the budget spent (the
    /// clock is read) or a storage failure in the environment, a second
    /// attempt would end in refusals of its own, but the declaration has had
    /// its time, or cannot be accepted any more.
    fn check<F: Fn() -> ConstantInfo>(&mut self, make: F, own_name: &Name) -> ReplayOutcome {
        let first_ci = make();
        if let ConstantInfo::Axiom(av) = &first_ci {
            if let Some(reason) = validate_quot_sound_axiom(&self.env, av) {
                // At a limit the comparison was cut short: no rejection.
                return self
                    .map_failure(std::slice::from_ref(own_name), SeamFailure::Reason(reason));
            }
        }
        let mut result = check_and_add(&mut self.env, first_ci);
        if let Err(e) = &result {
            let cap_cut_a_chain = oxilean_kernel::fuel::reduction_limit_hit()
                && !oxilean_kernel::fuel::is_spent()
                && oxilean_kernel::fuel::is_metered()
                && self.env.storage_failure().is_none();
            if cap_cut_a_chain && !self.has_known_cause(e) {
                self.arm_budgets();
                oxilean_kernel::fuel::set_reduction_cap(false);
                result = check_and_add(&mut self.env, make());
                oxilean_kernel::fuel::set_reduction_cap(true);
            }
        }
        match result {
            Ok(()) => ReplayOutcome::Checked,
            Err(e) => self.map_failure(std::slice::from_ref(own_name), SeamFailure::Kernel(e)),
        }
    }

    /// Whether a kernel error is already accounted for by an earlier
    /// declaration: an unknown constant that was itself deferred or rejected.
    fn has_known_cause(&self, e: &KernelError) -> bool {
        match e {
            KernelError::UnknownConstant(n) => {
                self.deferred.contains(n) || self.rejected.contains(n)
            }
            _ => false,
        }
    }

    /// Map a group failure (quot / inductive bundle) onto an outcome, updating
    /// the cascade sets for every name the group would have introduced.
    fn finish_group(&mut self, names: &[Name], res: Result<(), SeamFailure>) -> ReplayOutcome {
        match res {
            Ok(()) => ReplayOutcome::Checked,
            Err(failure) => self.map_failure(names, failure),
        }
    }

    fn map_failure(&mut self, own_names: &[Name], failure: SeamFailure) -> ReplayOutcome {
        // A failure at a resource limit is a NAMED unsupported verdict, never
        // a rejection. With the fuel budget or the deadline spent the kernel's
        // answers were cut answers, or it refused for that reason alone, so
        // the error only means "this build refused to spend more resources
        // on this declaration". A deadline that has passed counts although
        // no question of the kernel saw it: the kernel's refusal may then be
        // a genuine one, but the declaration was over its time, and that is
        // what is reported. The same holds when the reducer cut a
        // reduction short at one of its own limits — the nesting depth, or
        // the chain length where the check could not be repeated without
        // that cap (no budget armed; see `Self::check`): the term it
        // returned is not a normal form, so the comparison that failed
        // afterwards is not a verdict either; nor is it after a literal
        // operation was left stuck for the size of its result. And over an
        // environment that could not read a constant no failure is one: ANY
        // lookup may be the one that was answered "not declared", so the
        // environment is asked, not the error. The known-cause outcomes — a
        // dependency that was itself deferred or rejected — take precedence.
        let known_cause = match &failure {
            SeamFailure::Kernel(e) => self.has_known_cause(e),
            SeamFailure::Reason(_) => false,
        };
        if !known_cause {
            if let Some(feature) = no_verdict_feature(&self.env) {
                self.defer_all(own_names);
                return ReplayOutcome::Unsupported { feature };
            }
        }
        match failure {
            SeamFailure::Kernel(KernelError::UnknownConstant(n)) if self.deferred.contains(&n) => {
                self.defer_all(own_names);
                ReplayOutcome::Unsupported {
                    feature: DEFERRED_DEPENDENCY,
                }
            }
            SeamFailure::Kernel(KernelError::UnknownConstant(n)) if self.rejected.contains(&n) => {
                self.reject_all(own_names);
                ReplayOutcome::Rejected {
                    reason: format!("depends on rejected declaration '{n}'"),
                }
            }
            SeamFailure::Kernel(e) => {
                self.reject_all(own_names);
                ReplayOutcome::Rejected {
                    reason: render_kernel_error(&e),
                }
            }
            SeamFailure::Reason(reason) => {
                self.reject_all(own_names);
                ReplayOutcome::Rejected { reason }
            }
        }
    }

    fn defer_all(&mut self, names: &[Name]) {
        for n in names {
            self.deferred.insert(n.clone());
        }
    }

    fn reject_all(&mut self, names: &[Name]) {
        for n in names {
            self.rejected.insert(n.clone());
        }
    }
}

/// All names an inductive bundle introduces (types, constructors, recursors).
fn bundle_names(bundle: &InductiveBundle) -> Vec<Name> {
    bundle
        .types
        .iter()
        .map(|t| t.common.name.clone())
        .chain(bundle.ctors.iter().map(|c| c.common.name.clone()))
        .chain(bundle.recs.iter().map(|r| r.common.name.clone()))
        .collect()
}

/// Every name a record declares.
fn declared_names(decl: &ExportDecl) -> Vec<Name> {
    match decl {
        ExportDecl::Axiom(v) => vec![v.common.name.clone()],
        ExportDecl::Definition(v) => vec![v.common.name.clone()],
        ExportDecl::Theorem(v) => vec![v.common.name.clone()],
        ExportDecl::Opaque(v) => vec![v.common.name.clone()],
        ExportDecl::Quot(v) => vec![v.common.name.clone()],
        ExportDecl::Inductive(bundle) => bundle_names(bundle),
        ExportDecl::Oversized(v) => v.names.clone(),
    }
}

/// Every term a record carries: its types, its values, and the right-hand
/// sides of its recursor rules. (An oversized record carries none: its terms
/// were never built.)
fn declared_terms(decl: &ExportDecl) -> Vec<&Expr> {
    match decl {
        ExportDecl::Axiom(v) => vec![&v.common.ty],
        ExportDecl::Definition(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Theorem(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Opaque(v) => vec![&v.common.ty, &v.value],
        ExportDecl::Quot(v) => vec![&v.common.ty],
        ExportDecl::Inductive(bundle) => {
            let mut terms: Vec<&Expr> = Vec::new();
            terms.extend(bundle.types.iter().map(|t| &t.common.ty));
            terms.extend(bundle.ctors.iter().map(|c| &c.common.ty));
            for r in &bundle.recs {
                terms.push(&r.common.ty);
                terms.extend(r.rules.iter().map(|rule| &rule.rhs));
            }
            terms
        }
        ExportDecl::Oversized(_) => Vec::new(),
    }
}

/// Replay a whole [`ExportFile`] into a fresh, empty environment, returning a
/// per-declaration [`ReplayReport`].
///
/// If creating the replayer fails the error is surfaced as a `Rejected`
/// outcome on a synthetic first entry so the caller still gets a report,
/// never a panic.
#[must_use]
pub fn replay_file(file: &ExportFile) -> ReplayReport {
    replay_file_with(file, Sharing::Equal)
}

/// [`replay_file`] at the strength `sharing` ([`Sharing::Eqv`] for a
/// LeanExport file, whose expressions are shared by `Expr.eqv`).
#[must_use]
pub fn replay_file_with(file: &ExportFile, sharing: Sharing) -> ReplayReport {
    let mut report = ReplayReport::default();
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
            return report;
        }
    };
    replayer.set_sharing(sharing);

    for decl in &file.decls {
        let entry = replayer.replay(decl);
        report.entries.push(entry);
    }
    report
}

/// Replay one declaration into `env` (stateless convenience; no deferral
/// cascade — prefer [`Replayer`] for whole files). Records of the kernel's
/// own constants are compared at [`Sharing::Equal`].
#[must_use]
pub fn replay_decl<E: KernelEnvMut>(env: &mut E, decl: &ExportDecl) -> ReplayEntry {
    // This entry point arms no budget of its own (the caller may have armed
    // one), but a reduction-limit hit left over from an earlier declaration
    // must not be read as this declaration's.
    oxilean_kernel::fuel::clear_reduction_limit();
    let name = decl.primary_name();
    let kind = decl.kind_label();
    let outcome = match decl {
        ExportDecl::Axiom(v) => check_one(env, ConstantInfo::Axiom(v.clone())),
        ExportDecl::Definition(v) => check_one(env, ConstantInfo::Definition(v.clone())),
        ExportDecl::Theorem(v) => check_one(env, ConstantInfo::Theorem(v.clone())),
        ExportDecl::Opaque(v) => check_one(env, ConstantInfo::Opaque(v.clone())),
        ExportDecl::Quot(_) => wave3b::replay_quot(env, decl),
        ExportDecl::Inductive(_) => wave3b::replay_inductive(env, decl),
        ExportDecl::Oversized(v) => ReplayOutcome::Unsupported { feature: v.feature },
    };
    ReplayEntry {
        name,
        kind,
        outcome,
    }
}

/// The named feature that accounts for a failure that is no verdict on the
/// proof, if there is one: [`STORAGE_FAILURE`] when `env` could not read one of
/// its constants, else the resource limit the check ran into
/// ([`resource_limit_feature`]).
fn no_verdict_feature(env: &dyn KernelEnv) -> Option<&'static str> {
    if env.storage_failure().is_some() {
        Some(STORAGE_FAILURE)
    } else {
        resource_limit_feature()
    }
}

/// The named resource-limit feature that accounts for a failure, if the
/// current declaration ran into one: [`TERM_DEPTH_LIMIT`] when a term was
/// deeper than the thread allows (which also spends the budget, so it is
/// asked first), [`RESOURCE_LIMIT`] when the fuel budget is spent or the
/// deadline has passed (the clock is read here), [`REDUCTION_LIMIT`] when the
/// reducer cut a reduction short at one of its own limits or left a literal
/// operation stuck for the size of its result. A failure reached
/// in any of these states is not reported as a verdict on the proof.
fn resource_limit_feature() -> Option<&'static str> {
    if oxilean_kernel::fuel::term_depth_limit_hit() {
        Some(TERM_DEPTH_LIMIT)
    } else if oxilean_kernel::fuel::is_spent() {
        Some(RESOURCE_LIMIT)
    } else if oxilean_kernel::fuel::reduction_limit_hit()
        || oxilean_kernel::fuel::literal_size_limit_hit()
    {
        Some(REDUCTION_LIMIT)
    } else {
        None
    }
}

/// The limit the current thread's last check had reached when it ended, by
/// its named feature, or `None`: read from the kernel's latches, without
/// sampling the clock, so asking changes nothing.
///
/// Asked right after [`Replayer::replay`] or [`replay_decl`], it tells of an
/// ACCEPTED declaration whether a budget was spent ([`TERM_DEPTH_LIMIT`],
/// [`RESOURCE_LIMIT`]: never, see [`Replayer::set_per_decl_fuel`]) or whether
/// the reducer cut a reduction short on the way ([`REDUCTION_LIMIT`]: what a
/// cut reduction returns is equal to the term it began with, so equalities
/// shown through it hold, and the kernel concludes nothing from its not being
/// a normal form). Reports count the second kind. A literal operation left
/// stuck on the way (`oxilean_kernel::fuel::literal_size_limit_hit`) is not
/// told of here.
#[must_use]
pub fn limit_reached() -> Option<&'static str> {
    if oxilean_kernel::fuel::term_depth_limit_hit() {
        Some(TERM_DEPTH_LIMIT)
    } else if oxilean_kernel::fuel::was_exhausted() {
        Some(RESOURCE_LIMIT)
    } else if oxilean_kernel::fuel::reduction_limit_hit() {
        Some(REDUCTION_LIMIT)
    } else {
        None
    }
}

/// Check a declaration, add it, and map the result to a [`ReplayOutcome`].
fn check_one<E: KernelEnvMut>(env: &mut E, ci: ConstantInfo) -> ReplayOutcome {
    if let ConstantInfo::Axiom(av) = &ci {
        if let Some(reason) = validate_quot_sound_axiom(env, av) {
            // At a limit the comparison was cut short: no rejection.
            return match no_verdict_feature(env) {
                Some(feature) => ReplayOutcome::Unsupported { feature },
                None => ReplayOutcome::Rejected { reason },
            };
        }
    }
    match check_and_add(env, ci) {
        Ok(()) => ReplayOutcome::Checked,
        Err(e) => match no_verdict_feature(env) {
            Some(feature) => ReplayOutcome::Unsupported { feature },
            None => ReplayOutcome::Rejected {
                reason: render_kernel_error(&e),
            },
        },
    }
}

/// The driver's own last question before a declaration is reported
/// `Checked` and added: is the budget spent, or could the environment not read
/// a constant? The kernel asks it at the end of
/// every check; what the driver does after that (cloning and comparing
/// records) charges the same budget, takes time under the same deadline and
/// looks constants up. The error is mapped to the named feature like any other
/// ([`no_verdict_feature`]).
#[allow(clippy::result_large_err)] // KernelError is large; replay is not a hot error path
fn refuse_if_unfinished(env: &dyn KernelEnv) -> Result<(), KernelError> {
    if oxilean_kernel::fuel::is_spent() {
        return Err(KernelError::Other(
            "per-declaration resource budget exhausted".to_string(),
        ));
    }
    refuse_storage_failure(env)
}

/// Lean `environment::add_axiom` / `add_definition` / `add_theorem` /
/// `add_opaque` up to the environment's `add_core`: check `ci` against `env`
/// (`oxilean_kernel::check::check`) and add it.
#[allow(clippy::result_large_err)]
fn check_and_add<E: KernelEnvMut>(env: &mut E, ci: ConstantInfo) -> Result<(), KernelError> {
    let name = ci.name().clone();
    let checked = check(&*env, ci)?;
    refuse_if_unfinished(&*env)?;
    env.add_checked(checked).map_err(|e| match e {
        EnvError::DuplicateDeclaration(_) => {
            KernelError::Other(format!("duplicate declaration: {name}"))
        }
        EnvError::NotFound(_) => KernelError::Other(format!("declaration not found: {name}")),
        EnvError::InvalidQuotient(msg) => KernelError::Other(msg),
        e @ EnvError::StillReferenced { .. } => KernelError::Other(e.to_string()),
    })
}

/// Render a [`KernelError`] into a compact human-readable string.
fn render_kernel_error(e: &KernelError) -> String {
    format!("{e:?}")
}

// ---------------------------------------------------------------------------
// Group failures (quotients and inductive bundles).
// ---------------------------------------------------------------------------

/// A group replay failure, before cascade mapping.
enum SeamFailure {
    /// A kernel error (subject to the `UnknownConstant` cascade).
    Kernel(KernelError),
    /// A rejection with a pre-rendered reason (no cascade applies).
    Reason(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::Checked;
    use oxilean_kernel::{fuel, BinderInfo, DefinitionSafety, DefinitionVal, Level, Literal};
    use oxilean_kernel::{ConstantVal, LiteralFacts, Node, ReducibilityHint};
    use std::cell::Cell;
    use std::time::Duration;

    /// An environment that fails during the check, if `fails`: not yet when
    /// the references are looked at, before anything is reduced, but from the
    /// second question on. (Another user of the same library met the failure.)
    struct Stored {
        env: Environment,
        fails: bool,
        asked: Cell<bool>,
    }

    impl KernelEnv for Stored {
        fn find(&self, name: &Name) -> Option<&ConstantInfo> {
            self.env.find(name)
        }
        fn quot_initialized(&self) -> bool {
            self.env.quot_initialized()
        }
        fn literal_facts(&self) -> &LiteralFacts {
            self.env.literal_facts()
        }
        fn storage_failure(&self) -> Option<String> {
            let before = self.asked.replace(true);
            (self.fails && before).then(|| "gone".to_string())
        }
    }

    impl KernelEnvMut for Stored {
        fn add_checked(&mut self, c: Checked) -> Result<(), EnvError> {
            self.env.add_checked(c)
        }
        fn mark_quot_initialized(&mut self) {
            KernelEnvMut::mark_quot_initialized(&mut self.env);
        }
    }

    /// A second attempt is made while there is time, and not after the
    /// deadline has passed unseen by the kernel (`is_spent` reads the clock),
    /// nor over an environment with a storage failure. The verdict is the same
    /// either way, so the attempts are counted.
    #[test]
    fn no_second_attempt_that_cannot_be_accepted() {
        let app = |f: Expr, a: Expr| Expr::App(Node::new(f), Node::new(a));
        let cnst = |s: &str| Expr::Const(Name::from_str(s), vec![]);
        let number = |v| Expr::Lit(Literal::nat(v));
        let arrow = |d: Expr, c: Expr| {
            Expr::Pi(
                BinderInfo::Default,
                Name::str("_"),
                Node::new(d),
                Node::new(c),
            )
        };
        let type0 = || Expr::Sort(Level::succ(Level::zero()));
        let common = |name: &str, ty: Expr| ConstantVal {
            name: Name::from_str(name),
            level_params: vec![],
            ty,
        };
        // d : T (Nat.add 1 1) := t, with t : T 2: the sum is not computed
        // when no reduction may be nested in another.
        let sum = app(app(cnst("Nat.add"), number(1)), number(1));
        let mut env = Environment::new();
        for (name, ty) in [
            ("Nat", type0()),
            (
                "Nat.add",
                arrow(cnst("Nat"), arrow(cnst("Nat"), cnst("Nat"))),
            ),
            ("T", arrow(cnst("Nat"), type0())),
            ("t", app(cnst("T"), number(2))),
        ] {
            let ci = ConstantInfo::Axiom(oxilean_kernel::AxiomVal {
                common: common(name, ty),
                is_unsafe: false,
            });
            env.add_constant(ci).expect("a new name");
        }
        let attempts = |time: Option<Duration>, fails: bool| {
            let made = Cell::new(0);
            let mut r = Replayer::with_env(Stored {
                env: env.clone(),
                fails,
                asked: Cell::new(false),
            });
            r.set_per_decl_fuel(Some(1 << 40));
            r.set_per_decl_time_budget(time);
            r.arm_budgets();
            fuel::set_reduction_nesting_limit(Some(0));
            let outcome = r.check(
                || {
                    made.set(made.get() + 1);
                    ConstantInfo::Definition(DefinitionVal {
                        common: common("d", app(cnst("T"), sum.clone())),
                        value: cnst("t"),
                        hints: ReducibilityHint::Abbrev,
                        safety: DefinitionSafety::Safe,
                        all: vec![Name::str("d")],
                    })
                },
                &Name::str("d"),
            );
            fuel::set_reduction_nesting_limit(None);
            fuel::set_budget(None);
            oxilean_kernel::deadline::set_deadline(None);
            (outcome, made.get())
        };
        let limit = |feature| ReplayOutcome::Unsupported { feature };
        assert_eq!(attempts(None, false), (limit(REDUCTION_LIMIT), 2));
        let late = Some(Duration::ZERO);
        assert_eq!(attempts(late, false), (limit(RESOURCE_LIMIT), 1));
        assert_eq!(attempts(None, true), (limit(STORAGE_FAILURE), 1));
    }
}
