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
    /// **Not part of Lean's state**: where this run left what Lean does (decision (b) of
    /// [`crate::engine`]). The first [`EngineGap`] met is kept for the whole run: no
    /// backtracking (`restore`, `orelse`, `atomic`, `optional`, `many`, …) clears it, so a run
    /// that touched a primitive the engine does not implement is never counted as a parse
    /// result, even when an alternative succeeded afterwards.
    pub gap: Option<EngineGap>,
    /// **Not part of Lean's state**: what Lean prints on standard error and continues after: the
    /// messages of `panic!` on the paths where Lean prints a panic and goes on with a default
    /// value (for example `withCacheFn` when the parser did not push exactly one syntax) and the
    /// lines of `dbgTraceState`. The port continues the same way and records the text here, so
    /// a test can see it; nothing is printed.
    pub lean_stderr: Vec<String>,
    /// **Not part of Lean's state**: the current nesting depth of category parsers (decision
    /// (a) of [`crate::engine`]; Lean has no limit and only its stack bounds it).
    pub depth: usize,
    /// **Not part of Lean's state**: the depth at which the engine stops with
    /// [`EngineGap::DepthLimit`] instead of overflowing the Rust stack
    /// ([`DEFAULT_MAX_DEPTH`] unless a driver with a bigger thread stack raises it).
    pub max_depth: usize,
    /// **Not part of Lean's state**: when `Some`, every category level entered records its
    /// depth and the address of a local of the depth guard's frame, so that a caller can
    /// measure the stack one level uses (`tests/engine_depth.rs`). `None` by default.
    pub depth_marks: Option<Vec<(usize, usize)>>,
    /// **Not part of Lean's state**: the deepest nesting of category parsers reached so far.
    pub deepest: usize,
}

/// The line Lean prints on standard error when `SyntaxStack.back` finds no accessible
/// element (`panic!` in `Lean/Parser/Types.lean`, with the location the toolchain prints).
pub const STACK_BACK_PANIC: &str =
    "PANIC at Lean.Parser.SyntaxStack.back Lean.Parser.Types:315:4: \
     SyntaxStack.back: element is inaccessible";

/// The default of [`ParserState::max_depth`]: the category nesting the engine allows on the
/// stack Rust gives a thread by default (2 MiB on the platforms of this crate's tests).
/// Measured by `tests/engine_depth.rs` on the real chain of one level (phase 3b: the category
/// parser of the toolchain environment, Pratt loop and longest match included), over six shapes
/// of nesting: at most 5,956 bytes per level in a debug build and 3,597 in a release build, so
/// 160 levels use under half of a 2 MiB stack in either; see decision (a) of [`crate::engine`].
/// The counter is shared with the native depth guard ([`crate::native::guard`]); for native
/// levels the rule is that 160 levels of the deepest native recursion stay inside a 2 MiB stack
/// in a debug build (decision N3.5 as amended at the merge of `verso_quot`: its `role` level, the
/// costliest measured, uses at most 8,566 bytes, 160 of them 65 % of 2 MiB).
pub const DEFAULT_MAX_DEPTH: usize = 160;

/// A run of the engine that left what Lean does (decisions (a) and (b) of [`crate::engine`]).
/// Gates count these **by name**, apart from parse results and parse failures.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EngineGap {
    /// A primitive or hand-written parser whose function the engine does not have yet: its
    /// name (`Lean.Parser.categoryParser`, …).
    NotImplemented(Name),
    /// The nesting of category parsers reached [`ParserState::max_depth`].
    DepthLimit(usize),
    /// A native ported in part ([`crate::native::registry::NativeFunc::Partial`]) reached one of
    /// the Lean sub-functions it does not have yet: the native's name and the sub-function's
    /// Lean name (`Lean.Doc.Parser.codeFn`, …). Counted under the native's name
    /// ([`EngineGap::name`]), the part apart ([`EngineGap::part`]).
    NotImplementedPart {
        /// The native (its constant's name).
        native: Name,
        /// The Lean sub-function not ported yet.
        part: Name,
    },
    /// Not set by the engine: the mode-N driver ([`crate::frontend`], step S4k) marks a command
    /// whose parse made Lean evaluate a parser constant outside the toolchain (a dynamic
    /// quotation `` `(p| …) `` whose identifier resolves to exactly one such constant,
    /// `parserOfStackFn`, `Lean/Parser/Extension.lean:846-853`; the door table's condition
    /// `quot-parser-decl`). Lean runs compiled user code during the parse; the port evaluated
    /// the constant's text, so the command's tree is not claimed. Counted as
    /// `user code at parse`.
    UserCodeAtParse {
        /// The syntax kind whose parser evaluated it (`Lean.Parser.Term.dynamicQuot`).
        kind: Name,
        /// The constant (the identifier as it resolved).
        decl: Name,
    },
    /// Not set by the engine: the mode-N driver (step S4t, [`crate::env::generated`]) marks a
    /// command whose parse concluded from the absence of a name or namespace Lean may have
    /// generated (an `open … in` whose namespace the port's set lacks): its tree is not
    /// claimed. Counted as `generated name at parse`.
    GeneratedNameAtParse {
        /// The name in doubt.
        name: Name,
    },
}

impl EngineGap {
    /// The name gates count by: the primitive's name, the native's name for a part of it, or
    /// `depth limit`.
    pub fn name(&self) -> String {
        match self {
            EngineGap::NotImplemented(name) => name.to_string(),
            EngineGap::NotImplementedPart { native, .. } => native.to_string(),
            EngineGap::DepthLimit(_) => "depth limit".to_owned(),
            EngineGap::UserCodeAtParse { .. } => "user code at parse".to_owned(),
            EngineGap::GeneratedNameAtParse { .. } => "generated name at parse".to_owned(),
        }
    }

    /// The part of a native ported in part ([`EngineGap::NotImplementedPart`]); `None` for every
    /// other gap.
    pub fn part(&self) -> Option<String> {
        match self {
            EngineGap::NotImplementedPart { part, .. } => Some(part.to_string()),
            EngineGap::NotImplemented(_)
            | EngineGap::DepthLimit(_)
            | EngineGap::UserCodeAtParse { .. }
            | EngineGap::GeneratedNameAtParse { .. } => None,
        }
    }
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
            gap: None,
            lean_stderr: Vec::new(),
            depth: 0,
            max_depth: DEFAULT_MAX_DEPTH,
            depth_marks: None,
            deepest: 0,
        }
    }

    /// Records that the run left Lean's behaviour (the first gap is kept) and fails the way an
    /// error does, so that control unwinds: the error says which gap it is and one `missing` is
    /// pushed. The error is never shown as a parse result: callers look at [`ParserState::gap`]
    /// first.
    pub fn mark_gap(&mut self, gap: EngineGap) {
        let text = match &gap {
            EngineGap::NotImplemented(name) => format!("not implemented: {name}"),
            EngineGap::NotImplementedPart { native, part } => {
                format!("not implemented: {native} ({part})")
            }
            EngineGap::DepthLimit(depth) => format!("nesting depth limit {depth} reached"),
            EngineGap::UserCodeAtParse { kind, decl } => {
                format!("user code evaluated at parse: {decl} ({kind})")
            }
            EngineGap::GeneratedNameAtParse { name } => {
                format!("a name Lean may have generated: {name}")
            }
        };
        if self.gap.is_none() {
            self.gap = Some(gap);
        }
        self.mk_unexpected_error(&text, Vec::new(), true);
    }

    /// `s.stxStack.back`: the top of the stack. When no element is accessible Lean panics
    /// ("SyntaxStack.back: element is inaccessible") and continues with `missing`; so does
    /// this, recording the message in [`ParserState::lean_stderr`].
    pub fn stack_back(&mut self) -> Syntax {
        match self.stx_stack.back() {
            Some(stx) => stx.clone(),
            None => {
                self.lean_eprint(STACK_BACK_PANIC.to_owned());
                Syntax::Missing
            }
        }
    }

    /// Records a text Lean prints on standard error and continues after (see
    /// [`ParserState::lean_stderr`]).
    pub fn lean_eprint(&mut self, msg: String) {
        self.lean_stderr.push(msg);
    }

    /// `keepNewError`: keep only the top of the stack above `old_stack_size` (Lean's `keepTop`),
    /// with the current error.
    pub fn keep_new_error(&mut self, old_stack_size: usize) {
        keep_top(&mut self.stx_stack, old_stack_size);
    }

    /// `keepPrevError`: back to an earlier result: the stack shrunk to `old_stack_size`, the
    /// position `old_stop_pos`, the error `old_error` and `old_lhs_prec`.
    pub fn keep_prev_error(
        &mut self,
        old_stack_size: usize,
        old_stop_pos: BytePos,
        old_error: Option<ParserError>,
        old_lhs_prec: Prec,
    ) {
        self.stx_stack.shrink(old_stack_size);
        self.lhs_prec = old_lhs_prec;
        self.pos = old_stop_pos;
        self.error_msg = old_error;
    }

    /// `keepLatest`: keep only the top of the stack above `start_stack_size` and clear the
    /// error.
    pub fn keep_latest(&mut self, start_stack_size: usize) {
        keep_top(&mut self.stx_stack, start_stack_size);
        self.error_msg = None;
    }

    /// `replaceLongest` (= [`ParserState::keep_latest`]).
    pub fn replace_longest(&mut self, start_stack_size: usize) {
        self.keep_latest(start_stack_size);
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

/// `ParserState.keepTop`: the stack shrunk to `start_stack_size` with its old top pushed again.
/// On an empty stack Lean's `back` is `missing` (a panic-free default), and so it is here.
pub fn keep_top(stack: &mut SyntaxStack, start_stack_size: usize) {
    let node = stack.back().cloned().unwrap_or_default();
    stack.shrink(start_stack_size);
    stack.push(node);
}
