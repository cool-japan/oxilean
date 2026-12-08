//! [`present`]: the one function that maps a [`Blame`] to the severity and the surface text of
//! a diagnostic (section 2.3 of the design).
//!
//! | Blame | Severity | Surface text |
//! |---|---|---|
//! | `User(WrittenSorry)` | warning | Lean's "declaration uses `sorry`" |
//! | `User(_)` | error | Lean's message, as the certificate's site wrote it |
//! | `Limit(NoProofTerm)` | warning | `unverified proof: …` |
//! | `Limit(UnsupportedTactic)`, step | error | `unsupported tactic: <name>` |
//! | `Limit(CouldNotCheck / KernelRejected / UnreadContext)`, step | error | `OxiLean could not check this step: <what>. Lean may accept it.` |
//! | `Limit(_)`, other step | error | the sentence that names the construct |
//! | `Limit(_)`, declaration or command | error | `not elaborated: <what>` |
//! | `Limit(_)`, `#`-command | information | the sentence that names what OxiLean does not run |
//! | `Answer` | information | the answer of a `#`-command (`e : T`) |
//! | `Parser` | error | `parse error: …` |
//!
//! Named outcomes stay errors: whether they should be is a question the user has not decided
//! (the documentation says so).

use super::{certify_written_sorry, Blame, CertKind, Limit, LimitKind, Seal};
use crate::frontend::{DiagnosticCause, FrontendDiagnostic, Severity};
use oxilean_parse::{ByteRange, LspRange, Span};

/// Where a diagnostic stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Site {
    /// A declaration, a term of it, or a command.
    Declaration,
    /// A step of a tactic block.
    Step,
    /// A `#`-command (`#check`, `#eval`, …): it declares nothing, and what OxiLean does not
    /// run there is an information, never a failure of the file.
    Command,
}

/// The range of a diagnostic and the command it belongs to.
#[derive(Clone, Debug)]
pub struct Place {
    /// Index of the command (`None` for a parse error).
    pub decl: Option<usize>,
    /// The range (character offsets).
    pub span: Span,
    /// The same range in UTF-8 bytes.
    pub bytes: ByteRange,
    /// The same range as LSP positions.
    pub range: LspRange,
    /// Whether the range is the precise place rather than the whole command.
    pub precise: bool,
}

/// The diagnostic for a failure charged by `blame`, with the text `body` (the error's own
/// words), at `place`.
pub fn present(
    blame: Blame,
    site: Site,
    body: &str,
    cause: DiagnosticCause,
    place: Place,
) -> FrontendDiagnostic {
    let (severity, message) = surface(&blame, site, body);
    FrontendDiagnostic {
        severity,
        cause,
        message,
        blame,
        decl: place.decl,
        span: place.span,
        bytes: place.bytes,
        range: place.range,
        precise: place.precise,
        _seal: Seal(()),
    }
}

/// The severity and surface text of a failure (see the module documentation).
fn surface(blame: &Blame, site: Site, body: &str) -> (Severity, String) {
    match blame {
        Blame::User(cert) if cert.kind() == CertKind::WrittenSorry => {
            (Severity::Warning, body.to_string())
        }
        Blame::User(_) => (Severity::Error, body.to_string()),
        Blame::Answer => (Severity::Information, body.to_string()),
        Blame::Limit(_) if site == Site::Command => (Severity::Information, body.to_string()),
        Blame::Limit(limit) => match (limit.kind, site) {
            (LimitKind::NoProofTerm, _) => (Severity::Warning, body.to_string()),
            (LimitKind::UnsupportedTactic, Site::Step) => (Severity::Error, body.to_string()),
            (
                LimitKind::CouldNotCheck | LimitKind::KernelRejected | LimitKind::UnreadContext,
                Site::Step,
            ) if !body.starts_with("OxiLean ") => (Severity::Error, step_not_checked(body)),
            (_, Site::Step) => (Severity::Error, body.to_string()),
            (_, Site::Declaration | Site::Command) => {
                (Severity::Error, prefixed("not elaborated: ", body))
            }
        },
        Blame::Parser => (Severity::Error, prefixed("parse error: ", body)),
    }
}

/// The surface text of a step OxiLean could not check, with the failure's own words `what`.
/// The first line carries the sentence; further lines (a goal) follow it.
pub fn step_not_checked(what: &str) -> String {
    let (first, rest) = match what.split_once('\n') {
        Some((first, rest)) => (first, Some(rest.trim_matches('\n'))),
        None => (what, None),
    };
    let first = first.trim_end().trim_end_matches(['.', ':']);
    match rest {
        Some(rest) if !rest.is_empty() => {
            format!("OxiLean could not check this step: {first}. Lean may accept it.\n{rest}")
        }
        _ => format!("OxiLean could not check this step: {first}. Lean may accept it."),
    }
}

/// `text` with `prefix` in front, unless it already starts with it.
fn prefixed(prefix: &str, text: &str) -> String {
    // A text that already opens with the words of the prefix ("parse error: …") is not prefixed
    // again ("parse error: parse error: …").
    if text.starts_with(prefix.trim_end_matches(": ")) {
        text.to_string()
    } else {
        format!("{prefix}{text}")
    }
}

/// Who the failure of `cause` is charged to, as the error it carries says: the certificate of a
/// user error, else the limit. `body` names the limit of a cause that carries none (a kernel
/// rejection, a placeholder without a session).
pub fn blame_of(cause: &DiagnosticCause, body: &str) -> Blame {
    match cause {
        DiagnosticCause::Parse(_) => Blame::Parser,
        DiagnosticCause::Elaboration(e) => e.blame(),
        DiagnosticCause::Tactic(d) => d.error.kind.blame(),
        DiagnosticCause::Kernel(_) => Blame::Limit(Limit::new(LimitKind::KernelRejected, body)),
        DiagnosticCause::UsesSorry(_) => Blame::User(certify_written_sorry()),
        DiagnosticCause::Unverified(_) => Blame::Limit(Limit::new(LimitKind::NoProofTerm, body)),
        DiagnosticCause::Unimplemented(_) => {
            Blame::Limit(Limit::new(LimitKind::NotElaborated, body))
        }
        DiagnosticCause::Answer(_) => Blame::Answer,
    }
}

/// [`present`] with the blame and the site read off `cause` ([`blame_of`]).
pub fn present_cause(cause: DiagnosticCause, body: &str, place: Place) -> FrontendDiagnostic {
    let blame = blame_of(&cause, body);
    let site = match cause {
        DiagnosticCause::Tactic(_) => Site::Step,
        _ => Site::Declaration,
    };
    present(blame, site, body, cause, place)
}
