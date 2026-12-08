//! Prints the traced tactic steps of Lean source files as JSON lines, one line per step:
//!
//! ```text
//! cargo run -p oxilean-elab --example trace_dump -- FILE.lean [FILE.lean …]
//! ```
//!
//! Each line holds the file, the declaration, and the step's id, parent, kind, name, written
//! path, run, byte range and goals before and after (case tag and hypothesis names). Used to
//! compare OxiLean's step tree with the oracle records of `tests/fixtures/steps/` by hand; the
//! gates themselves are the tests.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use oxilean_elab::tactic::trace::GoalView;
use serde_json::{json, Value};

fn goals(views: &[GoalView]) -> Value {
    Value::Array(
        views
            .iter()
            .map(|g| {
                json!({
                    "key": g.key.to_string(),
                    "user_name": g.user_name,
                    "hyp_names": g.hyp_names,
                    "target": g.target,
                })
            })
            .collect(),
    )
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
        let file = elaborate_source(&source, &mut env, &FrontendOptions::default());
        for (index, decl) in file.decls.iter().enumerate() {
            let Some(trace) = &decl.trace else { continue };
            for s in &trace.steps {
                let line = json!({
                    "file": path,
                    "decl": index,
                    "decl_name": trace.decl,
                    "id": s.id,
                    "parent": s.parent,
                    "kind": format!("{:?}", s.kind),
                    "name": s.name,
                    "path": s.path,
                    "run": s.run,
                    "canonical": s.canonical,
                    "part": s.part,
                    "bytes": s.bytes.map(|b| [b.start, b.end]),
                    "text": s.text,
                    "goals_before": goals(&s.goals_before),
                    "goals_after": goals(&s.goals_after),
                    "error": s.error.as_ref().map(|e| json!({
                        "kind": format!("{:?}", e.kind),
                        "message": e.message,
                        "reported": e.reported,
                    })),
                });
                println!("{line}");
            }
        }
        for d in &file.diagnostics {
            let line = json!({
                "file": path,
                "diagnostic": d.message,
                "severity": format!("{:?}", d.severity),
                "decl": d.decl,
                "bytes": [d.bytes.start, d.bytes.end],
            });
            println!("{line}");
        }
    }
}
