//! Lean 4 → OxiLean normalization passes.
//!
//! Operator symbols and small notations that have no dedicated pass elsewhere
//! (for example `↧X`, `f ⋔ g`, `s ^^ n`, `v +-+ w`, `a∗`, `!₂[x, y]`).

/// Characters that may continue a (possibly dotted) identifier.
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '!' || c == '?'
}

/// Index just past the bracketed group opening at `chars[start]`
/// (`(`, `[` or `{`), or `None` when it is not closed.
fn skip_balanced(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            '(' | '[' | '{' | '⟨' => depth += 1,
            ')' | ']' | '}' | '⟩' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Index just past a `term:max` starting at `chars[start]`: an identifier,
/// `_`, a bracketed group or `↑` followed by such a term, with any trailing
/// `.field` projections.
fn skip_max_term(chars: &[char], start: usize) -> Option<usize> {
    let first = *chars.get(start)?;
    let mut i = if first == '↑' {
        skip_max_term(chars, start + 1)?
    } else if matches!(first, '(' | '[' | '{' | '⟨') {
        skip_balanced(chars, start)?
    } else if is_ident_char(first) {
        let mut j = start;
        while j < chars.len() && is_ident_char(chars[j]) {
            j += 1;
        }
        j
    } else {
        return None;
    };
    // `.field` projections (and dotted identifier tails such as `f.hom.ker`).
    while i + 1 < chars.len() && chars[i] == '.' && is_ident_char(chars[i + 1]) {
        i += 1;
        while i < chars.len() && is_ident_char(chars[i]) {
            i += 1;
        }
    }
    Some(i)
}

/// `↧X` (`syntax:max "↧" term:max`, "`FooCat.of X`" in Mathlib's
/// `CategoryTheory/ConcreteCategory/Notation.lean`) → `(CatOf X)`.
///
/// The operand is a `term:max`, so `Spec ↧K` is `Spec (↧K)` and
/// `↧f.hom.ker` is `↧(f.hom.ker)`. A coercion operand stays one argument:
/// `↧↑(s)` → `(CatOf (↑(s)))`.
pub(super) fn normalize_carrier_lift_prefix(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '↧' {
            let mut k = i + 1;
            while k < chars.len() && chars[k] == ' ' {
                k += 1;
            }
            if let Some(end) = skip_max_term(&chars, k) {
                let operand: String = chars[k..end].iter().collect();
                // A leading `↑` is wrapped so that it stays a single argument.
                if operand.starts_with('↑') {
                    out.push_str(&format!(
                        "(CatOf ({}))",
                        normalize_carrier_lift_prefix(&operand)
                    ));
                } else {
                    out.push_str(&format!(
                        "(CatOf {})",
                        normalize_carrier_lift_prefix(&operand)
                    ));
                }
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Split `text` at its top-level commas.
fn split_top_level_commas(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in text.chars() {
        match c {
            '(' | '[' | '{' | '⟨' => depth += 1,
            ')' | ']' | '}' | '⟩' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    parts.push(cur.trim().to_string());
    parts
}

/// `Πʳ i, [R i, A i]_[𝓕]` (restricted product, Mathlib's
/// `Topology/Algebra/RestrictedProduct/Basic.lean`) →
/// `(RestrictedProduct (fun i -> R i) (fun i -> A i) 𝓕)`.
pub(super) fn normalize_restricted_product(s: &str) -> String {
    const MARK: &str = "Πʳ";
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 32);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == 'Π' && chars.get(i + 1) == Some(&'ʳ') {
            if let Some((text, end)) = restricted_product_at(&chars, i + MARK.chars().count()) {
                out.push_str(&text);
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Parse `i, [R i, A i]_[F]` starting right after `Πʳ`; returns the rewritten
/// text and the index past the notation.
fn restricted_product_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut i = start;
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    let bstart = i;
    while i < chars.len() && is_ident_char(chars[i]) {
        i += 1;
    }
    if i == bstart {
        return None;
    }
    let binder: String = chars[bstart..i].iter().collect();
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    if chars.get(i) != Some(&',') {
        return None;
    }
    i += 1;
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    if chars.get(i) != Some(&'[') {
        return None;
    }
    let bracket_end = skip_balanced(chars, i)?;
    let inner: String = chars[i + 1..bracket_end - 1].iter().collect();
    let parts = split_top_level_commas(&inner);
    if parts.len() != 2 {
        return None;
    }
    if chars.get(bracket_end) != Some(&'_') || chars.get(bracket_end + 1) != Some(&'[') {
        return None;
    }
    let filter_end = skip_balanced(chars, bracket_end + 1)?;
    let filter: String = chars[bracket_end + 2..filter_end - 1].iter().collect();
    Some((
        format!(
            "(RestrictedProduct (fun {b} -> {r}) (fun {b} -> {a}) {f})",
            b = binder,
            r = parts[0],
            a = parts[1],
            f = filter.trim()
        ),
        filter_end,
    ))
}

/// Infix / postfix / literal notations that map to plain words:
/// - `f ⋔ g` (pullback-hom, `notation3:10`) → ` PullbackHom `
/// - `s ^^ n` (`notation:70` / Bool xor) → ` HatHat `
/// - `v +-+ w` (`infixl:65`, `Vector3.append`) → ` VAppend `
/// - `!₂[x, y]` (Euclidean vector literal) → `EuclideanVec [x, y]`
pub(super) fn normalize_symbol_words(s: &str) -> String {
    let s = s.replace('⋔', " PullbackHom ");
    let s = s.replace("^^", " HatHat ");
    let s = s.replace("+-+", " VAppend ");
    s.replace("!₂[", "EuclideanVec [")
}
