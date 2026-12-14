//! `open` and `export` (`elabOpen`, `elabOpenDecl`, `resolveId`,
//! `resolveNameUsingNamespacesCore` of `Lean/Elab/Open.lean`; `elabExport` of
//! `Lean/Elab/BuiltinCommand.lean`) with namespace and declaration resolution
//! (`ResolveName.resolveNamespace`, `resolveGlobalConstNoOverloadCore`).

#[cfg(feature = "instrument-faults")]
use super::TrackerFault;
use super::{ContextTracker, ElabIssue};
use crate::env::decls::FileDecls;
use crate::env::names::resolve_global_name;
use crate::name::Name;
use crate::parser::{resolve_namespace, OpenDecl};
use crate::syntax::Syntax;
use std::sync::{Arc, OnceLock};

struct OpenKinds {
    simple: Name,
    scoped: Name,
    only: Name,
    hiding: Name,
    renaming: Name,
}

fn open_kinds() -> &'static OpenKinds {
    static KINDS: OnceLock<OpenKinds> = OnceLock::new();
    KINDS.get_or_init(|| OpenKinds {
        simple: Name::dotted("Lean.Parser.Command.openSimple"),
        scoped: Name::dotted("Lean.Parser.Command.openScoped"),
        only: Name::dotted("Lean.Parser.Command.openOnly"),
        hiding: Name::dotted("Lean.Parser.Command.openHiding"),
        renaming: Name::dotted("Lean.Parser.Command.openRenaming"),
    })
}

/// The identifiers among the children of a node (separators and other atoms skipped).
fn idents(stx: &Syntax) -> impl Iterator<Item = &Name> {
    stx.get_args()
        .iter()
        .filter(|a| a.is_ident())
        .map(Syntax::get_id)
}

/// The local state of `elabOpenDecl` (`OpenDecl.State`): later identifiers of the same `open`
/// resolve with the open declarations the earlier ones added (`open Lean Elab`).
struct OpenState {
    open_decls: Vec<OpenDecl>,
    curr_namespace: Name,
}

impl OpenState {
    fn add(&mut self, decl: OpenDecl) {
        self.open_decls.insert(0, decl);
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
                    self.decls.record_absent(n, true);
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
        let head = &self.head().scope;
        let mut st = OpenState {
            open_decls: head.open_decls.to_vec(),
            curr_namespace: head.curr_namespace.clone(),
        };
        if self.elab_open_decl(decl, &mut st).is_some() {
            self.head_mut().scope.open_decls = Arc::from(st.open_decls);
        }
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
        let head = &self.head().scope;
        let st = OpenState {
            open_decls: head.open_decls.to_vec(),
            curr_namespace: head.curr_namespace.clone(),
        };
        let Some(nss) = self.resolve_ns_core(&st, ns_stx.get_id()) else {
            return;
        };
        if nss.len() == 1 && nss[0] == st.curr_namespace {
            self.effects.issues.push(ElabIssue::SelfExport);
            return;
        }
        let mut aliases = Vec::new();
        for id in idents(stx.get_arg(3)) {
            let Some(decl_name) = self.resolve_name_using_namespaces(&st, &nss, id) else {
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
fn resolve_id(decls: &FileDecls, st: &OpenState, ns: &Name, id: &Name) -> Result<Name, ElabIssue> {
    use crate::env::names::Declarations;
    let decl_name = ns.append(id);
    if decls.contains(&decl_name) {
        return Ok(decl_name);
    }
    resolve_global_const_no_overload_core(decls, st, &decl_name)
}

/// `resolveGlobalConstNoOverloadCore n`: `resolveGlobalName`, the results without field accesses
/// (`filterFieldList`: none is `unknown constant`), exactly one (`ensureNoOverload`).
fn resolve_global_const_no_overload_core(
    decls: &FileDecls,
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
