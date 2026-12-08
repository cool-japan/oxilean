//! Tests of `quantifiers`: every binder notation builds the tree of its expansion in Lean
//! (`Init/NotationExtra.lean`, `Init/BinderPredicates.lean`, `Lean/Elab/Binders.lean`), and the
//! shapes Lean rejects are parse errors. Lean's verdict on each shape is recorded in
//! `crates/oxilean-elab/tests/fixtures/steps/r3_binder_notations.lean` (accepted) and in the
//! error rows below (Lean's message quoted).

use super::*;

/// The tree of `src` (one whole expression) with every span removed.
fn tree(src: &str) -> String {
    let mut parser = Parser::from_source(src);
    let expr = match parser.parse_expr() {
        Ok(e) => e,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    };
    assert!(
        parser.is_eof(),
        "`{src}` was not consumed to the end (stopped at {:?})",
        parser.current().kind
    );
    strip_spans(&format!("{:?}", expr.value))
}

/// The error of `src`, which must not parse as one whole expression: (character offset of
/// the error, message).
fn rejected(src: &str) -> (usize, String) {
    let mut parser = Parser::from_source(src);
    match parser.parse_expr() {
        Err(e) => (e.span.start, e.to_string()),
        Ok(e) if !parser.is_eof() => (parser.current().span.start, format!("{:?}", e.value)),
        Ok(e) => panic!("`{src}` must be rejected, got {:?}", e.value),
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

/// `written` parses to the same tree as Lean's expansion `expanded`.
fn same(written: &str, expanded: &str) {
    assert_eq!(tree(written), tree(expanded), "`{written}` vs `{expanded}`");
}

#[test]
fn exists_with_several_binders_nests_one_exists_per_binder() {
    same(
        "\u{2203} a b, p a b",
        "Exists (fun a => Exists (fun b => p a b))",
    );
    same(
        "\u{2203} a b : Nat, a = b",
        "Exists (fun (a : Nat) => Exists (fun (b : Nat) => a = b))",
    );
    same(
        "\u{2203} (a : Nat) (b : Nat), p a b",
        "Exists (fun (a : Nat) => Exists (fun (b : Nat) => p a b))",
    );
    same(
        "\u{2203} (a b : Nat) (c : Int), p a b c",
        "Exists (fun (a : Nat) => Exists (fun (b : Nat) => Exists (fun (c : Int) => p a b c)))",
    );
    // Lean names the `_` binder with an inaccessible name (`x✝`, `r3_binder_notations.lean`),
    // which no written `fun` can spell.
    assert_eq!(
        tree("\u{2203} _ x : Nat, q x"),
        tree("Exists (fun (_ : Nat) => Exists (fun (x : Nat) => q x))")
            .replace("name: \"_\"", "name: \"x\u{271d}\"")
    );
    same(
        "exists a b, p a b",
        "Exists (fun a => Exists (fun b => p a b))",
    );
    same("\u{2203} a, p a", "Exists (fun a => p a)");
}

#[test]
fn sigma_and_psigma_nest_like_exists() {
    same("\u{03A3} n : Nat, Fin n", "Sigma (fun (n : Nat) => Fin n)");
    same(
        "\u{03A3}' (n : Nat) (m : Nat), n = m",
        "PSigma (fun (n : Nat) => PSigma (fun (m : Nat) => n = m))",
    );
    same(
        "\u{03A3} a b, f a b",
        "Sigma (fun a => Sigma (fun b => f a b))",
    );
}

#[test]
fn bracketed_binders_before_a_product_sign_are_a_sigma_type() {
    same("(n : Nat) \u{00D7} Fin n", "Sigma (fun (n : Nat) => Fin n)");
    same(
        "(a b : Nat) \u{00D7}' a = b",
        "PSigma (fun (a : Nat) => PSigma (fun (b : Nat) => a = b))",
    );
    // `b:term:35`: the arrow (25) is outside, `+` (65) inside.
    same(
        "(n : Nat) \u{00D7} Fin (n + 1) \u{2192} Nat",
        "(Sigma (fun (n : Nat) => Fin (n + 1))) \u{2192} Nat",
    );
    // An ascription that is no binder group stays a product. (`(f x : Nat) × B` is a binder
    // group of `f` and `x`, as in Lean's `bracketedExplicitBinders`.)
    for src in ["(1 : Nat) \u{00D7} Nat", "(f 1 : Nat) \u{00D7} Nat"] {
        assert!(!tree(src).contains("Sigma"), "{src}: {}", tree(src));
    }
}

#[test]
fn binder_predicates_expand_with_and_or_arrow() {
    same("\u{2203} x > 0, p x", "\u{2203} x, x > 0 \u{2227} p x");
    same(
        "\u{2203} x \u{2208} s, x = 1",
        "\u{2203} x, x \u{2208} s \u{2227} x = 1",
    );
    same(
        "\u{2200} x \u{2264} 3, p x",
        "\u{2200} x, x \u{2264} 3 \u{2192} p x",
    );
    same(
        "\u{2200} x \u{2209} s, p x",
        "\u{2200} x, x \u{2209} s \u{2192} p x",
    );
    // `_` is named `x` (Lean: `∃ x, satisfies_binder_pred% x pred ∧ p`).
    same("\u{2203} _ < n, True", "\u{2203} x, x < n \u{2227} True");
    for op in super::quantifiers::BINDER_PREDICATES {
        let src = format!("\u{2203} y {op} z, q y");
        let expanded = format!("\u{2203} y, y {op} z \u{2227} q y");
        same(&src, &expanded);
    }
}

#[test]
fn forall_keeps_mixed_binders_and_a_type_for_bare_names() {
    let mixed = tree("\u{2200} a (b : Nat) {c : Nat}, p a b c");
    assert!(mixed.contains("Implicit"), "{mixed}");
    same(
        "\u{2200} a b : Nat, p a b",
        "\u{2200} (a : Nat) (b : Nat), p a b",
    );
}

/// Shapes real Lean rejects (`tui-r3-parse-work/p1/bad_*.lean`, Lean v4.37.0-rc1).
#[test]
fn shapes_lean_rejects_are_errors_where_lean_stops() {
    // "unexpected token '{'; expected '(', '_' or identifier"
    let (at, msg) = rejected("\u{2203} {a : Nat}, p a");
    assert_eq!(at, 2, "{msg}");
    // "unexpected token '['; expected '(', '_' or identifier"
    let (at, msg) = rejected("\u{2203} [inst : Inhabited Nat], True");
    assert_eq!(at, 2, "{msg}");
    // "unexpected identifier; expected ','"
    let (at, msg) = rejected("\u{2203} (a : Nat) b, p a b");
    assert_eq!(at, 12, "{msg}");
    // "unexpected token ')'; expected ':'"
    let (at, msg) = rejected("\u{2203} (a b), p a b");
    assert_eq!(at, 6, "{msg}");
    // "unexpected token '!'; expected '(', '_' or identifier" (`∃!` is Mathlib's)
    let (at, msg) = rejected("\u{2203}! x, p x");
    assert_eq!(at, 1, "{msg}");
    // "unexpected type ascription", at the type
    let (at, msg) = rejected("\u{2200} (a : Nat) b : Nat, p a b");
    assert_eq!(at, 16, "{msg}");
    assert!(msg.contains("unexpected type ascription"), "{msg}");
    let (at, msg) = rejected("fun (a : Nat) b : Nat => a");
    assert_eq!(at, 18, "{msg}");
    assert!(msg.contains("unexpected type ascription"), "{msg}");
    // `<=` is no binder predicate (only `≤` is declared).
    let (at, msg) = rejected("\u{2203} x <= 3, p x");
    assert_eq!(at, 4, "{msg}");
}
