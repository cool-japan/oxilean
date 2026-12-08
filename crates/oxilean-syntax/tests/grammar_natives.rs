//! The native tables against the summaries of the dump: every primitive of `primitives.tsv` and
//! every hand-written parser of `opaque.tsv` has an entry in `grammar::NATIVES` (the primitives
//! the engine implements) or in the registry of `oxilean_syntax::native` (the hand-written
//! parsers and the four primitives whose function is there; W10 S0a1, S0a2), or is listed in
//! `OMITTED_PRIMITIVES` with a reason, with the arity of the dump; every entry of the two tables
//! is a row of the dump. Both summaries are computed from the Mathlib records too, so the test is
//! `#[ignore]`.

mod grammar;

use grammar::{mathlib_root, read};
use oxilean_syntax::grammar::{
    native_function, native_spec, NativeOrigin, TsvTable, NATIVES, NATIVE_FUNCTIONS,
    OMITTED_PRIMITIVES,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::native::registry;
use std::collections::BTreeSet;

/// A name as the dump reader reads it (numeric components of private names included).
fn dump_name(text: &str) -> Name {
    serde_json::from_value(serde_json::Value::String(text.to_owned())).expect("a name")
}

fn column(table: &TsvTable, name: &str) -> usize {
    table
        .column(name)
        .unwrap_or_else(|| panic!("column {name}"))
}

/// The number of explicit arguments of a printed Lean type `A → B → … → Parser`, at bracket
/// depth 0, without proof arguments (`… .Nodup`).
fn arrows(ty: &str) -> usize {
    let mut depth = 0i32;
    let mut count = 0;
    let mut segment = String::new();
    for c in ty.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '→' if depth == 0 => {
                if !segment.contains("Nodup") {
                    count += 1;
                }
                segment.clear();
                continue;
            }
            _ => {}
        }
        segment.push(c);
    }
    count
}

#[test]
#[ignore = "reads primitives.tsv and opaque.tsv, built from the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn the_native_table_covers_the_dump() {
    let root = mathlib_root();
    let prims = TsvTable::parse(&read(&root.join("primitives.tsv"))).expect("a table");
    let (name_col, arity_col) = (column(&prims, "primitive"), column(&prims, "arity"));
    let omitted: BTreeSet<&str> = OMITTED_PRIMITIVES.iter().map(|(n, _)| *n).collect();
    let mut problems = Vec::new();
    let mut listed = BTreeSet::new();
    for row in &prims.rows {
        let name = row[name_col].as_str();
        listed.insert(name.to_owned());
        if omitted.contains(name) {
            continue;
        }
        match native_spec(&dump_name(name)) {
            None => problems.push(format!("primitive {name}: no entry")),
            Some(spec) => {
                let dump_arity: usize = row[arity_col].parse().expect("an arity");
                // The dump counts proof arguments (`withForbiddens`), the table does not.
                let proofs = usize::from(name == "Lean.Parser.withForbiddens");
                if spec.arity() + proofs != dump_arity || spec.origin != NativeOrigin::Primitive {
                    problems.push(format!(
                        "primitive {name}: arity {} (+{proofs} proofs) vs dump {dump_arity}",
                        spec.arity()
                    ));
                }
            }
        }
    }
    let opaque = TsvTable::parse(&read(&root.join("opaque.tsv"))).expect("a table");
    let (name_col, type_col) = (column(&opaque, "name"), column(&opaque, "type"));
    for row in &opaque.rows {
        let name = row[name_col].as_str();
        listed.insert(name.to_owned());
        match native_spec(&dump_name(name)) {
            None => problems.push(format!("opaque {name}: no entry")),
            Some(spec) => {
                let arity = arrows(&row[type_col]);
                if spec.arity() != arity || spec.origin != NativeOrigin::Opaque {
                    problems.push(format!(
                        "opaque {name}: arity {} vs type {} ({arity})",
                        spec.arity(),
                        row[type_col]
                    ));
                }
            }
        }
    }
    let declared: Vec<&str> = NATIVES
        .iter()
        .map(|s| s.name)
        .chain(registry::natives().map(|(_, d)| d.spec.name))
        .collect();
    for name in &declared {
        if !listed.contains(*name) {
            problems.push(format!("{name}: in the tables but not in the dump"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert_eq!(prims.rows.len(), 81);
    // 13 until W9; 77 since the dump has a `def` record for every parser-typed constant (64
    // hand-written parsers of the Verso, HTML and TOML grammars that no registered parser
    // reaches).
    assert_eq!(opaque.rows.len(), 77);
    // 78 primitives (81 less the 3 omitted) and 77 hand-written parsers: 74 primitives in
    // `grammar::NATIVES`, 4 primitives and the 77 hand-written parsers in the registry.
    assert_eq!(NATIVES.len(), 74);
    assert_eq!(registry::natives().count(), 4 + 77);
    assert_eq!(declared.len(), 78 + 77);
    let distinct: BTreeSet<&str> = declared.iter().copied().collect();
    assert_eq!(distinct.len(), declared.len(), "a native declared twice");
    assert!(NATIVE_FUNCTIONS
        .iter()
        .all(|f| native_function(f.id).is_some()));
}
