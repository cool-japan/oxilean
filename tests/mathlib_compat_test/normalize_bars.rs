//! Lean 4 → OxiLean normalization passes.
//!
//! Vertical bars and braces: set-builder forms, set literals, absolute values,
//! restriction bars and infix `|` notations.
//!
//! The entry point [`normalize_bar_notations`] runs on the raw Lean text (right
//! after comments are stripped) and decides the role of every `|`:
//! 1. absolute values `|a|` (Mathlib: `atomic("|" noWs) term noWs "|"`),
//! 2. set-builder separators `{ … | … }` (image / binder-predicate forms are
//!    desugared exactly as Mathlib's macros do),
//! 3. bracketed bar notations `μ[|s]`, `μ[f | m]`, `e(p|R)`,
//! 4. prefix restriction notations `Proj| U`,
//! 5. a spaced infix operator `a | b`.
//!
//! Floor and ceiling brackets `⌊a⌋₊`, `⌈a⌉` are rewritten first.
//!
//! [`brace_literal_shape`] classifies the contents of `{ … }` with full bracket
//! depth for the set-literal and singleton passes.

/// Opening brackets tracked for depth (ASCII and the Unicode pairs Mathlib uses).
fn is_open_bracket(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '⟨' | '⟦' | '⁅' | '⟪' | '⦃')
}

/// Closing brackets matching [`is_open_bracket`].
fn is_close_bracket(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '⟩' | '⟧' | '⁆' | '⟫' | '⦄')
}

/// Characters that may occur inside a Lean identifier (`x₁`, `h'`, `aᶜ`, `l!`).
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?')
}

/// Index of the bracket closing the one opened at `open`, counting all bracket kinds.
fn matching_close(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate().skip(open) {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// A lone `|` (not part of `||`, `|||`, `<|`, `|>`, `<|>`).
fn is_bar_token(chars: &[char], i: usize) -> bool {
    if chars.get(i) != Some(&'|') {
        return false;
    }
    let prev = if i > 0 {
        chars.get(i - 1).copied()
    } else {
        None
    };
    let next = chars.get(i + 1).copied();
    prev != Some('<') && prev != Some('|') && next != Some('>') && next != Some('|')
}

/// Position of the first lone `|` at bracket depth 0 of `chars`.
fn first_depth0_bar(chars: &[char]) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate() {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && is_bar_token(chars, k) {
            return Some(k);
        }
    }
    None
}

/// Classify every `|` of a raw Lean 4 declaration and rewrite the bar notations.
///
/// Example: `{x | r < |x|}` → `{x | r < (AbsVal x)}`, `μ[|s]` → `(cond μ (s))`.
pub(super) fn normalize_bar_notations(src: &str) -> String {
    let src = normalize_floor_ceil(src);
    if !src.contains('|') {
        return src;
    }
    let s = convert_abs_pairs(&src);
    let s = rewrite_set_builders(&s);
    let s = rewrite_bracket_bars(&s);
    let s = rewrite_restriction_bars(&s);
    rewrite_infix_bars(&s)
}

/// Floor and ceiling brackets of Mathlib (`Order/Floor/Defs.lean`, `ENat` floor):
/// `⌊a⌋` → `(IntFloor a)`, `⌊a⌋₊` → `(NatFloor a)`, `⌊a⌋ₑ` → `(ENatFloor a)` and the
/// same for `⌈a⌉` with `IntCeil`, `NatCeil`, `ENatCeil`; nested brackets are rewritten too.
fn normalize_floor_ceil(src: &str) -> String {
    if !src.contains(['⌊', '⌈']) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let (close, base) = match c {
            '⌊' => ('⌋', "Floor"),
            '⌈' => ('⌉', "Ceil"),
            _ => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        let mut depth = 0usize;
        let mut end = None;
        for (k, &d) in chars.iter().enumerate().skip(i) {
            if d == c {
                depth += 1;
            } else if d == close {
                depth -= 1;
                if depth == 0 {
                    end = Some(k);
                    break;
                }
            }
        }
        // `a ⌊/⌋ b` / `a ⌈/⌉ b` (floor and ceiling division) are infix operators.
        let Some(end) = end.filter(|&e| chars[i + 1..e].iter().collect::<String>().trim() != "/")
        else {
            out.push(c);
            i += 1;
            continue;
        };
        let inner: String = chars[i + 1..end].iter().collect();
        if inner.trim().is_empty() {
            // `⌊⌋`: malformed, left for the parser to reject.
            out.push(c);
            i += 1;
            continue;
        }
        let (prefix, after) = match chars.get(end + 1) {
            Some('₊') => ("Nat", end + 2),
            Some('ₑ') => ("ENat", end + 2),
            _ => ("Int", end + 1),
        };
        out.push_str(&format!(
            "({prefix}{base} {})",
            normalize_floor_ceil(inner.trim())
        ));
        i = after;
    }
    out
}

/// The words that norm, absolute-value, floor and ceiling brackets become (`‖x‖` → `(Norm x)`,
/// `‖x‖₊` → `(NNNorm x)`, `|x|` → `(AbsVal x)`, `⌈x⌉` → `(IntCeil x)`, …).
const BRACKET_WORDS: [&str; 10] = [
    "Norm",
    "NNNorm",
    "ENorm",
    "AbsVal",
    "IntFloor",
    "NatFloor",
    "ENatFloor",
    "IntCeil",
    "NatCeil",
    "ENatCeil",
];

/// Group the contents of every bracket word of [`BRACKET_WORDS`] that is more than one term, so
/// that the word applies to the whole contents: `(IntCeil n * x)` → `(IntCeil (n * x))`,
/// `(NNNorm a / b)` → `(NNNorm (a / b))`, `(Norm f x)` → `(Norm (f x))`. Runs after the last of
/// these words is written.
pub(super) fn group_bracket_word_contents(src: &str) -> String {
    if !BRACKET_WORDS
        .iter()
        .any(|word| src.contains(&format!("({word} ")))
    {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let word = (chars[i] == '(')
            .then(|| {
                BRACKET_WORDS.iter().find(|word| {
                    let n = word.chars().count();
                    chars
                        .get(i + 1..i + 1 + n)
                        .is_some_and(|w| w.iter().copied().eq(word.chars()))
                        && chars.get(i + 1 + n) == Some(&' ')
                })
            })
            .flatten();
        let close = word.and_then(|_| matching_close(&chars, i));
        if let (Some(word), Some(close)) = (word, close) {
            let start = i + 2 + word.chars().count();
            let inner: String = chars[start.min(close)..close].iter().collect();
            let inner = group_bracket_word_contents(&inner);
            out.push('(');
            out.push_str(word);
            out.push(' ');
            if is_single_term(inner.trim()) || inner.trim().is_empty() {
                out.push_str(&inner);
            } else {
                out.push('(');
                out.push_str(inner.trim());
                out.push(')');
            }
            out.push(')');
            i = close + 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Whether `text` is one term: names, numbers and bracket groups glued together, with no white
/// space or operator outside the brackets: `f`, `x.1`, `(f x)` are one term, `f x`, `n * x` and
/// `-x` are not.
fn is_single_term(text: &str) -> bool {
    let mut depth = 0usize;
    for c in text.chars() {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && !(is_name_char(c) || c == '.') {
            return false;
        }
    }
    !text.is_empty()
}

/// Lean 4 / Mathlib absolute value `|a|` (no space after the opening and before
/// the closing bar) → `(AbsVal a)`, e.g. `|x - y| ≤ |z|` → `(AbsVal x - y) ≤ (AbsVal z)`.
///
/// Bars are paired innermost-first within one bracket group; `|a|ₘ` is left to
/// the `mabs` pass and bars with whitespace on the inner side are never paired.
fn convert_abs_pairs(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut depth = 0usize;
    let mut open_stack: Vec<(usize, usize)> = Vec::new();
    let mut is_opener = vec![false; len];
    let mut is_closer = vec![false; len];
    for i in 0..len {
        let c = chars[i];
        if is_open_bracket(c) {
            depth += 1;
            continue;
        }
        if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
            while open_stack.last().is_some_and(|&(_, d)| d > depth) {
                open_stack.pop();
            }
            continue;
        }
        if !is_bar_token(&chars, i) {
            continue;
        }
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = chars.get(i + 1).copied();
        let next_ok = next != Some('ₘ');
        let can_close =
            next_ok && prev.is_some_and(|p| !p.is_whitespace() && !is_open_bracket(p) && p != ',');
        let can_open = next_ok
            && next.is_some_and(|n| {
                !n.is_whitespace() && !is_close_bracket(n) && n != ',' && n != '_'
            });
        if can_close {
            if let Some(&(open, d)) = open_stack.last() {
                if d == depth {
                    is_opener[open] = true;
                    is_closer[i] = true;
                    open_stack.pop();
                    continue;
                }
            }
        }
        if can_open {
            open_stack.push((i, depth));
        }
    }
    let mut out = String::with_capacity(src.len() + 16);
    for (i, &c) in chars.iter().enumerate() {
        if is_opener[i] {
            out.push_str("(AbsVal ");
        } else if is_closer[i] {
            out.push(')');
        } else {
            out.push(c);
        }
    }
    out
}

/// Rewrite every `{ … | … }` (innermost first) with [`rewrite_builder_contents`].
fn rewrite_set_builders(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(close) = matching_close(&chars, i) {
                let inner: String = chars[i + 1..close].iter().collect();
                let inner = rewrite_set_builders(&inner);
                out.push('{');
                out.push_str(&rewrite_builder_contents(&inner));
                out.push('}');
                i = close + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// One binder of Mathlib's `extBinder` syntax: `x`, `x : T` or `x op e`.
enum ExtBinder {
    /// `x`
    Name(String),
    /// `x : T`
    Typed(String, String),
    /// `x op e` with `op` a binder predicate; holds `x` and `op e`.
    Pred(String, String),
}

/// Binder-predicate operators of `{x op e | p}` / `∃ x op e, p`.
const BINDER_PRED_OPS: [&str; 11] = ["∈", "∉", "⊆", "⊂", "⊇", "⊃", "≤", "≥", "≠", "<", ">"];

/// Split a leading binder identifier (`x`, `x₁`, `_`) off `text`; the rest must be
/// empty or start with whitespace.
fn split_leading_ident(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    let first = text.chars().next()?;
    if !(first.is_alphabetic() || first == '_') {
        return None;
    }
    let end = text
        .char_indices()
        .find(|&(_, c)| !is_name_char(c))
        .map_or(text.len(), |(k, _)| k);
    let rest = &text[end..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((text[..end].to_string(), rest.trim().to_string()))
}

/// The binder predicate operator `rest` starts with (`≤ c` → `≤`), if any.
fn binder_pred_op(rest: &str) -> Option<&'static str> {
    BINDER_PRED_OPS.iter().copied().find(|op| {
        rest.strip_prefix(op)
            .is_some_and(|after| after.starts_with(char::is_whitespace) && !after.trim().is_empty())
    })
}

/// Parse one `extBinder`: `x`, `x : T`, `x ∈ s`, `x < n`, `_ : P`.
fn parse_ext_binder(text: &str) -> Option<ExtBinder> {
    let (name, rest) = split_leading_ident(text)?;
    if rest.is_empty() {
        return Some(ExtBinder::Name(name));
    }
    if let Some(ty) = rest.strip_prefix(':') {
        if ty.starts_with('=') || ty.trim().is_empty() {
            return None;
        }
        return Some(ExtBinder::Typed(name, ty.trim().to_string()));
    }
    binder_pred_op(&rest).map(|_| ExtBinder::Pred(name, rest))
}

/// Parse Mathlib's `extBinders`: one `extBinder`, or a run of parenthesized ones
/// such as `(x : I) (n : N)` or `(w ∈ W) (i)`.
fn parse_ext_binders(text: &str) -> Option<Vec<ExtBinder>> {
    let text = text.trim();
    if !text.starts_with('(') {
        return parse_ext_binder(text).map(|b| vec![b]);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut binders = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        if chars[i] != '(' {
            return None;
        }
        let close = matching_close(&chars, i)?;
        let inner: String = chars[i + 1..close].iter().collect();
        binders.push(parse_ext_binder(&inner)?);
        i = close + 1;
    }
    if binders.is_empty() {
        None
    } else {
        Some(binders)
    }
}

/// True when `text` has a `:` (type ascription or `:=`) at bracket depth 0.
fn has_depth0_colon(text: &str) -> bool {
    let mut depth = 0usize;
    for c in text.chars() {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if c == ':' && depth == 0 {
            return true;
        }
    }
    false
}

/// True when `text` is one bracket group `( … )` spanning the whole text.
fn is_single_paren_group(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.first() == Some(&'(') && matching_close(&chars, 0) == Some(chars.len() - 1)
}

/// A bound-variable name that does not occur as an identifier in `text`.
fn fresh_var(text: &str) -> String {
    let words: Vec<&str> = text.split(|c: char| !is_name_char(c)).collect();
    let mut k = 0usize;
    loop {
        for base in ["y", "z", "w", "v", "u"] {
            let cand = if k == 0 {
                base.to_string()
            } else {
                format!("{base}{k}")
            };
            if !words.contains(&cand.as_str()) {
                return cand;
            }
        }
        k += 1;
    }
}

/// Desugar the contents of a Mathlib set-builder `{ L | R }`:
/// - `{x op e | p}` (binder predicate other than `∈`) → `{x | x op e ∧ (p)}`,
///   e.g. `{a ≤ c | IsAtom a}` → `{a | a ≤ c ∧ (IsAtom a)}`;
/// - image form `{t | bs}` (Mathlib macro `{x | ∃ᵉ bs, t = x}`) when `t` is not a
///   binder and `bs` are `extBinders`, e.g. `{f x | x ∈ s}` → `{y | ∃ x, x ∈ s ∧ (f x) = y}`.
///
/// Plain `{x | p}`, `{x : T | p}`, `{x ∈ s | p}` and pattern forms are kept.
fn rewrite_builder_contents(inner: &str) -> String {
    let chars: Vec<char> = inner.chars().collect();
    let Some(bar) = first_depth0_bar(&chars) else {
        return inner.to_string();
    };
    let lhs: String = chars[..bar].iter().collect();
    let rhs: String = chars[bar + 1..].iter().collect();
    let (lhs, rhs) = (lhs.trim(), rhs.trim());
    if lhs.is_empty() || rhs.is_empty() || has_depth0_colon(lhs) {
        return inner.to_string();
    }
    if let Some((name, rest)) = split_leading_ident(lhs) {
        if rest.is_empty() {
            return inner.to_string();
        }
        if let Some(op) = binder_pred_op(&rest) {
            if op == "∈" {
                return inner.to_string();
            }
            return format!("{name} | {name} {rest} ∧ ({rhs})");
        }
    }
    let Some(binders) = parse_ext_binders(rhs) else {
        return inner.to_string();
    };
    let var = fresh_var(inner);
    let mut body = String::new();
    for binder in &binders {
        match binder {
            ExtBinder::Name(x) => body.push_str(&format!("∃ {x}, ")),
            ExtBinder::Typed(x, ty) => body.push_str(&format!("∃ ({x} : {ty}), ")),
            ExtBinder::Pred(x, pred) => body.push_str(&format!("∃ {x}, {x} {pred} ∧ ")),
        }
    }
    let term = if is_single_paren_group(lhs) {
        lhs.to_string()
    } else {
        format!("({lhs})")
    };
    format!("{var} | {body}{term} = {var}")
}

/// Bracketed bar notations written without a space after the head:
/// `μ[|s]` → `(cond μ (s))`, `μ[f | m]` → `(condBar μ (f) (m))` (Mathlib's
/// `cond μ s f` and `condExp m μ f` share this syntax), `e(p|R)` → `(e (p) (R))`.
///
/// `J(a | b)` is left to `normalize_jacobi_symbol` and the quotations `Q(…)` / `q(…)`
/// to `normalize_metaprogramming`. Every bracket group is processed once.
fn rewrite_bracket_bars(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if (c == '[' || c == '(') && i > 0 && !chars[i - 1].is_whitespace() {
            if let Some(close) = matching_close(&chars, i) {
                let inner: String = chars[i + 1..close].iter().collect();
                let inner = rewrite_bracket_bars(&inner);
                if let Some(replacement) = bracket_bar_replacement(&mut out, c, &inner) {
                    out.push_str(&replacement);
                } else {
                    out.push(c);
                    out.push_str(&inner);
                    out.push(chars[close]);
                }
                i = close + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Build the replacement for `head[inner]` / `head(inner)` when `inner` has a
/// depth-0 bar; pops the head term off `out`.
fn bracket_bar_replacement(out: &mut String, open: char, inner: &str) -> Option<String> {
    let chars: Vec<char> = inner.chars().collect();
    let bar = first_depth0_bar(&chars)?;
    let before: String = chars[..bar].iter().collect();
    let after: String = chars[bar + 1..].iter().collect();
    let (before, after) = (before.trim().to_string(), after.trim().to_string());
    if after.is_empty() || (open == '(' && before.is_empty()) {
        return None;
    }
    let head = take_head_term(out, open == '[')?;
    let after = if open == '[' {
        desugar_condition(&after)
    } else {
        after
    };
    Some(if before.is_empty() {
        format!("(cond {head} ({after}))")
    } else if open == '[' {
        format!("(condBar {head} ({before}) ({after}))")
    } else {
        format!("({head} ({before}) ({after}))")
    })
}

/// Conditioning operand of `μ[s | X in t]` / `μ[s | X ← x]` → `X ⁻¹' t` / `X ⁻¹' {x}`
/// (Mathlib's macros); any other operand is returned unchanged.
fn desugar_condition(cond: &str) -> String {
    let chars: Vec<char> = cond.chars().collect();
    let mut depth = 0usize;
    for k in 0..chars.len() {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c.is_whitespace() {
            let rest: String = chars[k..].iter().collect();
            let var: String = chars[..k].iter().collect();
            if let Some(set) = rest.strip_prefix(" in ") {
                return format!("{} ⁻¹' {}", var.trim(), set.trim());
            }
            if let Some(value) = rest.strip_prefix(" ← ") {
                return format!("{} ⁻¹' {{{}}}", var.trim(), value.trim());
            }
        }
    }
    cond.to_string()
}

/// Heads whose `(` opens a notation with its own `|`: the Jacobi symbol `J(a | b)` and
/// the quotations `Q(…)` / `q(…)` of Qq.
fn is_bar_notation_head(head: &str) -> bool {
    matches!(head, "J" | "Q" | "q")
}

/// True when the bracket at `open` directly follows the standalone Jacobi head `J`
/// (`J(`, not `fJ(` or `x.J(`). The contents of a quotation `Q(…)` are a term, where a
/// spaced `|` is the infix operator as anywhere else.
fn follows_jacobi_head(chars: &[char], open: usize) -> bool {
    if open == 0 || chars[open - 1] != 'J' {
        return false;
    }
    open < 2 || !(is_name_char(chars[open - 2]) || chars[open - 2] == '.')
}

/// Remove and return the term directly before a bracket: an identifier, or (when
/// `allow_group`) a parenthesized group. A head of [`is_bar_notation_head`] is never taken.
fn take_head_term(out: &mut String, allow_group: bool) -> Option<String> {
    let chars: Vec<char> = out.chars().collect();
    let last = *chars.last()?;
    let start = if last == ')' && allow_group {
        let mut depth = 0usize;
        let mut k = chars.len();
        loop {
            k = k.checked_sub(1)?;
            if is_close_bracket(chars[k]) {
                depth += 1;
            } else if is_open_bracket(chars[k]) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break k;
                }
            }
        }
    } else if is_name_char(last) {
        let mut k = chars.len();
        while k > 0 && (is_name_char(chars[k - 1]) || chars[k - 1] == '.') {
            k -= 1;
        }
        if !chars[k].is_alphabetic() {
            return None;
        }
        k
    } else {
        return None;
    };
    let head: String = chars[start..].iter().collect();
    if is_bar_notation_head(&head) {
        return None;
    }
    let keep: String = chars[..start].iter().collect();
    *out = keep;
    Some(head)
}

/// The innermost open bracket at each position (`None` at top level).
fn innermost_openers(chars: &[char]) -> Vec<Option<(char, usize)>> {
    let mut stack: Vec<(char, usize)> = Vec::new();
    let mut result = Vec::with_capacity(chars.len());
    for (k, &c) in chars.iter().enumerate() {
        if is_close_bracket(c) {
            stack.pop();
        }
        result.push(stack.last().copied());
        if is_open_bracket(c) {
            stack.push((c, k));
        }
    }
    result
}

/// Prefix restriction notation `X| U` (e.g. Mathlib's local `Proj| U`,
/// `Proj.T| U`) → `X Restrict U`, the word already used for `↾`.
fn rewrite_restriction_bars(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let openers = innermost_openers(&chars);
    let mut out = String::with_capacity(src.len() + 16);
    for (i, &c) in chars.iter().enumerate() {
        let is_restriction = is_bar_token(&chars, i)
            && i > 0
            && is_name_char(chars[i - 1])
            && chars.get(i + 1).is_some_and(|n| n.is_whitespace())
            && !matches!(openers[i], Some(('{', _)) | Some(('[', _)));
        if is_restriction {
            out.push_str(" Restrict");
        } else {
            out.push(c);
        }
    }
    out
}

/// End of the statement: the first `:=` at bracket depth 0 (or the text length).
fn statement_end(chars: &[char]) -> usize {
    let mut depth = 0usize;
    for k in 0..chars.len() {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c == ':' && chars.get(k + 1) == Some(&'=') {
            return k;
        }
    }
    chars.len()
}

/// True when `chars[start..end]` holds, at its own bracket depth, syntax that
/// introduces `|` alternatives: `=>`, `fun`, `λ`, `match` or `with`.
fn group_has_alternatives(chars: &[char], start: usize, end: usize) -> bool {
    let mut depth = 0usize;
    let mut k = start;
    while k < end {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if c == '=' && chars.get(k + 1) == Some(&'>') || c == 'λ' {
                return true;
            }
            if c.is_alphabetic() && (k == 0 || !is_name_char(chars[k - 1])) {
                let mut e = k;
                while e < end && is_name_char(chars[e]) {
                    e += 1;
                }
                let word: String = chars[k..e].iter().collect();
                if matches!(word.as_str(), "fun" | "match" | "with") {
                    return true;
                }
                k = e;
                continue;
            }
        }
        k += 1;
    }
    false
}

/// A spaced binary `|` between two operands, e.g. the Sheffer stroke
/// `a | (b | bᶜ)` → `a Stroke (b Stroke bᶜ)`.
///
/// Only bars inside parentheses or at the top level of the statement are
/// considered, never in a group with match / `fun` alternatives, and never
/// directly inside the Jacobi symbol `J(a | b)`.
fn rewrite_infix_bars(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let stmt_end = statement_end(&chars);
    let openers = innermost_openers(&chars);
    let mut out = String::with_capacity(src.len() + 16);
    for (i, &c) in chars.iter().enumerate() {
        if i < stmt_end && is_infix_bar(&chars, i) {
            let group = match openers[i] {
                None => Some((0, stmt_end)),
                Some(('(', open)) if !follows_jacobi_head(&chars, open) => {
                    matching_close(&chars, open).map(|close| (open + 1, close))
                }
                Some(_) => None,
            };
            if group.is_some_and(|(start, end)| !group_has_alternatives(&chars, start, end)) {
                out.push_str("Stroke");
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// A lone `|` with whitespace on both sides, an operand before and one after.
fn is_infix_bar(chars: &[char], i: usize) -> bool {
    if !is_bar_token(chars, i) || i == 0 {
        return false;
    }
    if !chars[i - 1].is_whitespace() || !chars.get(i + 1).is_some_and(|n| n.is_whitespace()) {
        return false;
    }
    let prev = chars[..i].iter().rev().find(|c| !c.is_whitespace());
    let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
    let operand_end = prev.is_some_and(|&p| is_name_char(p) || is_close_bracket(p));
    let operand_start =
        next.is_some_and(|&n| is_name_char(n) || matches!(n, '(' | '[' | '⟨' | '¬' | '-' | '↑'));
    operand_end && operand_start
}

/// Shape of the contents of `{ … }` for the set-literal passes.
pub(super) enum BraceShape {
    /// `{}` / `{ }` — the empty collection `∅`.
    Empty,
    /// `{a, b, c}` (at least one element separator); elements in order.
    Literal(Vec<String>),
    /// Anything else (singleton, binder, set-builder, structure instance).
    Other,
}

/// Binder-notation heads (after the symbol passes) whose own `,` separates the
/// binders from the body, e.g. ` BigProd i Mem s, x i`.
const BINDER_HEAD_WORDS: [&str; 17] = [
    "BigProd",
    "BigSum",
    "BigUnion",
    "BigInter",
    "ISup",
    "IInf",
    "TProd",
    "Tsum",
    "Integral",
    "IntegralInv",
    "AvgIntegral",
    "AvgIntegralInv",
    "CurveIntegral",
    "ContourIntegral",
    "BigDirectSum",
    "forall",
    "exists",
];

/// Classify set-literal contents with full bracket depth: `{(p : R), θ - a}` and
/// `{∏ i ∈ s, x i}` (the binder's comma is not a separator; one element) are literals.
pub(super) fn brace_literal_shape(inner: &str) -> BraceShape {
    let chars: Vec<char> = inner.chars().collect();
    if chars.iter().all(|c| c.is_whitespace()) {
        return BraceShape::Empty;
    }
    let mut elements = Vec::new();
    let mut current = String::new();
    let mut separators = 0usize;
    let mut pending_binders = 0usize;
    let mut binder_commas = 0usize;
    let mut depth = 0usize;
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if c == ':' || is_bar_token(&chars, k) || (c == '/' && chars.get(k + 1) == Some(&'/')) {
                return BraceShape::Other;
            }
            if c == '∀' || c == '∃' {
                pending_binders += 1;
            } else if c.is_alphabetic() && (k == 0 || !is_name_char(chars[k - 1])) {
                let mut e = k;
                while e < chars.len() && is_name_char(chars[e]) {
                    e += 1;
                }
                let word: String = chars[k..e].iter().collect();
                if word == "with" {
                    return BraceShape::Other;
                }
                if BINDER_HEAD_WORDS.contains(&word.as_str()) {
                    pending_binders += 1;
                }
                current.push_str(&word);
                k = e;
                continue;
            } else if c == ',' {
                if pending_binders > 0 {
                    pending_binders -= 1;
                    binder_commas += 1;
                } else {
                    separators += 1;
                    elements.push(current.trim().to_string());
                    current.clear();
                    k += 1;
                    continue;
                }
            }
        }
        current.push(c);
        k += 1;
    }
    if separators == 0 && binder_commas == 0 {
        return BraceShape::Other;
    }
    elements.push(current.trim().to_string());
    if elements.iter().any(|e| e.is_empty()) {
        return BraceShape::Other;
    }
    BraceShape::Literal(elements)
}

/// True when `inner` has a `ch` at bracket depth 0 (`{f (a, b)}` has no such `,`).
pub(super) fn has_depth0_char(inner: &str, ch: char) -> bool {
    let mut depth = 0usize;
    for c in inner.chars() {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c == ch {
            return true;
        }
    }
    false
}

/// Build `insert a (insert b (singleton c))` for the literal `{a, b, c}`;
/// compound elements are parenthesized, e.g. `{x * y, x}` → `(insert (x * y) (singleton x))`.
pub(super) fn build_set_literal(elements: &[String]) -> String {
    let wrap = |e: &str| -> String {
        if e.chars().any(char::is_whitespace) && !is_single_paren_group(e) {
            format!("({e})")
        } else {
            e.to_string()
        }
    };
    match elements {
        [] => "empty_set".to_string(),
        [last] => format!("(singleton {})", wrap(last)),
        [first, rest @ ..] => format!("(insert {} {})", wrap(first), build_set_literal(rest)),
    }
}
