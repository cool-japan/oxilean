//! **The cases of the command fixtures recorded from real Lean** (`tests/fixtures/command/*_cases.out`):
//! their decoding (the lines `H`, `N`, `C`, `P`, `K`, `E` printed by the `#w42` driver of the
//! fixture files) and the inlining of the references a description makes to constants (Lean's
//! recorded descriptions are the evaluated values, in which a referenced `ParserDescr` constant
//! is its own tree; this crate's descriptions keep a `ref`).

#![allow(dead_code)]

use crate::common::{decode_hex, decode_name};
use oxilean_syntax::grammar::{ConstDef, ConstSource, DescrTree, Grammar};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::{SourceInfo, Syntax};

/// Decodes one tree of the pre-order encoding of `tests/fixtures/syntax_fixture.lean` (source
/// information is not needed here and is dropped).
pub fn decode_tree<'a>(items: &mut impl Iterator<Item = &'a str>) -> Syntax {
    let item = items.next().expect("a tree item");
    let (tag, rest) = item.split_at(1);
    let fields: Vec<&str> = rest.split(':').collect();
    match tag {
        "M" => Syntax::Missing,
        "N" => {
            let count: usize = fields[2].parse().expect("a number of children");
            let args = (0..count).map(|_| decode_tree(items)).collect();
            Syntax::node(SourceInfo::None, decode_name(fields[1]), args)
        }
        "A" => Syntax::atom(SourceInfo::None, &decode_hex(fields[1])),
        "I" => Syntax::ident(
            SourceInfo::None,
            &decode_hex(fields[1]),
            decode_name(fields[2]),
            Vec::new(),
        ),
        other => panic!("unknown tree item {other:?}"),
    }
}

/// One case of a fixture.
#[derive(Default)]
pub struct Case {
    /// The identifier of the case.
    pub id: String,
    /// The current namespace.
    pub ns: Name,
    /// The command as Lean parsed it.
    pub tree: Option<Syntax>,
    /// Declaration, trailing, description.
    pub parsers: Vec<(Name, bool, DescrTree)>,
    /// Declaration, category.
    pub cats: Vec<(Name, Name)>,
    /// Number of errors Lean logged.
    pub errors: usize,
}

/// The main module and the cases of a recorded output.
pub fn parse_cases(text: &str) -> (Name, Vec<Case>) {
    let mut main_module = Name::anonymous();
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "H" => main_module = decode_name(f[1]),
            "N" => cases.push(Case {
                id: f[1].to_owned(),
                ns: decode_name(f[2]),
                ..Case::default()
            }),
            tag => {
                let case = cases.last_mut().expect("a case started by its N line");
                assert_eq!(case.id, f[1], "{line}");
                match tag {
                    "C" => {
                        let mut items = f[2].split(' ');
                        case.tree = Some(decode_tree(&mut items));
                        assert!(items.next().is_none(), "items left over: {line}");
                    }
                    "P" => case.parsers.push((
                        decode_name(f[2]),
                        f[3] == "1",
                        serde_json::from_str(f[4]).expect("a description in the dump's format"),
                    )),
                    "K" => case.cats.push((decode_name(f[2]), decode_name(f[3]))),
                    "E" => case.errors = f[2].parse().expect("an error count"),
                    other => panic!("unknown line {other:?}"),
                }
            }
        }
    }
    (main_module, cases)
}

/// The description with every `ref` replaced by the referenced constant's own description
/// (`base`'s constants, then `own`'s), as Lean's evaluation of the constant gives.
pub fn inline_refs(
    tree: &DescrTree,
    base: &Grammar,
    own: &dyn Fn(&Name) -> Option<DescrTree>,
) -> DescrTree {
    let go = |t: &DescrTree| Box::new(inline_refs(t, base, own));
    match tree {
        DescrTree::Ref { decl } => {
            let found = own(decl).or_else(|| match base.const_def(decl) {
                Some(ConstDef::Descr { tree, .. }) => Some((*tree).clone()),
                _ => None,
            });
            match found {
                Some(t) => inline_refs(&t, base, own),
                None => tree.clone(),
            }
        }
        DescrTree::Unary { alias, p } => DescrTree::Unary {
            alias: alias.clone(),
            p: go(p),
        },
        DescrTree::Binary { alias, p, q } => DescrTree::Binary {
            alias: alias.clone(),
            p: go(p),
            q: go(q),
        },
        DescrTree::Node { kind, prec, p } => DescrTree::Node {
            kind: kind.clone(),
            prec: *prec,
            p: go(p),
        },
        DescrTree::TrailingNode {
            kind,
            prec,
            lhs_prec,
            p,
        } => DescrTree::TrailingNode {
            kind: kind.clone(),
            prec: *prec,
            lhs_prec: *lhs_prec,
            p: go(p),
        },
        DescrTree::NodeWithAntiquot { name, kind, p } => DescrTree::NodeWithAntiquot {
            name: name.clone(),
            kind: kind.clone(),
            p: go(p),
        },
        DescrTree::SepBy {
            p,
            sep,
            psep,
            allow_trailing_sep,
        } => DescrTree::SepBy {
            p: go(p),
            sep: sep.clone(),
            psep: go(psep),
            allow_trailing_sep: *allow_trailing_sep,
        },
        DescrTree::SepBy1 {
            p,
            sep,
            psep,
            allow_trailing_sep,
        } => DescrTree::SepBy1 {
            p: go(p),
            sep: sep.clone(),
            psep: go(psep),
            allow_trailing_sep: *allow_trailing_sep,
        },
        other => other.clone(),
    }
}
