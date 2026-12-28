//! What [`GeneratedDoubt`] is given (moved out of the module's file in the seventh run of step
//! S4v by a script, no body changed): the records the tracker writes for the file, what a
//! module summary takes from them, and what the header hands over from the summaries of the
//! imports.

use super::{DeclKind, GeneratedDoubt};
use crate::env::structures::StructureRecord;
use crate::name::{Name, NameView};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// **What a module stores of tactics that other declarations elaborate** (step S4v, eighth run,
/// findings R2A-2 and R2A-3 of its second check): the tactic of an `autoParam` is elaborated in
/// the declaration that uses the parameter.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum StoredTactic {
    /// None.
    #[default]
    None,
    /// The text of a declaration or a `variable` command stores one.
    Written,
    /// A template stores one, whose text the use of the macro can give.
    Template,
}

impl GeneratedDoubt {
    /// The same predicate with what the lower-bound imports store of tactics (`None`: not
    /// recorded by one of them, then a template with one is taken as known).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{GeneratedDoubt, StoredTactic};
    /// use oxilean_syntax::name::Name;
    /// let none = |_: &Name| None;
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some([Name::dotted("go")].into_iter().collect()));
    /// let clean = doubt.with_imported_stored_tactics(Some(StoredTactic::None));
    /// assert!(clean.possibly_generated(&Name::dotted("go"), &none).is_some());
    /// assert!(clean.possibly_generated(&Name::dotted("f.go"), &none).is_none());
    /// // `def foo (h : Nat := by exact (let rec go … )) …`: any `f` that uses `foo` has `f.go`.
    /// let stored = doubt.with_imported_stored_tactics(Some(StoredTactic::Written));
    /// assert!(stored.possibly_generated(&Name::dotted("f.go"), &none).is_some());
    /// assert!(stored.possibly_generated(&Name::dotted("f.other"), &none).is_none());
    /// let unknown = doubt.with_imported_stored_tactics(None);
    /// assert!(unknown.possibly_generated(&Name::dotted("f.go"), &none).is_some());
    /// ```
    pub fn with_imported_stored_tactics(&self, imported: Option<StoredTactic>) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_stored: imported,
            ..self.clone()
        }
    }

    /// Records what a command of the file stores.
    pub fn note_stored_tactic(&mut self, stored: StoredTactic) {
        self.stored = self.stored.max(stored);
    }

    /// What the file and its imports outside the toolchain store of tactics (an import that does
    /// not record it: a template).
    pub fn stored_tactic(&self) -> StoredTactic {
        let imported = match self.imported_stored {
            None if self.any_lower_bound_import() => StoredTactic::Template,
            None => StoredTactic::None,
            Some(stored) => stored,
        };
        self.stored.max(imported)
    }

    /// The same predicate with the written auxiliary names of the lower-bound imports (rule
    /// (a)'s narrowing; `None`: not recorded by one of them, then every component below one of
    /// their constants is in doubt).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "S").then(|| "the module `M`".to_string());
    /// let narrow = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()));
    /// assert!(narrow.possibly_generated(&Name::dotted("S.Free"), &module).is_none());
    /// let wide = narrow.with_imported_aux(None);
    /// assert!(wide.possibly_generated(&Name::dotted("S.Free"), &module).is_some());
    /// ```
    pub fn with_imported_aux(
        &self,
        imported_aux: Option<std::collections::BTreeSet<String>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_aux: imported_aux.map(Arc::new),
            ..self.clone()
        }
    }

    /// The same predicate with the extending structures of the lower-bound imports (`None`:
    /// not recorded by one of them, then an uppercase component below any of their constants
    /// is in doubt).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "S").then(|| "the module `M`".to_string());
    /// let set = std::collections::BTreeSet::from([Name::dotted("S")]);
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(set));
    /// assert!(doubt.possibly_generated(&Name::dotted("S.X"), &module).is_some());
    /// ```
    pub fn with_imported_extending(
        &self,
        imported_extending: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_extending: imported_extending.map(Arc::new),
            ..self.clone()
        }
    }

    /// The same predicate with the structures without parents of the lower-bound imports and
    /// the conditional members of their closed lists (step S4v, entry 4; `None`: not recorded
    /// by one of them, then rule (a) below their constants keeps the wide side).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DeclKind, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "L").then(|| "the module `M`".to_string());
    /// let set = std::collections::BTreeSet::from([Name::dotted("L")]);
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()))
    ///     .with_imported_touched(Some(Default::default()))
    ///     .with_imported_parentless(Some((set, Default::default())))
    ///     .with_imported_kinds(Some(
    ///         [(Name::dotted("L"), DeclKind::Structure)].into_iter().collect(),
    ///     ));
    /// assert!(doubt.possibly_generated(&Name::dotted("L.env_linter"), &module).is_none());
    /// assert!(doubt.possibly_generated(&Name::dotted("L.casesOn"), &module).is_some());
    /// let wide = doubt.with_imported_parentless(None);
    /// assert!(wide.possibly_generated(&Name::dotted("L.env_linter"), &module).is_some());
    /// ```
    pub fn with_imported_parentless(
        &self,
        imported: Option<(
            std::collections::BTreeSet<Name>,
            std::collections::BTreeSet<Name>,
        )>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_parentless: imported.map(|(a, b)| (Arc::new(a), Arc::new(b))),
            ..self.clone()
        }
    }

    /// The predicate with the kinds of the constants the lower-bound modules of the closure
    /// declared (`None`: one of them does not record them, so that no imported constant has a
    /// known kind).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DeclKind, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "f").then(|| "the module `M`".to_string());
    /// let kinds = [(Name::dotted("f"), DeclKind::Definition)].into_iter().collect();
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()))
    ///     .with_imported_touched(Some(Default::default()))
    ///     .with_imported_kinds(Some(kinds));
    /// // Below a definition Lean generates `match_<n>`, never `ident`.
    /// assert!(doubt.possibly_generated(&Name::dotted("f.ident"), &module).is_none());
    /// assert!(doubt.possibly_generated(&Name::dotted("f.match_1"), &module).is_some());
    /// let wide = doubt.with_imported_kinds(None);
    /// assert!(wide.possibly_generated(&Name::dotted("f.ident"), &module).is_some());
    /// ```
    pub fn with_imported_kinds(
        &self,
        imported: Option<BTreeMap<Name, DeclKind>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_kinds: imported.map(Arc::new),
            ..self.clone()
        }
    }

    /// Records the kind of a constant a declaration command of the file made (third run of
    /// step S4v, item 1). A second record of another kind for the same name removes the
    /// knowledge (cannot happen for a declaration Lean accepts).
    pub fn note_kind(&mut self, name: &Name, kind: DeclKind) {
        match self.kinds.get(name) {
            Some(k) if *k == kind => {}
            Some(_) => {
                self.kinds.remove(name);
            }
            None => {
                self.note_scoped_key(name);
                self.kinds.insert(name.clone(), kind);
            }
        }
    }

    /// Records that a constant `name` entered although the port held one of that name (step S4v,
    /// eighth run, finding B-F1): the kind and the structure record of the name are not known
    /// from here on, for the file and for its importers. Called at the one place a constant of
    /// the file enters (`ContextTracker::enter_const`).
    pub fn note_entered_again(&mut self, name: &Name) {
        #[cfg(feature = "instrument-faults")]
        if self.fault_derived_state_kept {
            return;
        }
        if !self.entered_again.contains(name) {
            self.note_scoped_key(name);
            self.entered_again.insert(name.clone());
        }
    }

    /// The kinds of the file's declared constants (what a module summary records), sorted by
    /// name.
    pub fn kind_entries(&self) -> Vec<(Name, DeclKind)> {
        self.kinds
            .iter()
            .filter(|(n, _)| !self.entered_again.contains(n))
            .map(|(n, k)| (n.clone(), *k))
            .collect()
    }

    /// The same predicate with the structure records of the lower-bound imports (third run of
    /// step S4v, item 2; `None`: not recorded by one of them, then no imported structure has
    /// a record).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DeclKind, GeneratedDoubt};
    /// use oxilean_syntax::env::structures::{StructureParent, StructureRecord};
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "S").then(|| "the module `M`".to_string());
    /// let s = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    /// // structure S extends P where x : Nat, with P's field `p`.
    /// let record = StructureRecord {
    ///     fields: s(&["toP", "x"]),
    ///     subobjects: [("toP".to_string(), Name::dotted("P"))].into_iter().collect(),
    ///     parents: vec![StructureParent {
    ///         structure: Name::dotted("P"),
    ///         subobject: true,
    ///         proj: "toP".into(),
    ///     }],
    ///     flattened: s(&["toP", "p", "x"]),
    /// };
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some([Name::dotted("S")].into_iter().collect()))
    ///     .with_imported_touched(Some(Default::default()))
    ///     .with_imported_parentless(Some(Default::default()))
    ///     .with_imported_kinds(Some(
    ///         [(Name::dotted("S"), DeclKind::Structure)].into_iter().collect(),
    ///     ))
    ///     .with_imported_structs(Some([(Name::dotted("S"), record)].into_iter().collect()));
    /// // An inherited field and a generated name are in doubt, a free name is not.
    /// assert!(doubt.possibly_generated(&Name::dotted("S.p"), &module).is_some());
    /// assert!(doubt.possibly_generated(&Name::dotted("S.casesOn"), &module).is_some());
    /// assert!(doubt.possibly_generated(&Name::dotted("S.free_name"), &module).is_none());
    /// assert!(doubt.possibly_generated(&Name::dotted("S.Free"), &module).is_none());
    /// // Without the record every name below the structure with parents is in doubt.
    /// let wide = doubt.with_imported_structs(None);
    /// assert!(wide.possibly_generated(&Name::dotted("S.free_name"), &module).is_some());
    /// assert!(wide.possibly_generated(&Name::dotted("S.Free"), &module).is_some());
    /// ```
    pub fn with_imported_structs(
        &self,
        imported: Option<BTreeMap<Name, StructureRecord>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_structs: imported.map(Arc::new),
            ..self.clone()
        }
    }

    /// Records what Lean's structure extension holds for a structure of the file (third run
    /// of step S4v, item 2). A second record for the same name removes the knowledge (cannot
    /// happen for a declaration Lean accepts).
    pub fn note_structure(&mut self, name: &Name, record: StructureRecord) {
        if self.structs.contains_key(name) {
            self.structs.remove(name);
        } else {
            self.note_scoped_key(name);
            self.structs.insert(name.clone(), Arc::new(record));
        }
    }

    /// The structure records of the file (what a module summary records), sorted by name.
    pub fn struct_entries(&self) -> Vec<(Name, StructureRecord)> {
        self.structs
            .iter()
            .filter(|(n, _)| !self.entered_again.contains(n))
            .map(|(n, r)| (n.clone(), StructureRecord::clone(r)))
            .collect()
    }

    /// The same predicate with the rewritten definitions of the lower-bound imports (eighth run
    /// of step S4v, finding A-M2 of its check; `None`: not recorded by one of them, then every
    /// component below one of their constants is in doubt).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DeclKind, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "f").then(|| "the module `M`".to_string());
    /// let kinds = [(Name::dotted("f"), DeclKind::Definition)].into_iter().collect();
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()))
    ///     .with_imported_touched(Some(Default::default()))
    ///     .with_imported_kinds(Some(kinds))
    ///     .with_imported_variable_let_recs(Some([Name::dotted("goX")].into_iter().collect()));
    /// let read = doubt.with_imported_rewritten(Some(Default::default()));
    /// assert!(read.possibly_generated(&Name::dotted("f.go"), &module).is_none());
    /// // A term macro of `M` made a part of `f`: any name can be a `let rec` of it.
    /// let made = doubt.with_imported_rewritten(Some([Name::dotted("f")].into_iter().collect()));
    /// assert!(made.possibly_generated(&Name::dotted("f.go"), &module).is_some());
    /// assert!(made.possibly_generated(&Name::dotted("f.Go"), &module).is_some());
    /// // The `let rec` of a `variable` command is a constant of the root namespace.
    /// assert!(read.possibly_generated(&Name::dotted("goX"), &module).is_some());
    /// assert!(read.possibly_generated(&Name::dotted("goY"), &module).is_none());
    /// ```
    pub fn with_imported_rewritten(
        &self,
        imported: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_rewritten: imported.map(Arc::new),
            ..self.clone()
        }
    }

    /// The same predicate with the `let rec` names of the `variable` commands of the lower-bound
    /// imports (`None`: not recorded by one of them, then every name is in doubt). Example:
    /// [`Self::with_imported_rewritten`].
    pub fn with_imported_variable_let_recs(
        &self,
        imported: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_variable_let_recs: imported.map(Arc::new),
            ..self.clone()
        }
    }

    /// Records a definition of the file that a macro or elaborator from outside the toolchain can
    /// have rewritten (`why`: what does), or a name a `with_decl_name%` term sets (the anonymous
    /// name: a macro may set any).
    pub fn note_rewritten(&mut self, name: &Name, why: &str) {
        let user = crate::command::names::private_to_user_name(name);
        if !self.rewritten.contains_key(&user) {
            self.note_scoped_key(&user);
            self.rewritten.insert(user, why.to_string());
        }
    }

    /// Records the name of a `let rec` in a binder of a `variable` command, or one a template
    /// writes; the anonymous name: a macro names one by an antiquotation
    /// ([`Self::let_rec_of_any_name`]).
    pub fn note_variable_let_rec(&mut self, name: &Name) {
        if !self.variable_let_recs.contains(name) {
            self.note_scoped_key(name);
            self.variable_let_recs.insert(name.clone());
        }
    }

    /// The rewritten definitions of the file (what a module summary records), sorted. The
    /// anonymous name (a macro may set any declaration name) is passed on from the imports: an
    /// importer of the file need not load the module of the macro, and the file may have used it
    /// (real Lean: `pl_gen_declnamepriv`).
    pub fn rewritten_names(&self) -> Vec<Name> {
        let mut names: std::collections::BTreeSet<Name> = self.rewritten.keys().cloned().collect();
        let any = match &self.imported_rewritten {
            None => self.any_lower_bound_import(),
            Some(set) => set.contains(&Name::anonymous()),
        };
        if any {
            names.insert(Name::anonymous());
        }
        names.into_iter().collect()
    }

    /// Whether a macro of the file or of an import outside the toolchain can give a `let rec` a
    /// name its template does not write (the anonymous name among the recorded ones; an import
    /// that records none: yes).
    pub fn let_rec_of_any_name(&self) -> bool {
        let any = Name::anonymous();
        self.variable_let_recs.contains(&any)
            || match &self.imported_variable_let_recs {
                None => self.any_lower_bound_import(),
                Some(set) => set.contains(&any),
            }
    }

    /// Whether a template, a stored tactic or a `variable` command of the file or of an import
    /// outside the toolchain has a `let rec` (an import that records none: yes). Clause W6 of
    /// rule R-10 asks it: the recorded names have lost their scopes.
    pub fn let_rec_of_a_template(&self) -> bool {
        self.variable_let_recs.iter().next().is_some()
            || match &self.imported_variable_let_recs {
                None => self.any_lower_bound_import(),
                Some(set) => !set.is_empty(),
            }
    }

    /// The `let rec` names of the file's `variable` commands and templates (for the module
    /// summary), sorted, with those of the imports: the file may have used a template of a module
    /// its importers do not load. `None` when an import does not record them.
    pub fn variable_let_rec_names(&self) -> Option<Vec<Name>> {
        let mut names: std::collections::BTreeSet<Name> =
            self.variable_let_recs.iter().cloned().collect();
        match &self.imported_variable_let_recs {
            None if self.any_lower_bound_import() => return None,
            None => {}
            Some(set) => names.extend(set.iter().cloned()),
        }
        Some(names.into_iter().collect())
    }

    /// Records a structure of the file without parents (step S4v, entry 4) and the conditional
    /// members of its closed list.
    pub fn note_parentless(&mut self, name: &Name, info: crate::env::context::ParentlessStructure) {
        let user = crate::command::names::private_to_user_name(name);
        if !self.parentless.contains(&user) {
            self.note_scoped_key(&user);
            self.parentless.insert(user);
        }
        self.note_conditional_members(name, info);
    }

    /// Records the conditional members of a structure's closed list (`S.ext`, `S.ext_iff`
    /// under `@[ext]`; `S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause): of a structure
    /// without parents ([`Self::note_parentless`]) and, since the third run, of a structure
    /// with parents that has a record ([`Self::note_structure`]).
    pub fn note_conditional_members(
        &mut self,
        name: &Name,
        info: crate::env::context::ParentlessStructure,
    ) {
        let user = crate::command::names::private_to_user_name(name);
        let mut extra = Vec::new();
        if info.ext {
            extra.push(Name::mk_str(&user, "ext"));
            extra.push(Name::mk_str(&user, "ext_iff"));
        }
        if info.deriving {
            extra.push(Name::mk_str(&user, "ofNat"));
            extra.push(Name::mk_str(&user, "ofNat_ctorIdx"));
        }
        for e in extra {
            if !self.parentless_extra.contains(&e) {
                self.note_scoped_key(&e);
                self.parentless_extra.insert(e);
            }
        }
    }

    /// The structures of the file without parents (what a module summary records), sorted.
    pub fn parentless_names(&self) -> Vec<Name> {
        self.parentless.iter().cloned().collect()
    }

    /// The conditional members of their closed lists (what a module summary records), sorted.
    pub fn parentless_extra_names(&self) -> Vec<Name> {
        self.parentless_extra.iter().cloned().collect()
    }

    /// Records a structure of the file whose fields Lean flattens from parents.
    pub fn note_extending(&mut self, name: &Name) {
        let user = crate::command::names::private_to_user_name(name);
        if !self.extending.contains(&user) {
            self.note_scoped_key(&user);
            self.extending.insert(user);
        }
    }

    /// The extending structures of the file (what a module summary records), sorted.
    pub fn extending_names(&self) -> Vec<Name> {
        self.extending.iter().cloned().collect()
    }

    /// Records a written auxiliary name of the file (a `where` / `let rec` declaration, a named
    /// parent): each of its string components.
    pub fn note_written_aux(&mut self, name: &Name) {
        let mut n = name.clone();
        while !n.is_anonymous() {
            if let NameView::Str(_, s) = n.view() {
                if !self.written_aux.contains(s) {
                    self.written_aux.insert(s.to_string());
                }
            }
            n = n.get_prefix();
        }
    }

    /// The written auxiliary names of the file (what a module summary records for its
    /// importers), sorted.
    pub fn written_aux_names(&self) -> Vec<String> {
        self.written_aux.iter().cloned().collect()
    }

    /// The namespaces in which the file ran an instance-name generator (what a module summary
    /// records for its importers), sorted.
    pub fn instance_namespaces(&self) -> Vec<Name> {
        self.inst_namespaces.keys().cloned().collect()
    }

    /// Records that the file ran an instance-name generator in `ns` (`what`: the command).
    pub fn note_instance_generator(&mut self, ns: &Name, what: &str) {
        if !self.inst_namespaces.contains_key(ns) {
            self.note_scoped_key(ns);
            self.inst_namespaces.insert(ns.clone(), what.to_string());
        }
    }

    /// Finding B-F9 (step S4v): records the command (`what`, its syntax kind) that declared the
    /// constant `c` of the file; the first command wins.
    pub(crate) fn note_declarer(&mut self, c: &Name, what: &str) {
        if !self.declarers.contains_key(c) {
            self.note_scoped_key(c);
            self.declarers.insert(c.clone(), what.to_string());
        }
    }

    /// The command that declared the constant `c` of the file, when recorded.
    pub(crate) fn declarer_of(&self, c: &Name) -> Option<&str> {
        self.declarers.get(c).map(String::as_str)
    }

    /// Rule (f) (step S4v): records that a declaring attribute or command of the file (`what`)
    /// was applied to the constant `c`.
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DoubtRule, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let none = |_: &Name| None;
    /// let mut doubt = GeneratedDoubt::new(vec![], Some(Default::default()));
    /// doubt.note_touched(&Name::dotted("Add"), "`attribute [ext]`");
    /// let hit = doubt.possibly_generated_rule(&Name::dotted("Add.ext"), &none);
    /// assert_eq!(hit.map(|(_, rule)| rule), Some(DoubtRule::Touched));
    /// assert_eq!(doubt.touched_names(), vec![Name::dotted("Add")]);
    /// ```
    pub fn note_touched(&mut self, c: &Name, what: &str) {
        if self.touched_here(c).is_none() {
            self.note_scoped_key(c);
            self.touched.insert(c.clone(), what.to_string());
        }
    }

    /// The constants of rule (f) of the file (what a module summary records), sorted. A touched
    /// pattern that stands for more names than a summary writes out is not among them
    /// (`ModuleSummary::touched_patterns`).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let mut doubt = GeneratedDoubt::default();
    /// doubt.note_touched(&Name::dotted("T"), "`deriving instance`");
    /// doubt.note_touched(&Name::dotted("Add"), "`attribute [ext]`");
    /// assert_eq!(doubt.touched_names(), vec![Name::dotted("Add"), Name::dotted("T")]);
    /// ```
    pub fn touched_names(&self) -> Vec<Name> {
        self.touched_for_summary(super::EXPANDED_TOUCHED_NAMES).0
    }

    /// The same predicate with the touched constants of the lower-bound imports (`None`: not
    /// recorded by one of them, then every constant is in doubt as touched when such a module
    /// is imported).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let none = |_: &Name| None;
    /// let set = std::collections::BTreeSet::from([Name::dotted("Add")]);
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_touched(Some(set));
    /// assert!(doubt.possibly_generated(&Name::dotted("Add.ext"), &none).is_some());
    /// assert!(doubt.possibly_generated(&Name::dotted("Mul.ext"), &none).is_none());
    /// ```
    pub fn with_imported_touched(
        &self,
        imported_touched: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_touched: imported_touched.map(Arc::new),
            ..self.clone()
        }
    }

    /// Records why the structure `name` of the file got no record
    /// (`ContextTracker::structure_record`); message text only.
    pub(crate) fn note_no_record(&mut self, name: &Name, why: String) {
        self.note_scoped_key(name);
        self.no_record.insert(name.clone(), why);
    }

    /// The clause of a gap's message below the structure `p` of the file that got no record;
    /// empty for every other constant.
    pub(super) fn no_record_text(&self, p: &Name) -> String {
        self.no_record
            .get(p)
            .filter(|_| self.struct_record(p).is_none())
            .map(|why| format!(" (its inherited fields are not known: {why})"))
            .unwrap_or_default()
    }
}
