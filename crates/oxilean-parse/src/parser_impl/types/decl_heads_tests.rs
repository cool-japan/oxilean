//! Declaration heads and the layout of their tactic blocks.
//!
//! Lean saves the position of a command once, at its first token (`withPosition commandParser`
//! in `Lean/Parser/Module.lean`); `declModifiers` (doc comment, attributes, `private`, …) and
//! the trailing `in` of `open … in cmd` save none. The column checks of a tactic block therefore
//! compare with the column of the doc comment, the `@[`, the modifier or the `open`, never with
//! the column of the declaration keyword. The fixture `p14_decl_heads.lean` of the step oracle
//! holds every way a declaration can begin, recorded by real Lean.

use super::*;
use crate::tactic_parser::faults::{with_fault, Fault};

/// Parse every command of `src` the way the frontend does.
fn parse_all(src: &str) -> (Vec<Located<Decl>>, Vec<String>) {
    let mut parser = Parser::from_source(src);
    let mut decls = Vec::new();
    let mut errors = Vec::new();
    while !parser.is_eof() {
        let before = parser.pos;
        match parser.parse_decl() {
            Ok(decl) => decls.push(decl),
            Err(err) => {
                errors.push(format!("{}:{}: {}", err.span.line, err.span.column, err));
                if parser.pos == before || !parser.is_eof() {
                    parser.advance();
                }
            }
        }
    }
    (decls, errors)
}

/// The byte starts of every written tactic of `decls`.
fn tactic_starts(decls: &[Located<Decl>]) -> Vec<usize> {
    decls
        .iter()
        .flat_map(|d| d.value.tactic_blocks())
        .flat_map(|b| b.tactics())
        .map(|w| {
            w.node
                .bytes
                .expect("byte range of a tactic parsed from source")
                .start
        })
        .collect()
}

/// The first number of `"key":[n` in a JSON line.
fn json_first_number(line: &str, key: &str) -> Option<usize> {
    let start = line.find(key)? + key.len();
    let digits: String = line[start..]
        .chars()
        .skip_while(|c| *c == '[' || *c == ' ')
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// The second number of the first `"byte":[s,e]` in a JSON line.
fn json_byte_end(line: &str) -> Option<usize> {
    let start = line.find("\"byte\":[")? + "\"byte\":[".len();
    let rest = &line[start..];
    let comma = rest.find(',')?;
    let end = rest.find(']')?;
    rest[comma + 1..end].trim().parse().ok()
}

/// One command of a fixture as Lean's records give it.
#[derive(Debug)]
struct LeanCommand {
    /// The `decl` name, or the command kind.
    label: String,
    /// The command's byte range.
    bytes: (usize, usize),
    /// The number of written tactics Lean records in it.
    tactics: usize,
}

/// Lean's commands of a `.steps.jsonl` record file, with their written-tactic counts.
fn lean_commands(jsonl: &str) -> Vec<LeanCommand> {
    let mut commands: Vec<(usize, LeanCommand)> = Vec::new();
    let mut tactics: Vec<usize> = Vec::new();
    for line in jsonl.lines() {
        let is_decl = line.starts_with("{\"rec\":\"decl\"");
        let is_cmd = line.starts_with("{\"rec\":\"cmd\"");
        if is_decl || is_cmd {
            let cmd = json_first_number(line, "\"cmd\":").expect("command index");
            let start = json_first_number(line, "\"byte\":").expect("command range");
            let end = json_byte_end(line).expect("command range");
            let key = if is_decl {
                "\"name\":\""
            } else {
                "\"kind\":\""
            };
            let label = line
                .find(key)
                .map(|at| {
                    let rest = &line[at + key.len()..];
                    rest[..rest.find('"').unwrap_or(rest.len())].to_string()
                })
                .unwrap_or_default();
            commands.push((
                cmd,
                LeanCommand {
                    label,
                    bytes: (start, end),
                    tactics: 0,
                },
            ));
        } else if line.starts_with("{\"rec\":\"tactic\"") {
            tactics.push(json_first_number(line, "\"cmd\":").expect("tactic command"));
        }
    }
    for cmd in tactics {
        if let Some((_, command)) = commands.iter_mut().find(|(i, _)| *i == cmd) {
            command.tactics += 1;
        }
    }
    commands.sort_by_key(|(i, _)| *i);
    commands.into_iter().map(|(_, c)| c).collect()
}

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("oxilean-elab")
        .join("tests")
        .join("fixtures")
        .join("steps")
        .join(name)
}

/// The commands of `p14_decl_heads` whose number of written tactics differs from Lean's
/// (`label: lean N, ours M`), and the parse errors.
fn decl_heads_report() -> (Vec<String>, Vec<String>) {
    let src = std::fs::read_to_string(fixture_path("p14_decl_heads.lean")).expect("fixture");
    let jsonl =
        std::fs::read_to_string(fixture_path("p14_decl_heads.steps.jsonl")).expect("records");
    let commands = lean_commands(&jsonl);
    assert!(commands.len() >= 29, "{} commands recorded", commands.len());
    let (decls, errors) = parse_all(&src);
    let starts = tactic_starts(&decls);
    let mut differ = Vec::new();
    for command in &commands {
        let ours = starts
            .iter()
            .filter(|s| **s >= command.bytes.0 && **s < command.bytes.1)
            .count();
        if ours != command.tactics {
            differ.push(format!(
                "{}: lean {}, ours {ours}",
                command.label, command.tactics
            ));
        }
    }
    (differ, errors)
}

/// Every command of `p14_decl_heads` (zero-tactic commands included) is read with Lean's number
/// of written tactics, and without a parse error (real Lean reports none).
#[test]
fn every_declaration_head_keeps_leans_tactics() {
    let (differ, errors) = decl_heads_report();
    assert!(errors.is_empty(), "parse errors: {errors:?}");
    assert!(
        differ.is_empty(),
        "tactic counts differ from Lean: {differ:?}"
    );
}

/// Planted fault: an inner command that saves its own position (the parser before Lean's rule
/// was ported) empties the blocks of every declaration whose keyword stands right of the
/// command's first token; the comparison must see each of them.
#[test]
fn planted_fault_inner_command_position_is_caught() {
    let (differ, _errors) = with_fault(Fault::InnerCommandOwnPosition, decl_heads_report);
    assert_eq!(
        differ,
        vec![
            "h1: lean 5, ours 0".to_string(),
            "h3: lean 1, ours 0".to_string(),
            "h5: lean 1, ours 0".to_string(),
            // `Ns.h8` leaves `constructor` unread: the `namespace` block fails and its first
            // declaration is lost with it.
            "Ns.h7: lean 1, ours 0".to_string(),
            "Ns.h8: lean 5, ours 0".to_string(),
            "h12: lean 1, ours 0".to_string(),
            "h13: lean 1, ours 0".to_string(),
            "h17: lean 1, ours 0".to_string(),
            "h19: lean 1, ours 0".to_string(),
            "Lean.Parser.Command.in: lean 1, ours 0".to_string(),
            "Lean.Parser.Command.in: lean 1, ours 0".to_string(),
            "Lean.Parser.Command.in: lean 1, ours 0".to_string(),
            "h23: lean 1, ours 0".to_string(),
            "h24: lean 1, ours 0".to_string(),
        ]
    );
}

/// The names of the attributes of `@[…] decl`.
fn attribute_names(src: &str) -> Result<Vec<String>, String> {
    let mut parser = Parser::from_source(src);
    match parser.parse_decl() {
        Ok(decl) => match decl.value {
            Decl::Attribute { attrs, .. } => Ok(attrs),
            other => Err(format!("not an attribute declaration: {other:?}")),
        },
        Err(e) => Err(format!("{e}")),
    }
}

#[test]
fn attribute_instances_take_their_arguments() {
    let cases: &[(&str, &[&str])] = &[
        ("@[simp] theorem t : True := trivial", &["simp"]),
        (
            "@[simp, reducible] def d : Nat := 1",
            &["simp", "reducible"],
        ),
        ("@[simp high] theorem t : True := trivial", &["simp"]),
        ("@[simp ←] theorem t : True := trivial", &["simp"]),
        ("@[local simp] theorem t : True := trivial", &["simp"]),
        ("@[scoped simp] theorem t : True := trivial", &["simp"]),
        (
            "@[deprecated \"use u\" (since := \"2026-01-01\")] theorem t : True := trivial",
            &["deprecated"],
        ),
        (
            "@[to_additive (attr := simp) add_t \"doc\"] theorem t : True := trivial",
            &["to_additive"],
        ),
        ("@[instance] def i : Inhabited Nat := ⟨0⟩", &["instance"]),
        (
            "@[simp, ext 100, local instance] def d : Nat := 1",
            &["simp", "ext", "instance"],
        ),
    ];
    for (src, names) in cases {
        let expected: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        assert_eq!(attribute_names(src), Ok(expected), "{src}");
    }
}

#[test]
fn an_empty_or_unclosed_attribute_list_is_an_error() {
    for src in [
        "@[] theorem t : True := trivial",
        "@[simp, ] theorem t : True := trivial",
        "@[simp theorem t : True := trivial",
    ] {
        assert!(attribute_names(src).is_err(), "{src}");
    }
}

/// The tactic counts of single declarations, beside the fixture: an attribute or a modifier left
/// of the keyword, `open … in` before it, and a block that is empty in Lean's reading too (its
/// first tactic stands in the command's column).
#[test]
fn the_saved_position_is_the_commands_first_column() {
    let count = |src: &str| -> usize {
        let (decls, _) = parse_all(src);
        decls
            .iter()
            .flat_map(|d| d.value.tactic_blocks())
            .map(|b| b.tactic_count())
            .sum()
    };
    assert_eq!(
        count("@[simp] theorem a : True ∧ True := by\n  constructor\n  · trivial\n  · trivial\n"),
        5
    );
    assert_eq!(
        count("/-- d -/ @[simp] theorem a : True := by\n  trivial\n"),
        1
    );
    assert_eq!(
        count("@[simp] private theorem a : True := by\n  trivial\n"),
        1
    );
    assert_eq!(
        count("open Nat in @[simp] theorem a : True := by\n  trivial\n"),
        1
    );
    assert_eq!(
        count("open Nat in\n@[simp] theorem a : True := by\n  trivial\n"),
        1
    );
    assert_eq!(
        count("set_option maxHeartbeats 400000 in @[simp] theorem a : True := by\n  trivial\n"),
        1
    );
    assert_eq!(
        count("@[simp] theorem a (p : Prop) (hp : p) : True → p := fun _ => by\n  exact hp\n"),
        1
    );
    // Lean: `by` followed by nothing indented past the `@`: an empty block (and `trivial` is
    // read as the next command, a parse error).
    assert_eq!(count("@[simp] theorem a : True := by\ntrivial\n"), 0);
}

/// Inside a tactic sequence `set_option … in tacs` stays a tactic (it is no declaration head
/// there).
#[test]
fn set_option_in_inside_a_block_is_a_tactic() {
    let src = "theorem a : True := by\n  skip\n  set_option maxRecDepth 100 in\n  trivial\n";
    let (decls, errors) = parse_all(src);
    assert!(errors.is_empty(), "{errors:?}");
    let blocks: Vec<_> = decls.iter().flat_map(|d| d.value.tactic_blocks()).collect();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].seq.items.len(), 2, "{:?}", blocks[0].step_texts());
}

/// The tactic texts of every `by` block of `src`, one list per block (nested blocks after their
/// parent).
fn block_texts(src: &str) -> Vec<Vec<String>> {
    let (decls, errors) = parse_all(src);
    assert!(errors.is_empty(), "{errors:?}");
    let mut out = Vec::new();
    for top in decls.iter().flat_map(|d| d.value.tactic_blocks()) {
        out.push(top.step_texts());
        for nested in top.nested_blocks() {
            out.push(nested.step_texts());
        }
    }
    out
}

/// The body of a term-mode `suffices` on the next line, in the column of `suffices`, is no
/// argument of the `from` term (Lean: `withPosition("suffices " sufficesDecl)` with
/// `checkColGt` application arguments; the body is `optSemicolon term`). Real Lean's record
/// (`tui-r2-parse-work/lean/r2_layout_terms.steps.jsonl`, `s1`): the body's block holds
/// `exact h hq`. The parser reads the body (Lean's `optSemicolon`, ported in round 3), and its
/// block holds that tactic.
#[test]
fn a_suffices_body_on_the_next_line_is_not_an_argument() {
    let src = "theorem s1 (p q : Prop) (hq : q) (h : q → p) : q → p :=\n  suffices hp : True → p from fun _ => hp trivial\n  fun _ => by\n  exact h hq\n";
    assert_eq!(block_texts(src), vec![vec!["exact h hq".to_string()]]);
}

/// A body of a term-mode `have` / `let` / `suffices` on the next line (Lean's `optSemicolon`:
/// `;` or a line break), and the errors where neither stands before it (real Lean:
/// `tui-r3-parse-work/p4/a_layout.lean`, `a_same_line.lean`, `a_bad.lean`).
#[test]
fn a_local_declaration_body_follows_a_semicolon_or_a_line_break() {
    let ok = [
        "theorem a1 (p : Prop) (hp : p) : p :=\n  have h : p := hp\n  h\n",
        "theorem a2 (p q : Prop) (hp : p) (hq : q) : p \u{2227} q :=\n  have h1 : p := hp\n  have h2 : q := hq\n  \u{27e8}h1, h2\u{27e9}\n",
        "def a3 (n : Nat) : Nat :=\n  let m := n\n  m\n",
        "theorem a4 (p : Prop) (hp : p) : p :=\n  suffices h : p from h\n  hp\n",
        "theorem a6 (p : Prop) (hp : p) : p :=\n  have : p := hp\n  this\n",
        "def a7 (n : Nat) : Nat :=\n  let m : Nat := n; m\n",
        "theorem a8 (p q : Prop) (hp : p) (f : p \u{2192} q) : q :=\n  have h : q := f\n    hp\n  h\n",
        "def s4 : Nat := have h : Nat := 1 + 1\n h\n",
        "def s5 : Nat :=\n  have h : Nat := 2\n h\n",
    ];
    for src in ok {
        let (decls, errors) = parse_all(src);
        assert!(errors.is_empty(), "{src}: {errors:?}");
        assert_eq!(decls.len(), 1, "{src}");
    }
    let bad: &[(&str, &str)] = &[
        (
            "def s1 : Nat := have h : Nat := 1 + 1 show Nat from h\n",
            "1:39: parse error at line 1, column 39: expected ';' or line break",
        ),
        (
            "def s2 : Nat := let m := 1 + 1 show Nat from m\n",
            "1:32: parse error at line 1, column 32: expected ';' or line break",
        ),
        (
            "theorem s3 (p : Prop) (hp : p) : p := suffices h : p from h show p from hp\n",
            "1:61: parse error at line 1, column 61: expected ';' or line break",
        ),
    ];
    for (src, expected) in bad {
        let (_, errors) = parse_all(src);
        assert_eq!(errors.first().map(String::as_str), Some(*expected), "{src}");
    }
}

/// A `,` after the body of a `fun` in a tactic argument ends the tactic: the binders of `fun`
/// close at `=>` (those of `∀` / `∃` at their `,`). Real Lean's record (same file, `s2`, `s3`):
/// two blocks, `exact fun x => x` and `trivial`.
#[test]
fn a_comma_after_a_fun_body_ends_the_tactic() {
    for (src, first) in [
        (
            "theorem s2 : (True → True) ∧ True :=\n  ⟨by\n    exact fun x => x, by\n    trivial⟩\n",
            "exact fun x => x",
        ),
        (
            "theorem s3 : (∀ n : Nat, n = n) ∧ True :=\n  ⟨by\n    exact fun n => rfl, by\n    trivial⟩\n",
            "exact fun n => rfl",
        ),
    ] {
        assert_eq!(
            block_texts(src),
            vec![vec![first.to_string()], vec!["trivial".to_string()]],
            "{src}"
        );
    }
    // Before the separator the binder's `,` and `:` belong to the term.
    assert_eq!(
        block_texts(
            "theorem t : True := by\n  obtain ⟨x, hx⟩ : ∃ x : Nat, x = x := ⟨0, rfl⟩\n  trivial\n"
        ),
        vec![vec![
            "obtain ⟨x, hx⟩ : ∃ x : Nat, x = x := ⟨0, rfl⟩".to_string(),
            "trivial".to_string()
        ]]
    );
    assert_eq!(
        block_texts("theorem t : ∃ n : Nat, n = n := by\n  exact ⟨0, rfl⟩\n"),
        vec![vec!["exact ⟨0, rfl⟩".to_string()]]
    );
    assert_eq!(
        block_texts("theorem t : True := by\n  refine (fun h : ∀ x : Nat, x = x => trivial) (fun _ => rfl)\n"),
        vec![vec!["refine (fun h : ∀ x : Nat, x = x => trivial) (fun _ => rfl)".to_string()]]
    );
}

/// A `,` inside notation brackets the term grammar has no token for (`⁅a, b⁆`) belongs to the
/// notation, also after the binders of `∀` have closed.
#[test]
fn a_comma_inside_notation_brackets_does_not_end_the_tactic() {
    assert_eq!(
        block_texts("theorem t : True := by\n  have h : ∀ x m, ⁅x, m⁆ = 0 := foo\n  trivial\n"),
        vec![vec![
            "have h : ∀ x m, ⁅x, m⁆ = 0 := foo".to_string(),
            "trivial".to_string()
        ]]
    );
}
