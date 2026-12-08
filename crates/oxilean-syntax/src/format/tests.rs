//! Unit tests of the formatter. The oracle of record is real Lean: the `dbgTraceState` cases of
//! the engine oracles (`tests/engine/cases.rs`, `dbg-*`) and the messages of `parserOfStack`
//! (`pos-*`) print through this module. The cases here are the examples of Lean's own
//! documentation (`Init/Data/Format/Basic.lean`) and small edges of the algorithm.

use super::*;
use crate::name::Name;
use crate::syntax::{SourceInfo, Syntax};

fn t(s: &str) -> Format {
    Format::text(s)
}

#[test]
fn align_pads_to_the_indentation_then_breaks() {
    // The example of `Format.align`: `nest 2 <| "." ++ align ++ "a" ++ line ++ "b"`.
    let f = Format::nest(
        2,
        t(".")
            .append(Format::Align(false))
            .append(t("a"))
            .append(Format::Line)
            .append(t("b")),
    );
    assert_eq!(f.pretty(DEF_WIDTH, 0, 0), ". a\n  b");
}

#[test]
fn a_group_is_flat_when_it_fits_and_broken_with_its_nesting_when_not() {
    let list = |w: usize| {
        let items = vec![t("1"), t("2"), t("3")];
        Format::sbracket(Format::join_sep(items, &t(",").append(Format::Line))).pretty(w, 0, 0)
    };
    assert_eq!(list(120), "[1, 2, 3]");
    assert_eq!(list(5), "[1,\n 2,\n 3]");
}

#[test]
fn a_fill_group_breaks_only_where_needed() {
    let items = vec![t("1"), t("2"), t("3")];
    let f = Format::bracket_fill(
        "[",
        Format::join_sep(items, &t(",").append(Format::Line)),
        "]",
    );
    assert_eq!(f.pretty(7, 0, 0), "[1, 2,\n 3]");
}

#[test]
fn a_text_with_a_newline_breaks_the_line_with_the_indentation() {
    let f = Format::nest(3, t("ab\ncd"));
    assert_eq!(f.pretty(DEF_WIDTH, 0, 0), "ab\n   cd");
    // A hard newline inside a group stops it from being flattened.
    let g = Format::group(t("x").append(Format::Line).append(t("y\nz")));
    assert_eq!(g.pretty(DEF_WIDTH, 0, 0), "x\ny\nz");
}

#[test]
fn the_column_shortens_the_first_line() {
    let f = Format::group(t("aaa").append(Format::Line).append(t("bbb")));
    assert_eq!(f.pretty(8, 0, 0), "aaa bbb");
    assert_eq!(f.pretty(8, 0, 2), "aaa\nbbb");
}

#[test]
fn strings_are_quoted_as_lean_s_repr() {
    assert_eq!(string_quote(""), "\"\"");
    assert_eq!(string_quote("a\"b\\c\nd\te'"), "\"a\\\"b\\\\c\\nd\\te'\"");
    assert_eq!(string_quote("\u{1}\u{7f}\u{80}λ"), "\"\\x01\\x7f\u{80}λ\"");
    assert_eq!(char_quote_core('\'', false), "\\'");
    assert_eq!(char_quote_core('\'', true), "'");
}

#[test]
fn syntax_prints_as_formatstx() {
    let atom = Syntax::atom(SourceInfo::None, "(");
    let ident = Syntax::ident(SourceInfo::None, "x", Name::mk_simple("x"), Vec::new());
    let node = Syntax::node(
        SourceInfo::None,
        Name::from_parts(&["Lean", "Parser", "Term", "paren"]),
        vec![atom.clone(), ident.clone(), Syntax::Missing],
    );
    let null = Syntax::node(SourceInfo::None, Name::mk_simple("null"), vec![ident, node]);
    assert_eq!(
        syntax_to_string(&null),
        "[`x (Term.paren \"(\" `x <missing>)]"
    );
    assert_eq!(syntax_array_to_string(&[]), "#[]");
    assert_eq!(
        syntax_array_to_string(&[atom, Syntax::Missing]),
        "#[\"(\", <missing>]"
    );
    let escaped = Syntax::ident(
        SourceInfo::None,
        "«a b»",
        Name::mk_simple("a b"),
        Vec::new(),
    );
    assert_eq!(syntax_to_string(&escaped), "`«a b»");
}
