//! **Super- and subscripts** (family `script` of the registry, [`crate::native::registry`]; track T-script).
//!
//! Members (decision N2.4): `Mathlib.Tactic.Superscript.scriptParser` (`Mathlib/Util/Superscript.lean`).
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declaration in from
//! [`crate::grammar::natives`] (specification and information unchanged); step P1 ported its
//! function ([`script_fn`]: `satisfyTokensFn`, `partitionPoint`, `scriptFnNoAntiquot` with the
//! alignment) and declared the helper `Mathlib.Tactic.Superscript.mkMapping` (`:50-58`) that
//! the oracle cases name. Owned by the track alone (decision N2.6).
//!
//! `scriptParser` applies `mkAntiquot antiquotName `term (isPseudoKind := true)` in its own body
//! (`Superscript.lean:191`), in its function only: Lean's information of `scriptParser` does not
//! contain the antiquotation's (decision N4.1, F4), so the information below is Lean's whole. Its
//! `AntiquotUse` (`in_info: false`, the name the native's argument) is declared for the function
//! side (step S0b, then the track).

pub mod script_fn;

use super::registry::{
    opaque, param, AntiquotBehavior, AntiquotUse, Family, FnArgs, HelperDef, InfoArgs, NativeDef,
    NativeFunc,
};
use crate::engine::sequence::node_fn;
use crate::grammar::combinators::node_with;
use crate::grammar::{CompileError, MappingRecord, ParamKind, Value};
use crate::name::Name;
use crate::parser::{FirstTokens, Parser, ParserContext, ParserFn, ParserInfo, ParserState};
use std::sync::Arc;

/// The family `script` of the registry.
pub static FAMILY: Family = Family {
    name: "script",
    natives: NATIVES,
    fn_maps: &[],
    helpers: HELPERS,
};

/// The helpers of the family: Lean functions that an oracle case names and that are no constant
/// of the grammar data.
static HELPERS: &[HelperDef] = &[HelperDef {
    name: MK_MAPPING,
    lean: "Mathlib/Util/Superscript.lean:50-58",
    build: mk_mapping_helper,
}];

static NATIVES: &[NativeDef] = &[NativeDef {
    spec: opaque(
        "Mathlib.Tactic.Superscript.scriptParser",
        &[
            param("m", ParamKind::Mapping),
            param("antiquotName", ParamKind::Str),
            param("errorMsg", ParamKind::Str),
            param("p", ParamKind::Parser),
            param("many", ParamKind::Bool),
            param("kind", ParamKind::Name),
        ],
    ),
    lean: "Mathlib/Util/Superscript.lean:188-197 (scriptParser), :122-175 (scriptFnNoAntiquot)",
    info: script_parser_info,
    func: NativeFunc::Ported(script_parser_builder),
    // `name: ""`: the native's argument `antiquotName`, substituted at build time (N4.2).
    antiquots: &[AntiquotUse {
        name: "",
        kind: "term",
        anonymous: true,
        is_pseudo_kind: true,
        behavior: AntiquotBehavior::AcceptLhs,
        in_info: false,
        lean: "Mathlib/Util/Superscript.lean:191 (applied :196)",
    }],
}];

/// `scriptParser m antiquotName errorMsg p many kind` (`Mathlib/Util/Superscript.lean:188-197`):
/// `node kind { firstTokens := .tokens tokens, collectTokens := (tokens ++ ·) }` with
/// `tokens = "$" :: (m.toNormal keys as strings, sorted)` (`:190`, `:193-195`).
fn script_parser_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    let mapping = a.mapping(0)?;
    let mut keys: Vec<String> = mapping
        .to_normal
        .iter()
        .map(|[special, _]| special.to_string())
        .collect();
    keys.sort();
    let tokens: Vec<Arc<str>> = std::iter::once(Arc::from("$"))
        .chain(keys.iter().map(|k| Arc::from(k.as_str())))
        .collect();
    Ok(node_with(
        a.name(5)?.clone(),
        FirstTokens::Tokens(tokens.clone()),
        tokens,
    ))
}

/// The antiquotation of `scriptParser` (`Superscript.lean:191`), the one entry of its
/// `antiquots`.
fn script_antiquot() -> Result<&'static AntiquotUse, CompileError> {
    NATIVES
        .first()
        .and_then(|def| def.antiquots.first())
        .ok_or_else(|| CompileError::Unbound("the AntiquotUse of scriptParser".to_owned()))
}

/// `scriptParser m antiquotName errorMsg p many kind`'s function (`Superscript.lean:188-197`):
/// `node kind (withAntiquotFn antiquotP.fn (scriptFnNoAntiquot m errorMsg p.fn many)
/// (antiquotBehavior := .acceptLhs))` with `antiquotP := mkAntiquot antiquotName `term
/// (isPseudoKind := true)` ([`AntiquotUse::function`]).
fn script_parser_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    let mapping: Arc<MappingRecord> = Arc::new(a.mapping(0)?.clone());
    let antiquot_name = a.s(1)?;
    let error_msg: Arc<str> = Arc::from(a.s(2)?);
    let p = a.p(3)?;
    let many = a.b(4)?;
    let kind = a.n(5)?;
    let script: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        script_fn::script_fn_no_antiquot(&mapping, &error_msg, &p, many, c, s);
    });
    let with_antiquot = script_antiquot()?.function(Some(antiquot_name), script)?;
    Ok(node_fn(kind, with_antiquot))
}

/// What Lean prints on standard error when the `assert!` of `mkMapping` on the lengths fails
/// (`Superscript.lean:53`; `assert!` prints the source text of its condition up to the next
/// line's indentation; measured with real Lean, porter cases `sc-port-mkmapping-length`).
pub const MK_MAPPING_PANIC_LENGTH: &str = "PANIC at Mathlib.Tactic.Superscript.mkMapping \
     Mathlib.Util.Superscript:53:2: assertion violation: s₁.length == s₂.length\n  ";
/// The same for a special character that comes twice (`Superscript.lean:55`; porter cases
/// `sc-port-mkmapping-dup-special`, `-dup-second`, `-dup-twice`, `-dup-both`).
pub const MK_MAPPING_PANIC_SPECIAL: &str = "PANIC at Mathlib.Tactic.Superscript.mkMapping \
     Mathlib.Util.Superscript:55:4: assertion violation: !toNormal.contains sp\n    ";
/// The same for a normal character that comes twice (`Superscript.lean:56`; porter case
/// `sc-port-mkmapping-dup-normal`).
pub const MK_MAPPING_PANIC_NORMAL: &str = "PANIC at Mathlib.Tactic.Superscript.mkMapping \
     Mathlib.Util.Superscript:56:4: assertion violation: !toSpecial.contains nm\n    ";

/// The Lean name of `mkMapping` (`Mathlib/Util/Superscript.lean:50`).
const MK_MAPPING: &str = "Mathlib.Tactic.Superscript.mkMapping";

/// The module that declares `mkMapping`: the hand port applies to its constant only.
pub const MK_MAPPING_MODULE: &str = "Mathlib.Util.Superscript";

/// **The hand port of a mapping constructor**: the function the constant `name` is ported as,
/// when `name` is Mathlib's `mkMapping` (`Mathlib/Util/Superscript.lean:50-58`, ported as
/// [`mk_mapping`], the helper of this family). The command side evaluates a definition `def m :=
/// mkMapping "…" "…"` with it (mode N: the character mapping a module defines, which the
/// grammar dump records as a `mapping` record).
///
/// ```
/// use oxilean_syntax::name::Name;
/// use oxilean_syntax::native::script::mapping_constructor;
/// let mk = mapping_constructor(&Name::dotted("Mathlib.Tactic.Superscript.mkMapping"))
///     .expect("ported");
/// assert_eq!(mk("ᵃ", "a").mapping.to_normal, vec![['ᵃ', 'a']]);
/// assert!(mapping_constructor(&Name::dotted("My.mkMapping")).is_none());
/// ```
pub fn mapping_constructor(name: &Name) -> Option<fn(&str, &str) -> MkMapping> {
    (name.to_string() == MK_MAPPING).then_some(mk_mapping as fn(&str, &str) -> MkMapping)
}

/// The value of `mkMapping s₁ s₂` and what Lean prints while computing it.
pub struct MkMapping {
    /// The mapping.
    pub mapping: MappingRecord,
    /// Lean's panic text when an `assert!` failed (one of the `MK_MAPPING_PANIC_*` texts).
    pub panic: Option<&'static str>,
}

/// `mkMapping s₁ s₂` (`Mathlib/Util/Superscript.lean:50-58`): `toNormal` maps the `i`-th
/// character of `s₁` to the `i`-th of `s₂` and `toSpecial` the other way (`for sp in s₁, nm in
/// s₂`). Lean's `assert!`s are tested in Lean's order (the lengths before the loop, then per
/// pair `!toNormal.contains sp` before `!toSpecial.contains nm`); the first one that fails is
/// Lean's `panic!`: its text is printed and the value is the `default` of the do block, the
/// empty `Mapping` (`deriving Inhabited`, `:47`), whatever pairs were inserted before (real
/// Lean: porter cases `sc-port-mkmapping-*`: one panic line, then `scriptParser` fails at once
/// with its `errorMsg`, as with no special character).
pub fn mk_mapping(s1: &str, s2: &str) -> MkMapping {
    let failed = |panic: &'static str| MkMapping {
        mapping: MappingRecord {
            name: Name::anonymous(),
            module: Name::anonymous(),
            to_special: Vec::new(),
            to_normal: Vec::new(),
        },
        panic: Some(panic),
    };
    if s1.chars().count() != s2.chars().count() {
        return failed(MK_MAPPING_PANIC_LENGTH);
    }
    let mut to_normal: Vec<[char; 2]> = Vec::new();
    let mut to_special: Vec<[char; 2]> = Vec::new();
    for (sp, nm) in s1.chars().zip(s2.chars()) {
        if to_normal.iter().any(|[k, _]| *k == sp) {
            return failed(MK_MAPPING_PANIC_SPECIAL);
        }
        if to_special.iter().any(|[k, _]| *k == nm) {
            return failed(MK_MAPPING_PANIC_NORMAL);
        }
        to_normal.push([sp, nm]);
        to_special.push([nm, sp]);
    }
    to_normal.sort();
    to_special.sort();
    // Lean's `Mapping` has only the two maps; the record's `name` and `module` are the dump's
    // metadata of a mapping constant, which a value built by `mkMapping` does not have.
    MkMapping {
        mapping: MappingRecord {
            name: Name::anonymous(),
            module: Name::anonymous(),
            to_special,
            to_normal,
        },
        panic: None,
    }
}

/// The helper `Mathlib.Tactic.Superscript.mkMapping` (two string arguments): Lean's value, and
/// Lean's panic text of a failed assertion recorded on the case's standard error
/// ([`FnArgs::lean_stderr`]; the merge of the family, the shared edit request of step P1).
fn mk_mapping_helper(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    let made = mk_mapping(a.s(0)?, a.s(1)?);
    if let Some(panic) = made.panic {
        a.lean_stderr(panic);
    }
    Ok(Value::Mapping(Arc::new(made.mapping)))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
