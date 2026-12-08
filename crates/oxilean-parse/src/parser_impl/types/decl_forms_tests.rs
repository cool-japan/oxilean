//! Tests for the `abbrev`, `opaque`, `example` and `instance` declaration
//! forms, including pretty-printer round trips.

use super::*;
use crate::lexer::Lexer;
use crate::prettyprint::{print_decl, print_decl_with_config, PrettyConfig};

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

/// Require that `src` is rejected by `parse_decl`.
fn assert_rejected(src: &str) {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    if let Ok(d) = parser.parse_decl() {
        panic!("`{src}` must be rejected, got {:?}", d.value);
    }
}

/// Head constant of an expression after stripping Pi binders and arguments.
fn head(expr: &SurfaceExpr) -> String {
    super::decl_forms::instance_class_name(expr)
}

/// Remove every `span: Span { .. }` from a Debug rendering so that two ASTs
/// can be compared independently of source positions.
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

/// Printer configuration for round trips: the default configuration hides
/// universe levels (`Sort u` prints as `Sort`), which is display-only.
fn round_trip_config() -> PrettyConfig {
    PrettyConfig::new().with_show_universes(true)
}

/// Parse `src`, print it, parse the printed text again and require the same
/// AST (modulo spans) and a stable printed form.
fn assert_round_trip(src: &str) {
    let first = parse_full(src);
    let printed = print_decl_with_config(&first, round_trip_config());
    let second = parse_full(&printed);
    assert_eq!(
        strip_spans(&format!("{first:?}")),
        strip_spans(&format!("{second:?}")),
        "round trip changed the AST of `{src}` (printed as `{printed}`)"
    );
    assert_eq!(
        printed,
        print_decl_with_config(&second, round_trip_config()),
        "printing is not stable"
    );
}

// ---------------------------------------------------------------- abbrev

#[test]
fn abbrev_with_type() {
    match parse_full("abbrev Foo : forall (n : Nat), Type := sorry") {
        Decl::Definition {
            name,
            univ_params,
            ty,
            val,
            attrs,
            ..
        } => {
            assert_eq!(name, "Foo");
            assert!(univ_params.is_empty());
            let ty = ty.expect("type annotation");
            assert!(matches!(ty.value, SurfaceExpr::Pi(_, _)));
            assert_eq!(val.value, SurfaceExpr::Var("sorry".to_string()));
            assert_eq!(attrs, vec![AttributeKind::Reducible]);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn abbrev_without_type() {
    let decl = parse_full("abbrev N := Nat");
    assert!(decl.is_abbrev());
    match decl {
        Decl::Definition { name, ty, val, .. } => {
            assert_eq!(name, "N");
            assert!(ty.is_none());
            assert_eq!(val.value, SurfaceExpr::Var("Nat".to_string()));
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn abbrev_with_universe_params() {
    match parse_full("abbrev Foo.{u} : Sort u := sorry") {
        Decl::Definition {
            name,
            univ_params,
            attrs,
            ..
        } => {
            assert_eq!(name, "Foo");
            assert_eq!(univ_params, vec!["u".to_string()]);
            assert_eq!(attrs, vec![AttributeKind::Reducible]);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn abbrev_without_assign_is_rejected() {
    assert_rejected("abbrev Foo : Nat");
    assert_rejected("abbrev Foo");
}

// ---------------------------------------------------------------- opaque

#[test]
fn opaque_without_value_is_an_axiom() {
    let decl = parse_full("opaque f : Nat -> Nat");
    assert!(decl.is_opaque());
    match decl {
        Decl::Axiom {
            name, ty, attrs, ..
        } => {
            assert_eq!(name, "f");
            assert!(matches!(ty.value, SurfaceExpr::Pi(_, _)));
            assert_eq!(attrs, vec![AttributeKind::Custom(OPAQUE_ATTR.to_string())]);
        }
        other => panic!("expected Axiom, got {other:?}"),
    }
}

#[test]
fn opaque_with_value_is_a_definition() {
    let decl = parse_full("opaque f : Nat -> Nat := sorry");
    assert!(decl.is_opaque());
    assert!(!decl.is_abbrev());
    match decl {
        Decl::Definition {
            name, ty, attrs, ..
        } => {
            assert_eq!(name, "f");
            assert!(ty.is_some());
            assert_eq!(attrs, vec![AttributeKind::Custom(OPAQUE_ATTR.to_string())]);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn opaque_with_universe_params() {
    match parse_full("opaque f.{u} : Sort u") {
        Decl::Axiom { univ_params, .. } => assert_eq!(univ_params, vec!["u".to_string()]),
        other => panic!("expected Axiom, got {other:?}"),
    }
}

#[test]
fn opaque_without_type_is_rejected() {
    assert_rejected("opaque f");
    assert_rejected("opaque f := sorry");
}

// --------------------------------------------------------------- example

#[test]
fn example_with_type() {
    let decl = parse_full("example : forall (n : Nat), n = n := sorry");
    assert!(decl.is_example());
    match decl {
        Decl::Definition {
            name, ty, attrs, ..
        } => {
            assert_eq!(name, format!("{EXAMPLE_NAME_PREFIX}1"));
            assert!(matches!(ty.map(|t| t.value), Some(SurfaceExpr::Pi(_, _))));
            assert_eq!(attrs, vec![AttributeKind::Custom(EXAMPLE_ATTR.to_string())]);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn example_without_type() {
    match parse_full("example := sorry") {
        Decl::Definition { ty, val, .. } => {
            assert!(ty.is_none());
            assert_eq!(val.value, SurfaceExpr::Var("sorry".to_string()));
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn examples_in_one_file_get_distinct_names() {
    let decls = parse_all("example : Nat := 0\nexample : Nat := sorry\nexample := 1");
    let names: Vec<_> = decls.iter().map(|d| d.name().map(str::to_string)).collect();
    assert_eq!(
        names,
        vec![
            Some("_example_1".to_string()),
            Some("_example_2".to_string()),
            Some("_example_3".to_string())
        ]
    );
    assert!(decls.iter().all(Decl::is_example));
}

#[test]
fn example_without_assign_is_rejected() {
    assert_rejected("example : Nat");
}

// -------------------------------------------------------------- instance

/// Destructured `Decl::InstanceDecl`.
struct Inst {
    name: Option<String>,
    univ_params: Vec<String>,
    binders: Vec<Binder>,
    priority: Option<SurfaceExpr>,
    class_name: String,
    ty: SurfaceExpr,
    val: Option<SurfaceExpr>,
    defs: Vec<String>,
}

fn instance(src: &str) -> Inst {
    match parse_full(src) {
        Decl::InstanceDecl {
            name,
            univ_params,
            binders,
            priority,
            class_name,
            ty,
            val,
            defs,
        } => Inst {
            name,
            univ_params,
            binders,
            priority: priority.map(|p| p.value),
            class_name,
            ty: ty.value,
            val: val.map(|v| v.value),
            defs: defs.into_iter().map(|(n, _)| n).collect(),
        },
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
}

fn var(name: &str) -> SurfaceExpr {
    SurfaceExpr::Var(name.to_string())
}

#[test]
fn instance_anonymous_with_value() {
    let i = instance("instance : Inhabited Nat := sorry");
    assert!(i.name.is_none());
    assert_eq!(i.class_name, "Inhabited");
    assert_eq!(head(&i.ty), "Inhabited");
    match &i.ty {
        SurfaceExpr::App(f, a) => {
            assert_eq!(f.value, var("Inhabited"));
            assert_eq!(a.value, var("Nat"));
        }
        other => panic!("expected App, got {other:?}"),
    }
    assert_eq!(i.val, Some(var("sorry")));
    assert!(i.defs.is_empty());
    assert!(i.priority.is_none());
}

#[test]
fn instance_named_with_value() {
    let i = instance("instance instFoo : Foo Nat := sorry");
    assert_eq!(i.name.as_deref(), Some("instFoo"));
    assert_eq!(i.class_name, "Foo");
    assert_eq!(i.val, Some(var("sorry")));
}

#[test]
fn instance_type_starting_with_forall() {
    let i = instance("instance : forall (α : Type) (n : Nat), Monoid (Vec α n) := sorry");
    assert!(i.name.is_none());
    assert_eq!(i.class_name, "Monoid");
    assert!(matches!(i.ty, SurfaceExpr::Pi(_, _)));
}

#[test]
fn instance_class_without_arguments() {
    let i = instance("instance : Foo := sorry");
    assert_eq!(i.class_name, "Foo");
    assert_eq!(i.ty, var("Foo"));
}

#[test]
fn instance_class_with_several_arguments() {
    let i = instance("instance : Module R (Prod M N) := sorry");
    assert_eq!(i.class_name, "Module");
    // The type is `(Module R) (Prod M N)`.
    match &i.ty {
        SurfaceExpr::App(f, arg) => {
            match &f.value {
                SurfaceExpr::App(m, r) => {
                    assert_eq!(m.value, var("Module"));
                    assert_eq!(r.value, var("R"));
                }
                other => panic!("expected `Module R`, got {other:?}"),
            }
            assert_eq!(head(&arg.value), "Prod");
        }
        other => panic!("expected App, got {other:?}"),
    }
}

#[test]
fn instance_with_numeric_priority() {
    let i = instance("instance (priority := 100) foo : Bar a := sorry");
    assert_eq!(i.name.as_deref(), Some("foo"));
    assert_eq!(i.priority, Some(SurfaceExpr::Lit(Literal::Nat(100))));
    assert_eq!(i.class_name, "Bar");
}

#[test]
fn instance_with_symbolic_priority() {
    let i = instance("instance (priority := low) : Bar a := sorry");
    assert!(i.name.is_none());
    assert_eq!(i.priority, Some(var("low")));
    assert_eq!(i.class_name, "Bar");
}

#[test]
fn instance_with_universe_params() {
    let i = instance("instance foo.{u, v} : Bar (Sort u) (Sort v) := sorry");
    assert_eq!(i.name.as_deref(), Some("foo"));
    assert_eq!(i.univ_params, vec!["u".to_string(), "v".to_string()]);
    assert_eq!(i.class_name, "Bar");
}

#[test]
fn instance_class_head_is_dotted_or_placeholder() {
    let i = instance("instance : Module.Free R M := sorry");
    assert_eq!(i.class_name, "Module.Free");
    let i = instance("instance : (fun x -> x) Nat := sorry");
    assert_eq!(i.class_name, "_");
}

#[test]
fn instance_where_form_anonymous_and_named() {
    let i = instance("instance : Add Nat where add := fun a b -> a");
    assert!(i.name.is_none());
    assert_eq!(i.class_name, "Add");
    assert_eq!(i.defs, vec!["add".to_string()]);
    assert!(i.val.is_none());
    match &i.ty {
        SurfaceExpr::App(f, a) => {
            assert_eq!(f.value, var("Add"));
            assert_eq!(a.value, var("Nat"));
        }
        other => panic!("expected the full type `Add Nat`, got {other:?}"),
    }
    let i = instance("instance instAdd : Add Nat where add := fun a b -> a");
    assert_eq!(i.name.as_deref(), Some("instAdd"));
    assert_eq!(i.defs, vec!["add".to_string()]);
}

#[test]
fn instance_where_form_with_several_methods() {
    let i = instance("instance : Monoid Nat where\n  op := f x\n  one := e");
    assert_eq!(i.defs, vec!["op".to_string(), "one".to_string()]);
    // The flag is reset afterwards: `x := ...` is not special any more.
    let decls = parse_all("instance : Monoid Nat where op := f\ntheorem t : g x := sorry");
    assert_eq!(decls.len(), 2);
}

#[test]
fn instance_without_type_is_rejected() {
    assert_rejected("instance foo := sorry");
    assert_rejected("instance := sorry");
    assert_rejected("instance (priority := 100) := sorry");
}

// ----------------------------------------------------- position / context

#[test]
fn forms_after_an_attribute_prefix() {
    for src in [
        "@[simp] abbrev N := Nat",
        "@[simp] example : Nat := 0",
        "@[simp] opaque f : Nat",
        "@[simp] instance : Foo Nat := sorry",
    ] {
        match parse_full(src) {
            Decl::Attribute { attrs, decl } => {
                assert_eq!(attrs, vec!["simp".to_string()]);
                assert!(
                    matches!(
                        decl.value,
                        Decl::Definition { .. } | Decl::Axiom { .. } | Decl::InstanceDecl { .. }
                    ),
                    "`{src}`"
                );
            }
            other => panic!("expected Attribute, got {other:?}"),
        }
    }
}

#[test]
fn forms_inside_namespace_and_section() {
    let src = "namespace Foo\nabbrev N := Nat\nexample : N := 0\nopaque f : N\ninstance : Bar N := sorry\nend Foo";
    match parse_full(src) {
        Decl::Namespace { name, decls } => {
            assert_eq!(name, "Foo");
            assert_eq!(decls.len(), 4);
            assert!(decls[0].value.is_abbrev());
            assert!(decls[1].value.is_example());
            assert!(decls[2].value.is_opaque());
            assert!(matches!(decls[3].value, Decl::InstanceDecl { .. }));
        }
        other => panic!("expected Namespace, got {other:?}"),
    }
    let src = "section S\nexample := sorry\nabbrev M := Nat\nend S";
    match parse_full(src) {
        Decl::SectionDecl { decls, .. } => assert_eq!(decls.len(), 2),
        other => panic!("expected SectionDecl, got {other:?}"),
    }
}

#[test]
fn a_following_line_is_not_swallowed_by_the_previous_body() {
    let decls = parse_all(
        "def a := f\nexample : Nat := g\nabbrev N := h\ndef T := Type\nexample : T := sorry\nopaque o : Nat\ninstance : Foo := x",
    );
    assert_eq!(decls.len(), 7);
    match &decls[0] {
        Decl::Definition { val, .. } => assert_eq!(val.value, var("f")),
        other => panic!("expected Definition, got {other:?}"),
    }
    match &decls[3] {
        Decl::Definition { val, .. } => {
            assert_eq!(val.value, SurfaceExpr::Sort(SortKind::Type))
        }
        other => panic!("expected Definition, got {other:?}"),
    }
    assert!(decls[4].is_example());
    assert_eq!(decls[4].name(), Some("_example_2"));
}

#[test]
fn structure_fields_stop_before_contextual_decls() {
    let decls =
        parse_all("structure P where\n  x : Nat\n  y : Nat\nabbrev Q := P\nexample : Nat := 0");
    assert_eq!(decls.len(), 3);
    match &decls[0] {
        Decl::Structure { fields, .. } => assert_eq!(fields.len(), 2),
        other => panic!("expected Structure, got {other:?}"),
    }
}

#[test]
fn stray_token_after_a_complete_declaration_is_left_unconsumed() {
    for src in [
        "abbrev N := Nat )",
        "example : Nat := 0 )",
        "opaque f : Nat )",
        "opaque f : Nat := sorry )",
        "instance : Foo Nat := sorry )",
        "instance (priority := 10) : Foo Nat := sorry end",
    ] {
        let tokens = Lexer::new(src).tokenize();
        let mut parser = Parser::new(tokens);
        if let Err(e) = parser.parse_decl() {
            panic!("`{src}` must parse its declaration, got {e}");
        }
        assert!(!parser.is_eof(), "`{src}`: the stray token was swallowed");
        assert!(
            matches!(parser.current().kind, TokenKind::RParen | TokenKind::End),
            "`{src}`: parser stopped at {:?}",
            parser.current().kind
        );
    }
}

#[test]
fn contextual_keywords_need_the_right_follower() {
    // Not a declaration start: `abbrev` must be followed by a name,
    // `example` by binders up to a `:` or `:=`.
    assert_rejected("abbrev := Nat");
    assert_rejected("example foo");
    assert_rejected("example = 1");
    assert_rejected("example (x) = 1");
    // `example foo := 1` is an example with the bare binder `foo`, as in
    // Lean 4.
    match parse_full("example foo := 1") {
        Decl::Definition { binders, .. } => {
            assert_eq!(binders.len(), 1);
            assert_eq!(binders[0].name, "foo");
            assert!(binders[0].ty.is_none());
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

// ------------------------------------------------------------ round trip

#[test]
fn round_trip_abbrev_opaque_example() {
    for src in [
        "abbrev Foo : forall (n : Nat), Type := sorry",
        "abbrev N := Nat",
        "abbrev Foo.{u} : Sort u := sorry",
        "opaque f : Nat -> Nat",
        "opaque f : Nat -> Nat := sorry",
        "example : forall (n : Nat), n = n := sorry",
        "example := sorry",
    ] {
        assert_round_trip(src);
    }
}

#[test]
fn round_trip_instances() {
    for src in [
        "instance : Inhabited Nat := sorry",
        "instance instFoo : Foo Nat := sorry",
        "instance : forall (α : Type) (n : Nat), Monoid (Vec α n) := sorry",
        "instance : Foo := sorry",
        "instance : Module R (Prod M N) := sorry",
        "instance (priority := 100) foo : Bar a := sorry",
        "instance (priority := low) : Bar a := sorry",
        "instance foo.{u, v} : Bar (Sort u) (Sort v) := sorry",
        // Bodies avoid `fun`: the expression printer writes `fun x => e`,
        // which the parser (expecting `fun x -> e`) does not read back.
        "instance : Add Nat where add := Nat.add",
        "instance instAdd : Add Nat where add := Nat.add",
        // A later field starts a line in the column of the first one (Lean's `sepByIndent`).
        "instance : Monoid Nat where\n  op := f x\n  one := e",
    ] {
        assert_round_trip(src);
    }
}

#[test]
fn printed_forms_use_the_source_keywords() {
    assert!(print_decl(&parse_full("abbrev N := Nat")).starts_with("abbrev N"));
    assert!(print_decl(&parse_full("example := sorry")).starts_with("example :="));
    assert!(print_decl(&parse_full("opaque f : Nat")).starts_with("opaque f"));
    assert!(print_decl(&parse_full("opaque f : Nat := 0")).starts_with("opaque f"));
    let printed = print_decl(&parse_full("instance (priority := low) : Bar a := sorry"));
    assert!(
        printed.starts_with("instance (priority := low) : "),
        "{printed}"
    );
}

// ------------------------------------------------------- reviewer probes

#[test]
fn instance_head_nested_in_parentheses_and_arrows() {
    assert_eq!(instance("instance : (C a) := x").class_name, "C");
    assert_eq!(
        instance("instance : forall (a : Nat), (C a) := x").class_name,
        "C"
    );
    assert_eq!(
        instance("instance : forall a, C a -> (D a) := x").class_name,
        "D"
    );
}

#[test]
fn where_block_stops_before_the_next_declaration() {
    let decls = parse_all("instance : C where\n  add := by simp\n  mul := y");
    assert_eq!(decls.len(), 1);
    match &decls[0] {
        Decl::InstanceDecl { defs, .. } => assert_eq!(defs.len(), 2),
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
    for (src, n) in [
        (
            "instance : C where add := f\n@[simp] theorem t : P := sorry",
            2,
        ),
        ("instance : C where add := f x\nexample : T := v", 2),
        ("instance : C where add := f x\nabbrev N := Nat", 2),
        (
            "instance : C where\n  add := g\nexample := 1\nexample := 2",
            3,
        ),
        (
            "instance (priority := low) foo : C a where add := f\ninstance : D := y",
            2,
        ),
        (
            "opaque f : Nat\nopaque g : Nat := 1\nexample : Nat := 0\nabbrev N := Nat",
            4,
        ),
        (
            "namespace A\nopaque f : Nat\nexample := f\nend A\nexample := 0",
            2,
        ),
    ] {
        assert_eq!(parse_all(src).len(), n, "`{src}`");
    }
    // The flag that ends a method body at `name :=` does not leak out.
    let decls = parse_all("instance : C where add := f\ndef a := g\n  h");
    match &decls[1] {
        Decl::Definition { val, .. } => {
            assert!(matches!(val.value, SurfaceExpr::App(..)), "{:?}", val.value)
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn contextual_keywords_as_declaration_names() {
    assert_eq!(
        parse_full("abbrev example : Nat := 1").name(),
        Some("example")
    );
    assert_eq!(
        parse_full("abbrev abbrev := example").name(),
        Some("abbrev")
    );
    assert_eq!(parse_full("opaque example : Nat").name(), Some("example"));
    assert_eq!(
        instance("instance example : C := x").name.as_deref(),
        Some("example")
    );
    assert_eq!(
        instance("instance abbrev : C := x").name.as_deref(),
        Some("abbrev")
    );
    assert!(parse_full("example : abbrev := example").is_example());
}

#[test]
fn incomplete_forms_are_rejected_without_panicking() {
    for src in [
        "abbrev",
        "example",
        "opaque",
        "instance",
        "instance (priority := 1)",
        "instance (priority := 1",
        "opaque f",
        "abbrev N",
        "example :",
        "instance : C :=",
        "instance foo.{u",
    ] {
        let tokens = Lexer::new(src).tokenize();
        let mut parser = Parser::new(tokens);
        if let Ok(d) = parser.parse_decl() {
            assert!(
                !matches!(
                    d.value,
                    Decl::Definition { .. } | Decl::Axiom { .. } | Decl::InstanceDecl { .. }
                ) || !parser.is_eof(),
                "`{src}` must not parse as a complete declaration, got {:?}",
                d.value
            );
        }
    }
}

#[test]
fn where_method_with_binders_is_not_swallowed_by_the_previous_body() {
    // `x y := 3` is the next method (written with binders, which this parser
    // does not support): it must not become arguments of `f`.
    let tokens = Lexer::new("instance : C where add := f\n  x y := 3").tokenize();
    let mut parser = Parser::new(tokens);
    match parser.parse_decl() {
        Ok(Located {
            value: Decl::InstanceDecl { defs, .. },
            ..
        }) => {
            assert_eq!(defs.len(), 1);
            assert_eq!(defs[0].1.value, var("f"));
            assert!(!parser.is_eof(), "`x y := 3` must be left unconsumed");
        }
        Ok(other) => panic!("expected InstanceDecl, got {:?}", other.value),
        Err(e) => panic!("the first method must parse, got {e}"),
    }
    // A more indented continuation line still belongs to the body.
    match parse_full("instance : C where\n  add := f\n    x\n  mul := g") {
        Decl::InstanceDecl { defs, .. } => {
            assert_eq!(defs.len(), 2);
            assert!(matches!(defs[0].1.value, SurfaceExpr::App(..)));
        }
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
}

#[test]
fn where_fields_take_binders_types_and_alternatives() {
    // `whereStructField`: `name binders* (: T)? := e` or `name binders* (: T)? | alt …`.
    match parse_full(
        "instance : C where\n  add x y := f x y\n  zero : Nat := 0\n  neg\n    | a => b\n  one := e",
    ) {
        Decl::InstanceDecl { defs, .. } => {
            let names: Vec<&str> = defs.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["add", "zero", "neg", "one"]);
            assert!(matches!(defs[0].1.value, SurfaceExpr::Lam(..)));
            assert!(matches!(defs[1].1.value, SurfaceExpr::Ann(..)));
            assert!(matches!(defs[2].1.value, SurfaceExpr::LamAlts(..)));
        }
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
    // `;` separates fields on one line; the field after it stands right of the first column.
    match parse_full("instance : C where add := a; mul x := x") {
        Decl::InstanceDecl { defs, .. } => assert_eq!(defs.len(), 2),
        other => panic!("expected InstanceDecl, got {other:?}"),
    }
}

#[test]
fn tactic_bodies_stop_before_the_new_forms() {
    for (src, n) in [
        ("theorem t : P := by simp\nexample : Q := rfl", 2),
        (
            "theorem t : P := by\n  intro h\n  exact h\nabbrev N := Nat",
            2,
        ),
        ("instance : C := by exact x\nopaque o : Nat", 2),
        ("theorem t : P := by simp\ninstance : C := x", 2),
        ("theorem t : P := by simp\nexample := 1\nopaque o : Nat", 3),
    ] {
        assert_eq!(parse_all(src).len(), n, "`{src}`");
    }
}
