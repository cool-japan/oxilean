//! The state a parser function works on (`ParserState`, `ParserCache`, `Lean/Parser/Types.lean`).

use super::context::CacheableParserContext;
use super::error::ParserError;
use super::Prec;
use crate::name::Name;
use crate::syntax::{BytePos, Syntax, SyntaxNodeKind, SyntaxStack};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// `TokenCacheEntry`: the last token read by the token reader.
///
/// The cache has one entry and is keyed **by the start position only**; whoever changes what a
/// token at a position is (another token table, another end position) must not find a stale
/// entry. In Lean the entry lives in the state, survives context changes and is carried from one
/// candidate of a longest match to the next (review-modes F2); the token reader checks the start
/// position and nothing else.
#[derive(Clone, Debug)]
pub struct TokenCacheEntry {
    /// `startPos`: where the cached token starts (before its leading whitespace is skipped by
    /// the caller: the position at which `tokenFn` was asked).
    pub start_pos: BytePos,
    /// `stopPos`: the position after the token and its trailing whitespace.
    pub stop_pos: BytePos,
    /// `token`: the token as syntax.
    pub token: Syntax,
}

/// `ParserCacheKey`: the key of the parser cache: the cacheable part of the context, the name
/// under which the parser is cached (a category name or a parser kind) and the position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParserCacheKey {
    /// `toCacheableParserContext`.
    pub context: CacheableParserContext,
    /// `parserName`.
    pub parser_name: Name,
    /// `pos`.
    pub pos: BytePos,
}

impl Hash for ParserCacheKey {
    /// As Lean: the position and the parser name only ("sufficient to avoid most collisions").
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.pos.hash(state);
        self.parser_name.hash(state);
    }
}

/// `ParserCacheEntry`: the result of a cached parser run.
#[derive(Clone, Debug)]
pub struct ParserCacheEntry {
    /// `stx`: the one syntax the run pushed.
    pub stx: Syntax,
    /// `lhsPrec` after the run.
    pub lhs_prec: Prec,
    /// `newPos`: the position after the run.
    pub new_pos: BytePos,
    /// `errorMsg` after the run.
    pub error_msg: Option<ParserError>,
}

/// `ParserCache`: the token cache and the parser cache. A fresh cache is made for every command
/// ([`ParserCache::for_input`]); the parser cache is emptied for the extent of every change to
/// the uncacheable part of the context ([`crate::parser::adapt_uncacheable_context_fn`]).
#[derive(Clone, Debug)]
pub struct ParserCache {
    /// `tokenCache`.
    pub token_cache: TokenCacheEntry,
    /// `parserCache`.
    pub parser_cache: ParserCacheMap,
}

/// The map of the parser cache.
pub type ParserCacheMap = HashMap<ParserCacheKey, ParserCacheEntry>;

impl ParserCache {
    /// `initCacheForInput input`: empty caches; the token cache's start position is one byte past
    /// the end of the input (`input.rawEndPos + ' '`), which is no position of a token.
    pub fn for_input(input: &str) -> ParserCache {
        ParserCache {
            token_cache: TokenCacheEntry {
                start_pos: BytePos::new(input.len()).offset_by(1),
                stop_pos: BytePos::ZERO,
                token: Syntax::Missing,
            },
            parser_cache: HashMap::new(),
        }
    }
}

/// One entry of `ParserState.recoveredErrors`: an error a `recover` combinator has recovered
/// from, with the position and the syntax stack at the time of the error.
#[derive(Clone, Debug)]
pub struct RecoveredError {
    /// The position of the error.
    pub pos: BytePos,
    /// The syntax stack when the error occurred.
    pub stack: SyntaxStack,
    /// The error.
    pub error: ParserError,
}

/// `Lean.Parser.ParserState`: what a parser function reads and changes.
///
/// Lean passes the state by value and uses it linearly; here a parser function gets
/// `&mut ParserState` and the methods below change it in place. Each method is the port of the
/// Lean function of the same name. Sizes and indices of the stack are relative to its accessible
/// part ([`SyntaxStack`]).
///
/// The convention every parser follows: on success it pushes its results; on failure it sets
/// `error_msg` and the caller decides whether to restore the position and the stack. A parser
/// that fails always leaves at least one element (possibly `missing`) for the node around it.
#[derive(Clone, Debug)]
pub struct ParserState {
    /// `stxStack`: the syntax produced so far.
    pub stx_stack: SyntaxStack,
    /// `lhsPrec`: the precedence of the *preceding* parser (not the surrounding one), set by the
    /// longest-match runner for `checkLhsPrec` in trailing parsers. In `1 * 2 + 3` it is the
    /// precedence of `*` when `+` runs.
    pub lhs_prec: Prec,
    /// `pos`: the current position.
    pub pos: BytePos,
    /// `cache`: token cache and parser cache.
    pub cache: ParserCache,
    /// `errorMsg`: the pending error, if the last parser failed.
    pub error_msg: Option<ParserError>,
    /// `recoveredErrors`: errors that `recover` has turned into successful parses with `missing`
    /// parts. They accumulate over a command (also across candidates of a longest match,
    /// review-modes F2) and become messages.
    pub recovered_errors: Vec<RecoveredError>,
}

impl ParserState {
    /// The initial state for parsing `input` from `pos` (`mkParserState` and `setPos`): empty
    /// stack, `lhs_prec` 0, fresh caches, no error.
    pub fn new(input: &str, pos: BytePos) -> ParserState {
        ParserState {
            stx_stack: SyntaxStack::empty(),
            lhs_prec: 0,
            pos,
            cache: ParserCache::for_input(input),
            error_msg: None,
            recovered_errors: Vec::new(),
        }
    }

    /// `hasError`.
    pub fn has_error(&self) -> bool {
        self.error_msg.is_some()
    }

    /// `stackSize`: the number of accessible stack elements.
    pub fn stack_size(&self) -> usize {
        self.stx_stack.size()
    }

    /// `restore iniStackSz iniPos`: back to an earlier stack size and position, without error
    /// (how a combinator backtracks). Caches and recovered errors are kept.
    pub fn restore(&mut self, ini_stack_sz: usize, ini_pos: BytePos) {
        self.stx_stack.shrink(ini_stack_sz);
        self.error_msg = None;
        self.pos = ini_pos;
    }

    /// `setPos`.
    pub fn set_pos(&mut self, pos: BytePos) {
        self.pos = pos;
    }

    /// `ParserState.next s input pos`: the position after the character at `pos`
    /// ([`super::InputContext::next`]).
    pub fn next(&mut self, input: &super::InputContext, pos: BytePos) {
        self.pos = input.next(pos);
    }

    /// `setCache`.
    pub fn set_cache(&mut self, cache: ParserCache) {
        self.cache = cache;
    }

    /// `pushSyntax`.
    pub fn push_syntax(&mut self, stx: Syntax) {
        self.stx_stack.push(stx);
    }

    /// `popSyntax`.
    pub fn pop_syntax(&mut self) {
        self.stx_stack.pop();
    }

    /// `shrinkStack iniStackSz`.
    pub fn shrink_stack(&mut self, ini_stack_sz: usize) {
        self.stx_stack.shrink(ini_stack_sz);
    }

    /// `mkNode k iniStackSz`: wraps the elements pushed since the stack had `ini_stack_sz`
    /// elements into one node of kind `kind`.
    ///
    /// If there is an error **and nothing was pushed**, `missing` is pushed instead of an empty
    /// node. This keeps two properties: a tree contains `missing` if and only if there was a
    /// parse error, and when all alternatives `node k₁ p₁ <|> … <|> node kₙ pₙ` fail the result
    /// is one `missing`, not a node of an arbitrary `kᵢ`.
    pub fn mk_node(&mut self, kind: SyntaxNodeKind, ini_stack_sz: usize) {
        if self.error_msg.is_some() && self.stx_stack.size() == ini_stack_sz {
            self.stx_stack.push(Syntax::Missing);
        } else {
            self.stx_stack.mk_node(kind, ini_stack_sz);
        }
    }

    /// `mkTrailingNode k iniStackSz`: like [`ParserState::mk_node`] for a trailing parser: the
    /// node also takes the element **below** `ini_stack_sz`, the left-hand side that was already
    /// on the stack. A node is built whether or not there is an error.
    pub fn mk_trailing_node(&mut self, kind: SyntaxNodeKind, ini_stack_sz: usize) {
        self.stx_stack.mk_node(kind, ini_stack_sz.saturating_sub(1));
    }

    /// `allErrors`: the recovered errors followed by the pending error, each with its position
    /// and stack.
    pub fn all_errors(&self) -> Vec<RecoveredError> {
        let mut errors = self.recovered_errors.clone();
        if let Some(error) = &self.error_msg {
            errors.push(RecoveredError {
                pos: self.pos,
                stack: self.stx_stack.clone(),
                error: error.clone(),
            });
        }
        errors
    }

    /// `setError`.
    pub fn set_error(&mut self, error: ParserError) {
        self.error_msg = Some(error);
    }

    /// `mkError msg`: fails with `expected := [msg]` at the current position and pushes
    /// `missing`.
    pub fn mk_error(&mut self, msg: &str) {
        self.set_error(ParserError::expected(msg));
        self.push_syntax(Syntax::Missing);
    }

    /// `mkUnexpectedError msg expected pushMissing`: fails with `unexpected := msg` and the given
    /// expected list; pushes `missing` if `push_missing`.
    pub fn mk_unexpected_error(&mut self, msg: &str, expected: Vec<String>, push_missing: bool) {
        self.set_error(ParserError {
            unexpected_tk: Syntax::Missing,
            unexpected: msg.to_owned(),
            expected,
        });
        if push_missing {
            self.push_syntax(Syntax::Missing);
        }
    }

    /// `mkEOIError expected`: `unexpected end of input`, with `missing` pushed.
    pub fn mk_eoi_error(&mut self, expected: Vec<String>) {
        self.mk_unexpected_error("unexpected end of input", expected, true);
    }

    /// `mkErrorsAt ex pos initStackSz?`: moves to `pos`, shrinks the stack to `init_stack_sz` if
    /// given, fails with `expected := ex` and pushes `missing`.
    pub fn mk_errors_at(
        &mut self,
        expected: Vec<String>,
        pos: BytePos,
        init_stack_sz: Option<usize>,
    ) {
        self.set_pos(pos);
        if let Some(size) = init_stack_sz {
            self.shrink_stack(size);
        }
        self.set_error(ParserError {
            expected,
            ..ParserError::default()
        });
        self.push_syntax(Syntax::Missing);
    }

    /// `mkErrorAt msg pos initStackSz?`: [`ParserState::mk_errors_at`] with one expected item.
    pub fn mk_error_at(&mut self, msg: &str, pos: BytePos, init_stack_sz: Option<usize>) {
        self.mk_errors_at(vec![msg.to_owned()], pos, init_stack_sz);
    }

    /// `mkUnexpectedTokenErrors ex iniPos`: reports that the token on top of the stack is not
    /// what was expected: the error gets that token as `unexpected_tk`, the position goes back
    /// to the start of the token and the token is replaced by `missing`.
    ///
    /// `ini_pos` is the start of the token if the caller knows it; `BytePos::ZERO` means "take
    /// it from the token" (Lean uses 0 as "not given"). Lean panics when the stack is empty or
    /// the token has no position and continues with `missing` and position 0; the same values
    /// are used here.
    pub fn mk_unexpected_token_errors(&mut self, expected: Vec<String>, ini_pos: BytePos) {
        let tk = self.stx_stack.back().cloned().unwrap_or(Syntax::Missing);
        let pos = if ini_pos > BytePos::ZERO {
            ini_pos
        } else {
            tk.get_pos(false).unwrap_or(BytePos::ZERO)
        };
        self.set_pos(pos);
        self.set_error(ParserError {
            unexpected_tk: tk,
            unexpected: String::new(),
            expected,
        });
        self.pop_syntax();
        self.push_syntax(Syntax::Missing);
    }

    /// `mkUnexpectedTokenError msg iniPos`: [`ParserState::mk_unexpected_token_errors`] with one
    /// expected item.
    pub fn mk_unexpected_token_error(&mut self, msg: &str, ini_pos: BytePos) {
        self.mk_unexpected_token_errors(vec![msg.to_owned()], ini_pos);
    }

    /// `mkUnexpectedErrorAt msg pos`: moves to `pos` and fails with `unexpected := msg`, pushing
    /// `missing`.
    pub fn mk_unexpected_error_at(&mut self, msg: &str, pos: BytePos) {
        self.set_pos(pos);
        self.mk_unexpected_error(msg, Vec::new(), true);
    }

    /// `mergeErrors oldStackSize oldError` (`Lean/Parser/Basic.lean`): if the state has an
    /// error, shrinks the stack to `old_stack_size` and replaces the error by `old_error` merged
    /// with it ([`ParserError::merge`], old error first), unless the two are equal
    /// (`ParserError`'s `==`), in which case the error is kept as it is. A state without error
    /// is unchanged.
    ///
    /// This is how `p <|> q` combines the errors of `p` and `q` when both fail at the same
    /// position, and it is the contract every merging of alternatives follows.
    pub fn merge_errors(&mut self, old_stack_size: usize, old_error: &ParserError) {
        if let Some(error) = self.error_msg.take() {
            let merged = if *old_error == error {
                error
            } else {
                old_error.merge(&error)
            };
            self.stx_stack.shrink(old_stack_size);
            self.error_msg = Some(merged);
        }
    }
}
