//! Unit tests of the family `script` (the parts no oracle case can name directly:
//! `partitionPoint`, `mkMapping`'s invariants, the alignment table). The behaviour of
//! `scriptParser` itself is the oracle replay's (`tests/native_script.rs`).

use super::script_fn::{partition_point, to_normal};
use super::*;

/// `partitionPoint` (`Superscript.lean:101-110`) on a predicate true below the index and false
/// from it, for every index of a small array, also on a sub-range.
#[test]
fn partition_point_finds_the_first_false() {
    let items = [0, 2, 4, 6, 8];
    for bound in 0..=10 {
        let want = items.iter().filter(|x| **x <= bound).count();
        assert_eq!(
            partition_point(&items, |x| *x <= bound, 0, items.len()),
            want
        );
    }
    assert_eq!(partition_point(&items, |_| true, 2, 4), 4);
    assert_eq!(partition_point(&items, |_| false, 2, 4), 2);
    assert_eq!(partition_point::<i32>(&[], |_| true, 0, 0), 0);
}

/// `mkMapping` (`Superscript.lean:50-58`): pairs in both directions; a failed `assert!` is
/// Lean's panic text and the empty mapping (real Lean: porter cases `sc-port-mkmapping-*`).
#[test]
fn mk_mapping_pairs_and_assertions() {
    let m = mk_mapping("ᵃᵇ", "ab");
    assert_eq!(m.panic, None);
    let m = m.mapping;
    assert_eq!(to_normal(&m, 'ᵃ'), Some('a'));
    assert_eq!(to_normal(&m, 'ᵇ'), Some('b'));
    assert_eq!(to_normal(&m, 'a'), None);
    assert_eq!(m.to_special, vec![['a', 'ᵃ'], ['b', 'ᵇ']]);
    for (s1, s2, panic) in [
        ("ᵃ", "ab", MK_MAPPING_PANIC_LENGTH),
        ("ᵃᵃ", "a", MK_MAPPING_PANIC_LENGTH),
        ("ᵃᵃ", "ab", MK_MAPPING_PANIC_SPECIAL),
        ("ᵃᵃ", "aa", MK_MAPPING_PANIC_SPECIAL),
        ("ᵃᵇ", "aa", MK_MAPPING_PANIC_NORMAL),
        ("ᵃᵇᵇ", "abc", MK_MAPPING_PANIC_SPECIAL),
    ] {
        let m = mk_mapping(s1, s2);
        assert_eq!(m.panic, Some(panic), "{s1} {s2}");
        assert!(m.mapping.to_normal.is_empty() && m.mapping.to_special.is_empty());
    }
}

/// The registry declares the native ported and the helper once.
#[test]
fn the_family_is_ported() {
    assert!(matches!(
        NATIVES.first().map(|d| d.func),
        Some(NativeFunc::Ported(_))
    ));
    assert_eq!(
        HELPERS.iter().map(|h| h.name).collect::<Vec<_>>(),
        ["Mathlib.Tactic.Superscript.mkMapping"]
    );
}
