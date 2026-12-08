//! **The oracles of phase 3c against real Lean** (gate G-k): antiquotations (the category
//! antiquotation `mkCategoryAntiquotParser` of `term`, `command`, `tactic` and the program's own
//! category `w9cat`, leading and trailing, inside `sepBy`, `many` and `optional`, splices and
//! suffix splices, escaped, named, nested, token antiquotations), quotations (`incQuotDepth` of
//! the quotation parsers, nested quotations, antiquotations at depth 0), `evalInsideQuot` with
//! and without the bootstrapping option, and the cases of the caches that the planted cache
//! faults break ([`engine::quot`]).
//!
//! * `program_is_current`: the stored program is what the cases generate.
//! * `oracles_agree`: every case gives Lean's line exactly (success or failure, position,
//!   `lhsPrec`, error text, stack as canonical trees, source information of every leaf,
//!   recovered errors); no case reaches a gap. Writes the per-primitive line counts to
//!   `OXILEAN_SYNTAX_OUT` (`engine_quotations_lines.tsv`) when it is set.
//! * `every_function_of_the_scope_has_lines`: the table of [`engine::scope`] (which functions of
//!   phase 3c's scope each case is a line for) covers the cases and every function of the
//!   scope (gate G-k); writes `engine_quotations_functions.tsv` to `OXILEAN_SYNTAX_OUT`.
//! * `grammar_is_the_programs`: the stored per-file dump is the dump of this program (its file,
//!   module and the registrations of `w9cat`).
//! * `program_writes` (ignored; `OXILEAN_SYNTAX_OUT`): writes the program there.
//! * `oracle_regenerates` (`OXILEAN_LEAN_BIN`; skipped without it): real Lean prints the stored
//!   output again.

mod common;
#[path = "engine/mod.rs"]
mod engine;

use engine::oracle::{decode_line, Verdict};
use engine::quot::{program, verdicts, CASES, GRAMMAR, MODULE, ORACLE_OUT};
use std::collections::BTreeMap;

const PROGRAM: &str = include_str!("fixtures/engine/quotations.lean");

#[test]
fn program_is_current() {
    assert!(
        PROGRAM == program(),
        "tests/fixtures/engine/quotations.lean is not what the cases generate (run the ignored \
         test program_writes and copy the file)"
    );
}

#[test]
fn oracles_agree() {
    let mut differences = Vec::new();
    let mut identical = 0usize;
    for (case, verdict) in verdicts() {
        match verdict {
            Verdict::Identical => identical += 1,
            Verdict::NotImplemented(name) => {
                differences.push(format!("{}: not implemented: {name}", case.id));
            }
            Verdict::Different(ours, lean) => differences.push(format!(
                "{}:\n  ours: {}\n  lean: {}",
                case.id,
                decode_line(&ours),
                decode_line(&lean)
            )),
            Verdict::Broken(e) => differences.push(format!("{}: {e}", case.id)),
        }
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for case in CASES {
        for prim in case.prims {
            *counts.entry(prim).or_default() += 1;
        }
    }
    if let Some(dir) = std::env::var_os("OXILEAN_SYNTAX_OUT") {
        let table: String = counts
            .iter()
            .map(|(prim, n)| format!("{prim}\t{n}\n"))
            .collect();
        let path = std::path::Path::new(&dir).join("engine_quotations_lines.tsv");
        std::fs::write(&path, &table).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    eprintln!(
        "quotation oracles: {} cases, {identical} identical, {} not",
        CASES.len(),
        differences.len()
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(
        ORACLE_OUT.lines().filter(|l| l.starts_with("R\t")).count(),
        CASES.len(),
        "one Lean line per case"
    );
}

/// G-k: the function table of [`engine::scope`] has one entry per case, in the cases' order;
/// every function it names belongs to the scope of phase 3c, and every function of the scope
/// has at least one line. Writes the lines per function to `OXILEAN_SYNTAX_OUT`
/// (`engine_quotations_functions.tsv`) when it is set.
#[test]
fn every_function_of_the_scope_has_lines() {
    let entries = engine::scope::entries();
    let table_ids: Vec<&str> = entries.iter().map(|(id, _)| id.as_str()).collect();
    let case_ids: Vec<&str> = CASES.iter().map(|c| c.id).collect();
    assert_eq!(table_ids, case_ids, "one table entry per case, in order");
    let counts = engine::scope::lines_per_function();
    let foreign: Vec<&String> = counts
        .keys()
        .filter(|f| !engine::scope::SCOPE.contains(&f.as_str()))
        .collect();
    assert!(foreign.is_empty(), "not in the scope: {foreign:?}");
    let without: Vec<&&str> = engine::scope::SCOPE
        .iter()
        .filter(|f| !counts.contains_key(**f))
        .collect();
    assert!(without.is_empty(), "functions without a line: {without:?}");
    if let Some(dir) = std::env::var_os("OXILEAN_SYNTAX_OUT") {
        let table: String = counts.iter().map(|(f, n)| format!("{f}\t{n}\n")).collect();
        let path = std::path::Path::new(&dir).join("engine_quotations_functions.tsv");
        std::fs::write(&path, &table).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}

#[test]
fn grammar_is_the_programs() {
    let header: serde_json::Value = serde_json::from_str(GRAMMAR.lines().next().unwrap_or("{}"))
        .expect("the dump starts with its header");
    assert_eq!(header["file"], "quotations.lean");
    assert_eq!(header["module"], MODULE);
    assert_eq!(header["import_failed"], false);
    let parsers: Vec<(String, String)> = GRAMMAR
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|r| r["type"] == "parser")
        .map(|r| {
            (
                r["cat"].as_str().unwrap_or_default().to_owned(),
                r["decl"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    // The eight `syntax` commands of `w9cat` and the category's quotation (a term parser).
    assert_eq!(
        parsers.iter().filter(|(c, _)| c == "w9cat").count(),
        8,
        "{parsers:?}"
    );
    assert!(
        parsers.iter().any(|(c, _)| c == "term"),
        "the quotation of w9cat: {parsers:?}"
    );
}

#[test]
#[ignore]
fn program_writes() {
    let dir = common::required_var("OXILEAN_SYNTAX_OUT");
    let path = std::path::Path::new(&dir).join("quotations.lean");
    std::fs::write(&path, program()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    eprintln!("written: {}", path.display());
}

#[test]
fn oracle_regenerates() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let output = std::process::Command::new(&lean)
        .arg("quotations.lean")
        .env("LEAN_BACKTRACE", "0")
        .current_dir(common::fixtures_dir().join("engine"))
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    let mut text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
    text.push_str(&String::from_utf8(output.stderr).expect("Lean prints UTF-8"));
    assert_eq!(output.status.code(), Some(0), "{text}");
    let r_lines = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| l.starts_with("R\t"))
            .map(str::to_owned)
            .collect()
    };
    assert!(
        r_lines(&text) == r_lines(ORACLE_OUT),
        "Lean's output differs from quotations.out"
    );
}
