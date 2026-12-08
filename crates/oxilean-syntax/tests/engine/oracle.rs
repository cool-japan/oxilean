//! **Running a case in Rust and comparing it with Lean's line.**

use super::cases::{Case, Ctx, CASES};
use super::expr::{eval, parse, EngineCompiler};
use oxilean_syntax::canon::print;
use oxilean_syntax::engine::EngineAlgebra;
use oxilean_syntax::grammar::{embedded, Compiler};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    adapt_cacheable_context_fn, run_parser_fn, CacheableParserContext, InputContext, OpenDecl,
    ParserFn, ParserModuleContext, ParserState,
};
use oxilean_syntax::syntax::{BytePos, SourceInfo, Syntax, SyntaxStack};
use oxilean_syntax::token::{Token, TokenTable};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// The stored output of real Lean.
pub const ORACLE_OUT: &str = include_str!("../fixtures/engine/engine_prims.out");

/// The compiler of the toolchain grammar with the engine algebra (one per test process).
pub fn compiler() -> &'static EngineCompiler {
    static COMPILER: OnceLock<EngineCompiler> = OnceLock::new();
    COMPILER.get_or_init(|| {
        let grammar = embedded::core_grammar().expect("the shipped grammar loads");
        Compiler::new(EngineAlgebra, Arc::new(grammar))
    })
}

/// The environment of the cases: the toolchain environment of the shipped grammar
/// ([`oxilean_syntax::engine::core_env::core_engine`], one per test process), so that the cases
/// that reach a category run it as Lean does.
pub fn env() -> &'static oxilean_syntax::engine::core_env::CoreEngine {
    static ENV: OnceLock<oxilean_syntax::engine::core_env::CoreEngine> = OnceLock::new();
    ENV.get_or_init(|| {
        oxilean_syntax::engine::core_env::core_engine().expect("the shipped grammar builds")
    })
}

/// The token table of `import Lean`.
pub fn tokens() -> TokenTable {
    let mut t = TokenTable::new();
    for tk in embedded::CORE_TOKENS.lines().filter(|l| !l.is_empty()) {
        t.insert(tk);
    }
    t
}

/// The hexadecimal UTF-8 of a text.
fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn info_text(info: SourceInfo) -> String {
    match info {
        SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } => format!(
            "o{}-{}-{}-{}",
            leading.start.byte_idx(),
            pos.byte_idx(),
            end_pos.byte_idx(),
            trailing.stop.byte_idx()
        ),
        SourceInfo::Synthetic {
            pos,
            end_pos,
            canonical,
        } => format!("s{}-{}-{canonical}", pos.byte_idx(), end_pos.byte_idx()),
        SourceInfo::None => "n".to_owned(),
    }
}

fn leaf_infos(stx: &Syntax, out: &mut Vec<String>) {
    match stx {
        Syntax::Atom(a) => out.push(info_text(a.info)),
        Syntax::Ident(i) => out.push(info_text(i.info)),
        Syntax::Node(n) => n.args.iter().for_each(|a| leaf_infos(a, out)),
        Syntax::Missing => {}
    }
}

fn stack_text(stack: &SyntaxStack) -> String {
    stack
        .as_slice()
        .iter()
        .map(print)
        .collect::<Vec<_>>()
        .join("\n")
}

fn leaf_text(stack: &SyntaxStack) -> String {
    stack
        .as_slice()
        .iter()
        .map(|stx| {
            let mut out = Vec::new();
            leaf_infos(stx, &mut out);
            out.join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The line Lean prints for a final state (`R` line of `runCase`).
pub fn state_line(id: &str, s: &ParserState) -> String {
    let error = s
        .error_msg
        .as_ref()
        .map_or_else(String::new, |e| e.to_string());
    let recovered: Vec<String> = s
        .recovered_errors
        .iter()
        .map(|r| format!("{}|{}|{}", r.pos.byte_idx(), r.error, stack_text(&r.stack)))
        .collect();
    format!(
        "R\t{id}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        if s.has_error() { "error" } else { "ok" },
        s.pos.byte_idx(),
        s.lhs_prec,
        hex(&error),
        hex(&stack_text(&s.stx_stack)),
        hex(&leaf_text(&s.stx_stack)),
        hex(&recovered.join("\n"))
    )
}

pub fn with_ctx(ctx: Ctx, f: ParserFn) -> ParserFn {
    match ctx {
        Ctx::None => f,
        Ctx::Prec(prec) => adapt_cacheable_context_fn(
            move |c: &CacheableParserContext| CacheableParserContext { prec, ..c.clone() },
            f,
        ),
        Ctx::Saved(n) => adapt_cacheable_context_fn(
            move |c: &CacheableParserContext| CacheableParserContext {
                saved_pos: Some(BytePos::new(n)),
                ..c.clone()
            },
            f,
        ),
        Ctx::Forbid(tk) => adapt_cacheable_context_fn(
            move |c: &CacheableParserContext| CacheableParserContext {
                forbidden_tks: Arc::from(vec![Token::from(tk)]),
                ..c.clone()
            },
            f,
        ),
        Ctx::Quot(n) | Ctx::Stage(n) => adapt_cacheable_context_fn(
            move |c: &CacheableParserContext| CacheableParserContext {
                quot_depth: n,
                ..c.clone()
            },
            f,
        ),
        // The namespaces are opened in the module context (`run_case`).
        Ctx::Open(_) => f,
    }
}

/// The module context of a case: the toolchain environment, no option, the root namespace,
/// and the namespaces of [`Ctx::Open`] opened (`OpenDecl.simple ns []`, in the order given).
pub fn module_context(case: &Case) -> ParserModuleContext {
    let mut module = ParserModuleContext::new(Arc::new(env().env.clone()));
    if let Ctx::Open(namespaces) = case.ctx {
        let opens: Vec<OpenDecl> = namespaces
            .iter()
            .map(|ns| OpenDecl::Simple {
                ns: Name::dotted(ns),
                except: Vec::new(),
            })
            .collect();
        module.open_decls = Arc::from(opens);
    }
    module
}

/// The parser function of a case, evaluated through the engine algebra.
pub fn case_fn(case: &Case) -> Result<ParserFn, String> {
    let expr = parse(case.expr)?;
    let value = eval(compiler(), &expr)?;
    let parser = value
        .into_parser()
        .map_err(|e| format!("{}: not a parser: {e}", case.id))?;
    Ok(with_ctx(case.ctx, parser.func))
}

/// Runs a case in Rust: the final state.
pub fn run_case(case: &Case) -> Result<ParserState, String> {
    let f = case_fn(case)?;
    let mut s = ParserState::new(case.input, BytePos::new(case.start));
    if case.pending {
        s.mk_unexpected_error("pending error", Vec::new(), true);
    }
    run_parser_fn(
        &f,
        InputContext::new(case.input, "<input>"),
        module_context(case),
        tokens(),
        &mut s,
    );
    Ok(s)
}

/// Lean's lines by case id.
pub fn lean_lines() -> BTreeMap<String, String> {
    ORACLE_OUT
        .lines()
        .filter(|l| l.starts_with("R\t"))
        .map(|l| {
            let id = l.split('\t').nth(1).unwrap_or_default().to_owned();
            (id, l.to_owned())
        })
        .collect()
}

/// What one case gives against Lean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Lean's line, exactly.
    Identical,
    /// A different line (ours, Lean's).
    Different(String, String),
    /// The run recorded an engine gap (its name).
    NotImplemented(String),
    /// No Lean line for the case, or the case does not evaluate.
    Broken(String),
}

/// Runs every case against the stored lines.
pub fn verdicts() -> Vec<(&'static Case, Verdict)> {
    let lean = lean_lines();
    CASES
        .iter()
        .map(|case| {
            let verdict = match (run_case(case), lean.get(case.id)) {
                (Err(e), _) => Verdict::Broken(e),
                (Ok(_), None) => Verdict::Broken(format!("no Lean line for {}", case.id)),
                (Ok(s), Some(line)) => match &s.gap {
                    Some(gap) => Verdict::NotImplemented(gap.name()),
                    None => {
                        let ours = state_line(case.id, &s);
                        if &ours == line {
                            Verdict::Identical
                        } else {
                            Verdict::Different(ours, line.clone())
                        }
                    }
                },
            };
            (case, verdict)
        })
        .collect()
}

/// A line of the stored output, decoded for a reader.
pub fn decode_line(line: &str) -> String {
    let fields: Vec<&str> = line.split('\t').collect();
    let mut out = fields.iter().take(5).copied().collect::<Vec<_>>().join(" ");
    for field in fields.iter().skip(5) {
        let bytes: Vec<u8> = (0..field.len() / 2)
            .filter_map(|i| u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok())
            .collect();
        out.push_str(" | ");
        out.push_str(&String::from_utf8_lossy(&bytes));
    }
    out
}
