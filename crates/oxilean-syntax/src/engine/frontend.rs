//! **The top level of the parser**: the module header and one command at a time (phase 3b;
//! `Lean/Parser/Module.lean`: `parseHeader`, `parseCommand`, `topLevelCommandParserFn`,
//! `consumeInput`, `mkErrorMessage`, `setLeadingStart`, `mkEOI`; rule E30).
//!
//! [`EngineFrontend`] implements [`CommandParser`]: the header parser is the grammar's
//! `Lean.Parser.Module.header` (the dump's `root` record, compiled by the engine algebra), run
//! with Lean's header token table (the builtin token table of an empty environment plus the
//! header's own tokens, `Module.updateTokens`); a command is `whitespace` followed by
//! `withPosition (categoryParser command 0)` with the token table of the environment snapshot,
//! a fresh cache per attempt, and Lean's recovery after an error (skip at least one token,
//! report once, stay silent while recovering, drop attempts whose syntax has no position).

use super::context::with_position_fn;
use super::faults::{active, EngineFault};
use super::gaps::category_parser_fn;
use super::sequence::andthen_fn;
use crate::api::{mk_eoi, CommandOutput, CommandParser, Message, ModuleParserState};
use crate::name::Name;
use crate::parser::{
    run_parser_fn, EmptyEnv, EngineGap, InputContext, Parser, ParserError, ParserFn,
    ParserModuleContext, ParserState,
};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax, SyntaxStack};
use crate::token::{token_fn, whitespace, TokenTable};
use std::sync::Arc;

/// The planted fault [`EngineFault::SlowEngine`] (the timing gate's): 1.6 ms before every
/// command, 2.1 s more before the first command of the process. Without the unit tests and the
/// feature `instrument-faults` it is never reached and waits for nothing.
fn slow_engine_wait() {
    #[cfg(any(test, feature = "instrument-faults"))]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        static FIRST: AtomicBool = AtomicBool::new(true);
        let extra = if FIRST.swap(false, Ordering::Relaxed) {
            2_100_000
        } else {
            0
        };
        std::thread::sleep(std::time::Duration::from_micros(1_600 + extra));
    }
}

/// `setLeadingStart stx startPos`: the leading whitespace of the first token made to start at
/// `start_pos`, when the first token has original information; whether it had.
pub fn set_leading_start(stx: &Syntax, start_pos: BytePos) -> (Syntax, bool) {
    match stx.get_head_info_opt() {
        Some(SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        }) => {
            let info = SourceInfo::Original {
                leading: Span::new(start_pos, leading.stop),
                pos,
                trailing,
                end_pos,
            };
            (stx.set_head_info(info), true)
        }
        _ => (stx.clone(), false),
    }
}

/// `mkErrorMessage c pos stk e`: the message of a parse error. With an unexpected token, the
/// message spans the token and names it (`unexpected identifier`, `unexpected token 'v'`,
/// `unexpected token`), and starts at the beginning of the whitespace before it when that
/// whitespace is the trailing whitespace of the last syntax on the stack that has original
/// information (`lastTrailing`).
pub fn mk_error_message(
    input: &InputContext,
    pos: BytePos,
    stk: &SyntaxStack,
    e: &ParserError,
) -> Message {
    let mut pos = pos;
    let mut end_pos = None;
    let mut e = e.clone();
    if !e.unexpected_tk.is_missing() {
        if let Some(r) = e.unexpected_tk.get_range(false) {
            pos = r.start;
            end_pos = Some(r.stop);
        }
        e.unexpected = match &e.unexpected_tk {
            Syntax::Ident(_) => "unexpected identifier".to_owned(),
            Syntax::Atom(a) => format!("unexpected token '{}'", a.val),
            _ => "unexpected token".to_owned(),
        };
        let last_trailing =
            stk.extract(0, stk.size())
                .iter()
                .rev()
                .find_map(|stx| match stx.get_tail_info() {
                    SourceInfo::Original { trailing, .. } => Some(trailing),
                    _ => None,
                });
        if let Some(trailing) = last_trailing {
            if trailing.stop == pos {
                pos = trailing.start;
            }
        }
    }
    Message::error(
        input.file_name(),
        input.file_map(),
        pos,
        end_pos,
        e.to_string(),
    )
}

/// The module header parser and its token table, and the command loop: Lean's frontend as far
/// as the parser goes.
#[derive(Clone)]
pub struct EngineFrontend {
    header: ParserFn,
    header_tokens: TokenTable,
    max_depth: usize,
}

impl EngineFrontend {
    /// The frontend with `header` (the compiled `Lean.Parser.Module.header`) and the token table
    /// of an empty environment (`getTokenTable (← mkEmptyEnvironment)`: the builtin tokens);
    /// the header's own tokens are added here (`Module.updateTokens`).
    pub fn new(header: &Parser, builtin_tokens: &TokenTable) -> EngineFrontend {
        let mut header_tokens = builtin_tokens.clone();
        for token in header.info.tokens() {
            header_tokens.insert(&token);
        }
        EngineFrontend {
            header: andthen_fn(Arc::new(whitespace), header.func.clone()),
            header_tokens,
            max_depth: crate::parser::DEFAULT_MAX_DEPTH,
        }
    }

    /// The frontend with another depth limit for every run ([`ParserState::max_depth`]): for a
    /// caller that runs the engine on a thread with a bigger stack than the default (decision
    /// (a) of [`crate::engine`]; the stack one level needs is measured by
    /// `tests/engine_depth.rs`).
    pub fn with_max_depth(mut self, max_depth: usize) -> EngineFrontend {
        self.max_depth = max_depth;
        self
    }

    /// The depth limit of every run.
    pub fn max_depth(&self) -> usize {
        self.max_depth
    }

    /// The token table the header is parsed with.
    pub fn header_tokens(&self) -> &TokenTable {
        &self.header_tokens
    }
}

/// `topLevelCommandParserFn` behind `whitespace`: `whitespace >> withPosition commandParser`.
fn command_fn() -> ParserFn {
    andthen_fn(
        Arc::new(whitespace),
        with_position_fn(category_parser_fn(Name::mk_simple("command"), 0)),
    )
}

/// `consumeInput`: the position after the token at `pos` (read with the snapshot's token
/// table), or one byte further when no token can be read (`pos + ' '`).
fn consume_input(input: &InputContext, context: &ParserModuleContext, pos: BytePos) -> BytePos {
    let mut s = ParserState::new(input.input_string(), pos);
    let tokens = context.env.token_table();
    let token: ParserFn = Arc::new(|c, s| token_fn(&[], c, s));
    run_parser_fn(&token, input.clone(), context.clone(), tokens, &mut s);
    if s.has_error() {
        pos.offset_by(1)
    } else {
        s.pos
    }
}

/// The messages `parseHeader` adds for import modifiers without `module` (and `all` with
/// `public`), in the order of the imports.
fn header_import_messages(input: &InputContext, stx: &Syntax, out: &mut Vec<Message>) {
    let header_kind = Name::dotted("Lean.Parser.Module.header");
    let import_kind = Name::dotted("Lean.Parser.Module.import");
    if !stx.is_of_kind(&header_kind) || stx.get_num_args() < 3 {
        return;
    }
    let module_tk = stx.get_arg(0).get_optional().cloned();
    let mk_error = |r: &Syntax, msg: String| {
        let pos = r.get_pos(false).unwrap_or(BytePos::ZERO);
        let end = r.get_tail_pos(false).unwrap_or(pos);
        Message::error(input.file_name(), input.file_map(), pos, Some(end), msg)
    };
    for imp in stx.get_arg(2).get_args() {
        if !imp.is_of_kind(&import_kind) || imp.get_num_args() < 5 {
            continue;
        }
        let pub_tk = imp.get_arg(0).get_optional();
        let meta_tk = imp.get_arg(1).get_optional();
        let all_tk = imp.get_arg(3).get_optional();
        let module = imp.get_arg(4).get_id().clone();
        if module_tk.is_none() {
            if let Some(tk) = pub_tk {
                out.push(mk_error(
                    tk,
                    "cannot use `public import` without `module`".to_owned(),
                ));
            }
            if let Some(tk) = meta_tk {
                out.push(mk_error(
                    tk,
                    "cannot use `meta import` without `module`".to_owned(),
                ));
            }
            if let Some(tk) = all_tk {
                out.push(mk_error(
                    tk,
                    "cannot use `import all` without `module`".to_owned(),
                ));
            }
        } else if let Some(tk) = all_tk {
            if pub_tk.is_some() {
                out.push(mk_error(
                    tk,
                    format!(
                        "cannot use `all` with `public import`; consider using separate \
                         `public import {module}` and `import all {module}` directives in \
                         order to import public data into the public scope and private data \
                         into the private scope."
                    ),
                ));
            }
        }
    }
}

impl CommandParser for EngineFrontend {
    /// `parseHeader inputCtx` (start position 0): `whitespace >> Module.header` with the header
    /// token table in an empty environment; every error (recovered or pending) a message; the
    /// import checks; the first token's leading whitespace anchored at 0.
    fn parse_header(&self, input: &InputContext) -> CommandOutput {
        let start_pos = BytePos::ZERO;
        let mut s = ParserState::new(input.input_string(), start_pos);
        s.max_depth = self.max_depth;
        run_parser_fn(
            &self.header,
            input.clone(),
            ParserModuleContext::new(Arc::new(EmptyEnv)),
            self.header_tokens.clone(),
            &mut s,
        );
        let stx = s.stx_stack.back().cloned().unwrap_or_default();
        let mut messages: Vec<Message> = s
            .all_errors()
            .iter()
            .map(|r| mk_error_message(input, r.pos, &r.stack, &r.error))
            .collect();
        header_import_messages(input, &stx, &mut messages);
        let (stx, is_leading_set) = set_leading_start(&stx, start_pos);
        CommandOutput {
            syntax: stx,
            state: ModuleParserState {
                pos: s.pos,
                recovering: s.has_error(),
                leading_start_pos: if is_leading_set {
                    None
                } else {
                    Some(start_pos)
                },
            },
            messages,
            deepest: s.deepest,
            gap: s.gap,
        }
    }

    /// `parseCommand inputCtx pmctx mps`: the next command, with Lean's recovery loop.
    fn parse_command(
        &self,
        input: &InputContext,
        context: &ParserModuleContext,
        state: &ModuleParserState,
    ) -> CommandOutput {
        if active(&EngineFault::SlowEngine) {
            slow_engine_wait();
        }
        let p = command_fn();
        let mut pos = state.pos;
        let mut recovering = state.recovering;
        let mut messages = Vec::new();
        let mut gap: Option<EngineGap> = None;
        let mut deepest = 0usize;
        let mut stx: Syntax;
        loop {
            if input.at_end(pos) {
                stx = mk_eoi(pos);
                break;
            }
            let pos_before = pos;
            let mut s = ParserState::new(input.input_string(), pos);
            s.max_depth = self.max_depth;
            run_parser_fn(
                &p,
                input.clone(),
                context.clone(),
                context.env.token_table(),
                &mut s,
            );
            for r in &s.recovered_errors {
                messages.push(mk_error_message(input, r.pos, &r.stack, &r.error));
            }
            pos = s.pos;
            deepest = deepest.max(s.deepest);
            if s.gap.is_some() {
                // Not Lean's: the run left Lean's behaviour; the command is not a parse result.
                // A caller that goes on gets past at least one token, as after an error.
                gap = s.gap.clone();
                if pos == pos_before {
                    pos = consume_input(input, context, pos);
                }
                stx = s.stx_stack.back().cloned().unwrap_or_default();
                break;
            }
            if recovering && s.stx_stack.back().is_some_and(Syntax::is_antiquot) {
                // A top-level antiquotation during recovery: the rest of an unfinished
                // quotation; ignored.
                continue;
            }
            match &s.error_msg {
                None => {
                    stx = s.stx_stack.back().cloned().unwrap_or_default();
                    recovering = false;
                    break;
                }
                Some(error_msg) => {
                    if pos == pos_before {
                        pos = consume_input(input, context, pos);
                    }
                    let ignore = s
                        .stx_stack
                        .back()
                        .is_none_or(|back| back.get_pos(false).is_none());
                    if !(recovering && ignore) {
                        messages.push(mk_error_message(input, s.pos, &s.stx_stack, error_msg));
                    }
                    recovering = true;
                    if ignore {
                        continue;
                    }
                    stx = s.stx_stack.back().cloned().unwrap_or_default();
                    break;
                }
            }
        }
        if let Some(start_pos) = state.leading_start_pos {
            stx = set_leading_start(&stx, start_pos).0;
        }
        CommandOutput {
            syntax: stx,
            state: ModuleParserState {
                pos,
                recovering,
                leading_start_pos: None,
            },
            messages,
            gap,
            deepest,
        }
    }
}

impl EngineFrontend {
    /// The frontend of a grammar: `Lean.Parser.Module.header` evaluated by `compiler` (with the
    /// engine algebra) and the builtin token table `builtin_tokens`.
    pub fn from_compiler<S>(
        compiler: &crate::grammar::Compiler<super::EngineAlgebra, S>,
        builtin_tokens: &TokenTable,
    ) -> Result<EngineFrontend, crate::grammar::CompileError>
    where
        S: crate::grammar::ConstSource + Send + Sync + 'static,
    {
        use crate::grammar::GrammarCompiler;
        let header = compiler
            .eval_const(&Name::dotted("Lean.Parser.Module.header"))?
            .into_parser()?;
        Ok(EngineFrontend::new(&header, builtin_tokens))
    }
}

/// `ParserState.toErrorMsg ictx`: every error of the state (recovered, then pending) as
/// `<file>:<line>:<column>: <message>` (`mkErrorStringWithPos`), one per line.
pub fn to_error_msg(input: &InputContext, s: &ParserState) -> String {
    s.all_errors()
        .iter()
        .map(|r| {
            let p = input.file_map().to_position(r.pos);
            format!("{}:{}:{}: {}", input.file_name(), p.line, p.column, r.error)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `runParserCategory env catName input fileName`: `whitespace` and the category parser
/// (`categoryParserFnImpl`, precedence 0) on the whole input, with no options and the token
/// table of `context`'s environment (open declarations as in `context`; Lean's has none).
/// The tree, or the error text: every error, or "end of input" where the parse stopped early.
/// **Not Lean's**: a run that reached an engine gap answers `not implemented: <name>`.
pub fn run_parser_category(
    context: &ParserModuleContext,
    cat_name: &Name,
    input: &InputContext,
    max_depth: usize,
) -> Result<Syntax, String> {
    let cat = cat_name.clone();
    let p = andthen_fn(
        Arc::new(whitespace),
        Arc::new(
            move |c: &crate::parser::ParserContext, s: &mut ParserState| {
                super::category::category_parser_fn_impl(&cat, c, s)
            },
        ),
    );
    let mut s = ParserState::new(input.input_string(), BytePos::ZERO);
    s.max_depth = max_depth;
    run_parser_fn(
        &p,
        input.clone(),
        context.clone(),
        context.env.token_table(),
        &mut s,
    );
    if let Some(gap) = &s.gap {
        return Err(format!("not implemented: {}", gap.name()));
    }
    if !s.all_errors().is_empty() {
        Err(to_error_msg(input, &s))
    } else if input.at_end(s.pos) {
        Ok(s.stx_stack.back().cloned().unwrap_or_default())
    } else {
        s.mk_error("end of input");
        Err(to_error_msg(input, &s))
    }
}
