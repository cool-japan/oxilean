//! `FileMap` against real Lean.
//!
//! `tests/fixtures/filemap_fixture.lean` is run by Lean v4.37.0-rc1 and its output is stored in
//! `tests/fixtures/filemap_fixture.out` (line formats in the `.lean` file). The first test
//! replays every line; the second, which runs only when `OXILEAN_LEAN_BIN` names a Lean binary,
//! regenerates the output and compares it with the stored file.

mod common;

use common::decode_hex;
use oxilean_syntax::filemap::{FileMap, Position};
use oxilean_syntax::syntax::BytePos;

const FIXTURE_OUT: &str = include_str!("fixtures/filemap_fixture.out");

#[test]
fn filemap_matches_real_lean() {
    let mut maps: Vec<FileMap> = Vec::new();
    let mut counts = [0usize; 4];
    for (index, line) in FIXTURE_OUT.lines().enumerate() {
        let line_no = index + 1;
        let fields: Vec<&str> = line.split('\t').collect();
        let number = |i: usize| -> usize {
            fields
                .get(i)
                .and_then(|text| text.parse().ok())
                .unwrap_or_else(|| panic!("line {line_no}: field {i} is not a number"))
        };
        match fields[0] {
            "F" => {
                assert_eq!(
                    number(1),
                    maps.len(),
                    "line {line_no}: sources are numbered in order"
                );
                let map = FileMap::of_string(&decode_hex(fields[2]));
                let positions: Vec<String> = map
                    .positions()
                    .iter()
                    .map(|p| p.byte_idx().to_string())
                    .collect();
                assert_eq!(positions.join(","), fields[3], "line {line_no}: positions");
                maps.push(map);
                counts[0] += 1;
            }
            "P" => {
                let got = maps[number(1)].to_position(BytePos::new(number(2)));
                let want = Position {
                    line: number(3),
                    column: number(4),
                };
                assert_eq!(got, want, "line {line_no}: toPosition {}", number(2));
                counts[1] += 1;
            }
            "O" => {
                let position = Position {
                    line: number(2),
                    column: number(3),
                };
                let got = maps[number(1)].of_position(position);
                assert_eq!(
                    got.byte_idx(),
                    number(4),
                    "line {line_no}: ofPosition {position:?}"
                );
                counts[2] += 1;
            }
            "L" => {
                let got = maps[number(1)].line_start(number(2));
                assert_eq!(
                    got.byte_idx(),
                    number(3),
                    "line {line_no}: lineStart {}",
                    number(2)
                );
                counts[3] += 1;
            }
            other => panic!("line {line_no}: unknown line tag {other:?}"),
        }
    }
    assert!(
        counts[0] >= 13 && counts[1] >= 140 && counts[2] > 300 && counts[3] > 50,
        "{counts:?}"
    );
}

#[test]
fn fixture_is_what_real_lean_prints() {
    let Some(stdout) = common::run_lean_on_fixture("filemap_fixture.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    assert!(
        stdout == FIXTURE_OUT,
        "tests/fixtures/filemap_fixture.out differs from what Lean prints now"
    );
}
