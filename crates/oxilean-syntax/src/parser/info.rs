//! What is known about a parser without running it: its first tokens, the tokens it mentions and
//! the node kinds it can produce (`FirstTokens`, `ParserInfo`, `Lean/Parser/Types.lean`; the
//! `…Info` helpers of `Lean/Parser/Basic.lean`).

use crate::syntax::SyntaxNodeKind;
use crate::token::Token;
use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

/// A set of syntax node kinds (`SyntaxNodeKindSet`). Lean uses a persistent hash map with unit
/// values; the order of a set is never observed.
pub type KindSet = BTreeSet<SyntaxNodeKind>;

/// `Lean.Parser.FirstTokens`: what a parser can start with.
///
/// The information decides how a parser is filed in the tables of its category (rule E23): a
/// parser with `Tokens` or `OptTokens` is indexed under each of those tokens (as one-component
/// names, duplicates removed), any other parser is tried at every position.
/// The token `"ident"` stands for "an identifier", and the literal kinds use their kind name
/// (`"num"`, `"str"`, …; `mkAtomicInfo`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum FirstTokens {
    /// `epsilon`: the parser consumes nothing (position checks, `skip`, …).
    Epsilon,
    /// `unknown`: nothing is known; the default.
    #[default]
    Unknown,
    /// `tokens tks`: the parser starts with one of these tokens.
    Tokens(Vec<Token>),
    /// `optTokens tks`: the parser starts with one of these tokens or consumes nothing.
    OptTokens(Vec<Token>),
}

fn concat(a: &[Token], b: &[Token]) -> Vec<Token> {
    a.iter().chain(b).cloned().collect()
}

impl FirstTokens {
    /// `FirstTokens.seq`: the first tokens of `p >> q`.
    ///
    /// ```text
    /// epsilon,      t            => t
    /// optTokens a,  optTokens b  => optTokens (a ++ b)
    /// optTokens a,  tokens b     => tokens (a ++ b)
    /// optTokens _,  unknown      => unknown
    /// t,            _            => t
    /// ```
    ///
    /// (So `optTokens a` followed by `epsilon` stays `optTokens a`.)
    pub fn seq(&self, other: &FirstTokens) -> FirstTokens {
        match (self, other) {
            (FirstTokens::Epsilon, t) => t.clone(),
            (FirstTokens::OptTokens(a), FirstTokens::OptTokens(b)) => {
                FirstTokens::OptTokens(concat(a, b))
            }
            (FirstTokens::OptTokens(a), FirstTokens::Tokens(b)) => {
                FirstTokens::Tokens(concat(a, b))
            }
            (FirstTokens::OptTokens(_), FirstTokens::Unknown) => FirstTokens::Unknown,
            (t, _) => t.clone(),
        }
    }

    /// `FirstTokens.toOptional`: `tokens` becomes `optTokens`; everything else is unchanged.
    pub fn to_optional(&self) -> FirstTokens {
        match self {
            FirstTokens::Tokens(tks) => FirstTokens::OptTokens(tks.clone()),
            other => other.clone(),
        }
    }

    /// `FirstTokens.merge`: the first tokens of `p <|> q`.
    ///
    /// ```text
    /// epsilon,      t            => toOptional t
    /// t,            epsilon      => toOptional t
    /// tokens a,     tokens b     => tokens (a ++ b)
    /// optTokens a,  optTokens b  => optTokens (a ++ b)
    /// tokens a,     optTokens b  => optTokens (a ++ b)
    /// optTokens a,  tokens b     => optTokens (a ++ b)
    /// _,            _            => unknown
    /// ```
    pub fn merge(&self, other: &FirstTokens) -> FirstTokens {
        match (self, other) {
            (FirstTokens::Epsilon, t) | (t, FirstTokens::Epsilon) => t.to_optional(),
            (FirstTokens::Tokens(a), FirstTokens::Tokens(b)) => FirstTokens::Tokens(concat(a, b)),
            (FirstTokens::OptTokens(a), FirstTokens::OptTokens(b))
            | (FirstTokens::Tokens(a), FirstTokens::OptTokens(b))
            | (FirstTokens::OptTokens(a), FirstTokens::Tokens(b)) => {
                FirstTokens::OptTokens(concat(a, b))
            }
            _ => FirstTokens::Unknown,
        }
    }

    /// The tokens of `Tokens` or `OptTokens`: the ones a parser is indexed under.
    pub fn indexed_tokens(&self) -> Option<&[Token]> {
        match self {
            FirstTokens::Tokens(tks) | FirstTokens::OptTokens(tks) => Some(tks),
            _ => None,
        }
    }

    /// `FirstTokens.tokens [tk]`.
    pub fn single(token: &str) -> FirstTokens {
        FirstTokens::Tokens(vec![Token::from(token)])
    }
}

impl fmt::Display for FirstTokens {
    /// `FirstTokens.toStr`: `epsilon`, `unknown`, `[a, b]`, `?[a, b]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, tks: &[Token]| {
            f.write_str("[")?;
            for (i, tk) in tks.iter().enumerate() {
                if i > 0 {
                    f.write_str(", ")?;
                }
                f.write_str(tk)?;
            }
            f.write_str("]")
        };
        match self {
            FirstTokens::Epsilon => f.write_str("epsilon"),
            FirstTokens::Unknown => f.write_str("unknown"),
            FirstTokens::Tokens(tks) => list(f, tks),
            FirstTokens::OptTokens(tks) => {
                f.write_str("?")?;
                list(f, tks)
            }
        }
    }
}

/// A function that appends tokens to a list, see [`ParserInfo::collect_tokens`].
pub type CollectTokens = Arc<dyn Fn(&mut Vec<Token>) + Send + Sync>;

/// A function that adds kinds to a set, see [`ParserInfo::collect_kinds`].
pub type CollectKinds = Arc<dyn Fn(&mut KindSet) + Send + Sync>;

/// `Lean.Parser.ParserInfo`: the static information of a parser.
///
/// Every parser is built together with its information ([`crate::parser::Parser`]); combinators
/// combine the information of their arguments with the helper functions below, which are ports
/// of Lean's `…Info` functions.
///
/// # The collectors
///
/// Lean's `collectTokens : List Token → List Token` prepends the parser's tokens to a list, and
/// combinators compose these functions (`p.collectTokens ∘ q.collectTokens`), so that
/// `collectTokens []` lists the tokens of `p` before those of `q`. Here a collector **appends**
/// to a vector and combinators call the collector of `p` before that of `q`; the resulting list
/// is the same as Lean's `collectTokens []` (every Lean collector has the form "these tokens,
/// then the rest", so the two formulations agree). The order matters where tokens are registered
/// one by one (`addParserTokens`) and for comparing with the dump. `None` is the identity.
#[derive(Clone, Default)]
pub struct ParserInfo {
    /// `collectTokens`: appends the tokens the parser mentions (the symbols that enter the token
    /// table when the parser is registered), in the order of Lean's `collectTokens []`.
    pub collect_tokens: Option<CollectTokens>,
    /// `collectKinds`: adds the node kinds the parser can produce.
    pub collect_kinds: Option<CollectKinds>,
    /// `firstTokens`.
    pub first_tokens: FirstTokens,
}

impl fmt::Debug for ParserInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParserInfo")
            .field("tokens", &self.tokens())
            .field("first_tokens", &self.first_tokens)
            .finish_non_exhaustive()
    }
}

fn compose_tokens(a: &Option<CollectTokens>, b: &Option<CollectTokens>) -> Option<CollectTokens> {
    match (a, b) {
        (None, other) | (other, None) => other.clone(),
        (Some(a), Some(b)) => {
            let (a, b) = (a.clone(), b.clone());
            Some(Arc::new(move |out: &mut Vec<Token>| {
                a(out);
                b(out);
            }))
        }
    }
}

fn compose_kinds(a: &Option<CollectKinds>, b: &Option<CollectKinds>) -> Option<CollectKinds> {
    match (a, b) {
        (None, other) | (other, None) => other.clone(),
        (Some(a), Some(b)) => {
            let (a, b) = (a.clone(), b.clone());
            Some(Arc::new(move |out: &mut KindSet| {
                a(out);
                b(out);
            }))
        }
    }
}

impl ParserInfo {
    /// The information with the given first tokens and nothing collected.
    pub fn with_first_tokens(first_tokens: FirstTokens) -> ParserInfo {
        ParserInfo {
            collect_tokens: None,
            collect_kinds: None,
            first_tokens,
        }
    }

    /// Runs the token collector.
    pub fn collect_tokens_into(&self, out: &mut Vec<Token>) {
        if let Some(collect) = &self.collect_tokens {
            collect(out);
        }
    }

    /// Lean's `info.collectTokens []`.
    pub fn tokens(&self) -> Vec<Token> {
        let mut out = Vec::new();
        self.collect_tokens_into(&mut out);
        out
    }

    /// Runs the kind collector.
    pub fn collect_kinds_into(&self, out: &mut KindSet) {
        if let Some(collect) = &self.collect_kinds {
            collect(out);
        }
    }

    /// Lean's `info.collectKinds {}`.
    pub fn kinds(&self) -> KindSet {
        let mut out = KindSet::new();
        self.collect_kinds_into(&mut out);
        out
    }

    /// `epsilonInfo`: a parser that consumes nothing.
    pub fn epsilon() -> ParserInfo {
        ParserInfo::with_first_tokens(FirstTokens::Epsilon)
    }

    /// `andthenInfo p q`: tokens and kinds of both, first tokens `p.seq q`.
    pub fn andthen(p: &ParserInfo, q: &ParserInfo) -> ParserInfo {
        ParserInfo {
            collect_tokens: compose_tokens(&p.collect_tokens, &q.collect_tokens),
            collect_kinds: compose_kinds(&p.collect_kinds, &q.collect_kinds),
            first_tokens: p.first_tokens.seq(&q.first_tokens),
        }
    }

    /// `orelseInfo p q`: tokens and kinds of both, first tokens `p.merge q`.
    pub fn orelse(p: &ParserInfo, q: &ParserInfo) -> ParserInfo {
        ParserInfo {
            collect_tokens: compose_tokens(&p.collect_tokens, &q.collect_tokens),
            collect_kinds: compose_kinds(&p.collect_kinds, &q.collect_kinds),
            first_tokens: p.first_tokens.merge(&q.first_tokens),
        }
    }

    /// `nodeInfo n p`: `p` plus the kind `n`.
    pub fn node(kind: SyntaxNodeKind, p: &ParserInfo) -> ParserInfo {
        let inner = p.collect_kinds.clone();
        ParserInfo {
            collect_tokens: p.collect_tokens.clone(),
            collect_kinds: Some(Arc::new(move |out: &mut KindSet| {
                if let Some(collect) = &inner {
                    collect(out);
                }
                out.insert(kind.clone());
            })),
            first_tokens: p.first_tokens.clone(),
        }
    }

    /// `noFirstTokenInfo info`: tokens and kinds kept, first tokens `unknown`. Also
    /// `withResultOfInfo`, which is the same function.
    pub fn no_first_token(p: &ParserInfo) -> ParserInfo {
        ParserInfo {
            collect_tokens: p.collect_tokens.clone(),
            collect_kinds: p.collect_kinds.clone(),
            first_tokens: FirstTokens::Unknown,
        }
    }

    /// `optionalInfo p`: first tokens made optional.
    pub fn optional(p: &ParserInfo) -> ParserInfo {
        ParserInfo {
            collect_tokens: p.collect_tokens.clone(),
            collect_kinds: p.collect_kinds.clone(),
            first_tokens: p.first_tokens.to_optional(),
        }
    }

    /// `sepByInfo p sep`: tokens and kinds of both, first tokens `unknown` (the list may be
    /// empty).
    pub fn sep_by(p: &ParserInfo, sep: &ParserInfo) -> ParserInfo {
        ParserInfo {
            collect_tokens: compose_tokens(&p.collect_tokens, &sep.collect_tokens),
            collect_kinds: compose_kinds(&p.collect_kinds, &sep.collect_kinds),
            first_tokens: FirstTokens::Unknown,
        }
    }

    /// `sepBy1Info p sep`: tokens and kinds of both, first tokens of `p`.
    pub fn sep_by1(p: &ParserInfo, sep: &ParserInfo) -> ParserInfo {
        ParserInfo {
            first_tokens: p.first_tokens.clone(),
            ..ParserInfo::sep_by(p, sep)
        }
    }

    /// `symbolInfo sym`: the token `sym`, which is also the first token.
    pub fn symbol(sym: &str) -> ParserInfo {
        let token = Token::from(sym);
        let first = token.clone();
        ParserInfo {
            collect_tokens: Some(Arc::new(move |out: &mut Vec<Token>| {
                out.push(token.clone())
            })),
            collect_kinds: None,
            first_tokens: FirstTokens::Tokens(vec![first]),
        }
    }

    /// `nonReservedSymbolInfo sym includeIdent`: no token is collected (the symbol is not
    /// reserved); first tokens `[sym]`, or `[sym, "ident"]` with `include_ident`.
    pub fn non_reserved_symbol(sym: &str, include_ident: bool) -> ParserInfo {
        let mut first = vec![Token::from(sym)];
        if include_ident {
            first.push(Token::from("ident"));
        }
        ParserInfo::with_first_tokens(FirstTokens::Tokens(first))
    }

    /// `unicodeSymbolInfo sym asciiSym`: both spellings are tokens and first tokens, the Unicode
    /// one first.
    pub fn unicode_symbol(sym: &str, ascii_sym: &str) -> ParserInfo {
        let pair = [Token::from(sym), Token::from(ascii_sym)];
        let first = pair.to_vec();
        ParserInfo {
            collect_tokens: Some(Arc::new(move |out: &mut Vec<Token>| {
                out.extend(pair.iter().cloned());
            })),
            collect_kinds: None,
            first_tokens: FirstTokens::Tokens(first),
        }
    }

    /// `mkAtomicInfo k`: first tokens `[k]` (`"ident"`, `"num"`, `"str"`, …), nothing collected.
    pub fn atomic(kind_text: &str) -> ParserInfo {
        ParserInfo::with_first_tokens(FirstTokens::single(kind_text))
    }
}
