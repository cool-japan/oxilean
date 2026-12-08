//! **Finding P1 of the W10 review**: a position of the frontend's output can be the text length
//! plus one, as in Lean (`String.next` at the end of the text adds the size of the default
//! character). The positions are Lean's own and are not changed; a consumer that slices the text
//! by one uses [`FileOutput::clamped_byte_offset`].
//!
//! The inputs are the review's eight truncated study fixtures (`tests/fixtures/truncated/`, each
//! a file the long mutation run cut inside an unterminated block comment or string literal), the
//! two inputs real Lean answered (`lean-guarded.sh`: `def ok1 := 1\n/-` gives
//! `2:1: error: unterminated comment`, `def l := "` gives `1:9`; there the command ends inside the text and only the
//! end of input is at its length), and a text with `\r\n`.
//!
//! Expected before the first run: for every fixture the text length is `len`; some command end,
//! the message position and the end-of-input command all lie at `len + 1` (the 8 fixtures of the
//! review: `ends at len+1`, message at `len+1`, end of input `len+1`), every clamped offset is at
//! most `len` and slices the text without a panic.

use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::module::crlf_to_lf;
use oxilean_syntax::syntax::BytePos;
use std::path::PathBuf;
use std::sync::OnceLock;

fn frontend() -> &'static Frontend {
    static FRONTEND: OnceLock<Frontend> = OnceLock::new();
    FRONTEND.get_or_init(|| Frontend::toolchain().expect("the shipped toolchain builds"))
}

fn fixture(index: usize) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/truncated")
        .join(format!("truncated_{index}.lean"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every position the output holds.
fn all_positions(out: &FileOutput) -> Vec<BytePos> {
    let mut v = vec![out.header.output.state.pos];
    for c in &out.commands {
        v.push(c.output.state.pos);
        if let Some((a, b)) = c.range {
            v.push(a);
            v.push(b);
        }
        for m in c.output.messages.iter().chain(&c.effect_messages) {
            v.push(m.pos);
            v.extend(m.end_pos);
        }
    }
    v
}

/// Slices `text` by every clamped position; returns how many positions lay past the end.
fn slice_everything(text: &str, out: &FileOutput) -> usize {
    let normalized = crlf_to_lf(text);
    assert_eq!(out.text_len, normalized.len());
    let mut past = 0;
    for p in all_positions(out) {
        let at = out.clamped_byte_offset(p);
        assert!(at <= normalized.len());
        // Slicing panics off a character boundary: this is the consumer's operation.
        let _ = &normalized[..at];
        let _ = &normalized[at..];
        if p.byte_idx() > normalized.len() {
            assert_eq!(
                p.byte_idx(),
                normalized.len() + 1,
                "Lean's overshoot is one byte"
            );
            assert_eq!(at, normalized.len());
            past += 1;
        }
    }
    for i in 0..out.commands.len() {
        let end = out.clamped_command_end(i).expect("command exists");
        let _ = &normalized[..end];
    }
    assert_eq!(out.clamped_command_end(out.commands.len()), None);
    past
}

#[test]
fn review_truncations_are_sliced_by_the_clamping_accessor() {
    for index in 0..8 {
        let text = fixture(index);
        let out = frontend().parse_file(&text, &FileConfig::plain("T.lean"));
        let past = slice_everything(&text, &out);
        assert!(
            past > 0,
            "truncated_{index}: the review's input has a position at len + 1"
        );
        let last = out.commands.last().expect("terminal command");
        assert_eq!(
            last.output.state.pos.byte_idx(),
            text.len() + 1,
            "truncated_{index}"
        );
        assert_eq!(
            out.clamped_command_end(out.commands.len() - 1),
            Some(text.len()),
            "truncated_{index}"
        );
    }
}

#[test]
fn lean_answers_for_the_two_small_inputs() {
    // `lean-guarded.sh`: `trunc_comment.lean:2:1: error: unterminated comment` and, for the
    // string, `1:9` (the same line and column as ours).
    let comment = "def ok1 := 1\n/-";
    let out = frontend().parse_file(comment, &FileConfig::plain("T.lean"));
    let message = &out.commands[0].output.messages[0];
    assert_eq!((message.position.line, message.position.column), (2, 1));
    assert_eq!(message.pos.byte_idx(), comment.len() + 1);
    assert_eq!(out.clamped_byte_offset(message.pos), comment.len());
    slice_everything(comment, &out);

    let string = "def l := \"";
    let out = frontend().parse_file(string, &FileConfig::plain("T.lean"));
    let message = &out.commands[0].output.messages[0];
    assert_eq!((message.position.line, message.position.column), (1, 9));
    // The string literal's error is at its opening quote, inside the text: nothing past the end.
    assert_eq!(
        out.commands[0].output.state.pos.byte_idx(),
        string.len() - 1
    );
    let last = out.commands.last().expect("terminal command");
    assert_eq!(last.output.state.pos.byte_idx(), string.len());
    assert_eq!(
        out.clamped_command_end(out.commands.len() - 1),
        Some(string.len())
    );
    assert_eq!(slice_everything(string, &out), 0);
}

#[test]
fn positions_inside_the_text_are_not_moved_and_crlf_is_normalized_first() {
    let text = "def a := 1\r\ndef b := 2\r\n";
    let out = frontend().parse_file(text, &FileConfig::plain("T.lean"));
    // The positions refer to the text after `crlf_to_lf` (two bytes shorter).
    assert_eq!(out.text_len, text.len() - 2);
    for p in all_positions(&out) {
        assert!(p.byte_idx() <= out.text_len);
        assert_eq!(out.clamped_byte_offset(p), p.byte_idx());
    }
    assert_eq!(slice_everything(text, &out), 0);
}
