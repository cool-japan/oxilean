//! **Arguments of roles, directives, commands and code blocks in the Verso parser** (W10 step
//! V3b of track T-verso): `argEndWs`, `argFn` with its local functions (`mkNamed`,
//! `mkNamedNoParen`, `mkAnon`, `mkIdent`, `flag`, `flagName`, `noSpace`, `potentiallyNamed`,
//! `recovering`, `withParens`), `guardSameLine`, `nameArgWhitespace`, `argsFn`, `refNameFn` and
//! `nameAndArgsFn` (`Lean/DocString/Parser.lean:939-1049`), each the port of the Lean
//! declaration it names.
//!
//! Every stack size Lean reads when the parser runs (`withCurrentStackSize`, `let base :=
//! s.stxStack.size`) is read here when the parser runs too.

use super::helpers::{
    as_token_fn, at_new_line, atomic_fn_prime, eat_spaces, expected_fn, skip_fn, with_trailing,
    ws_fallback, FAMILY,
};
use super::lines::val_fn;
use super::markers::str_fn;
use super::position::with_current_stack_size;
use super::recovery::{
    recover_arg_at_err_pos, recover_eol_at_err_pos, recover_non_space_at_err_pos,
    recover_ws_at_err_pos,
};
use crate::engine::choice::orelse_fn;
use crate::engine::repetition::{many1_fn, sep_by_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::token::basic::satisfy_fn;
use crate::token::raw_ident_fn;
use std::sync::Arc;

/// A character predicate shared by the closures of this module (`closes` of Lean).
pub type Closes = Arc<dyn Fn(char) -> bool + Send + Sync>;

/// Planted fault: `argFn.noSpace` accepts a space after the sign.
pub const FAULT_NO_SPACE_ACCEPTS_SPACE: &str = "no-space-accepts-space";
/// Planted fault: `argFn.withParens` does not stop its recovery at `)`.
pub const FAULT_PARENS_IGNORE_CLOSE_PAREN: &str = "parens-ignore-close-paren";
/// Planted fault: `guardSameLine` never fails.
pub const FAULT_GUARD_SAME_LINE_OFF: &str = "guard-same-line-off";
/// Planted fault: `argsFn` with `allowTrailingSep := false` (spaces after the last argument
/// then require one more argument).
pub const FAULT_ARGS_NO_TRAILING_SEP: &str = "args-no-trailing-sep";
/// Planted fault: `refNameFn` accepts a tab.
pub const FAULT_REF_NAME_TAB: &str = "ref-name-tab";
/// Planted fault: `argFn.potentiallyNamed` eats all whitespace before `:=` (tabs and newlines).
pub const FAULT_NAMED_EATS_ANY_WS: &str = "named-eats-any-ws";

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

/// `rawIdentFn (includeWhitespace := false)` as a parser function.
fn raw_ident() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| raw_ident_fn(false, c, s))
}

/// `argEndWs` (`Parser.lean:939`): `eatSpaces`, the whitespace after an argument.
pub fn arg_end_ws(c: &ParserContext, s: &mut ParserState) {
    eat_spaces(c, s);
}

/// `argEndWs` as a parser function value.
pub fn arg_end_ws_fn() -> ParserFn {
    Arc::new(arg_end_ws)
}

/// `argFn.mkNamed iniSz` (`Parser.lean:953`): `s.mkNode Arg.named iniSz`.
pub fn mk_named(ini_sz: usize) -> ParserFn {
    mk_node_at("Arg.named", ini_sz)
}

/// `argFn.mkNamedNoParen iniSz` (`Parser.lean:954`): `s.mkNode Arg.named_no_paren iniSz`.
pub fn mk_named_no_paren(ini_sz: usize) -> ParserFn {
    mk_node_at("Arg.named_no_paren", ini_sz)
}

/// `argFn.mkAnon iniSz` (`Parser.lean:955`): `s.mkNode Arg.anon iniSz`.
pub fn mk_anon(ini_sz: usize) -> ParserFn {
    mk_node_at("Arg.anon", ini_sz)
}

/// `argFn.mkIdent iniSz` (`Parser.lean:956`): `s.mkNode ArgVal.ident iniSz`.
pub fn mk_ident(ini_sz: usize) -> ParserFn {
    mk_node_at("ArgVal.ident", ini_sz)
}

fn mk_node_at(short: &'static str, ini_sz: usize) -> ParserFn {
    let k = kind(short);
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| s.mk_node(k.clone(), ini_sz))
}

/// `argFn.noSpace` (`Parser.lean:966-972`): at a space `s.mkError "no space before"`;
/// otherwise (also at the end) the state unchanged.
pub fn no_space(c: &ParserContext, s: &mut ParserState) {
    if c.input.at_end(s.pos) {
        return;
    }
    if c.input.get(s.pos) == ' ' && !fault(FAULT_NO_SPACE_ACCEPTS_SPACE) {
        s.mk_error("no space before");
    }
}

/// `argFn.flagName` (`Parser.lean:965`): `expectedFn "flag name" (rawIdentFn
/// (includeWhitespace := false))`.
pub fn flag_name() -> ParserFn {
    expected_fn("flag name", raw_ident())
}

/// `argFn.flag tail` (`Parser.lean:957-964`): `(nodeFn Arg.flag_on (asTokenFn (strFn "+") >>
/// recoverNonSpaceAtErrPos noSpace >> recoverWsAtErrPos flagName) <|> nodeFn Arg.flag_off (the
/// same with "-")) >> withTrailing tail`.
pub fn flag(tail: ParserFn) -> ParserFn {
    let one = |kind_name: &str, sign: &str| {
        node_fn(
            kind(kind_name),
            seq(vec![
                as_token(str_fn(sign)),
                recover_non_space_at_err_pos(Arc::new(no_space)),
                recover_ws_at_err_pos(flag_name()),
            ]),
        )
    };
    andthen_fn(
        orelse_fn(one("Arg.flag_on", "+"), one("Arg.flag_off", "-")),
        with_trailing(tail),
    )
}

/// The spaces before `:=` in `potentiallyNamed`: `eatSpaces` (the planted fault
/// [`FAULT_NAMED_EATS_ANY_WS`] takes every whitespace character).
fn spaces_before_assign() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_NAMED_EATS_ANY_WS) {
            crate::token::basic::take_while_fn(|ch| ch.is_whitespace(), c, s);
        } else {
            eat_spaces(c, s);
        }
    })
}

/// `argFn.potentiallyNamed tail iniSz` (`Parser.lean:973-977`): `atomicFn' (rawIdentFn
/// (includeWhitespace := false)) >> withTrailing eatSpaces >> ((atomicFn' (asTokenFn (strFn
/// ":=") eatSpaces) >> valFn (eatSpaces >> tail) >> mkNamedNoParen iniSz) <|> (mkIdent iniSz >>
/// mkAnon iniSz >> withTrailing tail))`.
pub fn potentially_named(tail: ParserFn, ini_sz: usize) -> ParserFn {
    let named = seq(vec![
        atomic_fn_prime(as_token_fn(str_fn(":="), Arc::new(eat_spaces))),
        val_fn(andthen_fn(Arc::new(eat_spaces), tail.clone())),
        mk_named_no_paren(ini_sz),
    ]);
    let anon = seq(vec![mk_ident(ini_sz), mk_anon(ini_sz), with_trailing(tail)]);
    seq(vec![
        atomic_fn_prime(raw_ident()),
        with_trailing(spaces_before_assign()),
        orelse_fn(named, anon),
    ])
}

/// `argFn.recovering closes iniSz p` (`Parser.lean:981-982`): `recoverArgAtErrPos closes p >>
/// wsFallback eatSpaces iniSz`.
pub fn recovering(closes: Closes, ini_sz: usize, p: ParserFn) -> ParserFn {
    andthen_fn(
        recover_arg_at_err_pos(move |ch| closes(ch), p),
        ws_fallback(Arc::new(eat_spaces), ini_sz),
    )
}

/// `argFn.withParens tail closes iniSz` (`Parser.lean:983-993`): with `inParens := fun c => c
/// == ')' || closes c`, `atomicFn' (asTokenFn (strFn "(") eatSpaces) >> recovering inParens
/// iniSz (expectedFn "argument name" (rawIdentFn (includeWhitespace := false))) >> recovering
/// inParens iniSz (asTokenFn (strFn ":=")) >> recovering inParens iniSz valFn >>
/// recoverEolAtErrPos (asTokenFn (strFn ")")) >> wsFallback (eatSpaces >> tail) iniSz >>
/// mkNamed iniSz`.
pub fn with_parens(tail: ParserFn, closes: Closes, ini_sz: usize) -> ParserFn {
    let in_parens: Closes = if fault(FAULT_PARENS_IGNORE_CLOSE_PAREN) {
        closes
    } else {
        Arc::new(move |ch| ch == ')' || closes(ch))
    };
    seq(vec![
        atomic_fn_prime(as_token_fn(str_fn("("), Arc::new(eat_spaces))),
        recovering(
            in_parens.clone(),
            ini_sz,
            expected_fn("argument name", raw_ident()),
        ),
        recovering(in_parens.clone(), ini_sz, as_token(str_fn(":="))),
        recovering(in_parens, ini_sz, val_fn(Arc::new(skip_fn))),
        recover_eol_at_err_pos(as_token(str_fn(")"))),
        ws_fallback(andthen_fn(Arc::new(eat_spaces), tail), ini_sz),
        mk_named(ini_sz),
    ])
}

/// `argFn tail closes` (`Parser.lean:948-951`): `withCurrentStackSize fun iniSz => flag <|>
/// withParens iniSz <|> potentiallyNamed iniSz <|> (valFn tail >> mkAnon iniSz)`.
pub fn arg_fn(tail: ParserFn, closes: Closes) -> ParserFn {
    let flag_p = flag(tail.clone());
    with_current_stack_size(move |ini_sz| {
        orelse_fn(
            flag_p.clone(),
            orelse_fn(
                with_parens(tail.clone(), closes.clone(), ini_sz),
                orelse_fn(
                    potentially_named(tail.clone(), ini_sz),
                    andthen_fn(val_fn(tail.clone()), mk_anon(ini_sz)),
                ),
            ),
        )
    })
}

/// `guardSameLine` (`Parser.lean:997-998`): `if atNewLine c s then s.mkError "argument on the
/// same line" else s`.
pub fn guard_same_line(c: &ParserContext, s: &mut ParserState) {
    if at_new_line(c, s) && !fault(FAULT_GUARD_SAME_LINE_OFF) {
        s.mk_error("argument on the same line");
    }
}

/// `nameArgWhitespace` (`Parser.lean:1005-1008`): `if atNewLine c s then s else eatSpaces c s`.
pub fn name_arg_whitespace(c: &ParserContext, s: &mut ParserState) {
    if !at_new_line(c, s) {
        eat_spaces(c, s);
    }
}

/// `argsFn tail closes` (`Parser.lean:1019-1022`): with `base := s.stxStack.size` read when the
/// parser runs, `sepByFn true (guardSameLine >> argFn tail closes) (guardSameLine >> wsFallback
/// eatSpaces base)`.
pub fn args_fn(tail: ParserFn, closes: Closes) -> ParserFn {
    let arg = andthen_fn(Arc::new(guard_same_line), arg_fn(tail, closes));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stack_size();
        let sep = andthen_fn(
            Arc::new(guard_same_line),
            ws_fallback(Arc::new(eat_spaces), base),
        );
        let allow_trailing_sep = !fault(FAULT_ARGS_NO_TRAILING_SEP);
        sep_by_fn(allow_trailing_sep, arg.clone(), sep)(c, s);
    })
}

/// `refNameFn description` (`Parser.lean:1028-1029`): `expectedFn description (many1Fn
/// (satisfyFn isRefNameChar description))`.
pub fn ref_name_fn(description: &str) -> ParserFn {
    let msg = description.to_owned();
    let one: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let tab_ok = fault(FAULT_REF_NAME_TAB);
        satisfy_fn(
            |ch| super::helpers::is_ref_name_char(ch) || (tab_ok && ch == '\t'),
            &msg,
            c,
            s,
        );
    });
    expected_fn(description, many1_fn(one))
}

/// `nameAndArgsFn tail closes` (`Parser.lean:1043-1049`): with `base := s.stxStack.size` read
/// when the parser runs, `nameArgWhitespace >> guardSameLine >> expectedFn "identifier"
/// (rawIdentFn (includeWhitespace := false)) >> withTrailing tail >> wsFallback
/// nameArgWhitespace base >> argsFn (tail := tail) (closes := closes)`.
pub fn name_and_args_fn(tail: ParserFn, closes: Closes) -> ParserFn {
    let head = seq(vec![
        Arc::new(name_arg_whitespace),
        Arc::new(guard_same_line),
        expected_fn("identifier", raw_ident()),
        with_trailing(tail.clone()),
    ]);
    let args = args_fn(tail, closes);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stack_size();
        seq(vec![
            head.clone(),
            ws_fallback(Arc::new(name_arg_whitespace), base),
            args.clone(),
        ])(c, s);
    })
}
