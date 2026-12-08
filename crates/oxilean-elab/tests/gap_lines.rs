//! The place a "uses `X` (line N), which OxiLean did not elaborate" sentence names (S1-11 of
//! round 3): over every step fixture, `N` is the line of `X`'s own declaration, never the line of
//! another declaration whose name starts with `X` (`def X.f` that OxiLean could not read), and no
//! declaration says that it uses itself.
//!
//! The line of `X`'s declaration is taken from Lean's record when Lean declares `X` (the line of
//! the declaration's name); otherwise (a `variable` binder, a command Lean declares under another
//! name) the source line `N` must at least hold the last component of `X`.

#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};

/// `(X, N)` of every "uses `X` (line N)" in `message`.
fn uses(message: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut rest = message;
    while let Some(at) = rest.find("uses `") {
        rest = &rest[at + "uses `".len()..];
        let Some(end) = rest.find('`') else { break };
        let name = rest[..end].to_string();
        let after = &rest[end + 1..];
        if let Some(line) = after
            .strip_prefix(" (line ")
            .and_then(|t| t.split(')').next())
            .and_then(|n| n.parse::<usize>().ok())
        {
            out.push((name, line));
        }
        rest = after;
    }
    out
}

/// The 1-based line of byte `at` of `src`.
fn line_of(src: &str, at: usize) -> usize {
    1 + src[..at.min(src.len())].matches('\n').count()
}

#[test]
fn a_gap_is_named_at_its_own_line() {
    let mut wrong = Vec::new();
    let mut seen = 0usize;
    for fixture in records::fixture_names() {
        let src = records::source(&fixture);
        let recs = records::load(&fixture);
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = elaborate_source(&src, &mut env, &FrontendOptions::default());
        for d in &file.diagnostics {
            for (name, line) in uses(&d.message) {
                seen += 1;
                let own = d
                    .decl
                    .and_then(|i| file.decls.get(i))
                    .and_then(|decl| decl.name.clone());
                if own.as_deref() == Some(name.as_str()) {
                    wrong.push(format!("{fixture}: `{name}` says it uses itself"));
                    continue;
                }
                let lean_line = recs
                    .decls
                    .iter()
                    .find(|r| r.name.as_deref() == Some(name.as_str()))
                    .map(|r| line_of(&src, r.selection.map_or(r.bytes.0, |s| s.0)));
                let ok = match lean_line {
                    Some(l) => l == line,
                    None => {
                        let last = name.rsplit('.').next().unwrap_or(&name);
                        src.lines()
                            .nth(line.saturating_sub(1))
                            .is_some_and(|text| text.contains(last))
                    }
                };
                if !ok {
                    wrong.push(format!(
                        "{fixture}: uses `{name}` (line {line}); Lean declares it at line {lean_line:?}"
                    ));
                }
            }
        }
    }
    assert!(
        seen > 0,
        "no fixture names a declaration OxiLean did not elaborate"
    );
    assert!(
        wrong.is_empty(),
        "{} gaps named at another line:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_sentence_is_read() {
    assert_eq!(
        uses("not elaborated: uses `T` (line 1), which OxiLean did not elaborate"),
        vec![("T".to_string(), 1)]
    );
    assert!(uses("Unknown identifier `x`").is_empty());
}
