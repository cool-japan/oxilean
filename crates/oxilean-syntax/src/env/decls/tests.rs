//! Unit tests of the declaration set.

use super::*;

fn n(s: &str) -> Name {
    Name::dotted(s)
}

#[test]
fn visibility_follows_the_module_view() {
    let mut index = ModuleDecls::new();
    let a = index.intern(&n("M.A"));
    let b = index.intern(&n("M.B"));
    index.add_const(
        a,
        n("x"),
        DeclFlags {
            protected: true,
            exported: true,
        },
    );
    index.add_const(
        a,
        n("_private.M.A.0.y"),
        DeclFlags {
            protected: false,
            exported: false,
        },
    );
    index.add_const(b, n("z"), DeclFlags::default());
    index.add_alias(a, n("w"), n("x"));
    index.add_alias(b, n("w"), n("z"));
    let index = Arc::new(index);
    let only_a = ImportedDecls::new(index.clone(), &|m| {
        if *m == n("M.A") {
            ModuleView::Exported
        } else {
            ModuleView::Hidden
        }
    });
    assert!(only_a.contains(&n("x")) && only_a.is_protected(&n("x")));
    assert!(!only_a.contains(&n("_private.M.A.0.y")));
    assert!(!only_a.contains(&n("z")));
    assert_eq!(only_a.aliases(&n("w")), vec![n("x")]);
    let all = ImportedDecls::new(index, &|_| ModuleView::All);
    assert!(all.contains(&n("_private.M.A.0.y")) && all.contains(&n("z")));
    // Newest first.
    assert_eq!(all.aliases(&n("w")), vec![n("z"), n("x")]);
}

#[test]
fn own_declarations_join_the_imported_ones() {
    let mut f = FileDecls {
        main_module: n("F"),
        ..FileDecls::default()
    };
    assert!(!f.contains(&n("a.b")));
    f.own.add_const(n("a.b"), true);
    assert!(f.contains(&n("a.b")) && f.is_protected(&n("a.b")));
    f.own.add_alias(n("c"), n("a.b"));
    assert_eq!(f.aliases(&n("c"), false), vec![n("a.b")]);
    assert!(f.aliases(&n("c"), true).is_empty());
    assert_eq!(
        f.private_candidates(&n("q")),
        vec![mk_private_name(&n("F"), &n("q"))]
    );
}

/// Step S4v: rules (e), (f) and (g) below the toolchain's constants (module 0 is a
/// toolchain module: not a lower bound).
#[test]
fn rules_below_toolchain_constants() {
    let mut index = ModuleDecls::new();
    let m = index.intern(&n("Init.Core"));
    for c in [
        "Nat.pred",
        "Monad",
        "Monad.rec",
        "List",
        "List.rec",
        "Rat.ext",
        "Nat",
        "Nat.rec",
        "Prod.fst",
    ] {
        index.add_const(m, n(c), DeclFlags::default());
    }
    let imported = ImportedDecls::new(Arc::new(index), &|_| ModuleView::All);
    let file = |doubt: crate::env::generated::GeneratedDoubt| FileDecls {
        imported: imported.clone(),
        main_module: n("F"),
        generated: Some(doubt),
        ..FileDecls::default()
    };
    let doubt = crate::env::generated::GeneratedDoubt::new(vec![false], Some(Default::default()));
    let f = file(doubt.clone());
    let hits = |name: &str, site: AbsentSite| {
        f.record_absent(&n(name), site);
        doubt.take_hits()
    };
    // (e): a reserved candidate below a constant; not below a non-constant.
    let h = hits("Nat.pred.eq_def", AbsentSite::DeclName);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].rule, DoubtRule::Reserved);
    assert!(hits("Nat.pred.freeName", AbsentSite::DeclName).is_empty());
    assert!(hits("Nat.nothing.eq_1", AbsentSite::DeclName).is_empty());
    // (g): a flattened field of a toolchain structure, at a declaration site only; no
    // other name below the structure, and none below an inductive type that is no
    // structure (the shipped structure table).
    let h = hits("Monad.pure", AbsentSite::DeclName);
    assert_eq!(h[0].rule, DoubtRule::InheritedField);
    assert!(hits("Monad.pure", AbsentSite::ParserName).is_empty());
    assert!(hits("Monad.free_name", AbsentSite::DeclName).is_empty());
    assert!(hits("List.free_name", AbsentSite::KindName).is_empty());
    assert!(hits("Nat.pred.Free", AbsentSite::DeclName).is_empty());
    // (f): only after the attribute was recorded.
    assert!(hits("Rat.ext_iff", AbsentSite::DeclName).is_empty());
    let mut touched = doubt.clone();
    touched.note_touched(&n("Rat.ext"), "`attribute [ext]`");
    let g = file(touched.clone());
    g.record_absent(&n("Rat.ext_iff"), AbsentSite::DeclName);
    let h = touched.take_hits();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].rule, DoubtRule::Touched);
    // (f) with an import outside the toolchain that records no touched constants: every
    // constant counts as touched, a name that is no constant does not.
    let wide =
        crate::env::generated::GeneratedDoubt::new(vec![false, true], Some(Default::default()))
            .with_imported_rewritten(Some(Default::default()))
            .with_imported_variable_let_recs(Some(Default::default()));
    let mut index2 = ModuleDecls::new();
    let t = index2.intern(&n("Init.Core"));
    index2.intern(&n("Lib.M"));
    index2.add_const(t, n("Rat.ext"), DeclFlags::default());
    let w = FileDecls {
        imported: ImportedDecls::new(Arc::new(index2), &|_| ModuleView::All),
        main_module: n("F"),
        generated: Some(wide.clone()),
        ..FileDecls::default()
    };
    w.record_absent(&n("Rat.ext_iff"), AbsentSite::DeclName);
    assert_eq!(wide.take_hits()[0].rule, DoubtRule::Touched);
    w.record_absent(&n("Nope.x_iff"), AbsentSite::DeclName);
    assert!(wide.take_hits().is_empty());
    // Without the predicate (mode G), nothing is recorded.
    let complete = FileDecls {
        imported: imported.clone(),
        ..FileDecls::default()
    };
    complete.record_absent(&n("Nat.pred.eq_def"), AbsentSite::DeclName);
    assert!(!complete.is_lower_bound());
}

/// Third run of step S4v, third instance: `checkNotAlreadyDeclared` asks the other form
/// of a declaration name (the private form of a public name, the user name of a private
/// one), at the declaration-name sites only.
#[test]
fn the_other_form_of_a_declaration_name_is_asked() {
    use crate::env::generated::DeclKind;
    let main = n("F");
    let private = |s: &str| mk_private_name(&main, &n(s));
    let mut doubt = crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
    let mut own = OwnDecls::default();
    for (c, kind) in [
        (private("foo"), DeclKind::Definition),
        (private("T"), DeclKind::Inductive),
        (n("pubc"), DeclKind::Definition),
    ] {
        own.add_const(c.clone(), false);
        doubt.note_declarer(&c, "a command");
        doubt.note_kind(&c, kind);
    }
    let f = FileDecls {
        own,
        main_module: main.clone(),
        generated: Some(doubt.clone()),
        ..FileDecls::default()
    };
    let rules = |name: &Name, site: AbsentSite| -> Vec<DoubtRule> {
        f.record_absent(name, site);
        doubt.take_hits().into_iter().map(|h| h.rule).collect()
    };
    let sites = [
        AbsentSite::DeclName,
        AbsentSite::ParserDef,
        AbsentSite::KindName,
        AbsentSite::AliasName,
        AbsentSite::Declaration,
    ];
    for site in sites {
        // The private constant itself, a name a generator makes below it, a reserved
        // name of it: the public name is refused through its private form.
        for refused in ["foo", "foo.match_1", "foo.eq_def", "T.casesOn"] {
            assert_eq!(
                rules(&n(refused), site),
                vec![DoubtRule::PrivateForm],
                "{refused}"
            );
        }
        // A free name below a private constant, and a name without any counterpart.
        for free in ["foo.free_name", "T.free_name", "bar"] {
            assert!(rules(&n(free), site).is_empty(), "{free}");
        }
        // A private name whose user name is a constant; a free private name.
        assert_eq!(rules(&private("pubc"), site), vec![DoubtRule::PrivateForm]);
        assert!(rules(&private("pubcFree"), site).is_empty());
    }
    // Not at a resolution site: `resolveGlobalName` asks its private candidates itself.
    for site in [AbsentSite::ParserName, AbsentSite::OpenId] {
        assert!(rules(&n("foo"), site).is_empty());
        assert!(rules(&n("T.casesOn"), site).is_empty());
    }
}

/// Entry S4w-101 (step S4w, part B): the companions of a definition are asked where Lean adds
/// a definition, in the form of its name, and nowhere else.
#[test]
fn the_companions_of_a_definition() {
    let main = n("F");
    let private = |s: &str| mk_private_name(&main, &n(s));
    let doubt = crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
    let mut own = OwnDecls::default();
    for c in ["a.eq_1", "b.eq_def", "c.eq_unfold", "d.eq_2", "g.induct"].map(n) {
        own.add_const(c, false);
    }
    own.add_const(private("e.eq_1"), false);
    let f = FileDecls {
        own,
        main_module: main.clone(),
        generated: Some(doubt.clone()),
        ..FileDecls::default()
    };
    let hits = || -> Vec<DoubtRule> { doubt.take_hits().into_iter().map(|h| h.rule).collect() };
    for (name, refused) in [
        (n("a"), true),
        (n("b"), true),
        (n("c"), true),
        (private("e"), true),
        (n("d"), false),
        (n("e"), false),
        (n("g"), false),
        (private("a"), false),
    ] {
        let expected = vec![DoubtRule::EqnCompanion; usize::from(refused)];
        for site in [
            AbsentSite::DeclName,
            AbsentSite::ParserDef,
            AbsentSite::KindName,
        ] {
            f.record_absent(&name, site);
            assert_eq!(hits(), expected, "{name} at {site:?}");
        }
        f.record_companion(&name, false);
        assert_eq!(hits(), expected, "{name}");
        f.record_companion(&name, true);
        let recursion = usize::from(refused || name == n("g"));
        assert_eq!(hits().len(), recursion, "{name}, a recursion");
        for site in [
            AbsentSite::AliasName,
            AbsentSite::Declaration,
            AbsentSite::ParserName,
        ] {
            f.record_absent(&name, site);
            assert!(hits().is_empty(), "{name} at {site:?}");
        }
    }
}

/// Finding B-F9 (step S4v): a hit of rule (a) below a constant of the file names the
/// command that declared it; a hit of rule (c) names the component and the name above it.
#[test]
fn hits_name_the_command() {
    let mut doubt = crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
    doubt.note_declarer(&n("S"), "Lean.Parser.Command.structure");
    let mut own = OwnDecls::default();
    own.add_const(n("S"), false);
    let f = FileDecls {
        own,
        main_module: n("F"),
        generated: Some(doubt.clone()),
        ..FileDecls::default()
    };
    f.record_absent(&n("S.casesOn"), AbsentSite::DeclName);
    let h = doubt.take_hits();
    assert_eq!(h.len(), 1);
    assert_eq!(
        h[0].generator,
        "a declaration under `S` of the file (`Lean.Parser.Command.structure`)"
    );
    f.record_absent(&n("T._aux_1.x"), AbsentSite::DeclName);
    let h = doubt.take_hits();
    assert_eq!(h.len(), 1);
    assert_eq!(
        h[0].generator,
        "an auxiliary declaration `_aux_1` below `T` (`mkAuxDeclName`)"
    );
}

/// Third run of step S4v, item 1: rule (a) asks the list of the constant's kind; a
/// constant without a kind (a member, a constant of another command) keeps the wide rule;
/// rule (f)'s pass never asks the list.
#[test]
fn kinds_have_their_lists() {
    use crate::env::generated::DeclKind;
    let mut doubt = crate::env::generated::GeneratedDoubt::new(vec![], Some(Default::default()));
    let mut own = OwnDecls::default();
    for (c, kind) in [
        ("d", Some(DeclKind::Definition)),
        ("t", Some(DeclKind::Theorem)),
        ("i", Some(DeclKind::Instance)),
        ("T", Some(DeclKind::Inductive)),
        ("T.c", None),
        ("k", None),
    ] {
        own.add_const(n(c), false);
        doubt.note_declarer(&n(c), "a command");
        if let Some(kind) = kind {
            doubt.note_kind(&n(c), kind);
        }
    }
    doubt.note_written_aux(&n("d.go"));
    let f = FileDecls {
        own,
        main_module: n("F"),
        generated: Some(doubt.clone()),
        ..FileDecls::default()
    };
    let hit = |name: &str| {
        f.record_absent(&n(name), AbsentSite::DeclName);
        !doubt.take_hits().is_empty()
    };
    // Free below a definition, a theorem, an instance, an inductive type.
    for free in [
        "d.ident",
        "t.tacticSeq",
        "i.free_name",
        "T.free_name",
        "d.free.x",
    ] {
        assert!(!hit(free), "{free}");
    }
    // The generators' names below a definition (`mkAuxDeclName` kinds with one index and
    // with a parent's index, the packed fixpoint, the compiled parser functions, the doc
    // wrappers, the contract theorem, reserved shapes, the written `where` name).
    for listed in [
        "d.match_1",
        "d.match_1_2",
        "d.match_1.splitter",
        "d.unsafe_1",
        "d.unsafe_impl_1",
        "d.grind_3",
        "d.proof_1",
        "d.mutual",
        "d.formatter",
        "d.parenthesizer",
        "d.getArgs",
        "d.mdRenderer",
        "d.spec",
        "d.eq_1",
        "d.eq_1.x",
        "d.induct",
        "d.go",
        "d._unary",
        "t.match_1",
        "i.match_1",
    ] {
        assert!(hit(listed), "{listed}");
    }
    // Below an inductive type: the list of `mkAuxConstructions`; not the names of a
    // definition's own generators.
    for listed in [
        "T.casesOn",
        "T.rec",
        "T.below_1",
        "T.match_1",
        "T.ofNat",
        "T.ofNat_ctorIdx",
    ] {
        assert!(hit(listed), "{listed}");
    }
    assert!(!hit("T.formatter"));
    // No kind: the wide rule (a constructor, a constant of another command).
    assert!(hit("T.c.free_name"));
    assert!(hit("k.free_name"));
    // Rule (f): an attribute applied later adds names of its own below the constant.
    let mut touched = doubt.clone();
    touched.note_touched(&n("d"), "`attribute [ext]`");
    let g = FileDecls {
        generated: Some(touched.clone()),
        ..f.clone()
    };
    g.record_absent(&n("d.ident"), AbsentSite::DeclName);
    assert_eq!(touched.take_hits().len(), 1);
}

#[test]
fn reserved_candidates() {
    for s in [
        "f.eq_1",
        "f.eq_def",
        "f.induct",
        "C.mk.hinj",
        "f.eq_12",
        "g.map_spec",
        "f.fixpoint_induct",
        "f.partial_correctness",
        "c.else_eq",
    ] {
        assert!(is_reserved_name_candidate(&n(s)), "{s}");
    }
    // `String.isNat` admits digit separators (fifth run, finding A3).
    for s in [
        "f.eq_1_0",
        "f.hcongr_1_0",
        "f.match_1.congr_eq_1_0",
        "f.eq_12_345",
    ] {
        assert!(is_reserved_name_candidate(&n(s)), "{s}");
    }
    for s in [
        "f.eq",
        "f.eq_x",
        "f",
        "Nat.add",
        "f.eq_1_",
        "f.eq__1",
        "f.eq_1__0",
    ] {
        assert!(!is_reserved_name_candidate(&n(s)), "{s}");
    }
}
