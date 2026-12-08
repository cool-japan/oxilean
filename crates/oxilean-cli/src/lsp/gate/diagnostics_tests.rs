//! GK-B12: the published diagnostics are exactly the frontend's. Every fixture of the step
//! oracle is opened in the shipped server; each published diagnostic must be one of the
//! diagnostics of the frontend's `FileElab` for the same text (message and start position),
//! and none may be a `lexer error` of the old token-level pass (it called every `·`, `⟨`,
//! subscript and character outside the BMP an unexpected character). The planted fault
//! `ServerFaults::legacy_lexer_diagnostics` restores the old pass and must be caught.

use super::harness::{fixtures_dir, Editor};
use crate::lsp::analysis::lsp_diagnostics;
use crate::lsp::infoview::Elaborations;
use crate::lsp::server::ServerOptions;
use serde_json::Value;

/// `(message, line, character)` of a diagnostic.
type Key = (String, u64, u64);

fn key_of(d: &Value) -> Key {
    (
        d["message"].as_str().unwrap_or_default().to_string(),
        d["range"]["start"]["line"].as_u64().unwrap_or(u64::MAX),
        d["range"]["start"]["character"]
            .as_u64()
            .unwrap_or(u64::MAX),
    )
}

/// Every fixture name (without `.lean`), sorted.
fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    name.strip_suffix(".lean").map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn check_diagnostics_are_the_frontends(options: ServerOptions) -> Result<usize, String> {
    let names = fixture_names();
    if names.len() < 18 {
        return Err(format!("only {} fixtures found", names.len()));
    }
    let mut editor = Editor::start(options);
    let mut reference = Elaborations::new();
    let mut compared = 0usize;
    for name in &names {
        let path = fixtures_dir().join(format!("{name}.lean"));
        let src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let uri = format!("file:///gate/diag/{name}.lean");
        editor.open(&uri, &src);
        let published = editor
            .next_diagnostics(&uri)
            .ok_or_else(|| format!("{name}: no diagnostics published"))?;
        reference.elaborate(&uri, &src);
        let expected: Vec<Key> = reference
            .get(&uri)
            .map(|s| lsp_diagnostics(s.file()))
            .unwrap_or_default()
            .iter()
            .map(|d| {
                (
                    d.message.clone(),
                    u64::from(d.range.start.line),
                    u64::from(d.range.start.character),
                )
            })
            .collect();
        for d in published["diagnostics"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let k = key_of(&d);
            if k.0.starts_with("lexer error") {
                return Err(format!("{name}: a lexer-pass error was published: {d}"));
            }
            // The note of a cut list (oxilean.maxDiagnostics) is the server's own.
            if d["severity"] == 3 && k.0.contains("are not shown") {
                continue;
            }
            if !expected.contains(&k) {
                return Err(format!(
                    "{name}: published diagnostic {d} is not a diagnostic of the frontend"
                ));
            }
            compared += 1;
        }
    }
    editor.finish()?;
    Ok(compared)
}

#[test]
fn published_diagnostics_are_the_frontends_on_every_fixture() {
    if crate::test_data::absent() {
        return;
    }
    match check_diagnostics_are_the_frontends(ServerOptions::default()) {
        Ok(n) => assert!(n > 0, "no diagnostic compared"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn planted_fault_legacy_lexer_pass_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = ServerOptions::default();
    options.faults.legacy_lexer_diagnostics = true;
    let result = check_diagnostics_are_the_frontends(options);
    assert!(
        result.is_err(),
        "the diagnostics check passed with the old lexer pass restored"
    );
}
