//! Tests for the `structure`, `class`, `class inductive`, `class abbrev`,
//! `inductive` and `alias` declarations, including pretty-printer round
//! trips, and regression tests showing that `alias`, `deriving` and
//! `extends` are still identifiers outside declaration position.

use super::*;
use crate::ast_impl::{AliasNames, DeclModifier, StructParent};
use crate::lexer::Lexer;
use crate::prettyprint::{print_decl_with_config, PrettyConfig};
use crate::tokens::Span;

/// Parse one declaration and require that the whole input was consumed.
fn parse_full(src: &str) -> Decl {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    let decl = match parser.parse_decl() {
        Ok(d) => d,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    };
    assert!(parser.is_eof(), "`{src}` was not consumed to the end");
    decl.value
}

/// Parse declarations until end of input.
fn parse_all(src: &str) -> Vec<Decl> {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    let mut out = Vec::new();
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(d) => out.push(d.value),
            Err(e) => panic!("`{src}` must parse, got {e}"),
        }
    }
    out
}

/// Require that `src` is not accepted as one complete declaration.
fn assert_rejected(src: &str) {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    if let Ok(d) = parser.parse_decl() {
        assert!(
            !parser.is_eof(),
            "`{src}` must be rejected, got {:?}",
            d.value
        );
    }
}

/// Remove every `span: Span { .. }` from a Debug rendering.
fn strip_spans(debug: &str) -> String {
    const KEY: &str = "span: Span {";
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(i) = rest.find(KEY) {
        out.push_str(&rest[..i]);
        let after = &rest[i + KEY.len()..];
        match after.find('}') {
            Some(j) => rest = &after[j + 1..],
            None => {
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parse, print, parse again: same AST (modulo spans), stable printing.
fn assert_round_trip(src: &str) {
    let config = || PrettyConfig::new().with_show_universes(true);
    let first = parse_full(src);
    let printed = print_decl_with_config(&first, config());
    let second = parse_full(&printed);
    assert_eq!(
        strip_spans(&format!("{first:?}")),
        strip_spans(&format!("{second:?}")),
        "round trip changed the AST of `{src}` (printed as `{printed}`)"
    );
    assert_eq!(
        printed,
        print_decl_with_config(&second, config()),
        "printing is not stable"
    );
}

/// Head names of the parents.
fn parent_heads(extends: &[StructParent]) -> Vec<String> {
    extends.iter().filter_map(StructParent::head_name).collect()
}

// ------------------------------------------------------------- structure

#[test]
fn structure_full_header() {
    let src = "structure Prod.{u, v} (α : Type u) {β : Type v} [Inhabited α] : Type (max u v) \
               extends Foo α, toBar : Bar α β where mk' :: (fst : α) (snd : β)";
    match parse_full(src) {
        Decl::Structure {
            name,
            univ_params,
            params,
            ty,
            extends,
            ctor,
            fields,
            deriving,
        } => {
            assert_eq!(name, "Prod");
            assert_eq!(univ_params, ["u", "v"]);
            assert_eq!(params.len(), 3);
            assert_eq!(params[0].info, BinderKind::Default);
            assert_eq!(params[1].info, BinderKind::Implicit);
            assert_eq!(params[2].info, BinderKind::Instance);
            assert_eq!(params[2].name, "_");
            assert!(ty.is_some());
            assert_eq!(parent_heads(&extends), ["Foo", "Bar"]);
            assert_eq!(extends[0].proj_name, None);
            assert_eq!(extends[1].proj_name.as_deref(), Some("toBar"));
            let ctor = ctor.expect("explicit constructor");
            assert_eq!(ctor.name, "mk'");
            assert_eq!(ctor.modifier, None);
            let names: Vec<_> = fields.iter().map(|f| f.name()).collect();
            assert_eq!(names, ["fst", "snd"]);
            assert!(deriving.is_empty());
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_legacy_one_line_fields() {
    // The form the old parser accepted: unbracketed fields on one line.
    match parse_full("structure Point where x : Nat y : Nat") {
        Decl::Structure { fields, .. } => {
            let names: Vec<_> = fields.iter().map(|f| f.name()).collect();
            assert_eq!(names, ["x", "y"]);
            assert!(fields.iter().all(|f| f.binder_kind == BinderKind::Default));
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_multi_line_fields() {
    let src = "structure S (n : Nat) where\n  private mk ::\n  f (x : Nat) : x = n\n  g : Nat := 0\n  protected h {m : Nat} : m = m\n";
    match parse_full(src) {
        Decl::Structure { ctor, fields, .. } => {
            assert_eq!(
                ctor.expect("explicit constructor").modifier,
                Some(DeclModifier::Private)
            );
            assert_eq!(fields.len(), 3);
            assert_eq!(fields[0].binders.len(), 1);
            assert!(fields[1].default.is_some());
            assert_eq!(fields[2].modifier, Some(DeclModifier::Protected));
            assert_eq!(fields[2].binders[0].info, BinderKind::Implicit);
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_bracketed_field_kinds() {
    let src = "structure S where (a b : Nat) {c : Nat} [inst : Foo c] ⦃d : Nat⦄ (e := 3)";
    let src = src.replace('⦃', "{{").replace('⦄', "}}");
    match parse_full(&src) {
        Decl::Structure { fields, .. } => {
            assert_eq!(fields[0].names, ["a", "b"]);
            assert_eq!(fields[1].binder_kind, BinderKind::Implicit);
            assert_eq!(fields[2].binder_kind, BinderKind::Instance);
            assert_eq!(fields[3].binder_kind, BinderKind::StrictImplicit);
            assert!(fields[4].ty.is_none());
            assert!(fields[4].default.is_some());
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_field_full_type_folds_binders() {
    match parse_full("structure S where (f (x : Nat) : x = x)") {
        Decl::Structure { fields, .. } => {
            let ty = fields[0].full_type().expect("field type");
            assert!(matches!(ty.value, SurfaceExpr::Pi(_, _)));
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_constructor_binder_updates() {
    match parse_full("structure WithLp (p : Nat) (V : Type) where toLp (p) {V} :: ofLp : V") {
        Decl::Structure { ctor, fields, .. } => {
            let ctor = ctor.expect("explicit constructor");
            assert_eq!(ctor.name, "toLp");
            assert_eq!(ctor.binders.len(), 2);
            assert_eq!(ctor.binders[1].info, BinderKind::Implicit);
            assert_eq!(fields[0].name(), "ofLp");
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn universe_list_is_written_with_a_dot_and_braces_are_binders() {
    // Universe parameters are written as in Lean 4, `Name.{u, v}`.
    for (src, univs) in [
        ("structure S.{u} where x : Sort u", vec!["u"]),
        ("structure S.{u, v} where x : Sort u", vec!["u", "v"]),
        ("class C.{u} where x : Sort u", vec!["u"]),
    ] {
        match parse_full(src) {
            Decl::Structure {
                univ_params,
                params,
                ..
            }
            | Decl::ClassDecl {
                univ_params,
                params,
                ..
            } => {
                assert_eq!(univ_params, univs, "`{src}`");
                assert!(params.is_empty(), "`{src}`");
            }
            other => panic!("expected Structure or ClassDecl, got {other:?}"),
        }
    }
    match parse_full("inductive T.{u} : Sort u") {
        Decl::Inductive {
            univ_params,
            params,
            ..
        } => {
            assert_eq!(univ_params, ["u"]);
            assert!(params.is_empty());
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
    // A `{…}` right after the name is an implicit binder group, also when it
    // holds bare names (Mathlib's `structure IsIdeal {P}`).
    for src in [
        "structure IsIdeal {P} where x : P",
        "structure S {u, v} where x : Sort u",
        "class C {α} where x : α",
    ] {
        match parse_full(src) {
            Decl::Structure {
                univ_params,
                params,
                ..
            }
            | Decl::ClassDecl {
                univ_params,
                params,
                ..
            } => {
                assert!(univ_params.is_empty(), "`{src}`");
                assert!(!params.is_empty(), "`{src}`");
                assert!(
                    params
                        .iter()
                        .all(|p| p.info == BinderKind::Implicit && p.ty.is_none()),
                    "`{src}`"
                );
            }
            other => panic!("expected Structure or ClassDecl, got {other:?}"),
        }
    }
    match parse_full("structure S (n : Nat) {x} where") {
        Decl::Structure { params, .. } => assert_eq!(params[1].info, BinderKind::Implicit),
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_deriving_clause() {
    match parse_full("structure P where x : Nat\nderiving Repr, DecidableEq") {
        Decl::Structure { deriving, .. } => assert_eq!(deriving, ["Repr", "DecidableEq"]),
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_without_fields() {
    match parse_full("structure Unit' : Type") {
        Decl::Structure { fields, ty, .. } => {
            assert!(fields.is_empty());
            assert!(ty.is_some());
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn structure_field_needs_a_type_or_a_default() {
    assert_rejected("structure S where (x)");
}

#[test]
fn structure_rejects_trailing_garbage_instead_of_skipping() {
    assert_rejected("structure S where (x : Nat) )");
}

#[test]
fn binder_default_value_is_an_opt_param() {
    match parse_full("structure S where (f (h : 0 = 0 := rfl) : Nat)") {
        Decl::Structure { fields, .. } => {
            let ty = fields[0].binders[0].ty.as_ref().expect("binder type");
            match &ty.value {
                SurfaceExpr::App(fun, _) => match &fun.value {
                    SurfaceExpr::App(head, _) => {
                        assert_eq!(head.value, SurfaceExpr::Var("optParam".to_string()))
                    }
                    other => panic!("expected optParam application, got {other:?}"),
                },
                other => panic!("expected optParam application, got {other:?}"),
            }
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

// ----------------------------------------------------------------- class

#[test]
fn class_with_params_and_parents() {
    match parse_full("class Foo (α : Type) extends Bar α, Baz α where op : α → α") {
        Decl::ClassDecl {
            name,
            params,
            extends,
            fields,
            ..
        } => {
            assert_eq!(name, "Foo");
            assert_eq!(params.len(), 1);
            assert_eq!(parent_heads(&extends), ["Bar", "Baz"]);
            assert_eq!(fields[0].name(), "op");
        }
        other => panic!("expected ClassDecl, got {other:?}"),
    }
}

#[test]
fn class_inductive() {
    match parse_full("class inductive Good : Nat → Prop where | zero : Good 0") {
        Decl::Inductive {
            name,
            is_class,
            ctors,
            ..
        } => {
            assert_eq!(name, "Good");
            assert!(is_class);
            assert_eq!(ctors[0].name, "zero");
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn class_abbrev() {
    match parse_full("class abbrev Both (α : Type) : Type := Foo α, Bar α") {
        Decl::ClassAbbrev {
            name,
            params,
            ty,
            parents,
            ..
        } => {
            assert_eq!(name, "Both");
            assert_eq!(params.len(), 1);
            assert!(ty.is_some());
            assert_eq!(parents.len(), 2);
        }
        other => panic!("expected ClassAbbrev, got {other:?}"),
    }
}

// ------------------------------------------------------------- inductive

#[test]
fn inductive_legacy_form() {
    // The form the old parser accepted: typed constructors, no `where`.
    match parse_full("inductive B : Type | t : B | f : B") {
        Decl::Inductive {
            ty,
            ctors,
            is_class,
            ..
        } => {
            assert!(ty.is_some());
            assert!(!is_class);
            assert_eq!(ctors.len(), 2);
            assert!(ctors.iter().all(|c| c.ty.is_some() && c.binders.is_empty()));
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn inductive_without_type_with_ctor_binders() {
    let src = "inductive Tree (α : Type) where\n  | leaf\n  | node (l r : Tree α) (a : α)\n  deriving Repr";
    match parse_full(src) {
        Decl::Inductive {
            ty,
            ctors,
            deriving,
            params,
            ..
        } => {
            assert!(ty.is_none());
            assert_eq!(ctors.len(), 2);
            assert!(ctors[0].ty.is_none());
            assert_eq!(ctors[1].binders.len(), 3);
            assert_eq!(deriving, ["Repr"]);
            // Without a written type the constructor targets `Tree α`.
            let full = ctors[0].full_type("Tree", &params, &Span::new(0, 0, 1, 1));
            assert!(matches!(full.value, SurfaceExpr::App(_, _)));
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn inductive_constructor_modifiers_and_keyword_names() {
    match parse_full("inductive K where | protected opaque : K | private star : K | forall : K") {
        Decl::Inductive { ctors, .. } => {
            assert_eq!(ctors[0].name, "opaque");
            assert_eq!(ctors[0].modifier, Some(DeclModifier::Protected));
            assert_eq!(ctors[1].modifier, Some(DeclModifier::Private));
            assert_eq!(ctors[2].name, "forall");
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn inductive_followed_by_another_declaration() {
    let decls = parse_all("inductive A where | a\ndef x : Nat := 0");
    assert_eq!(decls.len(), 2);
}

#[test]
fn next_command_is_not_taken_as_constructor_binders() {
    // A constructor without a type is followed by the next command on a
    // line of its own; that command's words must not become binders.
    for (src, next) in [
        ("inductive C where\n  | red\n  | green\nabbrev X := Nat", 2),
        (
            "inductive C where\n  | red\n  | green\nexample : Nat := 1",
            2,
        ),
        ("inductive C where\n  | red\n  | green\nalias c := C.red", 2),
        ("inductive C where\n  | a (n : Nat)\nabbrev U := C", 2),
        ("class inductive C | a\nexample : Nat := 1", 2),
    ] {
        let decls = parse_all(src);
        assert_eq!(decls.len(), next, "`{src}`: {decls:?}");
        match &decls[0] {
            Decl::Inductive { ctors, .. } => {
                let last = ctors.last().expect("constructors");
                assert!(
                    last.binders.iter().all(|b| b.name == "n"),
                    "`{src}`: {:?}",
                    last.binders
                );
            }
            other => panic!("expected Inductive, got {other:?}"),
        }
    }
}

#[test]
fn words_of_the_next_line_are_not_binders_or_arguments() {
    // `private`, `universe`, ... must not be swallowed by the block above
    // them: the declaration ends, and the next `parse_decl` reads the
    // modified declaration (or reports the stray word it does not read).
    for src in [
        "inductive C where\n  | red\n  | green\nprivate def foo : Nat := 1",
        "inductive C where\n  | red\n  | green\nuniverse u",
        "inductive C : Type | a : C\nprivate def foo : Nat := 1",
        "structure S (α : Type)\nprivate def foo : Nat := 1",
        "structure S : Type\nprivate def foo : Nat := 1",
        "structure S extends A\nprivate def foo : Nat := 1",
        "structure S where\n  x : Nat\nprivate def foo : Nat := 1",
        "structure S where\n  x : Nat\nderiving instance Repr for S",
        "class C where\n  (x : Nat)\nnoncomputable def foo : Nat := 1",
        "class abbrev C := A, B\nnoncomputable def foo : Nat := 1",
    ] {
        let tokens = Lexer::new(src).tokenize();
        let mut parser = Parser::new(tokens);
        let first = match parser.parse_decl() {
            Ok(d) => d.value,
            Err(e) => panic!("`{src}`: the block must parse, got {e}"),
        };
        let debug = format!("{first:?}");
        for word in ["private", "universe", "noncomputable", "instance"] {
            assert!(!debug.contains(word), "`{src}` swallowed `{word}`: {debug}");
        }
        // A modifier (`private`, `noncomputable`) now starts the next command (Lean's
        // `declModifiers`, GK-M05); `universe` is a command the parser reads (Lean's
        // `universe`); `deriving instance` is still a command the parser does not read.
        let next = parser.parse_decl();
        if src.contains("\nuniverse u") {
            assert!(
                matches!(next.as_ref().map(|d| &d.value), Ok(Decl::Universe { .. })),
                "`{src}`: the next command is `universe u`: {next:?}"
            );
        } else if src.contains("\nprivate def") || src.contains("\nnoncomputable def") {
            match next {
                Ok(d) => assert!(
                    format!("{:?}", d.value).contains("foo"),
                    "`{src}`: the next command is `foo`: {:?}",
                    d.value
                ),
                Err(e) => panic!("`{src}`: the modified definition must parse, got {e}"),
            }
        } else {
            assert!(
                next.is_err(),
                "`{src}`: the stray word must be left for the next command"
            );
        }
    }
}

#[test]
fn continuation_lines_that_are_indented_further_still_belong_to_the_item() {
    let src = "inductive T (α : Type)\n    (β : Type) : Type where\n  | node (l : T α β)\n      (r : T α β) :\n      T α β\n  | leaf";
    match parse_full(src) {
        Decl::Inductive { params, ctors, .. } => {
            assert_eq!(params.len(), 2);
            assert_eq!(ctors[0].binders.len(), 2);
            assert!(ctors[0].ty.is_some());
            assert_eq!(ctors[1].name, "leaf");
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn unbracketed_field_has_one_name_and_binders() {
    // Lean 4: an unbracketed field has one name; the words after it are
    // binders. In brackets, all the names are fields.
    match parse_full("structure S where\n  f x y : Nat\n  (a b : Nat)") {
        Decl::Structure { fields, .. } => {
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].names, ["f"]);
            let binders: Vec<_> = fields[0].binders.iter().map(|b| b.name.as_str()).collect();
            assert_eq!(binders, ["x", "y"]);
            assert_eq!(fields[1].names, ["a", "b"]);
            assert!(fields[1].binders.is_empty());
        }
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn round_trip_keeps_field_groups_and_keyword_named_fields() {
    for src in [
        "structure S where (a b : Nat) (c : Nat)",
        "structure S where\n  f x y : Nat",
        "structure S where (deriving x : Nat) (example : Nat) (abbrev y : Nat)",
        "structure S where (private a b : Nat := 0)",
        "inductive T (α : Type) {{n : Nat}} [Foo α] where | c {{m : Nat}} (x : α := 3) | d (_ : Nat)\nderiving Repr",
        "class inductive C (α : Type) : Prop where | mk [Foo α] : C α\nderiving Repr",
        "structure S.{u} (α : Type u) where\n  protected mk ::\n  [inst : Foo α]",
        "alias ⟨_, of_iff⟩ := foo_iff",
    ] {
        assert_round_trip(src);
    }
}

#[test]
fn formatter_keeps_every_part_of_block_declarations() {
    // `oxilake fmt` rewrites files with `formatter_adv::format_module`; the
    // block declarations must come out with all their parts.
    let src = "structure S.{u} (α : Type u) [Foo α] : Type u extends toA : A α where\n  private mk ::\n  (x y : α)\n  {z : Nat}\n  f n : n = n := sorry\nderiving Repr\n\n\
               class C (α : Type) extends B α where\n  op : α -> α\n\n\
               class inductive K : Prop where\n  | protected mk (h : True) : K\n\n\
               inductive T (α : Type) where\n  | leaf\n  | node (l r : T α)\nderiving Repr\n\n\
               class abbrev Both (α : Type) := Foo α, Bar α\n\n\
               alias foo := bar\n\n\
               alias ⟨mp, _⟩ := baz";
    let decls = {
        let tokens = Lexer::new(src).tokenize();
        let mut parser = Parser::new(tokens);
        let mut out = Vec::new();
        while !parser.is_eof() {
            match parser.parse_decl() {
                Ok(d) => out.push(d),
                Err(e) => panic!("`{src}` must parse, got {e}"),
            }
        }
        out
    };
    let formatted = crate::formatter_adv::format_module(&decls);
    assert!(!formatted.contains("unsupported"), "{formatted}");
    let again = parse_all(&formatted);
    let before: Vec<String> = decls
        .iter()
        .map(|d| strip_spans(&format!("{:?}", d.value)))
        .collect();
    let after: Vec<String> = again
        .iter()
        .map(|d| strip_spans(&format!("{d:?}")))
        .collect();
    assert_eq!(before, after, "formatted as:\n{formatted}");
}

// ----------------------------------------------------------------- alias

#[test]
fn alias_single() {
    match parse_full("alias foo_comm := Foo.comm") {
        Decl::Alias { names, target } => {
            assert_eq!(names, AliasNames::Single("foo_comm".to_string()));
            assert_eq!(target, "Foo.comm");
        }
        other => panic!("expected Alias, got {other:?}"),
    }
}

#[test]
fn alias_iff() {
    match parse_full("alias ⟨of_lt, _⟩ := lt_iff") {
        Decl::Alias { names, target } => {
            assert_eq!(
                names,
                AliasNames::Iff {
                    mp: Some("of_lt".to_string()),
                    mpr: None
                }
            );
            assert_eq!(names.introduced(), ["of_lt"]);
            assert_eq!(target, "lt_iff");
        }
        other => panic!("expected Alias, got {other:?}"),
    }
}

// ----------------------- contextual keywords stay identifiers elsewhere

#[test]
fn alias_as_identifier_in_expressions_binders_and_names() {
    for src in [
        "def alias : Nat := 0",
        "theorem t : alias = alias := sorry",
        "theorem t : forall (alias : Nat), alias = alias := sorry",
        "def d : Nat := f alias x",
        "def d : Nat := alias",
    ] {
        parse_full(src);
    }
    // On a new line inside a value, `alias` not followed by `name :=` /
    // `⟨` continues the expression.
    let decls = parse_all("def d : Nat :=\n  f\nalias x");
    assert_eq!(decls.len(), 1);
}

#[test]
fn alias_at_line_start_after_a_declaration_is_a_new_declaration() {
    let decls = parse_all("def d : Nat := 0\nalias e := d");
    assert_eq!(decls.len(), 2);
    assert!(matches!(decls[1], Decl::Alias { .. }));
}

#[test]
fn deriving_and_extends_as_identifiers() {
    for src in [
        "def deriving : Nat := 0",
        "def extends : Nat := 0",
        // In term position `deriving` is the keyword of Lean it is (`optDeriving` after a body):
        // no term starts with it, so only `extends` is read as an argument there.
        "theorem t : forall (deriving extends : Nat), extends = extends := sorry",
        "def d : Nat := f extends",
        "structure S where (extends : Nat) (deriving : Nat)",
    ] {
        parse_full(src);
    }
}

// ------------------------------------------------------------ round trip

#[test]
fn round_trip_block_declarations() {
    for src in [
        "structure Point where x : Nat y : Nat",
        "structure Prod.{u, v} (α : Type u) {β : Type v} [Inhabited α] : Type (max u v) extends Foo α, toBar : Bar α β where mk' :: (fst : α) (snd : β)",
        "structure S (n : Nat) where\n  private mk ::\n  f (x : Nat) : x = n\n  g : Nat := 0\n  protected h {m : Nat} : m = m",
        "structure S where (a b : Nat) {c : Nat} [inst : Foo c] (e := 3)",
        "structure P where x : Nat\nderiving Repr, DecidableEq",
        "structure Unit' : Type",
        "structure WithLp (p : Nat) (V : Type) where toLp (p) {V} :: ofLp : V",
        "structure S.{u} where x : Sort u",
        "structure S {x} [Foo x] where",
        "class Foo (α : Type) extends Bar α, Baz α where op : α -> α",
        "class inductive Good : Nat -> Prop where | zero : Good 0",
        "class abbrev Both (α : Type) : Type := Foo α, Bar α",
        "inductive B : Type | t : B | f : B",
        "inductive Tree (α : Type) where\n  | leaf\n  | node (l r : Tree α) (a : α)\n  deriving Repr",
        "inductive K where | protected opaque : K | private star : K",
        "alias foo_comm := Foo.comm",
        "alias ⟨of_lt, _⟩ := lt_iff",
    ] {
        assert_round_trip(src);
    }
}
