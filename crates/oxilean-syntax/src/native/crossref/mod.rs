//! **Cross-reference identifiers and `jsxText`** (family `crossref` of the registry, [`crate::native::registry`]; track T-xref).
//!
//! Members (decision N2.4): the six `Mathlib.CrossRef.*NoAntiquot` (`Mathlib/Tactic/CrossRefAttribute.lean`) and `ProofWidgets.Jsx.jsxText` (`ProofWidgets/Data/Html/Jsx.lean`).
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] (specification and information unchanged), every native
//! `NotPorted` (its function the named gap); the track ported them here (merged 2026-12-08). Owned by the track alone
//! (decision N2.6).
//!
//! The antiquotations of the six identifiers are grammar data (the `def` records
//! `Mathlib.CrossRef.<x>Parser = withAntiquot (mkAntiquot "<x>" <x>Kind) <x>NoAntiquot`), so
//! those natives have no `AntiquotUse`; `jsxText` applies `mkAntiquot` in its own body
//! (`Jsx.lean:41`), and its information contains the antiquotation's (decision N4.1, F3): its
//! `AntiquotUse` is declared with Lean's arguments (defaults written out). The information below
//! is built from that one constant ([`JSX_TEXT_ANTIQUOT`], [`AntiquotUse::info_around`], step
//! S0b); the track's function applies it with [`AntiquotUse::function`].

mod ids;
mod jsx;

pub use ids::{dlmf_id_fn, lmfdb_id_fn, oeis_id_fn, pibase_id_fn, stacks_tag_fn, wikidata_id_fn};
pub use jsx::jsx_text_body_fn;

use super::registry::{
    opaque, AntiquotBehavior, AntiquotUse, Family, FnArgs, InfoArgs, NativeDef, NativeFunc,
};
use crate::grammar::combinators::default_info;
use crate::grammar::CompileError;
use crate::name::Name;
use crate::parser::{ParserFn, ParserInfo};

/// The name of the family (the first part of every planted fault's id).
pub const FAMILY_NAME: &str = "crossref";

/// Planted fault of gate G-ORC: `stacksTagFn` accepts one more character after its run.
pub const STACKS_TAG_ONE_MORE: &str = "stacks-tag-one-more";
/// Planted fault of gate G-ORC: `wikidataIdFn` accepts one more character after its run.
pub const WIKIDATA_ID_ONE_MORE: &str = "wikidata-id-one-more";
/// Planted fault of gate G-ORC: `lmfdbIdFn` accepts one more character after its run.
pub const LMFDB_ID_ONE_MORE: &str = "lmfdb-id-one-more";
/// Planted fault of gate G-ORC: `pibaseIdFn` accepts one more character after its run.
pub const PIBASE_ID_ONE_MORE: &str = "pibase-id-one-more";
/// Planted fault of gate G-ORC: `dlmfIdFn` accepts one more character after its run.
pub const DLMF_ID_ONE_MORE: &str = "dlmf-id-one-more";
/// Planted fault of gate G-ORC: `oeisIdFn` accepts one more character after its run.
pub const OEIS_ID_ONE_MORE: &str = "oeis-id-one-more";
/// Planted fault of gate G-ORC: `jsxText` no longer forbids `$` in its text.
pub const JSX_TEXT_ALLOW_DOLLAR: &str = "jsx-text-allow-dollar";

/// The family `crossref` of the registry.
pub static FAMILY: Family = Family {
    name: "crossref",
    natives: NATIVES,
    fn_maps: &[],
    helpers: &[],
};

/// `mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText` (`Jsx.lean:41`), applied by `withAntiquot`
/// (`Jsx.lean:41`): its information is part of `jsxText`'s (decision N4.1, F3).
pub const JSX_TEXT_ANTIQUOT: AntiquotUse = AntiquotUse {
    name: "jsxText",
    kind: "ProofWidgets.Jsx.jsxText",
    anonymous: true,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::Default,
    in_info: true,
    lean: "ProofWidgets/Data/Html/Jsx.lean:41",
};

static NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: opaque("Mathlib.CrossRef.stacksTagNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:204-207 (stacksTagNoAntiquot), :186-201 (stacksTagFn)",
        info: stacks_tag_info,
        func: NativeFunc::Ported(stacks_tag_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Mathlib.CrossRef.wikidataIdNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:240-243 (wikidataIdNoAntiquot), :219-237 (wikidataIdFn)",
        info: wikidata_id_info,
        func: NativeFunc::Ported(wikidata_id_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Mathlib.CrossRef.lmfdbIdNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:273-276 (lmfdbIdNoAntiquot), :257-270 (lmfdbIdFn)",
        info: lmfdb_id_info,
        func: NativeFunc::Ported(lmfdb_id_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Mathlib.CrossRef.pibaseIdNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:316-319 (pibaseIdNoAntiquot), :290-313 (pibaseIdFn)",
        info: pibase_id_info,
        func: NativeFunc::Ported(pibase_id_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Mathlib.CrossRef.dlmfIdNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:356-359 (dlmfIdNoAntiquot), :339-353 (dlmfIdFn)",
        info: dlmf_id_info,
        func: NativeFunc::Ported(dlmf_id_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Mathlib.CrossRef.oeisIdNoAntiquot", &[]),
        lean: "Mathlib/Tactic/CrossRefAttribute.lean:391-394 (oeisIdNoAntiquot), :377-388 (oeisIdFn)",
        info: oeis_id_info,
        func: NativeFunc::Ported(oeis_id_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("ProofWidgets.Jsx.jsxText", &[]),
        lean: "ProofWidgets/Data/Html/Jsx.lean:40-45 (jsxText), :38 (jsxTextForbidden)",
        info: jsx_text_info,
        func: NativeFunc::Ported(jsx_text_builder),
        antiquots: &[JSX_TEXT_ANTIQUOT],
    },
];

/// `stacksTagNoAntiquot`: `info := mkAtomicInfo "stacksTag"` (`CrossRefAttribute.lean:206`).
fn stacks_tag_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("stacksTag"))
}

/// `wikidataIdNoAntiquot`: `info := mkAtomicInfo "wikidataId"` (`CrossRefAttribute.lean:242`).
fn wikidata_id_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("wikidataId"))
}

/// `lmfdbIdNoAntiquot`: `info := mkAtomicInfo "lmfdbId"` (`CrossRefAttribute.lean:275`).
fn lmfdb_id_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("lmfdbId"))
}

/// `pibaseIdNoAntiquot`: `info := mkAtomicInfo "pibaseId"` (`CrossRefAttribute.lean:318`).
fn pibase_id_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("pibaseId"))
}

/// `dlmfIdNoAntiquot`: `info := mkAtomicInfo "dlmfId"` (`CrossRefAttribute.lean:358`).
fn dlmf_id_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("dlmfId"))
}

/// `oeisIdNoAntiquot`: `info := mkAtomicInfo "oeisId"` (`CrossRefAttribute.lean:393`).
fn oeis_id_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::atomic("oeisId"))
}

/// `jsxText = withAntiquot (mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText) { fn := … }`
/// (`Jsx.lean:40-45`): `orelseInfo` of the antiquotation's information and the default one.
fn jsx_text_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    JSX_TEXT_ANTIQUOT.info_around(None, &default_info())
}

/// `stacksTagNoAntiquot`'s function: `stacksTagFn` (`CrossRefAttribute.lean`), over the node kind `stacksTag`.
fn stacks_tag_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(
        Name::dotted("stacksTag"),
        ids::stacks_tag_fn,
    ))
}

/// `wikidataIdNoAntiquot`'s function: `wikidataIdFn` (`CrossRefAttribute.lean`), over the node kind `wikidataId`.
fn wikidata_id_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(
        Name::dotted("wikidataId"),
        ids::wikidata_id_fn,
    ))
}

/// `lmfdbIdNoAntiquot`'s function: `lmfdbIdFn` (`CrossRefAttribute.lean`), over the node kind `lmfdbId`.
fn lmfdb_id_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(Name::dotted("lmfdbId"), ids::lmfdb_id_fn))
}

/// `pibaseIdNoAntiquot`'s function: `pibaseIdFn` (`CrossRefAttribute.lean`), over the node kind `pibaseId`.
fn pibase_id_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(Name::dotted("pibaseId"), ids::pibase_id_fn))
}

/// `dlmfIdNoAntiquot`'s function: `dlmfIdFn` (`CrossRefAttribute.lean`), over the node kind `dlmfId`.
fn dlmf_id_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(Name::dotted("dlmfId"), ids::dlmf_id_fn))
}

/// `oeisIdNoAntiquot`'s function: `oeisIdFn` (`CrossRefAttribute.lean`), over the node kind `oeisId`.
fn oeis_id_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(ids::parser_fn(Name::dotted("oeisId"), ids::oeis_id_fn))
}

/// `jsxText`: `withAntiquot (mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText) { fn := … }`
/// (`Jsx.lean:40-45`): the body ([`jsx_text_body_fn`]) under the antiquotation of
/// [`JSX_TEXT_ANTIQUOT`] (`withAntiquotFn`, default `takeLongest`).
fn jsx_text_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    let kind = JSX_TEXT_ANTIQUOT.kind_name();
    JSX_TEXT_ANTIQUOT.function(None, ids::parser_fn(kind, jsx::jsx_text_body_fn))
}
