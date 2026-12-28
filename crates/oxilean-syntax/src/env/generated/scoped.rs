//! **Rule R-10: the question about a name with macro scopes** (step S4w, package 10, entry
//! S4w-48).
//!
//! A macro of the file writes the names of its template with macro scopes: `def zzf` in a
//! template declares `zzf._@.….3`, written `zzf✝` here. Lean's generators make names below such
//! a constant, and those the template can write: `mkAuxDeclName` and its like build
//! `declName ++ suffix`, and `Name.append` (`Init/Prelude.lean:5919-5934`) moves the scopes of
//! `declName` to the END of the result, so the matcher of `zzf✝` is `zzf.match_1✝`, the name
//! that `zzf.match_1` in the same template is. Before this package a name with macro scopes was
//! never in doubt.
//!
//! **The rule.** For a name `n` with macro scopes let `e` be the name without them and `w` the
//! rest of its view (`imported`, `ctx`, `scopes`: `extractMacroScopes`); `c✝w` is the name `c`
//! with the scopes `w`. The question about `n = e✝w` is the landed question about `e` in the
//! WORLD OF `w`:
//!
//! - W1: "is `c` declared", "is `c` a constant" are asked for `c✝w`;
//! - W2: "is `c` declared" is ALSO asked for `c` itself when `c` stands above `e` and the
//!   component of `e` right below `c` is a written auxiliary name: `def f … where go✝` declares
//!   `f ++ go✝ = f.go✝` below a constant WITHOUT scopes (`Lean/Elab/LetRec.lean:50`; real Lean
//!   refuses the written one: `p10_where_anti`). And when a parent WITHOUT scopes is itself
//!   possibly generated (the landed question about the parent), the name is in doubt whatever
//!   stands below that parent: the port does not know the body of such a constant. An `instance`
//!   without a name is one: its `where go✝` is `instCNat.go✝`, and no text declares `instCNat`
//!   (real Lean: `p10_inst_where`, `p10_inst_where_ns`). The generator can do the same: the
//!   constructors of the `below` of an inductive predicate are `T.below ++ ctor`
//!   (`Lean/Meta/IndPredBelow.lean:155`), so a constructor `c✝` of a predicate `T` without scopes
//!   makes `T.below.c✝`, a name below a parent without scopes that no text declares;
//! - W3: a record keyed by the name of a declaration (its kind, its structure record, its
//!   parents, its declarer, the namespaces of the instance names) keeps only the entries of the
//!   view `w`, without their scopes. The conditional members of a structure (`ext`, `ext_iff`,
//!   `ofNat`, `ofNat_ctorIdx`) are keyed `S✝.ext`, a name that ends in a string and has no scopes,
//!   as Lean's constant is: no entry of a view, and `S.ext✝` is free (real Lean: `p10_ext`,
//!   `p10_ext_iff`);
//! - W4: a record whose recorder takes the scopes off (`note_rewritten` for `with_decl_name%`,
//!   `note_variable_let_rec`, `note_touched` and the touched patterns: `idents_below` of
//!   `env::context::record` erases them) keeps the entries of the view `w`, without their
//!   scopes, AND every entry without scopes: such an entry may stand for a name of any view
//!   (real Lean: `p10_abs_open`, a macro that rewrites the body of the definition above). For
//!   the touched names this is WIDE BY READING, no run of Lean shows that it is needed: a constant
//!   with scopes is always one a text declares, so rule (a) asks its closed list already;
//! - W5: a record that is no table of names (the written auxiliary components, the flags) is
//!   read as it is, and what an import did not record stays not recorded (the wide side);
//! - rule R1 (an auxiliary at the ROOT) is not asked: a command that names no declaration
//!   makes it below the private form of the anonymous name, which has no scopes, with a literal
//!   kind ([`super::lists::ROOT_AUX_KINDS`]), so no auxiliary of those kinds has scopes (real
//!   Lean: `p10_ctl_rootaux`). One auxiliary has a kind that is no literal, `_regBuiltin ++ decl`
//!   (`Lean/Compiler/InitAttr.lean:167`), and has the scopes of `decl`: rule (c) names it, for it
//!   comes from an attribute of the builtin tables (`@[builtin_term_parser]`);
//! - W6: a name joined from two names that BOTH have macro scopes is no name of a view: Lean's
//!   `Name.append` gives the anonymous name, and what stands below it lands at the root. The
//!   COMMAND that declares under such a name is a named gap; module `joined` of
//!   [`crate::env::context`] has the places and Lean's answers (`c10_anon_*`, `p10_w6_*`).
//!
//! The world is a [`GeneratedDoubt`] of its own, and [`GeneratedDoubt::in_view`] writes EVERY
//! field of it down: a record added later does not compile until it has its clause here.
//!
//! **The cost.** The world of a view is as large as the view, not as the file: every recorder
//! notes its key by its scopes (`note_scoped_key`), a table that W4 keeps whole is a clone (one
//! reference count), and the imports' names with scopes are searched once. `n` uses of a template
//! cost what they cost without the rule and a small part per use; a walk over the records at every
//! question, the first form of this module, cost the square of `n`.
//!
//! **Why nothing is missed.** A name with scopes that a generator makes is (1) `p✝w ++ s` for a
//! declared `p✝w`: `(p ++ s)✝w`, W1 and W3; (2) `p ++ s✝w` for a written `s✝w`: W2, by its first
//! half when the port holds `p`, by its second when a generator made `p`; (3) made in
//! a place whose name the port does not know: W4; (4) `p✝w ++ s✝v` for a declared or generated
//! `p✝w` and a written `s✝v`, whatever the two views are: the anonymous name, and below it names
//! at the root without any scopes: W6 stops at the command, except where the text shows neither
//! name (entry S4w-68). A generator that builds with `Name.mkStr`
//! (`rec`, `casesOn`, `eq_<n>`, `ext_iff`, …) puts its component BEHIND the scopes: the result
//! ends in a string, has no macro scopes by `Name.hasMacroScopes`, and equals no written name
//! (real Lean accepts the written ones: `p10_struct_iii`, `p10_eq_def`). The lists
//! of rule (a) do not tell the two ways apart, so `zzS.rec✝` is a gap though Lean's `rec` is not
//! that name: wider than Lean, never narrower. The components of the lists KNOWN to be built that
//! way, for a later narrowing (each read in the pinned source):
//! - below a definition: `eq_<n>`, `eq_def`, `eq_unfold` (`Lean/Meta/Eqns.lean:80-83`; real Lean:
//!   `p10_eq_def`);
//! - below an inductive type or a structure: `rec`, `casesOn`, `recOn`, `brecOn`, `below`,
//!   `noConfusionType`, `noConfusion`, `ctorIdx`, `ctorElim`, `ctorElimType`, `ofNat`,
//!   `ofNat_ctorIdx` (`Lean/Elab/Deriving/DecEq.lean:232,259`; real Lean for `rec`:
//!   `p10_struct_iii`).
//!
//! **Not asked for a name with scopes, because the answer is exactly no:**
//! - a NAMESPACE: `registerNamePrefixes` (`Lean/AddDecl.lean:59-72`) registers nothing for a
//!   constant that ends in a number (real Lean: `p10_open_scoped`, `p10_open_plain`). For the same
//!   reason the answers of module `cones` stay "none": what lasts below a name is asked for
//!   namespaces and for names put together without `Name.append`, and no root of an absorbed set
//!   has scopes (`a_cone_below_a_scoped_name_is_no_namespace` below);
//! - a RESERVED name (rule (e)): every reserved predicate takes the name apart as `.str p s`;
//! - an INHERITED field (rule (g)): `checkIfShadowingStructureField` takes it apart as `.str`
//!   too (`Lean/Elab/DeclModifiers.lean:256-264`; real Lean: `p10_inh_field`).
//!
//! **Not asked although Lean may hold the name (entry S4w-60):** the readers of the POSSIBLE open
//! declarations and aliases (`env::context::{possible, targets, structs}`) take a name with scopes
//! only where a table holds it. The sets and the narrowed walks leave the others out before any
//! question, and `FileDecls::resolution_in_doubt`, which the lists ask, says no for them, so that
//! every description of the possible targets stays the same. Those tables answer two readers, by
//! reading: the touched constants (their identifiers have lost their scopes) and the other
//! candidates for a structure's parent. A generated constant that is a structure exists: the
//! handler of `deriving RpcEncodable` declares `RpcEncodablePacket`
//! (`Lean/Server/Rpc/Deriving.lean:48,101`), a structure or an inductive type; its scopes are
//! those of the handler's own quotation, fresh for every use, so no text writes that name, and an
//! identifier cannot mean it as a parent. Whatever makes a
//! gap goes through `FileDecls::record_absent`, which has R-10.

use super::absorbed::PatternIndex;
use super::{DeclKind, DoubtRule, GeneratedDoubt, StructureRecord};
use crate::env::shared::{SharedMap, SharedSet};
use crate::name::{MacroScopesView, Name, NameView};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// A deliberate defect of rule R-10, for the planted-fault tests only (cargo feature
/// `instrument-faults`): each must turn a fixture of `tests/frontend_scoped_generated_lean.rs` or
/// a unit test of this module red.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScopedFault {
    /// A name with macro scopes is in no doubt (the form before the package).
    NameNotAsked,
    /// The question about `e✝w` is the question about `e` among the names without scopes.
    ErasedAcrossViews,
    /// The lookups are made in the view, the records are read as they are (no W3).
    RecordsNotTransported,
    /// The other form of a declaration name (private, public) is not asked for a name with
    /// scopes.
    TwinNotAsked,
    /// Clause W2 is off: a parent without scopes is not looked up.
    PlainParentNotAsked,
    /// Clause W2 without its condition: every parent without scopes is looked up.
    EveryPlainParentAsked,
    /// Clause W4 without the entries that have no scopes.
    PlainEntriesDropped,
    /// Clause W4 without the entries of the view.
    ViewEntriesDropped,
    /// Rule R1 is asked for a name with scopes.
    RootAuxAsked,
    /// Clause W1 for "is it declared" only: "is it a constant" is asked without the scopes.
    ConstantsNotInView,
    /// The private prefix is taken off before the view: the private form is not asked.
    PrivatePrefixFirst,
    /// The questions that make a gap answer for a name with scopes as
    /// `FileDecls::resolution_in_doubt` does: no (entry S4w-60).
    GapQuestionsAsResolution,
    /// Clause W2 without its second half: a parent without scopes that a generator may have made
    /// is not asked about.
    GeneratedParentNotAsked,
    /// Clause W6 (module `joined` of [`crate::env::context`]) as a whole: a name joined from two
    /// names with macro scopes makes no gap.
    JoinsNotAsked,
    /// Clause W6 without the current namespace and the declared name (or `initFn`).
    JoinWithNamespaceNotAsked,
    /// Clause W6 without the current namespace and the name of a `syntax` command.
    JoinWithSyntaxNameNotAsked,
    /// Clause W6 without the constructors.
    JoinWithConstructorNotAsked,
    /// Clause W6 without the computed fields.
    JoinWithComputedFieldNotAsked,
    /// Clause W6 without the `let rec` and `where` declarations of a declaration.
    JoinWithLetRecNotAsked,
    /// Clause W6 without a `let rec` inside another one with scopes.
    JoinBelowLetRecNotAsked,
    /// Clause W6 without the `let rec` below an instance or an `initialize` that has no name.
    JoinBelowUnnamedNotAsked,
    /// Clause W6 without the `let rec` another text gives.
    JoinWithHiddenLetRecNotAsked,
}

/// `c` with the macro scopes of `view` (`MacroScopesView.review`); the anonymous name stays.
fn put(view: &MacroScopesView, c: &Name) -> Name {
    if c.is_anonymous() {
        return Name::anonymous();
    }
    MacroScopesView {
        name: c.clone(),
        imported: view.imported.clone(),
        ctx: view.ctx.clone(),
        scopes: view.scopes.clone(),
    }
    .review()
}

/// `key` without its scopes when they are those of `view`.
fn erased_in(view: &MacroScopesView, key: &Name) -> Option<Name> {
    if !key.has_macro_scopes() {
        return None;
    }
    let of = key.extract_macro_scopes();
    (of.scopes == view.scopes && of.ctx == view.ctx && of.imported == view.imported)
        .then_some(of.name)
        .filter(|e| !e.is_anonymous())
}

/// The names of a view as the keys of the file's records have them: each without its scopes, with
/// the key.
struct Keys(Vec<(Name, Name)>);

/// W3 for a table: the entries of the view, under the names without scopes.
fn map_in<V: Clone>(keys: &Keys, map: &SharedMap<Name, V>) -> SharedMap<Name, V> {
    let held = |(e, k): &(Name, Name)| map.get(k).map(|v| (e.clone(), v.clone()));
    keys.0.iter().filter_map(held).collect()
}

/// W3 for a set.
fn set_in(keys: &Keys, set: &SharedSet<Name>) -> SharedSet<Name> {
    let mut out = SharedSet::default();
    for (e, _) in keys.0.iter().filter(|(_, k)| set.contains(k)) {
        out.insert(e.clone());
    }
    out
}

/// The entries without scopes that W4 keeps beside those of the view. Entries of other views
/// stay as well: no name of the world, which has no scopes, equals them.
#[derive(Clone, Copy)]
struct Kept {
    plain: bool,
    of_view: bool,
}

/// W4 for a table.
fn map_with<V: Clone>(keys: &Keys, map: &SharedMap<Name, V>, kept: Kept) -> SharedMap<Name, V> {
    let mut out = if kept.plain {
        map.clone()
    } else {
        SharedMap::default()
    };
    for (e, k) in keys.0.iter().filter(|_| kept.of_view) {
        if let Some(v) = map.get(k).filter(|_| !out.contains_key(e)) {
            out.insert(e.clone(), v.clone());
        }
    }
    out
}

/// W4 for a set.
fn set_with(keys: &Keys, set: &SharedSet<Name>, kept: Kept) -> SharedSet<Name> {
    let mut out = if kept.plain {
        set.clone()
    } else {
        SharedSet::default()
    };
    for (e, _) in keys
        .0
        .iter()
        .filter(|(_, k)| kept.of_view && set.contains(k))
    {
        out.insert(e.clone());
    }
    out
}

/// W4 for a set of the imports: `of_view`, its entries of the view without their scopes.
fn imported_with(
    set: &Arc<BTreeSet<Name>>,
    of_view: &BTreeSet<Name>,
    kept: Kept,
) -> Arc<BTreeSet<Name>> {
    if kept.plain && (of_view.is_empty() || !kept.of_view) {
        return Arc::clone(set);
    }
    let mut out = if kept.plain {
        BTreeSet::clone(set)
    } else {
        BTreeSet::new()
    };
    if kept.of_view {
        out.extend(of_view.iter().cloned());
    }
    Arc::new(out)
}

/// What the imports' records say about the names of one view, without their scopes.
#[derive(Clone, Debug, Default)]
struct ImportedView {
    inst: Arc<BTreeSet<Name>>,
    extending: Arc<BTreeSet<Name>>,
    touched: Arc<BTreeSet<Name>>,
    parentless: Arc<BTreeSet<Name>>,
    parentless_extra: Arc<BTreeSet<Name>>,
    kinds: Arc<BTreeMap<Name, DeclKind>>,
    structs: Arc<BTreeMap<Name, StructureRecord>>,
    rewritten: Arc<BTreeSet<Name>>,
    variable_let_recs: Arc<BTreeSet<Name>>,
}

/// The imports' records by the view of their names. The names WITH scopes among them are few and
/// the records are long, so they are searched once.
#[derive(Debug)]
struct ImportedViews {
    /// The records this was made from: it answers for a predicate that holds the very same.
    of: Sources,
    /// By the scopes alone ([`view_key`]).
    views: BTreeMap<Name, ImportedView>,
}

/// The imports' records whose names can have scopes.
#[derive(Clone, Debug)]
struct Sources {
    inst: Option<Arc<BTreeSet<Name>>>,
    extending: Option<Arc<BTreeSet<Name>>>,
    touched: Option<Arc<BTreeSet<Name>>>,
    parentless: Option<super::ImportedParentless>,
    kinds: Option<Arc<BTreeMap<Name, DeclKind>>>,
    structs: Option<Arc<BTreeMap<Name, StructureRecord>>>,
    rewritten: Option<Arc<BTreeSet<Name>>>,
    variable_let_recs: Option<Arc<BTreeSet<Name>>>,
}

/// Both are the same record, or both say that an import records none.
fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl Sources {
    fn of(doubt: &GeneratedDoubt) -> Sources {
        Sources {
            inst: doubt.imported_inst.clone(),
            extending: doubt.imported_extending.clone(),
            touched: doubt.imported_touched.clone(),
            parentless: doubt.imported_parentless.clone(),
            kinds: doubt.imported_kinds.clone(),
            structs: doubt.imported_structs.clone(),
            rewritten: doubt.imported_rewritten.clone(),
            variable_let_recs: doubt.imported_variable_let_recs.clone(),
        }
    }

    fn are_of(&self, doubt: &GeneratedDoubt) -> bool {
        let parentless = match (&self.parentless, &doubt.imported_parentless) {
            (Some((a, b)), Some((c, d))) => Arc::ptr_eq(a, c) && Arc::ptr_eq(b, d),
            (None, None) => true,
            _ => false,
        };
        parentless
            && same(&self.inst, &doubt.imported_inst)
            && same(&self.extending, &doubt.imported_extending)
            && same(&self.touched, &doubt.imported_touched)
            && same(&self.kinds, &doubt.imported_kinds)
            && same(&self.structs, &doubt.imported_structs)
            && same(&self.rewritten, &doubt.imported_rewritten)
            && same(&self.variable_let_recs, &doubt.imported_variable_let_recs)
    }
}

/// The scopes of a view as a name (`_@.<imported>.<ctx>._hyg.<scopes>`): the key of its entries.
fn view_key(view: &MacroScopesView) -> Name {
    MacroScopesView {
        name: Name::anonymous(),
        imported: view.imported.clone(),
        ctx: view.ctx.clone(),
        scopes: view.scopes.clone(),
    }
    .review()
}

impl ImportedViews {
    fn new(of: Sources) -> ImportedViews {
        let mut views: BTreeMap<Name, ImportedView> = BTreeMap::new();
        {
            let mut enter = |key: &Name, to: &dyn Fn(&mut ImportedView, Name)| {
                if key.has_macro_scopes() {
                    let view = key.extract_macro_scopes();
                    if !view.name.is_anonymous() {
                        let entry = views.entry(view_key(&view)).or_default();
                        to(entry, view.name);
                    }
                }
            };
            for k in of.inst.iter().flat_map(|s| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.inst).insert(e);
                });
            }
            for k in of.extending.iter().flat_map(|s| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.extending).insert(e);
                });
            }
            for k in of.touched.iter().flat_map(|s| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.touched).insert(e);
                });
            }
            for k in of.parentless.iter().flat_map(|(s, _)| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.parentless).insert(e);
                });
            }
            for k in of.parentless.iter().flat_map(|(_, extra)| extra.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.parentless_extra).insert(e);
                });
            }
            for (k, kind) in of.kinds.iter().flat_map(|m| m.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.kinds).insert(e, *kind);
                });
            }
            for (k, record) in of.structs.iter().flat_map(|m| m.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.structs).insert(e, record.clone());
                });
            }
            for k in of.rewritten.iter().flat_map(|s| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.rewritten).insert(e);
                });
            }
            for k in of.variable_let_recs.iter().flat_map(|s| s.iter()) {
                enter(k, &|v, e| {
                    Arc::make_mut(&mut v.variable_let_recs).insert(e);
                });
            }
        }
        ImportedViews { of, views }
    }
}

/// The imports' names with scopes, found at the first question about one and shared by the
/// clones of the predicate.
#[derive(Clone, Debug, Default)]
pub(super) struct ScopedImports(Arc<Mutex<Option<Arc<ImportedViews>>>>);

impl ScopedImports {
    /// What the imports of `doubt` record about the names of `view`.
    fn of_view(&self, doubt: &GeneratedDoubt, view: &MacroScopesView) -> ImportedView {
        let made = match self.0.lock() {
            Ok(mut held) => match held.as_ref().filter(|v| v.of.are_of(doubt)) {
                Some(views) => Arc::clone(views),
                None => {
                    let views = Arc::new(ImportedViews::new(Sources::of(doubt)));
                    *held = Some(Arc::clone(&views));
                    views
                }
            },
            // Only a shortcut: without it the search is made again.
            Err(_) => Arc::new(ImportedViews::new(Sources::of(doubt))),
        };
        made.views.get(&view_key(view)).cloned().unwrap_or_default()
    }
}

/// The component of `name` right below `above`, when `above` stands above `name`.
fn component_below(name: &Name, above: &Name) -> Option<String> {
    let mut n = name.clone();
    while !n.is_anonymous() {
        let p = n.get_prefix();
        if p == *above {
            return match n.view() {
                NameView::Str(_, s) => Some(s.to_string()),
                _ => None,
            };
        }
        n = p;
    }
    None
}

impl GeneratedDoubt {
    /// Notes `key`, a new key of one of the file's records, by its scopes. Every recorder calls it.
    pub(super) fn note_scoped_key(&mut self, key: &Name) {
        if !key.has_macro_scopes() {
            return;
        }
        let scopes = view_key(&key.extract_macro_scopes());
        let held = self.scoped_keys.get(&scopes);
        if !held.is_some_and(|keys| keys.contains(key)) {
            self.scoped_keys.update(scopes, |keys| {
                keys.insert(key.clone());
            });
        }
    }

    /// The keys of the file's records that have the scopes of `view`.
    fn keys_of(&self, view: &MacroScopesView) -> Keys {
        let held = self.scoped_keys.get(&view_key(view)).into_iter().flatten();
        let keys = held.filter_map(|k| erased_in(view, k).map(|e| (e, k.clone())));
        let keys = Keys(keys.collect());
        #[cfg(test)]
        self.no_key_is_missing(view, &keys);
        keys
    }

    /// In the unit tests every question compares [`Self::keys_of`] with a walk over the records: a
    /// recorder that does not note its key fails there.
    #[cfg(test)]
    fn no_key_is_missing(&self, view: &MacroScopesView, keys: &Keys) {
        let sets = [
            &self.extending,
            &self.parentless,
            &self.parentless_extra,
            &self.entered_again,
            &self.variable_let_recs,
        ];
        let texts = [
            &self.inst_namespaces,
            &self.declarers,
            &self.no_record,
            &self.touched,
            &self.rewritten,
        ];
        let all = sets.into_iter().flat_map(|s| s.iter());
        let all = all.chain(texts.into_iter().flat_map(|m| m.keys()));
        for k in all.chain(self.kinds.keys()).chain(self.structs.keys()) {
            if erased_in(view, k).is_some() {
                assert!(keys.0.iter().any(|(_, n)| n == k), "{k} is not noted");
            }
        }
    }

    /// The question of [`GeneratedDoubt::possibly_generated_rule_at`] about `name`, which has
    /// macro scopes (the [module documentation](self)). `declared` and `is_constant` are asked
    /// for real names, as for a name without scopes.
    pub(super) fn scoped_rule_at(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
        namespace: bool,
    ) -> Option<(String, DoubtRule)> {
        #[cfg(feature = "instrument-faults")]
        if self.fault_scoped == Some(ScopedFault::NameNotAsked) {
            return None;
        }
        let view = name.extract_macro_scopes();
        let erased = view.name.clone();
        #[cfg(feature = "instrument-faults")]
        let prefix_first = self.fault_scoped == Some(ScopedFault::PrivatePrefixFirst);
        if erased.has_macro_scopes() || view.review() != *name {
            return Some((
                format!(
                    "a generator the port does not know: the macro scopes of `{name}` have no \
                     form that Lean's `addMacroScope` gives"
                ),
                DoubtRule::Generated,
            ));
        }
        if erased.is_anonymous() {
            return None;
        }
        #[cfg(feature = "instrument-faults")]
        if self.fault_scoped == Some(ScopedFault::ErasedAcrossViews) {
            return self.possibly_generated_rule_at(&erased, declared, is_constant, namespace);
        }
        let world = self.in_view(&Arc::new(view.clone()));
        let user = crate::command::names::private_to_user_name(&erased);
        #[cfg(feature = "instrument-faults")]
        let erased = if prefix_first { user.clone() } else { erased };
        let declared_there = |c: &Name| {
            declared(&put(&view, c)).or_else(|| {
                self.plain_parent_asked(&erased, &user, c)
                    .then(|| declared(c))
                    .flatten()
            })
        };
        #[cfg(feature = "instrument-faults")]
        let in_view = self.fault_scoped != Some(ScopedFault::ConstantsNotInView);
        #[cfg(not(feature = "instrument-faults"))]
        let in_view = true;
        let constant_there = |c: &Name| {
            if in_view {
                is_constant(&put(&view, c))
            } else {
                is_constant(c)
            }
        };
        world
            .possibly_generated_rule_at(&erased, &declared_there, &constant_there, namespace)
            .or_else(|| self.below_a_generated_parent(&erased, &user, declared, is_constant))
            .map(|(why, rule)| (format!("{why}, in the macro scopes of `{name}`"), rule))
    }

    /// Clause W2, second half: a parent without scopes of `erased` (`user`, its user name) that is
    /// itself possibly generated, by the question about a name without scopes. The private prefix
    /// is no parent.
    fn below_a_generated_parent(
        &self,
        erased: &Name,
        user: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Option<(String, DoubtRule)> {
        #[cfg(feature = "instrument-faults")]
        if self.fault_scoped == Some(ScopedFault::GeneratedParentNotAsked) {
            return None;
        }
        let (mut real, mut level) = (erased.get_prefix(), user.get_prefix());
        while !level.is_anonymous() {
            let forms = [&real, &level];
            let forms = &forms[usize::from(real == level)..];
            for parent in forms {
                let hit = self.possibly_generated_rule_at(parent, declared, is_constant, false);
                if let Some((why, rule)) = hit {
                    return Some((format!("a declaration below `{parent}`: {why}"), rule));
                }
            }
            (real, level) = (real.get_prefix(), level.get_prefix());
        }
        None
    }

    /// Clause W2: whether the parent `c` without scopes is looked up for `erased` (`user`, its
    /// user name): the component right below it is a written auxiliary name.
    fn plain_parent_asked(&self, erased: &Name, user: &Name, c: &Name) -> bool {
        #[cfg(feature = "instrument-faults")]
        match self.fault_scoped {
            Some(ScopedFault::PlainParentNotAsked) => return false,
            Some(ScopedFault::EveryPlainParentAsked) => return true,
            _ => {}
        }
        [erased, user]
            .into_iter()
            .any(|n| component_below(n, c).is_some_and(|s| self.written_aux_holds(&s)))
    }

    /// `c`, a name of this world, as the name of Lean's environment it stands for: the touched
    /// patterns are compared with it (outside a world: `c` itself).
    pub(super) fn real_name<'a>(&self, c: &'a Name) -> Cow<'a, Name> {
        match &self.view {
            Some(view) => Cow::Owned(put(view, c)),
            None => Cow::Borrowed(c),
        }
    }

    /// The text of the pattern that touches `c`: under its real name, and in a world also as it
    /// is, because the identifier of a pattern has lost its scopes (W4).
    pub(super) fn pattern_holder<'a>(&self, index: &'a PatternIndex, c: &Name) -> Option<&'a str> {
        let real = self.real_name(c);
        index.holder(&real).or_else(|| match &self.view {
            Some(_) => index.holder(c),
            None => None,
        })
    }

    /// Planted fault [`ScopedFault::TwinNotAsked`] (or the whole rule off).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn scoped_twin_not_asked(&self) -> bool {
        matches!(
            self.fault_scoped,
            Some(ScopedFault::TwinNotAsked | ScopedFault::NameNotAsked)
        )
    }

    /// Planted fault [`ScopedFault::GapQuestionsAsResolution`] about `name`.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn gap_not_asked(&self, name: &Name) -> bool {
        self.fault_scoped == Some(ScopedFault::GapQuestionsAsResolution) && name.has_macro_scopes()
    }

    /// Whether the predicate is the world of a view: rule R1 asks nothing there.
    pub(super) fn is_a_world(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault_scoped == Some(ScopedFault::RootAuxAsked) {
            return false;
        }
        self.view.is_some()
    }

    /// **The world of the view `view`** (the [module documentation](self)): what the records say
    /// about its names, under the names without scopes. Every field is written down, none taken
    /// over with `..`: a new record gets its clause here.
    fn in_view(&self, view: &Arc<MacroScopesView>) -> GeneratedDoubt {
        #[cfg(feature = "instrument-faults")]
        if self.fault_scoped == Some(ScopedFault::RecordsNotTransported) {
            return GeneratedDoubt {
                view: Some(Arc::clone(view)),
                ..self.clone()
            };
        }
        #[cfg(feature = "instrument-faults")]
        let kept = Kept {
            plain: self.fault_scoped != Some(ScopedFault::PlainEntriesDropped),
            of_view: self.fault_scoped != Some(ScopedFault::ViewEntriesDropped),
        };
        #[cfg(not(feature = "instrument-faults"))]
        let kept = Kept {
            plain: true,
            of_view: true,
        };
        let keys = self.keys_of(view);
        let imported = self.scoped_imports.of_view(self, view);
        GeneratedDoubt {
            // W5: no tables of names.
            lower_bound: Arc::clone(&self.lower_bound),
            written_aux: self.written_aux.clone(),
            imported_aux: self.imported_aux.clone(),
            stored: self.stored,
            imported_stored: self.imported_stored,
            // W3: keyed by the name of a declaration or of its namespace.
            inst_namespaces: map_in(&keys, &self.inst_namespaces),
            imported_inst: self.imported_inst.as_ref().map(|_| imported.inst),
            extending: set_in(&keys, &self.extending),
            imported_extending: self.imported_extending.as_ref().map(|_| imported.extending),
            declarers: map_in(&keys, &self.declarers),
            parentless: set_in(&keys, &self.parentless),
            parentless_extra: set_in(&keys, &self.parentless_extra),
            imported_parentless: self
                .imported_parentless
                .as_ref()
                .map(|_| (imported.parentless, imported.parentless_extra)),
            kinds: map_in(&keys, &self.kinds),
            imported_kinds: self.imported_kinds.as_ref().map(|_| imported.kinds),
            structs: map_in(&keys, &self.structs),
            imported_structs: self.imported_structs.as_ref().map(|_| imported.structs),
            entered_again: set_in(&keys, &self.entered_again),
            no_record: map_in(&keys, &self.no_record),
            // W4: the recorder takes the scopes off.
            touched: map_with(&keys, &self.touched, kept),
            imported_touched: self
                .imported_touched
                .as_ref()
                .map(|set| imported_with(set, &imported.touched, kept)),
            touched_patterns: self.touched_patterns.clone(),
            imported_touched_patterns: Arc::clone(&self.imported_touched_patterns),
            rewritten: map_with(&keys, &self.rewritten, kept),
            imported_rewritten: self
                .imported_rewritten
                .as_ref()
                .map(|set| imported_with(set, &imported.rewritten, kept)),
            variable_let_recs: set_with(&keys, &self.variable_let_recs, kept),
            imported_variable_let_recs: self
                .imported_variable_let_recs
                .as_ref()
                .map(|set| imported_with(set, &imported.variable_let_recs, kept)),
            // The world itself: no name of it has scopes.
            view: Some(Arc::clone(view)),
            scoped_keys: SharedMap::default(),
            scoped_imports: ScopedImports::default(),
            hits: Arc::clone(&self.hits),
            #[cfg(feature = "instrument-faults")]
            fault_scoped: self.fault_scoped,
            #[cfg(feature = "instrument-faults")]
            fault_inherited_set_dropped: self.fault_inherited_set_dropped,
            #[cfg(feature = "instrument-faults")]
            fault_definition_list_empty: self.fault_definition_list_empty,
            #[cfg(feature = "instrument-faults")]
            fault_inductive_list_empty: self.fault_inductive_list_empty,
            #[cfg(feature = "instrument-faults")]
            fault_closed_list_on_touched: self.fault_closed_list_on_touched,
            #[cfg(feature = "instrument-faults")]
            fault_contested_names_kept: self.fault_contested_names_kept,
            #[cfg(feature = "instrument-faults")]
            fault_doubtful_level_skipped: self.fault_doubtful_level_skipped,
            #[cfg(feature = "instrument-faults")]
            fault_derived_state_kept: self.fault_derived_state_kept,
            #[cfg(feature = "instrument-faults")]
            fault_reserved_below_generated_free: self.fault_reserved_below_generated_free,
            #[cfg(feature = "instrument-faults")]
            fault_every_pair_lasts: self.fault_every_pair_lasts,
            #[cfg(feature = "instrument-faults")]
            fault_root_aux_only_match: self.fault_root_aux_only_match,
            #[cfg(feature = "instrument-faults")]
            fault_root_aux_one_index: self.fault_root_aux_one_index,
            #[cfg(feature = "instrument-faults")]
            fault_root_aux_off: self.fault_root_aux_off,
        }
    }
}

#[cfg(test)]
#[path = "scoped_tests.rs"]
mod tests;
