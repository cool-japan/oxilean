//! **The run-by-default gate of the syntax commands** (task 4.1): the commands of the study
//! fixtures (`tests/fixtures/study/`, real Lean v4.37.0-rc1 on toolchain-only files) whose
//! kind has a handler of task 4.1, elaborated from their tree and compared with the file's
//! grammar dump (`grammar.jsonl`) and with the next command's table changes (`gold.jsonl`).
//!
//! The environment of a fixture command is built here without the corpus: the toolchain
//! grammar shipped with the crate (categories, aliases, parser constants), the categories and
//! constants the handlers produced for the earlier commands, and the declarations of the
//! records of earlier commands of other tasks. The current namespace and the open namespaces are
//! gold's (`ns`, `open` of the record, the state the command was parsed with). Two
//! simplifications against Lean, which the corpus gate (`command_gate.rs`, driven by the
//! environment model) does not have: name resolution of parsers tries the namespaces from the
//! innermost out and the open namespaces at the root (`resolveGlobalName` without aliases,
//! protected names or `hiding`/renaming), and `env.contains` knows the toolchain's parser-typed
//! constants and `def` records only.

mod command;
mod study;

use command::fixture_env::{layer_aliases, layer_categories, Fault, FixtureEnv};
use command::{
    compare_category, compare_def, compare_delta, compare_parser, foreign_reason, foreign_root,
    ref_closure, tree_refs, Overlay, Tally, CATEGORY_FIELDS, DEF_FIELDS, DELTA_FIELDS,
    PARSER_FIELDS,
};
use oxilean_syntax::canon::read_tree;
use oxilean_syntax::command::env::{AliasInfo, CategoryInfo};
use oxilean_syntax::command::{ConstValue, Outcome, Registry};
use oxilean_syntax::grammar::{
    Compiler, ConstDef, ConstSource, Grammar, GrammarCompiler, InfoAlgebra,
};
use oxilean_syntax::name::Name;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

fn str_list(v: &Value, f: &str) -> Vec<String> {
    v.get(f)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn rec_u(v: &Value, f: &str) -> Option<usize> {
    v.get(f)
        .and_then(Value::as_u64)
        .and_then(|x| usize::try_from(x).ok())
}

fn rec_name(v: &Value, f: &str) -> Option<Name> {
    v.get(f)
        .and_then(Value::as_str)
        .and_then(|s| Name::from_display(s).ok())
}

fn core_grammar() -> Arc<Grammar> {
    let mut g = Grammar::new();
    g.push_shared(study::core_layer());
    Arc::new(g)
}

/// One fixture measured; the tally collects across fixtures.
#[allow(clippy::too_many_lines)]
fn measure_fixture(
    fx: &study::Fixture,
    registry: &Registry,
    owner: &str,
    fault: Fault,
    tally: &mut Tally,
) {
    let Some(header) = &fx.header else {
        return;
    };
    let gold_text = study::read(&fx.dir.join("gold.jsonl"));
    let cmds: Vec<Value> = gold_text
        .lines()
        .skip(1)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let owner_of = |j: usize| {
        cmds[j]
            .get("kind")
            .and_then(Value::as_str)
            .and_then(|k| Name::from_display(k).ok())
            .and_then(|k| registry.owner(&k))
    };
    let owned: Vec<usize> = (0..cmds.len())
        .filter(|&j| owner_of(j) == Some(owner))
        .collect();
    // Every command with a handler runs it (its constants and categories enter the
    // environment of the later commands); the owner's are measured.
    let handled: HashSet<usize> = (0..cmds.len()).filter(|&j| owner_of(j).is_some()).collect();
    if owned.is_empty() {
        return;
    }
    let main_module = Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous());
    let base = core_grammar();
    let layer = study::core_layer();
    let mut categories: HashMap<Name, CategoryInfo> = layer_categories(&layer);
    let aliases: HashMap<Name, AliasInfo> = layer_aliases(&layer);
    // The file's own records, attributed to commands.
    let lines: Vec<(usize, usize)> = cmds
        .iter()
        .map(|c| {
            (
                rec_u(c, "line").unwrap_or(0),
                rec_u(c, "end_line").unwrap_or(0),
            )
        })
        .collect();
    let mut parsers: HashMap<usize, Vec<Value>> = HashMap::new();
    let mut defs: HashMap<usize, Vec<Value>> = HashMap::new();
    let mut cat_recs: HashMap<String, Value> = HashMap::new();
    let mut decls: Vec<(usize, Name, Option<bool>)> = Vec::new();
    let mut hidden = HashSet::new();
    for line in fx
        .grammar
        .as_deref()
        .unwrap_or("")
        .lines()
        .filter(|l| !l.is_empty())
    {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        if ty == "category" {
            if let Some(n) = v.get("name").and_then(Value::as_str) {
                cat_recs.insert(n.to_owned(), v.clone());
            }
            continue;
        }
        if ty != "parser" && ty != "def" {
            continue;
        }
        let at = match (rec_u(&v, "cmd_line"), rec_u(&v, "line")) {
            (Some(c), _) => lines.iter().position(|(l, _)| *l == c),
            (_, Some(l)) => lines.iter().position(|(a, e)| *a <= l && l <= *e),
            _ => None,
        };
        let name = if ty == "parser" {
            rec_name(&v, "decl")
        } else {
            rec_name(&v, "name")
        };
        let is_descr = if ty == "parser" {
            Some(v.get("tree_form").and_then(Value::as_str) == Some("descr"))
        } else {
            v.get("form").and_then(Value::as_str).map(|f| f == "descr")
        };
        if let Some(n) = &name {
            hidden.insert(n.clone());
        }
        let Some(at) = at else {
            tally.shape("fixture record attributed to no command");
            continue;
        };
        if let Some(n) = name {
            decls.push((at, n, is_descr));
        }
        if ty == "parser" {
            parsers.entry(at).or_default().push(v);
        } else {
            defs.entry(at).or_default().push(v);
        }
    }
    let overlay = Arc::new(Overlay::new(base.clone(), hidden, HashSet::new(), true));
    let compiler = Compiler::new(InfoAlgebra, overlay.clone());
    let mut walk = study::StateWalk::new_in(&fx.base, header);
    let mut own: HashMap<Name, bool> = HashMap::new();
    let owned_set: HashSet<usize> = owned.iter().copied().collect();
    // The commands whose handler produced their constants (their records are not consulted).
    let mut by_handler: HashSet<usize> = HashSet::new();
    for (k, cmd) in cmds.iter().enumerate() {
        let state = walk.step(&fx.commands[k]);
        if !handled.contains(&k) {
            continue;
        }
        let measured = owned_set.contains(&k);
        if measured {
            tally.owned += 1;
            let kind = cmd
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            *tally.by_kind.entry(kind).or_insert(0) += 1;
        }
        let where_ = format!("{}\t{k}", fx.row.id);
        let tree_text = cmd.get("tree").and_then(Value::as_str).unwrap_or("");
        let tree = read_tree(tree_text)
            .unwrap_or_else(|e| panic!("{where_}: tree: {e}"))
            .syntax;
        let ns = cmd
            .get("ns")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .and_then(|s| Name::from_display(s).ok())
            .unwrap_or_else(Name::anonymous);
        let opens: Vec<Name> = str_list(cmd, "open")
            .iter()
            .filter_map(|o| o.split(' ').next().and_then(|n| Name::from_display(n).ok()))
            .collect();
        let other: HashMap<&Name, Option<bool>> = decls
            .iter()
            .filter(|(j, _, _)| *j < k && !by_handler.contains(j))
            .map(|(_, n, d)| (n, *d))
            .collect();
        let is_parser = |n: &Name| -> Option<bool> {
            if let Some(d) = own.get(n) {
                return Some(*d);
            }
            if let Some(d) = other.get(n) {
                return Some(d.unwrap_or(false));
            }
            base.leading(n)
                .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
        };
        let contains = |n: &Name| {
            own.contains_key(n)
                || other.contains_key(n)
                || base.leading(n).is_some()
                || base.const_def(n).is_some()
        };
        let env = FixtureEnv {
            fault,
            main_module: main_module.clone(),
            ns,
            opens,
            categories: &categories,
            aliases: &aliases,
            is_parser: &is_parser,
            contains: &contains,
        };
        let outcome = registry
            .handle(&env, &tree)
            .expect("a handled kind has a handler");
        if let Outcome::Registered(e) | Outcome::NoParserEffect(e) = &outcome {
            by_handler.insert(k);
            if !measured {
                overlay.add_effect(e);
                for c in &e.constants {
                    own.insert(c.name.clone(), matches!(c.value, ConstValue::Descr { .. }));
                }
                for c in &e.categories {
                    categories.insert(
                        c.name.clone(),
                        CategoryInfo {
                            decl_name: c.decl_name.clone(),
                            behavior: c.behavior,
                        },
                    );
                }
            }
        }
        if !measured {
            continue;
        }
        tally.outcome(&outcome);
        let effect = match &outcome {
            Outcome::Registered(e) | Outcome::NoParserEffect(e) => e.clone(),
            Outcome::ElabError(_) => {
                // Lean's verdict: an error of the command and no record of it.
                let lean_error = !fx.commands[k].errors.is_empty();
                if lean_error && !parsers.contains_key(&k) && !defs.contains_key(&k) {
                    tally.elab_agree += 1;
                    tally.commands_equal += 1;
                } else {
                    tally.elab_disagree += 1;
                    tally.commands_differ += 1;
                }
                continue;
            }
            Outcome::NotImplemented(_) => {
                tally.commands_differ += 1;
                continue;
            }
        };
        let mut refs_all = Vec::new();
        for c in &effect.constants {
            if let ConstValue::Descr { tree, .. } = &c.value {
                tree_refs(tree, &mut refs_all);
            }
        }
        overlay.add_effect(&effect);
        for c in &effect.constants {
            own.insert(c.name.clone(), matches!(c.value, ConstValue::Descr { .. }));
        }
        for c in &effect.categories {
            categories.insert(
                c.name.clone(),
                CategoryInfo {
                    decl_name: c.decl_name.clone(),
                    behavior: c.behavior,
                },
            );
        }
        if let Some((root, via)) = foreign_root(&overlay, &refs_all) {
            tally.commands_differ += 1;
            *tally
                .not_implemented
                .entry(foreign_reason(&root, via.as_ref()))
                .or_insert(0) += 1;
            continue;
        }
        let mut checks = Vec::new();
        let (mut tok_add, mut akind_add, mut cat_add) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let precs = parsers.get(&k).map_or(&[][..], Vec::as_slice);
        if precs.len() != effect.parsers.len() {
            tally.shape(format!(
                "parser records {} vs registrations {}",
                precs.len(),
                effect.parsers.len()
            ));
        }
        for reg in &effect.parsers {
            let info = match compiler.compile_descr(&reg.tree) {
                Ok(i) => i,
                Err(e) => {
                    tally.shape(format!("compile error: {e}"));
                    continue;
                }
            };
            let mut refs = Vec::new();
            tree_refs(&reg.tree, &mut refs);
            match precs
                .iter()
                .find(|r| r.get("decl").and_then(Value::as_str) == Some(&reg.decl.to_string()))
            {
                Some(rec) => checks.extend(compare_parser(
                    reg,
                    &info,
                    &refs,
                    &ref_closure(&*overlay, &refs),
                    rec,
                )),
                None => tally.shape("no parser record for a registration"),
            }
            for t in info.tokens() {
                if !state.tokens.contains(&*t) {
                    tok_add.insert(t.to_string());
                }
            }
            let entry = format!("{}:{}", reg.cat, reg.decl);
            if !state.kinds.contains(&entry) {
                akind_add.insert(entry);
            }
        }
        for c in &effect.categories {
            if !state.categories.contains(&c.name.to_string()) {
                cat_add.insert(c.name.to_string());
            }
            match cat_recs.get(&c.name.to_string()) {
                Some(rec) => checks.extend(compare_category(c, rec)),
                None => tally.shape("no category record"),
            }
        }
        if effect.parsers.is_empty() && effect.categories.is_empty() {
            let drecs = defs.get(&k).map_or(&[][..], Vec::as_slice);
            for c in &effect.constants {
                if let ConstValue::Descr { trailing, tree } = &c.value {
                    match drecs.iter().find(|r| {
                        r.get("name").and_then(Value::as_str) == Some(&c.name.to_string())
                    }) {
                        Some(rec) => checks.extend(compare_def(&c.name, tree, *trailing, rec)),
                        None => tally.def_not_dumped += 1,
                    }
                }
            }
        }
        match fx.commands.get(k + 1) {
            Some(n) => {
                tally.delta_compared += 1;
                checks.extend(compare_delta(
                    [
                        &n.tok_add,
                        &n.tok_del,
                        &n.akind_add,
                        &n.akind_del,
                        &n.cat_add,
                        &n.cat_del,
                    ],
                    &tok_add,
                    &akind_add,
                    &cat_add,
                ));
            }
            None => tally.delta_not_observable += 1,
        }
        if tally.checks(&where_, &checks) {
            tally.commands_equal += 1;
        } else {
            tally.commands_differ += 1;
        }
    }
}

/// Every fixture's owned commands measured.
fn run(fault: Fault) -> Tally {
    run_with(&Registry::syntax_commands(), "4.1", fault)
}

/// Every fixture's commands of `owner` measured, the handlers of `registry` run.
fn run_with(registry: &Registry, owner: &str, fault: Fault) -> Tally {
    let mut tally = Tally::default();
    for fx in study::load_all() {
        if matches!(
            fx.row.class,
            study::Class::A | study::Class::APrime | study::Class::B
        ) {
            measure_fixture(&fx, registry, owner, fault, &mut tally);
        }
    }
    tally
}

/// The fixtures' owned commands, every field equal to Lean's.
#[test]
fn study_fixture_syntax_commands() {
    let tally = run(None);
    let mut failures: Vec<String> = Vec::new();
    for f in PARSER_FIELDS
        .iter()
        .chain(DEF_FIELDS.iter())
        .chain(CATEGORY_FIELDS.iter())
        .chain(DELTA_FIELDS.iter())
    {
        if let Some(n) = tally.differ.get(f) {
            failures.push(format!("{f}: {n} differences"));
        }
    }
    for (what, n) in &tally.record_shape {
        failures.push(format!("record shape: {what}: {n}"));
    }
    for (what, n) in &tally.not_implemented {
        failures.push(format!("not implemented: {what}: {n}"));
    }
    if tally.elab_disagree > 0 {
        failures.push(format!(
            "elaboration errors where Lean has none: {}",
            tally.elab_disagree
        ));
    }
    eprintln!(
        "fixtures: owned {} ({:?}), equal {}, compared fields {:?}",
        tally.owned, tally.by_kind, tally.commands_equal, tally.compared
    );
    for s in &tally.samples {
        eprintln!("{s}");
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // syntax 139, syntax abbreviations 2, declare_syntax_cat 9 (counted in the fixtures' gold).
    assert_eq!(tally.owned, 150, "the fixtures' owned commands");
    // Lean's errors on these commands: an invalid atom, an atomic left recursion, an unknown
    // parser name, and a command with a parse error (`<missing>` category).
    assert_eq!(tally.elab_agree, 4, "elaboration errors agreeing with Lean");
    // `syntax abbr8 := …` of t08 is referred to by no registered parser (the one use is inside
    // `open T8 in`, which Lean rejects), so the dump has no `def` record for it.
    assert_eq!(
        tally.def_not_dumped, 1,
        "abbreviations without a def record"
    );
    assert_eq!(tally.commands_equal, tally.owned);
}

/// The fixtures' commands of task 4.2 (`macro`, `elab`, `notation`, the mixfix commands,
/// `binder_predicate`; the handlers of 4.1 run for the `syntax` commands between them), every
/// field equal to Lean's.
#[test]
fn study_fixture_notation_commands() {
    let tally = run_with(&Registry::all_commands(), "4.2", None);
    let mut failures: Vec<String> = Vec::new();
    for f in PARSER_FIELDS.iter().chain(DELTA_FIELDS.iter()) {
        if let Some(n) = tally.differ.get(f) {
            failures.push(format!("{f}: {n} differences"));
        }
    }
    for (what, n) in &tally.record_shape {
        failures.push(format!("record shape: {what}: {n}"));
    }
    for (what, n) in &tally.not_implemented {
        failures.push(format!("not implemented: {what}: {n}"));
    }
    for (what, n) in &tally.elab_errors {
        failures.push(format!("elaboration error: {what}: {n}"));
    }
    eprintln!(
        "fixtures 4.2: owned {} ({:?}), equal {}, compared fields {:?}",
        tally.owned, tally.by_kind, tally.commands_equal, tally.compared
    );
    for s in &tally.samples {
        eprintln!("{s}");
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // macro 31, notation 22, elab 21, mixfix 6, binder_predicate 2 (counted in the fixtures'
    // gold before the handlers ran); none has an error in Lean, none is the last of its file.
    assert_eq!(tally.owned, 82, "the fixtures' commands of task 4.2");
    assert_eq!(tally.delta_compared, 82, "deltas compared");
    assert_eq!(tally.commands_equal, tally.owned);
}

/// FAULT: the kind of a `syntax` command is built without the current namespace; the fixture
/// gate sees it in the kinds and trees of the commands inside a namespace.
#[cfg(feature = "instrument-faults")]
#[test]
fn study_fixture_fault_kind_namespace() {
    let tally = run(Some(
        oxilean_syntax::command::CommandFault::KindWithoutNamespace,
    ));
    let kind = tally.differ.get("kind").copied().unwrap_or(0);
    let tree = tally.differ.get("tree").copied().unwrap_or(0);
    eprintln!(
        "fault kind-ns: kind {kind}, tree {tree}, equal {}",
        tally.commands_equal
    );
    assert_eq!(kind, FAULT_KIND_NS_DIFFERENCES, "kind differences");
    assert_eq!(tree, FAULT_KIND_NS_DIFFERENCES, "tree differences");
    assert!(tally.commands_equal < tally.owned);
}

/// The `syntax` commands of the fixtures inside a namespace (measured with the fault).
#[cfg(feature = "instrument-faults")]
const FAULT_KIND_NS_DIFFERENCES: u64 = 51;
