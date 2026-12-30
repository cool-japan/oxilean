//! **The coercions between the types of quoted syntax** (`data/core.syntax-coercions.tsv`, embedded as
//! [`oxilean_syntax::grammar::embedded::CORE_SYNTAX_COERCIONS`]; step S4w, part B): the rule for the
//! types of a template's antiquotations (entry S4w-90) reads them.
//!
//! The table is printed by `tools/lean-grammar-dump/syntax_coercions.lean` of the repository, a
//! program real Lean runs without a build; its head explains the columns.
//! [`the_coercion_table_regenerates`] runs it again (`OXILEAN_LEAN_BIN`; skipped without it, and in
//! the published crate, which does not hold the program).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::grammar::embedded::CORE_SYNTAX_COERCIONS;
use std::path::Path;

/// The rows of each class, pinned: a regeneration that moves them changes this table on purpose.
const PINNED: [(&str, usize); 9] = [
    ("Coe", 67),
    ("CoeDep", 1),
    ("CoeOut", 6),
    ("CoeT", 3),
    ("CoeTC", 3),
    ("CoeOTC", 3),
    ("CoeHTC", 3),
    ("CoeHTCT", 3),
    ("coe_decl", 14),
];

#[test]
fn the_coercion_table_has_its_columns() {
    let lines: Vec<&str> = CORE_SYNTAX_COERCIONS.lines().collect();
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(lines, sorted, "the program writes the lines sorted");
    let rows: Vec<Vec<&str>> = lines.iter().map(|l| l.split('\t').collect()).collect();
    for row in &rows {
        assert_eq!(row.len(), 7, "{row:?}");
        assert!(row.iter().all(|c| !c.is_empty()), "{row:?}");
        // What it makes of the syntax is written where both types are and only there.
        let written = |ty: &str| ty.starts_with("TSyntax ") && !ty.contains('*');
        let both = row[0] == "Coe" && written(row[1]) && written(row[2]);
        assert_eq!(row[3] != "-", both, "{row:?}");
        // The instances whose types are variables are rules of the port, which asks nothing about
        // their modules: they are `Init`'s and call constants of `Init` only.
        if row[1..3].iter().any(|ty| ty.contains('*')) {
            let mut modules = row[4].split(' ').chain(row[6].split(' '));
            assert!(
                modules.all(|m| m == "-" || m.starts_with("Init.")),
                "{row:?}"
            );
        }
    }
    for (class, count) in PINNED {
        let ours = rows.iter().filter(|r| r[0] == class).count();
        assert_eq!(ours, count, "{class}");
    }
    let all: usize = PINNED.iter().map(|p| p.1).sum();
    assert_eq!(rows.len(), all);
    assert_eq!(rows.iter().filter(|r| r[3] != "-").count(), 61);
}

/// The program's answer under real Lean, byte for byte.
#[test]
fn the_coercion_table_regenerates() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let program = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/lean-grammar-dump/syntax_coercions.lean");
    if !program.is_file() {
        eprintln!("skipped: the program is not in the published crate");
        return;
    }
    let output = common::lean_command(&lean)
        .arg(&program)
        .output()
        .expect("the Lean binary can be started");
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text == CORE_SYNTAX_COERCIONS,
        "Lean's answer changed:\n{text}"
    );
}
