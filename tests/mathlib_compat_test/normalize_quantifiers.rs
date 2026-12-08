//! Lean 4 → OxiLean normalization passes.
//!
//! Binder predicates and binder groups, kept whole. A binder predicate is
//! expanded the way Lean expands it, so its bound stays in the statement:
//!
//! - `∀ x ∈ s, P` → `∀ (x : _), x  Mem  s -> P`
//! - `∃ x ∈ s, P` → `∃ (x : _), x  Mem  s ∧ P` (the `Exists` pass then writes
//!   `Exists (fun (x : _) -> x  Mem  s ∧ P)`)
//! - `∃! x ∈ s, P` → `∃! (x : _), x  Mem  s ∧ P`
//! - `⨆ k < n, f k` → `⨆ k, ⨆ (_ : k < n), f k` (as Lean elaborates it; the
//!   bound `∈ s` keeps its range form `ISup s (fun k -> f k)`)
//! - `⨆ (i ∈ s) (j ∈ t i), f` → `⨆ i ∈ s, ⨆ j ∈ t i, f`
//! - `∑ x ∈ s with p x, f x` → `∑ x ∈ (Finset.filter (fun x -> p x) s), f x`
//!
//! A bracket group in a binder chain (`∀ (x : A) [C x] (h), P`) that is not a
//! binder by itself is an anonymous hypothesis and becomes `(_ : C x)`; groups
//! outside binder chains (the branches of `ite`, list literals, `[[n]]`) are
//! never touched.

use super::scan::{is_closer, is_opener, skip_spaces};

/// Relations written as a word when these passes run (`∈` is already ` Mem `,
/// `∣` is ` Dvd `).
const WORD_RELATIONS: [&str; 8] = [
    "Mem",
    "NotMem",
    "Subset",
    "SSubset",
    "Superset",
    "SSuperset",
    "Dvd",
    "NotDvd",
];

/// Relations written as a symbol when these passes run (`≠` is already `!=`).
const SYMBOL_RELATIONS: [&str; 8] = [
    "<=", ">=", "!=", "\u{2264}", "\u{2265}", "\u{2260}", "<", ">",
];

/// Big-operator words whose binder predicate Lean elaborates as a nested
/// operator over a proof (`⨆ k < n, f k` is `⨆ k, ⨆ (_ : k < n), f k`).
const NESTING_BIG_OPS: [&str; 4] = ["ISup", "IInf", "BigUnion", "BigInter"];

/// Finset big-operator words that take a `with` filter (`∑ x ∈ s with p x, f x`).
const FILTERING_BIG_OPS: [&str; 2] = ["BigSum", "BigProd"];

/// Words of binder notations that consume a comma of their own inside a body.
const BINDER_WORDS: [&str; 18] = [
    "CurveIntegral",
    "forall",
    "exists",
    "ISup",
    "IInf",
    "BigUnion",
    "BigInter",
    "BigSum",
    "BigProd",
    "Tsum",
    "TProd",
    "Integral",
    "IntegralInv",
    "AvgIntegral",
    "AvgIntegralInv",
    "ContourIntegral",
    "BigDirectSum",
    "DFinsupp",
];

/// True for a character that continues a word (an identifier or keyword).
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// True when `chars[i..]` starts with `pat`.
fn starts_at(chars: &[char], i: usize, pat: &str) -> bool {
    (i..)
        .zip(pat.chars())
        .all(|(k, p)| chars.get(k) == Some(&p))
}

/// True when the whole word `word` starts at `i` (no word character or `.`
/// right before it, no word character right after it).
fn word_at(chars: &[char], i: usize, word: &str) -> bool {
    let before_ok = i == 0 || !(is_word_char(chars[i - 1]) || chars[i - 1] == '.');
    let end = i + word.chars().count();
    before_ok
        && starts_at(chars, i, word)
        && chars
            .get(end)
            .is_none_or(|c| !is_word_char(*c) && *c != '.')
}

/// Text of `chars[a..b]`.
fn text(chars: &[char], a: usize, b: usize) -> String {
    chars[a..b].iter().collect()
}

/// Index of the closing bracket of the group that opens at `open`, if the
/// group closes with the bracket of its own kind.
fn group_close(chars: &[char], open: usize) -> Option<usize> {
    let mut stack: Vec<char> = Vec::new();
    for (k, &c) in chars.iter().enumerate().skip(open) {
        if is_opener(c) {
            stack.push(c);
        } else if is_closer(c) {
            let top = stack.pop()?;
            if closer_of(top) != Some(c) {
                return None;
            }
            if stack.is_empty() {
                return Some(k);
            }
        }
    }
    None
}

/// The closing bracket that matches an opening bracket.
fn closer_of(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '\u{27E8}' => Some('\u{27E9}'),
        '\u{2983}' => Some('\u{2984}'),
        '\u{27E6}' => Some('\u{27E7}'),
        '\u{27EA}' => Some('\u{27EB}'),
        '\u{298B}' => Some('\u{298C}'),
        '\u{2045}' => Some('\u{2046}'),
        _ => None,
    }
}

/// Index of the comma that ends a binder starting at `start`: the first
/// bracket-depth-0 comma, unless a closing bracket or `:=` comes first.
fn binder_comma(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut k = start;
    while k < chars.len() {
        let c = chars[k];
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
        } else if depth == 0 {
            if c == ',' {
                return Some(k);
            }
            if c == ':' && chars.get(k + 1) == Some(&'=') {
                return None;
            }
        }
        k += 1;
    }
    None
}

/// True when a binder notation that consumes its own comma starts at `k`.
fn binder_notation_at(chars: &[char], k: usize) -> bool {
    let c = chars[k];
    let before_ok = k == 0 || !(is_word_char(chars[k - 1]) || chars[k - 1] == '.');
    if before_ok
        && matches!(
            c,
            '\u{2200}'
                | '\u{2203}'
                | '\u{03A0}'
                | '\u{03A3}'
                | '\u{2211}'
                | '\u{220F}'
                | '\u{2A06}'
                | '\u{2A05}'
                | '\u{22C3}'
                | '\u{22C2}'
        )
    {
        return true;
    }
    BINDER_WORDS.iter().any(|w| word_at(chars, k, w))
}

/// True when a `fun` / `λ` lambda starts at `k` (its body runs to the end).
fn lambda_at(chars: &[char], k: usize) -> bool {
    word_at(chars, k, "fun") || (chars[k] == '\u{03BB}' && (k == 0 || !is_word_char(chars[k - 1])))
}

/// Index where the body of a binder notation that starts at `start` ends: an
/// unmatched closing bracket, a depth-0 `:=`, a depth-0 comma that no nested
/// binder notation claims, or a `then` / `else` of an enclosing `if`.
fn body_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut pending = 0usize;
    let mut ifs = 0usize;
    let mut k = start;
    while k < chars.len() {
        let c = chars[k];
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            if depth == 0 {
                return k;
            }
            depth -= 1;
        } else if depth == 0 {
            if c == ':' && chars.get(k + 1) == Some(&'=') {
                return k;
            }
            if c == ',' {
                if pending == 0 {
                    return k;
                }
                pending -= 1;
            } else if binder_notation_at(chars, k) {
                pending += 1;
            } else if word_at(chars, k, "if") {
                ifs += 1;
            } else if word_at(chars, k, "then") && ifs == 0 {
                return k;
            } else if word_at(chars, k, "else") {
                if ifs == 0 {
                    return k;
                }
                ifs -= 1;
            }
        }
        k += 1;
    }
    chars.len()
}

/// True when the body `chars[start..end]` has a depth-0 operator that binds
/// looser than `∧` in OxiLean (`∧ ∨ → ↔`), before any nested binder or lambda:
/// such a body is parenthesized after `x  Mem  s ∧ `.
fn needs_parens_after_and(chars: &[char], start: usize, end: usize) -> bool {
    let mut depth = 0usize;
    let mut k = start;
    while k < end {
        let c = chars[k];
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if binder_notation_at(chars, k) || lambda_at(chars, k) {
                return false;
            }
            if matches!(c, '\u{2227}' | '\u{2228}' | '\u{2194}' | '\u{2192}')
                || starts_at(chars, k, "->")
                || starts_at(chars, k, "<->")
                || starts_at(chars, k, "&&")
                || starts_at(chars, k, "||")
                || word_at(chars, k, "Iff")
            {
                return true;
            }
        }
        k += 1;
    }
    false
}

/// A relation that starts at `k`: its text, whether it is a word, and the
/// index after it.
fn relation_at(chars: &[char], k: usize) -> Option<(String, bool, usize)> {
    for w in WORD_RELATIONS {
        if word_at(chars, k, w) {
            return Some((w.to_string(), true, k + w.chars().count()));
        }
    }
    for s in SYMBOL_RELATIONS {
        let n = s.chars().count();
        if starts_at(chars, k, s) && chars.get(k + n) == Some(&' ') {
            return Some((s.to_string(), false, k + n));
        }
    }
    None
}

/// Binder names (`x`, `x y`, `_`) from `start`; returns them and the index
/// after the last one. A relation word ends the names.
fn binder_names(chars: &[char], start: usize) -> (Vec<String>, usize) {
    let mut names = Vec::new();
    let mut end = start;
    loop {
        let a = skip_spaces(chars, end);
        let first_ok = a < chars.len()
            && (chars[a].is_alphabetic() || chars[a] == '_')
            && (a == 0 || !is_word_char(chars[a - 1]));
        if !first_ok || relation_at(chars, a).is_some() {
            return (names, end);
        }
        let mut b = a;
        while b < chars.len() && (is_word_char(chars[b]) || chars[b] == '!' || chars[b] == '?') {
            b += 1;
        }
        let name = text(chars, a, b);
        if matches!(
            name.as_str(),
            "fun" | "in" | "with" | "forall" | "exists" | "if" | "then" | "else" | "match"
        ) {
            return (names, end);
        }
        names.push(name);
        end = b;
    }
}

/// A binder predicate `x y REL bound` read from `start`.
struct BinderPredicate {
    names: Vec<String>,
    relation: String,
    word: bool,
    bound: String,
}

impl BinderPredicate {
    /// The proposition `x REL bound` for one of the names.
    fn proposition(&self, name: &str) -> String {
        if self.word {
            format!("{name}  {}  {}", self.relation, self.bound)
        } else {
            format!("{name} {} {}", self.relation, self.bound)
        }
    }

    /// The binders `(x : _) (y : _)`.
    fn binders(&self) -> String {
        self.names
            .iter()
            .map(|n| format!("({n} : _)"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Read `x y REL bound,` from `start`; returns the predicate and the index of
/// the comma.
fn binder_predicate(chars: &[char], start: usize) -> Option<(BinderPredicate, usize)> {
    let (names, after_names) = binder_names(chars, start);
    if names.is_empty() {
        return None;
    }
    let r = skip_spaces(chars, after_names);
    let (relation, word, after_rel) = relation_at(chars, r)?;
    let comma = binder_comma(chars, after_rel)?;
    let bound = normalize_binder_predicates(text(chars, after_rel, comma).trim());
    if bound.is_empty() {
        return None;
    }
    Some((
        BinderPredicate {
            names,
            relation,
            word,
            bound,
        },
        comma,
    ))
}

/// Read a whole bracket group's inner text as a binder predicate `x REL bound`.
fn group_predicate(inner: &str) -> Option<BinderPredicate> {
    let chars: Vec<char> = inner.trim().chars().collect();
    let (names, after_names) = binder_names(&chars, 0);
    if names.is_empty() {
        return None;
    }
    let r = skip_spaces(&chars, after_names);
    let (relation, word, after_rel) = relation_at(&chars, r)?;
    let bound = text(&chars, after_rel, chars.len()).trim().to_string();
    if bound.is_empty() {
        return None;
    }
    Some(BinderPredicate {
        names,
        relation,
        word,
        bound: normalize_binder_predicates(&bound),
    })
}

/// The quantifier that starts at `i`: its keyword length and kind.
fn quantifier_at(chars: &[char], i: usize) -> Option<(usize, Quantifier)> {
    let before_ok = i == 0 || !(is_word_char(chars[i - 1]) || chars[i - 1] == '.');
    if !before_ok {
        return None;
    }
    match chars[i] {
        '\u{2200}' if chars.get(i + 1) == Some(&' ') => Some((1, Quantifier::Forall)),
        '\u{2203}' if chars.get(i + 1) == Some(&' ') => Some((1, Quantifier::Exists)),
        '\u{2203}' if chars.get(i + 1) == Some(&'!') && chars.get(i + 2) == Some(&' ') => {
            Some((2, Quantifier::ExistsUnique))
        }
        _ if word_at(chars, i, "forall") => Some((6, Quantifier::Forall)),
        _ if word_at(chars, i, "exists") => Some((6, Quantifier::Exists)),
        _ => None,
    }
}

/// Kinds of quantifiers whose binder may carry a predicate.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quantifier {
    Forall,
    Exists,
    ExistsUnique,
}

/// Expand binder predicates of quantifiers and big operators, keeping the bound.
///
/// `∀ x ∈ s, P` → `∀ (x : _), x  Mem  s -> P`;
/// `∃ x ∉ s, P ∨ Q` → `∃ (x : _), x  NotMem  s ∧ (P ∨ Q)`;
/// `∃! x ∈ s, P` → `∃! (x : _), x  Mem  s ∧ P`;
/// ` ISup k < n, f k` → ` ISup k, ISup (_ : k < n), f k`;
/// ` ISup (i  Mem  s) (j  Mem  t i), f` → ` ISup i  Mem  s, ISup j  Mem  t i, f`;
/// ` BigSum x  Mem  s with p x, f x` → ` BigSum x  Mem  (Finset.filter (fun x -> p x) s), f x`.
/// Runs after the symbols of relations have become words (`∈` → ` Mem `) and
/// before the big operators take their lambda form.
pub(super) fn normalize_binder_predicates(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < len {
        if let Some((kw_len, quantifier)) = quantifier_at(&chars, i) {
            if let Some((step, emitted)) = expand_quantifier(&chars, i, kw_len, quantifier) {
                out.push_str(&emitted);
                i = step;
                continue;
            }
            out.extend(&chars[i..i + kw_len]);
            i += kw_len;
            // One space between the keyword and its binders: `∀  (x : T)` → `∀ (x : T)`.
            let next = skip_spaces(&chars, i);
            if quantifier != Quantifier::ExistsUnique
                && next > i
                && chars
                    .get(next)
                    .is_some_and(|&c| matches!(c, '(' | '{' | '[') || is_word_char(c))
            {
                out.push(' ');
                i = next;
            }
            continue;
        }
        if let Some((step, emitted)) = expand_big_operator(&chars, i) {
            out.push_str(&emitted);
            i = step;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Expand `KW x REL bound, body` at `i`; returns the index to continue at and
/// the text emitted for `chars[i..that index]`.
fn expand_quantifier(
    chars: &[char],
    i: usize,
    kw_len: usize,
    quantifier: Quantifier,
) -> Option<(usize, String)> {
    let (pred, comma) = binder_predicate(chars, i + kw_len)?;
    if quantifier == Quantifier::ExistsUnique && pred.names.len() != 1 {
        return None;
    }
    let kw = text(chars, i, i + kw_len);
    let body_start = skip_spaces(chars, comma + 1);
    let props: Vec<String> = pred.names.iter().map(|n| pred.proposition(n)).collect();
    if quantifier == Quantifier::Forall {
        let head = format!("{kw} {}, {} -> ", pred.binders(), props.join(" -> "));
        return Some((body_start, head));
    }
    let end = body_end(chars, body_start);
    if end <= body_start || text(chars, body_start, end).trim().is_empty() {
        return None;
    }
    let head = format!(
        "{kw} {}, {} \u{2227} ",
        pred.binders(),
        props.join(" \u{2227} ")
    );
    if needs_parens_after_and(chars, body_start, end) {
        let body = text(chars, body_start, end);
        let trimmed = body.trim_end();
        let inner = normalize_binder_predicates(trimmed);
        return Some((end, format!("{head}({inner}){}", &body[trimmed.len()..])));
    }
    Some((body_start, head))
}

/// Expand the binder of a big-operator word at `i` (` ISup k < n, …`,
/// ` ISup (i  Mem  s) (j  Mem  t), …`, ` BigSum x  Mem  s with p x, …`).
fn expand_big_operator(chars: &[char], i: usize) -> Option<(usize, String)> {
    let word = NESTING_BIG_OPS
        .iter()
        .chain(FILTERING_BIG_OPS.iter())
        .find(|w| word_at(chars, i, w) && chars.get(i + w.len()) == Some(&' '))?;
    let after_word = skip_spaces(chars, i + word.len());
    let nesting = NESTING_BIG_OPS.contains(word);
    if chars.get(after_word) == Some(&'(') {
        return expand_big_operator_groups(chars, word, after_word);
    }
    if !nesting {
        return expand_with_filter(chars, word, after_word);
    }
    let (pred, comma) = binder_predicate(chars, after_word)?;
    let emitted = nesting_binders(word, &pred);
    if pred.relation == "Mem" && !has_top_level_space(&pred.bound) {
        return None;
    }
    Some((skip_spaces(chars, comma + 1), emitted))
}

/// ` ISup (i  Mem  s) (j : ι) (k < n), body` → one operator per group:
/// ` ISup i  Mem  s, ISup (j : ι), ISup k, ISup (_ : k < n), body`.
fn expand_big_operator_groups(chars: &[char], word: &str, first: usize) -> Option<(usize, String)> {
    let mut groups: Vec<String> = Vec::new();
    let mut k = first;
    while chars.get(k) == Some(&'(') {
        let close = group_close(chars, k)?;
        groups.push(text(chars, k + 1, close));
        k = skip_spaces(chars, close + 1);
    }
    if chars.get(k) != Some(&',') {
        return None;
    }
    let preds: Vec<Option<BinderPredicate>> = groups.iter().map(|g| group_predicate(g)).collect();
    if preds.iter().all(Option::is_none) {
        return None;
    }
    let nesting = NESTING_BIG_OPS.contains(&word);
    let mut emitted = String::new();
    for (group, pred) in groups.iter().zip(&preds) {
        match pred {
            Some(p) if p.relation == "Mem" || nesting => {
                emitted.push_str(&nesting_binders(word, p))
            }
            Some(_) => return None,
            None => emitted.push_str(&format!(
                "{word} ({}), ",
                normalize_binder_predicates(group)
            )),
        }
    }
    Some((skip_spaces(chars, k + 1), emitted))
}

/// One operator per bound name: ` ISup x  Mem  (f a), ` keeps the range form of a
/// membership bound (parenthesized when it has several words); any other relation
/// nests an operator over the proof, ` ISup k, ISup (_ : k < n), `.
fn nesting_binders(word: &str, pred: &BinderPredicate) -> String {
    let mut emitted = String::new();
    for name in &pred.names {
        if pred.relation == "Mem" {
            let bound = if has_top_level_space(&pred.bound) {
                format!("({})", pred.bound)
            } else {
                pred.bound.clone()
            };
            emitted.push_str(&format!("{word} {name}  Mem  {bound}, "));
        } else {
            emitted.push_str(&format!(
                "{word} {name}, {word} (_ : {}), ",
                pred.proposition(name)
            ));
        }
    }
    emitted
}

/// True when `text` has a bracket-depth-0 space (it is more than one term).
fn has_top_level_space(text: &str) -> bool {
    let mut depth = 0usize;
    for c in text.trim().chars() {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c == ' ' {
            return true;
        }
    }
    false
}

/// ` BigSum x  Mem  s with p x, body` → ` BigSum x  Mem  (Finset.filter (fun x -> p x) s), body`;
/// ` BigSum x with p x, body` → ` BigSum x  Mem  (Finset.filter (fun x -> p x) Finset.univ), body`.
fn expand_with_filter(chars: &[char], word: &str, start: usize) -> Option<(usize, String)> {
    let (names, after_names) = binder_names(chars, start);
    if names.len() != 1 {
        return None;
    }
    let name = &names[0];
    let comma = binder_comma(chars, after_names)?;
    let with_at = (after_names..comma)
        .find(|&k| word_at(chars, k, "with") && depth_zero(chars, after_names, k))?;
    let r = skip_spaces(chars, after_names);
    let source = if r == with_at {
        "Finset.univ".to_string()
    } else {
        let (relation, _, after_rel) = relation_at(chars, r)?;
        if relation != "Mem" {
            return None;
        }
        let bound = normalize_binder_predicates(text(chars, after_rel, with_at).trim());
        if bound.is_empty() {
            return None;
        }
        if bound.chars().all(|c| is_word_char(c) || c == '.') {
            bound
        } else {
            format!("({bound})")
        }
    };
    let filter = normalize_binder_predicates(text(chars, with_at + 4, comma).trim());
    if filter.is_empty() {
        return None;
    }
    Some((
        skip_spaces(chars, comma + 1),
        format!("{word} {name}  Mem  (Finset.filter (fun {name} -> {filter}) {source}), "),
    ))
}

/// True when `chars[k]` is at bracket depth 0 relative to `start`.
fn depth_zero(chars: &[char], start: usize, k: usize) -> bool {
    let mut depth = 0i64;
    for &c in &chars[start..k] {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth -= 1;
        }
    }
    depth == 0
}

/// The keyword of a binder chain at `i` and whether the chain ends with `->`
/// (a lambda) rather than a comma.
fn chain_keyword_at(chars: &[char], i: usize) -> Option<(usize, bool)> {
    if let Some((kw_len, _)) = quantifier_at(chars, i) {
        return Some((kw_len, false));
    }
    if word_at(chars, i, "fun") {
        return Some((3, true));
    }
    None
}

/// Rewrite the bracket groups of binder chains (`∀ …,`, `∃ …,`, `fun … ->`) that
/// are not binders by themselves, and leave every other bracket group alone.
///
/// - `[C x]` (an instance binder without a name) → `(_ : C x)`;
/// - `[inst : C x]` → `(inst : C x)`;
/// - `(∀ i, C i)`, `(P.IsMaximal)` (a hypothesis without a name) → `(_ : …)`;
/// - `(i  Mem  s)` (a binder predicate group) → `(i : _) (_ : i  Mem  s)`.
///
/// `∀ (f : T) [∀ X, IsIso (f.app X)], P` becomes
/// `∀ (f : T) (_ : ∀ X, IsIso (f.app X)), P`; `f (a) [x, y]` and
/// `(ite (c) (a) (b))` are not binder chains and stay as they are.
pub(super) fn normalize_binder_chain_groups(src: &str) -> String {
    if !src.contains(['(', '[']) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if let Some((kw_len, lambda)) = chain_keyword_at(&chars, i) {
            out.extend(&chars[i..i + kw_len]);
            i += kw_len;
            if let Some((end, rewritten)) = rewrite_chain(&chars, i, lambda) {
                out.push_str(&rewritten);
                i = end;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Rewrite the binder chain that starts at `start` (right after its keyword);
/// returns the index of the chain's terminator and the rewritten chain, or
/// `None` when the text there is not a binder chain or needs no change.
fn rewrite_chain(chars: &[char], start: usize, lambda: bool) -> Option<(usize, String)> {
    let mut out = String::new();
    let mut changed = false;
    let mut k = start;
    loop {
        let a = skip_spaces(chars, k);
        out.extend(&chars[k..a]);
        k = a;
        let &c = chars.get(k)?;
        if c == '(' || c == '[' || c == '{' || c == '\u{2983}' {
            let close = group_close(chars, k)?;
            let inner = text(chars, k + 1, close);
            let inner_new = normalize_binder_chain_groups(&inner);
            match rewrite_group(c, &inner_new, lambda) {
                Some(group) => {
                    out.push_str(&group);
                    changed = true;
                }
                None => {
                    out.push(c);
                    out.push_str(&inner_new);
                    out.push(chars[close]);
                    changed |= inner_new != inner;
                }
            }
            k = close + 1;
        } else if c.is_alphabetic() || c == '_' {
            let mut b = k;
            while b < chars.len() && (is_word_char(chars[b]) || chars[b] == '!' || chars[b] == '?')
            {
                b += 1;
            }
            out.extend(&chars[k..b]);
            k = b;
        } else {
            let ends = if lambda {
                starts_at(chars, k, "->") || starts_at(chars, k, "=>")
            } else {
                c == ','
            };
            return (ends && changed).then_some((k, out));
        }
    }
}

/// The replacement of one group of a binder chain, or `None` to keep it. In a
/// lambda chain a parenthesized group may be a pattern (`fun (.inl a) ->`), so
/// only instance groups and binder predicate groups are rewritten there.
fn rewrite_group(open: char, inner: &str, lambda: bool) -> Option<String> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_colon = top_level_type_colon(trimmed);
    if open == '[' {
        return Some(if is_named_binder(trimmed) {
            format!("({trimmed})")
        } else {
            format!("(_ : {trimmed})")
        });
    }
    if open != '(' || has_colon {
        return None;
    }
    let tchars: Vec<char> = trimmed.chars().collect();
    if !lambda && quantifier_at(&tchars, 0).is_some() {
        return Some(format!("(_ : {trimmed})"));
    }
    if let Some(pred) = group_predicate(trimmed) {
        let mut parts = Vec::new();
        for name in &pred.names {
            parts.push(format!("({name} : _) (_ : {})", pred.proposition(name)));
        }
        return Some(parts.join(" "));
    }
    if lambda || has_top_level_comma(trimmed) {
        return None;
    }
    let names_only = trimmed
        .split_whitespace()
        .all(|w| w.chars().all(|c| is_word_char(c) || c == '!' || c == '?'));
    if names_only {
        return None;
    }
    Some(format!("(_ : {trimmed})"))
}

/// True when `text` has a bracket-depth-0 `:` that starts a type (not `:=`).
fn top_level_type_colon(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate() {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0
            && c == ':'
            && chars.get(k + 1) != Some(&'=')
            && chars.get(k + 1) != Some(&':')
            && (k == 0 || chars[k - 1] != ':')
        {
            return true;
        }
    }
    false
}

/// True when `text` has a bracket-depth-0 comma (a tuple or pattern, not a binder).
fn has_top_level_comma(text: &str) -> bool {
    let mut depth = 0usize;
    for c in text.chars() {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && c == ',' {
            return true;
        }
    }
    false
}

/// True when `inner` is `x y : T`: binder names before a depth-0 type colon.
fn is_named_binder(inner: &str) -> bool {
    let chars: Vec<char> = inner.chars().collect();
    let (names, after) = binder_names(&chars, 0);
    let c = skip_spaces(&chars, after);
    !names.is_empty() && chars.get(c) == Some(&':') && chars.get(c + 1) != Some(&'=')
}
