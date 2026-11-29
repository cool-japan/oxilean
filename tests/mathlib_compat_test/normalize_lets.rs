//! Lean 4 → OxiLean normalization passes.
//!
//! Local definitions inside a statement: `let x := v; body`,
//! `let x : T := v; body`, `have h : T := v; body`, `letI`, `haveI`.

/// Name given to a binder Lean leaves unnamed with `_` (`let _ : T := v; b`).
const ANONYMOUS_LET: &str = "oxileanAnonymousLet";

/// Name Lean gives to a `have` / `haveI` / `letI` without a name (`have : T := v; b`).
const ANONYMOUS_HAVE: &str = "this";

/// The local-definition keywords that start a term (`let`, `letI`, `have`, `haveI`).
const BINDER_KEYWORDS: &[&str] = &["letI", "let", "haveI", "have"];

/// True for characters that can occur inside an identifier.
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// True for an opening bracket of the term structure.
fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{')
}

/// True for a closing bracket of the term structure.
fn is_close(c: char) -> bool {
    matches!(c, ')' | ']' | '}')
}

/// The binder keyword (`let`, `letI`, `have`, `haveI`) standing as a whole word at
/// `chars[i]` and followed by a space, e.g. `letI` in `: letI d : T := v; P`.
pub(super) fn binder_keyword_at(chars: &[char], i: usize) -> Option<&'static str> {
    if i > 0 && (is_ident_char(chars[i - 1]) || chars[i - 1] == '.') {
        return None;
    }
    BINDER_KEYWORDS.iter().copied().find(|kw| {
        let len = kw.chars().count();
        i + len < chars.len()
            && kw.chars().zip(&chars[i..i + len]).all(|(a, &b)| a == b)
            && chars[i + len] == ' '
    })
}

/// The local definitions opened inside a term body that a scan walks through, so that
/// their `:=` and `in` are not taken for the end of the body: in
/// `∃ v, let x := g v in P x := sorry` only the second `:=` ends the `∃` body.
#[derive(Default)]
pub(super) struct LetScope {
    /// One entry per `let` (`true`) / `have` (`false`) whose `:=` is still ahead.
    awaiting_assign: Vec<bool>,
    /// `let`s whose `:=` was seen and whose `in` is still ahead.
    awaiting_in: usize,
}

impl LetScope {
    /// Called at a depth-0 `:=`: true when a local definition of the body owns it.
    pub(super) fn claims_assign(&mut self) -> bool {
        match self.awaiting_assign.pop() {
            Some(is_let) => {
                self.awaiting_in += usize::from(is_let);
                true
            }
            None => false,
        }
    }

    /// Called at each depth-0 char: records a `let`/`have` keyword at `chars[i]` and
    /// returns true when `chars[i]` is an `in` no `let` of the body owns, as the `in`
    /// after `⨆ q, f q` in `let S := ⨆ q, f q in P`.
    pub(super) fn ends_at_in(&mut self, chars: &[char], i: usize) -> bool {
        if let Some(kw) = binder_keyword_at(chars, i) {
            self.awaiting_assign.push(kw.starts_with("let"));
            return false;
        }
        let is_in = chars.get(i..i + 2) == Some(&['i', 'n'][..])
            && (i == 0 || !is_ident_char(chars[i - 1]))
            && chars.get(i + 2).is_none_or(|&c| !is_ident_char(c));
        if !is_in {
            return false;
        }
        if self.awaiting_in == 0 {
            return true;
        }
        self.awaiting_in -= 1;
        false
    }
}

/// True when the token just before `chars[i]` is the word `by`, as in
/// `by let hm := m.prop; simp at hm` (a tactic `let`, not a term).
fn after_by(chars: &[char], i: usize) -> bool {
    let mut j = i;
    while j > 0 && chars[j - 1] == ' ' {
        j -= 1;
    }
    j >= 2 && chars[j - 2] == 'b' && chars[j - 1] == 'y' && (j == 2 || !is_ident_char(chars[j - 3]))
}

/// Index of the first `target` (`;`, `:=` or `:`) at bracket depth 0 relative to `from`,
/// or `None` when the enclosing bracket closes first or a `:=` intervenes while
/// looking for `;` (e.g. the `;` ending `v` in `let x := v; body`).
fn find_at_depth(chars: &[char], from: usize, target: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut j = from;
    while j < chars.len() {
        let c = chars[j];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 {
            let is_assign = c == ':' && chars.get(j + 1) == Some(&'=');
            match target {
                ";" if c == ';' => return Some(j),
                ";" if is_assign => return None,
                ":=" if is_assign => return Some(j),
                ":" if c == ':' => return Some(j),
                _ => {}
            }
        }
        j += 1;
    }
    None
}

/// Start of a value `by tac` in `chars[from..semi]`, which is parenthesized so that the
/// tactic block ends where the binding does: `have h : T := by simp; b` →
/// `have h : T := (by simp); b`.
fn tactic_value_start(chars: &[char], from: usize, semi: usize) -> Option<usize> {
    let start = (from..semi).find(|&j| chars[j] != ' ')?;
    let is_by = chars[start] == 'b'
        && chars.get(start + 1) == Some(&'y')
        && chars.get(start + 2).is_some_and(|&c| !is_ident_char(c));
    is_by.then_some(start)
}

/// One replacement of the char range `start..end` by `text`.
struct Edit {
    start: usize,
    end: usize,
    text: String,
}

impl Edit {
    /// Replace `start..end` (empty for an insertion) by `text`.
    fn replace(start: usize, end: usize, text: String) -> Self {
        Edit { start, end, text }
    }
}

/// The edits translating the local definition whose keyword `kw` starts at
/// `chars[i]`: `letI d : T := v; P` → `let d : T := v in P`,
/// `haveI := A; P` → `have this : _ := A; P`,
/// `let f (a : α) : σ := v; P` → `let f := fun (a : α) -> (v : σ) in P`.
/// A pattern `let (a, b) := v; P` only gets its `in`. `None` when the text after the
/// keyword is not a binding with a `;`-separated body.
fn binding_edits(chars: &[char], i: usize, kw: &str) -> Option<Vec<Edit>> {
    let is_let = kw.starts_with("let");
    let keyword = if is_let { "let" } else { "have" };
    let kw_end = i + kw.chars().count();
    let name_start = skip_spaces(chars, kw_end);
    let name_end = (name_start..chars.len())
        .find(|&j| !is_ident_char(chars[j]))
        .unwrap_or(chars.len());
    let name: String = chars[name_start..name_end].iter().collect();
    let after_name = skip_spaces(chars, name_end);
    // `let ⟨a, b⟩ := v` (already `let (a, b) := v`): the pattern stays as it is.
    let is_pattern = is_let && name.is_empty() && chars.get(name_start) == Some(&'(');
    // `let f (a : α) := v`: binder groups between the name and the `:` / `:=`.
    let colon = if chars.get(after_name) == Some(&':') {
        after_name
    } else if is_pattern || (is_let && !name.is_empty() && name != "_") {
        find_at_depth(chars, after_name, ":")?
    } else {
        return None;
    };
    let binders: String = if is_pattern {
        String::new()
    } else {
        chars[after_name..colon].iter().collect()
    };
    let binders = binders.trim();
    let has_type = chars.get(colon + 1) != Some(&'=');
    let assign = if has_type {
        find_at_depth(chars, colon + 1, ":=")?
    } else {
        colon
    };
    let semi = find_at_depth(chars, assign + 2, ";")?;
    let mut edits = Vec::new();
    let new_name = match name.as_str() {
        _ if is_pattern => None,
        "" => Some(ANONYMOUS_HAVE),
        "_" => Some(ANONYMOUS_LET),
        _ => None,
    };
    if let Some(new_name) = new_name {
        let gap = if name.is_empty() { " " } else { "" };
        edits.push(Edit::replace(
            i,
            name_end,
            format!("{keyword} {new_name}{gap}"),
        ));
    } else if keyword != kw {
        edits.push(Edit::replace(i, kw_end, keyword.to_string()));
    }
    if !binders.is_empty() {
        let open = if has_type { "(" } else { "" };
        edits.push(Edit::replace(
            name_end,
            skip_spaces(chars, assign + 2),
            format!(" := fun {binders} -> {open}"),
        ));
    } else if !has_type && !is_let {
        edits.push(Edit::replace(colon, colon, ": _ ".to_string()));
    }
    if let Some(by_start) = tactic_value_start(chars, assign + 2, semi) {
        edits.push(Edit::replace(by_start, by_start, "(".to_string()));
        edits.push(Edit::replace(semi, semi, ")".to_string()));
    }
    if !binders.is_empty() && has_type {
        let ty: String = chars[colon + 1..assign].iter().collect();
        edits.push(Edit::replace(semi, semi, format!(" : {})", ty.trim())));
    }
    if is_let {
        edits.push(Edit::replace(semi, semi + 1, " in".to_string()));
    }
    Some(edits)
}

/// Index of the first non-space char at or after `from`.
fn skip_spaces(chars: &[char], from: usize) -> usize {
    (from..chars.len())
        .find(|&j| chars[j] != ' ')
        .unwrap_or(chars.len())
}

/// Translate Lean 4 local definitions in a statement into OxiLean's term syntax:
/// `let x : T := v; b` → `let x : T := v in b`, `have h : T := v; b` stays,
/// `letI` / `haveI` → `let` / `have`, an unnamed binder gets `this`, `_` gets a
/// fresh name, and an untyped `have` gets the type `_`.
/// Example: `f x = let r := g x; (r.1, r.2)` → `f x = let r := g x in (r.1, r.2)`.
pub(super) fn normalize_let_terms(src: &str) -> String {
    if !BINDER_KEYWORDS.iter().any(|kw| src.contains(kw)) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut edits: Vec<Edit> = Vec::new();
    for i in 0..chars.len() {
        if let Some(kw) = binder_keyword_at(&chars, i) {
            if !after_by(&chars, i) {
                edits.extend(binding_edits(&chars, i, kw).unwrap_or_default());
            }
        }
    }
    if edits.is_empty() {
        return src.to_string();
    }
    edits.sort_by_key(|e| e.start); // stable: same-start edits keep their order
    let mut out = String::with_capacity(src.len() + 16 * edits.len());
    let mut pos = 0;
    for edit in edits {
        if edit.start < pos {
            continue;
        }
        out.extend(&chars[pos..edit.start]);
        out.push_str(&edit.text);
        pos = edit.end;
    }
    out.extend(&chars[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::normalize_let_terms;

    #[test]
    fn let_semicolon_becomes_in() {
        assert_eq!(
            normalize_let_terms("f x = let r := g x; (r.1, r.2) := sorry"),
            "f x = let r := g x in (r.1, r.2) := sorry"
        );
    }

    #[test]
    fn instance_and_anonymous_binders() {
        assert_eq!(
            normalize_let_terms("(haveI := A; x ≤ y)"),
            "(have this : _ := A; x ≤ y)"
        );
        assert_eq!(
            normalize_let_terms(": letI d : T := v; P := sorry"),
            ": let d : T := v in P := sorry"
        );
        assert_eq!(
            normalize_let_terms(": let _ : T := v; P := sorry"),
            ": let oxileanAnonymousLet : T := v in P := sorry"
        );
    }

    #[test]
    fn tactic_value_is_parenthesized() {
        assert_eq!(
            normalize_let_terms(": haveI h : k = n := by rw [hkl]; letI b : B := e; P := sorry"),
            ": have h : k = n := (by rw [hkl]); let b : B := e in P := sorry"
        );
    }

    #[test]
    fn function_binders_become_lambda() {
        assert_eq!(
            normalize_let_terms(": letI q (j : ι) := m (f j); P q := sorry"),
            ": let q := fun (j : ι) -> m (f j) in P q := sorry"
        );
        assert_eq!(
            normalize_let_terms(": let F (a : α) (c : C) : σ := g a c; P F := sorry"),
            ": let F := fun (a : α) (c : C) -> (g a c : σ) in P F := sorry"
        );
    }

    #[test]
    fn pattern_let_keeps_its_pattern() {
        assert_eq!(
            normalize_let_terms("(fun h -> let (_, hc, h) := m h; d hc h)"),
            "(fun h -> let (_, hc, h) := m h in d hc h)"
        );
    }

    #[test]
    fn tactic_let_after_by_is_left_alone() {
        let src = "(by let hm := m.prop; simp at hm)";
        assert_eq!(normalize_let_terms(src), src);
    }
}
