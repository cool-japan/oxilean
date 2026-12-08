//! **The engine algebra**: [`crate::grammar::ParserAlgebra`] with `Parser =`
//! [`crate::parser::Parser`].
//!
//! For every native constant the **information** comes from [`crate::grammar::native_info`]
//! (the table the information algebra uses, written once) and the **function** from this module
//! ([`native_fn`]), by the same name. The engine never computes information itself, so the two
//! algebras cannot disagree on information unless this file is wrong (gate G-b compares them on
//! every record, and the planted fault [`EngineFault::InfoOwnOptional`] shows that it would
//! notice).
//!
//! A native the engine does not implement gets [`not_implemented_fn`]: it compiles (so that the
//! information of every record is available), and a run that reaches it records
//! [`crate::parser::EngineGap::NotImplemented`] with its name. Which natives these are, and
//! which step owns each, is [`super::table`].

use super::checks::{check_col_eq_fn, check_col_ge_fn, check_col_gt_fn, check_line_eq_fn};
use super::choice::{
    atomic_fn, lookahead_fn, not_followed_by_fn, orelse_fn, token_with_antiquot_fn,
    with_antiquot_fn, with_antiquot_suffix_splice_fn, OrElseOnAntiquotBehavior,
};
use super::context::{
    add_quot_depth_fn, dbg_trace_state_fn, set_expected_fn, suppress_inside_quot_fn,
    with_forbidden_fn, with_forbiddens_fn, with_position_after_linebreak_fn, with_position_fn,
    without_forbidden_fn, without_position_fn,
};
use super::faults::{active, EngineFault};
use super::fnmap::{adapt_cacheable_context_native, parser_fn_map, with_fn_native};
use super::functions::{char_predicate, has_function, syntax_map, syntax_predicate};
use super::gaps::{category_parser_fn, not_implemented_fn};
use super::quotation::eval_inside_quot_fn;
use super::recovery::{recover_fn, skip_until_fn, RecoveryContext, RecoveryHandler};
use super::repetition::{
    many1_fn, many_fn, optional_fn, push_none_fn, sep_by1_fn, sep_by_fn, skip_fn,
};
use super::scopes::{
    with_open_decl_fn, with_open_fn, with_set_option_fn, with_set_option_value_fn,
};
use super::sequence::{
    andthen_fn, check_lhs_prec_fn, check_prec_fn, check_stack_top_fn, error_at_saved_pos_fn,
    error_fn, node_fn, set_lhs_prec_fn, trailing_node_fn, with_result_of_fn,
};
use super::stack_parser::parser_of_stack;
use super::table::{primitive_status, PrimitiveStatus};
use super::tokens::{
    check_no_immediate_colon_fn, eoi_fn, hygiene_info_fn, leaf, non_reserved_symbol_no_antiquot_fn,
    raw_ch_fn, symbol_no_antiquot_fn, unicode_symbol_no_antiquot_fn,
};
use super::toolchain::{toolchain_fn, ToolchainApp};
use crate::grammar::{
    is_record_lambda, native_function, native_info, native_spec, parser_fn_map_function,
    parser_fn_map_unported, CompileError, NativeSpec, ParserAlgebra, Value,
};
use crate::name::Name;
use crate::native::comment::{
    comment_body, doc_comment_open_fn, if_verso_fn, if_verso_module_docs_fn,
    without_verso_syntax_fn,
};
use crate::parser::{
    with_cache_fn, with_reset_cache_fn, EngineGap, Parser, ParserContext, ParserFn, ParserInfo,
    ParserState, Prec,
};
use crate::syntax::BytePos;
use crate::token::leaves::{
    char_lit_fn, check_linebreak_before_fn, check_no_ws_before_fn, check_ws_before_fn,
    field_idx_fn, hexnum_fn, ident_eq_fn, ident_fn, name_lit_fn, num_lit_fn, scientific_lit_fn,
    str_lit_fn,
};
use crate::token::raw_ident_fn;
use crate::token::Token;
use std::sync::Arc;

/// **The engine algebra**: parsers with their functions.
#[derive(Clone, Copy, Debug, Default)]
pub struct EngineAlgebra;

impl ParserAlgebra for EngineAlgebra {
    type Parser = Parser;

    fn native_arity(&self, name: &Name) -> Option<usize> {
        native_spec(name).map(NativeSpec::arity)
    }

    fn apply_native(
        &self,
        name: &Name,
        args: &[Value<Parser>],
    ) -> Result<Value<Parser>, CompileError> {
        let info = engine_info(name, args)?;
        let func = native_fn(name, args)?;
        Ok(Value::Parser(Parser::new(info, func)))
    }

    fn has_native_fn(&self, id: &str) -> bool {
        (native_function(id).is_some() && has_function(id))
            || (parser_fn_map_function(id).is_some() && parser_fn_map(id).is_some())
            || parser_fn_map_unported(id).is_some()
            || is_record_lambda(id)
    }
}

/// The information of a native: [`native_info`], except under the planted fault
/// [`EngineFault::InfoOwnOptional`].
fn engine_info(name: &Name, args: &[Value<Parser>]) -> Result<ParserInfo, CompileError> {
    let info = native_info(name, args)?;
    if active(EngineFault::InfoOwnOptional) && name.to_string() == "Lean.Parser.optionalNoAntiquot"
    {
        if let Some(Value::Parser(p)) = args.first() {
            return Ok(p.info.clone());
        }
    }
    Ok(info)
}

/// Typed access to the arguments of a native (already checked against its [`NativeSpec`] by
/// [`native_info`]).
struct Args<'a> {
    name: &'a Name,
    values: &'a [Value<Parser>],
}

impl Args<'_> {
    fn get(&self, i: usize) -> Result<&Value<Parser>, CompileError> {
        self.values.get(i).ok_or_else(|| CompileError::Arity {
            name: self.name.clone(),
            expected: i + 1,
            found: self.values.len(),
        })
    }

    fn p(&self, i: usize) -> Result<ParserFn, CompileError> {
        Ok(self.get(i)?.as_parser()?.func.clone())
    }

    fn s(&self, i: usize) -> Result<&str, CompileError> {
        self.get(i)?.as_str()
    }

    fn b(&self, i: usize) -> Result<bool, CompileError> {
        self.get(i)?.as_bool()
    }

    fn n(&self, i: usize) -> Result<Name, CompileError> {
        Ok(self.get(i)?.as_name()?.clone())
    }

    fn offset(&self, i: usize) -> Result<usize, CompileError> {
        let n = self.get(i)?.as_nat()?;
        Ok(usize::try_from(n).unwrap_or(usize::MAX))
    }

    fn prec(&self, i: usize) -> Result<Prec, CompileError> {
        let n = self.get(i)?.as_nat()?;
        Ok(Prec::try_from(n).unwrap_or(Prec::MAX))
    }

    fn int(&self, i: usize) -> Result<i64, CompileError> {
        match self.get(i)? {
            Value::Int(n) => Ok(*n),
            other => Err(CompileError::TypeMismatch {
                expected: "integer",
                found: other.kind_name(),
            }),
        }
    }

    fn ch(&self, i: usize) -> Result<char, CompileError> {
        match self.get(i)? {
            Value::Char(c) => Ok(*c),
            other => Err(CompileError::TypeMismatch {
                expected: "character",
                found: other.kind_name(),
            }),
        }
    }

    fn strs(&self, i: usize) -> Result<Vec<Token>, CompileError> {
        match self.get(i)? {
            Value::Strs(v) => Ok(v.iter().cloned().collect()),
            other => Err(CompileError::TypeMismatch {
                expected: "list of strings",
                found: other.kind_name(),
            }),
        }
    }
}

/// Applies the handler of `recover'` to a recovery context: the function of the parser it gives.
fn apply_handler(handler: &Value<Parser>, rc: RecoveryContext) -> Result<ParserFn, CompileError> {
    match handler {
        Value::Fn(f) => Ok(f(&[Value::Recovery(rc)])?.into_parser()?.func),
        other => Err(CompileError::TypeMismatch {
            expected: "function",
            found: other.kind_name(),
        }),
    }
}

/// The recovery handler of `recover' parser handler`. The handler is applied when it is needed
/// (Lean: `fun s => handler s |>.fn`); it is applied once at compile time as well, so that a
/// handler that cannot be evaluated is a compile error. Should the evaluation fail at run time
/// (the compiler that made the function value is gone), the run records
/// [`EngineGap::NotImplemented`] for `recover'` with the error in
/// [`ParserState::lean_stderr`].
fn recovery_handler(name: &Name, handler: Value<Parser>) -> Result<RecoveryHandler, CompileError> {
    apply_handler(
        &handler,
        RecoveryContext {
            initial_pos: BytePos::ZERO,
            initial_size: 0,
        },
    )?;
    let name = name.clone();
    Ok(Arc::new(move |rc: RecoveryContext| {
        match apply_handler(&handler, rc) {
            Ok(func) => func,
            Err(error) => {
                let name = name.clone();
                let text = format!("recover': the handler could not be evaluated: {error}");
                Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
                    s.lean_eprint(text.clone());
                    s.mark_gap(EngineGap::NotImplemented(name.clone()));
                })
            }
        }
    }))
}

/// `fieldIdx` (`Lean/Parser/Basic.lean:2037`): `withAntiquot (mkAntiquot "fieldIdx" `fieldIdx)
/// { fn := fieldIdxFn, .. }`. The antiquotation is the toolchain's `mkAntiquot` applied to Lean's
/// arguments (defaults written out: `anonymous := true`, `isPseudoKind := false`), evaluated from
/// its `def` record by the environment of the run ([`toolchain_fn`]); only the `withAntiquot`
/// around `fieldIdxFn` is Lean's definition written here. Under the planted fault
/// [`EngineFault::FieldIdxWithoutAntiquot`], `fieldIdxFn` alone (the engine before the
/// gatekeeper's fix GK-1).
fn field_idx() -> ParserFn {
    let p = leaf(field_idx_fn);
    let antiquot = toolchain_fn(ToolchainApp::mk_antiquot(
        "fieldIdx",
        Name::mk_simple("fieldIdx"),
        true,
        false,
    ));
    let with_antiquot =
        with_antiquot_fn(antiquot, p.clone(), OrElseOnAntiquotBehavior::TakeLongest);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if active(EngineFault::FieldIdxWithoutAntiquot) {
            p(c, s);
        } else {
            with_antiquot(c, s);
        }
    })
}

/// The id of the first function-valued argument that is a lambda of a record
/// ([`is_record_lambda`]) for which the engine has no function (neither a native function of
/// [`crate::grammar::NATIVE_FUNCTIONS`] nor a port of a `ParserFn → ParserFn` constant).
pub fn unported_lambda(args: &[Value<Parser>]) -> Option<&str> {
    args.iter().find_map(|v| match v {
        Value::NativeFn(id) | Value::NativeClosure(id, _)
            if is_record_lambda(id) && !has_function(id) && parser_fn_map(id).is_none() =>
        {
            Some(&**id)
        }
        _ => None,
    })
}

/// The gap name of a lambda's id (`<owner>#<k>` read as a name; the components the dotted form
/// gives when the id is not a valid name).
pub fn lambda_gap_name(id: &str) -> Name {
    Name::from_display(id).unwrap_or_else(|_| Name::dotted(id))
}

/// **The function of the native `name` applied to `args`**, or [`not_implemented_fn`] for a
/// native the engine does not implement ([`super::table`]).
///
/// A function-valued argument that is a lambda of a record without a function in the crate
/// ([`unported_lambda`]) makes the function of the native the named gap of the lambda's id
/// (the W9 gatekeeper's fix GK-11), whatever the native is: Lean would run the lambda's code,
/// which the dump does not carry.
pub fn native_fn(name: &Name, args: &[Value<Parser>]) -> Result<ParserFn, CompileError> {
    let spec = native_spec(name).ok_or_else(|| CompileError::UnknownNative(name.to_string()))?;
    if let Some(id) = unported_lambda(args) {
        return Ok(not_implemented_fn(lambda_gap_name(id)));
    }
    let a = Args { name, values: args };
    let f: ParserFn = match spec.name {
        // Sequence, choice, repetition.
        "Lean.Parser.andthen" => andthen_fn(a.p(0)?, a.p(1)?),
        "Lean.Parser.orelse" => orelse_fn(a.p(0)?, a.p(1)?),
        "Lean.Parser.atomic" => atomic_fn(a.p(0)?),
        "Lean.Parser.lookahead" => lookahead_fn(a.p(0)?),
        "Lean.Parser.notFollowedBy" => not_followed_by_fn(a.p(0)?, a.s(1)?),
        "Lean.Parser.pushNone" => leaf(push_none_fn),
        "Lean.Parser.skip" | "Lean.Parser.instInhabitedParser.default" => leaf(skip_fn),
        "Lean.Parser.manyNoAntiquot" => many_fn(a.p(0)?),
        "Lean.Parser.many1NoAntiquot" => many1_fn(a.p(0)?),
        "Lean.Parser.optionalNoAntiquot" => optional_fn(a.p(0)?),
        "Lean.Parser.sepByNoAntiquot" => sep_by_fn(a.b(2)?, a.p(0)?, a.p(1)?),
        "Lean.Parser.sepBy1NoAntiquot" => sep_by1_fn(a.b(2)?, a.p(0)?, a.p(1)?),
        "Lean.Parser.recover'" => recover_fn(a.p(0)?, recovery_handler(name, a.get(1)?.clone())?),
        "Lean.Parser.errorAtSavedPos" => error_at_saved_pos_fn(a.s(0)?, a.b(1)?),
        "Lean.Parser.error" => error_fn(a.s(0)?),
        "Lean.Parser.eoi" => leaf(eoi_fn),
        "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil" => {
            skip_until_fn(char_predicate(a.get(0)?)?)
        }
        // Node construction.
        "Lean.Parser.node" => node_fn(a.n(0)?, a.p(1)?),
        "Lean.Parser.trailingNodeAux" => trailing_node_fn(a.n(0)?, a.p(1)?),
        "Lean.Parser.withResultOf" => with_result_of_fn(a.p(0)?, syntax_map(a.get(1)?)?),
        // Categories and precedence.
        "Lean.Parser.categoryParser" => category_parser_fn(a.n(0)?, a.prec(1)?),
        "Lean.Parser.checkPrec" => check_prec_fn(a.prec(0)?),
        "Lean.Parser.checkLhsPrec" => check_lhs_prec_fn(a.prec(0)?),
        "Lean.Parser.setLhsPrec" => set_lhs_prec_fn(a.prec(0)?),
        "Lean.Parser.checkStackTop" => check_stack_top_fn(syntax_predicate(a.get(0)?)?, a.s(1)?),
        "Lean.Parser.checkNoImmediateColon" => leaf(check_no_immediate_colon_fn),
        // Phase 3d: the parser named on the syntax stack (dynamic quotations).
        "Lean.Parser.parserOfStack" => parser_of_stack(a.offset(0)?, a.prec(1)?),
        // Position and whitespace.
        "Lean.Parser.withPosition" => with_position_fn(a.p(0)?),
        "Lean.Parser.withPositionAfterLinebreak" => with_position_after_linebreak_fn(a.p(0)?),
        "Lean.Parser.withoutPosition" => without_position_fn(a.p(0)?),
        "Lean.Parser.checkColGt" => check_col_gt_fn(a.s(0)?),
        "Lean.Parser.checkColGe" => check_col_ge_fn(a.s(0)?),
        "Lean.Parser.checkColEq" => check_col_eq_fn(a.s(0)?),
        "Lean.Parser.checkLineEq" => check_line_eq_fn(a.s(0)?),
        "Lean.Parser.checkWsBefore" => check_ws_before_fn(a.s(0)?),
        "Lean.Parser.checkNoWsBefore" => check_no_ws_before_fn(a.s(0)?),
        "Lean.Parser.checkLinebreakBefore" => check_linebreak_before_fn(a.s(0)?),
        // Context.
        "Lean.Parser.withForbidden" => with_forbidden_fn(Token::from(a.s(0)?), a.p(1)?),
        "Lean.Parser.withForbiddens" => with_forbiddens_fn(a.strs(0)?.into(), a.p(1)?),
        "Lean.Parser.withoutForbidden" => without_forbidden_fn(a.p(0)?),
        "Lean.Parser.suppressInsideQuot" => suppress_inside_quot_fn(a.p(0)?),
        "_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth" => {
            add_quot_depth_fn(a.int(0)?, a.p(1)?)
        }
        // Antiquotations (the fast checks; see `choice`).
        "Lean.Parser.withAntiquot" => {
            with_antiquot_fn(a.p(0)?, a.p(1)?, OrElseOnAntiquotBehavior::TakeLongest)
        }
        "Lean.Parser.withAntiquotAcceptLhs" => {
            with_antiquot_fn(a.p(0)?, a.p(1)?, OrElseOnAntiquotBehavior::AcceptLhs)
        }
        "Lean.Parser.withAntiquotSuffixSplice" => {
            with_antiquot_suffix_splice_fn(a.n(0)?, a.p(1)?, a.p(2)?)
        }
        "Lean.Parser.tokenWithAntiquot" => token_with_antiquot_fn(a.p(0)?),
        // Cache, information, error messages.
        "Lean.Parser.withCache" => with_cache_fn(a.n(0)?, a.p(1)?),
        "Lean.Parser.withResetCache" => with_reset_cache_fn(a.p(0)?),
        "Lean.Parser.evalInsideQuot" => eval_inside_quot_fn(a.n(0)?, a.p(1)?),
        "Lean.Parser.setExpected" => {
            let expected = a.strs(0)?.iter().map(|t| t.to_string()).collect();
            set_expected_fn(expected, a.p(1)?)
        }
        "Lean.Parser.withoutInfo" => a.p(0)?,
        "Lean.Parser.dbgTraceState" => dbg_trace_state_fn(a.s(0)?, a.p(1)?),
        // Phase 3d: the function of a parser mapped (`engine::fnmap`).
        "Lean.Parser.withFn" => with_fn_native(a.get(0)?, a.p(1)?)?,
        "Lean.Parser.adaptCacheableContext" => adapt_cacheable_context_native(a.get(0)?, a.p(1)?)?,
        // Tokens.
        "Lean.Parser.symbolNoAntiquot" => symbol_no_antiquot_fn(a.s(0)?),
        "Lean.Parser.nonReservedSymbolNoAntiquot" => non_reserved_symbol_no_antiquot_fn(a.s(0)?),
        "Lean.Parser.unicodeSymbolNoAntiquot" => unicode_symbol_no_antiquot_fn(a.s(0)?, a.s(1)?),
        "Lean.Parser.identNoAntiquot" => leaf(ident_fn),
        "Lean.Parser.rawIdentNoAntiquot" => {
            Arc::new(|c: &ParserContext, s: &mut ParserState| raw_ident_fn(true, c, s))
        }
        "Lean.Parser.identEq" => ident_eq_fn(a.n(0)?),
        "Lean.Parser.numLitNoAntiquot" => leaf(num_lit_fn),
        "Lean.Parser.strLitNoAntiquot" => leaf(str_lit_fn),
        "Lean.Parser.charLitNoAntiquot" => leaf(char_lit_fn),
        "Lean.Parser.nameLitNoAntiquot" => leaf(name_lit_fn),
        "Lean.Parser.scientificLitNoAntiquot" => leaf(scientific_lit_fn),
        "Lean.Parser.hexnumNoAntiquot" => leaf(hexnum_fn),
        "Lean.Parser.fieldIdx" => field_idx(),
        "Lean.Parser.hygieneInfoNoAntiquot" => leaf(hygiene_info_fn),
        "Lean.Parser.rawCh" => raw_ch_fn(a.ch(0)?, a.b(1)?),
        // Phase 3b: `open … in` and `set_option … in` (E41, E47).
        "Lean.Parser.withOpen" => with_open_fn(a.p(0)?),
        "Lean.Parser.withOpenDecl" => with_open_decl_fn(a.p(0)?),
        "Lean.Parser.withSetOption" => with_set_option_fn(a.p(0)?),
        "Lean.Parser.withSetOptionValue" => with_set_option_value_fn(a.p(0)?),
        // Phase 3b: plain documentation comments (E45) and the option selectors they need.
        "Lean.Parser.Command.commentBody" => comment_body(),
        "Lean.Parser.Command.docCommentOpen" => doc_comment_open_fn(a.s(0)?),
        "Lean.Doc.Parser.ifVerso" => if_verso_fn(a.p(0)?, a.p(1)?),
        "Lean.Doc.Parser.ifVersoModuleDocs" => if_verso_module_docs_fn(a.p(0)?, a.p(1)?),
        "Lean.Doc.Parser.withoutVersoSyntax" => without_verso_syntax_fn(a.p(0)?),
        // Everything else: not implemented (the table says which step owns it).
        _ => {
            debug_assert!(!matches!(
                primitive_status(spec.name),
                Some(PrimitiveStatus::Implemented { .. })
            ));
            not_implemented_fn(name.clone())
        }
    };
    Ok(f)
}
