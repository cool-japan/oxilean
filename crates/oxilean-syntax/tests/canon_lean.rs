//! The names of `canon` against real Lean.
//!
//! `tests/fixtures/canon_names.lean` is a Lean program (`lean --run`) that prints Lean's
//! `Name.toString` of given names (`K` lines) and runs Lean's identifier reader `identFn` on
//! given texts (`I` lines). Its input for the repository fixture, `canon_names_fixture.in`, is
//! generated from the case lists below (our own names and texts); its output is stored in
//! `canon_names_fixture.out`.
//!
//! * `fixture_input_is_current`: the stored input is what the case lists generate.
//! * `fixture_replays`: every stored output line agrees with the Rust port.
//! * `fixture_regenerates` (only with `OXILEAN_LEAN_BIN`): Lean prints the stored output again.
//! * `canon_trees_agree_with_real_lean` (and `canon_trees_fixture_regenerates` with
//!   `OXILEAN_LEAN_BIN`): `tests/fixtures/canon_trees.lean` (toolchain only)
//!   parses 43 inputs with Lean's `parseCommand` and prints, per command, the canonical tree (the
//!   printer of the gold dump, no elision), every non-null node kind and every identifier with its
//!   raw text and its value; its output is `canon_trees_fixture.out` (run through
//!   `lean-guarded.sh`). Each tree is read with `canon::read_tree`, printed back, and the kinds
//!   and identifier values the reader built are compared with Lean's.
//! * `gold_names_against_lean` (ignored; `OXILEAN_LEAN_BIN` and the tables of `canon_gold.rs`
//!   in `OXILEAN_SYNTAX_OUT`): the same check for every distinct kind and identifier text of the
//!   gold dump, in one Lean process. Its input and output stay in `OXILEAN_SYNTAX_OUT`.
//!
//! Run the tests that start Lean from the built test binary, not through `cargo test` (the Lean
//! lock is waited for while cargo's lock is held otherwise).

mod common;
#[path = "canon/support.rs"]
mod support;

use common::{decode_hex, decode_name, encode_name, hex};
use oxilean_syntax::canon::{print, read_ident, read_kind, read_tree};
use oxilean_syntax::name::{add_macro_scope, Name};
use oxilean_syntax::syntax::{kinds, Syntax};
use oxilean_syntax::token::ident::identifier_name;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use support::{env_path, out_dir, required_path, ENV_LEAN_BIN};

const FIXTURE_IN: &str = include_str!("fixtures/canon_names_fixture.in");
const FIXTURE_OUT: &str = include_str!("fixtures/canon_names_fixture.out");
const TREES_OUT: &str = include_str!("fixtures/canon_trees_fixture.out");

/// Kind names (components; a component written `#<digits>` is numeric).
const KIND_CASES: &[&[&str]] = &[
    &["Lean", "Parser", "Term", "app"],
    &["term_+_"],
    &["Mathlib", "term[_|_]"],
    &["token", ","],
    &["a.b c", "d"],
    &["#x"],
    &["#a.b", "c"],
    &["?m", "x"],
    &["_"],
    &["x", "y✝"],
    &["a", "_inaccessible"],
    &["a»b"],
    &["x.y»", "z"],
    &["«x»"],
    &["exists"],
    &["82"],
    &["a", "#82"],
    &["", "x"],
    &["αβ", "x₁"],
    &["a", "b'"],
    &[
        "Lean",
        "Meta",
        "Simp",
        "_root_",
        "Lean",
        "Parser",
        "Command",
        "registerSimpAttr",
    ],
    &["term_»_"],
    &["a b"],
    &["ᵢ"],
];

/// Identifier texts.
const IDENT_CASES: &[&str] = &[
    "x",
    "Nat.succ_le",
    "«a b».c",
    "«term_[_]»",
    "α₁.h'.ok?.go!",
    "x.«»",
    "«»",
    "«(»",
    "_root_.x",
    "a.",
    ".a",
    "a..b",
    "1a",
    "a.1",
    "«a",
    "«a»b",
    "a b",
    "a-b",
    "ⁿ",
    "ₙ",
    "ᵐ",
    "x₁",
    "«exists»",
    "«82»",
    "foo.«bar»",
    "h.«2».x",
    "λ",
    "fun",
    "ℵ₀",
    "𝔸",
    "x!",
    "!x",
    "ᵢ",
    "a.ᵢ",
    "aᵢ",
    "'a",
    "a'",
    "_",
    "__x",
    "«a».«b».«c»",
    "x.«y.z»",
    "",
];

fn kind_case_name(parts: &[&str]) -> Name {
    parts.iter().fold(Name::anonymous(), |acc, part| {
        match part.strip_prefix('#').and_then(|d| d.parse::<u64>().ok()) {
            Some(n) => Name::mk_num(&acc, n),
            None => Name::mk_str(&acc, part),
        }
    })
}

/// The input of the repository fixture.
fn fixture_input() -> String {
    let mut names: Vec<Name> = KIND_CASES.iter().map(|p| kind_case_name(p)).collect();
    names.push(add_macro_scope(
        &Name::from_parts(&["Mod", "A"]),
        &Name::from_parts(&["a.b", "c"]),
        9,
    ));
    let mut text = String::new();
    for name in &names {
        let _ = writeln!(text, "K\t{}", encode_name(name));
    }
    for ident in IDENT_CASES {
        let _ = writeln!(text, "I\t{}", hex(ident));
    }
    text
}

/// Checks one output line of the Lean program against the Rust port; returns a description of
/// the disagreement, if any.
fn check_line(line: &str) -> Option<String> {
    let fields: Vec<&str> = line.split('\t').collect();
    match fields.as_slice() {
        ["K", enc, lean_hex] => {
            let name = decode_name(enc);
            let lean = decode_hex(lean_hex);
            let ours = name.to_string();
            if ours != lean {
                return Some(format!("toString {enc}: Lean {lean:?}, Rust {ours:?}"));
            }
            // The kind reader reads Lean's text back to the name unless it reports a doubt.
            match read_kind(&lean) {
                Ok(reading) if reading.doubt.is_none() && reading.name != name => Some(format!(
                    "read_kind {lean:?}: certain but {:?}",
                    reading.name
                )),
                Ok(_) => None,
                Err(e) => Some(format!("read_kind {lean:?}: {e}")),
            }
        }
        ["I", text_hex, status, enc, lean_hex] => {
            let text = decode_hex(text_hex);
            let ours = identifier_name(&text);
            let reading = match read_ident(&text) {
                Ok(reading) => reading,
                Err(e) => return Some(format!("read_ident {text:?}: {e}")),
            };
            match (*status, ours) {
                ("ok", Some(name)) => {
                    let lean = decode_name(enc);
                    if name != lean {
                        Some(format!("identifier {text:?}: Lean {lean:?}, Rust {name:?}"))
                    } else if name.to_string() != decode_hex(lean_hex) {
                        Some(format!("toString of identifier {text:?} differs"))
                    } else if reading.doubt.is_some() || reading.val != name {
                        Some(format!("read_ident {text:?}: {reading:?}"))
                    } else {
                        None
                    }
                }
                ("ok", None) => Some(format!("identifier {text:?}: Lean reads it, Rust does not")),
                (_, Some(name)) => Some(format!(
                    "identifier {text:?}: Lean says {status}, Rust reads {name:?}"
                )),
                (_, None) if reading.doubt.is_none() => {
                    Some(format!("read_ident {text:?}: no doubt reported"))
                }
                (_, None) => None,
            }
        }
        _ => Some(format!("malformed line {line:?}")),
    }
}

fn run_lean(lean: &Path, input: &Path) -> String {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let output = Command::new(lean)
        .arg("--run")
        .arg("canon_names.lean")
        .arg(input)
        .current_dir(&fixtures)
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    assert!(
        output.status.success(),
        "Lean failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("Lean prints UTF-8")
}

#[test]
fn fixture_input_is_current() {
    let generated = fixture_input();
    if generated != FIXTURE_IN {
        let path = std::env::temp_dir().join("canon_names_fixture.in");
        std::fs::write(&path, &generated).expect("a temporary file can be written");
        panic!(
            "tests/fixtures/canon_names_fixture.in is not what the case lists generate; \
             the generated input is in {}",
            path.display()
        );
    }
}

#[test]
fn fixture_replays() {
    let mut problems = Vec::new();
    let mut lines = 0;
    for line in FIXTURE_OUT.lines() {
        lines += 1;
        if let Some(problem) = check_line(line) {
            problems.push(problem);
        }
    }
    assert_eq!(
        lines,
        FIXTURE_IN.lines().count(),
        "one output line per input line"
    );
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn fixture_regenerates() {
    let Some(lean) = env_path(ENV_LEAN_BIN) else {
        return;
    };
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("canon_names_fixture.in");
    let output = run_lean(&lean, &input);
    assert!(
        output == FIXTURE_OUT,
        "Lean's output differs from canon_names_fixture.out"
    );
}

/// Reads the hexadecimal text in the last column of a table of `canon_gold.rs`, with the
/// structural name in the column before it.
fn table_rows(path: &Path) -> Vec<(String, String)> {
    let content = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {} (run canon_gold first): {e}", path.display()));
    content
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let n = fields.len();
            assert!(n >= 2, "bad row {line:?}");
            (fields[n - 2].to_owned(), fields[n - 1].to_owned())
        })
        .collect()
}

#[test]
#[ignore = "runs real Lean on every distinct name of the gold dump; needs OXILEAN_LEAN_BIN and the tables of canon_gold"]
fn gold_names_against_lean() {
    let lean = required_path(ENV_LEAN_BIN);
    let out = out_dir();
    let kinds = table_rows(&out.join("canon_kinds.tsv"));
    let idents = table_rows(&out.join("canon_idents.tsv"));
    let mut input = String::new();
    for (enc, _) in &kinds {
        let _ = writeln!(input, "K\t{enc}");
    }
    for (_, text_hex) in &idents {
        let _ = writeln!(input, "I\t{text_hex}");
    }
    let input_path = out.join("canon_lean_batch.in");
    std::fs::write(&input_path, &input).expect("the batch input can be written");
    let output = run_lean(&lean, &input_path);
    std::fs::write(out.join("canon_lean_batch.out"), &output)
        .expect("the batch output can be written");
    let mut problems = String::new();
    let mut problem_count = 0usize;
    let mut kinds_checked = 0usize;
    let mut idents_checked = 0usize;
    let mut idents_not_ok = 0usize;
    for line in output.lines() {
        if line.starts_with("K\t") {
            kinds_checked += 1;
        } else {
            idents_checked += 1;
            if !line.contains("\tok\t") {
                idents_not_ok += 1;
                let _ = writeln!(problems, "LEAN-NOT-OK\t{line}");
            }
        }
        if let Some(problem) = check_line(line) {
            problem_count += 1;
            let _ = writeln!(problems, "{problem}");
        }
    }
    let report = format!(
        "kinds checked\t{kinds_checked}\nidentifier texts checked\t{idents_checked}\n\
         identifier texts Lean's identFn does not read completely\t{idents_not_ok}\n\
         disagreements\t{problem_count}\n{problems}"
    );
    std::fs::write(out.join("canon_lean_report.txt"), &report).expect("the report can be written");
    eprint!("{report}");
    assert_eq!(kinds_checked, kinds.len());
    assert_eq!(idents_checked, idents.len());
    assert_eq!(problem_count, 0, "disagreements with Lean");
    // The counts of the report, pinned (W9 instrument 2, K1; from the W9 instrument's I7 run,
    // `canon_lean_report.txt`): the distinct kinds and identifier texts of the gold dump, and
    // the identifier texts Lean's `identFn` does not read completely, which are the three
    // texts the reader reports doubtful (the super- and subscript identifiers ᵐ ⁿ ₙ).
    assert_eq!(kinds.len(), 3_465, "distinct kinds of the gold dump");
    assert_eq!(
        idents.len(),
        431_756,
        "distinct identifier texts of the gold dump"
    );
    let not_ok: Vec<&str> = output
        .lines()
        .filter(|l| !l.starts_with("K\t") && !l.contains("\tok\t"))
        .filter_map(|l| l.split('\t').nth(1))
        .collect();
    assert_eq!(idents_not_ok, 3);
    assert_eq!(
        not_ok,
        ["e1b590", "e281bf", "e28299"],
        "texts identFn does not read completely"
    );
}

fn walk(stx: &Syntax, kinds_out: &mut Vec<String>, idents: &mut Vec<String>) {
    match stx {
        Syntax::Node(n) => {
            if n.kind != *kinds::null() {
                kinds_out.push(encode_name(&n.kind));
            }
            for a in &n.args {
                walk(a, kinds_out, idents);
            }
        }
        Syntax::Ident(i) => idents.push(format!("{}\t{}", hex(&i.raw_val), encode_name(&i.val))),
        _ => {}
    }
}

/// `canon_trees_fixture.out` is what real Lean prints for `canon_trees.lean` (only with
/// `OXILEAN_LEAN_BIN`; otherwise `skipped: …`).
#[test]
fn canon_trees_fixture_regenerates() {
    let Some(lean) = env_path(ENV_LEAN_BIN) else {
        return;
    };
    let (text, code) = common::run_lean_any_exit(lean.as_os_str(), "canon_trees.lean");
    assert_eq!(code, 0, "{text}");
    assert!(
        text == TREES_OUT,
        "Lean's output differs from canon_trees_fixture.out"
    );
}

#[test]
fn canon_trees_agree_with_real_lean() {
    use std::collections::BTreeMap;
    let mut trees: BTreeMap<(u32, u32), String> = BTreeMap::new();
    let mut lean_kinds: BTreeMap<(u32, u32), Vec<String>> = BTreeMap::new();
    let mut lean_idents: BTreeMap<(u32, u32), Vec<String>> = BTreeMap::new();
    for line in TREES_OUT.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let key = (f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0));
        match f[0] {
            "T" => {
                trees.insert(key, decode_hex(f[3]));
            }
            "K" => lean_kinds.entry(key).or_default().push(f[3].to_owned()),
            "I" => lean_idents
                .entry(key)
                .or_default()
                .push(format!("{}\t{}", f[3], f[4])),
            _ => {}
        }
    }
    let mut failures = Vec::new();
    for (key, text) in &trees {
        let read = match read_tree(text) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{key:?}: read error {e} on {text}"));
                continue;
            }
        };
        if !read.doubts.is_empty() {
            eprintln!("{key:?}: doubts {:?}", read.doubts);
        }
        let back = print(&read.syntax);
        if back != *text {
            failures.push(format!(
                "{key:?}: round trip\n  lean: {text}\n  ours: {back}"
            ));
        }
        let (mut k, mut i) = (Vec::new(), Vec::new());
        walk(&read.syntax, &mut k, &mut i);
        let lk = lean_kinds.get(key).cloned().unwrap_or_default();
        let li = lean_idents.get(key).cloned().unwrap_or_default();
        if k != lk {
            failures.push(format!("{key:?}: kinds\n  lean: {lk:?}\n  ours: {k:?}"));
        }
        if i != li {
            failures.push(format!(
                "{key:?}: identifiers\n  lean: {li:?}\n  ours: {i:?}"
            ));
        }
    }
    eprintln!(
        "canon trees: {} trees, {} kinds, {} identifiers from real Lean; {} failures",
        trees.len(),
        lean_kinds.values().map(Vec::len).sum::<usize>(),
        lean_idents.values().map(Vec::len).sum::<usize>(),
        failures.len()
    );
    for f in &failures {
        eprintln!("FAIL {f}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}
