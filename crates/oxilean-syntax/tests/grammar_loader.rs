//! Gate 3 (loader rules and key counts) and the filing of parsers into category tables.
//!
//! The rule tests use my own small records. The counts read the dump named by
//! `OXILEAN_GRAMMAR_ROOT` (core: always; Mathlib and per-file: `#[ignore]`).

mod grammar;

use grammar::{env_layer, jsonl_files_below, mathlib_root, read, root, write_out};
use oxilean_syntax::grammar::{
    add_parser, filing, CategoryRecord, Compiler, ConstDef, ConstSource, Filing, Grammar,
    GrammarCompiler, GrammarLayer, InfoAlgebra, LayerKind,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    FirstTokens, LeadingIdentBehavior, Parser, ParserCategory, ParserInfo,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

fn n(s: &str) -> Name {
    Name::dotted(s)
}

const CATEGORY: &str = r#"{"type":"category","name":"term","behavior":"default","origin":"builtin","decl":"x","module":"M","scope":"global","new_here":true,"kinds":0,"leading_table_entries":0,"leading_any":0,"trailing_table_entries":0,"trailing_any":0}"#;

fn parser_line(cat: &str, decl: &str, kind: Option<&str>, tree: &str) -> String {
    let kind = kind.map_or("null".to_owned(), |k| format!("\"{k}\""));
    format!(
        r#"{{"type":"parser","cat":"{cat}","decl":"{decl}","kind":{kind},"leading":true,"prio":1000,"first_tokens":{{"k":"unknown"}},"filed":"any","tokens":[],"origin":"attribute","scope":"global","reg_module":"M","module":"M","package":"p","file":"M.lean","refs":[],"tree_form":"descr","tree":{tree}}}"#
    )
}

fn def_line(name: &str, rest: &str) -> String {
    format!(r#"{{"type":"def","name":"{name}",{rest},"module":"M","package":"p","file":"M.lean"}}"#)
}

/// Rule 1: parser records are keyed by (cat, decl); a kind shared by several records, a kind
/// different from the declaration, and a missing kind are all fine.
#[test]
fn parser_records_are_keyed_by_category_and_declaration() {
    let text = [
        CATEGORY.to_owned(),
        parser_line(
            "term",
            "T.quot",
            Some("T.quot"),
            r#"{"c":"symbol","val":"a"}"#,
        ),
        parser_line(
            "command",
            "C.quot",
            Some("T.quot"),
            r#"{"c":"symbol","val":"b"}"#,
        ),
        parser_line(
            "tactic",
            "T.quot",
            Some("T.quot"),
            r#"{"c":"symbol","val":"c"}"#,
        ),
        parser_line("term", "T.nokind", None, r#"{"c":"symbol","val":"d"}"#),
        parser_line(
            "term",
            "T.quot",
            Some("T.quot"),
            r#"{"c":"symbol","val":"e"}"#,
        ),
    ]
    .join("\n");
    let layer = GrammarLayer::parse(LayerKind::Core, &text).expect("loads");
    assert_eq!(layer.parsers().len(), 5);
    assert_eq!(layer.parser_keys().count(), 4);
    assert_eq!(layer.duplicate_keys(), &[(n("term"), n("T.quot"))]);
    let tree_of = |cat: &str, decl: &str| {
        serde_json::to_string(&layer.parser(&n(cat), &n(decl)).expect("present").tree)
            .expect("json")
    };
    // The first record of a repeated key is kept; the same decl in another category is another
    // record.
    assert!(tree_of("term", "T.quot").contains("\"a\""));
    assert!(tree_of("tactic", "T.quot").contains("\"c\""));
    assert!(tree_of("command", "C.quot").contains("\"b\""));
    assert_eq!(
        layer
            .parser(&n("term"), &n("T.nokind"))
            .and_then(|p| p.kind.clone()),
        None
    );
    assert!(layer.parser(&n("term"), &n("C.quot")).is_none());
}

/// Rule 2: a `ref` (or `parser`) node may name a parser record, not a `def` record.
#[test]
fn a_reference_may_resolve_to_a_parser_record() {
    let text = [
        CATEGORY.to_owned(),
        parser_line("term", "T.inner", Some("T.inner"), r#"{"c":"symbol","val":"in"}"#),
        parser_line(
            "term",
            "T.outer",
            Some("T.outer"),
            r#"{"c":"binary","alias":"andthen","p":{"c":"ref","decl":"T.inner"},"q":{"c":"parser","decl":"T.inner"}}"#,
        ),
        def_line(
            "Lean.Parser.symbol",
            r#""form":"expr","params":[{"i":0,"name":"sym","parser":false,"type":"String"}],"body":{"t":"prim","name":"Lean.Parser.symbolNoAntiquot","args":[{"t":"param","i":0,"name":"sym"}]}"#,
        ),
        r#"{"type":"alias","alias":"andthen","arity":2,"decl":"Lean.Parser.andthen","decl_module":"M","auto_group_args":true,"new_here":true,"value":{"t":"prim","name":"Lean.Parser.andthen","args":[],"partial":true,"arity":2}}"#.to_owned(),
    ]
    .join("\n");
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Core, &text).expect("loads"));
    assert!(matches!(
        grammar.const_def(&n("T.inner")),
        Some(ConstDef::Descr {
            trailing: false,
            ..
        })
    ));
    assert_eq!(grammar.leading(&n("T.inner")), Some(true));
    let grammar = Arc::new(grammar);
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    let outer = grammar.parser(&n("term"), &n("T.outer")).expect("present");
    let info = compiler.compile_tree(&outer.tree).expect("compiles");
    assert_eq!(info.first_tokens, FirstTokens::single("in"));
    assert_eq!(info.tokens().len(), 2);
    let (leading, _) = compiler.parser_of_const(&n("T.inner")).expect("a parser");
    assert!(leading);
}

/// Rule 2 (planted fault `g-const-by-kind` of Verifier 1): a constant defined by a parser record
/// is found by its declaration, never by a node kind. Here the kind `T.inner` belongs to another
/// record (`T.decoy`, a different first token) and `T.inner`'s own kind is `T.other`.
#[test]
fn a_constant_is_found_by_declaration_not_by_kind() {
    let text = [
        CATEGORY.to_owned(),
        parser_line("term", "T.decoy", Some("T.inner"), r#"{"c":"symbol","val":"decoy"}"#),
        parser_line("term", "T.inner", Some("T.other"), r#"{"c":"symbol","val":"in"}"#),
        def_line(
            "Lean.Parser.symbol",
            r#""form":"expr","params":[{"i":0,"name":"sym","parser":false,"type":"String"}],"body":{"t":"prim","name":"Lean.Parser.symbolNoAntiquot","args":[{"t":"param","i":0,"name":"sym"}]}"#,
        ),
    ]
    .join("\n");
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Core, &text).expect("loads"));
    let grammar = Arc::new(grammar);
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    let (leading, info) = compiler
        .parser_of_const(&n("T.inner"))
        .expect("T.inner is a parser");
    assert!(leading);
    assert_eq!(info.first_tokens, FirstTokens::single("in"));
    assert!(grammar.const_def(&n("T.other")).is_none());
}

/// Rule 3: a tree-less stub of a per-file dump (`"error":"no value"`, or `opaque` "no
/// definition") never shadows a lower definition; alone, it is unavailable.
#[test]
fn a_stub_never_shadows_a_lower_definition() {
    let lower = [
        def_line(
            "D.withTree",
            r#""form":"descr","trailing":false,"tree":{"c":"symbol","val":"x"}"#,
        ),
        parser_line(
            "term",
            "D.parser",
            Some("D.parser"),
            r#"{"c":"symbol","val":"y"}"#,
        ),
        CATEGORY.to_owned(),
    ]
    .join("\n");
    let upper = [
        def_line("D.withTree", r#""form":"descr","trailing":false,"tree":null,"error":"no value""#),
        def_line(
            "D.parser",
            r#""form":"opaque","reason":"no definition (opaque, extern or axiom)","type_pp":"Lean.Parser.Parser""#,
        ),
        def_line("D.alone", r#""form":"descr","trailing":false,"tree":null,"error":"no value""#),
        def_line(
            "D.local",
            r#""form":"descr","trailing":false,"tree":{"c":"symbol","val":"z"}"#,
        ),
    ]
    .join("\n");
    let mut grammar = Grammar::new();
    grammar.push(GrammarLayer::parse(LayerKind::Mathlib, &lower).expect("loads"));
    grammar.push(GrammarLayer::parse(LayerKind::File, &upper).expect("loads"));
    let symbol_of = |name: &str| match grammar.const_def(&n(name)) {
        Some(ConstDef::Descr { tree, .. }) => serde_json::to_string(&*tree).expect("json"),
        other => format!("{other:?}"),
    };
    assert!(symbol_of("D.withTree").contains("\"x\""));
    assert!(symbol_of("D.parser").contains("\"y\""));
    assert!(symbol_of("D.local").contains("\"z\""));
    assert!(matches!(
        grammar.const_def(&n("D.alone")),
        Some(ConstDef::Unavailable(_))
    ));
    assert!(grammar.const_def(&n("D.unknown")).is_none());
}

/// Filing (`addLeadingParser`): under each distinct first token, or in the list tried at every
/// token; the declaration goes into the kinds; newest entry first.
#[test]
fn filing_follows_add_leading_parser() {
    let tokens = |ts: &[&str]| FirstTokens::Tokens(ts.iter().map(|t| Arc::from(*t)).collect());
    assert_eq!(
        filing(&tokens(&["$", "a", "$"])),
        Filing::Indexed(vec![n("$"), n("a")])
    );
    assert_eq!(
        filing(&FirstTokens::OptTokens(vec![Arc::from("x")])),
        Filing::Indexed(vec![n("x")])
    );
    assert_eq!(filing(&FirstTokens::Epsilon), Filing::Unindexed);
    assert_eq!(filing(&FirstTokens::Unknown), Filing::Unindexed);
    let mut category = ParserCategory::default();
    let parser =
        |ft: FirstTokens| Parser::new(ParserInfo::with_first_tokens(ft), Arc::new(|_, _| {}));
    add_parser(
        &mut category,
        true,
        n("A"),
        parser(tokens(&["$", "a", "$"])),
        1000,
    );
    add_parser(&mut category, true, n("B"), parser(tokens(&["a"])), 1000);
    add_parser(
        &mut category,
        true,
        n("C"),
        parser(FirstTokens::Unknown),
        1000,
    );
    add_parser(
        &mut category,
        false,
        n("D"),
        parser(FirstTokens::Epsilon),
        1000,
    );
    add_parser(&mut category, false, n("E"), parser(tokens(&["+"])), 1000);
    let names = |entries: &[oxilean_syntax::parser::TableEntry]| -> Vec<String> {
        entries.iter().map(|e| e.decl_name.to_string()).collect()
    };
    let tables = &category.tables;
    assert_eq!(names(tables.leading_table.get(&n("a"))), ["B", "A"]);
    assert_eq!(names(tables.leading_table.get(&n("$"))), ["A"]);
    assert_eq!(names(&tables.leading_parsers), ["C"]);
    assert_eq!(names(&tables.trailing_parsers), ["D"]);
    assert_eq!(names(tables.trailing_table.get(&n("+"))), ["E"]);
    assert_eq!(category.kinds.len(), 5);
}

/// `indexed`: the category's identifier behaviour.
#[test]
fn indexed_applies_the_identifier_behaviour() {
    use oxilean_syntax::grammar::filing::{indexed, PeekedToken};
    use oxilean_syntax::parser::TokenMap;
    let mut map: TokenMap<&str> = TokenMap::new();
    map.insert(n("ident"), "I");
    map.insert(n("exact"), "X");
    map.insert(n("num"), "N");
    let ident = PeekedToken::Ident(n("exact"));
    let other = PeekedToken::Ident(n("foo"));
    let got =
        |p: &PeekedToken, b| -> Vec<&str> { indexed(&map, p, b).into_iter().copied().collect() };
    assert_eq!(got(&ident, LeadingIdentBehavior::Default), ["I"]);
    assert_eq!(got(&ident, LeadingIdentBehavior::Symbol), ["X"]);
    assert_eq!(got(&ident, LeadingIdentBehavior::Both), ["X", "I"]);
    assert_eq!(got(&other, LeadingIdentBehavior::Both), ["I"]);
    assert_eq!(
        got(&PeekedToken::Ident(n("ident")), LeadingIdentBehavior::Both),
        ["I"]
    );
    assert_eq!(
        got(
            &PeekedToken::Atom("exact".to_owned()),
            LeadingIdentBehavior::Default
        ),
        ["X"]
    );
    assert_eq!(
        got(&PeekedToken::Node(n("num")), LeadingIdentBehavior::Default),
        ["N"]
    );
    assert!(got(&PeekedToken::Other, LeadingIdentBehavior::Both).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Real data (format 2, `OXILEAN_GRAMMAR_ROOT`).

/// Kinds of the parser records: kind different from decl, and no kind.
fn kind_counts(layer: &GrammarLayer) -> (usize, usize) {
    let differs = layer
        .parsers()
        .iter()
        .filter(|p| p.kind.as_ref().is_some_and(|k| *k != p.decl))
        .count();
    let none = layer.parsers().iter().filter(|p| p.kind.is_none()).count();
    (differs, none)
}

/// The core keys are distinct (1,217 records: `core` = Lean + Lake).
#[test]
fn core_keys_are_distinct() {
    let Some(root) = root() else {
        return;
    };
    let core = env_layer(&root, "core", LayerKind::Core);
    assert_eq!(core.parsers().len(), 1217);
    assert_eq!(core.parser_keys().count(), 1217);
    assert!(core.duplicate_keys().is_empty());
    assert!(core.duplicate_defs().is_empty());
    // Measured on dump v2: 24 records whose kind differs from the declaration, 12 without kind.
    assert_eq!(kind_counts(&core), (24, 12));
    assert_eq!(core.categories().count(), 30);
}

#[test]
#[ignore = "reads the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn core_and_mathlib_keys_are_distinct() {
    let root = mathlib_root();
    let core = env_layer(&root, "core", LayerKind::Core);
    let mathlib = env_layer(&root, "mathlib", LayerKind::Mathlib);
    assert!(mathlib.duplicate_keys().is_empty());
    assert!(mathlib.duplicate_defs().is_empty());
    let core_keys: BTreeSet<_> = core.parser_keys().collect();
    let mathlib_keys: BTreeSet<_> = mathlib.parser_keys().collect();
    eprintln!(
        "core {} mathlib {} union {} kinds {:?}",
        core_keys.len(),
        mathlib_keys.len(),
        core_keys.union(&mathlib_keys).count(),
        kind_counts(&mathlib)
    );
    assert_eq!((core_keys.len(), mathlib_keys.len()), (1217, 1821));
    assert_eq!(core_keys.intersection(&mathlib_keys).count(), 0);
    // Pinned (W9 instrument 2, K1; measured 2026-12-02 on dump v2): 16 Mathlib records whose
    // kind differs from the declaration, none without kind.
    assert_eq!(kind_counts(&mathlib), (16, 0));
    let defs_in_both = core
        .defs()
        .filter(|d| mathlib.def(&d.name).is_some())
        .count();
    assert_eq!(defs_in_both, 0, "a def record is written once");
}

/// Per-file dumps: no repeated key in a file; the tree-less stubs resolve to the Mathlib or core
/// definitions below them.
#[test]
#[ignore = "reads the per-file dumps (OXILEAN_GRAMMAR_ROOT)"]
fn per_file_keys_are_distinct_and_stubs_resolve_below() {
    let root = mathlib_root();
    let core = env_layer(&root, "core", LayerKind::Core);
    let mathlib = env_layer(&root, "mathlib", LayerKind::Mathlib);
    let mut files = Vec::new();
    jsonl_files_below(&root.join("local"), &mut files);
    let (mut records, mut duplicates, mut stubs, mut resolved) = (0, 0, 0, BTreeMap::new());
    for path in &files {
        let text = grammar::harness::strip(&read(path));
        let layer = GrammarLayer::parse(LayerKind::File, &text).expect("loads");
        records += layer.parsers().len();
        duplicates += layer.duplicate_keys().len();
        let stub_names: Vec<Name> = layer
            .defs()
            .filter(|d| d.error.is_some() || d.form == "opaque")
            .map(|d| d.name.clone())
            .collect();
        let mut grammar = Grammar::new();
        grammar.push_shared(core.clone());
        grammar.push_shared(mathlib.clone());
        grammar.push(layer);
        for name in stub_names {
            stubs += 1;
            let found = match grammar.const_def(&name) {
                Some(ConstDef::Descr { .. }) => "descr",
                Some(ConstDef::Expr { .. }) => "expr",
                Some(ConstDef::Native) => "native",
                Some(ConstDef::Unavailable(_)) => "unavailable",
                None => "unknown",
            };
            *resolved.entry(format!("{name} -> {found}")).or_insert(0) += 1;
        }
    }
    let summary: String = resolved
        .iter()
        .map(|(k, v)| format!("{k}\t{v}\n"))
        .collect();
    eprintln!(
        "{} files, {records} records, {duplicates} repeated keys, {stubs} stubs:\n{summary}",
        files.len()
    );
    write_out("loader-local-stubs.tsv", &summary);
    assert!(records > 0, "no per-file record");
    // Pinned (W9 instrument 2, K1; as `gate_local` of `tests/grammar_gate.rs`, and measured
    // 2026-12-02 on dump v2): 475 per-file dumps with 1,431 parser records; dump v2 has no
    // tree-less stub (no definition with an error or of the form `opaque`).
    assert_eq!(
        (files.len(), records),
        (475, 1_431),
        "per-file dumps and records"
    );
    assert_eq!(stubs, 0, "tree-less stubs");
    assert_eq!(duplicates, 0);
    assert!(
        resolved
            .keys()
            .all(|k| !k.ends_with("unavailable") && !k.ends_with("unknown")),
        "{summary}"
    );
}

/// Files every **global** parser record of `layers` (lowest first) into its category, as Lean's
/// `addLeadingParser`/`addTrailingParser` do, and compares the table sizes with the `category`
/// records of `categories_of`. (The tables of the dump are those of the environment after
/// import: scoped entries are active only after `open`, which is the environment's business.)
fn filing_counts(
    layers: Vec<Arc<GrammarLayer>>,
    categories_of: &GrammarLayer,
    imported: Option<&BTreeSet<String>>,
) -> (Vec<String>, Vec<String>) {
    let mut grammar = Grammar::new();
    for layer in &layers {
        grammar.push_shared(layer.clone());
    }
    let grammar = Arc::new(grammar);
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    let mut categories: BTreeMap<Name, ParserCategory> = BTreeMap::new();
    let mut errors = 0;
    let mut failed: BTreeSet<Name> = BTreeSet::new();
    for layer in &layers {
        for entry in layer.parsers() {
            if entry.scope != oxilean_syntax::grammar::Scope::Global {
                continue;
            }
            if imported.is_some_and(|m| !m.contains(&entry.reg_module.to_string())) {
                continue;
            }
            let category = categories.entry(entry.cat.clone()).or_default();
            let info = match compiler.compile_tree(&entry.tree) {
                Ok(info) => info,
                Err(_) => {
                    // The kind is added whatever the information; where it is filed is unknown.
                    category.kinds.insert(entry.decl.clone());
                    errors += 1;
                    failed.insert(entry.cat.clone());
                    continue;
                }
            };
            let parser = Parser::new(info, Arc::new(|_, _| {}));
            add_parser(
                category,
                entry.leading,
                entry.decl.clone(),
                parser,
                entry.prio,
            );
        }
    }
    let mut mismatches = Vec::new();
    let mut explained = Vec::new();
    let records: Vec<&CategoryRecord> = categories_of.categories().collect();
    for record in records {
        let empty = ParserCategory::default();
        let category = categories.get(&record.name).unwrap_or(&empty);
        let t = &category.tables;
        let sum =
            |m: &oxilean_syntax::parser::TokenMap<_>| m.iter().map(|(_, l)| l.len()).sum::<usize>();
        let got = (
            category.kinds.len(),
            sum(&t.leading_table),
            t.leading_parsers.len(),
            sum(&t.trailing_table),
            t.trailing_parsers.len(),
        );
        let want = (
            record.kinds as usize,
            record.leading_table_entries as usize,
            record.leading_any as usize,
            record.trailing_table_entries as usize,
            record.trailing_any as usize,
        );
        if got != want {
            let line = format!(
                "{}: (kinds, leading table, leading any, trailing table, trailing any) computed {got:?} recorded {want:?}",
                record.name
            );
            if failed.contains(&record.name) {
                explained.push(format!(
                    "{line} (the category has records that did not compile)"
                ));
            } else {
                mismatches.push(line);
            }
        }
    }
    if errors > 0 {
        explained.push(format!("{errors} records did not compile"));
    }
    (mismatches, explained)
}

/// Filing of every global core record against the category records.
#[test]
fn core_filing_matches_the_category_records() {
    let Some(root) = root() else {
        return;
    };
    let core = env_layer(&root, "core", LayerKind::Core);
    let (mismatches, explained) = filing_counts(vec![core.clone()], &core, None);
    let text = [mismatches.clone(), explained.clone()].concat().join("\n");
    write_out("filing-core.txt", &text);
    assert!(mismatches.is_empty() && explained.is_empty(), "{text}");
}

#[test]
#[ignore = "reads the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn mathlib_filing_matches_the_category_records() {
    let root = mathlib_root();
    let core = env_layer(&root, "core", LayerKind::Core);
    let mathlib = env_layer(&root, "mathlib", LayerKind::Mathlib);
    // The Mathlib environment imports a part of the toolchain modules: registrations of the
    // others are not in its tables.
    let imported: BTreeSet<String> = read(&root.join("mathlib.modules.txt"))
        .lines()
        .map(str::to_owned)
        .collect();
    let (mismatches, explained) =
        filing_counts(vec![core, mathlib.clone()], &mathlib, Some(&imported));
    let text = [mismatches.clone(), explained.clone()].concat().join("\n");
    eprintln!("{text}");
    write_out("filing-mathlib.txt", &text);
    assert!(mismatches.is_empty() && explained.is_empty(), "{text}");
}
