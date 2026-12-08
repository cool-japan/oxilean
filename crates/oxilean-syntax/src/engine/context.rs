//! **The context of a parser** (`Lean/Parser/Basic.lean`, in Lean's order): `dbgTraceStateFn`,
//! `addQuotDepth`, `suppressInsideQuot`, `withPosition`, `withPositionAfterLinebreak`,
//! `withoutPosition`, `withForbidden`, `mergeForbiddenTks`, `withForbiddens`,
//! `withoutForbidden`, `setExpectedFn` (rules E18, E19, E40, E42, E44).
//!
//! All of them change the **cacheable** part of the context ([`CacheableParserContext`]) for
//! the run of their argument, which is why the parser cache stays valid (its key holds that
//! part).

use crate::format::syntax_array_to_string;
use crate::parser::{
    adapt_cacheable_context_fn, CacheableParserContext, ParserContext, ParserFn, ParserState,
};
use crate::token::leaves::check_tail_linebreak;
use crate::token::Token;
use std::sync::Arc;

/// `dbgTraceStateFn label p` (`Lean/Parser/Basic.lean`): `p`, then the trace Lean prints with
/// `dbg_trace` (label, position, error, what `p` pushed), recorded in
/// [`ParserState::lean_stderr`].
///
/// The `err:` line is `toString` of an `Option Error` (`none` or `(some …)` with Lean's
/// `addParenHeuristic`); the `out:` line is `toString` of the `Array Syntax` that `p` pushed,
/// Lean's syntax formatter at width 120 for each element ([`syntax_array_to_string`], phase 3d).
/// Checked by the oracle cases `dbgtrace-*` and `dbg-*`.
pub fn dbg_trace_state_fn(label: &str, p: ParserFn) -> ParserFn {
    let label = label.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let sz = s.stack_size();
        p(c, s);
        let error = s.error_msg.as_ref().map_or_else(
            || "none".to_owned(),
            |e| format!("(some {})", add_paren_heuristic(&e.to_string())),
        );
        let out = syntax_array_to_string(&s.stx_stack.extract(sz, s.stack_size()));
        s.lean_eprint(format!(
            "{label}\n  pos: {}\n  err: {error}\n  out: {out}",
            s.pos.byte_idx()
        ));
    })
}

/// Lean's `addParenHeuristic` (used by `toString` of `Option`): the text unchanged when it
/// starts with a bracket or has no whitespace, else in parentheses.
pub fn add_paren_heuristic(s: &str) -> String {
    if ["(", "[", "{", "#["].iter().any(|p| s.starts_with(p)) || !s.chars().any(char::is_whitespace)
    {
        s.to_owned()
    } else {
        format!("({s})")
    }
}

/// `addQuotDepth i p`'s function: `p` with the quotation depth changed by `i` (not below 0).
pub fn add_quot_depth_fn(i: i64, p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| {
            let depth = i64::try_from(c.quot_depth).unwrap_or(i64::MAX);
            CacheableParserContext {
                quot_depth: usize::try_from(depth.saturating_add(i)).unwrap_or(0),
                ..c.clone()
            }
        },
        p,
    )
}

/// `suppressInsideQuot p`'s function: outside quotations (depth 0) `p` runs with
/// `suppressInsideQuot` set.
pub fn suppress_inside_quot_fn(p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        |c: &CacheableParserContext| {
            if c.quot_depth == 0 {
                CacheableParserContext {
                    suppress_inside_quot: true,
                    ..c.clone()
                }
            } else {
                c.clone()
            }
        },
        p,
    )
}

/// `withPosition p`'s function: `p` with the saved position set to the current position.
pub fn with_position_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let pos = s.pos;
        let c = c.map_cacheable(&|cc: &CacheableParserContext| CacheableParserContext {
            saved_pos: Some(pos),
            ..cc.clone()
        });
        p(&c, s);
    })
}

/// `withPositionAfterLinebreak p`'s function: like [`with_position_fn`] when the top of the stack
/// ends with whitespace containing a line break; otherwise `p` in the unchanged context.
pub fn with_position_after_linebreak_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let prev = s.stack_back();
        if check_tail_linebreak(&prev, c.input.input_string()) {
            let pos = s.pos;
            let c = c.map_cacheable(&|cc: &CacheableParserContext| CacheableParserContext {
                saved_pos: Some(pos),
                ..cc.clone()
            });
            p(&c, s);
        } else {
            p(c, s);
        }
    })
}

/// `withoutPosition p`'s function: `p` without saved position.
pub fn without_position_fn(p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        |c: &CacheableParserContext| CacheableParserContext {
            saved_pos: None,
            ..c.clone()
        },
        p,
    )
}

/// `withForbidden tk p`'s function: `p` with `tk` added to the forbidden tokens (unless it is
/// there already).
pub fn with_forbidden_fn(tk: Token, p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| {
            if c.forbidden_tks.contains(&tk) {
                c.clone()
            } else {
                let mut tks: Vec<Token> = c.forbidden_tks.to_vec();
                tks.push(tk.clone());
                CacheableParserContext {
                    forbidden_tks: tks.into(),
                    ..c.clone()
                }
            }
        },
        p,
    )
}

/// The private `mergeForbiddenTks init tks`: `init` with the tokens of `tks` it does not hold
/// appended (membership tested against `init` only; the tokens of `tks` are distinct).
pub fn merge_forbidden_tks(init: &[Token], tks: &[Token]) -> Vec<Token> {
    let mut ts: Vec<Token> = init.to_vec();
    for tk in tks {
        if !init.contains(tk) {
            ts.push(tk.clone());
        }
    }
    ts
}

/// `withForbiddens tks p`'s function: `p` with every token of `tks` forbidden as well.
pub fn with_forbiddens_fn(tks: Arc<[Token]>, p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| {
            let forbidden_tks: Arc<[Token]> = if c.forbidden_tks.is_empty() {
                tks.clone()
            } else {
                merge_forbidden_tks(&c.forbidden_tks, &tks).into()
            };
            CacheableParserContext {
                forbidden_tks,
                ..c.clone()
            }
        },
        p,
    )
}

/// `withoutForbidden p`'s function: `p` with no forbidden token.
pub fn without_forbidden_fn(p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        |c: &CacheableParserContext| CacheableParserContext {
            forbidden_tks: Arc::from(Vec::<Token>::new()),
            ..c.clone()
        },
        p,
    )
}

/// `setExpectedFn expected p`: `p`; on failure the expected list of its error is replaced by
/// `expected`.
pub fn set_expected_fn(expected: Vec<String>, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if let Some(error) = s.error_msg.as_mut() {
            error.expected = expected.clone();
        }
    })
}
