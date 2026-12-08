//! The leaf tactics implemented on the structured call, and their shared helpers.
//!
//! Which tactics are here, and what they follow (observed in the oracle records of real Lean):
//! - `intro` / `intros` (`leaf_intro`): the bound variable becomes a named local (a free
//!   variable), never a loose `#0`; `_` and the names `intros` invents are inaccessible (`a✝`);
//! - `exact`, `apply`, `refine`, `constructor`, `left`, `right`, `exists`
//!   (`leaf_apply`): term arguments elaborated against the goal, new goals for what
//!   unification leaves (Lean's tags: a single new goal keeps the parent's tag; several get the
//!   binder name, under the parent's tag; unnamed `?_` holes of `refine` get `refine_<i>`);
//! - `cases`, `rcases`, `obtain` (`leaf_cases`): one goal per constructor, tagged with
//!   its name, the case split hypothesis replaced by the constructor's fields (named, or
//!   inaccessible), alternatives run on their goal;
//! - `rw` / `rewrite` (`leaf_rw`): the first instance of each rule's left side replaced
//!   everywhere, side goals for the rule's open hypotheses, `rw` closing with `rfl`;
//! - `have`, `show`, `specialize`, `assumption`, `rfl`, `sorry`, `skip` (`leaf_misc`);
//! - `trivial` (`leaf_trivial`): Lean's macro alternatives that OxiLean has, else unsupported.
//!
//! Without a term elaborator (the string entry [`crate::tactic::eval_tactic`]) only the tactics
//! that need none are taken here; the rest go to the leaf dispatcher
//! [`crate::tactic::eval_tactic_leaf`].

use super::render;
use super::walker::{LeafError, StepCtx, Walker};
use crate::tactic::{Goal, TacticError, TacticState};
use oxilean_kernel::{Expr, Name};
use oxilean_parse::{Located, Parser, Span, SurfaceExpr, TacticArg, TacticCall, TacticNode};

/// The tactic names `Walker::structured` implements (some only with a term elaborator).
pub const STRUCTURED: &[&str] = &[
    "intro",
    "intros",
    "rename_i",
    "assumption",
    "rfl",
    "sorry",
    "admit",
    "skip",
    "trace_state",
    "trivial",
    "constructor",
    "left",
    "right",
    "exact",
    "apply",
    "refine",
    "exists",
    "have",
    "show",
    "specialize",
    "cases",
    "induction",
    "rcases",
    "obtain",
    "rw",
    "rewrite",
];

/// The result of a leaf tactic.
pub(super) type LeafResult = Result<TacticState, LeafError>;

/// A failure of a leaf tactic with `message` that no certificate backs: at the boundary of
/// [`super::Walker::run_call`] the step becomes the named outcome "OxiLean could not check this
/// step" (the default of every failure; a failure Lean certainly shares is built with a
/// certificate of [`crate::verdict`] instead).
pub(super) fn not_checked(message: impl Into<String>) -> LeafError {
    LeafError::Tactic(TacticError::InvalidArg(message.into()))
}

/// The main goal of `state`.
pub(super) fn main_goal(state: &TacticState) -> Result<&Goal, LeafError> {
    state
        .goals
        .first()
        .ok_or(LeafError::Tactic(TacticError::NoGoals))
}

/// `state` with its main goal replaced by `goals`.
pub(super) fn replace_main(state: &TacticState, goals: Vec<Goal>) -> TacticState {
    let mut out = state.clone();
    let rest: Vec<Goal> = out.goals.drain(..).skip(1).collect();
    out.goals = goals;
    out.goals.extend(rest);
    out
}

/// A goal like `parent` with target `target` (a new metavariable).
pub(super) fn with_target(parent: &Goal, target: Expr) -> Goal {
    let mut g = parent.clone();
    g.target = target;
    g.mvar_id = crate::tactic::functions::fresh_mvar_id();
    g
}

/// `parent` appended with `child` as Lean's `Name.append` does for case tags.
pub(super) fn append_tag(parent: Option<&str>, child: Option<&str>) -> Option<String> {
    match (parent, child) {
        (Some(p), Some(c)) => Some(format!("{p}.{c}")),
        (Some(p), None) => Some(p.to_string()),
        (None, Some(c)) => Some(c.to_string()),
        (None, None) => None,
    }
}

/// The case tag of `goal` in the `case <tag>` form [`Goal::tag`] stores.
pub(super) fn set_tag(goal: &mut Goal, tag: Option<String>) {
    goal.tag = tag.map(|t| format!("case {t}"));
}

/// The term arguments of `call`.
pub(super) fn terms(call: &TacticCall) -> Vec<&Located<SurfaceExpr>> {
    call.args
        .iter()
        .filter_map(|a| match a {
            TacticArg::Term(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// The term argument of `call`: the parsed one, or, when the tactic parser kept the argument as
/// tokens (a term with synthetic holes, which the term parser does not read), the text from the
/// first argument to the last parsed here.
pub(super) fn term_arg(
    node: &TacticNode,
    call: &TacticCall,
) -> Result<Located<SurfaceExpr>, LeafError> {
    if let Some(t) = terms(call).into_iter().next() {
        return Ok(t.clone());
    }
    let span_of = |a: &TacticArg| -> Option<(usize, usize)> {
        match a {
            TacticArg::Term(t) => Some((t.span.start, t.span.end)),
            TacticArg::Token(t) => Some((t.span.start, t.span.end)),
            TacticArg::By(b) => Some((b.span.start, b.span.end)),
            TacticArg::Seq(_) | TacticArg::Alt(_) => None,
        }
    };
    let spans: Vec<(usize, usize)> = call.args.iter().filter_map(span_of).collect();
    match (spans.first(), spans.last()) {
        (Some((start, _)), Some((_, end))) => parse_between(node, *start, *end),
        _ => Err(not_checked(format!("{}: expected a term", call.name))),
    }
}

/// The token arguments of `call`.
pub(super) fn tokens(call: &TacticCall) -> Vec<&Located<String>> {
    call.args
        .iter()
        .filter_map(|a| match a {
            TacticArg::Token(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// `text` with each synthetic hole (`?_`, `?x`: a `?` not ending an identifier, followed by `_`
/// or an identifier) spelled as the natural hole `_` padded to the same length, so the term
/// parser (which has no syntax for them) reads it and every offset stays. The term elaborator
/// tells the two apart again by the source text at the hole (a `?` there).
pub(super) fn mask_synthetic_holes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '\'' || c == '!' || c == '?';
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let after_ident = i > 0 && ident(chars[i - 1]) && chars[i - 1] != '?';
        let next_ok = chars
            .get(i + 1)
            .is_some_and(|n| *n == '_' || n.is_alphabetic());
        if c == '?' && !after_ident && next_ok {
            let mut j = i + 1;
            while j < chars.len()
                && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '\'')
            {
                j += 1;
            }
            out.push('_');
            out.extend(std::iter::repeat_n(' ', j - i - 1));
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The term written between character offsets `from` and `to` of the source, inside the text of
/// `node`, parsed with spans that are offsets into the source (the text is parsed after `from`
/// blanks, so the parser counts from the start of the source; synthetic holes masked, see
/// [`mask_synthetic_holes`]).
pub(super) fn parse_between(
    node: &TacticNode,
    from: usize,
    to: usize,
) -> Result<Located<SurfaceExpr>, LeafError> {
    let base = node.span.start;
    let text: String = node
        .text
        .chars()
        .skip(from.saturating_sub(base))
        .take(to.saturating_sub(from))
        .collect();
    if text.trim().is_empty() {
        return Err(not_checked("expected a term"));
    }
    let padded = format!("{}{}", " ".repeat(from), mask_synthetic_holes(&text));
    let mut parser = Parser::from_source(&padded);
    // A term that stops at a token of Lean's table OxiLean's parser does not read is one Lean
    // reads on: the step is the named outcome "unsupported", not a failure of the proof.
    let unread = |token: &str| {
        let message = format!(
            "{}: OxiLean cannot read the term `{}`",
            oxilean_parse::tokens::lean_table::unread_token_message(token),
            text.trim()
        );
        super::term::note_term_unsupported(&message);
        not_checked(message)
    };
    let term = match parser.parse_expr() {
        Ok(term) => term,
        Err(e) => {
            let message = e.message();
            let covering = unread_token_covering(&padded, from, e.span.start);
            if let Some(token) = unread_token_named(&message).or(covering) {
                return Err(unread(&token));
            }
            return Err(not_checked(format!(
                "cannot read the term `{}`: {message}",
                text.trim()
            )));
        }
    };
    if !parser.is_eof() {
        if let Some(token) = parser.unread_token_here() {
            return Err(unread(&token));
        }
        return Err(not_checked(format!(
            "cannot read the term `{}`",
            text.trim()
        )));
    }
    Ok(term)
}

/// The token of Lean's table OxiLean's parser does not read that covers character offset `at`
/// of `text` (starting at `from` or later): a parse error inside it (`<|`, lexed `<` `|`, fails
/// at the `|`) is one at that token.
fn unread_token_covering(text: &str, from: usize, at: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    // The first token of Lean's that covers `at` decides (`<|>` is read; its tail `|>` is not
    // a token there).
    let row = (from.max(at.saturating_sub(3))..=at.min(chars.len()))
        .filter_map(|p| {
            let rest: String = chars[p..].iter().collect();
            let row = oxilean_parse::tokens::lean_table::longest_lean_token(&rest)?;
            (p + row.text.chars().count() > at).then_some(row)
        })
        .next()?;
    (!row.is_read()).then(|| row.text.clone())
}

/// The token a parse error names as one OxiLean's parser does not read
/// (`oxilean_parse::tokens::lean_table::unread_token_message`), anywhere in `message`.
fn unread_token_named(message: &str) -> Option<String> {
    let probe = oxilean_parse::tokens::lean_table::unread_token_message("\u{0}");
    let (prefix, suffix) = probe.split_once('\u{0}')?;
    let start = message.find(prefix)? + prefix.len();
    let len = message[start..].find(suffix)?;
    Some(message[start..start + len].to_string())
}

/// The span of the source text of `node` (for the term elaborator's hole detection).
pub(super) fn source_of(node: &TacticNode) -> (&str, &Span) {
    (&node.text, &node.span)
}

/// `expr` printed in the context of `goal`.
pub(super) fn show_expr(walker: &Walker<'_, '_>, goal: &Goal, expr: &Expr) -> String {
    render::print_in_goal(walker.env, goal, expr)
}

/// The hypothesis named `name` of `goal` (the latest of that name): its index.
pub(super) fn find_hyp(goal: &Goal, name: &str) -> Option<usize> {
    goal.hypotheses
        .iter()
        .rposition(|(n, _)| n.to_string() == name)
}

/// The name a binder gives a local (`_`, the parser's name for an arrow's binder, is Lean's `a`).
pub(super) fn binder_base(name: &Name) -> String {
    let s = name.to_string();
    if s == "_" || s.is_empty() {
        "a".to_string()
    } else {
        s
    }
}

impl Walker<'_, '_> {
    /// The structured implementation of `call`, when there is one.
    pub(super) fn structured(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
    ) -> Option<LeafResult> {
        let with_terms = self.elab.available();
        let result = match call.name.as_str() {
            "intro" => self.tac_intro(state, node, call, step),
            "intros" => self.tac_intros(state, call),
            "rename_i" => self.tac_rename_i(state, call),
            "assumption" => self.tac_assumption(state),
            "rfl" => self.tac_rfl(state),
            "sorry" | "admit" => self.tac_sorry(state, node),
            "skip" => Ok(state.clone()),
            // `trace_state` logs the goals as information and changes nothing.
            "trace_state" => Ok(state.clone()),
            "trivial" => self.tac_trivial(state),
            "constructor" => self.tac_constructor(state),
            "left" => self.tac_nth_constructor(state, "left", 0),
            "right" => self.tac_nth_constructor(state, "right", 1),
            "exact" if with_terms => self.tac_exact(state, node, call),
            "apply" if with_terms => self.tac_apply(state, node, call),
            "refine" if with_terms => self.tac_refine(state, node, call),
            "exists" if with_terms => self.tac_exists(state, node, call),
            "have" if with_terms => self.tac_have(state, node, call),
            "show" if with_terms => self.tac_show(state, node, call),
            "specialize" if with_terms => self.tac_specialize(state, node, call),
            "cases" if with_terms => self.tac_cases(state, node, call, step),
            "induction" if with_terms => self.tac_induction(state, node, call, step),
            "rcases" if with_terms => self.tac_rcases(state, node, call),
            "obtain" if with_terms => self.tac_obtain(state, node, call),
            "rw" if with_terms => self.tac_rewrite(state, node, call, true, step),
            "rewrite" if with_terms => self.tac_rewrite(state, node, call, false, step),
            _ => {
                debug_assert!(!STRUCTURED.contains(&call.name.as_str()) || !with_terms);
                return None;
            }
        };
        Some(result)
    }
}
