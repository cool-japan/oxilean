//! The `export` aliases of Lean's `Init` (`data/lean_aliases.txt`, written by
//! `data/lean_aliases.lean` through real Lean v4.37.0-rc1; S2-01 of round 3).
//!
//! - the dump is well formed: two comment lines, then `alias<TAB>target` lines, sorted (a line
//!   appears once per module of `Init` that exports it: `and`, `not`, `or` twice);
//! - every target is a constant of Lean's `Init` (`data/lean_init_names.txt`, the other dump of
//!   the same Lean): the two dumps agree;
//! - the elaborator's name resolution reads it: `some`, `none`, `max`, `toString`, `default`
//!   resolve to their targets (absent from OxiLean's prelude: the named outcome, never
//!   "unknown"), `true` and `isTrue` to the prelude's constants;
//! - a planted line whose target Lean does not have is caught.

use oxilean_elab::elaborate::missing_core::lean_library_has;
use oxilean_elab::elaborate::resolve::{resolve, Resolution};
use oxilean_elab::frontend::{environment, EnvSetup};

const DUMP: &str = include_str!("../data/lean_aliases.txt");

/// The problems of an alias dump `text`.
fn problems(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 3 || !lines[0].starts_with('#') || !lines[1].starts_with('#') {
        out.push("the dump does not start with its two comment lines".to_string());
    }
    let rows: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    let mut sorted = rows.clone();
    sorted.sort();
    if sorted != rows {
        out.push("the lines are not sorted".to_string());
    }
    for row in rows {
        match row.split('\t').collect::<Vec<_>>().as_slice() {
            [alias, target] if !alias.is_empty() => {
                if !lean_library_has(target) {
                    out.push(format!(
                        "{alias}: target `{target}` is no constant of Lean's Init"
                    ));
                }
            }
            _ => out.push(format!("malformed line: {row}")),
        }
    }
    out
}

#[test]
fn the_dump_is_well_formed_and_agrees_with_init() {
    let p = problems(DUMP);
    assert!(p.is_empty(), "{}", p.join("\n"));
    assert_eq!(
        DUMP.lines().filter(|l| !l.starts_with('#')).count(),
        142,
        "the number of alias entries of Init (measured 2026-12-08)"
    );
    let mut distinct: Vec<&str> = DUMP.lines().filter(|l| !l.starts_with('#')).collect();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        139,
        "three entries are exported by two modules"
    );
}

#[test]
fn planted_target_is_caught() {
    let planted = format!("{DUMP}zzz_alias\tNoSuch.constant_of_lean\n");
    assert!(problems(&planted)
        .iter()
        .any(|p| p.contains("NoSuch.constant_of_lean")));
}

#[test]
fn names_resolve_through_the_aliases() {
    let (env, errors) = environment(EnvSetup::Prelude);
    assert!(errors.is_empty(), "{errors:?}");
    for (alias, target) in [
        ("some", "Option.some"),
        ("none", "Option.none"),
        ("max", "Max.max"),
        ("min", "Min.min"),
        ("toString", "ToString.toString"),
        ("default", "Inhabited.default"),
    ] {
        let got = resolve(&env, None, &[], alias);
        let ok = match &got {
            Resolution::Absent { target: t } => t == target,
            Resolution::Unique(n) => n.to_string() == target,
            _ => false,
        };
        assert!(ok, "{alias}: {got:?}");
    }
    for (alias, target) in [("true", "Bool.true"), ("isTrue", "Decidable.isTrue")] {
        assert_eq!(
            resolve(&env, None, &[], alias),
            Resolution::Unique(oxilean_kernel::Name::str(target)),
            "{alias}"
        );
    }
    // A name Lean does not resolve stays unresolved (no suffix lookup): `inl` is `Or.inl` only
    // under `open Or`.
    assert_eq!(resolve(&env, None, &[], "inl"), Resolution::Nothing);
}

#[test]
fn auto_bound_implicit_follows_lean_s_defaults() {
    use oxilean_elab::elaborate::resolve::{auto_bound_candidate, lean_auto_implicit_defaults};
    // Measured with real Lean v4.37.0-rc1 (data/lean_auto_implicit.txt).
    assert_eq!(lean_auto_implicit_defaults(), (true, true));
    for name in ["foo", "β", "x₁", "alpha'"] {
        assert!(auto_bound_candidate(name), "{name}");
    }
    // A dotted name is never bound (Lean: "Unknown identifier `Foo.bar`").
    assert!(!auto_bound_candidate("Foo.bar"));
}
