//! **The order gate of task 2.1**: the category tables the library's [`OrderedState`] builds
//! from the dump's records equal, list by list and entry by entry, the tables the real Lean
//! process built (`checks/order-{core,mathlib}.tsv.real` of dump v2, written by
//! `tools/lean-grammar-dump/order_real.lean` and `grammardump order`).
//!
//! Lean files a parser into a newest-first list per token (`TokenMap.insert`), so a list's order
//! is the registration order: builtin registrations first, by module (the `core.modules.txt`
//! order) and registration index; then the registrations of imported modules, by module (the
//! environment's module order) and registration index. The state receives each global record
//! with the tier [`EntrySpec::import_tier`] gives it and files the entries in tier order.
//!
//! An entry has no name in the real tables; it is compared by Lean's fingerprint
//! (`fingerprintR`): `prio|firstTokens as compact JSON|collectTokens []|sorted collectKinds`,
//! computed here from the parser the grammar compiler builds from the record.
//!
//! * `order_core`, `order_mathlib` (`#[ignore]`, dump v2): every list equal.
//! * `fault_unordered` (`#[ignore]`, dump v2): the planted fault "order dropped": every entry
//!   gets the same tier, so that the state's tables are built from a set ordered by (category,
//!   declaration); the gate must fail.
//! * `unordered_tables_differ` (hermetic, the embedded toolchain grammar): the same fault
//!   changes lists of the embedded toolchain grammar, so the gate can see it.

mod gold;

use gold::dump::{DumpRoot, RawParser, Resolution};
use gold::table::{Gate, Table};
use oxilean_syntax::env::{ActiveParser, CategoryDecl, EntryTier, OrderedState};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::TableEntry;
use oxilean_syntax::parser::{FirstTokens, LeadingIdentBehavior, Parser, ParserInfo};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Lean's `fingerprintR` of a table entry.
fn fingerprint(info: &ParserInfo, prio: u32) -> String {
    let toks = |l: &[oxilean_syntax::token::Token]| {
        l.iter().map(|t| t.to_string()).collect::<Vec<String>>()
    };
    let ft = match &info.first_tokens {
        FirstTokens::Epsilon => serde_json::json!({"k": "epsilon"}),
        FirstTokens::Unknown => serde_json::json!({"k": "unknown"}),
        FirstTokens::Tokens(l) => serde_json::json!({"k": "tokens", "toks": toks(l)}),
        FirstTokens::OptTokens(l) => serde_json::json!({"k": "optTokens", "toks": toks(l)}),
    };
    let tokens: Vec<String> = info.tokens().iter().map(|t| t.to_string()).collect();
    let mut kinds: Vec<String> = info
        .kinds()
        .iter()
        .map(|k| k.to_string_with(true))
        .collect();
    kinds.sort();
    format!(
        "{prio}|{}|[{}]|#[{}]",
        serde_json::to_string(&ft).expect("JSON serialises"),
        tokens.join(", "),
        kinds.join(", ")
    )
}

/// The listing of `order_real.lean`: `<category>\t<table>\t<token>` → fingerprints.
fn listing(state: &OrderedState) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let fps = |l: &[TableEntry]| -> Vec<String> {
        l.iter()
            .map(|e| fingerprint(&e.parser.info, e.prio))
            .collect()
    };
    for (cat, category) in state.tables() {
        let cat = cat.to_string_with(true);
        let t = &category.tables;
        let mut lists: Vec<(&str, String, Vec<String>)> = Vec::new();
        for (tk, l) in t.leading_table.iter() {
            lists.push(("leading", tk.to_string_with(false), fps(l)));
        }
        lists.push(("leadingAny", String::new(), fps(&t.leading_parsers)));
        for (tk, l) in t.trailing_table.iter() {
            lists.push(("trailing", tk.to_string_with(false), fps(l)));
        }
        lists.push(("trailingAny", String::new(), fps(&t.trailing_parsers)));
        for (tbl, tk, l) in lists {
            if !l.is_empty() {
                out.insert(format!("{cat}\t{tbl}\t{tk}"), l);
            }
        }
    }
    out
}

fn read_real(path: &std::path::Path) -> BTreeMap<String, Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut parts = l.splitn(4, '\t');
            let cat = parts.next().unwrap_or_default();
            let tbl = parts.next().unwrap_or_default();
            let tk = parts.next().unwrap_or_default();
            let fps = parts.next().unwrap_or_default();
            (
                format!("{cat}\t{tbl}\t{tk}"),
                fps.split('\x1f').map(str::to_owned).collect(),
            )
        })
        .collect()
}

/// How tiers are given: the rule, or the planted fault.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Registration,
    /// FAULT: one tier for every entry (tables from a set ordered by category, declaration).
    Dropped,
}

/// Builds the state of an environment from the global records of `layers`.
fn environment(
    dump: &DumpRoot,
    layers: &[&[RawParser]],
    modules: &HashMap<Name, u32>,
    order: Order,
    pins: &OrderPins,
    gate: &mut Gate,
) -> OrderedState {
    let mut fd = dump.file("-none-.lean");
    let mut state = OrderedState::new();
    for cat in dump
        .core
        .categories
        .iter()
        .chain(dump.mathlib.categories.iter())
    {
        state.add_category(
            cat.clone(),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
    }
    let builtin = |m: &Name| dump.core_modules.get(m).copied();
    let module = |m: &Name| modules.get(m).copied();
    let (mut outside, mut duplicate, mut unresolved, mut not_compiled) = (0u64, 0u64, 0u64, 0u64);
    for raw in layers.iter().flat_map(|l| l.iter()) {
        if raw.scope != "global" {
            continue;
        }
        let Some(r) = fd.resolve(&raw.cat, &raw.decl, Resolution::Decl) else {
            unresolved += 1;
            continue;
        };
        if r.compiled_differs {
            not_compiled += 1;
        }
        let spec = r.spec.as_ref().expect("a parser record has a registration");
        let Some(tier) = spec.import_tier(&builtin, &module) else {
            outside += 1;
            continue;
        };
        let tier = match order {
            Order::Registration => tier,
            Order::Dropped => EntryTier::Imported {
                module: 0,
                reg_index: 0,
            },
        };
        let entry = ActiveParser {
            cat: raw.cat.clone(),
            decl: raw.decl.clone(),
            leading: spec.leading,
            prio: spec.prio,
            parser: Parser::new((*r.info).clone(), Arc::new(|_, _| {})),
        };
        if state.insert(tier, entry).is_err() {
            duplicate += 1;
        }
    }
    // A toolchain record whose module the environment does not import (Mathlib imports neither
    // `Lake` nor `Lean.Util.TestExtern`, …) is not active there: Lean never ran its
    // registration. Reported; the equality of every list shows the exclusion is right.
    gate.pin(
        "global records of modules outside the environment (not active)",
        pins.outside,
        outside,
    );
    gate.expect("global records registered twice", 0, duplicate);
    gate.expect("global records not resolved", 0, unresolved);
    gate.expect(
        "records whose compiled tokens differ from the stored ones",
        0,
        not_compiled,
    );
    gate.expect("entries of no category", 0, state.orphans().len() as u64);
    state
}

/// Compares the state's listing with the real one; returns the lists that differ.
fn compare(
    name: &str,
    state: &OrderedState,
    real_file: &str,
    pins: &OrderPins,
    gate: &mut Gate,
) -> u64 {
    let out = gold::out_dir("w8d-state");
    let real_path = gate_root().join("checks").join(real_file);
    let real = read_real(&real_path);
    let ours = listing(state);
    let mut table = Table::create(
        &out,
        &format!("{name}-lists"),
        &["list", "real_len", "ours_len", "equal", "first_diff"],
    );
    let (mut equal, mut equal_multi, mut multi, mut differ) = (0u64, 0u64, 0u64, 0u64);
    let mut per_cat: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (key, real_list) in &real {
        let ours_list = ours.get(key).cloned().unwrap_or_default();
        let same = &ours_list == real_list;
        let first_diff = real_list
            .iter()
            .zip(ours_list.iter())
            .position(|(a, b)| a != b)
            .map_or(String::new(), |i| i.to_string());
        let cat = key.split('\t').next().unwrap_or_default().to_owned();
        let slot = per_cat.entry(cat).or_default();
        slot.0 += 1;
        if real_list.len() > 1 {
            multi += 1;
        }
        if same {
            equal += 1;
            slot.1 += 1;
            if real_list.len() > 1 {
                equal_multi += 1;
            }
        } else {
            differ += 1;
            gate.sample(format!("{key}: real {real_list:?} ours {ours_list:?}"));
        }
        table.row(&[
            key.replace('\t', " "),
            real_list.len().to_string(),
            ours_list.len().to_string(),
            same.to_string(),
            first_diff,
        ]);
    }
    let extra = ours.keys().filter(|k| !real.contains_key(*k)).count() as u64;
    for k in ours.keys().filter(|k| !real.contains_key(*k)).take(10) {
        gate.sample(format!("list only in ours: {k}"));
    }
    gate.expect("real lists", real.len() as u64, real.len() as u64);
    gate.expect("lists equal entry by entry", real.len() as u64, equal);
    gate.expect("lists with 2+ entries equal", multi, equal_multi);
    gate.expect("lists only in the state", 0, extra);
    for (cat, (n, eq)) in &per_cat {
        let (n_pin, eq_pin) = pins
            .per_category
            .iter()
            .find(|(c, _, _)| c == cat)
            .map_or((0, 0), |(_, n, e)| (*n, *e));
        gate.pin(&format!("{cat}: lists"), n_pin, *n);
        gate.pin(&format!("{cat}: equal"), eq_pin, *eq);
    }
    gate.pin(
        "categories with lists",
        pins.per_category.len() as u64,
        per_cat.len() as u64,
    );
    differ
}

fn gate_root() -> std::path::PathBuf {
    std::env::var_os(gold::ENV_GRAMMAR_ROOT)
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
}

fn v2_with_checks() -> DumpRoot {
    let dump = DumpRoot::from_env();
    assert!(
        dump.format >= 2
            && dump
                .root
                .join("checks")
                .join("order-core.tsv.real")
                .exists(),
        "needs dump v2 with checks/order-*.tsv.real (OXILEAN_GRAMMAR_ROOT)"
    );
    dump
}

fn run(env: &str, order: Order, name: &str) -> (Gate, u64) {
    let dump = v2_with_checks();
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, name);
    let pins = order_pins(env);
    let state = if env == "core" {
        environment(
            &dump,
            &[&dump.core.parsers],
            &dump.core_modules,
            order,
            &pins,
            &mut gate,
        )
    } else {
        environment(
            &dump,
            &[&dump.core.parsers, &dump.mathlib.parsers],
            &dump.mathlib_modules,
            order,
            &pins,
            &mut gate,
        )
    };
    gate.pin("active entries", pins.active, state.len() as u64);
    let differ = compare(
        name,
        &state,
        &format!("order-{env}.tsv.real"),
        &pins,
        &mut gate,
    );
    (gate, differ)
}

#[test]
#[ignore = "reads the grammar dump v2"]
fn order_core() {
    run("core", Order::Registration, "order-core").0.finish();
}

#[test]
#[ignore = "reads the grammar dump v2"]
fn order_mathlib() {
    run("mathlib", Order::Registration, "order-mathlib")
        .0
        .finish();
}

#[test]
#[ignore = "reads the grammar dump v2"]
fn fault_unordered() {
    for env in ["core", "mathlib"] {
        let name = format!("fault-unordered-{env}");
        let (gate, differ) = run(env, Order::Dropped, &name);
        eprintln!("planted fault {name}: {differ} lists differ");
        // W9 instrument: the per-category counts of equal lists are pinned and move too.
        gate.assert_caught(&[
            "lists equal entry by entry",
            "lists with 2+ entries equal",
            gold::table::PINS_MOVED,
        ]);
    }
}

/// Hermetic: with the embedded toolchain grammar, dropping the order changes lists.
#[test]
fn unordered_tables_differ() {
    use oxilean_syntax::grammar::embedded;
    let raw = gold::dump::RawLayer::parse(embedded::CORE_JSONL, "core.jsonl");
    let modules: HashMap<Name, u32> = embedded::CORE_MODULES
        .lines()
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(i, l)| {
            (
                Name::from_display(l).expect("a module name"),
                u32::try_from(i).expect("few modules"),
            )
        })
        .collect();
    let build = |order: Order| {
        let mut state = OrderedState::new();
        for cat in &raw.categories {
            state.add_category(
                cat.clone(),
                CategoryDecl {
                    decl_name: Name::anonymous(),
                    behavior: LeadingIdentBehavior::Default,
                },
            );
        }
        for p in raw.parsers.iter().filter(|p| p.scope == "global") {
            let module = if p.origin == "builtin" { 0 } else { 1 };
            let position = modules.get(&p.reg_module).copied().unwrap_or(u32::MAX);
            let reg_index = p.reg_index.unwrap_or(0);
            let tier = match (order, module) {
                (Order::Dropped, _) => EntryTier::Imported {
                    module: 0,
                    reg_index: 0,
                },
                (Order::Registration, 0) => EntryTier::Builtin {
                    module: position,
                    reg_index,
                },
                (Order::Registration, _) => EntryTier::Imported {
                    module: position,
                    reg_index,
                },
            };
            // The stored first tokens decide the filing; the entry is identified by its
            // declaration.
            let info = ParserInfo::with_first_tokens(FirstTokens::Tokens(
                p.first_token_list()
                    .iter()
                    .map(|t| Arc::from(t.as_str()))
                    .collect(),
            ));
            state
                .insert(
                    tier,
                    ActiveParser {
                        cat: p.cat.clone(),
                        decl: p.decl.clone(),
                        leading: p.leading,
                        prio: p.prio,
                        parser: Parser::new(info, Arc::new(|_, _| {})),
                    },
                )
                .expect("each record once");
        }
        state
            .tables()
            .iter()
            .map(|(c, cat)| {
                let decls: Vec<Vec<String>> = cat
                    .tables
                    .leading_table
                    .iter()
                    .map(|(_, l)| l.iter().map(|e| e.decl_name.to_string()).collect())
                    .collect();
                (c.clone(), decls)
            })
            .collect::<BTreeMap<_, _>>()
    };
    let ordered = build(Order::Registration);
    let unordered = build(Order::Dropped);
    assert_ne!(ordered, unordered, "dropping the order changes no list");
}

/// The pinned reported counts of the order gates (W9 instrument, I4), from the last W8 run
/// (`w8f-leftovers`) before the first W9 measurement: the global records of modules outside the
/// environment, the active entries, and per category the lists and the lists equal.
struct OrderPins {
    outside: u64,
    active: u64,
    per_category: &'static [(&'static str, u64, u64)],
}

fn order_pins(env: &str) -> OrderPins {
    if env == "core" {
        OrderPins {
            outside: 0,
            active: 1097,
            per_category: &ORDER_CORE_CATEGORIES,
        }
    } else {
        OrderPins {
            outside: 7,
            active: 2204,
            per_category: &ORDER_MATHLIB_CATEGORIES,
        }
    }
}

const ORDER_CORE_CATEGORIES: [(&str, u64, u64); 29] = [
    ("attr", 44, 44),
    ("binderPred", 11, 11),
    ("command", 165, 165),
    ("conv", 60, 60),
    ("doElem", 29, 29),
    ("grind", 64, 64),
    ("grind_filter", 7, 7),
    ("grind_mod", 25, 25),
    ("grind_ref", 3, 3),
    ("json", 10, 10),
    ("level", 8, 8),
    ("mcasesPat", 10, 10),
    ("mintroPat", 2, 2),
    ("mrefinePat", 10, 10),
    ("mrevertPat", 3, 3),
    ("prec", 10, 10),
    ("prio", 9, 9),
    ("rcasesPat", 7, 7),
    ("rintroPat", 2, 2),
    ("structInstFieldDecl", 4, 4),
    ("stx", 17, 17),
    ("sym_discharger", 4, 4),
    ("sym_dsimp_field", 3, 3),
    ("sym_dsimproc", 11, 11),
    ("sym_simp_field", 5, 5),
    ("sym_simproc", 11, 11),
    ("tactic", 239, 239),
    ("term", 268, 268),
    ("vcgenDischarge", 1, 1),
];

const ORDER_MATHLIB_CATEGORIES: [(&str, u64, u64); 41] = [
    ("Aesop.attr_rules", 2, 2),
    ("Aesop.bool_lit", 2, 2),
    ("Aesop.builder_name", 9, 9),
    ("Aesop.builder_option", 1, 1),
    ("Aesop.feature", 4, 4),
    ("Aesop.indexing_mode", 3, 3),
    ("Aesop.phase", 3, 3),
    ("Aesop.priority", 3, 3),
    ("Aesop.rule_expr", 1, 1),
    ("Aesop.tactic_clause", 1, 1),
    ("attr", 152, 152),
    ("binderPred", 11, 11),
    ("command", 262, 262),
    ("conv", 92, 92),
    ("doElem", 33, 33),
    ("grind", 64, 64),
    ("grind_filter", 7, 7),
    ("grind_mod", 25, 25),
    ("grind_ref", 3, 3),
    ("json", 10, 10),
    ("level", 8, 8),
    ("mcasesPat", 10, 10),
    ("mintroPat", 2, 2),
    ("mrefinePat", 10, 10),
    ("mrevertPat", 3, 3),
    ("prec", 10, 10),
    ("prio", 9, 9),
    ("rcasesPat", 7, 7),
    ("rintroPat", 2, 2),
    ("stacksTagDB", 2, 2),
    ("structInstFieldDecl", 4, 4),
    ("stx", 17, 17),
    ("sym_discharger", 4, 4),
    ("sym_dsimp_field", 3, 3),
    ("sym_dsimproc", 11, 11),
    ("sym_simp_field", 5, 5),
    ("sym_simproc", 11, 11),
    ("tactic", 532, 532),
    ("term", 800, 800),
    ("translateReorder", 1, 1),
    ("vcgenDischarge", 1, 1),
];
