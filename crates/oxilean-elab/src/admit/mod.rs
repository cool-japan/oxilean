//! Admitted proofs: Lean's `sorry` mechanism, and the proofs OxiLean admits because it cannot
//! check them.
//!
//! Lean 4.37 fills every proof that is not there with an application of the axiom `sorryAx`
//! (see [`label`] for the exact term) and still adds the declaration, so later commands can use
//! it:
//! - the term or tactic `sorry` the user wrote (`elabSorry`, not synthetic), with the warning
//!   "declaration uses `sorry`" at the declaration's name when the command logged no error
//!   (`Lean.addDecl` → `warnIfUsesSorry`);
//! - a goal a failing tactic or an unfinished proof left (`admitGoal`, after the error is
//!   reported; synthetic, so no second message).
//!
//! OxiLean follows this, and adds two outcomes Lean does not have: its tactics build no proof
//! terms yet, so a `by` block whose steps all succeeded and left no goal is admitted too; and a
//! term OxiLean cannot build yet (a [`Placeholder`]: the fall-through of a match guard, a derived
//! instance's implementation, a termination proof, a tactic proof outside a session) is a
//! labelled sorry that says so. The frontend reports both with a diagnostic of its own.
//!
//! A term that fails to elaborate (Lean's `exceptionToSorry`: the error is reported, the term
//! becomes a synthetic sorry, the declaration is still added) is admitted for
//! [`AdmitReason::ElabError`]. The three reasons ([`AdmitReason`]) are told
//! apart by type: the term records whether the user wrote the sorry (`synthetic = false`), and
//! the session ([`session`]) records, for every synthetic sorry it made, which block it stands
//! for and why. The reasons of a declaration are read off its final term ([`reasons_of`]), as
//! Lean reads `decl.hasSorry` off the declaration: a sorry the elaborator made in an attempt it
//! dropped does not count.

pub mod label;
#[cfg(test)]
mod placeholder_tests;
pub mod session;

pub use label::{mk_unique_sorry, placeholder_tag, sorries_in, tag_literal, SorryLabel, SorryView};
pub use session::{placeholder, AdmittedBlock};

use oxilean_kernel::Expr;
use oxilean_parse::ByteRange;

/// Why a proof was admitted instead of checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AdmitReason {
    /// The user wrote `sorry` (term or tactic) or `admit`: Lean's own outcome, a warning.
    UserSorry,
    /// A tactic failed or goals were left unsolved; the error is reported and Lean's recovery
    /// admits the proof.
    ProofFailed,
    /// Every step of a `by` block succeeded and no goal is left, but OxiLean's tactics build no
    /// proof term yet, so the kernel did not check the proof. OxiLean's limitation; no
    /// counterpart in Lean.
    TacticWithoutTerm,
    /// A term (a definition's body, a declaration's type or binder type) failed to elaborate:
    /// its error is reported and it is a synthetic sorry, so the declaration is still added, as
    /// Lean's `exceptionToSorry` does. No "declaration uses `sorry`" warning.
    ElabError,
    /// A term OxiLean cannot build yet stands there ([`Placeholder`]). OxiLean's limitation; no
    /// counterpart in Lean.
    Unimplemented,
    /// A step of a `by` block is the named outcome "unsupported" (a tactic OxiLean does not
    /// implement, or a term in it that needs a construct OxiLean does not elaborate yet), and no
    /// step failed: the steps after it did not run and the goal was admitted. OxiLean's
    /// limitation; Lean may accept the proof.
    UnsupportedTactic,
}

impl AdmitReason {
    /// All reasons, in the order [`AdmitReasons::iter`] gives them.
    pub const ALL: [AdmitReason; 6] = [
        AdmitReason::UserSorry,
        AdmitReason::ProofFailed,
        AdmitReason::UnsupportedTactic,
        AdmitReason::TacticWithoutTerm,
        AdmitReason::ElabError,
        AdmitReason::Unimplemented,
    ];
}

/// A term OxiLean cannot build yet and puts a labelled sorry in place of
/// ([`AdmitReason::Unimplemented`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Placeholder {
    /// The `else` branch of a match arm with a guard (`| x if c => e`): the fall-through to the
    /// next arms, which needs match compilation.
    MatchGuardFallthrough,
    /// The implementation of an instance derived by a rule without a combinator.
    DerivedInstance,
    /// The proof that the recursive calls of a well-founded definition decrease.
    TerminationProof,
    /// A tactic proof that ran to the end without a proof term, outside an admitting session.
    TacticProofWithoutTerm,
}

impl Placeholder {
    /// What stands in place of the term, in words.
    pub fn describe(self) -> &'static str {
        match self {
            Placeholder::MatchGuardFallthrough => "the fall-through of a match guard",
            Placeholder::DerivedInstance => "the implementation of a derived instance",
            Placeholder::TerminationProof => "a termination proof",
            Placeholder::TacticProofWithoutTerm => "a tactic proof without a proof term",
        }
    }

    /// The name component of the sorry's tag (`<tag>._sorry…`).
    pub fn tag(self) -> &'static str {
        match self {
            Placeholder::MatchGuardFallthrough => "_match_guard",
            Placeholder::DerivedInstance => "_derived_instance",
            Placeholder::TerminationProof => "_termination_proof",
            Placeholder::TacticProofWithoutTerm => "_tactic_proof",
        }
    }

    /// All placeholders.
    pub const ALL: [Placeholder; 4] = [
        Placeholder::MatchGuardFallthrough,
        Placeholder::DerivedInstance,
        Placeholder::TerminationProof,
        Placeholder::TacticProofWithoutTerm,
    ];
}

/// The reasons a declaration's proof parts were admitted for (a declaration with several `by`
/// blocks, or a block with the user's `sorry` among other steps, can have more than one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AdmitReasons {
    /// The user wrote `sorry` / `admit`.
    pub user_sorry: bool,
    /// A proof failed and was admitted after its errors were reported.
    pub proof_failed: bool,
    /// A tactic proof ran to the end, but without a proof term the kernel could check.
    pub without_term: bool,
    /// A term failed to elaborate and was admitted after its error.
    pub elab_error: bool,
    /// A term OxiLean cannot build yet stands as a placeholder.
    pub unimplemented: bool,
    /// A step was the named outcome "unsupported" and no step failed
    /// ([`AdmitReason::UnsupportedTactic`]).
    pub unsupported_tactic: bool,
}

impl AdmitReasons {
    /// Whether `reason` is among them.
    pub fn contains(self, reason: AdmitReason) -> bool {
        match reason {
            AdmitReason::UserSorry => self.user_sorry,
            AdmitReason::ProofFailed => self.proof_failed,
            AdmitReason::TacticWithoutTerm => self.without_term,
            AdmitReason::ElabError => self.elab_error,
            AdmitReason::Unimplemented => self.unimplemented,
            AdmitReason::UnsupportedTactic => self.unsupported_tactic,
        }
    }

    /// Adds `reason`.
    pub fn insert(&mut self, reason: AdmitReason) {
        match reason {
            AdmitReason::UserSorry => self.user_sorry = true,
            AdmitReason::ProofFailed => self.proof_failed = true,
            AdmitReason::TacticWithoutTerm => self.without_term = true,
            AdmitReason::ElabError => self.elab_error = true,
            AdmitReason::Unimplemented => self.unimplemented = true,
            AdmitReason::UnsupportedTactic => self.unsupported_tactic = true,
        }
    }

    /// Whether there is none.
    pub fn is_empty(self) -> bool {
        !(self.user_sorry
            || self.proof_failed
            || self.without_term
            || self.elab_error
            || self.unimplemented
            || self.unsupported_tactic)
    }

    /// The reasons, in the order of [`AdmitReason::ALL`].
    pub fn iter(self) -> impl Iterator<Item = AdmitReason> {
        AdmitReason::ALL
            .into_iter()
            .filter(move |r| self.contains(*r))
    }

    /// Whether only the user's own `sorry` was admitted (Lean's case: a warning, and a check
    /// that promises verification still passes).
    pub fn only_user_sorry(self) -> bool {
        self.user_sorry
            && !self.proof_failed
            && !self.without_term
            && !self.elab_error
            && !self.unimplemented
            && !self.unsupported_tactic
    }
}

/// One admitted part of a declaration, read off its final term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedPart {
    /// Why it was admitted.
    pub reason: AdmitReason,
    /// Its source range: the `sorry` the user wrote, the admitted `by` block, the failed term
    /// (`None` when the label has no source position).
    pub bytes: Option<ByteRange>,
    /// For [`AdmitReason::Unimplemented`], what stands there.
    pub placeholder: Option<Placeholder>,
}

/// The admitted parts of a declaration whose final term (value or proof) is `term`, in the
/// open session: each user `sorry` (not synthetic), and each sorry the session made for a
/// `by` block (with the user `sorry`s that ran inside that block). A synthetic sorry the session
/// did not make is counted as a failed proof (Lean makes synthetic sorries only after an error).
pub fn reasons_of(term: &Expr) -> (AdmitReasons, Vec<AdmittedPart>) {
    let mut reasons = AdmitReasons::default();
    let mut parts = Vec::new();
    for view in sorries_in(term) {
        let label_bytes = view.label.as_ref().and_then(session::label_bytes);
        if !view.synthetic {
            reasons.insert(AdmitReason::UserSorry);
            parts.push(AdmittedPart {
                reason: AdmitReason::UserSorry,
                bytes: label_bytes,
                placeholder: None,
            });
            continue;
        }
        match view.scope.and_then(session::block_of_scope) {
            Some(block) => {
                reasons.insert(block.reason);
                parts.push(AdmittedPart {
                    reason: block.reason,
                    bytes: block.block.or(label_bytes),
                    placeholder: block.placeholder,
                });
                for inner in block.user_sorries {
                    reasons.insert(AdmitReason::UserSorry);
                    parts.push(AdmittedPart {
                        reason: AdmitReason::UserSorry,
                        bytes: inner,
                        placeholder: None,
                    });
                }
            }
            None => match view.placeholder {
                // A placeholder made outside the session (its tag names it).
                Some(what) => {
                    reasons.insert(AdmitReason::Unimplemented);
                    parts.push(AdmittedPart {
                        reason: AdmitReason::Unimplemented,
                        bytes: label_bytes,
                        placeholder: Some(what),
                    });
                }
                None => {
                    reasons.insert(AdmitReason::ProofFailed);
                    parts.push(AdmittedPart {
                        reason: AdmitReason::ProofFailed,
                        bytes: label_bytes,
                        placeholder: None,
                    });
                }
            },
        }
    }
    (reasons, parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::{Level, Name};
    use oxilean_parse::PositionMap;

    #[test]
    fn reasons_come_from_the_flag_and_the_session() {
        let src = "theorem t (p : Prop) : p ∧ p := ⟨sorry, by\n  exact h⟩";
        let _guard = session::begin(None, PositionMap::new(src));
        let p = Expr::Const(Name::str("p"), vec![]);
        let start = src.find("sorry").unwrap_or(0);
        let user = session::user_sorry(
            &p,
            Some(Level::zero()),
            Some(ByteRange {
                start,
                end: start + 5,
            }),
        )
        .unwrap_or_else(|| panic!("no session"));
        let by = src.find("by").unwrap_or(0);
        let block = session::admitted_block(
            &p,
            Some(Level::zero()),
            Some(ByteRange {
                start: by,
                end: src.len() - 1,
            }),
            AdmitReason::ProofFailed,
            Vec::new(),
        )
        .unwrap_or_else(|| panic!("no session"));
        let term = Expr::App(
            oxilean_kernel::Node::new(Expr::App(
                oxilean_kernel::Node::new(Expr::Const(Name::str("And.intro"), vec![])),
                oxilean_kernel::Node::new(user),
            )),
            oxilean_kernel::Node::new(block),
        );
        let (reasons, parts) = reasons_of(&term);
        assert!(reasons.user_sorry && reasons.proof_failed && !reasons.without_term);
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0].bytes,
            Some(ByteRange {
                start,
                end: start + 5
            })
        );
        assert_eq!(parts[1].reason, AdmitReason::ProofFailed);
    }

    #[test]
    fn without_a_session_nothing_is_made() {
        let p = Expr::Const(Name::str("p"), vec![]);
        assert!(session::user_sorry(&p, None, None).is_none());
        assert!(session::admitted_block(
            &p,
            None,
            None,
            AdmitReason::TacticWithoutTerm,
            Vec::new()
        )
        .is_none());
    }
}
