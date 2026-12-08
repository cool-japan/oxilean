//! Unit tests of the `syntax` module.

use super::*;
use crate::name::Name;

fn pos(i: usize) -> BytePos {
    BytePos::new(i)
}

/// A token `start .. stop` followed by trailing whitespace up to `trail`.
fn tok(start: usize, stop: usize, trail: usize) -> SourceInfo {
    SourceInfo::original_token(pos(start), pos(stop), pos(trail))
}

fn kind(text: &str) -> Name {
    Name::dotted(text)
}

/// The tree of `f x  + 1` (source "f x  + 1\n"): `(add (app f [x]) "+" (num "1"))`.
fn sample() -> (Syntax, &'static str) {
    let source = "f x  + 1\n";
    let f = Syntax::ident(tok(0, 1, 2), "f", kind("f"), Vec::new());
    let x = Syntax::ident(tok(2, 3, 5), "x", kind("x"), Vec::new());
    let app = Syntax::mk_node(kind("app"), vec![f, Syntax::mk_null_node(vec![x])]);
    let plus = Syntax::atom(tok(5, 6, 7), "+");
    let one = Syntax::mk_lit(kinds::num_lit().clone(), "1", tok(7, 8, 9));
    (Syntax::mk_node(kind("add"), vec![app, plus, one]), source)
}

#[test]
fn kinds_and_pseudo_kinds() {
    let (tree, _) = sample();
    assert!(tree.is_of_kind(&kind("add")));
    assert_eq!(tree.get_kind(), kind("add"));
    assert!(tree.get_arg(1).is_of_kind(&Name::mk_simple("+")));
    assert_eq!(tree.get_arg(1).get_kind(), Name::mk_simple("+"));
    assert!(tree.get_arg(0).get_arg(0).is_of_kind(kinds::ident()));
    assert!(Syntax::Missing.is_of_kind(kinds::missing()));
    assert_eq!(Syntax::Missing.get_kind().to_string(), "missing");
    assert!(tree.get_arg(0).get_arg(1).is_of_kind(kinds::null()));
    assert_eq!(kinds::hygiene_info().to_string(), "hygieneInfo");
    assert_eq!(tree.set_kind(kind("sub")).get_kind(), kind("sub"));
}

#[test]
fn arguments() {
    let (tree, _) = sample();
    assert_eq!(tree.get_num_args(), 3);
    assert!(tree.get_arg(7).is_missing());
    assert!(tree.get_arg(1).get_arg(0).is_missing());
    assert_eq!(tree.get_arg(1).get_args().len(), 0);
    assert_eq!(tree.get_arg(0).get_arg(0).get_id(), &kind("f"));
    assert!(tree.get_id().is_anonymous());
    assert_eq!(tree.get_arg(2).is_lit(kinds::num_lit()), Some("1"));
    assert!(tree.get_arg(2).matches_lit(kinds::num_lit(), "1"));
    assert_eq!(tree.get_arg(1).get_atom_val(), "+");
    assert!(tree.get_arg(1).is_token(" + "));
    let changed = tree.set_arg(1, Syntax::mk_atom("-"));
    assert_eq!(changed.get_arg(1).get_atom_val(), "-");
    assert!(tree.set_arg(9, Syntax::Missing).eq_with_info(&tree));
    assert!(tree.get_arg(0).get_arg(1).get_optional().is_some());
    assert!(Syntax::mk_null_node(Vec::new()).is_none() && Syntax::Missing.is_none());
    assert!(tree.get_arg(0).get_arg(1).matches_null(1));
    assert!(Syntax::mk_optional_node(None).is_none());
    let sep = Syntax::mk_sep(
        &[Syntax::mk_atom("a"), Syntax::mk_atom("b")],
        &Syntax::mk_atom(","),
    );
    assert_eq!(sep.get_num_args(), 3);
    assert_eq!(sep.get_arg(1).get_atom_val(), ",");
}

#[test]
fn positions() {
    let (tree, _) = sample();
    assert_eq!(tree.get_pos(false), Some(pos(0)));
    assert_eq!(tree.get_tail_pos(false), Some(pos(8)));
    assert_eq!(tree.get_arg(0).get_tail_pos(false), Some(pos(3)));
    assert_eq!(tree.get_range(false).map(SyntaxRange::bsize), Some(8));
    assert_eq!(tree.get_trailing_size(), 1);
    assert_eq!(
        tree.get_arg(0).get_trailing(),
        Some(Span::new(pos(3), pos(5)))
    );
    assert_eq!(tree.get_trailing_tail_pos(false), Some(pos(9)));
    assert_eq!(
        tree.get_substring(false, false),
        Some(Span::new(pos(0), pos(8)))
    );
    assert_eq!(
        tree.get_substring(true, true),
        Some(Span::new(pos(0), pos(9)))
    );
    assert_eq!(Syntax::Missing.get_pos(false), None);
    assert_eq!(Syntax::mk_null_node(Vec::new()).get_tail_pos(false), None);
    assert!(tree
        .get_head()
        .is_some_and(|head| head.get_id() == &kind("f")));
}

#[test]
fn synthetic_positions() {
    let non_canonical = SourceInfo::Synthetic {
        pos: pos(3),
        end_pos: pos(5),
        canonical: false,
    };
    let canonical = SourceInfo::Synthetic {
        pos: pos(3),
        end_pos: pos(5),
        canonical: true,
    };
    assert_eq!(non_canonical.get_pos(false), Some(pos(3)));
    assert_eq!(non_canonical.get_pos(true), None);
    assert_eq!(canonical.get_pos(true), Some(pos(3)));
    // A node with non-canonical information: `get_pos` stops at the node, `get_tail_pos`
    // searches the children.
    let inner = Syntax::atom(tok(10, 11, 11), "a");
    let node = Syntax::node(non_canonical, kind("k"), vec![inner.clone()]);
    assert_eq!(node.get_pos(true), None);
    assert_eq!(node.get_tail_pos(true), Some(pos(11)));
    assert_eq!(node.get_tail_pos(false), Some(pos(5)));
    assert_eq!(
        SourceInfo::from_ref(&inner, false),
        SourceInfo::Synthetic {
            pos: pos(10),
            end_pos: pos(11),
            canonical: false
        }
    );
    assert_eq!(
        SourceInfo::from_ref(&inner, true),
        SourceInfo::Synthetic {
            pos: pos(10),
            end_pos: pos(11),
            canonical: true
        }
    );
    assert_eq!(
        SourceInfo::from_ref(&Syntax::Missing, true),
        SourceInfo::None
    );
    let from = Syntax::mk_atom_from(&inner, "b", false);
    assert_eq!(
        from.get_range(false),
        Some(SyntaxRange {
            start: pos(10),
            stop: pos(11)
        })
    );
    assert_eq!(
        tok(1, 2, 4).non_canonical_synthetic(),
        SourceInfo::Synthetic {
            pos: pos(1),
            end_pos: pos(2),
            canonical: false
        }
    );
}

#[test]
fn head_and_tail_info_setters() {
    let (tree, _) = sample();
    let moved = tree.set_tail_info(tok(7, 8, 8));
    assert_eq!(moved.get_trailing_size(), 0);
    assert_eq!(
        tree.get_trailing_size(),
        1,
        "the original tree is unchanged"
    );
    assert_eq!(
        tree.unset_trailing().get_tail_info(),
        SourceInfo::Original {
            leading: Span::empty_at(pos(7)),
            pos: pos(7),
            trailing: Span::empty_at(pos(8)),
            end_pos: pos(8),
        }
    );
    let headed = tree.set_head_info(SourceInfo::None);
    assert_eq!(
        headed.get_arg(0).get_arg(0).get_info(),
        Some(SourceInfo::None)
    );
    assert_eq!(
        headed.get_pos(false),
        None,
        "the first leaf decides, even without a position"
    );
    // A tree without atoms or identifiers is returned unchanged.
    let empty = Syntax::mk_null_node(vec![Syntax::Missing]);
    assert!(empty.set_tail_info(tok(0, 1, 1)).eq_with_info(&empty));
    assert_eq!(
        tree.update_trailing(Span::new(pos(8), pos(8)))
            .get_trailing_size(),
        0
    );
    let copy = Syntax::mk_atom("z").copy_head_tail_info_from(&tree);
    assert_eq!(
        copy.get_info(),
        Some(tok(7, 8, 9)),
        "tail information is set last"
    );
    assert_eq!(
        tree.set_info(SourceInfo::None).get_arg(1).get_info(),
        Some(tok(5, 6, 7))
    );
}

#[test]
fn equalities() {
    let (tree, _) = sample();
    let shifted = tree.set_tail_info(tok(70, 80, 90));
    assert!(tree.struct_eq(&shifted));
    assert!(!tree.eq_with_info(&shifted));
    assert!(tree.eq_with_info(&tree.clone()));
    assert!(!tree.struct_eq(&tree.set_arg(1, Syntax::mk_atom("-"))));
    assert!(!Syntax::Missing.struct_eq(&Syntax::mk_null_node(Vec::new())));
    let a = Syntax::ident(SourceInfo::None, "a", kind("a"), Vec::new());
    let raw = Syntax::ident(SourceInfo::None, "«a»", kind("a"), Vec::new());
    assert!(!a.struct_eq(&raw), "the raw text is part of the comparison");
}

#[test]
fn reprint_and_update_leading() {
    let (tree, source) = sample();
    // Leading whitespace is empty after parsing, so every byte belongs to a token or a trailing.
    assert_eq!(tree.reprint(source).as_deref(), Some(source));
    // The trailing whitespace of the last token is cut at its newline.
    let updated = tree.update_leading(source);
    assert_eq!(updated.reprint(source).as_deref(), Some("f x  + 1"));
    // Trailing whitespace is cut at a newline and the rest becomes the next token's leading.
    let source2 = "a -- c\n  b";
    let a = Syntax::atom(tok(0, 1, 9), "a");
    let b = Syntax::atom(tok(9, 10, 10), "b");
    let tree2 = Syntax::mk_null_node(vec![a, b]);
    let updated2 = tree2.update_leading(source2);
    assert_eq!(
        updated2.get_arg(0).get_trailing(),
        Some(Span::new(pos(1), pos(6)))
    );
    assert_eq!(
        updated2.get_arg(1).get_info(),
        Some(SourceInfo::Original {
            leading: Span::new(pos(6), pos(9)),
            pos: pos(9),
            trailing: Span::new(pos(10), pos(10)),
            end_pos: pos(10),
        })
    );
    assert_eq!(updated2.reprint(source2).as_deref(), Some(source2));
    // A choice node prints its first alternative; alternatives must agree.
    let choice = Syntax::mk_node(kinds::choice().clone(), vec![tree.clone(), tree.clone()]);
    assert_eq!(choice.reprint(source).as_deref(), Some(source));
    let disagree = Syntax::mk_node(
        kinds::choice().clone(),
        vec![tree.clone(), Syntax::mk_atom("x")],
    );
    assert_eq!(disagree.reprint(source), None);
    assert_eq!(Syntax::mk_atom("x").reprint(""), Some(" x ".to_owned()));
}

#[test]
fn traversal_and_missing() {
    let (tree, _) = sample();
    let texts: Vec<String> = tree
        .top_down(false)
        .filter_map(|stx| match stx {
            Syntax::Atom(atom) => Some(atom.val.to_string()),
            Syntax::Ident(ident) => Some(ident.raw_val.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["f", "x", "+", "1"]);
    assert_eq!(tree.top_down(false).count(), 8);
    assert!(!tree.has_missing());
    assert!(tree.set_arg(2, Syntax::Missing).has_missing());
    let choice = Syntax::mk_node(
        kinds::choice().clone(),
        vec![Syntax::mk_atom("a"), Syntax::mk_atom("b")],
    );
    assert_eq!(choice.top_down(true).count(), 2);
    assert_eq!(choice.top_down(false).count(), 3);
}

#[test]
fn antiquotations() {
    let anti = Syntax::mk_node(
        kind("term.pseudo.antiquot"),
        vec![
            Syntax::mk_atom("$"),
            Syntax::mk_null_node(vec![Syntax::mk_atom("$")]),
            Syntax::mk_ident(kind("x")),
            Syntax::mk_null_node(Vec::new()),
        ],
    );
    assert!(anti.is_antiquot() && anti.is_antiquots() && anti.is_any_antiquot());
    assert_eq!(anti.antiquot_kind(), Some((kind("term"), true)));
    let plain = Syntax::mk_node(kind("ident.antiquot"), Vec::new());
    assert_eq!(plain.antiquot_kind(), Some((kind("ident"), false)));
    let choice = Syntax::mk_node(kinds::choice().clone(), vec![anti.clone(), plain.clone()]);
    assert!(choice.is_antiquots() && !choice.is_antiquot());
    assert_eq!(choice.antiquot_kinds().len(), 2);
    assert!(choice.get_canonical_antiquot().struct_eq(&anti));
    assert!(!Syntax::mk_node(kinds::choice().clone(), Vec::new()).is_antiquots());
    assert!(anti.is_escaped_antiquot());
    assert!(!anti.unescape_antiquot().is_escaped_antiquot());
    let splice = Syntax::mk_node(kind("term.antiquot_scope"), Vec::new());
    assert_eq!(splice.antiquot_splice_kind(), Some(&kind("term")));
    assert!(splice.is_antiquot_splice() && !splice.is_antiquot());
    let suffix = Syntax::mk_node(kind("term.antiquot_suffix_splice"), Vec::new());
    assert!(suffix.is_antiquot_suffix_splice());
    assert!(Syntax::mk_node(kind("token_antiquot"), Vec::new()).is_token_antiquot());
    assert!(Syntax::mk_node(kind("Lean.Parser.Term.quot"), Vec::new()).is_quot());
    assert!(Syntax::mk_node(kind("Lean.Parser.Term.dynamicQuot"), Vec::new()).is_quot());
    assert!(!plain.is_quot());
}

#[test]
fn identifiers() {
    let ident = Syntax::mk_ident(Name::mk_str(&kind("a"), "b c"));
    match &ident {
        Syntax::Ident(fields) => assert_eq!(&*fields.raw_val, "a.«b c»"),
        other => panic!("not an identifier: {other:?}"),
    }
    let scoped = crate::name::add_macro_scope(&kind("M"), &kind("x"), 1);
    assert!(Syntax::mk_ident(scoped).matches_ident(&kind("x")));
    assert!(!Syntax::mk_atom("x").matches_ident(&kind("x")));
}

#[test]
fn stack_operations() {
    let mut stack = SyntaxStack::empty();
    assert!(stack.is_empty() && stack.back().is_none());
    stack.pop();
    for text in ["a", "b", "c", "d"] {
        stack.push(Syntax::mk_atom(text));
    }
    assert_eq!(stack.size(), 4);
    assert_eq!(stack.back().map(Syntax::get_atom_val), Some("d"));
    assert_eq!(stack.get(1).map(Syntax::get_atom_val), Some("b"));
    assert!(stack.get(4).is_none());
    assert_eq!(stack.extract(1, 3).len(), 2);
    assert_eq!(stack.extract(3, 99).len(), 1);
    assert_eq!(stack.extract(5, 2).len(), 0);
    stack.mk_node(kind("k"), 1);
    assert_eq!(stack.size(), 2);
    assert_eq!(stack.back().map(Syntax::get_num_args), Some(3));
    stack.shrink(9);
    assert_eq!(stack.size(), 2, "shrink never grows");
    stack.extend([Syntax::mk_atom("e"), Syntax::mk_atom("f")]);
    assert_eq!(stack.as_slice().len(), 4);
    // The hidden prefix: sizes and indices are relative to the accessible part.
    stack.set_drop(3);
    assert_eq!(
        (stack.size(), stack.raw_size(), stack.drop_count()),
        (1, 4, 3)
    );
    assert_eq!(stack.get(0).map(Syntax::get_atom_val), Some("f"));
    stack.pop();
    stack.pop();
    assert_eq!(stack.raw_size(), 3, "hidden elements cannot be popped");
    assert!(stack.back().is_none());
    stack.mk_node(kind("empty"), 0);
    assert_eq!(stack.back().map(Syntax::get_num_args), Some(0));
    stack.shrink(0);
    assert_eq!(stack.raw_size(), 3);
    stack.set_drop(0);
    assert_eq!(stack.size(), 3);
}
