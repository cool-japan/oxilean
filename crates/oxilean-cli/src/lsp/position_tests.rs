//! LSP positions on lines with non-ASCII text: a column counts UTF-16 code units, and every
//! feature that reads the text of a line at a column must turn it into a byte offset by the
//! mapper's rules (before, these sites sliced the line at the column itself, which panics in
//! the middle of a multi-byte character and reads the wrong text after one).

use super::completion::{infer_expected_type, CompletionEngine};
use super::document::{line_byte, line_column, Document};
use super::lsp_types::Position;
use oxilean_kernel::Environment;

fn doc(text: &str) -> Document {
    Document::new("file:///t.lean", 1, text)
}

#[test]
fn line_columns_round_trip_through_bytes() {
    let line = "∀ h₁ : 𝔸, ab";
    // ∀ = 1 unit (3 bytes), ₁ = 1 unit (3 bytes), 𝔸 = 2 units (4 bytes).
    assert_eq!(line_byte(line, 2), "∀ ".len());
    assert_eq!(line_byte(line, 4), "∀ h₁".len());
    assert_eq!(line_byte(line, 7), "∀ h₁ : ".len());
    assert_eq!(
        line_byte(line, 8),
        "∀ h₁ : 𝔸".len(),
        "inside the pair: rounds up"
    );
    assert_eq!(line_byte(line, 99), line.len());
    for (b, _) in line.char_indices() {
        assert_eq!(line_byte(line, line_column(line, b)), b);
    }
}

#[test]
fn completion_prefix_after_non_ascii() {
    let env = Environment::new();
    let engine = CompletionEngine::new(&env);
    let d = doc("∀ ab");
    // Cursor after `ab`: UTF-16 column 4 (byte 6).
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 4)), "ab");
    // Cursor right after `∀` (column 1, inside its bytes if read as a byte offset): no panic.
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 1)), "");
    let _ = engine.determine_context(&d, &Position::new(0, 1));
}

#[test]
fn expected_type_after_non_ascii() {
    let d = doc("def f (h₁ : Nat) : ");
    // Must not panic at a column inside `₁`'s bytes, and reads the text before the cursor.
    let _ = infer_expected_type(&d, &Position::new(0, 9));
    let info = infer_expected_type(&d, &Position::new(0, 15));
    assert!(info.is_some());
}

#[test]
fn word_range_counts_utf16_columns() {
    let d = doc("⟨x, foo⟩");
    // `foo` starts after `⟨x, ` = 4 UTF-16 units (6 bytes).
    let (word, range) = match d.word_at_position(&Position::new(0, 5)) {
        Some(w) => w,
        None => panic!("no word at the cursor"),
    };
    assert_eq!(word, "foo");
    assert_eq!((range.start.character, range.end.character), (4, 7));
}

#[test]
fn token_ranges_count_utf16_columns_after_astral_characters() {
    // `x𝔸` is one identifier of 3 UTF-16 units (𝔸 is a surrogate pair); the second occurrence
    // starts at column 4. Lexer spans count characters (the second starts at character 3).
    let content = "x𝔸 x𝔸";
    let data = super::server::compute_semantic_tokens_data(content, &Environment::new());
    // Relative encoding: (delta_line, delta_start, length, type, modifiers) per token.
    let starts_and_lengths: Vec<(u32, u32)> = data.chunks(5).map(|c| (c[1], c[2])).collect();
    assert_eq!(starts_and_lengths, vec![(0, 3), (4, 3)]);
}

// ── GK-m06: Lean's identifier rule for completion and signature help ─────────────────────

/// A server with the axioms `names` in its environment and `text` open as `file:///m06.lean`.
fn server_with(names: &[&str], text: &str) -> super::lsp_server::LspServer {
    use oxilean_kernel::{Declaration, Expr, Level, Name};
    let mut server = super::lsp_server::LspServer::new();
    for n in names {
        server
            .env
            .add(Declaration::Axiom {
                name: Name::str(*n),
                univ_params: vec![],
                ty: Expr::Sort(Level::zero()),
            })
            .unwrap_or_else(|e| panic!("{n}: {e:?}"));
    }
    server
        .document_store
        .open_document("file:///m06.lean", 1, text);
    server
}

fn labels(server: &super::lsp_server::LspServer, pos: Position) -> Vec<String> {
    server
        .get_completions_at("file:///m06.lean", &pos)
        .into_iter()
        .map(|i| i.label)
        .collect()
}

#[test]
fn completion_prefix_follows_the_identifier_rule() {
    let env = Environment::new();
    let engine = CompletionEngine::new(&env);
    // `₁` continues a name; `𝔸` (outside the BMP: two UTF-16 units) is letter-like.
    let d = doc("  exact h₁ (x𝔸₂");
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 10)), "h₁");
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 9)), "h");
    // `x𝔸₂` ends at column 12 + 1 + 2 + 1 = 16.
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 16)), "x𝔸₂");
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 15)), "x𝔸");
    // Inside `𝔸`'s pair the column rounds up: still a whole character.
    assert_eq!(engine.extract_prefix(&d, &Position::new(0, 14)), "x𝔸");
}

#[test]
fn server_completion_reads_the_whole_identifier() {
    let server = server_with(
        &["h₁", "h₁₂", "h₂", "x𝔸₁", "x𝔸₂"],
        "  exact h₁\n  exact x𝔸\n",
    );
    // After `h₁`: the prefix is `h₁`, not `` (cut at `₁`) nor `h`.
    let after_h1 = labels(&server, Position::new(0, 10));
    assert!(after_h1.contains(&"h₁".to_string()), "{after_h1:?}");
    assert!(after_h1.contains(&"h₁₂".to_string()), "{after_h1:?}");
    assert!(!after_h1.contains(&"h₂".to_string()), "{after_h1:?}");
    assert!(!after_h1.contains(&"theorem".to_string()), "{after_h1:?}");
    // After `x𝔸` (column 2 + 6 + 3 = 11).
    let after_xa = labels(&server, Position::new(1, 11));
    let mut xa: Vec<&String> = after_xa.iter().filter(|l| l.starts_with('x')).collect();
    xa.sort();
    assert_eq!(xa, vec!["x𝔸₁", "x𝔸₂"], "{after_xa:?}");
    assert!(!after_xa.contains(&"h₁".to_string()), "{after_xa:?}");
}

#[test]
fn signature_help_reads_the_whole_function_name() {
    let text = "  exact f₁(a, b\n  exact g𝔸(a\n";
    let server = server_with(&["f₁", "g𝔸"], text);
    let help = |line: u32, character: u32| {
        let params = super::json_rpc::JsonValue::Object(vec![
            (
                "textDocument".to_string(),
                super::json_rpc::JsonValue::Object(vec![(
                    "uri".to_string(),
                    super::json_rpc::JsonValue::String("file:///m06.lean".to_string()),
                )]),
            ),
            (
                "position".to_string(),
                Position::new(line, character).to_json(),
            ),
        ]);
        server.handle_signature_help(&params)
    };
    // `  exact f₁(a, b`: the end is column 15.
    let f = help(0, 15);
    let label = f
        .get("signatures")
        .and_then(|s| s.as_array())
        .and_then(|a| a.first())
        .and_then(|s| s.get("label"))
        .and_then(|l| l.as_str())
        .map(str::to_string);
    assert_eq!(label.as_deref(), Some("f₁ (...)"), "{f:?}");
    assert_eq!(
        f.get("activeParameter").and_then(|v| v.as_i64()),
        Some(1),
        "{f:?}"
    );
    // `  exact g𝔸(a`: `g𝔸` is 3 units, so the end is column 2 + 6 + 3 + 2 = 13.
    let g = help(1, 13);
    let label = g
        .get("signatures")
        .and_then(|s| s.as_array())
        .and_then(|a| a.first())
        .and_then(|s| s.get("label"))
        .and_then(|l| l.as_str())
        .map(str::to_string);
    assert_eq!(label.as_deref(), Some("g𝔸 (...)"), "{g:?}");
}

#[test]
fn call_hierarchy_occurrences_stand_alone_by_characters_and_count_utf16() {
    use super::call_hierarchy::find_references_to;
    // `h₁` does not contain the name `h`; `𝔸` before `h` counts two UTF-16 units.
    let refs = find_references_to("h₁ h 𝔸 h\n", "h");
    let cols: Vec<(u32, u32)> = refs
        .iter()
        .map(|r| (r.start.character, r.end.character))
        .collect();
    assert_eq!(cols, vec![(3, 4), (8, 9)]);
}
