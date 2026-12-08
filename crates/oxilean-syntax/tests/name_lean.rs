//! `Name` against real Lean.
//!
//! `tests/fixtures/name_fixture.lean` is run by Lean v4.37.0-rc1 and its data lines are stored in
//! `tests/fixtures/name_fixture.out` (the line formats are described in the `.lean` file). The
//! first test replays every stored line against the Rust port. The second test, which runs only
//! when `OXILEAN_LEAN_BIN` names a Lean binary, regenerates the output and compares it with the
//! stored file, so the fixture cannot silently go stale.

mod common;

use common::{decode_hex, decode_name};
use oxilean_syntax::name::{add_macro_scope, Name};

const FIXTURE_OUT: &str = include_str!("fixtures/name_fixture.out");

fn bool_text(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

fn check_line(fields: &[&str], line_no: usize) {
    let at = |i: usize| -> &str {
        fields
            .get(i)
            .copied()
            .unwrap_or_else(|| panic!("line {line_no}: field {i} missing"))
    };
    let name_at = |i: usize| decode_name(at(i));
    match at(0) {
        "T" => {
            let name = name_at(1);
            assert_eq!(
                name.to_string(),
                decode_hex(at(2)),
                "line {line_no}: toString of {}",
                at(1)
            );
            assert_eq!(
                name.to_string_with(false),
                decode_hex(at(3)),
                "line {line_no}: toString (escape := false) of {}",
                at(1)
            );
        }
        "R" => {
            let input = decode_hex(at(1));
            let got = Name::from_lean_string(&input).expect("fixture numerals fit into 64 bits");
            assert_eq!(got, name_at(2), "line {line_no}: toName of {input:?}");
        }
        "A" => {
            assert_eq!(
                name_at(1).append(&name_at(2)),
                name_at(3),
                "line {line_no}: append"
            );
        }
        "M" => {
            let name = name_at(1);
            assert_eq!(
                bool_text(name.has_macro_scopes()),
                at(2),
                "line {line_no}: hasMacroScopes"
            );
            assert_eq!(
                name.erase_macro_scopes(),
                name_at(3),
                "line {line_no}: eraseMacroScopes"
            );
            let view = name.extract_macro_scopes();
            assert_eq!(view.name, name_at(4), "line {line_no}: view.name");
            assert_eq!(view.imported, name_at(5), "line {line_no}: view.imported");
            assert_eq!(view.ctx, name_at(6), "line {line_no}: view.ctx");
            let scopes: Vec<String> = view.scopes.iter().map(u64::to_string).collect();
            assert_eq!(scopes.join(","), at(7), "line {line_no}: view.scopes");
            assert_eq!(view.review(), name_at(8), "line {line_no}: view.review");
        }
        "O" => {
            let (a, b) = (name_at(1), name_at(2));
            assert_eq!(
                bool_text(a.is_prefix_of(&b)),
                at(3),
                "line {line_no}: isPrefixOf"
            );
            assert_eq!(
                bool_text(a.is_suffix_of(&b)),
                at(4),
                "line {line_no}: isSuffixOf"
            );
            let ordering = match a.cmp(&b) {
                std::cmp::Ordering::Less => "lt",
                std::cmp::Ordering::Equal => "eq",
                std::cmp::Ordering::Greater => "gt",
            };
            assert_eq!(ordering, at(5), "line {line_no}: cmp");
            let replaced = b.replace_prefix(&a, &Name::dotted("X.Y"));
            assert_eq!(replaced, name_at(6), "line {line_no}: replacePrefix");
            let erased = b.erase_suffix(&a);
            match at(7) {
                "none" => assert_eq!(erased, None, "line {line_no}: eraseSuffix?"),
                text => assert_eq!(
                    erased,
                    Some(decode_name(text)),
                    "line {line_no}: eraseSuffix?"
                ),
            }
        }
        "G" => {
            let name = name_at(1);
            assert_eq!(name.get_root(), name_at(2), "line {line_no}: getRoot");
            assert_eq!(name.get_prefix(), name_at(3), "line {line_no}: getPrefix");
            assert_eq!(
                name.get_num_parts().to_string(),
                at(4),
                "line {line_no}: getNumParts"
            );
            assert_eq!(
                bool_text(name.is_atomic()),
                at(5),
                "line {line_no}: isAtomic"
            );
            assert_eq!(bool_text(name.has_num()), at(6), "line {line_no}: hasNum");
            assert_eq!(
                bool_text(name.is_inaccessible_user_name()),
                at(7),
                "line {line_no}: isInaccessibleUserName"
            );
            assert_eq!(
                bool_text(name.is_internal()),
                at(8),
                "line {line_no}: isInternal"
            );
            assert_eq!(
                name.append_after("_x"),
                name_at(9),
                "line {line_no}: appendAfter"
            );
            assert_eq!(
                name.append_index_after(7),
                name_at(10),
                "line {line_no}: appendIndexAfter"
            );
            assert_eq!(
                name.append_before("p_"),
                name_at(11),
                "line {line_no}: appendBefore"
            );
        }
        "S" => {
            let scope: u64 = at(3).parse().expect("scope is a number");
            let got = add_macro_scope(&name_at(1), &name_at(2), scope);
            assert_eq!(got, name_at(4), "line {line_no}: addMacroScope");
        }
        other => panic!("line {line_no}: unknown line tag {other:?}"),
    }
}

#[test]
fn name_matches_real_lean() {
    let mut counts = std::collections::BTreeMap::new();
    for (index, line) in FIXTURE_OUT.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        check_line(&fields, index + 1);
        *counts.entry(fields[0].to_owned()).or_insert(0usize) += 1;
    }
    // Every kind of line is present (a truncated fixture must not pass).
    for tag in ["T", "R", "A", "M", "O", "G", "S"] {
        assert!(
            counts.get(tag).copied().unwrap_or(0) > 0,
            "no {tag} line in the fixture"
        );
    }
    assert!(counts["T"] >= 290, "only {} toString cases", counts["T"]);
}

#[test]
fn display_reader_on_the_lean_cases() {
    // `from_display` inverts Lean's toString on every fixture name that the documented
    // conditions cover; the names it cannot invert are exactly those `display_round_trips`
    // reports, and they are serialized in the array form.
    let mut round_trips = 0usize;
    let mut lossy = 0usize;
    for line in FIXTURE_OUT.lines().filter(|line| line.starts_with("T\t")) {
        let fields: Vec<&str> = line.split('\t').collect();
        let name = decode_name(fields[1]);
        let text = decode_hex(fields[2]);
        let back = Name::from_display(&text).expect("fixture numerals fit into 64 bits");
        if back == name {
            round_trips += 1;
            assert!(name.display_round_trips());
        } else {
            lossy += 1;
            assert!(!name.display_round_trips());
            let json = serde_json::to_string(&name).expect("serialize");
            assert!(
                json.starts_with('['),
                "lossy name {text:?} must use the array form: {json}"
            );
        }
        let json = serde_json::to_string(&name).expect("serialize");
        let restored: Name = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, name, "serde round trip of {text:?}");
    }
    assert!(round_trips > 250, "{round_trips} names round-trip");
    assert!(
        lossy > 0,
        "the fixture contains names whose text is ambiguous"
    );
}

#[test]
fn fixture_is_what_real_lean_prints() {
    let Some(stdout) = common::run_lean_on_fixture("name_fixture.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let data: String = stdout
        .lines()
        .filter(|line| {
            let mut chars = line.chars();
            matches!(chars.next(), Some('T' | 'R' | 'A' | 'M' | 'O' | 'G' | 'S'))
                && chars.next() == Some('\t')
        })
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(
        data == FIXTURE_OUT,
        "tests/fixtures/name_fixture.out differs from what Lean prints now"
    );
}
