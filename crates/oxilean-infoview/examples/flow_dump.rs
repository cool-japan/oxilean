//! Prints the data-flow analysis of every declaration of Lean source files: the body's state or
//! graph (nodes and edges), the graphs of the term arguments of tactics, the `do` blocks and
//! the elaborated header:
//!
//! ```text
//! cargo run -p oxilean-infoview --example flow_dump -- FILE.lean [FILE.lean …]
//! ```
//!
//! A tool for looking at the graphs by hand; the gates are the tests.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use oxilean_infoview::flow::{BodyFlow, BuiltDag, FlowGraphs};
use oxilean_infoview::protocol::{FlowEdgeKind, FlowOutcome};

fn clip(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 60 {
        format!("{}…", one.chars().take(60).collect::<String>())
    } else {
        one
    }
}

fn print_dag(built: &BuiltDag) {
    let dag = &built.dag;
    println!(
        "    scope {:?} complete {} roots {:?} errors {:?}",
        dag.scope,
        dag.is_complete,
        dag.roots,
        dag.errors
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
    for n in &dag.nodes {
        let outcome = match &n.outcome {
            FlowOutcome::NotElaborated { form, cause } => format!("NOT {form}: {cause}"),
            other => format!("{other:?}"),
        };
        let binder = n
            .binder
            .as_ref()
            .map(|b| format!(" binder {}@{:?}:{:?}", b.name, built.bytes.get(n.id), b.ty))
            .unwrap_or_default();
        let vis: Vec<String> = n
            .bindings
            .iter()
            .map(|b| {
                format!(
                    "{}{}:{}",
                    if b.introduced { "+" } else { "" },
                    b.name,
                    b.ty.clone().unwrap_or_else(|| "?".into())
                )
            })
            .collect();
        println!(
            "    #{} {:?} `{}` {:?}{} | {} | ty {:?} exp {:?} | complete {} | vis {:?} | errs {}",
            n.id,
            n.kind,
            clip(&n.text),
            built.bytes.get(n.id),
            binder,
            outcome,
            n.ty,
            n.expected,
            n.is_complete,
            vis,
            n.errors.len()
        );
    }
    for e in &dag.edges {
        let kind = if e.kind == FlowEdgeKind::Use {
            "use"
        } else {
            "part"
        };
        println!(
            "    {} -> {} {kind} `{}` order {} uses {}",
            e.from, e.to, e.label, e.order, e.uses
        );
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
        let mut graphs = FlowGraphs::new();
        println!("== {path}");
        for (i, d) in file.decls.iter().enumerate() {
            println!("decl {i} {:?} [{},{})", d.name, d.bytes.start, d.bytes.end);
            let Some(flows) = graphs.decl(&file, i) else {
                println!("  (no analysis)");
                continue;
            };
            println!("  signature {:?}", flows.signature);
            println!("  do blocks {:?}", flows.do_blocks);
            match &flows.body {
                BodyFlow::Graph(g) => {
                    println!("  body: graph");
                    print_dag(g);
                }
                other => println!("  body: {other:?}"),
            }
            for t in &flows.tactic_terms {
                println!("  tactic term `{}` {:?}", t.tactic, t.bytes);
                if let Some(g) = &t.graph {
                    print_dag(g);
                }
            }
        }
        for u in graphs.unparsed(&file) {
            println!("unparsed {:?}: {}", u.segment, u.diagnostic.message);
        }
    }
}
