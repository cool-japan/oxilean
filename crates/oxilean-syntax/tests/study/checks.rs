//! The checks of the study fixtures shared by `tests/study_fixtures.rs` (the repository's
//! fixtures, toolchain grammar) and `tests/study_mathlib.rs` (class C on the corpus side, with
//! Mathlib's layer): canonical trees, state resolution with the token union, leaf read-back.
//! Included by `#[path]` next to `study` and `readback`.

#![allow(dead_code)]

use crate::readback::{self, token_table, Report, Source};
use crate::study::Fixture;
use oxilean_syntax::canon::{print, read_tree};
use oxilean_syntax::grammar::{Compiler, Grammar, InfoAlgebra, LayerKind};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Reads a canonical tree with `canon` and requires it to print back byte for byte; doubtful
/// names are collected.
pub fn round_trip(text: &str, what: &str, doubts: &mut Vec<String>) {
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

/// The tokens the compiler computes for the records of a grammar, by key, computed once.
#[derive(Default)]
pub struct TokenCache {
    pub tokens: HashMap<(Name, Name, bool), Option<Vec<String>>>,
}

pub fn split_kind(entry: &str) -> (Name, Name) {
    let (cat, kind) = entry
        .split_once(':')
        .unwrap_or_else(|| panic!("no ':' in {entry:?}"));
    let name = |t: &str| Name::from_display(t).unwrap_or_else(|e| panic!("{t:?}: {e}"));
    (name(cat), name(kind))
}

/// Resolves every state of a fixture in `grammar`; returns (states, unresolved entries, token
/// differences). With `with_tokens` false, only resolution is checked.
pub fn resolve_in(
    f: &Fixture,
    grammar: Arc<Grammar>,
    with_tokens: bool,
    cache: &mut TokenCache,
) -> (usize, Vec<String>, Vec<String>) {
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

/// The identifiers the inner open declarations of a tree activate at parse time.
pub fn inner_open_ids(stx: &Syntax, out: &mut Vec<Name>) {
    if let Syntax::Node(n) = stx {
        out.extend(oxilean_syntax::parser::parse_time_open_ids(stx));
        n.args.iter().for_each(|a| inner_open_ids(a, out));
    }
}

/// The tokens of the file's scoped syntax per namespace (`grammar.jsonl`, `scope` `scoped`).
pub fn scoped_tokens(grammar: Option<&str>) -> HashMap<Name, BTreeSet<String>> {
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
pub fn with_inner_opens(
    tree: &Syntax,
    tokens: &BTreeSet<String>,
    scoped: &HashMap<Name, BTreeSet<String>>,
) -> Option<oxilean_syntax::token::TokenTable> {
    with_inner_opens_of(&[tree], tokens, scoped)
}

/// [`with_inner_opens`] for the inner open declarations of several trees.
pub fn with_inner_opens_of(
    trees: &[&Syntax],
    tokens: &BTreeSet<String>,
    scoped: &HashMap<Name, BTreeSet<String>>,
) -> Option<oxilean_syntax::token::TokenTable> {
    let mut ids = Vec::new();
    for tree in trees {
        inner_open_ids(tree, &mut ids);
    }
    let mut extended = tokens.clone();
    for id in &ids {
        extended.extend(scoped.get(id).into_iter().flatten().cloned());
    }
    (extended.len() > tokens.len()).then(|| token_table(&extended))
}

/// Reads back the leaves of every command tree of `f` (with its state's token table) and of
/// every successful probe (rules R1-R6 of `tests/study/readback.rs`): (commands, probes). The
/// scoped tokens the inner open declarations activate are those of the file's own records.
pub fn read_back(f: &Fixture) -> (Report, Report) {
    let r = read_back_with(
        f,
        &scoped_tokens(f.grammar.as_deref()),
        &readback::RawKinds::default(),
        &|_| false,
    );
    (r.commands, r.probes)
}

/// The leaves read back by [`read_back_with`]: the gated trees of commands and probes, and the
/// trees the caller listed (read and reported, not gated).
#[derive(Default)]
pub struct ReadBack {
    pub commands: Report,
    pub probes: Report,
    pub listed: Report,
}

/// [`read_back`] with the scoped tokens per namespace given (class C: those of Mathlib's layer
/// too). A probe's table has the scoped tokens of the inner open declarations of its own tree
/// and of its command's tree (`open … in #eval …`: the `#eval` runs with what the `open`
/// activates). `raw_kinds` are the node kinds of rule R2d (`tests/study/readback.rs`; empty for
/// the repository's fixtures). A tree for which `listed` holds goes to [`ReadBack::listed`] (the caller writes
/// its list before the pass, by a rule on the tree).
pub fn read_back_with(
    f: &Fixture,
    scoped: &HashMap<Name, BTreeSet<String>>,
    raw_kinds: &readback::RawKinds,
    listed: &dyn Fn(&Syntax) -> bool,
) -> ReadBack {
    let mut out = ReadBack::default();
    let file_name = format!("{}.lean", f.row.id);
    let states = f.states();
    let mut last: Option<(&BTreeSet<String>, oxilean_syntax::token::TokenTable)> = None;
    for (c, state) in f.commands.iter().zip(&states) {
        let table = match &last {
            Some((tokens, table)) if *tokens == &state.tokens => table.clone(),
            _ => token_table(&state.tokens),
        };
        last = Some((&state.tokens, table.clone()));
        let tree = readback::tree(&c.tree);
        let command_table =
            with_inner_opens(&tree, &state.tokens, scoped).unwrap_or_else(|| table.clone());
        let mut source = Source::new(&f.input, &file_name, command_table);
        source.set_raw_kinds(raw_kinds.clone());
        let ctx = format!("{} command {}", f.row.id, c.i);
        let parse_error = c
            .errors
            .iter()
            .find(|e| e.phase == "parse")
            .map(|e| e.msg.as_str());
        let report = source.read_command(&tree, c.range, parse_error, &ctx);
        if listed(&tree) {
            out.listed.add(report);
        } else {
            out.commands.add(report);
        }
        for p in f.probes.iter().filter(|p| p.cmd == Some(c.i)) {
            if let (Some(probe_tree), Some(input)) = (&p.ok, &p.input) {
                let probe_tree = readback::tree(probe_tree);
                let probe_table = with_inner_opens_of(&[&probe_tree, &tree], &state.tokens, scoped)
                    .unwrap_or_else(|| table.clone());
                let mut source = Source::new(input, "<input>", probe_table);
                source.set_raw_kinds(raw_kinds.clone());
                let ctx = format!("{} message {:?} {input:?}", f.row.id, p.msg);
                let report = source.read_probe(&probe_tree, &ctx);
                if listed(&probe_tree) {
                    out.listed.add(report);
                } else {
                    out.probes.add(report);
                }
            }
        }
    }
    out
}
