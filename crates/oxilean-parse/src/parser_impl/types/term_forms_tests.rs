//! Tests for the block terms of `term_forms`: what each form parses to, what
//! is rejected, and pretty-printer round trips (parse, print, parse again:
//! the same tree apart from spans).

use super::*;
use crate::lexer::Lexer;
use crate::prettyprint::{print_expr_with_config, PrettyConfig};

/// Parse one expression and require that the whole input was consumed.
fn parse_full(src: &str) -> SurfaceExpr {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    let expr = match parser.parse_expr() {
        Ok(e) => e,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    };
    assert!(
        parser.is_eof(),
        "`{src}` was not consumed to the end (stopped at {:?})",
        parser.current().kind
    );
    expr.value
}

/// Require that `src` is not accepted as one complete expression.
fn assert_rejected(src: &str) {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    if let Ok(e) = parser.parse_expr() {
        assert!(
            !parser.is_eof(),
            "`{src}` must be rejected, got {:?}",
            e.value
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

/// Parse, print, parse again: the same tree (modulo spans) and a stable
/// printed form. Returns the printed text.
fn assert_round_trip(src: &str) -> String {
    let first = parse_full(src);
    let config = PrettyConfig::new().with_show_universes(true);
    let printed = print_expr_with_config(&first, config.clone());
    let second = parse_full(&printed);
    assert_eq!(
        strip_spans(&format!("{first:?}")),
        strip_spans(&format!("{second:?}")),
        "round trip of `{src}` through `{printed}` changed the tree"
    );
    let reprinted = print_expr_with_config(&second, config);
    assert_eq!(printed, reprinted, "printing `{src}` is not stable");
    printed
}

fn var(e: &Located<SurfaceExpr>) -> &str {
    match &e.value {
        SurfaceExpr::Var(n) => n,
        other => panic!("expected a variable, got {other:?}"),
    }
}

// ------------------------------------------------------------------ match

#[test]
fn single_scrutinee_match_stays_a_plain_match() {
    match parse_full("match n with | 0 => a | k + 1 => b") {
        SurfaceExpr::Match(scrutinee, arms) => {
            assert_eq!(var(&scrutinee), "n");
            assert_eq!(arms.len(), 2);
            assert_eq!(arms[0].pattern.value, Pattern::Lit(Literal::Nat(0)));
            match &arms[1].pattern.value {
                Pattern::Ctor(name, args) => {
                    assert_eq!(name, "+");
                    assert_eq!(args[0].value, Pattern::Var("k".to_string()));
                    assert_eq!(args[1].value, Pattern::Lit(Literal::Nat(1)));
                }
                other => panic!("expected `k + 1`, got {other:?}"),
            }
        }
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn multiple_scrutinees_keep_every_pattern() {
    match parse_full("match a, b with | 0, _ => x | n + 1, m => y") {
        SurfaceExpr::MultiMatch(m) => {
            assert!(m.motive.is_none());
            assert_eq!(m.scrutinees.len(), 2);
            assert_eq!(m.alts.len(), 2);
            assert_eq!(
                m.alts[0].rows,
                vec![vec![
                    Located::new(
                        Pattern::Lit(Literal::Nat(0)),
                        m.alts[0].rows[0][0].span.clone()
                    ),
                    Located::new(Pattern::Wild, m.alts[0].rows[0][1].span.clone()),
                ]]
            );
            assert_eq!(m.alts[1].arity(), 2);
        }
        other => panic!("expected a multi-match, got {other:?}"),
    }
}

#[test]
fn named_scrutinee_and_motive_are_kept() {
    match parse_full("match (motive := Nat -> Prop) h : f x, y with | a, b => c") {
        SurfaceExpr::MultiMatch(m) => {
            assert!(m.motive.is_some());
            assert_eq!(m.scrutinees[0].name.as_deref(), Some("h"));
            assert_eq!(m.scrutinees[1].name, None);
            assert!(matches!(m.scrutinees[0].expr.value, SurfaceExpr::App(_, _)));
        }
        other => panic!("expected a multi-match, got {other:?}"),
    }
}

#[test]
fn single_named_scrutinee_is_a_multi_match() {
    assert!(matches!(
        parse_full("match h : n with | 0 => a | _ => b"),
        SurfaceExpr::MultiMatch(_)
    ));
}

#[test]
fn patterns_of_every_shape() {
    let src = "match p with \
               | Foo.bar x (y, z) => a \
               | \u{27e8}u, v\u{27e9} => b \
               | .inl q => c \
               | h :: t => d \
               | \"s\" => e \
               | (x | y) => f \
               | _ => g";
    match parse_full(src) {
        SurfaceExpr::Match(_, arms) => {
            let pats: Vec<&Pattern> = arms.iter().map(|a| &a.pattern.value).collect();
            assert!(matches!(pats[0], Pattern::Ctor(n, args)
                if n == "Foo.bar" && matches!(args[1].value, Pattern::Tuple(_))));
            assert!(matches!(pats[1], Pattern::AnonCtor(e) if e.len() == 2));
            assert!(matches!(pats[2], Pattern::Ctor(n, args) if n == ".inl" && args.len() == 1));
            assert!(
                matches!(pats[3], Pattern::Ctor(n, args) if n == "List.cons" && args.len() == 2)
            );
            assert!(matches!(pats[4], Pattern::Lit(Literal::String(_))));
            assert!(matches!(pats[5], Pattern::Or(_, _)));
            assert!(matches!(pats[6], Pattern::Wild));
        }
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn bracketed_constructor_head_is_an_application() {
    match parse_full("match p, q with | (Sum.inl) none, _ => a | (Sum.inl) (some x), _ => b") {
        SurfaceExpr::MultiMatch(m) => {
            assert!(matches!(&m.alts[0].rows[0][0].value,
                Pattern::Ctor(n, args) if n == "Sum.inl" && args.len() == 1));
            assert!(matches!(&m.alts[1].rows[0][0].value,
                Pattern::Ctor(n, args) if n == "Sum.inl" && matches!(args[0].value, Pattern::Ctor(_, _))));
        }
        other => panic!("expected a multi-match, got {other:?}"),
    }
    match parse_full("match p with | (x) => x") {
        SurfaceExpr::Match(_, arms) => {
            assert_eq!(arms[0].pattern.value, Pattern::Var("x".to_string()))
        }
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn alternative_rows_share_a_right_hand_side() {
    match parse_full("match a, b with | 0, x | x, 0 => x | _, _ => 1") {
        SurfaceExpr::MultiMatch(m) => {
            assert_eq!(m.alts[0].rows.len(), 2);
            assert_eq!(m.alts[1].rows.len(), 1);
        }
        other => panic!("expected a multi-match, got {other:?}"),
    }
    match parse_full("match n with | 0 | 1 => a | _ => b") {
        SurfaceExpr::Match(_, arms) => {
            assert_eq!(arms.len(), 2);
            assert!(matches!(arms[0].pattern.value, Pattern::Or(_, _)));
        }
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn guard_is_kept_in_a_plain_match() {
    match parse_full("match n with | k if k > 0 => a | _ => b") {
        SurfaceExpr::Match(_, arms) => assert!(arms[0].guard.is_some()),
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn malformed_matches_are_rejected() {
    assert_rejected("match a, b with | 0 => x");
    assert_rejected("match a, b with | x, y if x => z");
    assert_rejected("match a with");
    assert_rejected("match a with | => x");
    assert_rejected("match a with | (x : Nat => x");
}

// ------------------------------------------------------------------- fun

#[test]
fn fun_with_alternatives() {
    match parse_full("fun | 0 => a | n + 1 => b") {
        SurfaceExpr::LamAlts(alts) => {
            assert_eq!(alts.len(), 2);
            assert_eq!(alts[0].arity(), 1);
        }
        other => panic!("expected alternatives, got {other:?}"),
    }
    match parse_full("fun | (l1, h1), (l2, h2) => f l1 l2") {
        SurfaceExpr::LamAlts(alts) => {
            assert_eq!(alts[0].arity(), 2);
            assert!(matches!(alts[0].rows[0][0].value, Pattern::Tuple(_)));
        }
        other => panic!("expected alternatives, got {other:?}"),
    }
}

#[test]
fn fun_with_pattern_binders() {
    match parse_full("fun \u{27e8}l, s\u{27e9} c => l") {
        SurfaceExpr::LamAlts(alts) => {
            assert_eq!(alts.len(), 1);
            assert_eq!(alts[0].arity(), 2);
            assert!(matches!(alts[0].rows[0][0].value, Pattern::AnonCtor(_)));
            assert_eq!(alts[0].rows[0][1].value, Pattern::Var("c".to_string()));
        }
        other => panic!("expected a pattern lambda, got {other:?}"),
    }
    assert!(matches!(
        parse_full("fun (a, b) -> a"),
        SurfaceExpr::LamAlts(_)
    ));
}

#[test]
fn typed_pattern_binders() {
    match parse_full("fun (\u{27e8}x, hx\u{27e9} : Prod C D) => x") {
        SurfaceExpr::LamAlts(alts) => match &alts[0].rows[0][0].value {
            Pattern::Typed(inner, ty) => {
                assert!(matches!(inner.value, Pattern::AnonCtor(_)));
                assert!(matches!(
                    ty.value,
                    SurfaceExpr::App(_, _) | SurfaceExpr::Var(_)
                ));
            }
            other => panic!("expected a typed pattern, got {other:?}"),
        },
        other => panic!("expected a pattern lambda, got {other:?}"),
    }
    assert!(matches!(
        parse_full("match a with | (x : Nat) => x"),
        SurfaceExpr::Match(_, _)
    ));
}

#[test]
fn fun_with_plain_binders_is_unchanged() {
    assert!(matches!(
        parse_full("fun (x : Nat) y => x"),
        SurfaceExpr::Lam(_, _)
    ));
    assert!(matches!(parse_full("fun x -> x"), SurfaceExpr::Lam(_, _)));
}

#[test]
fn implicit_binders_cannot_mix_with_patterns() {
    assert_rejected("fun {a} \u{27e8}x, y\u{27e9} => x");
    assert_rejected("fun \u{27e8}x, y\u{27e9} {a} => x");
}

// ------------------------------------------------------------- let / have

#[test]
fn destructuring_let_and_have() {
    match parse_full("let \u{27e8}a, b\u{27e9} := p in a") {
        SurfaceExpr::LetPattern(binding) => {
            assert_eq!(binding.keyword, LocalKeyword::Let);
            assert!(matches!(binding.pattern.value, Pattern::AnonCtor(_)));
            assert!(binding.ty.is_none());
        }
        other => panic!("expected a destructuring let, got {other:?}"),
    }
    match parse_full("let (_, hc, h) : A := v in h") {
        SurfaceExpr::LetPattern(binding) => {
            assert!(matches!(&binding.pattern.value, Pattern::Tuple(e) if e.len() == 3));
            assert!(binding.ty.is_some());
        }
        other => panic!("expected a destructuring let, got {other:?}"),
    }
    match parse_full("have \u{27e8}x, hx\u{27e9} := h; hx") {
        SurfaceExpr::LetPattern(binding) => assert_eq!(binding.keyword, LocalKeyword::Have),
        other => panic!("expected a destructuring have, got {other:?}"),
    }
    // Lean's `optSemicolon`: `;` or a line break before the body (`let … in` is OxiLean's).
    for src in [
        "let \u{27e8}a, b\u{27e9} := p; a",
        "let \u{27e8}a, b\u{27e9} := p\na",
    ] {
        assert!(
            matches!(parse_full(src), SurfaceExpr::LetPattern(_)),
            "{src}"
        );
    }
    assert_rejected("let \u{27e8}a, b\u{27e9} := p a");
}

// -------------------------------------------------------------------- do

#[test]
fn do_items_of_every_kind() {
    let src = "do { let x \u{2190} getLine; let y : Nat \u{2190} read; \
               let \u{27e8}a, b\u{27e9} \u{2190} pair; let (c, d) : P := q; \
               z \u{2190} act; let w := 1; print x; return (\u{2190} f y) }";
    match parse_full(src) {
        SurfaceExpr::Do(items) => {
            assert_eq!(items.len(), 8);
            assert!(matches!(&items[0], DoAction::Bind(n, _) if n == "x"));
            assert!(matches!(&items[1], DoAction::BindTyped(n, _, _) if n == "y"));
            assert!(matches!(&items[2], DoAction::BindPattern(_, None, _)));
            assert!(matches!(&items[3], DoAction::LetPattern(_, Some(_), _)));
            assert!(matches!(&items[4], DoAction::Bind(n, _) if n == "z"));
            assert!(matches!(&items[5], DoAction::Let(n, _) if n == "w"));
            assert!(matches!(&items[6], DoAction::Expr(_)));
            match &items[7] {
                DoAction::Return(e) => match &e.value {
                    SurfaceExpr::NestedAction(inner) => {
                        assert!(matches!(inner.value, SurfaceExpr::App(_, _)))
                    }
                    other => panic!("expected a nested action, got {other:?}"),
                },
                other => panic!("expected return, got {other:?}"),
            }
        }
        other => panic!("expected a do block, got {other:?}"),
    }
}

#[test]
fn unbraced_do_takes_every_following_item() {
    match parse_full("do let x \u{2190} a; b x; pure x") {
        SurfaceExpr::Do(items) => assert_eq!(items.len(), 3),
        other => panic!("expected a do block, got {other:?}"),
    }
}

#[test]
fn malformed_do_items_are_rejected() {
    assert_rejected("do { let x }");
    assert_rejected("do { let x : Nat }");
    assert_rejected("do { a; ");
}

#[test]
fn nested_action_outside_parens_is_not_an_expression() {
    assert_rejected("\u{2190} f");
    assert!(matches!(
        parse_full("g (\u{2190} f) (<- h)"),
        SurfaceExpr::App(_, _)
    ));
}

// ------------------------------------------------------------------ calc

#[test]
fn calc_with_relation_steps() {
    match parse_full("calc a = b := p; _ < c := q; _ \u{2264} d := r") {
        SurfaceExpr::Calc(steps) => {
            assert_eq!(steps.len(), 3);
            assert_eq!(steps[0].rel, "=");
            assert_eq!(steps[1].rel, "<");
            assert_eq!(steps[2].rel, "\u{2264}");
            assert_eq!(var(&steps[0].lhs), "a");
            assert_eq!(steps[1].lhs.value, SurfaceExpr::Hole);
            assert_eq!(var(&steps[2].rhs), "d");
        }
        other => panic!("expected a calc chain, got {other:?}"),
    }
}

#[test]
fn calc_with_a_bare_first_term() {
    match parse_full("calc f a; _ = g b := p; _ = c := q") {
        SurfaceExpr::CalcFrom(head, steps) => {
            assert!(matches!(head.value, SurfaceExpr::App(_, _)));
            assert_eq!(steps.len(), 2);
        }
        other => panic!("expected a calc chain, got {other:?}"),
    }
}

#[test]
fn calc_with_a_named_relation() {
    match parse_full("calc HEq a b := p") {
        SurfaceExpr::Calc(steps) => assert_eq!(steps[0].rel, "HEq"),
        other => panic!("expected a calc chain, got {other:?}"),
    }
}

#[test]
fn calc_inside_have_hands_the_body_separator_back() {
    match parse_full("have h : a = c := calc a = b := p; _ = c := q; h") {
        SurfaceExpr::Have(_, _, proof, body) => {
            assert!(matches!(&proof.value, SurfaceExpr::Calc(s) if s.len() == 2));
            assert_eq!(var(&body), "h");
        }
        other => panic!("expected have, got {other:?}"),
    }
}

#[test]
fn calc_is_an_expression_argument() {
    assert!(matches!(
        parse_full("f (calc a = b := p)"),
        SurfaceExpr::App(_, _)
    ));
}

#[test]
fn malformed_calc_is_rejected() {
    assert_rejected("calc a");
    assert_rejected("calc a = b");
    assert_rejected("calc 1 := 2");
    assert_rejected("calc a = b := p; _ = c");
}

// ----------------------------------------------------------- round trips

#[test]
fn round_trip_matches() {
    assert_round_trip("match n with | 0 => a | k + 1 => b");
    assert_round_trip("match a, b with | 0, x | x, 0 => x | _, (y | z) => 1");
    assert_round_trip("match (motive := Nat -> Prop) h : f x, y with | a, b => c");
    assert_round_trip("match p with | Foo.bar x (y, z) => a | .inl q => c | h :: t => d");
    assert_round_trip("match p with | \u{27e8}u, v\u{27e9} => (match u with | _ => v) | _ => w");
}

#[test]
fn round_trip_lambdas() {
    assert_round_trip("fun | 0 => a | n + 1 => b");
    assert_round_trip("fun | (l1, h1), (l2, h2) => f l1 l2");
    assert_round_trip("fun \u{27e8}l, s\u{27e9} c => l");
    assert_round_trip("fun ((x, hx) : T) => x");
    assert_round_trip("fun (x : Nat) => x");
}

#[test]
fn round_trip_destructuring() {
    assert_round_trip("let \u{27e8}a, b\u{27e9} := p in a");
    assert_round_trip("let (_, hc, h) : A := v in h");
    assert_round_trip("have \u{27e8}x, hx\u{27e9} := h; hx");
}

#[test]
fn round_trip_do_blocks() {
    let printed = assert_round_trip(
        "do { let x \u{2190} getLine; let y : Nat \u{2190} read; \
         let \u{27e8}a, b\u{27e9} \u{2190} pair; let (c, d) : P := q; \
         let w := 1; print x; return (\u{2190} f y) }",
    );
    assert!(printed.contains(';'), "do items are separated: {printed}");
    assert_round_trip("do { let x := (do { a; b }); x }");
}

#[test]
fn round_trip_calc() {
    assert_round_trip("calc a = b := p; _ < c := q; _ \u{2264} d := r");
    assert_round_trip("calc f a; _ = g b := p; _ = c := q");
    assert_round_trip("calc HEq a b := p");
}

// --------------------------------------------- review: extents and printing

#[test]
fn round_trip_block_terms_ending_inside_other_terms() {
    // A block term at the end of a lambda, `let`, `have`, `if` or `show`
    // body still takes the alternatives / items after it, so the printer
    // brackets the whole operand.
    for src in [
        "match x with | a => (fun y => match y with | 0 => b) | c => d",
        "match x with | a => (let z := 1 in match z with | 0 => b) | c => d",
        "match x with | a => (if t then b else match z with | 0 => b) | c => d",
        "match x with | a => (have h : T := p; match h with | 0 => b) | c => d",
        "match x with | a => (show T from match h with | 0 => b) | c => d",
        "fun | 0 => (fun y => match y with | 0 => b) | _ => d",
        "match x, y with | a, b => (fun y => match y with | 0 => b) | c, d => d",
        "do { let x := (fun y => do a; b); x }",
        "calc a = b := (fun y => match y with | 0 => b); _ = c := q",
    ] {
        assert_round_trip(src);
    }
}

#[test]
fn round_trip_tactic_and_do_operands_before_a_separator() {
    assert_round_trip("calc a = b := (by simp); _ = c := q");
    assert_round_trip("have h : T := (do a; b); h");
    assert_round_trip("do { (by simp); x }");
}

#[test]
fn round_trip_symbolic_operators() {
    assert_round_trip("calc a + b = c := p; _ = d := q");
    assert_round_trip("match x with | a => b + 1 | _ => c * (d - e)");
    assert_round_trip("calc (a = b) = c := p");
    // An operator application in function position keeps its brackets.
    assert_round_trip("(a + b) c");
    assert_round_trip("f ((a + b) c) (d * e)");
}

#[test]
fn calc_without_a_following_term_is_a_name() {
    match parse_full("f calc") {
        SurfaceExpr::App(_, arg) => assert_eq!(var(&arg), "calc"),
        other => panic!("expected an application, got {other:?}"),
    }
    assert!(matches!(parse_full("calc"), SurfaceExpr::Var(n) if n == "calc"));
    match parse_full("(calc, calc)") {
        SurfaceExpr::Tuple(items) => assert_eq!(var(&items[1]), "calc"),
        other => panic!("expected a tuple, got {other:?}"),
    }
}

#[test]
fn round_trip_right_nested_or_pattern() {
    match parse_full("match x with | a | (b | c) => d") {
        SurfaceExpr::Match(_, arms) => match &arms[0].pattern.value {
            Pattern::Or(_, right) => assert!(matches!(right.value, Pattern::Or(_, _))),
            other => panic!("expected an or-pattern, got {other:?}"),
        },
        other => panic!("expected a match, got {other:?}"),
    }
    assert_round_trip("match x with | a | (b | c) => d");
}

#[test]
fn a_calc_body_of_a_have_whose_value_is_a_calc_is_not_a_step() {
    match parse_full("have h : a = c := calc a = b := p; _ = c := q; calc c = d := r") {
        SurfaceExpr::Have(_, _, proof, body) => {
            assert!(matches!(&proof.value, SurfaceExpr::Calc(s) if s.len() == 2));
            assert!(matches!(&body.value, SurfaceExpr::Calc(s) if s.len() == 1));
        }
        other => panic!("expected have, got {other:?}"),
    }
    assert_round_trip("have h : a = c := calc a = b := p; _ = c := q; calc c = d := r");
}

#[test]
fn dotted_pattern_names_are_constants() {
    match parse_full("match x with | Nat.zero => a | .none => b | n => c") {
        SurfaceExpr::Match(_, arms) => {
            assert_eq!(
                arms[0].pattern.value,
                Pattern::Ctor("Nat.zero".to_string(), vec![])
            );
            assert_eq!(
                arms[1].pattern.value,
                Pattern::Ctor(".none".to_string(), vec![])
            );
            assert_eq!(arms[2].pattern.value, Pattern::Var("n".to_string()));
        }
        other => panic!("expected a match, got {other:?}"),
    }
    assert_round_trip("match x with | Nat.zero => a | Nat.succ n => b | .none => c");
}

#[test]
fn block_terms_end_where_the_enclosing_term_needs() {
    // `match` inside a bracket ends at the bracket; an inner match in a
    // right-hand side takes the following alternatives (Lean's reading).
    match parse_full("f (match x with | a => b) c") {
        SurfaceExpr::App(f, c) => {
            assert_eq!(var(&c), "c");
            assert!(
                matches!(&f.value, SurfaceExpr::App(_, m) if matches!(m.value, SurfaceExpr::Match(_, _)))
            );
        }
        other => panic!("expected an application, got {other:?}"),
    }
    match parse_full("match x with | a => match y with | b => c | d => e") {
        SurfaceExpr::Match(_, arms) => {
            assert_eq!(arms.len(), 1);
            assert!(matches!(&arms[0].rhs.value, SurfaceExpr::Match(_, inner) if inner.len() == 2));
        }
        other => panic!("expected a match, got {other:?}"),
    }
    match parse_full("let \u{27e8}a, b\u{27e9} := v in f a = b") {
        SurfaceExpr::LetPattern(binding) => {
            assert!(matches!(binding.body.value, SurfaceExpr::App(_, _)))
        }
        other => panic!("expected a destructuring let, got {other:?}"),
    }
    match parse_full("do let x \u{2190} a; if c then b else d; pure x") {
        SurfaceExpr::Do(items) => {
            assert_eq!(items.len(), 3);
            assert!(
                matches!(&items[1], DoAction::Expr(e) if matches!(e.value, SurfaceExpr::If(_, _, _)))
            );
        }
        other => panic!("expected a do block, got {other:?}"),
    }
}
