//! Unit tests of the iterative walks and the iterative `Debug` (step S0b).

use super::super::{BytePos, Preresolved, SourceInfo, Span, Syntax, SyntaxIdent};
use crate::name::Name;

fn orig(pos: usize, end: usize) -> SourceInfo {
    SourceInfo::Original {
        leading: Span::empty_at(BytePos::new(pos)),
        pos: BytePos::new(pos),
        trailing: Span::new(BytePos::new(end), BytePos::new(end + 1)),
        end_pos: BytePos::new(end),
    }
}

fn synth(pos: usize, end: usize) -> SourceInfo {
    SourceInfo::Synthetic {
        pos: BytePos::new(pos),
        end_pos: BytePos::new(end),
        canonical: true,
    }
}

fn kind(s: &str) -> Name {
    Name::dotted(s)
}

fn ident(info: SourceInfo, raw: &str, val: &str) -> Syntax {
    Syntax::ident(
        info,
        raw,
        Name::dotted(val),
        vec![
            Preresolved::Namespace(Name::dotted("N")),
            Preresolved::Decl(Name::dotted("N.d"), vec!["f".to_owned()]),
        ],
    )
}

/// `k₁[a, k₂(synthetic)[x, missing, c(none)], (empty k₃)]`.
fn sample() -> Syntax {
    Syntax::mk_node(
        kind("k1"),
        vec![
            Syntax::atom(orig(0, 1), "a"),
            Syntax::node(
                synth(2, 9),
                kind("k2"),
                vec![
                    ident(orig(2, 3), "x", "x"),
                    Syntax::Missing,
                    Syntax::atom(SourceInfo::None, "c"),
                ],
            ),
            Syntax::mk_node(kind("k3"), Vec::new()),
        ],
    )
}

/// A left-associated chain `depth` deep: `k[k[…[a]…, b], b]`.
fn chain(depth: usize) -> Syntax {
    let mut stx = Syntax::atom(orig(0, 1), "a");
    for i in 0..depth {
        stx = Syntax::mk_node(kind("k"), vec![stx, Syntax::atom(orig(i + 1, i + 2), "b")]);
    }
    stx
}

fn on_small_stack<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let handle = std::thread::Builder::new().stack_size(2 << 20).spawn(body);
    match handle.map(|h| h.join()) {
        Ok(Ok(t)) => t,
        _ => panic!("the thread did not finish"),
    }
}

fn shift(info: &SourceInfo, by: usize) -> SourceInfo {
    let p = |b: BytePos| b.offset_by(by);
    let sp = |s: Span| Span::new(p(s.start), p(s.stop));
    match *info {
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } => SourceInfo::Original {
            leading: sp(leading),
            pos: p(pos),
            trailing: sp(trailing),
            end_pos: p(end_pos),
        },
        SourceInfo::Synthetic {
            pos,
            end_pos,
            canonical,
        } => SourceInfo::Synthetic {
            pos: p(pos),
            end_pos: p(end_pos),
            canonical,
        },
        SourceInfo::None => SourceInfo::None,
    }
}

#[test]
fn map_infos_maps_every_information_in_leans_order() {
    let stx = sample();
    let mut seen = Vec::new();
    let mut raws = Vec::new();
    let out = stx.map_infos(
        &mut |info| {
            seen.push(*info);
            shift(info, 100)
        },
        &mut |id: &SyntaxIdent| {
            raws.push((id.info, id.raw_val.to_string()));
            id.raw_val.to_uppercase().into_boxed_str()
        },
    );
    // Node k1 (none), atom a, node k2 (synthetic), ident x, atom c, node k3: pre-order.
    assert_eq!(
        seen,
        vec![
            SourceInfo::None,
            orig(0, 1),
            synth(2, 9),
            orig(2, 3),
            SourceInfo::None,
            SourceInfo::None,
        ]
    );
    assert_eq!(raws, vec![(orig(2, 3), "x".to_owned())]);
    let want = Syntax::mk_node(
        kind("k1"),
        vec![
            Syntax::atom(shift(&orig(0, 1), 100), "a"),
            Syntax::node(
                shift(&synth(2, 9), 100),
                kind("k2"),
                vec![
                    ident(shift(&orig(2, 3), 100), "X", "x"),
                    Syntax::Missing,
                    Syntax::atom(SourceInfo::None, "c"),
                ],
            ),
            Syntax::mk_node(kind("k3"), Vec::new()),
        ],
    );
    assert!(out.eq_with_info(&want), "{out:?}");
    // The identifier keeps its value and its preresolved names.
    let x = out.get_arg(1).get_arg(0);
    assert_eq!(x.get_id(), &Name::dotted("x"));
    if let Syntax::Ident(id) = x {
        assert_eq!(id.preresolved.len(), 2);
    }
    // A leaf alone.
    let a =
        Syntax::atom(orig(0, 1), "a").map_infos(&mut |i| shift(i, 1), &mut |i| i.raw_val.clone());
    assert!(a.eq_with_info(&Syntax::atom(shift(&orig(0, 1), 1), "a")));
}

#[test]
fn map_last_info_takes_the_last_leaf_it_accepts() {
    let stx = sample();
    let mut asked = Vec::new();
    // Accept original information only (as `extendLastTrailing`): `c` (none) is passed over,
    // the identifier `x` is changed; node information is never asked.
    let (out, changed) = stx.map_last_info(&mut |info| {
        asked.push(*info);
        match info {
            SourceInfo::Original { .. } => Some(shift(info, 1000)),
            _ => None,
        }
    });
    assert!(changed);
    assert_eq!(asked, vec![SourceInfo::None, orig(2, 3)]);
    let x = out.get_arg(1).get_arg(0);
    assert_eq!(x.get_info(), Some(shift(&orig(2, 3), 1000)));
    assert_eq!(x.get_id(), &Name::dotted("x"));
    // Everything else as it was.
    assert!(out.get_arg(0).eq_with_info(stx.get_arg(0)));
    assert_eq!(out.get_arg(1).get_info(), Some(synth(2, 9)));
    // Nothing accepted: unchanged, false.
    let (same, changed) = stx.map_last_info(&mut |_| None);
    assert!(!changed);
    assert!(same.eq_with_info(&stx));
    // No leaf at all.
    let empty = Syntax::mk_node(kind("k"), vec![Syntax::Missing]);
    let (same, changed) = empty.map_last_info(&mut |i| Some(*i));
    assert!(!changed && same.eq_with_info(&empty));
}

#[test]
fn map_head_info_maps_the_head_information() {
    // `missing` first, then the atom: the atom's information is the head.
    let stx = Syntax::mk_node(
        kind("k"),
        vec![
            Syntax::Missing,
            Syntax::mk_node(kind("j"), vec![Syntax::atom(orig(5, 6), "a")]),
            Syntax::atom(orig(7, 8), "b"),
        ],
    );
    let mut asked = Vec::new();
    let out = stx.map_head_info(&mut |info| {
        asked.push(*info);
        shift(info, 10)
    });
    assert_eq!(asked, vec![orig(5, 6)]);
    assert_eq!(
        out.get_arg(1).get_arg(0).get_info(),
        Some(shift(&orig(5, 6), 10))
    );
    assert_eq!(out.get_arg(2).get_info(), Some(orig(7, 8)));
    // No head information: unchanged, `f` not called.
    let none = Syntax::mk_node(kind("k"), vec![Syntax::Missing]);
    let out = none.map_head_info(&mut |_| panic!("no head information"));
    assert!(out.eq_with_info(&none));
}

/// Every walk on a chain far deeper than a recursive walk survives on a 2 MiB stack.
#[test]
fn the_walks_are_iterative() {
    const DEPTH: usize = 200_000;
    let (last, head, mapped) = on_small_stack(|| {
        let stx = chain(DEPTH);
        let mapped = stx.map_infos(&mut |i| shift(i, 1), &mut |i| i.raw_val.clone());
        let (_, last) = stx.map_last_info(&mut |i| Some(shift(i, 1)));
        let head = stx.map_head_info(&mut |i| shift(i, 1)).get_head_info();
        let mapped_head = mapped.get_head_info();
        let compact = format!("{stx:?}").len();
        (last, head == mapped_head, compact)
    });
    assert!(last);
    assert!(head);
    assert!(mapped > DEPTH);
}

/// The `Debug` text before S0b: a copy of the four types with `#[derive(Debug)]` (the same names
/// and fields), converted from a tree recursively (shallow trees only).
mod derived {
    // The fields are read by the derived `Debug` only, which dead-code analysis ignores.
    #![allow(dead_code)]
    use crate::name::Name;
    use crate::syntax::{Preresolved, SourceInfo};
    use std::sync::Arc;

    #[derive(Debug)]
    pub enum Syntax {
        Missing,
        Node(Arc<SyntaxNode>),
        Atom(Arc<SyntaxAtom>),
        Ident(Arc<SyntaxIdent>),
    }

    #[derive(Debug)]
    pub struct SyntaxNode {
        pub info: SourceInfo,
        pub kind: Name,
        pub args: Vec<Syntax>,
    }

    #[derive(Debug)]
    pub struct SyntaxAtom {
        pub info: SourceInfo,
        pub val: Box<str>,
    }

    #[derive(Debug)]
    pub struct SyntaxIdent {
        pub info: SourceInfo,
        pub raw_val: Box<str>,
        pub val: Name,
        pub preresolved: Vec<Preresolved>,
    }

    pub fn node(n: &crate::syntax::SyntaxNode) -> SyntaxNode {
        SyntaxNode {
            info: n.info,
            kind: n.kind.clone(),
            args: n.args.iter().map(of).collect(),
        }
    }

    pub fn of(stx: &crate::syntax::Syntax) -> Syntax {
        match stx {
            crate::syntax::Syntax::Missing => Syntax::Missing,
            crate::syntax::Syntax::Node(n) => Syntax::Node(Arc::new(node(n))),
            crate::syntax::Syntax::Atom(a) => Syntax::Atom(Arc::new(SyntaxAtom {
                info: a.info,
                val: a.val.clone(),
            })),
            crate::syntax::Syntax::Ident(i) => Syntax::Ident(Arc::new(SyntaxIdent {
                info: i.info,
                raw_val: i.raw_val.clone(),
                val: i.val.clone(),
                preresolved: i.preresolved.clone(),
            })),
        }
    }
}

#[test]
fn debug_writes_what_derive_wrote() {
    let trees = vec![
        Syntax::Missing,
        Syntax::atom(orig(0, 1), "a\"b"),
        ident(orig(2, 3), "«x y»", "x y"),
        Syntax::mk_node(kind("empty"), Vec::new()),
        sample(),
        chain(4),
        Syntax::mk_node(kind("outer"), vec![sample(), Syntax::Missing, chain(2)]),
    ];
    for stx in &trees {
        let want = derived::of(stx);
        assert_eq!(format!("{stx:?}"), format!("{want:?}"));
        assert_eq!(format!("{stx:#?}"), format!("{want:#?}"));
        if let Syntax::Node(n) = stx {
            let want = derived::node(n);
            assert_eq!(format!("{n:?}"), format!("{want:?}"));
            assert_eq!(format!("{n:#?}"), format!("{want:#?}"));
        }
        // Inside another derived structure (an `Option`, a `Vec`): the outer pad adapter
        // indents the lines of the tree as it did.
        let want = vec![Some(derived::of(stx))];
        let got = vec![Some(stx.clone())];
        assert_eq!(format!("{got:#?}"), format!("{want:#?}"));
        assert_eq!(format!("{got:?}"), format!("{want:?}"));
    }
}

#[test]
fn debug_of_a_deep_tree_on_a_small_stack() {
    let (compact, pretty) = on_small_stack(|| {
        let deep = chain(100_000);
        let compact = format!("{deep:?}");
        let pretty = format!("{:#?}", chain(1_000));
        (compact, pretty)
    });
    assert!(compact.starts_with("Node(SyntaxNode { info: None, kind: "));
    assert_eq!(compact.matches("Node(").count(), 100_000);
    assert_eq!(pretty.matches("Node(").count(), 1_000);
}
