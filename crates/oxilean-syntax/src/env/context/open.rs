//! `open` and `export` (`elabOpen`, `elabOpenDecl`, `resolveId`,
//! `resolveNameUsingNamespacesCore` of `Lean/Elab/Open.lean`; `elabExport` of
//! `Lean/Elab/BuiltinCommand.lean`) with namespace and declaration resolution
//! (`ResolveName.resolveNamespace`, `resolveGlobalConstNoOverloadCore`).
//!
//! # The tables Lean may hold (step S4v, seventh run)
//!
//! The port elaborates `open` and `export` over its own declaration set and namespace table.
//! Both hold entries Lean may not hold: every constant the port entered from TEXT (of the
//! file, and of the summary of a module outside the toolchain) is DOUBTFUL, Lean accepted its
//! declaration or refused it, and a namespace that only such a constant or a module read from
//! text registered is doubtful with it. Three places of the elaboration branch on such an
//! entry, so the open declaration or alias the port adds is ONE of those Lean can have
//! (findings F-a1 and F-a2 of the check of the sixth run; real Lean: `pl_gen_tblopen`,
//! `pl_gen_tblexport`, `pl_gen_tblparent`):
//!
//! | place | Lean (pinned source) | what branches on a doubtful entry |
//! |---|---|---|
//! | the namespace of every form | `resolveNamespaceUsingScope?`, `Lean/ResolveName.lean:237-247`: the innermost `ns' ++ id` that is a namespace, then every `N ++ id` of a simple open (`resolveNamespaceUsingOpenDecls`, `:249-256`; `resolveNamespace`, `:269-272`) | the walk stops at the first namespace held: behind a doubtful one Lean goes on outward; a candidate of an open declaration Lean may lack |
//! | the identifier of `open N (x)`, of a renaming, of a hiding list, of `export N (x)` | `resolveId`, `Lean/Elab/Open.lean:39-44`: `N ++ x` when `env.contains`, else `resolveGlobalConstNoOverloadCore (N ++ x)` | `N.x` held by the port and not by Lean: Lean takes whatever its resolution of `N.x` finds (another constant, or an error) |
//! | several namespaces | `resolveNameUsingNamespacesCore`, `Lean/Elab/Open.lean:54-73`; `resolveUniqueNamespace`, `Lean/ResolveName.lean:370-373` | an ambiguity or an error of the port that Lean does not have, and the other way round |
//!
//! The landed consumers of the port's tables (the stopping
//! [`crate::env::names::resolve_global_name`] and its callers: the parser-name site, the class
//! tables, macro terms) are not changed here: those routes exist in the landed step and are
//! named in the crate's README. For the conclusions step S4v introduced (rule (f)'s touched
//! set, the certainty test of a structure's parents) the tracker keeps, beside the port's
//! tables, **every entry Lean can have and the port did not add**
//! (`ContextTracker::lean_open_decls`, `ContextTracker::lean_export_aliases`), computed
//! without a stop and before the port's own elaboration, whatever that one answers:
//!
//! - **the namespaces** `id` can resolve to in Lean (`lean_namespaces`): every candidate of
//!   the walk that the port holds or cannot exclude, from the innermost outward up to and
//!   including the first CERTAIN one (a namespace a module of the toolchain registered: Lean
//!   holds it and stops there at the latest), and every candidate of a simple open
//!   declaration, of the port's and of the possible ones;
//! - **the targets** of an identifier (`each_id_target`): `N.x` alone when it is certain
//!   (`resolveId` answers it); else `N.x` when the port holds it or cannot exclude it, and
//!   every name Lean's fallback can ask for `N.x` in the rounds without a field access
//!   ([`crate::env::names::resolution_asks`], over the port's and the possible open
//!   declarations and aliases of that moment) that the port holds or cannot exclude;
//! - a simple `open N`: `Simple` for each namespace; `open N hiding xs`: `Simple` with the
//!   hiding list for each; `open N (x)` and `open N renaming x → y`: `Explicit` for each
//!   target; `export N (x)`: the alias `curr ++ x` for each target.
//!
//! What the port's elaboration added itself is left out. The possible open declarations are
//! kept for the whole file and never popped, and the possible alias targets go to the module
//! summary (`ModuleSummary::possible_exports`: aliases live in the environment and reach
//! importers). **Why wider is the safe side for both readers.** An entry only adds names to
//! the enumeration. A touched name that is no constant concludes nothing, and one that is a
//! constant puts the names below it in doubt (a named gap where Lean may register). In the
//! certainty test of a structure's parent another candidate that is held or cannot be
//! excluded withholds the record (the wide rule of step S4t). **An entry the port has and Lean
//! has not** (a simple `open N` of a namespace Lean lacks; every entry of `open A B` or of an
//! `export` of which one identifier fails in Lean: `elabOpen` and `elabExport` then add
//! nothing) only adds names as well. The port's own HIT may rest on such an entry, though:
//! that is why the certainty test takes no hit as Lean's because it is a toolchain constant,
//! unless the text names it without a table (`structs.rs`; real Lean: `pl_gen_tblalias`). The case that is not "one more entry" is the walk that stops at a doubtful
//! namespace `A.N` where Lean opens the outer `N`: `lean_namespaces` gives `N` too.
//!
//! Planted fault `TrackerFault::TablesReadAsLeans`: the possible entries are not read.
//! How the possible entries are kept since the ninth run: the module `possible` beside this one.
//! How the targets of an `export` are kept when they are too many to list (step S4w): the module
//! `targets`; what an `open N (x)` can open, listed or as a set: the module `deferred`.

use super::deferred::{Earlier, Found, ItemTargets};
use super::possible::{
    held_with_macro_scopes, scope_candidates, Interest, ListReader, PossibleOpens,
    PossibleOpensReport, Walk,
};
use super::targets::{target_set, Targets};
#[cfg(feature = "instrument-faults")]
use super::TrackerFault;
use super::{ContextTracker, ElabIssue};
#[cfg(test)]
use crate::env::decls::AliasTargets;
use crate::env::decls::FileDecls;
use crate::env::names::{
    each_asked, resolve_global_name, Declarations, NamespaceSet, OpenSource, Rounds,
};
use crate::name::Name;
use crate::parser::{resolve_namespace, OpenDecl};
use crate::syntax::Syntax;
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

pub(super) struct OpenKinds {
    pub(super) simple: Name,
    pub(super) scoped: Name,
    pub(super) only: Name,
    pub(super) hiding: Name,
    pub(super) renaming: Name,
}

pub(super) fn open_kinds() -> &'static OpenKinds {
    static KINDS: OnceLock<OpenKinds> = OnceLock::new();
    KINDS.get_or_init(|| OpenKinds {
        simple: Name::dotted("Lean.Parser.Command.openSimple"),
        scoped: Name::dotted("Lean.Parser.Command.openScoped"),
        only: Name::dotted("Lean.Parser.Command.openOnly"),
        hiding: Name::dotted("Lean.Parser.Command.openHiding"),
        renaming: Name::dotted("Lean.Parser.Command.openRenaming"),
    })
}

/// Whether a node of the kind writes one namespace first and behind it names that are looked up
/// in it: the forms `N (x)`, `N hiding x` and `N renaming x → y` of `open`
/// (`Lean/Elab/Open.lean`, `elabOpenDecl`).
pub(crate) fn names_one_namespace_first(kind: &Name) -> bool {
    let k = open_kinds();
    *kind == k.only || *kind == k.hiding || *kind == k.renaming
}

/// The identifiers among the children of a node (separators and other atoms skipped).
pub(super) fn idents(stx: &Syntax) -> impl Iterator<Item = &Name> {
    stx.get_args()
        .iter()
        .filter(|a| a.is_ident())
        .map(Syntax::get_id)
}

/// The local state of `elabOpenDecl` (`OpenDecl.State`): later identifiers of the same `open`
/// resolve with the open declarations the earlier ones added (`open Lean Elab`).
#[derive(Clone, Debug)]
pub(super) struct OpenState {
    pub(super) open_decls: Vec<OpenDecl>,
    pub(super) curr_namespace: Name,
}

impl OpenState {
    fn add(&mut self, decl: OpenDecl) {
        self.open_decls.insert(0, decl);
    }
}

/// The tables Lean's `open` reads, as the port has them at one moment: every question of the
/// enumeration of what Lean may hold goes through them (the module documentation).
#[derive(Clone, Copy)]
pub(super) struct Tables<'a> {
    pub(super) decls: &'a FileDecls,
    pub(super) namespaces: &'a NamespaceSet,
    /// The possible open declarations of earlier commands.
    pub(super) possible: &'a PossibleOpens,
}

/// The `open` forms that add open declarations, read from the syntax.
#[derive(Clone, Debug)]
pub(super) enum LeanOpen {
    /// `open A B`.
    Simple(Vec<Name>),
    /// `open N hiding x`.
    Hiding { ns: Name, except: Vec<Name> },
    /// `open N (x)` and `open N renaming x → y`: the identifier read in `N` and the one opened.
    Explicit { ns: Name, items: Vec<(Name, Name)> },
}

impl LeanOpen {
    /// `None`: a form that adds none (`open scoped`), or one `elabOpenDecl` does not match.
    fn read(decl: &Syntax) -> Option<LeanOpen> {
        let k = open_kinds();
        let kind = decl.get_kind();
        if kind == k.simple {
            return Some(LeanOpen::Simple(idents(decl.get_arg(0)).cloned().collect()));
        }
        let named = kind == k.only || kind == k.hiding || kind == k.renaming;
        if !named || !decl.get_arg(0).is_ident() {
            return None;
        }
        let ns = decl.get_arg(0).get_id().clone();
        if kind == k.hiding {
            let except = idents(decl.get_arg(2)).cloned().collect();
            return Some(LeanOpen::Hiding { ns, except });
        }
        let items = if kind == k.only {
            idents(decl.get_arg(2))
                .map(|id| (id.clone(), id.clone()))
                .collect()
        } else {
            decl.get_arg(2)
                .get_args()
                .iter()
                .filter(|i| i.is_of_kind(&Name::dotted("Lean.Parser.Command.openRenamingItem")))
                .map(|i| (i.get_arg(0).get_id().clone(), i.get_arg(2).get_id().clone()))
                .collect()
        };
        Some(LeanOpen::Explicit { ns, items })
    }
}

/// The open declarations the step's own readers go over (seventh run of S4v): the scope's,
/// every one Lean may hold besides (made as they are read: [`super::possible::Walk`]), and
/// those of the command being read.
pub(super) struct LeanOpens<'a> {
    scope: &'a [OpenDecl],
    walk: Option<Walk<'a>>,
    earlier: Option<Earlier<'a>>,
}

impl LeanOpens<'_> {
    /// The number of possible entries read so far.
    pub(super) fn made(&self) -> usize {
        self.walk.as_ref().map_or(0, Walk::made)
    }
}

impl OpenSource for LeanOpens<'_> {
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        self.scope.iter().try_for_each(&mut *visit)?;
        if let Some(walk) = self.walk.as_mut() {
            walk.each_open(round, visit)?;
        }
        match (&self.earlier, round) {
            // The walk over the namespaces (no round) reads simple entries only.
            (Some(earlier), Some(round)) => earlier.each_open(round, visit),
            _ => ControlFlow::Continue(()),
        }
    }
}

/// What an `export` can give one alias.
enum ExportTargets {
    Listed(Vec<Name>),
    /// Too many to list ([`super::targets`]).
    Set(Arc<Targets>),
}

impl<'a> Tables<'a> {
    /// The scope's open declarations and the possible ones.
    fn opens(&self, scope: &'a [OpenDecl]) -> LeanOpens<'a> {
        LeanOpens {
            scope,
            walk: Some(self.possible.walk_over(self.decls)),
            earlier: None,
        }
    }

    /// Whether Lean may hold the namespace `n`. A name at or below a rewritten definition is
    /// always in doubt as a namespace (the lemma of [`super::possible`]).
    pub(super) fn namespace_possible(&self, n: &Name) -> bool {
        self.namespaces.contains(n) || (!n.is_anonymous() && self.decls.is_below_set_name(n)) || {
            self.possible.note_question();
            self.decls.namespace_in_doubt(n)
        }
    }

    /// A namespace Lean holds for certain: a module of the toolchain registered it (shipped
    /// data written from Lean's own environment). A namespace only the file or a module read
    /// from its text registered is doubtful: the port registers the prefixes of every
    /// constant it enters, and Lean may have refused the constant.
    fn namespace_is_certain(&self, ns: &Name) -> bool {
        match self.namespaces.imported_registrars(ns) {
            None => self.namespaces.is_imported(ns),
            Some(modules) => modules.iter().any(|m| !self.decls.module_is_text(m)),
        }
    }

    /// Every namespace `id` can resolve to in Lean (`resolveNamespace`,
    /// `Lean/ResolveName.lean:237-272`) in the namespace `curr`, whatever subset of the
    /// doubtful entries Lean holds (the module documentation). `opens`: the open declarations
    /// of the scope and the possible ones so far.
    pub(super) fn lean_namespaces(
        &self,
        curr: &Name,
        opens: &mut dyn OpenSource,
        id: &Name,
    ) -> Vec<Name> {
        let mut out: Vec<Name> = Vec::new();
        let _ = self.each_namespace(curr, opens, id, &mut |n| {
            out.push(n.clone());
            ControlFlow::Continue(())
        });
        out
    }

    /// The namespaces of [`Self::lean_namespaces`] one by one, each once, until `visit` breaks.
    fn each_namespace(
        &self,
        curr: &Name,
        opens: &mut dyn OpenSource,
        id: &Name,
        visit: &mut dyn FnMut(&Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let mut found: HashSet<Name> = HashSet::new();
        let mut stopped = ControlFlow::Continue(());
        scope_candidates(curr, id, &mut |candidate| {
            if self.namespace_possible(&candidate) {
                let certain = self.namespace_is_certain(&candidate);
                stopped = visit(&candidate);
                found.insert(candidate);
                if certain {
                    return ControlFlow::Break(());
                }
            }
            stopped
        });
        stopped?;
        opens.each_open(None, &mut |decl| {
            if let OpenDecl::Simple { ns, .. } = decl {
                let candidate = ns.append(id);
                if !found.contains(&candidate) && self.namespace_possible(&candidate) {
                    let further = visit(&candidate);
                    found.insert(candidate);
                    return further;
                }
            }
            ControlFlow::Continue(())
        })
    }

    /// Every constant Lean's `resolveId ns id` (`Lean/Elab/Open.lean:39-44`) can answer,
    /// whatever subset of the doubtful constants Lean holds (the module documentation), one by
    /// one, each once, until `visit` breaks.
    fn each_id_target(
        &self,
        curr: &Name,
        opens: &mut dyn OpenSource,
        ns: &Name,
        id: &Name,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let decl_name = ns.append(id);
        if self.decls.is_certain(&decl_name) {
            return visit(decl_name);
        }
        let possible = |n: &Name| self.decls.contains(n) || self.decls.resolution_in_doubt(n);
        if possible(&decl_name) {
            visit(decl_name.clone())?;
        }
        let view = self.decls.lean_view(false);
        let mut stopped = ControlFlow::Continue(());
        each_asked(&view, curr, opens, &decl_name, Rounds::Whole, &mut |a| {
            // Each asked name comes once; `decl_name` was tested above.
            if a.name != decl_name && possible(&a.name) {
                stopped = visit(a.name);
            }
            stopped
        });
        stopped
    }

    /// Every target of the identifier `id` of an `export ns (id)` or an `open ns (id)` in the
    /// state `st`, in the order of the list algorithm (one can come twice, through two
    /// namespaces), until `visit` breaks (step S4w). `earlier`: what the items before it
    /// open.
    pub(super) fn each_target(
        &self,
        st: &OpenState,
        ns: &Name,
        id: &Name,
        earlier: Option<Earlier<'_>>,
        reader: ListReader,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let curr = &st.curr_namespace;
        let (mut outer, mut inner) = (self.opens(&st.open_decls), self.opens(&st.open_decls));
        inner.earlier = earlier;
        // Such a name is never in doubt: only a few entries can matter (module `narrowed`).
        if let Some(walk) = outer.walk.as_mut() {
            let items = earlier.map_or(&[][..], |e| e.items);
            walk.interest = self.interest(st, ns, id, items);
        }
        let found = self.each_namespace(curr, &mut outer, ns, &mut |ns| {
            self.each_id_target(curr, &mut inner, ns, id, visit)
        });
        let read = outer.made().max(inner.made());
        self.possible.note_size(reader, read);
        found
    }

    /// Which absorbed entries can matter for the namespaces `ns` can be, where `ns` or `id` has
    /// macro scopes.
    fn interest(
        &self,
        st: &OpenState,
        ns: &Name,
        id: &Name,
        earlier: &[ItemTargets],
    ) -> Option<Interest> {
        if self.possible.absorbed().is_empty() {
            return None;
        }
        if ns.has_macro_scopes() {
            let registered = self.namespaces.with_macro_scopes();
            return Some(Interest::of_namespaces(&registered, ns));
        }
        if !id.has_macro_scopes() {
            return None;
        }
        let mut replaced = self.possible.explicit_identifiers();
        replaced.push(Name::mk_simple("_root_"));
        replaced.extend(earlier.iter().map(|item| item.to.clone()));
        replaced.extend(st.open_decls.iter().filter_map(|d| match d {
            OpenDecl::Explicit { id, .. } => Some(id.clone()),
            OpenDecl::Simple { .. } => None,
        }));
        let held = held_with_macro_scopes(self.decls);
        Some(Interest::of_targets(&held, &ns.append(id), replaced))
    }

    /// The targets of [`Self::each_target`]: listed up to
    /// [`PossibleOpens::listed_targets`] different ones, and beyond that where the set would cost
    /// more than the list; else a set.
    ///
    /// What the set costs is what it follows one by one ([`target_set`]). The list goes on while
    /// that is too much for what is listed already ([`PossibleOpens::may_follow`]), and a list
    /// that would double with every opened identifier is left for the set all the same. Which of the
    /// two it is no reader's answer depends on.
    ///
    /// **A target the alias of an `export` lists already does not count** (third fix of part A): the
    /// list of the alias does not grow by it (`OwnDecls::add_possible_alias_list` keeps a target
    /// once), so what the list costs is the targets that are new to the alias. An `export` whose
    /// alias is among the names it asks has every listed target of the alias among its own; counted,
    /// they left a list that would not have grown for a set that costs its states, its names and the
    /// index of the imports' constants.
    pub(super) fn targets(
        &self,
        st: &OpenState,
        ns: &Name,
        id: &Name,
        earlier: Option<Earlier<'_>>,
        reader: ListReader,
    ) -> Found {
        let mut listed: Vec<Name> = Vec::new();
        let mut different: HashSet<Name> = HashSet::new();
        let mut limit = self.possible.first_attempt(ns, id);
        let mut set = None;
        // The targets the alias lists already, looked at when the list first passes its length;
        // how many of the different targets are among them.
        let alias = (reader == ListReader::Export && earlier.is_none())
            .then(|| st.curr_namespace.append(id));
        #[cfg(feature = "instrument-faults")]
        let alias = alias.filter(|_| self.possible.fault != TrackerFault::ListedTargetsCounted);
        let mut held: Option<HashSet<&Name>> = None;
        let mut not_new = 0;
        let _ = self.each_target(st, ns, id, earlier, reader, &mut |n| {
            // The same name through another namespace comes again, as the list algorithm wrote it,
            // but not as a second copy.
            let n = match different.get(&n) {
                Some(first) => first.clone(),
                None => {
                    different.insert(n.clone());
                    if held.as_ref().is_some_and(|h| h.contains(&n)) {
                        not_new += 1;
                    }
                    n
                }
            };
            listed.push(n);
            if different.len() <= limit {
                return ControlFlow::Continue(());
            }
            if let (None, Some(alias)) = (&held, &alias) {
                let of_alias: HashSet<&Name> = self.decls.own.listed_alias_targets(alias).collect();
                not_new = different.iter().filter(|n| of_alias.contains(n)).count();
                held = Some(of_alias);
            }
            if different.len() - not_new <= limit {
                return ControlFlow::Continue(());
            }
            let items = earlier.map_or(&[][..], |e| e.items);
            let most = self.possible.may_follow(ns, id, different.len());
            set = target_set(self, st, ns, id, items, most);
            #[cfg(test)]
            if set.is_none() {
                super::targets::note_given_up(|work| work.attempts += 1);
            }
            limit = self.possible.next_attempt(different.len());
            match set {
                Some(_) => ControlFlow::Break(()),
                None => ControlFlow::Continue(()),
            }
        });
        self.possible
            .note_answer(ns, id, different.len(), set.is_some());
        set.map_or(Found::Listed(listed), Found::Set)
    }

    /// What `open N (x)` or `open N renaming x → y` can open in the state `st`, item by item, each
    /// later identifier over the results of the earlier ones (`open Lean Elab`).
    pub(super) fn explicit(
        &self,
        st: &OpenState,
        ns: &Name,
        items: &[(Name, Name)],
        reader: ListReader,
    ) -> Vec<ItemTargets> {
        let mut out: Vec<ItemTargets> = Vec::new();
        for (from, to) in items {
            let earlier = Earlier {
                tables: *self,
                state: st,
                ns,
                items: &out,
            };
            let found = self.targets(st, ns, from, Some(earlier), reader);
            out.push(ItemTargets {
                from: from.clone(),
                to: to.clone(),
                found,
            });
        }
        out
    }
}

impl ContextTracker {
    /// `resolveNamespace` (the identifier version, through `resolveNamespaceCore`): the
    /// namespaces, or `unknown namespace` when there is none.
    fn resolve_ns_core(&mut self, st: &OpenState, id: &Name) -> Option<Vec<Name>> {
        #[cfg(feature = "instrument-faults")]
        let oldest_first: Vec<OpenDecl>;
        #[cfg(feature = "instrument-faults")]
        let open_decls: &[OpenDecl] = if self.fault == TrackerFault::OpenOldestFirst {
            oldest_first = st.open_decls.iter().rev().cloned().collect();
            &oldest_first
        } else {
            &st.open_decls
        };
        #[cfg(not(feature = "instrument-faults"))]
        let open_decls: &[OpenDecl] = &st.open_decls;
        // Step S4t: every candidate the set lacks is asked whether Lean may have registered it
        // (`resolveNamespace` opens every candidate that exists, not only the first).
        let nss = resolve_namespace(
            &|n| {
                let found = self.namespaces.contains(n);
                if !found {
                    self.decls
                        .record_absent(n, crate::env::generated::AbsentSite::Namespace);
                }
                found
            },
            &st.curr_namespace,
            open_decls,
            id,
        );
        if nss.is_empty() {
            self.effects
                .issues
                .push(ElabIssue::UnknownNamespace(id.clone()));
            None
        } else {
            Some(nss)
        }
    }

    /// `resolveUniqueNamespace`.
    fn resolve_unique_ns(&mut self, st: &OpenState, id: &Name) -> Option<Name> {
        let mut nss = self.resolve_ns_core(st, id)?;
        if nss.len() == 1 {
            nss.pop()
        } else {
            self.effects
                .issues
                .push(ElabIssue::AmbiguousNamespace(id.clone(), nss));
            None
        }
    }

    /// `elabOpen`: the open declarations of the head scope become those `elabOpenDecl` returns;
    /// on an error nothing changes there, while the activations made before it stay.
    pub(super) fn elab_open(&mut self, decl: &Syntax) {
        let mut st = self.open_state();
        #[cfg(feature = "instrument-faults")]
        {
            self.possible_opens.fault = self.fault;
        }
        // Seventh run of S4v: what Lean may hold after this `open`, computed before the
        // port's own elaboration and whatever that one answers (the module documentation).
        // Empty outside mode N (no predicate set: a complete environment, where the port's
        // elaboration is Lean's).
        #[cfg(test)]
        let listed = self.listed_opens(decl, &st);
        let command = LeanOpen::read(decl).filter(|_| self.decls.generated.is_some());
        let reads = command.is_some();
        let pending = command.and_then(|c| {
            self.possible_opens
                .begin(&self.decls, &self.namespaces, &st, c)
        });
        if self.elab_open_decl(decl, &mut st).is_some() {
            self.head_mut().scope.open_decls = Arc::from(st.open_decls);
        }
        if reads {
            let in_scope = self.head().scope.open_decls.clone();
            self.possible_opens.end(&in_scope, pending);
        }
        #[cfg(test)]
        self.store_listed_opens(listed);
    }

    /// What the list algorithm gives for the command (the differential test's reference).
    #[cfg(test)]
    fn listed_opens(&self, decl: &Syntax, st: &OpenState) -> Vec<OpenDecl> {
        let Some(possible) = self.shadow.as_deref() else {
            return Vec::new();
        };
        super::open_reference::ListReference { t: self, possible }.lean_open_decls(decl, st)
    }

    /// Stores it as the list algorithm did.
    #[cfg(test)]
    fn store_listed_opens(&mut self, found: Vec<OpenDecl>) {
        let in_scope = self.head().scope.open_decls.clone();
        if let Some(list) = self.shadow.as_mut() {
            super::open_reference::ListReference::store(list, found, &in_scope);
        }
    }

    /// The state `open` and `export` start from.
    pub(super) fn open_state(&self) -> OpenState {
        let head = &self.head().scope;
        OpenState {
            open_decls: head.open_decls.to_vec(),
            curr_namespace: head.curr_namespace.clone(),
        }
    }

    /// The tables of this moment, for the enumeration of what Lean may hold.
    fn lean_tables(&self) -> Tables<'_> {
        Tables {
            decls: &self.decls,
            namespaces: &self.namespaces,
            possible: &self.possible_opens,
        }
    }

    /// The open declarations the step's own readers go over (seventh run of S4v): the
    /// scope's and every one Lean may hold besides (the module documentation), made as they
    /// are read (ninth run). The planted fault [`TrackerFault::TablesReadAsLeans`] gives the
    /// scope's alone.
    pub(super) fn lean_opens(&self) -> LeanOpens<'_> {
        let mut opens = self.lean_tables().opens(self.open_decls());
        if self.tables_as_lean() {
            opens.walk = None;
        }
        opens
    }

    /// What the possible open declarations of the file so far are kept as and cost (step S4v,
    /// ninth run): figures of an instrument.
    pub fn possible_opens_report(&self) -> PossibleOpensReport {
        PossibleOpensReport {
            patterns: self
                .decls
                .generated
                .as_ref()
                .map_or(0, |g| g.touched_pattern_count()),
            largest_walked: self.decls.imported.largest_walked(),
            ..self.possible_opens.report()
        }
    }

    /// The planted fault [`TrackerFault::TablesReadAsLeans`].
    #[cfg(feature = "instrument-faults")]
    pub(super) fn tables_as_lean(&self) -> bool {
        self.fault == TrackerFault::TablesReadAsLeans
    }

    /// Without the feature `instrument-faults` there is no fault.
    #[cfg(not(feature = "instrument-faults"))]
    pub(super) fn tables_as_lean(&self) -> bool {
        false
    }

    /// Every alias Lean may hold after `export N (ids)` in the state `st` (the module
    /// documentation) with its targets; empty outside mode N. Up to
    /// [`PossibleOpens::listed_targets`] different targets of an identifier are listed in any case;
    /// whether more are a list or a set is decided by lengths ([`Tables::targets`]).
    fn possible_export(&self, stx: &Syntax, st: &OpenState) -> Vec<(Name, ExportTargets)> {
        let ns_stx = stx.get_arg(1);
        if self.decls.generated.is_none() || !ns_stx.is_ident() {
            return Vec::new();
        }
        let tables = self.lean_tables();
        let ns = ns_stx.get_id();
        let targets = |id: &Name| match tables.targets(st, ns, id, None, ListReader::Export) {
            Found::Listed(list) => ExportTargets::Listed(list),
            Found::Set(set) => ExportTargets::Set(Arc::new(Targets::new(&tables, st, ns, id, set))),
        };
        idents(stx.get_arg(3))
            .map(|id| (st.curr_namespace.append(id), targets(id)))
            .collect()
    }

    /// The aliases of `possible_export` as `(alias, target)`, for the differential test.
    #[cfg(test)]
    pub(super) fn lean_export_aliases(&self, stx: &Syntax, st: &OpenState) -> Vec<(Name, Name)> {
        let ns_stx = stx.get_arg(1);
        if self.decls.generated.is_none() || !ns_stx.is_ident() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (alias, targets) in self.possible_export(stx, st) {
            let mut keep = |n: Name| {
                out.push((alias.clone(), n));
                ControlFlow::Continue(())
            };
            let _ = match targets {
                ExportTargets::Listed(list) => list.into_iter().try_for_each(&mut keep),
                ExportTargets::Set(set) => set.each(&mut keep),
            };
        }
        out
    }

    /// The planted fault [`TrackerFault::HidingActivatesNothing`].
    #[cfg(feature = "instrument-faults")]
    fn hiding_activates_nothing(&self) -> bool {
        self.fault == TrackerFault::HidingActivatesNothing
    }

    /// Without the feature `instrument-faults` there is no fault.
    #[cfg(not(feature = "instrument-faults"))]
    fn hiding_activates_nothing(&self) -> bool {
        false
    }

    /// The planted fault [`TrackerFault::DropUnscopedLongSingle`]: the namespaces of a
    /// one-identifier `open` of a name of two or more components, dropped unless the file
    /// registered one of them.
    #[cfg(feature = "instrument-faults")]
    fn fault_drops(&self, ids: usize, id: &Name, nss: &[Name]) -> bool {
        self.fault == TrackerFault::DropUnscopedLongSingle
            && ids == 1
            && id.get_num_parts() >= 2
            && !nss.iter().any(|n| self.namespaces.own().any(|o| o == n))
    }

    /// `elabOpenDecl`, its five forms. `None` on an elaboration error.
    fn elab_open_decl(&mut self, decl: &Syntax, st: &mut OpenState) -> Option<()> {
        let k = open_kinds();
        let kind = decl.get_kind();
        let named = kind == k.only || kind == k.hiding || kind == k.renaming;
        if named && !decl.get_arg(0).is_ident() {
            // A namespace part missing after a parse error: the quotation patterns of
            // `elabOpenDecl` do not match (`throwUnsupportedSyntax`).
            return None;
        }
        if kind == k.simple {
            #[cfg(feature = "instrument-faults")]
            let count = idents(decl.get_arg(0)).count();
            for id in idents(decl.get_arg(0)) {
                let nss = self.resolve_ns_core(st, id)?;
                #[cfg(feature = "instrument-faults")]
                if self.fault_drops(count, id, &nss) {
                    self.effects
                        .issues
                        .push(ElabIssue::UnknownNamespace(id.clone()));
                    return None;
                }
                for ns in nss {
                    st.add(OpenDecl::Simple {
                        ns: ns.clone(),
                        except: Vec::new(),
                    });
                    self.activate(&ns);
                }
            }
        } else if kind == k.scoped {
            for id in idents(decl.get_arg(1)) {
                for ns in self.resolve_ns_core(st, id)? {
                    self.activate(&ns);
                }
            }
        } else if kind == k.only {
            let nss = self.resolve_ns_core(st, decl.get_arg(0).get_id())?;
            for id in idents(decl.get_arg(2)) {
                let decl_name = self.resolve_name_using_namespaces(st, &nss, id)?;
                st.add(OpenDecl::Explicit {
                    id: id.clone(),
                    decl_name,
                });
            }
        } else if kind == k.hiding {
            let ns = self.resolve_unique_ns(st, decl.get_arg(0).get_id())?;
            if !self.hiding_activates_nothing() {
                self.activate(&ns);
            }
            let except: Vec<Name> = idents(decl.get_arg(2)).cloned().collect();
            for id in &except {
                self.resolve_id_or_issue(st, &ns, id)?;
            }
            st.add(OpenDecl::Simple { ns, except });
        } else if kind == k.renaming {
            let ns = self.resolve_unique_ns(st, decl.get_arg(0).get_id())?;
            for item in decl.get_arg(2).get_args() {
                // `openRenamingItem`: `from " → " to`; the separators `,` are atoms.
                if !item.is_of_kind(&Name::dotted("Lean.Parser.Command.openRenamingItem")) {
                    continue;
                }
                let from = item.get_arg(0).get_id();
                let to = item.get_arg(2).get_id().clone();
                let decl_name = self.resolve_id_or_issue(st, &ns, from)?;
                st.add(OpenDecl::Explicit { id: to, decl_name });
            }
        }
        Some(())
    }

    /// `resolveId ns idStx` with its error recorded.
    fn resolve_id_or_issue(&mut self, st: &OpenState, ns: &Name, id: &Name) -> Option<Name> {
        match resolve_id(&self.decls, st, ns, id) {
            Ok(n) => Some(n),
            Err(issue) => {
                self.effects.issues.push(issue);
                None
            }
        }
    }

    /// `resolveNameUsingNamespacesCore nss idStx` with its error recorded.
    fn resolve_name_using_namespaces(
        &mut self,
        st: &OpenState,
        nss: &[Name],
        id: &Name,
    ) -> Option<Name> {
        match resolve_name_using_namespaces_core(&self.decls, st, nss, id) {
            Ok(n) => Some(n),
            Err(issue) => {
                self.effects.issues.push(issue);
                None
            }
        }
    }

    /// `elabExport`: `export X (a b)` adds the aliases `curr ++ a ↦ X.a` (each resolved as
    /// `open X (a)` would) once every identifier resolved; `X` must not be the current namespace
    /// alone.
    pub(super) fn elab_export(&mut self, stx: &Syntax) {
        let ns_stx = stx.get_arg(1);
        if !ns_stx.is_ident() {
            return;
        }
        let st = self.open_state();
        #[cfg(feature = "instrument-faults")]
        {
            self.possible_opens.fault = self.fault;
        }
        // Seventh run of S4v: the aliases Lean may hold after this `export`, whatever the
        // port's own elaboration answers (the module documentation).
        if self.decls.generated.is_some() {
            self.possible_opens.keep_opens(&st.open_decls);
        }
        let possible = self.possible_export(stx, &st);
        self.elab_export_in(stx, &st);
        for (alias, targets) in possible {
            match targets {
                ExportTargets::Listed(list) => {
                    self.decls.own.add_possible_alias_list(alias, list);
                }
                ExportTargets::Set(set) => {
                    #[cfg(test)]
                    if self.shadow.is_some() {
                        super::possible_tests::targets_tests::the_set_is_the_list(&*set);
                    }
                    self.decls.own.add_possible_alias_set(alias, set);
                    #[cfg(test)]
                    if self.shadow.is_some() {
                        super::possible_tests::targets_tests::the_importer_reads_the_list(
                            &self.decls,
                        );
                    }
                }
            }
        }
    }

    /// The port's own elaboration of `export` (the body of [`Self::elab_export`]).
    fn elab_export_in(&mut self, stx: &Syntax, st: &OpenState) {
        let ns_stx = stx.get_arg(1);
        let Some(nss) = self.resolve_ns_core(st, ns_stx.get_id()) else {
            return;
        };
        if nss.len() == 1 && nss[0] == st.curr_namespace {
            self.effects.issues.push(ElabIssue::SelfExport);
            return;
        }
        let mut aliases = Vec::new();
        for id in idents(stx.get_arg(3)) {
            let Some(decl_name) = self.resolve_name_using_namespaces(st, &nss, id) else {
                return;
            };
            aliases.push((st.curr_namespace.append(id), decl_name));
        }
        for (alias, target) in aliases {
            self.decls.own.add_alias(alias, target);
        }
    }
}

/// `resolveId ns idStx` (`Lean/Elab/Open.lean`): `ns ++ id` if the environment contains it,
/// else `resolveGlobalConstNoOverloadCore (ns ++ id)` with the open declarations and current
/// namespace of `elabOpenDecl`'s local state.
///
/// Step S4v (finding B-F5): every miss is a conclusion from absence
/// ([`crate::env::generated::AbsentSite::OpenId`]): a generated `N.x` (`instReprT` below a
/// `deriving Repr` in `N`) exists in Lean, and the open declaration is added there.
fn resolve_id(decls: &FileDecls, st: &OpenState, ns: &Name, id: &Name) -> Result<Name, ElabIssue> {
    use crate::env::names::Declarations;
    let noting = crate::env::names::NotingDecls {
        inner: decls,
        site: crate::env::generated::AbsentSite::OpenId,
    };
    let decl_name = ns.append(id);
    if noting.contains(&decl_name) {
        return Ok(decl_name);
    }
    resolve_global_const_no_overload_core(&noting, st, &decl_name)
}

/// `resolveGlobalConstNoOverloadCore n`: `resolveGlobalName`, the results without field accesses
/// (`filterFieldList`: none is `unknown constant`), exactly one (`ensureNoOverload`).
fn resolve_global_const_no_overload_core(
    decls: &dyn crate::env::names::Declarations,
    st: &OpenState,
    n: &Name,
) -> Result<Name, ElabIssue> {
    let mut cs: Vec<Name> = resolve_global_name(decls, &st.curr_namespace, &st.open_decls, n)
        .into_iter()
        .filter(|(_, fields)| fields.is_empty())
        .map(|(c, _)| c)
        .collect();
    match cs.len() {
        0 => Err(ElabIssue::UnknownConstant(n.clone())),
        1 => Ok(cs.remove(0)),
        _ => Err(ElabIssue::AmbiguousIdentifier(n.clone(), cs)),
    }
}

/// `resolveNameUsingNamespacesCore nss idStx`: `resolveId` in every namespace; the errors only
/// when all failed (the one error, or `failed to open` for several), the declaration when
/// exactly one succeeded, else `ambiguous identifier`.
fn resolve_name_using_namespaces_core(
    decls: &FileDecls,
    st: &OpenState,
    nss: &[Name],
    id: &Name,
) -> Result<Name, ElabIssue> {
    let mut errors = Vec::new();
    let mut result = Vec::new();
    for ns in nss {
        match resolve_id(decls, st, ns, id) {
            Ok(n) => result.push(n),
            Err(e) => errors.push(e),
        }
    }
    if errors.len() == nss.len() {
        return Err(if errors.len() == 1 {
            errors.remove(0)
        } else {
            ElabIssue::FailedToOpen(id.clone())
        });
    }
    if result.len() == 1 {
        Ok(result.remove(0))
    } else {
        Err(ElabIssue::AmbiguousIdentifier(id.clone(), result))
    }
}
