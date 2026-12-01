//! Planted faults for the leaf read-back of the study fixtures (`tests/study/readback.rs`): the
//! read-back must fail when the token table lacks a token, when a tree holds a synthetic atom or
//! covers the wrong range, and when a raw leaf stands where its primitive cannot read it. Each
//! fault asserts the exact failures it causes (which leaf, which check), so a fault caught for
//! another reason fails the test (W8 leftovers, L6).

#[path = "study/readback.rs"]
mod readback;
#[path = "study/mod.rs"]
mod study;

use readback::{token_table, Source};
use study::Fixture;

/// The first command of a class-A file with its state, for the planted faults below.
fn first_definition() -> (Fixture, study::State, usize) {
    let f = study::load_all()
        .into_iter()
        .find(|f| f.row.id == "s01_selection")
        .expect("s01_selection is a fixture");
    let states = f.states();
    let i = f
        .commands
        .iter()
        .position(|c| c.tree.contains("\":=\"") && c.errors.is_empty())
        .expect("a command with `:=`");
    let state = states[i].clone();
    (f, state, i)
}

#[test]
fn the_read_back_fails_without_a_token_of_the_table() {
    let (f, mut state, i) = first_definition();
    let c = &f.commands[i];
    let tree = readback::tree(&c.tree);
    let mut source = Source::new(&f.input, "s01_selection.lean", token_table(&state.tokens));
    assert!(source
        .read_command(&tree, c.range, None, "intact")
        .failures
        .is_empty());
    assert!(state.tokens.remove(":="));
    let mut source = Source::new(&f.input, "s01_selection.lean", token_table(&state.tokens));
    let rep = source.read_command(&tree, c.range, None, "planted");
    assert_eq!(
        rep.failures,
        ["planted: leaf 5 \":=\" at 21: read Ok((\":\", 21, 22, 22, false))"],
        "a table without `:=` reads `:` where the tree has `:=`"
    );
}

#[test]
fn the_read_back_fails_on_a_synthetic_or_moved_leaf() {
    let (f, state, i) = first_definition();
    let c = &f.commands[i];
    let table = token_table(&state.tokens);
    // A synthetic atom: `:=` written as `=`.
    let planted = c.tree.replacen("\":=\"", "\"=\"", 1);
    let mut source = Source::new(&f.input, "s01_selection.lean", table.clone());
    let f1 = source
        .read_command(&readback::tree(&planted), c.range, None, "planted")
        .failures;
    assert_eq!(
        f1,
        [
            "planted: leaf 5 \"=\" at 21: read Ok((\":=\", 21, 23, 24, false))",
            "planted: last leaf ends at 20, the command at 25"
        ]
    );
    // The right leaves over the wrong range: the command one byte longer.
    let rep = source.read_command(
        &readback::tree(&c.tree),
        [c.range[0], c.range[1] + 1],
        None,
        "planted",
    );
    assert_eq!(
        rep.failures,
        ["planted: last leaf ends at 25, the command at 26"]
    );
    // A probe whose tree does not hold the whole input.
    let source = Source::new("x y", "<input>", table);
    let f3 = source.read_probe(&readback::tree("x"), "planted").failures;
    assert_eq!(f3, ["planted: reading stops at 2 of 3"]);
}

/// The toolchain token table.
fn core_table() -> oxilean_syntax::token::TokenTable {
    let tokens = oxilean_syntax::grammar::embedded::CORE_TOKENS
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    token_table(&tokens)
}

/// The read-back failures of the probe `input` with the tree `tree`.
fn failures(input: &str, tree: &str) -> Vec<String> {
    let source = Source::new(input, "<input>", core_table());
    source.read_probe(&readback::tree(tree), "planted").failures
}

#[test]
fn raw_ch_reads_only_at_the_end_of_the_previous_leaf() {
    let tree = r#"(Lean.Parser.Term.doubleQuotedName "`" "`" foo)"#;
    assert!(
        failures("``foo", tree).is_empty(),
        "the intact name reads back"
    );
    // `checkNoWsBefore >> rawCh '`'`: no space between the two backquotes.
    assert_eq!(
        failures("` `foo", tree),
        ["planted: leaf 1 \"`\" (RawCh) not at 2: \"`foo\""]
    );
}

#[test]
fn a_plain_doc_body_never_starts_after_a_comment() {
    let intact = r#"(Lean.Parser.Command.docComment "/--" (Lean.Parser.Command.commentBody "/- c -/ x " "-/"))"#;
    assert!(
        failures("/-- /- c -/ x -/", intact).is_empty(),
        "the intact comment reads back"
    );
    // `docCommentOpen` cuts the comment off the opener's trailing text: the body holds it.
    let planted =
        r#"(Lean.Parser.Command.docComment "/--" (Lean.Parser.Command.commentBody "x " "-/"))"#;
    assert_eq!(
        failures("/-- /- c -/ x -/", planted),
        ["planted: leaf 1 \"x \" (CommentBody) not at 12: \"x -/\""]
    );
}
