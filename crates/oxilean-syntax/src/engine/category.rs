//! **Categories: the first-token index, the Pratt loop and the longest match** (phase 3b; the
//! second half of `Lean/Parser/Basic.lean` and `categoryParserFnImpl` of
//! `Lean/Parser/Extension.lean`; rules E5, E21, E23, E24, E25, E29).
//!
//! | here | Lean |
//! |---|---|
//! | [`indexed`] | `indexed` (the three [`LeadingIdentBehavior`]s) |
//! | [`run_longest_match_parser`], [`longest_match_step`], [`longest_match_mk_result`], [`longest_match_fn`] | the functions of the same names (`invalidLongestMatchParser` inside the first) |
//! | [`leading_parser_aux`], [`leading_parser`] | `leadingParserAux` (with its private `mkResult`), `leadingParser` |
//! | [`trailing_loop`] | `trailingLoopStep`, `trailingLoop` (a `partial def` in Lean, a loop here) |
//! | [`pratt_parser`] | `prattParser` |
//! | [`category_parser_fn_impl`] | `categoryParserFnImpl` (with the `syntax` → `stx` "temporary hack") |
//!
//! The candidates are taken **by reference** from the tables of the environment view in the
//! order the tables hold them (newest first); nothing here reorders them. Leading candidates
//! are the unindexed list followed by the indexed one, trailing candidates the indexed list
//! followed by the unindexed one, as Lean concatenates them.
//!
//! The antiquotation of a category (`mkCategoryAntiquotParserFn catName`, tried first by
//! `leadingParser` at a `$`, phase 3c) is the environment's
//! ([`crate::parser::ParserEnv::toolchain_parser`], evaluated from the toolchain's `def`
//! record by [`super::quotation`]). [`category_parser_fn_impl`] passes it as an
//! [`AntiquotParser`] that is asked for the parser only where Lean's `withAntiquotFn` runs it,
//! at a `$`; the parser is a pure value, so building it later than Lean does is not observable.

use super::choice::{with_antiquot_fn, OrElseOnAntiquotBehavior};
use super::faults::{active, EngineFault};
use super::toolchain::ToolchainApp;
use crate::name::Name;
use crate::parser::{
    LeadingIdentBehavior, ParserContext, ParserFn, ParserState, PrattParsingTables, Prec, Prio,
    TableEntry, TokenMap, MAX_PREC,
};
use crate::syntax::{kinds, BytePos, Syntax};
use crate::token::{peek_token, token_fn};
use std::cmp::Ordering;
use std::sync::{Arc, OnceLock};

pub use super::quotation::CATEGORY_ANTIQUOT;

/// `invalidLongestMatchParser`'s message.
pub const INVALID_LONGEST_MATCH: &str =
    "longestMatch parsers must generate exactly one Syntax node";

/// The category `stx` (`categoryParserFnImpl` maps `syntax` to it).
fn stx_name() -> &'static Name {
    static NAME: OnceLock<Name> = OnceLock::new();
    NAME.get_or_init(|| Name::mk_simple("stx"))
}

/// The name `syntax`.
fn syntax_name() -> &'static Name {
    static NAME: OnceLock<Name> = OnceLock::new();
    NAME.get_or_init(|| Name::mk_simple("syntax"))
}

/// The behaviour [`indexed`] uses for identifiers: the category's, except under the planted
/// fault [`EngineFault::IndexWrongIdentBehavior`] (`default` and `symbol` exchanged, `both`
/// read as `default`).
fn effective_behavior(behavior: LeadingIdentBehavior) -> LeadingIdentBehavior {
    if !active(&EngineFault::IndexWrongIdentBehavior) {
        return behavior;
    }
    match behavior {
        LeadingIdentBehavior::Default => LeadingIdentBehavior::Symbol,
        LeadingIdentBehavior::Symbol | LeadingIdentBehavior::Both => LeadingIdentBehavior::Default,
    }
}

/// `indexed map c s behavior`: the entries of `map` filed under the token at the current
/// position (peeked, not consumed: [`peek_token`]).
///
/// * an atom is looked up by its text;
/// * an identifier by `ident` under `default`; under `symbol` by its value, falling back to
///   `ident` when the value has no list; under `both` by its value **and** `ident` (the value's
///   list first), unless the value is `ident` itself (Lean avoids running the same parsers
///   twice);
/// * a node (a literal) by its kind;
/// * anything else gives no entry.
///
/// When the token cannot be read, the state is left as the **failed** token reader left it
/// (Lean returns that state, `s'`) and the list is empty.
pub fn indexed<'t>(
    map: &'t TokenMap<TableEntry>,
    c: &ParserContext,
    s: &mut ParserState,
    behavior: LeadingIdentBehavior,
) -> Vec<&'t TableEntry> {
    let stx = match peek_token(c, s) {
        Ok(stx) => stx,
        Err(_) => return Vec::new(),
    };
    let find = |n: &Name| -> Vec<&'t TableEntry> { map.get(n).iter().collect() };
    let ident = kinds::ident();
    match &stx {
        Syntax::Atom(atom) => find(&Name::mk_simple(&atom.val)),
        Syntax::Ident(id) => match effective_behavior(behavior) {
            LeadingIdentBehavior::Default => find(ident),
            LeadingIdentBehavior::Symbol => {
                if map.contains_key(&id.val) {
                    find(&id.val)
                } else {
                    find(ident)
                }
            }
            LeadingIdentBehavior::Both => {
                if map.contains_key(&id.val) {
                    let mut list = find(&id.val);
                    if id.val != *ident {
                        list.extend(map.get(ident).iter());
                    }
                    list
                } else {
                    find(ident)
                }
            }
        },
        Syntax::Node(node) => find(&node.kind),
        Syntax::Missing => Vec::new(),
    }
}

/// `runLongestMatchParser left? startLhsPrec p`: runs one candidate of a longest match.
///
/// `lhs_prec` starts as `start_lhs_prec` in a trailing context (`left` given; it is pushed
/// first) and as `maxPrec` in a leading one. A candidate must leave exactly one syntax: when it
/// failed with another number, the stack is cut back and `missing` pushed; when it succeeded
/// with another number, it fails with "longestMatch parsers must generate exactly one Syntax
/// node" (`invalidLongestMatchParser`, which pushes `missing` on top of what is there).
pub fn run_longest_match_parser(
    left: Option<&Syntax>,
    start_lhs_prec: Prec,
    p: &ParserFn,
    c: &ParserContext,
    s: &mut ParserState,
) {
    s.lhs_prec = if left.is_some() && !active(&EngineFault::TrailingIgnoresLhsPrec) {
        start_lhs_prec
    } else {
        MAX_PREC
    };
    let start_size = s.stack_size();
    if let Some(left) = left {
        s.push_syntax(left.clone());
    }
    p(c, s);
    if s.stack_size() == start_size + 1 {
        // success or error with the expected number of nodes
    } else if s.has_error() {
        s.shrink_stack(start_size);
        s.push_syntax(Syntax::Missing);
    } else {
        s.mk_error(INVALID_LONGEST_MATCH);
    }
}

/// The score of a candidate: end position (in bytes), success, priority; compared
/// lexicographically.
fn score(s: &ParserState, prio: Prio) -> (usize, u8, Prio) {
    (s.pos.byte_idx(), u8::from(s.error_msg.is_none()), prio)
}

/// `longestMatchStep left? startSize startLhsPrec startPos prevPrio prio p`: runs the next
/// candidate from the start position (the state carries over: caches and recovered errors are
/// those the previous candidate left) and keeps the better of the previous result and the new
/// one. Returns the priority of what is kept.
///
/// * the new score is higher: the new result alone (`keepNewError`);
/// * lower: back to the previous result (`keepPrevError`);
/// * equal: both successful results stay on the stack (a choice later) with `lhsPrec` the
///   minimum of the two; or both errors are merged (`mergeErrors`).
#[allow(clippy::too_many_arguments)]
pub fn longest_match_step(
    left: Option<&Syntax>,
    start_size: usize,
    start_lhs_prec: Prec,
    start_pos: BytePos,
    prev_prio: Prio,
    prio: Prio,
    p: &ParserFn,
    c: &ParserContext,
    s: &mut ParserState,
) -> Prio {
    let previous_score = score(s, prev_prio);
    let prev_error_msg = s.error_msg.clone();
    let prev_stop_pos = s.pos;
    let prev_size = s.stack_size();
    let prev_lhs_prec = s.lhs_prec;
    s.restore(prev_size, start_pos);
    run_longest_match_parser(left, start_lhs_prec, p, c, s);
    match previous_score.cmp(&score(s, prio)) {
        Ordering::Less => {
            s.keep_new_error(start_size);
            prio
        }
        Ordering::Greater => {
            s.keep_prev_error(prev_size, prev_stop_pos, prev_error_msg, prev_lhs_prec);
            prev_prio
        }
        Ordering::Equal => match prev_error_msg {
            None if active(&EngineFault::LongestMatchFirstOnTie) => {
                s.keep_prev_error(prev_size, prev_stop_pos, None, prev_lhs_prec);
                prev_prio
            }
            None => {
                s.lhs_prec = s.lhs_prec.min(prev_lhs_prec);
                prio
            }
            Some(old_error) => {
                s.merge_errors(prev_size, &old_error);
                prio
            }
        },
    }
}

/// `longestMatchMkResult startSize s`: more than one result left on the stack becomes a
/// `choice` node of them, in candidate order.
pub fn longest_match_mk_result(start_size: usize, s: &mut ParserState) {
    if s.stack_size() > start_size + 1 {
        s.mk_node(kinds::choice().clone(), start_size);
    }
}

/// `longestMatchFn left? ps`: the candidates `ps` (parser and priority, in Lean's order) as a
/// longest match.
///
/// * no candidate: "longestMatch: empty list";
/// * one candidate: run directly ([`run_longest_match_parser`] with the current `lhs_prec`), no
///   score bookkeeping;
/// * otherwise every candidate from the same start ([`longest_match_step`]), then
///   [`longest_match_mk_result`].
pub fn longest_match_fn(
    left: Option<&Syntax>,
    ps: &[&TableEntry],
    c: &ParserContext,
    s: &mut ParserState,
) {
    match ps {
        [] => s.mk_error("longestMatch: empty list"),
        [p] => {
            let lhs_prec = s.lhs_prec;
            run_longest_match_parser(left, lhs_prec, &p.parser.func, c, s);
        }
        [p, rest @ ..] => {
            let start_size = s.stack_size();
            let start_lhs_prec = s.lhs_prec;
            let start_pos = s.pos;
            run_longest_match_parser(left, start_lhs_prec, &p.parser.func, c, s);
            let mut prev_prio = p.prio;
            for q in rest {
                prev_prio = longest_match_step(
                    left,
                    start_size,
                    start_lhs_prec,
                    start_pos,
                    prev_prio,
                    q.prio,
                    &q.parser.func,
                    c,
                    s,
                );
            }
            longest_match_mk_result(start_size, s);
        }
    }
}

/// `leadingParserAux kind tables behavior`: the leading parsers of the category at this
/// position, as a longest match.
///
/// The candidates are `leadingParsers ++ indexed leadingTable`. With none, the token is read
/// and reported as unexpected (`mkUnexpectedTokenError (toString kind)`, which moves back to
/// the token's start: the failure does not consume). A token that cannot be read fails with
/// the token reader's error. More than one result left (should a candidate break the "exactly
/// one" rule) is wrapped in a `null` node (the private `mkResult`).
pub fn leading_parser_aux(
    kind: &Name,
    tables: &PrattParsingTables,
    behavior: LeadingIdentBehavior,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let ini_sz = s.stack_size();
    let indexed_ps = indexed(&tables.leading_table, c, s, behavior);
    if s.has_error() {
        return;
    }
    let mut ps: Vec<&TableEntry> = tables.leading_parsers.iter().collect();
    ps.extend(indexed_ps);
    if ps.is_empty() {
        let kind_text = kind.to_string();
        token_fn(std::slice::from_ref(&kind_text), c, s);
        if s.has_error() {
            return;
        }
        s.mk_unexpected_token_error(&kind_text, BytePos::ZERO);
        return;
    }
    longest_match_fn(None, &ps, c, s);
    if s.stack_size() != ini_sz + 1 {
        s.mk_node(kinds::null().clone(), ini_sz);
    }
}

/// The `antiquotParser` argument of [`leading_parser`] and [`pratt_parser`].
#[derive(Clone, Copy)]
pub enum AntiquotParser<'a> {
    /// A given parser function.
    Fn(&'a ParserFn),
    /// `mkCategoryAntiquotParserFn kind` of the environment in the context
    /// ([`crate::parser::ParserEnv::toolchain_parser`] of
    /// [`crate::engine::toolchain::ToolchainApp::category_antiquot`]), asked for when it runs.
    Category(&'a Name),
}

impl AntiquotParser<'_> {
    /// The parser function.
    fn get(self, c: &ParserContext) -> ParserFn {
        match self {
            AntiquotParser::Fn(f) => f.clone(),
            AntiquotParser::Category(kind) => c
                .module
                .env
                .toolchain_parser(&ToolchainApp::category_antiquot((*kind).clone())),
        }
    }
}

/// `leadingParser kind tables behavior antiquotParser`: at a `$`, the antiquotation parser
/// first, with the `acceptLhs` behaviour (after an antiquotation the leading parsers are not
/// tried again); otherwise [`leading_parser_aux`].
pub fn leading_parser(
    kind: &Name,
    tables: &PrattParsingTables,
    behavior: LeadingIdentBehavior,
    antiquot_parser: AntiquotParser<'_>,
    c: &ParserContext,
    s: &mut ParserState,
) {
    if c.input.get(s.pos) == '$' {
        // `withAntiquotFn` tries the antiquotation only here. The leading parsers are run
        // through a function value so that `orelseFnCore` can call them; it finds the tables
        // again in the same environment (the context does not change in between), so that
        // they are not copied.
        let kind = kind.clone();
        let aux: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
            let env = c.module.env.clone();
            match env.category(&kind) {
                Some(cat) => leading_parser_aux(&kind, &cat.tables, behavior, c, s),
                None => s.mk_unexpected_error(
                    &format!("unknown parser category '{kind}'"),
                    Vec::new(),
                    true,
                ),
            }
        });
        let _ = tables;
        let antiquot = antiquot_parser.get(c);
        if active(&EngineFault::CategoryAntiquotAfterParsers) {
            // Planted fault (G-o): the category's leading parsers first, the antiquotation only
            // when they fail.
            super::choice::orelse_fn(aux, antiquot)(c, s);
            return;
        }
        with_antiquot_fn(antiquot, aux, OrElseOnAntiquotBehavior::AcceptLhs)(c, s);
    } else {
        leading_parser_aux(kind, tables, behavior, c, s);
    }
}

/// `trailingLoop tables`: after a leading parser, the trailing parsers as long as one applies.
///
/// Each round peeks the token and takes `indexed trailingTable` (always with behaviour
/// `default`) followed by `trailingParsers`; the left-hand side is popped and the candidates
/// run as a longest match with it (`trailingLoopStep`). The loop ends with success when the
/// token cannot be read (the state is restored: the error is reported where the next leading
/// position is parsed), when there is no candidate, and when the candidates fail **without
/// consuming** (the left-hand side is pushed back: precedence failures end the loop silently).
/// A consuming failure is the result.
pub fn trailing_loop(tables: &PrattParsingTables, c: &ParserContext, s: &mut ParserState) {
    loop {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        let indexed_ps = indexed(&tables.trailing_table, c, s, LeadingIdentBehavior::Default);
        if s.has_error() {
            s.restore(ini_sz, ini_pos);
            return;
        }
        if indexed_ps.is_empty() && tables.trailing_parsers.is_empty() {
            return;
        }
        let left = s.stack_back();
        s.pop_syntax();
        let mut ps = indexed_ps;
        ps.extend(tables.trailing_parsers.iter());
        longest_match_fn(Some(&left), &ps, c, s);
        if s.has_error() {
            if s.pos == ini_pos {
                s.restore(ini_sz.saturating_sub(1), ini_pos);
                s.push_syntax(left);
            }
            return;
        }
    }
}

/// `prattParser kind tables behavior antiquotParser`: [`leading_parser`], then, if it
/// succeeded, [`trailing_loop`].
pub fn pratt_parser(
    kind: &Name,
    tables: &PrattParsingTables,
    behavior: LeadingIdentBehavior,
    antiquot_parser: AntiquotParser<'_>,
    c: &ParserContext,
    s: &mut ParserState,
) {
    leading_parser(kind, tables, behavior, antiquot_parser, c, s);
    if s.has_error() {
        return;
    }
    trailing_loop(tables, c, s);
}

/// `categoryParserFnImpl catName`: the Pratt parser of the category `cat_name` of the
/// environment in the context (`syntax` read as `stx`); "unknown parser category 'x'" when the
/// environment has no such category.
pub fn category_parser_fn_impl(cat_name: &Name, c: &ParserContext, s: &mut ParserState) {
    let cat_name = if cat_name == syntax_name() {
        stx_name()
    } else {
        cat_name
    };
    let env = c.module.env.clone();
    match env.category(cat_name) {
        Some(cat) => pratt_parser(
            cat_name,
            &cat.tables,
            cat.behavior,
            AntiquotParser::Category(cat_name),
            c,
            s,
        ),
        None => s.mk_unexpected_error(
            &format!("unknown parser category '{cat_name}'"),
            Vec::new(),
            true,
        ),
    }
}
