//! **W9 verification (w9c-real, verifier 1 of 3): the engine on inputs nobody fitted anything
//! to.**
//!
//! `tests/fixtures/w9c/study/` holds the verifier's own toolchain-only Lean files in the layout
//! of the study fixtures (`tests/study/mod.rs`): per file the input, goldparse's records
//! (`gold.jsonl`, the gold dump's producer, `stats.seconds` removed), the per-file grammar dump
//! (`grammar.jsonl`) and the header sets (`sets/`). The commands that made them are in the
//! corpus-side script `handover/w9c-real-work/bin/gen.sh`.
//!
//! The comparison is the one of `tests/study_engine.rs` (gate G-f), copied here because its
//! functions are private to that test: the environment of each command from the state gold
//! recorded for it, the context tracker over gold's earlier trees, `parseHeader` against gold's
//! header tree, `parseCommand` from gold's start position (recovering after a command Lean
//! reported a parse error), compared with gold's tree, gold's parse messages and gold's end.
//! Probes are not used (the files have none).
//!
//! The expected not-implemented items were written before the first run
//! (`tests/fixtures/w9c/engine_expected_gaps.tsv`). A difference is printed with the first node
//! that differs ([`first_difference`]).
//!
//! With `--features instrument-faults` the same run is repeated under the cache switches
//! (`NoParserCache`, `NoTokenCache`, `NoCaches`) and the three cache-key faults of gate G-n; every
//! row is compared with the run with both caches on.

#[path = "study/mod.rs"]
mod study;

use oxilean_syntax::api::{eoi_kind, CommandParser, ModuleParserState};
use oxilean_syntax::canon::{print, read_tree};
use oxilean_syntax::engine::core_env::{core_namespaces, CoreParsers};
use oxilean_syntax::engine::EngineFrontend;
use oxilean_syntax::env::{
    ActiveParser, CategoryDecl, ConstTable, ContextTracker, EntryScope, EntrySpec, EntryTier,
    FileDecls, LeanRegistration, NamespaceSet, OrderedState, ParserConstInfo, Placed, ScopedIndex,
    ScopedItem, StateEnv,
};
use oxilean_syntax::grammar::{embedded, Grammar, Scope};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, Options};
use oxilean_syntax::syntax::{BytePos, Syntax};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use study::{Class, Fixture, StateWalk};

const EXPECTED_GAPS: &str = include_str!("fixtures/w9c/engine_expected_gaps.tsv");

fn base() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/w9c/study")
}

fn out_dir() -> PathBuf {
    let dir = match std::env::var_os("OXILEAN_SYNTAX_OUT") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::temp_dir().join("oxilean-syntax-w9c"),
    };
    let dir = dir.join("w9c-engine");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

fn split_kind(entry: &str) -> (Name, Name) {
    let (cat, decl) = entry.split_once(':').unwrap_or(("", entry));
    (
        Name::from_display(cat).unwrap_or_else(|_| Name::mk_simple(cat)),
        Name::from_display(decl).unwrap_or_else(|_| Name::mk_simple(decl)),
    )
}

/// The engine's view of one fixture (copied from `tests/study_engine.rs`).
struct FixtureEnv {
    grammar: Arc<Grammar>,
    parsers: Arc<CoreParsers>,
    positions: HashMap<Name, u32>,
    scoped: Arc<ScopedIndex>,
    consts: Arc<ConstTable>,
    categories: HashMap<Name, CategoryDecl>,
}

impl FixtureEnv {
    fn toolchain(f: &Fixture) -> FixtureEnv {
        let positions: HashMap<Name, u32> = embedded::CORE_MODULES
            .lines()
            .filter(|l| !l.is_empty())
            .enumerate()
            .filter_map(|(i, m)| Some((Name::from_display(m).ok()?, u32::try_from(i).ok()?)))
            .collect();
        FixtureEnv::new(f.grammar(), positions)
    }

    fn new(grammar: Arc<Grammar>, positions: HashMap<Name, u32>) -> FixtureEnv {
        let parsers = Arc::new(CoreParsers::new(grammar.clone()));
        let mut scoped = ScopedIndex::new();
        let mut consts = ConstTable::new();
        let mut categories = HashMap::new();
        let file_pos = u32::try_from(positions.len()).unwrap_or(u32::MAX);
        for layer in grammar.layers() {
            for cat in layer.categories() {
                categories.insert(
                    cat.name.clone(),
                    CategoryDecl {
                        decl_name: cat.decl.clone(),
                        behavior: cat.behavior,
                    },
                );
            }
            for c in layer.consts() {
                consts.insert(
                    c.name.clone(),
                    ParserConstInfo {
                        module: Some(c.module.clone()),
                        is_descr: c.is_descr(),
                        leading: c.is_leading(),
                    },
                );
            }
            for entry in layer.parsers() {
                if entry.scope != Scope::Scoped {
                    continue;
                }
                let spec = EntrySpec::from_record(entry);
                let EntryScope::Scoped(ns) = spec.scope.clone() else {
                    continue;
                };
                let module = positions.get(&spec.reg_module).copied().unwrap_or(file_pos);
                scoped.add_imported(
                    ns,
                    Placed {
                        item: ScopedItem::Parser(Arc::new(spec.clone())),
                        module,
                        index: spec.reg_index.unwrap_or(0),
                    },
                );
            }
        }
        FixtureEnv {
            grammar,
            parsers,
            positions,
            scoped: Arc::new(scoped),
            consts: Arc::new(consts),
            categories,
        }
    }

    fn tier(&self, spec: &EntrySpec, step: usize, activations: &[Name]) -> EntryTier {
        let position = |m: &Name| self.positions.get(m).copied();
        let file_pos = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        match (&spec.scope, step) {
            (EntryScope::Global, 0) => {
                if let Some(t) = spec.import_tier(&position, &position) {
                    return t;
                }
                EntryTier::InFile {
                    step: 0,
                    activation: 0,
                    module: file_pos,
                    index: spec.reg_index.unwrap_or(0),
                }
            }
            (EntryScope::Global, _) if spec.import_tier(&position, &position).is_some() => spec
                .import_tier(&position, &position)
                .unwrap_or(EntryTier::InFile {
                    step: 0,
                    activation: 0,
                    module: 0,
                    index: 0,
                }),
            (scope, _) => EntryTier::InFile {
                step: u32::try_from(step).unwrap_or(u32::MAX),
                activation: match scope {
                    EntryScope::Scoped(ns) => activations
                        .iter()
                        .position(|a| a == ns)
                        .and_then(|k| u32::try_from(k).ok())
                        .unwrap_or(0),
                    _ => 0,
                },
                module: position(&spec.reg_module).unwrap_or(file_pos),
                index: spec.reg_index.unwrap_or(0),
            },
        }
    }
}

/// One compared item, with what the engine produced (for the cache comparisons).
#[derive(Clone, Debug)]
pub struct Item {
    pub fixture: String,
    pub item: String,
    pub outcome: String,
    pub detail: String,
    /// Our tree, messages and end position (empty for a gap).
    pub ours: String,
    pub micros: u128,
}

fn toolchain_tracker() -> ContextTracker {
    let namespaces = core_namespaces().expect("the shipped namespaces read");
    let loaded: Arc<[bool]> = Arc::from(vec![true; namespaces.modules().len()]);
    ContextTracker::new(
        Options::default(),
        NamespaceSet::from_modules(Arc::new(namespaces), loaded),
        Arc::new(LeanRegistration),
        FileDecls::default(),
    )
}

/// The first node at which two trees differ: the path (child indexes) and both subtrees.
pub fn first_difference(ours: &str, gold: &str) -> String {
    let (Ok(a), Ok(b)) = (read_tree(ours), read_tree(gold)) else {
        return "one side does not read back".to_owned();
    };
    let mut path = Vec::new();
    match diff_at(&a.syntax, &b.syntax, &mut path) {
        Some((x, y)) => format!(
            "first difference at path {path:?}: ours {} | gold {}",
            clip(&print(x)),
            clip(&print(y))
        ),
        None => "trees equal".to_owned(),
    }
}

fn clip(s: &str) -> String {
    if s.chars().count() > 400 {
        let t: String = s.chars().take(400).collect();
        format!("{t}…")
    } else {
        s.to_owned()
    }
}

fn diff_at<'a>(
    a: &'a Syntax,
    b: &'a Syntax,
    path: &mut Vec<usize>,
) -> Option<(&'a Syntax, &'a Syntax)> {
    match (a, b) {
        (Syntax::Node(x), Syntax::Node(y)) if x.kind == y.kind && x.args.len() == y.args.len() => {
            for (i, (p, q)) in x.args.iter().zip(y.args.iter()).enumerate() {
                path.push(i);
                if let Some(d) = diff_at(p, q, path) {
                    return Some(d);
                }
                path.pop();
            }
            None
        }
        _ if print(a) == print(b) => None,
        _ => Some((a, b)),
    }
}

/// Compares every item of `f`.
fn compare_fixture(
    f: &Fixture,
    frontend: &EngineFrontend,
    fe: &FixtureEnv,
    mut tracker: ContextTracker,
    items: &mut Vec<Item>,
) {
    let Some(header) = f.header.as_ref() else {
        return;
    };
    let input = InputContext::new(&f.input, &header.file);
    let push = |items: &mut Vec<Item>,
                item: String,
                outcome: &str,
                detail: String,
                ours: String,
                micros: u128| {
        items.push(Item {
            fixture: f.row.id.clone(),
            item,
            outcome: outcome.to_owned(),
            detail,
            ours,
            micros,
        });
    };
    let t0 = Instant::now();
    let h = frontend.parse_header(&input);
    let hmicros = t0.elapsed().as_micros();
    match &h.gap {
        Some(gap) => push(
            items,
            "h".into(),
            "not implemented",
            gap.name(),
            String::new(),
            hmicros,
        ),
        None if print(&h.syntax) == header.header_tree => push(
            items,
            "h".into(),
            "identical",
            String::new(),
            print(&h.syntax),
            hmicros,
        ),
        None => push(
            items,
            "h".into(),
            "different",
            format!(
                "ours {}\ngold {}\n{}",
                print(&h.syntax),
                header.header_tree,
                first_difference(&print(&h.syntax), &header.header_tree)
            ),
            print(&h.syntax),
            hmicros,
        ),
    }
    if header.import_failed {
        return;
    }
    let mut state = OrderedState::new();
    let mut walk = StateWalk::new_in(&f.base, header);
    let mut previous_kinds: BTreeSet<String> = BTreeSet::new();
    let mut previous_cats: BTreeSet<String> = BTreeSet::new();
    let mut recovering = false;
    let mut activations: Vec<Name> = Vec::new();
    let mut chain: Option<ModuleParserState> = None;
    for (i, c) in f.commands.iter().enumerate() {
        let st = walk.step(c);
        for cat in st.categories.difference(&previous_cats) {
            let name = Name::from_display(cat).unwrap_or_else(|_| Name::mk_simple(cat));
            if let Some(decl) = fe.categories.get(&name) {
                state.add_category(name, decl.clone());
            }
        }
        for entry in previous_kinds.difference(&st.kinds) {
            let (cat, decl) = split_kind(entry);
            let _ = state.remove(&cat, &decl);
        }
        for entry in st.kinds.difference(&previous_kinds) {
            let (cat, decl) = split_kind(entry);
            let Some(record) = fe.grammar.parser(&cat, &decl) else {
                continue;
            };
            let spec = EntrySpec::from_record(record);
            let Ok(parser) = fe.parsers.parser(&cat, &decl) else {
                continue;
            };
            let tier = fe.tier(&spec, i, &activations);
            let _ = state.insert(
                tier,
                ActiveParser {
                    cat,
                    decl,
                    leading: spec.leading,
                    prio: spec.prio,
                    parser,
                },
            );
        }
        previous_kinds = st.kinds.clone();
        previous_cats = st.categories.clone();
        let env = StateEnv::new(
            state.clone(),
            fe.scoped.clone(),
            tracker.namespaces().clone(),
            fe.consts.clone(),
            Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous()),
            fe.parsers.clone(),
        );
        let env_ref: oxilean_syntax::parser::EnvRef = Arc::new(env.clone());
        let context = tracker.module_context(env_ref.clone());
        // Lean's frontend loop: the next command starts where the engine's previous run left
        // off (its `ModuleParserState`), so input that Lean skips while recovering is read by
        // the engine too and its message lands on the same record as in gold. After a gap
        // (no state of ours) the harness falls back to gold's start position.
        let mps = match (&chain, i) {
            (_, 0) => ModuleParserState {
                pos: h.state.pos,
                recovering: false,
                leading_start_pos: h.state.leading_start_pos,
            },
            (Some(st), _) => *st,
            (None, _) => ModuleParserState {
                pos: BytePos::new(c.range[0]),
                recovering,
                leading_start_pos: None,
            },
        };
        let t0 = Instant::now();
        let out = frontend.parse_command(&input, &context, &mps);
        let micros = t0.elapsed().as_micros();
        let item = format!("c{i}");
        chain = if out.gap.is_none() {
            Some(out.state)
        } else {
            None
        };
        if let Some(gap) = &out.gap {
            push(
                items,
                item,
                "not implemented",
                gap.name(),
                String::new(),
                micros,
            );
        } else {
            let ours = print(&out.syntax);
            let gold_msgs: Vec<String> = c
                .errors
                .iter()
                .filter(|e| e.phase == "parse")
                // goldparse writes columns from 1 (Lean's `Position.column` + 1).
                .map(|e| format!("{}:{}: {}", e.line, e.col, e.msg))
                .collect();
            let msgs: Vec<String> = out
                .messages
                .iter()
                .map(|m| format!("{}:{}: {}", m.position.line, m.position.column + 1, m.data))
                .collect();
            let end = after_ws(&input, &context, c.range[1]);
            let record = format!("{ours}\n{msgs:?}\n{}", out.state.pos.byte_idx());
            if out.syntax.is_of_kind(eoi_kind()) || ours != c.tree {
                push(
                    items,
                    item,
                    "different",
                    format!(
                        "ours {ours}\ngold {}\n{}",
                        c.tree,
                        first_difference(&ours, &c.tree)
                    ),
                    record,
                    micros,
                );
            } else if msgs != gold_msgs {
                push(
                    items,
                    item,
                    "message mismatch",
                    format!("ours {msgs:?}\ngold {gold_msgs:?}"),
                    record,
                    micros,
                );
            } else if !c.has_parse_error() && out.state.pos.byte_idx() != end {
                // After a parse error gold's range ends at the partial tree, not where Lean's
                // parser stopped; there the next command (which starts at our end) is the check.
                push(
                    items,
                    item,
                    "end different",
                    format!("ours {} gold {end}", out.state.pos.byte_idx()),
                    record,
                    micros,
                );
            } else {
                push(items, item, "identical", String::new(), record, micros);
            }
        }
        activations.clear();
        if let Ok(read) = read_tree(&c.tree) {
            let effects = tracker.elaborate(&read.syntax);
            activations.extend(effects.activations.iter().map(|a| a.ns.clone()));
        }
        recovering = c.has_parse_error();
    }
}

fn after_ws(
    input: &InputContext,
    context: &oxilean_syntax::parser::ParserModuleContext,
    pos: usize,
) -> usize {
    use oxilean_syntax::parser::{run_parser_fn, ParserFn, ParserState};
    let p: ParserFn = Arc::new(oxilean_syntax::token::whitespace);
    let mut s = ParserState::new(input.input_string(), BytePos::new(pos));
    run_parser_fn(
        &p,
        input.clone(),
        context.clone(),
        context.env.token_table(),
        &mut s,
    );
    s.pos.byte_idx()
}

/// Every item of the fixtures under `base` through the engine.
pub fn run_items_in(base: &std::path::Path, name: &str) -> Vec<Item> {
    run_items_with(base, name, None)
}

/// Every item of the fixtures under `base` through the engine, with another depth limit when
/// `max_depth` is given.
pub fn run_items_with(base: &std::path::Path, name: &str, max_depth: Option<usize>) -> Vec<Item> {
    let engine = oxilean_syntax::engine::core_env::core_engine().expect("the shipped grammar");
    let frontend = match max_depth {
        Some(d) => engine.frontend.clone().with_max_depth(d),
        None => engine.frontend.clone(),
    };
    let mut items = Vec::new();
    for row in study::manifest_in(base) {
        let f = Fixture::load_in(base, &row);
        if f.row.class == Class::D {
            continue;
        }
        compare_fixture(
            &f,
            &frontend,
            &FixtureEnv::toolchain(&f),
            toolchain_tracker(),
            &mut items,
        );
    }
    summarize(name, &items);
    items
}

fn run_items(name: &str) -> Vec<Item> {
    run_items_in(&base(), name)
}

fn counts(items: &[Item]) -> BTreeMap<(String, String), usize> {
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for it in items {
        let kind = if it.item == "h" { "header" } else { "command" };
        *counts
            .entry((kind.to_owned(), it.outcome.clone()))
            .or_default() += 1;
    }
    counts
}

fn summarize(name: &str, items: &[Item]) {
    let mut lines = Vec::new();
    for it in items {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            it.fixture,
            it.item,
            it.outcome,
            it.micros,
            it.detail.replace('\n', " | ")
        ));
    }
    let path = out_dir().join(format!("items-{name}.tsv"));
    std::fs::write(&path, lines.join("\n") + "\n")
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for ((kind, outcome), n) in counts(items) {
        eprintln!("w9c engine ({name}): {kind}\t{outcome}\t{n}");
    }
    let total: u128 = items.iter().map(|i| i.micros).sum();
    let max = items.iter().max_by_key(|i| i.micros);
    if let Some(m) = max {
        eprintln!(
            "w9c engine ({name}): {} items, {} us in total, slowest {} {} {} us",
            items.len(),
            total,
            m.fixture,
            m.item,
            m.micros
        );
    }
}

fn listed(text: &str, n: usize) -> BTreeSet<Vec<String>> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.split('\t').take(n).map(str::to_owned).collect())
        .collect()
}

/// Every item identical, except the gaps listed before the first run.
#[test]
fn w9c_fixtures_through_the_engine() {
    let items = run_items("engine");
    let mut got = BTreeSet::new();
    let mut bad = Vec::new();
    for it in &items {
        if it.outcome == "not implemented" {
            got.insert(vec![it.fixture.clone(), it.item.clone(), it.detail.clone()]);
        } else if it.outcome != "identical" {
            bad.push(format!(
                "{} {} {}: {}",
                it.fixture, it.item, it.outcome, it.detail
            ));
        }
    }
    let want = listed(EXPECTED_GAPS, 3);
    let unexpected: Vec<_> = got.difference(&want).collect();
    let missing: Vec<_> = want.difference(&got).collect();
    for b in &bad {
        eprintln!("DIFF {b}");
    }
    eprintln!("gaps not listed: {unexpected:?}\nlisted, not reached: {missing:?}");
    assert!(
        bad.is_empty(),
        "{} items differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
    assert!(
        unexpected.is_empty() && missing.is_empty(),
        "gaps not listed: {unexpected:?}\nlisted, not reached: {missing:?}"
    );
    // The W9 gatekeeper's fix GK-6: the items by kind and outcome are pinned (the numbers of
    // the verifier's run, 1,350 identical commands, 7 commands at a listed gap, 46 identical
    // headers; checked by w9c-fixes after the fixes GK-1/GK-2 and GK-11, logged).
    let measured: Vec<(String, String, usize)> = counts(&items)
        .into_iter()
        .map(|((kind, outcome), n)| (kind, outcome, n))
        .collect();
    let pinned: Vec<(String, String, usize)> = PINNED_COUNTS
        .iter()
        .map(|(k, o, n)| ((*k).to_owned(), (*o).to_owned(), *n))
        .collect();
    assert_eq!(measured, pinned, "the items by kind and outcome (pinned)");
}

/// The items of [`w9c_fixtures_through_the_engine`] by kind and outcome (pinned, GK-6). Moved
/// by the merge of the native family `interp` (W10, 2026-12-08; written before the run): the
/// 7 commands listed at `Lean.Parser.interpolatedStrNoAntiquot` (`w9c_e05_do` c0,
/// `w9c_e07_interp` c0, c1, c2, c5, c6, `w9c_e19_sections` c25) left
/// `engine_expected_gaps.tsv`, which is empty since, and are identical (before: 1,350 identical,
/// 7 not implemented).
const PINNED_COUNTS: [(&str, &str, usize); 2] =
    [("command", "identical", 1_357), ("header", "identical", 46)];

/// Self-check of the copied harness: a fixture whose gold tree was changed by hand must give
/// `different` (the harness does not answer `identical` for everything).
#[test]
fn w9c_harness_sees_a_changed_tree() {
    let dir = std::env::temp_dir().join(format!("w9c-selfcheck-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = base();
    let id = "w9c_e03_control";
    std::fs::create_dir_all(dir.join(id)).expect("temp dir");
    for sub in ["tokens", "kinds"] {
        std::fs::create_dir_all(dir.join("sets").join(sub)).expect("temp dir");
        for e in std::fs::read_dir(src.join("sets").join(sub)).expect("sets") {
            let e = e.expect("entry");
            std::fs::copy(e.path(), dir.join("sets").join(sub).join(e.file_name())).expect("copy");
        }
    }
    let manifest = study::read(&src.join("MANIFEST.tsv"));
    let mut out = String::new();
    for l in manifest.lines() {
        if l.starts_with('#') || l.starts_with("id\t") || l.starts_with(&format!("{id}\t")) {
            out.push_str(l);
            out.push('\n');
        }
    }
    std::fs::write(dir.join("MANIFEST.tsv"), out).expect("manifest");
    for file in [format!("{id}.lean"), "grammar.jsonl".to_owned()] {
        std::fs::copy(src.join(id).join(&file), dir.join(id).join(&file)).expect("copy");
    }
    let gold = study::read(&src.join(id).join("gold.jsonl"));
    // `def c01 (b : Bool) : Nat := if b then 1 else 0`: the numeral 1 written 7 in gold.
    let changed = gold.replacen("(num \\\"1\\\")", "(num \\\"7\\\")", 1);
    assert_ne!(changed, gold, "the edit applies");
    std::fs::write(dir.join(id).join("gold.jsonl"), changed).expect("gold");
    let items = run_items_in(&dir, "selfcheck");
    let different: Vec<&Item> = items.iter().filter(|i| i.outcome == "different").collect();
    assert_eq!(different.len(), 1, "exactly the edited command differs");
    eprintln!("{}", different[0].detail);
    let _ = std::fs::remove_dir_all(&dir);
}

/// G-n on the verifier's inputs: with either cache or both off, and under the three cache-key
/// faults whose effect on gold is 0 commands, every row against the run with both caches on.
#[cfg(feature = "instrument-faults")]
#[test]
fn w9c_cache_switches_and_key_faults() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let reference = run_items("caches-on");
    let key = |it: &Item| (it.fixture.clone(), it.item.clone());
    let refmap: BTreeMap<(String, String), (String, String)> = reference
        .iter()
        .map(|it| (key(it), (it.outcome.clone(), it.ours.clone())))
        .collect();
    let mut report = Vec::new();
    for (name, fault) in [
        ("NoParserCache", EngineFault::NoParserCache),
        ("NoTokenCache", EngineFault::NoTokenCache),
        ("NoCaches", EngineFault::NoCaches),
        (
            "ParserCacheKeyWithoutQuotDepth",
            EngineFault::ParserCacheKeyWithoutQuotDepth,
        ),
        (
            "ParserCacheKeyWithoutForbidden",
            EngineFault::ParserCacheKeyWithoutForbidden,
        ),
        (
            "TokenCacheChecksForbidden",
            EngineFault::TokenCacheChecksForbidden,
        ),
        (
            "ParserCacheKeyWithoutPrec",
            EngineFault::ParserCacheKeyWithoutPrec,
        ),
    ] {
        let items = with_fault(fault, || run_items(name));
        let mut changed = Vec::new();
        for it in &items {
            match refmap.get(&key(it)) {
                Some((o, t)) if *o == it.outcome && *t == it.ours => {}
                _ => changed.push(format!("{} {} {}", it.fixture, it.item, it.outcome)),
            }
        }
        let total: u128 = items.iter().map(|i| i.micros).sum();
        let slowest = items.iter().map(|i| i.micros).max().unwrap_or(0);
        eprintln!(
            "w9c cache run {name}: rows {} changed {} total {total} us slowest {slowest} us: {changed:?}",
            items.len(),
            changed.len()
        );
        report.push((name, changed.len()));
    }
    let path = out_dir().join("cache-report.tsv");
    let text: String = report.iter().map(|(n, c)| format!("{n}\t{c}\n")).collect();
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for (name, n) in &report {
        if ["NoParserCache", "NoTokenCache", "NoCaches"].contains(name) {
            assert_eq!(*n, 0, "{name}: rows different from the run with caches on");
        }
    }
}

/// Depth and size (task 6): the study-layout root of `OXILEAN_W9C_BIG` (generated outside the
/// repository by `handover/w9c-real-work`: nesting 50 to 200 of parentheses, `fun`, `match`,
/// tactic parentheses and list brackets, a command of 100,003 characters, a file of 5,000
/// commands) through the engine twice: on a thread of 2 MiB (a default thread stack) with the
/// default depth limit, and on a thread of 256 MiB with the limit raised to 2,000. Prints the
/// outcome of every item that is not identical; asserts nothing (a measurement).
#[test]
#[ignore = "reads OXILEAN_W9C_BIG"]
fn w9c_depth_and_size() {
    let Some(root) = std::env::var_os("OXILEAN_W9C_BIG") else {
        eprintln!("skipped: OXILEAN_W9C_BIG is not set");
        return;
    };
    let root = PathBuf::from(root);
    for (name, stack, depth) in [
        ("big-default-2MiB", 2usize << 20, None),
        ("big-raised-256MiB", 256usize << 20, Some(2000usize)),
    ] {
        let r = root.clone();
        let items = std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || run_items_with(&r, name, depth))
            .expect("thread")
            .join()
            .expect("the run ends without a panic");
        for it in &items {
            if it.outcome != "identical" {
                eprintln!(
                    "BIG {name} {} {} {} {} us: {}",
                    it.fixture,
                    it.item,
                    it.outcome,
                    it.micros,
                    it.detail.chars().take(300).collect::<String>()
                );
            }
        }
        let mut per_file: BTreeMap<String, u128> = BTreeMap::new();
        for it in &items {
            *per_file.entry(it.fixture.clone()).or_default() += it.micros;
        }
        eprintln!("BIG {name} time per file (us): {per_file:?}");
    }
}

/// The study-layout root of `OXILEAN_W9C_BIG` through the engine on a thread of 256 MiB with
/// the **default** depth limit (the limit is not changed; only the stack is bigger, so that
/// dropping and walking the trees of a long trailing chain does not overflow): every item's
/// outcome against Lean's gold.
#[test]
#[ignore = "reads OXILEAN_W9C_BIG"]
fn w9c_big_large_stack_default_limit() {
    let Some(root) = std::env::var_os("OXILEAN_W9C_BIG") else {
        eprintln!("skipped: OXILEAN_W9C_BIG is not set");
        return;
    };
    let root = PathBuf::from(root);
    let items = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || run_items_with(&root, "big-default-256MiB", None))
        .expect("thread")
        .join()
        .expect("the run ends without a panic");
    for it in &items {
        eprintln!(
            "BIGL {} {} {} {} us: {}",
            it.fixture,
            it.item,
            it.outcome,
            it.micros,
            it.detail.chars().take(300).collect::<String>()
        );
    }
}
