//! Lean 4 → OxiLean normalization passes.
//!
//! Term syntax inside statements: pattern lambdas, nested `if`, `calc`,
//! `show … by`, `do` blocks, `return`, `==`, keyword-named fields.

/// Keywords of the OxiLean lexer (`lexer/types.rs`); such words cannot be identifiers.
const LEXER_KEYWORDS: &[&str] = &[
    "axiom",
    "definition",
    "def",
    "theorem",
    "lemma",
    "opaque",
    "inductive",
    "structure",
    "class",
    "instance",
    "namespace",
    "section",
    "variable",
    "variables",
    "parameter",
    "parameters",
    "constant",
    "constants",
    "end",
    "import",
    "export",
    "open",
    "attribute",
    "return",
    "fun",
    "forall",
    "let",
    "in",
    "if",
    "then",
    "else",
    "match",
    "with",
    "do",
    "have",
    "suffices",
    "show",
    "where",
    "from",
    "by",
    "exists",
];

/// True when `word` is lexed as a keyword by OxiLean (e.g. `end`, `structure`).
pub(super) fn is_lexer_keyword(word: &str) -> bool {
    LEXER_KEYWORDS.contains(&word)
}

/// True for characters that can occur inside an identifier.
fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// True when the word `word` starts at char index `i` of `chars` on identifier boundaries.
fn word_at(chars: &[char], i: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    if i + w.len() > chars.len() || chars[i..i + w.len()] != w[..] {
        return false;
    }
    let before_ok = i == 0 || !is_ident_char(chars[i - 1]);
    let after_ok = i + w.len() == chars.len() || !is_ident_char(chars[i + w.len()]);
    before_ok && after_ok
}

/// Index just past the bracket group opening at `open_idx` (`(`/`[`/`{`), if it closes.
fn group_end(chars: &[char], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut j = open_idx;
    while j < chars.len() {
        match chars[j] {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(j + 1);
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

/// True when `inner` has the shape of a binder group: `names` or `names : type`.
fn is_binder_group_body(inner: &str) -> bool {
    let names = match inner.find(':') {
        Some(p) if !inner[p..].starts_with(":=") => &inner[..p],
        Some(_) => return false,
        None => inner,
    };
    let names = names.trim();
    !names.is_empty()
        && names
            .split_whitespace()
            .all(|n| n.chars().all(is_ident_char))
}

/// Implicit binder groups in a quantifier binder list become explicit groups:
/// `∀ (n) {l₁ l₂}, P` → `∀ (n) (l₁ l₂), P` (before set-literal passes read `{…}` as a set).
///
/// Only brace groups that follow the quantifier or another bracket group are
/// rewritten, so `∀ x ∈ {a}, P` keeps its set literal.
pub(super) fn normalize_quantifier_brace_binders(src: &str) -> String {
    if !src.contains('{') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out: Vec<char> = Vec::with_capacity(len);
    let mut i = 0;
    while i < len {
        let kw_len = if chars[i] == '\u{2200}' || chars[i] == '\u{2203}' {
            1
        } else if word_at(&chars, i, "forall") || word_at(&chars, i, "exists") {
            6
        } else {
            0
        };
        if kw_len == 0 {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        out.extend_from_slice(&chars[i..i + kw_len]);
        i += kw_len;
        // Walk the binder list: bracket groups only.
        loop {
            let mut k = i;
            while k < len && chars[k] == ' ' {
                k += 1;
            }
            if k >= len || !matches!(chars[k], '(' | '[' | '{') {
                break;
            }
            let Some(end) = group_end(&chars, k) else {
                break;
            };
            out.extend_from_slice(&chars[i..k]);
            let inner: String = chars[k + 1..end - 1].iter().collect();
            if chars[k] == '{' && is_binder_group_body(&inner) {
                out.push('(');
                out.extend(inner.chars());
                out.push(')');
            } else {
                out.extend_from_slice(&chars[k..end]);
            }
            i = end;
        }
    }
    out.into_iter().collect()
}

/// Boolean equality `a == b` (`BEq`) becomes the word operator `a BEq b`.
pub(super) fn normalize_beq_operator(src: &str) -> String {
    if !src.contains("==") {
        return src.to_string();
    }
    src.replace(" == ", " BEq ")
}

/// `return e` in term position is `pure e`: `(return a : Part α)` → `(pure a : Part α)`.
pub(super) fn normalize_return_term(src: &str) -> String {
    if !src.contains("return") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        if word_at(&chars, i, "return") && chars.get(i + 6) == Some(&' ') {
            out.push_str("pure");
            i += 6;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Term-level scoping directive `open scoped Classical in t` → `t`
/// (the directive only changes instance resolution; the term is kept whole).
pub(super) fn strip_term_open_in(src: &str) -> String {
    if !src.contains("open ") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if word_at(&chars, i, "open") && i > 0 {
            // `open [scoped] Name+ in `
            let mut k = i + 4;
            let mut names = 0usize;
            loop {
                while k < len && chars[k] == ' ' {
                    k += 1;
                }
                if word_at(&chars, k, "in") {
                    break;
                }
                let start = k;
                while k < len && (is_ident_char(chars[k]) || chars[k] == '.') {
                    k += 1;
                }
                if k == start {
                    names = 0;
                    break;
                }
                let word: String = chars[start..k].iter().collect();
                if word != "scoped" {
                    names += 1;
                }
            }
            if names > 0 && word_at(&chars, k, "in") {
                i = k + 2;
                while i < len && chars[i] == ' ' {
                    i += 1;
                }
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `show T by tac` → `show T from (by tac)`; OxiLean's `show` needs `from`,
/// and the parenthesized tactic proof is then handled like any inline `(by …)`.
pub(super) fn normalize_show_by_term(src: &str) -> String {
    let parenthesized = parenthesize_leading_argument(src);
    let src = parenthesized.as_str();
    if !src.contains("show ") || !src.contains(" by ") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if !word_at(&chars, i, "show") {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // Find ` by ` at the same depth, before the enclosing group closes.
        let mut depth = 0usize;
        let mut k = i + 4;
        let mut by_pos = None;
        while k < len {
            match chars[k] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => break,
                ':' if depth == 0 && chars.get(k + 1) == Some(&'=') => break,
                _ if depth == 0 && word_at(&chars, k, "from") => break,
                _ if depth == 0 && word_at(&chars, k, "by") => {
                    by_pos = Some(k);
                    break;
                }
                _ => {}
            }
            k += 1;
        }
        let Some(by_idx) = by_pos else {
            out.extend(&chars[i..i + 4]);
            i += 4;
            continue;
        };
        // The tactic block runs to the end of the enclosing group.
        let mut depth = 0usize;
        let mut e = by_idx;
        while e < len {
            match chars[e] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => break,
                ':' if depth == 0 && chars.get(e + 1) == Some(&'=') => break,
                _ => {}
            }
            e += 1;
        }
        out.extend(&chars[i..by_idx]);
        out.push_str("from (");
        let tactic: String = chars[by_idx..e].iter().collect();
        out.push_str(tactic.trim_end());
        out.push(')');
        if e < len && chars[e - 1] == ' ' {
            out.push(' ');
        }
        i = e;
    }
    out
}

/// The leading forms (at Lean's `lead` precedence) that the normalizer's
/// rewrites leave in argument position.
const LEADING_WORDS: [&str; 3] = ["show", "forall", "\u{2200}"];

/// `f x show T from e` → `f x (show T from e)`, `B AlgHom ∀ i, A i` →
/// `B AlgHom (∀ i, A i)`: a `show` or `∀` written right after a term
/// (where the normalizer dropped the `<|` before it, or turned an infix
/// operator into a name) is an argument. Lean's leading forms at `lead`
/// precedence are not application arguments without parentheses, and
/// neither are they for the parser. The term runs to the end of its
/// enclosing group.
fn parenthesize_leading_argument(src: &str) -> String {
    if !LEADING_WORDS.iter().any(|w| src.contains(w)) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len() + 8);
    let mut i = 0;
    while i < len {
        let word = LEADING_WORDS.iter().find(|w| word_at(&chars, i, w));
        let Some(word) = word.filter(|_| after_a_term(&chars, i)) else {
            out.push(chars[i]);
            i += 1;
            continue;
        };
        let mut depth = 0usize;
        let mut e = i + word.chars().count();
        // a top-level comma after `∀ x` (or a nested `∀ y`, `∃ y`)
        // separates its binders from its body
        let mut binder_commas = usize::from(*word != "show");
        while e < len {
            match chars[e] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 && binder_commas > 0 => binder_commas -= 1,
                ',' if depth == 0 => break,
                _ if depth == 0
                    && ["forall", "\u{2200}", "exists", "\u{2203}"]
                        .iter()
                        .any(|w| word_at(&chars, e, w)) =>
                {
                    binder_commas += 1;
                }
                ':' if depth == 0 && chars.get(e + 1) == Some(&'=') => break,
                _ => {}
            }
            e += 1;
        }
        let term: String = chars[i..e].iter().collect();
        // `( show`, not `(show`: `normalize_show_sorry_in_parens` replaces a
        // whole `(show … sorry)` group by `sorry`, which would drop the
        // operands of the stated type
        out.push_str(if *word == "show" { "( " } else { "(" });
        // a nested one (`f "x" ∀ x, g "y" ∀ y, p`) is an argument as well
        out.push_str(&parenthesize_leading_argument(term.trim_end()));
        out.push(')');
        if term.ends_with(' ') {
            out.push(' ');
        }
        i = e;
    }
    out
}

/// Whether the text before char index `i` ends with a term (an identifier
/// that is not a keyword, or a closing bracket), skipping spaces.
fn after_a_term(chars: &[char], i: usize) -> bool {
    let mut k = i;
    while k > 0 && chars[k - 1] == ' ' {
        k -= 1;
    }
    if k == 0 {
        return false;
    }
    let last = chars[k - 1];
    if matches!(last, ')' | ']' | '}') {
        return true;
    }
    if last == '"' {
        // a string literal ends here when an odd number of unescaped
        // quotes comes before this one (`NamedBinder "x" ∀ x, …`)
        return closes_string(&chars[..k - 1]);
    }
    if !is_ident_char(last) {
        return false;
    }
    let mut start = k;
    while start > 0 && (is_ident_char(chars[start - 1]) || chars[start - 1] == '.') {
        start -= 1;
    }
    let word: String = chars[start..k].iter().collect();
    !is_lexer_keyword(&word) && !matches!(word.as_str(), "by" | "from" | "then" | "else" | "do")
}

/// Whether a `"` written right after `before` closes a string literal: an
/// odd number of unescaped quotes precedes it.
fn closes_string(before: &[char]) -> bool {
    let mut open = false;
    let mut escaped = false;
    for &c in before {
        if escaped {
            escaped = false;
        } else if open && c == '\\' {
            escaped = true;
        } else if c == '"' {
            open = !open;
        }
    }
    open
}

/// Fresh lambda binder that replaces a destructured tuple argument.
const TUPLE_ARG: &str = "tuple_arg";

/// Parse a tuple pattern `((a, f), w)` into `(name, projection path)` pairs;
/// `None` unless every leaf is an identifier or `_`.
fn parse_tuple_pattern(
    pat: &str,
    path: &mut Vec<&'static str>,
    out: &mut Vec<(String, Vec<&'static str>)>,
) -> Option<()> {
    let pat = pat.trim();
    if let Some(inner) = pat.strip_prefix('(').and_then(|p| p.strip_suffix(')')) {
        let parts = split_top_level_commas(inner)?;
        if parts.len() < 2 {
            return None;
        }
        let last = parts.len() - 1;
        for (k, part) in parts.iter().enumerate() {
            let depth_before = path.len();
            path.extend(std::iter::repeat_n("snd", k));
            if k < last {
                path.push("fst");
            }
            parse_tuple_pattern(part, path, out)?;
            path.truncate(depth_before);
        }
        return Some(());
    }
    if pat.is_empty() || !pat.chars().all(is_ident_char) {
        return None;
    }
    if pat != "_" {
        out.push((pat.to_string(), path.clone()));
    }
    Some(())
}

/// Split `s` at commas outside brackets; `None` if the brackets are unbalanced.
fn split_top_level_commas(s: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    parts.push(cur);
    Some(parts)
}

/// `tuple_arg` with the projections of `path` applied: `[snd, fst]` → `(Prod.fst (Prod.snd tuple_arg))`.
fn projection_expr(path: &[&str]) -> String {
    path.iter()
        .fold(TUPLE_ARG.to_string(), |e, p| format!("(Prod.{p} {e})"))
}

/// Replace whole-word occurrences of pattern variables (not field names after `.`).
fn substitute_pattern_vars(body: &str, vars: &[(String, Vec<&'static str>)]) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut out = String::with_capacity(body.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        if is_ident_char(chars[i]) && (i == 0 || !is_ident_char(chars[i - 1])) {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let is_field = start > 0 && chars[start - 1] == '.';
            match vars.iter().find(|(name, _)| *name == word) {
                Some((_, path)) if !is_field => out.push_str(&projection_expr(path)),
                _ => out.push_str(&word),
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Nested tuple-pattern lambda → projections of one argument:
/// `fun ((a, f), w) ↦ (a, f w)` → `fun tuple_arg -> ((Prod.fst (Prod.fst tuple_arg)), …)`.
///
/// Runs while `(…)` still means a tuple (before `⟨…⟩` is rewritten to `(…)`); a
/// flat `fun (a, b)` already parses as two binders and is left alone, and bodies
/// that bind names of their own are left alone to avoid capture.
pub(super) fn normalize_nested_tuple_lambda(src: &str) -> String {
    if !src.contains("fun ((") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len() + 64);
    let mut i = 0;
    while i < len {
        if !(word_at(&chars, i, "fun")
            && chars.get(i + 4) == Some(&'(')
            && chars.get(i + 5) == Some(&'('))
        {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let rewritten = group_end(&chars, i + 4).and_then(|pat_end| {
            let pattern: String = chars[i + 4..pat_end].iter().collect();
            let mut vars = Vec::new();
            parse_tuple_pattern(&pattern, &mut Vec::new(), &mut vars)?;
            let mut k = pat_end;
            while k < len && chars[k] == ' ' {
                k += 1;
            }
            let arrow_len =
                if chars[k..].starts_with(&['=', '>']) || chars[k..].starts_with(&['-', '>']) {
                    2
                } else {
                    return None;
                };
            let body_start = k + arrow_len;
            let mut depth = 0usize;
            let mut e = body_start;
            while e < len {
                match chars[e] {
                    '(' | '[' | '{' | '\u{27E8}' => depth += 1,
                    ')' | ']' | '}' | '\u{27E9}' if depth == 0 => break,
                    ')' | ']' | '}' | '\u{27E9}' => depth -= 1,
                    ':' if depth == 0 && chars.get(e + 1) == Some(&'=') => break,
                    _ => {}
                }
                e += 1;
            }
            let body: String = chars[body_start..e].iter().collect();
            let binds_names = (body_start..e).any(|b| {
                matches!(chars[b], '\u{3bb}' | '\u{2200}' | '\u{2203}')
                    || ["fun", "forall", "exists", "let", "match"]
                        .iter()
                        .any(|kw| word_at(&chars, b, kw))
            });
            if binds_names {
                return None;
            }
            let new_body = substitute_pattern_vars(&body, &vars);
            Some((format!("fun {TUPLE_ARG} -> {}", new_body.trim_start()), e))
        });
        match rewritten {
            Some((text, end)) => {
                out.push_str(&text);
                i = end;
            }
            None => {
                out.push_str("fun");
                i += 3;
            }
        }
    }
    out
}

/// Operand of a generated `(ite c t e)`, parenthesized unless it is one token or
/// one bracket group: `if x = 0 then 1 else f y` → `(ite (x = 0) 1 (f y))`.
pub(super) fn ite_operand(part: &str) -> String {
    let part = part.trim();
    let chars: Vec<char> = part.chars().collect();
    let single_group =
        matches!(chars.first(), Some('(' | '[' | '{')) && group_end(&chars, 0) == Some(chars.len());
    let prefix_operator = part.starts_with(['-', '!']);
    if single_group || (!part.contains(char::is_whitespace) && !prefix_operator) {
        part.to_string()
    } else {
        format!("({part})")
    }
}

/// Field access named by a keyword gets a `_` suffix, on identifier boundaries only:
/// `(simpleGraphOfStructure V).structure` → `….structure_` (`.structureSheaf` is kept).
pub(super) fn rename_keyword_field(src: &str, keyword: &str) -> String {
    let pattern = format!(".{keyword}");
    if !src.contains(&pattern) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() + 4);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '.' && word_at(&chars, i + 1, keyword) {
            out.push_str(&pattern);
            out.push('_');
            i += pattern.chars().count();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}
