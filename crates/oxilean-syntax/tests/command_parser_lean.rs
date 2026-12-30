//! **The parser attributes and `register_parser_alias` against real Lean, case by case**
//! (task 4.5, `tests/fixtures/command/parser_attr_cases.lean`).
//!
//! The corpus cannot settle these: its 11 parser attributes all have the default priority, no
//! attribute kind and a `leading_parser` value, and its 2 aliases are registered in files that
//! never use them. The fixture elaborates, with Lean v4.37.0-rc1 (toolchain only), 33 commands:
//! priorities (`a01`-`a09`: numerals, `high`, `default + 1`, an identifier, two attributes of
//! which one is rejected), the attribute kinds `scoped` and `local` (`b01`-`b03`), trailing
//! parsers (`c01`, `c02`), what `mkParserOfConstant` rejects (`d01`-`d05`: binders, a `Nat`, an
//! untyped numeral; `d04`, a `ParserDescr`, Lean accepts), `withCache` of `leading_parser`
//! (`f01`-`f07`: binders and section variables suppress it), `initialize register_parser_alias`
//! (`e00`-`e05`: the alias is not in force in its own file) and `scoped` outside a namespace
//! (`h01`). `parser_attr_cases.out` holds what Lean changed per command: the new global and
//! scoped parser entries (`R`), the declarations new in the kinds of a category in force (`K`),
//! the parsing-table entries in force by category, side and priority (`P`), the new
//! parser-typed constants with their arity, type and whether the value is cached (`W`), the
//! number of errors (`E`).
//!
//! The first test runs every case through the handlers of tasks 4.1-4.5 (the shipped toolchain
//! grammar, the constants of the earlier cases) and requires the same lines; the cases the port
//! does not implement are listed (`d04`, written before the first run). The second regenerates
//! the output with `OXILEAN_LEAN_BIN`. The planted faults: the priority dropped, the alias in
//! force in its declaring file, `leading_parser` without `withAntiquot`; each is seen in exactly
//! the cases listed.

#[path = "command/cases.rs"]
mod cases;
mod command;
mod common;

use cases::decode_tree;
use command::fixture_env::{layer_aliases, layer_categories, Fault, FixtureEnv};
use command::Overlay;
use common::{decode_name, fixtures_dir, run_lean_any_exit};
use oxilean_syntax::command::env::{AliasInfo, CategoryInfo, CommandEnv};
use oxilean_syntax::command::pdef::{core_const_info, ConstInfo, FileConsts};
use oxilean_syntax::command::{AttrKind, ConstValue, Outcome, Registry};
use oxilean_syntax::grammar::{
    embedded, Compiler, ConstDef, ConstSource, ExprTree, Grammar, GrammarCompiler, InfoAlgebra,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{OpenDecl, ParserResolution};
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

const FIXTURE: &str = "command/parser_attr_cases";

/// The cases the port does not implement, written before the first run: a parser attribute on
/// a `ParserDescr` definition (Lean compiles the description; the port does not evaluate a
/// description written as a term).
const NOT_IMPLEMENTED: [&str; 1] = ["d04"];

fn recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// A parser entry: scope (`g` or `s:<encoded namespace>`), category, declaration, leading,
/// priority.
type Entry = (String, Name, Name, bool, u64);
/// A parser-typed constant: name, arity, type, whether the value is `withCache`.
type Constant = (Name, usize, Name, bool);

/// What one command changed, in Lean or in the port.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Changes {
    entries: Vec<Entry>,
    kinds: BTreeSet<(Name, Name)>,
    /// (category, side, priority) to the number of table entries.
    tables: BTreeMap<(Name, String, u64), usize>,
    consts: BTreeSet<Constant>,
    errors: usize,
}

/// One case of the fixture.
struct Case {
    id: String,
    ns: Name,
    vars: bool,
    tree: Syntax,
    lean: Changes,
}

/// The recorded output: the main module, the type constants the cases write (`D`), the cases.
struct Recorded {
    main_module: Name,
    decls: HashSet<Name>,
    cases: Vec<Case>,
}

fn parse(text: &str) -> Recorded {
    let mut main_module = Name::anonymous();
    let mut decls = HashSet::new();
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "H" => main_module = decode_name(f[1]),
            "D" => {
                decls.insert(decode_name(f[1]));
            }
            "N" => cases.push(Case {
                id: f[1].to_owned(),
                ns: decode_name(f[2]),
                vars: f[3] == "1",
                tree: Syntax::Missing,
                lean: Changes::default(),
            }),
            tag => {
                let case = cases.last_mut().expect("a case started by its N line");
                assert_eq!(case.id, f[1], "{line}");
                let num = |s: &str| -> u64 { s.parse().expect("a number") };
                match tag {
                    "C" => {
                        let mut items = f[2].split(' ');
                        case.tree = decode_tree(&mut items);
                        assert!(items.next().is_none(), "items left over: {line}");
                    }
                    "R" => case.lean.entries.push((
                        f[2].to_owned(),
                        decode_name(f[3]),
                        decode_name(f[4]),
                        f[5] == "1",
                        num(f[6]),
                    )),
                    "K" => {
                        case.lean
                            .kinds
                            .insert((decode_name(f[2]), decode_name(f[3])));
                    }
                    "P" => {
                        case.lean.tables.insert(
                            (decode_name(f[2]), f[3].to_owned(), num(f[4])),
                            usize::try_from(num(f[5])).expect("a count"),
                        );
                    }
                    "W" => {
                        case.lean.consts.insert((
                            decode_name(f[2]),
                            usize::try_from(num(f[3])).expect("an arity"),
                            decode_name(f[4]),
                            decode_name(f[5]) == Name::dotted("Lean.Parser.withCache"),
                        ));
                    }
                    "E" => case.lean.errors = f[2].parse().expect("an error count"),
                    "M" => {}
                    other => panic!("unknown line {other:?}"),
                }
            }
        }
    }
    Recorded {
        main_module,
        decls,
        cases,
    }
}

/// The fixture's environment of a command with what the evaluator of task 4.5 reads: the
/// constants (the toolchain's signatures, the earlier cases') and the section variables.
struct PdefEnv<'a> {
    inner: &'a FixtureEnv<'a>,
    consts: &'a dyn Fn(&Name) -> Option<ConstInfo>,
    vars: bool,
}

impl CommandEnv for PdefEnv<'_> {
    fn main_module(&self) -> &Name {
        self.inner.main_module()
    }

    fn curr_namespace(&self) -> &Name {
        self.inner.curr_namespace()
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.inner.open_decls()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        self.inner
            .resolve_parser_name_in(curr_namespace, open_decls, ident)
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        self.inner.alias_info(alias)
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.inner.category(cat)
    }

    fn contains(&self, name: &Name) -> bool {
        self.inner.contains(name)
    }

    fn const_info(&self, name: &Name) -> Option<ConstInfo> {
        (self.consts)(name)
    }

    fn section_variables(&self) -> Option<bool> {
        Some(self.vars)
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<oxilean_syntax::command::CommandFault> {
        self.inner.fault()
    }
}

/// The head constant of a walked value.
fn head(tree: &ExprTree) -> Option<&Name> {
    match tree {
        ExprTree::Prim { name, .. }
        | ExprTree::Call { name, .. }
        | ExprTree::Opaque { name, .. } => Some(name),
        ExprTree::Apply { func, .. } => head(func),
        ExprTree::Lam { body, .. } => head(body),
        _ => None,
    }
}

/// What the port makes of a command (with the messages of its errors, not compared), or why it
/// does not.
type Ours = Result<(Changes, Vec<String>), String>;

/// Runs every case in order through the handlers of tasks 4.1-4.5 (each case sees the
/// constants of the earlier ones; the environment holds the toolchain's parser constants and
/// signatures, and the type constants Lean listed in the `D` lines).
fn run(rec: &Recorded, fault: Fault) -> Vec<Ours> {
    let (cases, main_module) = (&rec.cases, &rec.main_module);
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let mut aliases = layer_aliases(&layer);
    let overlay = Arc::new(Overlay::new(
        base.clone(),
        HashSet::new(),
        HashSet::new(),
        true,
    ));
    let compiler = Compiler::new(InfoAlgebra, overlay.clone());
    let registry = Registry::all_with_parser();
    let mut file_consts = FileConsts::new();
    // The file's parser constants: whether each is a description.
    let mut own: HashMap<Name, bool> = HashMap::new();
    // The fixture opens `Lean` and `Lean.Parser` (`open Lean Parser`).
    let opens = vec![Name::mk_simple("Lean"), Name::dotted("Lean.Parser")];
    let mut out = Vec::new();
    for case in cases {
        let is_parser = |n: &Name| -> Option<bool> {
            if let Some(d) = own.get(n) {
                return Some(*d);
            }
            match base.const_def(n) {
                Some(ConstDef::Descr { .. }) => Some(true),
                Some(_) => Some(false),
                None => base.leading(n).map(|_| false),
            }
        };
        let contains = |n: &Name| {
            own.contains_key(n)
                || rec.decls.contains(n)
                || file_consts.get(n).is_some()
                || base.leading(n).is_some()
                || base.const_def(n).is_some()
                || core_const_info(n).is_some()
        };
        let consts = |n: &Name| file_consts.get(n).or_else(|| core_const_info(n));
        let inner = FixtureEnv {
            fault,
            main_module: main_module.clone(),
            ns: case.ns.clone(),
            opens: opens.clone(),
            categories: &categories,
            aliases: &aliases,
            is_parser: &is_parser,
            contains: &contains,
        };
        let env = PdefEnv {
            inner: &inner,
            consts: &consts,
            vars: case.vars,
        };
        let outcome = registry
            .handle(&env, &case.tree)
            .unwrap_or_else(|| panic!("{}: no handler for {}", case.id, case.tree.get_kind()));
        let effect = match outcome {
            Outcome::Registered(e) | Outcome::NoParserEffect(e) => e,
            Outcome::ElabError(m) => {
                out.push(Ok((
                    Changes {
                        errors: 1,
                        ..Changes::default()
                    },
                    vec![m.text],
                )));
                continue;
            }
            Outcome::NotImplemented(r) => {
                out.push(Err(r.0));
                continue;
            }
        };
        overlay.add_effect(&effect);
        file_consts.apply(&effect);
        let mut ch = Changes {
            errors: effect.errors.len(),
            ..Changes::default()
        };
        for c in &effect.constants {
            match &c.value {
                ConstValue::Descr { .. } => {
                    own.insert(c.name.clone(), true);
                }
                ConstValue::Parser(def) => {
                    own.insert(c.name.clone(), false);
                    let ty = if def.sig.trailing {
                        Name::dotted("Lean.Parser.TrailingParser")
                    } else {
                        Name::dotted("Lean.Parser.Parser")
                    };
                    let cached = def
                        .record
                        .body
                        .as_ref()
                        .and_then(head)
                        .is_some_and(|h| *h == Name::dotted("Lean.Parser.withCache"));
                    ch.consts
                        .insert((c.name.clone(), def.sig.params.len(), ty, cached));
                }
                _ => {}
            }
        }
        // An alias put in force here (never in Lean: the planted fault).
        for a in effect.aliases.iter().filter(|a| a.in_force_here) {
            aliases.insert(
                a.alias.clone(),
                AliasInfo {
                    decl_name: a.decl.clone(),
                    arity: a.arity,
                    stack_sz: a.stack_size.and_then(|s| usize::try_from(s).ok()),
                    auto_group_args: a.auto_group_args,
                    kind: Some(a.kind.clone()),
                },
            );
        }
        // Active scoped namespaces: the current namespace and its prefixes, the opened ones.
        let active = |ns: &Name| ns.is_prefix_of(&case.ns) || opens.contains(ns);
        for reg in &effect.parsers {
            let side = if reg.leading { "leading" } else { "trailing" };
            match &reg.attr_kind {
                AttrKind::Global => ch.entries.push((
                    "g".to_owned(),
                    reg.cat.clone(),
                    reg.decl.clone(),
                    reg.leading,
                    u64::from(reg.prio),
                )),
                AttrKind::Scoped(ns) => ch.entries.push((
                    format!("s:{}", common::encode_name(ns)),
                    reg.cat.clone(),
                    reg.decl.clone(),
                    reg.leading,
                    u64::from(reg.prio),
                )),
                AttrKind::Local => {}
            }
            let in_force = match &reg.attr_kind {
                AttrKind::Scoped(ns) => active(ns),
                _ => true,
            };
            if !in_force {
                continue;
            }
            ch.kinds.insert((reg.cat.clone(), reg.decl.clone()));
            // `addLeadingParser` / `addTrailingParser`: one table entry per distinct first
            // token, or one in the list of parsers without first tokens.
            let info = compiler
                .compile_descr(&reg.tree)
                .unwrap_or_else(|e| panic!("{}: {e}", case.id));
            let n = info
                .first_tokens
                .indexed_tokens()
                .map_or(1, |t| t.iter().collect::<BTreeSet<_>>().len());
            *ch.tables
                .entry((reg.cat.clone(), side.to_owned(), u64::from(reg.prio)))
                .or_insert(0) += n;
        }
        out.push(Ok((ch, effect.errors.clone())));
    }
    out
}

/// The cases whose port result differs from Lean's (with the differences), and the cases the
/// port does not implement.
fn compare(cases: &[Case], ours: &[Ours]) -> (Vec<String>, Vec<String>) {
    let mut differ = Vec::new();
    let mut not_implemented = Vec::new();
    for (case, got) in cases.iter().zip(ours) {
        match got {
            Err(_) => not_implemented.push(case.id.clone()),
            Ok((ch, messages)) if *ch != case.lean => differ.push(format!(
                "{}:\n  lean {:?}\n  ours {:?} {messages:?}",
                case.id, case.lean, ch
            )),
            Ok(_) => {}
        }
    }
    (differ, not_implemented)
}

/// The cases whose result differs from Lean's (the verdict of a planted fault).
#[cfg(feature = "instrument-faults")]
fn failing_ids(cases: &[Case], ours: &[Ours]) -> Vec<String> {
    cases
        .iter()
        .zip(ours)
        .filter(|(c, got)| matches!(got, Ok((ch, _)) if *ch != c.lean))
        .map(|(c, _)| c.id.clone())
        .collect()
}

/// Every case: the handlers give Lean's entries, kinds, table entries, constants and errors.
#[test]
fn parser_attr_cases_equal_real_lean() {
    let rec = parse(&recorded());
    let cases = &rec.cases;
    assert_eq!(cases.len(), 33, "cases of the fixture");
    assert_eq!(rec.decls.len(), 5, "type constants of the D lines");
    let ours = run(&rec, None);
    let (differ, not_implemented) = compare(cases, &ours);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    assert_eq!(not_implemented, NOT_IMPLEMENTED, "{ours:?}");
    // What the comparison covered: 18 entries (16 global, 2 scoped), 18 parsers in force (one
    // of them local) and their constants.
    let lean_entries: usize = cases.iter().map(|c| c.lean.entries.len()).sum();
    let lean_kinds: usize = cases.iter().map(|c| c.lean.kinds.len()).sum();
    let lean_errors: usize = cases.iter().map(|c| c.lean.errors).sum();
    assert_eq!((lean_entries, lean_kinds, lean_errors), (18, 19, 10));
}

/// The recorded output is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn parser_attr_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, _code) = run_lean_any_exit(&lean, &format!("{FIXTURE}.lean"));
    let data: String = text
        .lines()
        .filter(|l| {
            l.split_once('\t').is_some_and(|(tag, _)| {
                matches!(
                    tag,
                    "H" | "D" | "N" | "C" | "R" | "K" | "P" | "W" | "E" | "M"
                )
            })
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(data, recorded());
}

/// **The binders of `fun`** (the W9 gatekeeper's fix GK-5, `tests/fixtures/command/
/// fun_binder_cases.lean`): every binder form of `expandFunBinders` (`Lean/Elab/Binders.lean:
/// 360-400`: an identifier, `_`, `(x : T)`, `(x y : T)`, `(x)`, `{x : T}`, `⦃x : T⦄`, `[C]`,
/// `⟨a, b⟩`, `(_ : T)`, `fun x : T`) with a parser body (`fbNN`, the value of a definition whose
/// type ends in arrows) and with a body that is not a parser (`fnNN`). The records of the
/// parser bodies are the grammar dump's (`fun_binder_cases.grammar.jsonl`, written by the
/// dump tool of `tools/lean-grammar-dump`, `grammardump file --mode full --exclude-records
/// grammar-v2/core.jsonl`, on the fixture with the toolchain only); the others have no record
/// and are classified as no parser (none is "not implemented").
const FUN_FIXTURE: &str = "command/fun_binder_cases";

/// The parser bodies whose record the port does not compute, written before the first run:
/// the parameter types the port does not print (`ppExpr` of `Type`, of a local `α`, of an
/// application) and the name Lean's hygiene gives an instance binder of the type.
const FUN_NOT_COMPUTABLE: [(&str, &str); 4] = [
    ("fb04", "params"),
    ("fb05", "params"),
    ("fb07", "params"),
    ("fb06", "not implemented"),
];

#[test]
fn fun_binder_cases_equal_the_dump() {
    use command::compare_pdef;
    use oxilean_syntax::api::CommandParser;
    use oxilean_syntax::command::outcome::ParserDef;
    use oxilean_syntax::engine::core_env::core_engine;
    use oxilean_syntax::parser::{InputContext, ParserModuleContext};
    let dir = fixtures_dir();
    let source =
        std::fs::read_to_string(dir.join(format!("{FUN_FIXTURE}.lean"))).expect("the fixture");
    let dump = std::fs::read_to_string(dir.join(format!("{FUN_FIXTURE}.grammar.jsonl")))
        .expect("the dump of the fixture");
    let mut records: HashMap<String, serde_json::Value> = HashMap::new();
    for line in dump.lines() {
        let v: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
        if v.get("form").is_some() {
            if let Some(n) = v.get("name").and_then(|n| n.as_str()) {
                records.insert(n.to_owned(), v.clone());
            }
        }
    }
    let engine = core_engine().expect("the shipped grammar");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let opens = vec![Name::mk_simple("Lean"), Name::dotted("Lean.Parser")];
    // The type constants the cases write.
    let decls: HashSet<Name> = ["Nat", "Inhabited", "Prod", "Lean.Parser.Parser"]
        .iter()
        .map(|n| Name::dotted(n))
        .collect();
    let is_parser = |n: &Name| -> Option<bool> {
        match base.const_def(n) {
            Some(ConstDef::Descr { .. }) => Some(true),
            Some(_) => Some(false),
            None => base.leading(n).map(|_| false),
        }
    };
    let contains = |n: &Name| {
        decls.contains(n)
            || base.leading(n).is_some()
            || base.const_def(n).is_some()
            || core_const_info(n).is_some()
    };
    let consts = |n: &Name| core_const_info(n);
    let inner = FixtureEnv {
        fault: None,
        main_module: Name::mk_simple("fun_binder_cases"),
        ns: Name::anonymous(),
        opens,
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let env = PdefEnv {
        inner: &inner,
        consts: &consts,
        vars: false,
    };
    let registry = Registry::all_with_parser();
    let not_computable = |name: &str, what: &str| FUN_NOT_COMPUTABLE.contains(&(name, what));
    let (mut parser_cases, mut other_cases, mut equal) = (0, 0, 0);
    let mut problems = Vec::new();
    for (k, line) in source.lines().enumerate() {
        let Some(rest) = line.strip_prefix("def ") else {
            continue;
        };
        let id = rest.split(' ').next().unwrap_or_default().to_owned();
        let text = format!("{line}\n");
        let input = InputContext::new(&text, "<case>");
        let header = engine.frontend.parse_header(&input);
        let out = engine
            .frontend
            .parse_command(&input, &context, &header.state);
        assert!(out.gap.is_none() && out.messages.is_empty(), "{id}: parse");
        let outcome = registry
            .handle(&env, &out.syntax)
            .unwrap_or_else(|| panic!("{id}: no handler"));
        let effect = match outcome {
            Outcome::Registered(e) | Outcome::NoParserEffect(e) => Ok(e),
            Outcome::ElabError(m) => Err(format!("elab error {m}")),
            Outcome::NotImplemented(r) => Err(format!("not implemented: {}", r.0)),
        };
        let def: Option<ParserDef> = effect.as_ref().ok().and_then(|e| {
            e.constants.iter().find_map(|c| match &c.value {
                ConstValue::Parser(d) => Some((**d).clone()),
                _ => None,
            })
        });
        match (records.get(&id), effect, def) {
            (Some(rec), Ok(_), Some(def)) => {
                parser_cases += 1;
                let (checks, _) = compare_pdef(&def, rec, (k + 1, k + 1), &|n, f| {
                    not_computable(&n.to_string(), f)
                });
                let bad: Vec<String> = checks
                    .iter()
                    .filter(|c| !c.equal)
                    .map(|c| format!("{} lean {} ours {}", c.field, c.lean, c.ours))
                    .collect();
                if bad.is_empty() {
                    equal += 1;
                } else {
                    problems.push(format!("{id}: {}", bad.join("; ")));
                }
            }
            (Some(_), Err(e), _) if not_computable(&id, "not implemented") => {
                parser_cases += 1;
                eprintln!("{id}: {e} (listed)");
            }
            (Some(_), r, _) => problems.push(format!("{id}: no record of ours ({:?})", r.err())),
            (None, Ok(_), None) => other_cases += 1,
            (None, r, d) => problems.push(format!(
                "{id}: not a parser in Lean; ours {:?} {:?}",
                r.err(),
                d.map(|d| d.record.name)
            )),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        (parser_cases, other_cases),
        (15, 13),
        "cases of the fixture"
    );
    assert_eq!(equal, 14, "parser records equal to the dump");
}

/// The fixture elaborates without an error in real Lean (with `OXILEAN_LEAN_BIN`).
#[test]
fn fun_binder_cases_elaborate_in_real_lean() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{FUN_FIXTURE}.lean"));
    assert_eq!((code, text.as_str()), (0, ""));
}

#[cfg(feature = "instrument-faults")]
mod faults {
    use super::*;
    use oxilean_syntax::command::CommandFault;

    fn caught(fault: CommandFault) -> Vec<String> {
        let rec = parse(&recorded());
        let ours = run(&rec, Some(fault));
        failing_ids(&rec.cases, &ours)
    }

    /// FAULT: the priority of a parser attribute dropped (the corpus cannot see it: its 11
    /// attributes have the default priority): exactly the cases with another priority.
    #[test]
    fn parser_attr_fault_prio_dropped_is_seen() {
        assert_eq!(
            caught(CommandFault::PdefPrioDropped),
            ["a02", "a03", "a04", "a05", "a06", "a08", "a09", "b02", "b03", "c02"]
        );
    }

    /// FAULT: the alias in force in its declaring file: the `syntax` naming it registers
    /// instead of failing (Lean: unknown alias).
    #[test]
    fn parser_attr_fault_alias_in_declaring_file_is_seen() {
        assert_eq!(caught(CommandFault::AliasInDeclaringFile), ["e05"]);
    }

    /// FAULT: `leading_parser` without `withAntiquot`: the antiquotation's first token is gone
    /// from the table entries of every `leading_parser` registered in force.
    #[test]
    fn parser_attr_fault_drop_antiquot_is_seen() {
        assert_eq!(
            caught(CommandFault::PdefDropAntiquot),
            [
                "a01", "a02", "a03", "a04", "a05", "a06", "a08", "a09", "b01", "b02", "b03", "f04",
                "f06", "f07"
            ]
        );
    }
}
