//! Unit tests of `canon`: one small tree for every rule of the format, both directions.

use super::*;
use crate::name::Name;
use crate::syntax::{kinds, BytePos, SourceInfo, Span, Syntax};

fn kind(text: &str) -> Name {
    Name::from_display(text).expect("test kinds are names")
}

fn node(k: &str, args: Vec<Syntax>) -> Syntax {
    Syntax::mk_node(kind(k), args)
}

fn ident(raw: &str) -> Syntax {
    let val = crate::token::ident::identifier_name(raw).expect("test identifiers are identifiers");
    Syntax::ident(SourceInfo::None, raw, val, Vec::new())
}

fn atom(text: &str) -> Syntax {
    Syntax::mk_atom(text)
}

/// Reads `text` (no doubts allowed), checks that the tree equals `expected` and that printing
/// it gives `text` again.
fn both_ways(text: &str, expected: &Syntax) {
    let read = read_tree(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
    assert!(read.doubts.is_empty(), "{text:?}: doubts {:?}", read.doubts);
    assert!(
        read.syntax.struct_eq(expected),
        "{text:?}: read {:?}, expected {:?}",
        read.syntax,
        expected
    );
    assert_eq!(print(expected), text, "printing {expected:?}");
    assert_eq!(print(&read.syntax), text, "printing what was read");
}

fn read_error(text: &str) -> CanonErrorKind {
    match read_tree(text) {
        Ok(read) => panic!("{text:?} was read as {:?}", read.syntax),
        Err(error) => error.kind,
    }
}

#[test]
fn missing() {
    both_ways("<missing>", &Syntax::Missing);
    both_ways(
        "[<missing> a]",
        &Syntax::mk_null_node(vec![Syntax::Missing, ident("a")]),
    );
}

#[test]
fn atoms_escape_only_backslash_and_quote() {
    both_ways("\"def\"", &atom("def"));
    both_ways("\"\"", &atom(""));
    both_ways("\"a\\\\b\"", &atom("a\\b"));
    both_ways("\"say \\\"hi\\\"\"", &atom("say \"hi\""));
    // Newlines, tabs and other characters stay literal (not `String.quote`).
    both_ways("\"/-- doc\n\tline ₂ -/\"", &atom("/-- doc\n\tline ₂ -/"));
    // Brackets, parentheses, guillemets and spaces inside an atom are text.
    both_ways("\"( [ « ) ] »\"", &atom("( [ « ) ] »"));
}

#[test]
fn identifiers_are_raw_text() {
    both_ways("x", &ident("x"));
    both_ways("Nat.succ_le", &ident("Nat.succ_le"));
    both_ways("«a b».c", &ident("«a b».c"));
    both_ways("«term_[_]»", &ident("«term_[_]»"));
    both_ways("α₁.h'.ok?.go!", &ident("α₁.h'.ok?.go!"));
    // The raw text is kept even where `toString` of the value would differ.
    let read = read_tree("«foo».«bar»").expect("an identifier");
    let Syntax::Ident(id) = &read.syntax else {
        panic!("not an identifier: {:?}", read.syntax)
    };
    assert_eq!(&*id.raw_val, "«foo».«bar»");
    assert_eq!(id.val, Name::from_parts(&["foo", "bar"]));
    assert_eq!(id.val.to_string(), "foo.bar");
}

#[test]
fn identifier_with_empty_raw_text_prints_its_value() {
    let val = Name::from_parts(&["a", "b c"]);
    let id = Syntax::ident(SourceInfo::None, "", val, Vec::new());
    assert_eq!(print(&id), "a.«b c»");
    let anon = Syntax::ident(SourceInfo::None, "", Name::anonymous(), Vec::new());
    assert_eq!(print(&anon), "[anonymous]");
}

#[test]
fn null_nodes() {
    both_ways("[]", &Syntax::mk_null_node(Vec::new()));
    both_ways("[a]", &Syntax::mk_null_node(vec![ident("a")]));
    both_ways(
        "[a \",\" b]",
        &Syntax::mk_null_node(vec![ident("a"), atom(","), ident("b")]),
    );
    both_ways(
        "[[] [[]]]",
        &Syntax::mk_null_node(vec![
            Syntax::mk_null_node(Vec::new()),
            Syntax::mk_null_node(vec![Syntax::mk_null_node(Vec::new())]),
        ]),
    );
}

#[test]
fn nodes() {
    both_ways(
        "(Lean.Parser.Term.hole)",
        &node("Lean.Parser.Term.hole", Vec::new()),
    );
    both_ways(
        "(Lean.Parser.Term.app f [x y])",
        &node(
            "Lean.Parser.Term.app",
            vec![
                ident("f"),
                Syntax::mk_null_node(vec![ident("x"), ident("y")]),
            ],
        ),
    );
    both_ways(
        "(num \"2\")",
        &Syntax::mk_lit(kinds::num_lit().clone(), "2", SourceInfo::None),
    );
    both_ways(
        "(choice (a) (b []))",
        &node(
            "choice",
            vec![
                node("a", Vec::new()),
                node("b", vec![Syntax::mk_null_node(Vec::new())]),
            ],
        ),
    );
}

#[test]
fn escaped_kinds_are_structured_names() {
    let text = "(«term_+_» a \"+\" b)";
    let tree = node("«term_+_»", vec![ident("a"), atom("+"), ident("b")]);
    both_ways(text, &tree);
    let read = read_tree(text).expect("a tree");
    let Syntax::Node(n) = &read.syntax else {
        panic!("not a node")
    };
    // One component `term_+_`, not the text with its guillemets.
    assert_eq!(n.kind, Name::mk_simple("term_+_"));
    // A kind with brackets, spaces and quotes inside the escape, and one with a dot inside.
    both_ways(
        "(Mathlib.«term[_|_]» \"[\")",
        &node("Mathlib.«term[_|_]»", vec![atom("[")]),
    );
    both_ways("(«a.b c».d)", &node("«a.b c».d", Vec::new()));
    let read = read_tree("(«a.b c».d)").expect("a tree");
    assert_eq!(
        read.syntax.get_kind(),
        Name::from_parts(&["a.b c", "d"]),
        "a dot inside an escape is part of the component"
    );
    // Pseudo-syntax kinds of the antiquotation machinery.
    both_ways("(token.«,» \",\")", &node("token.«,»", vec![atom(",")]));
}

#[test]
fn hygiene_info_holds_the_empty_identifier() {
    let text = "(Lean.Parser.Term.paren (hygieneInfo [anonymous]) \"(\" x \")\")";
    let read = read_tree(text).expect("a tree");
    let hyg = read.syntax.get_arg(0);
    assert!(hyg.is_of_kind(kinds::hygiene_info()));
    let Syntax::Ident(id) = hyg.get_arg(0) else {
        panic!("the child of hygieneInfo is not an identifier: {hyg:?}")
    };
    assert_eq!(&*id.raw_val, "");
    assert!(id.val.is_anonymous());
    assert_eq!(print(&read.syntax), text);
}

#[test]
fn anonymous_in_brackets_elsewhere_is_a_null_node() {
    for text in [
        "(Lean.Parser.Term.matchAlt \"|\" [[anonymous]] \"=>\" anonymous)",
        "(app [anonymous])",
        "[anonymous]",
    ] {
        let read = read_tree(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        assert_eq!(print(&read.syntax), text);
        let mut found = 0;
        for sub in read.syntax.top_down(false) {
            if sub.matches_null(1) {
                if let Syntax::Ident(id) = sub.get_arg(0) {
                    assert_eq!(&*id.raw_val, "anonymous");
                    assert_eq!(id.val, Name::mk_simple("anonymous"));
                    found += 1;
                }
            }
            if let Syntax::Ident(id) = sub {
                assert!(!id.raw_val.is_empty(), "{text:?}: empty identifier read");
            }
        }
        assert_eq!(found, 1, "{text:?}");
    }
    // Inside hygieneInfo, a null node with another identifier stays a null node.
    let read = read_tree("(hygieneInfo [anonymous.x])").expect("a tree");
    assert!(read.syntax.get_arg(0).matches_null(1));
}

#[test]
fn null_kind_is_never_written_in_parentheses() {
    assert_eq!(read_error("(null a)"), CanonErrorKind::NullKindInParens);
    assert_eq!(print(&Syntax::mk_null_node(vec![ident("a")])), "[a]");
}

#[test]
fn malformed_texts_are_rejected() {
    assert_eq!(read_error(""), CanonErrorKind::UnexpectedEnd);
    assert_eq!(read_error("(a"), CanonErrorKind::UnexpectedEnd);
    assert_eq!(read_error("[a"), CanonErrorKind::UnexpectedEnd);
    assert_eq!(read_error("(a b"), CanonErrorKind::UnexpectedEnd);
    assert_eq!(read_error("(a b]"), CanonErrorKind::UnexpectedChar(']'));
    assert_eq!(read_error("[a)"), CanonErrorKind::UnexpectedChar(')'));
    assert_eq!(read_error("(a  b)"), CanonErrorKind::UnexpectedChar(' '));
    assert_eq!(read_error("[ a]"), CanonErrorKind::UnexpectedChar(' '));
    assert_eq!(read_error("[a ]"), CanonErrorKind::UnexpectedChar(']'));
    assert_eq!(read_error("( a)"), CanonErrorKind::MissingKind);
    assert_eq!(read_error("()"), CanonErrorKind::MissingKind);
    assert_eq!(read_error("a b"), CanonErrorKind::TrailingText);
    assert_eq!(read_error("(a) "), CanonErrorKind::TrailingText);
    assert_eq!(read_error(")"), CanonErrorKind::UnexpectedChar(')'));
    assert_eq!(read_error("\"abc"), CanonErrorKind::UnterminatedAtom);
    assert_eq!(read_error("\"a\\nb\""), CanonErrorKind::BadAtomEscape);
    assert_eq!(read_error("\"a\\"), CanonErrorKind::BadAtomEscape);
    assert_eq!(read_error("(«a b c)"), CanonErrorKind::UnterminatedEscape);
    // Not `<missing>`: a name text that is no identifier, read as such and reported.
    let read = read_tree("<missing").expect("a name text");
    assert_eq!(read.doubts[0].doubt, NameDoubt::NotIdentifierText);
    assert!(matches!(
        read_error("(a.99999999999999999999)"),
        CanonErrorKind::Name(_)
    ));
    let error = read_tree("(a  b)").expect_err("double space");
    assert_eq!(error.offset, 3);
    assert!(error.to_string().contains("byte 3"));
}

#[test]
fn identifier_grammar() {
    let cases: &[(&str, Option<&[&str]>)] = &[
        ("a", Some(&["a"])),
        ("a.b", Some(&["a", "b"])),
        ("«a.b».c", Some(&["a.b", "c"])),
        ("x.«»", Some(&["x", ""])),
        ("«»", Some(&[""])),
        ("«(»", Some(&["("])),
        ("αβ.x₁", Some(&["αβ", "x₁"])),
        ("h?.a!.b'", Some(&["h?", "a!", "b'"])),
        ("_root_.x", Some(&["_root_", "x"])),
        ("a.", None),
        (".a", None),
        ("a..b", None),
        ("1a", None),
        ("a.1", None),
        ("«a", None),
        ("«a»b", None),
        ("a b", None),
        ("a-b", None),
        ("", None),
    ];
    for (text, expected) in cases {
        let got = crate::token::ident::identifier_name(text);
        let expected = expected.map(Name::from_parts);
        assert_eq!(got, expected, "identifier text {text:?}");
    }
}

#[test]
fn identifier_text_outside_the_grammar_is_doubtful() {
    let read = read_tree("(proj x.1)").expect("a tree");
    assert_eq!(read.doubts.len(), 1);
    let doubt = &read.doubts[0];
    assert_eq!(doubt.doubt, NameDoubt::NotIdentifierText);
    assert_eq!(
        (doubt.offset, doubt.text.as_str(), doubt.is_kind),
        (6, "x.1", false)
    );
    // The value is the Display reading, and the raw text is kept.
    let Syntax::Ident(id) = read.syntax.get_arg(0) else {
        panic!("not an identifier")
    };
    assert_eq!(id.val, Name::mk_num(&Name::mk_simple("x"), 1));
    assert_eq!(print(&read.syntax), "(proj x.1)");
    assert_eq!(
        read_tree_strict("(proj x.1)").expect_err("strict").kind,
        CanonErrorKind::DoubtfulName(NameDoubt::NotIdentifierText)
    );
}

#[test]
fn kind_doubts() {
    // Certain: printed with escaping, no `»` in a component; or one component.
    for text in [
        "Lean.Parser.Term.app",
        "«term_+_»",
        "a.«b.c»",
        "#x",
        "_",
        "a»b",
        "x.0",
    ] {
        let reading = read_kind(text).expect("a name");
        assert_eq!(reading.doubt, None, "{text:?}");
        assert_eq!(reading.name.to_string(), text);
    }
    // Not the toString form: unnecessary guillemets.
    assert_eq!(
        read_kind("«a».b").expect("a name").doubt,
        Some(NameDoubt::NotDisplayForm)
    );
    // Printed without escaping: macro scopes, inaccessible names, pseudo-syntax roots.
    for text in ["a.b._@.M._hyg.3", "x.y✝", "#a.b", "?m.x", "a._inaccessible"] {
        assert_eq!(
            read_kind(text).expect("a name").doubt,
            Some(NameDoubt::PrintedWithoutEscaping),
            "{text:?}"
        );
    }
    // A component with `»` cannot be escaped.
    assert_eq!(
        read_kind("a.b»c").expect("a name").doubt,
        Some(NameDoubt::UnescapableComponent)
    );
    let read = read_tree("(a.b._@.M._hyg.3 x)").expect("a tree");
    assert_eq!(read.doubts.len(), 1);
    assert!(read.doubts[0].is_kind);
    assert_eq!(read.doubts[0].offset, 1);
    assert!(read_tree_strict("(a.b._@.M._hyg.3 x)").is_err());
    assert!(read_tree_strict("(a.b x)").is_ok());
}

#[test]
fn display_doubt_matches_the_ambiguity() {
    // Two different names with the same unescaped text: both are doubtful.
    let with_dot = Name::from_parts(&["#a.b", "c"]);
    let split = Name::from_parts(&["#a", "b", "c"]);
    assert_eq!(with_dot.to_string(), split.to_string());
    assert!(display_doubt(&with_dot).is_some());
    assert!(display_doubt(&split).is_some());
    let unescapable = Name::from_parts(&["x.y»", "z"]);
    let split = Name::from_parts(&["x", "y»", "z"]);
    assert_eq!(unescapable.to_string(), split.to_string());
    assert!(display_doubt(&unescapable).is_some());
    assert!(display_doubt(&split).is_some());
    assert!(Name::from_parts(&["a", "b"]).escaping_applies());
    assert!(!Name::mk_simple("_").escaping_applies());
}

#[test]
fn reader_shares_kind_names() {
    let mut reader = Reader::new(&LeanNames);
    let a = reader.read("(k.a x)").expect("a tree").syntax;
    let b = reader.read("(k.a y)").expect("a tree").syntax;
    let (Syntax::Node(na), Syntax::Node(nb)) = (&a, &b) else {
        panic!("not nodes")
    };
    assert!(na.kind.ptr_eq(&nb.kind));
    assert!(format!("{reader:?}").contains("kinds: 1"));
}

fn original(pos: usize, end: usize) -> SourceInfo {
    SourceInfo::Original {
        leading: Span::default(),
        pos: BytePos::new(pos),
        trailing: Span {
            start: BytePos::new(end),
            stop: BytePos::new(end),
        },
        end_pos: BytePos::new(end),
    }
}

#[test]
fn source_information_is_not_printed() {
    let with_info = Syntax::node(
        original(0, 3),
        kind("k"),
        vec![
            Syntax::atom(original(0, 1), "("),
            Syntax::ident(original(1, 2), "x", Name::mk_simple("x"), Vec::new()),
        ],
    );
    let without = node("k", vec![atom("("), ident("x")]);
    assert_eq!(print(&with_info), print(&without));
    let read = read_tree(&print(&with_info)).expect("a tree");
    assert!(read.syntax.struct_eq(&with_info));
    assert!(!read.syntax.eq_with_info(&with_info));
    assert!(read.syntax.eq_with_info(&without));
}

#[test]
fn body_elision_as_in_the_first_dump() {
    let value = node(
        "Lean.Parser.Command.declValSimple",
        vec![
            Syntax::atom(original(10, 12), ":="),
            Syntax::ident(original(13, 14), "x", Name::mk_simple("x"), Vec::new()),
        ],
    );
    let by = node(
        "Lean.Parser.Term.byTactic",
        vec![Syntax::atom(original(20, 22), "by")],
    );
    let no_pos = node("Lean.Parser.Term.byTactic", vec![atom("by")]);
    let tree = node("cmd", vec![value.clone(), by.clone(), no_pos.clone()]);
    assert_eq!(
        print_with(&tree, PrintOptions::ELIDED),
        "(cmd (BODY 10 14) (BY 20 22) (BY ? ?))"
    );
    assert_eq!(
        print_with(
            &tree,
            PrintOptions {
                elide_body: true,
                elide_by: false
            }
        ),
        "(cmd (BODY 10 14) (Lean.Parser.Term.byTactic \"by\") (Lean.Parser.Term.byTactic \"by\"))"
    );
    assert_eq!(print_with(&tree, PrintOptions::FULL), print(&tree));
    // Nothing inside a quotation is elided (`isQuotKind`: the last component contains `quot`,
    // compared in lower case).
    let quoted = node("Lean.Parser.Term.Quot", vec![value, node("x", vec![by])]);
    assert_eq!(
        print_with(&quoted, PrintOptions::ELIDED),
        "(Lean.Parser.Term.Quot (Lean.Parser.Command.declValSimple \":=\" x) (x (Lean.Parser.Term.byTactic \"by\")))"
    );
    assert!(is_quot_kind(&kind("Lean.Parser.Tactic.quotSeq")));
    assert!(is_quot_kind(&kind("antiQUOTe")));
    assert!(!is_quot_kind(&kind("quot.x")));
    assert!(!is_quot_kind(&Name::mk_num(&kind("quot"), 1)));
}

#[test]
fn deep_trees_do_not_use_the_call_stack() {
    let depth = 200_000;
    let mut text = String::new();
    for _ in 0..depth {
        text.push_str("(k ");
    }
    text.push('x');
    for _ in 0..depth {
        text.push(')');
    }
    let read = read_tree(&text).expect("a deep tree");
    assert_eq!(print(&read.syntax), text);
    // Dropping the tree is recursive in `Syntax` (not this module's code); take it apart here.
    let mut current = read.syntax;
    while let Syntax::Node(n) = current {
        current = match std::sync::Arc::try_unwrap(n) {
            Ok(mut owned) => owned.args.pop().unwrap_or_default(),
            Err(_) => break,
        };
    }
}
