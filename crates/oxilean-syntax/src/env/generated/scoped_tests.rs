//! The clauses of rule R-10 one by one (the [module documentation](super)).

use super::*;
use crate::name::add_macro_scope;

fn n(text: &str) -> Name {
    Name::dotted(text)
}

/// `text` as a template of the file `M` writes it in the macro scope `scope`.
fn scoped(text: &str, scope: u64) -> Name {
    add_macro_scope(&n("M._hygCtx"), &n(text), scope)
}

/// The private form of [`scoped`] in the module `M`.
fn private(text: &str, scope: u64) -> Name {
    crate::command::names::mk_private_name(&n("M"), &scoped(text, scope))
}

/// The file declares exactly `names`.
fn file_of(names: Vec<Name>) -> impl Fn(&Name) -> Option<String> {
    move |c: &Name| names.contains(c).then(|| "the file".to_string())
}

/// The predicate of a file in which each constant is a definition.
fn definitions(names: &[&Name]) -> GeneratedDoubt {
    let mut doubt = GeneratedDoubt::default();
    for name in names {
        doubt.note_kind(name, DeclKind::Definition);
    }
    doubt
}

/// An import outside the toolchain that records everything, and nothing in it.
fn with_an_import() -> GeneratedDoubt {
    GeneratedDoubt::new(vec![true], Some(BTreeSet::new()))
        .with_imported_aux(Some(BTreeSet::new()))
        .with_imported_extending(Some(BTreeSet::new()))
        .with_imported_touched(Some(BTreeSet::new()))
        .with_imported_rewritten(Some(BTreeSet::new()))
        .with_imported_variable_let_recs(Some(BTreeSet::new()))
}

/// L0 and the scopes at the end: the name of a generator is the scoped name of the template.
#[test]
fn the_scopes_stand_at_the_end() {
    let f = scoped("zzf", 3);
    assert_eq!(f.append(&n("match_1")), scoped("zzf.match_1", 3));
    let view = f.extract_macro_scopes();
    assert_eq!(put(&view, &n("zzf.match_1")), scoped("zzf.match_1", 3));
    assert_eq!(erased_in(&view, &scoped("zzg", 3)), Some(n("zzg")));
    assert_eq!(erased_in(&view, &scoped("zzg", 4)), None);
    assert_eq!(erased_in(&view, &n("zzg")), None);
    // `Name.mkStr` puts the component behind the scopes: no name with macro scopes.
    assert!(!Name::mk_str(&f, "rec").has_macro_scopes());
}

/// W1 and W3: the constants and the records of the view, and of no other.
#[test]
fn the_question_is_asked_within_one_view() {
    let f = scoped("zzf", 3);
    let doubt = definitions(&[&f]);
    let file = file_of(vec![f.clone()]);
    assert!(doubt
        .possibly_generated(&scoped("zzf.match_1", 3), &file)
        .is_some());
    // Another expansion, and no scopes at all.
    assert!(doubt
        .possibly_generated(&scoped("zzf.match_1", 4), &file)
        .is_none());
    assert!(doubt.possibly_generated(&n("zzf.match_1"), &file).is_none());
    // The kind is read in the view: a component that is on no list below a definition is free.
    assert!(doubt
        .possibly_generated(&scoped("zzf.zzfree", 3), &file)
        .is_none());
    // A constant without scopes says nothing about the names of the view.
    let plain = n("zzf");
    let doubt = definitions(&[&plain]);
    let file = file_of(vec![plain]);
    assert!(doubt
        .possibly_generated(&scoped("zzf.match_1", 3), &file)
        .is_none());
}

/// The private forms have the scopes at the same place, and the rules ask them the same way.
#[test]
fn private_names_are_asked_in_the_view() {
    let f = private("zzf", 3);
    let doubt = definitions(&[&f]);
    let file = file_of(vec![f.clone()]);
    assert_eq!(
        crate::command::names::private_to_user_name(&f),
        scoped("zzf", 3)
    );
    assert!(doubt
        .possibly_generated(&private("zzf.match_1", 3), &file)
        .is_some());
    assert!(doubt
        .possibly_generated(&private("zzf.match_1", 5), &file)
        .is_none());
}

/// A name Lean's `addMacroScope` does not give is in doubt, the scopes alone are no name.
#[test]
fn malformed_scopes_are_in_doubt() {
    let none = |_: &Name| None;
    let doubt = GeneratedDoubt::default();
    // `_hyg` without its `_@`: `extractMacroScopes` gives no name that `review` puts back.
    let cut = Name::mk_num(&Name::mk_str(&n("zzf"), "_hyg"), 3);
    assert!(cut.has_macro_scopes());
    assert!(doubt.possibly_generated(&cut, &none).is_some());
    // Scopes on a name that has scopes further in.
    let inner = scoped("zzf", 3);
    let twice = add_macro_scope(&n("M"), &Name::mk_str(&inner, "x"), 4);
    assert!(twice.has_macro_scopes());
    assert!(doubt.possibly_generated(&twice, &none).is_some());
    let alone = scoped("zzf", 3).extract_macro_scopes();
    let alone = MacroScopesView {
        name: Name::anonymous(),
        ..alone
    }
    .review();
    assert!(doubt.possibly_generated(&alone, &none).is_none());
}

/// W2: `def f … where go✝` declares `f.go✝` below a constant without scopes.
#[test]
fn a_written_auxiliary_below_a_plain_parent() {
    let f = n("zzf");
    let mut doubt = definitions(&[&f]);
    let file = file_of(vec![f.clone()]);
    let go = scoped("zzf.go", 3);
    assert!(doubt.possibly_generated(&go, &file).is_none());
    doubt.note_written_aux(&n("go"));
    assert!(doubt.possibly_generated(&go, &file).is_some());
    // What is generated below it (`f ++ go✝ ++ match_1`), and a private parent.
    assert!(doubt
        .possibly_generated(&scoped("zzf.go.match_1", 3), &file)
        .is_some());
    let file = file_of(vec![n("_private.M.0.zzf")]);
    assert!(doubt
        .possibly_generated(&scoped("_private.M.0.zzf.go", 3), &file)
        .is_some());
    // Only below the parent the component stands under.
    let file = file_of(vec![f]);
    assert!(doubt
        .possibly_generated(&scoped("zzf.zzfree", 3), &file)
        .is_none());
}

/// W4: what a recorder kept without its scopes stands for a name of any view.
#[test]
fn records_without_scopes_answer_for_every_view() {
    let none = |_: &Name| None;
    let mut doubt = GeneratedDoubt::default();
    doubt.note_rewritten(&n("zzS"), "a macro");
    doubt.note_rewritten(&scoped("zzT", 3), "a macro");
    let free =
        |doubt: &GeneratedDoubt, name: Name| doubt.possibly_generated(&name, &none).is_none();
    assert!(!free(&doubt, scoped("zzS.zzx", 3)));
    assert!(!free(&doubt, scoped("zzT.zzx", 3)));
    assert!(free(&doubt, scoped("zzT.zzx", 4)));
    let mut doubt = GeneratedDoubt::default();
    doubt.note_variable_let_rec(&n("zzgo"));
    assert!(!free(&doubt, scoped("zzgo", 3)));
    assert!(free(&doubt, scoped("zzgp", 3)));
    // Rule (f): below a constant an attribute names, whose recorder erases the scopes.
    let mut doubt = GeneratedDoubt::default();
    doubt.note_touched(&n("zzS"), "`attribute [ext]`");
    assert!(!free(&doubt, scoped("zzS.zzx", 3)));
}

/// The imports' records: the entries of the view alone (W3), with those without scopes (W4), and
/// "not recorded" stays that.
#[test]
fn the_records_of_the_imports() {
    let none = |_: &Name| None;
    let module = |c: &Name| {
        [scoped("zzf", 3), scoped("zzg", 3)]
            .contains(c)
            .then(|| "a module".to_string())
    };
    let kinds: BTreeMap<Name, DeclKind> = [(scoped("zzf", 3), DeclKind::Definition)]
        .into_iter()
        .collect();
    let doubt = with_an_import().with_imported_kinds(Some(kinds));
    // `zzf✝` is a definition: the list of the kind; of `zzg✝` nothing is known: every component.
    let asked =
        |doubt: &GeneratedDoubt, name: Name| doubt.possibly_generated(&name, &module).is_some();
    assert!(asked(&doubt, scoped("zzf.match_1", 3)));
    assert!(!asked(&doubt, scoped("zzf.zzfree", 3)));
    assert!(asked(&doubt, scoped("zzg.zzfree", 3)));
    assert!(!asked(&doubt, scoped("zzf.match_1", 4)));
    // The index is made anew for other records: the clone shares the place it is kept in.
    let other = doubt.with_imported_kinds(Some(
        [(scoped("zzg", 3), DeclKind::Definition)]
            .into_iter()
            .collect(),
    ));
    assert!(!asked(&other, scoped("zzg.zzfree", 3)));
    assert!(asked(&other, scoped("zzf.zzfree", 3)));
    assert!(!asked(&doubt, scoped("zzf.zzfree", 3)));
    let set = |names: Vec<Name>| Some(names.into_iter().collect::<BTreeSet<Name>>());
    let doubt = with_an_import().with_imported_rewritten(set(vec![n("zzS"), scoped("zzT", 3)]));
    for (name, in_doubt) in [
        (scoped("zzS.zzx", 3), true),
        (scoped("zzT.zzx", 3), true),
        (scoped("zzT.zzx", 4), false),
        (scoped("zzU.zzx", 3), false),
    ] {
        assert_eq!(
            doubt.possibly_generated(&name, &none).is_some(),
            in_doubt,
            "{name}"
        );
    }
    // An import that does not record its `let rec` names: everything is in doubt.
    let unread = with_an_import().with_imported_variable_let_recs(None);
    assert!(unread
        .possibly_generated(&scoped("zzfree", 3), &none)
        .is_some());
}

/// Rule R1: an auxiliary at the root has no scopes.
#[test]
fn a_root_auxiliary_has_no_scopes() {
    let none = |_: &Name| None;
    let doubt = GeneratedDoubt::default();
    assert!(doubt.possibly_generated(&n("match_1"), &none).is_some());
    assert!(doubt
        .possibly_generated(&scoped("match_1", 3), &none)
        .is_none());
}

/// A namespace with scopes is registered by no generated constant
/// (`Lean/AddDecl.lean:59-72`), while a NAME below the same constant is in doubt.
#[test]
fn a_scoped_namespace_is_not_generated() {
    let f = scoped("zzf", 3);
    let doubt = definitions(&[&f]);
    let file = file_of(vec![f.clone()]);
    let constant = |c: &Name| file(c).is_some();
    for ns in [f.clone(), scoped("zzf.match_1", 3)] {
        assert!(doubt.namespace_possibly_generated(&ns, &file).is_none());
        assert!(doubt
            .namespace_possibly_generated_rule(&ns, &file, &constant)
            .is_none());
    }
}

/// **Why the answers of module `cones` stay "none" for a name with scopes.** What lasts below a
/// name is claimed for its NAMESPACES too, and no namespace with scopes is generated; and the
/// names below it are put together component by component there, which puts them behind the
/// scopes. Below the same name without scopes the cone lasts.
#[test]
fn a_cone_below_a_scoped_name_is_no_namespace() {
    use super::super::Cone;
    let (plain, with_scopes) = (n("zzS"), scoped("zzS", 3));
    let mut doubt = GeneratedDoubt::default();
    doubt.note_rewritten(&plain, "a macro");
    doubt.note_rewritten(&with_scopes, "a macro");
    let (declared, constant) = (|_: &Name| false, |_: &Name| false);
    assert_eq!(doubt.cone(&plain, &declared, &constant), Cone::Lasting);
    assert_eq!(doubt.cone(&with_scopes, &declared, &constant), Cone::None);
    assert!(!doubt.is_below_set_name(&with_scopes));
    let none = |_: &Name| None;
    let below = scoped("zzS.zzN", 3);
    assert!(doubt.namespace_possibly_generated(&below, &none).is_none());
    // The one-by-one question, which the readers fall back on, sees the name.
    assert!(doubt.possibly_generated(&below, &none).is_some());
    // `S ++ id` made without `Name.append` is not the name `S ++ id` of Lean.
    assert_ne!(Name::mk_str(&with_scopes, "zzN"), below);
}

/// The declarations a reader of the module `env::context` sees: the constants of the file and
/// the predicate.
fn file_decls(constants: &[&Name], doubt: GeneratedDoubt) -> crate::env::decls::FileDecls {
    let mut decls = crate::env::decls::FileDecls {
        generated: Some(doubt),
        ..Default::default()
    };
    for c in constants {
        assert!(decls.own.add_const((*c).clone(), false), "{c}");
    }
    decls
}

/// The three functions of module `cones` say nothing about the names below `name`.
fn says_nothing(decls: &crate::env::decls::FileDecls, name: &Name) {
    assert!(!decls.is_below_set_name(name), "{name}");
    assert_eq!(decls.cone(name), super::super::Cone::None, "{name}");
    assert!(!decls.is_absorbed(name), "{name}");
    assert!(!decls.every_name_below_in_doubt(name), "{name}");
}

/// **The split** (entry S4w-60): Lean may hold `name`, every question that makes a gap says so, and
/// the question the readers of the possible open declarations ask says no.
fn asked_where_a_gap_is_made(decls: &crate::env::decls::FileDecls, name: &Name) {
    use super::super::AbsentSite;
    assert!(decls.generated_constant_in_doubt(name), "{name}");
    assert!(!decls.resolution_in_doubt(name), "{name}");
    for site in [
        AbsentSite::Declaration,
        AbsentSite::DeclName,
        AbsentSite::OpenId,
    ] {
        decls.record_absent(name, site);
        let hits = decls.generated.as_ref().map(GeneratedDoubt::take_hits);
        let names: Vec<Name> = hits.into_iter().flatten().map(|h| h.name).collect();
        assert_eq!(names, std::slice::from_ref(name), "{site:?}");
    }
}

/// The reader `Tables::namespace_possible` (`env::context::open`): behind the "no" of
/// `is_below_set_name` it asks `namespace_in_doubt`. Without scopes both say yes below a set
/// name; with scopes both say no, for a namespace with scopes is registered by no generated
/// constant, and the one a file registers itself is held.
#[test]
fn the_reader_of_namespaces_asks_the_namespace() {
    let mut doubt = GeneratedDoubt::default();
    doubt.note_rewritten(&n("zzS"), "a macro");
    let decls = file_decls(&[], doubt);
    let (plain, with_scopes) = (n("zzS.zzN"), scoped("zzS.zzN", 3));
    assert!(decls.is_below_set_name(&plain) && decls.namespace_in_doubt(&plain));
    says_nothing(&decls, &with_scopes);
    assert!(!decls.namespace_in_doubt(&with_scopes));
    asked_where_a_gap_is_made(&decls, &with_scopes);
}

/// The readers `PossibleOpens::turn` and the marks of `PossibleOpens::step`
/// (`env::context::possible`): an entry that is not absorbed is kept one by one. Without scopes the
/// same entry is a root.
#[test]
fn the_reader_of_absorbed_entries_keeps_them_one_by_one() {
    use crate::env::context::{ContextTracker, LeanRegistration};
    use crate::env::names::NamespaceSet;
    // Two namespaces `zzS`, the inner one the port's: Lean may have the outer one. Only
    // `with_weak_namespace` registers one with scopes.
    let opened = |name: &Name| {
        let mut doubt = GeneratedDoubt::default();
        doubt.note_rewritten(name, "a macro");
        let mut t = ContextTracker::new(
            crate::parser::Options::new(),
            NamespaceSet::default(),
            std::sync::Arc::new(LeanRegistration),
            file_decls(&[], doubt),
        );
        for ns in [name.clone(), n("zzQ").append(name), n("zzQ")] {
            t.enter_weak_namespace(&ns);
        }
        let text = format!(
            "(Lean.Parser.Command.open \"open\" (Lean.Parser.Command.openSimple [{name}]))"
        );
        let tree = crate::canon::read_tree(&text)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .syntax;
        t.elaborate(&tree);
        let report = t.possible_opens_report();
        (report.roots, report.plain)
    };
    assert_eq!(opened(&n("zzS")), (1, 0));
    assert_eq!(opened(&scoped("zzS", 3)), (0, 1));
}

/// The readers of `env::context::targets` that ask `is_settled` and `every_name_below`
/// (`Build::all_below`, `Build::still_in_doubt`, `Build::entry`): where both say no the names are
/// followed one by one. Without scopes the names below a structure with parents are settled at
/// once; with scopes the question behind it is the split one.
#[test]
fn the_reader_of_settled_names_asks_each_name() {
    let of = |s: &Name| {
        let mut doubt = GeneratedDoubt::default();
        doubt.note_kind(s, DeclKind::Structure);
        file_decls(&[s], doubt)
    };
    let (plain, with_scopes) = (n("zzS"), scoped("zzS", 3));
    // A structure whose parents are not known: every component can be an inherited field.
    let decls = of(&plain);
    assert!(decls.every_name_below_in_doubt(&n("zzS.zzfld")));
    assert!(decls.resolution_in_doubt(&n("zzS.zzfld.zzx")));
    let decls = of(&with_scopes);
    let below = with_scopes.append(&n("zzfld"));
    says_nothing(&decls, &below);
    asked_where_a_gap_is_made(&decls, &below);
    asked_where_a_gap_is_made(&decls, &below.append(&n("zzx")));
}

/// The reader `Build::entry` that takes a name for one of which only the components decide
/// (`env::context::targets`): "none" is one of its conditions, the question about the name itself,
/// split for a name with scopes, another.
#[test]
fn the_reader_of_components_asks_the_name_too() {
    let f = scoped("zzf", 3);
    let mut doubt = GeneratedDoubt::default();
    doubt.note_kind(&f, DeclKind::Definition);
    let decls = file_decls(&[&f], doubt);
    let generated = scoped("zzf.match_1", 3);
    says_nothing(&decls, &generated);
    asked_where_a_gap_is_made(&decls, &generated);
    let free = scoped("zzf.zzfree", 3);
    says_nothing(&decls, &free);
    assert!(!decls.generated_constant_in_doubt(&free));
}

/// Each planted defect turns one of the clauses above.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_defects_change_an_answer() {
    let ask = |doubt: &GeneratedDoubt, file: &Name, name: &Name, fault: Option<ScopedFault>| {
        let mut doubt = doubt.clone();
        doubt.fault_scoped = fault;
        doubt
            .possibly_generated(name, &file_of(vec![file.clone()]))
            .is_some()
    };
    let f = scoped("zzf", 3);
    let of_view = definitions(&[&f]);
    let plain = n("zzf");
    let mut of_plain = definitions(&[&plain]);
    of_plain.note_written_aux(&n("go"));
    let mut rewritten = GeneratedDoubt::default();
    rewritten.note_rewritten(&n("zzS"), "a macro");
    let mut in_view = GeneratedDoubt::default();
    in_view.note_rewritten(&scoped("zzS", 3), "a macro");
    let below = scoped("zzS.zzx", 3);
    for (doubt, file, name, fault, right) in [
        (
            &of_view,
            &f,
            scoped("zzf.match_1", 3),
            ScopedFault::NameNotAsked,
            true,
        ),
        (
            &of_view,
            &f,
            scoped("zzf.match_1", 3),
            ScopedFault::ErasedAcrossViews,
            true,
        ),
        (
            &of_view,
            &f,
            scoped("zzf.zzfree", 3),
            ScopedFault::RecordsNotTransported,
            false,
        ),
        (
            &of_plain,
            &plain,
            scoped("zzf.go", 3),
            ScopedFault::PlainParentNotAsked,
            true,
        ),
        (
            &of_plain,
            &plain,
            scoped("zzf.match_1", 3),
            ScopedFault::EveryPlainParentAsked,
            false,
        ),
        (
            &rewritten,
            &f,
            below.clone(),
            ScopedFault::PlainEntriesDropped,
            true,
        ),
        (&in_view, &f, below, ScopedFault::ViewEntriesDropped, true),
        (
            &of_view,
            &f,
            scoped("match_1", 3),
            ScopedFault::RootAuxAsked,
            false,
        ),
    ] {
        assert_eq!(
            ask(doubt, file, &name, None),
            right,
            "{fault:?} off: {name}"
        );
        assert_eq!(
            ask(doubt, file, &name, Some(fault)),
            !right,
            "{fault:?}: {name}"
        );
    }
}

/// The two defects that need more than the constants of the file: the constants a rule asks for
/// (an import that records no touched constants: every CONSTANT is in doubt as touched), and the
/// private form.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_defects_of_the_lookups_change_an_answer() {
    let f = scoped("zzf", 3);
    let none = |_: &Name| None;
    let held = |c: &Name| *c == f;
    let mut doubt = with_an_import().with_imported_touched(None);
    let asked = |doubt: &GeneratedDoubt| {
        doubt
            .possibly_generated_rule_in(&scoped("zzf.zzx", 3), &none, &held)
            .is_some()
    };
    assert!(asked(&doubt));
    doubt.fault_scoped = Some(ScopedFault::ConstantsNotInView);
    assert!(!asked(&doubt));
    let f = private("zzf", 3);
    let mut doubt = definitions(&[&f]);
    let file = file_of(vec![f]);
    let asked = |doubt: &GeneratedDoubt| {
        doubt
            .possibly_generated(&private("zzf.match_1", 3), &file)
            .is_some()
    };
    assert!(asked(&doubt));
    doubt.fault_scoped = Some(ScopedFault::PrivatePrefixFirst);
    assert!(!asked(&doubt));
}

/// The split (entry S4w-60) without its second half: the questions that make a gap say no too.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_defect_of_the_split_records_nothing() {
    use super::super::AbsentSite;
    let f = scoped("zzf", 3);
    let generated = scoped("zzf.match_1", 3);
    let mut decls = file_decls(&[&f], definitions(&[&f]));
    asked_where_a_gap_is_made(&decls, &generated);
    if let Some(doubt) = decls.generated.as_mut() {
        doubt.fault_scoped = Some(ScopedFault::GapQuestionsAsResolution);
    }
    decls.record_absent(&generated, AbsentSite::Declaration);
    assert!(!decls.generated_constant_in_doubt(&generated));
    let hits = decls.generated.as_ref().map(GeneratedDoubt::take_hits);
    assert_eq!(hits, Some(Vec::new()));
}

/// The index by scopes holds the key of every record: each recorder alone, with a name of the
/// view, is found by [`GeneratedDoubt::in_view`] (whose check in the tests compares the index with
/// a walk over the records).
#[test]
fn every_recorder_notes_its_key() {
    use crate::env::context::ParentlessStructure;
    let of = |scope: u64| scoped("zzr", scope);
    let recorders: [fn(&mut GeneratedDoubt, &Name); 10] = [
        |d, n| d.note_kind(n, DeclKind::Definition),
        |d, n| d.note_entered_again(n),
        |d, n| d.note_structure(n, StructureRecord::default()),
        |d, n| d.note_rewritten(n, "a test"),
        |d, n| d.note_variable_let_rec(n),
        |d, n| d.note_parentless(n, ParentlessStructure::default()),
        |d, n| d.note_extending(n),
        |d, n| d.note_instance_generator(n, "a test"),
        |d, n| d.note_declarer(n, "a test"),
        |d, n| d.note_touched(n, "a test"),
    ];
    for (at, record) in recorders.into_iter().enumerate() {
        let mut doubt = GeneratedDoubt::default();
        record(&mut doubt, &of(3));
        record(&mut doubt, &of(4));
        let keys = doubt.keys_of(&of(3).extract_macro_scopes());
        assert_eq!(keys.0, [(n("zzr"), of(3))], "recorder {at}");
    }
    let mut doubt = GeneratedDoubt::default();
    doubt.note_no_record(&of(3), "a test".to_string());
    let keys = doubt.keys_of(&of(3).extract_macro_scopes());
    assert_eq!(keys.0, [(n("zzr"), of(3))]);
    // A name without scopes is in no view.
    doubt.note_kind(&n("zzr"), DeclKind::Definition);
    assert_eq!(doubt.scoped_keys.len(), 1);
}

/// W2, second half: below a parent without scopes that a generator may have made. The instance
/// without a name of this namespace has no scopes and stands in no table of constants.
#[test]
fn a_generated_parent_without_scopes_is_asked() {
    let none = |_: &Name| None;
    let mut doubt = GeneratedDoubt::default();
    assert!(doubt
        .possibly_generated(&scoped("instCNat.zzgo", 3), &none)
        .is_none());
    doubt.note_instance_generator(&n("ZzN"), "an instance without a name");
    for name in [
        scoped("ZzN.instCNat.zzgo", 3),
        scoped("ZzN.instCNat.zzgo.match_1", 3),
        private("ZzN.instCNat.zzgo", 3),
    ] {
        assert!(doubt.possibly_generated(&name, &none).is_some(), "{name}");
    }
    // Another namespace, a parent no generator makes, and the instance's own name with scopes.
    for name in [
        scoped("ZzO.instCNat.zzgo", 3),
        scoped("ZzN.zzf.zzgo", 3),
        scoped("ZzN.instCNat", 3),
    ] {
        assert!(doubt.possibly_generated(&name, &none).is_none(), "{name}");
    }
    #[cfg(feature = "instrument-faults")]
    {
        doubt.fault_scoped = Some(ScopedFault::GeneratedParentNotAsked);
        let name = scoped("ZzN.instCNat.zzgo", 3);
        assert!(doubt.possibly_generated(&name, &none).is_none());
    }
}

/// Below a rewritten definition two clauses hold a name whose parent is in doubt itself: W4 and
/// the second half of W2, each without the other. A name right below it has W4 alone.
#[cfg(feature = "instrument-faults")]
#[test]
fn two_clauses_hold_a_name_below_a_rewritten_definition() {
    let file = file_of(vec![n("zzS")]);
    let mut doubt = definitions(&[&n("zzS")]);
    doubt.note_rewritten(&n("zzS"), "a macro of the file");
    let (right_below, deeper) = (scoped("zzS.zzx", 3), scoped("zzS.zzN.zzx", 3));
    for (fault, held) in [
        (None, [true, true]),
        (Some(ScopedFault::PlainEntriesDropped), [false, true]),
        (Some(ScopedFault::GeneratedParentNotAsked), [true, true]),
    ] {
        doubt.fault_scoped = fault;
        for (name, held) in [&right_below, &deeper].into_iter().zip(held) {
            let answer = doubt.possibly_generated(name, &file).is_some();
            assert_eq!(answer, held, "{name} under {fault:?}");
        }
    }
}
