//! Lean 4 → OxiLean normalization passes.
//!
//! Declaration head binders: untyped binders, bracket notations such as `R[X]`
//! inside instance binders, quoted `Q(..)` types.

/// Byte offset of the `]` that closes a `[` already consumed before `s`.
///
/// Example: for `k[G]] W` (the rest of `→ₗ[k[G]] W`) this returns 4.
pub(super) fn matching_close_bracket(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' if depth == 0 => return Some(idx),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Byte offset of the `)` that closes a `(` already consumed before `s`.
///
/// Example: for `List (List α)) x` (the rest of `Q(List (List α)) x`) this returns 13.
fn matching_close_paren(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(idx),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Qq quotation `Q(T)` → `(QExpr (T))`, keeping the quoted term as the argument.
///
/// Example: `(rα : Q(CommRing α))` → `(rα : (QExpr (CommRing α)))`; nested
/// parentheses such as `Q(List (List α))` are matched as a whole.
pub(super) fn normalize_quote_macro(src: &str) -> String {
    if !src.contains("Q(") {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len() + 16);
    let mut rest = src;
    while let Some(pos) = rest.find("Q(") {
        let word_start = rest[..pos]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '\''));
        let after = &rest[pos + 2..];
        match matching_close_paren(after) {
            Some(close) if word_start => {
                result.push_str(&rest[..pos]);
                result.push_str("(QExpr (");
                result.push_str(&normalize_quote_macro(&after[..close]));
                result.push_str("))");
                rest = &after[close + 1..];
            }
            _ => {
                result.push_str(&rest[..pos + 2]);
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

/// True for the characters of a Lean identifier (`x`, `hφ`, `ι'`, `f₁`).
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// Closing delimiter of a head binder group opener, e.g. `{` → `}` and `⦃` → `⦄`.
fn binder_close(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '{' => Some('}'),
        '\u{2983}' => Some('\u{2984}'),
        '[' => Some(']'),
        _ => None,
    }
}

/// Byte length of the balanced group starting at `s[0]` (an opening delimiter).
///
/// Example: for `{x : F[X]} (y)` this returns 10, the length of `{x : F[X]}`.
fn balanced_group_len(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' | '{' | '[' | '\u{2983}' | '\u{27E8}' => depth += 1,
            ')' | '}' | ']' | '\u{2984}' | '\u{27E9}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(idx + ch.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

/// Untyped head binder group `{N}` / `(p)` / `⦃x y⦄` → `{N : _}` / `(p : _)` / `⦃x y : _⦄`.
///
/// Example: `theorem lift_comp_of {N} [Monoid N] (fi : ∀ i, M i →* N) i : P` becomes
/// `theorem lift_comp_of {N : _} [Monoid N] (fi : ∀ i, M i →* N) i : P`, so later
/// passes see a binder instead of a singleton set `{N}`. Only the groups between the
/// declaration name and the head colon are touched.
pub(super) fn annotate_untyped_head_binders(src: &str) -> String {
    let Some(kw) = ["theorem ", "lemma ", "def ", "axiom "]
        .into_iter()
        .find(|kw| src.starts_with(kw))
    else {
        return src.to_string();
    };
    let after_kw = &src[kw.len()..];
    let name_len = after_kw.find(char::is_whitespace).unwrap_or(after_kw.len());
    let name = &after_kw[..name_len];
    if name.is_empty() || name.contains(['(', '[', ':']) {
        return src.to_string();
    }
    let head_start = kw.len() + name_len;
    let mut out = String::with_capacity(src.len() + 8);
    out.push_str(&src[..head_start]);
    let mut i = head_start;
    while i < src.len() {
        let rest = &src[i..];
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch.is_whitespace() {
            out.push(ch);
            i += ch.len_utf8();
        } else if is_ident_char(ch) {
            let len = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
            out.push_str(&rest[..len]);
            i += len;
        } else if let Some(close) = binder_close(ch) {
            let Some(len) = balanced_group_len(rest) else {
                break;
            };
            let group = &rest[..len];
            let inner = &group[ch.len_utf8()..len - close.len_utf8()];
            let names_only = ch != '['
                && !inner.trim().is_empty()
                && inner
                    .split_whitespace()
                    .all(|w| w.chars().all(is_ident_char));
            if names_only {
                out.push(ch);
                out.push_str(inner.trim());
                out.push_str(" : _");
                out.push(close);
            } else {
                out.push_str(group);
            }
            i += len;
        } else {
            break;
        }
    }
    out.push_str(&src[i..]);
    out
}
