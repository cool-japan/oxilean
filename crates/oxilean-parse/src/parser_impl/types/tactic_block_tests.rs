//! Tests of tactic blocks on real text: structure, layout, and spans checked byte for byte
//! against the source; and the comparison with the tactics that real Lean records for the
//! step fixtures (`crates/oxilean-elab/tests/fixtures/steps`, written by
//! `tools/infoview-oracle`).

use super::Parser;
use crate::ast_impl::{Decl, Located, SurfaceExpr};
use crate::tactic_parser::faults::{with_fault, Fault};
use crate::tactic_parser::{AltRhs, SeqKind, TacticArg, TacticBlock, TacticKind, TacticNode};

/// One written tactic: its path, its byte range and its text.
type Written = (Vec<usize>, (usize, usize), String);

/// Parse every declaration of `src` (as the checker does: a failed declaration is skipped).
/// Returns the declarations and the errors.
fn parse_file(src: &str) -> (Vec<Located<Decl>>, Vec<String>) {
    let mut parser = Parser::from_source(src);
    let mut decls = Vec::new();
    let mut errors = Vec::new();
    while !parser.is_eof() {
        let before = parser.pos;
        match parser.parse_decl() {
            Ok(decl) => decls.push(decl),
            Err(err) => {
                errors.push(format!("{}:{}: {}", err.span.line, err.span.column, err));
                if parser.pos == before || !parser.is_eof() {
                    parser.advance();
                }
            }
        }
    }
    (decls, errors)
}

/// The declarations of `src` read as the frontend's final pipeline reads a file (`parse_items`
/// in `oxilean-elab`, without a legacy pipeline): `namespace`, `section` and
/// `end` are commands of their own ([`Parser::set_flat_scopes`]), so a command that does not
/// parse inside a scope leaves the other commands of the scope, as in Lean.
fn parse_file_flat(src: &str) -> Vec<Located<Decl>> {
    let mut parser = Parser::from_source(src);
    parser.set_flat_scopes(true);
    let mut decls = Vec::new();
    while !parser.is_eof() {
        let before = parser.pos;
        match parser.parse_command() {
            Ok(super::ParsedCommand::Decl(decl)) => decls.push(*decl),
            Ok(super::ParsedCommand::Scope(..)) => {}
            Err(_) => {
                if parser.pos == before || !parser.is_eof() {
                    parser.advance();
                }
            }
        }
    }
    decls
}

/// The written tactics of `block`, with byte ranges (the block must come from a parser that
/// had the source).
fn written(block: &TacticBlock) -> Vec<Written> {
    block
        .tactics()
        .into_iter()
        .map(|w| {
            let bytes = w
                .node
                .bytes
                .expect("byte range of a tactic parsed from source");
            (w.path, (bytes.start, bytes.end), w.node.text.clone())
        })
        .collect()
}

/// The only block of the only declaration of `src`.
fn only_block(src: &str) -> TacticBlock {
    let (decls, errors) = parse_file(src);
    assert!(errors.is_empty(), "errors: {errors:?}");
    assert_eq!(decls.len(), 1, "one declaration in {src:?}");
    let blocks = decls[0].value.tactic_blocks();
    assert_eq!(blocks.len(), 1, "one block in {src:?}");
    blocks[0].clone()
}

/// Checks that every element of the block cuts its text out of `src` exactly.
fn assert_texts_match_source(src: &str, block: &TacticBlock) {
    let check = |what: &str, bytes: Option<crate::tactic_parser::ByteRange>, text: &str| {
        let range = bytes.expect("byte range");
        assert_eq!(
            &src[range.start..range.end],
            text,
            "{what} text vs source bytes"
        );
    };
    check("block", block.bytes, &block.text);
    for w in block.tactics() {
        check("tactic", w.node.bytes, &w.node.text);
        // Character span and byte range agree.
        let range = w.node.bytes.expect("byte range");
        let chars_before = src[..range.start].chars().count();
        let chars_inside = src[range.start..range.end].chars().count();
        assert_eq!(
            w.node.span.start, chars_before,
            "char start of {:?}",
            w.node.text
        );
        assert_eq!(
            w.node.span.end,
            chars_before + chars_inside,
            "char end of {:?}",
            w.node.text
        );
    }
}

/// `(path, text)` of the written tactics.
fn shape(block: &TacticBlock) -> Vec<(Vec<usize>, String)> {
    block
        .tactics()
        .into_iter()
        .map(|w| (w.path, w.node.text.clone()))
        .collect()
}

fn p(path: &[usize], text: &str) -> (Vec<usize>, String) {
    (path.to_vec(), text.to_string())
}

#[test]
fn multi_line_block_one_element_per_tactic() {
    let src = "theorem t (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  exact hp\n  exact hq\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor"),
            p(&[1], "exact hp"),
            p(&[2], "exact hq")
        ]
    );
    assert_eq!(block.seq.kind, SeqKind::Indented);
    assert_eq!(block.seq.column(), Some(3));
    assert_eq!(
        block.step_texts(),
        vec!["constructor", "exact hp", "exact hq"]
    );
}

#[test]
fn semicolons_and_trailing_semicolon() {
    let src = "theorem t : p := by\n  constructor; exact hp; exact hq;\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor"),
            p(&[1], "exact hp"),
            p(&[2], "exact hq")
        ]
    );
    // The trailing `;` belongs to the sequence (Lean: `allowTrailingSep`), not to the tactic.
    let seq_bytes = block.seq.bytes.expect("bytes");
    assert_eq!(
        &src[seq_bytes.start..seq_bytes.end],
        "constructor; exact hp; exact hq;"
    );
}

#[test]
fn then_combinator_nests_operands() {
    let src =
        "theorem t : p := by\n  refine ⟨?_, ?_, ?_⟩ <;> exact hp\n  cases c <;> rfl <;> simp\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "refine ⟨?_, ?_, ?_⟩ <;> exact hp"),
            p(&[0, 0], "refine ⟨?_, ?_, ?_⟩"),
            p(&[0, 1], "exact hp"),
            p(&[1], "cases c <;> rfl <;> simp"),
            p(&[1, 0], "cases c <;> rfl"),
            p(&[1, 0, 0], "cases c"),
            p(&[1, 0, 1], "rfl"),
            p(&[1, 1], "simp"),
        ]
    );
}

#[test]
fn then_combinator_on_next_line_continues_the_tactic() {
    // Lean: `<;>` has no column check (probe p05 of tui-1a).
    let src = "theorem t : p := by\n  constructor\n  <;> simp\n  exact h\n";
    let block = only_block(src);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor\n  <;> simp"),
            p(&[0, 0], "constructor"),
            p(&[0, 1], "simp"),
            p(&[1], "exact h"),
        ]
    );
}

#[test]
fn cdot_blocks_nest_by_column() {
    let src = "theorem t : p := by\n  constructor\n  · exact hp\n  · constructor\n    · exact hq\n    . exact hr\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor"),
            p(&[1], "· exact hp"),
            p(&[1, 0], "exact hp"),
            p(&[2], "· constructor\n    · exact hq\n    . exact hr"),
            p(&[2, 0], "constructor"),
            p(&[2, 1], "· exact hq"),
            p(&[2, 1, 0], "exact hq"),
            p(&[2, 2], ". exact hr"),
            p(&[2, 2, 0], "exact hr"),
        ]
    );
    assert!(matches!(block.items()[1].kind, TacticKind::Focus(_)));
}

#[test]
fn case_and_next() {
    let src = "theorem t : p := by\n  constructor\n  case right => exact hq\n  case' left | foo x =>\n    simp\n    exact hp\n  next h0 => simp [h0]\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor"),
            p(&[1], "case right => exact hq"),
            p(&[1, 0], "exact hq"),
            p(&[2], "case' left | foo x =>\n    simp\n    exact hp"),
            p(&[2, 0], "simp"),
            p(&[2, 1], "exact hp"),
            p(&[3], "next h0 => simp [h0]"),
            p(&[3, 0], "simp [h0]"),
        ]
    );
    match &block.items()[2].kind {
        TacticKind::Case { primed, tags, .. } => {
            assert!(*primed);
            let tags: Vec<&str> = tags.iter().map(|t| t.value.as_str()).collect();
            assert_eq!(tags, vec!["left", "|", "foo", "x"]);
        }
        other => panic!("expected case, got {other:?}"),
    }
}

#[test]
fn first_try_repeat_all_any_goals_paren() {
    let src = "theorem t : p := by\n  first\n  | exact Or.inl hq\n  | exact Or.inr hq\n  try contradiction\n  repeat (first | exact hp | constructor)\n  all_goals first | exact hp | exact hq\n  any_goals rfl\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "first\n  | exact Or.inl hq\n  | exact Or.inr hq"),
            p(&[0, 0], "exact Or.inl hq"),
            p(&[0, 1], "exact Or.inr hq"),
            p(&[1], "try contradiction"),
            p(&[1, 0], "contradiction"),
            p(&[2], "repeat (first | exact hp | constructor)"),
            p(&[2, 0], "(first | exact hp | constructor)"),
            p(&[2, 0, 0], "first | exact hp | constructor"),
            p(&[2, 0, 0, 0], "exact hp"),
            p(&[2, 0, 0, 1], "constructor"),
            p(&[3], "all_goals first | exact hp | exact hq"),
            p(&[3, 0], "first | exact hp | exact hq"),
            p(&[3, 0, 0], "exact hp"),
            p(&[3, 0, 1], "exact hq"),
            p(&[4], "any_goals rfl"),
            p(&[4, 0], "rfl"),
        ]
    );
}

#[test]
fn nested_by_in_have_and_terms() {
    let src = "theorem t : p := by\n  have hr : r := by\n    apply hqr\n    exact hq\n  have h2 : q := by simp; ring\n  exact ⟨by omega, (by exact hp : p), show p by exact hp⟩\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "have hr : r := by\n    apply hqr\n    exact hq"),
            p(&[0, 0], "apply hqr"),
            p(&[0, 1], "exact hq"),
            p(&[1], "have h2 : q := by simp; ring"),
            p(&[1, 0], "simp"),
            p(&[1, 1], "ring"),
            p(
                &[2],
                "exact ⟨by omega, (by exact hp : p), show p by exact hp⟩"
            ),
            p(&[2, 0], "omega"),
            p(&[2, 1], "exact hp"),
            p(&[2, 2], "exact hp"),
        ]
    );
}

#[test]
fn nested_by_at_block_column_is_empty() {
    // Lean (probe p02 of tui-1a): the nested `by` of `have` compares with the column of the
    // tactic sequence, so a tactic there is the next tactic of the outer block.
    let src = "theorem t : p := by\n  have h : p := by\n  exact hp\n";
    let block = only_block(src);
    assert_eq!(
        shape(&block),
        vec![p(&[0], "have h : p := by"), p(&[1], "exact hp")]
    );
    let nested = block.nested_blocks();
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].seq.kind, SeqKind::Empty);
}

#[test]
fn by_at_command_column_is_empty() {
    // Lean (probe p01): `by` then a tactic in the column of the command gives an empty block.
    let src = "theorem t : True := by\ntrivial\n";
    let (decls, _errors) = parse_file(src);
    let blocks = decls[0].value.tactic_blocks();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].seq.kind, SeqKind::Empty);
    assert_eq!(blocks[0].text, "by");
}

#[test]
fn application_argument_in_block_column_is_a_new_tactic() {
    // Lean (probe p04): `apply h` then `0` in the column of the sequence: `0` is no argument.
    let src = "theorem t : p := by\n  exact\n    hp\n  apply h\n  exact hq\n";
    let block = only_block(src);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "exact\n    hp"),
            p(&[1], "apply h"),
            p(&[2], "exact hq")
        ]
    );
}

#[test]
fn non_ascii_spans_byte_for_byte() {
    let src = "-- αβγ\ntheorem t (h𝔸 : 𝔸) : 𝔸 ∧ 𝔹 := by\n  constructor\n  exact h𝔸 -- 𝔸 comment\n  · intro _ hₙ; exact hₙ hₚ\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "constructor"),
            p(&[1], "exact h𝔸"),
            p(&[2], "· intro _ hₙ; exact hₙ hₚ"),
            p(&[2, 0], "intro _ hₙ"),
            p(&[2, 1], "exact hₙ hₚ"),
        ]
    );
    let exact = &block.items()[1];
    let bytes = exact.bytes.expect("bytes");
    // Byte offsets differ from character offsets after the non-ASCII text.
    assert_ne!(bytes.start, exact.span.start);
}

#[test]
fn block_ends_at_closing_paren_and_at_calc_step() {
    let src = "theorem t : a < c := by\n  calc a ≤ b := by simp\n    _ < c := (by exact h₂)\n  exact foo\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "calc a ≤ b := by simp\n    _ < c := (by exact h₂)"),
            p(&[0, 0], "simp"),
            p(&[0, 1], "exact h₂"),
            p(&[1], "exact foo"),
        ]
    );
    // A calc step in the column of the sequence continues the calc (probe p03).
    let src = "theorem t : a < c := by\n  calc a ≤ b := h₁\n  _ < c := h₂\n";
    let block = only_block(src);
    assert_eq!(
        shape(&block),
        vec![p(&[0], "calc a ≤ b := h₁\n  _ < c := h₂")]
    );
}

#[test]
fn block_at_end_of_input() {
    let src = "theorem t : p := by";
    let (decls, _errors) = parse_file(src);
    let blocks = decls[0].value.tactic_blocks();
    assert_eq!(blocks[0].seq.kind, SeqKind::Empty);
    let src = "theorem t : p := by exact hp";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(shape(&block), vec![p(&[0], "exact hp")]);
}

#[test]
fn alternatives_of_cases_and_induction() {
    let src = "theorem t : p := by\n  cases h with\n  | inl hp =>\n    right\n    exact hp\n  | inr hq => left; exact hq\n  induction n with\n  | zero => rfl\n  | succ k ih => _\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(
                &[0],
                "cases h with\n  | inl hp =>\n    right\n    exact hp\n  | inr hq => left; exact hq"
            ),
            p(&[0, 0], "right"),
            p(&[0, 1], "exact hp"),
            p(&[0, 2], "left"),
            p(&[0, 3], "exact hq"),
            p(&[1], "induction n with\n  | zero => rfl\n  | succ k ih => _"),
            p(&[1, 0], "rfl"),
        ]
    );
    match &block.items()[1].kind {
        TacticKind::Call(call) => {
            let alts: Vec<&TacticArg> = call
                .args
                .iter()
                .filter(|a| matches!(a, TacticArg::Alt(_)))
                .collect();
            assert_eq!(alts.len(), 2);
            match alts[1] {
                TacticArg::Alt(alt) => assert!(matches!(alt.rhs, AltRhs::Hole(_))),
                _ => unreachable!(),
            }
        }
        other => panic!("expected a call, got {other:?}"),
    }
}

#[test]
fn tactic_arguments_keep_their_structure() {
    let src = "theorem t : p := by\n  simp only [foo, ← bar] at h ⊢\n  rw [h] at h'\n  exact hp\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    let calls: Vec<&TacticNode> = block.items().iter().collect();
    match &calls[2].kind {
        TacticKind::Call(call) => {
            assert_eq!(call.name, "exact");
            assert!(matches!(call.args.as_slice(), [TacticArg::Term(_)]));
        }
        other => panic!("expected a call, got {other:?}"),
    }
    match &calls[0].kind {
        TacticKind::Call(call) => {
            assert_eq!(call.name, "simp");
            let tokens: Vec<String> = call
                .args
                .iter()
                .filter_map(|a| match a {
                    TacticArg::Token(t) => Some(t.value.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                tokens,
                vec!["only", "[", "foo", ",", "←", "bar", "]", "at", "h", "⊢"]
            );
        }
        other => panic!("expected a call, got {other:?}"),
    }
}

#[test]
fn texts_without_source_are_rebuilt_from_tokens() {
    let tokens = crate::Lexer::new("by\n  constructor\n  exact ⟨hp, hq⟩").tokenize();
    let mut parser = Parser::new(tokens);
    let block = parser.parse_tactic_block().expect("block");
    assert!(!block.text_is_exact);
    assert_eq!(block.step_texts(), vec!["constructor", "exact ⟨hp, hq⟩"]);
    assert!(block.items().iter().all(|n| n.bytes.is_none()));
}

#[test]
fn by_block_term_display_is_one_line() {
    let src = "theorem t : p := by\n  constructor\n  exact hp\n";
    let (decls, _) = parse_file(src);
    let exprs = decls[0].value.exprs();
    let by = exprs
        .iter()
        .find(|e| matches!(e.value, SurfaceExpr::ByTactic(_)))
        .expect("a by block");
    assert_eq!(by.value.to_string(), "(by constructor; exact hp)");
}

#[test]
fn show_and_suffices_keep_their_blocks() {
    // Lean (probe p08 of tui-1a): `showRhs := fromTerm <|> byTactic'`, used by the terms
    // `show T by tacs` and `suffices h : T by tacs`; the tactic `suffices` holds a nested block.
    let src = "theorem g2 (p : Prop) (hp : p) : p :=\n  show p by\n    exact hp\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(block.text, "by\n    exact hp");
    assert_eq!(shape(&block), vec![p(&[0], "exact hp")]);

    let src = "theorem g5 (p : Prop) (hp : p) : p := by\n  exact show p by exact hp\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![p(&[0], "exact show p by exact hp"), p(&[0, 0], "exact hp")]
    );
    match &block.items()[0].kind {
        TacticKind::Call(call) => match call.args.as_slice() {
            [TacticArg::Term(term)] => match &term.value {
                SurfaceExpr::Show(_, rhs) => {
                    assert!(matches!(rhs.value, SurfaceExpr::ByTactic(_)))
                }
                other => panic!("expected show, got {other:?}"),
            },
            other => panic!("expected one term, got {other:?}"),
        },
        other => panic!("expected a call, got {other:?}"),
    }

    let src = "theorem g4 (p q : Prop) (hp : p) (hpq : p → q) : q := by\n  suffices h : p by exact hpq h\n  exact hp\n";
    let block = only_block(src);
    assert_texts_match_source(src, &block);
    assert_eq!(
        shape(&block),
        vec![
            p(&[0], "suffices h : p by exact hpq h"),
            p(&[0, 0], "exact hpq h"),
            p(&[1], "exact hp"),
        ]
    );

    // A term-mode `suffices` has a body (Lean's `optSemicolon term`) and is Lean's expansion
    // `have h : T := body; rhs` (`expandSuffices`).
    for (src, name, rhs_is_block) in [
        ("suffices h : p by exact hpq h\nhp", "h", true),
        ("suffices h : p from hpq\nhp", "h", false),
        ("suffices p by\n  exact hpq h\nhp", "this", true),
    ] {
        let mut parser = Parser::from_source(src);
        let expr = parser.parse_expr().expect("suffices term");
        match &expr.value {
            SurfaceExpr::Have(n, _, body, rhs) => {
                assert!(
                    matches!(&body.value, SurfaceExpr::Var(v) if v == "hp"),
                    "{src}"
                );
                assert_eq!(n, name, "{src}");
                assert_eq!(
                    matches!(rhs.value, SurfaceExpr::ByTactic(_)),
                    rhs_is_block,
                    "{src}"
                );
            }
            other => panic!("expected suffices for {src:?}, got {other:?}"),
        }
        assert!(parser.is_eof(), "{src}: the whole input is read");
    }
}

#[test]
fn planted_fault_no_newline_layout_is_caught() {
    // G-c: with the newline-layout rule dropped, a line break no longer separates tactics:
    // these expectations of `multi_line_block_one_element_per_tactic` and of the fixture
    // comparison break.
    let src = "theorem t (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  exact hp\n  exact hq\n";
    let faulty = with_fault(Fault::NoNewlineLayout, || shape(&only_block(src)));
    assert_ne!(
        faulty,
        vec![
            p(&[0], "constructor"),
            p(&[1], "exact hp"),
            p(&[2], "exact hq")
        ]
    );
    assert_eq!(faulty, vec![p(&[0], "constructor\n  exact hp\n  exact hq")]);
    let report = with_fault(Fault::NoNewlineLayout, fixture_report);
    assert_ne!(report.mismatched, Vec::<String>::new());
    assert_eq!(report.mismatched, FAULT_MISMATCHED_DECLS.to_vec());
}

/// The declarations whose tactics differ from Lean's when [`Fault::NoNewlineLayout`] is
/// planted (fixture, declaration). The release fixer of round 3 added the five `r3j` entries of
/// the fixture `r3j_failed_run` and the seven of `r3j_aborted_runs` (new fixtures; no earlier
/// entry moved).
const FAULT_MISMATCHED_DECLS: &[&str] = &[
    "gk01 k_exfalso",
    "gk01 k_clear",
    "gk01 k_revert",
    "gk01 k_subst",
    "gk01 k_symm",
    "gk01 k_funext",
    "gk01 k_change",
    "gk01 k_simp_at",
    "gk01 k_ext",
    "gk02 and_comm'",
    "gk02 or_comm'",
    "gk02 imp_trans'",
    "gk02 demorgan",
    "gk02 and_assoc'",
    "gk02 iff_swap",
    "gk02 modus",
    "gk02 bool_cases",
    "gk03 b3",
    "gk03 n1",
    "gk03 u1",
    "gk03 o1",
    "gk03 l1",
    "gk03 pr",
    "gk03 e1",
    "gk03 eq1",
    "gk03 or3",
    "gk03 ob",
    "gk04 s11",
    "gk04 s13",
    "gk04 s16",
    "gk04 s22",
    "gk05 bool_cases",
    "gk05 and_assoc'",
    "gk05 k_subst",
    "gk05 k_simp_at",
    "gk05 pr",
    "gk05 u1",
    "gk05 demorgan",
    "gk05 or3",
    "gk05 eq1",
    "gk10 t1",
    "gk10 t2",
    "gk10 t5",
    "gk10 t6",
    "gk12 m5",
    "gk12 m7",
    "gk12 m10",
    "gk12 m12",
    "gk12 m13",
    "gk12 m15",
    "gk12 m16",
    "gk12 m17",
    "gk12 m18",
    "gk13 a8",
    "p02 t_exfalso_then_exact",
    "p02 t_constructor_iff",
    "p10 g8",
    "p11 pg1",
    "p11 pg2",
    "p12 pg1",
    "p13 t_rename",
    "p13 t_rewrite",
    "p13 t_rewrite_rev",
    "p14 h1",
    "p14 h2",
    "p14 Ns.h8",
    "p14 h14",
    "p1 t1",
    "p2 t2",
    "p4 t4",
    "p4 t5",
    "p5 s1",
    "p5 s3",
    "p7 l2",
    "p9 g2",
    "p9 g4",
    "p9 g5",
    "p9 g6",
    "r2 refine_exists",
    "r2 apply_exists",
    "r2 constructor_exists",
    "r2 exists_right",
    "r2 refine_and",
    "r2 case_body_below",
    "r2 next_body_below",
    "r3 e2",
    "r3 e3",
    "r3 e4",
    "r3 e6",
    "r3 e10",
    "r3 e15",
    "r3 U.ok9",
    "r3 m1",
    "r3 m2",
    "r3 m3",
    "r3 Geo.and_swap",
    "r3e nested_unfinished",
    "r3e w9",
    "r3e w10",
    "r3e w13",
    "r3e w14",
    "r3e w16",
    "r3e <anonymous>",
    "r3e h11",
    "r3e h12",
    "r3e s1",
    "r3e s2",
    "r3e s3",
    "r3e s4",
    "r3e a2",
    "r3e e3",
    "r3e rn7",
    "r3e tag_many",
    "r3e tag_one",
    "r3e tag_none",
    "r3e then_none",
    "r3e next_none",
    "r3e focus_none",
    "r3e extra_exact",
    "r3e unfinished",
    "r3f r1",
    "r3f r2",
    "r3f r4",
    "r3f r5",
    "r3f rp2",
    // r3g: the declarations whose block has two or more top-level tactics on separate lines
    // (ap11, sp1-sp8); every other r3g block holds one tactic, which the fault cannot change.
    "r3g ap11",
    "r3g sp1",
    "r3g sp2",
    "r3g sp3",
    "r3g sp4",
    "r3g sp5",
    "r3g sp6",
    "r3g sp7",
    "r3g sp8",
    // r3i (tui-r3-fix4): the declarations of `r3i_not_run` and `r3i_repeat_runs`, whose blocks
    // have two or more top-level tactics on separate lines; every other r3i block holds one
    // tactic or is term mode.
    "r3i nr_unsupported",
    "r3i nr_failed",
    "r3i nr_bullet",
    "r3i nr_try",
    "r3i nr_nested",
    "r3i nr_case",
    "r3i rr1",
    "r3i rr2",
    "r3i rr3",
    "r3j ar1",
    "r3j ar2",
    "r3j ar5",
    "r3j ar6",
    "r3j ar7",
    "r3j ar8",
    "r3j ar9",
    "r3j fr1",
    "r3j fr3",
    "r3j fr4",
    "r3j fr6",
    "r3j fr7",
    "s03 imp_trans",
    "s03 imp_self_intros",
    "s03 and_intro_refine",
    "s03 iff_constructor",
    "s04 or_swap_cases",
    "s04 and_swap_rcases",
    "s04 exists_obtain",
    "s04 exfalso_absurd",
    "s04 or_cases_plain",
    "s05 length_append_ind",
    "s05 simp_hyp",
    "s06 have_chain",
    "s06 show_goal",
    "s06 specialize_hyp",
    "s06 have_this",
    "s06 nested_have_by",
    "s07 bullets",
    "s07 case_tags",
    "s07 next_blocks",
    "s08 try_then",
    "s08 all_goals_first",
    "s08 any_goals_rfl",
    "s09 forall_exists_swap",
    "s09 iff_not_not",
    "s10 fail_mid",
    "s10 fail_then_more",
    "s11 fail_in_bullet",
    "s11 fail_in_have",
    "s11 fail_in_case",
    "s12 unfinished",
    "s12 with_sorry_tactic",
    "s12 unfinished_bullet",
    "s16 Point.add_origin",
    "s16 double_eq",
    "s17 refine_nested",
    "v01 chain_long",
    "v01 or_shuffle",
    "v01 iff_trans'",
    "v01 <anonymous>",
    "v02 deep_bullets",
    "v02 deep_cases",
    "v02 mixed_focus",
    "v02 next_nested",
    "v03 try_fail_then",
    "v03 repeat_constructor",
    "v03 any_goals_some",
    "v03 all_goals_fail",
    "v04 have_three",
    "v04 show_then",
    "v04 have_anon",
    "v05 zero_add'",
    "v05 cases_anon",
    "v05 rcases_deep",
    "v06 fail_first",
    "v06 fail_last",
    "v06 fail_in_deep_bullet",
    "v06 fail_in_case",
    "v06 fail_in_have3",
    "v06 fail_in_next",
    "v07 uses_funext",
    "v07 uses_subst",
    "v07 uses_exfalso",
    "v07 unsolved_two",
    "v07 with_sorry",
    "v07 unsolved_in_bullet",
    "v08 broken_by",
    "v08 after_broken",
    "v08 after_oops",
    "v13 αβ_comm",
    "v13 café",
    "v13 ω_imp",
    "v14 crlf_one",
    "v14 crlf_two",
    "v19 fail_first",
    "v19 fail_last",
    "v19 fail_in_deep_bullet",
    "v19 fail_in_case",
    "v19 fail_in_have3",
    "v19 fail_in_next",
];

/// Declarations of the step fixtures that the present parser does not parse (their tactics are
/// not compared). Pinned: the comparison fails when the list changes.
const UNPARSED_FIXTURE_DECLS: &[&str] = &[
    // Real Lean stops the command at a parse error inside the block (its written tactics end
    // there); the present parser reads on. `absurd h` and `trans b` are Mathlib tactics
    // (core Lean: parse error), `frobnicate` is no tactic at all (OxiLean: the named
    // outcome `unsupported tactic`). (`v10 also_fine`, the block after an unterminated string,
    // parses since S2-03: as in Lean (`strLitFnAux`, `parseCommand`'s recovery), the error stands
    // at the opening quote and reading goes on after it, so the next command is read.)
    "gk01 k_absurd",
    "gk01 k_trans",
    // An unclosed bracket in a tactic before the next command (`r3_unclosed_bracket`): Lean
    // reports the error at that command's first token and elaborates the partial syntax;
    // OxiLean's command does not parse.
    "r3 a",
    "r3 c",
    // An unterminated string inside a tactic block (`r3h_lit_tactic`, S2-03): Lean reports it at
    // its quote and keeps the partial command (the block cut there); OxiLean's command does not
    // parse.
    "r3h t_str",
    "v07 unknown_name",
];

/// The result of comparing every step fixture with the parser.
struct FixtureReport {
    /// `fixture decl` of the declarations whose written tactics differ from Lean's.
    mismatched: Vec<String>,
    /// `fixture decl` of the declarations with Lean tactics that the parser did not parse.
    unparsed: Vec<String>,
    /// The differences, for the failure message.
    details: Vec<String>,
    /// Number of Lean tactic records compared.
    compared: usize,
}

fn fixture_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("oxilean-elab")
        .join("tests")
        .join("fixtures")
        .join("steps")
}

/// Lean's tactic records of one fixture, by declaration (in file order).
fn lean_tactics(jsonl: &str) -> Vec<(String, Vec<Written>)> {
    let mut out: Vec<(String, Vec<Written>)> = Vec::new();
    for line in jsonl.lines() {
        let rec = json_field(line, "rec");
        if rec.as_deref() != Some("tactic") {
            continue;
        }
        let decl = json_field(line, "decl").unwrap_or_else(|| "<anonymous>".to_string());
        let path = json_list(line, "\"path\":");
        let bytes = json_list(line, "\"byte\":");
        let text = json_field(line, "text").unwrap_or_default();
        let entry = (path, (bytes[0], bytes[1]), text);
        match out.last_mut() {
            Some((name, list)) if *name == decl => list.push(entry),
            _ => out.push((decl, vec![entry])),
        }
    }
    out
}

/// The string value of `"key":"…"` in a JSON line (with the escapes the oracle writes).
fn json_field(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = line.find(&pat)? + pat.len();
    let mut out = String::new();
    let mut chars = line[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// The numbers of the first `[…]` list after `key` in a JSON line.
fn json_list(line: &str, key: &str) -> Vec<usize> {
    let Some(start) = line.find(key) else {
        return Vec::new();
    };
    let rest = &line[start + key.len()..];
    let end = rest.find(']').unwrap_or(rest.len());
    rest[..end]
        .trim_start_matches('[')
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

/// Compare the written tactics of every step fixture with Lean's records.
fn fixture_report() -> FixtureReport {
    let dir = fixture_dir();
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("fixture directory {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "lean"))
        .collect();
    entries.sort();
    assert!(entries.len() >= 17, "the step fixtures are present");
    let mut report = FixtureReport {
        mismatched: Vec::new(),
        unparsed: Vec::new(),
        details: Vec::new(),
        compared: 0,
    };
    for lean_path in entries {
        let stem = lean_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let src = std::fs::read_to_string(&lean_path).expect("fixture source");
        let jsonl = std::fs::read_to_string(dir.join(format!("{stem}.steps.jsonl")))
            .expect("fixture records");
        let fixture = stem.split('_').next().unwrap_or_default().to_string();
        let decls = parse_file_flat(&src);
        // Our blocks: the command they are in, their written tactics, their number of
        // top-level items.
        let ours: Vec<(usize, Vec<Written>, usize)> = decls
            .iter()
            .enumerate()
            .flat_map(|(i, d)| {
                d.value
                    .tactic_blocks()
                    .into_iter()
                    .map(move |b| (i, written(b), b.items().len()))
            })
            .collect();
        for (decl, theirs) in lean_tactics(&jsonl) {
            report.compared += theirs.len();
            let lo = theirs.iter().map(|t| t.1 .0).min().unwrap_or(0);
            let hi = theirs.iter().map(|t| t.1 .1).max().unwrap_or(0);
            // The top-level tactics are numbered across the blocks of the declaration, as
            // Lean's paths are (`r3_local_layout a8`: `have h : p := by exact hp` then
            // `by exact h`), per command.
            let mut mine: Vec<Written> = Vec::new();
            let mut offset = 0;
            let mut command = None;
            for (decl_index, block, items) in &ours {
                let inside: Vec<&Written> = block
                    .iter()
                    .filter(|t| t.1 .0 >= lo && t.1 .1 <= hi)
                    .collect();
                if inside.is_empty() {
                    continue;
                }
                if command != Some(*decl_index) {
                    command = Some(*decl_index);
                    offset = 0;
                }
                for t in inside {
                    let mut t = t.clone();
                    if let Some(first) = t.0.first_mut() {
                        *first += offset;
                    }
                    mine.push(t);
                }
                offset += items;
            }
            if mine.is_empty() {
                report.unparsed.push(format!("{fixture} {decl}"));
                continue;
            }
            if mine != theirs {
                report.mismatched.push(format!("{fixture} {decl}"));
                report.details.push(format!(
                    "{fixture} {decl}\n  lean: {theirs:?}\n  ours: {mine:?}"
                ));
            }
        }
    }
    report
}

#[test]
fn step_fixtures_match_lean_tactics() {
    if crate::test_data::absent() {
        return;
    }
    let report = fixture_report();
    assert!(
        report.compared >= 184,
        "compared {} records",
        report.compared
    );
    assert_eq!(
        report.unparsed,
        UNPARSED_FIXTURE_DECLS.to_vec(),
        "declarations not parsed"
    );
    assert!(
        report.mismatched.is_empty(),
        "tactics differ from Lean:\n{}",
        report.details.join("\n")
    );
}
