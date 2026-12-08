//! **Replaying the native cases** (W10 decision N5.2 points 2, 3 and 7): each case is run in Rust
//! as the generated Lean program runs it ([`super::lean`]), and its line is compared with real
//! Lean's `R` line of `cases.out`.
//!
//! What the Rust run mirrors:
//!
//! * the input context is `mkInputContext input "<input>" (endPos := ⟨end⟩)`
//!   (`Lean/Parser/Extension.lean:527-545`; since S0c2 the crate's own port,
//!   `InputContext::mk_input_context`): the text is `String.crlfToLf input`, and the end
//!   position is carried over through its line and column (`text.toPosition endPos`, then
//!   `ofPosition` in the normalized text), and used only when it is within the normalized text;
//!   the start position is the case's, unmapped (Lean's `setPos ⟨start⟩`);
//! * the token table is the `T` line of the output (every token of `getTokenTable env`, so the
//!   Rust side runs with Lean's table, Mathlib's tokens included); without a `T` line the caller
//!   names the table;
//! * the module context has the case's options (`opt:`) and open declarations (`open=`); the
//!   environment is the toolchain environment of the shipped grammar, except for a
//!   `grammar=mathlib` case of a Mathlib family, which runs in the environment of its family's
//!   program (`import Lean` and the family's modules, [`super::menv`]; the merge of `script`:
//!   N5.2 point 4 assumed no case reaches a category with Mathlib entries, the script author's
//!   cases do), and is skipped with a named message without `OXILEAN_MODORDER_ROOT`;
//! * the context settings `prec`, `quot`, `forbid`, `saved` are one `adaptCacheableContextFn`
//!   around the parser;
//! * a case with `grammar=mathlib` is evaluated with the compiler over the toolchain and the
//!   Mathlib layer of the grammar dump `OXILEAN_GRAMMAR_ROOT`, and is skipped with a named
//!   message without it.

use super::cases::{NativeCase, NativeCtx};
use super::expr::{eval_text, take_helper_stderr, EvalError};
use super::menv::{has_program, program_env, SKIP_NO_MODORDER_ROOT};
use crate::engine::expr::EngineCompiler;
use crate::engine::oracle::{compiler, env, state_line};
use oxilean_syntax::engine::EngineAlgebra;
use oxilean_syntax::grammar::{embedded, Compiler, Grammar, LayerKind};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    adapt_cacheable_context_fn, run_parser_fn, CacheableParserContext, DataValue, EnvRef,
    InputContext, OpenDecl, ParserFn, ParserModuleContext, ParserState,
};
use oxilean_syntax::syntax::BytePos;
use oxilean_syntax::token::{Token, TokenTable};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// The message of a `grammar=mathlib` case without the grammar dump.
pub const SKIP_NO_GRAMMAR_ROOT: &str =
    "skipped: OXILEAN_GRAMMAR_ROOT is not set (case needs Mathlib's grammar layer)";

/// Real Lean's output on a native program: the `R` lines by case id, the `T` line's tokens,
/// the other lines (standard error: panics, traces) in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// `R` lines by id.
    pub lines: BTreeMap<String, String>,
    /// The tokens of the `T` line (decoded), when there is one.
    pub tokens: Option<Vec<String>>,
    /// Every other line.
    pub other: Vec<String>,
}

fn decode_hex(field: &str) -> Result<String, String> {
    if !field.len().is_multiple_of(2) {
        return Err(format!("odd hex field {field:?}"));
    }
    let bytes: Vec<u8> = (0..field.len() / 2)
        .map(|i| {
            field
                .get(2 * i..2 * i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .ok_or_else(|| format!("bad hex field {field:?}"))
        })
        .collect::<Result<_, _>>()?;
    String::from_utf8(bytes).map_err(|e| format!("hex field not UTF-8: {e}"))
}

/// Reads the output of a native program.
pub fn parse_answers(text: &str) -> Result<Answers, String> {
    let mut out = Answers::default();
    for line in text.lines() {
        if line.starts_with("R\t") {
            let id = line.split('\t').nth(1).unwrap_or_default().to_owned();
            if out.lines.insert(id.clone(), line.to_owned()).is_some() {
                return Err(format!("two R lines for {id}"));
            }
        } else if let Some(rest) =
            line.strip_prefix("T\t")
                .or(if line == "T" { Some("") } else { None })
        {
            if out.tokens.is_some() {
                return Err("two T lines".to_owned());
            }
            let tokens = rest
                .split('\t')
                .filter(|f| !f.is_empty())
                .map(decode_hex)
                .collect::<Result<Vec<_>, _>>()?;
            out.tokens = Some(tokens);
        } else {
            out.other.push(line.to_owned());
        }
    }
    Ok(out)
}

/// A token table of the given tokens.
pub fn token_table<'a>(tokens: impl IntoIterator<Item = &'a str>) -> TokenTable {
    let mut table = TokenTable::new();
    for tk in tokens {
        table.insert(tk);
    }
    table
}

/// The token table of the shipped toolchain grammar (`data/core.tokens.txt`).
pub fn core_tokens() -> TokenTable {
    token_table(embedded::CORE_TOKENS.lines().filter(|l| !l.is_empty()))
}

/// The compiler over the toolchain and Mathlib layers of `OXILEAN_GRAMMAR_ROOT` (one per test
/// process); `None` without the variable.
pub fn mathlib_compiler() -> Option<&'static EngineCompiler> {
    static COMPILER: OnceLock<Option<EngineCompiler>> = OnceLock::new();
    COMPILER
        .get_or_init(|| Some(Compiler::new(EngineAlgebra, mathlib_grammar()?.clone())))
        .as_ref()
}

/// The toolchain and Mathlib layers of `OXILEAN_GRAMMAR_ROOT` (one per test process); `None`
/// without the variable.
pub fn mathlib_grammar() -> Option<&'static Arc<Grammar>> {
    static GRAMMAR: OnceLock<Option<Arc<Grammar>>> = OnceLock::new();
    GRAMMAR
        .get_or_init(|| {
            let root = crate::grammar::root()?;
            let core = Arc::new(embedded::core_layer().expect("the shipped grammar loads"));
            let mathlib = crate::grammar::env_layer(&root, "mathlib", LayerKind::Mathlib);
            let mut grammar = Grammar::new();
            grammar.push_shared(core);
            grammar.push_shared(mathlib);
            Some(Arc::new(grammar))
        })
        .as_ref()
}

/// The module context of a case: [`module_context`] over the environment the case runs in, the
/// environment of its family's program for a `grammar=mathlib` case of a Mathlib family
/// ([`super::menv`]), the toolchain environment otherwise.
pub fn case_module_context(case: &NativeCase) -> Result<ParserModuleContext, Outcome> {
    let env: EnvRef = match (&case.family, mathlib_grammar()) {
        (Some(family), Some(grammar)) if case.ctx.mathlib && has_program(family) => {
            program_env(family, grammar).map_err(|e| {
                if e == SKIP_NO_MODORDER_ROOT {
                    Outcome::Skipped(e)
                } else {
                    Outcome::Broken(format!("{}: {e}", case.origin))
                }
            })?
        }
        _ => Arc::new(env().env.clone()),
    };
    Ok(module_context_in(env, &case.ctx))
}

/// The input context of a case: the crate's port of Lean's `mkInputContext`
/// ([`InputContext::mk_input_context`], `Lean/Parser/Extension.lean:527-545`), with line endings
/// normalized as the runner's `mkInputContext input "<input>"` does (so the author's cases with
/// `\r\n` check the port against real Lean).
pub fn input_context(case: &NativeCase) -> InputContext {
    let end = case.ctx.end.map(BytePos::new);
    if END_AS_GIVEN.with(std::cell::Cell::get) {
        let whole = InputContext::mk_input_context(&case.input, "<input>", true, None);
        return match end {
            Some(end) => whole.with_end_pos(end),
            None => whole,
        };
    }
    InputContext::mk_input_context(&case.input, "<input>", true, end)
}

thread_local! {
    /// The planted fault of the end position (S0e): `end=n` taken as the byte position `n` of
    /// the text with normalized line ends, without Lean's way through line and column.
    /// Switched on by the harness's own test only, on its own thread.
    pub static END_AS_GIVEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The module context of a case.
pub fn module_context(ctx: &NativeCtx) -> ParserModuleContext {
    module_context_in(Arc::new(env().env.clone()), ctx)
}

/// The module context of a case's settings over the environment `env`.
pub fn module_context_in(env: EnvRef, ctx: &NativeCtx) -> ParserModuleContext {
    let mut module = ParserModuleContext::new(env);
    for (name, value) in &ctx.opts {
        module.options = module
            .options
            .set(Name::dotted(name), DataValue::OfBool(*value));
    }
    let opens: Vec<OpenDecl> = ctx
        .opens
        .iter()
        .map(|ns| OpenDecl::Simple {
            ns: Name::dotted(ns),
            except: Vec::new(),
        })
        .collect();
    module.open_decls = Arc::from(opens);
    module
}

/// The parser with the case's change of the cacheable context.
pub fn with_ctx(ctx: &NativeCtx, f: ParserFn) -> ParserFn {
    if !ctx.changes_cacheable() {
        return f;
    }
    let ctx = ctx.clone();
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| {
            let mut c = c.clone();
            if let Some(prec) = ctx.prec {
                c.prec = prec;
            }
            if let Some(quot) = ctx.quot {
                c.quot_depth = quot;
            }
            if let Some(tk) = &ctx.forbid {
                c.forbidden_tks = Arc::from(vec![Token::from(tk.as_str())]);
            }
            if let Some(saved) = ctx.saved {
                c.saved_pos = Some(BytePos::new(saved));
            }
            c
        },
        f,
    )
}

/// What one case gives against Lean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Lean's line, exactly.
    Identical,
    /// A different line (ours, Lean's).
    Different(String, String),
    /// The run recorded an engine gap: the native's name and the part of a `Partial` native.
    Gap(String, Option<String>),
    /// Not run, with the named reason.
    Skipped(String),
    /// Not run: the expression names a constant that has no port on the Rust side (the
    /// constant as written), and real Lean has a line for the case (S0c1b; a Verso function
    /// before the Verso track: `Lean.Doc.Parser.documentFn {}`).
    Unported(String),
    /// The case does not evaluate, or Lean has no line for it.
    Broken(String),
}

/// Runs a case in Rust with a token table: the final state, or why it was not run.
pub fn run(case: &NativeCase, tokens: &TokenTable) -> Result<ParserState, Outcome> {
    let compiler = if case.ctx.mathlib {
        mathlib_compiler().ok_or_else(|| Outcome::Skipped(SKIP_NO_GRAMMAR_ROOT.to_owned()))?
    } else {
        compiler()
    };
    // What the helpers print while the case is evaluated (before the parser runs, as Lean's
    // `#eval` evaluates the expression first) is the start of the case's standard error.
    let _ = take_helper_stderr();
    let value = eval_text(compiler, &case.expr).map_err(|e| match e {
        EvalError::NoPort(x) => Outcome::Unported(x),
        other => Outcome::Broken(format!("{}: {other}", case.origin)),
    })?;
    let parser = value
        .into_parser()
        .map_err(|e| Outcome::Broken(format!("{}: not a parser: {e}", case.origin)))?;
    let module = case_module_context(case)?;
    let f = with_ctx(&case.ctx, parser.func);
    let mut s = ParserState::new(&case.input, BytePos::new(case.start));
    s.lean_stderr = take_helper_stderr();
    if case.pending {
        s.mk_unexpected_error("pending error", Vec::new(), true);
    }
    run_parser_fn(&f, input_context(case), module, tokens.clone(), &mut s);
    Ok(s)
}

/// The outcome of one case against Lean's line.
pub fn outcome(case: &NativeCase, tokens: &TokenTable, answers: &Answers) -> Outcome {
    let state = match run(case, tokens) {
        Ok(s) => s,
        // A constant without a port counts only when Lean elaborated the case.
        Err(Outcome::Unported(x)) if !answers.lines.contains_key(&case.id) => {
            return Outcome::Broken(format!(
                "{}: {x} has no port on the Rust side, and Lean has no line for {}",
                case.origin, case.id
            ))
        }
        Err(outcome) => return outcome,
    };
    if let Some(gap) = &state.gap {
        return Outcome::Gap(gap.name(), gap.part());
    }
    let Some(lean) = answers.lines.get(&case.id) else {
        return Outcome::Broken(format!("{}: no Lean line for {}", case.origin, case.id));
    };
    let ours = state_line(&case.id, &state);
    if &ours == lean {
        Outcome::Identical
    } else {
        Outcome::Different(ours, lean.clone())
    }
}

/// Every case against the answers, with the `T` line's token table (or `fallback` when the
/// output has no `T` line).
pub fn replay<'a>(
    cases: &'a [NativeCase],
    answers: &Answers,
    fallback: Option<&TokenTable>,
) -> Result<Vec<(&'a NativeCase, Outcome)>, String> {
    let tokens = match (&answers.tokens, fallback) {
        (Some(tokens), _) => token_table(tokens.iter().map(String::as_str)),
        (None, Some(table)) => table.clone(),
        (None, None) => return Err("the output has no T line".to_owned()),
    };
    Ok(cases
        .iter()
        .map(|case| (case, outcome(case, &tokens, answers)))
        .collect())
}

/// Counts of a replay, for messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Identical lines.
    pub identical: usize,
    /// Different lines (id, decoded ours, decoded Lean's).
    pub different: Vec<String>,
    /// Gaps by case id: (native, part).
    pub gaps: BTreeMap<String, (String, Option<String>)>,
    /// Skipped by reason: count.
    pub skipped: BTreeMap<String, usize>,
    /// Cases naming a constant without a port, by the constant (as written): count.
    pub unported: BTreeMap<String, usize>,
    /// Broken cases (messages).
    pub broken: Vec<String>,
}

/// Summarizes a replay.
pub fn summarize(results: &[(&NativeCase, Outcome)]) -> Summary {
    let mut s = Summary::default();
    for (case, outcome) in results {
        match outcome {
            Outcome::Identical => s.identical += 1,
            Outcome::Different(ours, lean) => s.different.push(format!(
                "{}:\n  ours: {}\n  lean: {}",
                case.id,
                crate::engine::oracle::decode_line(ours),
                crate::engine::oracle::decode_line(lean)
            )),
            Outcome::Gap(name, part) => {
                s.gaps.insert(case.id.clone(), (name.clone(), part.clone()));
            }
            Outcome::Skipped(reason) => *s.skipped.entry(reason.clone()).or_default() += 1,
            Outcome::Unported(x) => *s.unported.entry(x.clone()).or_default() += 1,
            Outcome::Broken(e) => s.broken.push(e.clone()),
        }
    }
    s
}

/// What the cases print besides their `R` lines: Lean's other output lines (standard error and
/// traces; the panics of `SyntaxStack.back`, `dbg_trace`) against what the engine records in
/// [`ParserState::lean_stderr`] over the cases that run without a gap. Lean writes the two
/// streams interleaved or apart depending on the wrapper, so both sides are compared as sorted
/// lists. `Ok` gives the number of lines compared.
pub fn stderr_agrees(
    cases: &[NativeCase],
    answers: &Answers,
    fallback: Option<&TokenTable>,
) -> Result<usize, String> {
    let tokens = match (&answers.tokens, fallback) {
        (Some(tokens), _) => token_table(tokens.iter().map(String::as_str)),
        (None, Some(table)) => table.clone(),
        (None, None) => return Err("the output has no T line".to_owned()),
    };
    let mut ours: Vec<String> = Vec::new();
    for case in cases {
        if let Ok(s) = run(case, &tokens) {
            if s.gap.is_none() {
                ours.extend(
                    s.lean_stderr
                        .iter()
                        .flat_map(|e| e.lines().map(str::to_owned)),
                );
            }
        }
    }
    let mut lean = answers.other.clone();
    ours.sort();
    lean.sort();
    if ours == lean {
        Ok(ours.len())
    } else {
        Err(format!(
            "Lean's other lines differ from the engine's record:\n  ours: {ours:?}\n  lean: {lean:?}"
        ))
    }
}
