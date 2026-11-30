//! Lean 4 → OxiLean normalization passes.
//!
//! Big operators and quantifiers whose binder carries a type or has several
//! groups: `⨁ i : S, β i`, `⨁ (i) (j), δ i j`, `∑ x : ∀ i, κ i, f x`, `Σ a b, γ a b`.

/// True for a Lean binder-notation symbol that is followed by binders and a comma
/// (`∀ x, P`, `∑ i ∈ s, f i`, `⨁ i, β i`, `Σ a, β a`, `∫ x in s, f x ∂μ`).
fn is_binder_op(c: char) -> bool {
    matches!(
        c,
        '∀' | '∃'
            | 'Π'
            | 'Σ'
            | '∑'
            | '∏'
            | '⨁'
            | '⨂'
            | '⨆'
            | '⨅'
            | '⋃'
            | '⋂'
            | '∫'
            | '∮'
            | '⨍'
    )
}

/// True for a modifier that may follow a binder symbol without ending it
/// (`∃!`, `Σ'`, `∑ᶠ`, `∏ᶠ`, `∫⁻`, `∀ᶠ`, `∀ᵐ`, `Σₗ`).
fn is_binder_op_suffix(c: char) -> bool {
    matches!(c, '!' | '\'' | 'ᶠ' | 'ᵐ' | 'ᵖ' | '⁻' | 'ₗ' | 'ᶜ')
}

/// True for a character that may occur inside a Lean identifier (`x`, `f₁`, `hx'`, `i!`).
fn is_lean_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '!' || c == '?'
}

/// Opening bracket kinds tracked when scanning a Lean term (`(`, `[`, `{`, `⟨`, `⦃`, `⟦`, `⁅`).
fn is_open_bracket(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '⟨' | '⦃' | '⟦' | '⁅')
}

/// Closing bracket kinds tracked when scanning a Lean term (`)`, `]`, `}`, `⟩`, `⦄`, `⟧`, `⁆`).
fn is_close_bracket(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '⟩' | '⦄' | '⟧' | '⁆')
}

/// Length of the binder symbol starting at `i` (symbol plus modifiers), or 0 when
/// `chars[i]` does not start a comma-terminated binder notation (`⋃₀ S` has no binder,
/// `Π₀ i, β i` has one).
fn binder_op_len(chars: &[char], i: usize) -> usize {
    if !is_binder_op(chars[i]) {
        return 0;
    }
    let mut j = i + 1;
    if matches!(chars[i], '⋃' | '⋂') && chars.get(j) == Some(&'₀') {
        return 0;
    }
    if chars[i] == 'Π' && chars.get(j) == Some(&'₀') {
        j += 1;
    }
    while j < chars.len() && is_binder_op_suffix(chars[j]) {
        j += 1;
    }
    j - i
}

/// True when the keyword `in` of a filter binder (`∀ᶠ x : T in l, p x`) starts at `i`.
fn is_in_keyword_at(chars: &[char], i: usize) -> bool {
    chars[i] == 'i'
        && chars.get(i + 1) == Some(&'n')
        && i > 0
        && chars[i - 1].is_whitespace()
        && chars.get(i + 2).is_some_and(|c| c.is_whitespace())
}

/// Scan the Lean term that follows a binder `:` and return the index of the comma that
/// ends it, following Lean's rule that a binder notation inside the type consumes its
/// own comma: in `∀ m : ∀ i, E i, P m` the type is `∀ i, E i`. A filter binder's `in` or
/// a measure's `∂` also ends the type (`∀ᶠ x : ∀ i, α i in pi f, p x`). The second component is
/// true when the type contains such a nested binder notation at bracket depth 0. With
/// `until_arrow` the type is that of a `fun x : T => b` binder and ends at `=>` / `↦`.
fn scan_binder_type(chars: &[char], start: usize, until_arrow: bool) -> Option<(usize, bool)> {
    let mut depth = 0usize;
    let mut pending = 0usize;
    let mut nested = false;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
        } else if depth == 0 {
            if until_arrow {
                if c == '↦' || (c == '=' && chars.get(i + 1) == Some(&'>')) {
                    return Some((i, nested));
                }
            } else if pending == 0 && (c == '∂' || is_in_keyword_at(chars, i)) {
                return Some((i, nested));
            }
            if c == ',' {
                if pending == 0 {
                    if until_arrow {
                        return None;
                    }
                    return Some((i, nested));
                }
                pending -= 1;
            } else if c == ':' && chars.get(i + 1) == Some(&'=') {
                return None;
            } else {
                let op_len = binder_op_len(chars, i);
                if op_len > 0 {
                    pending += 1;
                    nested = true;
                    i += op_len;
                    continue;
                }
            }
        }
        i += 1;
    }
    None
}

/// True for a binder predicate symbol (`∑ x ∈ s, f x`, `∀ ε > 0, P ε`, `∏ᵖ p ∣ n, f p`).
fn is_binder_pred(c: char) -> bool {
    matches!(
        c,
        '∈' | '∉' | '⊆' | '⊂' | '⊇' | '⊃' | '<' | '≤' | '>' | '≥' | '≠' | '∣'
    )
}

/// True when the keyword `fun` starts at `i` (word boundaries on both sides).
fn is_fun_keyword_at(chars: &[char], i: usize) -> bool {
    chars[i] == 'f'
        && chars.get(i + 1) == Some(&'u')
        && chars.get(i + 2) == Some(&'n')
        && (i == 0 || !is_lean_ident_char(chars[i - 1]))
        && chars.get(i + 3).is_some_and(|c| c.is_whitespace())
}

/// Skip bare binder names (`x`, `x y`, `_`) from `j`; returns the end and the name count.
fn skip_binder_names(chars: &[char], mut j: usize) -> (usize, usize) {
    let mut names = 0usize;
    loop {
        let mut k = j;
        while k < chars.len() && chars[k] == ' ' {
            k += 1;
        }
        let name_start = k;
        while k < chars.len() && is_lean_ident_char(chars[k]) {
            k += 1;
        }
        if k == name_start {
            return (k, names);
        }
        j = k;
        names += 1;
    }
}

/// Parenthesize a binder type that itself contains a comma-binder notation.
///
/// Lean: `∀ m : ∀ i, E i, P m` → `∀ m : (∀ i, E i), P m`;
/// `∑ x : ∀ i, κ i, ∏ i, f i (x i)` → `∑ x : (∀ i, κ i), ∏ i, f i (x i)`;
/// `∃ f : (∀ n, E n) → ∀ n, E n, P f` → `∃ f : ((∀ n, E n) → ∀ n, E n), P f`;
/// `∏ᶠ a ∈ ⋃ i : ι, t i, f a` → `∏ᶠ a ∈ (⋃ i : ι, t i), f a`;
/// `fun s : Σ n : A, B n => b` → `fun s : (Σ n : A, B n) => b`.
/// Applies to every binder notation (`∀ ∃ Π Σ ∑ ∏ ⨁ ⨂ ⨆ ⨅ ⋃ ⋂ ∫`) with bare binder names
/// before the colon or binder predicate, and to `fun` binders, so later passes, which end
/// a binder type at its first comma, see a single bracketed type.
pub(super) fn parenthesize_nested_binder_types(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    parenthesize_nested_binder_types_in(&chars)
}

/// Worker of [`parenthesize_nested_binder_types`] on a char slice (recursive on types).
fn parenthesize_nested_binder_types_in(chars: &[char]) -> String {
    let len = chars.len();
    let mut out = String::with_capacity(len + 16);
    let mut i = 0;
    while i < len {
        let is_fun = is_fun_keyword_at(chars, i);
        let head_len = if is_fun { 3 } else { binder_op_len(chars, i) };
        if head_len == 0 {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let (j, names) = skip_binder_names(chars, i + head_len);
        let sep_ok = names > 0
            && j < len
            && ((chars[j] == ':' && chars.get(j + 1) != Some(&'='))
                || (!is_fun && is_binder_pred(chars[j])));
        if !sep_ok {
            out.extend(&chars[i..i + head_len]);
            i += head_len;
            continue;
        }
        let type_start = j + 1;
        match scan_binder_type(chars, type_start, is_fun) {
            Some((end, true)) => {
                out.extend(&chars[i..type_start]);
                let ty: String = parenthesize_nested_binder_types_in(&chars[type_start..end]);
                out.push_str(&ty[..ty.len() - ty.trim_start().len()]);
                out.push('(');
                out.push_str(ty.trim());
                out.push(')');
                out.push_str(&ty[ty.trim_end().len()..]);
                i = end;
            }
            _ => {
                out.extend(&chars[i..type_start]);
                i = type_start;
            }
        }
    }
    out
}

/// True when `chars[i..]` starts with `pat`.
fn starts_with_at(chars: &[char], i: usize, pat: &str) -> bool {
    let mut k = i;
    for p in pat.chars() {
        if chars.get(k) != Some(&p) {
            return false;
        }
        k += 1;
    }
    true
}

/// Split a sigma binder with several names into nested sigmas.
///
/// Lean: `Σ c d, c ⟶ d` → `Σ c, Σ d, c ⟶ d`; `Σ k l : ℕ, B k l` → `Σ k : ℕ, Σ l : ℕ, B k l`;
/// `Σ' xs ys : List α, P xs ys` → `Σ' xs : List α, Σ' ys : List α, P xs ys`
/// (also `Σₗ` / `Σₗ'`), which is how Lean elaborates a multi-name sigma binder.
pub(super) fn split_multi_name_sigma_binders(src: &str) -> String {
    if !src.contains('Σ') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(len + 16);
    let mut i = 0;
    while i < len {
        if chars[i] != 'Σ' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut op_end = i + 1;
        while op_end < len && matches!(chars[op_end], 'ₗ' | '\'') {
            op_end += 1;
        }
        let op: String = chars[i..op_end].iter().collect();
        let mut names: Vec<String> = Vec::new();
        let mut j = op_end;
        loop {
            let mut k = j;
            while k < len && chars[k] == ' ' {
                k += 1;
            }
            let name_start = k;
            while k < len && is_lean_ident_char(chars[k]) {
                k += 1;
            }
            if k == name_start {
                break;
            }
            names.push(chars[name_start..k].iter().collect());
            j = k;
        }
        let mut k = j;
        while k < len && chars[k] == ' ' {
            k += 1;
        }
        let ty: Option<(String, usize)> = if k < len && chars[k] == ',' {
            Some((String::new(), k))
        } else if k < len && chars[k] == ':' && chars.get(k + 1) != Some(&'=') {
            scan_binder_type(&chars, k + 1, false).and_then(|(end, _)| {
                (chars[end] == ',').then(|| {
                    (
                        chars[k + 1..end]
                            .iter()
                            .collect::<String>()
                            .trim()
                            .to_string(),
                        end,
                    )
                })
            })
        } else {
            None
        };
        match ty {
            Some((ty, comma)) if names.len() > 1 => {
                let groups: Vec<String> = names
                    .iter()
                    .map(|n| {
                        if ty.is_empty() {
                            format!("{op} {n},")
                        } else {
                            format!("{op} {n} : {ty},")
                        }
                    })
                    .collect();
                out.push_str(&groups.join(" "));
                i = comma + 1;
            }
            _ => {
                out.push_str(&op);
                i = op_end;
            }
        }
    }
    out
}

/// Index where the body of a Lean binder notation that starts at `start` ends: the first
/// bracket-depth-0 `:=`, unmatched closing bracket, ` where`, `then`, `else`, or comma that
/// no nested binder notation claims. With `prec67` the body is a `term:67` (`∏ᵖ p ∣ n, f p = g`)
/// and also ends before a depth-0 operator binding looser than 67 (`=`, `+`, `∈`, `∪`, `∧`, `→` …).
fn lean_body_end(chars: &[char], start: usize, prec67: bool) -> usize {
    let mut depth = 0usize;
    let mut pending = 0usize;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            if depth == 0 {
                return i;
            }
            depth -= 1;
        } else if depth == 0 {
            if c == ':' && chars.get(i + 1) == Some(&'=') {
                return i;
            }
            if c == ' '
                && [" where", " then ", " else "]
                    .iter()
                    .any(|kw| starts_with_at(chars, i, kw))
            {
                return i;
            }
            if c == ',' {
                if pending == 0 {
                    return i;
                }
                pending -= 1;
            } else if prec67
                && pending == 0
                && matches!(
                    c,
                    '=' | '≠'
                        | '<'
                        | '>'
                        | '≤'
                        | '≥'
                        | '+'
                        | '-'
                        | '∧'
                        | '∨'
                        | '↔'
                        | '→'
                        | '∣'
                        | '∈'
                        | '∉'
                        | '⊆'
                        | '⊂'
                        | '⊇'
                        | '⊃'
                        | '∪'
                        | '≡'
                        | '≈'
                        | '×'
                )
            {
                return i;
            } else {
                let op_len = binder_op_len(chars, i);
                if op_len > 0 {
                    pending += 1;
                    i += op_len;
                    continue;
                }
            }
        }
        i += 1;
    }
    chars.len()
}

/// Turn the Lean binders of a big operator into `fun` binders: `i : ι` → `(i : ι)`,
/// `i j` / `(i : ι) (j)` stay as they are.
fn binders_as_fun_binders(binders: &str) -> String {
    let b = binders.trim();
    if !b.starts_with('(') && b.contains(':') {
        format!("({b})")
    } else {
        b.to_string()
    }
}

/// Rewrite the scoped big operators of Mathlib that take an extra argument or wrap the
/// result into their defining application, keeping every operand.
///
/// Lean: `⨂[R] i, s i` → `PiTensorProduct R (fun i => s i)`;
/// `⨂ₜ[R] i, f i` → `tprod R (fun i => f i)`;
/// `⨂ₛ[R] i, f i` → `SymmetricPower.tprod R (fun i => f i)`;
/// `Σₗ i, α i` → `Lex (Sigma (fun i => α i))`, `Σₗ' i, α i` → `Lex (PSigma (fun i => α i))`;
/// `∏ᵖ p ∣ n, f p` → `prodPrimeFactors (fun p => f p) (n)`;
/// `∑'[L] a, f a` → `tsum (fun a => f a) (L)`, `∏'[L] a, f a` → `tprod (fun a => f a) (L)`
/// (Mathlib's `scoped f => tsum f L`, body a `term:67`).
pub(super) fn normalize_scoped_big_operators(src: &str) -> String {
    if !src.contains('⨂')
        && !src.contains("Σₗ")
        && !src.contains("∏ᵖ")
        && !src.contains("∑'[")
        && !src.contains("∏'[")
    {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    normalize_scoped_big_operators_in(&chars)
}

/// Worker of [`normalize_scoped_big_operators`] on a char slice (recursive on bodies).
fn normalize_scoped_big_operators_in(chars: &[char]) -> String {
    let len = chars.len();
    let mut out = String::with_capacity(len + 32);
    let mut i = 0;
    while i < len {
        match scoped_big_operator_at(chars, i) {
            Some((replacement, end)) => {
                out.push_str(&replacement);
                i = end;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

/// Recognize one scoped big operator (see [`normalize_scoped_big_operators`]) at `i`;
/// returns its application form and the index after its body.
fn scoped_big_operator_at(chars: &[char], i: usize) -> Option<(String, usize)> {
    let len = chars.len();
    // (head, index of the first binder char, closing wrapper, divisor bound, body is a
    // `term:67`)
    let (head, binder_start, close, divides, prec67) =
        if let Some((name, filter, after)) = filtered_infinite_operator_at(chars, i) {
            (
                format!("{name} "),
                after,
                format!(" ({filter})"),
                false,
                true,
            )
        } else if starts_with_at(chars, i, "⨂ₜ[")
            || starts_with_at(chars, i, "⨂ₛ[")
            || starts_with_at(chars, i, "⨂[")
        {
            let open = if chars[i + 1] == '[' { i + 1 } else { i + 2 };
            let mut depth = 0usize;
            let mut k = open;
            while k < len {
                match chars[k] {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                k += 1;
            }
            if k >= len || chars.get(k + 1) == Some(&'^') {
                return None;
            }
            let ring: String = chars[open + 1..k].iter().collect();
            let name = if open == i + 1 {
                "PiTensorProduct"
            } else if chars[i + 1] == 'ₛ' {
                "SymmetricPower.tprod"
            } else {
                "tprod"
            };
            (
                format!("{name} ({}) ", ring.trim()),
                k + 1,
                String::new(),
                false,
                false,
            )
        } else if starts_with_at(chars, i, "Σₗ'") {
            (
                "Lex (PSigma ".to_string(),
                i + 3,
                ")".to_string(),
                false,
                false,
            )
        } else if starts_with_at(chars, i, "Σₗ") {
            (
                "Lex (Sigma ".to_string(),
                i + 2,
                ")".to_string(),
                false,
                false,
            )
        } else if starts_with_at(chars, i, "∏ᵖ") {
            (
                "prodPrimeFactors ".to_string(),
                i + 2,
                String::new(),
                true,
                true,
            )
        } else {
            return None;
        };
    // Binders end at the first depth-0 comma (a divisor bound ends at `∣`).
    let mut depth = 0usize;
    let mut k = binder_start;
    let mut bar = None;
    while k < len {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
        } else if depth == 0 && c == ',' {
            break;
        } else if depth == 0 && c == '∣' && bar.is_none() {
            bar = Some(k);
        } else if depth == 0 && c == ':' && chars.get(k + 1) == Some(&'=') {
            return None;
        }
        k += 1;
    }
    if k >= len {
        return None;
    }
    let comma = k;
    let body_start = comma + 1;
    let body_end = lean_body_end(chars, body_start, prec67);
    let body = normalize_scoped_big_operators_in(&chars[body_start..body_end]);
    let body = body.trim();
    if divides {
        let bar = bar?;
        let var: String = chars[binder_start..bar].iter().collect();
        let bound: String = chars[bar + 1..comma].iter().collect();
        let bound = normalize_scoped_big_operators_in(&bound.chars().collect::<Vec<_>>());
        let replacement = format!(
            "{head}(fun {} => {body}) ({})",
            binders_as_fun_binders(&var),
            bound.trim()
        );
        return Some((replacement, body_end));
    }
    let binders: String = chars[binder_start..comma].iter().collect();
    if binders.trim().is_empty() {
        return None;
    }
    let replacement = format!(
        "{head}(fun {} => {body}){close}",
        binders_as_fun_binders(&binders)
    );
    Some((replacement, body_end))
}

/// `∑'[L]` / `∏'[L]` at `i`: the function (`tsum` / `tprod`), the filter `L` and the
/// index just after `]`.
fn filtered_infinite_operator_at(
    chars: &[char],
    i: usize,
) -> Option<(&'static str, String, usize)> {
    let name = if starts_with_at(chars, i, "∑'[") {
        "tsum"
    } else if starts_with_at(chars, i, "∏'[") {
        "tprod"
    } else {
        return None;
    };
    let open = i + 2;
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate().skip(open) {
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                let filter: String = chars[open + 1..k].iter().collect();
                return Some((name, filter.trim().to_string(), k + 1));
            }
        }
    }
    None
}

/// For a big operator over a destructuring pattern, `∑ ⟨d, e⟩ ∈ s, f d e` (at this point
/// `BigSum (d, e) Mem s, f d e`), read `Mem s, body` from `i` (just after the pattern) and
/// return the range, the body and the index after the body, so the caller can emit
/// `BigSum s (fun (d, e) -> f d e)`, the same form as `fun ⟨d, e⟩ => …`.
pub(super) fn destructured_big_op_range(
    chars: &[char],
    i: usize,
) -> Option<(String, String, usize)> {
    if !starts_with_at(chars, i, "Mem ") {
        return None;
    }
    let range_start = i + 4;
    let mut depth = 0usize;
    let mut k = range_start;
    while k < chars.len() {
        let c = chars[k];
        if is_open_bracket(c) {
            depth += 1;
        } else if is_close_bracket(c) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
        } else if depth == 0 && c == ',' {
            break;
        } else if depth == 0 && c == ':' && chars.get(k + 1) == Some(&'=') {
            return None;
        }
        k += 1;
    }
    if k >= chars.len() {
        return None;
    }
    let range: String = chars[range_start..k].iter().collect();
    let body_end = lean_body_end(chars, k + 1, false);
    let body: String = chars[k + 1..body_end].iter().collect();
    Some((range.trim().to_string(), body.trim().to_string(), body_end))
}
