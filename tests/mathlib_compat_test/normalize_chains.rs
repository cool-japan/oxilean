//! Faithful rewrites of projection chains, named arguments and declaration
//! heads.
//!
//! OxiLean's parser reads a projection `e.f` only right after the head of an
//! expression, and it reads any juxtaposition of terms as an application, so
//! a rewrite that drops a projection or an argument name still parses. The
//! passes here keep every part of the statement:
//!
//! - a projection of a bracketed term, `(e).f.g` or `{…}.f`, becomes the
//!   application `(g (f (e)))` / `(f {…})`, the form `parenthesize_dot_exprs`
//!   already uses for `(e).f`;
//! - an anonymous-constructor argument `.m` after a term becomes the word `m`,
//!   as the legacy `.refl` → `refl` rewrites do;
//! - a binder default value `(x : T := v)` becomes Lean's own elaboration of
//!   it, `(x : optParam (T) v)`, and `(h : T := by tac)` becomes
//!   `(h : autoParam (T) sorry)` (a tactic block inside a statement becomes
//!   `sorry`, as `normalize_inline_by` does for every `(by …)`);
//! - `bif c then a else b` becomes `(cond c a b)`, the function the Lean
//!   notation stands for.

/// Whether `c` can continue an identifier (the characters the legacy dot
/// passes treat as part of a name).
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// Read the projection fields `.f.g…` that start at `chars[i]` (a `.`), each
/// starting with a letter or `_`. Returns the fields and the index after the
/// last one.
pub(super) fn read_projection_fields(chars: &[char], mut i: usize) -> (Vec<String>, usize) {
    let mut fields = Vec::new();
    while i + 1 < chars.len()
        && chars[i] == '.'
        && (chars[i + 1].is_alphabetic() || chars[i + 1] == '_')
    {
        let start = i + 1;
        let mut j = start;
        while j < chars.len() && ident_char(chars[j]) {
            j += 1;
        }
        fields.push(chars[start..j].iter().collect());
        i = j;
    }
    (fields, i)
}

/// Byte offset of the bracket `open` that matches the bracket `close` ending
/// `text`, counting only brackets of that pair.
fn matching_open(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (pos, c) in text.char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(pos);
            }
        }
    }
    None
}

/// Apply the projections `fields` to the bracketed group that ends `result`
/// (it ends with `close`): `(e)` + `[f, g]` becomes `(g (f (e)))`, `{…}` +
/// `[f]` becomes `(f {…})`. When no matching bracket is found the fields are
/// written back unchanged, so that nothing is lost.
pub(super) fn apply_projections_to_group(
    result: &mut String,
    open: char,
    close: char,
    fields: &[String],
) {
    if fields.is_empty() {
        return;
    }
    let Some(start) = result
        .ends_with(close)
        .then(|| matching_open(result, open, close))
        .flatten()
    else {
        for field in fields {
            result.push('.');
            result.push_str(field);
        }
        return;
    };
    let group = result[start..].to_string();
    result.truncate(start);
    let mut wrapped = group;
    for field in fields {
        wrapped = format!("({field} {wrapped})");
    }
    result.push_str(&wrapped);
}

/// Keep the `.method` parts that follow a parenthesized term or a term and a space.
///
/// - `(e).f.g` (a projection of a parenthesized term) becomes `(g (f (e)))`;
/// - `(e) .m` and `x .m` (an anonymous-constructor argument after a term)
///   become `(e) m` and `x m`.
pub(super) fn keep_paren_dot_method(src: &str) -> String {
    if !src.contains(").") && !src.contains(" .") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        let c = chars[i];
        if c == ')' && i + 2 < len && chars[i + 1] == '.' {
            let (fields, next) = read_projection_fields(&chars, i + 1);
            if !fields.is_empty() {
                result.push(')');
                apply_projections_to_group(&mut result, '(', ')', &fields);
                i = next;
                continue;
            }
        }
        if c == ' '
            && i > 0
            && i + 2 < len
            && chars[i + 1] == '.'
            && chars[i + 2].is_alphabetic()
            && (ident_char(chars[i - 1]) || chars[i - 1] == ')')
        {
            // ` .m` → ` m`: drop only the dot.
            result.push(' ');
            i += 2;
            continue;
        }
        result.push(c);
        i += 1;
    }
    result
}

/// Rewrite the default value of a binder group `inner` (the text between the
/// parentheses, `x : T := v`) as Lean elaborates it: `x : optParam (T) v`, or
/// `x : autoParam (T) (by tac)` when the value is a tactic block. `None` when
/// `inner` is not a typed binder with a default value at `assign` (the byte
/// offset of its `:=`).
pub(super) fn default_value_binder(inner: &str, assign: usize) -> Option<String> {
    let before = inner.get(..assign)?;
    let value = inner.get(assign + 2..)?.trim();
    let colon = super::scan::top_level_colon(before)?;
    let names = before[..colon].trim_end();
    let ty = before[colon + 1..].trim();
    // An empty value or an empty tactic block (`(h : T := by)`) is malformed: left as it is.
    if names.is_empty() || ty.is_empty() || value.is_empty() || value == "by" {
        return None;
    }
    if value.starts_with("by ") {
        // The tactic block becomes `sorry`, as every `(by …)` inside a statement does.
        let tactic = super::normalize_2::normalize_inline_by(&format!("({value})"));
        Some(format!("{names} : autoParam ({ty}) {tactic}"))
    } else {
        Some(format!("{names} : optParam ({ty}) ({value})"))
    }
}

/// Whether `word` stands at byte `i` of `bytes` as a whole word.
fn word_at(bytes: &[u8], i: usize, word: &str) -> bool {
    let end = i + word.len();
    let boundary = |b: u8| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'\'' || b == b'.');
    end <= bytes.len()
        && &bytes[i..end] == word.as_bytes()
        && (i == 0 || boundary(bytes[i - 1]))
        && bytes.get(end).is_none_or(|&b| boundary(b))
}

/// Rewrite `bif c then a else b` as `(cond c a b)`: Lean's `bif` is notation
/// for `cond`. The else branch ends at a closing bracket, a `,` or a `:=` of
/// the depth of the `bif`, or at the end of the text.
pub(super) fn normalize_bif_cond(src: &str) -> String {
    if !src.contains("bif ") {
        return src.to_string();
    }
    let mut text = src.to_string();
    let mut from = 0;
    while let Some(found) = text.get(from..).and_then(|rest| rest.find("bif ")) {
        let pos = from + found;
        let bytes = text.as_bytes();
        if !word_at(bytes, pos, "bif") {
            from = pos + 4;
            continue;
        }
        let Some((then_pos, else_pos, end)) = bif_parts(bytes, pos + 4) else {
            from = pos + 4;
            continue;
        };
        let cond = &text[pos + 4..then_pos];
        let then_branch = &text[then_pos + 4..else_pos];
        let else_branch = &text[else_pos + 4..end];
        if [cond, then_branch, else_branch]
            .iter()
            .any(|part| part.trim().is_empty())
        {
            // `bif c then a else := …`: a part is missing, left for the parser to reject.
            from = pos + 4;
            continue;
        }
        let replacement = format!(
            "(cond {} {} {})",
            super::normalize_terms::ite_operand(cond),
            super::normalize_terms::ite_operand(then_branch),
            super::normalize_terms::ite_operand(else_branch)
        );
        let tail = text[end..].to_string();
        text.truncate(pos);
        text.push_str(&replacement);
        text.push_str(&tail);
        // A `bif` nested in a branch is converted on the next round.
        from = pos + 1;
    }
    text
}

/// Byte offsets of the `then` and `else` of a `bif` whose condition starts at
/// `start`, and of the end of its else branch. Nested `bif`s are skipped.
fn bif_parts(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let mut depth = 0usize;
    let mut nested = 0usize;
    let mut then_pos = None;
    let mut else_pos = None;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => break,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 && else_pos.is_some() => break,
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b'=') => break,
            _ if depth == 0 && word_at(bytes, i, "bif") => nested += 1,
            _ if depth == 0 && word_at(bytes, i, "then") && nested == 0 && then_pos.is_none() => {
                then_pos = Some(i);
            }
            _ if depth == 0 && word_at(bytes, i, "else") => {
                if nested > 0 {
                    nested -= 1;
                } else if then_pos.is_some() && else_pos.is_none() {
                    else_pos = Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Some((then_pos?, else_pos?, i))
}

/// Byte offset where the else branch of an `if` that starts at byte `start`
/// of `src` ends, when byte `i` (at the bracket depth `base_depth` of the
/// `if`) is a ` : ` that types the whole conditional ([`ascription_ends_else`],
/// only inside brackets) or the `in` of an enclosing `let`
/// ([`in_ends_else`]); `None` otherwise.
pub(super) fn else_branch_end(
    src: &str,
    start: usize,
    i: usize,
    base_depth: usize,
) -> Option<usize> {
    if base_depth > 0 && ascription_ends_else(src, start, i) {
        return Some(i - 1);
    }
    in_ends_else(src, start, i).then(|| {
        if src.as_bytes().get(i.wrapping_sub(1)) == Some(&b' ') {
            i - 1
        } else {
            i
        }
    })
}

/// Strip an empty type ascription, `(e :)` → `(e)` (Lean's coercion idiom),
/// also when no space precedes the colon (`(e:)`).
pub(super) fn strip_empty_ascription(src: &str) -> String {
    src.replace(" :)", ")").replace(":)", ")")
}

/// Whether the else branch of an `if` that starts at byte `start` of `src`
/// ends at byte `i`, a ` : ` of the depth of the `if`: in
/// `(if c then a else b : T)` the ascription types the whole conditional.
/// A colon that belongs to a binder (`else ∀ x : T, P`, `else fun x : T => b`)
/// does not end it.
fn ascription_ends_else(src: &str, start: usize, i: usize) -> bool {
    let bytes = src.as_bytes();
    if bytes.get(i) != Some(&b':')
        || bytes.get(i + 1) != Some(&b' ')
        || i == 0
        || bytes[i - 1] != b' '
    {
        return false;
    }
    let Some(branch) = src.get(start..i) else {
        return false;
    };
    ![
        "∀", "∃", "fun", "forall", "exists", "λ", "Exists", "let", "have",
    ]
    .iter()
    .any(|kw| branch.contains(kw))
}

/// Whether the else branch of an `if` that starts at byte `start` of `src`
/// ends at the keyword `in` at byte `i`: the `in` closes a `let` that
/// encloses the `if` (`let f := fun v -> if c then a else b in body`), not a
/// `let` of the branch itself.
fn in_ends_else(src: &str, start: usize, i: usize) -> bool {
    let bytes = src.as_bytes();
    if !word_at(bytes, i, "in") {
        return false;
    }
    let Some(branch) = src.get(start..i) else {
        return false;
    };
    let branch = branch.as_bytes();
    let mut open_lets = 0usize;
    for k in 0..branch.len() {
        if ["let", "letI", "have", "haveI"]
            .iter()
            .any(|kw| word_at(branch, k, kw))
        {
            open_lets += 1;
        } else if word_at(branch, k, "in") {
            open_lets = open_lets.saturating_sub(1);
        }
    }
    open_lets == 0
}

/// A type written as a tactic block that only binds local instances and then
/// gives the term, `: by letI := a; haveI := b; exact T`, becomes the same
/// bindings in term syntax, `: letI := a; haveI := b; T`: the tactics
/// `letI` / `haveI` / `have` / `let` followed by `exact` elaborate to those
/// terms, and the statement `T` stays in the text. Any other tactic block is
/// left as it is.
pub(super) fn tactic_type_to_term(src: &str) -> String {
    if !src.contains(": by ") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(found) = rest.find(": by ") {
        let colon_is_type = !rest[..found].ends_with(':');
        let block_start = found + ": by ".len();
        let end = block_end(&rest[block_start..]) + block_start;
        let term = colon_is_type
            .then(|| exact_term_of(&rest[block_start..end]))
            .flatten();
        match term {
            Some(term) => {
                out.push_str(&rest[..found]);
                out.push_str(": ");
                out.push_str(&term);
                rest = &rest[end..];
            }
            None => {
                out.push_str(&rest[..block_start]);
                rest = &rest[block_start..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Byte offset where a tactic block that starts `text` ends: a closing
/// bracket of an enclosing group, or a `:=` outside brackets.
fn block_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return i,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b'=') && !binds_before(text, i) => {
                return i;
            }
            _ => {}
        }
    }
    text.len()
}

/// Whether the `:=` at byte `i` of `text` belongs to a `letI` / `haveI` /
/// `have` / `let` binding of the current `;`-separated step.
fn binds_before(text: &str, i: usize) -> bool {
    let step_start = text[..i].rfind(';').map_or(0, |p| p + 1);
    let step = text[step_start..i].trim_start();
    ["letI ", "haveI ", "have ", "let "]
        .iter()
        .any(|kw| step.starts_with(kw))
}

/// `letI := a; haveI := b; exact T` → `letI := a; haveI := b; T`; `None`
/// unless every step but the last is such a binding and the last is `exact`.
fn exact_term_of(block: &str) -> Option<String> {
    let steps = split_steps(block);
    let (last, bindings) = steps.split_last()?;
    let term = last.trim().strip_prefix("exact ")?;
    let all_bindings = bindings.iter().all(|step| {
        let step = step.trim();
        ["letI ", "haveI ", "have ", "let "]
            .iter()
            .any(|kw| step.starts_with(kw))
    });
    if !all_bindings {
        return None;
    }
    let mut out = String::new();
    for step in bindings {
        out.push_str(step.trim());
        out.push_str("; ");
    }
    out.push_str(term.trim());
    out.push(' ');
    Some(out)
}

/// The `;`-separated steps of a tactic block, splitting only outside
/// brackets.
fn split_steps(block: &str) -> Vec<&str> {
    let mut steps = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (i, b) in block.bytes().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b';' if depth == 0 => {
                steps.push(&block[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    steps.push(&block[start..]);
    steps
}

/// Dependent if-then-else `if h : c then a else b` as Lean elaborates it:
/// `(dite c (fun (h : c) -> a) (fun (h : Not c) -> b))`, so that the name `h`
/// the branches use stays bound. The innermost dependent `if` is converted
/// first; a plain `if` is left to the `ite` pass.
pub(super) fn normalize_dependent_if(src: &str) -> String {
    let mut text = src.to_string();
    loop {
        let Some(next) = last_dependent_if(&text) else {
            return text;
        };
        text = next;
    }
}

/// Convert the last dependent `if` of `text` that has a `then` and an
/// `else`; `None` when there is none.
fn last_dependent_if(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut pos = text.len();
    while let Some(found) = text.get(..pos).and_then(|t| t.rfind("if ")) {
        pos = found;
        if !word_at(bytes, found, "if") {
            continue;
        }
        let Some((name, cond_start)) = dependent_binder(text, found + 3) else {
            continue;
        };
        let Some((then_pos, else_pos, end)) = if_parts(bytes, cond_start) else {
            continue;
        };
        let cond = super::normalize_terms::ite_operand(&text[cond_start..then_pos]);
        let then_branch = text[then_pos + 4..else_pos].trim();
        let else_branch = text[else_pos + 4..end].trim();
        let mut out = String::with_capacity(text.len() + 48);
        out.push_str(&text[..found]);
        out.push_str(&format!(
            "(dite {cond} (fun ({name} : {cond}) -> {then_branch}) (fun ({name} : Not {cond}) -> {else_branch}))"
        ));
        if text[end..].starts_with(|c: char| c.is_alphanumeric()) {
            out.push(' ');
        }
        out.push_str(&text[end..]);
        return Some(out);
    }
    None
}

/// The binder name of `h : c` at byte `start` (right after `if `) and the
/// byte offset of the condition `c`.
fn dependent_binder(text: &str, start: usize) -> Option<(String, usize)> {
    let rest = text.get(start..)?;
    let name_len = rest.find(|c: char| !ident_char(c))?;
    if name_len == 0 || !rest[name_len..].starts_with(" : ") {
        return None;
    }
    Some((rest[..name_len].to_string(), start + name_len + 3))
}

/// Byte offsets of the `then` and `else` of an `if` whose condition starts
/// at `start`, and of the end of its else branch: a closing bracket, a `,`,
/// `;` or `:=` of the depth of the `if`, or an `else` of an enclosing `if`.
fn if_parts(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let mut depth = 0usize;
    let mut nested = 0usize;
    let mut then_pos = None;
    let mut else_pos = None;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => break,
            b')' | b']' | b'}' => depth -= 1,
            b',' | b';' if depth == 0 && else_pos.is_some() => break,
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b'=') => break,
            _ if depth == 0 && word_at(bytes, i, "if") => nested += 1,
            _ if depth == 0 && word_at(bytes, i, "then") && nested == 0 && then_pos.is_none() => {
                then_pos = Some(i);
            }
            _ if depth == 0 && word_at(bytes, i, "else") => {
                if nested > 0 {
                    nested -= 1;
                } else if then_pos.is_some() && else_pos.is_none() {
                    else_pos = Some(i);
                } else {
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    Some((then_pos?, else_pos?, i))
}
