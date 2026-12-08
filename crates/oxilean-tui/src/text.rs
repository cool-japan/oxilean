//! Text measured in terminal cells: display width, wrapping and truncation.
//!
//! Every size in the TUI is a display width (`unicode-width`), not a character count, so wide
//! glyphs (CJK, some mathematical letters) and zero-width marks keep boxes and columns aligned.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The display width of `text` in terminal cells.
pub fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// The display width of one character (control characters count as 0).
pub fn char_width(c: char) -> usize {
    UnicodeWidthChar::width(c).unwrap_or(0)
}

/// `text` with every run of whitespace (newlines included) replaced by one space, trimmed.
pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A message with a leading glyph: the glyph before the first line, and every further line
/// indented by the glyph's width, so the message's own layout (indented terms) stays readable.
pub fn with_glyph(glyph: &str, message: &str) -> String {
    let pad = " ".repeat(width(glyph));
    let mut out = String::new();
    for (i, line) in message.trim_end().lines().enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(&pad);
        } else {
            out.push_str(glyph);
        }
        out.push_str(line);
    }
    if out.is_empty() {
        out.push_str(glyph);
    }
    out
}

/// The first line of `text` (without the line break).
pub fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// `text` cut to at most `max` cells; a cut text ends in `…`.
pub fn truncate(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        if used + w + 1 > max {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}

/// `text` cut to at most `max` cells from the left; a cut text starts with `…` (for paths,
/// whose end tells them apart).
pub fn truncate_left(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = char_width(c);
        if used + w + 1 > max {
            break;
        }
        kept.push(c);
        used += w;
    }
    let mut out = String::from('…');
    out.extend(kept.into_iter().rev());
    out
}

/// `text` padded with spaces to `cells` cells (a longer text is returned unchanged).
pub fn pad(text: &str, cells: usize) -> String {
    let w = width(text);
    if w >= cells {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(cells - w))
    }
}

/// Splits `text` into lines of at most `max` cells. Lines break at spaces when a space is
/// available in the line, otherwise inside a word. The explicit line breaks of `text` are kept.
/// Continuation lines (not the first line of an explicit line) start with `indent` spaces.
/// The result has at least one line.
pub fn wrap(text: &str, max: usize, indent: usize) -> Vec<String> {
    let max = max.max(1);
    let indent = indent.min(max.saturating_sub(1));
    let mut out = Vec::new();
    for line in text.split('\n') {
        wrap_line(line, max, indent, &mut out);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn wrap_line(line: &str, max: usize, indent: usize, out: &mut Vec<String>) {
    let mut rest: &str = line;
    let mut first = true;
    loop {
        let room = if first { max } else { max - indent };
        let prefix = if first {
            String::new()
        } else {
            " ".repeat(indent)
        };
        if width(rest) <= room {
            out.push(format!("{prefix}{rest}"));
            return;
        }
        // The longest prefix that fits, in bytes.
        let mut fit_end = 0;
        let mut used = 0;
        let mut last_space: Option<usize> = None;
        for (i, c) in rest.char_indices() {
            let w = char_width(c);
            if used + w > room {
                break;
            }
            used += w;
            fit_end = i + c.len_utf8();
            if c == ' ' {
                last_space = Some(i);
            }
        }
        if fit_end == 0 {
            // Not even one character fits (a wide glyph in a 1-cell room): take one anyway.
            fit_end = rest.chars().next().map_or(rest.len(), char::len_utf8);
        }
        let next_is_space = rest[fit_end..].starts_with(' ');
        let (cut, skip) = match last_space {
            _ if next_is_space => (fit_end, fit_end + 1),
            Some(sp) if sp > 0 => (sp, sp + 1),
            _ => (fit_end, fit_end),
        };
        out.push(format!("{prefix}{}", &rest[..cut]));
        rest = rest[skip..].trim_start_matches(' ');
        first = false;
        if rest.is_empty() {
            return;
        }
    }
}

/// The file name of a `file://` URI (the last path segment, percent-decoded), or the URI.
pub fn file_name_of_uri(uri: &str) -> String {
    let last = uri.rsplit('/').next().unwrap_or(uri);
    percent_decode(last)
}

/// `text` with `%XX` escapes decoded (invalid escapes are kept as they are).
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(b) = hex {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `n` and `noun`, plural when `n` is not 1 (`1 error`, `2 errors`); the plural adds `s`.
pub fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// A duration in microseconds, human readable (`870µs`, `1.2ms`, `3.40s`).
pub fn format_micros(us: u64) -> String {
    if us < 1_000 {
        format!("{us}µs")
    } else if us < 1_000_000 {
        format!("{:.1}ms", us as f64 / 1_000.0)
    } else {
        format!("{:.2}s", us as f64 / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_counts_cells_not_chars() {
        assert_eq!(width("abc"), 3);
        assert_eq!(width("⊢ p"), 3);
        assert_eq!(width("日本"), 4);
        assert_eq!(width("h𝔸"), 2);
    }

    #[test]
    fn wrap_breaks_at_spaces_and_respects_width() {
        let lines = wrap("p ∧ q ∧ r ∧ s ∧ t", 7, 2);
        assert!(lines.iter().all(|l| width(l) <= 7), "{lines:?}");
        assert_eq!(lines[0], "p ∧ q ∧");
        assert!(lines[1].starts_with("  "));
        let joined: String = lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        assert_eq!(joined, "p ∧ q ∧ r ∧ s ∧ t");
    }

    #[test]
    fn wrap_breaks_long_words_and_wide_glyphs() {
        let lines = wrap("日本語日本語", 5, 0);
        assert!(lines.iter().all(|l| width(l) <= 5), "{lines:?}");
        assert_eq!(lines.concat(), "日本語日本語");
        assert_eq!(wrap("", 4, 0), vec![String::new()]);
        assert_eq!(wrap("a\nb", 4, 0), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn messages_keep_every_line_under_the_glyph() {
        assert_eq!(
            with_glyph("✗ ", "Type mismatch\n  hp\nhas type"),
            "✗ Type mismatch\n    hp\n  has type"
        );
        assert_eq!(with_glyph("✗ ", ""), "✗ ");
    }

    #[test]
    fn truncate_and_pad() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(truncate("日本語", 4), "日…");
        assert_eq!(pad("ab", 4), "ab  ");
    }

    #[test]
    fn counts_are_plural_unless_one() {
        assert_eq!(count(1, "error"), "1 error");
        assert_eq!(count(0, "warning"), "0 warnings");
        assert_eq!(count(3, "decl"), "3 decls");
    }

    #[test]
    fn uri_names_and_durations() {
        assert_eq!(
            file_name_of_uri("file:///a/b/My%20File.lean"),
            "My File.lean"
        );
        assert_eq!(format_micros(870), "870µs");
        assert_eq!(format_micros(1_234), "1.2ms");
        assert_eq!(format_micros(3_400_000), "3.40s");
    }
}
