//! **Block commands, link and footnote reference definitions, metadata blocks and
//! `withPercents`** (W10 step V5 of track T-verso): `blockCommandFn`, `linkRefFn`,
//! `footnoteRefFn` (`Lean/DocString/Parser.lean:1932-2038`), `metadataBlockFn`
//! (`:1567-1594`) and `withPercents` (`:1392-1393`) with `metadataContents` (`:1388-1390`, a
//! `def` of the toolchain evaluated from its grammar record, decision N4.2 point 4), each the port
//! of the Lean declaration it names, with every local function of its `where` block.
//!
//! These were the last four stubs of the stub rule (decision N6.3); with them the native
//! `Lean.Parser.Command.versoCommentBody` is `Ported`.

use super::args::{arg_end_ws_fn, name_and_args_fn, name_arg_whitespace, ref_name_fn};
use super::contexts::{block_trailing_ws, BlockCtxt, InlineCtxt};
use super::doc_start::{at_bol, bol, bol_then};
use super::helpers::{
    as_token_fn, atomic_fn_prime, eat_spaces, ignore_fn, skip_fn, with_trailing, FAMILY,
};
use super::markers::{block_opener_fn, line_end, str_fn};
use super::paragraph::text_line_fn;
use super::position::{check_indent_ge, current_column};
use super::recovery::{close_ref_name_with, recover_line_at_err_pos};
use crate::engine::choice::{not_followed_by_fn, orelse_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::engine::tokens::eoi_fn;
use crate::engine::toolchain::{toolchain_fn, ToolchainApp};
use crate::name::Name;
use crate::native::faults;
use crate::parser::{
    adapt_uncacheable_context_fn, ParserContext, ParserContextCore, ParserError, ParserFn,
    ParserState,
};
use crate::syntax::Syntax;
use crate::token::basic::ch_fn;
use std::sync::Arc;

/// Planted fault: [`with_percents`] runs its parser without `%%%` in the token table.
pub const FAULT_PERCENTS_NO_TOKEN: &str = "percents-no-token";
/// Planted fault: [`block_command_fn`] keeps the position of the error (no `restorePosOnErr`).
pub const FAULT_COMMAND_NO_RESTORE: &str = "command-no-restore";
/// Planted fault: [`bracketed_name`] accepts a `^` after the bracket.
pub const FAULT_BRACKETED_CARET_OK: &str = "bracketed-caret-ok";
/// Planted fault: [`url_fn`] keeps the spaces at the end of the line in the token.
pub const FAULT_URL_KEEPS_SPACES: &str = "url-keeps-spaces";
/// Planted fault: [`link_ref_at_line_start`] succeeds where the definition is misplaced.
pub const FAULT_LINK_REF_MISPLACED_OK: &str = "link-ref-misplaced-ok";
/// Planted fault: [`footnote_ref_fn`] drops `notFollowedByFn blockOpenerFn`.
pub const FAULT_FOOTNOTE_NO_OPENER_CHECK: &str = "footnote-no-opener-check";
/// Planted fault: [`metadata_at_base_column`] accepts any column.
pub const FAULT_META_ANY_COLUMN: &str = "meta-any-column";
/// Planted fault: [`metadata_closer`] has no `eoiFn` alternative after the closing `%%%`.
pub const FAULT_META_CLOSER_NO_EOI: &str = "meta-closer-no-eoi";
/// Planted fault: [`metadata_at_line_start`] succeeds where the opener is misplaced.
pub const FAULT_META_MISPLACED_OK: &str = "meta-misplaced-ok";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// `p₁ >> p₂ >> …`.
fn seq(ps: Vec<ParserFn>) -> ParserFn {
    let mut it = ps.into_iter().rev();
    let last = it.next().unwrap_or_else(|| Arc::new(skip_fn));
    it.fold(last, |acc, p| andthen_fn(p, acc))
}

/// `asTokenFn p` with Lean's default trailing parser `skipFn`.
fn as_token(p: ParserFn) -> ParserFn {
    as_token_fn(p, Arc::new(skip_fn))
}

/// `s.setError { unexpectedTk := s.stxStack.back, unexpected := msg }` (Lean's `ParserState`
/// field update: the expected list empty, nothing pushed).
fn set_unexpected_back(s: &mut ParserState, msg: &str) {
    let tk = s.stx_stack.back().cloned().unwrap_or(Syntax::Missing);
    s.set_error(ParserError {
        unexpected_tk: tk,
        unexpected: msg.to_owned(),
        expected: Vec::new(),
    });
}

// ----- `withPercents` and `metadataContents` (`Parser.lean:1388-1393`) -----

/// `withPercents p` (`Parser.lean:1392-1393`): `adaptUncacheableContextFn (fun c => {c with
/// tokens := c.tokens.insert "%%%" "%%%"}) p`. The parser cache is empty while `p` runs (Lean's
/// `withResetCacheFn`); the token cache is kept, as in Lean (risk R-5 of the design).
pub fn with_percents(p: ParserFn) -> ParserFn {
    adapt_uncacheable_context_fn(
        |core: &ParserContextCore| {
            let mut core = core.clone();
            if !fault(FAULT_PERCENTS_NO_TOKEN) {
                core.tokens.insert("%%%");
            }
            core
        },
        p,
    )
}

/// `metadataContents.fn` (`Parser.lean:1388-1390`, `structInstFields (sepByIndent
/// structInstField ", " (allowTrailingSep := true))`): the toolchain's `def` record evaluated by
/// the environment of the run (decision N4.2 point 4).
pub fn metadata_contents_fn() -> ParserFn {
    toolchain_fn(ToolchainApp::constant("Lean.Doc.Parser.metadataContents"))
}

// ----- `metadataBlockFn` (`Parser.lean:1567-1594`) -----

/// The message of `metadataBlockFn.misplacedMsg` (`Parser.lean:1584`).
pub const METADATA_MISPLACED_MSG: &str =
    "unexpected metadata block opener '%%%' (must be at start of line)";

/// `metadataBlockFn.atLineStart` (`Parser.lean:1578-1583`): at the beginning of a line nothing
/// happens; elsewhere `atomicFn' (eatSpaces >> strFn "%%%")` reads the opener and, when it is
/// there, the parse is committed to the message [`METADATA_MISPLACED_MSG`] with the opener as
/// the unexpected token.
pub fn metadata_at_line_start(ctxt: &BlockCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    let probe = atomic_fn_prime(andthen_fn(Arc::new(eat_spaces), str_fn("%%%")));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if at_bol(&ctxt, c, s) || fault(FAULT_META_MISPLACED_OK) {
            return;
        }
        probe(c, s);
        if s.has_error() {
            return;
        }
        set_unexpected_back(s, METADATA_MISPLACED_MSG);
    })
}

/// `metadataBlockFn.atBaseColumn` (`Parser.lean:1590-1592`): the contents begin at the base
/// column, or the error `metadata contents at column N` at the position.
pub fn metadata_at_base_column(ctxt: &BlockCtxt) -> ParserFn {
    let base = ctxt.base_column.clone();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if (current_column(c, s) == base.word() && !base.is_beyond_word())
            || fault(FAULT_META_ANY_COLUMN)
        {
            return;
        }
        let pos = s.pos;
        s.mk_error_at(&format!("metadata contents at column {base}"), pos, None);
    })
}

/// `metadataBlockFn.opener` (`Parser.lean:1585-1589`): `atomicFn' (bolThen ctxt (eatSpaces >>
/// strFn "%%%") "%%% (at line beginning)") >> withTrailing (eatSpaces >> ignoreFn (chFn
/// '\n') >> eatSpaces) >> atBaseColumn`.
pub fn metadata_opener(ctxt: &BlockCtxt) -> ParserFn {
    seq(vec![
        atomic_fn_prime(bol_then(
            ctxt,
            andthen_fn(Arc::new(eat_spaces), str_fn("%%%")),
            "%%% (at line beginning)",
        )),
        with_trailing(seq(vec![
            Arc::new(eat_spaces),
            ignore_fn(ch_fn('\n', false)),
            Arc::new(eat_spaces),
        ])),
        metadata_at_base_column(ctxt),
    ])
}

/// `metadataBlockFn.closer` (`Parser.lean:1593-1594`): `bolThen ctxt (strFn "%%%") "%%% (at line
/// beginning)" >> withTrailing (eatSpaces >> ignoreFn (chFn '\n' <|> eoiFn) >> blockTrailingWs
/// ctxt)`.
pub fn metadata_closer(ctxt: &BlockCtxt) -> ParserFn {
    let with_eoi = orelse_fn(ch_fn('\n', false), Arc::new(eoi_fn));
    let newline_only = ch_fn('\n', false);
    let line_end_or_eoi: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_META_CLOSER_NO_EOI) {
            newline_only(c, s);
        } else {
            with_eoi(c, s);
        }
    });
    seq(vec![
        bol_then(ctxt, str_fn("%%%"), "%%% (at line beginning)"),
        with_trailing(seq(vec![
            Arc::new(eat_spaces),
            ignore_fn(line_end_or_eoi),
            block_trailing_ws(ctxt),
        ])),
    ])
}

/// `metadataBlockFn ctxt` (`Parser.lean:1567-1576`): `nodeFn Block.metadata_block <|
/// atLineStart >> opener >> withPercents metadataContents.fn >> closer`.
pub fn metadata_block_fn(ctxt: &BlockCtxt) -> ParserFn {
    node_fn(
        kind("Block.metadata_block"),
        seq(vec![
            metadata_at_line_start(ctxt),
            metadata_opener(ctxt),
            with_percents(metadata_contents_fn()),
            metadata_closer(ctxt),
        ]),
    )
}

// ----- `blockCommandFn` (`Parser.lean:1932-1953`) -----

/// `blockCommandFn.intro` (`Parser.lean:1947-1952`): `atomicFn' (chFn '{') >> withTrailing
/// eatSpaces >> nameAndArgsFn (tail := argEndWs) (closes := (· == '}')) >> nameArgWhitespace >>
/// chFn '}' >> withTrailing (eatSpaces >> ignoreFn lineEnd >> blockTrailingWs ctxt)`.
pub fn block_command_intro(ctxt: &BlockCtxt) -> ParserFn {
    seq(vec![
        atomic_fn_prime(ch_fn('{', false)),
        with_trailing(Arc::new(eat_spaces)),
        name_and_args_fn(arg_end_ws_fn(), Arc::new(|ch| ch == '}')),
        Arc::new(name_arg_whitespace),
        ch_fn('}', false),
        with_trailing(seq(vec![
            Arc::new(eat_spaces),
            ignore_fn(Arc::new(line_end)),
            block_trailing_ws(ctxt),
        ])),
    ])
}

/// `blockCommandFn ctxt` (`Parser.lean:1932-1945`): runs `intro`; on an error
/// `restorePosOnErr` puts back the start position and the recovered errors of the start (the
/// stack and the error stay), otherwise `mkNode Block.command iniSz`.
pub fn block_command_fn(ctxt: &BlockCtxt) -> ParserFn {
    let intro = block_command_intro(ctxt);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stack_size();
        let ini_errs = s.recovered_errors.clone();
        intro(c, s);
        if s.has_error() {
            if !fault(FAULT_COMMAND_NO_RESTORE) {
                s.pos = ini_pos;
                s.recovered_errors = ini_errs;
            }
        } else {
            s.mk_node(kind("Block.command"), ini_sz);
        }
    })
}

// ----- `linkRefFn` (`Parser.lean:1954-2023`) -----

/// The message of `linkRefFn.misplacedMsg` (`Parser.lean:1975`).
pub const LINK_REF_MISPLACED_MSG: &str =
    "unexpected link reference definition (must be at start of line)";

/// `linkRefFn.bracketedName` (`Parser.lean:1991-2007`): succeeds where a bracketed name is
/// followed by a colon (no `^` after the bracket, no newline before the first `]`); otherwise
/// the error `link reference definition` at the position. Reads without moving.
pub fn bracketed_name(c: &ParserContext, s: &mut ParserState) {
    let ok = (|| {
        let mut i = s.pos;
        if c.input.at_end(i) || c.input.get(i) != '[' {
            return false;
        }
        i = c.input.next(i);
        if c.input.at_end(i) || (c.input.get(i) == '^' && !fault(FAULT_BRACKETED_CARET_OK)) {
            return false;
        }
        loop {
            if c.input.at_end(i) {
                return false;
            }
            let ch = c.input.get(i);
            if ch == '\n' {
                return false;
            } else if ch == ']' {
                let j = c.input.next(i);
                return !c.input.at_end(j) && c.input.get(j) == ':';
            }
            i = c.input.next(i);
        }
    })();
    if !ok {
        let pos = s.pos;
        s.mk_error_at("link reference definition", pos, None);
    }
}

/// `linkRefFn.atLineStart` (`Parser.lean:1967-1974`): at the beginning of a line nothing
/// happens; elsewhere, where `bracketedName` fails after the spaces (run on the state as it is,
/// whose result is dropped), the error `link reference definition` at the position; where it
/// succeeds, `eatSpaces >> chFn '['` reads the bracket and the parse is committed to the message
/// [`LINK_REF_MISPLACED_MSG`] with the bracket as the unexpected token.
pub fn link_ref_at_line_start(ctxt: &BlockCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if at_bol(&ctxt, c, s) || fault(FAULT_LINK_REF_MISPLACED_OK) {
            return;
        }
        // `(bracketedName ctx (eatSpaces ctx s)).hasError`: a value computed from `s`, which
        // itself is not changed (`eatSpaces` moves the position, `bracketedName` sets the error
        // and pushes `missing`): both undone here.
        let ini_pos = s.pos;
        let ini_sz = s.stack_size();
        let ini_err = s.error_msg.clone();
        eat_spaces(c, s);
        bracketed_name(c, s);
        let fails = s.has_error();
        s.stx_stack.shrink(ini_sz);
        s.pos = ini_pos;
        s.error_msg = ini_err;
        if fails {
            s.mk_error_at("link reference definition", ini_pos, None);
        } else {
            andthen_fn(Arc::new(eat_spaces), ch_fn('[', false))(c, s);
            set_unexpected_back(s, LINK_REF_MISPLACED_MSG);
        }
    })
}

/// `linkRefFn.definitionShape` (`Parser.lean:1984-1985`): `bol c >> bracketedName`.
pub fn link_ref_definition_shape(ctxt: &BlockCtxt) -> ParserFn {
    andthen_fn(bol(ctxt), Arc::new(bracketed_name))
}

/// `linkRefFn.urlFn` (`Parser.lean:2013-2023`): reads to the end of the line and stops after
/// its last character that is not a space (at the start when there is none).
pub fn url_fn(c: &ParserContext, s: &mut ParserState) {
    let mut stop = s.pos;
    let mut i = s.pos;
    loop {
        if c.input.at_end(i) {
            break;
        }
        let ch = c.input.get(i);
        if ch == '\n' {
            break;
        }
        i = c.input.next(i);
        if ch != ' ' || fault(FAULT_URL_KEEPS_SPACES) {
            stop = i;
        }
    }
    s.set_pos(stop);
}

/// `linkRefFn c` (`Parser.lean:1954-1965`): `nodeFn Block.link_ref <| atLineStart >> atomicFn'
/// (ignoreFn definitionShape) >> chFn '[' >> (recoverLineAtErrPos <| nodeFn versoRefKind
/// (asTokenFn (refNameFn "a reference name")) >> closeRefNameWith "]:" >> withTrailing
/// eatSpaces >> nodeFn versoLinkRefUrlKind (asTokenFn urlFn (eatSpaces >> ignoreFn lineEnd >>
/// blockTrailingWs c)))`.
pub fn link_ref_fn(ctxt: &BlockCtxt) -> ParserFn {
    let url_trailing = seq(vec![
        Arc::new(eat_spaces),
        ignore_fn(Arc::new(line_end)),
        block_trailing_ws(ctxt),
    ]);
    let body = seq(vec![
        node_fn(kind("versoRef"), as_token(ref_name_fn("a reference name"))),
        close_ref_name_with("]:"),
        with_trailing(Arc::new(eat_spaces)),
        node_fn(
            kind("versoLinkRefUrl"),
            as_token_fn(Arc::new(url_fn), url_trailing),
        ),
    ]);
    node_fn(
        kind("Block.link_ref"),
        seq(vec![
            link_ref_at_line_start(ctxt),
            atomic_fn_prime(ignore_fn(link_ref_definition_shape(ctxt))),
            ch_fn('[', false),
            recover_line_at_err_pos(body),
        ]),
    )
}

// ----- `footnoteRefFn` (`Parser.lean:2028-2038`) -----

/// `footnoteRefFn c` (`Parser.lean:2028-2038`): `nodeFn Block.footnote_ref <| atomicFn'
/// (ignoreFn (bol c) >> strFn "[^" >> nodeFn versoRefKind (asTokenFn (refNameFn "a footnote
/// name")) >> strFn "]:") >> withTrailing eatSpaces >> notFollowedByFn blockOpenerFn "block
/// opener" >> checkIndentGe "footnote text" >> textLineFn { baseColumn := c.baseColumn }
/// (recordTrailing := c.recordTrailing)`.
pub fn footnote_ref_fn(ctxt: &BlockCtxt) -> ParserFn {
    let opener = atomic_fn_prime(seq(vec![
        ignore_fn(bol(ctxt)),
        str_fn("[^"),
        node_fn(kind("versoRef"), as_token(ref_name_fn("a footnote name"))),
        str_fn("]:"),
    ]));
    let inline = InlineCtxt {
        base_column: ctxt.base_column.word(),
        ..InlineCtxt::default()
    };
    let no_opener = not_followed_by_fn(block_opener_fn(), "block opener");
    let opener_check: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if !fault(FAULT_FOOTNOTE_NO_OPENER_CHECK) {
            no_opener(c, s);
        }
    });
    node_fn(
        kind("Block.footnote_ref"),
        seq(vec![
            opener,
            with_trailing(Arc::new(eat_spaces)),
            opener_check,
            check_indent_ge("footnote text"),
            text_line_fn(&inline, ctxt.record_trailing),
        ]),
    )
}
