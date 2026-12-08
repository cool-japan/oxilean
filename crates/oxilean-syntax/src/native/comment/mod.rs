//! **Plain documentation comments** (phase 3b; `Lean/Parser/Term.lean`: `docCommentOpen`,
//! `docCommentCloseFn`, `commentBodyFn`, `commentBody`; `Lean/DocString/Parser.lean`:
//! `ifVersoFn`, `ifVersoModuleDocsFn`, `withoutVersoSyntax`; rules E45 and V1). The family
//! `comment` of the registry ([`FAMILY`], [`crate::native::registry`]; moved there in W10 step
//! S0a1): the primitives `Command.commentBody`, `Command.docCommentOpen` and the hand-written
//! parsers `Doc.Parser.ifVerso`, `ifVersoModuleDocs`, `withoutVersoSyntax`, all ported.
//!
//! `docComment` is `docCommentOpen "/--" >> ifVerso versoCommentBody commentBody >> ppLine`
//! and `moduleDoc` the same with `"/-!"` and `ifVersoModuleDocs`. The selectors read the
//! options of the parser context; the Verso body (`versoCommentBody`) is phase 3e's and stays a
//! named gap there. The selectors are here, not with the Verso grammar, because a plain comment
//! cannot be parsed without them.

use super::faults;
use super::registry::{opaque, param, primitive, Family, FnArgs, InfoArgs, NativeDef, NativeFunc};
use crate::engine::sequence::node_fn;
use crate::env::context::{verso_module_name, verso_name};
use crate::grammar::combinators::default_info;
use crate::grammar::{CompileError, NativeParam, ParamKind};
use crate::name::Name;
use crate::parser::{
    adapt_uncacheable_context_fn, DataValue, ParserContext, ParserContextCore, ParserFn,
    ParserInfo, ParserState,
};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax};
use crate::token::classes::is_whitespace;
use crate::token::leaves::symbol_fn;
use crate::token::trivia::finish_comment_block;
use crate::token::whitespace;
use std::sync::Arc;

/// `String.Pos.Raw.prev` on the input: the start of the character before `pos` (0 at 0).
fn prev(c: &ParserContext, pos: BytePos) -> BytePos {
    let text = c.input.input_string();
    let mut i = pos.byte_idx().min(text.len());
    if i == 0 {
        return BytePos::ZERO;
    }
    i -= 1;
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    BytePos::new(i)
}

/// `takeWhileFn Char.isWhitespace`: advances over whitespace characters (space, tab, carriage
/// return, line feed) up to the end of the input.
fn take_whitespace(c: &ParserContext, s: &mut ParserState) {
    while !c.input.at_end(s.pos) && is_whitespace(c.input.get(s.pos)) {
        let next = c.input.next(s.pos);
        s.set_pos(next);
    }
}

/// `docCommentOpen sym`: the opening delimiter of a documentation comment (`symbolFn sym`).
/// The token reader counts a comment after the delimiter as trailing whitespace, but the text of
/// a documentation comment may start with a comment marker: when the trailing whitespace is not
/// all `Char.isWhitespace`, the delimiter's trailing part is cut to the whitespace characters
/// right after it, and parsing continues there.
pub fn doc_comment_open_fn(sym: &str) -> ParserFn {
    let sym_text = sym.to_owned();
    let symbol = symbol_fn(sym);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        symbol(c, s);
        if s.has_error() {
            return;
        }
        let Syntax::Atom(atom) = s.stack_back() else {
            return;
        };
        let SourceInfo::Original { trailing, .. } = atom.info else {
            return;
        };
        let trailing_text = c.input.extract(trailing.start, trailing.stop);
        if trailing_text.chars().all(is_whitespace) {
            return;
        }
        let stop_pos = start_pos.offset_by(sym_text.len());
        s.set_pos(stop_pos);
        take_whitespace(c, s);
        let info = SourceInfo::Original {
            leading: Span::empty_at(start_pos),
            pos: start_pos,
            trailing: c.input.substring(stop_pos, s.pos),
            end_pos: stop_pos,
        };
        s.pop_syntax();
        s.push_syntax(Syntax::atom(info, &sym_text));
    })
}

/// `docCommentCloseFn`: the closing `-/` at the current position (already matched by
/// `finishCommentBlock`) with the whitespace after it.
pub fn doc_comment_close_fn(c: &ParserContext, s: &mut ParserState) {
    let closer_pos = s.pos;
    let stop_pos = closer_pos.offset_by(2);
    s.set_pos(stop_pos);
    whitespace(c, s);
    let info = SourceInfo::Original {
        leading: Span::empty_at(closer_pos),
        pos: closer_pos,
        trailing: c.input.substring(stop_pos, s.pos),
        end_pos: stop_pos,
    };
    s.push_syntax(Syntax::atom(info, "-/"));
}

/// `commentBodyFn`: the text of a documentation comment up to its closing delimiter, as one
/// atom whose trailing whitespace is the spaces and line feeds before `-/`, then the closing
/// delimiter ([`doc_comment_close_fn`]). An unterminated comment fails with `missing`.
pub fn comment_body_fn(c: &ParserContext, s: &mut ParserState) {
    let start_pos = s.pos;
    finish_comment_block(true, 1, c, s);
    if s.has_error() {
        // The planted fault of gate G-ORC (`faults::MESSAGE_SWAPPED`; never without the unit
        // tests or `instrument-faults`): one message string swapped.
        if faults::active(faults::COMMENT, faults::MESSAGE_SWAPPED) {
            if let Some(error) = s.error_msg.as_mut() {
                if error.unexpected == "unterminated comment" {
                    error.unexpected =
                        "tabs are not allowed; please configure your editor to expand them".into();
                }
            }
        }
        return;
    }
    let closer_pos = prev(c, prev(c, s.pos));
    let mut text_end = closer_pos;
    while text_end > start_pos {
        let p = prev(c, text_end);
        let ch = c.input.get(p);
        if ch == ' ' || ch == '\n' {
            text_end = p;
        } else {
            break;
        }
    }
    let info = SourceInfo::Original {
        leading: Span::empty_at(start_pos),
        pos: start_pos,
        trailing: c.input.substring(text_end, closer_pos),
        end_pos: text_end,
    };
    let text = c.input.extract(start_pos, text_end).to_owned();
    s.push_syntax(Syntax::atom(info, &text));
    s.set_pos(closer_pos);
    doc_comment_close_fn(c, s);
}

/// `commentBody`: `node Lean.Parser.Command.commentBody { fn := commentBodyFn }`.
pub fn comment_body() -> ParserFn {
    node_fn(
        Name::dotted("Lean.Parser.Command.commentBody"),
        Arc::new(comment_body_fn),
    )
}

/// `ifVersoFn ifVerso ifNotVerso`: `if_verso` when the option `doc.verso` is `true`
/// (`Options.getBool`, default `false`), `if_not_verso` otherwise.
pub fn if_verso_fn(if_verso: ParserFn, if_not_verso: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.module.options.get_bool(verso_name(), false) {
            if_verso(c, s);
        } else {
            if_not_verso(c, s);
        }
    })
}

/// `ifVersoModuleDocsFn ifVerso ifNotVerso`: Verso when `doc.verso.module` is set and `true`,
/// or when it is not set and `doc.verso` is `true`.
pub fn if_verso_module_docs_fn(if_verso: ParserFn, if_not_verso: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let options = &c.module.options;
        let use_verso = if options.get(verso_module_name()).is_some() {
            options.get_bool(verso_module_name(), false)
        } else {
            options.get_bool(verso_name(), false)
        };
        if use_verso {
            if_verso(c, s);
        } else {
            if_not_verso(c, s);
        }
    })
}

/// `withoutVersoSyntax p`: `p` with the option `doc.verso` set to `false`
/// (`adaptUncacheableContextFn`).
pub fn without_verso_syntax_fn(p: ParserFn) -> ParserFn {
    adapt_uncacheable_context_fn(
        |core: &ParserContextCore| {
            let mut core = core.clone();
            core.module.options = core
                .module
                .options
                .set(verso_name().clone(), DataValue::OfBool(false));
            core
        },
        p,
    )
}

const P: NativeParam = param("p", ParamKind::Parser);
const Q: NativeParam = param("q", ParamKind::Parser);

/// The family `comment` of the registry.
pub static FAMILY: Family = Family {
    name: "comment",
    natives: NATIVES,
    fn_maps: &[],
    helpers: &[],
};

static NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: primitive("Lean.Parser.Command.commentBody", &[]),
        lean: "Lean/Parser/Term.lean:159-175 (commentBodyFn), :177-178 (commentBody), :63-70 (docCommentCloseFn)",
        info: comment_body_info,
        func: NativeFunc::Ported(comment_body_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: primitive(
            "Lean.Parser.Command.docCommentOpen",
            &[param("sym", ParamKind::Str)],
        ),
        lean: "Lean/Parser/Term.lean:29-50",
        info: doc_comment_open_info,
        func: NativeFunc::Ported(doc_comment_open_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.ifVerso", &[P, Q]),
        lean: "Lean/DocString/Parser.lean:2250-2252 (ifVersoFn), :2255-2257 (ifVerso)",
        info: if_verso_info,
        func: NativeFunc::Ported(if_verso_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.ifVersoModuleDocs", &[P, Q]),
        lean: "Lean/DocString/Parser.lean:2275-2282 (ifVersoModuleDocsFn), :2285-2287 (ifVersoModuleDocs)",
        info: if_verso_info,
        func: NativeFunc::Ported(if_verso_module_docs_builder),
        antiquots: &[],
    },
    NativeDef {
        spec: opaque("Lean.Doc.Parser.withoutVersoSyntax", &[P]),
        lean: "Lean/DocString/Parser.lean:2304-2309",
        info: without_verso_syntax_info,
        func: NativeFunc::Ported(without_verso_syntax_builder),
        antiquots: &[],
    },
];

/// `commentBody`'s information: `node `Lean.Parser.Command.commentBody { fn := … }`
/// (`Term.lean:177-178`), the node over the default information.
fn comment_body_info(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::node(
        Name::dotted("Lean.Parser.Command.commentBody"),
        &default_info(),
    ))
}

fn comment_body_builder(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(comment_body())
}

/// `docCommentOpen sym`'s information: `symbolInfo sym`, not trimmed (`Term.lean:30`).
fn doc_comment_open_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::symbol(a.str(0)?))
}

fn doc_comment_open_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(doc_comment_open_fn(a.s(0)?))
}

/// `ifVerso`, `ifVersoModuleDocs`: `orelseInfo ifVerso.info ifNotVerso.info`
/// (`DocString/Parser.lean:2256`, `:2286`).
fn if_verso_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::orelse(a.parser(0)?, a.parser(1)?))
}

fn if_verso_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(if_verso_fn(a.p(0)?, a.p(1)?))
}

fn if_verso_module_docs_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(if_verso_module_docs_fn(a.p(0)?, a.p(1)?))
}

/// `withoutVersoSyntax p`: `info := p.info` (`DocString/Parser.lean:2309`).
fn without_verso_syntax_info(a: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(a.parser(0)?.clone())
}

fn without_verso_syntax_builder(a: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Ok(without_verso_syntax_fn(a.p(0)?))
}
