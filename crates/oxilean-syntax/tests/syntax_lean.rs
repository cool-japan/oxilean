//! The position and whitespace functions of `Syntax` against real Lean.
//!
//! `tests/fixtures/syntax_fixture.lean` is run by Lean v4.37.0-rc1 and the data lines of its
//! output are stored in `tests/fixtures/syntax_fixture.out` (formats in the `.lean` file). The
//! first test rebuilds every tree from its encoding and replays every field; the second, which
//! runs only when `OXILEAN_LEAN_BIN` names a Lean binary, regenerates the output and compares.

mod common;

use common::{decode_hex, decode_name, encode_name, hex};
use oxilean_syntax::syntax::{BytePos, SourceInfo, Span, Syntax};

const FIXTURE_OUT: &str = include_str!("fixtures/syntax_fixture.out");

fn numbers(text: &str) -> Vec<usize> {
    text.split(',')
        .map(|n| n.parse().expect("a number in a source information"))
        .collect()
}

fn decode_info(text: &str) -> SourceInfo {
    let pos = BytePos::new;
    match text.split_at(1) {
        ("n", "") => SourceInfo::None,
        ("s", rest) => {
            let v = numbers(rest);
            SourceInfo::Synthetic {
                pos: pos(v[0]),
                end_pos: pos(v[1]),
                canonical: v[2] == 1,
            }
        }
        ("o", rest) => {
            let v = numbers(rest);
            SourceInfo::Original {
                leading: Span::new(pos(v[0]), pos(v[1])),
                pos: pos(v[2]),
                trailing: Span::new(pos(v[3]), pos(v[4])),
                end_pos: pos(v[5]),
            }
        }
        other => panic!("unknown source information {other:?}"),
    }
}

/// Decodes one tree from the items of a pre-order encoding.
fn decode_tree<'a>(items: &mut impl Iterator<Item = &'a str>) -> Syntax {
    let item = items.next().expect("a tree item");
    let (tag, rest) = item.split_at(1);
    let fields: Vec<&str> = rest.split(':').collect();
    match tag {
        "M" => Syntax::Missing,
        "N" => {
            let count: usize = fields[2].parse().expect("a number of children");
            let args = (0..count).map(|_| decode_tree(items)).collect();
            Syntax::node(decode_info(fields[0]), decode_name(fields[1]), args)
        }
        "A" => Syntax::atom(decode_info(fields[0]), &decode_hex(fields[1])),
        "I" => Syntax::ident(
            decode_info(fields[0]),
            &decode_hex(fields[1]),
            decode_name(fields[2]),
            Vec::new(),
        ),
        other => panic!("unknown tree item {other:?}"),
    }
}

fn decode(text: &str) -> Syntax {
    let mut items = text.split(' ');
    let tree = decode_tree(&mut items);
    assert!(items.next().is_none(), "items left over in {text:?}");
    tree
}

fn encode_info(info: SourceInfo) -> String {
    match info {
        SourceInfo::None => "n".to_owned(),
        SourceInfo::Synthetic {
            pos,
            end_pos,
            canonical,
        } => {
            format!(
                "s{},{},{}",
                pos.byte_idx(),
                end_pos.byte_idx(),
                u8::from(canonical)
            )
        }
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } => format!(
            "o{},{},{},{},{},{}",
            leading.start.byte_idx(),
            leading.stop.byte_idx(),
            pos.byte_idx(),
            trailing.start.byte_idx(),
            trailing.stop.byte_idx(),
            end_pos.byte_idx()
        ),
    }
}

fn encode(stx: &Syntax) -> String {
    match stx {
        Syntax::Missing => "M".to_owned(),
        Syntax::Node(node) => {
            let mut out = format!(
                "N{}:{}:{}",
                encode_info(node.info),
                encode_name(&node.kind),
                node.args.len()
            );
            for arg in &node.args {
                out.push(' ');
                out.push_str(&encode(arg));
            }
            out
        }
        Syntax::Atom(atom) => format!("A{}:{}", encode_info(atom.info), hex(&atom.val)),
        Syntax::Ident(ident) => {
            format!(
                "I{}:{}:{}",
                encode_info(ident.info),
                hex(&ident.raw_val),
                encode_name(&ident.val)
            )
        }
    }
}

fn opt_pos(pos: Option<BytePos>) -> String {
    pos.map_or("none".to_owned(), |p| p.byte_idx().to_string())
}

fn opt_span(span: Option<Span>) -> String {
    span.map_or("none".to_owned(), |s| {
        format!("{},{}", s.start.byte_idx(), s.stop.byte_idx())
    })
}

#[test]
fn syntax_functions_match_real_lean() {
    let mut cases = 0;
    for line in FIXTURE_OUT.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!((f[0], f.len()), ("X", 18), "line {line:?}");
        let case = f[1];
        let source = decode_hex(f[2]);
        let tree = decode(f[3]);
        assert_eq!(encode(&tree), f[3], "case {case}: the encoding round-trips");
        assert_eq!(opt_pos(tree.get_pos(false)), f[4], "case {case}: getPos?");
        assert_eq!(
            opt_pos(tree.get_pos(true)),
            f[5],
            "case {case}: getPos? canonicalOnly"
        );
        assert_eq!(
            opt_pos(tree.get_tail_pos(false)),
            f[6],
            "case {case}: getTailPos?"
        );
        assert_eq!(
            opt_pos(tree.get_tail_pos(true)),
            f[7],
            "case {case}: getTailPos? canonicalOnly"
        );
        assert_eq!(
            tree.get_trailing_size().to_string(),
            f[8],
            "case {case}: getTrailingSize"
        );
        assert_eq!(
            opt_pos(tree.get_trailing_tail_pos(false)),
            f[9],
            "case {case}: getTrailingTailPos?"
        );
        assert_eq!(
            tree.has_missing().to_string(),
            f[10],
            "case {case}: hasMissing"
        );
        assert_eq!(encode_name(&tree.get_kind()), f[11], "case {case}: getKind");
        let reprint = tree
            .reprint(&source)
            .map_or("none".to_owned(), |text| hex(&text));
        assert_eq!(reprint, f[12], "case {case}: reprint");
        assert_eq!(
            encode(&tree.update_leading(&source)),
            f[13],
            "case {case}: updateLeading"
        );
        assert_eq!(
            tree.get_head().map_or("none".to_owned(), encode),
            f[14],
            "case {case}: getHead?"
        );
        assert_eq!(
            encode(&tree.unset_trailing()),
            f[15],
            "case {case}: unsetTrailing"
        );
        assert_eq!(
            opt_span(tree.get_substring(false, false)),
            f[16],
            "case {case}: getSubstring? false false"
        );
        assert_eq!(
            opt_span(tree.get_substring(true, true)),
            f[17],
            "case {case}: getSubstring? true true"
        );
        cases += 1;
    }
    assert_eq!(cases, 20);
}

#[test]
fn fixture_is_what_real_lean_prints() {
    let Some(stdout) = common::run_lean_on_fixture("syntax_fixture.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let data: String = stdout
        .lines()
        .filter(|line| line.starts_with("X\t"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(
        data == FIXTURE_OUT,
        "tests/fixtures/syntax_fixture.out differs from what Lean prints now"
    );
}
