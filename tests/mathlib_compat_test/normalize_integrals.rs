//! Lean 4 → OxiLean normalization passes.
//!
//! Integral and `∂` notations: `∫ᵛ x, f x ∂[B; μ]`, typed integral binders,
//! `∂ a`, `∂^{m}`, `∂_{v}`, `∂μ/∂ν`, the measure integrals and averages
//! `∫ x in s, f x ∂μ`, `∫⁻ x, f x ∂μ`, `⨍ x, f x ∂μ` and the marginal `∫⋯∫⁻_s, f ∂μ`.
//!
//! These passes run on the raw Lean text, before `∫`, `∂` and `•` are turned
//! into words, and emit plain Lean (`fun x => …`) for the rest of the pipeline.

/// Rewrite the integral and `∂` notations of this module (see the passes below).
pub(super) fn normalize_integral_notations(src: &str) -> String {
    let s = if src.contains('∂') {
        let s = normalize_bilinear_integrals(src);
        let s = normalize_line_deriv_ops(&s);
        normalize_prefix_partial(&s)
    } else {
        src.to_string()
    };
    normalize_measure_integrals(&s)
}

/// True for an opening bracket that nests a sub-term.
fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '⟨' | '⦃')
}

/// True for a closing bracket that ends a nested sub-term.
fn is_close(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '⟩' | '⦄')
}

/// True for a character that may occur inside a Lean identifier (`hg.vectorMeasure`, `m'`, `μ₀`).
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.' || c == '\'' || c == '!' || c == '?'
}

/// Index just past the bracket group opened at `start` (`(a (b))` → after the last `)`).
fn match_group(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

/// Index just past one atomic term at `start`: an identifier run (`hf.vectorMeasure`)
/// or a bracket group followed by optional projections (`(μ.prod ν B).flip`).
fn atom_end(chars: &[char], start: usize) -> Option<usize> {
    let first = *chars.get(start)?;
    let mut i = if is_open(first) {
        match_group(chars, start)?
    } else if is_ident_char(first) && first != '.' {
        start
    } else {
        return None;
    };
    while i < chars.len() && is_ident_char(chars[i]) {
        i += 1;
    }
    (i > start).then_some(i)
}

/// Wrap a sub-term in parentheses unless it is already a single atom.
fn wrap_arg(text: &str) -> String {
    let t = text.trim();
    let chars: Vec<char> = t.chars().collect();
    if atom_end(&chars, 0) == Some(chars.len()) {
        t.to_string()
    } else {
        format!("({t})")
    }
}

/// True when `chars[i..]` starts with `pat`.
fn starts_with_at(chars: &[char], i: usize, pat: &str) -> bool {
    (i..)
        .zip(pat.chars())
        .all(|(k, p)| chars.get(k) == Some(&p))
}

/// True for a binder notation whose own `x, body` consumes one comma (`⋃ i, s i`).
fn is_binder_symbol(c: char) -> bool {
    matches!(c, '⋃' | '⋂' | '∑' | '∏' | '⨆' | '⨅' | '∀' | '∃' | 'λ')
}

/// Index of the comma that ends a term starting at `start`, skipping commas
/// consumed by nested binder notations (`⋃ i ∈ t, s i, f x` → the second comma).
fn term_comma(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut pending = 0usize;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && is_binder_symbol(c) {
            pending += 1;
        } else if depth == 0 && c == ',' {
            if pending == 0 {
                return Some(i);
            }
            pending -= 1;
        } else if depth == 0 && c == ':' && chars.get(i + 1) == Some(&'=') {
            return None;
        }
        i += 1;
    }
    None
}

/// Kind of an integral marker handled by [`normalize_bilinear_integrals`].
#[derive(Clone, Copy, PartialEq)]
enum BilinearKind {
    /// `∫ᵛ` vector-measure integral.
    Vector,
    /// `∫ˢ` Riemann–Stieltjes integral.
    Stieltjes,
}

/// Position and kind of the rightmost `∫ᵛ` / `∫ˢ` marker before `limit`.
fn last_bilinear_marker(chars: &[char], limit: usize) -> Option<(usize, BilinearKind)> {
    (0..limit.min(chars.len().saturating_sub(1)))
        .rev()
        .find_map(|i| match (chars[i], chars[i + 1]) {
            ('∫', 'ᵛ') => Some((i, BilinearKind::Vector)),
            ('∫', 'ˢ') => Some((i, BilinearKind::Stieltjes)),
            _ => None,
        })
}

/// One parsed bilinear integral: the text between `start` and `end` is replaced.
struct BilinearIntegral {
    binder: String,
    set: Option<String>,
    body: String,
    pairing: String,
    measure: String,
    end: usize,
}

/// Parse the measure suffix at `i` (just after `∂`): `[B; μ]`, `•μ` or `<•μ`.
/// Returns the pairing map, the measure and the index after the suffix.
fn parse_bilinear_measure(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    if chars.get(i) == Some(&'[') {
        let end = match_group(chars, i)?;
        let inner = &chars[i + 1..end - 1];
        let mut depth = 0usize;
        let semi = inner.iter().position(|&c| {
            if is_open(c) {
                depth += 1;
            } else if is_close(c) {
                depth = depth.saturating_sub(1);
            }
            depth == 0 && c == ';'
        })?;
        let pairing: String = inner[..semi].iter().collect();
        let measure: String = inner[semi + 1..].iter().collect();
        return Some((pairing, measure, end));
    }
    let (pairing, after) = if chars.get(i) == Some(&'•') {
        ("lsmul ℝ ℝ", i + 1)
    } else if starts_with_at(chars, i, "<•") {
        ("(lsmul ℝ ℝ).flip", i + 2)
    } else {
        return None;
    };
    let mut j = after;
    while j < chars.len() && chars[j] == ' ' {
        j += 1;
    }
    let end = atom_end(chars, j)?;
    Some((pairing.to_string(), chars[j..end].iter().collect(), end))
}

/// Parse `BINDER [in SET], BODY ∂MEASURE` starting just after an `∫ᵛ` / `∫ˢ` marker.
fn parse_bilinear_integral(chars: &[char], start: usize) -> Option<BilinearIntegral> {
    // Binder: up to ` in ` or `,` at depth 0.
    let mut depth = 0usize;
    let mut i = start;
    let mut in_pos = None;
    while i < chars.len() {
        let c = chars[i];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && c == ',' {
            break;
        } else if depth == 0 && starts_with_at(chars, i, " in ") {
            in_pos = Some(i);
            break;
        }
        i += 1;
    }
    let binder_end = in_pos.unwrap_or(i);
    let binder: String = chars[start..binder_end].iter().collect();
    let (set, comma) = match in_pos {
        Some(p) => {
            let comma = term_comma(chars, p + 4)?;
            (Some(chars[p + 4..comma].iter().collect::<String>()), comma)
        }
        None if chars.get(i) == Some(&',') => (None, i),
        None => return None,
    };
    // Body: up to the depth-0 `∂[`, `∂•` or `∂<•` that closes this integral.
    let mut depth = 0usize;
    let mut j = comma + 1;
    while j < chars.len() {
        let c = chars[j];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && c == ':' && chars.get(j + 1) == Some(&'=') {
            return None;
        } else if depth == 0 && c == '∂' {
            if let Some((pairing, measure, end)) = parse_bilinear_measure(chars, j + 1) {
                let body: String = chars[comma + 1..j].iter().collect();
                return Some(BilinearIntegral {
                    binder: binder.trim().to_string(),
                    set: set.map(|s| s.trim().to_string()),
                    body: body.trim().to_string(),
                    pairing,
                    measure,
                    end,
                });
            }
        }
        j += 1;
    }
    None
}

/// Lambda binder text for an integral binder: `x` → `x`, `x : T` → `(x : T)`.
fn lambda_binder(binder: &str) -> String {
    if binder.contains(':') && !binder.starts_with('(') {
        format!("({binder})")
    } else {
        binder.to_string()
    }
}

/// Split an interval `a..b` at its depth-0 `..` into the two endpoints.
fn split_interval(set: &str) -> Option<(String, String)> {
    let chars: Vec<char> = set.chars().collect();
    let mut depth = 0usize;
    for i in 0..chars.len().saturating_sub(1) {
        let c = chars[i];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c == '.' && chars[i + 1] == '.' {
            let a: String = chars[..i].iter().collect();
            let b: String = chars[i + 2..].iter().collect();
            return Some((a, b));
        }
    }
    None
}

/// Application form of one parsed bilinear integral.
fn render_bilinear(kind: BilinearKind, it: &BilinearIntegral) -> Option<String> {
    let lambda = format!("(fun {} => {})", lambda_binder(&it.binder), it.body);
    let pairing = wrap_arg(&it.pairing);
    let measure = wrap_arg(&it.measure);
    Some(match (kind, &it.set) {
        (BilinearKind::Vector, None) => format!("(IntegralVM {pairing} {measure} {lambda})"),
        (BilinearKind::Vector, Some(s)) => {
            format!(
                "(SetIntegralVM {pairing} {measure} {} {lambda})",
                wrap_arg(s)
            )
        }
        (BilinearKind::Stieltjes, Some(s)) => {
            let (a, b) = split_interval(s)?;
            format!(
                "(IntegralStieltjes {pairing} {measure} {} {} {lambda})",
                wrap_arg(&a),
                wrap_arg(&b)
            )
        }
        (BilinearKind::Stieltjes, None) => return None,
    })
}

/// `∫ᵛ x in s, f x ∂[B; μ]` → `(SetIntegralVM B μ s (fun x => f x))`,
/// `∫ᵛ x, f x ∂•μ` → `(IntegralVM (lsmul ℝ ℝ) μ (fun x => f x))`,
/// `∫ˢ x in a..b, f x ∂[B; g]` → `(IntegralStieltjes B g a b (fun x => f x))`.
///
/// Markers are rewritten rightmost first, so the first depth-0 `∂[` / `∂•` /
/// `∂<•` after a marker always belongs to it, also for unparenthesized nesting.
fn normalize_bilinear_integrals(src: &str) -> String {
    let mut chars: Vec<char> = src.chars().collect();
    let mut limit = chars.len();
    while let Some((pos, kind)) = last_bilinear_marker(&chars, limit) {
        limit = pos;
        let Some(it) = parse_bilinear_integral(&chars, pos + 2) else {
            continue;
        };
        let Some(rendered) = render_bilinear(kind, &it) else {
            continue;
        };
        let mut next: Vec<char> = chars[..pos].to_vec();
        next.extend(rendered.chars());
        next.extend_from_slice(&chars[it.end..]);
        chars = next;
    }
    chars.into_iter().collect()
}

/// `∂_{v} f` → `(LineDerivOp v) f` and `∂^{m} f` → `(IteratedLineDerivOp m) f`
/// (Mathlib/Analysis/Distribution/DerivNotation.lean).
fn normalize_line_deriv_ops(src: &str) -> String {
    if !src.contains("∂_{") && !src.contains("∂^{") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < chars.len() {
        let name = if starts_with_at(&chars, i, "∂_{") {
            Some("LineDerivOp")
        } else if starts_with_at(&chars, i, "∂^{") {
            Some("IteratedLineDerivOp")
        } else {
            None
        };
        if let Some(name) = name {
            if let Some(end) = match_group(&chars, i + 2) {
                let inner: String = chars[i + 3..end - 1].iter().collect();
                let inner = normalize_line_deriv_ops(&inner);
                out.push_str(&format!("({name} {})", wrap_arg(&inner)));
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// True when a prefix `∂` at `i` stands in operand position: at the start, or
/// after an opener, a separator or an infix/prefix operator.
fn in_prefix_position(chars: &[char], i: usize) -> bool {
    let prev = chars[..i].iter().rev().find(|c| !c.is_whitespace());
    match prev {
        None => true,
        Some(&c) => matches!(
            c,
            ':' | '('
                | '['
                | '{'
                | '⟨'
                | ','
                | '='
                | '≤'
                | '≥'
                | '<'
                | '>'
                | '≠'
                | '⊔'
                | '⊓'
                | '∈'
                | '∉'
                | '⊆'
                | '⊂'
                | '\\'
                | '↔'
                | '→'
                | '∧'
                | '∨'
                | '¬'
                | '#'
                | '￢'
                | '∂'
                | '∪'
                | '∩'
        ),
    }
}

/// Parse the operand of a prefix `∂ ` at `i` (after the space): a nested prefix
/// `∂ `, or the application spine of atoms that follows (`prefix:120 "∂ "` takes an
/// application: `∂ f x` is `∂ (f x)`). Returns the rendered operand and the index after it.
fn boundary_operand(chars: &[char], i: usize) -> Option<(String, usize)> {
    if chars.get(i) == Some(&'∂') && chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
        let mut j = i + 1;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        let (inner, end) = boundary_operand(chars, j)?;
        return Some((format!("(PartialBoundary {inner})"), end));
    }
    let first_end = atom_end(chars, i)?;
    let mut end = first_end;
    loop {
        let mut j = end;
        while chars.get(j) == Some(&' ') {
            j += 1;
        }
        if j == end || !starts_spine_argument(chars, j) {
            break;
        }
        match atom_end(chars, j) {
            Some(next) => end = next,
            None => break,
        }
    }
    let operand: String = chars[i..end].iter().collect();
    if end > first_end {
        Some((format!("({operand})"), end))
    } else {
        Some((operand, end))
    }
}

/// True when an argument of an application spine starts at `j`: a bracket group or
/// an identifier that is not a keyword (`then`, `else`, `with`, `in`, …).
fn starts_spine_argument(chars: &[char], j: usize) -> bool {
    let Some(&c) = chars.get(j) else {
        return false;
    };
    if is_open(c) {
        return true;
    }
    if !(c.is_alphanumeric() || c == '_') {
        return false;
    }
    let word: String = chars[j..]
        .iter()
        .take_while(|&&k| k.is_alphanumeric() || k == '_')
        .collect();
    !matches!(
        word.as_str(),
        "then" | "else" | "with" | "in" | "at" | "do" | "from" | "fun" | "by" | "if" | "where"
    )
}

/// `∂P/∂Q` (Radon–Nikodym derivative, Mathlib/Probability/Notation.lean) at `i`:
/// returns `(rnDeriv P Q)` and the index after `Q`.
fn rn_deriv_at(chars: &[char], i: usize) -> Option<(String, usize)> {
    let p_end = atom_end(chars, i + 1)?;
    if !starts_with_at(chars, p_end, "/∂") {
        return None;
    }
    let q_end = atom_end(chars, p_end + 2)?;
    let p: String = chars[i + 1..p_end].iter().collect();
    let q: String = chars[p_end + 2..q_end].iter().collect();
    Some((format!("(rnDeriv {p} {q})"), q_end))
}

/// Prefix uses of `∂`: `∂P/∂Q` → `(rnDeriv P Q)`; the boundary / shadow prefix
/// `∂ a` → `(PartialBoundary a)` (Order/Heyting/Boundary.lean, SetFamily/Shadow.lean);
/// the shadow iterate `∂^[k] 𝒜` → `PartialBoundary^[k] 𝒜`; the upper shadow
/// `∂⁺ 𝒜` (`notation:max "∂⁺ " => Finset.upShadow`) → `UpShadow 𝒜`.
///
/// A `∂` after a term (`f x ∂μ`, `‖f x‖ ∂μ`) is a measure suffix and is left alone.
fn normalize_prefix_partial(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '∂' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if let Some((text, end)) = rn_deriv_at(&chars, i) {
            out.push_str(&text);
            i = end;
            continue;
        }
        if chars.get(i + 1) == Some(&'\u{207A}') {
            out.push_str("UpShadow");
            i += 2;
            continue;
        }
        if starts_with_at(&chars, i + 1, "^[") {
            out.push_str("PartialBoundary");
            i += 1;
            continue;
        }
        let spaced = chars.get(i + 1).is_some_and(|c| c.is_whitespace());
        if spaced && in_prefix_position(&chars, i) {
            if let Some((text, end)) = boundary_operand(&chars, i) {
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

// ---------------------------------------------------------------------------
// Measure integrals: `∫ x, f x ∂μ`, `∫⁻ x in s, f x ∂μ`, `∫ x in a..b, f x`,
// and the marginal `∫⋯∫⁻_s, f ∂μ`.
//
// Mathlib (MeasureTheory/Integral/Bochner/Basic.lean, Lebesgue/Basic.lean):
// `notation3 "∫ "(...)", "r:60:(scoped f => f)" ∂"μ:70 => integral μ r`, so the
// integrand is a term of precedence 60 (it ends before `=`, `≤`, `∧`, `→`, …,
// `then` / `else`, a closing bracket or the measure suffix) and the measure after
// `∂` is a term of precedence 70 (an application, possibly with `•`, `*`, `^`).
// Without `∂` the measure is `volume`.

/// Kind of a measure-integral marker handled by [`normalize_measure_integrals`].
#[derive(Clone, Copy, PartialEq)]
enum MeasureKind {
    /// `∫` Bochner integral.
    Bochner,
    /// `∫⁻` lower Lebesgue integral.
    Lebesgue,
    /// `∫⋯∫⁻_s, f ∂μ` marginal lower integral (Integral/Marginal.lean; not a binder).
    Marginal,
    /// `⨍` average (Integral/Average.lean).
    Average,
    /// `⨍⁻` lower average.
    LAverage,
}

/// Position, kind and marker length of the rightmost measure-integral marker before
/// `limit`: `∫`, `∫⁻`, `∫⋯∫⁻_`, `⨍` or `⨍⁻` (not `∫ᵛ`, `∫ˢ`, `∫ᶜ`, `∫ʳ`, which other
/// passes handle).
fn last_measure_marker(chars: &[char], limit: usize) -> Option<(usize, MeasureKind, usize)> {
    let mut i = limit.min(chars.len());
    while i > 0 {
        i -= 1;
        if chars[i] == '⨍' {
            return Some(match chars.get(i + 1) {
                Some('⁻') => (i, MeasureKind::LAverage, 2),
                _ => (i, MeasureKind::Average, 1),
            });
        }
        if chars[i] != '∫' {
            continue;
        }
        if starts_with_at(chars, i, "∫⋯∫⁻_") {
            return Some((i, MeasureKind::Marginal, 5));
        }
        if i >= 2 && chars[i - 1] == '⋯' && chars[i - 2] == '∫' {
            continue;
        }
        match chars.get(i + 1) {
            Some('⁻') => return Some((i, MeasureKind::Lebesgue, 2)),
            Some('ᵛ' | 'ˢ' | 'ᶜ' | 'ʳ' | '⋯') => continue,
            _ => return Some((i, MeasureKind::Bochner, 1)),
        }
    }
    None
}

/// True for a binder notation whose binders end at a comma inside an integrand
/// (`∑ i ∈ s, f i`, `∀ y, p y`); `∫` and `⨍` count too when a nested integral was
/// left in its Lean spelling.
fn is_comma_binder_symbol(c: char) -> bool {
    is_binder_symbol(c) || matches!(c, 'Π' | 'Σ' | '⨁' | '⨂' | '∮' | '∯' | '∫' | '⨍')
}

/// True for a comma binder whose body extends as far as possible (`∀ y, p y = q y`),
/// unlike a big operator, whose body is a `term:67` (`∑ i, f i = c`).
fn is_open_body_binder(c: char) -> bool {
    matches!(c, '∀' | '∃' | 'Π' | 'Σ')
}

/// True for a character after which the next `|` / `‖` closes a bar group
/// (end of an operand: identifier, literal, closing bracket, `∞`).
fn ends_operand(c: char) -> bool {
    is_ident_char(c) || is_close(c) || matches!(c, '⟧' | '⁆' | '∞' | '†')
}

/// True for an opening bracket in [`term_scan_end`] (also `⟦`, `⁅`).
fn is_scan_open(c: char) -> bool {
    is_open(c) || matches!(c, '⟦' | '⁅')
}

/// True for a closing bracket in [`term_scan_end`] (also `⟧`, `⁆`).
fn is_scan_close(c: char) -> bool {
    is_close(c) || matches!(c, '⟧' | '⁆')
}

/// True when a depth-0 operator binding looser than precedence 60 starts at `i`
/// (`=`, `≠`, `≤`, `∈`, `⊆`, `∣`, `≪`, `∧`, `∨`, `→`, `↔`, `×`, `<|`, `$`), which
/// ends an integrand: `∫ x, f x ∂μ = c` ends before `=`.
fn is_loose_operator_at(chars: &[char], i: usize) -> bool {
    let next = chars.get(i + 1).copied();
    match chars[i] {
        '=' => next != Some('>'),
        '×' => next != Some('ˢ'),
        '≠' | '<' | '>' | '≤' | '≥' | '∈' | '∉' | '⊆' | '⊂' | '⊇' | '⊃' | '∣' | '≡' | '≈' | '≃'
        | '≅' | '≪' | '∧' | '∨' | '→' | '↔' | '⟶' | '$' | '≺' | '≼' | '⊢' | '⇔' => {
            true
        }
        _ => false,
    }
}

/// Keywords that end an integrand or a measure: `if c then ∫ x, f x ∂μ else 0`.
fn is_term_ending_keyword(word: &str) -> bool {
    matches!(
        word,
        "then" | "else" | "with" | "from" | "at" | "in" | "using" | "do" | "by"
    )
}

/// Keywords whose body extends as far as possible (`fun x => b`, `if c then a else b`).
fn is_open_term_keyword(word: &str) -> bool {
    matches!(word, "fun" | "if" | "let" | "have" | "show" | "match")
}

/// Index where a Lean term starting at `start` ends.
///
/// With `open_body` false the term is a `term:60`, the integrand of `∫ x, f x ∂μ`:
/// it ends at a depth-0 operator binding looser than 60 (`=`, `≤`, `∧`, `→` …),
/// at `then` / `else`, at a type ascription `:` or at the measure suffix `∂`.
/// With `open_body` true (or once a `fun`, `∀`, `if` … body starts) only a closing
/// bracket, an unclaimed comma, `:=` or `∂` end it. Commas claimed by nested
/// binder notations (`∑ i ∈ s, f i`) and `| … |` / `‖ … ‖` groups are skipped.
fn term_scan_end(chars: &[char], start: usize, open_body: bool) -> usize {
    let mut stack: Vec<char> = Vec::new();
    let mut binders: Vec<bool> = Vec::new();
    let mut open = open_body;
    let mut fun_pending = 0usize;
    let mut operand = false;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if is_scan_open(c) {
            stack.push(c);
            operand = false;
            i += 1;
            continue;
        }
        if is_scan_close(c) {
            if stack.pop().is_none() {
                return i;
            }
            operand = true;
            i += 1;
            continue;
        }
        if c == '|' || c == '‖' {
            if !operand {
                stack.push(c);
            } else if stack.last() == Some(&c) {
                stack.pop();
                operand = true;
                i += 1;
                continue;
            } else if stack.is_empty() {
                return i;
            }
            operand = false;
            i += 1;
            continue;
        }
        if is_ident_char(c) && c != '.' {
            let mut j = i;
            while j < chars.len() && is_ident_char(chars[j]) {
                j += 1;
            }
            if stack.is_empty() {
                let word: String = chars[i..j].iter().collect();
                if word == "fun" || word == "λ" {
                    fun_pending += 1;
                } else if is_open_term_keyword(&word) {
                    open = true;
                } else if is_term_ending_keyword(&word)
                    && !open
                    && binders.is_empty()
                    && fun_pending == 0
                {
                    return i;
                }
            }
            operand = true;
            i = j;
            continue;
        }
        operand = ends_operand(c);
        if !stack.is_empty() {
            i += 1;
            continue;
        }
        let in_binder = !binders.is_empty() || fun_pending > 0;
        match c {
            ',' => match binders.pop() {
                Some(body_open) => open = open || body_open,
                None => return i,
            },
            ':' if chars.get(i + 1) == Some(&'=') => return i,
            ':' if chars.get(i + 1) == Some(&':') => {
                i += 2;
                continue;
            }
            ':' if !in_binder => return i,
            '∂' if binders.is_empty() => return i,
            '↦' if fun_pending > 0 => {
                fun_pending -= 1;
                open = true;
            }
            '=' if fun_pending > 0 && chars.get(i + 1) == Some(&'>') => {
                fun_pending -= 1;
                open = true;
                i += 2;
                continue;
            }
            _ if is_comma_binder_symbol(c) => binders.push(is_open_body_binder(c)),
            _ if !open && !in_binder && is_loose_operator_at(chars, i) => return i,
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

/// Index just past the last non-whitespace character of `chars[start..end]`.
fn trim_end_index(chars: &[char], start: usize, end: usize) -> usize {
    let mut e = end;
    while e > start && chars[e - 1].is_whitespace() {
        e -= 1;
    }
    e
}

/// Index where the measure after `∂` ends: a `term:70` such as `μ`, `κ a`,
/// `μ.restrict s`, `(μ.prod ν)`, `c • μ`, `.pi μ` or `Measure.pi fun i => μ i`;
/// it ends before `=`, `+`, `,`, `then` / `else`, a closing bracket, …
fn measure_term_end(chars: &[char], start: usize) -> usize {
    let mut end = start;
    let mut i = start;
    loop {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        let Some(&c) = chars.get(i) else {
            return end;
        };
        let atom = if c == '.' && chars.get(i + 1).is_some_and(|d| d.is_alphabetic()) {
            atom_end(chars, i + 1)
        } else {
            atom_end(chars, i)
        };
        if let Some(a) = atom {
            let word: String = chars[i..a].iter().collect();
            if word == "fun" {
                return trim_end_index(chars, i, term_scan_end(chars, i, true));
            }
            if is_term_ending_keyword(&word) || is_open_term_keyword(&word) {
                return end;
            }
            i = a;
            if starts_with_at(chars, i, "⁻¹") {
                i += 2;
            }
            end = i;
            continue;
        }
        if end > start && matches!(c, '•' | '*' | '/' | '%' | '^' | '∘' | '⊗') {
            i += 1;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            continue;
        }
        return end;
    }
}

/// True for an integral binder: one name or `_` with an optional type
/// (`x`, `x : ℝ`, `(x : ℝ)`, `⟨x, y⟩`), not a term such as Grothendieck's `∫ F ⥤ C`.
fn is_integral_binder(binder: &str) -> bool {
    let b = binder.trim();
    let chars: Vec<char> = b.chars().collect();
    if chars.is_empty() {
        return false;
    }
    if matches!(chars[0], '(' | '⟨') {
        return match_group(&chars, 0) == Some(chars.len());
    }
    let names = match b.find(':') {
        Some(p) => &b[..p],
        None => b,
    };
    let names: Vec<&str> = names.split_whitespace().collect();
    names.len() == 1 && names[0].chars().all(|c| is_ident_char(c) && c != '.')
}

/// True for a postfix modifier letter (`sᶜ`, `Aᵀ`, `Cᵒᵖ`, `ʳ`), which a later pass turns
/// into a separate word; subscripts such as `xᵢ`, `μ₀` stay part of the identifier.
fn is_modifier_letter(c: char) -> bool {
    matches!(c as u32, 0x02B0..=0x02FF | 0x1D2C..=0x1D61 | 0x1D9B..=0x1DBF)
}

/// Wrap an operand of a measure integral in parentheses unless it is one bracket group
/// or a plain identifier: `μ` and `(μ.prod ν)` stay, `κ a` → `(κ a)`, `sᶜ` → `(sᶜ)`.
fn wrap_operand(text: &str) -> String {
    let t = text.trim();
    let chars: Vec<char> = t.chars().collect();
    let is_group =
        !chars.is_empty() && is_open(chars[0]) && match_group(&chars, 0) == Some(chars.len());
    let is_name = !chars.is_empty()
        && chars[0] != '.'
        && chars
            .iter()
            .all(|&c| is_ident_char(c) && !is_modifier_letter(c));
    if is_group || is_name {
        t.to_string()
    } else {
        format!("({t})")
    }
}

/// One parsed measure integral: the text from the marker to `end` is replaced.
struct MeasureIntegral {
    binder: String,
    set: Option<String>,
    body: String,
    measure: Option<String>,
    end: usize,
}

/// Parse the optional measure suffix ` ∂μ` at `i` (just after an integrand):
/// returns the measure (`None` for `volume`) and the index after it.
fn parse_measure_suffix(
    chars: &[char],
    i: usize,
    body_start: usize,
) -> Option<(Option<String>, usize)> {
    let mut j = i;
    while j < chars.len() && chars[j].is_whitespace() {
        j += 1;
    }
    if chars.get(j) != Some(&'∂') {
        return Some((None, trim_end_index(chars, body_start, i)));
    }
    let mut k = j + 1;
    while k < chars.len() && chars[k] == ' ' {
        k += 1;
    }
    let end = measure_term_end(chars, k);
    if end <= k {
        return None;
    }
    Some((Some(chars[k..end].iter().collect()), end))
}

/// Parse `BINDER [in SET], BODY [∂MEASURE]` starting just after an `∫`, `∫⁻`, `⨍` or
/// `⨍⁻` marker.
/// The binder ends at the first depth-0 comma; `in SET` belongs to it only when it
/// comes before that comma.
fn parse_measure_integral(chars: &[char], start: usize) -> Option<MeasureIntegral> {
    let mut depth = 0usize;
    let mut i = start;
    let mut in_pos = None;
    while i < chars.len() {
        let c = chars[i];
        if is_open(c) {
            depth += 1;
        } else if is_close(c) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && c == ',' {
            break;
        } else if depth == 0 && c == ':' && chars.get(i + 1) == Some(&'=') {
            return None;
        } else if depth == 0 && starts_with_at(chars, i, " in ") {
            in_pos = Some(i);
            break;
        }
        i += 1;
    }
    let binder_end = in_pos.unwrap_or(i);
    let binder: String = chars[start..binder_end].iter().collect();
    if !is_integral_binder(&binder) {
        return None;
    }
    let (set, comma) = match in_pos {
        Some(p) => {
            let comma = term_comma(chars, p + 4)?;
            let set: String = chars[p + 4..comma].iter().collect();
            (Some(set.trim().to_string()), comma)
        }
        None if chars.get(i) == Some(&',') => (None, i),
        None => return None,
    };
    if set.as_ref().is_some_and(|s| s.is_empty()) {
        return None;
    }
    let body_end = term_scan_end(chars, comma + 1, false);
    let body: String = chars[comma + 1..body_end].iter().collect();
    if body.trim().is_empty() {
        return None;
    }
    let (measure, end) = parse_measure_suffix(chars, body_end, comma + 1)?;
    Some(MeasureIntegral {
        binder: binder.trim().to_string(),
        set,
        body: body.trim().to_string(),
        measure,
        end,
    })
}

/// Application form of one parsed measure integral (see [`normalize_measure_integrals`]).
fn render_measure_integral(kind: MeasureKind, it: &MeasureIntegral) -> String {
    let lambda = format!("(fun {} => {})", lambda_binder(&it.binder), it.body);
    let measure = it
        .measure
        .as_deref()
        .map_or_else(|| "volume".to_string(), wrap_operand);
    // (whole-space name, set name, interval name)
    let (whole, on_set, interval) = match kind {
        MeasureKind::Lebesgue => ("LIntegralM", "SetLIntegralM", None),
        MeasureKind::Average => ("AverageM", "SetAverageM", Some("IntervalAverageM")),
        MeasureKind::LAverage => ("LAverageM", "SetLAverageM", None),
        _ => ("IntegralM", "SetIntegralM", Some("IntervalIntegralM")),
    };
    match &it.set {
        None => format!("({whole} {measure} {lambda})"),
        Some(s) => match (interval, split_interval(s)) {
            (Some(name), Some((a, b))) => format!(
                "({name} {measure} {} {} {lambda})",
                wrap_operand(&a),
                wrap_operand(&b)
            ),
            _ => format!("({on_set} {measure} {} {lambda})", wrap_operand(s)),
        },
    }
}

/// Parse `s, f [∂μ]` after the marginal marker `∫⋯∫⁻_` and render it:
/// `∫⋯∫⁻_s ∪ t, f ∂μ` → `(LMarginal μ (s ∪ t) f)`; without `∂` the measure is
/// `fun _ ↦ volume`. `s` and `f` are terms of precedence 0 (`notation "∫⋯∫⁻_" s ", " f " ∂" μ:70`).
fn parse_marginal(chars: &[char], start: usize) -> Option<(String, usize)> {
    let comma = term_comma(chars, start)?;
    let set: String = chars[start..comma].iter().collect();
    if set.trim().is_empty() {
        return None;
    }
    let body_end = term_scan_end(chars, comma + 1, true);
    let body: String = chars[comma + 1..body_end].iter().collect();
    if body.trim().is_empty() {
        return None;
    }
    let (measure, end) = parse_measure_suffix(chars, body_end, comma + 1)?;
    let measure = measure
        .as_deref()
        .map_or_else(|| "(fun _ => volume)".to_string(), wrap_operand);
    let text = format!(
        "(LMarginal {measure} {} {})",
        wrap_operand(&set),
        wrap_operand(&body)
    );
    Some((text, end))
}

/// `∫ x, f x ∂μ` → `(IntegralM μ (fun x => f x))`,
/// `∫ x in s, f x ∂μ` → `(SetIntegralM μ s (fun x => f x))`,
/// `∫ x in a..b, f x ∂μ` → `(IntervalIntegralM μ a b (fun x => f x))`,
/// `∫⁻ x, f x ∂μ` → `(LIntegralM μ (fun x => f x))`,
/// `∫⁻ x in s, f x ∂μ` → `(SetLIntegralM μ s (fun x => f x))`,
/// `∫⋯∫⁻_s, f ∂μ` → `(LMarginal μ s f)`; a missing `∂μ` is `volume`.
/// The averages `⨍` / `⨍⁻` (same grammar) become `AverageM`, `SetAverageM`,
/// `IntervalAverageM`, `LAverageM` and `SetLAverageM`.
///
/// Markers are rewritten rightmost first, so nested integrals are already single
/// atoms when the enclosing integrand is delimited, and the first depth-0 `∂`
/// after an integrand is its own measure suffix.
fn normalize_measure_integrals(src: &str) -> String {
    if !src.contains('∫') && !src.contains('⨍') {
        return src.to_string();
    }
    let mut chars: Vec<char> = src.chars().collect();
    let mut limit = chars.len();
    while let Some((pos, kind, marker_len)) = last_measure_marker(&chars, limit) {
        limit = pos;
        let start = pos + marker_len;
        let rendered = match kind {
            MeasureKind::Marginal => parse_marginal(&chars, start),
            _ => parse_measure_integral(&chars, start)
                .map(|it| (render_measure_integral(kind, &it), it.end)),
        };
        let Some((text, end)) = rendered else {
            continue;
        };
        let mut next: Vec<char> = chars[..pos].to_vec();
        next.extend(text.chars());
        next.extend_from_slice(&chars[end..]);
        chars = next;
    }
    chars.into_iter().collect()
}
