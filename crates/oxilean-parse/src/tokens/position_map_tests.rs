//! Tests of the position mapper (gates G-e and G-g of the infoview plan).
//!
//! - G-e: on every step fixture (`crates/oxilean-elab/tests/fixtures/steps`), every character
//!   boundary round-trips through characters, bytes and LSP positions, and every range real Lean
//!   recorded in the fixture's `.steps.jsonl` (UTF-8 bytes plus 0-based line / UTF-16 column)
//!   is reproduced in both directions.
//! - G-g: the planted fault [`Fault::Utf8AsUtf16`] (UTF-8 bytes counted as UTF-16 units) must
//!   break [`oracle_ranges_agree_with_lean`] on the astral lines of `s09_unicode.lean` (lines 22
//!   and 25) and [`non_ascii_line_columns`].

use super::position_map::{LspPosition, PositionMap};
use super::Span;
use crate::tactic_parser::faults::{with_fault, Fault};
use crate::tactic_parser::ByteRange;

/// The step fixtures directory.
fn fixture_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("oxilean-elab")
        .join("tests")
        .join("fixtures")
        .join("steps")
}

/// Every `(name, source, records)` of the step fixtures, in name order.
fn fixtures() -> Vec<(String, String, String)> {
    let dir = fixture_dir();
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("fixture directory {}: {e}", dir.display()));
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".lean"))
        .collect();
    names.sort();
    assert!(
        names.len() >= 17,
        "expected the 17 step fixtures, found {}",
        names.len()
    );
    names
        .into_iter()
        .map(|name| {
            let src =
                std::fs::read_to_string(dir.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            let rec_name = name.replace(".lean", ".steps.jsonl");
            let rec = std::fs::read_to_string(dir.join(&rec_name))
                .unwrap_or_else(|e| panic!("{rec_name}: {e}"));
            (name, src, rec)
        })
        .collect()
}

/// One range real Lean recorded: bytes, start and end position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LeanRange {
    bytes: ByteRange,
    start: LspPosition,
    end: LspPosition,
}

/// Reads the unsigned integer at the start of `s`, returning it and the rest.
fn read_uint(s: &str) -> Option<(usize, &str)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let n = s.get(..digits)?.parse().ok()?;
    Some((n, &s[digits..]))
}

/// Reads `"line":L,"character":C}` at the start of `s`.
fn read_position(s: &str) -> Option<(LspPosition, &str)> {
    let s = s.strip_prefix("\"line\":")?;
    let (line, s) = read_uint(s)?;
    let s = s.strip_prefix(",\"character\":")?;
    let (character, s) = read_uint(s)?;
    let s = s.strip_prefix('}')?;
    Some((LspPosition::new(line as u32, character as u32), s))
}

/// Every range object (`{"byte":[s,e],"start":{…},"end":{…}}`) in the records.
fn lean_ranges(records: &str) -> Vec<LeanRange> {
    let mut out = Vec::new();
    let mut rest = records;
    while let Some(at) = rest.find("\"byte\":[") {
        rest = &rest[at + "\"byte\":[".len()..];
        let parsed = (|| {
            let (s, r) = read_uint(rest)?;
            let r = r.strip_prefix(',')?;
            let (e, r) = read_uint(r)?;
            let r = r.strip_prefix("],\"start\":{")?;
            let (start, r) = read_position(r)?;
            let r = r.strip_prefix(",\"end\":{")?;
            let (end, _) = read_position(r)?;
            Some(LeanRange {
                bytes: ByteRange { start: s, end: e },
                start,
                end,
            })
        })();
        if let Some(range) = parsed {
            out.push(range);
        }
    }
    out
}

/// The mismatches between the mapper and every range Lean recorded, as
/// `fixture line:col what`, plus the number of ranges compared and of ranges whose UTF-16 column
/// differs from the code-point column (the astral coverage).
fn oracle_mismatches() -> (Vec<String>, usize, usize) {
    let mut mismatches = Vec::new();
    let mut compared = 0usize;
    let mut astral = 0usize;
    for (name, src, rec) in fixtures() {
        let map = PositionMap::new(&src);
        for r in lean_ranges(&rec) {
            compared += 1;
            for (byte, pos, which) in [
                (r.bytes.start, r.start, "start"),
                (r.bytes.end, r.end, "end"),
            ] {
                let line_start = map.line_start_byte(pos.line as usize).unwrap_or(src.len());
                let code_points = src
                    .get(line_start..byte)
                    .map(|t| t.chars().count())
                    .unwrap_or(0);
                if code_points != pos.character as usize {
                    astral += 1;
                }
                let got = map.byte_to_lsp(byte);
                if got != pos {
                    mismatches.push(format!(
                        "{name} {}:{} {which}: byte_to_lsp({byte}) = {}:{}",
                        pos.line + 1,
                        pos.character,
                        got.line + 1,
                        got.character
                    ));
                }
                let back = map.lsp_to_byte(pos);
                if back != byte {
                    mismatches.push(format!(
                        "{name} {}:{} {which}: lsp_to_byte = {back}, Lean {byte}",
                        pos.line + 1,
                        pos.character
                    ));
                }
            }
        }
    }
    (mismatches, compared, astral)
}

#[test]
fn oracle_ranges_agree_with_lean() {
    if crate::test_data::absent() {
        return;
    }
    let (mismatches, compared, astral) = oracle_mismatches();
    assert!(compared >= 1000, "only {compared} Lean ranges found");
    assert!(
        astral >= 4,
        "only {astral} positions after an astral character"
    );
    assert!(
        mismatches.is_empty(),
        "{} mismatches: {:#?}",
        mismatches.len(),
        mismatches
    );
}

/// The failures of the explicit non-ASCII expectations (empty when all hold).
fn non_ascii_failures() -> Vec<String> {
    // ∀ (3 bytes, 1 unit), → (3, 1), ⟨ ⟩ (3, 1), ₁ (3, 1), 🦀 (4 bytes, 2 units), 𝔸 (4, 2).
    let src = "∀ h₁ : p → q, ⟨h₁, h₁⟩\n/- 🦀 -/ exact h𝔸\n";
    let map = PositionMap::new(src);
    let mut failures = Vec::new();
    let mut expect = |needle: &str, nth: usize, line: u32, character: u32| {
        let byte = match src.match_indices(needle).nth(nth) {
            Some((b, _)) => b,
            None => {
                failures.push(format!("{needle:?} #{nth} not in the text"));
                return;
            }
        };
        let got = map.byte_to_lsp(byte);
        if got != LspPosition::new(line, character) {
            failures.push(format!(
                "{needle:?} #{nth}: {}:{} expected {line}:{character}",
                got.line, got.character
            ));
        }
        if map.lsp_to_byte(LspPosition::new(line, character)) != byte {
            failures.push(format!("{needle:?} #{nth}: lsp_to_byte"));
        }
    };
    expect("h₁", 0, 0, 2);
    expect("q", 0, 0, 11);
    expect("⟨", 0, 0, 14);
    expect("h₁", 2, 0, 19);
    expect("⟩", 0, 0, 21);
    expect("exact", 0, 1, 9);
    expect("h𝔸", 0, 1, 15);
    failures
}

#[test]
fn non_ascii_line_columns() {
    let failures = non_ascii_failures();
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_char_boundary_round_trips_on_every_fixture() {
    if crate::test_data::absent() {
        return;
    }
    let mut checked = 0usize;
    for (name, src, _) in fixtures() {
        let map = PositionMap::new(&src);
        assert_eq!(map.len_bytes(), src.len());
        assert_eq!(map.len_chars(), src.chars().count());
        let boundaries = src.char_indices().chain(std::iter::once((src.len(), ' ')));
        for (char_index, (byte, _)) in boundaries.enumerate() {
            assert_eq!(map.byte_to_char(byte), char_index, "{name} byte {byte}");
            assert_eq!(
                map.char_to_byte(char_index),
                byte,
                "{name} char {char_index}"
            );
            let pos = map.byte_to_lsp(byte);
            assert_eq!(map.lsp_to_byte(pos), byte, "{name} byte {byte} via {pos:?}");
            assert_eq!(map.char_to_lsp(char_index), pos, "{name} char {char_index}");
            assert_eq!(map.lsp_to_char(pos), char_index, "{name} char {char_index}");
            let (lean_line, lean_col) = map.byte_to_lean_position(byte);
            assert_eq!(lean_line, pos.line as usize + 1, "{name} byte {byte}");
            let line_start = map.line_start_byte(pos.line as usize).unwrap_or(0);
            assert_eq!(
                lean_col,
                src[line_start..byte].chars().count(),
                "{name} {byte}"
            );
            checked += 1;
        }
        // Spans: a span of every line round-trips through bytes.
        for line in 0..map.line_count() {
            let start = map.line_start_byte(line).unwrap_or(0);
            let end = map.line_end_byte(line).unwrap_or(0);
            let bytes = ByteRange { start, end };
            let span = map.bytes_to_span(bytes);
            assert_eq!(map.span_to_bytes(&span), bytes, "{name} line {line}");
            assert_eq!(span.line, line + 1);
            assert_eq!(span.column, 1);
            let lsp = map.span_to_lsp(&span);
            assert_eq!(map.lsp_to_bytes(lsp), bytes, "{name} line {line}");
            assert_eq!(map.line_text(line), src.get(start..end));
        }
    }
    assert!(checked >= 10_000, "only {checked} positions checked");
}

#[test]
fn positions_that_are_not_boundaries_resolve_like_an_editor() {
    let src = "a𝔸b\n€\nlast";
    let map = PositionMap::new(src);
    // Inside the 4-byte 𝔸 (bytes 1..5): rounds down to its start.
    for byte in 2..5 {
        assert_eq!(map.byte_to_lsp(byte), LspPosition::new(0, 1), "byte {byte}");
        assert_eq!(map.byte_to_char(byte), 1, "byte {byte}");
    }
    // Inside the surrogate pair of 𝔸 (column 2): rounds up to its end, as Lean's
    // `utf16PosToCodepointPosFrom` does (its truncating subtraction steps over the character).
    assert_eq!(map.lsp_to_byte(LspPosition::new(0, 2)), 5);
    // Past the end of a line: the end of that line (the LSP specification).
    assert_eq!(map.lsp_to_byte(LspPosition::new(0, 99)), 6);
    assert_eq!(map.lsp_to_byte(LspPosition::new(1, 99)), 10);
    // Past the last line or the end: the end of the text.
    assert_eq!(map.lsp_to_byte(LspPosition::new(9, 0)), src.len());
    assert_eq!(map.byte_to_lsp(999), LspPosition::new(2, 4));
    assert_eq!(map.char_to_byte(999), src.len());
}

#[test]
fn lines_end_at_newlines_only() {
    // A CR of a CRLF line is a character of its line, as in Lean's `FileMap.ofString`.
    let src = "ab\r\ncd\n";
    let map = PositionMap::new(src);
    assert_eq!(map.line_count(), 3);
    assert_eq!(map.byte_to_lsp(2), LspPosition::new(0, 2));
    assert_eq!(map.byte_to_lsp(3), LspPosition::new(0, 3));
    assert_eq!(map.byte_to_lsp(4), LspPosition::new(1, 0));
    assert_eq!(map.line_text(0), Some("ab\r"));
    assert_eq!(map.byte_to_lsp(src.len()), LspPosition::new(2, 0));
    let empty = PositionMap::new("");
    assert_eq!(empty.line_count(), 1);
    assert_eq!(empty.byte_to_lsp(0), LspPosition::new(0, 0));
    assert_eq!(empty.lsp_to_byte(LspPosition::new(3, 3)), 0);
}

#[test]
fn spans_from_the_lexer_map_to_their_bytes() {
    let src = "theorem t (h₁ : p) : p ∧ 𝔸 := h₁";
    let map = PositionMap::new(src);
    let tokens = crate::Lexer::new(src).tokenize();
    let mut seen = 0;
    for tok in &tokens {
        let bytes = map.span_to_bytes(&tok.span);
        let text: String = src
            .chars()
            .skip(tok.span.start)
            .take(tok.span.end - tok.span.start)
            .collect();
        assert_eq!(
            src.get(bytes.start..bytes.end),
            Some(text.as_str()),
            "{tok:?}"
        );
        let back: Span = map.bytes_to_span(bytes);
        assert_eq!((back.start, back.end), (tok.span.start, tok.span.end));
        if tok.span.start < tok.span.end {
            assert_eq!(back.line, tok.span.line, "{tok:?}");
            assert_eq!(back.column, tok.span.column, "{tok:?}");
        }
        seen += 1;
    }
    assert!(seen > 10);
}

/// G-g: with UTF-8 bytes counted as UTF-16 units, the named expectations break, on the astral
/// lines of `s09_unicode.lean` in particular; round trips alone would not notice (both
/// directions use the same wrong width), which is why the gate compares with Lean's records.
#[test]
fn planted_fault_utf8_as_utf16_is_caught() {
    let (mismatches, compared, _) = with_fault(Fault::Utf8AsUtf16, oracle_mismatches);
    assert!(compared >= 1000);
    assert!(
        !mismatches.is_empty(),
        "oracle_ranges_agree_with_lean did not notice the fault"
    );
    for line in [22, 25] {
        let tag = format!("s09_unicode.lean {line}:");
        assert!(
            mismatches.iter().any(|m| m.starts_with(&tag)),
            "no mismatch on s09 line {line}: {mismatches:#?}"
        );
    }
    let failures = with_fault(Fault::Utf8AsUtf16, non_ascii_failures);
    assert!(
        !failures.is_empty(),
        "non_ascii_line_columns did not notice the fault"
    );
    // The fault is consistent in both directions: a round trip still holds.
    with_fault(Fault::Utf8AsUtf16, || {
        let map = PositionMap::new("⟨𝔸⟩ x");
        for byte in [0, 3, 7, 10, 11] {
            assert_eq!(map.lsp_to_byte(map.byte_to_lsp(byte)), byte);
        }
    });
}
