//! Tactic blocks as the term parser keeps them: one element per tactic, each with its source text
//! and its exact span.
//!
//! A `by` block is parsed with Lean's layout rules (`Lean/Parser/Term.lean` `byTactic`,
//! `Lean/Parser/Term/Basic.lean` `tacticSeq`, `tacticSeq1Indented`, `tacticSeqBracketed`,
//! `tacticSeqIndentGt`, `Lean/Parser/Extra.lean` `sepByIndent`): the parser lives in
//! `parser_impl/types/tactic_block.rs`, these are its results.
//!
//! # Positions
//!
//! Every element carries a [`Span`] and, when the parser was built with the source text
//! ([`crate::Parser::from_source`]), a [`ByteRange`].
//!
//! * [`Span::start`] / [`Span::end`] count **characters** (Unicode scalar values) from the start of
//!   the source, end exclusive; [`Span::line`] and [`Span::column`] are 1-based and count
//!   characters too. This is what the lexer produces for every token.
//! * [`ByteRange`] counts **UTF-8 bytes**, end exclusive: the unit of Lean's `String.Pos` and of
//!   the info-tree queries. It is `None` when the parser only had tokens (`Parser::new`).
//!
//! An element's span runs from the start of its first token to the end of its last token, without
//! the whitespace or comments around it (Lean's `getPos?` / `getTailPos?`).

use crate::ast_impl::{Located, SurfaceExpr};
use crate::tokens::Span;

/// A range of UTF-8 byte offsets into the source text, end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteRange {
    /// Offset of the first byte.
    pub start: usize,
    /// Offset one past the last byte.
    pub end: usize,
}

/// A `by` block: the keyword and the tactic sequence after it.
#[derive(Clone, Debug, PartialEq)]
pub struct TacticBlock {
    /// From `by` to the last token of the sequence (the `by` token alone when the sequence is
    /// empty).
    pub span: Span,
    /// [`TacticBlock::span`] in bytes, when the source text was known.
    pub bytes: Option<ByteRange>,
    /// The source text of the whole block, `by` included.
    pub text: String,
    /// Whether [`TacticBlock::text`] and every text inside the block were cut from the source
    /// (`true`), or rebuilt from the tokens because the parser had no source text (`false`; the
    /// tokens are then spelled the way the lexer reads them, laid out at their lines and columns).
    pub text_is_exact: bool,
    /// The tactics.
    pub seq: TacticSeq,
    /// The last token before a block comment that never ends, when it starts a later tactic of
    /// the sequence on a line of its own: Lean's sequence ends before it and it does not run
    /// (Lean's partial syntax moves it out of the block, and the declaration reports "unused
    /// `termination_by?`, function is not recursive" at it; real Lean:
    /// `tui-r3-parse-work/p4c/d1*`). [`TacticBlock::span`] ends before it.
    pub cut_token: Option<Located<String>>,
}

/// How a tactic sequence is delimited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeqKind {
    /// Lean's `tacticSeq1Indented`: the tactics are separated by `;`, or by a line break before
    /// a tactic that starts at the column of the first one.
    Indented,
    /// `{ t₁; t₂ … }` (Lean's `tacticSeqBracketed`).
    Bracketed,
    /// No tactic: what Lean's `tacticSeqIndentGt` gives when the token after `by` (or `·`) is not
    /// in a column past the enclosing position, cannot start a tactic, or is the end of the input.
    Empty,
    /// The first token of the sequence is the last token of the input: a block comment that never
    /// ends follows it. Lean's whitespace parser fails after that token ("unterminated
    /// comment"), so `tacticSeqBracketed`, the first alternative of `tacticSeq`, has read it as
    /// its `{` and fails past the start: what Lean keeps is a broken bracketed sequence holding
    /// the token, with no tactic. [`TacticSeq::span`] is the token. Its elaboration runs no
    /// tactic: `closeUsingOrAdmit` reports the main goal as "unsolved goals" at the sequence and
    /// admits it.
    Unfinished,
    /// `by` itself is the last token before a block comment that never ends: Lean's whitespace
    /// parser fails right after it, and the partial syntax it keeps is the `by` atom without a
    /// sequence. Elaborating it fails with "elaboration function for `by` has not been
    /// implemented" at `by`, and the goal is admitted with no "unsolved goals" (real Lean:
    /// `tui-r3-parse-work/p4c/c2*.lean`). [`TacticSeq::span`] is the `by` token.
    Missing,
}

/// A sequence of tactics.
#[derive(Clone, Debug, PartialEq)]
pub struct TacticSeq {
    /// How the sequence is delimited.
    pub kind: SeqKind,
    /// The tactics, in source order.
    pub items: Vec<TacticNode>,
    /// From the first tactic to the last token of the sequence (a trailing `;` included); the
    /// braces of a bracketed sequence included. For an empty sequence a zero-width span where it
    /// would have started.
    pub span: Span,
    /// [`TacticSeq::span`] in bytes, when the source text was known.
    pub bytes: Option<ByteRange>,
}

/// One tactic of a sequence.
#[derive(Clone, Debug, PartialEq)]
pub struct TacticNode {
    /// From the first token of the tactic to its last.
    pub span: Span,
    /// [`TacticNode::span`] in bytes, when the source text was known.
    pub bytes: Option<ByteRange>,
    /// The source text of the tactic (comments inside it included). See
    /// [`TacticBlock::text_is_exact`] for parsers built without the source text.
    pub text: String,
    /// What the tactic is.
    pub kind: TacticKind,
}

/// The structure of a tactic.
#[derive(Clone, Debug, PartialEq)]
pub enum TacticKind {
    /// An ordinary tactic: a name and its arguments (`exact h`, `simp only [foo] at h`,
    /// `cases h with | inl a => …`, `have h : p := by …`). An unknown name is kept as a call too:
    /// whether a tactic is implemented is the elaborator's question.
    Call(TacticCall),
    /// `t₁ <;> t₂`: `t₂` runs on every goal that `t₁` produces.
    Then(Box<TacticNode>, Box<TacticNode>),
    /// `· tacs` (also written `. tacs`): focus on the main goal and close it.
    Focus(TacticSeq),
    /// `case tag args (| tag args)* => tacs`; `case'` when `primed`.
    Case {
        /// `case'` rather than `case`.
        primed: bool,
        /// The tokens between the keyword and `=>`: tags, binder names, `|` separators.
        tags: Vec<Located<String>>,
        /// The tactics after `=>`.
        body: TacticSeq,
    },
    /// `next args => tacs`.
    Next {
        /// The names given to the inaccessible hypotheses.
        binders: Vec<Located<String>>,
        /// The tactics after `=>`.
        body: TacticSeq,
    },
    /// `first | tacs | tacs …`: the alternatives in order.
    First(Vec<TacticSeq>),
    /// `try tacs`.
    Try(TacticSeq),
    /// `repeat tacs`.
    Repeat(TacticSeq),
    /// `all_goals tacs`.
    AllGoals(TacticSeq),
    /// `any_goals tacs`.
    AnyGoals(TacticSeq),
    /// `(tacs)`.
    Paren(TacticSeq),
    /// `{ tacs }` used as a tactic (Lean's `nestedTactic`).
    Nested(TacticSeq),
    /// The last token before a block comment that never ends, where a tactic other than the
    /// first of its sequence starts: after `;`, or as the right operand of `<;>`. Lean's token
    /// parser reads it and its whitespace parser fails after it: the partial syntax holds the
    /// bare token where a tactic node belongs, and running it fails with "Unexpected tactic" at
    /// the token (once per goal under `<;>`; real Lean: `tui-r3-parse-work/p4c/d1d*`, `d6a*`,
    /// `d6b*`). The node's text is the token.
    Bare,
}

/// An ordinary tactic: its name and its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct TacticCall {
    /// The name as written (`exact`, `simp?`, `by_contra!`, `cases'`, `have`, `show`, `calc` …).
    pub name: String,
    /// The span of the name token.
    pub name_span: Span,
    /// The arguments, in source order.
    pub args: Vec<TacticArg>,
}

/// An argument of a [`TacticCall`].
#[derive(Clone, Debug, PartialEq)]
pub enum TacticArg {
    /// A term read by the term parser: the leading term of `exact`, `apply`, `refine`,
    /// `refine'`, `specialize`, `show`, `change`, `calc`, and the terms of `use` / `exists` /
    /// `existsi`. A `by` block inside it is a [`SurfaceExpr::ByTactic`] node of the term.
    Term(Located<SurfaceExpr>),
    /// A token kept as written: keywords (`at`, `with`, `only`, `using`), names, brackets, `←`,
    /// `⊢`, and every token of an argument the term parser does not read.
    Token(Located<String>),
    /// A `by` block among the tokens (`have h : p := by …`, `simp [show a = b by ring]`).
    By(Box<TacticBlock>),
    /// A tactic sequence the tactic takes: `conv => tacs`, `on_goal 2 => tacs`, the branches of
    /// `if … then tacs else tacs`, `set_option … in tacs`, `classical tacs`, `focus tacs`,
    /// `iterate n tacs`.
    Seq(TacticSeq),
    /// An alternative `| lhs => rhs` of `cases`, `induction`, `match`, `fun_induction`,
    /// `fun_cases`.
    Alt(TacticAlt),
}

/// An alternative `| lhs => rhs` of a tactic with alternatives.
#[derive(Clone, Debug, PartialEq)]
pub struct TacticAlt {
    /// From the `|` to the end of the right-hand side.
    pub span: Span,
    /// [`TacticAlt::span`] in bytes, when the source text was known.
    pub bytes: Option<ByteRange>,
    /// The tokens between the first `|` and `=>`: constructor names, binders, and the `|` of
    /// further left-hand sides (`| inl h | inr h => …`).
    pub lhs: Vec<Located<String>>,
    /// What follows `=>`.
    pub rhs: AltRhs,
}

/// The right-hand side of a [`TacticAlt`].
#[derive(Clone, Debug, PartialEq)]
pub enum AltRhs {
    /// A tactic sequence.
    Tactics(TacticSeq),
    /// A hole `_` or `?_`, or a `?name` (Lean's `hole <|> syntheticHole`): the case is left as a
    /// goal.
    Hole(Located<String>),
}

/// A written tactic found by [`TacticBlock::tactics`]: where it sits and the node.
#[derive(Clone, Debug, PartialEq)]
pub struct WrittenTactic<'a> {
    /// The indices from the block down to this tactic: entry `k` is the position of the
    /// ancestor (or the tactic itself, for the last entry) among the written tactics directly
    /// inside its parent, in source order.
    pub path: Vec<usize>,
    /// The tactic.
    pub node: &'a TacticNode,
}

impl TacticSeq {
    /// An empty sequence that would start at `at` (a zero-width span).
    pub fn empty(at: Span, bytes: Option<ByteRange>) -> Self {
        Self {
            kind: SeqKind::Empty,
            items: Vec::new(),
            span: at,
            bytes,
        }
    }
    /// The column (1-based, in characters) the tactics of the sequence line up at: the column of
    /// its first tactic, which is Lean's saved position while the sequence is parsed. `None` for
    /// an empty sequence.
    pub fn column(&self) -> Option<usize> {
        self.items.first().map(|first| first.span.column)
    }
    /// Whether the sequence has no tactic.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl TacticNode {
    /// The written tactics directly inside this one, in source order: the tactics of its
    /// sequences (`·`, `case`, `next`, `first`, `try`, `repeat`, `all_goals`, `any_goals`,
    /// parentheses, braces), the operands of `<;>`, and for a call the tactics of its sequence
    /// arguments, of its alternatives and of the `by` blocks among its arguments (also inside its
    /// terms).
    pub fn children(&self) -> Vec<&TacticNode> {
        let mut out = Vec::new();
        match &self.kind {
            TacticKind::Call(call) => {
                for arg in &call.args {
                    arg_children(arg, &mut out);
                }
            }
            TacticKind::Then(a, b) => {
                out.push(&**a);
                out.push(&**b);
            }
            TacticKind::Focus(seq)
            | TacticKind::Try(seq)
            | TacticKind::Repeat(seq)
            | TacticKind::AllGoals(seq)
            | TacticKind::AnyGoals(seq)
            | TacticKind::Paren(seq)
            | TacticKind::Nested(seq)
            | TacticKind::Case { body: seq, .. }
            | TacticKind::Next { body: seq, .. } => out.extend(seq.items.iter()),
            TacticKind::First(alts) => {
                for seq in alts {
                    out.extend(seq.items.iter());
                }
            }
            TacticKind::Bare => {}
        }
        out
    }
    /// The tactic's name: the name of a call, the combinator otherwise (`<;>`, `·`, `case`,
    /// `case'`, `next`, `first`, `try`, `repeat`, `all_goals`, `any_goals`, `(`, `{`).
    pub fn name(&self) -> &str {
        match &self.kind {
            TacticKind::Call(call) => &call.name,
            TacticKind::Then(..) => "<;>",
            TacticKind::Focus(_) => "·",
            TacticKind::Case { primed: false, .. } => "case",
            TacticKind::Case { primed: true, .. } => "case'",
            TacticKind::Next { .. } => "next",
            TacticKind::First(_) => "first",
            TacticKind::Try(_) => "try",
            TacticKind::Repeat(_) => "repeat",
            TacticKind::AllGoals(_) => "all_goals",
            TacticKind::AnyGoals(_) => "any_goals",
            TacticKind::Paren(_) => "(",
            TacticKind::Nested(_) => "{",
            TacticKind::Bare => &self.text,
        }
    }
    /// The text with every run of whitespace (line breaks included) replaced by one space.
    pub fn one_line_text(&self) -> String {
        one_line(&self.text)
    }
}

impl TacticBlock {
    /// Parse a tactic block from `src`, which starts with `by` (no enclosing command: every
    /// column check passes for the first tactic; the layout of the tactics is checked as
    /// usual).
    pub fn parse(src: &str) -> Result<TacticBlock, crate::error_impl::ParseError> {
        crate::Parser::from_source(src).parse_tactic_block()
    }
    /// The text of the block for printing it with `by` in column `column` (1-based): when the
    /// first tactic is on the line of `by`, the later lines move with it so the tactics stay in
    /// line; when the tactics start on the next line, the lines are kept as written (their
    /// columns are compared with the enclosing command, not with `by`).
    pub fn text_at_column(&self, column: usize) -> String {
        let first_on_by_line = self
            .seq
            .items
            .first()
            .is_some_and(|first| first.span.line == self.span.line);
        if !self.text.contains('\n') || !first_on_by_line || column == self.span.column {
            return self.text.clone();
        }
        let mut lines = self.text.split('\n');
        let mut out = lines.next().unwrap_or_default().to_string();
        for line in lines {
            out.push('\n');
            if column > self.span.column {
                out.push_str(&" ".repeat(column - self.span.column));
                out.push_str(line);
            } else {
                let remove = self.span.column - column;
                let spaces = line.len() - line.trim_start_matches(' ').len();
                out.push_str(&line[remove.min(spaces)..]);
            }
        }
        out
    }
    /// The tactics of the sequence after `by` (the top level of the block).
    pub fn items(&self) -> &[TacticNode] {
        &self.seq.items
    }
    /// The texts of the top-level tactics, in order: what the elaborator runs one after the
    /// other today.
    pub fn step_texts(&self) -> Vec<String> {
        self.seq.items.iter().map(|n| n.text.clone()).collect()
    }
    /// Every written tactic of the block, in source order (pre-order), with its path. Nested
    /// `by` blocks inside terms and arguments are included: their tactics are children of the
    /// tactic whose argument holds them.
    pub fn tactics(&self) -> Vec<WrittenTactic<'_>> {
        let mut out = Vec::new();
        let mut path = Vec::new();
        for (i, node) in self.seq.items.iter().enumerate() {
            path.push(i);
            collect_written(node, &mut path, &mut out);
            path.pop();
        }
        out
    }
    /// The number of written tactics in the block, nested ones included.
    pub fn tactic_count(&self) -> usize {
        self.tactics().len()
    }
    /// The block on one line: `by` followed by the top-level tactics separated by `; `, each with
    /// its whitespace collapsed. Only for display: a nested block written over several lines can
    /// read differently on one line.
    pub fn one_line(&self) -> String {
        let texts: Vec<String> = self.seq.items.iter().map(|n| n.one_line_text()).collect();
        if texts.is_empty() {
            "by".to_string()
        } else {
            format!("by {}", texts.join("; "))
        }
    }
    /// The `by` blocks nested in this block's tactics (not this block itself), outermost first.
    pub fn nested_blocks(&self) -> Vec<&TacticBlock> {
        let mut out = Vec::new();
        for node in &self.seq.items {
            node_blocks(node, &mut out);
        }
        out
    }
    /// Every term argument of the block's tactics, nested blocks included, in source order.
    pub fn terms(&self) -> Vec<&Located<SurfaceExpr>> {
        let mut out = Vec::new();
        for node in &self.seq.items {
            node_terms(node, &mut out);
        }
        out
    }
    /// Every token argument of the block's tactics, nested blocks included, in source order
    /// (tokens inside term arguments are not tokens: they are terms).
    pub fn tokens(&self) -> Vec<&Located<String>> {
        let mut out = Vec::new();
        for node in &self.seq.items {
            node_tokens(node, &mut out);
        }
        out
    }
}

fn collect_written<'a>(
    node: &'a TacticNode,
    path: &mut Vec<usize>,
    out: &mut Vec<WrittenTactic<'a>>,
) {
    // A bare token where a tactic belongs is no tactic of Lean's partial syntax.
    if node.kind == TacticKind::Bare {
        return;
    }
    out.push(WrittenTactic {
        path: path.clone(),
        node,
    });
    for (i, child) in node.children().into_iter().enumerate() {
        path.push(i);
        collect_written(child, path, out);
        path.pop();
    }
}

fn arg_children<'a>(arg: &'a TacticArg, out: &mut Vec<&'a TacticNode>) {
    match arg {
        TacticArg::Term(term) => {
            let mut blocks = Vec::new();
            term_blocks(term, &mut blocks);
            for block in blocks {
                out.extend(block.seq.items.iter());
            }
        }
        TacticArg::Token(_) => {}
        TacticArg::By(block) => out.extend(block.seq.items.iter()),
        TacticArg::Seq(seq) => out.extend(seq.items.iter()),
        TacticArg::Alt(alt) => {
            if let AltRhs::Tactics(seq) = &alt.rhs {
                out.extend(seq.items.iter());
            }
        }
    }
}

/// The `by` blocks of a term that are not inside another `by` block of it, in source order.
pub fn term_blocks<'a>(term: &'a Located<SurfaceExpr>, out: &mut Vec<&'a TacticBlock>) {
    if let SurfaceExpr::ByTactic(block) = &term.value {
        out.push(block);
        return;
    }
    for child in term.value.children() {
        term_blocks(child, out);
    }
}

fn node_blocks<'a>(node: &'a TacticNode, out: &mut Vec<&'a TacticBlock>) {
    if let TacticKind::Call(call) = &node.kind {
        for arg in &call.args {
            match arg {
                TacticArg::Term(term) => {
                    let mut blocks = Vec::new();
                    term_blocks(term, &mut blocks);
                    for block in blocks {
                        out.push(block);
                        out.extend(block.nested_blocks());
                    }
                }
                TacticArg::By(block) => {
                    out.push(block);
                    out.extend(block.nested_blocks());
                }
                TacticArg::Seq(seq) => {
                    for item in &seq.items {
                        node_blocks(item, out);
                    }
                }
                TacticArg::Alt(alt) => {
                    if let AltRhs::Tactics(seq) = &alt.rhs {
                        for item in &seq.items {
                            node_blocks(item, out);
                        }
                    }
                }
                TacticArg::Token(_) => {}
            }
        }
    } else {
        for child in node.children() {
            node_blocks(child, out);
        }
    }
}

fn node_terms<'a>(node: &'a TacticNode, out: &mut Vec<&'a Located<SurfaceExpr>>) {
    if let TacticKind::Call(call) = &node.kind {
        for arg in &call.args {
            if let TacticArg::Term(term) = arg {
                out.push(term);
            }
        }
    }
    for child in node.children() {
        node_terms(child, out);
    }
}

fn node_tokens<'a>(node: &'a TacticNode, out: &mut Vec<&'a Located<String>>) {
    match &node.kind {
        TacticKind::Call(call) => {
            for arg in &call.args {
                match arg {
                    TacticArg::Token(tok) => out.push(tok),
                    TacticArg::Alt(alt) => {
                        out.extend(alt.lhs.iter());
                        if let AltRhs::Hole(hole) = &alt.rhs {
                            out.push(hole);
                        }
                    }
                    _ => {}
                }
            }
        }
        TacticKind::Case { tags, .. } => out.extend(tags.iter()),
        TacticKind::Next { binders, .. } => out.extend(binders.iter()),
        _ => {}
    }
    for child in node.children() {
        node_tokens(child, out);
    }
}

/// `text` with every run of whitespace replaced by one space, trimmed.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
