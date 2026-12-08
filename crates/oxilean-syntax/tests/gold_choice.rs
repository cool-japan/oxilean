//! **The choice-order gate of task 2.1**: the order of the children of every `choice` node of
//! the gold dump follows from the order of the entries in the library's [`OrderedState`].
//!
//! When several parsers of a category succeed with the same length, Lean's longest match keeps
//! all of them in a `choice` node, in the order it tried them (rules E25/E25a): first the group
//! (leading: the unindexed parsers, then the indexed ones; trailing: the indexed, then the
//! unindexed), inside a group the newest entry first. "Newest" is the insertion time the state
//! keeps as [`EntryTier`]:
//!
//! * the header's entries: builtin (`core.modules.txt` position, registration index) or imported
//!   (position of the registering module in the file's module order, [`import_modules`] over
//!   Lean's module graph of `OXILEAN_MODORDER_ROOT`, registration index);
//! * the entries gold's state gains at command record `j` (`akind_add`): step `j`, then the
//!   position of their namespace in the activations of command `j − 1` (`open A B`: `A` then
//!   `B`; `namespace A.B`: `A` then `A.B`), then the module (the file's own records last), then
//!   the registration index;
//! * entries an enclosing `open … in` activates for this parse only: after all of those, by the
//!   depth of the `open`.
//!
//! Every gold entry is resolved by (category, declaration) as in gate 2; a child is matched to
//! the active entry of its node kind in the category. Choice nodes whose children are all
//! antiquotations come from `<|>` between antiquotation parsers, not from a category table:
//! counted, not predicted.
//!
//! * `choice_order` (`#[ignore]`, dump v2, gold, module graph): 9,785 of 9,785 predicted.
//! * `fault_choice_akind_order` (`#[ignore]`): the planted fault "in-file entries in the order of
//!   the sorted `akind_add` list instead of activation order" must make it fail.

mod gold;

use gold::builder::{CompiledParsers, InfoPlant};
use gold::choice::{
    choices, entry_of, index, insert_header, is_antiquot, join, predict, KindIndex,
};
use gold::dump::{DumpRoot, Resolution, Source};
use gold::reader::{corpus_files, split_entry, GoldFile, GoldHeader};
use gold::scoped::{gold_open_decls, opened_namespaces, ScopedTokens};
use gold::table::{Gate, Table};
use oxilean_syntax::env::resolve_namespace;
use oxilean_syntax::env::{EntryTier, OrderedState};
use oxilean_syntax::module::{
    header_imports, import_modules, Import, ImportLine, ModuleOrder, OLeanLevel,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;

fn file_imports(header: &GoldHeader) -> Vec<Import> {
    let lines: Vec<ImportLine> = header
        .imports
        .iter()
        .map(|i| ImportLine {
            module: Name::from_display(&i.module).expect("a module name"),
            public: i.public,
            meta: i.meta,
            all: i.all,
        })
        .collect();
    header_imports(header.is_module, header.is_prelude(), &lines)
}

/// The namespaces a command activates, in order: `open` (simple, scoped, hiding: its
/// identifiers), `namespace A.B` (`A`, then `A.B`).
fn activation_order(kind: &str, tree: &Syntax) -> Vec<Name> {
    let mut out = Vec::new();
    if kind == "Lean.Parser.Command.open" {
        opened_namespaces(tree, &mut out);
    } else if kind == "Lean.Parser.Command.namespace" {
        let mut ids = Vec::new();
        idents(tree, &mut ids);
        if let Some(n) = ids.first() {
            let mut prefixes = Vec::new();
            let mut p = n.clone();
            while !p.is_anonymous() {
                prefixes.push(p.clone());
                p = p.get_prefix();
            }
            prefixes.reverse();
            out = prefixes;
        }
    }
    out
}

fn idents(stx: &Syntax, out: &mut Vec<Name>) {
    match stx {
        Syntax::Ident(i) => out.push(i.val.clone()),
        Syntax::Node(n) => n.args.iter().for_each(|a| idents(a, out)),
        _ => {}
    }
}

/// How the in-file entries of one record are ordered: the rule, or the planted fault.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InFileOrder {
    Activation,
    /// FAULT: the order of the sorted `akind_add` list.
    Listed,
}

struct Counts {
    nodes: u64,
    antiquot: u64,
    predicted: u64,
    differ: u64,
    unmatched: u64,
    open_in: u64,
}

fn run(how: InFileOrder, name: &str) -> (Gate, Counts) {
    let gold_root = gold::gold_root();
    let dump = DumpRoot::from_env();
    assert!(
        dump.format >= 2,
        "needs a format-2 dump (OXILEAN_GRAMMAR_ROOT)"
    );
    let graph_root = gold::dir_var(gold::ENV_MODORDER_ROOT);
    let graph_path = graph_root.join("allroots.graph.txt");
    let graph = gold::read_module_graph(
        &std::fs::read_to_string(&graph_path)
            .unwrap_or_else(|e| panic!("{}: {e}", graph_path.display())),
    );
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, name);
    let mut rows = Table::create(
        &out,
        &format!("{name}-nodes"),
        &[
            "file",
            "i",
            "category",
            "actual",
            "predicted",
            "equal",
            "keys",
        ],
    );
    let mut env_index = KindIndex::new();
    index(&dump.core.parsers, false, &mut env_index);
    index(&dump.mathlib.parsers, false, &mut env_index);
    let env_scoped = ScopedTokens::of_environment(&dump);
    let mut counts = Counts {
        nodes: 0,
        antiquot: 0,
        predicted: 0,
        differ: 0,
        unmatched: 0,
        open_in: 0,
    };
    let mut sets = gold::reader::SetCache::new(&gold_root, 16);
    for path in corpus_files(&gold_root) {
        let mut file = GoldFile::open(&gold_root, &path);
        if file.header.import_failed {
            continue;
        }
        let mut fd = dump.file(&file.key);
        let mut kinds = env_index.clone();
        if let Some(local) = &fd.local {
            index(&local.parsers, true, &mut kinds);
        }
        let local_text = std::fs::read_to_string(dump.local_path(&file.key)).ok();
        let mut scoped = env_scoped.with_file(fd.local.as_ref(), local_text.as_deref());
        let order = import_modules(
            &graph,
            &file_imports(&file.header),
            OLeanLevel::of_header(file.header.is_module),
        );
        let builder = CompiledParsers::for_file(&dump, fd.grammar(), &order, InfoPlant::None);
        let mut state = OrderedState::new();
        let module_pos = |m: &Name, order: &ModuleOrder| {
            order
                .position(m)
                .map_or(u32::MAX - 1, |p| u32::try_from(p).unwrap_or(u32::MAX - 1))
        };
        for entry in sets.get("_allkindsets", &file.header.allkindset).iter() {
            insert_header(
                &mut state,
                &builder,
                &mut fd,
                &dump,
                &order,
                entry,
                &module_pos,
            );
        }
        let mut previous: Vec<Name> = Vec::new();
        while let Some(c) = file.next_command() {
            for entry in &c.akind_del {
                let (cat, decl) = split_entry(entry);
                let key = (
                    Name::from_display(cat).expect("a category"),
                    Name::from_display(decl).expect("a name"),
                );
                state.remove(&key.0, &key.1).ok();
            }
            for (listed, entry) in c.akind_add.iter().enumerate() {
                let (cat, decl) = split_entry(entry);
                let cat = Name::from_display(cat).expect("a category");
                let decl = Name::from_display(decl).expect("a name");
                let Some(r) = fd.resolve(&cat, &decl, Resolution::Decl) else {
                    continue;
                };
                let spec = r.spec.as_ref().expect("a registration");
                let activation = match (&spec.scope, how) {
                    (_, InFileOrder::Listed) => u32::try_from(listed).unwrap_or(u32::MAX),
                    (oxilean_syntax::env::EntryScope::Scoped(ns), _) => {
                        let pos = previous.iter().rposition(|cand| cand.is_suffix_of(ns));
                        u32::try_from(pos.unwrap_or(previous.len())).unwrap_or(u32::MAX)
                    }
                    _ => u32::try_from(previous.len()).unwrap_or(u32::MAX),
                };
                let (module, index) = match how {
                    InFileOrder::Listed => (0, 0),
                    InFileOrder::Activation => (
                        if r.source == Source::File {
                            u32::MAX
                        } else {
                            module_pos(&spec.reg_module, &order)
                        },
                        spec.reg_index.unwrap_or(0),
                    ),
                };
                let tier = EntryTier::InFile {
                    step: u32::try_from(c.i).unwrap_or(u32::MAX),
                    activation,
                    module,
                    index,
                };
                state.remove(&cat, &decl).ok();
                state
                    .insert(
                        tier,
                        entry_of(&builder, &cat, &decl, spec.leading, spec.prio),
                    )
                    .unwrap_or_else(|e| panic!("{} cmd {}: {e}", file.key, c.i));
            }
            let ns = Name::from_display(&c.ns).unwrap_or_else(|_| Name::anonymous());
            scoped.register(ns.clone());
            let in_tree = c.tree.contains("(choice ");
            let tree = if in_tree
                || c.kind == "Lean.Parser.Command.open"
                || c.kind == "Lean.Parser.Command.namespace"
            {
                Some(c.tree().syntax)
            } else {
                None
            };
            if let (true, Some(tree)) = (in_tree, &tree) {
                let mut found = Vec::new();
                choices(tree, &mut Vec::new(), &mut found);
                for ch in found {
                    counts.nodes += 1;
                    if ch.kinds.iter().all(is_antiquot) {
                        counts.antiquot += 1;
                        continue;
                    }
                    if !ch.opens.is_empty() {
                        counts.open_in += 1;
                    }
                    let open_decls = gold_open_decls(&c.open);
                    let opened: Vec<Vec<Name>> = ch
                        .opens
                        .iter()
                        .map(|ids| {
                            ids.iter()
                                .flat_map(|id| {
                                    resolve_namespace(
                                        &|n| scoped.is_namespace(n, &order),
                                        &ns,
                                        &open_decls,
                                        id,
                                    )
                                })
                                .collect()
                        })
                        .collect();
                    match predict(&ch.kinds, &kinds, &state, &opened, &order, &module_pos) {
                        Some((cat, predicted, keys)) => {
                            let same = predicted == ch.kinds;
                            if same {
                                counts.predicted += 1;
                            } else {
                                counts.differ += 1;
                                gate.sample(format!(
                                    "{} cmd {}: actual {:?} predicted {:?}",
                                    file.key, c.i, ch.kinds, predicted
                                ));
                            }
                            rows.row(&[
                                file.key.clone(),
                                c.i.to_string(),
                                cat.to_string(),
                                join(&ch.kinds),
                                join(&predicted),
                                same.to_string(),
                                keys,
                            ]);
                        }
                        None => {
                            counts.unmatched += 1;
                            gate.sample(format!(
                                "{} cmd {}: no category holds {:?}",
                                file.key, c.i, ch.kinds
                            ));
                        }
                    }
                }
            }
            previous = tree
                .as_ref()
                .map(|t| activation_order(&c.kind, t))
                .unwrap_or_default();
        }
    }
    gate.pin("choice nodes", 9_930, counts.nodes);
    gate.pin(
        "antiquotation choices (orelse branch order, not predicted)",
        145,
        counts.antiquot,
    );
    gate.pin("choices below an open … in", 294, counts.open_in);
    gate.expect("choices predicted", 9_785, counts.predicted);
    gate.expect("choices predicted wrongly", 0, counts.differ);
    gate.expect(
        "choices without a category holding every child",
        0,
        counts.unmatched,
    );
    (gate, counts)
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph"]
fn choice_order() {
    run(InFileOrder::Activation, "choice-order").0.finish();
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph"]
fn fault_choice_akind_order() {
    let (gate, counts) = run(InFileOrder::Listed, "fault-choice-akind-order");
    eprintln!("fault-choice-akind-order: {} choices differ", counts.differ);
    gate.assert_caught(&["choices predicted", "choices predicted wrongly"]);
}
