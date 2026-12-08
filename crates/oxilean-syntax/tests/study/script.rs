//! Mathlib's script parsers (super- and subscripts) parse a *mapped* copy of the source and
//! align the result with it: their atoms hold mapped text that is not in the source (`(num "2")`
//! for `²`). Which node kinds come from such a parser is read from the grammar dump, not named:
//! the `name` arguments of a `def` record whose body applies a constant to a `mapping`
//! argument. Shared by `tests/gold_leaves.rs` (gate 3) and `tests/study_mathlib.rs` (class C).

#![allow(dead_code)]

use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;
use std::collections::BTreeSet;

/// The node kinds produced by parsers that parse a mapped copy of the source: the `name`
/// arguments of the `def` records whose body applies something to a `mapping` argument.
pub fn script_kinds(dump_texts: &[&str]) -> BTreeSet<Name> {
    fn walk(v: &serde_json::Value, out: &mut BTreeSet<Name>) {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::Array(args)) = map.get("args") {
                    let mapped = args
                        .iter()
                        .any(|a| a.get("t").and_then(|t| t.as_str()) == Some("mapping"));
                    if mapped {
                        for a in args {
                            if a.get("t").and_then(|t| t.as_str()) == Some("name") {
                                if let Some(kind) = a.get("v").and_then(|k| k.as_str()) {
                                    out.insert(Name::from_display(kind).expect("a kind name"));
                                }
                            }
                        }
                    }
                }
                map.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(l) => l.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    for text in dump_texts {
        for line in text.lines().filter(|l| l.contains("\"mapping\"")) {
            let v: serde_json::Value = serde_json::from_str(line).expect("a dump record");
            if v.get("type").and_then(|t| t.as_str()) == Some("def") {
                if let Some(body) = v.get("body") {
                    walk(body, &mut out);
                }
            }
        }
    }
    out
}

/// What lies below the script nodes of a tree: non-empty atoms, identifiers whose raw text is
/// not their value's text.
#[derive(Default)]
pub struct Below {
    pub atoms: usize,
    pub idents: usize,
}

pub fn below_script(stx: &Syntax, kinds: &BTreeSet<Name>, inside: bool, out: &mut Below) {
    match stx {
        Syntax::Node(n) => {
            // An antiquotation (`mkAntiquot`: kind `<k>.antiquot`, …) is read from the source by
            // the antiquotation parser, not from the mapped copy.
            let antiquot = n.kind.last_str() == Some("antiquot");
            let inside = !antiquot && (inside || kinds.contains(&n.kind));
            n.args
                .iter()
                .for_each(|a| below_script(a, kinds, inside, out));
        }
        Syntax::Atom(a) if inside && !a.val.is_empty() => out.atoms += 1,
        Syntax::Ident(i) if inside && *i.raw_val != *i.val.to_string() => out.idents += 1,
        _ => {}
    }
}
