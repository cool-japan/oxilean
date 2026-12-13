//! **The parser named on the syntax stack** (phase 3d): `parserOfStackFn` and `parserOfStack`
//! (`Lean/Parser/Extension.lean:836-864` of the pinned toolchain v4.37.0-rc1).
//!
//! `parserOfStack offset prec` reads the identifier `offset` elements below the top of the
//! syntax stack, resolves it as a parser name (`ParserContext.resolveParserName … (unsetExporting
//! := true)`, here [`crate::parser::ParserEnv::resolve_parser_name`] with the current namespace
//! and the open declarations of the context) and runs what it names. The one use in the
//! grammar is the dynamic quotation `` `(p| …) `` (`Term.dynamicQuot = withoutPosition ("`(" >>
//! ident >> "| " >> incQuotDepth (parserOfStack 1) >> ")")`, `Lean/Parser/Term.lean`).
//!
//! The environment views of this crate have no exporting mode: they resolve over every constant
//! they hold, private ones included, which is Lean's view with `setExporting false`, the one
//! `parserOfStackFn` asks for.

use super::faults::{active, EngineFault};
use super::gaps::{category_parser_fn_inner, not_implemented_fn};
use super::quotation::{
    eval_parser_const_fn, INTERPRETER_PREFER_NATIVE, PARSE_QUOT_WITH_CURRENT_STAGE,
};
use crate::format::syntax_to_string;
use crate::name::Name;
use crate::parser::{
    adapt_cacheable_context_fn, adapt_uncacheable_context_fn, AliasValue, CacheableParserContext,
    DataValue, EngineGap, ParserContext, ParserContextCore, ParserFn, ParserResolution,
    ParserState, Prec,
};
use crate::syntax::Syntax;
use std::sync::Arc;

/// The name of `parserOfStack` (the gap the planted fault [`EngineFault::ParserOfStackGap`]
/// records, and the gap of an environment whose resolution names an alias it does not have).
pub const PARSER_OF_STACK: &str = "Lean.Parser.parserOfStack";

/// `parserOfStackFn offset`:
///
/// 1. fewer than `offset + 1` elements on the stack: the error "failed to determine parser
///    using syntax stack, stack is too small";
/// 2. the element `stack.size - offset - 1` (`get!`, the stack's accessible part) is not an
///    identifier: "…, the specified element on the stack is not an identifier";
/// 3. its resolution: one category, `categoryParserFn cat` (no parser cache here); one parser
///    constant, `evalParserConst` with the option `interpreter.prefer_native` set to the negation
///    of `internal.parseQuotWithCurrentStage`, under an empty parser cache
///    (`adaptUncacheableContextFn`); one alias of a constant parser, that parser; an alias that
///    takes parameters: "parser alias {name}, must not take parameters"; more than one result:
///    "ambiguous parser name {name}"; none: "unknown parser {name}" (`{name}` is `toString` of
///    the identifier's syntax, [`syntax_to_string`]); these three return at once;
/// 4. after a run without error that did not push exactly one syntax object: "expected parser
///    to return exactly one syntax object".
///
/// Every error is `mkUnexpectedError` (a `missing` pushed, no expected tokens).
pub fn parser_of_stack_fn(offset: usize) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let size = s.stx_stack.size();
        if size < offset + 1 {
            s.mk_unexpected_error(
                "failed to determine parser using syntax stack, stack is too small",
                Vec::new(),
                true,
            );
            return;
        }
        let at = if active(&EngineFault::ParserOfStackWrongPosition) {
            // Planted fault: the element one below the named one (`missing` when there is none,
            // as `get!` answers for an index out of range).
            (size - offset - 1).checked_sub(1)
        } else {
            Some(size - offset - 1)
        };
        let parser_name = at
            .and_then(|i| s.stx_stack.get(i))
            .cloned()
            .unwrap_or(Syntax::Missing);
        if !parser_name.is_ident() {
            s.mk_unexpected_error(
                "failed to determine parser using syntax stack, the specified element on the stack is not an identifier",
                Vec::new(),
                true,
            );
            return;
        }
        let ini_sz = s.stack_size();
        let resolved = c.module.env.resolve_parser_name(
            &c.module.curr_namespace,
            &c.module.open_decls,
            &parser_name,
        );
        c.module.env.note_parser_of_stack_candidates(
            &c.module.curr_namespace,
            &c.module.open_decls,
            &parser_name,
        );
        match resolved.as_slice() {
            [ParserResolution::Category(cat)] => category_parser_fn_inner(cat)(c, s),
            [ParserResolution::Parser { decl_name, .. }] => {
                c.module.env.note_parser_of_stack_eval(decl_name);
                eval_parser_const_dynamic(decl_name.clone())(c, s);
            }
            [ParserResolution::Alias(alias)] => match c.module.env.alias(alias).map(|e| &e.value) {
                Some(AliasValue::Const(p)) => {
                    let f = p.func.clone();
                    f(c, s);
                }
                Some(_) => {
                    let msg = format!(
                        "parser alias {}, must not take parameters",
                        syntax_to_string(&parser_name)
                    );
                    s.mk_unexpected_error(&msg, Vec::new(), true);
                    return;
                }
                None => {
                    s.mark_gap(EngineGap::NotImplemented(Name::dotted(PARSER_OF_STACK)));
                    return;
                }
            },
            [] => {
                let msg = format!("unknown parser {}", syntax_to_string(&parser_name));
                s.mk_unexpected_error(&msg, Vec::new(), true);
                return;
            }
            _ => {
                let msg = format!("ambiguous parser name {}", syntax_to_string(&parser_name));
                s.mk_unexpected_error(&msg, Vec::new(), true);
                return;
            }
        }
        if !s.has_error() && s.stack_size() != ini_sz + 1 {
            s.mk_unexpected_error(
                "expected parser to return exactly one syntax object",
                Vec::new(),
                true,
            );
        }
    })
}

/// The `[.parser parserName _]` branch of `parserOfStackFn`: `evalParserConst parserName` under
/// `adaptUncacheableContextFn`, which sets `interpreter.prefer_native` to
/// `!internal.parseQuotWithCurrentStage` ("static quotations such as `(e) do not use the
/// interpreter unless the above option is set, so for consistency neither should dynamic
/// quotations").
fn eval_parser_const_dynamic(decl_name: Name) -> ParserFn {
    let stage = Name::dotted(PARSE_QUOT_WITH_CURRENT_STAGE);
    let prefer_native = Name::dotted(INTERPRETER_PREFER_NATIVE);
    adapt_uncacheable_context_fn(
        move |core: &ParserContextCore| {
            let mut core = core.clone();
            let value = !core.module.options.get_bool(&stage, false);
            core.module.options = core
                .module
                .options
                .set(prefer_native.clone(), DataValue::OfBool(value));
            core
        },
        eval_parser_const_fn(decl_name, None),
    )
}

/// `parserOfStack offset prec`'s function: `adaptCacheableContextFn ({ · with prec })
/// (parserOfStackFn offset)` (the information is the default one, [`crate::grammar::native_info`]).
/// Under the planted fault [`EngineFault::ParserOfStackGap`], the named gap [`PARSER_OF_STACK`]
/// (the phase-3c behaviour, for the corpus gate's fault).
pub fn parser_of_stack(offset: usize, prec: Prec) -> ParserFn {
    let gap = not_implemented_fn(Name::dotted(PARSER_OF_STACK));
    let f = adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| CacheableParserContext { prec, ..c.clone() },
        parser_of_stack_fn(offset),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if active(&EngineFault::ParserOfStackGap) {
            gap(c, s);
        } else {
            f(c, s);
        }
    })
}
