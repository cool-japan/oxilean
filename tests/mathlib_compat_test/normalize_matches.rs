//! Lean 4 → OxiLean normalization passes.
//!
//! Pattern matching and block terms inside a statement: `match … with`,
//! `fun | pat => e`, pattern lambdas, `do` blocks and `calc` chains.
//!
//! OxiLean parses these terms itself (see `parser_impl/types/term_forms.rs`),
//! so they have to reach the parser intact. The rest of the normalizer reads
//! their structural tokens as something else: the bars of alternatives as
//! `|x|` absolute values, ` with ` as a filter clause, `{ … }` of a `do`
//! block as a set literal, `;` inside brackets as a line break, the `:=` of a
//! `calc` step as the declaration's own `:=`, and `←` as a stray arrow.
//!
//! [`protect_block_terms`] therefore runs first and replaces exactly those
//! tokens by placeholder identifiers (`OxBlk…`) that no other pass touches;
//! [`restore_block_terms`] runs last and writes the OxiLean tokens back.
//! The terms between the structural tokens — scrutinees, patterns, right-hand
//! sides, `do` items, `calc` steps — go through every other pass as before.
//! A tactic block `by …` inside a block term is replaced by `sorry` (up to the
//! end of its bracket or item), as the rest of the normalizer does for terms.
//! Each right-hand side of an alternative, each `do` item's term and each
//! relation and proof of a `calc` step is put in brackets `( … )`: the
//! placeholders are words to the other passes, so without the brackets a
//! pass that extends a term to the end of its bracket (`if … else e` →
//! `ite`, `∃ x, e`, `∑ x ∈ s, e`) would run over the following alternatives,
//! items and steps. The parser drops brackets around a term, so the tree is
//! the same. A `match` or `fun | …` also ends at a top-level `;` that no
//! `let` / `have` / `do` inside it claims (the separator of an enclosing
//! `do` item, `calc` step or `let` body).
//!
//! Which tokens are structural:
//!
//! - `match`: the keyword, `with`, a scrutinee name's `:` and the `:=` of
//!   `(motive := T)`; then the alternatives (below).
//! - Alternatives (after `with`, or `fun` followed by `|`): every `|` at the
//!   depth of the alternatives, every `=>` / `↦` that ends a pattern, and
//!   inside patterns every `|` (or-patterns), `::` (cons) and the dot of a
//!   leading-dot constructor `.ctor` (which terms drop). An alternative
//!   ends at the next such `|`, so an absolute value `|x|` at the top level
//!   of a right-hand side has to be bracketed, as Lean's parser also reads
//!   it as a new alternative.
//! - Pattern lambdas `fun ⟨a, b⟩ c => e`, `fun (a, b) => e`: the `fun` and
//!   the arrow, `|` and `::` in the binders.
//! - `do`: the keyword, its braces, the `;` between items, `let` / `return`
//!   at the start of an item, the item's `:=` and `:`, and every `←`
//!   (binds and nested actions `(← e)`).
//! - `calc`: the keyword, the `;` between steps and each step's `:=`.
//!
//! A block term ends where Lean ends it: at the closing bracket around it,
//! at a top-level `:=` that no `let` / `have` inside it claims (the
//! declaration's own `:=`), or at the end of the text; a `calc` chain ends at
//! the closing bracket or the end of the text (its steps hold `:=`). The
//! extractor writes the `;` between `do` items and `calc` steps from the
//! layout (see `StatementScanner::block_break` in `extract.rs`).

/// One placeholder and the OxiLean text it stands for.
const PLACEHOLDERS: &[(&str, &str)] = &[
    ("OxBlkMatch", "match"),
    ("OxBlkWith", "with"),
    ("OxBlkBar", "|"),
    ("OxBlkAlt", "=>"),
    ("OxBlkFun", "fun"),
    ("OxBlkCons", "::"),
    ("OxBlkDo", "do"),
    ("OxBlkLBrace", "{"),
    ("OxBlkRBrace", "}"),
    ("OxBlkSemi", ";"),
    ("OxBlkBind", "<-"),
    ("OxBlkLet", "let"),
    ("OxBlkReturn", "return"),
    ("OxBlkAssign", ":="),
    ("OxBlkColon", ":"),
    ("OxBlkCalc", "calc"),
    ("OxBlkDot", "."),
];

/// Placeholder for `token` (one of [`PLACEHOLDERS`]), with spaces around it.
fn ph(placeholder: &str) -> String {
    format!(" {placeholder} ")
}

/// Placeholder followed by an opening bracket (the term after it starts).
fn then_open(placeholder: &str) -> String {
    format!(" {placeholder} (")
}

/// Closing bracket (the term before it ends), then the placeholder.
fn close_then(placeholder: &str) -> String {
    format!(") {placeholder} ")
}

/// Closing bracket, placeholder, opening bracket.
fn around(placeholder: &str) -> String {
    format!(") {placeholder} (")
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '.' || c == '!' || c == '?'
}

fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '⟨' | '⦃' | '⟦')
}

fn is_close(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '⟩' | '⦄' | '⟧')
}

/// The scanner: the text as characters and the replacements found so far
/// (`start`, `end`, text), never overlapping.
struct Protector<'a> {
    c: &'a [char],
    edits: Vec<(usize, usize, String)>,
}

impl Protector<'_> {
    fn at(&self, i: usize) -> char {
        self.c.get(i).copied().unwrap_or('\0')
    }
    /// Whether the word `kw` starts at `i` (with word boundaries).
    fn keyword_at(&self, i: usize, kw: &str) -> bool {
        let n = kw.chars().count();
        if i + n > self.c.len() {
            return false;
        }
        if !self.c[i..i + n].iter().copied().eq(kw.chars()) {
            return false;
        }
        let before_ok = i == 0 || !is_word_char(self.c[i - 1]);
        let after_ok = i + n >= self.c.len() || !is_word_char(self.c[i + n]);
        before_ok && after_ok
    }
    fn starts_with_at(&self, i: usize, s: &str) -> bool {
        let n = s.chars().count();
        i + n <= self.c.len() && self.c[i..i + n].iter().copied().eq(s.chars())
    }
    fn skip_spaces(&self, mut i: usize, to: usize) -> usize {
        while i < to && self.c[i].is_whitespace() {
            i += 1;
        }
        i
    }
    fn edit(&mut self, start: usize, end: usize, text: String) {
        self.edits.push((start, end, text));
    }
    /// End of a string literal starting at `i` (the index after its `"`).
    fn skip_string(&self, i: usize, to: usize) -> usize {
        let mut j = i + 1;
        while j < to {
            match self.c[j] {
                '\\' => j += 2,
                '"' => return j + 1,
                _ => j += 1,
            }
        }
        to
    }
    /// Whether the `|` or `;` at `i` is part of an operator (`||`, `|>`,
    /// `<|`, `<|>`, `<;>`) rather than a separator of its own.
    fn in_operator(&self, i: usize) -> bool {
        let prev = if i == 0 { '\0' } else { self.c[i - 1] };
        let next = self.at(i + 1);
        match self.c[i] {
            '|' => prev == '|' || next == '|' || prev == '<' || next == '>',
            ';' => prev == '<' && next == '>',
            _ => false,
        }
    }
    /// Whether `:=` starts at `i`.
    fn assign_at(&self, i: usize) -> bool {
        self.at(i) == ':' && self.at(i + 1) == '='
    }
    /// End of a block term whose body starts at `from`: the closing bracket
    /// around it, a top-level `:=` that no `let` / `have` claims (with
    /// `stop_at_assign`), a top-level `;` that no `let` / `have` body or
    /// `do` block inside it claims (with `stop_at_semi`), or `to`.
    fn region_end(
        &self,
        from: usize,
        to: usize,
        stop_at_assign: bool,
        stop_at_semi: bool,
    ) -> usize {
        let mut depth = 0usize;
        let mut claims = 0usize;
        // `let` / `have` whose `:=` was seen: their `;` (or `in`) comes.
        let mut bodies = 0usize;
        // A `do` block inside owns the `;` after it.
        let mut stop_at_semi = stop_at_semi;
        let mut i = from;
        while i < to {
            let ch = self.c[i];
            if ch == '"' {
                i = self.skip_string(i, to);
                continue;
            }
            if is_open(ch) {
                depth += 1;
            } else if is_close(ch) {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
            } else if depth == 0 {
                if self.keyword_at(i, "let") || self.keyword_at(i, "have") {
                    claims += 1;
                } else if self.keyword_at(i, "do") {
                    stop_at_semi = false;
                } else if self.keyword_at(i, "in") {
                    bodies = bodies.saturating_sub(1);
                } else if ch == ';' && !self.in_operator(i) {
                    if bodies > 0 {
                        bodies -= 1;
                    } else if stop_at_semi {
                        return i;
                    }
                    claims = 0;
                } else if self.assign_at(i) {
                    if claims > 0 {
                        claims -= 1;
                        bodies += 1;
                    } else if stop_at_assign {
                        return i;
                    }
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        to
    }
    /// Replace `by …` starting at `i` by `sorry`, up to the end of its
    /// bracket, a top-level `;`, or (when `bar_ends` holds) a top-level `|`,
    /// or `to`. Returns the end.
    fn replace_by(&mut self, i: usize, to: usize, bar_ends: bool) -> usize {
        let mut depth = 0usize;
        let mut j = i;
        while j < to {
            let ch = self.c[j];
            if ch == '"' {
                j = self.skip_string(j, to);
                continue;
            }
            if is_open(ch) {
                depth += 1;
            } else if is_close(ch) {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if depth == 0 && (ch == ';' || (bar_ends && ch == '|')) && !self.in_operator(j) {
                break;
            }
            j += 1;
        }
        self.edit(i, j, "sorry ".to_string());
        j
    }
    /// Scan `from..to` for block terms (at any bracket depth). Inside a
    /// block term (`inside` set), `by` blocks become `sorry`; `bar_ends`
    /// says whether a `|` ends such a block (in alternatives).
    fn scan(&mut self, from: usize, to: usize, inside: bool, bar_ends: bool) {
        let mut i = from;
        while i < to {
            i = self.step(i, to, inside, bar_ends);
        }
    }
    /// Handle the token at `i` inside a scan; returns the next index.
    fn step(&mut self, i: usize, to: usize, inside: bool, bar_ends: bool) -> usize {
        let ch = self.c[i];
        if ch == '"' {
            return self.skip_string(i, to);
        }
        if !is_word_char(ch) || (i > 0 && is_word_char(self.c[i - 1])) {
            return i + 1;
        }
        if self.keyword_at(i, "match") {
            return self.protect_match(i, to);
        }
        if self.keyword_at(i, "fun") || self.keyword_at(i, "λ") {
            return self.protect_fun(i, to);
        }
        if self.keyword_at(i, "do") {
            return self.protect_do(i, to);
        }
        if self.keyword_at(i, "calc") {
            return self.protect_calc(i, to);
        }
        if inside && self.keyword_at(i, "by") {
            return self.replace_by(i, to, bar_ends);
        }
        let mut j = i;
        while j < to && is_word_char(self.c[j]) {
            j += 1;
        }
        j
    }
    /// `match` at `i`.
    fn protect_match(&mut self, i: usize, to: usize) -> usize {
        let end = self.region_end(i + 5, to, true, true);
        // Find `with` at depth 0 of the scrutinee part.
        let mut depth = 0usize;
        let mut j = i + 5;
        let mut with_at = None;
        while j < end {
            let ch = self.c[j];
            if ch == '"' {
                j = self.skip_string(j, end);
                continue;
            }
            if is_open(ch) {
                depth += 1;
            } else if is_close(ch) {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && self.keyword_at(j, "with") {
                with_at = Some(j);
                break;
            }
            j += 1;
        }
        let Some(with_at) = with_at else {
            return i + 5;
        };
        self.edit(i, i + 5, ph("OxBlkMatch"));
        // Scrutinees: `(motive := T)`, `h : e`, nested block terms.
        let mut depth = 0usize;
        let mut j = i + 5;
        while j < with_at {
            let ch = self.c[j];
            if ch == '"' {
                j = self.skip_string(j, with_at);
                continue;
            }
            if is_open(ch) {
                depth += 1;
                j += 1;
            } else if is_close(ch) {
                depth = depth.saturating_sub(1);
                j += 1;
            } else if self.assign_at(j) && depth == 1 {
                self.edit(j, j + 2, ph("OxBlkAssign"));
                j += 2;
            } else if ch == ':' && depth == 0 && !self.assign_at(j) && self.at(j + 1) != ':' {
                self.edit(j, j + 1, ph("OxBlkColon"));
                j += 1;
            } else {
                j = self.step(j, with_at, true, false);
            }
        }
        self.edit(with_at, with_at + 4, ph("OxBlkWith"));
        self.protect_alternatives(with_at + 4, end);
        end
    }
    /// Alternatives `| p, q => rhs | …` in `from..end`. Each right-hand
    /// side is put in brackets, so that the passes that extend a term to the
    /// end of its bracket (`if … else e`, `∃ x, e`, `∑ x ∈ s, e`, …) stop
    /// at the next alternative; the parser drops brackets around a term.
    fn protect_alternatives(&mut self, from: usize, end: usize) {
        let mut depth = 0usize;
        let mut in_pattern = false;
        let mut rhs_open = false;
        let mut i = from;
        while i < end {
            let ch = self.c[i];
            if ch == '"' {
                i = self.skip_string(i, end);
                continue;
            }
            if is_open(ch) {
                depth += 1;
                i += 1;
            } else if is_close(ch) {
                depth = depth.saturating_sub(1);
                i += 1;
            } else if ch == '|' && self.in_operator(i) {
                // `||`, `|>`, `<|`, `<|>` are operators, not alternative bars
                i += 1;
            } else if ch == '|' && (depth == 0 || in_pattern) {
                if depth == 0 && rhs_open {
                    self.edit(i, i + 1, close_then("OxBlkBar"));
                    rhs_open = false;
                } else {
                    self.edit(i, i + 1, ph("OxBlkBar"));
                }
                if depth == 0 {
                    in_pattern = true;
                }
                i += 1;
            } else if in_pattern && depth == 0 && self.starts_with_at(i, "=>") {
                self.edit(i, i + 2, then_open("OxBlkAlt"));
                in_pattern = false;
                rhs_open = true;
                i += 2;
            } else if in_pattern && depth == 0 && ch == '↦' {
                self.edit(i, i + 1, then_open("OxBlkAlt"));
                in_pattern = false;
                rhs_open = true;
                i += 1;
            } else if in_pattern && ch == ':' && self.at(i + 1) == ':' {
                self.edit(i, i + 2, ph("OxBlkCons"));
                i += 2;
            } else if in_pattern
                && ch == '.'
                && (i == 0 || !is_word_char(self.c[i - 1]))
                && self.at(i + 1).is_alphabetic()
            {
                self.edit(i, i + 1, ph("OxBlkDot"));
                i += 1;
            } else if in_pattern {
                i += 1;
            } else {
                i = self.step(i, end, true, true);
            }
        }
        if rhs_open {
            self.edit(end, end, ") ".to_string());
        }
    }
    /// `fun` / `λ` at `i`: alternatives, a pattern lambda, or a plain lambda
    /// (left alone).
    fn protect_fun(&mut self, i: usize, to: usize) -> usize {
        let kw_len = if self.c[i] == 'λ' { 1 } else { 3 };
        let after = self.skip_spaces(i + kw_len, to);
        if self.at(after) == '|' {
            let end = self.region_end(after, to, true, true);
            self.edit(i, i + kw_len, ph("OxBlkFun"));
            self.protect_alternatives(after, end);
            return end;
        }
        // Binders up to the arrow at depth 0.
        let mut depth = 0usize;
        let mut j = after;
        let mut arrow = None;
        let mut pattern = false;
        let mut group_start = None;
        let mut group_sep: Option<char> = None;
        // After a top-level `:` (`fun x : T => e`) comes the type, not binders.
        let mut in_type = false;
        while j < to {
            let ch = self.c[j];
            if in_type {
                if is_open(ch) {
                    depth += 1;
                } else if is_close(ch) {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                } else if depth == 0 && (self.starts_with_at(j, "=>") || ch == '↦') {
                    arrow = Some(j);
                    break;
                } else if depth == 0 && (ch == ',' || self.assign_at(j) || ch == '|') {
                    break;
                }
                j += 1;
                continue;
            }
            if depth == 0 && ch == ':' && self.at(j + 1) != ':' && !self.assign_at(j) {
                in_type = true;
                j += 1;
                continue;
            }
            if is_open(ch) {
                if depth == 0 {
                    group_start = Some(j);
                    group_sep = None;
                    if ch == '⟨' {
                        pattern = true;
                    }
                } else if depth == 1 && group_start == Some(j - 1) && matches!(ch, '(' | '⟨') {
                    pattern = true;
                }
                depth += 1;
            } else if is_close(ch) {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if depth == 1 && group_sep.is_none() && (ch == ',' || ch == ':') {
                group_sep = Some(ch);
                if ch == ',' && self.at(group_start.unwrap_or(j)) == '(' {
                    pattern = true;
                }
            } else if depth == 0 && (self.starts_with_at(j, "=>") || ch == '↦') {
                arrow = Some(j);
                break;
            } else if depth == 0 && (ch == ',' || self.assign_at(j) || ch == '|') {
                break;
            }
            j += 1;
        }
        let Some(arrow) = arrow else {
            return i + kw_len;
        };
        if !pattern {
            return i + kw_len;
        }
        self.edit(i, i + kw_len, ph("OxBlkFun"));
        let mut k = after;
        while k < arrow {
            if self.c[k] == '|' {
                self.edit(k, k + 1, ph("OxBlkBar"));
            } else if self.c[k] == ':' && self.at(k + 1) == ':' {
                self.edit(k, k + 2, ph("OxBlkCons"));
                k += 1;
            }
            k += 1;
        }
        let arrow_len = if self.c[arrow] == '↦' { 1 } else { 2 };
        self.edit(arrow, arrow + arrow_len, ph("OxBlkAlt"));
        arrow + arrow_len
    }
    /// `do` at `i`.
    fn protect_do(&mut self, i: usize, to: usize) -> usize {
        let after = self.skip_spaces(i + 2, to);
        let (from, end, close) = if self.at(after) == '{' {
            let close = self.region_end(after + 1, to, false, false);
            if self.at(close) != '}' {
                return i + 2;
            }
            (after + 1, close, Some(close))
        } else {
            (after, self.region_end(after, to, true, false), None)
        };
        self.edit(i, i + 2, ph("OxBlkDo"));
        if close.is_some() {
            self.edit(after, after + 1, ph("OxBlkLBrace"));
        }
        // The term of each item (after `←`, `:=` or `return`, or the whole
        // item) is put in brackets, as the right-hand sides of alternatives.
        let mut expr_open = false;
        let mut depth = 0usize;
        let mut item_start = true;
        let mut item_let = false;
        let mut item_assigned = false;
        let mut j = from;
        while j < end {
            let ch = self.c[j];
            if ch.is_whitespace() {
                j += 1;
                continue;
            }
            if ch == '"' {
                j = self.skip_string(j, end);
                item_start = false;
                continue;
            }
            if item_start {
                item_start = false;
                if self.keyword_at(j, "let") {
                    self.edit(j, j + 3, ph("OxBlkLet"));
                    item_let = true;
                    j += 3;
                    continue;
                }
                if self.keyword_at(j, "return") {
                    self.edit(j, j + 6, then_open("OxBlkReturn"));
                    expr_open = true;
                    j += 6;
                    continue;
                }
                if !self.item_binds(j, end) {
                    self.edit(j, j, "(".to_string());
                    expr_open = true;
                }
            }
            if is_open(ch) {
                depth += 1;
                j += 1;
            } else if is_close(ch) {
                depth = depth.saturating_sub(1);
                j += 1;
            } else if ch == '←' || (ch == '<' && self.at(j + 1) == '-') {
                let len = if ch == '←' { 1 } else { 2 };
                if depth == 0 && !expr_open {
                    self.edit(j, j + len, then_open("OxBlkBind"));
                    expr_open = true;
                } else {
                    self.edit(j, j + len, ph("OxBlkBind"));
                }
                item_assigned = true;
                j += len;
            } else if depth == 0 && ch == ';' && !self.in_operator(j) {
                if expr_open {
                    self.edit(j, j + 1, close_then("OxBlkSemi"));
                    expr_open = false;
                } else {
                    self.edit(j, j + 1, ph("OxBlkSemi"));
                }
                item_start = true;
                item_let = false;
                item_assigned = false;
                j += 1;
            } else if depth == 0 && self.assign_at(j) && !item_assigned {
                if expr_open {
                    self.edit(j, j + 2, ph("OxBlkAssign"));
                } else {
                    self.edit(j, j + 2, then_open("OxBlkAssign"));
                    expr_open = true;
                }
                item_assigned = true;
                j += 2;
            } else if depth == 0 && item_let && !item_assigned && ch == ':' && self.at(j + 1) != ':'
            {
                self.edit(j, j + 1, ph("OxBlkColon"));
                j += 1;
            } else {
                j = self.step(j, end, true, false);
            }
        }
        match close {
            Some(close) => {
                if expr_open {
                    self.edit(close, close + 1, close_then("OxBlkRBrace"));
                } else {
                    self.edit(close, close + 1, ph("OxBlkRBrace"));
                }
                close + 1
            }
            None => {
                if expr_open {
                    self.edit(end, end, ") ".to_string());
                }
                end
            }
        }
    }
    /// Whether the `do` item at `j` binds or assigns (`x ← e`,
    /// `x : T ← e`, `(a, b) ← e`, `⟨a, b⟩ ← e`, `x := e`): a top-level
    /// `←` / `<-` / `:=` before the item's `;` or the end of the block.
    /// Its term starts after that token, not at the item start.
    fn item_binds(&self, j: usize, end: usize) -> bool {
        let mut depth = 0usize;
        let mut k = j;
        while k < end {
            let ch = self.c[k];
            if matches!(ch, '(' | '[' | '{' | '\u{27e8}') {
                depth += 1;
            } else if matches!(ch, ')' | ']' | '}' | '\u{27e9}') {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            } else if depth == 0 {
                if ch == ';' && !self.in_operator(k) {
                    return false;
                }
                if ch == '←' || (ch == '<' && self.at(k + 1) == '-') || self.assign_at(k) {
                    return true;
                }
            }
            k += 1;
        }
        false
    }
    /// `calc` at `i`.
    fn protect_calc(&mut self, i: usize, to: usize) -> usize {
        let end = self.region_end(i + 4, to, false, false);
        // Each relation and each proof is put in brackets, as the
        // right-hand sides of alternatives.
        self.edit(i, i + 4, then_open("OxBlkCalc"));
        let mut depth = 0usize;
        let mut assigned = false;
        let mut j = i + 4;
        while j < end {
            let ch = self.c[j];
            if ch == '"' {
                j = self.skip_string(j, end);
                continue;
            }
            if is_open(ch) {
                depth += 1;
                j += 1;
            } else if is_close(ch) {
                depth = depth.saturating_sub(1);
                j += 1;
            } else if depth == 0 && ch == ';' && !self.in_operator(j) {
                self.edit(j, j + 1, around("OxBlkSemi"));
                assigned = false;
                j += 1;
            } else if depth == 0 && self.assign_at(j) && !assigned {
                self.edit(j, j + 2, around("OxBlkAssign"));
                assigned = true;
                j += 2;
            } else {
                j = self.step(j, end, true, false);
            }
        }
        self.edit(end, end, ") ".to_string());
        end
    }
}

/// Replace the structural tokens of every block term in `src` by
/// placeholders (see the module documentation).
pub(super) fn protect_block_terms(src: &str) -> String {
    let has_block = ["match", "fun", "λ", "do", "calc"]
        .iter()
        .any(|kw| src.contains(kw));
    if !has_block {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut p = Protector {
        c: &chars,
        edits: Vec::new(),
    };
    p.scan(0, chars.len(), false, false);
    if p.edits.is_empty() {
        return src.to_string();
    }
    let mut edits = p.edits;
    edits.sort_by_key(|e| e.0);
    let mut out = String::with_capacity(src.len() + 16 * edits.len());
    let mut pos = 0;
    for (start, end, text) in edits {
        if start < pos {
            continue;
        }
        out.extend(&chars[pos..start]);
        out.push_str(&text);
        pos = end;
    }
    out.extend(&chars[pos..]);
    out
}

/// Write the OxiLean tokens back for the placeholders of
/// [`protect_block_terms`].
pub(super) fn restore_block_terms(src: &str) -> String {
    if !src.contains("OxBlk") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        let boundary = i == 0 || !is_word_char(chars[i - 1]);
        if boundary && chars[i] == 'O' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            if let Some((_, text)) = PLACEHOLDERS.iter().find(|(p, _)| *p == word) {
                // One space around the token, none after `(`, `[` or `⟨`;
                // `.ctor` is one token.
                let trimmed = out.trim_end().len();
                out.truncate(trimmed);
                if !out.is_empty() && !out.ends_with(['(', '[', '\u{27e8}']) {
                    out.push(' ');
                }
                out.push_str(text);
                i = j;
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
                if word != "OxBlkDot" && i < chars.len() {
                    out.push(' ');
                }
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(src: &str) -> String {
        let protected = protect_block_terms(src);
        assert!(
            !protected.contains(" with ") || !src.contains("match"),
            "with left: {protected}"
        );
        restore_block_terms(&protected)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn match_tokens_are_protected_and_restored() {
        let src = "f = match x with | 0 => a | n + 1 => (|b|) := sorry";
        let protected = protect_block_terms(src);
        assert!(protected.contains("OxBlkMatch"));
        assert!(protected.contains("OxBlkWith"));
        assert_eq!(protected.matches("OxBlkBar").count(), 2);
        assert_eq!(protected.matches("OxBlkAlt").count(), 2);
        assert!(protected.ends_with(":= sorry"));
        assert_eq!(
            round(src),
            "f = match x with | 0 => ( a ) | n + 1 => ( (|b|) ) := sorry"
        );
    }

    #[test]
    fn named_scrutinee_motive_and_cons_patterns() {
        let src = "match (motive := T) h : x, y with | a :: l, (b | c) => e";
        let protected = protect_block_terms(src);
        assert!(protected.contains("motive  OxBlkAssign "));
        assert!(protected.contains("OxBlkColon"));
        assert!(protected.contains("OxBlkCons"));
        assert_eq!(protected.matches("OxBlkBar").count(), 2);
        assert_eq!(
            round(src),
            "match (motive := T) h : x, y with | a :: l, (b | c) => ( e)"
        );
    }

    #[test]
    fn leading_dot_constructors_in_patterns_keep_their_dot() {
        let p = protect_block_terms("match c with | .eq => a | .lt => b.c");
        assert_eq!(p.matches("OxBlkDot").count(), 2);
        assert_eq!(
            restore_block_terms(&p)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            "match c with | .eq => ( a ) | .lt => ( b.c)"
        );
    }

    #[test]
    fn match_ends_at_its_bracket_and_at_the_declaration_assign() {
        let src = "(fun x => match x with | a => (|b|)) |c| := sorry";
        let protected = protect_block_terms(src);
        assert_eq!(protected.matches("OxBlkBar").count(), 1);
        assert!(protected.contains("(|b|)) ) |c| := sorry"), "{protected}");
    }

    #[test]
    fn fun_alternatives_and_pattern_lambdas() {
        let p = protect_block_terms("fun | (a, b), c => a | _, _ => 0");
        assert!(p.starts_with(" OxBlkFun "));
        assert_eq!(p.matches("OxBlkBar").count(), 2);
        let p = protect_block_terms("fun ⟨l, s⟩ => l");
        assert!(p.contains("OxBlkFun") && p.contains("OxBlkAlt"));
        let p = protect_block_terms("fun (x : Nat) => x");
        assert!(!p.contains("OxBlk"));
        let p = protect_block_terms("fun (a, b) ↦ a");
        assert!(p.contains("OxBlkAlt"));
        let p = protect_block_terms("match a with | x => b || c | y => d");
        assert_eq!(p.matches("OxBlkBar").count(), 2, "{p}");
        assert!(p.contains("b || c"), "{p}");
        let p = protect_block_terms("fun g : SL(2, ℝ) ↦ g");
        assert!(!p.contains("OxBlk"), "{p}");
        let p = protect_block_terms("fun (⟨x, hx⟩ : T) ↦ x");
        assert!(p.contains("OxBlkFun") && p.contains("OxBlkAlt"), "{p}");
    }

    #[test]
    fn do_items_are_protected() {
        let src = "f = do { let x ← g; let y : T := h x; return (← k y) } := sorry";
        let p = protect_block_terms(src);
        for ph in [
            "OxBlkDo",
            "OxBlkLBrace",
            "OxBlkRBrace",
            "OxBlkLet",
            "OxBlkBind",
            "OxBlkColon",
            "OxBlkAssign",
            "OxBlkReturn",
        ] {
            assert!(p.contains(ph), "{ph} missing in {p}");
        }
        assert_eq!(p.matches("OxBlkSemi").count(), 2);
        assert!(p.ends_with(":= sorry"));
        assert_eq!(
            round(src),
            "f = do { let x <- ( g) ; let y : T := ( h x) ; return ( (<- k y) ) } := sorry"
        );
    }

    #[test]
    fn unbraced_do_ends_at_the_declaration_assign() {
        let p = protect_block_terms("f = do let h ← g; pure h := sorry");
        assert!(p.ends_with(":= sorry"));
        assert_eq!(p.matches("OxBlkSemi").count(), 1);
        let p = protect_block_terms("f = (do g (← h) k) := sorry");
        assert!(p.contains("OxBlkBind") && p.ends_with(") := sorry"));
    }

    #[test]
    fn calc_steps_are_protected_and_tactics_become_sorry() {
        let src = "f ⟨i, calc a < b := (h.trans (by rw [x])); _ ≤ _ := by simp⟩ := sorry";
        let p = protect_block_terms(src);
        assert_eq!(p.matches("OxBlkAssign").count(), 2);
        assert_eq!(p.matches("OxBlkSemi").count(), 1);
        assert!(!p.contains("by "));
        assert_eq!(
            round(src),
            "f ⟨i, calc ( a < b ) := ( (h.trans (sorry ))) ; ( _ ≤ _ ) := ( sorry ) ⟩ := sorry"
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
    }

    #[test]
    fn pipe_operators_are_not_alternative_bars() {
        let p = protect_block_terms("match x with | 0 => f <| g y | 1 => a |>.foo | _ => b <|> c");
        assert_eq!(p.matches("OxBlkBar").count(), 3, "{p}");
        assert!(
            p.contains("f <| g y") && p.contains("a |>.foo") && p.contains("b <|> c"),
            "{p}"
        );
        let p = protect_block_terms("match x with | 0 => by cases y <;> simp | _ => b");
        assert_eq!(p.matches("OxBlkBar").count(), 2, "{p}");
        assert!(!p.contains("simp") && !p.contains("<;>"), "{p}");
    }

    #[test]
    fn right_hand_sides_items_and_steps_are_bracketed() {
        // `if … else e`, `∃ x, e` and `∑ x ∈ s, e` run to the end of their
        // bracket: the brackets stop them at the next alternative / item.
        let r = round("f = match x with | 0 => if c then a else b | _ => d := sorry");
        assert_eq!(
            r,
            "f = match x with | 0 => ( if c then a else b ) | _ => ( d ) := sorry"
        );
        let r = round("f = do let y ← g; if c then a else b; pure y := sorry");
        assert_eq!(
            r,
            "f = do let y <- ( g) ; (if c then a else b) ; (pure y ) := sorry"
        );
        let r = round("f = do y ← g; pure y := sorry");
        assert_eq!(r, "f = do y <- ( g) ; (pure y ) := sorry");
        // A bare bind with an ascription or a pattern brackets only its term.
        let r = round("f = do x : T ← g; pure x := sorry");
        assert_eq!(r, "f = do x : T <- ( g) ; (pure x ) := sorry");
        let r = round("f = do (a, b) ← g; pure a := sorry");
        assert_eq!(r, "f = do (a, b) <- ( g) ; (pure a ) := sorry");
    }

    #[test]
    fn a_match_ends_at_the_separator_of_an_enclosing_item() {
        // The `;` after the last alternative belongs to the `do` block, and
        // the items after it are protected as items.
        let p = protect_block_terms(
            "f = do match x with | 0 => a | _ => b; let y ← g; pure y := sorry",
        );
        assert_eq!(p.matches("OxBlkSemi").count(), 2, "{p}");
        assert_eq!(p.matches("OxBlkLet").count(), 1, "{p}");
        // A `let` body `;` inside an alternative is the `let`'s own.
        let p = protect_block_terms("f = match x with | 0 => have h := a; h | _ => b := sorry");
        assert_eq!(p.matches("OxBlkBar").count(), 2, "{p}");
    }

    #[test]
    fn match_without_with_is_left_alone() {
        let src = "f = match x := sorry";
        assert_eq!(protect_block_terms(src), src);
    }

    #[test]
    fn identifiers_containing_keywords_are_not_block_terms() {
        let src = "domatch x withdraw dodo := sorry";
        assert_eq!(protect_block_terms(src), src);
        assert_eq!(restore_block_terms("OxBlkUnknown x"), "OxBlkUnknown x");
    }
}
