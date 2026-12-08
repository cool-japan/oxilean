//! **The commands of task 4.2 against real Lean, case by case** (`tests/fixtures/command/`).
//!
//! `macro_cases.lean` elaborates one `macro`, `elab`, `notation`, mixfix or `binder_predicate`
//! command per case with Lean v4.37.0-rc1 (toolchain only) and prints the tree Lean parsed, the
//! parser constant the command declared with its evaluated `ParserDescr`, the category it was
//! registered in, and the number of errors; `macro_cases.out` holds those lines. The first test
//! elaborates every tree with the handlers of the crate (environment: the shipped toolchain
//! grammar and the constants of the earlier cases) and requires the same declaration, side,
//! description and category, or an error where Lean reports one. The second, which runs only
//! when `OXILEAN_LEAN_BIN` names a Lean binary, regenerates the output and compares.
//!
//! What the cases settle: the `group` wrap of unnamed macro arguments and the one-item patterns
//! of `optional(…)`, `many(…)`, `sepBy(…)` (`expandMacroArg`), `withPosition`, the expansion of
//! `p,*` before the kind name is made, the precedence arithmetic of the mixfix commands, names
//! given and generated (with the `_1` suffix of a second use), `local` and `scoped`.

mod command;
mod common;

use command::fixture_env::{layer_aliases, layer_categories, FixtureEnv};
use common::{decode_hex, decode_name, fixtures_dir, run_lean_any_exit};
use oxilean_syntax::command::{ConstValue, Outcome, Registry};
use oxilean_syntax::grammar::{embedded, ConstDef, ConstSource, DescrTree, Grammar};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::{SourceInfo, Syntax};
use std::collections::HashMap;
use std::sync::Arc;

const FIXTURE: &str = "command/macro_cases";

fn recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// Decodes one tree of the pre-order encoding of `tests/fixtures/syntax_fixture.lean` (source
/// information is not needed here and is dropped).
fn decode_tree<'a>(items: &mut impl Iterator<Item = &'a str>) -> Syntax {
    let item = items.next().expect("a tree item");
    let (tag, rest) = item.split_at(1);
    let fields: Vec<&str> = rest.split(':').collect();
    match tag {
        "M" => Syntax::Missing,
        "N" => {
            let count: usize = fields[2].parse().expect("a number of children");
            let args = (0..count).map(|_| decode_tree(items)).collect();
            Syntax::node(SourceInfo::None, decode_name(fields[1]), args)
        }
        "A" => Syntax::atom(SourceInfo::None, &decode_hex(fields[1])),
        "I" => Syntax::ident(
            SourceInfo::None,
            &decode_hex(fields[1]),
            decode_name(fields[2]),
            Vec::new(),
        ),
        other => panic!("unknown tree item {other:?}"),
    }
}

/// One case of the fixture.
#[derive(Default)]
struct Case {
    id: String,
    ns: Name,
    tree: Option<Syntax>,
    /// Declaration, trailing, description.
    parsers: Vec<(Name, bool, DescrTree)>,
    /// Declaration, category.
    cats: Vec<(Name, Name)>,
    errors: usize,
}

fn parse_cases(text: &str) -> (Name, Vec<Case>) {
    let mut main_module = Name::anonymous();
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "H" => main_module = decode_name(f[1]),
            "N" => cases.push(Case {
                id: f[1].to_owned(),
                ns: decode_name(f[2]),
                ..Case::default()
            }),
            tag => {
                let case = cases.last_mut().expect("a case started by its N line");
                assert_eq!(case.id, f[1], "{line}");
                match tag {
                    "C" => {
                        let mut items = f[2].split(' ');
                        case.tree = Some(decode_tree(&mut items));
                        assert!(items.next().is_none(), "items left over: {line}");
                    }
                    "P" => case.parsers.push((
                        decode_name(f[2]),
                        f[3] == "1",
                        serde_json::from_str(f[4]).expect("a description in the dump's format"),
                    )),
                    "K" => case.cats.push((decode_name(f[2]), decode_name(f[3]))),
                    "E" => case.errors = f[2].parse().expect("an error count"),
                    other => panic!("unknown line {other:?}"),
                }
            }
        }
    }
    (main_module, cases)
}

/// Every case: the handlers give Lean's declaration, side, description and category.
#[test]
fn macro_cases_equal_real_lean() {
    let (main_module, cases) = parse_cases(&recorded());
    assert_eq!(cases.len(), 54, "cases of the fixture");
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let registry = Registry::all_commands();
    let mut own: HashMap<Name, bool> = HashMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut registered = 0usize;
    let mut errors = 0usize;
    for case in &cases {
        let tree = case.tree.as_ref().expect("every case has its tree");
        let is_parser = |n: &Name| -> Option<bool> {
            if let Some(d) = own.get(n) {
                return Some(*d);
            }
            base.leading(n)
                .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
        };
        let contains = |n: &Name| {
            own.contains_key(n) || base.leading(n).is_some() || base.const_def(n).is_some()
        };
        let env = FixtureEnv {
            fault: None,
            main_module: main_module.clone(),
            ns: case.ns.clone(),
            opens: Vec::new(),
            categories: &categories,
            aliases: &aliases,
            is_parser: &is_parser,
            contains: &contains,
        };
        let outcome = registry
            .handle(&env, tree)
            .unwrap_or_else(|| panic!("{}: no handler for {}", case.id, tree.get_kind()));
        match (&outcome, case.errors) {
            (Outcome::ElabError(_), n) if n > 0 && case.parsers.is_empty() => errors += 1,
            (Outcome::Registered(effect), 0) => {
                registered += 1;
                let ours: Vec<(Name, bool, DescrTree)> = effect
                    .parsers
                    .iter()
                    .map(|r| (r.decl.clone(), !r.leading, (*r.tree).clone()))
                    .collect();
                if ours != case.parsers {
                    failures.push(format!(
                        "{}: registration\n  lean {:?}\n  ours {:?}",
                        case.id, case.parsers, ours
                    ));
                }
                let our_cats: Vec<(Name, Name)> = effect
                    .parsers
                    .iter()
                    .map(|r| (r.decl.clone(), r.cat.clone()))
                    .collect();
                if our_cats != case.cats {
                    failures.push(format!(
                        "{}: category lean {:?} ours {:?}",
                        case.id, case.cats, our_cats
                    ));
                }
                for c in &effect.constants {
                    own.insert(c.name.clone(), matches!(c.value, ConstValue::Descr { .. }));
                }
            }
            (o, n) => failures.push(format!(
                "{}: outcome {o:?}, Lean: {n} errors, {} parsers",
                case.id,
                case.parsers.len()
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // 53 registrations and the unknown parser name of `m21` (counted in the recorded output).
    assert_eq!((registered, errors), (53, 1));
}

/// FAULT check of the comparison: a description with one `group` removed is reported.
#[test]
fn a_lost_group_is_seen() {
    let (_, cases) = parse_cases(&recorded());
    let m01 = cases.iter().find(|c| c.id == "m01").expect("case m01");
    let (_, _, tree) = &m01.parsers[0];
    fn strip(t: &DescrTree) -> DescrTree {
        match t {
            DescrTree::Unary { alias, p } if alias == &Name::mk_simple("group") => (**p).clone(),
            DescrTree::Node { kind, prec, p } => DescrTree::Node {
                kind: kind.clone(),
                prec: *prec,
                p: Box::new(strip(p)),
            },
            DescrTree::Binary { alias, p, q } => DescrTree::Binary {
                alias: alias.clone(),
                p: Box::new(strip(p)),
                q: Box::new(strip(q)),
            },
            other => other.clone(),
        }
    }
    assert_ne!(&strip(tree), tree, "case m01 holds a group");
}

/// The recorded output is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn macro_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{FIXTURE}.lean"));
    // Case `m21` is an error of the command (an unknown parser name).
    assert_eq!(code, 1, "{text}");
    let data: String = text
        .lines()
        .filter(|l| {
            l.split_once('\t')
                .is_some_and(|(tag, _)| matches!(tag, "H" | "N" | "C" | "P" | "K" | "E"))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(data, recorded());
}
