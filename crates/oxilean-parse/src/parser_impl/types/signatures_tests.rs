//! Tests for declaration signatures (`theorem`, `lemma`, `def`, `abbrev`,
//! `opaque`, `axiom`, `example`, `instance`): names, `.{u}` universe
//! parameters, every binder form, the binder parser of terms, contextual
//! keywords, and pretty-printer round trips of every head form.

use super::*;
use crate::lexer::Lexer;
use crate::prettyprint::{print_decl_with_config, PrettyConfig};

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

/// Printer configuration of the round trips (universe levels shown).
fn config() -> PrettyConfig {
    PrettyConfig::new().with_show_universes(true)
}

/// Parse, print, parse again: same AST (modulo spans), stable printing.
/// Returns the printed text.
fn assert_round_trip(src: &str) -> String {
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
    printed
}

/// `(name, kind, typed)` of each binder.
fn shape(binders: &[Binder]) -> Vec<(String, BinderKind, bool)> {
    binders
        .iter()
        .map(|b| (b.name.clone(), b.info.clone(), b.ty.is_some()))
        .collect()
}

/// The written type of a binder.
fn binder_type(binder: &Binder) -> &SurfaceExpr {
    match &binder.ty {
        Some(ty) => &ty.value,
        None => panic!("binder `{}` has no type", binder.name),
    }
}

fn var(name: &str) -> SurfaceExpr {
    SurfaceExpr::Var(name.to_string())
}

// ------------------------------------------------------------- theorem

#[test]
fn theorem_head_keeps_every_binder_as_written() {
    let src = "theorem foo.{u} {α : Type u} [Monoid α] (x : α) : x * 1 = x := sorry";
    match parse_full(src) {
        Decl::Theorem {
            name,
            univ_params,
            binders,
            ty,
            ..
        } => {
            assert_eq!(name, "foo");
            assert_eq!(univ_params, ["u"]);
            assert_eq!(
                shape(&binders),
                [
                    ("α".to_string(), BinderKind::Implicit, true),
                    ("_".to_string(), BinderKind::Instance, true),
                    ("x".to_string(), BinderKind::Default, true),
                ]
            );
            match binder_type(&binders[1]) {
                SurfaceExpr::App(f, a) => {
                    assert_eq!(f.value, var("Monoid"));
                    assert_eq!(a.value, var("α"));
                }
                other => panic!("expected `Monoid α`, got {other:?}"),
            }
            // The written type is the type after the colon, not a Pi.
            assert!(matches!(ty.value, SurfaceExpr::App(_, _)));
        }
        other => panic!("expected Theorem, got {other:?}"),
    }
}

#[test]
fn lemma_and_theorem_share_the_grammar() {
    for kw in ["theorem", "lemma"] {
        let src = format!("{kw} t (n : Nat) {{m : Nat}} : n = m := sorry");
        match parse_full(&src) {
            Decl::Theorem { binders, .. } => assert_eq!(binders.len(), 2, "`{src}`"),
            other => panic!("expected Theorem, got {other:?}"),
        }
    }
}

#[test]
fn every_binder_form_is_read() {
    let src = "theorem t (x y : A) (n : Nat := 5) (h : p := by simp) {a b} {c : C} \u{2983}d : D\u{2984} {{e : E}} [C a] [inst : D b] z _ : True := sorry";
    match parse_full(src) {
        Decl::Theorem { binders, .. } => {
            assert_eq!(
                shape(&binders),
                [
                    ("x".to_string(), BinderKind::Default, true),
                    ("y".to_string(), BinderKind::Default, true),
                    ("n".to_string(), BinderKind::Default, true),
                    ("h".to_string(), BinderKind::Default, true),
                    ("a".to_string(), BinderKind::Implicit, false),
                    ("b".to_string(), BinderKind::Implicit, false),
                    ("c".to_string(), BinderKind::Implicit, true),
                    ("d".to_string(), BinderKind::StrictImplicit, true),
                    ("e".to_string(), BinderKind::StrictImplicit, true),
                    ("_".to_string(), BinderKind::Instance, true),
                    ("inst".to_string(), BinderKind::Instance, true),
                    ("z".to_string(), BinderKind::Default, false),
                    ("_".to_string(), BinderKind::Default, false),
                ]
            );
            // A default value is kept as `optParam T v`, as in Lean 4.
            match binder_type(&binders[2]) {
                SurfaceExpr::App(head, default) => {
                    assert_eq!(default.value, SurfaceExpr::Lit(Literal::Nat(5)));
                    match &head.value {
                        SurfaceExpr::App(opt, ty) => {
                            assert_eq!(opt.value, var("optParam"));
                            assert_eq!(ty.value, var("Nat"));
                        }
                        other => panic!("expected `optParam Nat`, got {other:?}"),
                    }
                }
                other => panic!("expected `optParam Nat 5`, got {other:?}"),
            }
        }
        other => panic!("expected Theorem, got {other:?}"),
    }
}

#[test]
fn theorem_and_axiom_require_a_type() {
    assert_rejected("theorem t (x : A) := sorry");
    assert_rejected("lemma t x := sorry");
    assert_rejected("axiom a (x : A)");
    assert_rejected("opaque o (x : A) := sorry");
    assert_rejected("instance (x : A) := sorry");
    assert_rejected("instance foo [C] := sorry");
}

#[test]
fn unclosed_binder_groups_are_rejected() {
    assert_rejected("theorem t (x : A : B := sorry");
    assert_rejected("theorem t \u{2983}x : A} : B := sorry");
    assert_rejected("theorem t [C : B := sorry");
}

// ----------------------------------------------------------------- names

#[test]
fn names_may_be_dotted_rooted_and_quoted() {
    for (src, expected) in [
        ("theorem Foo.bar.baz : True := sorry", "Foo.bar.baz"),
        ("theorem _root_.Foo.bar : True := sorry", "_root_.Foo.bar"),
        ("theorem \u{ab}exists\u{bb} : True := sorry", "exists"),
        ("theorem Foo.\u{ab}a b\u{bb} : True := sorry", "Foo.a b"),
        (
            "theorem Foo.\u{ab}a.b\u{bb}.c : True := sorry",
            "Foo.\u{ab}a.b\u{bb}.c",
        ),
        // A keyword written as a word is a name component after a dot.
        ("theorem Monic.def : True := sorry", "Monic.def"),
        ("theorem Prop.forall : True := sorry", "Prop.forall"),
        ("theorem Tendsto.if : True := sorry", "Tendsto.if"),
        ("theorem IsTerminal.from : True := sorry", "IsTerminal.from"),
        ("def Foo.bar.{u, v} : Sort u := sorry", "Foo.bar"),
        ("instance Foo.instBar : Bar := sorry", "Foo.instBar"),
    ] {
        assert_eq!(parse_full(src).name(), Some(expected), "`{src}`");
    }
    // A keyword written as a symbol is not a name component, and a keyword
    // alone is not a name.
    assert_rejected("theorem Foo.\u{2200} : True := sorry");
    assert_rejected("theorem Prop : True := sorry");
}

#[test]
fn quoted_and_keyword_names_print_back() {
    for src in [
        "theorem \u{ab}exists\u{bb} : True := sorry",
        "theorem Foo.\u{ab}a b\u{bb} (x : Nat) : True := sorry",
        "theorem Foo.\u{ab}a.b\u{bb}.c : True := sorry",
        "theorem Monic.def : True := sorry",
        "theorem Prop.forall (p : Prop) : True := sorry",
        "theorem _root_.Foo.bar : True := sorry",
    ] {
        assert_round_trip(src);
    }
}

// --------------------------------------------------- universe parameters

#[test]
fn universe_parameters_follow_the_name_with_a_dot() {
    match parse_full("axiom A.{u, v} (α : Sort u) : Sort v") {
        Decl::Axiom {
            univ_params,
            binders,
            ..
        } => {
            assert_eq!(univ_params, ["u", "v"]);
            assert_eq!(binders.len(), 1);
        }
        other => panic!("expected Axiom, got {other:?}"),
    }
}

#[test]
fn braces_after_the_name_are_binders() {
    // Mathlib writes untyped implicit binders right after the name.
    for src in [
        "theorem t {f} : f = f := sorry",
        "theorem t {n} {m} : n = m := sorry",
        "def d {u, v} : Nat := 0",
        "abbrev A {α} := α",
        "opaque o {α} : α",
        "instance foo {α} : C α := sorry",
    ] {
        let decl = parse_full(src);
        let binders = decl.signature_binders();
        assert!(!binders.is_empty(), "`{src}`");
        assert!(
            binders.iter().all(|b| b.info == BinderKind::Implicit),
            "`{src}`"
        );
        match &decl {
            Decl::Axiom { univ_params, .. }
            | Decl::Definition { univ_params, .. }
            | Decl::Theorem { univ_params, .. }
            | Decl::InstanceDecl { univ_params, .. } => {
                assert!(univ_params.is_empty(), "`{src}`")
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

// ------------------------------------------------- def, abbrev, opaque

#[test]
fn definition_without_a_type_keeps_its_binders() {
    match parse_full("def GradedMonoid (A : Nat -> Type) := sorry") {
        Decl::Definition { binders, ty, .. } => {
            assert_eq!(binders.len(), 1);
            assert!(ty.is_none());
        }
        other => panic!("expected Definition, got {other:?}"),
    }
    let decl = parse_full("abbrev Writer \u{3c9} := sorry");
    assert!(decl.is_abbrev());
    assert_eq!(decl.signature_binders().len(), 1);
}

#[test]
fn opaque_and_axiom_take_binders() {
    let decl = parse_full("opaque f (n : Nat) : Nat");
    assert!(decl.is_opaque());
    assert_eq!(decl.signature_binders().len(), 1);
    let decl = parse_full("opaque f [Inhabited α] (n : Nat) : α := default");
    assert!(decl.is_opaque());
    assert_eq!(decl.signature_binders().len(), 2);
}

// ---------------------------------------------------------------- example

#[test]
fn example_takes_binders() {
    for (src, n) in [
        ("example (x : Nat) : x = x := rfl", 1),
        (
            "example {\u{3b1}} [Monoid \u{3b1}] (x : \u{3b1}) : x = x := rfl",
            3,
        ),
        ("example x : x = x := rfl", 1),
        ("example \u{2983}x : Nat\u{2984} : x = x := rfl", 1),
        ("example : True := trivial", 0),
    ] {
        let decl = parse_full(src);
        assert!(decl.is_example(), "`{src}`");
        assert_eq!(decl.signature_binders().len(), n, "`{src}`");
    }
}

#[test]
fn example_after_a_value_on_the_next_line_starts_a_declaration() {
    let decls = parse_all("def a := f\nexample (x : Nat) : x = x := rfl\ndef b := g");
    assert_eq!(decls.len(), 3);
    assert!(decls[1].is_example());
}

#[test]
fn example_and_abbrev_stay_identifiers_around_binders() {
    // On the same line `example (x)` is an application, and it is not
    // followed by `:` / `:=` at the end of its binders anyway.
    let decl = parse_full("theorem t : f example (x) = example := sorry");
    assert!(matches!(decl, Decl::Theorem { .. }));
    // Binder names.
    match parse_full("theorem t (abbrev : Nat) (example : Nat) : abbrev = example := sorry") {
        Decl::Theorem { binders, .. } => {
            assert_eq!(binders[0].name, "abbrev");
            assert_eq!(binders[1].name, "example");
        }
        other => panic!("expected Theorem, got {other:?}"),
    }
    let decl = parse_full("def f (example : Nat) := example");
    assert_eq!(decl.signature_binders()[0].name, "example");
    // A value ending in `example` followed by a declaration.
    let decls = parse_all("def d := example\ntheorem t : True := trivial");
    assert_eq!(decls.len(), 2);
}

// ---------------------------------------------------------------- instance

#[test]
fn instance_signatures() {
    for (src, name, n) in [
        (
            "instance [Monoid \u{3b1}] : Inhabited \u{3b1} := sorry",
            None,
            1,
        ),
        ("instance foo (x : A) : C x := sorry", Some("foo"), 1),
        ("instance foo x : C x := sorry", Some("foo"), 1),
        ("instance Foo.bar [C] : D := sorry", Some("Foo.bar"), 1),
        (
            "instance {\u{3b1}} [C \u{3b1}] : D \u{3b1} where op := f",
            None,
            2,
        ),
        (
            "instance (priority := 100) foo.{u} [C] : D := sorry",
            Some("foo"),
            1,
        ),
        ("instance (priority := low) [C] : D := sorry", None, 1),
    ] {
        match parse_full(src) {
            Decl::InstanceDecl {
                name: got,
                binders,
                class_name,
                ..
            } => {
                assert_eq!(got.as_deref(), name, "`{src}`");
                assert_eq!(binders.len(), n, "`{src}`");
                assert_ne!(class_name, "_", "`{src}`");
            }
            other => panic!("expected InstanceDecl, got {other:?}"),
        }
    }
}

// --------------------------------------------------------------- terms

#[test]
fn term_binders_read_anonymous_instance_binders() {
    let decl = parse_full("theorem t : forall [Monoid \u{3b1}] (x : \u{3b1}), x = x := sorry");
    match decl {
        Decl::Theorem { ty, .. } => match ty.value {
            SurfaceExpr::Pi(binders, _) => {
                assert_eq!(
                    shape(&binders),
                    [
                        ("_".to_string(), BinderKind::Instance, true),
                        ("x".to_string(), BinderKind::Default, true),
                    ]
                );
            }
            other => panic!("expected Pi, got {other:?}"),
        },
        other => panic!("expected Theorem, got {other:?}"),
    }
    let decl = parse_full("def f := fun [Monoid \u{3b1}] \u{2983}x : \u{3b1}\u{2984} -> x");
    match decl {
        Decl::Definition { val, .. } => match val.value {
            SurfaceExpr::Lam(binders, _) => {
                assert_eq!(binders[0].info, BinderKind::Instance);
                assert_eq!(binders[0].name, "_");
                assert_eq!(binders[1].info, BinderKind::StrictImplicit);
            }
            other => panic!("expected Lam, got {other:?}"),
        },
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn variable_reads_anonymous_instance_binders() {
    match parse_full("variable {\u{3b1} : Type} [Monoid \u{3b1}] [inst : Group \u{3b2}]") {
        Decl::Variable { binders } => assert_eq!(
            shape(&binders),
            [
                ("\u{3b1}".to_string(), BinderKind::Implicit, true),
                ("_".to_string(), BinderKind::Instance, true),
                ("inst".to_string(), BinderKind::Instance, true),
            ]
        ),
        other => panic!("expected Variable, got {other:?}"),
    }
}

// ------------------------------------------------------- folded forms

#[test]
fn full_type_and_value_fold_the_binders() {
    let decl = parse_full("theorem t (n : Nat) {m} : n = m := h");
    match decl.full_type().map(|t| t.value) {
        Some(SurfaceExpr::Pi(binders, _)) => {
            assert_eq!(binders.len(), 2);
            // An untyped binder gets a hole as its type.
            assert_eq!(binder_type(&binders[1]), &SurfaceExpr::Hole);
        }
        other => panic!("expected Pi, got {other:?}"),
    }
    match decl.full_value().map(|v| v.value) {
        Some(SurfaceExpr::Lam(binders, body)) => {
            assert_eq!(binders.len(), 2);
            assert_eq!(body.value, var("h"));
        }
        other => panic!("expected Lam, got {other:?}"),
    }
    let decl = parse_full("theorem t : True := h");
    assert_eq!(decl.full_value().map(|v| v.value), Some(var("h")));
}

// ------------------------------------------------------------ round trip

#[test]
fn printed_signature_is_lean_syntax() {
    let printed = assert_round_trip(
        "theorem foo.{u} {\u{3b1} : Type u} [Monoid \u{3b1}] (x : \u{3b1}) : Eq x x := v",
    );
    assert_eq!(
        printed,
        "theorem foo.{u} {\u{3b1} : Type u} [Monoid \u{3b1}] (x : \u{3b1}) : Eq x x := v"
    );
    let printed = assert_round_trip("def f (n : Nat := 5) (h : p := q) : Nat := n");
    assert_eq!(
        printed,
        "definition f (n : Nat := 5) (h : p := q) : Nat := n"
    );
}

#[test]
fn round_trip_every_head_form() {
    for src in [
        "theorem foo.{u} {\u{3b1} : Type u} [Monoid \u{3b1}] (x : \u{3b1}) : Eq x x := v",
        "theorem t (x y : A) (n : Nat := 5) {a b} {c : C} \u{2983}d : D\u{2984} {{e : E}} [C a] [inst : D b] z _ : True := sorry",
        "theorem Foo.bar.baz {f} : Eq f f := sorry",
        "theorem _root_.Foo.bar (x : A) : P x := sorry",
        "def GradedMonoid (A : Nat -> Type) := sorry",
        "def d.{u, v} {\u{3b1} : Sort u} (x : \u{3b1}) : \u{3b1} := x",
        "abbrev Writer \u{3c9} := sorry",
        "abbrev Foo.{u} [Monoid \u{3b1}] : Sort u := sorry",
        "opaque f (n : Nat) : Nat",
        "opaque f [Inhabited \u{3b1}] (n : Nat) : \u{3b1} := default",
        "axiom em (p : Prop) : Or p (Not p)",
        "axiom A.{u, v} (\u{3b1} : Sort u) : Sort v",
        "example (x : Nat) : Eq x x := rfl",
        "example x : Eq x x := rfl",
        "example {\u{3b1}} [Monoid \u{3b1}] := sorry",
        "instance [Monoid \u{3b1}] : Inhabited \u{3b1} := sorry",
        "instance foo (x : A) : C x := sorry",
        "instance (priority := 100) foo.{u} [C] : D := sorry",
        "instance (priority := low) {\u{3b1}} [C \u{3b1}] : D \u{3b1} := sorry",
        "instance {\u{3b1}} [C \u{3b1}] : D \u{3b1} where op := f",
        "variable {\u{3b1} : Type} [Monoid \u{3b1}] (x : \u{3b1})",
    ] {
        assert_round_trip(src);
    }
}

#[test]
fn keyword_led_names_of_instances_and_aliases() {
    match parse_full("instance (priority := 100) Prop.countable (p : Prop) : Countable p := sorry")
    {
        Decl::InstanceDecl { name, binders, .. } => {
            assert_eq!(name.as_deref(), Some("Prop.countable"));
            assert_eq!(binders.len(), 1);
        }
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
    assert_eq!(
        parse_full("instance Type.adhesive : Adhesive (Type u) := sorry").name(),
        Some("Type.adhesive")
    );
    match parse_full("alias Prop.exists_iff := Prop.exists") {
        Decl::Alias { target, .. } => assert_eq!(target, "Prop.exists"),
        other => panic!("expected Alias, got {other:?}"),
    }
    // A keyword alone is still not an instance name.
    match parse_full("instance : Countable Prop := sorry") {
        Decl::InstanceDecl { name, .. } => assert!(name.is_none()),
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
    assert_round_trip("instance Prop.countable (p : Prop) : Countable p := sorry");
    assert_round_trip("alias Prop.exists_iff := Prop.exists");
}

#[test]
fn untyped_binder_with_a_default() {
    match parse_full("theorem t (p : A) (h := f p) (a b := 0) : P h := sorry") {
        Decl::Theorem { binders, .. } => {
            assert_eq!(binders.len(), 4);
            for binder in &binders[1..] {
                match binder_type(binder) {
                    SurfaceExpr::App(head, _) => match &head.value {
                        SurfaceExpr::App(opt, ty) => {
                            assert_eq!(opt.value, var("optParam"));
                            assert_eq!(ty.value, SurfaceExpr::Hole);
                        }
                        other => panic!("expected `optParam _`, got {other:?}"),
                    },
                    other => panic!("expected `optParam _ v`, got {other:?}"),
                }
            }
        }
        other => panic!("expected Theorem, got {other:?}"),
    }
    assert_round_trip("theorem t (p : A) (h := f p) : P h := sorry");
}

#[test]
fn round_trip_term_binders_of_every_kind() {
    // A Pi prints as an arrow only over one explicit `_` binder; an
    // anonymous instance binder keeps its brackets in terms as in heads.
    let printed = assert_round_trip("theorem t : \u{2200} [Monoid \u{3b1}], P := sorry");
    assert!(printed.contains("[Monoid \u{3b1}]"), "{printed}");
    for src in [
        "theorem t : \u{2200} {_ : A}, P := sorry",
        "theorem t : \u{2200} \u{2983}x y : A\u{2984}, P x y := sorry",
        "theorem t : \u{2200} (x : A) [C x], P x := sorry",
        "theorem t : A -> B := sorry",
    ] {
        assert_round_trip(src);
    }
    // The printer writes `fun … =>` while `parse_lambda` reads `fun … ->`
    // (a mismatch older than this work); the binders are read back from the
    // printed text with the arrow the parser takes.
    for (src, expected) in [
        (
            "def f := fun [C a] x -> x",
            "definition f := fun [C a] (x) => x",
        ),
        (
            "def f := fun (n : Nat := 0) -> n",
            "definition f := fun (n : Nat := 0) => n",
        ),
    ] {
        let first = parse_full(src);
        let printed = print_decl_with_config(&first, config());
        assert_eq!(printed, expected);
        let second = parse_full(&printed.replace(" => ", " -> "));
        assert_eq!(
            strip_spans(&format!("{first:?}")),
            strip_spans(&format!("{second:?}"))
        );
    }
}

#[test]
fn quoted_identifiers_in_terms_round_trip() {
    let printed = assert_round_trip("theorem t (x : \u{ab}Type\u{bb}) : P x := s");
    assert!(printed.contains("(x : \u{ab}Type\u{bb})"), "{printed}");
    assert_round_trip("theorem t (x : Foo.\u{ab}a b\u{bb}) : P x := s");
    assert_round_trip("theorem \u{ab}a b\u{bb} (x : A) : P x := s");
}

#[test]
fn formatter_quotes_names_and_keeps_anonymous_instances() {
    let decl = parse_full("theorem \u{ab}a b\u{bb} [Monoid \u{3b1}] (x : A) : P x := s");
    let formatted = crate::formatter_adv::format_decl(&decl);
    assert!(
        formatted.starts_with("theorem \u{ab}a b\u{bb} [Monoid \u{3b1}] (x : A)"),
        "{formatted}"
    );
    let decl = parse_full("theorem t (x : \u{ab}Type\u{bb}) : P x := s");
    let formatted = crate::formatter_adv::format_decl(&decl);
    assert!(formatted.contains("(x : \u{ab}Type\u{bb})"), "{formatted}");
    let decl = parse_full("def f := fun [C a] x -> x");
    let formatted = crate::formatter_adv::format_decl(&decl);
    assert!(formatted.contains("fun [C a] (x)"), "{formatted}");
}
