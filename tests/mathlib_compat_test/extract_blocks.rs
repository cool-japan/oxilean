//! Declarations whose body belongs to the statement: `structure`, `class`,
//! `inductive` and `alias`.
//!
//! The fields of a structure and the constructors of an inductive type are
//! signatures, so they are kept. Each declaration is written on one line in
//! a form that is still Lean 4 and that can be taken apart again without
//! knowing where the line breaks were:
//!
//! ```text
//! structure Name binders : Sort extends P, Q where mk :: (a : A) (f (x : A) : B := sorry) deriving C
//! inductive Name binders : T where | c₁ binders : T₁ | c₂ deriving C
//! class abbrev Name binders : Sort := P, Q
//! alias new := old
//! ```
//!
//! Every field stands in brackets — Lean 4 allows `(a : A)` for `a : A` — so
//! the end of a field does not depend on indentation. Default values and
//! other terms after `:=` become `sorry`, as the bodies of definitions do.

use super::extract::{ends_with_complete_term, StatementScanner};
use super::scan::{
    bracket_groups, find_top_level, has_top_level, is_closer, is_opener, split_top_level,
    starts_with_word, top_level_colon, top_level_word,
};

/// Modifiers a field or a constructor may carry.
const FIELD_MODIFIERS: [&str; 2] = ["private", "protected"];

/// One non-blank line of a command.
#[derive(Clone, Copy, Debug)]
pub(super) struct Line<'a> {
    /// Column of the first character.
    pub(super) indent: usize,
    /// The line without surrounding white space.
    pub(super) text: &'a str,
}

/// Whether a line at column 0 continues the command above it.
fn continues_at_column_zero(line: &str) -> bool {
    line.starts_with('|') || starts_with_word(line, "where") || starts_with_word(line, "deriving")
}

/// The non-blank lines of the command whose keyword is at byte `offset` of
/// line `start`, and the index of the first line after the command.
pub(super) fn command_lines<'a>(
    lines: &[&'a str],
    start: usize,
    offset: usize,
) -> (Vec<Line<'a>>, usize) {
    let mut command = Vec::new();
    let mut index = start;
    while index < lines.len() {
        let line = lines[index];
        let first = index == start;
        if !first
            && !line.is_empty()
            && !line.starts_with(char::is_whitespace)
            && !continues_at_column_zero(line)
        {
            break;
        }
        let content = if first { &line[offset..] } else { line };
        let text = content.trim();
        if !text.is_empty() {
            let indent = if first {
                line[..offset].chars().count()
            } else {
                content.chars().take_while(|c| c.is_whitespace()).count()
            };
            command.push(Line { indent, text });
        }
        index += 1;
    }
    (command, index.max(start + 1))
}

/// The lines joined by single spaces.
pub(super) fn joined(lines: &[Line<'_>]) -> String {
    lines
        .iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` without the attributes and modifiers in front of a field or a
/// constructor.
fn strip_field_modifiers(text: &str) -> &str {
    let mut text = text.trim_start();
    loop {
        if text.starts_with("@[") {
            match bracket_end(&text[1..]) {
                Some(end) => text = text[1 + end..].trim_start(),
                None => return text,
            }
            continue;
        }
        let modifier = FIELD_MODIFIERS.iter().find(|m| {
            text.strip_prefix(**m)
                .is_some_and(|r| r.starts_with(char::is_whitespace))
        });
        match modifier {
            Some(m) => text = text[m.len()..].trim_start(),
            None => return text,
        }
    }
}

/// Byte index after the bracket that closes the `[` at the start of `text`.
fn bracket_end(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `signature` with the term after its own `:=` replaced by `sorry`.
/// A `:=` that belongs to a `let` or stands inside brackets is left alone.
fn body_as_sorry(signature: &str) -> String {
    let chars: Vec<char> = signature.chars().collect();
    let mut scanner = StatementScanner::default();
    match scanner.feed(0, &chars) {
        Some(end) if chars[end..].starts_with(&[':', '=']) => {
            let kept: String = chars[..end].iter().collect();
            format!("{} := sorry", kept.trim_end())
        }
        _ => signature.trim().to_string(),
    }
}

/// One item of a structure body in the one-line form: the constructor name
/// (`mk ::`) or the field(s) in brackets.
fn field_item(item: &str) -> String {
    let text = strip_field_modifiers(item).trim();
    if let Some(name) = text.strip_suffix("::") {
        let name = name.trim();
        if !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || "([{".contains(c)) {
            return format!("{name} ::");
        }
    }
    if text.starts_with(['(', '{', '[', '\u{2983}']) {
        if let Some(groups) = bracket_groups(text) {
            return groups
                .iter()
                .map(|(open, inner, close)| format!("{open}{}{close}", body_as_sorry(inner)))
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    format!("({})", body_as_sorry(text))
}

/// Whether `text` can be the first line of a field: it starts with a name,
/// a binder bracket, an attribute or a modifier. A line that starts with an
/// operator continues the field above it.
fn starts_field(text: &str) -> bool {
    text.starts_with(|c: char| {
        c.is_alphabetic() || matches!(c, '_' | '\u{AB}' | '(' | '{' | '[' | '\u{2983}' | '@')
    })
}

/// A `structure` or `class` declaration on one line.
pub(super) fn structure_text(command: &[Line<'_>]) -> String {
    let mut scanner = StatementScanner::default();
    let mut header = String::new();
    let mut items: Vec<String> = Vec::new();
    let mut body: &[Line<'_>] = &[];
    let mut has_where = false;
    let mut deriving = None;
    // The field being read, and whether its own `:=` was found.
    let mut field = StatementScanner::default();
    let mut has_value = false;
    for (n, line) in command.iter().enumerate() {
        if n > 0 && scanner.depth() == 0 && starts_with_word(line.text, "deriving") {
            deriving = Some(joined(&command[n..]));
            break;
        }
        let chars: Vec<char> = line.text.chars().collect();
        if !header.is_empty() {
            header.push(' ');
        }
        match scanner.feed(line.indent, &chars) {
            Some(end) if chars[end..].starts_with(&['w', 'h', 'e', 'r', 'e']) => {
                header.extend(&chars[..end]);
                has_where = true;
                let rest: String = chars[end + 5..].iter().collect();
                if !rest.trim().is_empty() {
                    let rest = rest.trim();
                    let rest_chars: Vec<char> = rest.chars().collect();
                    has_value = field.feed(line.indent + end + 5, &rest_chars).is_some();
                    items.push(rest.to_string());
                }
                body = &command[n + 1..];
                break;
            }
            // `structure Foo := …`, the Lean 3 form: keep the command as written.
            Some(_) => return joined(command),
            None => header.push_str(line.text),
        }
    }
    // A field starts on a line that is not indented more than the first one,
    // unless the field above it is not complete: its text stops at an
    // operator or a comma, or a `let` in its type still waits for its body.
    let base = body.first().map(|line| line.indent);
    for (n, line) in body.iter().enumerate() {
        let at_base = base.is_some_and(|b| line.indent <= b);
        if at_base && starts_with_word(line.text, "deriving") {
            deriving = Some(joined(&body[n..]));
            break;
        }
        // The constructor line, `mk ::`, is complete as it stands.
        let complete = items
            .last()
            .is_some_and(|last| ends_with_complete_term(last) || last.ends_with("::"));
        let body_of_let = !has_value && complete && field.line_starts_binding_body(line.indent);
        if items.is_empty() || (at_base && complete && !body_of_let && starts_field(line.text)) {
            items.push(String::new());
            field = StatementScanner::default();
            has_value = false;
        }
        if let Some(last) = items.last_mut() {
            if body_of_let {
                last.push(';');
            }
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(line.text);
        }
        if !has_value {
            // Past the field's own `:=` only its default value follows.
            let chars: Vec<char> = line.text.chars().collect();
            has_value = field.feed(line.indent, &chars).is_some();
        }
    }
    let mut text = header.trim().to_string();
    if has_where {
        text.push_str(" where");
    }
    for item in &items {
        text.push(' ');
        text.push_str(&field_item(item));
    }
    if let Some(deriving) = deriving {
        text.push(' ');
        text.push_str(&deriving);
    }
    text
}

/// What ends the header of an inductive type on one of its lines.
enum HeaderEnd {
    /// `where` at this byte index.
    Where(usize),
    /// The `|` of the first constructor at this byte index.
    Bar(usize),
    /// `deriving` at this byte index.
    Deriving(usize),
}

/// The first thing on `text` that ends the header of an inductive type.
fn header_end(text: &str) -> Option<HeaderEnd> {
    let candidates = [
        top_level_word(text, "where").map(HeaderEnd::Where),
        find_top_level(text, |_, c| c == '|').map(HeaderEnd::Bar),
        top_level_word(text, "deriving").map(HeaderEnd::Deriving),
    ];
    candidates
        .into_iter()
        .flatten()
        .min_by_key(|end| match end {
            HeaderEnd::Where(i) | HeaderEnd::Bar(i) | HeaderEnd::Deriving(i) => *i,
        })
}

/// Change of bracket depth over `text`.
fn depth_change(text: &str) -> isize {
    let mut depth = 0isize;
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            _ if is_opener(c) => depth += 1,
            _ if is_closer(c) => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// The constructors written in `chunk`, the text after one `|` that starts
/// a line. Constructors without a type may share a line: `| a | b | c`.
fn constructors(chunk: &str, out: &mut Vec<String>) {
    let pieces = if top_level_colon(chunk).is_none() && has_top_level(chunk, '|') {
        split_top_level(chunk, '|')
    } else {
        vec![chunk.trim()]
    };
    for piece in pieces {
        let text = strip_field_modifiers(piece).trim();
        if text.is_empty() {
            continue;
        }
        match top_level_colon(text) {
            // In the one-line form a `|` outside brackets starts a
            // constructor, so a type that has one gets parentheses.
            Some(colon) if has_top_level(&text[colon + 1..], '|') => out.push(format!(
                "{} : ({})",
                text[..colon].trim(),
                text[colon + 1..].trim()
            )),
            _ => out.push(text.to_string()),
        }
    }
}

/// An `inductive` (or `class inductive`) declaration on one line.
pub(super) fn inductive_text(command: &[Line<'_>]) -> String {
    let mut header = String::new();
    let mut chunks: Vec<String> = Vec::new();
    let mut deriving: Option<String> = None;
    let mut has_where = false;
    let mut in_constructors = false;
    let mut depth = 0isize;
    for (n, line) in command.iter().enumerate() {
        let text = line.text;
        if n > 0 && depth <= 0 && starts_with_word(text, "deriving") {
            deriving = Some(joined(&command[n..]));
            break;
        }
        if in_constructors {
            let continues = chunks
                .last()
                .is_some_and(|last| depth > 0 || !ends_with_complete_term(last));
            match text.strip_prefix('|') {
                Some(rest) if !continues => chunks.push(rest.trim().to_string()),
                _ => {
                    if let Some(last) = chunks.last_mut() {
                        last.push(' ');
                        last.push_str(text);
                    }
                }
            }
            depth += depth_change(text);
            continue;
        }
        // Still in the header.
        let mut rest = text;
        if depth <= 0 {
            match header_end(rest) {
                Some(HeaderEnd::Where(at)) => {
                    push_piece(&mut header, &rest[..at]);
                    has_where = true;
                    rest = rest[at + "where".len()..].trim_start();
                    in_constructors = true;
                    match rest.strip_prefix('|') {
                        Some(first) => chunks.push(first.trim().to_string()),
                        None if rest.is_empty() => {}
                        None => chunks.push(rest.to_string()),
                    }
                    continue;
                }
                Some(HeaderEnd::Bar(at)) => {
                    push_piece(&mut header, &rest[..at]);
                    in_constructors = true;
                    chunks.push(rest[at + 1..].trim().to_string());
                    continue;
                }
                Some(HeaderEnd::Deriving(at)) => {
                    push_piece(&mut header, &rest[..at]);
                    let mut clause = rest[at..].to_string();
                    for more in &command[n + 1..] {
                        clause.push(' ');
                        clause.push_str(more.text);
                    }
                    deriving = Some(clause);
                    break;
                }
                None => {}
            }
        }
        push_piece(&mut header, rest);
        depth += depth_change(rest);
    }
    let mut ctors = Vec::new();
    for chunk in &chunks {
        // `deriving` may follow the last constructor on its line.
        let chunk = match top_level_word(chunk, "deriving") {
            Some(at) => {
                deriving = Some(chunk[at..].trim().to_string());
                &chunk[..at]
            }
            None => chunk.as_str(),
        };
        constructors(chunk, &mut ctors);
    }
    let mut text = header.trim().to_string();
    if has_where {
        text.push_str(" where");
    }
    for ctor in &ctors {
        text.push_str(" | ");
        text.push_str(ctor);
    }
    if let Some(deriving) = deriving {
        text.push(' ');
        text.push_str(&deriving);
    }
    text
}

/// Append `piece` to `text`, separated by one space.
fn push_piece(text: &mut String, piece: &str) {
    let piece = piece.trim();
    if piece.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(piece);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(src: &str) -> Vec<&str> {
        src.lines().collect()
    }

    fn structure_of(src: &str) -> String {
        let lines = lines_of(src);
        let (command, _) = command_lines(&lines, 0, 0);
        structure_text(&command)
    }

    fn inductive_of(src: &str) -> String {
        let lines = lines_of(src);
        let (command, _) = command_lines(&lines, 0, 0);
        inductive_text(&command)
    }

    #[test]
    fn command_ends_at_the_next_column_zero_line() {
        let lines = lines_of("alias a :=\n  b\n\ntheorem c : True := trivial\n");
        let (command, next) = command_lines(&lines, 0, 0);
        assert_eq!(joined(&command), "alias a := b");
        assert_eq!(next, 3);
    }

    #[test]
    fn fields_are_bracketed() {
        let src = "structure Point (α : Type*) where\n  x : α\n  y : α\n";
        assert_eq!(
            structure_of(src),
            "structure Point (α : Type*) where (x : α) (y : α)"
        );
    }

    #[test]
    fn field_spanning_lines_is_one_field() {
        let src = "class Foo (α : Type*) extends Bar α, Baz α where\n  map_add (a b : α) :\n    f (a + b) = f a + f b\n  one : α\n";
        assert_eq!(
            structure_of(src),
            "class Foo (α : Type*) extends Bar α, Baz α where (map_add (a b : α) : f (a + b) = f a + f b) (one : α)"
        );
    }

    #[test]
    fn default_values_become_sorry() {
        let src = "structure Config where\n  depth : Nat := 3\n  h : depth > 0 := by simp\n  toFun := fun x => x\n";
        assert_eq!(
            structure_of(src),
            "structure Config where (depth : Nat := sorry) (h : depth > 0 := sorry) (toFun := sorry)"
        );
    }

    #[test]
    fn constructor_name_and_modifiers() {
        let src =
            "structure Hom (X Y : C) where\n  private mk ::\n  @[simp] protected hom : X ⟶ Y\n";
        assert_eq!(
            structure_of(src),
            "structure Hom (X Y : C) where mk :: (hom : X ⟶ Y)"
        );
        let src = "structure Hom where mk ::\n  hom : X\n";
        assert_eq!(structure_of(src), "structure Hom where mk :: (hom : X)");
    }

    #[test]
    fn binder_style_fields_keep_their_brackets() {
        let src = "structure Ctx where\n  {u : Level}\n  (a b : Nat := 0)\n  [inst : Foo u]\n";
        assert_eq!(
            structure_of(src),
            "structure Ctx where {u : Level} (a b : Nat := sorry) [inst : Foo u]"
        );
    }

    #[test]
    fn unfinished_field_continues_at_its_own_column() {
        // After a comma the next line belongs to the field above it.
        let src = "class P (G : Type*) : Prop where\n  out : ∃ (n : ℕ) (φ : F n →* G),\n  Surjective φ ∧ φ.ker.IsFG\n  other : True\n";
        assert_eq!(
            structure_of(src),
            "class P (G : Type*) : Prop where (out : ∃ (n : ℕ) (φ : F n →* G), Surjective φ ∧ φ.ker.IsFG) (other : True)"
        );
        // The body of a `let` in the type of a field.
        let src = "class Q : Prop where\n  split : letI I := model R\n  Splits (C I.c)\n";
        assert_eq!(
            structure_of(src),
            "class Q : Prop where (split : letI I := model R; Splits (C I.c))"
        );
        // A `let` inside a default value does not reach the next field.
        let src = "structure S where\n  a : ℕ := by\n    let x := 1\n    exact x\n  b : ℕ\n";
        assert_eq!(
            structure_of(src),
            "structure S where (a : ℕ := sorry) (b : ℕ)"
        );
    }

    #[test]
    fn structure_without_fields() {
        let src = "structure Chain (α : Type u) [Preorder α] extends ℕ →o α\n";
        assert_eq!(
            structure_of(src),
            "structure Chain (α : Type u) [Preorder α] extends ℕ →o α"
        );
        let src = "class IsFoo (α : Type*) : Prop extends Bar α,\n    Baz α\n";
        assert_eq!(
            structure_of(src),
            "class IsFoo (α : Type*) : Prop extends Bar α, Baz α"
        );
    }

    #[test]
    fn deriving_clause_is_kept() {
        let src = "structure Config where\n  depth : Nat\n  deriving Repr, Inhabited\n";
        assert_eq!(
            structure_of(src),
            "structure Config where (depth : Nat) deriving Repr, Inhabited"
        );
        let src = "structure Config where\n  depth : Nat\nderiving Repr\n";
        assert_eq!(
            structure_of(src),
            "structure Config where (depth : Nat) deriving Repr"
        );
    }

    #[test]
    fn default_binder_value_in_the_header_is_not_the_body() {
        let src = "structure S (n : Nat := 3) where\n  x : Fin n\n";
        assert_eq!(
            structure_of(src),
            "structure S (n : Nat := 3) where (x : Fin n)"
        );
    }

    #[test]
    fn constructors_follow_bars() {
        let src = "inductive Tree (α : Type u) : Type u\n  | leaf : Tree α\n  | node (l r : Tree α) (a : α) :\n      Tree α\n";
        assert_eq!(
            inductive_of(src),
            "inductive Tree (α : Type u) : Type u | leaf : Tree α | node (l r : Tree α) (a : α) : Tree α"
        );
    }

    #[test]
    fn constructors_sharing_a_line() {
        assert_eq!(
            inductive_of("inductive Kind | and | iff | eq deriving DecidableEq\n"),
            "inductive Kind | and | iff | eq deriving DecidableEq"
        );
        let src = "inductive Kind where\n  | lin | part\n  | pre\n  deriving Repr\n";
        assert_eq!(
            inductive_of(src),
            "inductive Kind where | lin | part | pre deriving Repr"
        );
    }

    #[test]
    fn constructor_modifiers_are_dropped() {
        let src = "inductive LE : α → α → Prop\n  | protected lift {a b} : a ≤ b → LE a b\n  | @[simp] refl x : LE x x\n";
        assert_eq!(
            inductive_of(src),
            "inductive LE : α → α → Prop | lift {a b} : a ≤ b → LE a b | refl x : LE x x"
        );
    }

    #[test]
    fn bar_in_a_constructor_type_is_not_a_constructor() {
        let src = "inductive Small : ℝ → Prop\n  | mk (x : ℝ) : |x| < 1 → Small x\n  | arrow (x : ℝ) : P x →\n      |x| < 1 → Small x\n";
        assert_eq!(
            inductive_of(src),
            "inductive Small : ℝ → Prop | mk (x : ℝ) : (|x| < 1 → Small x) | arrow (x : ℝ) : (P x → |x| < 1 → Small x)"
        );
    }

    #[test]
    fn inductive_without_constructors() {
        assert_eq!(
            inductive_of("inductive Empty' : Type\n"),
            "inductive Empty' : Type"
        );
    }

    #[test]
    fn bar_inside_header_brackets_is_not_a_constructor() {
        let src = "inductive P (h : |x| = 1) : Prop\n  | intro : P h\n";
        assert_eq!(
            inductive_of(src),
            "inductive P (h : |x| = 1) : Prop | intro : P h"
        );
    }
}
