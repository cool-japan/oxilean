//! Prints, for each Lean source file given, every declaration OxiLean read (kind, name, line,
//! status) and every diagnostic of the frontend (severity, blame, place, message):
//!
//! ```text
//! cargo run -p oxilean-elab --example decl_dump -- FILE.lean [FILE.lean …]
//! ```
//!
//! With `DECL_DUMP_SURFACE` set, each declaration's surface tree is printed too.
//!
//! A reading aid for comparing OxiLean's display with Lean's records by hand; the gates
//! themselves are the tests.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};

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
        println!("== {path}");
        for (index, decl) in file.decls.iter().enumerate() {
            println!(
                "decl {index} {:?} {} line {} status {:?}",
                decl.kind,
                decl.name.as_deref().unwrap_or("-"),
                decl.range.start.line + 1,
                decl.status
            );
            if std::env::var_os("DECL_DUMP_SURFACE").is_some() {
                println!("  surface {:?}", decl.surface);
            }
        }
        for d in &file.diagnostics {
            println!(
                "diag {:?} {} decl {:?} {}:{}-{}:{} {}",
                d.severity,
                if d.blame.is_user() { "user" } else { "limit" },
                d.decl,
                d.range.start.line + 1,
                d.range.start.character,
                d.range.end.line + 1,
                d.range.end.character,
                d.message.replace('\n', "⏎")
            );
        }
    }
}
