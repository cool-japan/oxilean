//! Lean 4 → OxiLean normalization passes.
//!
//! Filter and measure binders: `∀ᵐ x ∂μ, p x`, `∃ᵐ x ∂μ, p x`, `∀ᶠ x in l, p x`,
//! `∃ᶠ x in l, p x`.
//!
//! Mathlib defines these with `notation3` as `Filter.Eventually p f` /
//! `Filter.Frequently p f`, where `f` is the filter after `in`, or `ae μ` for
//! the measure after `∂`, or `ae volume` when no measure is written. The pass
//! keeps that structure: `∀ᶠ x in l, p x` → `FilterEventually (l) fun (x : _) -> p x`.
//! The trailing `fun` extends as far as the Lean binder body does.

use super::normalize::normalize_filter_var_part;

/// Which filter quantifier a binder head is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterQuantKind {
    /// `∀ᶠ` / `∀ᵐ` (`Filter.Eventually`).
    Eventually,
    /// `∃ᶠ` / `∃ᵐ` (`Filter.Frequently`).
    Frequently,
}

/// One recognised quantifier head: its spelling, kind, and whether a filter
/// separator (`in` / `∂`) is mandatory (`∀ᶠ`) or optional (`∀ᵐ`).
struct FilterQuantHead {
    spelling: &'static str,
    kind: FilterQuantKind,
    is_measure: bool,
}

/// Quantifier heads as they look when this pass runs (`ᵐ` is already `m`).
const FILTER_QUANT_HEADS: [FilterQuantHead; 4] = [
    FilterQuantHead {
        spelling: "∀ᶠ",
        kind: FilterQuantKind::Eventually,
        is_measure: false,
    },
    FilterQuantHead {
        spelling: "∃ᶠ",
        kind: FilterQuantKind::Frequently,
        is_measure: false,
    },
    FilterQuantHead {
        spelling: "∀m",
        kind: FilterQuantKind::Eventually,
        is_measure: true,
    },
    FilterQuantHead {
        spelling: "∃m",
        kind: FilterQuantKind::Frequently,
        is_measure: true,
    },
];

/// The separator that ended the binder part of a filter quantifier.
#[derive(Clone, Copy)]
enum FilterSep {
    /// `in FILTER`
    In,
    /// `∂MEASURE`
    Partial,
}

/// The parsed head of one filter quantifier: binders, filter text, body start.
struct FilterQuantParts<'a> {
    vars: &'a str,
    sep: Option<(FilterSep, &'a str)>,
    body: &'a str,
}

/// Normalize filter / measure binders into `Filter.Eventually`-style applications.
///
/// `∀ᵐ x ∂μ.restrict s, f x ≤ C` → `FilterEventually (ae (μ.restrict s)) fun (x : _) -> f x ≤ C`;
/// `∃ᶠ a in ae μ.variation, f a ≠ 0` → `FilterFrequently (ae μ.variation) fun (a : _) -> f a ≠ 0`;
/// `∀ᵐ x, p x` → `FilterEventually (ae volume) fun (x : _) -> p x`.
pub(super) fn normalize_filter_binders(src: &str) -> String {
    if !FILTER_QUANT_HEADS.iter().any(|h| src.contains(h.spelling)) {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 64);
    let mut rest = src;
    while let Some((pos, head)) = find_next_filter_quant(rest) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + head.spelling.len()..];
        let word = match head.kind {
            FilterQuantKind::Eventually => "FilterEventually",
            FilterQuantKind::Frequently => "FilterFrequently",
        };
        match split_filter_quant(after, head.is_measure) {
            Some(parts) => {
                let filter = filter_operand(&parts.sep);
                let binders = normalize_filter_var_part(parts.vars);
                for binder in split_top_level_binders(&binders) {
                    out.push_str(word);
                    out.push(' ');
                    out.push_str(&filter);
                    out.push_str(" fun ");
                    out.push_str(&binder);
                    out.push_str(" -> ");
                }
                rest = parts.body.trim_start();
            }
            None => {
                // Not a binder (e.g. the symbol quoted on its own): keep it as a word.
                out.push_str(word);
                out.push(' ');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Find the next filter quantifier head (`∀ᶠ`, `∃ᶠ`, `∀m`, `∃m`) followed by a
/// space or `(`, e.g. the `∀ᶠ` in `p ∧ ∀ᶠ x in l, q x`.
fn find_next_filter_quant(s: &str) -> Option<(usize, &'static FilterQuantHead)> {
    let mut best: Option<(usize, &'static FilterQuantHead)> = None;
    for head in FILTER_QUANT_HEADS.iter() {
        let mut from = 0;
        while let Some(off) = s[from..].find(head.spelling) {
            let pos = from + off;
            let next = s[pos + head.spelling.len()..].chars().next();
            if matches!(next, Some(c) if c.is_whitespace() || c == '(') {
                let closer = match best {
                    Some((b, _)) => pos < b,
                    None => true,
                };
                if closer {
                    best = Some((pos, head));
                }
                break;
            }
            from = pos + head.spelling.len();
        }
    }
    best
}

/// Split the text after a quantifier head into binders, separator and body.
///
/// `x ∂μ.restrict s, body` → vars `x`, measure `μ.restrict s`, body `body`;
/// `y : ∀ i, α i ∂μ, body` → vars `y : ∀ i, α i`, measure `μ` (the comma of a
/// binder inside the binder type does not end the binder part). Only depth-0 text counts;
/// an unmatched closing bracket ends the search (returns `None`).
fn split_filter_quant(after: &str, is_measure: bool) -> Option<FilterQuantParts<'_>> {
    let mut depth = 0usize;
    // Binders opened inside the binder type (`y : ∀ i, α i`) still waiting for their comma.
    let mut pending_binders = 0usize;
    let mut sep: Option<(FilterSep, usize, usize)> = None; // kind, binder end, operand start
    let mut prev: Option<char> = None;
    for (i, ch) in after.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            _ if depth > 0 => {}
            ':' if after[i + 1..].starts_with('=') => return None,
            _ if starts_binder_keyword(after, i, prev) => pending_binders += 1,
            '∂' if sep.is_none() && prev.is_some_and(char::is_whitespace) => {
                sep = Some((FilterSep::Partial, i, i + ch.len_utf8()));
            }
            'i' if sep.is_none()
                && prev.is_some_and(char::is_whitespace)
                && after[i..].starts_with("in")
                && after[i + 2..]
                    .chars()
                    .next()
                    .is_some_and(char::is_whitespace) =>
            {
                sep = Some((FilterSep::In, i, i + 2));
            }
            ',' if pending_binders > 0 => pending_binders -= 1,
            ',' => {
                let (vars, sep_text) = match &sep {
                    Some((kind, vend, ostart)) => {
                        (&after[..*vend], Some((*kind, after[*ostart..i].trim())))
                    }
                    None => (&after[..i], None),
                };
                if vars.trim().is_empty() || sep_text.as_ref().is_some_and(|(_, t)| t.is_empty()) {
                    return None;
                }
                if sep_text.is_none() && !is_measure {
                    return None;
                }
                return Some(FilterQuantParts {
                    vars: vars.trim(),
                    sep: sep_text,
                    body: &after[i + 1..],
                });
            }
            _ => {}
        }
        prev = Some(ch);
    }
    None
}

/// True when a comma-terminated binder keyword (`∀`, `∃`, `Π`, `Σ`, `forall`, `exists`,
/// or a big operator from [`BIG_OPERATOR_WORDS`]) starts at byte `i`, e.g. the `∀` in the
/// binder type `y : ∀ i, α i` or the `BigSum` in the measure of `∀ᵐ x ∂∑ i ∈ s, μ i, p x`.
fn starts_binder_keyword(s: &str, i: usize, prev: Option<char>) -> bool {
    if prev.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
        return false;
    }
    let rest = &s[i..];
    if let Some(c) = rest.chars().next() {
        if matches!(c, '∀' | '∃' | 'Π' | 'Σ') {
            return true;
        }
    }
    ["forall", "exists"]
        .iter()
        .chain(BIG_OPERATOR_WORDS.iter())
        .any(|kw| {
            rest.starts_with(kw)
                && !rest[kw.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '\'')
        })
}

/// Big-operator binder notations as words at this point of the pipeline
/// (`∑` → `BigSum`, `⋃` → `BigUnion`, `⨆` → `ISup` …). Like `∀`, each one claims its
/// own comma, so a leading big operator in a measure position extends past it:
/// `∀ᵐ x ∂∑ i ∈ s, μ i, p x` has the measure `∑ i ∈ s, μ i`.
const BIG_OPERATOR_WORDS: [&str; 10] = [
    "BigSum",
    "BigProd",
    "Tsum",
    "TProd",
    "BigUnion",
    "BigInter",
    "ISup",
    "IInf",
    "BigDirectSum",
    "BigTensorProd",
];

/// The filter operand of `Filter.Eventually`: `in l` → `(l)`, `∂μ` → `(ae μ)`,
/// no separator (`∀ᵐ x, p x`) → `(ae volume)`.
fn filter_operand(sep: &Option<(FilterSep, &str)>) -> String {
    match sep {
        Some((FilterSep::In, text)) => parenthesize_operand(&normalize_filter_binders(text)),
        Some((FilterSep::Partial, text)) => {
            format!(
                "(ae {})",
                parenthesize_operand(&normalize_filter_binders(text))
            )
        }
        None => "(ae volume)".to_string(),
    }
}

/// Wrap a filter or measure term in parentheses, resolving a depth-0 `<|`:
/// `μ.restrict <| Ι a b` → `(μ.restrict (Ι a b))`; `(μ.restrict s)` and `μ` stay as they are.
fn parenthesize_operand(text: &str) -> String {
    let text = text.trim();
    if let Some(pos) = find_top_level(text, " <| ") {
        let head = text[..pos].trim();
        let arg = parenthesize_operand(&text[pos + 4..]);
        return format!("({head} {arg})");
    }
    let is_atom = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '\'');
    if is_atom || is_single_group(text) {
        text.to_string()
    } else {
        format!("({text})")
    }
}

/// Byte position of the first depth-0 occurrence of `pat` in `s`, e.g. `" <| "`.
fn find_top_level(s: &str, pat: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 && s[i..].starts_with(pat) => return Some(i),
            _ => {}
        }
    }
    None
}

/// True when `s` is one parenthesized group, e.g. `(μ.restrict (Ι a b))`.
fn is_single_group(s: &str) -> bool {
    if !s.starts_with('(') || !s.ends_with(')') {
        return false;
    }
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && i + ch.len_utf8() < s.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// Split `(x : _) (y : T)` into its top-level parenthesized binders.
fn split_top_level_binders(binders: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (i, ch) in binders.char_indices() {
        match ch {
            '(' | '[' | '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(st) = start.take() {
                        out.push(binders[st..i + ch.len_utf8()].to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if out.is_empty() {
        out.push(format!("({} : _)", binders.trim()));
    }
    out
}
