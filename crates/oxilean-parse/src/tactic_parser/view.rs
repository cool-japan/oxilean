//! [`TacticExpr`]: a semantic view of a parsed tactic sequence.
//!
//! The tactics are parsed once, by the tactic-block parser of the term parser
//! (`parser_impl/types/tactic_block.rs`, results in [`super::block`]); [`TacticParser`] runs that
//! parser over its tokens and converts the result here. The view names the tactics OxiLean knows
//! (`intro`, `exact`, `rw`, `simp`, `cases`, …) and keeps their arguments as text.
//!
//! The rule of the conversion: a tactic gets its own variant only when the variant holds all of
//! it; anything else (an unknown tactic, `rw […] at h`, `cases … using r`, a pattern after
//! `have` …) is [`TacticExpr::WithArgs`] with every argument, or [`TacticExpr::Basic`] when it has
//! none. Argument texts are the tokens' spellings, joined with one space where the source had
//! whitespace between them (`⟨a, b⟩`, `Nat.succ n`).
//!
//! [`TacticParser`]: super::TacticParser

use super::block::{AltRhs, TacticArg, TacticBlock, TacticCall, TacticKind, TacticNode, TacticSeq};
use super::types::{
    CalcStep, CaseArm, ConvSide, RewriteRule, SimpArgs, TacticExpr, TacticLocation,
};
use crate::parser_impl::types::spell_token;
use crate::tokens::{Span, Token, TokenKind};

/// Relation symbols that separate the two sides of a `calc` step.
const CALC_RELATIONS: &[&str] = &[
    "=", "≠", "<", ">", "≤", "≥", "<=", ">=", "↔", "∣", "≡", "⊆", "⊂", "⊇", "⊃", "→", "≃", "≅",
    "∈", "∉", "≈", "==", "!=", "⟶",
];

/// The tokens a view is built from (the tokens the tactics were parsed from).
pub(crate) struct ViewTokens<'t> {
    tokens: &'t [Token],
}

impl<'t> ViewTokens<'t> {
    pub(crate) fn new(tokens: &'t [Token]) -> Self {
        Self { tokens }
    }
    /// The tokens that lie inside the character range `start..end`, in order.
    fn within(&self, start: usize, end: usize) -> Vec<&'t Token> {
        self.tokens
            .iter()
            .filter(|t| t.kind != TokenKind::Eof && t.span.start >= start && t.span.end <= end)
            .collect()
    }
}

/// The text of `toks`: their spellings, one space where the source had a gap between two of them.
fn join(toks: &[&Token]) -> String {
    let mut out = String::new();
    let mut prev_end: Option<usize> = None;
    for tok in toks {
        if prev_end.is_some_and(|end| end < tok.span.start) {
            out.push(' ');
        }
        out.push_str(&spell_token(&tok.kind));
        prev_end = Some(tok.span.end);
    }
    out
}

fn is_open(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LBrace
            | TokenKind::LAngle
            | TokenKind::LStrictBrace
    )
}

fn is_close(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
            | TokenKind::RAngle
            | TokenKind::RStrictBrace
    )
}

/// The arguments as written, one entry per argument: a bracketed group, or tokens that touch,
/// are one entry; whitespace outside brackets separates entries.
fn atoms(toks: &[&Token]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Vec<&Token> = Vec::new();
    let mut depth = 0usize;
    for tok in toks {
        let gap = current
            .last()
            .is_some_and(|prev| prev.span.end < tok.span.start);
        if depth == 0 && gap {
            out.push(join(&current));
            current.clear();
        }
        current.push(tok);
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.saturating_sub(1);
        }
    }
    if !current.is_empty() {
        out.push(join(&current));
    }
    out
}

/// `toks` split at the top-level tokens for which `is_sep` holds (the separators dropped).
fn split_top<'a>(toks: &[&'a Token], is_sep: impl Fn(&Token) -> bool) -> Vec<Vec<&'a Token>> {
    let mut out = vec![Vec::new()];
    let mut depth = 0usize;
    for &tok in toks {
        if depth == 0 && is_sep(tok) {
            out.push(Vec::new());
            continue;
        }
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.saturating_sub(1);
        }
        if let Some(last) = out.last_mut() {
            last.push(tok);
        }
    }
    out
}

/// The tokens strictly inside the bracket group that `toks` is (its first token opens it and its
/// last token closes it), or `None`.
fn inside_group<'a>(toks: &[&'a Token], open: TokenKind) -> Option<Vec<&'a Token>> {
    let (first, rest) = toks.split_first()?;
    if first.kind != open {
        return None;
    }
    let (last, inner) = rest.split_last()?;
    if !is_close(&last.kind) {
        return None;
    }
    let mut depth = 0usize;
    for tok in inner {
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
        }
    }
    Some(inner.to_vec())
}

fn is_ident(tok: &Token, word: &str) -> bool {
    matches!(&tok.kind, TokenKind::Ident(s) if s == word)
}

fn is_simple_name(tok: &Token) -> bool {
    matches!(tok.kind, TokenKind::Ident(_) | TokenKind::Underscore)
}

impl TacticExpr {
    /// The view of a tactic sequence: one tactic gives its view, several give left-nested
    /// [`TacticExpr::Seq`]; a bracketed sequence `{ … }` is a [`TacticExpr::Block`] of its
    /// tactics. With `located`, every tactic's view is wrapped in [`TacticExpr::Located`] with
    /// the line and column of its first token.
    pub(crate) fn from_seq(seq: &TacticSeq, toks: &ViewTokens<'_>, located: bool) -> TacticExpr {
        let items: Vec<TacticExpr> = seq
            .items
            .iter()
            .map(|n| TacticExpr::from_node(n, toks, located))
            .collect();
        if seq.kind == super::block::SeqKind::Bracketed {
            return TacticExpr::Block(items);
        }
        let mut iter = items.into_iter();
        let Some(first) = iter.next() else {
            return TacticExpr::Block(Vec::new());
        };
        iter.fold(first, |acc, next| {
            TacticExpr::Seq(Box::new(acc), Box::new(next))
        })
    }

    /// The view of one tactic (see the module documentation).
    pub(crate) fn from_node(node: &TacticNode, toks: &ViewTokens<'_>, located: bool) -> TacticExpr {
        let view = match &node.kind {
            TacticKind::Call(call) => call_view(node, call, toks, located),
            TacticKind::Then(a, b) => TacticExpr::AllGoals(
                Box::new(TacticExpr::from_node(a, toks, located)),
                Box::new(TacticExpr::from_node(b, toks, located)),
            ),
            TacticKind::Focus(seq) => {
                TacticExpr::Focus(1, Box::new(TacticExpr::from_seq(seq, toks, located)))
            }
            TacticKind::Case { primed, tags, body } => TacticExpr::Case {
                primed: *primed,
                tags: tags.iter().map(|t| t.value.clone()).collect(),
                body: Box::new(TacticExpr::from_seq(body, toks, located)),
            },
            TacticKind::Next { binders, body } => TacticExpr::Next(
                binders.iter().map(|t| t.value.clone()).collect(),
                Box::new(TacticExpr::from_seq(body, toks, located)),
            ),
            TacticKind::First(alts) => TacticExpr::First(
                alts.iter()
                    .map(|s| TacticExpr::from_seq(s, toks, located))
                    .collect(),
            ),
            TacticKind::Try(seq) => {
                TacticExpr::Try(Box::new(TacticExpr::from_seq(seq, toks, located)))
            }
            TacticKind::Repeat(seq) => {
                TacticExpr::Repeat(Box::new(TacticExpr::from_seq(seq, toks, located)))
            }
            TacticKind::AllGoals(seq) => {
                TacticExpr::All(Box::new(TacticExpr::from_seq(seq, toks, located)))
            }
            TacticKind::AnyGoals(seq) => {
                TacticExpr::Any(Box::new(TacticExpr::from_seq(seq, toks, located)))
            }
            TacticKind::Paren(seq) => TacticExpr::from_seq(seq, toks, located),
            TacticKind::Nested(seq) => TacticExpr::Block(
                seq.items
                    .iter()
                    .map(|n| TacticExpr::from_node(n, toks, located))
                    .collect(),
            ),
            TacticKind::Bare => TacticExpr::Basic(node.text.clone()),
        };
        if located {
            TacticExpr::Located(
                Box::new(view),
                TacticLocation {
                    line: node.span.line,
                    column: node.span.column,
                    name: node.name().to_string(),
                },
            )
        } else {
            view
        }
    }

    /// This view without [`TacticExpr::Located`] wrappers, at every depth.
    pub fn strip_locations(&self) -> TacticExpr {
        let s = |e: &TacticExpr| Box::new(e.strip_locations());
        match self {
            TacticExpr::Located(inner, _) => inner.strip_locations(),
            TacticExpr::Seq(a, b) => TacticExpr::Seq(s(a), s(b)),
            TacticExpr::Alt(a, b) => TacticExpr::Alt(s(a), s(b)),
            TacticExpr::AllGoals(a, b) => TacticExpr::AllGoals(s(a), s(b)),
            TacticExpr::Repeat(a) => TacticExpr::Repeat(s(a)),
            TacticExpr::Try(a) => TacticExpr::Try(s(a)),
            TacticExpr::All(a) => TacticExpr::All(s(a)),
            TacticExpr::Any(a) => TacticExpr::Any(s(a)),
            TacticExpr::Focus(n, a) => TacticExpr::Focus(*n, s(a)),
            TacticExpr::First(v) => {
                TacticExpr::First(v.iter().map(|e| e.strip_locations()).collect())
            }
            TacticExpr::Block(v) => {
                TacticExpr::Block(v.iter().map(|e| e.strip_locations()).collect())
            }
            TacticExpr::Cases(t, arms) => TacticExpr::Cases(t.clone(), strip_arms(arms)),
            TacticExpr::Induction(t, arms) => TacticExpr::Induction(t.clone(), strip_arms(arms)),
            TacticExpr::Have(n, ty, b) => TacticExpr::Have(n.clone(), ty.clone(), s(b)),
            TacticExpr::Suffices(n, ty, b) => TacticExpr::Suffices(n.clone(), ty.clone(), s(b)),
            TacticExpr::Obtain(n, b) => TacticExpr::Obtain(n.clone(), s(b)),
            TacticExpr::Conv(side, b) => TacticExpr::Conv(side.clone(), s(b)),
            TacticExpr::Case { primed, tags, body } => TacticExpr::Case {
                primed: *primed,
                tags: tags.clone(),
                body: s(body),
            },
            TacticExpr::Next(names, b) => TacticExpr::Next(names.clone(), s(b)),
            TacticExpr::Calc(steps) => TacticExpr::Calc(
                steps
                    .iter()
                    .map(|st| CalcStep {
                        lhs: st.lhs.clone(),
                        relation: st.relation.clone(),
                        rhs: st.rhs.clone(),
                        justification: st.justification.strip_locations(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

fn strip_arms(arms: &[CaseArm]) -> Vec<CaseArm> {
    arms.iter()
        .map(|a| CaseArm {
            name: a.name.clone(),
            bindings: a.bindings.clone(),
            tactic: a.tactic.strip_locations(),
        })
        .collect()
}

/// The argument tokens of a call: every token after its name, up to the end of the tactic.
fn arg_tokens<'t>(node: &TacticNode, call: &TacticCall, toks: &ViewTokens<'t>) -> Vec<&'t Token> {
    toks.within(call.name_span.end, node.span.end)
}

/// The `by` block argument that starts at `start` (character offset), if any.
fn by_block_at(call: &TacticCall, start: usize) -> Option<&TacticBlock> {
    call.args.iter().find_map(|a| match a {
        TacticArg::By(block) if block.span.start == start => Some(&**block),
        _ => None,
    })
}

/// The proof after `:=` (from token index `at` of `args`): the tactics of a `by` block that is
/// all of it, or `exact` of the term.
fn proof_view(
    call: &TacticCall,
    args: &[&Token],
    toks: &ViewTokens<'_>,
    located: bool,
) -> Option<TacticExpr> {
    let first = args.first()?;
    if first.kind == TokenKind::By {
        let block = by_block_at(call, first.span.start)?;
        if args.last().is_some_and(|t| t.span.end <= block.span.end) {
            return Some(TacticExpr::from_seq(&block.seq, toks, located));
        }
        return None;
    }
    Some(TacticExpr::Exact(join(args)))
}

/// `name [: ty]` before `:=` (or before the end): `None` when it is a pattern. An empty name part
/// is `this`.
fn name_and_type(before: &[&Token]) -> Option<(String, Option<String>)> {
    match before {
        [] => Some(("this".to_string(), None)),
        [colon, ty @ ..] if colon.kind == TokenKind::Colon && !ty.is_empty() => {
            Some(("this".to_string(), Some(join(ty))))
        }
        [name] if is_simple_name(name) => Some((spell_token(&name.kind), None)),
        [name, colon, ty @ ..]
            if is_simple_name(name) && colon.kind == TokenKind::Colon && !ty.is_empty() =>
        {
            Some((spell_token(&name.kind), Some(join(ty))))
        }
        _ => None,
    }
}

/// The index of the first top-level token of `kind` in `toks`.
fn find_top(toks: &[&Token], kind: &TokenKind) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in toks.iter().enumerate() {
        if depth == 0 && tok.kind == *kind {
            return Some(i);
        }
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.saturating_sub(1);
        }
    }
    None
}

fn call_view(
    node: &TacticNode,
    call: &TacticCall,
    toks: &ViewTokens<'_>,
    located: bool,
) -> TacticExpr {
    let args = arg_tokens(node, call, toks);
    let specific = if args.is_empty() {
        nullary_view(&call.name)
    } else {
        special_view(&call.name, call, &args, toks, located)
    };
    if let Some(view) = specific {
        return view;
    }
    if args.is_empty() {
        TacticExpr::Basic(call.name.clone())
    } else {
        TacticExpr::WithArgs(call.name.clone(), atoms(&args))
    }
}

/// The variants of tactics without arguments.
fn nullary_view(name: &str) -> Option<TacticExpr> {
    Some(match name {
        "intro" => TacticExpr::Intro(Vec::new()),
        "intros" => TacticExpr::Intros(Vec::new()),
        "simp" => TacticExpr::Simp(SimpArgs {
            only: false,
            lemmas: Vec::new(),
            config: Vec::new(),
        }),
        "omega" => TacticExpr::Omega,
        "ring" => TacticExpr::Ring,
        "decide" => TacticExpr::Decide,
        "norm_num" => TacticExpr::NormNum,
        "constructor" => TacticExpr::Constructor,
        "left" => TacticExpr::Left,
        "right" => TacticExpr::Right,
        "contradiction" => TacticExpr::Contradiction,
        "exfalso" => TacticExpr::Exfalso,
        "by_contra" => TacticExpr::ByContra(None),
        "assumption" => TacticExpr::Assumption,
        "trivial" => TacticExpr::Trivial,
        "rfl" => TacticExpr::Rfl,
        "tauto" => TacticExpr::Tauto,
        "ac_rfl" => TacticExpr::AcRfl,
        _ => return None,
    })
}

/// The variants of tactics with arguments, when the variant holds all of them.
fn special_view(
    name: &str,
    call: &TacticCall,
    args: &[&Token],
    toks: &ViewTokens<'_>,
    located: bool,
) -> Option<TacticExpr> {
    match name {
        "intro" | "intros" => {
            if call.args.iter().any(|a| matches!(a, TacticArg::Alt(_))) {
                return None;
            }
            let names = atoms(args);
            Some(if name == "intro" {
                TacticExpr::Intro(names)
            } else {
                TacticExpr::Intros(names)
            })
        }
        "apply" => Some(TacticExpr::Apply(join(args))),
        "exact" => Some(TacticExpr::Exact(join(args))),
        "show" => Some(TacticExpr::Show(join(args))),
        "existsi" | "use" | "exists" => Some(TacticExpr::Existsi(join(args))),
        "clear" => Some(TacticExpr::Clear(atoms(args))),
        "revert" => Some(TacticExpr::Revert(atoms(args))),
        "subst" => match atoms(args).as_slice() {
            [one] => Some(TacticExpr::Subst(one.clone())),
            _ => None,
        },
        "by_contra" => match args {
            [h] if is_simple_name(h) => Some(TacticExpr::ByContra(Some(spell_token(&h.kind)))),
            _ => None,
        },
        "rw" | "rewrite" => rewrite_view(args),
        "simp" => simp_view(args),
        "cases" | "induction" => cases_view(name, call, args, toks, located),
        "have" => {
            let assign = find_top(args, &TokenKind::Assign)?;
            let (name, ty) = name_and_type(&args[..assign])?;
            let body = proof_view(call, &args[assign + 1..], toks, located)?;
            Some(TacticExpr::Have(name, ty, Box::new(body)))
        }
        "suffices" => {
            // Lean's `sufficesDecl`: `h : T` (`atomic(binderIdent " : ")`), or the type alone
            // with the hypothesis `this`.
            let by = find_top(args, &TokenKind::By)?;
            let before = &args[..by];
            let (name, ty) = if find_top(before, &TokenKind::Colon).is_some() {
                name_and_type(before)?
            } else if before.is_empty() {
                return None;
            } else {
                ("this".to_string(), Some(join(before)))
            };
            let body = proof_view(call, &args[by..], toks, located)?;
            Some(TacticExpr::Suffices(name, ty, Box::new(body)))
        }
        "let" => match args {
            [x, assign, value @ ..]
                if is_simple_name(x) && assign.kind == TokenKind::Assign && !value.is_empty() =>
            {
                Some(TacticExpr::Let(spell_token(&x.kind), join(value)))
            }
            _ => None,
        },
        "obtain" => {
            let assign = find_top(args, &TokenKind::Assign)?;
            let pattern = &args[..assign];
            if pattern.is_empty() || find_top(pattern, &TokenKind::Colon).is_some() {
                return None;
            }
            let body = proof_view(call, &args[assign + 1..], toks, located)?;
            Some(TacticExpr::Obtain(join(pattern), Box::new(body)))
        }
        "rcases" => {
            let with = find_top(args, &TokenKind::With)?;
            let target = &args[..with];
            let pats = &args[with + 1..];
            if target.is_empty() || pats.is_empty() {
                return None;
            }
            let alternatives = split_top(pats, |t| t.kind == TokenKind::Bar);
            if alternatives.iter().any(|a| a.is_empty()) {
                return None;
            }
            Some(TacticExpr::Rcases(
                join(target),
                alternatives.iter().map(|a| join(a)).collect(),
            ))
        }
        "generalize" => match args {
            [h, colon, rest @ ..]
                if is_simple_name(h) && colon.kind == TokenKind::Colon && !rest.is_empty() =>
            {
                if find_top(rest, &TokenKind::Comma).is_some() {
                    return None;
                }
                Some(TacticExpr::Generalize(spell_token(&h.kind), join(rest)))
            }
            _ => None,
        },
        "on_goal" => match (args.first().map(|t| &t.kind), seq_arg(call)) {
            (Some(TokenKind::Nat(n)), Some(seq))
                if args.get(1).is_some_and(|t| t.kind == TokenKind::FatArrow) =>
            {
                let n = usize::try_from(*n).ok()?;
                Some(TacticExpr::Focus(
                    n,
                    Box::new(TacticExpr::from_seq(seq, toks, located)),
                ))
            }
            _ => None,
        },
        "focus" => {
            let seq = seq_arg(call)?;
            Some(TacticExpr::Focus(
                1,
                Box::new(TacticExpr::from_seq(seq, toks, located)),
            ))
        }
        "conv_lhs" | "conv_rhs" => {
            let seq = seq_arg(call)?;
            if args.first().map(|t| &t.kind) != Some(&TokenKind::FatArrow) {
                return None;
            }
            let side = if name == "conv_lhs" {
                ConvSide::Lhs
            } else {
                ConvSide::Rhs
            };
            Some(TacticExpr::Conv(
                side,
                Box::new(TacticExpr::from_seq(seq, toks, located)),
            ))
        }
        "conv" => conv_view(call, args, toks, located),
        "calc" => calc_view(call, args, toks, located),
        _ => None,
    }
}

/// The tactic sequence argument of a call (`=> tacs`, `focus tacs`, …).
fn seq_arg(call: &TacticCall) -> Option<&TacticSeq> {
    call.args.iter().find_map(|a| match a {
        TacticArg::Seq(seq) => Some(seq),
        _ => None,
    })
}

/// `rw [r₁, ← r₂, …]`: every rule a lemma, `←` / `<-` reversing it.
fn rewrite_view(args: &[&Token]) -> Option<TacticExpr> {
    let inner = inside_group(args, TokenKind::LBracket)?;
    let mut rules = Vec::new();
    if !inner.is_empty() {
        for part in split_top(&inner, |t| t.kind == TokenKind::Comma) {
            let (reverse, lemma) = match part.split_first() {
                Some((first, rest)) if first.kind == TokenKind::LeftArrow => (true, rest),
                _ => (false, part.as_slice()),
            };
            if lemma.is_empty() {
                return None;
            }
            rules.push(RewriteRule {
                lemma: join(lemma),
                reverse,
            });
        }
    }
    Some(TacticExpr::Rewrite(rules))
}

/// `simp` with configuration (`(config := { k := v, … })`, `(k := v)`, `+k`, `-k`), `only` and
/// a lemma list `[…]`, and nothing else.
fn simp_view(args: &[&Token]) -> Option<TacticExpr> {
    let mut rest = args;
    let mut config = Vec::new();
    loop {
        match rest {
            [sign, key, tail @ ..]
                if matches!(sign.kind, TokenKind::Plus | TokenKind::Minus)
                    && sign.span.end == key.span.start
                    && matches!(key.kind, TokenKind::Ident(_)) =>
            {
                let value = if sign.kind == TokenKind::Plus {
                    "true"
                } else {
                    "false"
                };
                config.push((spell_token(&key.kind), value.to_string()));
                rest = tail;
            }
            [open, ..] if open.kind == TokenKind::LParen => {
                let close = group_end(rest)?;
                let inner = inside_group(&rest[..=close], TokenKind::LParen)?;
                config.extend(config_items(&inner)?);
                rest = &rest[close + 1..];
            }
            _ => break,
        }
    }
    let only = rest.first().is_some_and(|t| is_ident(t, "only"));
    if only {
        rest = &rest[1..];
    }
    let mut lemmas = Vec::new();
    if !rest.is_empty() {
        let inner = inside_group(rest, TokenKind::LBracket)?;
        if !inner.is_empty() {
            for part in split_top(&inner, |t| t.kind == TokenKind::Comma) {
                if part.is_empty() {
                    return None;
                }
                lemmas.push(join(&part));
            }
        }
    }
    Some(TacticExpr::Simp(SimpArgs {
        only,
        lemmas,
        config,
    }))
}

/// The index of the token that closes the group opened by `toks[0]`.
fn group_end(toks: &[&Token]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in toks.iter().enumerate() {
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// The items of `config := { k := v, … }` or `k := v` (the inside of a parenthesised option).
fn config_items(inner: &[&Token]) -> Option<Vec<(String, String)>> {
    match inner {
        [key, assign, value @ ..] if assign.kind == TokenKind::Assign && !value.is_empty() => {
            if is_ident(key, "config") {
                let fields = inside_group(value, TokenKind::LBrace)?;
                let mut out = Vec::new();
                if fields.is_empty() {
                    return Some(out);
                }
                for field in split_top(&fields, |t| t.kind == TokenKind::Comma) {
                    match field.as_slice() {
                        [k, a, v @ ..] if a.kind == TokenKind::Assign && !v.is_empty() => {
                            out.push((spell_token(&k.kind), join(v)));
                        }
                        _ => return None,
                    }
                }
                Some(out)
            } else if matches!(key.kind, TokenKind::Ident(_)) {
                Some(vec![(spell_token(&key.kind), join(value))])
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `cases t with | c x y => tacs …` / `induction`: the target and one arm per alternative.
fn cases_view(
    name: &str,
    call: &TacticCall,
    args: &[&Token],
    toks: &ViewTokens<'_>,
    located: bool,
) -> Option<TacticExpr> {
    let with = find_top(args, &TokenKind::With);
    let target_toks = &args[..with.unwrap_or(args.len())];
    if target_toks.is_empty()
        || target_toks
            .iter()
            .any(|t| is_ident(t, "using") || is_ident(t, "generalizing"))
    {
        return None;
    }
    let alts: Vec<_> = call
        .args
        .iter()
        .filter_map(|a| match a {
            TacticArg::Alt(alt) => Some(alt),
            _ => None,
        })
        .collect();
    let mut arms = Vec::new();
    for alt in &alts {
        let lhs: Vec<String> = alt.lhs.iter().map(|t| t.value.clone()).collect();
        if lhs.iter().any(|t| t == "|") {
            return None;
        }
        let mut parts = lhs.into_iter().filter(|t| t != "@");
        let ctor = parts.next()?;
        let tactic = match &alt.rhs {
            AltRhs::Tactics(seq) => TacticExpr::from_seq(seq, toks, located),
            AltRhs::Hole(hole) => TacticExpr::Basic(hole.value.clone()),
        };
        arms.push(CaseArm {
            name: ctor,
            bindings: parts.collect(),
            tactic,
        });
    }
    // Every token after `with` belongs to an alternative.
    if let Some(with) = with {
        let alt_end = alts.last().map(|a| a.span.end).unwrap_or(0);
        if args[with + 1..].iter().any(|t| t.span.end > alt_end) || alts.is_empty() {
            return None;
        }
    }
    let target = join(target_toks);
    Some(if name == "cases" {
        TacticExpr::Cases(target, arms)
    } else {
        TacticExpr::Induction(target, arms)
    })
}

/// `conv => lhs; tacs` and `conv => rhs; tacs`: the side, then the conversion.
fn conv_view(
    call: &TacticCall,
    args: &[&Token],
    toks: &ViewTokens<'_>,
    located: bool,
) -> Option<TacticExpr> {
    if args.first().map(|t| &t.kind) != Some(&TokenKind::FatArrow) {
        return None;
    }
    let seq = seq_arg(call)?;
    let (first, rest) = seq.items.split_first()?;
    let side = match &first.kind {
        TacticKind::Call(c) if c.args.is_empty() && c.name == "lhs" => ConvSide::Lhs,
        TacticKind::Call(c) if c.args.is_empty() && c.name == "rhs" => ConvSide::Rhs,
        _ => return None,
    };
    let rest_seq = TacticSeq {
        kind: seq.kind,
        items: rest.to_vec(),
        span: seq.span.clone(),
        bytes: seq.bytes,
    };
    if rest_seq.items.is_empty() {
        return None;
    }
    Some(TacticExpr::Conv(
        side,
        Box::new(TacticExpr::from_seq(&rest_seq, toks, located)),
    ))
}

/// `calc a rel b := proof` followed by steps `_ rel c := proof` on their own lines.
fn calc_view(
    call: &TacticCall,
    args: &[&Token],
    toks: &ViewTokens<'_>,
    located: bool,
) -> Option<TacticExpr> {
    // Split the tokens into steps: a step starts on a new line once the step before has `:=`.
    let mut steps: Vec<Vec<&Token>> = vec![Vec::new()];
    let mut depth = 0usize;
    let mut prev: Option<&Token> = None;
    for tok in args {
        let new_line = prev.is_some_and(|p| p.span.line < tok.span.line);
        let step_has_assign = steps
            .last()
            .is_some_and(|s| find_top(s, &TokenKind::Assign).is_some());
        if depth == 0 && new_line && step_has_assign && !in_by_block(call, tok.span.start) {
            steps.push(Vec::new());
        }
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.saturating_sub(1);
        }
        if let Some(last) = steps.last_mut() {
            last.push(tok);
        }
        prev = Some(tok);
    }
    let mut out = Vec::new();
    for step in steps {
        let assign = find_top(&step, &TokenKind::Assign)?;
        let term = &step[..assign];
        let rel = relation_index(term)?;
        if rel == 0 || rel + 1 >= term.len() {
            return None;
        }
        let justification = proof_view(call, &step[assign + 1..], toks, located)?;
        out.push(CalcStep {
            lhs: join(&term[..rel]),
            relation: spell_token(&term[rel].kind),
            rhs: join(&term[rel + 1..]),
            justification,
        });
    }
    Some(TacticExpr::Calc(out))
}

/// Whether the character offset `at` lies inside a `by` block argument of the call.
fn in_by_block(call: &TacticCall, at: usize) -> bool {
    call.args.iter().any(|a| match a {
        TacticArg::By(block) => block.span.start < at && at < block.span.end,
        _ => false,
    })
}

/// The index of the top-level relation symbol of a `calc` step's term.
fn relation_index(term: &[&Token]) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in term.iter().enumerate() {
        if depth == 0 && CALC_RELATIONS.contains(&spell_token(&tok.kind).as_str()) {
            return Some(i);
        }
        if is_open(&tok.kind) {
            depth += 1;
        } else if is_close(&tok.kind) {
            depth = depth.saturating_sub(1);
        }
    }
    None
}

/// A zero-width span at the end of `tokens` (where an `Eof` token goes when the slice has none).
pub(crate) fn end_span(tokens: &[Token]) -> Span {
    match tokens.last() {
        Some(last) => {
            let width = last.span.end.saturating_sub(last.span.start);
            Span::new(
                last.span.end,
                last.span.end,
                last.span.line,
                last.span.column + width,
            )
        }
        None => Span::new(0, 0, 1, 1),
    }
}
