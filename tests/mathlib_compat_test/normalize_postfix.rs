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

/// Index of the innermost unmatched `(` to the left of `pos`, if any. Anonymous
/// constructors `⟨…⟩` are not a scope of `·` and are looked through.
fn enclosing_open(chars: &[char], pos: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut k = pos;
    while k > 0 {
        k -= 1;
        match chars[k] {
            ')' | '⟩' => depth += 1,
            '(' if depth == 0 => return Some(k),
            '(' | '⟨' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

/// True when `chars[open + 1..close]` has a `,` outside nested brackets: the group is
/// a tuple `(a, b)`, not a parenthesized term.
fn is_tuple_group(chars: &[char], open: usize, close: usize) -> bool {
    let mut depth = 0usize;
    for &c in &chars[open + 1..close] {
        match c {
            '(' | '[' | '{' | '⟨' => depth += 1,
            ')' | ']' | '}' | '⟩' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Lean cdot function with a projected placeholder: `(f ·.1)` → `(fun cdot_arg -> f cdot_arg.1)`.
///
/// Lean 4 turns the innermost parentheses around `·` into a lambda; every `·`
/// directly inside that group becomes one argument (`(g ·.1 ·.2)` takes two).
/// Anonymous constructors are not such a scope (`(f ⟨_, ·.2⟩)` →
/// `(fun cdot_arg -> f ⟨_, cdot_arg.2⟩)`), and a tuple keeps its parentheses in the
/// body (`(·.1, ·.2)` → `(fun cdot_arg1 cdot_arg2 -> (cdot_arg1.1, cdot_arg2.2))`).
/// Only groups where some `·` is immediately projected (`·.field`, `·.1`) are
/// rewritten; plain placeholders such as `(f · - a)` keep their existing form.
/// Runs while `⟨…⟩` is still written as such.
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
        let body = if is_tuple_group(&chars, open, close) {
            format!("({})", body.trim())
        } else {
            body.trim().to_string()
        };
        let rewritten = format!("(fun {} -> {})", names.join(" "), body);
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
/// Runs after `∉` has become ` NotMem ` and before `normalize_binder_predicates`.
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

/// Postfix norms: `‖x‖₊` → `(NNNorm x)`, `‖x‖ₑ` → `(ENorm x)`, also when projected
/// (`‖x‖₊.f` → `(NNNorm x).f`).
///
/// `‖x‖₊` is Mathlib's `nnnorm` and `‖x‖ₑ` is `enorm`. The postfix parts `(e)⁺` / `(e)⁻`
/// are rewritten earlier, by normalize_operands.rs (`(PostfixPlus (e))`, `(NegPart (e))`).
/// Runs after `‖…‖` became `(Norm …)` and before `₊` is replaced.
pub(super) fn normalize_postfix_part_projection(src: &str) -> String {
    if !src.contains(['\u{208A}', '\u{2091}']) {
        return src.to_string();
    }
    let mut chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        let mark = chars[i + 1];
        let is_target = chars[i] == ')' && matches!(mark, '\u{208A}' | '\u{2091}');
        if !is_target {
            i += 1;
            continue;
        }
        let Some(open) = matching_open(&chars, i) else {
            i += 1;
            continue;
        };
        let inner: String = chars[open..=i].iter().collect();
        let replacement = match inner.strip_prefix("(Norm ") {
            Some(rest) if mark == '\u{208A}' => format!("(NNNorm {rest}"),
            Some(rest) => format!("(ENorm {rest}"),
            None => {
                i += 1;
                continue;
            }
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

/// Postfix type and term notations of Mathlib and the function each one stands for
/// (`postfix:max "ᵐᵒᵖ" => MulOpposite`, `notation:max α "ᵒᵖ" => Opposite α`,
/// `postfix:1024 "ˣ" => Units`, `postfix:1024 "ᶜ" => compl`, `postfix:max "ᶜˢ" => Finset.compls`,
/// …). Longest spelling first.
const POSTFIX_WORDS: [(&str, &str); 13] = [
    ("ᵐᵒᵖ", "MulOpposite"),
    ("ᵃᵒᵖ", "AddOpposite"),
    ("ᴹᵒᵖ", "MonoidalOpposite"),
    ("ᵒᵖ", "Opposite"),
    ("ᵒᵈ", "OrderDual"),
    ("ˢʸᵐ", "SymAlg"),
    ("ᵈᵐᵃ", "DomMulAct"),
    ("ᵈᵃᵃ", "DomAddAct"),
    ("ᶜˢ", "FinsetCompls"),
    ("ᶜ", "Compl"),
    ("ˣ", "Units"),
    ("ᵀ", "Transpose"),
    ("ᴴ", "ConjTranspose"),
];

/// Closing bracket of a max-precedence operand (`(…)`, `[…]`, `{…}`, `⟨…⟩`, `⁅…⁆`, `⟦…⟧`).
fn is_operand_close(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '⟩' | '⁆' | '⟧')
}

/// Start (in `chars`) of the max-precedence term that ends at `chars.len()`: a
/// dotted identifier (`X.obj`, `CommRingCat.{u}`), a bracket group, or a bracket
/// group glued to the identifier before it (`R[X]`, `Γ(X, U)`).
fn max_term_start(chars: &[char]) -> Option<usize> {
    let mut k = chars.len();
    let mut taken = false;
    while let Some(&last) = k.checked_sub(1).and_then(|j| chars.get(j)) {
        if is_operand_close(last) {
            let mut depth = 0usize;
            let mut j = k;
            loop {
                j = j.checked_sub(1)?;
                match chars[j] {
                    ')' | ']' | '}' | '⟩' | '⁆' | '⟧' => depth += 1,
                    '(' | '[' | '{' | '⟨' | '⁅' | '⟦' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            k = j;
            taken = true;
        } else if is_ident_char(last) || (taken && last == '.') {
            while k > 0 && (is_ident_char(chars[k - 1]) || chars[k - 1] == '.') {
                k -= 1;
            }
            taken = true;
        } else {
            break;
        }
        // Continue only through a glued identifier or `.` before a bracket, or through a
        // bracket group that a `.field` projection follows (`(f x).symm`).
        let glued = k
            .checked_sub(1)
            .is_some_and(|j| is_ident_char(chars[j]) || chars[j] == '.');
        let projected = chars.get(k) == Some(&'.')
            && k.checked_sub(1).is_some_and(|j| is_operand_close(chars[j]));
        if !glued && !projected {
            break;
        }
    }
    let first = *chars.get(k)?;
    (taken && (first.is_alphabetic() || first == '_' || "([{⟨⁅⟦".contains(first))).then_some(k)
}

/// Start of the operand of a postfix mark at the end of `out`: a max-precedence term
/// ([`max_term_start`]) that is not part of a longer superscript token and not an operator.
///
/// `C⋆ᵐᵒᵈ(A, E)` (`WithCStarModule`) is one token whose superscript run `ᵐᵒᵈ` merely ends in
/// `ᵒᵈ`, and in `Σˣ f` (a local notation of `ModelTheory.DirectLimit`) the mark follows the
/// binder symbol `Σ`: neither is an `OrderDual` or a `Units`.
fn postfix_operand_start(out: &[char]) -> Option<usize> {
    let start = max_term_start(out)?;
    let first = out[start];
    let last = *out.last()?;
    let operator = matches!(first, 'Σ' | 'Π' | 'λ');
    (!operator && !is_modifier_letter(first) && !is_modifier_letter(last)).then_some(start)
}

/// Whether `c` is a superscript (modifier) letter, such as `ᵐ`, `ᵒ`, `ˣ` or `ᴹ`.
fn is_modifier_letter(c: char) -> bool {
    matches!(c as u32, 0x2B0..=0x2FF | 0x1D2C..=0x1D61 | 0x1D9B..=0x1DBF | 0x2071 | 0x207F)
}

/// Postfix notations on a max-precedence operand become an application of the
/// function they stand for, so that the operand stays a separate term:
/// `Cᵒᵖ ⥤ D` → `(Opposite C) ⥤ D`, `Mˣᵐᵒᵖ` → `(MulOpposite (Units M))`,
/// `(CommAlgCat R)ᵒᵖ` → `(Opposite (CommAlgCat R))`, `sᶜ` → `(Compl s)`,
/// `Aᵀ` → `(Transpose A)`, `Mᵐ⁰` → `(WithZero (Multiplicative M))`.
///
/// Runs on the raw Lean text, before the superscript letters are rewritten one by one
/// (`ᵒ` → `o`, `ᵖ` → `p`), which would glue `C` and `ᵒᵖ` into the identifier `Cop`.
pub(super) fn normalize_postfix_type_notations(src: &str) -> String {
    const MARKS: [char; 8] = ['ᵐ', 'ᵃ', 'ᴹ', 'ᵒ', 'ˢ', 'ᵈ', 'ᶜ', 'ˣ'];
    if !src.contains(MARKS) && !src.contains(['ᵀ', 'ᴴ']) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len() + 32);
    let mut i = 0;
    while i < chars.len() {
        let rest = &chars[i..];
        let notation = POSTFIX_WORDS
            .iter()
            .find(|(mark, _)| {
                let mut it = mark.chars();
                let n = mark.chars().count();
                rest.len() >= n && rest[..n].iter().all(|&c| it.next() == Some(c))
            })
            .map(|&(mark, word)| (mark.chars().count(), word.to_string()))
            .or_else(|| {
                (rest.len() >= 2 && rest[0] == 'ᵐ' && rest[1] == '⁰').then(|| (2, String::new()))
            });
        if let Some((len, word)) = notation {
            if let Some(start) = postfix_operand_start(&out) {
                let operand: String = out[start..].iter().collect();
                out.truncate(start);
                let applied = if word.is_empty() {
                    format!("(WithZero (Multiplicative {operand}))")
                } else {
                    format!("({word} {operand})")
                };
                out.extend(applied.chars());
                i += len;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.into_iter().collect()
}
