//! The per-file admitting session: the macro-scope counter of the file's sorries and, for every
//! sorry the elaborator made in place of a `by` block, why.
//!
//! The frontend opens a session for one source text ([`begin`]); while it is open, and when the
//! environment declares `sorryAx` and `Lean.Name`, the elaborator builds Lean's sorry terms
//! ([`super::label`]). Without a session (the legacy pipelines of the frontend's equivalence
//! check, and callers of the declaration elaborator outside the frontend) the term `sorry` is an
//! unknown name and a failed `by` block leaves its proof open, as before; a solved one without a
//! proof term, like every other term OxiLean cannot build yet, is a [`placeholder`]: a labelled
//! `sorryAx` whose tag names what it stands for (never the bare constant `sorry`).
//!
//! The session lives in a thread-local, as the step recorder and the error-span record do: the
//! elaboration contexts are created in many places, and none of them has to carry it.

use super::label::{mk_unique_sorry, placeholder_tag, tag_literal, SorryLabel};
use super::{AdmitReason, Placeholder};
use oxilean_kernel::{Environment, Expr, Level, Name};
use oxilean_parse::{ByteRange, PositionMap};
use std::cell::RefCell;
use std::collections::HashMap;

/// What became of one `by` block whose proof was admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedBlock {
    /// Why it was admitted: [`AdmitReason::ProofFailed`], [`AdmitReason::TacticWithoutTerm`]
    /// (a `by` block), [`AdmitReason::ElabError`] (a failed term) or
    /// [`AdmitReason::Unimplemented`] (a placeholder).
    pub reason: AdmitReason,
    /// The source range of the block or term, when known.
    pub block: Option<ByteRange>,
    /// For [`AdmitReason::Unimplemented`], what stands there.
    pub placeholder: Option<Placeholder>,
    /// The ranges of the `sorry`s the user wrote inside the block (tactic `sorry` / `admit`,
    /// term `sorry` in a tactic's argument) that ran; `None` for one without a source range.
    pub user_sorries: Vec<Option<ByteRange>>,
}

struct Session {
    module: Option<String>,
    positions: PositionMap,
    next_scope: u64,
    blocks: HashMap<u64, AdmittedBlock>,
    user_sorries: Vec<Option<ByteRange>>,
    /// The `by` blocks whose `all_goals` aborted after dropping goals of an earlier run
    /// (`Fail::orphaned` of the tactic walker), since the last [`take_orphaned`].
    orphaned: usize,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// Closes the session it was returned for when dropped (and restores the one before it).
#[must_use = "the session closes when the guard is dropped"]
pub struct SessionGuard {
    previous: Option<Session>,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        SESSION.with(|s| *s.borrow_mut() = previous);
    }
}

/// Opens the admitting session of one source text (`positions` maps its offsets), in the main
/// module `module` (`None`: anonymous), until the guard is dropped.
pub fn begin(module: Option<String>, positions: PositionMap) -> SessionGuard {
    let session = Session {
        module,
        positions,
        next_scope: 1,
        blocks: HashMap::new(),
        user_sorries: Vec::new(),
        orphaned: 0,
    };
    let previous = SESSION.with(|s| s.borrow_mut().replace(session));
    SessionGuard { previous }
}

/// Notes a `by` block whose aborted `all_goals` dropped goals of an earlier run that nothing
/// proves: Lean's kernel rejects the declaration ("declaration has metavariables").
pub fn note_orphaned() {
    SESSION.with(|s| {
        if let Some(session) = s.borrow_mut().as_mut() {
            session.orphaned += 1;
        }
    });
}

/// Whether a block was noted by [`note_orphaned`] since the last call; resets the note.
pub fn take_orphaned() -> bool {
    SESSION.with(|s| {
        s.borrow_mut()
            .as_mut()
            .is_some_and(|session| std::mem::take(&mut session.orphaned) > 0)
    })
}

/// Whether a session is open on this thread.
pub fn is_open() -> bool {
    SESSION.with(|s| s.borrow().is_some())
}

/// Whether a session is open and `env` declares what a sorry is made of.
pub fn enabled_for(env: &Environment) -> bool {
    use crate::tactic::trace::faults::{self, TraceFault};
    let open = SESSION.with(|s| s.borrow().is_some()) && !faults::active(TraceFault::NoAdmitting);
    open && env.find(&Name::str("sorryAx")).is_some() && env.find(&Name::str("Lean.Name")).is_some()
}

/// `bytes` when the source text there starts with one of `words` (a span the parser took from
/// another text than the source is not a source range).
fn checked(session: &Session, bytes: Option<ByteRange>, words: &[&str]) -> Option<ByteRange> {
    let b = bytes?;
    let text = session.positions.text().get(b.start..b.end)?;
    words.iter().any(|w| text.starts_with(w)).then_some(b)
}

fn make(
    session: &mut Session,
    ty: &Expr,
    level: Option<Level>,
    synthetic: bool,
    bytes: Option<ByteRange>,
) -> (Expr, u64) {
    let scope = session.next_scope;
    session.next_scope += 1;
    let label =
        bytes.map(|b| SorryLabel::of_bytes(&session.positions, b, session.module.as_deref()));
    let tag = tag_literal(label.as_ref(), session.module.as_deref(), scope);
    (mk_unique_sorry(ty, level, synthetic, tag), scope)
}

/// The term `sorry` the user wrote at `bytes`, of type `ty` (universe `level` when known):
/// Lean's `elabSorry`. `None` without a session.
pub fn user_sorry(ty: &Expr, level: Option<Level>, bytes: Option<ByteRange>) -> Option<Expr> {
    SESSION.with(|s| {
        let mut guard = s.borrow_mut();
        let session = guard.as_mut()?;
        let bytes = checked(session, bytes, &["sorry"]);
        session.user_sorries.push(bytes);
        Some(make(session, ty, level, false, bytes).0)
    })
}

/// Records that the tactic `sorry` / `admit` at `bytes` closed a goal (its block gets one term
/// for all its goals; this says the user's `sorry` is among them).
pub fn note_user_sorry_step(bytes: Option<ByteRange>) {
    SESSION.with(|s| {
        if let Some(session) = s.borrow_mut().as_mut() {
            let bytes = checked(session, bytes, &["sorry", "admit"]);
            session.user_sorries.push(bytes);
        }
    });
}

/// A mark of the user sorries recorded so far (see [`user_sorries_since`]).
pub fn user_mark() -> usize {
    SESSION.with(|s| s.borrow().as_ref().map_or(0, |x| x.user_sorries.len()))
}

/// The user sorries recorded since `mark`, without duplicates (an expression the elaborator
/// tried twice records its `sorry` twice).
pub fn user_sorries_since(mark: usize) -> Vec<Option<ByteRange>> {
    SESSION.with(|s| {
        let guard = s.borrow();
        let Some(session) = guard.as_ref() else {
            return Vec::new();
        };
        let mut out: Vec<Option<ByteRange>> = Vec::new();
        for b in session.user_sorries.iter().skip(mark) {
            if b.is_none() || !out.contains(b) {
                out.push(*b);
            }
        }
        out
    })
}

/// The sorry that stands for the `by` block at `block` (of goal type `ty`) whose proof is
/// admitted for `reason`: Lean's `admitGoal` (a synthetic, unique, labeled sorry). `None`
/// without a session.
pub fn admitted_block(
    ty: &Expr,
    level: Option<Level>,
    block: Option<ByteRange>,
    reason: AdmitReason,
    user_sorries: Vec<Option<ByteRange>>,
) -> Option<Expr> {
    SESSION.with(|s| {
        let mut guard = s.borrow_mut();
        let session = guard.as_mut()?;
        let block = checked(session, block, &["by"]);
        let (term, scope) = make(session, ty, level, true, block);
        session.blocks.insert(
            scope,
            AdmittedBlock {
                reason,
                block,
                placeholder: None,
                user_sorries,
            },
        );
        Some(term)
    })
}

/// The synthetic sorry that stands for the term at `bytes` (of type `ty`) that failed to
/// elaborate, after its error was reported: Lean's `exceptionToSorry`
/// ([`AdmitReason::ElabError`]). `None` without a session.
pub fn failed_term(ty: &Expr, level: Option<Level>, bytes: Option<ByteRange>) -> Option<Expr> {
    SESSION.with(|s| {
        let mut guard = s.borrow_mut();
        let session = guard.as_mut()?;
        let bytes = bytes.filter(|b| session.positions.text().get(b.start..b.end).is_some());
        let (term, scope) = make(session, ty, level, true, bytes);
        session.blocks.insert(
            scope,
            AdmittedBlock {
                reason: AdmitReason::ElabError,
                block: bytes,
                placeholder: None,
                user_sorries: Vec::new(),
            },
        );
        Some(term)
    })
}

/// The labelled sorry (of type `ty`) that stands where OxiLean cannot build the term `what` yet
/// ([`AdmitReason::Unimplemented`]). In a session it is labelled with `bytes` and recorded;
/// without one its tag names `what` ([`placeholder_tag`]). Never the bare constant `sorry`.
pub fn placeholder(
    ty: &Expr,
    level: Option<Level>,
    bytes: Option<ByteRange>,
    what: Placeholder,
) -> Expr {
    use crate::tactic::trace::faults::{self, TraceFault};
    if faults::active(TraceFault::BareSorry) {
        return Expr::Const(Name::str("sorry"), vec![]);
    }
    let made = SESSION.with(|s| {
        let mut guard = s.borrow_mut();
        let session = guard.as_mut()?;
        let bytes = bytes.filter(|b| session.positions.text().get(b.start..b.end).is_some());
        let (term, scope) = make(session, ty, level.clone(), true, bytes);
        session.blocks.insert(
            scope,
            AdmittedBlock {
                reason: AdmitReason::Unimplemented,
                block: bytes,
                placeholder: Some(what),
                user_sorries: Vec::new(),
            },
        );
        Some(term)
    });
    made.unwrap_or_else(|| mk_unique_sorry(ty, level, true, placeholder_tag(what)))
}

/// The admitted block whose sorry has macro scope `scope`, if this session made one.
pub fn block_of_scope(scope: u64) -> Option<AdmittedBlock> {
    SESSION.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|session| session.blocks.get(&scope).cloned())
    })
}

/// The byte range of the source span `span` (character offsets) in the session's text.
pub fn bytes_of_span(span: &oxilean_parse::Span) -> Option<ByteRange> {
    SESSION.with(|s| {
        s.borrow().as_ref().and_then(|session| {
            (span.end <= session.positions.len_chars() && span.start <= span.end)
                .then(|| session.positions.span_to_bytes(span))
        })
    })
}

/// The source range of `label` in the session's text.
pub fn label_bytes(label: &SorryLabel) -> Option<ByteRange> {
    SESSION.with(|s| {
        s.borrow()
            .as_ref()
            .map(|session| label.to_bytes(&session.positions))
    })
}
