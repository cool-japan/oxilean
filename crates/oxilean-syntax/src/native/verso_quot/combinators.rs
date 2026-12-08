//! **The parser combinators the Quot functions apply** (`Lean/DocString/Syntax.lean:634-850`,
//! step Q2), each as Lean defines it, nothing of a grammar written here:
//!
//! * engine primitives (`Lean/Parser/Basic.lean`): `>>` ([`andthen_fn`], `infixr`-like:
//!   `syntax:60 term:61 " >> " term:60`, `Init/Notation.lean:431`), `<|>` ([`orelse_fn`],
//!   `orelseFnCore` with its default `merge`; right-associative: `syntax:20 term:21 " <|> "
//!   term:20`, `Init/Notation.lean:430`), `atomic`, `node`, `skip`;
//! * `nodeWithAntiquot name kind p` (`Basic.lean:1936-1937`) = `withAntiquot (mkAntiquot name kind
//!   (anonymous := false)) (node kind p)`: [`node_with_antiquot`], the antiquotation from the
//!   native's declared [`AntiquotUse`] (decision N4.2 point 2);
//! * the toolchain's `def` records `Lean.Parser.many`, `many1`, `optional` (`Lean/Parser/Extra.lean`:
//!   `manyNoAntiquot (withAntiquotSpliceAndSuffix `many p (symbol "*"))` and the like), applied
//!   to a parser: [`many`], [`many1`], [`optional`] through [`toolchain_unary`];
//! * the toolchain's constants (`Lean.Parser.ident`, `Lean.Doc.Parser.arg`, `linkTarget`, the
//!   `verso*` parsers, the markers and delimiters): [`constant`], evaluated from their records by
//!   the environment of the run (decision N4.2 point 4).
//!
//! **[`toolchain_unary`] and decision N4.2 point 4.** The decision foresaw a native body that
//! applies a toolchain `def` to a parser no named constant equals, and named the extension of
//! `ToolchainArg` by a symbolic native application as the shared change for it. The Quot bodies
//! are that case (`many (atomic { fn := inlineQuot })`, `many arg`, `optional (ident >> many arg)`).
//! No shared file needs a change for it: the environment of the run already holds these three
//! definitions as functions over parsers, evaluated by the compiler from the toolchain's own
//! records, in its parser alias table (`register_parser_alias` of `many`, `many1`, `optional`;
//! [`crate::engine::core_env::compile_alias`]). [`toolchain_unary`] takes the alias, checks that
//! it denotes the declaration (`ParserAliasInfo.declName`), and applies it; a missing alias or one
//! of another declaration is the named gap of the declaration. It is the one place to change if
//! the merge prefers `ToolchainArg::Native`.

use super::fault;
use crate::engine::choice::orelse_fn;
use crate::engine::gaps::not_implemented_fn;
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::engine::toolchain::{toolchain_fn, ToolchainApp};
use crate::grammar::CompileError;
use crate::name::Name;
use crate::native::registry::AntiquotUse;
use crate::parser::{AliasValue, Parser, ParserContext, ParserFn, ParserState};
use std::sync::{Arc, Mutex};

/// `Lean.Parser.many` (`Lean/Parser/Extra.lean`), alias `many`.
pub const MANY: (&str, &str) = ("many", "Lean.Parser.many");
/// `Lean.Parser.many1` (`Lean/Parser/Extra.lean`), alias `many1`.
pub const MANY1: (&str, &str) = ("many1", "Lean.Parser.many1");
/// `Lean.Parser.optional` (`Lean/Parser/Extra.lean`), alias `optional`.
pub const OPTIONAL: (&str, &str) = ("optional", "Lean.Parser.optional");

/// The function of the toolchain constant `decl` (its `def` record, evaluated by the environment
/// of the run; [`toolchain_fn`]).
pub fn constant(decl: &str) -> ParserFn {
    toolchain_fn(ToolchainApp::constant(decl))
}

/// The function of the toolchain's private constant `name` of `Lean/DocString/Syntax.lean`
/// (Lean's mangled name `_private.Lean.DocString.Syntax.0.<name>`, whose `0` is a numeric
/// component; [`Name::dotted`] would make it a string).
pub fn private_constant(name: &str) -> ParserFn {
    let module = Name::mk_num(&Name::dotted("_private.Lean.DocString.Syntax"), 0);
    toolchain_fn(ToolchainApp {
        decl: module.append(&Name::dotted(name)),
        args: Vec::new(),
    })
}

/// A Rust function as a parser function.
pub fn leaf(f: fn(&ParserContext, &mut ParserState)) -> ParserFn {
    Arc::new(f)
}

/// The toolchain definition `def` (alias `alias`) of type `Parser → Parser` applied to `{ fn :=
/// p }`: the parser alias of the environment of the run (see the module documentation), checked
/// against its declaration, applied when the function runs. The argument's information is the
/// empty one: every argument a Quot body passes is `{ fn := … }`, `atomic` of it, or a sequence
/// whose information the function of these definitions does not read.
pub fn toolchain_unary((alias, decl): (&'static str, &'static str), p: ParserFn) -> ParserFn {
    let arg = Parser::from_fn(move |c, s| p(c, s));
    let alias_name = Name::mk_simple(alias);
    let decl_name = Name::dotted(decl);
    // The application, kept for the alias entry it was made from (its address): the same entry
    // gives the same parser (a parser value is pure), so it is applied once per entry.
    let applied_for: Mutex<Option<(usize, ParserFn)>> = Mutex::new(None);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let f = match c.module.env.alias(&alias_name) {
            Some(entry) if entry.decl_name == decl_name => match &entry.value {
                AliasValue::Unary(apply) => {
                    let key = std::ptr::from_ref(entry) as usize;
                    let mut slot = applied_for.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.as_ref() {
                        Some((k, f)) if *k == key => f.clone(),
                        _ => {
                            let f = apply(&arg).func;
                            *slot = Some((key, f.clone()));
                            f
                        }
                    }
                }
                _ => not_implemented_fn(decl_name.clone()),
            },
            _ => not_implemented_fn(decl_name.clone()),
        };
        f(c, s)
    })
}

/// `many p` (`Lean.Parser.many`).
pub fn many(p: ParserFn) -> ParserFn {
    toolchain_unary(MANY, p)
}

/// `many1 p` (`Lean.Parser.many1`).
pub fn many1(p: ParserFn) -> ParserFn {
    toolchain_unary(MANY1, p)
}

/// `optional p` (`Lean.Parser.optional`).
pub fn optional(p: ParserFn) -> ParserFn {
    toolchain_unary(OPTIONAL, p)
}

/// `p₁ >> p₂ >> … >> pₙ` (right-associative; `andthenFn` is associative anyway).
pub fn seq(ps: Vec<ParserFn>) -> ParserFn {
    let mut it = ps.into_iter().rev();
    let mut acc = match it.next() {
        Some(last) => last,
        None => leaf(|_, _| {}),
    };
    for p in it {
        acc = andthen_fn(p, acc);
    }
    acc
}

/// `p₁ <|> p₂ <|> … <|> pₙ`, right-associative (`Init/Notation.lean:430`): `p₁ <|> (p₂ <|> …)`.
pub fn alt(ps: Vec<ParserFn>) -> ParserFn {
    let mut it = ps.into_iter().rev();
    let mut acc = match it.next() {
        Some(last) => last,
        None => leaf(|_, _| {}),
    };
    for p in it {
        acc = orelse_fn(p, acc);
    }
    acc
}

/// `nodeWithAntiquot use.name use.kind p` (`Lean/Parser/Basic.lean:1936-1937`): `withAntiquot
/// (mkAntiquot name kind (anonymous := false)) (node kind p)`, the antiquotation that of the
/// native's declared `AntiquotUse` ([`AntiquotUse::function`]). With the planted fault
/// `no_antiquot` of the family on, the antiquotation is dropped (`node kind p` alone).
pub fn node_with_antiquot(
    use_: &AntiquotUse,
    p: ParserFn,
    no_antiquot: &'static str,
) -> Result<ParserFn, CompileError> {
    let body = node_fn(Name::dotted(use_.kind), p);
    let with = use_.function(None, body.clone())?;
    Ok(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(no_antiquot) {
            // Planted fault (G-ORC): the antiquotation of `nodeWithAntiquot` dropped.
            body(c, s);
        } else {
            with(c, s);
        }
    }))
}
