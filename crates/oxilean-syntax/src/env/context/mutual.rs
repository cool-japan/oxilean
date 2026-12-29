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
//! **The doubt about a generated name between the elements** (step S4w, part 3d, entry
//! S4w-42). Lean elaborates every body of the block before it adds any constant of the block
//! (`elabMutualDef`, `Lean/Elab/MutualDef.lean:1402` and `:1448`), and an auxiliary constant of
//! a body is added while the body is elaborated, under a name the generator takes because the
//! environment of that moment does not hold it (`mkAuxName`, `Lean/Elab/Match.lean:1159-1162`;
//! `DeclNameGenerator.mkUniqueName`, `Lean/CoreM.lean:102-124`). An element whose declared name
//! is such a name does not stand (real Lean: `r3c_mut_match`, `r3d_mut_rev`). The handlers of
//! the elements read the tracker of before the first element, so the landed question about a
//! declaration's name (`FileDecls::record_absent`) did not hear the other elements: it is
//! asked here for every ordered pair of elements ([`ContextTracker::elab_mutual`]), the hit
//! is the landed gap `GeneratedNameInDoubt` at the block's command, and the handlers'
//! constants of such a block are not entered. Not narrowed by generator.
//!
//! **A block refused by a declared name** (step S4w, entry S4w-46; part 3f, rule R-3f-1, in
//! place of part 3e's rule R-3e-1). Lean checks the declared name of every element before
//! anything of any element (`Term.expandDeclId` for every view,
//! `Lean/Elab/MutualDef.lean:1210-1211`; the view of every type,
//! `Lean/Elab/MutualInductive.lean:1708-1709`; `checkNotAlreadyDeclared`,
//! `Lean/Elab/DeclModifiers.lean:29-55`), so a block with an element whose name CERTAINLY
//! stands (a constant of the toolchain) is refused. What Lean keeps of it and which error it
//! gives is NOT followed: it keeps the `protected` marks of the names checked before the
//! refusing one (`applyVisibility`, `:251-253`; real Lean: `r3f_prot_def`, `r3f_prot_type`,
//! `r3f_prot_ctor`, `r3f_prot_field`) and throws other errors first in many shapes (a name
//! of an earlier element that stands without being certain: `r3f_m1_earlier`). Such a block,
//! of any number of elements, is a NAMED GAP at its command: no element is registered, no
//! handler runs, no error is predicted (the rows above and `r3e_refused_tc`,
//! `r3e_refused_tc_rev`, `r3e_refused_three`, `r3e_refused_ns`, `r3e_refused_priv`,
//! `r3e_refused_ind`). Before part 3e only that declaration was skipped and the other
//! elements' handlers ran; part 3e called the block known with the state of before it. A
//! name that stands without being certain (a constant of the file) is the landed gap
//! `Redeclared` (`r3e_refused_earlier`, `r3e_refused_privst`). The exact form is the work of
//! a later package.
//!
//! **A block of definitions whose headers do not agree** (part 3f, rule R-3f-2, entry
//! S4w-50). Lean refuses it whole in `elabHeaders`, behind the name checks of all elements
//! (`check`, `checkModifiers`, `checkKinds`, `Lean/Elab/MutualDef.lean:75-113`): a theorem
//! beside a definition, `partial`, `unsafe`, `noncomputable`, an `example`, universe names
//! that differ, and the combinations one header may not have
//! ([`decls::mutual_headers_refused`]). Where the text decides such a condition the block is
//! a NAMED GAP at its command (the marks of every element stay in Lean: not known here);
//! nothing is registered and no handler runs (real Lean: `r3f_mix_thm`, `r3f_mix_partial`,
//! `r3f_mix_unsafe`, `r3f_mix_example`, `r3f_mix_noncomp`, `r3f_mix_macro`, `r3f_mix_univ`;
//! the controls `r3f_ctl_defs`, `r3f_ctl_instance`, `r3f_ctl_abbrev`, `r3f_ctl_partial`,
//! `r3f_ctl_ncsection`). Before the part the block was known with its handlers run.
//!
//! **`nonrec` in a block of two or more definitions** (part 3g, rule R-3g-1). Lean refuses
//! the block in the loop that makes the views, before any name is checked
//! (`Lean/Elab/MutualDef.lean:1535-1536`): a NAMED GAP at the block's command, asked before
//! rule R-3f-1 ([`decls::mutual_nonrec_refused`]; real Lean: `r3g_mix_nonrec`,
//! `r3g_nonrec_certain`; a block of one is accepted: `r3g_ctl_nonrec_one`).
//!
//! **What is still called known here and refused by Lean** (entries of the landed tree).
//! S4w-51: a declared name Lean refuses by the text (a section variable of the name,
//! `_root_`), in a block and outside; `protected` on an atomic name and the universe names
//! are named gaps since step S4w, part B (module `refused`). S4w-52: a block of TYPES whose headers do not agree
//! (a `meta` or `unsafe` mix, parameter counts). S4w-53: the universe names Lean
//! auto-binds (a universe bound in one header refuses the block; lists made equal by
//! auto-binding pay the gap of rule R-3f-2).
//!
//! **The members, and a name that is held** (part 3e, rule R-3e-2, entry S4w-47). Between
//! the elements the names asked are the constant and the members the text declares
//! (constructors, fields), and a name the copy with the other element standing already HOLDS
//! is the landed gap `Redeclared` as well as a name in doubt, in both orders (real Lean:
//! `r3e_holds_ctor`, `r3e_holds_ctor_rev`, `r3e_holds_field`, `r3e_holds_field_rev`,
//! `r3e_member_earlier`: four different refusals the text does not tell apart).
//!
//! Followed only with an expander (mode N); mode G reads gold's deltas for `mutual`.
//! Planted fault: `TrackerFault::MutualElementsNamespaced` (each element in the namespace of
//! its own name), `BlockElementNamespaces` and `RefusedBlockRuns`; of part 3d
//! `MutualDoubtNotAsked`, `MutualDoubtEarlierOnly` and `MutualDoubtByText`; of part 3e
//! `MutualRefusedElementSkippedOnly` and `MutualDoubtConstantsOnly`; of part 3f
//! `MutualHeaderMixNotAsked`; of part 3g `MutualNonrecNotAsked`.

use super::locals::{declared_local_name, header_names, HeaderNames};
use super::{
    decls, full_declared_name, kinds, ContextTracker, ElabStep, ScopeOp, Visibility,
    MAX_EXPANSION_DEPTH,
};
use crate::env::generated::{AbsentSite, DoubtHit, DoubtRule};
use crate::env::view::mk_private_name;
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
/// `throwUnsupported`; an error where `expandDeclNamespace?` throws one for the name of an
/// element (`ensureValidNamespace`: [`decls::refused_root_name`]). The elements are asked in
/// order and the first without a namespace ends the loop, so a refused `_root_` name behind it is
/// asked by nobody (real Lean: `p11_root_mutual`).
pub(super) fn expand_mutual_namespace(
    elems: &[Syntax],
) -> Result<Option<(Name, Vec<Syntax>)>, super::ElabIssue> {
    let mut common: Option<Name> = None;
    for elem in elems {
        if let Some(issue) = decls::refused_declaration_name(elem) {
            return Err(issue);
        }
        let Some((ns, _)) = decls::expand_decl_namespace(elem) else {
            return Ok(None);
        };
        common = Some(match common {
            None => ns,
            Some(c) => common_prefix(&c, &ns),
        });
    }
    let Some(common) = common.filter(|c| !c.is_anonymous()) else {
        return Ok(None);
    };
    let renamed = elems
        .iter()
        .map(|e| decls::without_decl_prefix(e, &common))
        .collect::<Option<Vec<_>>>();
    Ok(renamed.map(|r| (common, r)))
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
    /// The steps of a command a toolchain macro's quotation made (`section`, `end_local_scope`,
    /// `end`, `namespace` of `expandInCmd` and `expandNamespacedDeclaration`), whose
    /// elaborator the tracker follows. (Here, not in the module's own file, for its length.)
    pub(super) fn synthesized_step(&mut self, obs: &mut super::Played<'_>, kind: &Name) {
        self.step(super::ElabStep::Command(kind));
        self.ask_synthesized(obs, kind);
        self.step(super::ElabStep::MacrosTried {
            kind,
            expanding: None,
        });
        self.step(super::ElabStep::Elaborated(kind));
    }

    /// **A synthesized step asks the rules of the moment** (fix turn 2 of package 9 of step
    /// S4w, finding N-3). Lean elaborates every command of those quotations by `elabCommand`
    /// (`Lean/Elab/BuiltinCommand.lean:555-565`, `Lean/Elab/Declaration.lean:150-157`, and
    /// `expandMutualNamespace`), which tries the macros and elaborators of the environment
    /// at that step first (`Lean/Elab/Command.lean:789-794`). The port builds no node for
    /// such a step, so it does not follow a rule of the file or of an import that may act on
    /// it: the expander is asked with a node of the kind that has NO argument (no written
    /// command of these kinds has none), behind everything the pass recorded so far (rule
    /// R-3c), and names the gap `ElabCommandEffectUnknown(kind)` where such a rule is in
    /// force; its answer is not used otherwise. Real Lean: `n9_syn_end`, `n9_syn_scoped`,
    /// `n9_syn_mutual`, `n9_syn_ns`; the control `p9n_syn_ctl`.
    pub(super) fn ask_synthesized(&mut self, obs: &mut super::Played<'_>, kind: &Name) {
        #[cfg(feature = "instrument-faults")]
        let unplayed = self.fault == super::TrackerFault::ExpanderBeforePendingScopes;
        #[cfg(not(feature = "instrument-faults"))]
        let unplayed = false;
        if !unplayed {
            self.flush(obs);
        }
        let _ = self.expand_first(&Syntax::mk_node(kind.clone(), Vec::new()));
    }

    /// Whether the steps of `expandMutualPreamble` (`section`, `end`) and the inner `mutual`
    /// of the three expansions ask the rules of the moment: both, but for a planted fault.
    fn mutual_asks(&self) -> (bool, bool) {
        #[cfg(feature = "instrument-faults")]
        {
            (
                self.fault != super::TrackerFault::MutualPreambleStepsUnasked,
                self.fault != super::TrackerFault::InnerMutualUnasked,
            )
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            (true, true)
        }
    }

    /// `mutual elems end` (the module documentation).
    pub(super) fn elab_mutual(&mut self, obs: &mut super::Played<'_>, elems: &[Syntax]) {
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
                    self.elab_command(obs, cmd);
                }
                self.elab_mutual(obs, &elems[n..]);
                return;
            }
            // Fix turn 3 of package 9 (findings T-1, T-5): Lean elaborates each of the four
            // by `elabCommand` (`Lean/Elab/Declaration.lean:278-286`), so each asks the
            // rules of ITS moment: `section` before the scope, the inner `mutual` behind the
            // preamble (an `open` there may have put a scoped rule in force), `end` last.
            let (steps, inner) = self.mutual_asks();
            if steps {
                self.ask_synthesized(obs, &super::kinds().section);
            }
            let ns = self.curr_namespace().clone();
            self.add_scope(false, String::new(), ns);
            for cmd in &elems[..n] {
                self.elab_command(obs, cmd);
            }
            if inner {
                self.ask_synthesized(obs, &super::kinds().mutual);
            }
            self.elab_mutual(obs, &elems[n..]);
            if steps {
                self.ask_synthesized(obs, &super::kinds().end);
            }
            self.elab_end(None);
            return;
        }
        if self.expander.is_none() || !follow {
            for e in elems {
                self.elab_command(obs, e);
            }
            return;
        }
        if let Some(expanded) = self.expand_mutual_elements(elems) {
            // `expandMutualElement` returns a new `mutual` command (lines 258-276), which
            // `elabCommand` takes from the start: the rules of the moment are asked again
            // (fix turn 3, finding T-1; a rule that declined the written block may take it).
            if self.mutual_asks().1 {
                self.ask_synthesized(obs, &super::kinds().mutual);
            }
            self.expansion_depth += 1;
            self.elab_mutual(obs, &expanded);
            self.expansion_depth -= 1;
            return;
        }
        let namespaced = match expand_mutual_namespace(elems) {
            Ok(namespaced) => namespaced,
            Err(issue) => {
                // The macro throws, `elabCommand` logs the error, nothing of the block enters
                // (step S4w, part B, entry S4w-72).
                if let Some(expander) = &self.expander {
                    expander.refused_block(elems);
                }
                self.effects.issues.push(issue);
                return;
            }
        };
        if let Some((common, renamed)) = namespaced {
            // `namespace N mutual … end end N`: no `end_local_scope`, so a local entry of an
            // element ends with the namespace. Its `namespace` and `end` are commands Lean
            // elaborates by `elabCommand`: the rules of the moment are asked (finding N-3).
            self.ask_synthesized(obs, &super::kinds().namespace);
            self.add_scopes(&common, true);
            // The inner `mutual` of `namespace N mutual … end end N` (lines 239-255): asked
            // inside the namespace, whose scoped rules are in force (fix turn 3, T-1).
            if self.mutual_asks().1 {
                self.ask_synthesized(obs, &super::kinds().mutual);
            }
            self.elab_mutual(obs, &renamed);
            self.ask_synthesized(obs, &super::kinds().end);
            self.elab_end(Some(&common));
            return;
        }
        if !decls::mutual_elements_agree(elems) {
            #[cfg(feature = "instrument-faults")]
            if self.fault == super::TrackerFault::RefusedBlockRuns {
                for e in elems {
                    self.elab_command(obs, e);
                }
                return;
            }
            // `throwError "invalid mutual block: …"`: no element is elaborated.
            if let Some(expander) = &self.expander {
                expander.refused_block(elems);
            }
            return;
        }
        // Part 3f (rule R-3f-1, entry S4w-46; in place of part 3e's rule R-3e-1): Lean checks
        // the declared name of EVERY element before anything of any element
        // (`Term.expandDeclId` for every view, `Lean/Elab/MutualDef.lean:1210-1211`; the view
        // of every type, `Lean/Elab/MutualInductive.lean:1708-1709`), so an element whose name
        // CERTAINLY stands (`standing_declaration`: a constant of the toolchain) refuses the
        // block. What Lean keeps of the elements before that name (their `protected` marks)
        // and which error it gives is not followed: the block, of any number of elements, is
        // a named gap at its command; no element is registered or handed to the observer and
        // no error is predicted. A name that stands without being certain stays the landed
        // gap of the registration (`Redeclared`).
        #[cfg(feature = "instrument-faults")]
        let checks = self.fault != super::TrackerFault::MutualRefusedElementSkippedOnly;
        #[cfg(not(feature = "instrument-faults"))]
        let checks = true;
        let block_namespace = self.curr_namespace().clone();
        let full_names = |e: &Syntax| -> Vec<Name> {
            super::declared_names(e)
                .iter()
                .filter_map(|d| full_declared_name(&block_namespace, d))
                .collect()
        };
        // Part 3g (rule R-3g-1): `nonrec` in a block of two or more definitions. Lean throws
        // in the loop that makes the views (`Lean/Elab/MutualDef.lean:1535-1536`), before
        // `Term.elabMutualDef` and so before the name check of any element: asked BEFORE
        // rule R-3f-1, on the expanded elements, where the predicate is set (the gap is a
        // doubt of the declaration set). Nothing is registered, no handler runs, no error is
        // predicted. A block of one element is not touched.
        #[cfg(feature = "instrument-faults")]
        let asks_nonrec = self.fault != super::TrackerFault::MutualNonrecNotAsked;
        #[cfg(not(feature = "instrument-faults"))]
        let asks_nonrec = true;
        if asks_nonrec && self.decls.generated.is_some() && decls::mutual_nonrec_refused(elems) {
            let name = elems
                .iter()
                .flat_map(full_names)
                .next()
                .unwrap_or_else(|| Name::mk_simple("mutual"));
            self.block_not_followed(
                &name,
                "an element of the `mutual` block of two or more definitions is written `nonrec`: Lean refuses the block before any name is checked; the block is not followed"
                    .to_owned(),
            );
            return;
        }
        // What the text of an element shows (module `refused`): the views of all elements are
        // made, and the levels of all are collected, before anything is added. The block is a
        // gap then; what its elements enter below says nothing, as for a single declaration.
        self.refused_by_text(elems);
        if checks {
            let certain = elems.iter().flat_map(full_names).find_map(|full| {
                let (held, certain) = self.standing_declaration(&full)?;
                certain.then_some((full, held))
            });
            if let Some((full, held)) = certain {
                self.block_not_followed(
                    &full,
                    format!(
                        "the `mutual` block declares `{full}`, which a module of the toolchain declares (`{held}`): Lean refuses the block; what it keeps of the elements before that name and which error it gives is not followed"
                    ),
                );
                return;
            }
        }
        // Part 3f (rule R-3f-2, entry S4w-50): a block of definitions whose headers do not
        // agree by the text is refused whole by Lean, behind the name checks of all elements
        // (`Lean/Elab/MutualDef.lean:75-113`): the marks of every element stay, so the state
        // is not the one before the block: a named gap, nothing registered, no handler run.
        // Asked behind rule R-3f-1 (Lean gives the name's error first) and only with the
        // predicate set (the gap is a doubt of the declaration set).
        #[cfg(feature = "instrument-faults")]
        let compares = self.fault != super::TrackerFault::MutualHeaderMixNotAsked;
        #[cfg(not(feature = "instrument-faults"))]
        let compares = true;
        if compares && self.decls.generated.is_some() {
            if let Some(words) = decls::mutual_headers_refused(elems) {
                let name = elems
                    .iter()
                    .flat_map(full_names)
                    .next()
                    .unwrap_or_else(|| Name::mk_simple("mutual"));
                self.block_not_followed(
                    &name,
                    format!(
                        "the headers of the `mutual` block do not agree ({words}): Lean refuses the block behind the name checks of its elements; the marks it keeps are not followed"
                    ),
                );
                return;
            }
        }
        let outer = self.mutual.take();
        self.mutual = Some(Arc::new(self.mutual_block(elems)));
        // One elaborator takes the elements and adds their constants together
        // (`Lean/Elab/MutualDef.lean`): every element's handlers read the tracker as it is
        // before the FIRST element (rule G2-1's one exception, Lean's own), and what those
        // handlers declared enters BEHIND the block, together (part 3b).
        // Part 3d (rule R-3d): the doubt about a generated name is the one question asked
        // against the OTHER elements, before any of them is registered, so `self` is still the
        // shared moment and nothing of it changes. For every ordered pair `(ei, ej)`, `i ≠ j`,
        // each declared name of `ei` is asked on a copy of the shared moment with `ej` ALONE
        // standing, registered as an element of the block with the kind its declaration gives
        // (both directions, whatever the order in the text). A hit is recorded the landed way
        // (`FileDecls::record_absent` at `AbsentSite::Declaration`: the driver names the gap
        // `GeneratedNameInDoubt` at the command, never passed over under the opt-in);
        // `in_doubt`: whether the question holds for some pair (the rules of the predicate
        // and the reserved names). Only with an observer (no handler runs without one) and
        // with the predicate set.
        // Part 3e (rule R-3e-2, entry S4w-47): the names asked are the constant AND the
        // members the text of the element declares, and a name the copy already HOLDS (the
        // constant or a member of the other element, or a name of before the block) is the
        // landed gap `Redeclared`, as the registration names it for two commands in a row:
        // Lean refuses the block or the kernel the addition, and the text does not say which.
        #[cfg(feature = "instrument-faults")]
        let asks = self.fault != super::TrackerFault::MutualDoubtNotAsked;
        #[cfg(not(feature = "instrument-faults"))]
        let asks = true;
        let mut in_doubt = false;
        if asks && self.ops.is_some() && self.decls.generated.is_some() && elems.len() > 1 {
            // The names the text of an element declares, as `register_declarations` names
            // them: the full declared name in the current namespace (`mkDeclName`),
            // `mkPrivateName` for a private one, then its members (`full ++ member`, private
            // when the parent is or the member is); not an instance without a name.
            let curr = self.curr_namespace();
            let exporting = self.head().scope.is_public;
            let is_module = self.decls.is_module;
            #[cfg(feature = "instrument-faults")]
            let is_module = is_module && self.fault != super::TrackerFault::OwnRegularPublic;
            // The planted fault `MutualDoubtConstantsOnly`: the members are not asked.
            #[cfg(feature = "instrument-faults")]
            let with_members = self.fault != super::TrackerFault::MutualDoubtConstantsOnly;
            #[cfg(not(feature = "instrument-faults"))]
            let with_members = true;
            let names_of = |e: &Syntax| -> Vec<Name> {
                let mut names = Vec::new();
                for d in super::declared_names(e).iter() {
                    // The planted fault `MutualDoubtByText`: the name as written.
                    #[cfg(feature = "instrument-faults")]
                    if self.fault == super::TrackerFault::MutualDoubtByText {
                        if !d.name.is_anonymous() {
                            names.push(d.name.clone());
                        }
                        continue;
                    }
                    let Some(full) = full_declared_name(curr, d) else {
                        continue;
                    };
                    let visibility = if d.private {
                        Visibility::Private
                    } else if d.public {
                        Visibility::Public
                    } else {
                        Visibility::Regular
                    };
                    let is_private = !visibility.is_inferred_public(exporting, is_module);
                    let main = &self.decls.main_module;
                    let private = |n: Name, p: bool| if p { mk_private_name(main, &n) } else { n };
                    names.push(private(full.clone(), is_private));
                    if with_members {
                        for m in &d.members {
                            names.push(private(full.append(&m.name), is_private || m.private));
                        }
                    }
                }
                names
            };
            let asked: Vec<Vec<Name>> = elems.iter().map(names_of).collect();
            for (j, standing) in elems.iter().enumerate() {
                // The owned copy of the shared moment (item A1 of part 3e: no arm that ends
                // the question; `self.ops` is asked above).
                let mut with = self.leaf_copy();
                with.mutual = self.mutual.clone();
                with.register_declarations(standing);
                for (i, names) in asked.iter().enumerate() {
                    // The planted fault `MutualDoubtEarlierOnly`: only against the elements
                    // before the asked one.
                    #[cfg(feature = "instrument-faults")]
                    let later = self.fault == super::TrackerFault::MutualDoubtEarlierOnly && j > i;
                    #[cfg(not(feature = "instrument-faults"))]
                    let later = false;
                    if i == j || later {
                        continue;
                    }
                    for name in names {
                        let site = AbsentSite::Declaration;
                        if let Some((held, _)) = with.standing_declaration(name) {
                            with.decls.record_redeclared(name, &held, site);
                            in_doubt = true;
                        }
                        in_doubt |= with.decls.resolution_in_doubt(name);
                        with.decls.record_absent(name, site);
                    }
                }
            }
        }
        let at = self.at_leaf();
        let mut made = Vec::new();
        for e in elems {
            made.extend(self.elab_leaf(obs, e, at.clone()));
        }
        // No planted fault for "one by one": the elements read the shared moment, and a
        // declaration's handler declares the constant its text names, which is the file's own
        // already (`enter_handler_constants` passes over it); no input tells the two apart.
        if !in_doubt {
            self.enter_made(made);
        }
        self.mutual = outer;
    }

    /// A `mutual` block Lean refuses in a way the port does not follow (rules R-3f-1 and
    /// R-3f-2 of part 3f): the named gap at the block's command, recorded as a doubt of the
    /// declaration set with a sentence of its own (the driver shows `GeneratedNameInDoubt`;
    /// at [`AbsentSite::Declaration`] it is never passed over). The tag is
    /// [`DoubtRule::Redeclared`], the nearest of the rules: no rule of the predicate names a
    /// refused block. Without the predicate nothing is recorded (rule R-3f-1 then does not
    /// hold a name certain, and rule R-3f-2 is not asked).
    fn block_not_followed(&self, name: &Name, generator: String) {
        if let Some(doubt) = &self.decls.generated {
            doubt.record(DoubtHit {
                name: name.clone(),
                namespace: false,
                generator,
                site: AbsentSite::Declaration,
                rule: DoubtRule::Redeclared,
            });
        }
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
    /// declarations of its text. The leaf's handlers read the tracker as it is here, before
    /// the leaf's own registration (rule G2-1 of step S4w, part B); `shared` is the moment the
    /// elements of a `mutual` block share (the tracker before the first element), `None` for
    /// any other leaf. The leaf is played to the observer here, with every operation recorded
    /// before it (part 3b: the tracker and the observer go in step); the answer is what the
    /// leaf's handlers declared, for the caller to enter ([`ContextTracker::enter_made`]).
    pub(super) fn elab_leaf(
        &mut self,
        obs: &mut super::Played<'_>,
        stx: &Syntax,
        shared: Option<Arc<ContextTracker>>,
    ) -> Vec<super::HandlerMade> {
        let at = shared.or_else(|| self.at_leaf());
        let kind = &stx.get_kind();
        self.step(ElabStep::MacrosTried {
            kind,
            expanding: None,
        });
        self.step(ElabStep::Elaborated(kind));
        // The operation takes its place before the registration, as it always did.
        if let (Some(at), Some(ops)) = (at, self.ops.as_mut()) {
            let level = &self.levels[self.levels.len() - 1];
            let mut scope = level.scope.clone();
            scope.mutual_locals = self.mutual.as_ref().map(|m| m.locals.clone());
            ops.push(ScopeOp::Leaf {
                stx: stx.clone(),
                scope,
                at,
            });
        }
        self.register_declarations(stx);
        self.flush(obs);
        // Fix turn 3 of package 9 (finding T-7): of an inductive's computed fields Lean
        // makes `mutual <the fields' definitions> end` and elaborates it by `elabCommand`
        // (`applyComputedFields`, `Lean/Elab/MutualInductive.lean:1649`; real Lean
        // `t3_s_cf`: a macro on `mutual` takes it). The definitions are named `_root_.…`,
        // so `expandDeclNamespace?` gives none and no `mutual` macro of the toolchain
        // expands that block: the one question is the rules of the moment about `mutual`.
        if self.mutual_asks().1 && has_computed_fields(stx) {
            self.ask_synthesized(obs, &super::kinds().mutual);
        }
        obs.handler_constants()
    }
}

/// Whether the declaration `stx` writes computed fields: `optional computedFields` behind
/// the constructors of `inductive` and `coinductive` (`Lean/Parser/Command.lean`, lines
/// 246, 274-279), an argument of the declaration's inner node or the child of one.
fn has_computed_fields(stx: &Syntax) -> bool {
    let fields = Name::dotted("Lean.Parser.Command.computedFields");
    stx.get_arg(1)
        .get_args()
        .iter()
        .any(|a| a.is_of_kind(&fields) || a.get_args().iter().any(|b| b.is_of_kind(&fields)))
}
