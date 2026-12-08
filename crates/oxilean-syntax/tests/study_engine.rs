//! **The engine on the study fixtures** (phase 3b, gate G-f): every header, every command and
//! every category probe of `tests/fixtures/study/` through the engine, against real Lean.
//!
//! Per fixture (the classes with a gold header):
//!
//! * the **environment of each command** is built from the state gold recorded for it (its
//!   `<category>:<kind>` entries and categories, [`study::StateWalk`]), with the parsers the
//!   engine algebra compiles from the embedded toolchain grammar and the fixture's own
//!   `grammar.jsonl` ([`CoreParsers`]); entries enter an [`OrderedState`] at their import time
//!   (toolchain registrations by module position and `reg_index`, the file's and the activated
//!   scoped ones at the command where they first appear); the scoped index holds the scoped
//!   registrations of both layers, so that `open … in` activates at parse time;
//! * the **context** (namespace, open declarations, options) is the context tracker's after
//!   elaborating gold's trees of the commands before ([`ContextTracker`]);
//! * the **header** is `parseHeader` against gold's header tree;
//! * each **command** is `parseCommand` from gold's start position (`recovering` after a command
//!   Lean reported a parse error), compared with gold's tree, gold's parse messages, and gold's
//!   end (`range[1]` and the whitespace after it);
//! * each **category probe** (`runCat`, `#w7parse`: Lean's `runParserCategory` in the
//!   environment of its command, no options, no open declarations) is
//!   [`run_parser_category`] in the same environment, compared with the tree Lean printed or
//!   with the failure (position and message, as printed).
//!
//! The expected not-implemented items were written before the first run ([`EXPECTED_GAPS`]);
//! every other item must be identical. A probe under `open … in` runs in the environment with
//! the namespaces the context tracker predicts the `open … in` activates.
//!
//! `study_class_c_through_the_engine` (`#[ignore]`): the same over the class-C fixtures of
//! `OXILEAN_STUDY_MATHLIB_ROOT` (Mathlib or Qq; corpus side, `tests/study_mathlib.rs`), with
//! Mathlib's layer of `OXILEAN_GRAMMAR_ROOT`, the modules in Lean's order and the context
//! tracker of the corpus driver; its expected gaps are the list in the file
//! `OXILEAN_STUDY_MATHLIB_GAPS` (corpus side, written before its first run); its planted fault
//! (`study_class_c_fault_longest_match_first_on_tie`, feature `instrument-faults`) must change
//! exactly the items of the list in `OXILEAN_STUDY_MATHLIB_FAULT_CHOICE`.
//!
//! The tables go to `OXILEAN_SYNTAX_OUT` (or the temporary directory), `w9-3b-study/`.

mod common;
mod gold;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "study/mod.rs"]
mod study;

use oxilean_syntax::api::{eoi_kind, CommandParser, ModuleParserState};
use oxilean_syntax::canon::{print, read_tree};
use oxilean_syntax::engine::core_env::{core_namespaces, CoreParsers};
use oxilean_syntax::engine::frontend::run_parser_category;
use oxilean_syntax::engine::EngineFrontend;
use oxilean_syntax::env::{
    ActiveParser, CategoryDecl, ConstTable, ContextTracker, EntryScope, EntrySpec, EntryTier,
    FileDecls, LeanRegistration, NamespaceSet, OrderedState, ParserConstInfo, Placed, ScopedIndex,
    ScopedItem, StateEnv,
};
use oxilean_syntax::grammar::{embedded, Grammar, Scope};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, Options, DEFAULT_MAX_DEPTH};
use oxilean_syntax::syntax::{BytePos, Syntax};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use study::{Class, Fixture, StateWalk};

/// The items expected not to be implemented, written before the first run (one line per item:
/// fixture, item, gap, tab-separated). An item is `h` (header), `c<i>` (command `i`) or `p<k>`
/// (the probe of message `k`). The list was derived from gold's trees (a `versoCommentBody` or
/// `interpolatedStrKind` node, a `$` atom) and probe inputs (a `$`) before the engine ran.
const EXPECTED_GAPS: &str = include_str!("fixtures/engine/study_expected_gaps.tsv");

fn out_dir() -> PathBuf {
    let dir = match std::env::var_os("OXILEAN_SYNTAX_OUT") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::temp_dir().join("oxilean-syntax-study-engine"),
    };
    let dir = dir.join("w9-3b-study");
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

/// The engine's view of one fixture: the parsers, the module positions, the scoped index and
/// the constants.
struct FixtureEnv {
    grammar: Arc<Grammar>,
    parsers: Arc<CoreParsers>,
    positions: HashMap<Name, u32>,
    scoped: Arc<ScopedIndex>,
    consts: Arc<ConstTable>,
    categories: HashMap<Name, CategoryDecl>,
}

impl FixtureEnv {
    /// The environment of a fixture of the toolchain only: the embedded grammar and the file's,
    /// modules at their places in the toolchain's module list.
    fn toolchain(f: &Fixture) -> FixtureEnv {
        let positions: HashMap<Name, u32> = embedded::CORE_MODULES
            .lines()
            .filter(|l| !l.is_empty())
            .enumerate()
            .filter_map(|(i, m)| Some((Name::from_display(m).ok()?, u32::try_from(i).ok()?)))
            .collect();
        FixtureEnv::new(f.grammar(), positions)
    }

    /// The environment over `grammar`, with the imported modules at `positions` (the file after
    /// them).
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

    /// The time of an entry that first appears in the state of command `step`.
    ///
    /// `activations`: the namespaces the elaboration of the command before activated, in order
    /// (a scoped entry of the `k`-th one gets activation `k`; Lean inserts them in that order).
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

/// One compared item.
struct Item {
    fixture: String,
    item: String,
    outcome: String,
    detail: String,
}

/// The context tracker of a toolchain-only file: the toolchain's namespaces, no declarations.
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

/// Compares every item of `f` (environment `fe`, context `tracker` at the file's start).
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
    if header.import_failed {
        return;
    }
    let input = InputContext::new(&f.input, &header.file);
    let push = |items: &mut Vec<Item>, item: String, outcome: &str, detail: String| {
        items.push(Item {
            fixture: f.row.id.clone(),
            item,
            outcome: outcome.to_owned(),
            detail,
        });
    };
    // The header.
    let h = frontend.parse_header(&input);
    match &h.gap {
        Some(gap) => push(items, "h".into(), "not implemented", gap.name()),
        None if print(&h.syntax) == header.header_tree => {
            push(items, "h".into(), "identical", String::new())
        }
        None => push(
            items,
            "h".into(),
            "different",
            format!("ours {}\ngold {}", print(&h.syntax), header.header_tree),
        ),
    }
    // The commands.
    let mut state = OrderedState::new();
    let mut walk = StateWalk::new_in(&f.base, header);
    let mut previous_kinds: BTreeSet<String> = BTreeSet::new();
    let mut previous_cats: BTreeSet<String> = BTreeSet::new();
    let mut recovering = false;
    let mut activations: Vec<Name> = Vec::new();
    let mut probes_by_cmd: BTreeMap<usize, Vec<(usize, &study::Probe)>> = BTreeMap::new();
    for (k, p) in f.probes.iter().enumerate() {
        if matches!(p.class.as_str(), "parse" | "token" | "doc") {
            if let Some(cmd) = p.cmd {
                probes_by_cmd
                    .entry(cmd)
                    .or_default()
                    .push((p.msg.unwrap_or(k), p));
            }
        }
    }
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
        let mps = ModuleParserState {
            pos: BytePos::new(c.range[0]),
            recovering,
            leading_start_pos: if i == 0 {
                h.state.leading_start_pos
            } else {
                None
            },
        };
        let out = frontend.parse_command(&input, &context, &mps);
        let item = format!("c{i}");
        if let Some(gap) = &out.gap {
            push(items, item, "not implemented", gap.name());
        } else {
            let ours = print(&out.syntax);
            let gold_msgs: Vec<&str> = c
                .errors
                .iter()
                .filter(|e| e.phase == "parse")
                .map(|e| e.msg.as_str())
                .collect();
            let msgs: Vec<&str> = out.messages.iter().map(|m| m.data.as_str()).collect();
            let end = after_ws(&input, &context, c.range[1]);
            if out.syntax.is_of_kind(eoi_kind()) || ours != c.tree {
                push(
                    items,
                    item,
                    "different",
                    format!("ours {ours}\ngold {}", c.tree),
                );
            } else if msgs != gold_msgs {
                push(
                    items,
                    item,
                    "message mismatch",
                    format!("ours {msgs:?}\ngold {gold_msgs:?}"),
                );
            } else if out.state.pos.byte_idx() != end {
                push(
                    items,
                    item,
                    "end different",
                    format!("ours {} gold {end}", out.state.pos.byte_idx()),
                );
            } else {
                push(items, item, "identical", String::new());
            }
        }
        // The probes of this command: a category probe is `runParserCategory` in its
        // environment (no options, no open declarations), a token probe asks its token table, a
        // documentation probe looks at our tree of the command.
        let mut doc_index = 0;
        for (k, p) in probes_by_cmd.get(&i).into_iter().flatten() {
            if p.class == "doc" {
                let item = format!("d{i}.{doc_index}");
                doc_index += 1;
                let (outcome, detail) = match &out.gap {
                    Some(gap) => ("not implemented", gap.name()),
                    None => doc_probe(&out.syntax, &f.input, doc_index - 1, p),
                };
                push(items, item, outcome, detail);
                continue;
            }
            let item = format!("p{k}");
            // A probe under `open … in`: Lean runs it in the environment the elaboration of the
            // `open … in` made, with the namespaces it activates (the tracker's prediction).
            let mut probe_env = env_ref.clone();
            if p.under_in == Some(true) {
                if let Ok(read) = read_tree(&c.tree) {
                    let fx = tracker.clone().elaborate(harness_elaborated(&read.syntax));
                    for a in fx.transient_activations.iter().chain(&fx.activations) {
                        if let Some(next) = probe_env.activate_scoped(&a.ns) {
                            probe_env = next;
                        }
                    }
                }
            }
            if p.class == "token" {
                let token = p.token.as_deref().unwrap_or_default();
                let ours = probe_env.token_table().contains(token);
                if Some(ours) == p.present {
                    push(items, item, "identical", String::new());
                } else {
                    push(
                        items,
                        item,
                        "different",
                        format!("{token:?}: ours {ours}, Lean {:?}", p.present),
                    );
                }
                continue;
            }
            let probe_ctx = oxilean_syntax::parser::ParserModuleContext::new(probe_env);
            let cat = p.cat.as_deref().unwrap_or("term");
            let cat = Name::from_display(cat).unwrap_or_else(|_| Name::mk_simple(cat));
            let text = p.input.as_deref().unwrap_or("");
            let pinput = InputContext::new(text, "<input>");
            let result = run_parser_category(&probe_ctx, &cat, &pinput, DEFAULT_MAX_DEPTH);
            let outcome = match (&result, &p.ok, &p.fail) {
                (Err(e), _, _) if e.starts_with("not implemented: ") => {
                    ("not implemented", e["not implemented: ".len()..].to_owned())
                }
                (Ok(stx), Some(tree), _) => {
                    let ours = print(stx);
                    if &ours == tree {
                        ("identical", String::new())
                    } else {
                        ("different", format!("ours {ours}\ngold {tree}"))
                    }
                }
                (Err(e), None, Some(fail)) => {
                    let expected = format!("<input>:{}:{}: {}", fail.line, fail.col, fail.msg);
                    if e == &expected {
                        ("identical", String::new())
                    } else if e.starts_with(&format!("<input>:{}:{}: ", fail.line, fail.col)) {
                        ("message mismatch", format!("ours {e}\ngold {expected}"))
                    } else {
                        ("different", format!("ours {e}\ngold {expected}"))
                    }
                }
                (Ok(stx), None, _) => ("different", format!("ours ok {}", print(stx))),
                (Err(e), Some(tree), _) => ("different", format!("ours error {e}\ngold {tree}")),
                (Err(e), None, None) => ("different", format!("no Lean answer; ours {e}")),
            };
            push(items, item, outcome.0, outcome.1);
        }
        // Elaborate gold's tree, as the driver does.
        activations.clear();
        if let Ok(read) = read_tree(&c.tree) {
            let effects = tracker.elaborate(harness_elaborated(&read.syntax));
            activations.extend(effects.activations.iter().map(|a| a.ns.clone()));
        }
        recovering = c.has_parse_error();
    }
}

/// The documentation comments of a tree in tree order (`docComment` and `moduleDoc` nodes), as
/// frontdump lists them.
fn doc_nodes<'a>(stx: &'a Syntax, out: &mut Vec<&'a Syntax>) {
    if let Syntax::Node(n) = stx {
        let kind = n.kind.to_string();
        if kind == "Lean.Parser.Command.docComment" || kind == "Lean.Parser.Command.moduleDoc" {
            out.push(stx);
        }
        for a in n.args.iter() {
            doc_nodes(a, out);
        }
    }
}

/// A documentation probe (frontdump's `DOC <kind> VERSO|PLAIN <text>`) against the `j`-th
/// documentation comment of our tree: the kind, whether the body is Verso
/// (`versoCommentBody` among its children), and the first 60 characters of its source text
/// with its trailing whitespace (`Syntax.reprint`), a newline written `⏎`.
fn doc_probe(tree: &Syntax, input: &str, j: usize, p: &study::Probe) -> (&'static str, String) {
    let mut nodes = Vec::new();
    doc_nodes(tree, &mut nodes);
    let Some(node) = nodes.get(j) else {
        return ("different", format!("no documentation comment {j}"));
    };
    let kind = node.get_kind().to_string();
    let verso = node
        .get_args()
        .iter()
        .any(|a| a.get_kind().to_string() == "Lean.Parser.Command.versoCommentBody");
    let text = match (node.get_pos(true), node.get_trailing_tail_pos(true)) {
        (Some(a), Some(b)) => input
            .get(a.byte_idx()..b.byte_idx())
            .unwrap_or_default()
            .chars()
            .take(60)
            .collect::<String>()
            .replace('\n', "⏎"),
        _ => String::new(),
    };
    let want_kind = p.doc_kind.as_deref().unwrap_or_default();
    let want_text = p.text.as_deref().unwrap_or_default();
    if kind == want_kind && Some(verso) == p.verso && text == want_text {
        ("identical", String::new())
    } else {
        (
            "different",
            format!(
                "ours {kind} verso={verso} {text:?}; Lean {want_kind} verso={:?} {want_text:?}",
                p.verso
            ),
        )
    }
}

/// The command whose elaboration has the effects of `stx`: for the fixtures' harness command
/// `#syn c` (`elab "#syn " c:command : command`, defined in the fixtures themselves; it
/// elaborates `c` and reports what `c` added), the inner command `c`; otherwise `stx`.
fn harness_elaborated(stx: &oxilean_syntax::syntax::Syntax) -> &oxilean_syntax::syntax::Syntax {
    if stx.get_kind() == Name::mk_simple("command#syn_") && stx.get_args().len() == 2 {
        stx.get_arg(1)
    } else {
        stx
    }
}

/// The position after the whitespace at `pos`.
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

/// Every item of the fixtures (classes A, A', B) through the engine; the table goes to
/// `items-<name>.tsv` of [`out_dir`], the counts to the test's output.
fn run_items(name: &str) -> Vec<Item> {
    let engine = oxilean_syntax::engine::core_env::core_engine().expect("the shipped grammar");
    let frontend = engine.frontend.clone();
    let mut items = Vec::new();
    for f in study::load_all() {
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

/// The items by kind (`header`, `command`, `probe`) and outcome.
fn counts(items: &[Item]) -> BTreeMap<(String, String), usize> {
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for it in items {
        let kind = it.item.chars().next().map_or("?", |c| match c {
            'h' => "header",
            'c' => "command",
            _ => "probe",
        });
        *counts
            .entry((kind.to_owned(), it.outcome.clone()))
            .or_default() += 1;
    }
    counts
}

/// The pinned item counts of a gate (W9 instrument 2, K1): every kind and outcome the run
/// meets is listed with its count, so a dropped or added item moves a pin even when its
/// outcome is `identical` (the gaps are also asserted item by item).
fn assert_counts(items: &[Item], pinned: &[(&str, &str, usize)]) {
    let want: BTreeMap<(String, String), usize> = pinned
        .iter()
        .map(|(k, o, n)| (((*k).to_owned(), (*o).to_owned()), *n))
        .collect();
    assert_eq!(counts(items), want, "items by kind and outcome");
}

/// The items of the fixtures of classes A, A', B by kind and outcome (measured 2026-12-02,
/// before they were pinned; moved by phase 3c, the category antiquotation: 6 commands and 20
/// probes from "not implemented" to "identical", exactly the 26 items of
/// `Lean.Parser.mkCategoryAntiquotParser` removed from `study_expected_gaps.tsv`; before:
/// commands 1,116 identical / 320 not implemented, probes 540 / 40). Moved by the merge of the
/// native family `interp` (W10, 2026-12-08; written before the run from the list): the 68
/// items of `Lean.Parser.interpolatedStrNoAntiquot` removed from `study_expected_gaps.tsv`, 62
/// commands and 6 probes from "not implemented" to "identical" (before: commands 1,122 / 314,
/// probes 560 / 20). Moved by the merge of the native family `verso` (W10, 2026-12-08): the
/// 266 remaining items of `study_expected_gaps.tsv`, every one at
/// `Lean.Parser.Command.versoCommentBody`, removed (the file is empty now); 252 commands and 14
/// probes from "not implemented" to "identical" (measured at that merge: commands 1,436,
/// headers 47, probes 580 identical; before: commands 1,184 / 252, probes 566 / 14), so the rows
/// "not implemented" are gone.
const PINNED_ITEMS: [(&str, &str, usize); 3] = [
    ("command", "identical", 1_436),
    ("header", "identical", 47),
    ("probe", "identical", 580),
];

/// The items of the class-C fixtures by kind and outcome (measured 2026-12-02, before they
/// were pinned; moved by phase 3c: the six items at the category antiquotation, `t04_scoping`
/// c28 and `t09_qq` p4-p8, identical since; commands 410/54 -> 411/53, probes 179/57 -> 184/52).
/// Moved by the merge of the native family `interp` (W10, 2026-12-08; written before the run
/// from the corpus-side list `OXILEAN_STUDY_MATHLIB_GAPS`, whose 53 command lines all name
/// `Lean.Parser.interpolatedStrNoAntiquot` and leave it with this merge): commands 411/53 ->
/// 464/0, so the row "not implemented" of the commands is gone; the probes kept their 52 gaps
/// of `crossref` and `script`. End of W10 (2026-12-08; written before the run from the same
/// corpus-side list, whose last 52 lines were the 43 probes at `scriptParser` and the 9 at the
/// CrossRef natives, all ported since): probes 184/52 -> 236/0; the list is empty and no item
/// of the class-C fixtures is left at a gap.
const PINNED_CLASS_C_ITEMS: [(&str, &str, usize); 3] = [
    ("command", "identical", 464),
    ("header", "identical", 14),
    ("probe", "identical", 236),
];

/// Writes `items-<name>.tsv` and prints the counts.
fn summarize(name: &str, items: &[Item]) {
    let counts = counts(items);
    let mut lines = Vec::new();
    for it in items {
        lines.push(format!(
            "{}\t{}\t{}\t{}",
            it.fixture,
            it.item,
            it.outcome,
            it.detail.replace('\n', " | ")
        ));
    }
    let path = out_dir().join(format!("items-{name}.tsv"));
    std::fs::write(&path, lines.join("\n") + "\n")
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for ((kind, outcome), n) in &counts {
        eprintln!("study engine ({name}): {kind}\t{outcome}\t{n}");
    }
}

/// The lines of a tab-separated list, each as its first `n` columns.
fn listed(text: &str, n: usize) -> BTreeSet<Vec<String>> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.split('\t').take(n).map(str::to_owned).collect())
        .collect()
}

/// G-f: every item identical, except the listed gaps (the list written before the first run).
#[test]
fn study_fixtures_through_the_engine() {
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
    assert_counts(&items, &PINNED_ITEMS);
}

/// The planted fault of G-f: with `LongestMatchFirstOnTie` (the longest match keeps the first
/// of equally long candidates instead of a choice node) exactly the listed items change: the
/// non-gap items whose Lean tree holds a choice node (the list was written before the run). The
/// merge of the native family `interp` (W10, 2026-12-08) added the 17 commands among the 68
/// former gap items of `interpolatedStrNoAntiquot` whose gold tree holds a `choice` node (the
/// doc comment's `elab` of `c6` in 16 fixtures and `t07_aliases_core` c1; the same rule over
/// gold's trees, applied by that merge to all 68; none of the 6 former gap probes has one).
#[cfg(feature = "instrument-faults")]
#[test]
fn study_fault_longest_match_first_on_tie() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let items = with_fault(EngineFault::LongestMatchFirstOnTie, || {
        run_items("fault-longest-match-first-on-tie")
    });
    let changed: BTreeSet<Vec<String>> = items
        .iter()
        .filter(|it| it.outcome != "identical" && it.outcome != "not implemented")
        .map(|it| vec![it.fixture.clone(), it.item.clone()])
        .collect();
    let want = listed(include_str!("fixtures/engine/study_fault_choice.tsv"), 2);
    assert_eq!(changed, want);
}

/// Every item of the class-C fixtures (`OXILEAN_STUDY_MATHLIB_ROOT`) through the engine, with
/// Mathlib's grammar layer, Lean's module order and the corpus driver's context tracker.
fn run_class_c(name: &str) -> Vec<Item> {
    use oxilean_syntax::grammar::{GrammarLayer, LayerKind};
    let base = PathBuf::from(common::required_var("OXILEAN_STUDY_MATHLIB_ROOT"));
    let dump = grammar::mathlib_root();
    let mathlib: Arc<GrammarLayer> = grammar::env_layer(&dump, "mathlib", LayerKind::Mathlib);
    let data = gold::context::ContextData::load(&gold::dump::DumpRoot::load(&dump));
    let engine = oxilean_syntax::engine::core_env::core_engine().expect("the shipped grammar");
    let mut items = Vec::new();
    for row in study::manifest_in(&base) {
        let f = Fixture::load_in(&base, &row);
        let path = f.dir.join("gold.jsonl");
        let text = grammar::read(&path);
        let first = text.lines().next().unwrap_or_default();
        let header: gold::reader::GoldHeader = serde_json::from_str(first)
            .unwrap_or_else(|e| panic!("{}: header: {e}", path.display()));
        let order = data.order(&header);
        let positions: HashMap<Name, u32> = order
            .modules()
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((m.module.clone(), u32::try_from(i).ok()?)))
            .collect();
        let fe = FixtureEnv::new(
            f.grammar_over(&[study::core_layer(), mathlib.clone()]),
            positions,
        );
        let tracker = data.tracker(&header.file, &header, &order);
        compare_fixture(&f, &engine.frontend, &fe, tracker, &mut items);
    }
    summarize(name, &items);
    items
}

/// G-f, class C: the fixtures that need Mathlib or Qq; every item identical except the gaps
/// listed in the file `OXILEAN_STUDY_MATHLIB_GAPS`.
#[test]
#[ignore = "reads OXILEAN_STUDY_MATHLIB_ROOT, OXILEAN_STUDY_MATHLIB_GAPS, the grammar dump and the context data"]
fn study_class_c_through_the_engine() {
    let items = run_class_c("class-c");
    let want_text = grammar::read(&PathBuf::from(common::required_var(
        "OXILEAN_STUDY_MATHLIB_GAPS",
    )));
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
    let want = listed(&want_text, 3);
    let unexpected: Vec<_> = got.difference(&want).collect();
    let missing: Vec<_> = want.difference(&got).collect();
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
    assert_counts(&items, &PINNED_CLASS_C_ITEMS);
}

/// The planted fault of the class-C gate: with `LongestMatchFirstOnTie` exactly the items of
/// the list in the file `OXILEAN_STUDY_MATHLIB_FAULT_CHOICE` change (the non-gap class-C items
/// whose Lean tree holds a choice node; written before the run).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "as study_class_c_through_the_engine, with a planted engine fault"]
fn study_class_c_fault_longest_match_first_on_tie() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let items = with_fault(EngineFault::LongestMatchFirstOnTie, || {
        run_class_c("class-c-fault-longest-match-first-on-tie")
    });
    let changed: BTreeSet<Vec<String>> = items
        .iter()
        .filter(|it| it.outcome != "identical" && it.outcome != "not implemented")
        .map(|it| vec![it.fixture.clone(), it.item.clone()])
        .collect();
    let want = listed(
        &grammar::read(&PathBuf::from(common::required_var(
            "OXILEAN_STUDY_MATHLIB_FAULT_CHOICE",
        ))),
        2,
    );
    assert_eq!(changed, want);
}
