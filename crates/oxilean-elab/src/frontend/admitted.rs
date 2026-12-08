//! Admitted declarations in the frontend's output (see [`crate::admit`]): their diagnostics, the
//! counts per reason, the name range Lean reports a declaration's warnings at, the dependencies
//! on proofs the kernel did not check, and the one rule of the commands that promise
//! verification ([`FileElab::first_blocker`]).

use super::types::{DeclElab, DeclStatus, DiagnosticCause, FileElab, FrontendDiagnostic, Severity};
use crate::admit::{AdmitReason, AdmitReasons, AdmittedPart};
use crate::verdict::{Blame, Limit, LimitKind};
use oxilean_kernel::{Environment, Expr, Name};
use oxilean_parse::{ByteRange, PositionMap, Span};
use std::collections::HashMap;
use std::fmt;

/// Lean's warning "declaration uses `sorry`": the declaration has a `sorry` the user wrote (and
/// the command reported no error, as in `Lean.warnIfUsesSorry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SorryUse {
    /// The source ranges of the user's `sorry`s (those with a known range).
    pub sorries: Vec<ByteRange>,
}

impl fmt::Display for SorryUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("declaration uses `sorry`")
    }
}

impl std::error::Error for SorryUse {}

/// A declaration with a tactic proof that ran to the end but that the kernel did not check,
/// because OxiLean's tactics do not build proof terms yet ([`AdmitReason::TacticWithoutTerm`]).
/// No counterpart in Lean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedProof {
    /// The source ranges of the admitted `by` blocks (those with a known range).
    pub blocks: Vec<ByteRange>,
}

/// The text of the [`UnverifiedProof`] diagnostic.
pub const UNVERIFIED_MESSAGE: &str = "the tactic proof ran to the end but was not checked by the \
kernel: OxiLean's tactics do not build proof terms yet";

impl fmt::Display for UnverifiedProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(UNVERIFIED_MESSAGE)
    }
}

/// A declaration with a placeholder for a term OxiLean cannot build yet
/// ([`AdmitReason::Unimplemented`]); the kernel checked the rest. No counterpart in Lean. A
/// command that promises verification fails on it, as on an [`UnverifiedProof`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnimplementedPart {
    /// What stands in place of a term, each once, in the order of [`Placeholder::ALL`](crate::admit::Placeholder::ALL).
    pub what: Vec<crate::admit::Placeholder>,
    /// Their source ranges (those with a known range).
    pub at: Vec<ByteRange>,
}

impl fmt::Display for UnimplementedPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what: Vec<&str> = self.what.iter().map(|p| p.describe()).collect();
        write!(
            f,
            "not checked by the kernel: OxiLean cannot build {} yet",
            what.join(", ")
        )
    }
}

impl std::error::Error for UnimplementedPart {}

impl std::error::Error for UnverifiedProof {}

/// How many declarations were admitted for each reason (a declaration with several reasons is
/// counted under each).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AdmittedCounts {
    /// With a `sorry` the user wrote.
    pub user_sorry: usize,
    /// With a failed proof admitted after its errors.
    pub proof_failed: usize,
    /// With a tactic proof the kernel did not check (no proof term).
    pub without_term: usize,
    /// With a term that failed to elaborate (admitted after its error).
    pub elab_error: usize,
    /// With a placeholder for a term OxiLean cannot build yet.
    pub unimplemented: usize,
    /// With a `by` block stopped by the named outcome "unsupported" (no step failed).
    pub unsupported_tactic: usize,
}

impl AdmittedCounts {
    /// The count for `reason`.
    pub fn get(&self, reason: AdmitReason) -> usize {
        match reason {
            AdmitReason::UserSorry => self.user_sorry,
            AdmitReason::ProofFailed => self.proof_failed,
            AdmitReason::TacticWithoutTerm => self.without_term,
            AdmitReason::ElabError => self.elab_error,
            AdmitReason::Unimplemented => self.unimplemented,
            AdmitReason::UnsupportedTactic => self.unsupported_tactic,
        }
    }
}

/// What makes a command that promises verification fail (see [`FileElab::first_blocker`]).
#[derive(Clone, Copy, Debug)]
pub enum CheckBlocker<'a> {
    /// An error diagnostic (parse, elaboration, kernel, tactic).
    Error(&'a FrontendDiagnostic),
    /// A declaration whose tactic proof the kernel did not check ([`UnverifiedProof`]), or
    /// with a placeholder ([`UnimplementedPart`]).
    Unverified(&'a FrontendDiagnostic),
    /// A declaration the kernel accepted that uses, directly or through other constants, a
    /// constant of the environment whose proof was admitted by the elaborator (a failed or
    /// unverified proof of an earlier file sharing the environment).
    UnverifiedDependency {
        /// Index into [`FileElab::decls`].
        decl: usize,
        /// The constants it uses whose proofs were not checked.
        on: &'a [Name],
    },
}

impl CheckBlocker<'_> {
    /// The byte offset it starts at in the source (for source order).
    fn start(&self, file: &FileElab) -> usize {
        match self {
            CheckBlocker::Error(d) | CheckBlocker::Unverified(d) => d.bytes.start,
            CheckBlocker::UnverifiedDependency { decl, .. } => {
                file.decls.get(*decl).map_or(usize::MAX, |d| d.bytes.start)
            }
        }
    }
}

impl FileElab {
    /// The number of declarations admitted for `reason`.
    pub fn admitted_count(&self, reason: AdmitReason) -> usize {
        self.admitted_counts().get(reason)
    }

    /// The number of declarations admitted for each reason.
    pub fn admitted_counts(&self) -> AdmittedCounts {
        let mut counts = AdmittedCounts::default();
        for d in &self.decls {
            if let DeclStatus::Admitted(r) = d.status {
                counts.user_sorry += usize::from(r.user_sorry);
                counts.proof_failed += usize::from(r.proof_failed);
                counts.without_term += usize::from(r.without_term);
                counts.elab_error += usize::from(r.elab_error);
                counts.unimplemented += usize::from(r.unimplemented);
                counts.unsupported_tactic += usize::from(r.unsupported_tactic);
            }
        }
        counts
    }

    /// The rule of every command that promises verification (`oxilean check`, the build step,
    /// `oxilake check`): the first thing in source order that makes the file fail, or `None`
    /// when it passes.
    ///
    /// - Every error fails it (as before).
    /// - A declaration admitted because OxiLean could not check its tactic proof, or with a
    ///   placeholder for a term OxiLean cannot build yet, fails it
    ///   ([`CheckBlocker::Unverified`]), and so does a declaration that uses a constant whose
    ///   proof the elaborator admitted ([`CheckBlocker::UnverifiedDependency`]): success would
    ///   claim a verification that did not happen.
    /// - A declaration whose only admitted parts are the user's own `sorry` passes, with Lean's
    ///   warning, as in Lean.
    ///
    /// The LSP analysis, the WebAssembly `check` and the infoview show the diagnostics and do
    /// not fail on them.
    pub fn first_blocker(&self) -> Option<CheckBlocker<'_>> {
        let mut candidates: Vec<CheckBlocker<'_>> = Vec::new();
        if let Some(d) = self
            .diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
        {
            candidates.push(CheckBlocker::Error(d));
        }
        if let Some(d) = self.diagnostics.iter().find(|d| {
            matches!(
                d.cause,
                DiagnosticCause::Unverified(_) | DiagnosticCause::Unimplemented(_)
            )
        }) {
            candidates.push(CheckBlocker::Unverified(d));
        }
        if let Some((decl, d)) = self
            .decls
            .iter()
            .enumerate()
            .find(|(_, d)| !d.unverified_deps.is_empty())
        {
            candidates.push(CheckBlocker::UnverifiedDependency {
                decl,
                on: &d.unverified_deps,
            });
        }
        candidates.into_iter().min_by_key(|c| c.start(self))
    }
}

/// The span of the declaration name starting at token `at`, with the `.component`s written right
/// after it (`Foo.a3`, which the lexer may give as `Foo` `.` `a3`).
fn dotted_name_span(tokens: &[oxilean_parse::Token], at: usize) -> Span {
    use oxilean_parse::tokens::TokenKind as T;
    let mut span = tokens[at].span.clone();
    let mut j = at;
    while let (Some(dot), Some(next)) = (tokens.get(j + 1), tokens.get(j + 2)) {
        let adjacent = dot.span.start == span.end && next.span.start == dot.span.end;
        if !(adjacent && matches!(dot.kind, T::Dot) && matches!(next.kind, T::Ident(_))) {
            break;
        }
        span.end = next.span.end;
        j += 2;
    }
    span
}

/// The index of the token after `instance`'s priority `(priority := p)` when one starts at token
/// `at`, else `at` (Lean's grammar: `instance (priority := p)? declId? …`).
fn after_instance_priority(tokens: &[oxilean_parse::Token], at: usize) -> usize {
    use oxilean_parse::tokens::TokenKind as T;
    let opens = matches!(tokens.get(at).map(|t| &t.kind), Some(T::LParen))
        && matches!(tokens.get(at + 1).map(|t| &t.kind), Some(T::Ident(p)) if p == "priority");
    if !opens {
        return at;
    }
    let mut depth = 0usize;
    for (j, tok) in tokens.iter().enumerate().skip(at) {
        match tok.kind {
            T::LParen => depth += 1,
            T::RParen => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return j + 1;
                }
            }
            _ => {}
        }
    }
    at
}

/// The range Lean reports a declaration's own warnings at (its `selection` range): the name as
/// written (after modifiers and attributes, unqualified inside a `namespace`), or the keyword of
/// a command without a name (`example`, an anonymous `instance`).
pub(super) fn name_bytes(positions: &PositionMap, source_span: &Span) -> Option<ByteRange> {
    use oxilean_parse::tokens::TokenKind as T;
    let bytes = positions.span_to_bytes(source_span);
    let text = positions.text().get(bytes.start..bytes.end)?;
    let tokens = oxilean_parse::Lexer::new(text).tokenize();
    let to_bytes = |span: &Span| {
        let start = source_span.start + span.start;
        let end = source_span.start + span.end;
        positions.span_to_bytes(&Span::new(start, end, span.line, span.column))
    };
    const MODIFIERS: &[&str] = &[
        "private",
        "protected",
        "noncomputable",
        "partial",
        "unsafe",
        "nonrec",
        "scoped",
        "local",
    ];
    let mut i = 0;
    let mut depth = 0usize;
    while let Some(tok) = tokens.get(i) {
        match &tok.kind {
            T::DocComment(_) => {}
            T::At if matches!(tokens.get(i + 1).map(|t| &t.kind), Some(T::LBracket)) => {
                depth += 1;
                i += 1;
            }
            T::LBracket if depth > 0 => depth += 1,
            T::RBracket if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            T::Ident(m) if MODIFIERS.contains(&m.as_str()) => {}
            // `class inductive N`: the name follows `inductive`.
            T::Class if matches!(tokens.get(i + 1).map(|t| &t.kind), Some(T::Inductive)) => {}
            T::Ident(k) if matches!(k.as_str(), "example") => return Some(to_bytes(&tok.span)),
            T::Theorem
            | T::Lemma
            | T::Definition
            | T::Axiom
            | T::Opaque
            | T::Inductive
            | T::Structure
            | T::Class
            | T::Instance => {
                let at = if matches!(tok.kind, T::Instance) {
                    after_instance_priority(&tokens, i + 1)
                } else {
                    i + 1
                };
                return match tokens.get(at) {
                    Some(next) if matches!(next.kind, T::Ident(_)) => {
                        Some(to_bytes(&dotted_name_span(&tokens, at)))
                    }
                    _ => Some(to_bytes(&tok.span)),
                };
            }
            T::Ident(k) if matches!(k.as_str(), "abbrev" | "def" | "instance") => {
                let at = if k == "instance" {
                    after_instance_priority(&tokens, i + 1)
                } else {
                    i + 1
                };
                return match tokens.get(at) {
                    Some(next) if matches!(next.kind, T::Ident(_)) => {
                        Some(to_bytes(&dotted_name_span(&tokens, at)))
                    }
                    _ => Some(to_bytes(&tok.span)),
                };
            }
            _ => return None,
        }
        i += 1;
    }
    None
}

/// The diagnostics of a declaration the kernel accepted with admitted parts: Lean's warning when
/// the user's `sorry` is among them and the command reported no error, and the
/// [`UnverifiedProof`] diagnostic when a tactic proof ran without a term. A failed proof has its
/// errors already.
pub(super) fn push_admitted_diagnostics(
    out: &mut FileElab,
    decl: &DeclElab,
    index: usize,
    reasons: AdmitReasons,
    parts: &[AdmittedPart],
) {
    let has_error = out
        .diagnostics
        .iter()
        .any(|d| d.decl == Some(index) && d.severity == Severity::Error);
    let at = decl.name_bytes.unwrap_or(decl.bytes);
    let ranges = |reason: AdmitReason| -> Vec<ByteRange> {
        parts
            .iter()
            .filter(|p| p.reason == reason)
            .filter_map(|p| p.bytes)
            .collect()
    };
    // The warnings of an admitted declaration: the user's `sorry` (certified: it is written),
    // or a proof OxiLean built no term for (a limit, a warning).
    let mut push = |cause: DiagnosticCause, message: String| {
        let blame = match &cause {
            DiagnosticCause::UsesSorry(_) => Blame::User(crate::verdict::certify_written_sorry()),
            _ => Blame::Limit(Limit::new(LimitKind::NoProofTerm, message.clone())),
        };
        out.diagnostics.push(crate::verdict::present(
            blame,
            crate::verdict::Site::Declaration,
            &message,
            cause,
            crate::verdict::Place {
                decl: Some(index),
                span: out.positions.bytes_to_span(at),
                bytes: at,
                range: out.positions.bytes_to_lsp(at),
                precise: decl.name_bytes.is_some(),
            },
        ));
    };
    if reasons.user_sorry && !has_error {
        let cause = SorryUse {
            sorries: ranges(AdmitReason::UserSorry),
        };
        push(DiagnosticCause::UsesSorry(cause.clone()), cause.to_string());
    }
    if reasons.without_term {
        let cause = UnverifiedProof {
            blocks: ranges(AdmitReason::TacticWithoutTerm),
        };
        push(
            DiagnosticCause::Unverified(cause.clone()),
            format!("unverified proof: {cause}"),
        );
    }
    if reasons.unimplemented {
        let mut what: Vec<crate::admit::Placeholder> =
            parts.iter().filter_map(|p| p.placeholder).collect();
        what.sort();
        what.dedup();
        let cause = UnimplementedPart {
            what,
            at: ranges(AdmitReason::Unimplemented),
        };
        push(
            DiagnosticCause::Unimplemented(cause.clone()),
            format!("unimplemented: {cause}"),
        );
    }
}

/// Which constants of an environment have a value with a proof the elaborator admitted (a
/// synthetic sorry: a failed proof, or a tactic proof without a term), directly or through the
/// constants they use. Built once per run; constants never change once added.
#[derive(Default)]
pub(super) struct DependencyCache {
    unverified: HashMap<Name, bool>,
}

impl DependencyCache {
    /// The constants `exprs` use (directly) whose proofs, or the proofs they depend on, were
    /// admitted by the elaborator; `own` is the declaration itself (skipped).
    pub(super) fn unverified_uses(
        &mut self,
        env: &Environment,
        own: &Name,
        exprs: &[&Expr],
    ) -> Vec<Name> {
        let mut direct = Vec::new();
        for e in exprs {
            constants(e, &mut direct);
        }
        direct.sort_by_key(|n| n.to_string());
        direct.dedup();
        direct
            .into_iter()
            .filter(|n| n != own && self.is_unverified(env, n))
            .collect()
    }

    fn is_unverified(&mut self, env: &Environment, name: &Name) -> bool {
        if let Some(known) = self.unverified.get(name) {
            return *known;
        }
        // Mark first: a cycle (impossible in a kernel environment) cannot recurse forever.
        self.unverified.insert(name.clone(), false);
        let Some(info) = env.find(name) else {
            return false;
        };
        let mut result = false;
        if let Some(value) = info.value() {
            if crate::admit::sorries_in(value).iter().any(|s| s.synthetic) {
                result = true;
            }
        }
        if !result {
            let mut used = Vec::new();
            constants(info.ty(), &mut used);
            if let Some(value) = info.value() {
                constants(value, &mut used);
            }
            used.sort_by_key(|n| n.to_string());
            used.dedup();
            result = used.iter().any(|n| n != name && self.is_unverified(env, n));
        }
        self.unverified.insert(name.clone(), result);
        result
    }
}

/// The constants `e` mentions.
fn constants(e: &Expr, out: &mut Vec<Name>) {
    match e {
        Expr::Const(n, _) => out.push(n.clone()),
        Expr::App(f, a) => {
            constants(f, out);
            constants(a, out);
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            constants(t, out);
            constants(b, out);
        }
        Expr::Let(_, t, v, b) => {
            constants(t, out);
            constants(v, out);
            constants(b, out);
        }
        Expr::Proj(_, _, x) => constants(x, out),
        _ => {}
    }
}
