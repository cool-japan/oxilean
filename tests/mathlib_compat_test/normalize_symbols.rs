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
/// `(RestrictedProduct (fun i -> R i) (fun i -> A i) 𝓕)`; the form without a
/// filter, `Πʳ i, [R i, A i]`, is Mathlib's `RestrictedProduct R A cofinite`.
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
/// text and the index past the notation. The binder may carry its type,
/// `Πʳ (i : ι), …` or `Πʳ i : ι, …`, which the two functions keep: `(fun (i : ι) -> R i)`.
fn restricted_product_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut i = start;
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    let (binder, after) = restricted_product_binder(chars, i)?;
    i = after;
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
    // `]_[F]` names the filter; without it Mathlib's second macro supplies `cofinite`.
    let (filter, end) =
        if chars.get(bracket_end) == Some(&'_') && chars.get(bracket_end + 1) == Some(&'[') {
            let filter_end = skip_balanced(chars, bracket_end + 1)?;
            let filter: String = chars[bracket_end + 2..filter_end - 1].iter().collect();
            (wrap_filter(filter.trim()), filter_end)
        } else {
            ("cofinite".to_string(), bracket_end)
        };
    Some((
        format!(
            "(RestrictedProduct (fun {b} -> {r}) (fun {b} -> {a}) {filter})",
            b = binder,
            r = parts[0],
            a = parts[1],
        ),
        end,
    ))
}

/// The binder of a restricted product at `chars[i]`, written as the binder of the two
/// functions (`i`, or `(i : ι)` for `(i : ι)` and `i : ι`), and the index after it.
fn restricted_product_binder(chars: &[char], i: usize) -> Option<(String, usize)> {
    if chars.get(i) == Some(&'(') {
        let end = skip_balanced(chars, i)?;
        let group: String = chars[i..end].iter().collect();
        return group.contains(" : ").then_some((group, end));
    }
    let mut k = i;
    while k < chars.len() && is_ident_char(chars[k]) {
        k += 1;
    }
    if k == i {
        return None;
    }
    let name: String = chars[i..k].iter().collect();
    let typed = chars.get(k..k + 3).is_some_and(|w| w == [' ', ':', ' ']);
    if !typed {
        return Some((name, k));
    }
    // `i : ι,`: the type runs to the comma outside brackets.
    let mut j = k + 3;
    while j < chars.len() && chars[j] != ',' {
        j = if matches!(chars[j], '(' | '[' | '{' | '⟨') {
            skip_balanced(chars, j)?
        } else {
            j + 1
        };
    }
    let ty: String = chars[k + 3..j].iter().collect();
    Some((format!("({name} : {})", ty.trim()), j))
}

/// A filter operand of [`restricted_product_at`] as one argument: `𝓕` stays,
/// `𝓟 s` → `(𝓟 s)`.
fn wrap_filter(filter: &str) -> String {
    let chars: Vec<char> = filter.chars().collect();
    let single = !filter.contains(' ') || skip_max_term(&chars, 0) == Some(chars.len());
    if single {
        filter.to_string()
    } else {
        format!("({filter})")
    }
}

/// Infix / postfix / literal notations that map to plain words:
/// - `f ⋔ g` (pullback-hom, `notation3:10`) → ` PullbackHom `
/// - `a ^^^ b` (`HXor.hXor`, `infixl:58`) → ` Xor `, before the shorter `^^`
/// - `s ^^ n` (`notation:70` / Bool xor) → ` HatHat `
/// - `v +-+ w` (`infixl:65`, `Vector3.append`) → ` VAppend `
/// - `!₂[x, y]` (Euclidean vector literal) → `EuclideanVec [x, y]`
/// - the actions of `Algebra/Group/Action/Opposite.lean`: `m <• r` → ` RightSMul `,
///   `r •> m` → ` LeftSMul `, `m <+ᵥ r` → ` RightVAdd `, `r +ᵥ> m` → ` LeftVAdd `
/// - `c +ᵥ p` (`HVAdd.hVAdd`) → ` VAdd `, `p -ᵥ q` (`VSub.vsub`) → ` VSub `
///
/// Runs before `•` and `ᵥ` are rewritten, longest spelling first.
pub(super) fn normalize_symbol_words(s: &str) -> String {
    let s = s.replace('⋔', " PullbackHom ");
    let s = s.replace("^^^", " Xor ");
    let s = s.replace("^^", " HatHat ");
    let s = s.replace("<+ᵥ", " RightVAdd ");
    let s = s.replace("+ᵥ>", " LeftVAdd ");
    let s = s.replace("+ᵥ", " VAdd ");
    let s = s.replace("-ᵥ", " VSub ");
    let s = s.replace("<•", " RightSMul ");
    let s = s.replace("•>", " LeftSMul ");
    let s = s.replace("+-+", " VAppend ");
    s.replace("!₂[", "EuclideanVec [")
}
