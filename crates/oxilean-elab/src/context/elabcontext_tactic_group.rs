//! What the traced tactic evaluator needs from the elaboration context: the environment with
//! the context's own lifetime, fresh free-variable ids, and a swappable local context (the term
//! arguments of a tactic are elaborated in the local context of the goal it runs on), and the
//! optional info-tree builder the steps go to as `TacticInfo` nodes.

use super::elabcontext_type::ElabContext;
use super::types::LocalEntry;
use crate::info_tree::InfoTreeBuilder;
use oxilean_kernel::{Environment, FVarId};

impl<'env> ElabContext<'env> {
    /// The environment, borrowed for the context's lifetime (not for the borrow of `self`), so
    /// it can be held while the context is borrowed mutably.
    pub fn env_ref(&self) -> &'env Environment {
        self.env
    }
    /// A free-variable id no local of this context uses (no local is pushed).
    pub fn fresh_fvar_id(&mut self) -> FVarId {
        let fvar = FVarId(self.next_fvar);
        self.next_fvar += 1;
        fvar
    }
    /// Replaces the local context with `locals` and returns the previous one.
    pub fn replace_locals(&mut self, locals: Vec<LocalEntry>) -> Vec<LocalEntry> {
        std::mem::replace(&mut self.locals, locals)
    }
    /// The id the next metavariable will get.
    pub fn next_meta_id(&self) -> u64 {
        self.next_meta
    }
    /// Collects the steps of the `by` blocks this context elaborates from now on as `TacticInfo`
    /// nodes in `builder` (one per step, nested as the steps are, at the step's byte range when
    /// known, else its span), under the builder's current node.
    pub fn set_info_builder(&mut self, builder: InfoTreeBuilder) {
        self.info = Some(builder);
    }
    /// The builder set by [`ElabContext::set_info_builder`], taken back.
    pub fn take_info_builder(&mut self) -> Option<InfoTreeBuilder> {
        self.info.take()
    }
    /// The builder set by [`ElabContext::set_info_builder`], if any (shared).
    pub fn info_builder(&self) -> Option<&InfoTreeBuilder> {
        self.info.as_ref()
    }
    /// The builder set by [`ElabContext::set_info_builder`], if any.
    pub fn info_builder_mut(&mut self) -> Option<&mut InfoTreeBuilder> {
        self.info.as_mut()
    }
    /// Records that metavariable `id` is the proof of a `by` block that failed.
    pub fn mark_failed_proof(&mut self, id: u64) {
        self.failed_proofs.insert(id);
    }
    /// Whether metavariable `id` is the proof of a `by` block that failed.
    pub fn is_failed_proof(&self, id: u64) -> bool {
        self.failed_proofs.contains(&id)
    }
    /// Records that metavariable `id` occurs in a unification against an expected type that
    /// failed.
    pub fn mark_unchecked_meta(&mut self, id: u64) {
        self.unchecked_metas.insert(id);
    }
    /// Whether metavariable `id` occurs in a unification against an expected type that failed.
    pub fn is_unchecked_meta(&self, id: u64) -> bool {
        self.unchecked_metas.contains(&id)
    }
    /// Records what metavariable `id` stands for (see [`crate::context::MetaOrigin`]).
    pub fn mark_meta_origin(&mut self, id: u64, origin: crate::context::MetaOrigin) {
        self.meta_origins.insert(id, origin);
    }
    /// Marks the type `ty` of the binder `name` as a binder type when it is a bare
    /// metavariable (the binder was written `(a : _)`, or the parser folded `(a)` to that): Lean
    /// reports "Failed to infer type of binder `a`" for both, not a hole.
    pub fn mark_binder_type(&mut self, ty: &oxilean_kernel::Expr, name: &str) {
        if let oxilean_kernel::Expr::FVar(fv) = ty {
            if fv.0 >= crate::unify::MVAR_OFFSET {
                self.mark_meta_origin(
                    fv.0 - crate::unify::MVAR_OFFSET,
                    crate::context::MetaOrigin::BinderType(name.to_string()),
                );
            }
        }
    }
    /// What metavariable `id` stands for: [`crate::context::MetaOrigin::ImplicitArgument`]
    /// unless it was marked otherwise.
    pub fn meta_origin(&self, id: u64) -> crate::context::MetaOrigin {
        self.meta_origins
            .get(&id)
            .cloned()
            .unwrap_or(crate::context::MetaOrigin::ImplicitArgument)
    }
    /// Records that metavariable `id` is the motive of a term `match`.
    pub fn mark_match_motive(&mut self, id: u64) {
        self.match_motives.insert(id);
    }
    /// Whether metavariable `id` is the motive of a term `match`.
    pub fn is_match_motive(&self, id: u64) -> bool {
        self.match_motives.contains(&id)
    }
    /// The tactic errors the `by` blocks of this context reported so far.
    pub fn tactic_errors(&self) -> usize {
        self.tactic_errors
    }
    /// Counts `n` more reported tactic errors.
    pub fn note_tactic_errors(&mut self, n: usize) {
        self.tactic_errors += n;
    }
    /// Of [`Self::tactic_errors`], the named outcomes "unsupported" (a tactic OxiLean does not
    /// implement, or a term that needs a construct it does not elaborate yet).
    pub fn tactic_unsupported(&self) -> usize {
        self.tactic_unsupported
    }
    /// Counts `n` more reported "unsupported" outcomes.
    pub fn note_tactic_unsupported(&mut self, n: usize) {
        self.tactic_unsupported += n;
    }
}
