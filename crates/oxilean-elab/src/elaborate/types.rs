//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use super::functions::*;
use oxilean_kernel::{BinderInfo, Expr, Level, Name};

/// Elaboration error: charged to the user with a certificate, or a limit of OxiLean (see
/// [`crate::verdict`]). There is no free-text variant: every failure says who it is charged to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElabError {
    /// Lean reports this error too (the certificate says why that is certain).
    User(crate::verdict::UserError),
    /// OxiLean could not elaborate or check this: the sentence names what. The user's text may
    /// be right.
    Limit(crate::verdict::Limit),
}
impl ElabError {
    /// Whether the error is a limit of OxiLean rather than an error in the input.
    pub fn is_unsupported(&self) -> bool {
        matches!(self, ElabError::Limit(_))
    }
    /// A limit of `kind` named by `what`.
    pub fn limit(kind: crate::verdict::LimitKind, what: impl Into<String>) -> Self {
        ElabError::Limit(crate::verdict::Limit::new(kind, what))
    }
    /// A form the legacy elaborator has no machinery for, named by `what`.
    pub fn not_elaborated(what: impl Into<String>) -> Self {
        Self::limit(crate::verdict::LimitKind::NotElaborated, what)
    }
    /// A check that failed without a certificate: OxiLean cannot tell whether Lean fails too.
    pub fn could_not_check(what: impl Into<String>) -> Self {
        Self::limit(crate::verdict::LimitKind::CouldNotCheck, what)
    }
    /// Who the error is charged to.
    pub fn blame(&self) -> crate::verdict::Blame {
        match self {
            ElabError::User(u) => crate::verdict::Blame::User(u.cert.clone()),
            ElabError::Limit(l) => crate::verdict::Blame::Limit(l.clone()),
        }
    }
    /// The error's text (Lean's message, or the sentence of the limit).
    pub fn text(&self) -> &str {
        match self {
            ElabError::User(u) => &u.message,
            ElabError::Limit(l) => &l.what,
        }
    }
    /// The certificate kind, when the error is charged to the user.
    pub fn cert_kind(&self) -> Option<crate::verdict::CertKind> {
        match self {
            ElabError::User(u) => Some(u.cert.kind()),
            ElabError::Limit(_) => None,
        }
    }
}
/// Tracks metrics for a single elaboration run over a file.
#[derive(Clone, Debug, Default)]
pub struct ElabRunMetrics {
    /// Total declarations elaborated.
    pub decls_elaborated: u64,
    /// Declarations that failed elaboration.
    pub decls_failed: u64,
    /// Total expressions elaborated.
    pub exprs_elaborated: u64,
    /// Total implicit arguments inserted.
    pub implicits_inserted: u64,
    /// Total metavariables created.
    pub metavars_created: u64,
    /// Total metavariables solved.
    pub metavars_solved: u64,
}
impl ElabRunMetrics {
    /// Create zeroed metrics.
    pub fn new() -> Self {
        Self::default()
    }
    /// Record a declaration elaboration result.
    pub fn record_decl(&mut self, ok: bool) {
        self.decls_elaborated += 1;
        if !ok {
            self.decls_failed += 1;
        }
    }
    /// Success rate for declarations.
    pub fn decl_success_rate(&self) -> f64 {
        if self.decls_elaborated == 0 {
            1.0
        } else {
            (self.decls_elaborated - self.decls_failed) as f64 / self.decls_elaborated as f64
        }
    }
    /// Metavar solve rate.
    pub fn metavar_solve_rate(&self) -> f64 {
        if self.metavars_created == 0 {
            1.0
        } else {
            self.metavars_solved as f64 / self.metavars_created as f64
        }
    }
    /// Merge another metrics object into this one.
    pub fn merge(&mut self, other: &ElabRunMetrics) {
        self.decls_elaborated += other.decls_elaborated;
        self.decls_failed += other.decls_failed;
        self.exprs_elaborated += other.exprs_elaborated;
        self.implicits_inserted += other.implicits_inserted;
        self.metavars_created += other.metavars_created;
        self.metavars_solved += other.metavars_solved;
    }
    /// One-line summary.
    pub fn summary(&self) -> String {
        format!(
            "decls={} failed={} exprs={} implicits={} metavars={}/{} ok={:.1}%",
            self.decls_elaborated,
            self.decls_failed,
            self.exprs_elaborated,
            self.implicits_inserted,
            self.metavars_solved,
            self.metavars_created,
            self.decl_success_rate() * 100.0,
        )
    }
}
