//! The gates of the `canon` track on the whole gold dump (`OXILEAN_GOLD_ROOT`).
//!
//! Ignored (it reads 783 MiB); run it with `--ignored`. Without `OXILEAN_GOLD_ROOT` it prints
//! a note and passes. Reports go to `OXILEAN_SYNTAX_OUT` (or a directory below the system's
//! temporary directory):
//!
//! * `canon_gold_report.txt`: the numbers of gates 1 to 4;
//! * `canon_failures.txt`: every tree that does not read or does not print back (empty when
//!   the gates pass);
//! * `canon_kinds.tsv`, `canon_idents.tsv`: every distinct kind and identifier text with its
//!   reading (input of the real-Lean check in `canon_lean.rs`); text fields are hexadecimal
//!   UTF-8, names in the structural encoding of the fixtures;
//! * `canon_null_anonymous.tsv`: every `[anonymous]` that is a null node.
//!
//! The gold dump is read file by file; one file is in memory at a time.

mod common;
#[path = "canon/support.rs"]
mod support;

use common::{encode_name, hex};
use oxilean_syntax::canon::{print, LeanNames, NameDoubt, Reader};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::{kinds, Syntax};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use support::{
    gold_files, gold_trees, ident_passes, kind_passes, needs_escaping, out_dir, print_opaque,
    required_path, OpaqueNames, Recording, ENV_GOLD_ROOT,
};

/// Numbers of the pinned gold dump measured by the reviews (map-validation, review-modes F8).
const PINNED_FILES: usize = 9_332;
const PINNED_LINES: usize = 452_570;
const PINNED_EMPTY_IDENTS: u64 = 761_565;
const PINNED_NULL_ANONYMOUS: u64 = 10;
/// Identifiers of Mathlib's super- and subscript parsers: raw text from the source, value from
/// the mapped text, so the text does not determine the value (measured by this test, then
/// pinned; see the documentation of `canon::names`).
const PINNED_DOUBTFUL_IDENT_TEXTS: &[&str] = &["ᵐ", "ⁿ", "ₙ"];
const PINNED_DOUBTFUL_IDENT_OCCURRENCES: u64 = 149;
const PINNED_DOUBTFUL_IDENT_COMMANDS: usize = 75;
/// Identifier texts with guillemets that `Name.toString` of the value would not write.
const PINNED_IDENTS_DISPLAY_DIFFERS: usize = 66;
/// The counts the report printed without asserting them, pinned (W9 instrument 2, K1; from the
/// W9 instrument's I7 run, `w9-instrument-work/out/canon_gold_report.txt`).
const PINNED_TREE_BYTES: usize = 578_408_532;
const PINNED_NODES: u64 = 27_787_520;
const PINNED_MAX_DEPTH: usize = 98;
const PINNED_DISTINCT_KINDS: usize = 3_465;
const PINNED_KINDS_ESCAPED: usize = 1_359;
const PINNED_ESCAPED_OCCURRENCES: u64 = 1_080_405;
const PINNED_DISTINCT_IDENTS: usize = 431_756;
const PINNED_IDENTS_WITH_GUILLEMETS: usize = 177;
/// The null nodes holding `[anonymous]`, by parent kind.
const PINNED_NULL_ANONYMOUS_PARENTS: [(&str, u64); 2] = [("Lean.Parser.Term.app", 2), ("null", 8)];
/// Gate 4: the opaque reader fails the name gate on these many distinct kinds and identifiers.
const PINNED_OPAQUE_KINDS_FAILING: usize = 3_377;
const PINNED_OPAQUE_IDENTS_FAILING: usize = 221_227;

/// What one walk over a tree read with structured names counts.
#[derive(Default)]
struct TreeStats {
    nodes: u64,
    max_depth: usize,
    kind_occurrences: HashMap<Name, u64>,
    ident_occurrences: HashMap<Box<str>, u64>,
    hygiene_nodes: u64,
    hygiene_malformed: Vec<String>,
    empty_idents: u64,
    empty_idents_outside_hygiene: u64,
    /// `[anonymous]` null nodes: parent kind -> count.
    null_anonymous: BTreeMap<String, u64>,
}

impl TreeStats {
    /// Walks `tree` with an explicit stack (node, depth, parent kind).
    fn walk(&mut self, tree: &Syntax, location: &str, null_rows: &mut String) {
        let mut stack: Vec<(&Syntax, usize, Option<&Name>)> = vec![(tree, 1, None)];
        while let Some((stx, depth, parent)) = stack.pop() {
            self.max_depth = self.max_depth.max(depth);
            match stx {
                Syntax::Node(node) => {
                    self.nodes += 1;
                    *self.kind_occurrences.entry(node.kind.clone()).or_insert(0) += 1;
                    if node.kind == *kinds::hygiene_info() {
                        self.hygiene_nodes += 1;
                        let well_formed = matches!(node.args.as_slice(),
                            [Syntax::Ident(id)] if id.raw_val.is_empty() && id.val.is_anonymous());
                        if !well_formed {
                            self.hygiene_malformed.push(location.to_owned());
                        }
                    }
                    if node.kind == *kinds::null() {
                        if let [Syntax::Ident(id)] = node.args.as_slice() {
                            if &*id.raw_val == "anonymous" {
                                let parent_text = parent.map_or("-".to_owned(), Name::to_string);
                                *self.null_anonymous.entry(parent_text.clone()).or_insert(0) += 1;
                                let _ = writeln!(null_rows, "{location}\t{parent_text}");
                            }
                        }
                    }
                    for child in node.args.iter().rev() {
                        stack.push((child, depth + 1, Some(&node.kind)));
                    }
                }
                Syntax::Ident(id) => {
                    if id.raw_val.is_empty() {
                        self.empty_idents += 1;
                        if parent != Some(kinds::hygiene_info()) {
                            self.empty_idents_outside_hygiene += 1;
                        }
                    } else {
                        *self
                            .ident_occurrences
                            .entry(id.raw_val.clone())
                            .or_insert(0) += 1;
                    }
                }
                Syntax::Atom(_) | Syntax::Missing => {}
            }
        }
    }
}

fn write_file(name: &str, content: &str) {
    let path = out_dir().join(name);
    std::fs::write(&path, content)
        .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}

#[test]
#[ignore = "reads the whole gold dump; run with --ignored and OXILEAN_GOLD_ROOT"]
fn gold_canon_gates() {
    let root = required_path(ENV_GOLD_ROOT);
    let files = gold_files(&root);
    let lean_source = LeanNames;
    let lean_names = Recording::new(&lean_source);
    let opaque_source = OpaqueNames;
    let opaque_names = Recording::new(&opaque_source);
    let mut lean_reader = Reader::new(&lean_names);
    let mut opaque_reader = Reader::new(&opaque_names);

    let mut stats = TreeStats::default();
    let mut lines = 0usize;
    let mut headers = 0usize;
    let mut read_errors = 0usize;
    let mut round_trip_failures = 0usize;
    let mut opaque_round_trip_failures = 0usize;
    let mut opaque_read_errors = 0usize;
    let mut doubts: BTreeMap<(bool, NameDoubt), u64> = BTreeMap::new();
    let mut doubt_rows = String::new();
    let mut doubt_trees: BTreeSet<String> = BTreeSet::new();
    let mut failures = String::new();
    let mut null_rows = String::new();
    let mut bytes = 0usize;
    let started = std::time::Instant::now();

    for (file_index, path) in files.iter().enumerate() {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let trees = match gold_trees(path) {
            Ok(trees) => trees,
            Err(error) => {
                read_errors += 1;
                let _ = writeln!(failures, "RECORD\t{rel}\t{error}");
                continue;
            }
        };
        for tree in &trees {
            lines += 1;
            bytes += tree.text.len();
            if tree.is_header {
                headers += 1;
            }
            let location = format!("{rel}:{}", tree.line);
            match lean_reader.read(&tree.text) {
                Ok(read) => {
                    let printed = print(&read.syntax);
                    if printed != tree.text {
                        round_trip_failures += 1;
                        let _ = writeln!(failures, "PRINT\t{location}\t{}", hex(&printed));
                    }
                    for doubt in &read.doubts {
                        *doubts.entry((doubt.is_kind, doubt.doubt)).or_insert(0) += 1;
                        doubt_trees.insert(location.clone());
                        let _ = writeln!(
                            doubt_rows,
                            "{location}\t{}\t{:?}\t{}",
                            if doubt.is_kind { "kind" } else { "ident" },
                            doubt.doubt,
                            hex(&doubt.text)
                        );
                    }
                    stats.walk(&read.syntax, &location, &mut null_rows);
                }
                Err(error) => {
                    read_errors += 1;
                    let _ = writeln!(failures, "READ\t{location}\t{error}");
                }
            }
            match opaque_reader.read(&tree.text) {
                Ok(read) => {
                    if print_opaque(&read.syntax) != tree.text {
                        opaque_round_trip_failures += 1;
                    }
                }
                Err(_) => opaque_read_errors += 1,
            }
        }
        if (file_index + 1) % 1000 == 0 {
            eprintln!(
                "progress: {} files, {lines} trees, {:.1} s",
                file_index + 1,
                started.elapsed().as_secs_f64()
            );
        }
    }
    let seconds = started.elapsed().as_secs_f64();

    // Gate 2 on the names the structured reader built.
    let lean_kinds = lean_names.kinds.borrow();
    let lean_idents = lean_names.idents.borrow();
    let mut kind_rows = String::new();
    let mut kinds_failing = 0usize;
    let mut kinds_escaped = 0usize;
    let mut escaped_occurrences = 0u64;
    let mut kinds_sorted: Vec<_> = lean_kinds.iter().collect();
    kinds_sorted.sort_by(|a, b| a.0.cmp(b.0));
    for (text, reading) in &kinds_sorted {
        let passes = kind_passes(text, reading);
        if !passes {
            kinds_failing += 1;
        }
        let escaped = needs_escaping(&reading.name);
        let count = stats
            .kind_occurrences
            .get(&reading.name)
            .copied()
            .unwrap_or(0);
        if escaped {
            kinds_escaped += 1;
            escaped_occurrences += count;
        }
        let _ = writeln!(
            kind_rows,
            "{count}\t{}\t{}\t{}\t{}\t{}",
            u8::from(passes),
            u8::from(escaped),
            reading.doubt.map_or("-".to_owned(), |d| format!("{d:?}")),
            encode_name(&reading.name),
            hex(text)
        );
    }
    let mut ident_rows = String::new();
    let mut idents_failing = 0usize;
    let mut idents_doubtful = 0usize;
    let mut doubtful_ident_texts = String::new();
    let mut idents_with_guillemets = 0usize;
    let mut idents_display_differs = 0usize;
    let mut idents_sorted: Vec<_> = lean_idents.iter().collect();
    idents_sorted.sort_by(|a, b| a.0.cmp(b.0));
    for (text, reading) in &idents_sorted {
        let passes = ident_passes(text, reading);
        if reading.doubt.is_some() {
            // Reported by the reader: the text does not determine the value (counted, listed).
            idents_doubtful += 1;
            let _ = write!(doubtful_ident_texts, " {text}");
        } else if !passes {
            idents_failing += 1;
        }
        if text.contains('«') {
            idents_with_guillemets += 1;
        }
        let display_same = reading.val.to_string() == **text;
        if !display_same {
            idents_display_differs += 1;
        }
        let count = stats
            .ident_occurrences
            .get(text.as_str())
            .copied()
            .unwrap_or(0);
        let _ = writeln!(
            ident_rows,
            "{count}\t{}\t{}\t{}\t{}\t{}",
            u8::from(passes),
            u8::from(display_same),
            reading.doubt.map_or("-".to_owned(), |d| format!("{d:?}")),
            encode_name(&reading.val),
            hex(text)
        );
    }
    // Gate 4: the same gate on the names of the opaque reader.
    let opaque_kinds_failing = opaque_names
        .kinds
        .borrow()
        .iter()
        .filter(|(text, reading)| !kind_passes(text, reading))
        .count();
    let opaque_idents_failing = opaque_names
        .idents
        .borrow()
        .iter()
        .filter(|(text, reading)| !ident_passes(text, reading))
        .count();
    let empty_ident_kinds_in_lean: u64 = stats.null_anonymous.values().sum();

    let mut report = String::new();
    let _ = writeln!(report, "canon gold pass over {}", root.display());
    let _ = writeln!(report, "seconds\t{seconds:.1}");
    let _ = writeln!(report, "== gate 1: round trip");
    let _ = writeln!(report, "files\t{}", files.len());
    let _ = writeln!(report, "lines (trees)\t{lines}");
    let _ = writeln!(report, "header trees\t{headers}");
    let _ = writeln!(report, "command trees\t{}", lines - headers);
    let _ = writeln!(report, "tree bytes\t{bytes}");
    let _ = writeln!(report, "read errors\t{read_errors}");
    let _ = writeln!(report, "round-trip failures\t{round_trip_failures}");
    let _ = writeln!(report, "nodes\t{}", stats.nodes);
    let _ = writeln!(report, "max depth\t{}", stats.max_depth);
    let _ = writeln!(report, "trees with doubtful names\t{}", doubt_trees.len());
    let _ = writeln!(report, "doubtful names (occurrences)");
    for ((is_kind, doubt), count) in &doubts {
        let _ = writeln!(
            report,
            "  {}\t{doubt:?}\t{count}",
            if *is_kind { "kind" } else { "ident" }
        );
    }
    let _ = writeln!(report, "== gate 2: names");
    let _ = writeln!(report, "distinct kinds\t{}", lean_kinds.len());
    let _ = writeln!(report, "distinct kinds failing\t{kinds_failing}");
    let _ = writeln!(report, "distinct kinds needing escaping\t{kinds_escaped}");
    let _ = writeln!(
        report,
        "node occurrences of those kinds\t{escaped_occurrences}"
    );
    let _ = writeln!(report, "distinct identifier texts\t{}", lean_idents.len());
    let _ = writeln!(report, "distinct identifiers reported doubtful by the reader\t{idents_doubtful}\t{doubtful_ident_texts}");
    let _ = writeln!(
        report,
        "distinct identifiers not doubtful and failing\t{idents_failing}"
    );
    let _ = writeln!(
        report,
        "identifier texts with guillemets\t{idents_with_guillemets}"
    );
    let _ = writeln!(
        report,
        "identifier texts != toString of value\t{idents_display_differs}"
    );
    let _ = writeln!(report, "== gate 3: empty identifier and null nodes");
    let _ = writeln!(report, "hygieneInfo nodes\t{}", stats.hygiene_nodes);
    let _ = writeln!(
        report,
        "hygieneInfo nodes not (one empty identifier)\t{}",
        stats.hygiene_malformed.len()
    );
    let _ = writeln!(report, "empty identifiers\t{}", stats.empty_idents);
    let _ = writeln!(
        report,
        "empty identifiers outside hygieneInfo\t{}",
        stats.empty_idents_outside_hygiene
    );
    let _ = writeln!(
        report,
        "null nodes [anonymous]\t{empty_ident_kinds_in_lean}"
    );
    for (parent, count) in &stats.null_anonymous {
        let _ = writeln!(report, "  parent {parent}\t{count}");
    }
    let _ = writeln!(report, "== gate 4: opaque names");
    let _ = writeln!(report, "opaque read errors\t{opaque_read_errors}");
    let _ = writeln!(
        report,
        "opaque round-trip failures\t{opaque_round_trip_failures}"
    );
    let _ = writeln!(
        report,
        "opaque distinct kinds failing gate 2\t{opaque_kinds_failing}"
    );
    let _ = writeln!(
        report,
        "opaque distinct identifiers failing gate 2\t{opaque_idents_failing}"
    );
    for malformed in stats.hygiene_malformed.iter().take(20) {
        let _ = writeln!(failures, "HYGIENE\t{malformed}");
    }
    write_file("canon_gold_report.txt", &report);
    write_file("canon_failures.txt", &failures);
    write_file("canon_kinds.tsv", &kind_rows);
    write_file("canon_idents.tsv", &ident_rows);
    write_file("canon_null_anonymous.tsv", &null_rows);
    write_file("canon_doubts.tsv", &doubt_rows);
    eprint!("{report}");

    // Gate 1.
    assert_eq!(files.len(), PINNED_FILES, "files");
    assert_eq!(lines, PINNED_LINES, "trees and headers");
    assert_eq!(headers, PINNED_FILES, "one header tree per file");
    assert_eq!(read_errors, 0, "read errors");
    assert_eq!(round_trip_failures, 0, "round-trip failures");
    // Gate 2.
    assert_eq!(kinds_failing, 0, "kinds failing the name gate");
    assert_eq!(idents_failing, 0, "identifiers failing the name gate");
    assert_eq!(
        doubts.keys().filter(|(is_kind, _)| *is_kind).count(),
        0,
        "doubtful kinds"
    );
    let doubtful_texts: Vec<&str> = idents_sorted
        .iter()
        .filter(|(_, reading)| reading.doubt.is_some())
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(
        doubtful_texts, PINNED_DOUBTFUL_IDENT_TEXTS,
        "doubtful identifiers"
    );
    assert_eq!(
        doubts.get(&(false, NameDoubt::NotIdentifierText)).copied(),
        Some(PINNED_DOUBTFUL_IDENT_OCCURRENCES)
    );
    assert_eq!(doubts.len(), 1, "only NotIdentifierText occurs");
    assert_eq!(doubt_trees.len(), PINNED_DOUBTFUL_IDENT_COMMANDS);
    assert_eq!(idents_display_differs, PINNED_IDENTS_DISPLAY_DIFFERS);
    // Gate 3.
    assert!(
        stats.hygiene_malformed.is_empty(),
        "malformed hygieneInfo nodes"
    );
    assert_eq!(stats.empty_idents_outside_hygiene, 0);
    assert_eq!(stats.empty_idents, stats.hygiene_nodes);
    assert_eq!(stats.empty_idents, PINNED_EMPTY_IDENTS);
    assert_eq!(empty_ident_kinds_in_lean, PINNED_NULL_ANONYMOUS);
    // Gate 4: the opaque reader passes the round trip and fails the name gate.
    assert_eq!(opaque_read_errors, 0);
    assert_eq!(opaque_round_trip_failures, 0);
    assert_eq!(opaque_kinds_failing, PINNED_OPAQUE_KINDS_FAILING);
    assert_eq!(opaque_idents_failing, PINNED_OPAQUE_IDENTS_FAILING);
    // The counts of the report (W9 instrument 2, K1).
    assert_eq!(bytes, PINNED_TREE_BYTES, "tree bytes");
    assert_eq!(stats.nodes, PINNED_NODES, "nodes");
    assert_eq!(stats.max_depth, PINNED_MAX_DEPTH, "max depth");
    assert_eq!(lean_kinds.len(), PINNED_DISTINCT_KINDS, "distinct kinds");
    assert_eq!(
        kinds_escaped, PINNED_KINDS_ESCAPED,
        "kinds needing escaping"
    );
    assert_eq!(
        escaped_occurrences, PINNED_ESCAPED_OCCURRENCES,
        "node occurrences of the kinds needing escaping"
    );
    assert_eq!(
        lean_idents.len(),
        PINNED_DISTINCT_IDENTS,
        "distinct identifier texts"
    );
    assert_eq!(
        idents_with_guillemets, PINNED_IDENTS_WITH_GUILLEMETS,
        "identifier texts with guillemets"
    );
    let parents: Vec<(String, u64)> = stats
        .null_anonymous
        .iter()
        .map(|(p, n)| (p.clone(), *n))
        .collect();
    let want: Vec<(String, u64)> = PINNED_NULL_ANONYMOUS_PARENTS
        .iter()
        .map(|(p, n)| ((*p).to_owned(), *n))
        .collect();
    assert_eq!(parents, want, "null nodes [anonymous] by parent");
}
