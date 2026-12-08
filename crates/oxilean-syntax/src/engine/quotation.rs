//! **Antiquotations of categories and parsers inside quotations** (phase 3c, scope E-l and
//! E-m; `Lean/Parser/Extension.lean` of the pinned toolchain v4.37.0-rc1).
//!
//! | here | Lean |
//! |---|---|
//! | [`super::toolchain::ToolchainApp::category_antiquot`], evaluated by [`super::toolchain::ToolchainParsers`] | `mkCategoryAntiquotParser` (Extension.lean:478) and its helper `mkCategoryAntiquotParserFn` (:482), which `categoryParserFnImpl` (:485) hands to `prattParser` |
//! | [`eval_parser_const_fn`] | `evalParserConst` (Extension.lean:441) |
//! | [`eval_inside_quot_fn`], [`eval_inside_quot`] | `evalInsideQuot` (Extension.lean:458) |
//! | [`registration_parser`] | the first line of `addBuiltinParser` (Extension.lean:470): `let p := evalInsideQuot declName p` |
//!
//! # The category antiquotation
//!
//! `mkCategoryAntiquotParser kind` is `mkAntiquot kind.toString kind (isPseudoKind := true)`: a
//! `def` record of the shipped toolchain grammar (`data/core.jsonl`, with its parameter `kind`),
//! not a primitive. It is **evaluated from that record** with the category's name as argument,
//! by the compiler that built the environment's parsers, once per category (the general
//! mechanism of [`super::toolchain`], which the antiquotation of `fieldIdx` and the
//! `antiquotExpr` of `tokenAntiquotFn` use too); nothing of `mkAntiquot` is written here. The
//! environment hands it to the category machinery through
//! [`crate::parser::ParserEnv::toolchain_parser`] (an environment that cannot evaluate the
//! toolchain's definitions answers with the named gap [`CATEGORY_ANTIQUOT`]). Lean builds the
//! parser on every call of `categoryParserFnImpl`; it is a pure value, so building it once per
//! category and only when the input has a `$` ([`super::category::leading_parser`]) is not
//! observable.
//!
//! # Parsers inside quotations
//!
//! The quotation depth (`quotDepth`, raised by `incQuotDepth` in the builtin quotation parsers
//! and lowered by `decQuotDepth` in `antiquotNestedExpr`; Basic.lean:188-198, 1813) and
//! `suppressInsideQuot` are read by `evalInsideQuot` and, for the depth, by the native Html
//! content parser of `Lean/Data/Html/Syntax.lean:518` (a gap of phase 3e here; Lake's Toml parser
//! reads it too, outside the corpus); a search of `Lean/` finds no other reader. So
//! **antiquotations are parsed at every depth, also at depth 0** (`mkAntiquot` and
//! `withAntiquotFn` read no depth; rule E31 of the study; the stored real-Lean lines
//! `cat-antiquot` of `tests/fixtures/engine/engine_prims.out`, `$x + 1` as a term outside any
//! quotation, show it). The quotation parser that `declare_syntax_cat` generates
//! (`declareSyntaxCatQuotParser`, `Lean/Elab/Syntax.lean:294-306`) is a `ParserDescr` **without**
//! `incQuotDepth`: inside `` `(cat| …) `` of a declared category the depth stays what it was
//! (the dumped record of the oracle program's `w9cat.quot` has none; the planted fault
//! `AntiquotRefusedAtDepthZero` changes the oracle cases `q-quot-w9*` for that reason).
//! `evalInsideQuot` replaces a parser by the one its declaration evaluates to in the current
//! environment, only inside a quotation and only when the bootstrapping option
//! `internal.parseQuotWithCurrentStage` is set (default `false`; no file of the corpus sets
//! it). Lean wraps **every builtin registration** with it (`addBuiltinParser`); here the
//! builders of the environment wrap every parser record of origin `builtin`
//! ([`registration_parser`]), the one place where Lean's builtin registrations become filed
//! parsers.

use crate::grammar::ParserEntry;
use crate::name::Name;
use crate::parser::{
    adapt_uncacheable_context_fn, DataValue, Parser, ParserContext, ParserContextCore, ParserFn,
    ParserState,
};
use std::sync::Arc;

pub use super::toolchain::CATEGORY_ANTIQUOT;

/// `internal.parseQuotWithCurrentStage` (Extension.lean:453): "(Lean bootstrapping) use parsers
/// from the current stage inside quotations", default `false`.
pub const PARSE_QUOT_WITH_CURRENT_STAGE: &str = "internal.parseQuotWithCurrentStage";

/// `interpreter.prefer_native`, set to `false` by `evalInsideQuot` around the evaluated parser.
pub const INTERPRETER_PREFER_NATIVE: &str = "interpreter.prefer_native";

/// The origin of a parser record registered by `addBuiltinParser`.
pub const BUILTIN_ORIGIN: &str = "builtin";

/// `evalParserConst declName evalFallback?`: the parser the constant `decl_name` denotes in the
/// environment of the context (`mkParserOfConstantCore`, here
/// [`crate::parser::ParserEnv::eval_parser_const`]), run with its tokens added to the token table
/// (`adaptUncacheableContextFn`: the parser cache is empty while it runs, "as it might not be
/// part of any syntax category (yet)"). When the constant does not evaluate: `eval_fallback`
/// if given, otherwise the error of the evaluation.
pub fn eval_parser_const_fn(decl_name: Name, eval_fallback: Option<ParserFn>) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        match c.module.env.eval_parser_const(&decl_name) {
            Ok(constant) => {
                let tokens = constant.parser.info.tokens();
                adapt_uncacheable_context_fn(
                    move |core: &ParserContextCore| {
                        let mut core = core.clone();
                        for tk in &tokens {
                            core.tokens.insert(tk);
                        }
                        core
                    },
                    constant.parser.func.clone(),
                )(c, s);
            }
            Err(e) => match &eval_fallback {
                Some(fallback) => fallback(c, s),
                None => s.mk_unexpected_error(&e.to_string(), Vec::new(), true),
            },
        }
    })
}

/// `evalInsideQuot declName`'s function around `f`: inside a quotation (`quotDepth > 0`), not
/// suppressed, with the option [`PARSE_QUOT_WITH_CURRENT_STAGE`] set and the declaration in the
/// environment, the declaration's parser as the environment evaluates it
/// ([`eval_parser_const_fn`] with `f` as the fallback), under the option
/// [`INTERPRETER_PREFER_NATIVE`] `false` and an empty parser cache; otherwise `f`.
///
/// Lean's test is `c.env.contains declName`, for a constant of any kind; the declarations
/// wrapped here are those of builtin parser records ([`registration_parser`]), which are
/// parser-typed constants, so [`crate::parser::ParserEnv::contains_parser_const`] answers it.
pub fn eval_inside_quot_fn(decl_name: Name, f: ParserFn) -> ParserFn {
    let option = Name::dotted(PARSE_QUOT_WITH_CURRENT_STAGE);
    let prefer_native = Name::dotted(INTERPRETER_PREFER_NATIVE);
    let inside = adapt_uncacheable_context_fn(
        move |core: &ParserContextCore| {
            let mut core = core.clone();
            core.module.options = core
                .module
                .options
                .set(prefer_native.clone(), DataValue::OfBool(false));
            core
        },
        eval_parser_const_fn(decl_name.clone(), Some(f.clone())),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.cacheable.quot_depth > 0
            && !c.cacheable.suppress_inside_quot
            && c.module.options.get_bool(&option, false)
            && c.module.env.contains_parser_const(&decl_name)
        {
            inside(c, s);
        } else {
            f(c, s);
        }
    })
}

/// `evalInsideQuot declName p` (`withFn`: the information is `p`'s).
pub fn eval_inside_quot(decl_name: Name, p: Parser) -> Parser {
    let func = eval_inside_quot_fn(decl_name, p.func.clone());
    Parser::new(p.info, func)
}

/// The parser a registration files: for a record of origin `builtin` (Lean's
/// `addBuiltinParser`), `evalInsideQuot declName p`; for every other record, `p` as compiled
/// (`addParser` of the parser extension files the parser unchanged).
pub fn registration_parser(entry: &ParserEntry, parser: Parser) -> Parser {
    if entry.origin == BUILTIN_ORIGIN {
        eval_inside_quot(entry.decl.clone(), parser)
    } else {
        parser
    }
}
