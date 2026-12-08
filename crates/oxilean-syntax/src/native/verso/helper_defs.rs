//! **The helpers of the family `verso`** ([`crate::native::registry::HelperDef`]; W10 step V1a):
//! the functions of `Lean/DocString/Parser.lean:15-395` that are no constant of the grammar data
//! and no function map, declared under the name an oracle case writes (the mangled
//! `_private.Lean.DocString.Parser.0.…` name of a private function) so that the replay of the
//! oracle cases can apply them. Only that replay asks for a helper; the port's own code calls
//! the functions of [`super::helpers`] directly.
//!
//! Not declared, because the value model of the case language cannot hold what they take or
//! return (a `Syntax`, a `ParserState`, a `ParserContext`): `describeChar`,
//! `extendLastTrailing`, `extendTrailingAbove`, `afterLineEnd`, `consumedLineEnd`, `atNewLine`;
//! the oracle cases reach them through the parsers that call them.
//!
//! Step V1b added the functions of `Lean/DocString/Parser.lean:396-836` that a case names. Not
//! declared, for the same reason or because they take a function (`Nat → ParserFn`, the case
//! language has no lambda): `currentColumn`, `withCurrentColumn`, `withStartPos`,
//! `withCurrentStackSize`, `atomAt`, `unterminatedError`, `findCharSeqEnd`, `longerBackticks?`,
//! `unclosedCodeError`, `atBlockStart`, `lineContinues`, and `valFn.onOneLine`; `withPositionHere`
//! and `withNoPosition` are function maps of the family (`super::FN_MAPS`).
//!
//! Step V1c added `linebreakFn`, `notInLink`, `newlineOrUnexpected`, `blockTrailingWs`,
//! `blockSepFallback`, `bol` and `bolThen` (`Lean/DocString/Parser.lean:1086-1105`,
//! `:1440-1560`), whose structure arguments (`InlineCtxt`, `BlockCtxt`) are read by
//! [`InlineCtxt::from_value`] and [`BlockCtxt::from_value`]. Not declared, because they take or
//! return a `FileMap`, a `Syntax`, a `ParserState` or a function of the list type (the case
//! language has no lambda): `InlineCtxt.inner`, `minContentIndent?`, `docStringBaseColumn`,
//! `BlockCtxt.forDocString`, `atDocStart`, `atBolAt`, `atBol`, `atBaseColumn`,
//! `lookaheadOrderedListMarker`, `lookaheadUnorderedListMarker`, `setStartLeading`; the oracle
//! cases reach them through their callers in this family.
//!
//! Step V3b added the arguments and the link, footnote, image and role parsers of
//! `Lean/DocString/Parser.lean:939-1049, 1240-1326` with every local function a case names; a
//! builder applies Lean's default for an argument the case leaves out (`tail := skipFn` for
//! `argFn`, `imageFn` and `linkTargetFn`, `tail := argEndWs` for `argsFn` and `nameAndArgsFn`,
//! `closes := fun _ => false`). `argFn.flag`, `linkTargetFn.ref` and `linkTargetFn.url` are
//! function maps of the family (`super::FN_MAPS`), no helpers. Not declared: `roleFn.closeMsg`
//! (a `String`, [`super::links::CLOSE_MSG`]).
//!
//! Step V4 added `skipUntilDedent`, `recoverUnindent` (Lean's default `finish := skipFn` when the
//! case leaves it out), the list, description list, block quote, code block and directive
//! parsers and the local functions a case names (`listItemFn.marker`, `descItemFn.colon`,
//! `codeBlockFn.blankCodeLine`, `.codeFrom`, `.closeFence`, `directiveFn.guardOpenerSize`,
//! `.closeDelimiter`); a `ListStyle` is read from `.unordered t` / `.ordered t`. Not declared,
//! because they take a function (the case language has no lambda) or a `Syntax`:
//! `codeBlockFn.withFence`, `directiveFn.withDelimiter`, `.withDelimiterSize`,
//! `.withDelimiterAt`, `.delimiterAtom`; the cases reach them through their callers.
//!
//! Step V5 added `blockCommandFn`, `linkRefFn`, `footnoteRefFn` and `metadataBlockFn` with the
//! local functions the cases name (`blockCommandFn.intro`, `linkRefFn.atLineStart`,
//! `.definitionShape`, `.bracketedName`, `.urlFn`, `metadataBlockFn.atLineStart`, `.opener`,
//! `.atBaseColumn`, `.closer`). `withPercents` is a function map of the family
//! (`super::FN_MAPS`), no helper; `metadataContents` is a constant of the grammar data. Not
//! declared: the two `misplacedMsg` (strings, [`commands::LINK_REF_MISPLACED_MSG`],
//! [`commands::METADATA_MISPLACED_MSG`]).

use super::contexts::{self, BlockCtxt, InlineCtxt};
use super::helpers as h;
use super::markers::{OrderedListType, UnorderedListType};
use super::{
    args, blocks, code_directive, commands, doc_start, document, errors, inline, lines, links,
    markers, paragraph, position, recovery,
};
use crate::grammar::{CompileError, Value};
use crate::native::registry::{fn_value, predicate, FnArgs, HelperDef};
use crate::parser::{Parser, ParserFn};
use crate::syntax::BytePos;
use std::sync::Arc;

/// The prefix of the mangled names of the private functions of `Lean/DocString/Parser.lean`.
macro_rules! private {
    ($name:literal) => {
        concat!("_private.Lean.DocString.Parser.0.Lean.Doc.Parser.", $name)
    };
}

/// A `String.Pos.Raw` argument written `⟨n⟩` (the anonymous constructor of the structure
/// `String.Pos.Raw` with its one field `byteIdx`).
fn raw_pos(a: &FnArgs<'_>, i: usize) -> Result<BytePos, CompileError> {
    // The case language reads `⟨n⟩` of a one-field structure as the field itself (Lean's
    // anonymous constructor of `String.Pos.Raw` has the one field `byteIdx`); a written-out
    // constructor application is taken too.
    let n = match a.get(i)? {
        Value::Nat(n) => *n,
        _ => {
            let (_, fields) = a.ctor(i)?;
            fields
                .first()
                .ok_or(CompileError::TypeMismatch {
                    expected: "String.Pos.Raw ⟨byteIdx⟩",
                    found: "an empty constructor application",
                })?
                .as_nat()?
        }
    };
    Ok(BytePos::new(usize::try_from(n).unwrap_or(usize::MAX)))
}

/// The parser argument `i`, or Lean's default `skipFn` when the case does not give it (a
/// public function named without its optional argument, `asTokenFn p`).
fn parser_or_skip(a: &FnArgs<'_>, i: usize) -> Result<ParserFn, CompileError> {
    if a.len() > i {
        a.p(i)
    } else {
        Ok(Arc::new(h::skip_fn))
    }
}

/// The `InlineCtxt` argument `i`, or Lean's default `{}` when the case does not give it.
fn inline_ctxt_or_default(a: &FnArgs<'_>, i: usize) -> Result<InlineCtxt, CompileError> {
    if a.len() > i {
        InlineCtxt::from_value(a.get(i)?)
    } else {
        Ok(InlineCtxt::default())
    }
}

/// The `BlockCtxt` argument `i`, or Lean's default `{}` when the case does not give it.
fn block_ctxt_or_default(a: &FnArgs<'_>, i: usize) -> Result<BlockCtxt, CompileError> {
    if a.len() > i {
        BlockCtxt::from_value(a.get(i)?)
    } else {
        Ok(BlockCtxt::default())
    }
}

/// A `ParserFn` value.
fn parser_fn(
    f: fn(&crate::parser::ParserContext, &mut crate::parser::ParserState),
) -> Value<Parser> {
    fn_value(Arc::new(f))
}

/// An `Array Syntax` argument: the case language writes only the empty array `#[]` (it has no
/// syntax values), so any other value is refused.
fn syntax_array(a: &FnArgs<'_>, i: usize) -> Result<Vec<crate::syntax::Syntax>, CompileError> {
    let items = a.list(i)?;
    if items.is_empty() {
        Ok(Vec::new())
    } else {
        Err(CompileError::TypeMismatch {
            expected: "Array Syntax (only #[] can be written)",
            found: "a non-empty array",
        })
    }
}

/// The constructor name of a value (`.dash`, or written out in full): its last component.
fn ctor_last(v: &Value<Parser>) -> Result<String, CompileError> {
    let (name, _) = v.as_ctor()?;
    Ok(name.last_str().unwrap_or_default().to_owned())
}

/// An `UnorderedListType` value (`.asterisk`, `.dash`, `.plus`).
fn unordered_type(v: &Value<Parser>) -> Result<UnorderedListType, CompileError> {
    match ctor_last(v)?.as_str() {
        "asterisk" => Ok(UnorderedListType::Asterisk),
        "dash" => Ok(UnorderedListType::Dash),
        "plus" => Ok(UnorderedListType::Plus),
        _ => Err(CompileError::TypeMismatch {
            expected: "Lean.Doc.Parser.UnorderedListType",
            found: v.kind_name(),
        }),
    }
}

/// An `OrderedListType` value (`.numDot`, `.parenAfter`).
fn ordered_type(v: &Value<Parser>) -> Result<OrderedListType, CompileError> {
    match ctor_last(v)?.as_str() {
        "numDot" => Ok(OrderedListType::NumDot),
        "parenAfter" => Ok(OrderedListType::ParenAfter),
        _ => Err(CompileError::TypeMismatch {
            expected: "Lean.Doc.Parser.OrderedListType",
            found: v.kind_name(),
        }),
    }
}

/// A `ListStyle` value (`.unordered .dash`, `.ordered .numDot`, …; `Parser.lean:1398-1402`).
fn list_style(v: &Value<Parser>) -> Result<blocks::ListStyle, CompileError> {
    let (name, args) = v.as_ctor()?;
    let inner = args.first().ok_or(CompileError::TypeMismatch {
        expected: "Lean.Doc.Parser.ListStyle (.ordered t or .unordered t)",
        found: "a constructor without its list type",
    })?;
    match name.last_str().unwrap_or_default() {
        "ordered" => Ok(blocks::ListStyle::Ordered(ordered_type(inner)?)),
        "unordered" => Ok(blocks::ListStyle::Unordered(unordered_type(inner)?)),
        _ => Err(CompileError::TypeMismatch {
            expected: "Lean.Doc.Parser.ListStyle",
            found: v.kind_name(),
        }),
    }
}

/// The parser argument `i`, or Lean's default `argEndWs` when the case does not give it (`argsFn`
/// and `nameAndArgsFn` named without their optional argument).
fn parser_or_arg_end_ws(a: &FnArgs<'_>, i: usize) -> Result<ParserFn, CompileError> {
    if a.len() > i {
        a.p(i)
    } else {
        Ok(args::arg_end_ws_fn())
    }
}

/// The `Char → Bool` argument `i`, or Lean's default `fun _ => false` when the case does not give
/// it (`closes` of `argFn`, `argsFn` and `nameAndArgsFn`).
fn closes_or_never(a: &FnArgs<'_>, i: usize) -> Result<args::Closes, CompileError> {
    if a.len() > i {
        a.char_pred(i)
    } else {
        Ok(Arc::new(|_| false))
    }
}

/// The helpers of the family.
pub static HELPERS: &[HelperDef] = &[
    HelperDef {
        name: private!("atLeastAux"),
        lean: "Lean/DocString/Parser.lean:36-46",
        build: |a| Ok(fn_value(h::at_least_aux(a.offset(0)?, a.p(1)?))),
    },
    HelperDef {
        name: private!("atLeastFn"),
        lean: "Lean/DocString/Parser.lean:48-51",
        build: |a| Ok(fn_value(h::at_least_fn(a.offset(0)?, a.p(1)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.skipFn",
        lean: "Lean/DocString/Parser.lean:56",
        build: |_| Ok(parser_fn(h::skip_fn)),
    },
    HelperDef {
        name: private!("eatSpaces"),
        lean: "Lean/DocString/Parser.lean:58",
        build: |_| Ok(parser_fn(h::eat_spaces)),
    },
    HelperDef {
        name: private!("repFn"),
        lean: "Lean/DocString/Parser.lean:60-62",
        build: |a| Ok(fn_value(h::rep_fn(a.offset(0)?, a.p(1)?))),
    },
    HelperDef {
        name: private!("expectFn"),
        lean: "Lean/DocString/Parser.lean:77-81",
        build: |a| {
            let p = a.char_pred(0)?;
            Ok(fn_value(h::expect_fn(move |ch| p(ch), a.s(1)?)))
        },
    },
    HelperDef {
        name: private!("expectChFn"),
        lean: "Lean/DocString/Parser.lean:88-89",
        build: |a| Ok(fn_value(h::expect_ch_fn(a.ch(0)?, a.b(1)?))),
    },
    HelperDef {
        name: private!("expectedFn"),
        lean: "Lean/DocString/Parser.lean:96-101",
        build: |a| Ok(fn_value(h::expected_fn(a.s(0)?, a.p(1)?))),
    },
    HelperDef {
        name: private!("atMostAux"),
        lean: "Lean/DocString/Parser.lean:103-116",
        build: |a| Ok(fn_value(h::at_most_aux(a.offset(0)?, a.p(1)?, a.s(2)?))),
    },
    HelperDef {
        name: private!("atMostFn"),
        lean: "Lean/DocString/Parser.lean:118-121",
        build: |a| Ok(fn_value(h::at_most_fn(a.offset(0)?, a.p(1)?, a.s(2)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.isRefNameChar",
        lean: "Lean/DocString/Parser.lean:129-131",
        build: |a| predicate(a, h::is_ref_name_char),
    },
    HelperDef {
        name: private!("satisfyEscFn"),
        lean: "Lean/DocString/Parser.lean:134-145",
        build: |a| {
            let p = a.char_pred(0)?;
            Ok(fn_value(h::satisfy_esc_fn(move |ch| p(ch), a.s(1)?)))
        },
    },
    HelperDef {
        name: private!("takeUntilEscFn"),
        lean: "Lean/DocString/Parser.lean:147-156",
        build: |a| {
            let p = a.char_pred(0)?;
            Ok(fn_value(h::take_until_esc_fn(move |ch| p(ch))))
        },
    },
    HelperDef {
        name: private!("wsFallback"),
        lean: "Lean/DocString/Parser.lean:229-233",
        build: |a| Ok(fn_value(h::ws_fallback(a.p(0)?, a.offset(1)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.lineTailWsFn",
        lean: "Lean/DocString/Parser.lean:250",
        build: |_| Ok(parser_fn(h::line_tail_ws_fn)),
    },
    HelperDef {
        name: private!("eatIndent"),
        lean: "Lean/DocString/Parser.lean:256-263",
        build: |a| Ok(fn_value(h::eat_indent(a.offset(0)?))),
    },
    HelperDef {
        name: private!("codeBoundarySpacesToWs"),
        lean: "Lean/DocString/Parser.lean:272-313",
        build: |_| Ok(parser_fn(h::code_boundary_spaces_to_ws)),
    },
    HelperDef {
        name: private!("codeLineTailWs"),
        lean: "Lean/DocString/Parser.lean:327-328",
        build: |a| Ok(fn_value(h::code_line_tail_ws(a.offset(0)?))),
    },
    HelperDef {
        name: private!("optNlWs"),
        lean: "Lean/DocString/Parser.lean:359-362",
        build: |a| Ok(fn_value(h::opt_nl_ws(a.p(0)?))),
    },
    HelperDef {
        name: private!("docEndWs"),
        lean: "Lean/DocString/Parser.lean:367-371",
        build: |_| Ok(parser_fn(h::doc_end_ws)),
    },
    HelperDef {
        name: private!("asTokenAux"),
        lean: "Lean/DocString/Parser.lean:373-383",
        build: |a| Ok(fn_value(h::as_token_aux(a.p(0)?, raw_pos(a, 1)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.asTokenFn",
        lean: "Lean/DocString/Parser.lean:389-394",
        build: |a| Ok(fn_value(h::as_token_fn(a.p(0)?, parser_or_skip(a, 1)?))),
    },
    HelperDef {
        name: private!("checkIndent"),
        lean: "Lean/DocString/Parser.lean:433-434",
        build: |a| Ok(fn_value(position::check_indent(a.nat_arg(0)?))),
    },
    HelperDef {
        name: private!("checkIndentGe"),
        lean: "Lean/DocString/Parser.lean:440-445",
        build: |a| Ok(fn_value(position::check_indent_ge(a.s(0)?))),
    },
    HelperDef {
        name: private!("checkIndentEq"),
        lean: "Lean/DocString/Parser.lean:452-457",
        build: |a| Ok(fn_value(position::check_indent_eq(a.s(0)?))),
    },
    HelperDef {
        name: private!("withPositionAt"),
        lean: "Lean/DocString/Parser.lean:407-408",
        build: |a| {
            Ok(fn_value(position::with_position_at(
                raw_pos(a, 0)?,
                a.p(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("afterMarker"),
        lean: "Lean/DocString/Parser.lean:422-423",
        build: |a| Ok(fn_value(position::after_marker(a.p(0)?, a.p(1)?, a.p(2)?))),
    },
    HelperDef {
        name: private!("unterminatedAtEnd"),
        lean: "Lean/DocString/Parser.lean:491-495",
        build: |a| {
            Ok(fn_value(errors::unterminated_at_end(
                raw_pos(a, 0)?,
                raw_pos(a, 1)?,
                a.s(2)?,
                if a.len() > 3 { a.b(3)? } else { false },
            )))
        },
    },
    HelperDef {
        name: private!("unterminatedDelimiterAtEnd"),
        lean: "Lean/DocString/Parser.lean:550-551",
        build: |a| {
            Ok(fn_value(errors::unterminated_delimiter_at_end(
                raw_pos(a, 0)?,
                a.s(1)?,
                a.s(2)?,
            )))
        },
    },
    HelperDef {
        name: private!("onlyBlockOpeners"),
        lean: "Lean/DocString/Parser.lean:578-580",
        build: |_| Ok(parser_fn(markers::only_block_openers)),
    },
    HelperDef {
        name: private!("nl"),
        lean: "Lean/DocString/Parser.lean:582",
        build: |_| Ok(parser_fn(markers::nl)),
    },
    HelperDef {
        name: private!("lineEnd"),
        lean: "Lean/DocString/Parser.lean:587-589",
        build: |_| Ok(parser_fn(markers::line_end)),
    },
    HelperDef {
        name: private!("pushMissing"),
        lean: "Lean/DocString/Parser.lean:591-592",
        build: |_| Ok(parser_fn(markers::push_missing)),
    },
    HelperDef {
        name: private!("strFn"),
        lean: "Lean/DocString/Parser.lean:594-605",
        build: |a| Ok(fn_value(markers::str_fn(a.s(0)?))),
    },
    HelperDef {
        name: private!("unorderedListMarker"),
        lean: "Lean/DocString/Parser.lean:657-664",
        build: |a| {
            let ty = unordered_type(a.get(0)?)?;
            Ok(fn_value(markers::unordered_list_marker(
                ty,
                parser_or_skip(a, 1)?,
            )))
        },
    },
    HelperDef {
        name: private!("orderedListMarker"),
        lean: "Lean/DocString/Parser.lean:666-672",
        build: |a| {
            let ty = ordered_type(a.get(0)?)?;
            Ok(fn_value(markers::ordered_list_marker(
                ty,
                parser_or_skip(a, 1)?,
            )))
        },
    },
    HelperDef {
        name: private!("unorderedMarkersFn"),
        lean: "Lean/DocString/Parser.lean:674",
        build: |_| Ok(fn_value(markers::unordered_markers_fn())),
    },
    HelperDef {
        name: private!("unorderedMarkersFn.go"),
        lean: "Lean/DocString/Parser.lean:676-679",
        build: |a| {
            let types = a
                .list(0)?
                .iter()
                .map(unordered_type)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(fn_value(markers::unordered_markers_go(&types)))
        },
    },
    HelperDef {
        name: private!("numberingFn"),
        lean: "Lean/DocString/Parser.lean:681",
        build: |_| Ok(fn_value(markers::numbering_fn())),
    },
    HelperDef {
        name: private!("numberingFn.go"),
        lean: "Lean/DocString/Parser.lean:683-686",
        build: |a| {
            let types = a
                .list(0)?
                .iter()
                .map(ordered_type)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(fn_value(markers::numbering_go(&types)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.inlineTextCharFn",
        lean: "Lean/DocString/Parser.lean:692-729",
        build: |_| Ok(parser_fn(markers::inline_text_char_fn)),
    },
    HelperDef {
        name: "Lean.Doc.Parser.blockOpenerFn",
        lean: "Lean/DocString/Parser.lean:735-744",
        build: |_| Ok(fn_value(markers::block_opener_fn())),
    },
    HelperDef {
        name: private!("blockTailWs"),
        lean: "Lean/DocString/Parser.lean:775-779",
        build: |a| Ok(fn_value(lines::block_tail_ws(a.b(0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.valFn",
        lean: "Lean/DocString/Parser.lean:785-814",
        build: |a| Ok(fn_value(lines::val_fn(parser_or_skip(a, 0)?))),
    },
    HelperDef {
        name: private!("skipChFn"),
        lean: "Lean/DocString/Parser.lean:820-821",
        build: |a| Ok(fn_value(lines::skip_ch_fn(a.ch(0)?))),
    },
    HelperDef {
        name: private!("skipToNewline"),
        lean: "Lean/DocString/Parser.lean:823-824",
        build: |_| Ok(parser_fn(lines::skip_to_newline)),
    },
    HelperDef {
        name: private!("skipRestOfLine"),
        lean: "Lean/DocString/Parser.lean:826-827",
        build: |_| Ok(fn_value(lines::skip_rest_of_line())),
    },
    HelperDef {
        name: private!("skipBlock"),
        lean: "Lean/DocString/Parser.lean:829-830",
        build: |_| Ok(fn_value(lines::skip_block())),
    },
    HelperDef {
        name: private!("skipBlock.nonEmptyLine"),
        lean: "Lean/DocString/Parser.lean:832-836",
        build: |_| Ok(fn_value(lines::non_empty_line())),
    },
    HelperDef {
        name: private!("linebreakFn"),
        lean: "Lean/DocString/Parser.lean:1086-1092",
        build: |a| {
            Ok(fn_value(contexts::linebreak_fn(&InlineCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("notInLink"),
        lean: "Lean/DocString/Parser.lean:1094-1095",
        build: |a| {
            Ok(fn_value(contexts::not_in_link(&InlineCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("newlineOrUnexpected"),
        lean: "Lean/DocString/Parser.lean:1101-1105",
        build: |a| Ok(fn_value(contexts::newline_or_unexpected(a.s(0)?))),
    },
    HelperDef {
        name: private!("blockTrailingWs"),
        lean: "Lean/DocString/Parser.lean:1440-1441",
        build: |a| {
            Ok(fn_value(contexts::block_trailing_ws(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("blockSepFallback"),
        lean: "Lean/DocString/Parser.lean:1446-1448",
        build: |a| Ok(fn_value(contexts::block_sep_fallback(a.offset(0)?))),
    },
    HelperDef {
        name: private!("bol"),
        lean: "Lean/DocString/Parser.lean:1550-1552",
        build: |a| Ok(fn_value(doc_start::bol(&BlockCtxt::from_value(a.get(0)?)?))),
    },
    HelperDef {
        name: private!("bolThen"),
        lean: "Lean/DocString/Parser.lean:1554-1560",
        build: |a| {
            let ctxt = BlockCtxt::from_value(a.get(0)?)?;
            Ok(fn_value(doc_start::bol_then(&ctxt, a.p(1)?, a.s(2)?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.textFn",
        lean: "Lean/DocString/Parser.lean:1235-1238",
        build: |a| Ok(fn_value(paragraph::text_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.delimitedInlineFn",
        lean: "Lean/DocString/Parser.lean:1329-1333",
        build: |a| {
            Ok(fn_value(paragraph::delimited_inline_fn(
                &InlineCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.inlineFn",
        lean: "Lean/DocString/Parser.lean:1338-1339",
        build: |a| {
            Ok(fn_value(paragraph::inline_fn(&InlineCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.textLineFn",
        lean: "Lean/DocString/Parser.lean:1346-1386",
        build: |a| {
            let record_trailing = if a.len() > 1 { a.b(1)? } else { false };
            Ok(fn_value(paragraph::text_line_fn(
                &inline_ctxt_or_default(a, 0)?,
                record_trailing,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.paraFn",
        lean: "Lean/DocString/Parser.lean:1749-1774",
        build: |a| {
            Ok(fn_value(paragraph::para_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.headerFn",
        lean: "Lean/DocString/Parser.lean:1777-1809",
        build: |a| {
            Ok(fn_value(paragraph::header_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.blockFn",
        lean: "Lean/DocString/Parser.lean:2047-2106",
        build: |a| {
            Ok(fn_value(document::block_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.blocksFn",
        lean: "Lean/DocString/Parser.lean:2113-2115",
        build: |a| {
            Ok(fn_value(document::blocks_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.blocks1Fn",
        lean: "Lean/DocString/Parser.lean:2120-2122",
        build: |a| {
            Ok(fn_value(document::blocks1_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("earlyStopErrorFn"),
        lean: "Lean/DocString/Parser.lean:2126-2141",
        build: |a| {
            Ok(fn_value(document::early_stop_error_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.documentFn",
        lean: "Lean/DocString/Parser.lean:2151-2160",
        build: |a| {
            Ok(fn_value(document::document_fn(&block_ctxt_or_default(
                a, 0,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Parser.Command.versoCommentBodyFn",
        lean: "Lean/Parser/Term.lean:72-113",
        build: |_| Ok(parser_fn(document::verso_comment_body_fn)),
    },
    HelperDef {
        name: private!("recoverAtErrPos"),
        lean: "Lean/DocString/Parser.lean:855-861",
        build: |a| Ok(fn_value(recovery::recover_at_err_pos(a.p(0)?, a.p(1)?))),
    },
    HelperDef {
        name: private!("closeRefNameWith"),
        lean: "Lean/DocString/Parser.lean:885-897",
        build: |a| Ok(fn_value(recovery::close_ref_name_with(a.s(0)?))),
    },
    HelperDef {
        name: private!("closeRefName"),
        lean: "Lean/DocString/Parser.lean:899-900",
        build: |_| Ok(fn_value(recovery::close_ref_name())),
    },
    HelperDef {
        name: private!("recoverArgAtErrPos"),
        lean: "Lean/DocString/Parser.lean:902-907",
        build: |a| {
            let closes = a.char_pred(0)?;
            Ok(fn_value(recovery::recover_arg_at_err_pos(
                move |ch| closes(ch),
                a.p(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("recoverEolWithAtErrPos"),
        lean: "Lean/DocString/Parser.lean:909-924",
        build: |a| {
            Ok(fn_value(recovery::recover_eol_with_at_err_pos(
                syntax_array(a, 0)?,
                a.p(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("recoverHereWith"),
        lean: "Lean/DocString/Parser.lean:929-933",
        build: |a| {
            Ok(fn_value(recovery::recover_here_with(
                syntax_array(a, 0)?,
                a.p(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("emphLike.noSpaceBefore"),
        lean: "Lean/DocString/Parser.lean:1134-1139",
        build: |a| Ok(fn_value(inline::no_space_before(a.ch(0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.emphFn",
        lean: "Lean/DocString/Parser.lean:1142-1146",
        build: |a| Ok(fn_value(inline::emph_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.boldFn",
        lean: "Lean/DocString/Parser.lean:1148-1152",
        build: |a| Ok(fn_value(inline::bold_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.codeFn",
        lean: "Lean/DocString/Parser.lean:1155-1166",
        build: |a| Ok(fn_value(inline::code_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: private!("codeFn.closingBackticks"),
        lean: "Lean/DocString/Parser.lean:1170-1173",
        build: |a| Ok(fn_value(inline::closing_backticks(a.offset(0)?))),
    },
    HelperDef {
        name: private!("codeFn.orUnclosedAt"),
        lean: "Lean/DocString/Parser.lean:1174-1182",
        build: |a| {
            Ok(fn_value(inline::or_unclosed_at(
                raw_pos(a, 0)?,
                raw_pos(a, 1)?,
                a.nat_arg(2)?,
                a.p(3)?,
            )))
        },
    },
    HelperDef {
        name: private!("codeFn.contentAndCloser"),
        lean: "Lean/DocString/Parser.lean:1183-1200",
        build: |a| {
            Ok(fn_value(inline::content_and_closer(
                &InlineCtxt::from_value(a.get(0)?)?,
                raw_pos(a, 1)?,
                raw_pos(a, 2)?,
            )))
        },
    },
    HelperDef {
        name: private!("codeFn.codeLine"),
        lean: "Lean/DocString/Parser.lean:1207-1220",
        build: |a| {
            Ok(fn_value(inline::code_line(
                &InlineCtxt::from_value(a.get(0)?)?,
                a.nat_arg(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("codeFn.codeContentsFn"),
        lean: "Lean/DocString/Parser.lean:1221-1223",
        build: |a| Ok(fn_value(inline::code_contents_fn(a.nat_arg(0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.mathFn",
        lean: "Lean/DocString/Parser.lean:1225-1232",
        build: |a| Ok(fn_value(inline::math_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.argEndWs",
        lean: "Lean/DocString/Parser.lean:939",
        build: |_| Ok(parser_fn(args::arg_end_ws)),
    },
    HelperDef {
        name: "Lean.Doc.Parser.argFn",
        lean: "Lean/DocString/Parser.lean:948-993",
        build: |a| {
            Ok(fn_value(args::arg_fn(
                parser_or_skip(a, 0)?,
                closes_or_never(a, 1)?,
            )))
        },
    },
    HelperDef {
        name: private!("argFn.mkNamed"),
        lean: "Lean/DocString/Parser.lean:953",
        build: |a| Ok(fn_value(args::mk_named(a.offset(0)?))),
    },
    HelperDef {
        name: private!("argFn.mkNamedNoParen"),
        lean: "Lean/DocString/Parser.lean:954",
        build: |a| Ok(fn_value(args::mk_named_no_paren(a.offset(0)?))),
    },
    HelperDef {
        name: private!("argFn.mkAnon"),
        lean: "Lean/DocString/Parser.lean:955",
        build: |a| Ok(fn_value(args::mk_anon(a.offset(0)?))),
    },
    HelperDef {
        name: private!("argFn.mkIdent"),
        lean: "Lean/DocString/Parser.lean:956",
        build: |a| Ok(fn_value(args::mk_ident(a.offset(0)?))),
    },
    HelperDef {
        name: private!("argFn.flagName"),
        lean: "Lean/DocString/Parser.lean:965",
        build: |_| Ok(fn_value(args::flag_name())),
    },
    HelperDef {
        name: private!("argFn.noSpace"),
        lean: "Lean/DocString/Parser.lean:966-972",
        build: |_| Ok(parser_fn(args::no_space)),
    },
    HelperDef {
        name: private!("argFn.potentiallyNamed"),
        lean: "Lean/DocString/Parser.lean:973-977",
        build: |a| Ok(fn_value(args::potentially_named(a.p(0)?, a.offset(1)?))),
    },
    HelperDef {
        name: private!("argFn.recovering"),
        lean: "Lean/DocString/Parser.lean:981-982",
        build: |a| {
            Ok(fn_value(args::recovering(
                a.char_pred(0)?,
                a.offset(1)?,
                a.p(2)?,
            )))
        },
    },
    HelperDef {
        name: private!("argFn.withParens"),
        lean: "Lean/DocString/Parser.lean:983-993",
        build: |a| {
            Ok(fn_value(args::with_parens(
                a.p(0)?,
                a.char_pred(1)?,
                a.offset(2)?,
            )))
        },
    },
    HelperDef {
        name: private!("guardSameLine"),
        lean: "Lean/DocString/Parser.lean:997-998",
        build: |_| Ok(parser_fn(args::guard_same_line)),
    },
    HelperDef {
        name: private!("nameArgWhitespace"),
        lean: "Lean/DocString/Parser.lean:1005-1008",
        build: |_| Ok(parser_fn(args::name_arg_whitespace)),
    },
    HelperDef {
        name: "Lean.Doc.Parser.argsFn",
        lean: "Lean/DocString/Parser.lean:1019-1022",
        build: |a| {
            Ok(fn_value(args::args_fn(
                parser_or_arg_end_ws(a, 0)?,
                closes_or_never(a, 1)?,
            )))
        },
    },
    HelperDef {
        name: private!("refNameFn"),
        lean: "Lean/DocString/Parser.lean:1028-1029",
        build: |a| Ok(fn_value(args::ref_name_fn(a.s(0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.nameAndArgsFn",
        lean: "Lean/DocString/Parser.lean:1043-1049",
        build: |a| {
            Ok(fn_value(args::name_and_args_fn(
                parser_or_arg_end_ws(a, 0)?,
                closes_or_never(a, 1)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.linkFn",
        lean: "Lean/DocString/Parser.lean:1241-1246",
        build: |a| Ok(fn_value(links::link_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.footnoteFn",
        lean: "Lean/DocString/Parser.lean:1249-1254",
        build: |a| Ok(fn_value(links::footnote_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: private!("linkTargetFn"),
        lean: "Lean/DocString/Parser.lean:1256-1276",
        build: |a| Ok(fn_value(links::link_target_fn(parser_or_skip(a, 0)?))),
    },
    HelperDef {
        name: private!("linkTargetFn.notUrlEnd"),
        lean: "Lean/DocString/Parser.lean:1265",
        build: |_| Ok(fn_value(links::not_url_end())),
    },
    HelperDef {
        name: private!("linkTargetFn.notRefEnd"),
        lean: "Lean/DocString/Parser.lean:1266",
        build: |_| Ok(fn_value(links::not_ref_end())),
    },
    HelperDef {
        name: "Lean.Doc.Parser.imageFn",
        lean: "Lean/DocString/Parser.lean:1279-1286",
        build: |a| Ok(fn_value(links::image_fn(parser_or_skip(a, 0)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.roleFn",
        lean: "Lean/DocString/Parser.lean:1290-1324",
        build: |a| Ok(fn_value(links::role_fn(&inline_ctxt_or_default(a, 0)?))),
    },
    HelperDef {
        name: private!("roleFn.nameAndArgsThenContent"),
        lean: "Lean/DocString/Parser.lean:1297-1300",
        build: |a| {
            Ok(fn_value(links::role_name_and_args_then_content(
                &InlineCtxt::from_value(a.get(0)?)?,
                a.offset(1)?,
            )))
        },
    },
    HelperDef {
        name: private!("roleFn.closingBraceOnLine"),
        lean: "Lean/DocString/Parser.lean:1302-1303",
        build: |_| Ok(fn_value(links::role_closing_brace_on_line())),
    },
    HelperDef {
        name: private!("roleFn.nameAndArgs"),
        lean: "Lean/DocString/Parser.lean:1304-1313",
        build: |a| Ok(fn_value(links::role_name_and_args(a.offset(0)?))),
    },
    HelperDef {
        name: private!("roleFn.bracketed"),
        lean: "Lean/DocString/Parser.lean:1315-1318",
        build: |a| {
            Ok(fn_value(links::role_bracketed(&InlineCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("roleFn.nonBracketed"),
        lean: "Lean/DocString/Parser.lean:1319-1322",
        build: |a| {
            Ok(fn_value(links::role_non_bracketed(
                &InlineCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("roleFn.noContent"),
        lean: "Lean/DocString/Parser.lean:1323-1324",
        build: |_| Ok(parser_fn(links::role_no_content)),
    },
    // ----- step V4 (`Lean/DocString/Parser.lean:1653-1660`, `:1681-1930`) -----
    HelperDef {
        name: private!("skipUntilDedent"),
        lean: "Lean/DocString/Parser.lean:1653-1655",
        build: |a| Ok(fn_value(blocks::skip_until_dedent(a.nat_arg(0)?))),
    },
    HelperDef {
        name: private!("recoverUnindent"),
        lean: "Lean/DocString/Parser.lean:1657-1660",
        build: |a| {
            Ok(fn_value(blocks::recover_unindent(
                a.nat_arg(0)?,
                a.p(1)?,
                parser_or_skip(a, 2)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.listItemFn",
        lean: "Lean/DocString/Parser.lean:1686-1693",
        build: |a| {
            Ok(fn_value(blocks::list_item_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
                list_style(a.get(1)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("listItemFn.marker"),
        lean: "Lean/DocString/Parser.lean:1695-1700",
        build: |a| Ok(fn_value(blocks::list_item_marker(list_style(a.get(0)?)?))),
    },
    HelperDef {
        name: "Lean.Doc.Parser.descItemFn",
        lean: "Lean/DocString/Parser.lean:1702-1712",
        build: |a| {
            Ok(fn_value(blocks::desc_item_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("descItemFn.colon"),
        lean: "Lean/DocString/Parser.lean:1714-1716",
        build: |_| Ok(fn_value(blocks::desc_item_colon())),
    },
    HelperDef {
        name: "Lean.Doc.Parser.blockquoteFn",
        lean: "Lean/DocString/Parser.lean:1718-1723",
        build: |a| {
            Ok(fn_value(blocks::blockquote_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.unorderedListFn",
        lean: "Lean/DocString/Parser.lean:1726-1729",
        build: |a| {
            Ok(fn_value(blocks::unordered_list_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.orderedListFn",
        lean: "Lean/DocString/Parser.lean:1732-1735",
        build: |a| {
            Ok(fn_value(blocks::ordered_list_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.definitionListFn",
        lean: "Lean/DocString/Parser.lean:1738-1742",
        build: |a| {
            Ok(fn_value(blocks::definition_list_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.codeBlockFn",
        lean: "Lean/DocString/Parser.lean:1817-1832",
        build: |a| {
            Ok(fn_value(code_directive::code_block_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("codeBlockFn.blankCodeLine"),
        lean: "Lean/DocString/Parser.lean:1840-1842",
        build: |a| Ok(fn_value(code_directive::blank_code_line(a.offset(0)?))),
    },
    HelperDef {
        name: private!("codeBlockFn.codeFrom"),
        lean: "Lean/DocString/Parser.lean:1844-1851",
        build: |a| {
            Ok(fn_value(code_directive::code_from(
                &BlockCtxt::from_value(a.get(0)?)?,
                a.offset(1)?,
                a.offset(2)?,
            )))
        },
    },
    HelperDef {
        name: private!("codeBlockFn.closeFence"),
        lean: "Lean/DocString/Parser.lean:1853-1863",
        build: |a| {
            Ok(fn_value(code_directive::close_fence(
                &BlockCtxt::from_value(a.get(0)?)?,
                raw_pos(a, 1)?,
                a.s(2)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.directiveFn",
        lean: "Lean/DocString/Parser.lean:1865-1886",
        build: |a| {
            Ok(fn_value(code_directive::directive_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("directiveFn.guardOpenerSize"),
        lean: "Lean/DocString/Parser.lean:1916-1919",
        build: |a| {
            Ok(fn_value(code_directive::guard_opener_size(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("directiveFn.closeDelimiter"),
        lean: "Lean/DocString/Parser.lean:1921-1928",
        build: |a| {
            Ok(fn_value(code_directive::close_delimiter(
                &BlockCtxt::from_value(a.get(0)?)?,
                raw_pos(a, 1)?,
                a.s(2)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.blockCommandFn",
        lean: "Lean/DocString/Parser.lean:1932-1945",
        build: |a| {
            Ok(fn_value(commands::block_command_fn(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("blockCommandFn.intro"),
        lean: "Lean/DocString/Parser.lean:1947-1952",
        build: |a| {
            Ok(fn_value(commands::block_command_intro(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.linkRefFn",
        lean: "Lean/DocString/Parser.lean:1954-1965",
        build: |a| {
            Ok(fn_value(commands::link_ref_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: private!("linkRefFn.atLineStart"),
        lean: "Lean/DocString/Parser.lean:1967-1974",
        build: |a| {
            Ok(fn_value(commands::link_ref_at_line_start(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("linkRefFn.definitionShape"),
        lean: "Lean/DocString/Parser.lean:1984-1985",
        build: |a| {
            Ok(fn_value(commands::link_ref_definition_shape(
                &BlockCtxt::from_value(a.get(0)?)?,
            )))
        },
    },
    HelperDef {
        name: private!("linkRefFn.bracketedName"),
        lean: "Lean/DocString/Parser.lean:1991-2007",
        build: |_| Ok(parser_fn(commands::bracketed_name)),
    },
    HelperDef {
        name: private!("linkRefFn.urlFn"),
        lean: "Lean/DocString/Parser.lean:2013-2023",
        build: |_| Ok(parser_fn(commands::url_fn)),
    },
    HelperDef {
        name: "Lean.Doc.Parser.footnoteRefFn",
        lean: "Lean/DocString/Parser.lean:2028-2038",
        build: |a| {
            Ok(fn_value(commands::footnote_ref_fn(&BlockCtxt::from_value(
                a.get(0)?,
            )?)))
        },
    },
    HelperDef {
        name: "Lean.Doc.Parser.metadataBlockFn",
        lean: "Lean/DocString/Parser.lean:1567-1576",
        build: |a| {
            Ok(fn_value(commands::metadata_block_fn(
                &block_ctxt_or_default(a, 0)?,
            )))
        },
    },
    HelperDef {
        name: private!("metadataBlockFn.atLineStart"),
        lean: "Lean/DocString/Parser.lean:1578-1583",
        build: |a| {
            Ok(fn_value(commands::metadata_at_line_start(
                &block_ctxt_or_default(a, 0)?,
            )))
        },
    },
    HelperDef {
        name: private!("metadataBlockFn.opener"),
        lean: "Lean/DocString/Parser.lean:1585-1589",
        build: |a| {
            Ok(fn_value(commands::metadata_opener(&block_ctxt_or_default(
                a, 0,
            )?)))
        },
    },
    HelperDef {
        name: private!("metadataBlockFn.atBaseColumn"),
        lean: "Lean/DocString/Parser.lean:1590-1592",
        build: |a| {
            Ok(fn_value(commands::metadata_at_base_column(
                &block_ctxt_or_default(a, 0)?,
            )))
        },
    },
    HelperDef {
        name: private!("metadataBlockFn.closer"),
        lean: "Lean/DocString/Parser.lean:1593-1594",
        build: |a| {
            Ok(fn_value(commands::metadata_closer(&block_ctxt_or_default(
                a, 0,
            )?)))
        },
    },
];
