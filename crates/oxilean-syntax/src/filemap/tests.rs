//! Unit tests of the `filemap` module. The comparison with real Lean is in
//! `tests/filemap_lean.rs`.

use super::*;

fn pos(i: usize) -> BytePos {
    BytePos::new(i)
}

fn lc(line: usize, column: usize) -> Position {
    Position { line, column }
}

#[test]
fn positions_of_line_starts() {
    let idx = |map: &FileMap| {
        map.positions()
            .iter()
            .map(|p| p.byte_idx())
            .collect::<Vec<_>>()
    };
    assert_eq!(idx(&FileMap::of_string("")), [0, 0]);
    assert_eq!(idx(&FileMap::of_string("a")), [0, 1]);
    assert_eq!(idx(&FileMap::of_string("a\n")), [0, 2, 2]);
    assert_eq!(idx(&FileMap::of_string("a\nbc")), [0, 2, 4]);
    assert_eq!(idx(&FileMap::of_string("αβ\nγ")), [0, 5, 7]);
    assert_eq!(FileMap::of_string("a\nbc").get_last_line(), 2);
}

#[test]
fn lines_are_one_based_and_columns_count_code_points() {
    let map = FileMap::of_string("def α := 1\n-- 日本語\nx");
    assert_eq!(map.to_position(pos(0)), lc(1, 0));
    // `α` is two bytes: the byte after it is column 5.
    assert_eq!(map.to_position(pos(4)), lc(1, 4));
    assert_eq!(map.to_position(pos(6)), lc(1, 5));
    // The newline itself is the last column of its line; the next byte starts line 2.
    assert_eq!(map.to_position(pos(11)), lc(1, 10));
    assert_eq!(map.to_position(pos(12)), lc(2, 0));
    // `日本語` are three bytes each.
    assert_eq!(map.to_position(pos(12 + 3 + 9)), lc(2, 6));
    let end = map.source().len();
    assert_eq!(map.to_position(pos(end)), lc(3, 1));
}

#[test]
fn edge_positions() {
    // The end of a text that ends in a newline is column 0 of the following line.
    let map = FileMap::of_string("a\n");
    assert_eq!(map.to_position(pos(2)), lc(2, 0));
    // Past the end: last line, byte distance from the end.
    assert_eq!(map.to_position(pos(5)), lc(2, 3));
    assert_eq!(FileMap::of_string("").to_position(pos(0)), lc(1, 0));
    assert_eq!(FileMap::of_string("").to_position(pos(4)), lc(1, 4));
    // Inside a character: Lean's column walk runs to the end of the text.
    let greek = FileMap::of_string("αβ\nγ");
    assert_eq!(greek.to_position(pos(1)), lc(1, 4));
}

#[test]
fn of_position_and_line_start() {
    let map = FileMap::of_string("αβ\nγδ\n");
    assert_eq!(map.line_start(1), pos(0));
    assert_eq!(map.line_start(0), pos(0));
    assert_eq!(map.line_start(2), pos(5));
    assert_eq!(map.line_start(3), pos(10));
    assert_eq!(map.line_start(9), pos(10));
    assert_eq!(map.of_position(lc(1, 1)), pos(2));
    assert_eq!(map.of_position(lc(2, 2)), pos(9));
    // A column past the end of the line continues into the next line and stops at the end.
    assert_eq!(map.of_position(lc(1, 3)), pos(5));
    assert_eq!(map.of_position(lc(1, 99)), pos(10));
    // On character boundaries inside the text the two conversions are inverse.
    for (offset, _) in map.source().char_indices() {
        assert_eq!(map.of_position(map.to_position(pos(offset))), pos(offset));
    }
}

#[test]
fn char_offsets() {
    let map = FileMap::of_string("a\nαβ\n𝒜x");
    let expected: Vec<(usize, usize)> = map
        .source()
        .char_indices()
        .enumerate()
        .map(|(chars, (bytes, _))| (bytes, chars))
        .collect();
    for (bytes, chars) in expected {
        assert_eq!(map.char_offset(pos(bytes)), chars, "byte {bytes}");
        assert_eq!(
            map.byte_pos_of_char_offset(chars),
            pos(bytes),
            "char {chars}"
        );
    }
    let len = map.source().len();
    assert_eq!(map.char_len(), 7);
    assert_eq!(map.char_offset(pos(len)), 7);
    assert_eq!(map.char_offset(pos(len + 10)), 7);
    assert_eq!(map.byte_pos_of_char_offset(7), pos(len));
    assert_eq!(map.byte_pos_of_char_offset(99), pos(len));
    // Inside `α` (bytes 2..4): the character is not yet passed.
    assert_eq!(map.char_offset(pos(3)), 2);
    let empty = FileMap::of_string("");
    assert_eq!(
        (empty.char_offset(pos(0)), empty.byte_pos_of_char_offset(0)),
        (0, pos(0))
    );
}
