//! **The gate of task 1.4** on a format-2 dump (`OXILEAN_GRAMMAR_ROOT`): for every `parser`
//! record, the first tokens, the filing and the tokens computed from the record with those
//! fields stripped before loading equal the stored ones. No exception, no adaptor, no value
//! supplied by a test: a record that differs is a defect of the compiler, the information
//! algebra, the loader, the dump tool or the data.
//!
//! * `gate_core`: the toolchain (`core.*` of the dump, or the embedded toolchain grammar when
//!   `OXILEAN_GRAMMAR_ROOT` is not set), 1,217 parser records;
//! * `gate_mathlib` (`#[ignore]`): Mathlib (`mathlib.*`) with the toolchain below, 1,821 parser
//!   records;
//! * `gate_local` (`#[ignore]`): every per-file dump under `local/` (475 files, 1,431 parser
//!   records), with the toolchain and Mathlib below;
//! * `the_description_compiler_constants_are_in_the_dump`: the constants
//!   `compileParserDescrCore` applies ([`DESCR_CONSTS`]) are those the dump read from Lean, and
//!   each one is defined by the grammar;
//! * gate 4: a computation that copies stored values is reported as bypassed;
//! * `gate_core_engine`, `gate_mathlib_engine`, `gate_local_engine` (gate G-b of phase 3a): the
//!   same three gates with the records compiled by the engine algebra
//!   ([`oxilean_syntax::engine::EngineAlgebra`], the algebra whose parsers run), each record
//!   also compiled by the information algebra; a record where the two disagree is a
//!   difference (`tests/engine_faults.rs` plants one: `fault_info_own_optional`).
//!
//! Results go to `OXILEAN_SYNTAX_OUT` when it is set.

mod grammar;

use grammar::harness::{
    compute, compute_engine, measure, no_strip, strip, Compute, Group, Report, Values, TABLE_HEADER,
};
use grammar::{env_layer, env_texts, jsonl_files_below, mathlib_root, read, root, write_out};
use oxilean_syntax::grammar::{
    embedded, native_spec, Compiler, ConstDef, ConstSource, Grammar, GrammarCompiler, InfoAlgebra,
    LayerKind, NativeOrigin, Record, DESCR_CONSTS,
};
use oxilean_syntax::name::Name;
use std::sync::Arc;

fn finish(name: &str, reports: &[Report]) -> String {
    let mut text = format!("{TABLE_HEADER}\n");
    for report in reports {
        text.push_str(&report.row());
        text.push('\n');
    }
    let mut details = String::new();
    for report in reports {
        for (kind, count) in &report.error_kinds {
            details.push_str(&format!("{}\terror\t{count}\t{kind}\n", report.group));
        }
        for diff in &report.diffs {
            details.push_str(&format!("{}\t{diff}\n", report.group));
        }
    }
    eprintln!("{text}");
    if !details.is_empty() {
        eprintln!(
            "{}",
            details.lines().take(40).collect::<Vec<_>>().join("\n")
        );
    }
    if let Some(path) = write_out(&format!("{name}.table.md"), &text) {
        eprintln!("table: {}", path.display());
    }
    if let Some(path) = write_out(&format!("{name}.diffs.tsv"), &details) {
        eprintln!("diffs: {}", path.display());
    }
    text
}

fn assert_all_equal(report: &Report) {
    assert!(report.bypassed.is_empty(), "{}", report.row());
    assert!(report.records > 0, "no parser record measured");
    assert_eq!(
        (report.equal, report.different),
        (report.records, 0),
        "{}",
        report.row()
    );
}

/// The parser records of `core.jsonl` (`core.READY`: `parser 1217`).
const CORE_PARSERS: usize = 1_217;
/// The parser records of `mathlib.jsonl` (`mathlib.READY`: `parser 1821`).
const MATHLIB_PARSERS: usize = 1_821;
/// The per-file dumps under `local/` and their parser records (measured by `gate_local` on the
/// dump of `core.READY` / `mathlib.READY`; the per-file part has no READY file of its own).
const LOCAL_FILES: usize = 475;
const LOCAL_PARSERS: usize = 1_431;

/// The gate on the toolchain dump: the dump `OXILEAN_GRAMMAR_ROOT` names, or the toolchain
/// grammar compiled into the library (`grammar::embedded`) when the variable is not set; it
/// never skips.
#[test]
fn gate_core() {
    run_core("gate-core", &compute);
}

/// Gate G-b of phase 3a on the toolchain: the same records through the engine algebra.
#[test]
fn gate_core_engine() {
    run_core("gate-core-engine", &compute_engine);
}

fn run_core(table: &str, computation: Compute<'_>) {
    let (core, side) = match root() {
        Some(root) => env_texts(&root, "core"),
        None => {
            eprintln!("gate_core: the embedded toolchain grammar (OXILEAN_GRAMMAR_ROOT not set)");
            (
                embedded::CORE_JSONL.to_owned(),
                [
                    embedded::CORE_ALIASES,
                    embedded::CORE_MAPPINGS,
                    embedded::CORE_CONSTS,
                ]
                .concat(),
            )
        }
    };
    let report = measure(
        &Group {
            name: "core",
            lower: &[],
            kind: LayerKind::Core,
            text: &core,
            extra: &side,
        },
        &strip,
        computation,
    );
    finish(table, std::slice::from_ref(&report));
    assert_eq!(
        report.records, CORE_PARSERS,
        "core parser records (core.READY)"
    );
    assert_all_equal(&report);
}

/// The gate on the Mathlib dump (the toolchain below).
#[test]
#[ignore = "reads the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn gate_mathlib() {
    run_mathlib("gate-mathlib", &compute);
}

/// Gate G-b of phase 3a on Mathlib: the same records through the engine algebra.
#[test]
#[ignore = "reads the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn gate_mathlib_engine() {
    run_mathlib("gate-mathlib-engine", &compute_engine);
}

fn run_mathlib(table: &str, computation: Compute<'_>) {
    let root = mathlib_root();
    let core = env_layer(&root, "core", LayerKind::Core);
    let (mathlib, side) = env_texts(&root, "mathlib");
    let report = measure(
        &Group {
            name: "mathlib",
            lower: std::slice::from_ref(&core),
            kind: LayerKind::Mathlib,
            text: &mathlib,
            extra: &side,
        },
        &strip,
        computation,
    );
    finish(table, std::slice::from_ref(&report));
    assert_eq!(
        report.records, MATHLIB_PARSERS,
        "Mathlib parser records (mathlib.READY)"
    );
    assert_all_equal(&report);
}

/// The gate on every per-file dump (the toolchain and Mathlib below), file by file.
#[test]
#[ignore = "reads every per-file dump (OXILEAN_GRAMMAR_ROOT)"]
fn gate_local() {
    run_local("gate-local", &compute);
}

/// Gate G-b of phase 3a on the per-file dumps: the same records through the engine algebra.
#[test]
#[ignore = "reads every per-file dump (OXILEAN_GRAMMAR_ROOT)"]
fn gate_local_engine() {
    run_local("gate-local-engine", &compute_engine);
}

fn run_local(table: &str, computation: Compute<'_>) {
    let root = mathlib_root();
    let lower = [
        env_layer(&root, "core", LayerKind::Core),
        env_layer(&root, "mathlib", LayerKind::Mathlib),
    ];
    let mut files = Vec::new();
    jsonl_files_below(&root.join("local"), &mut files);
    let mut total = Report {
        group: format!("per-file ({} files)", files.len()),
        ..Report::default()
    };
    for path in &files {
        let text = read(path);
        let name = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let report = measure(
            &Group {
                name: &name,
                lower: &lower,
                kind: LayerKind::File,
                text: &text,
                extra: "",
            },
            &strip,
            computation,
        );
        total.records += report.records;
        total.equal += report.equal;
        total.different += report.different;
        total.errors += report.errors;
        total.bypassed.extend(report.bypassed.iter().cloned());
        for (k, n) in &report.error_kinds {
            *total.error_kinds.entry(k.clone()).or_default() += n;
        }
        total.diffs.extend(
            report
                .diffs
                .iter()
                .map(|d| format!("{}\t{d}", report.group)),
        );
    }
    finish(table, std::slice::from_ref(&total));
    assert_eq!(
        (files.len(), total.records),
        (LOCAL_FILES, LOCAL_PARSERS),
        "per-file dumps and their parser records"
    );
    assert_all_equal(&total);
}

/// The constants of the description compiler: the list the compiler applies equals the list the
/// dump tool read from Lean's `compileParserDescrCore`, and the toolchain grammar defines each
/// one (a `def` record, or native code of a primitive), so that no node is compiled from a
/// definition written into the compiler.
#[test]
fn the_description_compiler_constants_are_in_the_dump() {
    let Some(root) = root() else {
        return;
    };
    let core = read(&root.join("core.jsonl"));
    let header = core.lines().next().expect("a header line");
    let Ok(Record::Header(header)) = Record::from_json_line(header) else {
        panic!("the first line of core.jsonl is no header");
    };
    let listed: Vec<String> = header
        .stats
        .and_then(|stats| stats.descr_consts)
        .expect("stats.descr_consts in the core header")
        .iter()
        .map(Name::to_string)
        .collect();
    assert_eq!(listed, DESCR_CONSTS);
    let mut grammar = Grammar::new();
    grammar.push_shared(env_layer(&root, "core", LayerKind::Core));
    let grammar = Arc::new(grammar);
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    for name in DESCR_CONSTS.map(Name::dotted) {
        match grammar.const_def(&name) {
            Some(ConstDef::Descr { .. } | ConstDef::Expr { .. }) => {}
            None => assert!(
                native_spec(&name).is_some_and(|spec| spec.origin == NativeOrigin::Primitive),
                "{name}: no record and no primitive"
            ),
            Some(other) => panic!("{name}: {other:?}"),
        }
        compiler
            .eval_const(&name)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// Gate 4 with my own records: a computation that copies the stored values, given an unstripped
/// dump, is reported as bypassed; the real stripper is not.
#[test]
fn a_copying_computation_is_reported_as_bypassed() {
    let core = concat!(
        r#"{"type":"category","name":"term","behavior":"default","origin":"builtin","decl":"x","module":"M","scope":"global","new_here":true,"kinds":1,"leading_table_entries":1,"leading_any":0,"trailing_table_entries":0,"trailing_any":0}"#,
        "\n",
        r#"{"type":"def","name":"Lean.Parser.leadingNode","form":"expr","params":[{"i":0,"name":"n","parser":false,"type":"Lean.SyntaxNodeKind"},{"i":1,"name":"prec","parser":false,"type":"Nat"},{"i":2,"name":"p","parser":true,"type":"Lean.Parser.Parser"}],"body":{"t":"prim","name":"Lean.Parser.andthen","args":[{"t":"prim","name":"Lean.Parser.checkPrec","args":[{"t":"param","i":1,"name":"prec"}]},{"t":"prim","name":"Lean.Parser.andthen","args":[{"t":"prim","name":"Lean.Parser.node","args":[{"t":"param","i":0,"name":"n"},{"t":"param","i":2,"name":"p"}]},{"t":"prim","name":"Lean.Parser.setLhsPrec","args":[{"t":"param","i":1,"name":"prec"}]}]}]},"module":"M","package":"p","file":"M.lean"}"#,
        "\n",
        r#"{"type":"def","name":"Lean.Parser.symbol","form":"expr","params":[{"i":0,"name":"sym","parser":false,"type":"String"}],"body":{"t":"prim","name":"Lean.Parser.tokenWithAntiquot","args":[{"t":"prim","name":"Lean.Parser.symbolNoAntiquot","args":[{"t":"param","i":0,"name":"sym"}]}]},"module":"M","package":"p","file":"M.lean"}"#,
        "\n",
        r#"{"type":"parser","cat":"term","decl":"T.a","kind":"T.a","leading":true,"prio":1000,"first_tokens":{"k":"tokens","toks":["wrong"]},"filed":"tokens","tokens":["wrong"],"origin":"attribute","scope":"global","reg_module":"M","module":"M","package":"p","file":"M.lean","refs":[],"tree_form":"descr","tree":{"c":"node","kind":"T.a","prec":1024,"p":{"c":"symbol","val":"a"}}}"#,
        "\n"
    );
    let group = Group {
        name: "planted",
        lower: &[],
        kind: LayerKind::Core,
        text: core,
        extra: "",
    };
    let copy = |_: &grammar::harness::InfoCompiler,
                _: &oxilean_syntax::grammar::ParserEntry,
                line: &serde_json::Value| {
        Values::stored(line).ok_or_else(|| "nothing to copy".to_owned())
    };
    let planted = measure(&group, &no_strip, &copy);
    assert_eq!((planted.records, planted.equal), (1, 1));
    assert!(!planted.bypassed.is_empty());
    assert!(planted.row().contains("BYPASSED"), "{}", planted.row());
    // With the stripper, the copy finds nothing, and the honest computation is measured.
    let honest = measure(&group, &strip, &copy);
    assert!(honest.bypassed.is_empty());
    assert_eq!(honest.equal, 0);
    let real = measure(&group, &strip, &compute);
    assert!(real.bypassed.is_empty());
    // The stored values are wrong on purpose: the computation does not reproduce them.
    assert_eq!((real.equal, real.different), (0, 1), "{:?}", real.diffs);
    assert!(
        real.diffs[0].contains("first_tokens stored [wrong] computed [a]"),
        "{:?}",
        real.diffs
    );
}
