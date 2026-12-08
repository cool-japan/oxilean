//! **Interpolated strings** (family `interp` of the registry, [`crate::native::registry`]; track T-interp).
//!
//! Members (decision N2.4): the primitive `Lean.Parser.interpolatedStrNoAntiquot`; the function map `Lean.Parser.interpolatedStrFn` (`Lean/Parser/StrInterpolation.lean`).
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] (specification and information unchanged), every native
//! `NotPorted` (its function the named gap); the track ported them here (merged 2026-12-08). Owned by the track alone
//! (decision N2.6).
//!
//! The antiquotation of `interpolatedStr` is grammar data (the `def` record
//! `Lean.Parser.interpolatedStr`, `withAntiquot (mkAntiquot "interpolatedStr" …)`), so the native
//! has no `AntiquotUse` (decision N4.2, rule 1).

use super::faults;
use super::registry::{
    param, primitive, Family, FnArgs, FnMapDef, InfoArgs, NativeDef, NativeFunc,
};
use crate::engine::context::without_position_fn;
use crate::grammar::{CompileError, ParamKind};
use crate::parser::{ParserContext, ParserFn, ParserInfo, ParserState};
use crate::syntax::{kinds, BytePos};
use crate::token::classes::is_quotable_char_default;
use crate::token::literal::{mk_node_token, quoted_char_core_fn};
use std::sync::Arc;

/// `isQuotableCharForStrInterpolant c`: `c == '{' || isQuotableCharDefault c`
/// (`StrInterpolation.lean:14-15`).
pub fn is_quotable_char_for_str_interpolant(c: char) -> bool {
    c == '{' || is_quotable_char_default(c)
}

/// The planted faults of gate G-ORC (family `interp`, `tests/native_interp_faults.rs`), each
/// asked for only under the unit tests or `instrument-faults`.
pub mod fault {
    /// The family.
    pub const FAMILY: &str = "interp";
    /// `interpolatedStrFn` builds the `interpolatedStrKind` node when the term parser fails
    /// (`StrInterpolation.lean:35`: Lean returns the state as it is).
    pub const NODE_ON_TERM_ERROR: &str = "node-on-term-error";
    /// The position after the term is not tested for `}` the way Lean does: the closing brace is
    /// searched past whitespace-free text, i.e. the error `'}'` is not raised (the loop goes on
    /// at the current character).
    pub const BRACE_NOT_REQUIRED: &str = "brace-not-required";
    /// The escape of `{` is not quotable (`isQuotableCharForStrInterpolant` without `{`).
    pub const BRACE_NOT_QUOTABLE: &str = "brace-not-quotable";
    /// The literal chunk after `}` starts after the brace instead of at it
    /// (`parse i` becomes `parse (next i)`).
    pub const CHUNK_AFTER_BRACE: &str = "chunk-after-brace";
}

/// `interpolatedStrFn p` (`StrInterpolation.lean:17-56`): a string literal with `{p}`
/// interpolations. Lean's local `partial def parse` is a tail-recursive loop here (decision
/// N3.5); it recurses only through `p`, which is a category parser and counts its own depth
/// (the guard of [`crate::engine::gaps::depth_guard_fn`]), so no native guard is needed.
///
/// On an error of `p`, or of an escape, the state is returned as it is, **without** the
/// `interpolatedStrKind` node (`:34-35`, `andthenFn`); a missing closing brace and an
/// unterminated literal build the node over the error (`:21-22`, `:40-42`).
pub fn interpolated_str_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let stack_size = s.stack_size();
        let start_pos = s.pos;
        if c.input.at_end(start_pos) {
            s.mk_eoi_error(Vec::new());
            return;
        }
        if c.input.get(start_pos) != '"' {
            s.mk_error("interpolated string");
            return;
        }
        s.next(&c.input, start_pos);
        parse_loop(&p, start_pos, stack_size, c, s);
    })
}

/// The local `parse startPos c s` of `interpolatedStrFn` (`StrInterpolation.lean:19-46`) as a
/// loop; `start_pos` is the start of the literal chunk being read.
fn parse_loop(
    p: &ParserFn,
    start_pos: BytePos,
    stack_size: usize,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let mut start_pos = start_pos;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_error("unterminated string literal");
            s.mk_node(kinds::interpolated_str().clone(), stack_size);
            return;
        }
        let curr = c.input.get(i);
        s.set_pos(c.input.next(i));
        if curr == '"' {
            mk_node_token(kinds::interpolated_str_lit(), start_pos, true, c, s);
            s.mk_node(kinds::interpolated_str().clone(), stack_size);
            return;
        } else if curr == '\\' {
            let brace_quotable = !faults::active(fault::FAMILY, fault::BRACE_NOT_QUOTABLE);
            quoted_char_core_fn(
                |ch| (brace_quotable && ch == '{') || is_quotable_char_default(ch),
                true,
                c,
                s,
            );
            if s.has_error() {
                return;
            }
        } else if curr == '{' {
            mk_node_token(kinds::interpolated_str_lit(), start_pos, true, c, s);
            p(c, s);
            if s.has_error() {
                if faults::active(fault::FAMILY, fault::NODE_ON_TERM_ERROR) {
                    s.mk_node(kinds::interpolated_str().clone(), stack_size);
                }
                return;
            }
            let i = s.pos;
            let curr = c.input.get(i);
            if curr == '}' || faults::active(fault::FAMILY, fault::BRACE_NOT_REQUIRED) {
                s.set_pos(c.input.next(i));
                start_pos = if faults::active(fault::FAMILY, fault::CHUNK_AFTER_BRACE) {
                    s.pos
                } else {
                    i
                };
            } else {
                s.mk_error("'}'");
                s.mk_node(kinds::interpolated_str().clone(), stack_size);
                return;
            }
        }
    }
}

/// `interpolatedStrNoAntiquot p`'s function: `interpolatedStrFn (withoutPosition p).fn`
/// (`StrInterpolation.lean:58-61`).
pub fn interpolated_str_no_antiquot_fn(p: ParserFn) -> ParserFn {
    interpolated_str_fn(without_position_fn(p))
}

fn interpolated_str_no_antiquot_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(interpolated_str_no_antiquot_fn(a.p(0)?))
}

/// The family `interp` of the registry.
pub static FAMILY: Family = Family {
    name: "interp",
    natives: NATIVES,
    fn_maps: FN_MAPS,
    helpers: &[],
};

static NATIVES: &[NativeDef] = &[NativeDef {
    spec: primitive(
        "Lean.Parser.interpolatedStrNoAntiquot",
        &[param("p", ParamKind::Parser)],
    ),
    lean: "Lean/Parser/StrInterpolation.lean:58-61 (interpolatedStrNoAntiquot), :17-56 (interpolatedStrFn)",
    info: interpolated_str_no_antiquot_info,
    func: NativeFunc::Ported(interpolated_str_no_antiquot_builder),
    antiquots: &[],
}];

static FN_MAPS: &[FnMapDef] = &[FnMapDef {
    id: "Lean.Parser.interpolatedStrFn",
    lean: "Lean/Parser/StrInterpolation.lean:17-56",
    func: Some(interpolated_str_fn),
}];

/// `interpolatedStrNoAntiquot p`: `info := mkAtomicInfo "interpolatedStr"`
/// (`StrInterpolation.lean:58-61`).
fn interpolated_str_no_antiquot_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("interpolatedStr"))
}
