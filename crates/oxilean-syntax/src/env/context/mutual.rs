//! **`mutual … end` in the tracker** (step S4v, eighth run; findings A-H6a and A-N1 of the
//! check of the seventh run): the three builtin macros of the command and `elabMutual`
//! (`Lean/Elab/Declaration.lean:175-289`), in the order Lean tries them
//! (`KeyedDeclsAttribute` puts the newest entry first): `expandMutualPreamble`,
//! `expandMutualElement`, `expandMutualNamespace`, then the elaborator.
//!
//! | step | Lean | here |
//! |---|---|---|
//! | `expandMutualPreamble` | the leading `variable`, `universe`, `#check`, `set_option`, `open` commands go into `section … end` around the block | `ContextTracker::mutual_preamble` |
//! | `expandMutualElement` | an element that is NO `declaration` is macro-expanded (a null node is spliced); a declaration never is, so `expandNamespacedDeclaration` does not run on an element | [`ContextTracker::expand_mutual_elements`] |
//! | `expandMutualNamespace` | `namespace N … end N` around the block, `N` the longest common prefix of the namespaces of ALL elements; nothing when one element is atomic, `_root_`, or an instance without a name, or when the prefix is empty | [`expand_mutual_namespace`] |
//! | `elabMutual` | definitions only, or inductive types and structures only; the elements are elaborated in the namespace of the BLOCK, a name `Lsp.R` left in one is a dotted name there | [`ContextTracker::elab_mutual`] |
//!
//! Before the eighth run (since step S4g) each element was elaborated like a command of its own,
//! so `mutual structure Lean.Lsp.R extends Position … structure Q … end` resolved `Position`
//! inside `Lean.Lsp`, where Lean resolves it in the current namespace, and an instance name
//! made in the block was looked for in the wrong namespace (real Lean: `pl_gen_mutns`,
//! `pl_gen_mutcommon`, `pl_gen_mutderiv`; the control `pl_gen_mutwhole`).
//!
//! **A block Lean refuses** (elements of two sorts, an element that is no declaration, preamble
//! commands alone: `elabMutual`'s `throwError`) elaborates nothing: no element registers a
//! token, opens a namespace or declares a name (finding R1b-F2 of the check of the eighth run;
//! before, since step S4g, the port elaborated its `open` and `syntax` elements; real Lean:
//! `pl_gen_mutrefused`, `pl_gen_mutpreonly`). An element with a macro the port did not expand
//! (`… in`, a macro in code) can still become a declaration: the expander names that gap
//! ([`super::CommandExpander::refused_block`]).
//!
//! **The namespaces of an element's name** are those of the constant alone
//! (`registerNamePrefixes`): `def Foo._bar` in a block registers no namespace `Foo`, where
//! outside a block `expandNamespacedDeclaration` opens it (finding R1b-F1; `pl_gen_mutunder`).
//!
//! Followed only with an expander (mode N); mode G reads gold's deltas for `mutual`.
//! Planted fault: `TrackerFault::MutualElementsNamespaced` (each element in the namespace of
//! its own name), `BlockElementNamespaces` and `RefusedBlockRuns`.

use super::locals::{declared_local_name, header_names, HeaderNames};
use super::{
    decls, full_declared_name, kinds, ContextTracker, ElabStep, ScopeOp, MAX_EXPANSION_DEPTH,
};
use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::Arc;

/// The block whose element is being elaborated: what the elements' structures see besides the
/// scope ([`ContextTracker::structure_record`]).
#[derive(Clone, Debug, Default)]
pub(super) struct MutualBlock {
    /// The names written in the headers of the block's elements: `elabInductiveViews` works
    /// under the parameters of the first header (`Lean/Elab/MutualInductive.lean`), so a
    /// binder of any element is taken for a local of each.
    pub(super) headers: HeaderNames,
    /// The local declaration of each element, as `(short name, full user name)`.
    pub(super) locals: Arc<[(Name, Name)]>,
}

/// `expandMutualNamespace` (`Lean/Elab/Declaration.lean:234-250`) with `findCommonPrefix`
/// (`:215-232`): the common namespace and the elements without it; `None` where Lean's macro is
/// `throwUnsupported`.
pub(super) fn expand_mutual_namespace(elems: &[Syntax]) -> Option<(Name, Vec<Syntax>)> {
    let mut common: Option<Name> = None;
    for elem in elems {
        let (ns, _) = decls::expand_decl_namespace(elem)?;
        common = Some(match common {
            None => ns,
            Some(c) => common_prefix(&c, &ns),
        });
    }
    let common = common.filter(|c| !c.is_anonymous())?;
    let renamed = elems
        .iter()
        .map(|e| decls::without_decl_prefix(e, &common))
        .collect::<Option<Vec<_>>>()?;
    Some((common, renamed))
}

/// The longest common prefix of two names, by components.
fn common_prefix(a: &Name, b: &Name) -> Name {
    let mut p = a.clone();
    while !p.is_prefix_of(b) {
        p = p.get_prefix();
    }
    p
}

impl ContextTracker {
    /// `mutual elems end` (the module documentation).
    pub(super) fn elab_mutual(&mut self, elems: &[Syntax]) {
        #[cfg(feature = "instrument-faults")]
        let follow = self.fault != super::TrackerFault::MutualElementsNamespaced;
        #[cfg(not(feature = "instrument-faults"))]
        let follow = true;
        if let Some(n) = self.mutual_preamble(elems) {
            // `section`, the preamble, `mutual` with the rest, `end`: the preamble's `open` and
            // `set_option` end with the block. The tracker does not count the macro scopes of
            // `mutual` (its elaborator is told as one step): none are told here either.
            #[cfg(feature = "instrument-faults")]
            if self.fault == super::TrackerFault::MutualPreambleUnscoped {
                for cmd in &elems[..n] {
                    self.elab_command(cmd);
                }
                self.elab_mutual(&elems[n..]);
                return;
            }
            let ns = self.curr_namespace().clone();
            self.add_scope(false, String::new(), ns);
            for cmd in &elems[..n] {
                self.elab_command(cmd);
            }
            self.elab_mutual(&elems[n..]);
            self.elab_end(None);
            return;
        }
        if self.expander.is_none() || !follow {
            for e in elems {
                self.elab_command(e);
            }
            return;
        }
        if let Some(expanded) = self.expand_mutual_elements(elems) {
            self.expansion_depth += 1;
            self.elab_mutual(&expanded);
            self.expansion_depth -= 1;
            return;
        }
        if let Some((common, renamed)) = expand_mutual_namespace(elems) {
            // `namespace N mutual … end end N`: no `end_local_scope`, so a local entry of an
            // element ends with the namespace.
            self.add_scopes(&common, true);
            self.elab_mutual(&renamed);
            self.elab_end(Some(&common));
            return;
        }
        if !decls::mutual_elements_agree(elems) {
            #[cfg(feature = "instrument-faults")]
            if self.fault == super::TrackerFault::RefusedBlockRuns {
                for e in elems {
                    self.elab_command(e);
                }
                return;
            }
            // `throwError "invalid mutual block: …"`: no element is elaborated.
            if let Some(expander) = &self.expander {
                expander.refused_block(elems);
            }
            return;
        }
        let outer = self.mutual.take();
        self.mutual = Some(Arc::new(self.mutual_block(elems)));
        for e in elems {
            self.elab_leaf(e);
        }
        self.mutual = outer;
    }

    /// `expandMutualElement`: the elements with every element that is no `declaration`
    /// macro-expanded; `None` when none was.
    fn expand_mutual_elements(&self, elems: &[Syntax]) -> Option<Vec<Syntax>> {
        if self.expansion_depth >= MAX_EXPANSION_DEPTH {
            return None;
        }
        let mut out = Vec::with_capacity(elems.len());
        let mut modified = false;
        for e in elems {
            let expansion = if e.is_of_kind(&kinds().declaration) {
                None
            } else {
                self.expand_first(e).or_else(|| self.expand(e))
            };
            match expansion {
                Some(x) => {
                    modified = true;
                    if x.is_of_kind(crate::syntax::kinds::null()) {
                        out.extend(x.get_args().iter().cloned());
                    } else {
                        out.push(x);
                    }
                }
                None => out.push(e.clone()),
            }
        }
        modified.then_some(out)
    }

    /// What the elements of the block see of each other.
    fn mutual_block(&self, elems: &[Syntax]) -> MutualBlock {
        let curr = self.curr_namespace();
        let mut block = MutualBlock::default();
        let mut locals = Vec::new();
        for e in elems {
            // Without the predicate no structure record is made.
            if self.decls.generated.is_some() {
                block.headers.extend(header_names(e));
            }
            for d in super::declared_names(e) {
                if let Some(full) = full_declared_name(curr, &d) {
                    locals.push((declared_local_name(curr, &d), full));
                }
            }
        }
        block.locals = Arc::from(locals);
        block
    }

    /// The elaborator of a command no macro expands: a leaf for the observer, and the
    /// declarations of its text.
    pub(super) fn elab_leaf(&mut self, stx: &Syntax) {
        let kind = &stx.get_kind();
        self.step(ElabStep::MacrosTried {
            kind,
            expanding: None,
        });
        self.step(ElabStep::Elaborated(kind));
        self.record(|t| {
            let mut scope = t.head().scope.clone();
            scope.mutual_locals = t.mutual.as_ref().map(|m| m.locals.clone());
            ScopeOp::Leaf {
                stx: stx.clone(),
                scope,
            }
        });
        self.register_declarations(stx);
    }
}
