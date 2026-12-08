//! A tactic sequence whose first token is the last token before a block comment that never ends
//! ([`SeqKind::Unfinished`]).
//!
//! Lean's whitespace parser fails after the token ("unterminated comment"), so the token parser
//! of `tacticSeqBracketed` (the first alternative of `tacticSeq` and `tacticSeqIndentGt`) fails
//! past the start and no other alternative is tried: the block holds a broken bracketed sequence
//! with the token and no tactic. The expectations are real Lean's records in
//! `tui-r2-parse-work/lean/v09/` of the hand-over (and the fixture `v09_unterminated_comment` of
//! the step oracle): `c1` / `c4` / `c6` / `c7` read their tactics, `d2` / `d4` / `d5` / `v09`
//! have no written tactic, `d3` keeps the bullet and its sequence is the broken one.

use super::*;
use crate::tactic_parser::block::{SeqKind, TacticBlock, TacticKind, TacticNode};
use crate::tactic_parser::faults::{with_fault, Fault};

/// The kind and tactic texts of the top-level `by` block of the only command of `src`, and the
/// text of the sequence's span.
fn block_of(src: &str) -> (SeqKind, Vec<String>, String) {
    let mut parser = Parser::from_source(src);
    let decl = match parser.parse_decl() {
        Ok(decl) => decl,
        Err(e) => panic!("{e}"),
    };
    assert!(parser.is_eof(), "input left after the command");
    let blocks = decl.value.tactic_blocks();
    assert_eq!(blocks.len(), 1);
    let seq = &blocks[0].seq;
    let text = src
        .chars()
        .skip(seq.span.start)
        .take(seq.span.end - seq.span.start)
        .collect();
    (seq.kind, blocks[0].step_texts(), text)
}

#[test]
fn the_first_token_before_the_comment_is_a_broken_sequence() {
    for (name, src, token) in [
        (
            "v09",
            "theorem second (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  /- this comment never ends\n  exact hp\n",
            "constructor",
        ),
        (
            "d2",
            "theorem b (p q : Prop) (hp : p) (hq : q) : p ∧ q := by constructor /- never ends\n",
            "constructor",
        ),
        ("d4", "theorem d : True := by\n  trivial\n  /- never ends\n", "trivial"),
        (
            "d5",
            "theorem e (p : Prop) (hp : p) : p := by\n  exact\n  /- never ends\n",
            "exact",
        ),
    ] {
        let (kind, tactics, text) = block_of(src);
        assert_eq!(kind, SeqKind::Unfinished, "{name}");
        assert!(tactics.is_empty(), "{name}: {tactics:?}");
        assert_eq!(text, token, "{name}");
    }
}

#[test]
fn a_comment_after_a_later_token_keeps_the_tactics() {
    for (name, src, expected) in [
        (
            "c1",
            "theorem a (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  exact hp\n  /- never ends\n",
            vec!["constructor", "exact hp"],
        ),
        (
            "c4",
            "theorem d (p : Prop) (hp : p) : p := by\n  exact hp\n/- never ends\n",
            vec!["exact hp"],
        ),
        (
            "c7",
            "theorem g (p : Prop) (hp : p) : p := by\n  exact (hp) /- never ends\n",
            vec!["exact (hp)"],
        ),
    ] {
        let (kind, tactics, _) = block_of(src);
        assert_eq!(kind, SeqKind::Indented, "{name}");
        assert_eq!(tactics, expected, "{name}");
    }
}

#[test]
fn a_bullet_keeps_the_broken_sequence() {
    let src = "theorem c (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  · constructor\n  /- never ends\n";
    let (_, tactics, _) = block_of(src);
    assert_eq!(tactics, vec!["constructor", "· constructor"]);
    let mut parser = Parser::from_source(src);
    let decl = match parser.parse_decl() {
        Ok(decl) => decl,
        Err(e) => panic!("{e}"),
    };
    let block = decl.value.tactic_blocks()[0];
    let crate::TacticKind::Focus(inner) = &block.seq.items[1].kind else {
        panic!("not a bullet: {:?}", block.seq.items[1].kind);
    };
    assert_eq!(inner.kind, SeqKind::Unfinished);
    assert!(inner.items.is_empty());
}

#[test]
fn planted_fault_unfinished_sequence_read_as_a_tactic_is_caught() {
    let src = "theorem d : True := by\n  trivial\n  /- never ends\n";
    let (kind, tactics, _) = with_fault(Fault::UnfinishedSeqRead, || block_of(src));
    assert_eq!(kind, SeqKind::Indented);
    assert_eq!(
        tactics,
        vec!["trivial"],
        "the fault reads the token as Lean does not"
    );
}

/// The top-level `by` block of the only command of `src`.
fn only_block(src: &str) -> TacticBlock {
    let mut parser = Parser::from_source(src);
    let decl = match parser.parse_decl() {
        Ok(decl) => decl,
        Err(e) => panic!("{e}"),
    };
    assert!(parser.is_eof(), "input left after the command");
    let blocks = decl.value.tactic_blocks();
    assert_eq!(blocks.len(), 1);
    blocks[0].clone()
}

const P: &str = "theorem t (p : Prop) (hp : p) : p :=";
const PQ: &str = "theorem t (p q : Prop) (hp : p) (hq : q) : p \u{2227} q := by";

/// `by` right before the comment: Lean keeps the `by` atom alone (`tui-r3-parse-work/p4c/c2a`,
/// `c2b`, `c2e`: "elaboration function for `by` has not been implemented" at `by`).
#[test]
fn a_by_right_before_the_comment_has_no_sequence() {
    for src in [
        format!("{P} by /- never ends\n"),
        format!("{P} by\n  exact by /- never ends\n"),
        "def t : Nat := by\n  /- never ends\n".to_string(),
    ] {
        let mut parser = Parser::from_source(&src);
        let decl = match parser.parse_decl() {
            Ok(decl) => decl,
            Err(e) => panic!("{src}: {e}"),
        };
        let blocks = decl.value.tactic_blocks();
        let mut all: Vec<&TacticBlock> = blocks.clone();
        for b in &blocks {
            all.extend(b.nested_blocks());
        }
        let missing: Vec<_> = all
            .iter()
            .filter(|b| b.seq.kind == SeqKind::Missing)
            .collect();
        assert_eq!(missing.len(), 1, "{src}");
        let span = &missing[0].seq.span;
        let text: String = src
            .chars()
            .skip(span.start)
            .take(span.end - span.start)
            .collect();
        assert_eq!(text, "by", "{src}");
    }
}

/// A later tactic of a sequence on its own line, right before the comment: the sequence ends
/// before it and it does not run (`p4c/d1a`, `d1b`, `d1c`, `d1e`, `d1f`).
#[test]
fn a_later_tactic_right_before_the_comment_is_cut_from_the_block() {
    for (src, tactics, token) in [
        (
            format!("{PQ}\n  constructor\n  exact hp\n  skip\n  /- never ends\n"),
            vec!["constructor", "exact hp"],
            "skip",
        ),
        (
            format!("{P} by\n  skip\n  trivial\n  /- never ends\n"),
            vec!["skip"],
            "trivial",
        ),
        (
            format!("{PQ}\n  constructor\n  exact hp\n  exact\n  /- never ends\n"),
            vec!["constructor", "exact hp"],
            "exact",
        ),
        (
            format!("{P} by\n  exact hp\n  rfl\n  /- never ends\n"),
            vec!["exact hp"],
            "rfl",
        ),
    ] {
        let block = only_block(&src);
        assert_eq!(block.step_texts(), tactics, "{src}");
        assert_eq!(
            block.cut_token.as_ref().map(|t| t.value.as_str()),
            Some(token),
            "{src}"
        );
        assert!(
            block.text.trim_end().ends_with(tactics[tactics.len() - 1]),
            "{src}"
        );
    }
}

/// After `;` and as the right operand of `<;>`, the token is a bare token where a tactic belongs
/// (`p4c/d1d`, `d6a`, `d6b`: "Unexpected tactic" at it); a two-token operand is a tactic
/// (`d6f`).
#[test]
fn a_token_after_a_separator_right_before_the_comment_is_bare() {
    for (src, token) in [
        (
            format!("{P} by\n  skip; trivial\n  /- never ends\n"),
            "trivial",
        ),
        (
            format!("{P} by\n  skip <;> assumption\n  /- never ends\n"),
            "assumption",
        ),
        (
            format!("{PQ}\n  constructor <;> assumption\n  /- never ends\n"),
            "assumption",
        ),
    ] {
        let block = only_block(&src);
        // A bare token is no written tactic (`TacticBlock::tactics` leaves it out): found in the
        // tree.
        assert!(
            block
                .tactics()
                .iter()
                .all(|t| t.node.kind != TacticKind::Bare),
            "{src}"
        );
        assert_eq!(bare_texts(&block), vec![token.to_string()], "{src}");
        assert!(block.cut_token.is_none(), "{src}");
    }
    let block = only_block(&format!("{P} by\n  skip <;> exact hp\n  /- never ends\n"));
    assert!(bare_texts(&block).is_empty());
}

/// The texts of the bare tokens in the tree of `block`.
fn bare_texts(block: &TacticBlock) -> Vec<String> {
    let mut bare = Vec::new();
    let mut todo: Vec<&TacticNode> = block.seq.items.iter().collect();
    while let Some(node) = todo.pop() {
        if node.kind == TacticKind::Bare {
            bare.push(node.text.clone());
        }
        todo.extend(node.children());
    }
    bare
}

#[test]
fn planted_fault_comment_cut_read_as_a_tactic_is_caught() {
    let src = format!("{P} by\n  skip\n  trivial\n  /- never ends\n");
    let block = with_fault(Fault::CommentCutRead, || only_block(&src));
    assert_eq!(
        block.step_texts(),
        vec!["skip", "trivial"],
        "the fault runs the token Lean moves out of the block"
    );
    assert!(block.cut_token.is_none());
    let src = format!("{P} by /- never ends\n");
    let block = with_fault(Fault::CommentCutRead, || only_block(&src));
    assert_eq!(block.seq.kind, SeqKind::Empty);
}
