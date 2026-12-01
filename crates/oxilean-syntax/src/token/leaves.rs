//! The leaf parser functions built on the token function (`Lean/Parser/Basic.lean`): symbols,
//! non-reserved symbols, Unicode symbols, literals of one kind, identifiers, `identEq`, field
//! indices, bare hexadecimal numbers and the whitespace checks (rule E18).
//!
//! Each `…_fn` returns a [`ParserFn`]; each `…_no_antiquot` returns the [`Parser`] of Lean's
//! `…NoAntiquot` definition (function and information). The antiquotation wrappers
//! (`withAntiquot`, `mkAntiquot`) are parsers of the engine and are not here.

use super::basic::take_while_fn;
use super::classes::{is_digit, is_whitespace};
use super::literal::{hex_number_fn, mk_node_token};
use super::reader::{raw_ident_fn, token_fn};
use crate::name::Name;
use crate::parser::{Parser, ParserContext, ParserFn, ParserInfo, ParserState};
use crate::syntax::{kinds, BytePos, SourceInfo, Syntax, SyntaxNodeKind, SyntaxStack};
use std::sync::Arc;

/// `String.trimAscii`: without leading and trailing whitespace (`Char.isWhitespace`).
pub fn trim_ascii(sym: &str) -> &str {
    sym.trim_matches(is_whitespace)
}

/// `satisfySymbolFn p expected`: one token, accepted if it is an **atom** whose text satisfies
/// `p`. Otherwise the error has the token as unexpected token and `expected`, the token is
/// replaced by `missing` and the position goes back to where the token starts.
pub fn satisfy_symbol_fn(
    p: impl Fn(&str) -> bool + Send + Sync + 'static,
    expected: Vec<String>,
) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        token_fn(&expected, c, s);
        if s.has_error() {
            return;
        }
        if let Some(Syntax::Atom(atom)) = s.stx_stack.back() {
            if p(&atom.val) {
                return;
            }
        }
        s.mk_unexpected_token_errors(expected.clone(), ini_pos);
    })
}

/// `symbolFnAux sym errorMsg`: the atom `sym`.
pub fn symbol_fn_aux(sym: &str, error_msg: &str) -> ParserFn {
    let sym = sym.to_owned();
    satisfy_symbol_fn(move |text| text == sym, vec![error_msg.to_owned()])
}

/// `symbolFn sym`: the atom `sym`, expected `'sym'`.
pub fn symbol_fn(sym: &str) -> ParserFn {
    symbol_fn_aux(sym, &format!("'{sym}'"))
}

/// `symbolNoAntiquot sym`: [`symbol_fn`] of the trimmed symbol, with `symbolInfo`.
pub fn symbol_no_antiquot(sym: &str) -> Parser {
    let sym = trim_ascii(sym);
    Parser::new(ParserInfo::symbol(sym), symbol_fn(sym))
}

/// `nonReservedSymbolFnAux sym errorMsg`: the atom `sym`, or an identifier whose **source text**
/// is `sym`, which is then replaced by the atom `sym` (with the identifier's source
/// information).
pub fn non_reserved_symbol_fn_aux(sym: &str, error_msg: &str) -> ParserFn {
    let sym = sym.to_owned();
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        token_fn(std::slice::from_ref(&error_msg), c, s);
        if s.has_error() {
            return;
        }
        let replacement = match s.stx_stack.back() {
            Some(Syntax::Atom(atom)) if *atom.val == *sym => return,
            Some(Syntax::Ident(ident)) if *ident.raw_val == *sym => {
                Some(Syntax::atom(ident.info, &sym))
            }
            _ => None,
        };
        match replacement {
            Some(atom) => {
                s.pop_syntax();
                s.push_syntax(atom);
            }
            None => s.mk_unexpected_token_error(&error_msg, BytePos::ZERO),
        }
    })
}

/// `nonReservedSymbolFn sym`: [`non_reserved_symbol_fn_aux`] with expected `'sym'`.
pub fn non_reserved_symbol_fn(sym: &str) -> ParserFn {
    non_reserved_symbol_fn_aux(sym, &format!("'{sym}'"))
}

/// `nonReservedSymbolNoAntiquot sym includeIdent`.
pub fn non_reserved_symbol_no_antiquot(sym: &str, include_ident: bool) -> Parser {
    let sym = trim_ascii(sym);
    Parser::new(
        ParserInfo::non_reserved_symbol(sym, include_ident),
        non_reserved_symbol_fn(sym),
    )
}

/// `unicodeSymbolFnAux sym asciiSym expected`: the atom `sym` or the atom `ascii_sym` (the atom
/// keeps the spelling that was read).
pub fn unicode_symbol_fn_aux(sym: &str, ascii_sym: &str, expected: Vec<String>) -> ParserFn {
    let (sym, ascii_sym) = (sym.to_owned(), ascii_sym.to_owned());
    satisfy_symbol_fn(move |text| text == sym || text == ascii_sym, expected)
}

/// `unicodeSymbolFn sym asciiSym`: expected `'sym', 'asciiSym'` (one item).
pub fn unicode_symbol_fn(sym: &str, ascii_sym: &str) -> ParserFn {
    unicode_symbol_fn_aux(sym, ascii_sym, vec![format!("'{sym}', '{ascii_sym}'")])
}

/// `unicodeSymbolNoAntiquot sym asciiSym preserveForPP` (`preserveForPP` does not change
/// parsing).
pub fn unicode_symbol_no_antiquot(sym: &str, ascii_sym: &str) -> Parser {
    let (sym, ascii_sym) = (trim_ascii(sym), trim_ascii(ascii_sym));
    Parser::new(
        ParserInfo::unicode_symbol(sym, ascii_sym),
        unicode_symbol_fn(sym, ascii_sym),
    )
}

/// `expectTokenFn k desc`: one token, which must be of kind `kind` (an identifier for
/// `` `ident ``, a literal node of that kind otherwise); `desc` is the expected item.
pub fn expect_token_fn(kind: &SyntaxNodeKind, desc: &str, c: &ParserContext, s: &mut ParserState) {
    let expected = [desc.to_owned()];
    token_fn(&expected, c, s);
    if s.has_error() {
        return;
    }
    let of_kind = s.stx_stack.back().is_some_and(|stx| stx.is_of_kind(kind));
    if !of_kind {
        s.mk_unexpected_token_error(desc, BytePos::ZERO);
    }
}

/// `numLitFn`.
pub fn num_lit_fn(c: &ParserContext, s: &mut ParserState) {
    expect_token_fn(kinds::num_lit(), "numeral", c, s);
}

/// `scientificLitFn`.
pub fn scientific_lit_fn(c: &ParserContext, s: &mut ParserState) {
    expect_token_fn(kinds::scientific_lit(), "scientific number", c, s);
}

/// `strLitFn`.
pub fn str_lit_fn(c: &ParserContext, s: &mut ParserState) {
    expect_token_fn(kinds::str_lit(), "string literal", c, s);
}

/// `charLitFn`.
pub fn char_lit_fn(c: &ParserContext, s: &mut ParserState) {
    expect_token_fn(kinds::char_lit(), "character literal", c, s);
}

/// `nameLitFn`.
pub fn name_lit_fn(c: &ParserContext, s: &mut ParserState) {
    expect_token_fn(kinds::name_lit(), "Name literal", c, s);
}

/// `hexnumFn`: hexadecimal digits without `0x`, as a node `hexnum` (not a literal; not via the
/// token function, so not cached).
pub fn hexnum_fn(c: &ParserContext, s: &mut ParserState) {
    let start = s.pos;
    hex_number_fn(start, true, kinds::hexnum(), c, s);
}

/// `identFn`: an identifier. When the context forbids tokens, an identifier whose **source
/// text** is one of them fails with `forbidden token` at its start, the stack restored (rule E3).
pub fn ident_fn(c: &ParserContext, s: &mut ParserState) {
    if c.cacheable.forbidden_tks.is_empty() {
        expect_token_fn(kinds::ident(), "identifier", c, s);
        return;
    }
    let ini_sz = s.stack_size();
    let ini_pos = s.pos;
    expect_token_fn(kinds::ident(), "identifier", c, s);
    if s.has_error() {
        return;
    }
    let forbidden = match s.stx_stack.back() {
        Some(Syntax::Ident(ident)) => c
            .cacheable
            .forbidden_tks
            .iter()
            .any(|tk| **tk == *ident.raw_val),
        _ => false,
    };
    if forbidden {
        s.mk_error_at("forbidden token", ini_pos, Some(ini_sz));
    }
}

/// `identEqFn id`: an identifier whose **name** is `id` (`identifier 'id'` expected for another
/// identifier, `identifier` for anything else). The forbidden tokens are not checked.
pub fn ident_eq_fn(id: Name) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        token_fn(&["identifier".to_owned()], c, s);
        if s.has_error() {
            return;
        }
        let msg = match s.stx_stack.back() {
            Some(Syntax::Ident(ident)) if ident.val == id => return,
            Some(Syntax::Ident(_)) => format!("identifier '{id}'"),
            _ => "identifier".to_owned(),
        };
        s.mk_unexpected_token_error(&msg, BytePos::ZERO);
    })
}

/// `fieldIdxFn`: a field index `1`, `2`, … (a digit run not starting with `0`) as a node
/// `fieldIdx`; `field index` expected otherwise. Not via the token function.
pub fn field_idx_fn(c: &ParserContext, s: &mut ParserState) {
    let ini_stack_sz = s.stack_size();
    let ini_pos = s.pos;
    let curr = c.input.get(ini_pos);
    if is_digit(curr) && curr != '0' {
        take_while_fn(is_digit, c, s);
        mk_node_token(kinds::field_idx(), ini_pos, true, c, s);
    } else {
        s.mk_error_at("field index", ini_pos, Some(ini_stack_sz));
    }
}

/// `identNoAntiquot`.
pub fn ident_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("ident"), Arc::new(ident_fn))
}

/// `rawIdentNoAntiquot`: [`raw_ident_fn`] with the default information.
pub fn raw_ident_no_antiquot() -> Parser {
    Parser::from_fn(|c, s| raw_ident_fn(true, c, s))
}

/// `identEq id`.
pub fn ident_eq(id: Name) -> Parser {
    Parser::new(ParserInfo::atomic("ident"), ident_eq_fn(id))
}

/// `numLitNoAntiquot`.
pub fn num_lit_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("num"), Arc::new(num_lit_fn))
}

/// `hexnumNoAntiquot`.
pub fn hexnum_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("hexnum"), Arc::new(hexnum_fn))
}

/// `scientificLitNoAntiquot`.
pub fn scientific_lit_no_antiquot() -> Parser {
    Parser::new(
        ParserInfo::atomic("scientific"),
        Arc::new(scientific_lit_fn),
    )
}

/// `strLitNoAntiquot`.
pub fn str_lit_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("str"), Arc::new(str_lit_fn))
}

/// `charLitNoAntiquot`.
pub fn char_lit_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("char"), Arc::new(char_lit_fn))
}

/// `nameLitNoAntiquot`.
pub fn name_lit_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("name"), Arc::new(name_lit_fn))
}

/// The function of `fieldIdx` without its antiquotation (`{ fn := fieldIdxFn, info :=
/// mkAtomicInfo "fieldIdx" }`).
pub fn field_idx_no_antiquot() -> Parser {
    Parser::new(ParserInfo::atomic("fieldIdx"), Arc::new(field_idx_fn))
}

/// The private `pickNonNone`: the last accessible element of the stack that is not "none"
/// ([`Syntax::is_none`]), or `missing`.
fn pick_non_none(stack: &SyntaxStack) -> Syntax {
    stack
        .as_slice()
        .iter()
        .rev()
        .find(|stx| !stx.is_none())
        .cloned()
        .unwrap_or_default()
}

/// `checkTailWs prev`: the last token of `prev` has original information with non-empty
/// trailing whitespace.
pub fn check_tail_ws(prev: &Syntax) -> bool {
    match prev.get_tail_info() {
        SourceInfo::Original { trailing, .. } => trailing.stop > trailing.start,
        _ => false,
    }
}

/// `checkTailNoWs prev`: the last token of `prev` has original information with empty trailing
/// whitespace.
pub fn check_tail_no_ws(prev: &Syntax) -> bool {
    match prev.get_tail_info() {
        SourceInfo::Original { trailing, .. } => trailing.stop == trailing.start,
        _ => false,
    }
}

/// `checkTailLinebreak prev`: the trailing whitespace of the last token of `prev` contains a line
/// feed (also inside a comment). `source` is the text the positions refer to; the part of the
/// span past its end (Lean reads `'A'` there) contains none.
pub fn check_tail_linebreak(prev: &Syntax, source: &str) -> bool {
    match prev.get_tail_info() {
        SourceInfo::Original { trailing, .. } => {
            let stop = trailing.stop.byte_idx().min(source.len());
            source
                .as_bytes()
                .get(trailing.start.byte_idx()..stop)
                .is_some_and(|bytes| bytes.contains(&b'\n'))
        }
        _ => false,
    }
}

/// `checkWsBeforeFn errorMsg` (`ws`): the last non-none element of the stack ends with
/// whitespace; otherwise `errorMsg` expected.
pub fn check_ws_before_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if !check_tail_ws(&pick_non_none(&s.stx_stack)) {
            s.mk_error(&error_msg);
        }
    })
}

/// `checkNoWsBeforeFn errorMsg` (`noWs`): the last non-none element of the stack ends without
/// whitespace; otherwise `errorMsg` expected.
pub fn check_no_ws_before_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if !check_tail_no_ws(&pick_non_none(&s.stx_stack)) {
            s.mk_error(&error_msg);
        }
    })
}

/// `checkLinebreakBeforeFn errorMsg` (`linebreak`): the **top** of the stack (an empty node
/// included) ends with whitespace that contains a line feed; otherwise `errorMsg` expected.
pub fn check_linebreak_before_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let prev = s.stx_stack.back().cloned().unwrap_or_default();
        if !check_tail_linebreak(&prev, c.input.input_string()) {
            s.mk_error(&error_msg);
        }
    })
}

/// `checkWsBefore errorMsg` (default `space before`).
pub fn check_ws_before(error_msg: &str) -> Parser {
    Parser::new(ParserInfo::epsilon(), check_ws_before_fn(error_msg))
}

/// `checkNoWsBefore errorMsg` (default `no space before`).
pub fn check_no_ws_before(error_msg: &str) -> Parser {
    Parser::new(ParserInfo::epsilon(), check_no_ws_before_fn(error_msg))
}

/// `checkLinebreakBefore errorMsg` (default `line break`).
pub fn check_linebreak_before(error_msg: &str) -> Parser {
    Parser::new(ParserInfo::epsilon(), check_linebreak_before_fn(error_msg))
}
