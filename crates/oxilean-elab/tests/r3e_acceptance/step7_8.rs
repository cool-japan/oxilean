//! Steps 7 and 8 of the round-3 design, compared with Lean's records:
//!
//! - S1-06: after `specialize`, the hypotheses stand in Lean's order (`MVarId.replace`).
//! - S1-14: `apply` fails with Lean's message (`throwApplyError`), at Lean's range.
//! - S1-15: a `#`-command answers with an information message (`#check`: Lean's text at Lean's
//!   range), or names what OxiLean does not run, as an information; its errors are Lean's.
//! - R3-E6 / R3-m1: the header of a declaration shows the kind and name of the declaration inside
//!   its attributes, modifiers and doc comment; an `example` has no name, and `_example_` is on
//!   no surface.

use super::{elab, records};
use oxilean_elab::frontend::{DiagnosticCause, FileElab, Severity};

/// The fixtures of the `specialize` rows.
const SPECIALIZE: &[&str] = &["r3e_d6_classes", "r3g_specialize"];

/// The fixtures of the `apply` rows.
const APPLY: &[&str] = &["r3e_d6_classes", "r3g_apply_fail"];

/// `apply` failures of Lean that OxiLean turns into a named outcome (allowed by the design,
/// counted by `no_false_accusation.rs`), by fixture and 1-based line, with the reason.
const APPLY_NAMED: &[(&str, usize, &str)] = &[(
    "r3g_apply_fail",
    29,
    "`a = b` against `?n = ?n`: whether `a` and `b` are distinct is not certain to OxiLean",
)];

/// The fixtures of the `#`-command rows.
const HASH: &[&str] = &["r3e_d5_status", "r3e_d6_classes", "r3g_hash_commands"];

/// Lean messages of `#`-commands that OxiLean's parser does not reach, by fixture and 1-based
/// line, with the reason.
const HASH_UNREAD: &[(&str, usize, &str)] = &[(
    "r3e_d6_classes",
    46,
    "`#check @c1`: the legacy parser does not read the explicit application `@`",
)];

/// The fixtures of the header rows.
const HEADERS: &[&str] = &["r3e_d5_status", "r3g_decl_heads"];

/// The 1-based line of byte `b` of `src`.
fn line_of(src: &str, b: usize) -> usize {
    src.as_bytes()[..b.min(src.len())]
        .iter()
        .filter(|c| **c == b'\n')
        .count()
        + 1
}

/// The hypothesis names after the step of OxiLean's trace that starts at byte `start`.
fn oxilean_hyps_after(file: &FileElab, start: usize) -> Option<Vec<String>> {
    file.decls
        .iter()
        .filter_map(|d| d.trace.as_ref())
        .flat_map(|t| t.steps.iter())
        .find(|s| s.bytes.is_some_and(|b| b.start == start))
        .and_then(|s| s.goals_after.first())
        .map(|g| g.hyps.iter().flat_map(|h| h.names.clone()).collect())
}

#[test]
fn step_7_specialize_keeps_leans_order() {
    let mut fails = Vec::new();
    let mut compared = 0;
    for fixture in SPECIALIZE {
        let src = records::source(fixture);
        let recs = records::load(fixture);
        let file = elab(&src);
        for tac in recs
            .tactics
            .iter()
            .filter(|t| t.text.starts_with("specialize"))
        {
            let lean: Option<Vec<String>> = tac
                .runs
                .iter()
                .filter_map(|r| recs.step(*r))
                .find_map(|s| s.goals_after.first())
                .map(|g| g.hyp_names.clone());
            let Some(lean) = lean else { continue };
            compared += 1;
            let line = line_of(&src, tac.bytes.0);
            match oxilean_hyps_after(&file, tac.bytes.0) {
                Some(ours) if ours == lean => {}
                Some(ours) => fails.push(format!(
                    "{fixture}:{line} `{}`: Lean {lean:?}, OxiLean {ours:?}",
                    tac.text
                )),
                None => fails.push(format!(
                    "{fixture}:{line} `{}`: OxiLean shows no goal after the step",
                    tac.text
                )),
            }
        }
    }
    assert!(
        compared >= 12,
        "only {compared} `specialize` steps compared"
    );
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn step_7_apply_fails_with_leans_message() {
    let mut fails = Vec::new();
    let mut compared = 0;
    for fixture in APPLY {
        let src = records::source(fixture);
        let recs = records::load(fixture);
        let file = elab(&src);
        for m in recs
            .msgs
            .iter()
            .filter(|m| m.text.starts_with("Tactic `apply` failed"))
        {
            let line = line_of(&src, m.bytes.0);
            let at: Vec<_> = file
                .diagnostics
                .iter()
                .filter(|d| (d.bytes.start, d.bytes.end) == m.bytes)
                .collect();
            if APPLY_NAMED
                .iter()
                .any(|(f, l, _)| f == fixture && *l == line)
            {
                if at.iter().any(|d| d.blame.is_user()) {
                    fails.push(format!("{fixture}:{line}: pinned as named, now charged"));
                }
                continue;
            }
            compared += 1;
            if !at
                .iter()
                .any(|d| d.blame.is_user() && d.severity == Severity::Error && d.message == m.text)
            {
                let shown: Vec<&str> = at.iter().map(|d| d.message.as_str()).collect();
                fails.push(format!(
                    "{fixture}:{line}: Lean says\n{}\nOxiLean says {shown:?}",
                    m.text
                ));
            }
        }
        // No `apply` failure of OxiLean where Lean has none.
        for d in file
            .diagnostics
            .iter()
            .filter(|d| d.blame.is_user() && d.message.starts_with("Tactic `apply` failed"))
        {
            if !recs
                .msgs
                .iter()
                .any(|m| m.severity == "error" && m.bytes == (d.bytes.start, d.bytes.end))
            {
                fails.push(format!(
                    "{fixture}:{}: OxiLean's `apply` failure where Lean reports none: {}",
                    line_of(&src, d.bytes.start),
                    d.message
                ));
            }
        }
    }
    assert!(compared >= 9, "only {compared} `apply` failures compared");
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn step_8_hash_commands_answer_as_lean() {
    let mut fails = Vec::new();
    let mut answers = 0;
    let mut not_run = 0;
    for fixture in HASH {
        let src = records::source(fixture);
        let recs = records::load(fixture);
        let file = elab(&src);
        // Every information of Lean is one of OxiLean at the same range.
        for m in recs.msgs.iter().filter(|m| m.severity == "information") {
            let line = line_of(&src, m.bytes.0);
            if HASH_UNREAD
                .iter()
                .any(|(f, l, _)| f == fixture && *l == line)
            {
                continue;
            }
            let at = file.diagnostics.iter().find(|d| {
                d.severity == Severity::Information && (d.bytes.start, d.bytes.end) == m.bytes
            });
            let command = &src[m.bytes.0..];
            match at {
                None => fails.push(format!(
                    "{fixture}:{line}: no information of OxiLean at Lean's range (Lean: {:?})",
                    m.text
                )),
                Some(d) if command.starts_with("#check") => {
                    answers += 1;
                    if !matches!(d.cause, DiagnosticCause::Answer(_)) || d.message != m.text {
                        fails.push(format!(
                            "{fixture}:{line}: Lean answers {:?}, OxiLean {:?}",
                            m.text, d.message
                        ));
                    }
                }
                Some(d) => {
                    not_run += 1;
                    if !d.message.starts_with("OxiLean does not run `#") || d.blame.is_user() {
                        fails.push(format!(
                            "{fixture}:{line}: not the named outcome: {:?}",
                            d.message
                        ));
                    }
                }
            }
        }
        for (index, decl) in file.decls.iter().enumerate() {
            if !decl.keyword().starts_with('#') {
                continue;
            }
            let line = line_of(&src, decl.bytes.start);
            if decl.name.is_some() {
                fails.push(format!("{fixture}:{line}: a `#`-command with a name"));
            }
            for d in file.diagnostics.iter().filter(|d| d.decl == Some(index)) {
                let lean = recs
                    .msgs
                    .iter()
                    .find(|m| m.bytes == (d.bytes.start, d.bytes.end));
                match d.severity {
                    // An error of a `#`-command is Lean's error, charged to the user.
                    Severity::Error => {
                        let same =
                            lean.is_some_and(|m| m.severity == "error" && m.text == d.message);
                        if !same || !d.blame.is_user() {
                            fails.push(format!(
                                "{fixture}:{line}: an error Lean does not report: {:?}",
                                d.message
                            ));
                        }
                    }
                    Severity::Information => {
                        if lean.is_none_or(|m| m.severity != "information") {
                            fails.push(format!(
                                "{fixture}:{line}: an information where Lean has none: {:?}",
                                d.message
                            ));
                        }
                    }
                    _ => fails.push(format!(
                        "{fixture}:{line}: a `#`-command with a {:?}: {:?}",
                        d.severity, d.message
                    )),
                }
            }
        }
    }
    assert!(answers >= 11, "only {answers} `#check` answers compared");
    assert!(not_run >= 11, "only {not_run} commands not run compared");
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

/// The keyword OxiLean shows for Lean's declaration kind.
fn keyword_of_lean(kind: &str) -> &str {
    match kind {
        "definition" => "def",
        other => other,
    }
}

/// Lean's declaration records of `fixture`: kind, name, 1-based line of the start.
fn lean_decls(fixture: &str) -> Vec<(String, Option<String>, usize)> {
    let path = records::fixtures_dir().join(format!("{fixture}.steps.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["rec"] == "decl")
        .map(|v| {
            (
                v["kind"].as_str().unwrap_or_default().to_string(),
                v["name"].as_str().map(str::to_string),
                v["range"]["start"]["line"].as_u64().unwrap_or(0) as usize + 1,
            )
        })
        .collect()
}

#[test]
fn step_8_headers_name_the_inner_declaration() {
    let mut fails = Vec::new();
    let mut compared = 0;
    for fixture in HEADERS {
        let src = records::source(fixture);
        let file = elab(&src);
        for (kind, name, line) in lean_decls(fixture) {
            let Some(decl) = file
                .decls
                .iter()
                .find(|d| d.range.start.line as usize + 1 == line)
            else {
                fails.push(format!(
                    "{fixture}:{line}: no declaration of OxiLean starts here"
                ));
                continue;
            };
            compared += 1;
            let want = keyword_of_lean(&kind);
            if decl.keyword() != want || decl.name != name {
                fails.push(format!(
                    "{fixture}:{line}: Lean {want} {name:?}, OxiLean {} {:?}",
                    decl.keyword(),
                    decl.name
                ));
            }
        }
        // `set_option … in` and `open … in` (no declaration record of Lean): the theorem inside.
        for (want, name) in [("theorem", "dh12"), ("theorem", "dh13")] {
            if *fixture != "r3g_decl_heads" {
                continue;
            }
            if !file
                .decls
                .iter()
                .any(|d| d.keyword() == want && d.name.as_deref() == Some(name))
            {
                fails.push(format!("{fixture}: no header `{want} {name}`"));
            }
        }
        // R3-m1: the internal key of an `example` is on no surface.
        for d in &file.decls {
            if d.name.as_deref().is_some_and(|n| n.contains("_example")) {
                fails.push(format!("{fixture}: a declaration named {:?}", d.name));
            }
        }
        for d in &file.diagnostics {
            if d.message.contains("_example") {
                fails.push(format!(
                    "{fixture}: a message names `_example`: {}",
                    d.message
                ));
            }
        }
    }
    assert!(compared >= 36, "only {compared} headers compared");
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

/// R3-m4: an unknown name is Lean's error with Lean's text at Lean's range, without a note about
/// Lean's library; the sentence "a constant of Lean's library" is given only for a name Lean's
/// library has (`List.reverse` in `un6`, which Lean accepts).
#[test]
fn unknown_names_are_leans_errors_without_the_library_note() {
    let fixture = "r3g_unknown_names";
    let src = records::source(fixture);
    let recs = records::load(fixture);
    let file = elab(&src);
    let mut fails = Vec::new();
    let mut compared = 0;
    for m in recs.msgs.iter().filter(|m| m.text.starts_with("Unknown ")) {
        compared += 1;
        let line = line_of(&src, m.bytes.0);
        let same = file.diagnostics.iter().any(|d| {
            (d.bytes.start, d.bytes.end) == m.bytes
                && d.blame.is_user()
                && d.severity == Severity::Error
                && d.message == m.text
        });
        if !same {
            fails.push(format!("{fixture}:{line}: Lean says {:?}", m.text));
        }
    }
    for d in &file.diagnostics {
        let line = line_of(&src, d.bytes.start);
        if d.message.contains("Lean's library") && !d.message.contains("`List.reverse`") {
            fails.push(format!("{fixture}:{line}: the library note: {}", d.message));
        }
        if d.blame.is_user()
            && !recs
                .msgs
                .iter()
                .any(|m| m.severity == "error" && m.bytes == (d.bytes.start, d.bytes.end))
        {
            fails.push(format!(
                "{fixture}:{line}: charged where Lean is silent: {}",
                d.message
            ));
        }
    }
    assert_eq!(compared, 7, "Lean's unknown names in {fixture}");
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}
