//! Lean 4 → OxiLean normalization passes.
//!
//! Postfix and dotted forms: `E →ₛₗ.[σ] F`, `n !` after projections, `x⁺.f`,
//! binder predicates over dotted names.

/// True for characters that may appear inside a (non-dotted) identifier.
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// Index of the `)` matching the `(` at `open`, if any.
fn matching_close(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// Index of the `(` matching the `)` at `close`, if any.
fn matching_open(chars: &[char], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut k = close + 1;
    while k > 0 {
        k -= 1;
        match chars[k] {
            ')' => depth += 1,
            '(' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// Index of the innermost unmatched `(` to the left of `pos`, if any.
fn enclosing_open(chars: &[char], pos: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut k = pos;
    while k > 0 {
        k -= 1;
        match chars[k] {
            ')' => depth += 1,
            '(' if depth == 0 => return Some(k),
            '(' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Lean cdot function with a projected placeholder: `(f ·.1)` → `(fun cdot_arg -> f cdot_arg.1)`.
///
/// Lean 4 turns the innermost parentheses around `·` into a lambda; every `·`
/// directly inside that group becomes one argument (`(g ·.1 ·.2)` takes two).
/// Only groups where some `·` is immediately projected (`·.field`, `·.1`) are
/// rewritten; plain placeholders such as `(f · - a)` keep their existing form.
pub(super) fn normalize_cdot_projection_fn(src: &str) -> String {
    const CDOT: char = '\u{00B7}';
    if !src.contains(CDOT) {
        return src.to_string();
    }
    let mut chars: Vec<char> = src.chars().collect();
    loop {
        let len = chars.len();
        let target = (0..len).find(|&k| {
            chars[k] == CDOT
                && k + 2 < len
                && chars[k + 1] == '.'
                && (chars[k + 2].is_alphanumeric() || chars[k + 2] == '_')
                && enclosing_open(&chars, k).is_some()
        });
        let Some(cdot_pos) = target else {
            break;
        };
        let Some(open) = enclosing_open(&chars, cdot_pos) else {
            break;
        };
        let Some(close) = matching_close(&chars, open) else {
            break;
        };
        // Placeholders that belong to this group (not to a nested group).
        let mut depth = 0usize;
        let mut slots: Vec<usize> = Vec::new();
        for (k, &c) in chars.iter().enumerate().take(close).skip(open + 1) {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                CDOT if depth == 0 => slots.push(k),
                _ => {}
            }
        }
        let names: Vec<String> = if slots.len() == 1 {
            vec!["cdot_arg".to_string()]
        } else {
            (1..=slots.len()).map(|n| format!("cdot_arg{n}")).collect()
        };
        let mut body = String::new();
        let mut slot_iter = slots.iter().zip(names.iter()).peekable();
        for (k, &c) in chars.iter().enumerate().take(close).skip(open + 1) {
            match slot_iter.peek() {
                Some((&slot, name)) if slot == k => {
                    body.push_str(name);
                    slot_iter.next();
                }
                _ => body.push(c),
            }
        }
        let rewritten = format!("(fun {} -> {})", names.join(" "), body.trim());
        let mut next: Vec<char> = chars[..open].to_vec();
        next.extend(rewritten.chars());
        next.extend_from_slice(&chars[close + 1..]);
        chars = next;
    }
    chars.into_iter().collect()
}

/// Binder predicate `∉`: `∀ i NotMem s, P` → `∀ (i : _) (_ : i NotMem s), P`.
///
/// Lean 4 expands `∀ x ∉ s, p` to `∀ x, x ∉ s → p`; the membership hypothesis is
/// kept as an anonymous binder so the body extent never has to be computed.
/// Runs after `∉` has become ` NotMem ` and before `normalize_bounded_forall`.
pub(super) fn normalize_forall_not_mem_binder(src: &str) -> String {
    if !src.contains("NotMem") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < len {
        let prev_is_word = i > 0 && is_ident_char(chars[i - 1]);
        let kw_len = if prev_is_word {
            0
        } else if chars[i] == '\u{2200}' {
            1
        } else if chars[i..].starts_with(&['f', 'o', 'r', 'a', 'l', 'l'])
            && !chars.get(i + 6).is_some_and(|&c| is_ident_char(c))
        {
            6
        } else {
            0
        };
        if kw_len > 0 {
            if let Some((ident, bound, after)) = parse_not_mem_binder(&chars, i + kw_len) {
                let kw: String = chars[i..i + kw_len].iter().collect();
                result.push_str(&format!("{kw} ({ident} : _) (_ : {ident} NotMem {bound}),"));
                i = after;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Parse `  ident NotMem bound,` starting at `start`; returns (ident, bound, index after `,`).
fn parse_not_mem_binder(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let len = chars.len();
    let mut i = start;
    while i < len && chars[i] == ' ' {
        i += 1;
    }
    let ident_start = i;
    while i < len && is_ident_char(chars[i]) {
        i += 1;
    }
    if i == ident_start {
        return None;
    }
    let ident: String = chars[ident_start..i].iter().collect();
    while i < len && chars[i] == ' ' {
        i += 1;
    }
    if !chars[i..].starts_with(&['N', 'o', 't', 'M', 'e', 'm', ' ']) {
        return None;
    }
    i += 7;
    let bound_start = i;
    let mut depth = 0usize;
    while i < len {
        match chars[i] {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' if depth == 0 => return None,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => break,
            _ => {}
        }
        i += 1;
    }
    if i >= len {
        return None;
    }
    let bound: String = chars[bound_start..i].iter().collect();
    let bound = bound.trim();
    if bound.is_empty() {
        return None;
    }
    Some((ident, bound.to_string(), i + 1))
}

/// Keyword field names: `γ.class` → `γ.class_`, `MonoOver.exists` → `MonoOver.exists_`.
///
/// The OxiLean lexer reads these words as keywords, so a projection or a
/// namespaced constant ending in one cannot be parsed. Only whole field names
/// are renamed (`.class_eq` is left alone).
pub(super) fn rename_keyword_field_names(src: &str) -> String {
    const KEYWORDS: [&str; 4] = ["class", "structure", "exists", "instance"];
    if !src.contains('.') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 8);
    let mut i = 0;
    while i < len {
        result.push(chars[i]);
        if chars[i] == '.' && i > 0 && (is_ident_char(chars[i - 1]) || chars[i - 1] == ')') {
            let field_start = i + 1;
            let mut j = field_start;
            while j < len && is_ident_char(chars[j]) {
                j += 1;
            }
            let field: String = chars[field_start..j].iter().collect();
            if KEYWORDS.contains(&field.as_str()) {
                result.push_str(&field);
                result.push('_');
                i = j;
                continue;
            }
        }
        i += 1;
    }
    result
}

/// Postfix part/norm then projection: `(e)⁺.f` → `(PosPart (e)).f`, `‖x‖₊.f` → `(NNNorm x).f`.
///
/// `⁺`/`⁻` are Mathlib's `posPart`/`negPart` and `‖x‖₊` is `nnnorm`. When such a
/// postfix form on a parenthesized operand is projected, the operand is wrapped
/// in an explicit application so the later `).field` rewrite applies.
/// Runs after `‖…‖` became `(Norm …)` and before `⁺`/`⁻`/`₊` are replaced.
pub(super) fn normalize_postfix_part_projection(src: &str) -> String {
    if !src.contains(['\u{207A}', '\u{207B}', '\u{208A}']) {
        return src.to_string();
    }
    let mut chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i + 2 < chars.len() {
        let is_target = chars[i] == ')'
            && matches!(chars[i + 1], '\u{207A}' | '\u{207B}' | '\u{208A}')
            && chars[i + 2] == '.'
            && chars
                .get(i + 3)
                .is_some_and(|&c| c.is_alphabetic() || c == '_');
        if !is_target {
            i += 1;
            continue;
        }
        let Some(open) = matching_open(&chars, i) else {
            i += 1;
            continue;
        };
        let inner: String = chars[open..=i].iter().collect();
        let replacement = match chars[i + 1] {
            '\u{207A}' => format!("(PosPart {inner})"),
            '\u{207B}' => format!("(NegPart {inner})"),
            _ => match inner.strip_prefix("(Norm ") {
                Some(rest) => format!("(NNNorm {rest}"),
                None => {
                    i += 1;
                    continue;
                }
            },
        };
        let mut next: Vec<char> = chars[..open].to_vec();
        next.extend(replacement.chars());
        let resume = next.len();
        next.extend_from_slice(&chars[i + 2..]);
        chars = next;
        i = resume;
    }
    chars.into_iter().collect()
}
