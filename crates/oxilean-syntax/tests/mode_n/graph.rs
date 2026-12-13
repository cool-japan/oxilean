//! **Gate G-GRAPH** (design W11, M4 / M7; test code): the module graph from the headers read in
//! mode N, against `OXILEAN_MODORDER_ROOT/allroots.graph.txt` (w7's modorder tool, which read
//! the `.olean` headers of a Mathlib build).
//!
//! For every gold file whose import did not fail, the header is parsed from the source by the
//! toolchain's header parser, read as `HeaderSyntax.imports` reads it
//! ([`HeaderSyntax::imports`]: `Init` twice unless `prelude`, `isExported`, `isMeta`,
//! `importAll`), and the list (module and three flags, in order) is compared with the graph's
//! `G` line of the same module. The graph has 9,159 of the 9,308 modules: the 149 others
//! (Archive, Counterexamples and some package modules) are not reachable from the graph's
//! roots, and are listed apart (their import lines are compared with gold's header by G-B1).
//! The rows go into `<OXILEAN_SYNTAX_OUT>/w11/g-graph.tsv`.

use crate::gold;
use crate::gold::reader::GoldFile;
use crate::gold::table::Table;
use crate::mode_n::headers::Inputs;
use oxilean_syntax::api::CommandParser;
use oxilean_syntax::frontend::imports::HeaderSyntax;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::module::Import;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::InputContext;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// A planted defect of the graph reader (the gate must catch it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphFault {
    /// `import all` read as a plain import.
    DropAll,
}

/// What the pass counted.
#[derive(Debug, Default)]
pub struct GraphPass {
    /// Gold files whose import did not fail.
    pub files: usize,
    /// Of those, the modules the graph has.
    pub in_graph: usize,
    /// Of those, the modules whose edges equal the graph's.
    pub equal: usize,
    /// The modules the graph does not have, sorted.
    pub not_in_graph: Vec<String>,
    /// One line per module that differs, sorted.
    pub differ: Vec<String>,
}

fn edge(i: &Import) -> String {
    format!(
        "{}:{}:{}:{}",
        i.module,
        u8::from(i.import_all),
        u8::from(i.is_exported),
        u8::from(i.is_meta)
    )
}

fn threads() -> usize {
    std::env::var("OXILEAN_MODE_N_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(8)
}

/// The pass (see the [module documentation](self)).
pub fn graph_pass(
    inputs: &Inputs,
    graph_text: &str,
    fault: Option<GraphFault>,
    table: &Mutex<Table>,
) -> GraphPass {
    let graph: HashMap<Name, Vec<Import>> = gold::read_module_graph(graph_text);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let next = AtomicUsize::new(0);
    let out = Mutex::new(GraphPass::default());
    std::thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = inputs.files.get(i) else {
                    break;
                };
                let file = GoldFile::open(&inputs.gold_root, path);
                let h = &file.header;
                if h.import_failed {
                    continue;
                }
                let text = gold::sources::read_source(&inputs.mathlib, &file.key).text;
                let input = InputContext::new(&text, &file.key);
                let header = toolchain.frontend().parse_header(&input);
                let mut syntax = HeaderSyntax::read(&header.syntax);
                if fault == Some(GraphFault::DropAll) {
                    for l in &mut syntax.lines {
                        l.all = false;
                    }
                }
                let ours: Vec<String> = syntax.imports().iter().map(edge).collect();
                let module = Name::from_display(&h.module).unwrap_or_else(|_| Name::anonymous());
                let (state, detail) = match graph.get(&module) {
                    None => ("not-in-graph", String::new()),
                    Some(edges) => {
                        let want: Vec<String> = edges.iter().map(edge).collect();
                        if want == ours {
                            ("equal", String::new())
                        } else {
                            (
                                "different",
                                format!("ours {} | graph {}", ours.join(" "), want.join(" ")),
                            )
                        }
                    }
                };
                table.lock().unwrap_or_else(|p| p.into_inner()).row(&[
                    file.key.clone(),
                    h.module.clone(),
                    state.to_owned(),
                    detail.clone(),
                ]);
                let mut o = out.lock().unwrap_or_else(|p| p.into_inner());
                o.files += 1;
                match state {
                    "not-in-graph" => o.not_in_graph.push(h.module.clone()),
                    "equal" => {
                        o.in_graph += 1;
                        o.equal += 1;
                    }
                    _ => {
                        o.in_graph += 1;
                        o.differ.push(format!("{}: {detail}", h.module));
                    }
                }
            });
        }
    });
    let mut pass = out.into_inner().unwrap_or_else(|p| p.into_inner());
    pass.not_in_graph.sort();
    pass.differ.sort();
    pass
}
