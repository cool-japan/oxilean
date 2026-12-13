//! **The commands of task 4.4 against real Lean, case by case** (`tests/fixtures/command/
//! generated_cases.lean`).
//!
//! The fixture elaborates, with Lean v4.37.0-rc1 (toolchain only), commands whose registrations
//! this crate computes from the tree: a `syntax` / `macro` command with an explicit name
//! `_root_.x` inside a namespace (`r01`-`r07`), the core macros `register_simp_attr` (`s01`-`s06`),
//! `register_grind_attr` (`g01`, `g02`) and `register_label_attr` (`l01`, `l02`) in a namespace of
//! their own, and five commands in a row whose generated names clash (`c01`-`c05`: the second
//! sees the first). `generated_cases.out` holds, per case, the tree Lean parsed, every
//! parser constant the command declared with its evaluated `ParserDescr`, and the category
//! whose kinds hold it.
//!
//! The first test elaborates every tree with the handlers of the crate (the shipped toolchain
//! grammar and the constants the earlier cases declared) and requires the same declarations, sides,
//! descriptions (Lean's are values: a `ref` of ours is inlined before the comparison) and
//! categories. The second, which runs only when `OXILEAN_LEAN_BIN` names a Lean binary,
//! regenerates the output and compares. The third and fourth are planted faults of the comparison.

#[path = "command/cases.rs"]
mod cases;
mod command;
mod common;

use cases::{inline_refs, parse_cases, Case};
use command::fixture_env::{layer_aliases, layer_categories, Fault, FixtureEnv};
use common::{fixtures_dir, run_lean_any_exit};
use oxilean_syntax::command::{ConstValue, Outcome, Registry};
use oxilean_syntax::grammar::{embedded, ConstDef, ConstSource, DescrTree, Grammar};
use oxilean_syntax::name::Name;
use std::collections::HashMap;
use std::sync::Arc;

const FIXTURE: &str = "command/generated_cases";

fn recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// What the handlers say of every case: per case, the registrations (declaration, side,
/// description with its references inlined, category) or the error.
fn run(
    registry: &Registry,
    cases: &[Case],
    main_module: &Name,
    fault: Fault,
) -> Vec<Result<Vec<Reg>, String>> {
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let mut own: HashMap<Name, ConstValueOwned> = HashMap::new();
    let mut out = Vec::new();
    for case in cases {
        let tree = case.tree.as_ref().expect("every case has its tree");
        let is_parser = |n: &Name| -> Option<bool> {
            if let Some(d) = own.get(n) {
                return Some(d.is_descr);
            }
            match base.const_def(n) {
                Some(ConstDef::Descr { .. }) => Some(true),
                Some(_) => Some(false),
                None => base.leading(n).map(|_| false),
            }
        };
        let contains = |n: &Name| {
            own.contains_key(n) || base.leading(n).is_some() || base.const_def(n).is_some()
        };
        let env = FixtureEnv {
            fault,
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
        let lookup = |n: &Name| own.get(n).and_then(|c| c.tree.clone());
        match outcome {
            Outcome::Registered(effect) => {
                // Lean's driver lists the new constants sorted by name.
                let mut sorted: Vec<_> = effect.parsers.iter().collect();
                sorted.sort_by_key(|r| r.decl.to_string());
                let regs = sorted
                    .into_iter()
                    .map(|r| Reg {
                        decl: r.decl.clone(),
                        trailing: !r.leading,
                        tree: inline_refs(&r.tree, &base, &lookup),
                        cat: r.cat.clone(),
                    })
                    .collect();
                for c in &effect.constants {
                    own.insert(
                        c.name.clone(),
                        ConstValueOwned {
                            is_descr: matches!(c.value, ConstValue::Descr { .. }),
                            tree: match &c.value {
                                ConstValue::Descr { tree, .. } => Some((**tree).clone()),
                                ConstValue::Category
                                | ConstValue::Parser(_)
                                | ConstValue::Scalar(_)
                                | ConstValue::MappingType
                                | ConstValue::Mapping(_) => None,
                            },
                        },
                    );
                }
                out.push(Ok(regs));
            }
            other => out.push(Err(format!("{other:?}"))),
        }
    }
    out
}

struct ConstValueOwned {
    is_descr: bool,
    tree: Option<DescrTree>,
}

struct Reg {
    decl: Name,
    trailing: bool,
    tree: DescrTree,
    cat: Name,
}

/// The differences between what the handlers registered and what Lean recorded.
fn differences(cases: &[Case], ours: &[Result<Vec<Reg>, String>]) -> Vec<String> {
    let mut failures = Vec::new();
    for (case, got) in cases.iter().zip(ours) {
        match (got, case.errors) {
            (Ok(regs), 0) => {
                let ours: Vec<(Name, bool, DescrTree)> = regs
                    .iter()
                    .map(|r| (r.decl.clone(), r.trailing, r.tree.clone()))
                    .collect();
                if ours != case.parsers {
                    failures.push(format!(
                        "{}: registration\n  lean {:?}\n  ours {:?}",
                        case.id, case.parsers, ours
                    ));
                }
                let our_cats: Vec<(Name, Name)> = regs
                    .iter()
                    .map(|r| (r.decl.clone(), r.cat.clone()))
                    .collect();
                if our_cats != case.cats {
                    failures.push(format!(
                        "{}: category lean {:?} ours {:?}",
                        case.id, case.cats, our_cats
                    ));
                }
            }
            (got, n) => failures.push(format!(
                "{}: ours {}, Lean: {n} errors, {} parsers",
                case.id,
                match got {
                    Ok(_) => "registered".to_owned(),
                    Err(e) => e.clone(),
                },
                case.parsers.len()
            )),
        }
    }
    failures
}

/// Every case: the handlers give Lean's declarations, sides, descriptions and categories.
#[test]
fn generated_cases_equal_real_lean() {
    let (main_module, cases) = parse_cases(&recorded());
    assert_eq!(cases.len(), 22, "cases of the fixture");
    let registry = Registry::all_with_generated();
    let ours = run(&registry, &cases, &main_module, None);
    let failures = differences(&cases, &ours);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // 22 cases, 53 declarations: 7 `_root_` cases (7), simp 6 x 2, grind 2 x 4, label 2 x 1 and
    // the 5 in a row.
    let registered: usize = ours
        .iter()
        .filter_map(|r| r.as_ref().ok())
        .map(Vec::len)
        .sum();
    assert_eq!(registered, 7 + 12 + 8 + 2 + 5);
}

/// FAULT: the simproc attribute keeps the name of the simp attribute (`simpAttrNameToSimprocAttrName`
/// not applied): the second `syntax` of every `register_simp_attr` is "already declared", and
/// the comparison reports exactly the six cases of `register_simp_attr` and no other.
#[cfg(feature = "instrument-faults")]
#[test]
fn generated_cases_fault_simproc_name_underived_is_seen() {
    use oxilean_syntax::command::CommandFault;
    let (main_module, cases) = parse_cases(&recorded());
    let registry = Registry::all_with_generated();
    let ours = run(
        &registry,
        &cases,
        &main_module,
        Some(CommandFault::SimprocNameUnderived),
    );
    let failing: Vec<&str> = cases
        .iter()
        .zip(&ours)
        .filter(|(c, got)| {
            !differences(std::slice::from_ref(*c), std::slice::from_ref(*got)).is_empty()
        })
        .map(|(c, _)| c.id.as_str())
        .collect();
    assert_eq!(failing, ["s01", "s02", "s03", "s04", "s05", "s06"]);
}

/// FAULT of the comparison: a description with a reference left in place is not equal to Lean's
/// evaluated value (the inlining is not vacuous: `s01` refers to `simpPre`).
#[test]
fn generated_cases_references_are_inlined() {
    let (main_module, cases) = parse_cases(&recorded());
    let registry = Registry::all_with_generated();
    let ours = run(&registry, &cases, &main_module, None);
    let s01 = cases.iter().position(|c| c.id == "s01").expect("case s01");
    let json = serde_json::to_string(&cases[s01].parsers[0].2).expect("a description");
    assert!(json.contains("nodeWithAntiquot"), "{json}");
    assert!(ours[s01].is_ok());
}

/// The recorded output is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn generated_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{FIXTURE}.lean"));
    assert_eq!(code, 0, "{text}");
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

/// The tree of `name_poly_vars <vars> over R` (the variables separated by `,` atoms).
fn name_poly_vars_tree(vars: &[&str]) -> oxilean_syntax::syntax::Syntax {
    use oxilean_syntax::syntax::Syntax;
    let mut elems = Vec::new();
    for (i, v) in vars.iter().enumerate() {
        if i > 0 {
            elems.push(Syntax::mk_atom(","));
        }
        elems.push(Syntax::mk_ident(Name::mk_simple(v)));
    }
    Syntax::mk_node(
        Name::dotted("Mathlib.Tactic.namePolyVarsOver"),
        vec![
            Syntax::mk_atom("name_poly_vars"),
            Syntax::mk_null_node(elems),
            Syntax::mk_atom("over"),
            Syntax::mk_ident(Name::mk_simple("R")),
        ],
    )
}

/// The declarations `name_poly_vars` registers for the variables, in namespace `C`.
fn poly_vars_decls(vars: &[&str], fault: Fault) -> Vec<String> {
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| base.leading(n).map(|_| false);
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let env = FixtureEnv {
        fault,
        main_module: Name::mk_simple("M"),
        ns: Name::mk_simple("C"),
        opens: Vec::new(),
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let registry = Registry::all_with_generated();
    match registry
        .handle(&env, &name_poly_vars_tree(vars))
        .expect("a handler of name_poly_vars")
    {
        Outcome::Registered(e) => e.parsers.iter().map(|p| p.decl.to_string()).collect(),
        other => panic!("{other:?}"),
    }
}

/// Two variables whose generated names clash (`x` and `X` are both `termX`; the real Lean
/// behaviour of the same names in a row is `c01`-`c03` of the fixture): each of the commands
/// `name_poly_vars` elaborates sees what the previous ones declared.
#[test]
fn name_vars_sub_commands_see_the_earlier_ones() {
    let decls = poly_vars_decls(&["x", "X", "x", "y"], None);
    assert_eq!(
        decls,
        [
            "_private.M.0.C.termX",
            "_private.M.0.C.termX_1",
            "_private.M.0.C.termX_2",
            "_private.M.0.C.termY"
        ]
    );
}

/// FAULT: without the layer all variables with the same generated name get the first one.
#[cfg(feature = "instrument-faults")]
#[test]
fn name_vars_fault_without_layer_is_seen() {
    use oxilean_syntax::command::CommandFault;
    let decls = poly_vars_decls(
        &["x", "X", "x", "y"],
        Some(CommandFault::SubCommandsWithoutLayer),
    );
    assert_eq!(
        decls,
        [
            "_private.M.0.C.termX",
            "_private.M.0.C.termX",
            "_private.M.0.C.termX",
            "_private.M.0.C.termY"
        ]
    );
}

/// `unsuppress_compilation in <cmd>` (Mathlib, `Mathlib/Tactic/SuppressCompilation.lean`, macro
/// rules at lines 89-100): the carried command is elaborated in the current scope, no section
/// around it: its registration is exactly the one of the command alone, a `local` one included;
/// without `in` nothing is registered. The carried command is the one of case `n06` of
/// `macro_cases` (`local notation "w53" => 1`, recorded from real Lean).
#[test]
fn unsuppress_compilation_in_elaborates_the_carried_command_in_place() {
    use oxilean_syntax::syntax::Syntax;
    let text = std::fs::read_to_string(fixtures_dir().join("command/macro_cases.out"))
        .expect("the recorded output of macro_cases");
    let (main_module, cases) = parse_cases(&text);
    let n06 = cases.iter().find(|c| c.id == "n06").expect("case n06");
    let carried = n06.tree.clone().expect("its tree");
    let kind = Name::mk_simple("commandUnsuppress_compilationIn_");
    let wrapped = Syntax::mk_node(
        kind.clone(),
        vec![
            Syntax::mk_atom("unsuppress_compilation"),
            Syntax::mk_null_node(vec![Syntax::mk_atom("in"), carried.clone()]),
        ],
    );
    let bare = Syntax::mk_node(
        kind.clone(),
        vec![
            Syntax::mk_atom("unsuppress_compilation"),
            Syntax::mk_null_node(Vec::new()),
        ],
    );
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| base.leading(n).map(|_| false);
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let env = FixtureEnv {
        fault: None,
        main_module,
        ns: n06.ns.clone(),
        opens: Vec::new(),
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let registry = Registry::all_with_generated();
    assert!(registry.is_wrapper(&kind));
    assert_eq!(registry.owner(&kind), Some("4.4"));
    assert!(
        registry.handles(&wrapped),
        "the carried notation has a handler"
    );
    assert!(!registry.handles(&bare), "without `in` nothing is carried");
    assert_eq!(registry.innermost(&wrapped).get_kind(), carried.get_kind());
    let alone = registry
        .handle(&env, &carried)
        .expect("a handler of notation");
    let inside = registry
        .handle(&env, &wrapped)
        .expect("a handler of the wrapper");
    assert_eq!(inside, alone);
    let Outcome::Registered(effect) = &inside else {
        panic!("{inside:?}");
    };
    assert!(effect
        .parsers
        .iter()
        .all(|p| p.attr_kind == oxilean_syntax::command::AttrKind::Local));
    assert!(matches!(
        registry.handle(&env, &bare),
        Some(Outcome::NoParserEffect(e)) if e.parsers.is_empty()
    ));
}
