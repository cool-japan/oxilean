//! Prints the term information of the info trees of Lean source files, indented, one line per
//! node (form, byte range, source text, printed expression, type, expected type, locals):
//!
//! ```text
//! cargo run -p oxilean-infoview --example term_tree_dump -- FILE.lean [FILE.lean …]
//! ```
//!
//! A tool for looking at what the data-flow DAG is built from; the gates are the tests.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use oxilean_elab::info_tree::{InfoData, InfoTree};

fn clip(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 400 {
        format!("{}…", one.chars().take(400).collect::<String>())
    } else {
        one
    }
}

fn dump(src: &str, tree: &InfoTree, depth: usize) {
    let pad = "  ".repeat(depth);
    match tree {
        InfoTree::Node { info, children } => {
            let (s, e) = info.stx_range;
            let text = src.get(s..e).map(clip).unwrap_or_default();
            let line = match &info.data {
                InfoData::TermInfo(t) => {
                    let tx = t.text.clone().unwrap_or_default();
                    let lctx: Vec<String> = t.lctx.iter().map(|x| x.name.to_string()).collect();
                    format!(
                        "term {} [{s},{e}) `{text}` = {:?} : {:?} (expected {:?}) lctx {:?}",
                        t.form, tx.expr, tx.ty, tx.expected, lctx
                    )
                }
                InfoData::NotElaborated(n) => {
                    format!("NOT {} [{s},{e}) `{text}` cause {}", n.form, n.cause)
                }
                InfoData::BinderInfo(b) => format!(
                    "binder {} [{s},{e}) {:?} fvar {:?} ty {:?}",
                    b.name, b.origin, b.fvar, b.ty_text
                ),
                InfoData::RefInfo(r) => format!("ref {} [{s},{e}) {:?}", r.name, r.target),
                InfoData::CommandInfo { .. } => format!("command [{s},{e})"),
                InfoData::TacticInfo { .. } => format!("tactic [{s},{e}) `{text}`"),
                other => format!("other [{s},{e}) {}", clip(&format!("{other:?}"))),
            };
            println!("{pad}{line}");
            for c in children {
                dump(src, c, depth + 1);
            }
        }
        InfoTree::Context {
            lctx,
            children,
            range,
            origin,
        } => {
            let names: Vec<String> = lctx.iter().map(|x| x.name.to_string()).collect();
            println!("{pad}context {range:?} {origin:?} {names:?}");
            for c in children {
                dump(src, c, depth + 1);
            }
        }
        InfoTree::Hole { range, .. } => println!("{pad}hole {range:?}"),
    }
}

fn main() {
    for path in std::env::args().skip(1) {
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let (mut env, _) = environment(EnvSetup::Prelude);
        let mut opts = FrontendOptions::default();
        opts.term_info = true;
        let file = elaborate_source(&source, &mut env, &opts);
        println!("== {path}");
        for tree in &file.info_trees {
            dump(&source, tree, 0);
        }
        for (i, d) in file.decls.iter().enumerate() {
            println!(
                "decl {i} {:?} [{},{}) status {:?} surface {}",
                d.name,
                d.bytes.start,
                d.bytes.end,
                d.status,
                clip(&format!("{:?}", d.surface))
                    .chars()
                    .take(400)
                    .collect::<String>()
            );
        }
        for d in &file.diagnostics {
            println!(
                "diag {:?} decl {:?} [{},{}) {}",
                d.severity, d.decl, d.bytes.start, d.bytes.end, d.message
            );
        }
    }
}
