//! The three nested inductives that the legacy nested path of the kernel
//! rejected (C25, C28 and C29 of `TODO_VERIFY.md`), as Lean v4.37.0-rc1's
//! kernel accepted them and its `leanexport` wrote them: the fixtures
//! `NestedShapes.{C25T,NU,C29T}.ndjson` of `tests/fixtures/lean4export`
//! (source `NestedShapes.lean` beside them).
//!
//! * C25, a container nested twice (`C25T | mk : List C25T → Arr C25T →
//!   C25T`): Lean makes one auxiliary type for `List C25T` and lists three
//!   recursors; the legacy path derived four.
//! * C28, a universe-polymorphic nested inductive (`NU.{u} | mk : LU.{u} NU →
//!   NU`): the legacy path gave the auxiliary type no universe argument.
//! * C29, the order of nested occurrences (`C29T | mk : List C29T → Option
//!   (List C29T) → C29T`): the legacy path did not give the declared
//!   constructor type back.
//!
//! Since wave E1 the replay adds every inductive block through the port of
//! Lean's `add_inductive`: every declaration of the three files verifies, at
//! `Sharing::Equal` (every record of a bundle equal to the kernel's constant
//! by `Expr.equal`) and at `Sharing::Eqv`, and every constructor and
//! recursor the file lists is the kernel's (measured 2026-12-15; the replay
//! before E1, at commit 7c0553b1, rejected the nested type of each file with
//! the errors these items record).

use oxilean_export::{read_str, ExportDecl, Replayer, Sharing};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../../tests/fixtures/lean4export/{name}.ndjson",
        env!("CARGO_MANIFEST_DIR")
    );
    match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => panic!("cannot read fixture {path}: {e}"),
    }
}

/// Replay the fixture `name` record by record at `sharing`: every declaration
/// must verify, in the order `expected` names them, and every constructor and
/// recursor record of every bundle must name a constant the kernel installed.
/// Returns the number of recursor records of the bundle of `nested`.
fn assert_all_verified(name: &str, sharing: Sharing, expected: &[&str], nested: &str) -> usize {
    let file = read_str(&fixture(name)).unwrap_or_else(|e| panic!("parse {name}: {e}"));
    let mut replayer = Replayer::new().unwrap_or_else(|e| panic!("replayer: {e}"));
    replayer.set_sharing(sharing);
    let mut seen = Vec::new();
    for decl in &file.decls {
        let entry = replayer.replay(decl);
        assert!(
            entry.outcome.is_checked(),
            "{name} at {}: {} {} must verify, got {:?}",
            sharing.as_str(),
            entry.kind,
            entry.name,
            entry.outcome
        );
        seen.push(entry.name.to_string());
    }
    assert_eq!(seen, expected, "{name} at {}", sharing.as_str());

    let mut nested_recs = None;
    for decl in &file.decls {
        if let ExportDecl::Inductive(bundle) = decl {
            let listed = bundle
                .ctors
                .iter()
                .map(|c| &c.common.name)
                .chain(bundle.recs.iter().map(|r| &r.common.name));
            for n in listed {
                assert!(
                    replayer.env().contains(n),
                    "{name} at {}: {n} is not installed",
                    sharing.as_str()
                );
            }
            if bundle
                .types
                .iter()
                .any(|t| t.common.name.to_string() == nested)
            {
                nested_recs = Some(bundle.recs.len());
            }
        }
    }
    nested_recs.unwrap_or_else(|| panic!("{name}: no bundle declares {nested}"))
}

const SHARINGS: [Sharing; 2] = [Sharing::Equal, Sharing::Eqv];

#[test]
fn c25_a_container_nested_twice_verifies() {
    for sharing in SHARINGS {
        let recs = assert_all_verified(
            "NestedShapes.C25T",
            sharing,
            &["List", "NestedShapes.Arr", "NestedShapes.C25T"],
            "NestedShapes.C25T",
        );
        // `C25T.rec`, `rec_1` (`List C25T`), `rec_2` (`Arr C25T`): one
        // auxiliary type for `List C25T`, not two.
        assert_eq!(recs, 3, "C25T at {}", sharing.as_str());
    }
}

#[test]
fn c28_a_universe_polymorphic_nested_inductive_verifies() {
    for sharing in SHARINGS {
        let recs = assert_all_verified(
            "NestedShapes.NU",
            sharing,
            &["NestedShapes.LU", "NestedShapes.NU"],
            "NestedShapes.NU",
        );
        assert_eq!(recs, 2, "NU at {}", sharing.as_str());
    }
}

#[test]
fn c29_the_order_of_nested_occurrences_does_not_matter() {
    for sharing in SHARINGS {
        let recs = assert_all_verified(
            "NestedShapes.C29T",
            sharing,
            &["List", "Option", "NestedShapes.C29T"],
            "NestedShapes.C29T",
        );
        assert_eq!(recs, 3, "C29T at {}", sharing.as_str());
    }
}
