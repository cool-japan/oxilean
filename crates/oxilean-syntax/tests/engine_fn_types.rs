//! **The function values of `withFn` and `adaptCacheableContext`** (phase 3d, gate G-q): the
//! toolchain constants of type `ParserFn → ParserFn` and `CacheableParserContext →
//! CacheableParserContext`, as real Lean lists them, against the engine's ports.
//!
//! `tests/fixtures/engine/fn_types.lean` (toolchain only: `import Lean`, `import Lake`, the
//! environment of the grammar dump) prints every constant whose type is exactly one of the two;
//! `fn_types.out` is its standard output.
//!
//! * `the_ported_ids_are_toolchain_constants`: every id of
//!   [`oxilean_syntax::grammar::PARSER_FN_MAPS`] (the engine's ports) is a constant of type
//!   `ParserFn → ParserFn`; the constants of that type the engine does not port are exactly
//!   [`NOT_PORTED`], which is the set of the registry's function maps
//!   ([`oxilean_syntax::native::registry::fn_maps`], W10 S0a2: declared by their families, their
//!   `withFn` the named gap of the constant until the family ports it); there is no constant of
//!   type `CacheableParserContext → CacheableParserContext`.
//! * `fault_the_tables_without_one_ported_id`: the planted fault of that check (the ported ids
//!   without `atomicFn`): exactly the check of the constants without a port fails.
//! * `fn_types_regenerates` (`OXILEAN_LEAN_BIN`; skipped without it, the crate's convention for
//!   regeneration tests): real Lean prints the stored output again.

mod common;

use oxilean_syntax::grammar::PARSER_FN_MAPS;
use oxilean_syntax::native::registry;
use std::collections::BTreeSet;

const FN_TYPES: &str = include_str!("fixtures/engine/fn_types.out");

/// The toolchain constants of type `ParserFn → ParserFn` the engine has no port of: Lean code of
/// Lake's TOML parser, of Verso's documentation parser (`Lean.Doc.Parser`) and
/// `interpolatedStrFn`, declared by the registry's families `toml`, `verso` and `interp` (phase
/// 3e, W10). No grammar record of the dumps passes one of them to `withFn` (no record uses
/// `withFn`); a `native` leaf naming one compiles, and `withFn` with it records the gap named by
/// the constant until its family ports it. Written from real Lean's list.
const NOT_PORTED: &[&str] = &[
    "Lake.Toml.extendTrailingFn",
    "Lake.Toml.optFn",
    "Lake.Toml.skipInsideQuotFn",
    "Lean.Doc.Parser.ignoreFn",
    "Lean.Doc.Parser.recoverBlockAtErrPos",
    "Lean.Parser.interpolatedStrFn",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.argFn.flag",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn'",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.linkTargetFn.ref",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.linkTargetFn.url",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverEol",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverEolAtErrPos",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverLineAtErrPos",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverNonSpaceAtErrPos",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverPendingError",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverSkip",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverWsAtErrPos",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.unlessLineEndConsumed",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withNoPosition",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withPercents",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withPositionHere",
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withTrailing",
];

/// The constants of the fixture with the given type name (`ParserFn`, `CacheableParserContext`).
fn constants(ty: &str) -> BTreeSet<&'static str> {
    FN_TYPES
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(t, _)| *t == ty)
        .map(|(_, name)| name)
        .collect()
}

/// The comparison of the crate's tables (`ported`: the ids the engine ports, `unported`: the
/// registry's function maps) with real Lean's list: the names of the failed checks, with what
/// differs.
fn table_failures(ported: &BTreeSet<&str>, unported: &BTreeSet<&str>) -> Vec<String> {
    let lean = constants("ParserFn");
    let mut failures = Vec::new();
    if lean.is_empty() {
        failures.push("the fixture lists no constant".to_owned());
    }
    let foreign: Vec<&&str> = ported.difference(&lean).collect();
    if !foreign.is_empty() {
        failures.push(format!(
            "ported ids that are no toolchain constant of type ParserFn → ParserFn: {foreign:?}"
        ));
    }
    let not_ported: BTreeSet<&str> = lean.difference(ported).copied().collect();
    let listed: BTreeSet<&str> = NOT_PORTED.iter().copied().collect();
    if not_ported != listed {
        failures.push(format!(
            "the constants without a port: {:?}",
            not_ported.symmetric_difference(&listed).collect::<Vec<_>>()
        ));
    }
    if *unported != listed {
        failures.push(format!(
            "the registry's function maps: {:?}",
            unported.symmetric_difference(&listed).collect::<Vec<_>>()
        ));
    }
    if !constants("CacheableParserContext").is_empty() {
        failures.push(
            "a toolchain constant of type CacheableParserContext → CacheableParserContext"
                .to_owned(),
        );
    }
    failures
}

/// The crate's two tables: the engine's ports and the registry's function maps.
fn crate_tables() -> (BTreeSet<&'static str>, BTreeSet<&'static str>) {
    (
        PARSER_FN_MAPS.iter().map(|f| f.id).collect(),
        registry::fn_maps().map(|f| f.id).collect(),
    )
}

#[test]
fn the_ported_ids_are_toolchain_constants() {
    let (ported, unported) = crate_tables();
    let failures = table_failures(&ported, &unported);
    assert!(failures.is_empty(), "{failures:#?}");
    let lean = constants("ParserFn");
    eprintln!(
        "ParserFn → ParserFn: {} constants, {} ported by the engine, {} by registry families ({} of them with a port)",
        lean.len(),
        ported.len(),
        lean.difference(&ported).count(),
        registry::fn_maps().filter(|f| f.func.is_some()).count()
    );
}

/// Planted fault of the check above: the crate's table without the port of `atomicFn` (a
/// constant of the type the engine has) must fail exactly the check of the constants without a
/// port (written before the first run), every other check holding.
#[test]
fn fault_the_tables_without_one_ported_id() {
    let (mut ported, unported) = crate_tables();
    assert!(ported.remove("Lean.Parser.atomicFn"), "atomicFn is ported");
    let failures = table_failures(&ported, &unported);
    assert_eq!(
        failures,
        ["the constants without a port: [\"Lean.Parser.atomicFn\"]"],
        "the failures of the planted table"
    );
}

#[test]
fn fn_types_regenerates() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let output = std::process::Command::new(&lean)
        .arg("fn_types.lean")
        .env("LEAN_BACKTRACE", "0")
        .current_dir(common::fixtures_dir().join("engine"))
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    let text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text == FN_TYPES, "Lean's output differs from fn_types.out");
}
