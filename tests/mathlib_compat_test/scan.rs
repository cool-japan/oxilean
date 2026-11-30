//! Bracket-aware scanning of one-line Lean 4 text.
//!
//! "Top level" means outside every bracket pair — `()`, `[]`, `{}`, `⟨⟩`,
//! `⦃⦄`, `⟦⟧`, `⟪⟫`, `⦋⦌`, `⁅⁆` — and outside string literals, character
//! literals and `«…»` names.
//!
//! `⌊ ⌋` and `⌈ ⌉` are not in the list: Mathlib also uses each of them alone
//! as an infix operator (`x ⌊ d`, the contraction of a Clifford algebra).

/// Opening brackets, each at the index of its closing bracket in [`CLOSERS`].
const OPENERS: [char; 9] = [
    '(', '[', '{', '\u{27E8}', '\u{2983}', '\u{27E6}', '\u{27EA}', '\u{298B}', '\u{2045}',
];

/// Closing brackets.
const CLOSERS: [char; 9] = [
    ')', ']', '}', '\u{27E9}', '\u{2984}', '\u{27E7}', '\u{27EB}', '\u{298C}', '\u{2046}',
];

/// Whether `c` opens a bracket pair.
pub(super) fn is_opener(c: char) -> bool {
    OPENERS.contains(&c)
}

/// Whether `c` closes a bracket pair.
pub(super) fn is_closer(c: char) -> bool {
    CLOSERS.contains(&c)
}

/// Whether `c` may be part of an identifier.
pub(super) fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?')
}

/// Byte index of the first top-level character for which `hit` returns
/// `true`. `hit` gets the byte index and the character.
pub(super) fn find_top_level(
    text: &str,
    mut hit: impl FnMut(usize, char) -> bool,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut previous = ' ';
    let mut chars = text.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        match c {
            '"' => {
                let mut escaped = false;
                for (_, d) in chars.by_ref() {
                    if escaped {
                        escaped = false;
                    } else if d == '\\' {
                        escaped = true;
                    } else if d == '"' {
                        break;
                    }
                }
            }
            '\u{AB}' => {
                for (_, d) in chars.by_ref() {
                    if d == '\u{BB}' {
                        break;
                    }
                }
            }
            // A character literal; after an identifier character the quote
            // is a prime that belongs to the identifier.
            '\'' if !is_ident_char(previous) => {
                let rest = &text[index + 1..];
                let mut body = rest.chars();
                let literal_len = match (body.next(), body.next(), body.next()) {
                    (Some('\\'), Some(_), Some('\'')) => 3,
                    (Some(a), Some('\''), _) if a != '\'' => 2,
                    _ => 0,
                };
                for _ in 0..literal_len {
                    chars.next();
                }
            }
            _ if is_opener(c) => depth += 1,
            _ if is_closer(c) => depth = depth.saturating_sub(1),
            _ if depth == 0 && hit(index, c) => return Some(index),
            _ => {}
        }
        previous = c;
    }
    None
}

/// Byte index of the first top-level `:` that starts a type: not `:=` and
/// not part of `::`.
pub(super) fn top_level_colon(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    find_top_level(text, |index, c| {
        c == ':'
            && bytes.get(index + 1) != Some(&b'=')
            && bytes.get(index + 1) != Some(&b':')
            && (index == 0 || bytes[index - 1] != b':')
    })
}

/// Byte index of the first top-level `:=`.
pub(super) fn top_level_assign(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    find_top_level(text, |index, c| {
        c == ':' && bytes.get(index + 1) == Some(&b'=')
    })
}

/// Whether `text` starts with `word` as a whole word.
pub(super) fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| !rest.starts_with(|c: char| is_ident_char(c) || c == '.'))
}

/// Byte index of the first top-level occurrence of `word` as a whole word.
pub(super) fn top_level_word(text: &str, word: &str) -> Option<usize> {
    let mut previous = ' ';
    find_top_level(text, |index, c| {
        let starts = !(is_ident_char(previous) || previous == '.');
        previous = c;
        starts && starts_with_word(&text[index..], word)
    })
}

/// Whether `text` has a top-level `separator`.
pub(super) fn has_top_level(text: &str, separator: char) -> bool {
    find_top_level(text, |_, c| c == separator).is_some()
}

/// The pieces of `text` between its top-level `separator`s, trimmed.
pub(super) fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    while let Some(offset) = find_top_level(&text[start..], |_, c| c == separator) {
        pieces.push(text[start..start + offset].trim());
        start += offset + separator.len_utf8();
    }
    pieces.push(text[start..].trim());
    pieces
}

/// One bracketed group: the opening bracket, the text inside, the closing
/// bracket.
pub(super) type Group<'a> = (char, &'a str, char);

/// `text` as a sequence of bracketed groups, e.g. `(a : A) {b : B}`.
/// `None` when something other than white space stands outside the groups or
/// a bracket is not closed.
pub(super) fn bracket_groups(text: &str) -> Option<Vec<Group<'_>>> {
    let mut groups = Vec::new();
    let mut rest = text.trim_start();
    while let Some(open) = rest.chars().next() {
        let kind = OPENERS.iter().position(|o| *o == open)?;
        let inner_start = open.len_utf8();
        // The closing bracket is the first top-level closer of the text
        // after the opening bracket.
        let close_at = find_closer(&rest[inner_start..])?;
        let inner = &rest[inner_start..inner_start + close_at];
        let close = rest[inner_start + close_at..].chars().next()?;
        if close != CLOSERS[kind] {
            return None;
        }
        groups.push((open, inner.trim(), close));
        rest = rest[inner_start + close_at + close.len_utf8()..].trim_start();
    }
    Some(groups)
}

/// Byte index of the bracket that closes a group whose opening bracket was
/// just before `text`.
fn find_closer(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut skip_to = 0usize;
    let mut previous = ' ';
    for (index, c) in text.char_indices() {
        if index < skip_to {
            continue;
        }
        if let Some(end) = literal_end(text, index, c, previous) {
            skip_to = end;
        } else if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            if depth == 0 {
                return Some(index);
            }
            depth -= 1;
        }
        previous = c;
    }
    None
}

/// Byte index after the string literal, the `«…»` name or the character
/// literal that starts with `c` at `index`, if one starts there. `previous`
/// is the character before it: after an identifier character a quote is a
/// prime that belongs to the identifier.
fn literal_end(text: &str, index: usize, c: char, previous: char) -> Option<usize> {
    let start = index + c.len_utf8();
    let rest = &text[start..];
    match c {
        '"' => {
            let mut escaped = false;
            for (offset, d) in rest.char_indices() {
                if escaped {
                    escaped = false;
                } else if d == '\\' {
                    escaped = true;
                } else if d == '"' {
                    return Some(start + offset + 1);
                }
            }
            Some(text.len())
        }
        '\u{AB}' => Some(
            rest.find('\u{BB}')
                .map_or(text.len(), |at| start + at + '\u{BB}'.len_utf8()),
        ),
        '\'' if !is_ident_char(previous) => {
            let mut body = rest.chars();
            match (body.next(), body.next(), body.next()) {
                (Some('\\'), Some(escaped), Some('\'')) => Some(start + 1 + escaped.len_utf8() + 1),
                (Some(a), Some('\''), _) if a != '\'' => Some(start + a.len_utf8() + 1),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Index of the first character at or after `from` in `chars` that is not a space.
pub(super) fn skip_spaces(chars: &[char], from: usize) -> usize {
    (from..chars.len())
        .find(|&j| chars[j] != ' ')
        .unwrap_or(chars.len())
}

/// The first white-space-delimited word of `text` and what follows it,
/// trimmed.
pub(super) fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.find(char::is_whitespace) {
        Some(end) => (&text[..end], text[end..].trim_start()),
        None => (text, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_groups_skip_literals_and_quoted_names() {
        assert_eq!(
            bracket_groups("(c : Char := ')') (s : String := \")\") («a)b» : Nat)"),
            Some(vec![
                ('(', "c : Char := ')'", ')'),
                ('(', "s : String := \")\"", ')'),
                ('(', "«a)b» : Nat", ')'),
            ])
        );
        // A prime is part of the identifier, not the start of a literal.
        assert_eq!(
            bracket_groups("(h' : a' = b') (x : T)"),
            Some(vec![('(', "h' : a' = b'", ')'), ('(', "x : T", ')')])
        );
    }

    #[test]
    fn colon_inside_brackets_is_not_top_level() {
        assert_eq!(top_level_colon("f (x : A) : B"), Some(10));
        assert_eq!(top_level_colon("f (x : A)"), None);
        assert_eq!(top_level_colon("x := y"), None);
        assert_eq!(top_level_colon("a :: b"), None);
        assert_eq!(top_level_colon("⟨a : A⟩ : B"), Some("⟨a : A⟩ ".len()));
    }

    #[test]
    fn assign_inside_brackets_is_not_top_level() {
        assert_eq!(top_level_assign("f (x := 1) := 2"), Some(11));
        assert_eq!(top_level_assign("f (x := 1)"), None);
    }

    #[test]
    fn words_are_whole_words() {
        assert_eq!(top_level_word("a where b", "where"), Some(2));
        assert_eq!(top_level_word("nowhere", "where"), None);
        assert_eq!(top_level_word("where' b", "where"), None);
        assert_eq!(top_level_word("(a where b)", "where"), None);
        assert_eq!(top_level_word("x.where y", "where"), None);
        assert!(starts_with_word("deriving Repr", "deriving"));
        assert!(!starts_with_word("derivingFoo", "deriving"));
    }

    #[test]
    fn primes_are_not_character_literals() {
        // `f'` and `g'` are identifiers; the parenthesis between them counts.
        assert_eq!(top_level_colon("f' (x : A) g' : B"), Some(14));
        // A character literal holding a bracket does not open a group.
        assert_eq!(top_level_colon("c = '(' : B"), Some(8));
    }

    #[test]
    fn mathematical_brackets_nest() {
        // The `:` and the `|` inside `⟦ ⟧` and `⟪ ⟫` are not top level.
        assert_eq!(
            top_level_colon("μ⟦t | m⟧ = ⟪(x : E), y⟫ : T"),
            Some("μ⟦t | m⟧ = ⟪(x : E), y⟫ ".len())
        );
        assert!(!has_top_level("μ⟦t | m⟧", '|'));
        // `⌊` alone is an operator of Clifford algebras, not a bracket.
        assert_eq!(top_level_colon("x⌊d⌊d' = y : T"), Some("x⌊d⌊d' = y ".len()));
    }

    #[test]
    fn strings_are_skipped() {
        assert_eq!(top_level_colon("s = \"a : b\" : T"), Some(12));
    }

    #[test]
    fn splits_at_top_level_separators() {
        assert_eq!(
            split_top_level("A, B (x, y), C", ','),
            ["A", "B (x, y)", "C"]
        );
        assert_eq!(split_top_level("A", ','), ["A"]);
        assert!(has_top_level("a | b", '|'));
        assert!(!has_top_level("(a | b)", '|'));
    }

    #[test]
    fn reads_bracket_groups() {
        assert_eq!(
            bracket_groups("(a : A) {b : B (c)} [C a]"),
            Some(vec![
                ('(', "a : A", ')'),
                ('{', "b : B (c)", '}'),
                ('[', "C a", ']')
            ])
        );
        assert_eq!(bracket_groups("(a : A) b"), None);
        assert_eq!(bracket_groups("(a : A"), None);
        assert_eq!(bracket_groups(""), Some(vec![]));
    }

    #[test]
    fn first_word_and_rest() {
        assert_eq!(first_word("  alias a := b"), ("alias", "a := b"));
        assert_eq!(first_word("structure"), ("structure", ""));
    }
}
