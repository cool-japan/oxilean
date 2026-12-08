//! **The node kinds the syntax-command port keys on exist in the toolchain grammar** (task 4.1,
//! C-e): every kind `src/command/` matches a tree node against (the `prec`/`prio` macros, the
//! `stx` items and macros, the commands) is the kind of a parser of the shipped Lean v4.37
//! grammar (`data/core.jsonl`), in the category the port expects it in. A kind that is renamed
//! upstream fails here instead of silently never matching.

mod study;

use oxilean_syntax::command::category::syntax_cat_kind;
use oxilean_syntax::command::generated::{
    register_grind_attr_kind, register_label_attr_kind, register_simp_attr_kind,
};
use oxilean_syntax::command::syntax_cmd::{syntax_abbrev_kind, syntax_kind};
use oxilean_syntax::command::{prec, stx_macros};
use oxilean_syntax::grammar::GrammarLayer;
use oxilean_syntax::name::Name;

fn has_kind(layer: &GrammarLayer, cat: &str, kind: &Name) -> bool {
    let cat = Name::mk_simple(cat);
    layer
        .parsers()
        .iter()
        .any(|p| p.cat == cat && p.kind.as_ref() == Some(kind))
}

/// The kinds the port keys on, with their category.
fn keyed() -> Vec<(&'static str, Name)> {
    let mut out: Vec<(&'static str, Name)> = prec::keyed_kinds()
        .into_iter()
        .map(|(c, k)| (c, k.clone()))
        .collect();
    for k in stx_macros::keyed_kinds() {
        out.push(("stx", k.clone()));
    }
    let s = stx_macros::stx_kinds();
    for k in [
        &s.paren,
        &s.cat,
        &s.unary,
        &s.binary,
        &s.sep_by,
        &s.sep_by1,
        &s.atom,
        &s.non_reserved,
        &s.unicode_atom,
    ] {
        out.push(("stx", k.clone()));
    }
    for k in [
        syntax_kind().clone(),
        syntax_abbrev_kind().clone(),
        syntax_cat_kind(),
        register_simp_attr_kind().clone(),
        register_grind_attr_kind().clone(),
        register_label_attr_kind().clone(),
    ] {
        out.push(("command", k));
    }
    out
}

#[test]
fn keyed_kinds_exist_in_the_toolchain_grammar() {
    let layer = study::core_layer();
    let keyed = keyed();
    // prec 8 + prio 7 (core rules), stx macros 9, stx items 9, commands 3 + the three
    // attribute-registering macros of task 4.4.
    assert_eq!(keyed.len(), 39, "the keyed kinds");
    let missing: Vec<String> = keyed
        .iter()
        .filter(|(c, k)| !has_kind(&layer, c, k))
        .map(|(c, k)| format!("{c}:{k}"))
        .collect();
    assert!(missing.is_empty(), "kinds not in the grammar: {missing:#?}");
}

/// FAULT: a renamed kind is reported (the check is not vacuous).
#[test]
fn keyed_kinds_fault_renamed_kind_is_missing() {
    let layer = study::core_layer();
    let renamed = Name::dotted("Lean.Parser.Syntax.parenRenamed");
    assert!(!has_kind(&layer, "stx", &renamed));
    let paren = stx_macros::stx_kinds().paren.clone();
    assert!(has_kind(&layer, "stx", &paren));
    assert!(
        !has_kind(&layer, "prec", &paren),
        "the category is checked too"
    );
}
