//! Gates 2 and 4 of the `canon` track on trees of our own (the gold-dump versions are in
//! `canon_gold.rs`).
//!
//! Gate 2 checks the names the reader builds: for every kind text, `Name.toString` of the name
//! read is the text; for every identifier text, the value is the one Lean's identifier grammar
//! gives (see `support::ident_passes`). Gate 4 shows that this gate catches a reader that keeps
//! names as opaque strings, which a byte-for-byte round trip does not.

#[path = "canon/support.rs"]
mod support;

use oxilean_syntax::canon::{print, LeanNames, Reader};
use support::{ident_passes, kind_passes, print_opaque, OpaqueNames, Recording};

/// Trees written for this test: dotted and escaped kinds, dotted and escaped identifiers, the
/// empty identifier, null nodes, atoms with escapes.
const TREES: &[&str] = &[
    "(Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] [] []) \
     (Lean.Parser.Command.theorem \"theorem\" (Lean.Parser.Command.declId foo.bar_baz []) \
     (Lean.Parser.Command.declSig [] (Lean.Parser.Term.typeSpec \":\" («term_+_» a \"+\" b)))))",
    "(Lean.Parser.Term.paren (hygieneInfo [anonymous]) \"(\" (Lean.Parser.Term.app f [x.«y z»]) \")\")",
    "(Lean.Parser.Term.matchAlt \"|\" [[anonymous]] \"=>\" anonymous)",
    "(Mathlib.«term[_|_]» \"[\" α₁.h' \"|\" (num \"2\") \"]\")",
    "(token.«,» \",\")",
    "(str \"\\\"a\\\\b\\\"\")",
    "(Lean.Parser.Module.header [] [] [(Lean.Parser.Module.import [] [] \"import\" [] Init.Data.«List»)])",
];

#[test]
fn opaque_names_round_trip_but_fail_the_name_gate() {
    let opaque_source = OpaqueNames;
    let opaque = Recording::new(&opaque_source);
    let lean_source = LeanNames;
    let lean = Recording::new(&lean_source);
    let mut opaque_reader = Reader::new(&opaque);
    let mut lean_reader = Reader::new(&lean);
    let mut exposed_by_escaping_printer = 0;
    for text in TREES {
        let tree = lean_reader
            .read(text)
            .expect("our trees are canonical")
            .syntax;
        assert_eq!(print(&tree), *text, "round trip with structured names");
        let opaque_tree = opaque_reader.read(text).expect("the same text").syntax;
        // The wrong pair passes the round trip ...
        assert_eq!(
            print_opaque(&opaque_tree),
            *text,
            "round trip with opaque names"
        );
        // ... and the escaping printer exposes it only on some trees: a single component that
        // contains `»` (`Mathlib.«term[_|_]»` or `token.«,»` read as one string) is printed
        // unescaped by `Name.toString`, and a tree whose kinds have one plain component (`str`)
        // looks the same.
        if print(&opaque_tree) != *text {
            exposed_by_escaping_printer += 1;
        }
    }
    assert_eq!(exposed_by_escaping_printer, TREES.len() - 3);
    // Gate 2 on what each reader built.
    let kinds_failing = |rec: &Recording<'_>| {
        rec.kinds
            .borrow()
            .iter()
            .filter(|(text, reading)| !kind_passes(text, reading))
            .count()
    };
    let idents_failing = |rec: &Recording<'_>| {
        rec.idents
            .borrow()
            .iter()
            .filter(|(text, reading)| !ident_passes(text, reading))
            .count()
    };
    assert_eq!(kinds_failing(&lean), 0);
    assert_eq!(idents_failing(&lean), 0);
    assert_eq!(lean.kinds.borrow().len(), 17);
    assert_eq!(lean.idents.borrow().len(), 8);
    // The opaque reader fails gate 2 on the 14 kinds with a dot or guillemets and on the 4
    // dotted identifiers. (On 3 of these kinds, `«term_+_»`, `token.«,»` and
    // `Mathlib.«term[_|_]»`, the one-component name prints as the text, since Lean's `toString`
    // cannot escape a component containing `»`; the gate catches them through the reading.)
    assert_eq!(kinds_failing(&opaque), 14);
    assert_eq!(idents_failing(&opaque), 4);
    // Kinds of one component without escaping are the same either way.
    let opaque_kinds = opaque.kinds.borrow();
    for simple in ["num", "str", "hygieneInfo"] {
        assert!(kind_passes(simple, &opaque_kinds[simple]), "{simple}");
    }
    for structured in ["«term_+_»", "token.«,»", "Lean.Parser.Term.app"] {
        assert!(
            !kind_passes(structured, &opaque_kinds[structured]),
            "{structured}"
        );
    }
}

#[test]
fn identifiers_with_guillemets_keep_raw_text_and_structured_value() {
    let lean_source = LeanNames;
    let lean = Recording::new(&lean_source);
    let mut reader = Reader::new(&lean);
    let text = "(k «a.b».c «x» y.«z»)";
    let tree = reader.read(text).expect("a tree").syntax;
    assert_eq!(print(&tree), text);
    let idents = lean.idents.borrow();
    for (raw, display) in [("«a.b».c", "«a.b».c"), ("«x»", "x"), ("y.«z»", "y.z")] {
        let reading = &idents[raw];
        assert!(ident_passes(raw, reading), "{raw}");
        assert_eq!(reading.val.to_string(), display, "{raw}");
    }
}
