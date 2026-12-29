//! **`… in` around a syntax-defining command against real Lean** (task 4.3,
//! `tests/fixtures/command/in_scope_cases.lean`).
//!
//! The fixture (Lean v4.37.0-rc1, toolchain only) prints after each case whether a token is in the
//! token table. What it settles, and what the crate does with it:
//! * a `local` registration inside `… in` is in force after the command up to the end of the
//!   enclosing scope, a `scoped` one while its namespace is active (cases i01-i07): the corpus
//!   pass measures the delta of an `… in` command in the enclosing scope
//!   (`tests/command/pass.rs`, `tests/command_wrapped_gate.rs`);
//! * the registration sees the scope the prefixes leave (cases i08-i10): the `… in` handler
//!   elaborates the command in the scope [`tracker_scope_steps`] computes, which the second test runs
//!   on the three commands, with Lean's outcome as the expectation.
//!
//! The third test, which runs only when `OXILEAN_LEAN_BIN` names a Lean binary, regenerates the
//! output and compares.
//!
//! `tests/fixtures/command/in_prefix_cases.lean` (the W9 gatekeeper's fix GK-3) settles what a
//! **syntax-defining prefix** `C₁` leaves (`expandInCmd` elaborates `section C₁ end_local_scope 1
//! C₂ end`): its global and scoped registrations stay, its local ones end with the section, also
//! when `C₂` registers nothing (`#check`), in a nested `A in B in C`, and a syntax abbreviation of
//! `C₁` is resolved by `C₂` (cases p01-p14). [`in_prefix_cases_like_lean`] parses each command with
//! the toolchain engine and hands it to the registry; [`in_prefix_cases_are_what_real_lean_prints`]
//! regenerates the output with `OXILEAN_LEAN_BIN` (run with `--test-threads=1`).

mod command;
mod common;

use command::fixture_env::{layer_aliases, layer_categories, FixtureEnv};
use common::{fixtures_dir, run_lean_any_exit};
use oxilean_syntax::command::env::{AliasInfo, CategoryInfo, CommandEnv, InScope, ScopeStep};
use oxilean_syntax::command::lit::mk_str_lit;
use oxilean_syntax::command::notation3::attr_kind_node;
use oxilean_syntax::command::outcome::{AttrKind, HandlerResult};
use oxilean_syntax::command::quote::{null, stx_atom, syntax_command, SyntaxCommandParts};
use oxilean_syntax::command::scope::tracker_scope_steps;
use oxilean_syntax::command::{Outcome, Registry};
use oxilean_syntax::env::{ContextTracker, FileDecls, LeanRegistration, NamespaceSet};
use oxilean_syntax::grammar::{embedded, ConstDef, ConstSource, Grammar};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{OpenDecl, Options, ParserResolution};
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

const FIXTURE: &str = "command/in_scope_cases";

fn recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// The `T` lines: case to whether the token is in the table.
fn token_lines(text: &str) -> BTreeMap<String, bool> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 3 && f[0] == "T").then(|| (f[1].to_string(), f[2] == "1"))
        })
        .collect()
}

/// The recorded facts, case by case (what the module documentation states).
#[test]
fn in_scope_cases_recorded() {
    let t = token_lines(&recorded());
    let expected = [
        ("i01", true),
        ("i02", true),
        ("i03", false),
        ("i04", false),
        ("i05", true),
        ("i06", false),
        ("i07", true),
        ("i08", true),
        ("i09", false),
        ("i10", true),
    ];
    assert_eq!(t.len(), expected.len(), "cases of the fixture");
    for (id, v) in expected {
        assert_eq!(t.get(id), Some(&v), "case {id}");
    }
}

/// A fixture environment whose `… in` scopes come from a context tracker.
struct InEnv<'a> {
    base: FixtureEnv<'a>,
    tracker: ContextTracker,
}

impl CommandEnv for InEnv<'_> {
    fn main_module(&self) -> &Name {
        self.base.main_module()
    }
    fn curr_namespace(&self) -> &Name {
        self.base.curr_namespace()
    }
    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.base.open_decls()
    }
    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        self.base
            .resolve_parser_name_in(curr_namespace, open_decls, ident)
    }
    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        Ok(tracker_scope_steps(&self.tracker, steps))
    }
    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        self.base.alias_info(alias)
    }
    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.base.category(cat)
    }
    fn contains(&self, name: &Name) -> bool {
        self.base.contains(name)
    }
    fn section_variables(&self) -> Option<bool> {
        self.base.section_variables()
    }
    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<oxilean_syntax::command::CommandFault> {
        None
    }
}

/// `syntax "<tok>" <cat> : term`.
fn syntax_cmd(tok: &str, cat: &str) -> Syntax {
    syntax_command(SyntaxCommandParts {
        doc: null(Vec::new()),
        attrs: null(Vec::new()),
        attr_kind: attr_kind_node(&AttrKind::Global),
        prec: null(Vec::new()),
        name: null(Vec::new()),
        prio: null(Vec::new()),
        items: vec![
            stx_atom(mk_str_lit(tok)),
            Syntax::mk_node(
                Name::dotted("Lean.Parser.Syntax.cat"),
                vec![Syntax::mk_ident(Name::dotted(cat)), null(Vec::new())],
            ),
        ],
        cat: Syntax::mk_ident(Name::mk_simple("term")),
    })
}

/// `open <ns> in <cmd>`.
fn open_in(ns: &str, cmd: Syntax) -> Syntax {
    let open = Syntax::mk_node(
        Name::dotted("Lean.Parser.Command.open"),
        vec![
            Syntax::mk_atom("open"),
            Syntax::mk_node(
                Name::dotted("Lean.Parser.Command.openSimple"),
                vec![null(vec![Syntax::mk_ident(Name::dotted(ns))])],
            ),
        ],
    );
    Syntax::mk_node(
        Name::dotted("Lean.Parser.Command.in"),
        vec![open, Syntax::mk_atom("in"), cmd],
    )
}

/// Cases i08-i10: the registration sees the scope of the prefix, as in Lean.
#[test]
fn in_prefix_scope_resolves_like_lean() {
    let lean = token_lines(&recorded());
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| -> Option<bool> {
        base.leading(n)
            .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
    };
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let namespaces: HashSet<Name> = ["Nat", "Lean", "Lean.Parser", "Lean.Parser.Command"]
        .iter()
        .map(|n| Name::dotted(n))
        .collect();
    let tracker = ContextTracker::new(
        Options::new(),
        NamespaceSet::from_imported(namespaces),
        Arc::new(LeanRegistration),
        FileDecls::default(),
    );
    let env = InEnv {
        base: FixtureEnv {
            fault: None,
            main_module: Name::dotted("command.in_scope_cases"),
            ns: Name::anonymous(),
            opens: Vec::new(),
            categories: &categories,
            aliases: &aliases,
            is_parser: &is_parser,
            contains: &contains,
        },
        tracker,
    };
    let registry = Registry::all_with_wrapped();
    let cases = [
        (
            "i08",
            open_in(
                "Lean.Parser.Command",
                syntax_cmd("w43tokP1", "whereStructInst"),
            ),
        ),
        ("i09", syntax_cmd("w43tokP2", "whereStructInst")),
        ("i10", open_in("Nat", syntax_cmd("w43tokP3", "term"))),
    ];
    for (id, stx) in cases {
        let outcome = registry
            .handle(&env, &stx)
            .unwrap_or_else(|| panic!("{id}: no handler"));
        let registered = matches!(outcome, Outcome::Registered(_));
        assert_eq!(
            Some(&registered),
            lean.get(id),
            "case {id}: ours {outcome:?}"
        );
        if !registered {
            assert!(
                matches!(outcome, Outcome::ElabError(_)),
                "case {id}: {outcome:?}"
            );
        }
    }
}

/// `with_weak_namespace <ns> <cmd>` with the given node kind.
fn with_weak_namespace(kind: &str, ns: &str, cmd: Syntax) -> Syntax {
    Syntax::mk_node(
        Name::dotted(kind),
        vec![
            Syntax::mk_atom("with_weak_namespace"),
            Syntax::mk_ident(Name::dotted(ns)),
            cmd,
        ],
    )
}

/// The registry hands `with_weak_namespace` of both kinds (the toolchain's
/// `Lean.Parser.Command.withWeakNamespace` and Mathlib's
/// `Lean.Elab.Command.commandWith_weak_namespace__`) and a command `choice` (its first
/// alternative only) to the handler of the carried command, as Lean elaborates them
/// (`tests/fixtures/with_weak_namespace_choice.lean`; W9 instrument 2, K2).
#[test]
fn with_weak_namespace_kinds_and_command_choice() {
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| -> Option<bool> {
        base.leading(n)
            .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
    };
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let env = FixtureEnv {
        fault: None,
        main_module: Name::dotted("command.wwn"),
        ns: Name::anonymous(),
        opens: Vec::new(),
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let registry = Registry::all_with_wrapped();
    let lean_kind = "Lean.Parser.Command.withWeakNamespace";
    let mathlib_kind = "Lean.Elab.Command.commandWith_weak_namespace__";
    let namespaces = |o: &Outcome| match o {
        Outcome::Registered(e) | Outcome::NoParserEffect(e) => e.namespaces.clone(),
        other => panic!("{other:?}"),
    };
    for kind in [lean_kind, mathlib_kind] {
        let stx = with_weak_namespace(kind, "A.B", syntax_cmd("w9wwnTok", "term"));
        assert!(registry.is_wrapper(&Name::dotted(kind)), "{kind}");
        assert!(registry.handles(&stx), "{kind}");
        let outcome = registry.handle(&env, &stx).expect("a handler");
        assert!(matches!(outcome, Outcome::Registered(_)), "{outcome:?}");
        // The namespace and its prefixes first, then those the declared parser registers.
        assert!(
            namespaces(&outcome).starts_with(&[Name::dotted("A"), Name::dotted("A.B")]),
            "{kind}: {outcome:?}"
        );
    }
    // Mathlib imported: a `choice` of both, Mathlib's first; the first is elaborated.
    let first = with_weak_namespace(mathlib_kind, "C", syntax_cmd("w9wwnTok", "term"));
    let second = with_weak_namespace(lean_kind, "D", syntax_cmd("w9wwnTok", "term"));
    let choice = Syntax::mk_node(
        oxilean_syntax::syntax::kinds::choice().clone(),
        vec![first.clone(), second],
    );
    assert!(registry.handles(&choice));
    assert_eq!(
        registry.innermost(&choice).get_kind(),
        Name::dotted("Lean.Parser.Command.syntax")
    );
    let outcome = registry.handle(&env, &choice).expect("a handler");
    assert_eq!(Some(outcome.clone()), registry.handle(&env, &first));
    assert!(namespaces(&outcome).starts_with(&[Name::dotted("C")]));
    assert!(!namespaces(&outcome).contains(&Name::dotted("D")));
    // A first alternative without a handler: nothing (the second is not tried).
    let unknown = Syntax::mk_node(Name::dotted("wwnX"), Vec::new());
    let choice = Syntax::mk_node(
        oxilean_syntax::syntax::kinds::choice().clone(),
        vec![unknown, first],
    );
    assert!(!registry.handles(&choice));
    assert_eq!(registry.handle(&env, &choice), None);
}

/// The recorded output is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn in_scope_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{FIXTURE}.lean"));
    // Case i09 is an error of the command (an unknown parser name).
    assert_eq!(code, 1, "{text}");
    let data: String = text
        .lines()
        .filter(|l| l.starts_with("T\t"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(data, recorded());
}

const WEAK_FIXTURE: &str = "command/in_weak_cases";

fn weak_recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{WEAK_FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// Cases v01-v06 (task 4.4, C-q): `with_weak_namespace NS (C₁ in C₂)`: the prefixes `C₁` are
/// elaborated with the current namespace weakly changed to NS, as in Lean (`open Parser.Command`
/// resolves relative to `Lean`); the registry's handler of `… in` inside a weak scope no longer
/// answers "not implemented".
#[test]
fn in_after_weak_namespace_resolves_like_lean() {
    let lean = token_lines(&weak_recorded());
    assert_eq!(lean.len(), 6, "cases of the fixture");
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| -> Option<bool> {
        base.leading(n)
            .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
    };
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let namespaces: HashSet<Name> = ["Nat", "Lean", "Lean.Parser", "Lean.Parser.Command"]
        .iter()
        .map(|n| Name::dotted(n))
        .collect();
    let tracker = ContextTracker::new(
        Options::new(),
        NamespaceSet::from_imported(namespaces),
        Arc::new(LeanRegistration),
        FileDecls::default(),
    );
    let env = InEnv {
        base: FixtureEnv {
            fault: None,
            main_module: Name::dotted("command.in_weak_cases"),
            ns: Name::anonymous(),
            opens: Vec::new(),
            categories: &categories,
            aliases: &aliases,
            is_parser: &is_parser,
            contains: &contains,
        },
        tracker,
    };
    let registry = Registry::all_with_wrapped();
    let wwn = "Lean.Parser.Command.withWeakNamespace";
    let cmd = |tok: &str| syntax_cmd(tok, "whereStructInst");
    let cases = [
        (
            "v01",
            with_weak_namespace(wwn, "Lean", open_in("Parser.Command", cmd("w44tokV1"))),
        ),
        ("v02", with_weak_namespace(wwn, "Lean", cmd("w44tokV2"))),
        (
            "v03",
            with_weak_namespace(
                wwn,
                "_root_.Nat",
                open_in("Lean.Parser.Command", cmd("w44tokV3")),
            ),
        ),
        (
            "v04",
            with_weak_namespace(wwn, "Lean.Parser", open_in("Command", cmd("w44tokV4"))),
        ),
        (
            "v05",
            with_weak_namespace(wwn, "Nat", open_in("Command", cmd("w44tokV5"))),
        ),
        (
            "v06",
            with_weak_namespace(
                wwn,
                "Lean",
                open_in("Parser", open_in("Command", cmd("w44tokV6"))),
            ),
        ),
    ];
    for (id, stx) in cases {
        let outcome = registry
            .handle(&env, &stx)
            .unwrap_or_else(|| panic!("{id}: no handler"));
        let registered = matches!(outcome, Outcome::Registered(_));
        assert_eq!(
            Some(&registered),
            lean.get(id),
            "case {id}: ours {outcome:?}"
        );
        if !registered {
            assert!(
                matches!(outcome, Outcome::ElabError(_)),
                "case {id}: {outcome:?}"
            );
        }
    }
}

/// The recorded output of the weak cases is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn in_weak_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{WEAK_FIXTURE}.lean"));
    // Cases v02 and v05 are errors of the command.
    assert_eq!(code, 1, "{text}");
    let data: String = text
        .lines()
        .filter(|l| l.starts_with("T\t"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(data, weak_recorded());
}

const PREFIX_FIXTURE: &str = "command/in_prefix_cases";

fn prefix_recorded() -> String {
    std::fs::read_to_string(fixtures_dir().join(format!("{PREFIX_FIXTURE}.out")))
        .expect("the recorded output of the fixture")
}

/// The command of `text` as the toolchain engine parses it (at the start of the input).
fn parse_one(text: &str) -> Syntax {
    use oxilean_syntax::api::CommandParser;
    use oxilean_syntax::engine::core_env::core_engine;
    use oxilean_syntax::parser::{InputContext, ParserModuleContext};
    let engine = core_engine().expect("the shipped grammar");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let input = InputContext::new(text, "<input>");
    let header = engine.frontend.parse_header(&input);
    let out = engine
        .frontend
        .parse_command(&input, &context, &header.state);
    assert!(
        out.gap.is_none() && out.messages.is_empty(),
        "{text}: {out:?}"
    );
    out.syntax
}

/// The parsers of an outcome whose description has the atom `tok`, with their attribute kinds.
fn registered(outcome: &Outcome, tok: &str) -> Vec<AttrKind> {
    let needle = format!("{tok:?}");
    match outcome {
        Outcome::Registered(e) | Outcome::NoParserEffect(e) => e
            .parsers
            .iter()
            .filter(|p| format!("{:?}", p.tree).contains(&needle))
            .map(|p| p.attr_kind.clone())
            .collect(),
        other => panic!("{tok}: {other:?}"),
    }
}

/// Cases p01-p14 (GK-3): the registrations a syntax-defining prefix of `… in` leaves, with
/// Lean's verdict (the `T` lines) as the expectation.
#[test]
fn in_prefix_cases_like_lean() {
    let lean = token_lines(&prefix_recorded());
    assert_eq!(lean.len(), 14, "cases of the fixture");
    let layer = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
    let mut g = Grammar::new();
    g.push_shared(layer.clone());
    let base = Arc::new(g);
    let categories = layer_categories(&layer);
    let aliases = layer_aliases(&layer);
    let is_parser = |n: &Name| -> Option<bool> {
        base.leading(n)
            .map(|_| matches!(base.const_def(n), Some(ConstDef::Descr { .. })))
    };
    let contains = |n: &Name| base.leading(n).is_some() || base.const_def(n).is_some();
    let env_in = |ns: &str| {
        let mut tracker = ContextTracker::new(
            Options::new(),
            NamespaceSet::from_imported(HashSet::new()),
            Arc::new(LeanRegistration),
            FileDecls::default(),
        );
        if !ns.is_empty() {
            tracker.elaborate(&parse_one(&format!("namespace {ns}\n")));
        }
        InEnv {
            base: FixtureEnv {
                fault: None,
                main_module: Name::dotted("command.in_prefix_cases"),
                ns: if ns.is_empty() {
                    Name::anonymous()
                } else {
                    Name::dotted(ns)
                },
                opens: Vec::new(),
                categories: &categories,
                aliases: &aliases,
                is_parser: &is_parser,
                contains: &contains,
            },
            tracker,
        }
    };
    let registry = Registry::all_with_parser();
    let run = |ns: &str, text: &str| -> Outcome {
        let stx = parse_one(text);
        registry
            .handle(&env_in(ns), &stx)
            .unwrap_or_else(|| panic!("{text}: no handler"))
    };
    let visible = |o: &Outcome, tok: &str| !registered(o, tok).is_empty();
    // p01: `syntax` in `#check`.
    let o = run("", "syntax \"w9pA\" : term in\n#check 1\n");
    assert_eq!(Some(&visible(&o, "w9pA")), lean.get("p01"));
    // p02, p03: a local prefix ends with the section.
    let o = run("", "local syntax \"w9pB\" : term in\n#check 1\n");
    assert_eq!(Some(&visible(&o, "w9pB")), lean.get("p02"));
    assert_eq!(lean.get("p03"), Some(&false));
    // p04-p06: a scoped prefix stays, scoped to the namespace.
    let o = run("W9P", "scoped syntax \"w9pC\" : term in\n#check 1\n");
    assert_eq!(Some(&visible(&o, "w9pC")), lean.get("p04"));
    assert_eq!(
        registered(&o, "w9pC"),
        vec![AttrKind::Scoped(Name::dotted("W9P"))]
    );
    assert_eq!(
        (lean.get("p05"), lean.get("p06")),
        (Some(&false), Some(&true))
    );
    // p07: `notation` in `#check`.
    let o = run("", "notation \"w9pD\" => 1 in\n#check 1\n");
    assert_eq!(Some(&visible(&o, "w9pD")), lean.get("p07"));
    // p08: `declare_syntax_cat` in `#check`.
    let o = run("", "declare_syntax_cat w9pcat in\n#check 1\n");
    let has_cat = matches!(&o, Outcome::Registered(e)
        if e.categories.iter().any(|c| c.name == Name::mk_simple("w9pcat")));
    assert_eq!(Some(&has_cat), lean.get("p08"));
    // p09, p10: a nested chain.
    let o = run(
        "",
        "syntax \"w9pE1\" : term in\nsyntax \"w9pE2\" : term in\n#check 1\n",
    );
    assert_eq!(Some(&visible(&o, "w9pE1")), lean.get("p09"));
    assert_eq!(Some(&visible(&o, "w9pE2")), lean.get("p10"));
    // p11: `syntax` in `def`.
    let o = run("", "syntax \"w9pF\" : term in\ndef w9pf := 1\n");
    assert_eq!(Some(&visible(&o, "w9pF")), lean.get("p11"));
    // p12, p13: the prefix's local registration ends, the inner one stays.
    let o = run(
        "",
        "local syntax \"w9pG\" : term in\nlocal syntax \"w9pH\" : term\n",
    );
    assert_eq!(Some(&visible(&o, "w9pG")), lean.get("p12"));
    assert_eq!(Some(&visible(&o, "w9pH")), lean.get("p13"));
    assert_eq!(registered(&o, "w9pH"), vec![AttrKind::Local]);
    // p14: the inner command resolves the prefix's syntax abbreviation.
    let o = run(
        "",
        "syntax w9pAbbr := \"w9pI\" in\nsyntax \"w9pJ\" w9pAbbr : term\n",
    );
    assert_eq!(Some(&visible(&o, "w9pJ")), lean.get("p14"));
}

/// The recorded output of the prefix cases is what real Lean prints (with `OXILEAN_LEAN_BIN`).
#[test]
fn in_prefix_cases_are_what_real_lean_prints() {
    let lean = match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => lean,
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            return;
        }
    };
    let (text, code) = run_lean_any_exit(&lean, &format!("{PREFIX_FIXTURE}.lean"));
    assert_eq!(code, 0, "{text}");
    let data: String = text
        .lines()
        .filter(|l| l.starts_with("T\t"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(data, prefix_recorded());
}
