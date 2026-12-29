//! Unit tests of the names a declaration command writes (step S4w, part B):
//! the fields of a structure a template declares (entry S4w-67), the names below `_root_` that
//! Lean refuses (S4w-72), and what stands below a node of a user's kind `Zz.quot` (S4w-62). Real
//! Lean's answers are those of `tests/frontend_declared_names_lean.rs`; the forms its files do not
//! reach are held here. Trees in the canonical text of the gold dump.

use super::joined::joined_places;
use super::*;
use crate::canon::read_tree;
use crate::env::generated::{GeneratedDoubt, StoredTactic};
use crate::env::names::Declarations;
use crate::name::add_macro_scope;
use std::collections::HashSet;

const MODIFIERS: &str = "(Lean.Parser.Command.declModifiers [] [] [] [] [] [] [])";

/// `n` with the macro scopes of a template's use.
fn scoped(n: &str) -> Name {
    add_macro_scope(&Name::dotted("Main._hygCtx"), &Name::dotted(n), 7)
}

/// The tree of `text`; every identifier whose last component starts with `h_` has the macro
/// scopes of a template's use.
fn tree(text: &str) -> Syntax {
    fn with_scopes(stx: Syntax) -> Syntax {
        if stx.is_ident() && stx.get_id().last_str().is_some_and(|s| s.starts_with("h_")) {
            return Syntax::mk_ident(add_macro_scope(
                &Name::dotted("Main._hygCtx"),
                stx.get_id(),
                7,
            ));
        }
        let args: Vec<Syntax> = stx.get_args().iter().cloned().map(with_scopes).collect();
        if args.is_empty() {
            stx
        } else {
            stx.set_args(args)
        }
    }
    let read = read_tree(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    with_scopes(read.syntax)
}

/// A tracker of a file `Main` with the predicate set of mode N.
fn tracker() -> ContextTracker {
    let decls = FileDecls {
        main_module: Name::dotted("Main"),
        generated: Some(GeneratedDoubt::new(Vec::new(), Some(Default::default()))),
        ..FileDecls::default()
    };
    ContextTracker::new(
        Options::new(),
        NamespaceSet::from_imported(HashSet::new()),
        Arc::new(LeanRegistration),
        decls,
    )
}

fn def(name: &str, body: &str) -> String {
    format!(
        "(Lean.Parser.Command.declaration {MODIFIERS} (Lean.Parser.Command.definition \"def\" (Lean.Parser.Command.declId {name} []) [] [{body}]))"
    )
}

/// S4w-67: `(h_a h_b : T)`, `{h_c : T}`, `[h_d : T]`, `h_e : T` lose their scopes
/// (`Lean/Elab/Structure.lean`, lines 384-389), the constructor `h_mk ::` keeps them (`:284`).
#[test]
fn fields_lose_their_macro_scopes() {
    let binder = |kind: &str, open: &str, ids: &str, close: &str| {
        format!("(Lean.Parser.Command.{kind} {MODIFIERS} \"{open}\" [{ids}] (Lean.Parser.Command.optDeclSig [] []) [] \"{close}\")")
    };
    let mut t = tracker();
    t.elaborate(&tree(&format!(
        "(Lean.Parser.Command.declaration {MODIFIERS} (Lean.Parser.Command.structure (Lean.Parser.Command.structureTk \"structure\") (Lean.Parser.Command.declId S []) (Lean.Parser.Command.optDeclSig [] []) [] [\"where\" [(Lean.Parser.Command.structCtor {MODIFIERS} h_mk [] \"::\")] (Lean.Parser.Command.structFields [{} {} {} (Lean.Parser.Command.structSimpleBinder {MODIFIERS} h_e (Lean.Parser.Command.optDeclSig [] []) [])])] []))",
        binder("structExplicitBinder", "(", "h_a h_b", ")"),
        binder("structImplicitBinder", "{", "h_c", "}"),
        binder("structInstBinder", "[", "h_d", "]"),
    )));
    let d = t.declarations();
    for field in ["S.h_a", "S.h_b", "S.h_c", "S.h_d", "S.h_e"] {
        assert!(d.contains(&Name::dotted(field)), "{field}");
    }
    assert!(!d.contains(&Name::dotted("S.h_mk")));
    assert!(d.contains(&scoped("S.h_mk")));
}

/// S4w-72, `ensureValidNamespace` (`Lean/Elab/Declaration.lean`, lines 18-25): the text of the
/// two errors, and the names it is not asked about.
#[test]
fn names_below_root_that_lean_refuses() {
    let said = |n: &Name| refused_root_name(n).map(|issue| issue.to_string());
    let free = ["a.b", "_root_.a.b", "_root_", "a._root_.b", "_root_a.b"];
    for n in free {
        assert_eq!(said(&Name::dotted(n)), None, "{n}");
    }
    assert_eq!(said(&scoped("a.b")), None);
    assert_eq!(
        said(&Name::dotted("_root_.a._root_.b")).as_deref(),
        Some("invalid namespace `a._root_`, `_root_` is a reserved namespace")
    );
    assert_eq!(
        said(&Name::dotted("_root_._root_")).as_deref(),
        Some("invalid namespace `_root_`, `_root_` is a reserved namespace")
    );
    assert!(said(&scoped("_root_.a.b"))
        .is_some_and(|s| s.ends_with("it must not contain numeric parts")));
}

/// S4w-72: a refused declaration declares nothing and opens no namespace; of a named
/// `initialize`, which defines `initFn` first (`Lean/Elab/Declaration.lean`, lines 365-378), the
/// constant does not enter; a free name does.
#[test]
fn a_refused_declaration_enters_nothing() {
    let init = |id: &str| {
        format!("(Lean.Parser.Command.initialize {MODIFIERS} (Lean.Parser.Command.initializeKeyword \"initialize\") [{id} (Lean.Parser.Term.typeSpec \":\" T) \"←\"] x)")
    };
    for (text, name) in [
        (def("_root_.N.h_x", ""), "N.h_x"),
        (init("_root_.N.h_x"), "N.h_x"),
    ] {
        let mut t = tracker();
        let effects = t.elaborate(&tree(&text));
        assert!(
            matches!(
                effects.issues[..],
                [ElabIssue::InvalidNamespace {
                    reserved: false,
                    ..
                }]
            ),
            "{text}: {:?}",
            effects.issues
        );
        assert!(!t.declarations().contains(&scoped(name)), "{text}");
        assert!(!t.is_namespace(&Name::dotted("N")), "{text}");
    }
    for text in [def("_root_.N.x", ""), init("_root_.N.x")] {
        let mut t = tracker();
        let effects = t.elaborate(&tree(&text));
        assert!(effects.issues.is_empty(), "{text}: {:?}", effects.issues);
        assert!(t.declarations().contains(&Name::dotted("N.x")), "{text}");
        assert!(t.is_namespace(&Name::dotted("N")), "{text}");
    }
}

/// S4w-72: `expandMutualNamespace` (`:234-250`) asks the elements in order and stops at the first
/// without a namespace, so an atomic name in front hides the refused one behind it (the block as
/// a whole: `p11_root_mutual`).
#[test]
fn a_block_asks_its_elements_in_order() {
    let ask = |a: &str, b: &str| {
        let elements = [tree(&def(a, "")), tree(&def(b, ""))];
        super::mutual::expand_mutual_namespace(&elements).map(|found| found.map(|(ns, _)| ns))
    };
    assert_eq!(ask("a", "_root_.N.h_x"), Ok(None));
    assert_eq!(ask("N.a", "_root_.N.x"), Ok(None));
    assert_eq!(ask("N.a", "N.h_x"), Ok(Some(Name::dotted("N"))));
    for (first, second) in [("_root_.N.h_x", "a"), ("N.a", "_root_.N.h_x")] {
        assert_eq!(
            ask(first, second),
            Err(ElabIssue::InvalidNamespace {
                name: scoped("N.h_x"),
                reserved: false,
            }),
            "{first}"
        );
    }
}

/// S4w-62: a node of a user's kind whose last component is `quot` is no quotation: Lean
/// elaborates what stands below it (`p11_quot_lean`). The four readers of the tracker, each with
/// the toolchain's quotation beside it.
#[test]
fn a_users_quot_is_no_quotation() {
    let let_rec = |id: &str| {
        format!("(Lean.Parser.Term.letrec \"let\" \"rec\" (Lean.Parser.Term.letRecDecls [(Lean.Parser.Term.letRecDecl [] [] (Lean.Parser.Term.letDecl (Lean.Parser.Term.letIdDecl (Lean.Parser.Term.letId {id}) [] [] \":=\" x)) [])]) [] x)")
    };
    let quoted = |kind: &str, body: &str| format!("({kind} \"q(\" {body} \")\")");
    let stored = |t: &ContextTracker| t.decls.generated.as_ref().map(|g| g.stored_tactic());
    let any_name = |t: &ContextTracker| {
        let g = t.decls.generated.as_ref();
        g.is_some_and(|g| g.let_rec_of_any_name())
    };
    let run = |text: &str| {
        let mut t = tracker();
        t.elaborate(&tree(text));
        t
    };
    let tactic = "(Lean.Parser.Term.binderTactic \":=\" \"by\" x)";
    let with_name = "(Lean.Parser.Term.withDeclName \"with_decl_name%\" [] n x)";
    for (kind, data) in [("Zz.quot", false), ("Lean.Parser.Term.quot", true)] {
        // `stored_tactic_of`: the declaration stores the tactic itself, or a template does.
        let t = run(&def("f", &quoted(kind, tactic)));
        let expected = if data {
            StoredTactic::Template
        } else {
            StoredTactic::Written
        };
        assert_eq!(stored(&t), Some(expected), "{kind}");
        // `note_variable_let_recs`: the `let rec` of a `variable`'s own text has its name.
        let hole = quoted(kind, &let_rec("(Lean.Parser.Term.hole \"_\")"));
        let t = run(&format!(
            "(Lean.Parser.Command.variable \"variable\" [{hole}])"
        ));
        assert_eq!(any_name(&t), data, "{kind}");
        // `note_declaration_name_terms`: the written name, or any.
        let t = run(&def("f", &quoted(kind, with_name)));
        let names = t.decls.generated.as_ref().map(|g| g.rewritten_names());
        let expected = if data {
            Name::anonymous()
        } else {
            Name::dotted("n")
        };
        assert_eq!(names, Some(vec![expected]), "{kind}");
        // `joins`: the `let rec` with scopes below the declaration with scopes.
        let stx = tree(&def("h_f", &quoted(kind, &let_rec("h_go"))));
        let joined = joined_places(&stx, &decls::declared_names(&stx));
        assert_eq!(joined, usize::from(!data), "{kind}");
    }
}

/// S4w-74: a declared name with macro scopes opens its namespace and has its local below it, and
/// an identifier names that local with or without the scopes.
#[test]
fn a_name_with_scopes_opens_its_namespace() {
    let mut t = tracker();
    t.elaborate(&tree(&def("N.h_x", "")));
    assert!(t.is_namespace(&Name::dotted("N")));
    let stx = tree(&def("N.h_x", ""));
    let locals = declaration_locals(&Name::anonymous(), &stx, None);
    assert_eq!(locals.len(), 1);
    let none = &no_global_answer;
    let named = |ns: &str, id: &Name| may_name_local(&Name::dotted(ns), &locals, id, none);
    assert!(named("N", &scoped("h_x")));
    assert!(named("N", &Name::dotted("h_x")));
    assert!(!named("N", &Name::dotted("y")));
}

/// S4w-91: `f.g` in the definition `N.f` is the constant that leaves fewer fields than the local
/// `f`; one that leaves as many, one of the same block and none at all leave the local, and the
/// whole name is always the local (real Lean: `p11_longer_body` and its neighbours).
#[test]
fn a_longer_constant_goes_before_the_local() {
    let local = |short: &str, full: &str| (Name::dotted(short), Name::dotted(full));
    let one = [local("f", "N.f")];
    let block = [local("f", "N.f"), local("g", "A.f.g")];
    // Whether `id` is in question where the constant `found` leaves `fields`.
    let named = |locals: &[(Name, Name)], id: &str, found: &str, fields: &[&str]| {
        let fields: Vec<String> = fields.iter().map(|&s| s.to_owned()).collect();
        let global = |_: &Name| vec![(Name::dotted(found), fields.clone())];
        may_name_local(&Name::dotted("N"), locals, &Name::dotted(id), &global)
    };
    assert!(!named(&one, "f.g", "N.f.g", &[]));
    assert!(!named(&one, "f.g.h", "N.f.g", &["h"]));
    assert!(named(&one, "f.g", "f", &["g"]));
    assert!(named(&one, "f", "f", &[]));
    assert!(named(&block, "f.g", "A.f.g", &[]));
    let none = |id: &str| {
        let id = Name::dotted(id);
        may_name_local(&Name::dotted("N"), &one, &id, &no_global_answer)
    };
    assert!(none("f.g"));
    assert!(!none("e.f"));
}
