//! The fixtures of task 1.5 (`tests/fixtures/study/`, layout and probe context in
//! `tests/study/mod.rs`): the real-Lean tests of the engine study, our own text, with Lean's
//! answers to them.
//!
//! What is checked here, without any variable:
//!
//! * the manifest's counts are the files' counts, and the totals are the ones below;
//! * every expected tree (header and command trees of `gold.jsonl`, the trees of successful
//!   probes) reads through `canon` and prints back byte for byte, without a doubtful name;
//! * every parser state (each command's active `<category>:<kind>` entries, token table and
//!   categories) resolves against the embedded toolchain grammar and, for classes A' and B, the
//!   file's own `grammar.jsonl`, with nothing unresolved, and the token table equals the union
//!   of the tokens that the compiler computes for the resolved records; class A needs no
//!   per-file record, A' does;
//! * the leaves of every expected tree read back from the input with the token reader and that
//!   state's token table (rules R1-R6 of `tests/study/readback.rs`);
//! * every probe prints back to the message Lean printed; its failure position is the byte
//!   offset `filemap` gives for Lean's line and column; every message lies on its command;
//! * the `#w7tok` probes agree with the token table of their state, the doc probes of
//!   `g01_options` (Lean's frontend: Verso or plain) with the trees of their commands.
//!
//! With `OXILEAN_LEAN_BIN` (ignored test, about a minute): `lean --json` on every input with
//! messages prints `messages.jsonl` again, and `frontdump.lean` prints `frontdump.out` again.
//!
//! What waits: the trees and failure positions of the probes and the trees of the commands are
//! the engine's gate (phase 3, mode G with these states); message texts are a phase-7 gate; the
//! `syn`/`descr`/`print`/`alias` data and the per-file records are the command side's (phase 4).

mod common;
#[path = "study/readback.rs"]
mod readback;
#[path = "study/mod.rs"]
mod study;

use oxilean_syntax::canon::{print, read_tree};
use oxilean_syntax::filemap::{FileMap, Position};
use oxilean_syntax::grammar::{Compiler, InfoAlgebra, LayerKind};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::{BytePos, Syntax};
use readback::{token_table, Report, Source};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::process::Command;
use study::{Class, Fixture};

/// Totals of the manifest (pinned: the documentation quotes them).
const FILES: usize = 49;
const FILES_A: usize = 24;
const FILES_A_PRIME: usize = 1;
const FILES_B: usize = 22;
const FILES_D: usize = 2;
const COMMANDS: usize = 1_436;
const MESSAGES: usize = 1_213;
const PARSE_OK: usize = 393;
const PARSE_FAIL: usize = 133;
const TOKEN_PROBES: usize = 27;
const DOC_PROBES: usize = 27;
const DATA_MESSAGES: usize = 593;
const DIAGNOSTICS: usize = 67;
const GRAMMAR_RECORDS: usize = 1_043;

#[test]
fn the_manifest_counts_are_the_files() {
    let fixtures = study::load_all();
    let mut by_class: BTreeMap<Class, usize> = BTreeMap::new();
    let mut totals = [0usize; 10];
    for f in &fixtures {
        let r = &f.row;
        *by_class.entry(r.class).or_default() += 1;
        assert_eq!(r.bytes, f.input.len(), "{}: bytes", r.id);
        assert_eq!(r.commands, f.commands.len(), "{}: commands", r.id);
        let grammar_records = f.grammar.as_ref().map_or(0, |g| g.lines().count() - 1);
        assert_eq!(
            r.grammar_records, grammar_records,
            "{}: grammar records",
            r.id
        );
        assert_eq!(r.messages, f.messages.len(), "{}: messages", r.id);
        let count = |class: &str| f.probes.iter().filter(|p| p.class == class).count();
        let ok = f
            .probes
            .iter()
            .filter(|p| p.class == "parse" && p.ok.is_some())
            .count();
        let fail = f
            .probes
            .iter()
            .filter(|p| p.class == "parse" && p.fail.is_some())
            .count();
        assert_eq!(
            (r.parse_ok, r.parse_fail),
            (ok, fail),
            "{}: parse probes",
            r.id
        );
        assert_eq!(r.token_probes, count("token"), "{}: token probes", r.id);
        assert_eq!(r.doc_probes, count("doc"), "{}: doc probes", r.id);
        let (data, diagnostics) = if f.probes.is_empty() {
            let diag = f
                .messages
                .iter()
                .filter(|m| m.severity != "information")
                .count();
            (f.messages.len() - diag, diag)
        } else {
            let data = [
                "syn",
                "descr",
                "alias",
                "print",
                "category-tables",
                "eval-info",
                "info",
            ];
            (
                f.probes
                    .iter()
                    .filter(|p| data.contains(&p.class.as_str()))
                    .count(),
                count("diagnostic"),
            )
        };
        assert_eq!(
            (r.data_messages, r.diagnostics),
            (data, diagnostics),
            "{}: data",
            r.id
        );
        // Every probe record is accounted for, and every message has exactly one record.
        if !f.probes.is_empty() {
            let msgs: Vec<usize> = f.probes.iter().filter_map(|p| p.msg).collect();
            assert_eq!(
                msgs,
                (0..f.messages.len()).collect::<Vec<_>>(),
                "{}: one probe record per message",
                r.id
            );
        }
        let exists = |name: &str| f.dir.join(name).exists();
        let regen: Vec<&str> = [
            ("gold", exists("gold.jsonl")),
            ("grammar", exists("grammar.jsonl")),
            ("json", exists("messages.jsonl")),
            ("frontdump", exists("frontdump.out")),
            ("probes", exists("probes.jsonl")),
        ]
        .iter()
        .filter(|(_, e)| *e)
        .map(|(k, _)| *k)
        .collect();
        assert_eq!(r.regen, regen, "{}: regen column", r.id);
        for (t, v) in totals.iter_mut().zip([
            r.commands,
            r.messages,
            r.parse_ok,
            r.parse_fail,
            r.token_probes,
            r.doc_probes,
            r.data_messages,
            r.diagnostics,
            r.grammar_records,
            1,
        ]) {
            *t += v;
        }
    }
    assert_eq!(
        totals,
        [
            COMMANDS,
            MESSAGES,
            PARSE_OK,
            PARSE_FAIL,
            TOKEN_PROBES,
            DOC_PROBES,
            DATA_MESSAGES,
            DIAGNOSTICS,
            GRAMMAR_RECORDS,
            FILES
        ]
    );
    let class = |c| by_class.get(&c).copied().unwrap_or(0);
    assert_eq!(
        [
            class(Class::A),
            class(Class::APrime),
            class(Class::B),
            class(Class::D)
        ],
        [FILES_A, FILES_A_PRIME, FILES_B, FILES_D]
    );
    // Every file of the directory is named by the manifest.
    let ids: BTreeSet<String> = fixtures.iter().map(|f| f.row.id.clone()).collect();
    for entry in std::fs::read_dir(study::root()).expect("the fixture directory") {
        let name = entry
            .expect("a directory entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        assert!(
            name == "MANIFEST.tsv" || name == "sets" || ids.contains(&name),
            "{name} is not in MANIFEST.tsv"
        );
    }
}

fn round_trip(text: &str, what: &str, doubts: &mut Vec<String>) {
    let read =
        read_tree(text).unwrap_or_else(|e| panic!("{what}: canon cannot read the tree: {e}"));
    for d in &read.doubts {
        doubts.push(format!("{what}: {d:?}"));
    }
    assert_eq!(
        print(&read.syntax),
        text,
        "{what}: the tree does not print back"
    );
}

#[test]
fn every_expected_tree_reads_and_prints_back() {
    let mut trees = 0;
    let mut doubts = Vec::new();
    for f in study::load_all() {
        if let Some(h) = &f.header {
            round_trip(&h.header_tree, &format!("{} header", f.row.id), &mut doubts);
            trees += 1;
        }
        for c in &f.commands {
            round_trip(
                &c.tree,
                &format!("{} command {}", f.row.id, c.i),
                &mut doubts,
            );
            trees += 1;
        }
        for p in &f.probes {
            if let Some(tree) = &p.ok {
                round_trip(
                    tree,
                    &format!("{} message {:?}", f.row.id, p.msg),
                    &mut doubts,
                );
                trees += 1;
            }
        }
    }
    assert_eq!(trees, FILES - FILES_D + COMMANDS + PARSE_OK);
    assert!(doubts.is_empty(), "doubtful names:\n{}", doubts.join("\n"));
    eprintln!("{trees} trees read and printed back");
}

/// The tokens the compiler computes for the records of a grammar, by key, computed once.
struct TokenCache {
    tokens: HashMap<(Name, Name, bool), Option<Vec<String>>>,
}

fn split_kind(entry: &str) -> (Name, Name) {
    let (cat, kind) = entry
        .split_once(':')
        .unwrap_or_else(|| panic!("no ':' in {entry:?}"));
    let name = |t: &str| Name::from_display(t).unwrap_or_else(|e| panic!("{t:?}: {e}"));
    (name(cat), name(kind))
}

/// Resolves every state of a fixture; returns (states, unresolved entries, token differences).
/// Without the file's records, only resolution is checked (`with_tokens` false).
fn resolve(
    f: &Fixture,
    with_file: bool,
    cache: &mut TokenCache,
) -> (usize, Vec<String>, Vec<String>) {
    let with_tokens = with_file;
    let grammar = if with_file {
        f.grammar()
    } else {
        let mut g = oxilean_syntax::grammar::Grammar::new();
        g.push_shared(study::core_layer());
        std::sync::Arc::new(g)
    };
    let file_layer = grammar
        .layers()
        .iter()
        .find(|l| l.kind() == LayerKind::File)
        .cloned();
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    let categories: BTreeSet<String> = grammar
        .layers()
        .iter()
        .flat_map(|l| {
            l.categories()
                .map(|c| c.name.to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    let mut unresolved = BTreeSet::new();
    let mut token_diffs = Vec::new();
    let states = f.states();
    // The file's own records compile in this grammar only; the core's are cached across files.
    let mut file_tokens: HashMap<(Name, Name), Option<Vec<String>>> = HashMap::new();
    let compile = |tree| {
        compiler.compile_tree(tree).ok().map(|i| {
            i.tokens()
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<String>>()
        })
    };
    // The union is kept incrementally: each token counts the active entries that contribute it,
    // and only the entries added or removed since the previous command are looked at.
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut active: HashMap<String, Vec<String>> = HashMap::new();
    let empty = BTreeSet::new();
    let mut previous: &BTreeSet<String> = &empty;
    for (c, state) in f.commands.iter().zip(&states) {
        for entry in previous.difference(&state.kinds) {
            for t in active.remove(entry).unwrap_or_default() {
                if let Some(n) = counts.get_mut(&t) {
                    *n -= 1;
                    if *n == 0 {
                        counts.remove(&t);
                    }
                }
            }
        }
        for entry in state.kinds.difference(previous) {
            let (cat, decl) = split_kind(entry);
            let Some(record) = grammar.parser(&cat, &decl) else {
                unresolved.insert(entry.clone());
                continue;
            };
            if !with_tokens {
                continue;
            }
            let from_file = file_layer
                .as_ref()
                .is_some_and(|l| l.parser(&cat, &decl).is_some());
            let tokens = if from_file {
                file_tokens
                    .entry((cat, decl))
                    .or_insert_with(|| compile(&record.tree))
                    .clone()
            } else {
                cache
                    .tokens
                    .entry((cat, decl, false))
                    .or_insert_with(|| compile(&record.tree))
                    .clone()
            };
            let Some(mut tokens) = tokens else {
                unresolved.insert(format!("{entry} (does not compile)"));
                continue;
            };
            tokens.sort();
            tokens.dedup();
            for t in &tokens {
                *counts.entry(t.clone()).or_default() += 1;
            }
            active.insert(entry.clone(), tokens);
        }
        previous = &state.kinds;
        let union: BTreeSet<String> = counts.keys().cloned().collect();
        for cat in &state.categories {
            if !categories.contains(cat) {
                unresolved.insert(format!("category {cat}"));
            }
        }
        if with_tokens && union != state.tokens {
            let extra: Vec<&String> = union.difference(&state.tokens).take(5).collect();
            let missing: Vec<&String> = state.tokens.difference(&union).take(5).collect();
            token_diffs.push(format!(
                "{} command {}: extra {extra:?} missing {missing:?}",
                f.row.id, c.i
            ));
        }
    }
    (states.len(), unresolved.into_iter().collect(), token_diffs)
}

#[test]
fn every_state_resolves_and_gives_the_token_table() {
    let mut cache = TokenCache {
        tokens: HashMap::new(),
    };
    let mut states = 0;
    let mut problems = Vec::new();
    for f in study::load_all() {
        if f.header.is_none() {
            continue;
        }
        let (n, unresolved, diffs) = resolve(&f, true, &mut cache);
        states += n;
        if !unresolved.is_empty() {
            problems.push(format!("{}: unresolved {unresolved:?}", f.row.id));
        }
        problems.extend(diffs);
        // Class A needs no record of its own; A' does (that is why it is A').
        let (_, core_only, _) = resolve(&f, false, &mut cache);
        match f.row.class {
            Class::A if !core_only.is_empty() => {
                problems.push(format!(
                    "{}: class A needs its file records: {core_only:?}",
                    f.row.id
                ));
            }
            Class::APrime if core_only.is_empty() => {
                problems.push(format!(
                    "{}: class A' resolves without its file records",
                    f.row.id
                ));
            }
            _ => {}
        }
    }
    assert_eq!(states, COMMANDS);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    eprintln!("{states} states: every entry resolves, every token table is the union of the records' tokens");
}

/// The identifiers the inner open declarations of a tree activate at parse time.
fn inner_open_ids(stx: &Syntax, out: &mut Vec<Name>) {
    if let Syntax::Node(n) = stx {
        out.extend(oxilean_syntax::parser::parse_time_open_ids(stx));
        n.args.iter().for_each(|a| inner_open_ids(a, out));
    }
}

/// The tokens of the file's scoped syntax per namespace (`grammar.jsonl`, `scope` `scoped`).
fn scoped_tokens(grammar: Option<&str>) -> HashMap<Name, BTreeSet<String>> {
    let mut out: HashMap<Name, BTreeSet<String>> = HashMap::new();
    for line in grammar.unwrap_or_default().lines() {
        let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let (Some("scoped"), Some(ns)) = (
            record.get("scope").and_then(|v| v.as_str()),
            record.get("ns").and_then(|v| v.as_str()),
        ) else {
            continue;
        };
        let tokens = record
            .get("tokens")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(str::to_owned));
        out.entry(Name::dotted(ns)).or_default().extend(tokens);
    }
    out
}

/// The token table with the tokens the inner open declarations of `tree` activate (the
/// corpus's activation; the fixtures' scoped syntax lives in top-level namespaces).
fn with_inner_opens(
    tree: &Syntax,
    tokens: &BTreeSet<String>,
    scoped: &HashMap<Name, BTreeSet<String>>,
) -> Option<oxilean_syntax::token::TokenTable> {
    let mut ids = Vec::new();
    inner_open_ids(tree, &mut ids);
    let mut extended = tokens.clone();
    for id in &ids {
        extended.extend(scoped.get(id).into_iter().flatten().cloned());
    }
    (extended.len() > tokens.len()).then(|| token_table(&extended))
}

#[test]
fn the_leaves_of_every_tree_read_back_from_the_input() {
    let mut commands = Report::default();
    let mut probes = Report::default();
    for f in study::load_all() {
        if f.header.is_none() {
            continue;
        }
        let file_name = format!("{}.lean", f.row.id);
        let states = f.states();
        let scoped = scoped_tokens(f.grammar.as_deref());
        let mut last: Option<(&BTreeSet<String>, oxilean_syntax::token::TokenTable)> = None;
        for (c, state) in f.commands.iter().zip(&states) {
            let table = match &last {
                Some((tokens, table)) if *tokens == &state.tokens => table.clone(),
                _ => token_table(&state.tokens),
            };
            last = Some((&state.tokens, table.clone()));
            let tree = readback::tree(&c.tree);
            let command_table =
                with_inner_opens(&tree, &state.tokens, &scoped).unwrap_or_else(|| table.clone());
            let mut source = Source::new(&f.input, &file_name, command_table);
            let ctx = format!("{} command {}", f.row.id, c.i);
            let parse_error = c
                .errors
                .iter()
                .find(|e| e.phase == "parse")
                .map(|e| e.msg.as_str());
            commands.add(source.read_command(&tree, c.range, parse_error, &ctx));
            for p in f.probes.iter().filter(|p| p.cmd == Some(c.i)) {
                if let (Some(tree), Some(input)) = (&p.ok, &p.input) {
                    let tree = readback::tree(tree);
                    let probe_table = with_inner_opens(&tree, &state.tokens, &scoped)
                        .unwrap_or_else(|| table.clone());
                    let source = Source::new(input, "<input>", probe_table);
                    let ctx = format!("{} message {:?} {input:?}", f.row.id, p.msg);
                    probes.add(source.read_probe(&tree, &ctx));
                }
            }
        }
    }
    eprintln!("commands: {commands:?}");
    eprintln!("probes: trees {}, leaves {}, by token {}, after dot {}, by text {}, zero width {}, choices {}", probes.trees, probes.leaves, probes.by_token, probes.after_dot, probes.by_text, probes.zero_width, probes.choices);
    assert_eq!(commands.trees, COMMANDS);
    assert_eq!(probes.trees, PARSE_OK);
    let mut failures = commands.failures.clone();
    failures.extend(probes.failures.clone());
    assert!(
        failures.is_empty(),
        "{} leaves do not read back:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(probes.after_missing + probes.stopped_at_error, 0);
    // Pinned: how the leaves were read (a change in the rules or the reader shows here).
    assert_eq!(
        [
            commands.leaves,
            commands.by_token,
            commands.after_dot,
            commands.by_text,
            commands.verso_bodies,
            commands.verso_leaves,
            commands.zero_width,
            commands.choices,
            commands.stopped_at_error,
            commands.after_missing,
        ],
        [26_186, 23_475, 370, 1_020, 255, 1_280, 408, 28, 3, 0]
    );
    assert_eq!(
        [
            probes.leaves,
            probes.by_token,
            probes.after_dot,
            probes.by_text,
            probes.zero_width,
            probes.choices,
        ],
        [1_321, 1_306, 8, 7, 8, 15]
    );
}

fn byte_of(text: &str, line: usize, column: usize) -> usize {
    FileMap::of_string(text)
        .of_position(Position { line, column })
        .byte_idx()
}

#[test]
fn every_probe_prints_back_to_its_message_on_its_command() {
    let mut checked = 0;
    for f in study::load_all() {
        for p in &f.probes {
            let Some(k) = p.msg else { continue };
            let m = &f.messages[k];
            if let Some(text) = study::probe_message(p) {
                // `#w7parse` writes a newline inside an atom as `\n` (W7Help's `q`); the stored tree
                // follows gold's convention.
                let text = if p.harness.as_deref() == Some("w7parse") {
                    text.replace('\n', "\\n")
                } else {
                    text
                };
                assert_eq!(text, m.data, "{} message {k}", f.row.id);
                checked += 1;
            } else {
                assert!(
                    p.class != "parse" && p.class != "token",
                    "{} message {k}: incomplete probe",
                    f.row.id
                );
            }
            if let Some(fail) = &p.fail {
                let input = p.input.as_deref().expect("a failed probe has an input");
                assert_eq!(
                    byte_of(input, fail.line, fail.col),
                    fail.byte,
                    "{} message {k}: position",
                    f.row.id
                );
            }
            if p.class == "diagnostic" {
                assert_eq!(p.severity.as_deref(), Some(m.severity.as_str()));
            }
            // The message lies on its command: after its start, and (for probes) not after its end.
            let off = byte_of(&f.input, m.pos.line, m.pos.column);
            match p.cmd {
                Some(i) => {
                    let c = &f.commands[i];
                    assert!(
                        c.range[0] <= off,
                        "{} message {k} before its command",
                        f.row.id
                    );
                    if matches!(p.class.as_str(), "parse" | "token") {
                        assert!(
                            off <= c.range[1],
                            "{} message {k} after its command",
                            f.row.id
                        );
                        assert!(c.kind != "Lean.Parser.Command.in");
                    }
                    if let Some(next) = f.commands.get(i + 1) {
                        assert!(
                            off < next.range[0],
                            "{} message {k} on a later command",
                            f.row.id
                        );
                    }
                }
                None => assert!(f.commands.first().is_none_or(|c| off < c.range[0])),
            }
        }
    }
    assert_eq!(checked, PARSE_OK + PARSE_FAIL + TOKEN_PROBES);
}

#[test]
fn token_probes_agree_with_the_state() {
    let mut checked = 0;
    for f in study::load_all() {
        if f.header.is_none() {
            continue;
        }
        let states = f.states();
        for p in f.probes.iter().filter(|p| p.class == "token") {
            let state = &states[p.cmd.expect("a token probe has a command")];
            let token = p.token.as_deref().expect("a token");
            assert_eq!(
                Some(state.tokens.contains(token)),
                p.present,
                "{}: TOKEN {token:?}",
                f.row.id
            );
            checked += 1;
        }
    }
    assert_eq!(checked, TOKEN_PROBES);
}

fn doc_nodes(stx: &Syntax, out: &mut Vec<(String, bool)>) {
    if let Syntax::Node(n) = stx {
        let kind = n.kind.to_string();
        if kind == "Lean.Parser.Command.docComment" || kind == "Lean.Parser.Command.moduleDoc" {
            let verso = n
                .args
                .iter()
                .any(|a| a.get_kind() == Name::dotted("Lean.Parser.Command.versoCommentBody"));
            out.push((kind, verso));
        }
        for a in &n.args {
            doc_nodes(a, out);
        }
    }
}

#[test]
fn doc_probes_agree_with_the_trees() {
    let mut checked = 0;
    for f in study::load_all() {
        let mut by_cmd: BTreeMap<usize, Vec<(String, bool)>> = BTreeMap::new();
        for p in f.probes.iter().filter(|p| p.class == "doc") {
            by_cmd
                .entry(p.cmd.expect("a doc probe has a command"))
                .or_default()
                .push((
                    p.doc_kind.clone().expect("a kind"),
                    p.verso.expect("verso or plain"),
                ));
        }
        for (i, want) in by_cmd {
            let mut got = Vec::new();
            doc_nodes(&readback::tree(&f.commands[i].tree), &mut got);
            assert_eq!(got, want, "{} command {i}", f.row.id);
            checked += want.len();
        }
    }
    assert_eq!(checked, DOC_PROBES);
}

/// The directory for regenerated outputs: `OXILEAN_SYNTAX_OUT/study`, or below the system's
/// temporary directory.
fn work_dir() -> PathBuf {
    std::env::var_os("OXILEAN_SYNTAX_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("oxilean-syntax-out"))
        .join("study")
}

fn run(
    lean: &std::ffi::OsStr,
    dir: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> String {
    let mut cmd = Command::new(lean);
    cmd.args(args).current_dir(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    // Files with errors exit with 1; what is compared is the output. A killed or refused run
    // (watchdog 137, no room 75) has no output and fails the comparison.
    assert!(
        matches!(out.status.code(), Some(0 | 1)),
        "Lean {args:?} in {}: {:?}\n{}",
        dir.display(),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("Lean prints UTF-8")
}

#[test]
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) once per input with messages, about a minute"]
fn messages_are_what_real_lean_prints() {
    let lean = common::required_var(common::ENV_LEAN_BIN);
    let mut differ = Vec::new();
    for f in study::load_all() {
        if f.messages.is_empty() && !f.dir.join("frontdump.out").exists() {
            continue;
        }
        let dir = work_dir().join(&f.row.id);
        std::fs::create_dir_all(&dir).expect("the work directory can be created");
        let file = format!("{}.lean", f.row.id);
        std::fs::write(dir.join(&file), &f.input).expect("the input can be written");
        if !f.messages.is_empty() {
            let got = run(&lean, &dir, &["--json", &file], &[]);
            let want = study::read(&f.dir.join("messages.jsonl"));
            if got != want {
                std::fs::write(dir.join("messages.jsonl"), &got).expect("the output can be saved");
                differ.push(format!(
                    "{}: messages.jsonl differs (fresh in {})",
                    f.row.id,
                    dir.display()
                ));
            }
        }
        if f.dir.join("frontdump.out").exists() {
            std::fs::copy(f.dir.join("frontdump.lean"), dir.join("frontdump.lean"))
                .expect("the driver can be copied");
            let prefix = run(&lean, &dir, &["--print-prefix"], &[]);
            let got = run(
                &lean,
                &dir,
                &["--run", "frontdump.lean", &file],
                &[("LEAN_SYSROOT", prefix.trim())],
            );
            if got != study::read(&f.dir.join("frontdump.out")) {
                differ.push(format!("{}: frontdump.out differs", f.row.id));
            }
        }
        eprintln!("ran {}", f.row.id);
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn message_positions_are_byte_offsets_of_lean_positions() {
    // Lean counts columns in code points: `1 ≈≈ 2 ≈≈ 3` fails at column 7, byte 11.
    assert_eq!(byte_of("1 ≈≈ 2 ≈≈ 3", 1, 7), 11);
    assert_eq!(
        FileMap::of_string("x ⁂ ⁂").to_position(BytePos::new(6)),
        Position { line: 1, column: 4 }
    );
}

#[test]
fn state_resolution_fails_on_a_planted_token_or_entry() {
    let mut cache = TokenCache {
        tokens: HashMap::new(),
    };
    let mut f = study::load_all()
        .into_iter()
        .find(|f| f.row.id == "s01_selection")
        .expect("s01_selection is a fixture");
    let (_, unresolved, diffs) = resolve(&f, true, &mut cache);
    assert!(unresolved.is_empty() && diffs.is_empty());
    // A token no record has.
    f.commands[0].tok_add.push("⟪planted⟫".to_owned());
    let (_, _, diffs) = resolve(&f, true, &mut cache);
    assert_eq!(diffs.len(), f.commands.len());
    // An entry no record has.
    f.commands[0].tok_add.clear();
    f.commands[0].akind_add.push("term:Planted.kind".to_owned());
    let (_, unresolved, _) = resolve(&f, true, &mut cache);
    assert_eq!(unresolved, ["term:Planted.kind"]);
}

/// The open declarations of the inner `open … in` forms of `tests/fixtures/open_in_parse_time.lean`
/// (lines 7 to 13), as canonical trees, in order.
const OPEN_IN_DECLS: [(usize, &str); 7] = [
    (7, "(Lean.Parser.Command.openSimple [Foo])"),
    (8, "(Lean.Parser.Command.openScoped \"scoped\" [Foo])"),
    (9, "(Lean.Parser.Command.openHiding Foo \"hiding\" [x])"),
    (10, "(Lean.Parser.Command.openOnly Foo \"(\" [y] \")\")"),
    (11, "(Lean.Parser.Command.openRenaming Foo \"renaming\" [(Lean.Parser.Command.openRenamingItem y \"→\" z)])"),
    (12, "(Lean.Parser.Command.openSimple [Foo])"),
    (13, "(Lean.Parser.Command.openHiding Foo \"hiding\" [x])"),
];

/// Which inner open declarations activate scoped syntax at parse time (`withOpenDeclFnCore`),
/// against real Lean: `tests/fixtures/open_in_parse_time.out` holds Lean's output for
/// `open_in_parse_time.lean`, where a line with `expected token` is one whose open declaration
/// did not make the scoped token `⊠` available. `parse_time_open_ids` must activate exactly on
/// the other lines.
#[test]
fn open_in_activation_at_parse_time_is_real_leans() {
    let out = include_str!("fixtures/open_in_parse_time.out");
    let failing: BTreeSet<usize> = out
        .lines()
        .filter(|l| l.contains("error: expected token"))
        .filter_map(|l| l.split(':').nth(1)?.parse().ok())
        .collect();
    assert_eq!(failing, BTreeSet::from([9, 10, 11, 13]));
    for (line, decl) in OPEN_IN_DECLS {
        let ids = oxilean_syntax::parser::parse_time_open_ids(&readback::tree(decl));
        assert_eq!(
            ids.is_empty(),
            failing.contains(&line),
            "line {line}: {decl} activates {ids:?}"
        );
    }
}

/// The leaf failures of the commands of one fixture (its states' token tables, the tokens of
/// inner opens added).
fn command_leaf_failures(f: &study::Fixture) -> Vec<String> {
    let file_name = format!("{}.lean", f.row.id);
    let scoped = scoped_tokens(f.grammar.as_deref());
    let mut failures = Vec::new();
    for (c, state) in f.commands.iter().zip(&f.states()) {
        let tree = readback::tree(&c.tree);
        let table = with_inner_opens(&tree, &state.tokens, &scoped)
            .unwrap_or_else(|| token_table(&state.tokens));
        let mut source = Source::new(&f.input, &file_name, table);
        let parse_error = c
            .errors
            .iter()
            .find(|e| e.phase == "parse")
            .map(|e| e.msg.as_str());
        let ctx = format!("{} command {}", f.row.id, c.i);
        failures.extend(
            source
                .read_command(&tree, c.range, parse_error, &ctx)
                .failures,
        );
    }
    failures
}

/// Verifier 1's edits of a Verso leaf (W8, `w8e-faults` F1v, F4, F4b), each applied to a copy of
/// `s04_inlines` held in memory (the fixture files are not touched): the strict rule R2a must
/// fail on each, for the reason recorded (W8 leftovers, L6: the Verso body of command 1 does not
/// hold the edited leaves, and the reading stops there), and the intact copy must read back.
#[test]
fn verso_leaf_edits_are_caught() {
    let row = study::manifest()
        .into_iter()
        .find(|r| r.id == "s04_inlines")
        .expect("s04_inlines in the manifest");
    let intact = study::Fixture::load(&row);
    assert!(command_leaf_failures(&intact).is_empty());
    let edits: [(&str, &str, &str, &str); 3] = [
        (
            "F1v",
            "(Lean.Doc.Parser.versoText \"emph\")",
            "(Lean.Doc.Parser.versoText \"emh\")",
            "the characters other than whitespace differ",
        ),
        (
            "F4",
            "(Lean.Doc.Parser.versoText \"emph\"))] (Lean.Doc.Parser.emphDelimiter \"_\")",
            "(Lean.Doc.Parser.versoText \"emp\"))] (Lean.Doc.Parser.emphDelimiter \"h_\")",
            "two leaves meet inside a word at 5",
        ),
        (
            "F4b",
            "(Lean.Doc.Parser.versoText \" and \")",
            "(Lean.Doc.Parser.versoText \"and  \")",
            "2 whitespace characters of the leaves against 1 of the region at 12",
        ),
    ];
    for (name, from, to, reason) in edits {
        let mut copy = study::Fixture::load(&row);
        let c = copy
            .commands
            .iter_mut()
            .find(|c| c.tree.contains(from))
            .unwrap_or_else(|| panic!("{name}: no command holds {from}"));
        c.tree = c.tree.replacen(from, to, 1);
        let failures = command_leaf_failures(&copy);
        eprintln!("{name}: {failures:?}");
        assert_eq!(failures.len(), 2, "{name}: {failures:?}");
        assert!(
            failures[0].starts_with("s04_inlines command 1: Verso body at 29 (Some((54, Err(")
                && failures[0].contains(&format!("Err(\"{reason}\")")),
            "{name}: {}",
            failures[0]
        );
        assert_eq!(
            failures[1],
            "s04_inlines command 1: last leaf ends at 29, the command at 67"
        );
    }
}

/// Verifier 1's edit of `ProofWidgets` (`Mathlib/Tactic/ClickSuggestions/Apply.lean`, W8): JSX
/// text read by the opaque function with one more trailing space in the source than in the
/// tree. R2d compares such a leaf byte for byte: the edited source fails, the intact one reads.
#[test]
fn jsx_text_with_one_more_trailing_space_is_caught() {
    use readback::RawKinds;
    let tree = readback::tree(concat!(
        "(ProofWidgets.«jsx%» \"jsx%\" \"{\" (Lean.Html.Syntax.content (Lean.Html.Syntax.element ",
        "\"<\" (Lean.Html.Syntax.tagName \"b\") [] \">\" (Lean.Html.Syntax.content ",
        "(Lean.Html.Syntax.text \"⊢ \")) \"</\" (Lean.Html.Syntax.tagName \"b\") \">\")) \"}\")"
    ));
    let jsx = Name::from_display("ProofWidgets.«jsx%»").expect("a name");
    let kinds = RawKinds {
        raw: BTreeSet::from([jsx.clone()]),
        grammar: BTreeSet::from([jsx]),
    };
    let tokens: BTreeSet<String> = ["jsx%", "{", "}", "<", ">", "</"]
        .iter()
        .map(|t| (*t).to_owned())
        .collect();
    let read = |text: &str| {
        let mut source = Source::new(text, "<input>", token_table(&tokens));
        source.set_raw_kinds(kinds.clone());
        source
            .read_command(&tree, [0, text.len()], None, "jsx")
            .failures
    };
    assert_eq!(read("jsx% {<b>⊢ </b>}"), Vec::<String>::new());
    assert_eq!(
        read("jsx% {<b>⊢  </b>}"),
        ["jsx: leaf 5 \"⊢ \" (RawText) at 9 is followed by more whitespace"]
    );
}
