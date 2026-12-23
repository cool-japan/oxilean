//! **The list algorithm of the eighth run, kept as a reference** (test code only, step S4v,
//! ninth run): the bodies of `open.rs`, `names.rs`, `record.rs` and `structs.rs` as they stood
//! before the possible open declarations became a description, copied by a script with
//! `self` read as the tracker at the moment of the command. `possible_tests` compares every
//! reader with it.

use super::open::{idents, open_kinds, OpenState};
use super::structs::named_by_text;
use super::ContextTracker;
use crate::env::names::{AskedName, Declarations};
use crate::name::{Name, NameView};
use crate::parser::OpenDecl;
use crate::syntax::Syntax;

/// The tracker with the list of the possible open declarations.
pub(super) struct ListReference<'a> {
    pub(super) t: &'a ContextTracker,
    pub(super) possible: &'a [OpenDecl],
}

impl ListReference<'_> {
    /// The filter of `elab_open`: `found` is what the command gives, `in_scope` what the port
    /// has open after it.
    pub(super) fn store(list: &mut Vec<OpenDecl>, found: Vec<OpenDecl>, in_scope: &[OpenDecl]) {
        for d in found {
            if !in_scope.contains(&d) && !list.contains(&d) {
                list.push(d);
            }
        }
    }

    pub(super) fn lean_opens(&self) -> Vec<OpenDecl> {
        let mut out: Vec<OpenDecl> = self.t.open_decls().to_vec();
        out.extend(self.possible.iter().cloned());
        out
    }

    pub(super) fn namespace_is_certain(&self, ns: &Name) -> bool {
        match self.t.namespaces.imported_registrars(ns) {
            None => self.t.namespaces.is_imported(ns),
            Some(modules) => modules.iter().any(|m| !self.t.decls.module_is_text(m)),
        }
    }

    pub(super) fn lean_namespaces(
        &self,
        st: &OpenState,
        extra: &[OpenDecl],
        id: &Name,
    ) -> Vec<Name> {
        let possible =
            |n: &Name| self.t.namespaces.contains(n) || self.t.decls.namespace_in_doubt(n);
        let mut out: Vec<Name> = Vec::new();
        let mut scope = st.curr_namespace.clone();
        loop {
            match scope.view() {
                NameView::Str(prefix, _) => {
                    let candidate = scope.append(id);
                    if possible(&candidate) {
                        let certain = self.namespace_is_certain(&candidate);
                        out.push(candidate);
                        if certain {
                            break;
                        }
                    }
                    scope = prefix.clone();
                }
                NameView::Anonymous => {
                    let candidate =
                        id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
                    if possible(&candidate) {
                        out.push(candidate);
                    }
                    break;
                }
                NameView::Num(..) => break,
            }
        }
        for decl in st.open_decls.iter().chain(extra) {
            if let OpenDecl::Simple { ns, .. } = decl {
                let candidate = ns.append(id);
                if possible(&candidate) && !out.contains(&candidate) {
                    out.push(candidate);
                }
            }
        }
        out
    }

    pub(super) fn lean_id_targets(
        &self,
        st: &OpenState,
        extra: &[OpenDecl],
        ns: &Name,
        id: &Name,
    ) -> Vec<Name> {
        let decl_name = ns.append(id);
        if self.t.decls.is_certain(&decl_name) {
            return vec![decl_name];
        }
        let possible = |n: &Name| self.t.decls.contains(n) || self.t.decls.resolution_in_doubt(n);
        let mut out: Vec<Name> = Vec::new();
        if possible(&decl_name) {
            out.push(decl_name.clone());
        }
        let opens: Vec<OpenDecl> = st.open_decls.iter().chain(extra).cloned().collect();
        let view = self.t.decls.lean_view(false);
        for a in list_asks(&view, &st.curr_namespace, &opens, &decl_name) {
            if a.fields == 0 && possible(&a.name) && !out.contains(&a.name) {
                out.push(a.name);
            }
        }
        out
    }

    pub(super) fn lean_open_decls(&self, decl: &Syntax, st: &OpenState) -> Vec<OpenDecl> {
        if self.t.decls.generated.is_none() {
            return Vec::new();
        }
        let k = open_kinds();
        let kind = decl.get_kind();
        // The possible entries of earlier commands, then those of this one as they come
        // (`open Lean Elab`: a later identifier resolves with the earlier ones).
        let mut extra: Vec<OpenDecl> = self.possible.to_vec();
        let before = extra.len();
        let named = kind == k.only || kind == k.hiding || kind == k.renaming;
        if named && !decl.get_arg(0).is_ident() {
            return Vec::new();
        }
        if kind == k.simple {
            for id in idents(decl.get_arg(0)) {
                for ns in self.lean_namespaces(st, &extra, id) {
                    extra.push(OpenDecl::Simple {
                        ns,
                        except: Vec::new(),
                    });
                }
            }
        } else if kind == k.only {
            let nss = self.lean_namespaces(st, &extra, decl.get_arg(0).get_id());
            for id in idents(decl.get_arg(2)) {
                let mut found = Vec::new();
                for ns in &nss {
                    for decl_name in self.lean_id_targets(st, &extra, ns, id) {
                        found.push(OpenDecl::Explicit {
                            id: id.clone(),
                            decl_name,
                        });
                    }
                }
                extra.extend(found);
            }
        } else if kind == k.hiding {
            let nss = self.lean_namespaces(st, &extra, decl.get_arg(0).get_id());
            let except: Vec<Name> = idents(decl.get_arg(2)).cloned().collect();
            for ns in nss {
                extra.push(OpenDecl::Simple {
                    ns,
                    except: except.clone(),
                });
            }
        } else if kind == k.renaming {
            let nss = self.lean_namespaces(st, &extra, decl.get_arg(0).get_id());
            for item in decl.get_arg(2).get_args() {
                if !item.is_of_kind(&Name::dotted("Lean.Parser.Command.openRenamingItem")) {
                    continue;
                }
                let from = item.get_arg(0).get_id();
                let to = item.get_arg(2).get_id().clone();
                let mut found = Vec::new();
                for ns in &nss {
                    for decl_name in self.lean_id_targets(st, &extra, ns, from) {
                        found.push(OpenDecl::Explicit {
                            id: to.clone(),
                            decl_name,
                        });
                    }
                }
                extra.extend(found);
            }
        }
        extra.split_off(before)
    }

    pub(super) fn lean_export_aliases(&self, stx: &Syntax, st: &OpenState) -> Vec<(Name, Name)> {
        let ns_stx = stx.get_arg(1);
        if self.t.decls.generated.is_none() || !ns_stx.is_ident() {
            return Vec::new();
        }
        let extra = self.possible.to_vec();
        let nss = self.lean_namespaces(st, &extra, ns_stx.get_id());
        let mut out = Vec::new();
        for id in idents(stx.get_arg(3)) {
            for ns in &nss {
                for target in self.lean_id_targets(st, &extra, ns, id) {
                    out.push((st.curr_namespace.append(id), target));
                }
            }
        }
        out
    }

    /// Every name `note_touched_constants` touched for the identifiers `targets`.
    pub(super) fn touched(&self, targets: &[Name], curr: &Name) -> Vec<Name> {
        let lean_opens = self.lean_opens();
        let opened: Vec<Name> = lean_opens
            .iter()
            .filter_map(|d| match d {
                OpenDecl::Simple { ns, .. } => Some(ns.clone()),
                OpenDecl::Explicit { .. } => None,
            })
            .collect();
        let mut all: Vec<Name> = Vec::new();
        let view = self.t.decls.lean_view(false);
        for id in targets {
            let asked = list_asks(&view, curr, &lean_opens, id);
            for a in asked.into_iter().filter(|a| a.fields == 0) {
                if crate::command::names::is_private_name(&a.name) {
                    all.push(crate::command::names::private_to_user_name(&a.name));
                }
                all.push(a.name);
            }
        }
        for id in targets {
            let id = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
            let mut p = curr.clone();
            loop {
                all.push(p.append(&id));
                if p.is_anonymous() {
                    break;
                }
                p = p.get_prefix();
            }
            for n in &opened {
                all.push(n.append(&id));
            }
        }
        all
    }

    /// `ContextTracker::other_parent_candidate`.
    pub(super) fn other_parent_candidate(
        &self,
        curr: &Name,
        head: &Name,
        structure: &Name,
    ) -> Option<Name> {
        let view = self.t.decls.lean_view(false);
        let asked = list_asks(&view, curr, &self.lean_opens(), head);
        // A certain hit that the text itself names (`p ++ head` for a prefix `p` of the
        // current namespace, or `head`) is found by Lean's resolution without any table: the
        // names the port lacks and its own resolution asked before it were asked for the doubt
        // (`structure_record`'s record is empty here), and those after it Lean does not
        // reach. A name only Lean's tables ask, and every DOUBTFUL constant the port holds
        // under an asked name (its `protected` flag comes from the text too, so the port may
        // have passed over it where Lean stops), is another candidate all the same. A certain
        // hit reached THROUGH an open declaration or an alias of the port is no better than a
        // doubtful one: Lean may lack the entry and go on.
        let by_text = self.t.decls.is_certain(structure)
            && named_by_text(curr, head, structure)
            && !(head.is_atomic() && self.t.decls.is_protected(structure));
        let passed = if by_text {
            list_asks(&self.t.decls, curr, self.t.open_decls(), head)
        } else {
            Vec::new()
        };
        let flag_trusted = false;
        let settled = |a: &AskedName| {
            passed.contains(a)
                && (flag_trusted
                    || !self.t.decls.contains(&a.name)
                    || self.t.decls.is_certain(&a.name))
        };
        asked
            .into_iter()
            .filter(|a| a.name != *structure && !settled(a))
            .map(|a| a.name)
            .find(|n| self.t.decls.contains(n) || self.t.decls.resolution_in_doubt(n))
    }
}

fn list_asks(
    decls: &dyn Declarations,
    ns: &Name,
    open_decls: &[OpenDecl],
    id: &Name,
) -> Vec<AskedName> {
    let view = id.extract_macro_scopes();
    let mut out: Vec<AskedName> = Vec::new();
    let mut current = view.name.clone();
    let mut fields = 0usize;
    while let NameView::Str(prefix, _) = current.view() {
        let prefix = prefix.clone();
        let mut with_scopes = view.clone();
        with_scopes.name = current.clone();
        let id = with_scopes.review();
        let mut round: Vec<Name> = Vec::new();
        // `resolveQualifiedName ns' id'`.
        let qualified = |round: &mut Vec<Name>, ns: &Name| {
            let resolved = ns.append(&id);
            round.extend(decls.private_candidates(&resolved));
            round.extend(decls.aliases(&resolved, false));
            round.push(resolved);
        };
        // `resolveUsingNamespace`.
        let mut walk = ns.clone();
        while let NameView::Str(up, _) = walk.view() {
            let up = up.clone();
            qualified(&mut round, &walk);
            walk = up;
        }
        // `resolveExact`.
        if !id.is_atomic() {
            let exact = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
            round.extend(decls.private_candidates(&exact));
            round.push(exact);
        }
        // The identifier itself and its private forms.
        round.extend(decls.private_candidates(&id));
        round.push(id.clone());
        // `resolveOpenDecls`.
        for decl in open_decls {
            match decl {
                OpenDecl::Simple { ns, except } => {
                    if !except.contains(&id) {
                        qualified(&mut round, ns);
                    }
                }
                OpenDecl::Explicit {
                    id: opened,
                    decl_name,
                } => {
                    if *opened == id {
                        round.push(decl_name.clone());
                    } else if opened.is_prefix_of(&id) {
                        round.push(id.replace_prefix(opened, decl_name));
                    }
                }
            }
        }
        // `getAliases env id'`.
        round.extend(decls.aliases(&id, false));
        // The targets of the targets (wider than Lean's table).
        let mut next = 0;
        while next < round.len() {
            for t in decls.aliases(&round[next].clone(), false) {
                if !round.contains(&t) {
                    round.push(t);
                }
            }
            next += 1;
        }
        for name in round {
            let asked = AskedName { name, fields };
            if !out.contains(&asked) {
                out.push(asked);
            }
        }
        fields += 1;
        current = prefix;
    }
    out
}
