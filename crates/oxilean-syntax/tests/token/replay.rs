//! Replay of `tests/fixtures/token_fixture.out` against the port: for every line Lean printed, the
//! same driver written in Rust (the functions below mirror `tests/fixtures/token_fixture.lean`
//! line by line) produces its record text, and the two texts must be equal.
//!
//! Included by `tests/token_lean.rs` and by the unit tests of `src/token` (planted faults); the
//! including module provides the crate as `super::ox` and the cases module as `super::cases`.

use super::cases::{read_cases, Case, Group, GroupKind};
use super::common::{encode_name as enc, hex, try_decode_hex as unhex};
use super::ox::name::{
    is_id_begin_escape, is_id_end_escape, is_id_first, is_id_rest, is_letter_like,
    is_sub_script_alnum, Name,
};
use super::ox::parser::{
    adapt_cacheable_context_fn, run_parser_fn, AliasEntry, CacheableParserContext, EnvRef,
    InputContext, OpenDecl, Parser, ParserCategory, ParserConst, ParserConstError, ParserContext,
    ParserEnv, ParserFn, ParserModuleContext, ParserResolution, ParserState,
};
use super::ox::syntax::{kinds, BytePos, SourceInfo, Syntax, SyntaxNodeKind};
use super::ox::token::classes::{is_alpha, is_digit, is_quotable_char_default, is_whitespace};
use super::ox::token::leaves::{
    char_lit_fn, check_tail_linebreak, check_tail_no_ws, check_tail_ws, field_idx_fn, hexnum_fn,
    ident_eq_fn, ident_fn, name_lit_fn, non_reserved_symbol_fn, num_lit_fn, scientific_lit_fn,
    str_lit_fn, symbol_fn, unicode_symbol_fn,
};
use super::ox::token::{peek_token, raw_ident_fn, token_fn, whitespace, Token, TokenTable};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// The fixture text.
pub const FIXTURE_TEXT: &str = include_str!("../fixtures/token_fixture.out");

/// An environment that is nothing but a token table (the reader reads only the table, which the
/// context carries; the environment view is required by the context type).
struct TokenOnlyEnv {
    tokens: TokenTable,
}

impl ParserEnv for TokenOnlyEnv {
    fn category(&self, _name: &Name) -> Option<&ParserCategory> {
        None
    }
    fn category_names(&self) -> Vec<Name> {
        Vec::new()
    }
    fn token_table(&self) -> TokenTable {
        self.tokens.clone()
    }
    fn is_syntax_node_kind(&self, _kind: &Name) -> bool {
        false
    }
    fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
        None
    }
    fn contains_parser_const(&self, _decl_name: &Name) -> bool {
        false
    }
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        Err(ParserConstError::Unknown(decl_name.clone()))
    }
    fn resolve_parser_name(
        &self,
        _ns: &Name,
        _open: &[OpenDecl],
        _ident: &Syntax,
    ) -> Vec<ParserResolution> {
        Vec::new()
    }
    fn is_namespace(&self, _ns: &Name) -> bool {
        false
    }
    fn activate_scoped(&self, _ns: &Name) -> Option<EnvRef> {
        None
    }
}

fn kind_name(kind: &SyntaxNodeKind) -> String {
    let table: [(&Name, &str); 7] = [
        (kinds::num_lit(), "num"),
        (kinds::scientific_lit(), "sci"),
        (kinds::str_lit(), "str"),
        (kinds::char_lit(), "char"),
        (kinds::name_lit(), "name"),
        (kinds::field_idx(), "field"),
        (kinds::hexnum(), "hexnum"),
    ];
    for (k, text) in table {
        if kind == k {
            return text.to_owned();
        }
    }
    format!("node:{}", enc(kind))
}

fn info_text(info: SourceInfo) -> String {
    match info {
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } => format!(
            "{}-{},{}-{},{}-{}",
            leading.start.byte_idx(),
            leading.stop.byte_idx(),
            pos.byte_idx(),
            end_pos.byte_idx(),
            trailing.start.byte_idx(),
            trailing.stop.byte_idx()
        ),
        SourceInfo::Synthetic {
            pos,
            end_pos,
            canonical,
        } => format!(
            "S{}-{}{}",
            pos.byte_idx(),
            end_pos.byte_idx(),
            if canonical { "c" } else { "" }
        ),
        SourceInfo::None => "N".to_owned(),
    }
}

fn flags(stx: &Syntax, source: &str) -> String {
    let mut out = String::new();
    out.push(if check_tail_ws(stx) { 'w' } else { '-' });
    out.push(if check_tail_no_ws(stx) { 'n' } else { '-' });
    out.push(if check_tail_linebreak(stx, source) {
        'l'
    } else {
        '-'
    });
    out
}

fn stx_text(stx: &Syntax) -> String {
    match stx {
        Syntax::Atom(atom) => format!("tok@{}:{}", info_text(atom.info), hex(&atom.val)),
        Syntax::Ident(ident) => format!(
            "ident@{}:{}={}",
            info_text(ident.info),
            hex(&ident.raw_val),
            enc(&ident.val)
        ),
        Syntax::Node(node) => match node.args.as_slice() {
            [Syntax::Atom(atom)] if node.info == SourceInfo::None => format!(
                "{}@{}:{}",
                kind_name(&node.kind),
                info_text(atom.info),
                hex(&atom.val)
            ),
            _ => format!("node:{}#{}", enc(&node.kind), node.args.len()),
        },
        Syntax::Missing => "missing".to_owned(),
    }
}

fn tok_record(stx: &Syntax, source: &str) -> String {
    format!("{}:{}", stx_text(stx), flags(stx, source))
}

fn tc_text(s: &ParserState) -> String {
    format!(
        "tc={}-{}",
        s.cache.token_cache.start_pos.byte_idx(),
        s.cache.token_cache.stop_pos.byte_idx()
    )
}

fn top(s: &ParserState) -> Syntax {
    s.stx_stack.back().cloned().unwrap_or_default()
}

fn err_record(start: usize, sz0: usize, s: &ParserState) -> String {
    let top_text = if s.stack_size() > sz0 {
        stx_text(&top(s))
    } else {
        "-".to_owned()
    };
    match &s.error_msg {
        Some(e) => format!(
            "ERROR@{start}:{}:{}/{sz0}:{top_text}:{}:{}",
            s.pos.byte_idx(),
            s.stack_size(),
            hex(&e.to_string()),
            stx_text(&e.unexpected_tk)
        ),
        None => "NOERROR".to_owned(),
    }
}

fn record_after(start: usize, sz0: usize, s: &ParserState, source: &str) -> String {
    if s.has_error() {
        return format!("{}|{}", err_record(start, sz0, s), tc_text(s));
    }
    let top_text = if s.stack_size() > sz0 {
        tok_record(&top(s), source)
    } else {
        "-".to_owned()
    };
    format!(
        "{top_text}|pos={}|sz={}/{sz0}|{}",
        s.pos.byte_idx(),
        s.stack_size(),
        tc_text(s)
    )
}

/// One input with its context.
struct Run {
    input: String,
    ictx: InputContext,
    module: ParserModuleContext,
    tokens: TokenTable,
}

impl Run {
    fn new(input: &str, tokens: &TokenTable) -> Run {
        let env: EnvRef = Arc::new(TokenOnlyEnv {
            tokens: tokens.clone(),
        });
        Run {
            input: input.to_owned(),
            ictx: InputContext::new(input, "<input>"),
            module: ParserModuleContext::new(env),
            tokens: tokens.clone(),
        }
    }

    /// `fn.run ictx pmctx tks s`.
    fn run_with(
        &self,
        p: &ParserFn,
        ictx: &InputContext,
        tokens: &TokenTable,
        s: &mut ParserState,
    ) {
        run_parser_fn(p, ictx.clone(), self.module.clone(), tokens.clone(), s);
    }

    fn run(&self, p: &ParserFn, s: &mut ParserState) {
        self.run_with(p, &self.ictx, &self.tokens, s);
    }

    /// `startState`: whitespace from the start of the input.
    fn start_state(&self) -> ParserState {
        let mut s = ParserState::new(&self.input, BytePos::ZERO);
        self.run(&fn_of(whitespace), &mut s);
        s
    }
}

fn fn_of(f: fn(&ParserContext, &mut ParserState)) -> ParserFn {
    Arc::new(f)
}

fn token_fn0() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| token_fn(&[], c, s))
}

fn raw_ident_fn0() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| raw_ident_fn(true, c, s))
}

fn forbidding(tk: &str, p: ParserFn) -> ParserFn {
    let tk = Token::from(tk);
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| CacheableParserContext {
            forbidden_tks: Arc::from(vec![tk.clone()]),
            ..c.clone()
        },
        p,
    )
}

fn is_dot_atom(stx: &Syntax) -> bool {
    matches!(stx, Syntax::Atom(atom) if &*atom.val == ".")
}

/// `lexProbe` for one input.
fn lex_stream(input: &str, tokens: &TokenTable) -> String {
    let run = Run::new(input, tokens);
    let mut s = run.start_state();
    if s.has_error() {
        return format!("W{}:{}", err_record(0, 0, &s), tc_text(&s));
    }
    let mut acc: Vec<String> = Vec::new();
    let mut after_dot: Option<bool> = None;
    let mut prev_end: Option<usize> = None;
    let mut fuel = 10_000usize;
    loop {
        if fuel == 0 {
            acc.push("FUEL".to_owned());
            break;
        }
        if s.pos.byte_idx() >= run.ictx.end_pos().byte_idx() {
            break;
        }
        let start = s.pos.byte_idx();
        let ws_before = prev_end.is_none_or(|e| start > e);
        let c = run.ictx.get(s.pos);
        let (tag, p): (&str, ParserFn) = match (after_dot, ws_before) {
            (Some(dot_ws), false) => {
                if !dot_ws && is_digit(c) && c != '0' {
                    ("F", fn_of(field_idx_fn))
                } else if is_id_first(c) || is_id_begin_escape(c) {
                    ("R", raw_ident_fn0())
                } else {
                    ("T", token_fn0())
                }
            }
            _ => ("T", token_fn0()),
        };
        let sz0 = s.stack_size();
        run.run(&p, &mut s);
        if s.has_error() {
            acc.push(format!(
                "{tag}{}:{}",
                err_record(start, sz0, &s),
                tc_text(&s)
            ));
            break;
        }
        let stx = top(&s);
        let stop = stx
            .get_tail_pos(false)
            .map_or(s.pos.byte_idx(), BytePos::byte_idx);
        acc.push(format!(
            "{tag}{}:{}:{}:{}",
            tok_record(&stx, input),
            s.pos.byte_idx(),
            s.stack_size(),
            tc_text(&s)
        ));
        after_dot = is_dot_atom(&stx).then_some(ws_before);
        prev_end = Some(stop);
        fuel -= 1;
    }
    acc.join(" ")
}

/// `leafProbe` for one input.
fn leaf_records(p1: &str, p2: &str, input: &str, tokens: &TokenTable) -> String {
    let run = Run::new(input, tokens);
    let s0 = run.start_state();
    let start = s0.pos.byte_idx();
    let id = Name::from_lean_string(p1).expect("the identEq parameter is a name");
    let fns: Vec<(&str, ParserFn)> = vec![
        ("tokenFn", token_fn0()),
        ("identFn", fn_of(ident_fn)),
        ("rawIdentFn", raw_ident_fn0()),
        ("numLitFn", fn_of(num_lit_fn)),
        ("scientificLitFn", fn_of(scientific_lit_fn)),
        ("strLitFn", fn_of(str_lit_fn)),
        ("charLitFn", fn_of(char_lit_fn)),
        ("nameLitFn", fn_of(name_lit_fn)),
        ("fieldIdxFn", fn_of(field_idx_fn)),
        ("hexnumFn", fn_of(hexnum_fn)),
        ("symbolFn", symbol_fn(p1)),
        ("nonReservedSymbolFn", non_reserved_symbol_fn(p1)),
        ("unicodeSymbolFn", unicode_symbol_fn(p1, p2)),
        ("identEqFn", ident_eq_fn(id)),
        ("identFnForbidden", forbidding(p1, fn_of(ident_fn))),
        ("tokenFnForbidden", forbidding(p1, token_fn0())),
    ];
    let out: Vec<String> = fns
        .iter()
        .map(|(name, p)| {
            let mut s = s0.clone();
            run.run(p, &mut s);
            format!("{name}={}", record_after(start, s0.stack_size(), &s, input))
        })
        .collect();
    out.join("\t")
}

/// `peekFn` of the driver: `peekToken`, its result pushed.
fn peek_fn() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let sz0 = s.stack_size();
        let start = s.pos.byte_idx();
        match peek_token(c, s) {
            Ok(stx) => s.push_syntax(Syntax::mk_node(Name::mk_simple("peekOk"), vec![stx])),
            Err(peek_error) => {
                let text = err_record(start, sz0, s);
                peek_error.restore(s);
                s.push_syntax(Syntax::mk_atom(&text));
            }
        }
    })
}

fn peek_text(s: &ParserState, source: &str) -> String {
    match top(s) {
        Syntax::Node(node) => format!(
            "peek={}",
            tok_record(node.args.first().unwrap_or(&Syntax::Missing), source)
        ),
        Syntax::Atom(atom) => format!("peek={}", atom.val),
        _ => "peek=?".to_owned(),
    }
}

/// `cacheProbe` for one input.
fn cache_records(p: &str, input: &str, tokens: &TokenTable) -> String {
    let run = Run::new(input, tokens);
    let s0 = run.start_state();
    let start = s0.pos.byte_idx();
    let sz0 = s0.stack_size();
    let rd = token_fn0();
    let record = |s: &ParserState| record_after(start, sz0, s, input);
    let after = |p: &ParserFn, ictx: &InputContext, tokens: &TokenTable, from: &ParserState| {
        let mut s = from.clone();
        run.run_with(p, ictx, tokens, &mut s);
        s
    };
    let mut cached = after(&rd, &run.ictx, tokens, &s0);
    cached.restore(sz0, s0.pos);
    let mut extended = tokens.clone();
    extended.insert(p);
    let forb = forbidding(p, rd.clone());
    let c1 = record(&after(&forb, &run.ictx, tokens, &s0));
    let c2 = record(&after(&forb, &run.ictx, tokens, &cached));
    let s3 = after(&peek_fn(), &run.ictx, tokens, &s0);
    let peek = format!(
        "{}|pos={}|sz={}/{sz0}|{}",
        peek_text(&s3, input),
        s3.pos.byte_idx(),
        s3.stack_size(),
        tc_text(&s3)
    );
    let mut s3_popped = s3.clone();
    s3_popped.pop_syntax();
    let c3 = record(&after(&forb, &run.ictx, tokens, &s3_popped));
    let c4a = record(&after(&rd, &run.ictx, &extended, &s0));
    let c4b = record(&after(&rd, &run.ictx, &extended, &cached));
    let (c5a, c5b) = if start < input.len() {
        let ictx5 = run.ictx.with_end_pos(BytePos::new(start + 1));
        (
            record(&after(&rd, &ictx5, tokens, &s0)),
            record(&after(&rd, &ictx5, tokens, &cached)),
        )
    } else {
        ("-".to_owned(), "-".to_owned())
    };
    let ident_forb = forbidding(p, fn_of(ident_fn));
    let c6a = record(&after(&ident_forb, &run.ictx, tokens, &s0));
    let c6b = record(&after(&ident_forb, &run.ictx, tokens, &cached));
    // 7: `tokenFn` at the second character, inside the range of the cached token.
    let (c7a, c7b) = match input.get(start..).and_then(|rest| rest.chars().next()) {
        Some(ch) => {
            let inside = start + ch.len_utf8();
            let at = |from: &ParserState| {
                let mut s = from.clone();
                s.set_pos(BytePos::new(inside));
                s
            };
            let record7 = |s: &ParserState| record_after(inside, sz0, s, input);
            (
                record7(&after(&rd, &run.ictx, tokens, &at(&s0))),
                record7(&after(&rd, &run.ictx, tokens, &at(&cached))),
            )
        }
        None => ("-".to_owned(), "-".to_owned()),
    };
    [c1, c2, peek, c3, c4a, c4b, c5a, c5b, c6a, c6b, c7a, c7b].join("\t")
}

/// `classProbe` for one code point.
fn class_bits(cp: u32) -> String {
    let c = char::from_u32(cp).unwrap_or('\0');
    [
        is_whitespace(c),
        is_digit(c),
        is_alpha(c),
        is_id_first(c),
        is_id_rest(c),
        is_letter_like(c),
        is_sub_script_alnum(c),
        is_id_begin_escape(c),
        is_id_end_escape(c),
        is_quotable_char_default(c),
    ]
    .iter()
    .map(|b| if *b { '1' } else { '0' })
    .collect()
}

/// The outcome of a replay.
#[derive(Debug, Default)]
pub struct Report {
    /// Lines compared, per tag (`LEX`, `LEAF`, `CACHE`, `CLASS`).
    pub checked: BTreeMap<String, usize>,
    /// Lines where the port differs from Lean (with both texts).
    pub mismatches: Vec<String>,
    /// Inconsistencies between the cases file and the fixture.
    pub problems: Vec<String>,
}

impl Report {
    /// The number of lines compared.
    pub fn total(&self) -> usize {
        self.checked.values().sum()
    }
}

fn table_from(set: &BTreeSet<String>) -> TokenTable {
    set.iter().map(String::as_str).collect()
}

fn decode_list(text: &str) -> Result<Vec<String>, String> {
    text.split(',')
        .filter(|t| !t.is_empty())
        .map(unhex)
        .collect()
}

/// What the port prints for a case of a group of kind `kind`.
fn ours(kind: GroupKind, case: &Case, tokens: &TokenTable) -> Result<String, String> {
    Ok(match kind {
        GroupKind::Lex => lex_stream(&case.input, tokens),
        GroupKind::Leaf => leaf_records(&case.params[0], &case.params[1], &case.input, tokens),
        GroupKind::Cache => cache_records(&case.params[0], &case.input, tokens),
        GroupKind::Class => {
            let cp = u32::from_str_radix(case.input.trim(), 16)
                .map_err(|e| format!("line {}: bad code point: {e}", case.line_no))?;
            class_bits(cp)
        }
    })
}

/// Replays the whole fixture.
pub fn replay() -> Report {
    let mut report = Report::default();
    let groups = match read_cases() {
        Ok(groups) => groups,
        Err(e) => {
            report.problems.push(e);
            return report;
        }
    };
    let by_name: HashMap<&str, &Group> = groups.iter().map(|g| (g.name.as_str(), g)).collect();
    let mut base: BTreeSet<String> = BTreeSet::new();
    let mut table = TokenTable::new();
    let mut group: Option<&Group> = None;
    let mut seen: BTreeSet<(String, usize)> = BTreeSet::new();
    for (line_index, line) in FIXTURE_TEXT.lines().enumerate() {
        let line_no = line_index + 1;
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.splitn(5, '\t').collect();
        match fields.as_slice() {
            ["B", token] => match unhex(token) {
                Ok(token) => {
                    base.insert(token);
                }
                Err(e) => report.problems.push(format!("fixture line {line_no}: {e}")),
            },
            ["G", name] => {
                group = by_name.get(name).copied();
                if group.is_none() {
                    report
                        .problems
                        .push(format!("fixture line {line_no}: unknown group {name}"));
                }
                table = table_from(&base);
            }
            ["T", added, removed] => match (decode_list(added), decode_list(removed)) {
                (Ok(added), Ok(removed)) => {
                    let mut set = base.clone();
                    set.extend(added);
                    for token in &removed {
                        set.remove(token);
                    }
                    table = table_from(&set);
                }
                (Err(e), _) | (_, Err(e)) => {
                    report.problems.push(format!("fixture line {line_no}: {e}"))
                }
            },
            [tag, group_name, index, input_hex, lean] => {
                let Some(g) = group.filter(|g| g.name == *group_name) else {
                    report
                        .problems
                        .push(format!("fixture line {line_no}: outside its group"));
                    continue;
                };
                let Some(case) = index.parse().ok().and_then(|i| g.case(i)) else {
                    report
                        .problems
                        .push(format!("fixture line {line_no}: no such input"));
                    continue;
                };
                if hex(&case.input) != *input_hex {
                    report.problems.push(format!(
                        "fixture line {line_no}: the input of [{group_name}] #{index} changed \
                         (regenerate the fixture)"
                    ));
                    continue;
                }
                let expected_tag = match g.kind {
                    GroupKind::Lex => "LEX",
                    GroupKind::Leaf => "LEAF",
                    GroupKind::Cache => "CACHE",
                    GroupKind::Class => "CLASS",
                };
                if *tag != expected_tag {
                    report
                        .problems
                        .push(format!("fixture line {line_no}: tag {tag}"));
                    continue;
                }
                seen.insert((g.name.clone(), case.index));
                *report.checked.entry((*tag).to_owned()).or_default() += 1;
                match ours(g.kind, case, &table) {
                    Ok(text) if text == *lean => {}
                    Ok(text) => report.mismatches.push(format!(
                        "[{group_name}] #{index} {:?} (cases line {})\n    lean: {lean}\n    ours: {text}",
                        case.input, case.line_no
                    )),
                    Err(e) => report.problems.push(e),
                }
            }
            _ => report
                .problems
                .push(format!("fixture line {line_no}: malformed")),
        }
    }
    for g in &groups {
        for case in g.cases() {
            if !seen.contains(&(g.name.clone(), case.index)) {
                report.problems.push(format!(
                    "[{}] #{} (cases line {}) has no line in the fixture (regenerate it)",
                    g.name, case.index, case.line_no
                ));
            }
        }
    }
    if base.is_empty() {
        report
            .problems
            .push("the fixture has no base token table".to_owned());
    }
    report
}
