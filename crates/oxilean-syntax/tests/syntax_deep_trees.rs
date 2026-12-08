//! **Trees deeper than a thread's stack allows** (the W9 gatekeeper's fix GK-4; adopted and
//! extended from the W9 verification, verifier 1 `w9c-real`, `w9c_depth.rs`).
//!
//! A left-associated chain (`0 + 1 + 2 + …`) is a loop in the engine (Lean's `trailingLoop`) but a
//! tree as deep as the chain is long, and every recursive walk of it afterwards (dropping it,
//! comparing, the head and tail information, the leaf walk, the command handlers that read a
//! definition's value) would recurse once per term. Lean parses the 100,003-character version
//! without an error. Each test here runs on a thread of 2 MiB (a default thread stack, the
//! default depth limit) and goes through every stage on the sums of 8,000 and 16,000 terms:
//! parse (no gap, no message), `canon::print`, `struct_eq` with a clone and with a second parse,
//! a full leaf walk, `get_pos` / `get_tail_pos`, `set_head_info` / `set_tail_info` /
//! `update_trailing`, the registry of every command handler on the definition
//! (`Registry::all_with_parser`, any outcome), then drop. A stack overflow aborts the process:
//! the test passes when it returns.
//!
//! The ignored test `deep_trees_big_command` does the same on the command of 100,003 characters
//! of the verifier's big fixtures (`OXILEAN_W9C_BIG`: a study-layout root,
//! `gate-data/w9c/big` on the corpus side; the file `w9c_s01_longcmd/w9c_s01_longcmd.lean`).

mod command;

use command::fixture_env::{layer_aliases, layer_categories, FixtureEnv};
use oxilean_syntax::api::CommandParser;
use oxilean_syntax::canon::print;
use oxilean_syntax::command::Registry;
use oxilean_syntax::engine::core_env::core_engine;
use oxilean_syntax::grammar::{embedded, ConstDef, ConstSource, Grammar};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserModuleContext};
use oxilean_syntax::syntax::{SourceInfo, Span, Syntax};
use std::sync::Arc;

/// `def s := 0 + 1 + … ` with `n` terms after the first.
fn sum(n: usize) -> String {
    let mut s = String::from("def s := 0");
    for i in 0..n {
        s.push_str(&format!(" + {}", i % 997));
    }
    s.push('\n');
    s
}

/// Every stage on the command of `text`.
fn stages(text: &str) {
    let engine = core_engine().expect("the shipped grammar");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let input = InputContext::new(text, "<input>");
    let header = engine.frontend.parse_header(&input);
    let out = engine
        .frontend
        .parse_command(&input, &context, &header.state);
    assert!(out.gap.is_none(), "gap {:?}", out.gap);
    assert!(out.messages.is_empty(), "messages {:?}", out.messages.len());
    let stx = out.syntax.clone();
    let printed = print(&stx);
    assert!(printed.starts_with("(Lean.Parser.Command.declaration"));
    assert!(stx.struct_eq(&stx.clone()));
    assert!(stx.eq_with_info(&stx.clone()));
    let again = engine
        .frontend
        .parse_command(&input, &context, &header.state);
    assert!(stx.struct_eq(&again.syntax));
    let leaves = stx
        .top_down(false)
        .filter(|t| matches!(t, Syntax::Atom(_) | Syntax::Ident(_)))
        .count();
    assert!(leaves > 1000, "{leaves} leaves");
    assert_eq!(stx.get_pos(false).map(|p| p.byte_idx()), Some(0));
    assert!(stx.get_tail_pos(false).is_some());
    assert!(stx.get_head().is_some());
    let _ = stx.has_missing();
    let _ = stx.reprint(text);
    let synthetic = SourceInfo::None;
    let _ = stx.set_head_info(synthetic);
    let _ = stx.set_tail_info(synthetic);
    let _ = stx.unset_trailing();
    let _ = stx.update_trailing(Span::empty_at(Default::default()));
    let _ = stx.copy_head_tail_info_from(&again.syntax);
    // Every command handler on the definition (any outcome).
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
        main_module: Name::dotted("deep"),
        ns: Name::anonymous(),
        opens: Vec::new(),
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let outcome = Registry::all_with_parser().handle(&env, &stx);
    eprintln!(
        "deep trees: {} bytes, {leaves} leaves, outcome {:?}",
        text.len(),
        outcome.as_ref().map(|o| o.label())
    );
    drop(outcome);
    drop(again);
    drop(stx);
    drop(out);
}

/// Runs `body` on a thread of 2 MiB.
fn on_small_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(body)
        .expect("thread")
        .join()
        .expect("the run ends without a panic");
}

#[test]
fn deep_trees_8000_terms() {
    on_small_stack(|| stages(&sum(8000)));
}

#[test]
fn deep_trees_16000_terms() {
    on_small_stack(|| stages(&sum(16000)));
}

/// `def p : Lean.Parser.Parser := "a" >> "a" >> …` (`n` terms) and `syntax "w" ("a" <|> "a" <|>
/// …) : term`: long left-associated chains in the value the evaluator of parser-typed definitions
/// reads (task 4.5) and in the description `elabSyntax` reads (task 4.1).
fn chain(n: usize, op: &str) -> String {
    let mut s = String::new();
    for i in 0..n {
        if i > 0 {
            s.push_str(op);
        }
        s.push_str("\"a\"");
    }
    s
}

fn handler_stages(text: &str) {
    let engine = core_engine().expect("the shipped grammar");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let input = InputContext::new(text, "<input>");
    let header = engine.frontend.parse_header(&input);
    let out = engine
        .frontend
        .parse_command(&input, &context, &header.state);
    eprintln!(
        "deep handler: {} bytes, gap {:?}, deepest {}",
        text.len(),
        out.gap,
        out.deepest
    );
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
        main_module: Name::dotted("deep"),
        ns: Name::anonymous(),
        opens: Vec::new(),
        categories: &categories,
        aliases: &aliases,
        is_parser: &is_parser,
        contains: &contains,
    };
    let outcome = Registry::all_with_parser().handle(&env, &out.syntax);
    eprintln!(
        "deep handler: outcome {:?}",
        outcome.as_ref().map(|o| o.label())
    );
}

#[test]
fn deep_parser_definition_and_description() {
    on_small_stack(|| {
        handler_stages(&format!(
            "def p : Lean.Parser.Parser := {}\n",
            chain(8000, " >> ")
        ));
        handler_stages(&format!("syntax \"w\" ({}) : term\n", chain(8000, " <|> ")));
    });
}

#[test]
#[ignore = "reads OXILEAN_W9C_BIG"]
fn deep_trees_big_command() {
    let Some(root) = std::env::var_os("OXILEAN_W9C_BIG") else {
        eprintln!("skipped: OXILEAN_W9C_BIG is not set");
        return;
    };
    let path = std::path::PathBuf::from(root)
        .join("w9c_s01_longcmd")
        .join("w9c_s01_longcmd.lean");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(text.len(), 100_003);
    on_small_stack(move || stages(&text));
}
