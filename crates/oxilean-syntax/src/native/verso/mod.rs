//! **Verso documentation bodies** (family `verso` of the registry, [`crate::native::registry`]; track T-verso).
//!
//! Members (decision N2.4): the primitive `Lean.Parser.Command.versoCommentBody` and the 18 function maps of `Lean/DocString/Parser.lean`.
//!
//! Created empty by W10 step S0a1; step S0a2 moved this family's declarations in from
//! [`crate::grammar::natives`] (specification and information unchanged), the native
//! `NotPorted` (its function the named gap; `Partial` from V2, `Ported` from V5) and every
//! function map without a port (`withFn` with one records the gap named by the map); the track
//! ported them here (merged 2026-12-08: every native and function map has its port). Owned by the track alone (decision N2.6).
//!
//! Step V1a ported the generic helpers of `Lean/DocString/Parser.lean:15-395` ([`helpers`]);
//! step V1b the position, error, marker and opener helpers of `:396-836` ([`position`],
//! [`errors`], [`markers`], [`lines`]) with the function maps `withPositionHere` and
//! `withNoPosition`; step V1c the inline and block contexts and the parsers that read them
//! (`:1054-1106`, `:1407-1560`: [`contexts`], [`doc_start`]), the list-marker lookaheads
//! (`:1600-1651`: [`list_lookahead`]) and `setStartLeading` (`:1670-1678`:
//! [`doc_start::set_start_leading`]). Step V2 ported the skeleton: the doc comment wrapper
//! `versoCommentBodyFn` (`Lean/Parser/Term.lean:72-120`), `documentFn`, `earlyStopErrorFn`,
//! `blocksFn`, `blocks1Fn`, `blockFn` (`:2047-2160`, [`document`]), `paraFn`, `headerFn`,
//! `textLineFn`, `textFn`, `inlineFn`, `delimitedInlineFn` ([`paragraph`]); the native is
//! `Partial` with 18 parts as stubs by the stub rule of decision N6.3
//! (removed in V5). Step V3a ported emphasis, bold, inline code and mathematics (`:1107-1232`,
//! [`inline`]; four parts fewer pending) and the recovery helpers (`:842-933`,
//! [`recovery`]) with their eight function maps. Step V3b ported the arguments (`:939-1049`,
//! [`args`]) and links, footnotes, link targets, images and roles (`:1240-1326`, [`links`]) with
//! the function maps `argFn.flag`, `linkTargetFn.ref` and `linkTargetFn.url`; four parts fewer
//! pending (ten left). Step V4 ported `skipUntilDedent`, `recoverUnindent`, the
//! lists, description lists and block quotes (`:1653-1660`, `:1681-1742`, [`blocks`]) and code
//! blocks and directives with their local functions (`:1813-1930`, [`code_directive`]); six
//! parts fewer in the pending list (four left, all of step V5). Step V5 ported block commands,
//! link and footnote reference definitions, metadata blocks and `withPercents` (`:1388-1393`,
//! `:1567-1594`, `:1932-2038`, [`commands`]) with the function map `withPercents`: the pending
//! list is empty, the stubs are gone and the native is `Ported`. The helpers an oracle case
//! names are declared in `helper_defs`.

pub mod args;
pub mod blocks;
pub mod code_directive;
pub mod commands;
pub mod contexts;
pub mod doc_start;
pub mod document;
pub mod errors;
mod helper_defs;
pub mod helpers;
pub mod inline;
pub mod lines;
pub mod links;
pub mod list_lookahead;
pub mod markers;
pub mod paragraph;
pub mod position;
pub mod recovery;

use super::registry::{primitive, Family, FnMapDef, InfoArgs, NativeDef, NativeFunc};
use crate::grammar::combinators::{default_info, with_kinds};
use crate::grammar::CompileError;
use crate::name::Name;
use crate::parser::ParserInfo;
use helper_defs::HELPERS;

/// The family `verso` of the registry.
pub static FAMILY: Family = Family {
    name: "verso",
    natives: NATIVES,
    fn_maps: FN_MAPS,
    helpers: HELPERS,
};

static NATIVES: &[NativeDef] = &[NativeDef {
    spec: primitive("Lean.Parser.Command.versoCommentBody", &[]),
    lean: "Lean/Parser/Term.lean:115-120 (versoCommentBody), :73-113 (versoCommentBodyFn); Lean/DocString/Parser.lean:2207-2229 (documentKinds), :2237-2242 (documentInfo)",
    info: verso_comment_body_info,
    func: NativeFunc::Ported(verso_comment_body_builder),
    antiquots: &[],
}];

/// The function of `versoCommentBody` (`Term.lean:115-120`): [`document::verso_comment_body`],
/// whole since step V5 (from V2 to V4 `Partial`, with the parts not ported yet as stubs).
fn verso_comment_body_builder(
    _: &super::registry::FnArgs<'_>,
) -> Result<crate::parser::ParserFn, CompileError> {
    Ok(document::verso_comment_body())
}

/// The constants of type `ParserFn → ParserFn` of `Lean/DocString/Parser.lean` (real Lean's
/// list, `tests/fixtures/engine/fn_types.out`).
static FN_MAPS: &[FnMapDef] = &[
    FnMapDef {
        id: "Lean.Doc.Parser.ignoreFn",
        lean: "Lean/DocString/Parser.lean:161-164",
        func: Some(helpers::ignore_fn),
    },
    FnMapDef {
        id: "Lean.Doc.Parser.recoverBlockAtErrPos",
        lean: "Lean/DocString/Parser.lean:864",
        func: Some(recovery::recover_block_at_err_pos),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.argFn.flag",
        lean: "Lean/DocString/Parser.lean:957-963 (argFn, where flag)",
        func: Some(args::flag),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn'",
        lean: "Lean/DocString/Parser.lean:27-34",
        func: Some(helpers::atomic_fn_prime),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.linkTargetFn.ref",
        lean: "Lean/DocString/Parser.lean:1267-1271 (linkTargetFn, where ref)",
        func: Some(links::link_target_ref),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.linkTargetFn.url",
        lean: "Lean/DocString/Parser.lean:1272-1275 (linkTargetFn, where url)",
        func: Some(links::link_target_url),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverEol",
        lean: "Lean/DocString/Parser.lean:876-877",
        func: Some(recovery::recover_eol),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverEolAtErrPos",
        lean: "Lean/DocString/Parser.lean:880",
        func: Some(recovery::recover_eol_at_err_pos),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverLineAtErrPos",
        lean: "Lean/DocString/Parser.lean:883",
        func: Some(recovery::recover_line_at_err_pos),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverNonSpaceAtErrPos",
        lean: "Lean/DocString/Parser.lean:871-874",
        func: Some(recovery::recover_non_space_at_err_pos),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverPendingError",
        lean: "Lean/DocString/Parser.lean:842-853",
        func: Some(recovery::recover_pending_error),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverSkip",
        lean: "Lean/DocString/Parser.lean:926-927",
        func: Some(recovery::recover_skip),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.recoverWsAtErrPos",
        lean: "Lean/DocString/Parser.lean:867-868",
        func: Some(recovery::recover_ws_at_err_pos),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.unlessLineEndConsumed",
        lean: "Lean/DocString/Parser.lean:353-354",
        func: Some(helpers::unless_line_end_consumed),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withNoPosition",
        lean: "Lean/DocString/Parser.lean:429-430",
        func: Some(position::with_no_position),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withPercents",
        lean: "Lean/DocString/Parser.lean:1392-1393",
        func: Some(commands::with_percents),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withPositionHere",
        lean: "Lean/DocString/Parser.lean:411",
        func: Some(position::with_position_here),
    },
    FnMapDef {
        id: "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withTrailing",
        lean: "Lean/DocString/Parser.lean:240-241",
        func: Some(helpers::with_trailing),
    },
];

/// `versoCommentBody`: `node `Lean.Parser.Command.versoCommentBody { documentInfo with the kind
/// parseFailure added }` (`Term.lean:115-120`).
fn verso_comment_body_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::node(
        Name::dotted("Lean.Parser.Command.versoCommentBody"),
        &with_kinds(&default_info(), verso_document_kinds()),
    ))
}

/// `Lean.Doc.Parser.documentKinds` (`DocString/Parser.lean:2207-2229`) with
/// `Lean.Doc.parseFailureKind` (`DocString/Syntax.lean:136`): the kinds of `versoCommentBody`
/// besides its own.
fn verso_document_kinds() -> Vec<Name> {
    const PARSER: &[&str] = &[
        "document",
        "headerMarker",
        "listMarker",
        "emphDelimiter",
        "boldDelimiter",
        "codeDelimiter",
        "codeBlockFence",
        "directiveDelimiter",
        "inlineMathMarker",
        "displayMathMarker",
        "ArgVal.str",
        "ArgVal.ident",
        "ArgVal.num",
        "Arg.anon",
        "Arg.named",
        "Arg.named_no_paren",
        "Arg.flag_on",
        "Arg.flag_off",
        "LinkTarget.url",
        "LinkTarget.ref",
        "Inline.text",
        "Inline.emph",
        "Inline.bold",
        "Inline.code",
        "Inline.inline_math",
        "Inline.display_math",
        "Inline.link",
        "Inline.image",
        "Inline.footnote",
        "Inline.linebreak",
        "Inline.role",
        "ListItem.item",
        "DescItem.item",
        "Block.para",
        "Block.ul",
        "Block.ol",
        "Block.dl",
        "Block.blockquote",
        "Block.codeblock",
        "Block.directive",
        "Block.header",
        "Block.link_ref",
        "Block.footnote_ref",
        "Block.metadata_block",
        "Block.command",
    ];
    const LITERAL: &[&str] = &[
        "versoText",
        "versoRef",
        "versoLinkUrl",
        "versoLinkRefUrl",
        "versoImageAlt",
        "versoCode",
        "versoCodeLine",
        "versoCodeBlock",
    ];
    PARSER
        .iter()
        .chain(LITERAL)
        .map(|k| Name::dotted(&format!("Lean.Doc.Parser.{k}")))
        .chain(std::iter::once(Name::dotted(
            "Lean.Doc.Parser.parseFailure",
        )))
        .collect()
}
