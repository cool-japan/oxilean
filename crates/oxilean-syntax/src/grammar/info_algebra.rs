//! **The information algebra**: [`InfoAlgebra`], the [`ParserAlgebra`] whose parser is
//! [`ParserInfo`].
//!
//! Compiling a grammar against it computes, for every parser, what Lean computes statically: its
//! first tokens (which decide where the parser is filed, see [`crate::grammar::filing`]), the
//! tokens it adds to the token table and the node kinds it produces. There are no parser
//! functions. The information of every native constant comes from [`crate::grammar::natives`]
//! (the engine's primitives) or from the native's one declaration in the registry
//! ([`crate::native::registry`]); the engine's algebra reuses the same functions.

use super::compile::{CompileError, ParserAlgebra, Value};
use super::natives::{
    native_function, native_info, native_spec, parser_fn_map_function, NativeSpec,
};
use crate::name::Name;
use crate::parser::{FirstTokens, ParserInfo};
use crate::token::Token;

/// The algebra of parser information (`Parser = ParserInfo`).
#[derive(Clone, Copy, Debug, Default)]
pub struct InfoAlgebra;

impl ParserAlgebra for InfoAlgebra {
    type Parser = ParserInfo;

    fn native_arity(&self, name: &Name) -> Option<usize> {
        native_spec(name).map(NativeSpec::arity)
    }

    fn apply_native(
        &self,
        name: &Name,
        args: &[Value<ParserInfo>],
    ) -> Result<Value<ParserInfo>, CompileError> {
        native_info(name, args).map(Value::Parser)
    }

    fn has_native_fn(&self, id: &str) -> bool {
        native_function(id).is_some()
            || parser_fn_map_function(id).is_some()
            || crate::native::registry::fn_map_def(id).is_some()
            || super::natives::is_record_lambda(id)
    }
}

/// The static values of a compiled parser as the dump records them for a `parser` record:
/// first tokens (Lean's list, in order, duplicates kept), whether it is filed under tokens, and
/// its collected tokens (sorted, deduplicated).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParserSummary {
    /// `info.firstTokens`.
    pub first_tokens: FirstTokens,
    /// `true` when the parser is filed under its first tokens (`tokens`, `optTokens`); `false`
    /// when it goes to the list tried at every token (`epsilon`, `unknown`).
    pub filed_under_tokens: bool,
    /// `info.collectTokens []`, sorted and without duplicates.
    pub tokens: Vec<Token>,
}

impl ParserSummary {
    /// The summary of an information value.
    pub fn of(info: &ParserInfo) -> ParserSummary {
        let mut tokens = info.tokens();
        tokens.sort();
        tokens.dedup();
        ParserSummary {
            first_tokens: info.first_tokens.clone(),
            filed_under_tokens: info.first_tokens.indexed_tokens().is_some(),
            tokens,
        }
    }

    /// The `filed` field of the dump: `tokens` or `any`.
    pub fn filed(&self) -> &'static str {
        if self.filed_under_tokens {
            "tokens"
        } else {
            "any"
        }
    }
}
