//! Token keys: the bridge between the lexer's fixed [`TokenKind`]s, the
//! token table of a [`crate::notation_system::SyntaxEnv`] and the atoms of
//! notations.
//!
//! The lexer keeps a fixed `TokenKind` for every lexeme it had one for before
//! the token table existed (`+` is still [`TokenKind::Plus`], `→` and `->`
//! are both [`TokenKind::Arrow`]); every other token of the table becomes
//! [`TokenKind::Symbol`]. Notations are keyed by the *key* of their atoms:
//! the text of a `Symbol`, the canonical spelling of a fixed kind (`→` for
//! `Arrow`, whichever of `->` / `→` was written), and the text of an
//! identifier or keyword. [`atom_key`] maps the text of an atom to the key of
//! the token the lexer produces for it, so that an atom written `" <= "`
//! reaches the same notations as the token `≤`.

use super::types::TokenKind;

/// The lexemes that have a fixed [`TokenKind`], with that kind. These are the
/// symbolic tokens of OxiLean's builtin grammar: they are always in the token
/// table, whatever notations are active.
pub const FIXED_LEXEMES: &[(&str, FixedKind)] = &[
    ("(", FixedKind::LParen),
    (")", FixedKind::RParen),
    ("{", FixedKind::LBrace),
    ("}", FixedKind::RBrace),
    ("[", FixedKind::LBracket),
    ("]", FixedKind::RBracket),
    (",", FixedKind::Comma),
    (";", FixedKind::Semicolon),
    ("..", FixedKind::DotDot),
    (".", FixedKind::Dot),
    ("||", FixedKind::OrOr),
    ("|", FixedKind::Bar),
    ("@", FixedKind::At),
    ("#", FixedKind::Hash),
    ("+", FixedKind::Plus),
    ("->", FixedKind::Arrow),
    ("-", FixedKind::Minus),
    (">=", FixedKind::Ge),
    (">", FixedKind::Gt),
    ("*", FixedKind::Star),
    ("/", FixedKind::Slash),
    ("%", FixedKind::Percent),
    ("^", FixedKind::Caret),
    ("?", FixedKind::Question),
    ("!=", FixedKind::BangEq),
    ("!", FixedKind::Bang),
    ("&&", FixedKind::AndAnd),
    (":=", FixedKind::Assign),
    (":", FixedKind::Colon),
    ("=>", FixedKind::FatArrow),
    ("=", FixedKind::Eq),
    ("<-", FixedKind::LeftArrow),
    ("<=", FixedKind::Le),
    ("<", FixedKind::Lt),
    ("\u{2190}", FixedKind::LeftArrow),
    ("\u{2264}", FixedKind::Le),
    ("\u{2A7D}", FixedKind::Le),
    ("\u{2265}", FixedKind::Ge),
    ("\u{2A7E}", FixedKind::Ge),
    ("\u{2260}", FixedKind::Ne),
    ("\u{2192}", FixedKind::Arrow),
    ("\u{21D2}", FixedKind::FatArrow),
    // Lean's `fun x ↦ e` (`unicodeSymbol " ↦" " =>"`); also read where `=>` is (match
    // alternatives), which Lean does not allow.
    ("\u{21A6}", FixedKind::FatArrow),
    ("\u{2227}", FixedKind::And),
    ("\u{2228}", FixedKind::Or),
    ("\u{00AC}", FixedKind::Not),
    ("\u{2194}", FixedKind::Iff),
    ("\u{2200}", FixedKind::Forall),
    ("\u{2203}", FixedKind::Exists),
    ("\u{27E8}", FixedKind::LAngle),
    ("\u{27E9}", FixedKind::RAngle),
    ("\u{2983}", FixedKind::LStrictBrace),
    ("\u{2984}", FixedKind::RStrictBrace),
    ("\u{3bb}", FixedKind::Fun),
];

/// The fixed symbolic token kinds (a field-less mirror of the corresponding
/// [`TokenKind`] variants, usable in constant tables).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum FixedKind {
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semicolon,
    DotDot,
    Dot,
    OrOr,
    Bar,
    At,
    Hash,
    Plus,
    Arrow,
    Minus,
    Ge,
    Gt,
    Star,
    Slash,
    Percent,
    Caret,
    Question,
    BangEq,
    Bang,
    AndAnd,
    Assign,
    Colon,
    FatArrow,
    Eq,
    LeftArrow,
    Le,
    Lt,
    Ne,
    And,
    Or,
    Not,
    Iff,
    Forall,
    Exists,
    LAngle,
    RAngle,
    LStrictBrace,
    RStrictBrace,
    Fun,
}

impl FixedKind {
    /// The token kind.
    pub fn token_kind(self) -> TokenKind {
        match self {
            FixedKind::LParen => TokenKind::LParen,
            FixedKind::RParen => TokenKind::RParen,
            FixedKind::LBrace => TokenKind::LBrace,
            FixedKind::RBrace => TokenKind::RBrace,
            FixedKind::LBracket => TokenKind::LBracket,
            FixedKind::RBracket => TokenKind::RBracket,
            FixedKind::Comma => TokenKind::Comma,
            FixedKind::Semicolon => TokenKind::Semicolon,
            FixedKind::DotDot => TokenKind::DotDot,
            FixedKind::Dot => TokenKind::Dot,
            FixedKind::OrOr => TokenKind::OrOr,
            FixedKind::Bar => TokenKind::Bar,
            FixedKind::At => TokenKind::At,
            FixedKind::Hash => TokenKind::Hash,
            FixedKind::Plus => TokenKind::Plus,
            FixedKind::Arrow => TokenKind::Arrow,
            FixedKind::Minus => TokenKind::Minus,
            FixedKind::Ge => TokenKind::Ge,
            FixedKind::Gt => TokenKind::Gt,
            FixedKind::Star => TokenKind::Star,
            FixedKind::Slash => TokenKind::Slash,
            FixedKind::Percent => TokenKind::Percent,
            FixedKind::Caret => TokenKind::Caret,
            FixedKind::Question => TokenKind::Question,
            FixedKind::BangEq => TokenKind::BangEq,
            FixedKind::Bang => TokenKind::Bang,
            FixedKind::AndAnd => TokenKind::AndAnd,
            FixedKind::Assign => TokenKind::Assign,
            FixedKind::Colon => TokenKind::Colon,
            FixedKind::FatArrow => TokenKind::FatArrow,
            FixedKind::Eq => TokenKind::Eq,
            FixedKind::LeftArrow => TokenKind::LeftArrow,
            FixedKind::Le => TokenKind::Le,
            FixedKind::Lt => TokenKind::Lt,
            FixedKind::Ne => TokenKind::Ne,
            FixedKind::And => TokenKind::And,
            FixedKind::Or => TokenKind::Or,
            FixedKind::Not => TokenKind::Not,
            FixedKind::Iff => TokenKind::Iff,
            FixedKind::Forall => TokenKind::Forall,
            FixedKind::Exists => TokenKind::Exists,
            FixedKind::LAngle => TokenKind::LAngle,
            FixedKind::RAngle => TokenKind::RAngle,
            FixedKind::LStrictBrace => TokenKind::LStrictBrace,
            FixedKind::RStrictBrace => TokenKind::RStrictBrace,
            FixedKind::Fun => TokenKind::Fun,
        }
    }
}

/// The token kind the lexer produces for a lexeme of the token table: the
/// fixed kind when the lexeme has one, [`TokenKind::Symbol`] otherwise.
pub fn kind_of_lexeme(lexeme: &str) -> TokenKind {
    FIXED_LEXEMES
        .iter()
        .find(|(text, _)| *text == lexeme)
        .map_or_else(
            || TokenKind::Symbol(lexeme.to_string()),
            |(_, kind)| kind.token_kind(),
        )
}

/// The key of a token: what notations of the token table are looked up by.
/// `None` for tokens that can never be part of a notation (literals,
/// end of input, errors, doc comments).
pub fn token_key(kind: &TokenKind) -> Option<&str> {
    Some(match kind {
        TokenKind::Symbol(s) | TokenKind::Ident(s) => s.as_str(),
        TokenKind::LParen => "(",
        TokenKind::RParen => ")",
        TokenKind::LBrace => "{",
        TokenKind::RBrace => "}",
        TokenKind::LBracket => "[",
        TokenKind::RBracket => "]",
        TokenKind::Comma => ",",
        TokenKind::Semicolon => ";",
        TokenKind::DotDot => "..",
        TokenKind::Dot => ".",
        TokenKind::OrOr => "||",
        TokenKind::Bar => "|",
        TokenKind::At => "@",
        TokenKind::Hash => "#",
        TokenKind::Plus => "+",
        TokenKind::Arrow => "\u{2192}",
        TokenKind::Minus => "-",
        TokenKind::Ge => "\u{2265}",
        TokenKind::Gt => ">",
        TokenKind::Star => "*",
        TokenKind::Slash => "/",
        TokenKind::Percent => "%",
        TokenKind::Caret => "^",
        TokenKind::Question => "?",
        TokenKind::BangEq => "!=",
        TokenKind::Bang => "!",
        TokenKind::AndAnd => "&&",
        TokenKind::Assign => ":=",
        TokenKind::Colon => ":",
        TokenKind::FatArrow => "=>",
        TokenKind::Eq => "=",
        TokenKind::LeftArrow => "\u{2190}",
        TokenKind::Le => "\u{2264}",
        TokenKind::Lt => "<",
        TokenKind::Ne => "\u{2260}",
        TokenKind::And => "\u{2227}",
        TokenKind::Or => "\u{2228}",
        TokenKind::Not => "\u{00AC}",
        TokenKind::Iff => "\u{2194}",
        TokenKind::Forall => "\u{2200}",
        TokenKind::Exists => "\u{2203}",
        TokenKind::Fun => "fun",
        TokenKind::LAngle => "\u{27E8}",
        TokenKind::RAngle => "\u{27E9}",
        TokenKind::LStrictBrace => "\u{2983}",
        TokenKind::RStrictBrace => "\u{2984}",
        TokenKind::Underscore => "_",
        TokenKind::Axiom => "axiom",
        TokenKind::Definition => "def",
        TokenKind::Theorem => "theorem",
        TokenKind::Lemma => "lemma",
        TokenKind::Opaque => "opaque",
        TokenKind::Inductive => "inductive",
        TokenKind::Structure => "structure",
        TokenKind::Class => "class",
        TokenKind::Instance => "instance",
        TokenKind::Namespace => "namespace",
        TokenKind::Section => "section",
        TokenKind::Variable => "variable",
        TokenKind::Variables => "variables",
        TokenKind::Parameter => "parameter",
        TokenKind::Parameters => "parameters",
        TokenKind::Constant => "constant",
        TokenKind::Constants => "constants",
        TokenKind::End => "end",
        TokenKind::Import => "import",
        TokenKind::Export => "export",
        TokenKind::Open => "open",
        TokenKind::Attribute => "attribute",
        TokenKind::Return => "return",
        TokenKind::Type => "Type",
        TokenKind::Prop => "Prop",
        TokenKind::Sort => "Sort",
        TokenKind::Let => "let",
        TokenKind::In => "in",
        TokenKind::If => "if",
        TokenKind::Then => "then",
        TokenKind::Else => "else",
        TokenKind::Match => "match",
        TokenKind::With => "with",
        TokenKind::Do => "do",
        TokenKind::Have => "have",
        TokenKind::Suffices => "suffices",
        TokenKind::Show => "show",
        TokenKind::Where => "where",
        TokenKind::From => "from",
        TokenKind::By => "by",
        TokenKind::Nat(_)
        | TokenKind::Float(_)
        | TokenKind::String(_)
        | TokenKind::Char(_)
        | TokenKind::NameLit(_)
        | TokenKind::DocComment(_)
        | TokenKind::InterpolatedString(_)
        | TokenKind::Eof
        | TokenKind::Error(_) => return None,
    })
}

/// The key of the token the lexer produces for the atom text `atom`
/// (already trimmed): the canonical spelling when the text is a lexeme with a
/// fixed kind (`"<="` → `"≤"`), the text itself otherwise.
pub fn atom_key(atom: &str) -> String {
    let kind = kind_of_lexeme(atom);
    match token_key(&kind) {
        Some(key) => key.to_string(),
        None => atom.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_lexemes_keep_their_kinds() {
        assert_eq!(kind_of_lexeme("+"), TokenKind::Plus);
        assert_eq!(kind_of_lexeme("->"), TokenKind::Arrow);
        assert_eq!(kind_of_lexeme("\u{2192}"), TokenKind::Arrow);
        assert_eq!(
            kind_of_lexeme("\u{2208}"),
            TokenKind::Symbol("\u{2208}".into())
        );
    }

    #[test]
    fn atom_keys_unify_spellings() {
        assert_eq!(atom_key("<="), "\u{2264}");
        assert_eq!(atom_key("\u{2264}"), "\u{2264}");
        assert_eq!(atom_key("->"), "\u{2192}");
        assert_eq!(atom_key("!="), "!=");
        assert_eq!(atom_key("\u{2208}"), "\u{2208}");
        assert_eq!(atom_key("/\\"), "/\\");
    }

    #[test]
    fn every_fixed_lexeme_maps_back_to_a_key() {
        for (text, kind) in FIXED_LEXEMES {
            assert!(token_key(&kind.token_kind()).is_some(), "{text}");
        }
    }
}
