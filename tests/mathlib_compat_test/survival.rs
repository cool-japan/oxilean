//! Operand-survival screen for the Mathlib4 compatibility harness.
//!
//! The parser reads any juxtaposition of terms as an application, so a
//! rewrite of the normalizer that deletes part of a statement still parses:
//! `∀ x ∈ s, P x` turned into `∀ (x : _), P x` is accepted, with the operand
//! `s` gone. "It parses" therefore needs a second figure, and this module
//! computes it: for every declaration that parses, which identifiers of the
//! Lean statement do not occur in the normalized text, or occur there fewer
//! times than in the statement? A notation may become a word, but an operand
//! must not disappear.
//!
//! The rules (they are those of the screening script the normalizer work is
//! checked with, and must stay identical to it):
//!
//! - Identifiers are read with Lean's rules: ASCII letters, Greek, script,
//!   double-struck and fraktur letters, subscripts; dots separate them. The
//!   letterlike block (`ℕ ℝ ℱ` ...) is not read, so the screen
//!   under-approximates. Subscripts are written as ASCII (`x₁` is `x1`), and
//!   the letters the normalizer writes as a word are written as that word
//!   ([`RENAMES`]).
//! - The declaration's own name is not checked; for an `instance`, its
//!   priority and its name are not checked either. Keywords are not checked.
//! - Identifiers inside `by` blocks are not checked: proofs are outside the
//!   metric.
//! - Parts of a notation's own syntax are not operands and are blanked out
//!   first ([`NOTATION_PARTS`]: the `X` of `R[X]`, the `MOD` of `[MOD n]`).
//! - An identifier of the normalized text also counts once for each of its
//!   `_`-separated parts, so `K_field` keeps a `K`.
//!
//! A declaration that loses something falls into one of four classes. An
//! identifier is *gone* when it does not occur in the normalized text at all,
//! and *occurs fewer times* (marked `~`) otherwise. Two classes are declared,
//! dropped by design and only counted: *only universe levels* (inside `.{…}`
//! and after `Type` / `Sort`) and *only parts of head instance binders* (the
//! `[…]` binders before the declaration's colon).

use std::collections::HashMap;
use std::fmt::Write as _;

use super::corpus::{escape_field, FileReport};

/// Opening brackets, for the depth counts of the screen.
const OPEN: [char; 9] = ['(', '[', '{', '⟨', '⦃', '⟦', '⟪', '⦋', '⁅'];

/// Closing brackets, for the depth counts of the screen.
const CLOSE: [char; 9] = [')', ']', '}', '⟩', '⦄', '⟧', '⟫', '⦌', '⁆'];

/// Words of a statement that are not operands.
const KEYWORDS: &[&str] = &[
    "theorem",
    "lemma",
    "def",
    "abbrev",
    "instance",
    "example",
    "opaque",
    "axiom",
    "structure",
    "class",
    "inductive",
    "alias",
    "fun",
    "forall",
    "let",
    "have",
    "if",
    "then",
    "else",
    "match",
    "with",
    "in",
    "by",
    "at",
    "show",
    "from",
    "do",
    "where",
    "Type",
    "Sort",
    "Prop",
    "sorry",
    "private",
    "protected",
    "noncomputable",
    "nonrec",
    "unsafe",
    "partial",
    "extends",
    "deriving",
    "haveI",
    "letI",
    "exact",
    "using",
    "only",
    "set_option",
    "open",
    "variable",
    "priority",
    "return",
    "bif",
    "calc",
    "suffices",
    "this",
    "default",
    "max",
    "imax",
    "λ",
    "Π",
    "Σ",
];

/// Subscript letters and digits and the ASCII character each is written as.
/// Subscripts that are not listed stay as they are.
const SUBSCRIPTS: [(char, char); 27] = [
    ('₀', '0'),
    ('₁', '1'),
    ('₂', '2'),
    ('₃', '3'),
    ('₄', '4'),
    ('₅', '5'),
    ('₆', '6'),
    ('₇', '7'),
    ('₈', '8'),
    ('₉', '9'),
    ('ₐ', 'a'),
    ('ₑ', 'e'),
    ('ₒ', 'o'),
    ('ₓ', 'x'),
    ('ₕ', 'h'),
    ('ₖ', 'k'),
    ('ₗ', 'l'),
    ('ₘ', 'm'),
    ('ₙ', 'n'),
    ('ₚ', 'p'),
    ('ₛ', 's'),
    ('ₜ', 't'),
    ('ᵢ', 'i'),
    ('ⱼ', 'j'),
    ('ᵣ', 'r'),
    ('ᵤ', 'u'),
    ('ᵥ', 'v'),
];

/// Letters the normalizer writes as a word (`𝕜` becomes `K_field`), so that
/// an identifier the normalizer renamed is not reported as lost.
///
/// These are the `.replace('<letter>', "<word>")` calls of the normalizer
/// whose letter is read as part of an identifier and whose word is one.
/// `renames_match_the_normalizer` checks every entry against what the
/// normalizer does with the letter, and that no such call is missing here.
pub(super) const RENAMES: [(char, &str); 18] = [
    ('Γ', "Gamma"),
    ('ᵥ', "v"),
    ('ᵣ', "r"),
    ('ᵢ', "i"),
    ('𝓕', "FourierF"),
    ('𝓝', "Nhds"),
    ('𝓢', "Schwartz"),
    ('𝕜', "K_field"),
    ('𝔸', "AffineSpace"),
    ('ᵤ', "u"),
    ('𝓟', "Principal"),
    ('ₘ', "m"),
    ('ₙ', "n"),
    ('ₚ', "p"),
    ('ₛ', "s"),
    ('ₜ', "t"),
    ('ₗ', "l"),
    ('𝔼', "BigSum"),
];

/// One part of a notation's own syntax, blanked out of the statement before
/// the comparison (the operand next to it is still checked).
///
/// It behaves like the regular expression made of its alternatives: at each
/// position of the text, the first alternative that occurs there (with its
/// word boundaries) is replaced, and the scan continues after it.
pub(super) struct NotationPart {
    /// The texts that are replaced, tried in this order.
    alternatives: &'static [&'static str],
    /// The replacement.
    replacement: &'static str,
    /// Require a word boundary (`\b`) before the alternative.
    boundary_before: bool,
    /// Require a word boundary (`\b`) after the alternative.
    boundary_after: bool,
}

impl NotationPart {
    /// Replace every occurrence of one of `alternatives` by `replacement`.
    const fn new(alternatives: &'static [&'static str], replacement: &'static str) -> Self {
        NotationPart {
            alternatives,
            replacement,
            boundary_before: false,
            boundary_after: false,
        }
    }

    /// Only where a word boundary precedes the alternative (`\bQ\(`).
    const fn word_start(mut self) -> Self {
        self.boundary_before = true;
        self
    }

    /// Only where a word boundary follows the alternative (`MOD\b`).
    const fn word_end(mut self) -> Self {
        self.boundary_after = true;
        self
    }

    /// Length in characters of the alternative that matches at `i`.
    fn match_at(&self, text: &[char], i: usize) -> Option<usize> {
        self.alternatives.iter().find_map(|alt| {
            let mut len = 0;
            for (k, a) in alt.chars().enumerate() {
                if text.get(i + k) != Some(&a) {
                    return None;
                }
                len = k + 1;
            }
            let first = alt.chars().next();
            let last = alt.chars().last();
            let before = i.checked_sub(1).and_then(|p| text.get(p)).copied();
            let after = text.get(i + len).copied();
            if self.boundary_before && !is_boundary(before, first) {
                return None;
            }
            if self.boundary_after && !is_boundary(last, after) {
                return None;
            }
            Some(len)
        })
    }

    /// `text` with every match replaced.
    fn apply(&self, text: String) -> String {
        if !self.alternatives.iter().any(|alt| text.contains(alt)) {
            return text;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            match self.match_at(&chars, i) {
                Some(len) if len > 0 => {
                    out.push_str(self.replacement);
                    i += len;
                }
                _ => {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        }
        out
    }
}

/// Parts of notations that are not operands: the `X` of `R[X]`, the `MOD` of
/// `[MOD n]`, the `O` of `=O[l]`. Applied in this order, one after the other.
/// Adding a notation is adding one line.
pub(super) const NOTATION_PARTS: [NotationPart; 9] = [
    NotationPart::new(&["[X]"], "[ ]"),
    NotationPart::new(&["⟦X⟧"], "⟦ ⟧"),
    NotationPart::new(&["[ZMOD", "[PMOD", "[SMOD", "[MOD"], "[").word_end(),
    NotationPart::new(&["=o[", "=O[", "=Θ["], "=["),
    NotationPart::new(&["Q("], "(").word_start(),
    NotationPart::new(&["q("], "(").word_start(),
    NotationPart::new(&["_root_."], "").word_start(),
    NotationPart::new(&["ℤ_["], "ℤ["),
    NotationPart::new(&["ℚ_["], "ℚ["),
];

/// A word character of a regular expression (`\w`): a letter, a digit or
/// `_`, in Unicode.
///
/// `char::is_alphanumeric` also counts the few combining marks and circled
/// letters that Unicode lists as `Other_Alphabetic`; `\w` does not, so the
/// ones that can turn up in mathematics are left out.
fn is_word(c: char) -> bool {
    c == '_' || (c.is_alphanumeric() && c != '\u{345}' && !('\u{24B6}'..='\u{24E9}').contains(&c))
}

/// A white-space character of a regular expression (`\s`).
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1C}'..='\u{1F}').contains(&c)
}

/// A decimal digit of a regular expression (`\d`): ASCII, fullwidth or
/// mathematical (`𝟙`) digits, and the digits of the scripts most common
/// in sources.
fn is_decimal(c: char) -> bool {
    c.is_ascii_digit()
        || ('\u{660}'..='\u{669}').contains(&c)
        || ('\u{6F0}'..='\u{6F9}').contains(&c)
        || ('\u{966}'..='\u{96F}').contains(&c)
        || ('\u{FF10}'..='\u{FF19}').contains(&c)
        || ('\u{1D7CE}'..='\u{1D7FF}').contains(&c)
}

/// Whether `\b` holds between `before` and `after` (`None` is the edge of
/// the text).
fn is_boundary(before: Option<char>, after: Option<char>) -> bool {
    before.is_some_and(is_word) != after.is_some_and(is_word)
}

/// Greek, script, double-struck and fraktur letters that Lean reads as
/// identifier letters (`λ`, `Π` and `Σ` are syntax).
fn is_letterlike(c: char) -> bool {
    let o = u32::from(c);
    ((0x3b1..=0x3c9).contains(&o) && o != 0x3bb)
        || ((0x391..=0x3a9).contains(&o) && o != 0x3a0 && o != 0x3a3)
        || (0x3ca..=0x3fb).contains(&o)
        || (0x1f00..=0x1ffe).contains(&o)
        || (0x1d49c..=0x1d59f).contains(&o)
}

/// Subscript digits and letters.
fn is_subscript(c: char) -> bool {
    let o = u32::from(c);
    (0x2080..=0x2089).contains(&o)
        || (0x2090..=0x209c).contains(&o)
        || (0x1d62..=0x1d6a).contains(&o)
        || o == 0x2c7c
}

/// First character of an identifier.
fn is_id_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || is_letterlike(c)
}

/// Later character of an identifier.
fn is_id_rest(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '\'' | '!' | '?')
        || is_letterlike(c)
        || is_subscript(c)
}

/// The word the normalizer writes for the letter `c`, if it renames it.
fn renamed(c: char) -> Option<&'static str> {
    RENAMES.iter().find(|(l, _)| *l == c).map(|(_, w)| *w)
}

/// The ASCII character a subscript is written as, or `c` itself.
fn unsubscripted(c: char) -> char {
    SUBSCRIPTS
        .iter()
        .find(|(s, _)| *s == c)
        .map_or(c, |(_, a)| *a)
}

/// The identifiers of `text` in order, subscripts written as ASCII, and the
/// renamed letters written as their words when `rename` is set. A number
/// swallows the identifier characters that follow it (`2π` is no
/// identifier).
fn lex_with(text: &str, rename: bool) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_id_start(c) {
            let mut j = i + 1;
            while j < chars.len() && is_id_rest(chars[j]) {
                j += 1;
            }
            let mut word = String::with_capacity(j - i);
            for &ch in &chars[i..j] {
                if ch.is_ascii() {
                    word.push(ch);
                } else if let Some(w) = renamed(ch).filter(|_| rename) {
                    word.push_str(w);
                } else {
                    word.push(unsubscripted(ch));
                }
            }
            out.push(word);
            i = j;
        } else if c.is_ascii_digit() {
            let mut j = i + 1;
            while j < chars.len() && is_id_rest(chars[j]) {
                j += 1;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// The identifiers of `text`, as the screen reads them.
fn lex(text: &str) -> Vec<String> {
    lex_with(text, true)
}

/// How often each identifier of a statement occurs, keywords left out.
fn id_bag(text: &str) -> HashMap<String, usize> {
    let mut bag = HashMap::new();
    for word in lex(text) {
        if !KEYWORDS.contains(&word.as_str()) {
            *bag.entry(word).or_insert(0) += 1;
        }
    }
    bag
}

/// How often each identifier occurs in a normalized text; an identifier
/// also counts once for each of its `_`-separated parts.
fn norm_tokens(normalized: &str) -> HashMap<String, usize> {
    let mut toks: HashMap<String, usize> = HashMap::new();
    for word in lex(normalized) {
        if word.contains('_') {
            for part in word.split('_') {
                *toks.entry(part.to_string()).or_insert(0) += 1;
            }
        }
        *toks.entry(word).or_insert(0) += 1;
    }
    toks
}

/// Occurrences of `word` in `toks`.
fn count(toks: &HashMap<String, usize>, word: &str) -> usize {
    toks.get(word).copied().unwrap_or(0)
}

/// Whether every identifier of `bag` occurs in `toks` at least as often.
fn all_kept(bag: &HashMap<String, usize>, toks: &HashMap<String, usize>) -> bool {
    bag.iter().all(|(w, n)| count(toks, w) >= *n)
}

/// `s` without the white space at its start.
fn trim_space(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

/// `s` without its first word (`^\s*\S+`), or `s` when it has none.
fn drop_first_word(s: &str) -> &str {
    let t = trim_space(s);
    if t.is_empty() {
        return s;
    }
    let end = t.find(is_space).unwrap_or(t.len());
    &t[end..]
}

/// `s` without a leading `(priority …)` (`^\s*\(priority[^)]*\)`).
fn drop_priority(s: &str) -> &str {
    let t = trim_space(s);
    match t.strip_prefix("(priority") {
        Some(rest) => match rest.find(')') {
            Some(close) => &rest[close + 1..],
            None => s,
        },
        None => s,
    }
}

/// `s` without a leading instance name: a run of characters other than
/// white space and `()[]{}⦃:` that white space follows
/// (`^\s*[^\s()\[\]{}⦃:]+(?=\s)`).
fn drop_instance_name(s: &str) -> &str {
    let t = trim_space(s);
    let end = t
        .find(|c: char| is_space(c) || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '⦃' | ':'))
        .unwrap_or(t.len());
    if end > 0 && t[end..].starts_with(is_space) {
        &t[end..]
    } else {
        s
    }
}

/// The statement of `decl`: the declaration without its keyword, its name
/// (for an instance: its priority and its name) and a final `:= sorry`.
fn statement_of(decl: &str) -> &str {
    let keyword = decl.split(' ').next().unwrap_or("");
    let stmt = decl.strip_suffix(":= sorry").unwrap_or(decl);
    let stmt = stmt.split_once(' ').map_or("", |(_, rest)| rest);
    match keyword {
        "example" => stmt,
        "instance" => drop_instance_name(drop_priority(stmt)),
        _ => drop_first_word(stmt),
    }
}

/// Character position of the next `by` keyword at or after `from`: not part
/// of a longer identifier and not after a dot (`(?<![\w'.])by(?![\w'])`).
fn find_by(chars: &[char], from: usize) -> Option<usize> {
    (from..chars.len().saturating_sub(1)).find(|&p| {
        chars[p] == 'b'
            && chars[p + 1] == 'y'
            && (p == 0 || !(is_word(chars[p - 1]) || matches!(chars[p - 1], '\'' | '.')))
            && chars.get(p + 2).is_none_or(|&c| !(is_word(c) || c == '\''))
    })
}

/// `text` without its `by` blocks: each runs from `by` to the bracket that
/// closes the bracket it stands in (kept), or to the end of the text.
fn strip_by(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < n {
        let Some(start) = find_by(&chars, i) else {
            out.extend(&chars[i..]);
            break;
        };
        out.extend(&chars[i..start]);
        let mut depth = 0usize;
        let mut j = start + 2;
        while j < n {
            let c = chars[j];
            if OPEN.contains(&c) {
                depth += 1;
            } else if CLOSE.contains(&c) {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            j += 1;
        }
        i = j;
    }
    out
}

/// Whether `lit` occurs in `chars` at `i`.
fn has_at(chars: &[char], i: usize, lit: &str) -> bool {
    lit.chars()
        .enumerate()
        .all(|(k, c)| chars.get(i + k) == Some(&c))
}

/// End of the run of characters from `i` on that satisfy `pred`.
fn run_end(chars: &[char], i: usize, pred: fn(char) -> bool) -> usize {
    let mut j = i;
    while j < chars.len() && pred(chars[j]) {
        j += 1;
    }
    j
}

/// End of `max` or `imax` at `i`.
fn max_at(chars: &[char], i: usize) -> Option<usize> {
    if has_at(chars, i, "max") {
        Some(i + 3)
    } else if has_at(chars, i, "imax") {
        Some(i + 4)
    } else {
        None
    }
}

/// End of the universe level that starts at `i`, after `Type` / `Sort` and
/// white space: `(max …)`, `max u v`, or `u` with an optional `+ 1`.
fn level_at(chars: &[char], i: usize) -> Option<usize> {
    // \(\s*(?:max|imax)[^()]*\)
    if chars.get(i) == Some(&'(') {
        if let Some(p) = max_at(chars, run_end(chars, i + 1, is_space)) {
            let close = run_end(chars, p, |c| c != '(' && c != ')');
            if chars.get(close) == Some(&')') {
                return Some(close + 1);
            }
        }
    }
    // (?:max|imax)\s+\w+\s+\w+
    if let Some(p) = max_at(chars, i) {
        let a = run_end(chars, p, is_space);
        let b = run_end(chars, a, is_word);
        let c = run_end(chars, b, is_space);
        let d = run_end(chars, c, is_word);
        if a > p && b > a && c > b && d > c {
            return Some(d);
        }
    }
    // [a-zA-Z]\w*(?:\s*\+\s*\d+)?
    if chars.get(i).is_some_and(char::is_ascii_alphabetic) {
        let end = run_end(chars, i + 1, is_word);
        let plus = run_end(chars, end, is_space);
        if chars.get(plus) == Some(&'+') {
            let digits = run_end(chars, plus + 1, is_space);
            let last = run_end(chars, digits, is_decimal);
            if last > digits {
                return Some(last);
            }
        }
        return Some(end);
    }
    None
}

/// `text` without its universe levels: `.{…}` is removed, and `Type u`,
/// `Sort (max u v)`, `Type u + 1` ... keep only `Type` / `Sort`.
fn strip_universes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        // \.\{[^{}]*\}
        if chars[i] == '.' && chars.get(i + 1) == Some(&'{') {
            let close = run_end(&chars, i + 2, |c| c != '{' && c != '}');
            if chars.get(close) == Some(&'}') {
                i = close + 1;
                continue;
            }
        }
        // \b(?:Type|Sort)\s+<level>
        if (has_at(&chars, i, "Type") || has_at(&chars, i, "Sort"))
            && (i == 0 || !is_word(chars[i - 1]))
        {
            let level = run_end(&chars, i + 4, is_space);
            if level > i + 4 {
                if let Some(end) = level_at(&chars, level) {
                    out.extend(&chars[i..i + 4]);
                    i = end;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `stmt` split at its first colon outside brackets that is not part of
/// `:=` or `::`: the head (binders) and the rest (from the colon on).
fn head_and_rest(stmt: &str) -> (String, String) {
    let chars: Vec<char> = stmt.chars().collect();
    let mut depth = 0i64;
    for (i, &c) in chars.iter().enumerate() {
        if OPEN.contains(&c) {
            depth += 1;
        } else if CLOSE.contains(&c) {
            depth -= 1;
        } else if c == ':'
            && depth == 0
            && chars.get(i + 1) != Some(&'=')
            && chars.get(i + 1) != Some(&':')
            && (i == 0 || chars[i - 1] != ':')
        {
            return (chars[..i].iter().collect(), chars[i..].iter().collect());
        }
    }
    (stmt.to_string(), String::new())
}

/// `head` without its instance binders `[…]`.
fn strip_inst(head: &str) -> String {
    let mut out = String::with_capacity(head.len());
    let mut depth = 0i64;
    let mut skip = 0usize;
    for c in head.chars() {
        if c == '[' && depth == 0 {
            skip += 1;
        }
        if OPEN.contains(&c) {
            depth += 1;
        }
        if skip == 0 {
            out.push(c);
        }
        if CLOSE.contains(&c) {
            depth -= 1;
            if c == ']' && depth == 0 && skip > 0 {
                skip -= 1;
            }
        }
    }
    out
}

/// What the screen found for one parsed declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Survival {
    /// Every identifier of the statement occurs in the normalized text.
    Complete,
    /// Only universe levels are missing (declared).
    UniverseOnly,
    /// Only parts of head instance binders are missing (declared).
    InstanceOnly,
    /// These identifiers of the statement do not occur at all, sorted.
    Gone(Vec<String>),
    /// No identifier is gone, but these occur fewer times than in the
    /// statement, sorted.
    Fewer(Vec<String>),
}

impl Survival {
    /// The lost identifiers as the dump writes them: separated by spaces,
    /// each of [`Survival::Fewer`] marked `~`. Empty when nothing is lost.
    pub(super) fn lost(&self) -> String {
        match self {
            Survival::Gone(words) => words.join(" "),
            Survival::Fewer(words) => words
                .iter()
                .map(|w| format!("~{w}"))
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        }
    }
}

/// Screen one declaration that parsed: `decl` is its one-line Lean text,
/// `normalized` the text the normalizer made of it.
pub(super) fn screen(decl: &str, normalized: &str) -> Survival {
    let mut stmt = strip_by(statement_of(decl));
    for part in &NOTATION_PARTS {
        stmt = part.apply(stmt);
    }
    let toks = norm_tokens(normalized);
    if all_kept(&id_bag(&stmt), &toks) {
        return Survival::Complete;
    }
    // Universe levels and head instance binders are dropped by design: take
    // them out of the statement, and out of what is asked of the normalized
    // text.
    let no_univ = strip_universes(&stmt);
    if all_kept(&id_bag(&no_univ), &toks) {
        return Survival::UniverseOnly;
    }
    let (head, rest) = head_and_rest(&no_univ);
    let bag = id_bag(&(strip_inst(&head) + &rest));
    let mut gone: Vec<String> = Vec::new();
    let mut fewer: Vec<String> = Vec::new();
    for (word, n) in bag {
        match count(&toks, &word) {
            0 => gone.push(word),
            k if k < n => fewer.push(word),
            _ => {}
        }
    }
    gone.sort();
    fewer.sort();
    if !gone.is_empty() {
        Survival::Gone(gone)
    } else if !fewer.is_empty() {
        Survival::Fewer(fewer)
    } else {
        Survival::InstanceOnly
    }
}

/// A parsed declaration that lost an identifier.
#[derive(Debug, Clone)]
pub(super) struct LostDecl {
    /// The lost identifiers; see [`Survival::lost`].
    pub(super) lost: String,
    /// The declaration as extracted from the Lean 4 source.
    pub(super) decl: String,
    /// The declaration after normalization.
    pub(super) normalized: String,
}

/// Counts of the screen over a set of parsed declarations.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct SurvivalStats {
    /// Parsed declarations screened.
    pub(super) checked: usize,
    /// Declarations with an identifier gone.
    pub(super) gone: usize,
    /// Declarations with an identifier occurring fewer times, none gone.
    pub(super) fewer: usize,
    /// Declarations that lost only universe levels (declared).
    pub(super) universe_only: usize,
    /// Declarations that lost only parts of head instance binders (declared).
    pub(super) instance_only: usize,
}

impl SurvivalStats {
    /// Add `other` to `self`.
    pub(super) fn add(&mut self, other: &SurvivalStats) {
        self.checked += other.checked;
        self.gone += other.gone;
        self.fewer += other.fewer;
        self.universe_only += other.universe_only;
        self.instance_only += other.instance_only;
    }

    /// Declarations whose statement kept every identifier.
    pub(super) fn complete(&self) -> usize {
        self.checked - self.gone - self.fewer - self.universe_only - self.instance_only
    }
}

/// The screen's result for the parsed declarations of one file.
#[derive(Debug, Clone, Default)]
pub(super) struct SurvivalReport {
    /// The counts.
    pub(super) stats: SurvivalStats,
    /// The declarations with an identifier gone or occurring fewer times, in
    /// the order of the file.
    pub(super) lost: Vec<LostDecl>,
}

impl SurvivalReport {
    /// Screen one parsed declaration and count it.
    pub(super) fn record(&mut self, decl: &str, normalized: &str) {
        self.stats.checked += 1;
        let survival = screen(decl, normalized);
        match &survival {
            Survival::Complete => return,
            Survival::UniverseOnly => self.stats.universe_only += 1,
            Survival::InstanceOnly => self.stats.instance_only += 1,
            Survival::Gone(_) => self.stats.gone += 1,
            Survival::Fewer(_) => self.stats.fewer += 1,
        }
        if matches!(survival, Survival::Gone(_) | Survival::Fewer(_)) {
            self.lost.push(LostDecl {
                lost: survival.lost(),
                decl: decl.to_string(),
                normalized: normalized.to_string(),
            });
        }
    }
}

/// Sum of the screen's counts in `reports`.
pub(super) fn survival_stats(reports: &[FileReport]) -> SurvivalStats {
    let mut stats = SurvivalStats::default();
    for report in reports {
        stats.add(&report.survival.stats);
    }
    stats
}

/// Render every declaration of `reports` that lost an identifier as
/// tab-separated lines `file`, `lost`, `decl`, `normalized`.
pub(super) fn lost_tsv(reports: &[FileReport]) -> String {
    let mut out = String::from("file\tlost\tdecl\tnormalized\n");
    for report in reports {
        for row in &report.survival.lost {
            // Writing to a String cannot fail.
            let _ = writeln!(
                out,
                "{}\t{}\t{}\t{}",
                escape_field(&report.file),
                row.lost,
                escape_field(&row.decl),
                escape_field(&row.normalized),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::super::normalize::normalize_lean4_to_oxilean;
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn an_operand_that_disappears_is_gone() {
        // `∑ i ∈ s, f i` lost its range `s`.
        assert_eq!(
            screen(
                "theorem sum_le (f : ι → ℕ) : ∑ i ∈ s, f i ≤ ∑ i, f i := sorry",
                "theorem sum_le (f : ι -> Nat) : LE (BigSum (fun i -> f i)) (BigSum (fun i -> f i)) := sorry",
            ),
            Survival::Gone(words(&["s"]))
        );
        // The body of a definition is part of what is checked.
        let survival = screen(
            "def finZero (n : ℕ) : Fin (n + 1) := ⟨0, Nat.succ_pos n⟩",
            "def finZero (n : Nat) : Fin (n + 1) := (0, sorry)",
        );
        assert_eq!(survival, Survival::Gone(words(&["succ_pos"])));
        assert_eq!(survival.lost(), "succ_pos");
    }

    #[test]
    fn an_operand_that_survives_only_in_its_binder_occurs_fewer_times() {
        // `∀ x ∈ s, p x` became `∀ (x : _), p x`: `s` is still in the binder.
        let survival = screen(
            "theorem forall_mem_iff (s : Set α) : (∀ x ∈ s, p x) ↔ s ⊆ {x | p x} := sorry",
            "theorem forall_mem_iff (s : Set α) : Iff (forall (x : _), p x) (Subset s (setOf (fun x -> p x))) := sorry",
        );
        assert_eq!(survival, Survival::Fewer(words(&["s"])));
        assert_eq!(survival.lost(), "~s");
    }

    #[test]
    fn universe_levels_are_declared() {
        assert_eq!(
            screen(
                "theorem lift_id (α : Type u) : ULift.{v} α ≃ α := sorry",
                "theorem lift_id (α : Type) : Equiv (ULift α) α := sorry",
            ),
            Survival::UniverseOnly
        );
        assert_eq!(
            screen(
                "theorem x (α : Sort (max u v)) (β : Type max u v) (γ : Type u + 1) : f.{u} α := sorry",
                "theorem x (α : Sort) (β : Type) (γ : Type) : f α := sorry",
            ),
            Survival::UniverseOnly
        );
        // `Type max u` is no level: `max` is read as the level and `u` stays.
        assert_eq!(
            screen(
                "theorem x (β : Type max u) : f β := sorry",
                "theorem x (β : Type) : f β := sorry",
            ),
            Survival::Gone(words(&["u"]))
        );
    }

    #[test]
    fn universe_levels_are_cut_like_the_prototype() {
        assert_eq!(
            strip_universes(
                "Type u + 𝟙 Sort u+2 .{u, v} .{a{b}} Type max u v w MyType u Type  (imax u v) Type (u)"
            ),
            "Type Sort  .{a{b}} Type w MyType u Type Type (u)"
        );
    }

    #[test]
    fn head_instance_binders_are_declared() {
        assert_eq!(
            screen(
                "theorem card_le [inst : Fintype α] (s : Finset α) : s.card ≤ Fintype.card α := sorry",
                "theorem card_le (s : Finset α) : LE (s.card) (Fintype.card α) := sorry",
            ),
            Survival::InstanceOnly
        );
        assert_eq!(
            strip_inst("[Ring R] {x : R} [inst : Module R M] (h : [a] = l)"),
            " {x : R}  (h : [a] = l)"
        );
        assert_eq!(strip_inst("] [A [B]] x"), "] [A ] x");
    }

    #[test]
    fn the_head_ends_at_the_first_colon_outside_brackets() {
        let split = |s: &str| head_and_rest(s);
        assert_eq!(
            split("{a : α} (h : a ∈ s) : a = a := x"),
            (
                "{a : α} (h : a ∈ s) ".to_string(),
                ": a = a := x".to_string()
            )
        );
        assert_eq!(split(": T"), (String::new(), ": T".to_string()));
        assert_eq!(
            split("x :: y : T"),
            ("x :: y ".to_string(), ": T".to_string())
        );
    }

    #[test]
    fn proofs_are_not_checked() {
        assert_eq!(
            screen(
                "def finZero (n : ℕ) : Fin (n + 1) := ⟨0, by omega⟩",
                "def finZero (n : Nat) : Fin (n + 1) := (0, sorry)",
            ),
            Survival::Complete
        );
        assert_eq!(
            strip_by("f (by simp) (g by rfl) ⟨a, by omega⟩ x.by nearby by"),
            "f () (g ) ⟨a, ⟩ x.by nearby "
        );
    }

    #[test]
    fn renamed_letters_and_subscripts_are_read_as_words() {
        assert_eq!(
            screen(
                "theorem norm_smul_le (c : 𝕜) (x : E) : ‖c • x‖ ≤ ‖c‖ * ‖x‖ := sorry",
                "theorem norm_smul_le (c : K_field) (x : E) : LE (norm (SMul c x)) (HMul (norm c) (norm x)) := sorry",
            ),
            Survival::Complete
        );
        assert_eq!(
            screen(
                "theorem dist_triangle (x₁ x₂ x₃ : α) : dist x₁ x₃ ≤ dist x₁ x₂ + dist x₂ x₃ := sorry",
                "theorem dist_triangle (x1 x2 x3 : α) : LE (dist x1 x3) (dist x1 x2 + dist x2 x3) := sorry",
            ),
            Survival::Complete
        );
        assert_eq!(
            lex("x₁ 2π 𝕜 K_field α' a.b₂ ᵢx ℕ λ Γᵢ"),
            words(&["x1", "K_field", "K_field", "α'", "a", "b2", "x", "Gammai"])
        );
        let toks = norm_tokens("K_field a__b");
        assert_eq!(count(&toks, "K"), 1);
        assert_eq!(count(&toks, "field"), 1);
        assert_eq!(count(&toks, "K_field"), 1);
        assert_eq!(count(&toks, "b"), 1);
    }

    #[test]
    fn notation_parts_are_not_operands() {
        assert_eq!(
            screen(
                "theorem eval_zero (p : R[X]) : p.eval 0 = p.coeff 0 := sorry",
                "theorem eval_zero (p : Polynomial R) : p.eval 0 = p.coeff 0 := sorry",
            ),
            Survival::Complete
        );
        assert_eq!(
            screen(
                "theorem modEq_iff {a b n : ℤ} : a ≡ b [ZMOD n] ↔ n ∣ b - a := sorry",
                "theorem modEq_iff {a b n : Int} : Iff (Int.ModEq n a b) (Dvd n (b - a)) := sorry",
            ),
            Survival::Complete
        );
        let blank = |s: &str| {
            NOTATION_PARTS
                .iter()
                .fold(s.to_string(), |acc, part| part.apply(acc))
        };
        assert_eq!(
            blank("[ZMODx n] [MOD n] f =O[l] g Q(√2) xQ(a) _root_.f a_root_.g ℤ_[p]"),
            "[ZMODx n] [ n] f =[l] g (√2) xQ(a) f a_root_.g ℤ[p]"
        );
    }

    #[test]
    fn the_name_of_a_declaration_or_an_instance_is_not_checked() {
        assert_eq!(
            screen(
                "theorem Foo.bar_baz (n : ℕ) : n = n := sorry",
                "theorem Foo_bar_baz (n : Nat) : n = n := sorry",
            ),
            Survival::Complete
        );
        assert_eq!(
            screen(
                "instance (priority := 100) instNonempty [Inhabited α] : Nonempty α := sorry",
                "instance [Inhabited α] : Nonempty α := sorry",
            ),
            Survival::Complete
        );
        assert_eq!(
            statement_of("instance (priority := low) foo : Bar := sorry"),
            " : Bar "
        );
        assert_eq!(statement_of("instance : Bar := sorry"), ": Bar ");
        assert_eq!(
            statement_of("instance [Foo α] : Bar := sorry"),
            "[Foo α] : Bar "
        );
    }

    #[test]
    fn the_report_counts_and_keeps_only_what_lost_something() {
        let mut report = SurvivalReport::default();
        report.record(
            "theorem a (n : ℕ) : n = n := sorry",
            "theorem a (n : Nat) : n = n := sorry",
        );
        report.record(
            "theorem b (α : Type u) : Nonempty α := sorry",
            "theorem b (α : Type) : Nonempty α := sorry",
        );
        report.record("theorem c : f x = y := sorry", "theorem c : f x := sorry");
        assert_eq!(report.stats.checked, 3);
        assert_eq!(report.stats.universe_only, 1);
        assert_eq!(report.stats.gone, 1);
        assert_eq!(report.stats.complete(), 1);
        assert_eq!(report.lost.len(), 1);
        assert_eq!(report.lost[0].lost, "y");
        let file = FileReport {
            file: "Mathlib/A.lean".to_string(),
            survival: report,
            ..FileReport::default()
        };
        assert_eq!(
            lost_tsv(&[file]),
            "file\tlost\tdecl\tnormalized\nMathlib/A.lean\ty\ttheorem c : f x = y := sorry\ttheorem c : f x := sorry\n"
        );
    }

    /// A small declaration with `letter` where the normalizer meets it, and
    /// the identifier the normalized text must then hold.
    fn rename_probe(letter: char, word: &str) -> (String, String) {
        if is_subscript(letter) {
            (
                format!("theorem t (x{letter} : Nat) : x{letter} = x{letter} := sorry"),
                format!("x{word}"),
            )
        } else {
            (
                format!("theorem t (x : {letter}) : x = x := sorry"),
                word.to_string(),
            )
        }
    }

    #[test]
    fn renames_match_the_normalizer() {
        for (letter, word) in RENAMES {
            let (decl, expected) = rename_probe(letter, word);
            let normalized = normalize_lean4_to_oxilean(&decl);
            assert!(
                !normalized.contains(letter),
                "the normalizer keeps `{letter}`\n  lean: {decl}\n  norm: {normalized}"
            );
            assert!(
                lex_with(&normalized, false).contains(&expected),
                "the normalizer does not write `{letter}` as `{word}`\n  lean: {decl}\n  norm: {normalized}"
            );
        }
    }

    /// The directory of the harness sources.
    fn harness_dir() -> Option<PathBuf> {
        let dir = Path::new(file!()).parent()?.to_path_buf();
        if dir.is_dir() {
            return Some(dir);
        }
        let from_manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join(&dir);
        from_manifest.is_dir().then_some(from_manifest)
    }

    /// The `(letter, word)` of every `.replace('<letter>', "<word>")` call in
    /// `src`; `<letter>` may be written `\u{…}`.
    fn replace_calls(src: &str) -> Vec<(char, String)> {
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(pos) = rest.find(".replace(") {
            rest = &rest[pos + ".replace(".len()..];
            let call = trim_space(rest);
            let Some(lit) = call.strip_prefix('\'') else {
                continue;
            };
            let (letter, after) = if let Some(esc) = lit.strip_prefix("\\u{") {
                let Some(close) = esc.find('}') else { continue };
                let Some(c) = u32::from_str_radix(&esc[..close], 16)
                    .ok()
                    .and_then(char::from_u32)
                else {
                    continue;
                };
                (c, &esc[close + 1..])
            } else {
                let mut chars = lit.chars();
                match chars.next() {
                    Some(c) if c != '\'' && c != '\\' => (c, chars.as_str()),
                    _ => continue,
                }
            };
            let Some(after) = after.strip_prefix('\'') else {
                continue;
            };
            let Some(after) = trim_space(after).strip_prefix(',') else {
                continue;
            };
            let Some(word) = trim_space(after).strip_prefix('"') else {
                continue;
            };
            let Some(end) = word.find('"') else { continue };
            if !trim_space(&word[end + 1..]).starts_with(')') {
                continue;
            }
            out.push((letter, word[..end].trim().to_string()));
        }
        out
    }

    /// Whether `word` is a plain ASCII identifier.
    fn is_ascii_ident(word: &str) -> bool {
        let mut chars = word.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    #[test]
    fn no_rename_of_the_normalizer_is_missing() {
        let dir = harness_dir().unwrap_or_else(|| panic!("cannot find the harness sources"));
        let mut found: Vec<(char, String)> = Vec::new();
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("normalize") && name.ends_with(".rs")) {
                continue;
            }
            let src = std::fs::read_to_string(entry.path())
                .unwrap_or_else(|e| panic!("cannot read {name}: {e}"));
            for (letter, word) in replace_calls(&src) {
                if (is_letterlike(letter) || is_subscript(letter)) && is_ascii_ident(&word) {
                    found.push((letter, word));
                }
            }
        }
        found.sort();
        found.dedup();
        let mut table: Vec<(char, String)> = RENAMES
            .iter()
            .map(|(l, w)| (*l, (*w).to_string()))
            .collect();
        table.sort();
        assert_eq!(
            found, table,
            "RENAMES differs from the normalizer's renames"
        );
    }
}
