//! The text Lean parses: its frontend's normalisation of line endings.
//!
//! `Lean.Parser.mkInputContext` (with `normalizeLineEndings := true`, what the frontend and the
//! language server use) parses `String.crlfToLf input`, not the bytes of the file. Positions of
//! the trees (and of the gold dump) are byte offsets into this normalised text. The token reader
//! itself rejects every carriage return, as Lean's `whitespace` does on raw text.

use std::borrow::Cow;

/// `String.crlfToLf` (`Init/Data/String/Extra.lean`): every `"\r\n"` becomes `"\n"`, scanning
/// from the left; a carriage return not followed by a line feed stays. A text without `"\r\n"`
/// is returned as it is.
pub fn crlf_to_lf(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::crlf_to_lf;

    #[test]
    fn crlf_pairs_only() {
        assert_eq!(crlf_to_lf("a\r\nb\rc\r\r\n"), "a\nb\rc\r\n");
        assert!(matches!(
            crlf_to_lf("plain\n"),
            std::borrow::Cow::Borrowed(_)
        ));
        assert_eq!(crlf_to_lf("\r\n\r\n"), "\n\n");
    }
}
