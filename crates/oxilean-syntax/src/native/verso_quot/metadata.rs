//! **`onFirstUse` and `metadataContentsLit`** (`Lean/DocString/Syntax.lean:61-62, 504-515`).

use super::{fault, FAULT_NO_PERCENTS, FAULT_ON_FIRST_USE_ATOMIC, METADATA_ANTIQUOT};
use crate::engine::choice::atomic_fn;
use crate::engine::toolchain::{toolchain_fn, ToolchainApp};
use crate::grammar::{CompileError, Value};
use crate::name::Name;
use crate::parser::{
    adapt_uncacheable_context_fn, Parser, ParserContext, ParserContextCore, ParserFn, ParserState,
};
use std::sync::Arc;

/// `onFirstUse p` (`Syntax.lean:61-62`): `{ fn := fun c s => (p ()).fn c s }`. The function
/// argument is applied to `()` (`Unit.unit`) once, when the native is built: Lean's `p ()` is a
/// closed term that the compiler evaluates once, at first access (the comment of
/// `Syntax.lean:44-59`), and a parser value is pure, so building it once is not observable.
pub fn on_first_use(p: &Value<Parser>) -> Result<ParserFn, CompileError> {
    let unit = Value::Ctor(Name::dotted("Unit.unit"), Arc::from(Vec::new()));
    let parser = match p {
        Value::Fn(f) => f(&[unit])?.into_parser()?,
        other => {
            return Err(CompileError::TypeMismatch {
                expected: "function Unit → Parser",
                found: other.kind_name(),
            })
        }
    };
    let func = parser.func;
    let atomic = atomic_fn(func.clone());
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_ON_FIRST_USE_ATOMIC) {
            // Planted fault (G-ORC): the parser wrapped in `atomic`.
            atomic(c, s);
        } else {
            func(c, s);
        }
    }))
}

/// `metadataContentsLit` (`Syntax.lean:511-515`): `adaptUncacheableContextFn (fun c => { c with
/// tokens := c.tokens.insert "%%%" "%%%" }) (withAntiquot (mkAntiquot "metadataContents"
/// ``Lean.Parser.Term.structInstFields) (structInstFields (sepByIndent structInstField ", "
/// (allowTrailingSep := true)))).fn` under `onFirstUse` (its function is the parser's).
///
/// * The antiquotation is [`METADATA_ANTIQUOT`] (`withAntiquot`: `withAntiquotFn` with its
///   default `takeLongest`).
/// * `structInstFields (sepByIndent structInstField ", " (allowTrailingSep := true))` is, written
///   the same way, the toolchain's `def` record `Lean.Doc.Parser.metadataContents`
///   (`Lean/DocString/Parser.lean:1389-1390`), taken from the environment of the run (decision
///   N4.2 point 4); nothing of it is written here.
/// * `adaptUncacheableContextFn` empties only the parser cache (`withResetCacheFn`): the token
///   cache is the caller's.
pub fn metadata_contents_lit() -> Result<ParserFn, CompileError> {
    let contents = toolchain_fn(ToolchainApp::constant("Lean.Doc.Parser.metadataContents"));
    let with = METADATA_ANTIQUOT.function(None, contents)?;
    let with_percents = adapt_uncacheable_context_fn(
        |core: &ParserContextCore| {
            let mut core = core.clone();
            core.tokens.insert("%%%");
            core
        },
        with.clone(),
    );
    let without_percents =
        adapt_uncacheable_context_fn(|core: &ParserContextCore| core.clone(), with);
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_NO_PERCENTS) {
            // Planted fault (G-ORC, the one N7 names for this family): `%%%` not added to the
            // token table.
            without_percents(c, s);
        } else {
            with_percents(c, s);
        }
    }))
}
