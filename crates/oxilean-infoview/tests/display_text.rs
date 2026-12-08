//! What the views show is text a user reads, never a program's internals (GK-B03, GK-B04,
//! GK-M07), over every T1 fixture (`oxilean-elab/tests/fixtures/steps/`):
//!
//! - `no-debug-text`: no string of a snapshot (diagnostics, step errors, goals, signatures, the
//!   reasons of untraced proofs) has the shape of Rust's `Debug` rendering
//!   (`NameNotFound("+")`, `Some(…)`, `AdmitReasons { user_sorry: … }`, `Const(Name(…))`);
//! - `no-metavariable`: no goal shows an unassigned metavariable `?m.`;
//! - `failed-statement-untraced`: a declaration whose statement failed to elaborate has no
//!   traced step and its snapshot shows no goal, at every position of the declaration;
//! - `unknown-field`: the unknown fields of `gk11_unknown_field` are reported as real Lean
//!   reports them: one error per field, at the field name.
//!
//! The detectors are checked against planted faults: the frontend's `DebugErrorText` (an error
//! shown in its `Debug` form), and hand-made strings for the metavariable.

mod common;
mod data_gate;

use common::{elaborate, fixture_names, source};
use oxilean_elab::frontend::FileElab;
use oxilean_elab::tactic::trace::{with_fault, TraceFault};
use oxilean_infoview::protocol::{Position, ProofState};
use oxilean_infoview::snapshot::block_at;
use oxilean_infoview::{snapshot, snapshot_at};
use serde_json::Value;

/// The keys whose strings are the user's source text, not text OxiLean writes (a step's text,
/// the parameters as written): they may hold anything the user wrote.
const SOURCE_KEYS: &[&str] = &["text", "written"];

/// Whether `s` has the shape of Rust's `Debug` rendering of an enum or a struct.
fn debug_shape(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let starts_word = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if !(starts_word && chars[i].is_ascii_uppercase()) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let rest: String = chars[i..n.min(i + 24)].iter().collect();
        // `Ctor("…")`, `Ctor(Ctor(…`, `Ctor([…`, `Some(…)`.
        let tuple_variant = rest.starts_with("(\"")
            || rest.starts_with("([")
            || (rest.starts_with('(')
                && rest[1..].starts_with(|c: char| c.is_ascii_uppercase())
                && rest[1..]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .is_some_and(|k| rest[1 + k..].starts_with('(')));
        let option_like = matches!(word.as_str(), "Some" | "Ok" | "Err") && rest.starts_with('(');
        // `Struct { field: …`.
        let struct_variant = rest.starts_with(" { ")
            && rest[3..].find(':').is_some_and(|k| {
                rest[3..3 + k]
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_')
            });
        if tuple_variant || option_like || struct_variant {
            return Some(format!("{word}{rest}"));
        }
    }
    None
}

/// Every string of `v` OxiLean wrote, with its JSON path.
fn strings(v: &Value, path: &str, out: &mut Vec<(String, String)>) {
    match v {
        Value::String(s) => out.push((path.to_string(), s.clone())),
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                strings(x, &format!("{path}[{i}]"), out);
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                if !SOURCE_KEYS.contains(&k.as_str()) {
                    strings(x, &format!("{path}.{k}"), out);
                }
            }
        }
        _ => {}
    }
}

/// The JSON of everything a client is sent about `file`: its diagnostics and, per declaration,
/// the block at the declaration's start and at every step's start.
fn views(file: &FileElab) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    out.push((
        "diagnostics".to_string(),
        serde_json::to_value(snapshot::diagnostics(file)).unwrap_or(Value::Null),
    ));
    out.push((
        "outline".to_string(),
        serde_json::to_value(snapshot::outline(file)).unwrap_or(Value::Null),
    ));
    for (index, decl) in file.decls.iter().enumerate() {
        let mut bytes = vec![decl.bytes.start];
        if let Some(trace) = &decl.trace {
            for r in trace.steps.iter().filter_map(|s| s.bytes) {
                bytes.push(r.start);
                bytes.push(r.end);
            }
        }
        for b in bytes {
            if let Some(block) = block_at(file, index, b, true) {
                out.push((
                    format!("{} @{b}", decl.name.clone().unwrap_or_default()),
                    serde_json::to_value(block).unwrap_or(Value::Null),
                ));
            }
        }
    }
    out
}

/// The `Debug`-shaped strings and the goals with a metavariable in `file`'s views.
fn findings(file: &FileElab) -> (Vec<String>, Vec<String>) {
    let mut debug = Vec::new();
    let mut mvar = Vec::new();
    for (place, view) in views(file) {
        let mut all = Vec::new();
        strings(&view, "", &mut all);
        for (path, s) in all {
            if let Some(shape) = debug_shape(&s) {
                debug.push(format!("{place} {path}: `{shape}` in {s:?}"));
            }
            if path.contains("goals") && s.contains("?m.") {
                mvar.push(format!("{place} {path}: {s:?}"));
            }
        }
    }
    (debug, mvar)
}

#[test]
fn detector_finds_debug_shapes() {
    for s in [
        "elaboration error: NameNotFound(\"+\")",
        "Some(3)",
        "Admitted(AdmitReasons { user_sorry: false, proof_failed: true })",
        "Const(Name([Str(\"Nat\")]), [])",
        "kernel: TypeMismatch { expected: Sort(Zero) }",
    ] {
        assert!(debug_shape(s).is_some(), "{s}");
    }
    for s in [
        "Unknown identifier `foo`",
        "⊢ (fun n => n = n) 0",
        "Type mismatch\n  hp\nhas type\n  p",
        "case inl\nh✝ : p\n⊢ p ∨ q",
        "OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`",
        "Nat.succ (n + 1)",
        "List Nat",
    ] {
        assert_eq!(debug_shape(s), None, "{s}");
    }
}

#[test]
fn no_fixture_shows_debug_text_or_metavariables() {
    if crate::data_gate::absent() {
        return;
    }
    let mut debug = Vec::new();
    let mut mvar = Vec::new();
    let names = fixture_names();
    assert!(names.len() > 40, "fixtures: {}", names.len());
    for name in &names {
        let file = elaborate(&source(name));
        let (d, m) = findings(&file);
        debug.extend(d.into_iter().map(|x| format!("{name} {x}")));
        mvar.extend(m.into_iter().map(|x| format!("{name} {x}")));
    }
    assert!(debug.is_empty(), "no-debug-text:\n{}", debug.join("\n"));
    assert!(mvar.is_empty(), "no-metavariable:\n{}", mvar.join("\n"));
}

#[test]
fn fault_debug_error_text_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let file = with_fault(TraceFault::DebugErrorText, || {
        elaborate(&source("gk03_env"))
    });
    let (debug, _) = findings(&file);
    assert!(
        !debug.is_empty(),
        "the planted `Debug` rendering of an elaboration error was not found"
    );
}

#[test]
fn detector_finds_metavariables_in_goals() {
    let view = serde_json::json!({"goals": [{"target": "?m.12 = 0"}], "text": "?m.3"});
    let mut all = Vec::new();
    strings(&view, "", &mut all);
    let hits: Vec<_> = all
        .iter()
        .filter(|(p, s)| p.contains("goals") && s.contains("?m."))
        .collect();
    assert_eq!(hits.len(), 1, "{all:?}");
}

#[test]
fn failed_statement_has_no_trace_and_no_goal() {
    if crate::data_gate::absent() {
        return;
    }
    let mut failed = Vec::new();
    let mut violations = Vec::new();
    for name in fixture_names() {
        let src = source(&name);
        let file = elaborate(&src);
        for (index, decl) in file.decls.iter().enumerate() {
            let has_statement = matches!(
                decl.surface,
                oxilean_parse::Decl::Theorem { .. } | oxilean_parse::Decl::Axiom { .. }
            ) || matches!(
                decl.surface,
                oxilean_parse::Decl::Definition { ty: Some(_), .. }
            );
            if decl.ty.is_some() || !has_statement || decl.tactic_blocks.is_empty() {
                continue;
            }
            let label = format!("{name} {}", decl.name.clone().unwrap_or_default());
            failed.push(label.clone());
            if decl.trace.as_ref().is_some_and(|t| !t.steps.is_empty()) {
                violations.push(format!("{label}: has traced steps"));
            }
            for b in decl.bytes.start..=decl.bytes.end.min(src.len()) {
                if !src.is_char_boundary(b) {
                    continue;
                }
                if let Some(block) = block_at(&file, index, b, true) {
                    if let ProofState::Traced { current, .. } = &block.proof {
                        if !current.goals.is_empty() {
                            violations.push(format!("{label} @{b}: shows a goal"));
                            break;
                        }
                    }
                }
            }
        }
    }
    assert!(
        failed.iter().any(|l| l == "gk11_unknown_field u1"),
        "gk11 u1 must be among the declarations whose statement failed: {failed:?}"
    );
    assert!(
        violations.is_empty(),
        "failed-statement-untraced:\n{}",
        violations.join("\n")
    );
}

#[test]
fn unknown_fields_are_reported_at_the_field_name() {
    if crate::data_gate::absent() {
        return;
    }
    let src = source("gk11_unknown_field");
    let file = elaborate(&src);
    let u1 = file
        .decls
        .iter()
        .position(|d| d.name.as_deref() == Some("u1"))
        .unwrap_or_else(|| panic!("u1 missing"));
    let ranges: Vec<(usize, usize)> = file
        .diagnostics
        .iter()
        .filter(|d| d.decl == Some(u1))
        .map(|d| (d.bytes.start, d.bytes.end))
        .collect();
    // Real Lean (gk11_unknown_field.steps.jsonl): one "Invalid field `foo`" error per field.
    assert_eq!(ranges, vec![(32, 35), (41, 44)]);
    for d in file.diagnostics.iter().filter(|d| d.decl == Some(u1)) {
        assert!(d.message.contains("Invalid field `foo`"), "{}", d.message);
    }
    let block = block_at(&file, u1, file.decls[u1].bytes.start, true)
        .unwrap_or_else(|| panic!("no block for u1"));
    assert!(
        matches!(block.proof, ProofState::Untraced { .. }),
        "u1 must be untraced: {:?}",
        block.proof
    );
    // The cursor on `rfl` (line 2, column 2).
    let shown = snapshot_at(&file, Position::lsp(1, 3));
    assert!(shown.shown_goals().is_empty(), "u1 shows a goal at `rfl`");

    // `exact h.lef` (real Lean: [59,62), the field name, tui-final probe f04_edge).
    let probe = "theorem uf1 (p q : Prop) (h : p ∧ q) : p := by\n  exact h.lef\n";
    let file = elaborate(probe);
    let errors: Vec<(usize, usize)> = file
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("Invalid field `lef`"))
        .map(|d| (d.bytes.start, d.bytes.end))
        .collect();
    assert_eq!(errors, vec![(59, 62)], "{:?}", file.diagnostics);
}
