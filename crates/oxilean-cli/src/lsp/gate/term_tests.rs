//! G-c (step 3a): hover, go-to-definition, references and document highlight through the
//! shipped server loop (`run_server_with_io`, the production dispatcher), answered from the term
//! information of the info tree. Each check returns `Err(why)`; two planted faults must make
//! checks fail:
//! - `ServerFaults::code_point_columns` (the term queries read `character` as code points): the
//!   hover on the non-ASCII line lands one UTF-16 unit too far, after `y`;
//! - `TraceFault::TermRefShadowed` (a reference resolves to the outermost local of its name):
//!   go-to-definition of the shadowing `h` goes to the parameter `h`, and the references of the
//!   parameter take in the uses of the shadowing one.

use super::harness::Editor;
use super::oracle::{find, lsp_position};
use crate::lsp::server::ServerOptions;
use oxilean_elab::tactic::trace::TraceFault;
use serde_json::{json, Value};

const URI: &str = "file:///gate/Terms.lean";

/// A local used twice, a constant of the file used twice, a parameter shadowed by a `fun`
/// binder, and a line with a character outside the BMP (`𝔸`, two UTF-16 units) before `y`.
const SRC: &str = "def double (n : Nat) : Nat := Nat.add n n
theorem double_eq (m : Nat) : double m = double m := rfl
theorem shadow (p : Prop) (h : p) : p → p :=
  fun h => h
def uni (x𝔸 : Nat) (y : Nat) : Nat := Nat.add y x𝔸
";

fn doc_pos(byte: usize) -> Value {
    let (line, character) = lsp_position(SRC, byte);
    json!({"textDocument": {"uri": URI}, "position": {"line": line, "character": character}})
}

/// The LSP range of the bytes `start..start + len`.
fn range_of(start: usize, len: usize) -> Value {
    let (l0, c0) = lsp_position(SRC, start);
    let (l1, c1) = lsp_position(SRC, start + len);
    json!({"start": {"line": l0, "character": c0}, "end": {"line": l1, "character": c1}})
}

fn start(options: ServerOptions, fault: Option<TraceFault>) -> Editor {
    let mut editor = Editor::start_with_trace_fault(options, fault);
    editor.open(URI, SRC);
    editor
}

fn hover(editor: &mut Editor, byte: usize) -> Result<(String, Value), String> {
    let id = editor.request("textDocument/hover", doc_pos(byte));
    let answer = editor.response(id).ok_or("hover not answered")?;
    let value = answer["contents"]["value"]
        .as_str()
        .ok_or_else(|| format!("no hover at byte {byte}: {answer}"))?
        .to_string();
    Ok((value, answer["range"].clone()))
}

fn expect_hover(
    editor: &mut Editor,
    byte: usize,
    text: &str,
    range: Value,
    what: &str,
) -> Result<(), String> {
    let (value, got) = hover(editor, byte)?;
    if !value.contains(text) || got != range {
        return Err(format!(
            "hover on {what}: {value:?} at {got}, expected {text:?} at {range}"
        ));
    }
    Ok(())
}

/// Hover on a term (an application: its printed form and type), on a binder (its type) and on
/// a reference on a non-ASCII line.
fn check_hover(options: ServerOptions) -> Result<(), String> {
    let mut editor = start(options, None);
    // The space inside `Nat.add n n` is in the application only.
    let app = find(SRC, "Nat.add n n", 0);
    expect_hover(
        &mut editor,
        app + "Nat.add n".len(),
        // Lean's field notation: `Nat.add n n` prints as `n.add n`.
        "n.add n : Nat",
        range_of(app, "Nat.add n n".len()),
        "the application",
    )?;
    let binder = find(SRC, "n : Nat", 0);
    expect_hover(
        &mut editor,
        binder,
        "n : Nat",
        range_of(binder, 1),
        "the binder n",
    )?;
    expect_hover(
        &mut editor,
        find(SRC, "h : p", 0),
        "h : p",
        range_of(find(SRC, "h : p", 0), 1),
        "the binder h",
    )?;
    // `y` after `x𝔸`: its UTF-16 column differs from its code point column.
    let y = find(SRC, "add y", 0) + "add ".len();
    let (_, units) = lsp_position(SRC, y);
    let points = SRC[..y]
        .rsplit('\n')
        .next()
        .map_or(0, |l| l.chars().count()) as u32;
    if units == points {
        return Err("the non-ASCII line does not exercise UTF-16".to_string());
    }
    expect_hover(
        &mut editor,
        y,
        "y : Nat",
        range_of(y, 1),
        "y (non-ASCII line)",
    )?;
    editor.finish()
}

fn locations(answer: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = answer
        .as_array()
        .map(|a| a.iter().map(|l| l["range"].clone()).collect())
        .unwrap_or_default();
    out.sort_by_key(|r| r.to_string());
    out
}

fn sorted(mut ranges: Vec<Value>) -> Vec<Value> {
    ranges.sort_by_key(|r| r.to_string());
    ranges
}

/// Go-to-definition and references of a local (the shadowing `h`, the parameter `h`, the
/// parameter `n`) and of a constant of the file (`double`); document highlight of `n`.
fn check_definition_and_references(
    options: ServerOptions,
    fault: Option<TraceFault>,
) -> Result<(), String> {
    let mut editor = start(options, fault);
    // The body `h` of `fun h => h` is the `fun` binder's, not the parameter's.
    let fun_h = find(SRC, "fun h", 0) + "fun ".len();
    let use_h = find(SRC, "=> h", 0) + "=> ".len();
    let id = editor.request("textDocument/definition", doc_pos(use_h));
    let def = editor.response(id).ok_or("definition not answered")?;
    if def["uri"] != json!(URI) || def["range"] != range_of(fun_h, 1) {
        return Err(format!("definition of the shadowing h: {def}"));
    }
    // The parameter `h` has no reference: the body's `h` is another local.
    let param_h = find(SRC, "h : p", 0);
    let id = editor.request(
        "textDocument/references",
        json!({"textDocument": {"uri": URI}, "position": doc_pos(param_h)["position"],
               "context": {"includeDeclaration": true}}),
    );
    let refs = locations(&editor.response(id).ok_or("references not answered")?);
    if refs != vec![range_of(param_h, 1)] {
        return Err(format!("references of the parameter h: {refs:?}"));
    }
    // `n`: its binder and its two uses.
    let n = find(SRC, "n : Nat", 0);
    let uses = [find(SRC, "add n n", 0) + 4, find(SRC, "add n n", 0) + 6];
    let id = editor.request(
        "textDocument/references",
        json!({"textDocument": {"uri": URI}, "position": doc_pos(uses[1])["position"],
               "context": {"includeDeclaration": true}}),
    );
    let refs = locations(&editor.response(id).ok_or("references not answered")?);
    let expected = sorted(vec![
        range_of(n, 1),
        range_of(uses[0], 1),
        range_of(uses[1], 1),
    ]);
    if refs != expected {
        return Err(format!("references of n: {refs:?}, expected {expected:?}"));
    }
    let id = editor.request("textDocument/documentHighlight", doc_pos(uses[0]));
    let highlights = locations(&editor.response(id).ok_or("highlight not answered")?);
    if highlights != expected {
        return Err(format!("highlights of n: {highlights:?}"));
    }
    let id = editor.request("textDocument/definition", doc_pos(uses[0]));
    let def = editor.response(id).ok_or("definition not answered")?;
    if def["range"] != range_of(n, 1) {
        return Err(format!("definition of n: {def}"));
    }
    // `double`: declared on line 0, used twice on line 1.
    let decl = find(SRC, "double", 0);
    let use_a = find(SRC, "double m", 0);
    let use_b = find(SRC, "double m", 1);
    let id = editor.request("textDocument/definition", doc_pos(use_b));
    let def = editor.response(id).ok_or("definition not answered")?;
    if def["range"] != range_of(decl, "double".len()) {
        return Err(format!("definition of double: {def}"));
    }
    let id = editor.request(
        "textDocument/references",
        json!({"textDocument": {"uri": URI}, "position": doc_pos(use_a)["position"],
               "context": {"includeDeclaration": false}}),
    );
    let refs = locations(&editor.response(id).ok_or("references not answered")?);
    let expected = sorted(vec![
        range_of(use_a, "double".len()),
        range_of(use_b, "double".len()),
    ]);
    if refs != expected {
        return Err(format!(
            "references of double: {refs:?}, expected {expected:?}"
        ));
    }
    editor.finish()
}

#[test]
fn hover_shows_term_and_binder_types() {
    if let Err(e) = check_hover(ServerOptions::default()) {
        panic!("{e}");
    }
}

#[test]
fn definition_and_references_follow_binders() {
    if let Err(e) = check_definition_and_references(ServerOptions::default(), None) {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_code_point_columns_breaks_hover() {
    let mut options = ServerOptions::default();
    options.faults.code_point_columns = true;
    let result = check_hover(options);
    assert!(
        result
            .as_ref()
            .is_err_and(|e| e.contains("non-ASCII line") || e.contains("no hover")),
        "the hover check passed (or failed elsewhere) with columns read as code points: {result:?}"
    );
}

#[test]
fn planted_fault_ref_shadowed_breaks_definition() {
    let result = check_definition_and_references(
        ServerOptions::default(),
        Some(TraceFault::TermRefShadowed),
    );
    assert!(
        result.as_ref().is_err_and(|e| e.contains("shadowing h")),
        "go-to-definition passed with references resolved to the shadowed local: {result:?}"
    );
}
