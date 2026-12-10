//! **The value of a `ParserDescr` definition written as constructor applications** (step S2b,
//! entry 6).
//!
//! `syntax "use " pd : term` names a constant `pd : ParserDescr`; Lean's `syntax` command puts
//! the constant into the description it builds (`processNullaryOrCat`, `Lean/Elab/Syntax.lean`
//! lines 216-220) and the parser attribute evaluates the whole description when it compiles it
//! (`mkParserOfConstant` → `evalConstCheck ParserDescr`, `compileParserDescr`). This crate
//! never runs Lean code (plan, decision D4): a definition whose type is `ParserDescr` or
//! `TrailingParserDescr` is evaluated here **only when its value is a constructor application
//! whose arguments are literals** — the constructors of `inductive ParserDescr`
//! (`Init/Prelude.lean` lines 5566-5640) applied, by position or by name (`elabAppArgs`), to
//! name, numeral, string and `Bool` literals, to scalar constants with a known value
//! (`Lean.Parser.maxPrec`), and to further such applications; the head is the constructor's
//! name as `resolveGlobalName` finds it, or `.c` with the expected type `ParserDescr`
//! (`TrailingParserDescr` is a reducible abbreviation of it, so `.c` names the same
//! constructors). The omitted `allowTrailingSep` of `sepBy` / `sepBy1` is its default `false`.
//!
//! What the value is otherwise (a function call such as `toString "x"`, a reference to another
//! description constant, a `let`, a partial application) needs Lean's evaluator: the port stops
//! with "not implemented: …" naming the form, never with a guess.

use super::super::outcome::HandlerError;
use super::elab::{resolve_global_in, Elab, R};
use crate::grammar::{DescrTree, ExprTree};
use crate::name::Name;
use crate::parser::Prec;
use crate::syntax::Syntax;

fn ni<T>(msg: impl Into<String>) -> R<T> {
    Err(HandlerError::NotImplemented(msg.into()))
}

/// The type of a constructor parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arg {
    /// `Name` / `SyntaxNodeKind`.
    Name,
    /// `Nat`.
    Nat,
    /// `String`.
    Str,
    /// `Bool`.
    Bool,
    /// `ParserDescr`.
    Descr,
}

/// A parameter: its name (as `(x := e)` names it), its type and whether it has the default
/// `false` (`allowTrailingSep : Bool := false`).
type Param = (&'static str, Arg, bool);

/// The constructors of `inductive ParserDescr` (`Init/Prelude.lean`, lines 5566-5640), with
/// their parameters in order.
const CTORS: [(&str, &[Param]); 13] = [
    ("const", &[("name", Arg::Name, false)]),
    (
        "unary",
        &[("name", Arg::Name, false), ("p", Arg::Descr, false)],
    ),
    (
        "binary",
        &[
            ("name", Arg::Name, false),
            ("p₁", Arg::Descr, false),
            ("p₂", Arg::Descr, false),
        ],
    ),
    (
        "node",
        &[
            ("kind", Arg::Name, false),
            ("prec", Arg::Nat, false),
            ("p", Arg::Descr, false),
        ],
    ),
    (
        "trailingNode",
        &[
            ("kind", Arg::Name, false),
            ("prec", Arg::Nat, false),
            ("lhsPrec", Arg::Nat, false),
            ("p", Arg::Descr, false),
        ],
    ),
    ("symbol", &[("val", Arg::Str, false)]),
    (
        "nonReservedSymbol",
        &[("val", Arg::Str, false), ("includeIdent", Arg::Bool, false)],
    ),
    (
        "cat",
        &[("catName", Arg::Name, false), ("rbp", Arg::Nat, false)],
    ),
    ("parser", &[("declName", Arg::Name, false)]),
    (
        "nodeWithAntiquot",
        &[
            ("name", Arg::Str, false),
            ("kind", Arg::Name, false),
            ("p", Arg::Descr, false),
        ],
    ),
    (
        "sepBy",
        &[
            ("p", Arg::Descr, false),
            ("sep", Arg::Str, false),
            ("psep", Arg::Descr, false),
            ("allowTrailingSep", Arg::Bool, true),
        ],
    ),
    (
        "sepBy1",
        &[
            ("p", Arg::Descr, false),
            ("sep", Arg::Str, false),
            ("psep", Arg::Descr, false),
            ("allowTrailingSep", Arg::Bool, true),
        ],
    ),
    (
        "unicodeSymbol",
        &[
            ("val", Arg::Str, false),
            ("asciiVal", Arg::Str, false),
            ("preserveForPP", Arg::Bool, false),
        ],
    ),
];

/// `Lean.ParserDescr`, the namespace of the constructors.
fn descr_namespace() -> Name {
    Name::dotted("Lean.ParserDescr")
}

/// The constructor `full` names, if it is one of `ParserDescr`'s.
fn ctor_of(full: &Name) -> Option<(&'static str, &'static [Param])> {
    let ns = descr_namespace();
    if full.get_prefix() != ns {
        return None;
    }
    let last = full.last_str()?;
    CTORS
        .iter()
        .find(|(c, _)| *c == last)
        .map(|(c, ps)| (*c, *ps))
}

/// A literal datum.
enum Datum {
    Name(Name),
    Nat(u64),
    Str(String),
    Bool(bool),
    Descr(DescrTree),
}

/// The head and the written arguments of an application (`f a b`, `f a <| b`, `b |> f a`,
/// `(e)`), outermost forms unfolded.
fn spine(stx: &Syntax) -> (Syntax, Vec<Syntax>) {
    match stx.get_kind().to_string().as_str() {
        "Lean.Parser.Term.paren" => spine(stx.get_arg(1)),
        "Lean.Parser.Term.app" => {
            let (head, mut args) = spine(stx.get_arg(0));
            args.extend(stx.get_arg(1).get_args().iter().cloned());
            (head, args)
        }
        "«term_<|_»" => {
            let (head, mut args) = spine(stx.get_arg(0));
            args.push(stx.get_arg(2).clone());
            (head, args)
        }
        "«term_|>_»" => {
            let (head, mut args) = spine(stx.get_arg(2));
            args.push(stx.get_arg(0).clone());
            (head, args)
        }
        _ => (stx.clone(), Vec::new()),
    }
}

/// The constructor the head of an application denotes at the expected type `ParserDescr`:
/// `Ok(None)` when the head is no constructor of it (the term is something else).
fn head_ctor(elab: &Elab<'_>, head: &Syntax) -> R<Option<(&'static str, &'static [Param])>> {
    if head.get_kind().to_string() == "Lean.Parser.Term.dotIdent" {
        // `.c` (`elabDotIdent`): `c` in the namespace of the expected type after `whnfR`.
        let full = descr_namespace().append(&head.get_arg(1).get_id().erase_macro_scopes());
        return match ctor_of(&full) {
            Some(c) => Ok(Some(c)),
            None => ni(format!(
                "`.{}` at type `ParserDescr`",
                head.get_arg(1).get_id()
            )),
        };
    }
    if !head.is_ident() {
        return Ok(None);
    }
    let id = head.get_id().erase_macro_scopes();
    if elab.local_ref(&id).is_some() {
        return Ok(None);
    }
    let found = resolve_global_in(elab.env, &elab.ns, &id);
    let consts: Vec<&Name> = found
        .iter()
        .filter(|(_, projs)| projs.is_empty())
        .map(|(n, _)| n)
        .collect();
    let ctors: Vec<(&'static str, &'static [Param])> =
        consts.iter().filter_map(|n| ctor_of(n)).collect();
    match (ctors.as_slice(), consts.len()) {
        ([one], 1) => Ok(Some(*one)),
        ([], _) => Ok(None),
        _ => ni(format!("ambiguous identifier '{id}' at type `ParserDescr`")),
    }
}

/// Whether the body of a definition without a type ascription is an application of a
/// constructor of `ParserDescr` (its type is then `ParserDescr`, the constructor's result).
pub(crate) fn is_ctor_application(elab: &Elab<'_>, body: &Syntax) -> R<bool> {
    let (head, _) = spine(body);
    if head.get_kind().to_string() == "Lean.Parser.Term.dotIdent" {
        // `.c` without an expected type: Lean's "invalid dotted identifier notation"; not a
        // description the port evaluates.
        return Ok(false);
    }
    Ok(head_ctor(elab, &head)?.is_some())
}

/// **The value of the term `stx` at type `ParserDescr`** (see the module documentation).
pub(crate) fn descr_value(elab: &mut Elab<'_>, stx: &Syntax) -> R<DescrTree> {
    let (head, args) = spine(stx);
    let Some((ctor, params)) = head_ctor(elab, &head)? else {
        if head.is_ident() && args.is_empty() {
            return ni(format!(
                "a reference to the constant '{}' at a `ParserDescr` position (its value is not evaluated)",
                head.get_id()
            ));
        }
        return ni(format!(
            "a `ParserDescr` term of kind {} (only constructor applications with literal arguments are evaluated)",
            head.get_kind()
        ));
    };
    // `elabAppArgs`: named arguments by parameter name, the others by position, an omitted
    // trailing parameter with a default takes it.
    let mut positional: Vec<&Syntax> = Vec::new();
    let mut named: Vec<(Name, &Syntax)> = Vec::new();
    for a in &args {
        match a.get_kind().to_string().as_str() {
            "Lean.Parser.Term.namedArgument" => {
                named.push((a.get_arg(1).get_id().erase_macro_scopes(), a.get_arg(3)));
            }
            "Lean.Parser.Term.ellipsis" => return ni("`..` in an application"),
            _ => positional.push(a),
        }
    }
    let mut pos = positional.into_iter();
    let mut data = Vec::new();
    for (pname, ty, has_default) in params {
        let key = Name::mk_simple(pname);
        let written = match named.iter().position(|(n, _)| *n == key) {
            Some(at) => Some(named.remove(at).1),
            None => pos.next(),
        };
        let d = match written {
            Some(a) => datum(elab, a, *ty)?,
            None if *has_default => Datum::Bool(false),
            None => {
                return ni(format!(
                    "a partial application of `ParserDescr.{ctor}` (no argument for `{pname}`)"
                ))
            }
        };
        data.push(d);
    }
    if pos.next().is_some() {
        return ni(format!("too many arguments for `ParserDescr.{ctor}`"));
    }
    if let Some((n, _)) = named.first() {
        return ni(format!(
            "invalid argument name '{n}' for `ParserDescr.{ctor}`"
        ));
    }
    build(ctor, data)
}

fn datum(elab: &mut Elab<'_>, stx: &Syntax, ty: Arg) -> R<Datum> {
    let ty_text = match ty {
        Arg::Descr => return Ok(Datum::Descr(descr_value(elab, stx)?)),
        Arg::Name => "Lean.Name",
        Arg::Nat => "Nat",
        Arg::Str => "String",
        Arg::Bool => "Bool",
    };
    let leaf = elab.data(stx, ty_text)?;
    match (ty, leaf) {
        (Arg::Name, ExprTree::Name { v, .. }) => Ok(Datum::Name(v)),
        (Arg::Nat, ExprTree::Nat { v, .. }) => Ok(Datum::Nat(v)),
        (Arg::Str, ExprTree::Str { v, .. }) => Ok(Datum::Str(v)),
        (Arg::Bool, ExprTree::Bool { v, .. }) => Ok(Datum::Bool(v)),
        (_, other) => ni(format!(
            "an argument of type {ty_text} that is not a literal of it ({other:?})"
        )),
    }
}

fn prec(v: u64) -> R<Prec> {
    match Prec::try_from(v) {
        Ok(p) => Ok(p),
        Err(_) => ni(format!("a precedence beyond 32 bits ({v})")),
    }
}

/// The description the constructor `ctor` makes of its (type-checked) arguments.
fn build(ctor: &str, data: Vec<Datum>) -> R<DescrTree> {
    use Datum as D;
    let mut it = data.into_iter();
    let mut next = || it.next();
    let tree = match ctor {
        "const" => match next() {
            Some(D::Name(alias)) => DescrTree::Const { alias },
            _ => return ni("ParserDescr.const arguments"),
        },
        "unary" => match (next(), next()) {
            (Some(D::Name(alias)), Some(D::Descr(p))) => DescrTree::Unary {
                alias,
                p: Box::new(p),
            },
            _ => return ni("ParserDescr.unary arguments"),
        },
        "binary" => match (next(), next(), next()) {
            (Some(D::Name(alias)), Some(D::Descr(p)), Some(D::Descr(q))) => DescrTree::Binary {
                alias,
                p: Box::new(p),
                q: Box::new(q),
            },
            _ => return ni("ParserDescr.binary arguments"),
        },
        "node" => match (next(), next(), next()) {
            (Some(D::Name(kind)), Some(D::Nat(p0)), Some(D::Descr(p))) => DescrTree::Node {
                kind,
                prec: prec(p0)?,
                p: Box::new(p),
            },
            _ => return ni("ParserDescr.node arguments"),
        },
        "trailingNode" => match (next(), next(), next(), next()) {
            (Some(D::Name(kind)), Some(D::Nat(p0)), Some(D::Nat(l0)), Some(D::Descr(p))) => {
                DescrTree::TrailingNode {
                    kind,
                    prec: prec(p0)?,
                    lhs_prec: prec(l0)?,
                    p: Box::new(p),
                }
            }
            _ => return ni("ParserDescr.trailingNode arguments"),
        },
        "symbol" => match next() {
            Some(D::Str(val)) => DescrTree::Symbol { val },
            _ => return ni("ParserDescr.symbol arguments"),
        },
        "nonReservedSymbol" => match (next(), next()) {
            (Some(D::Str(val)), Some(D::Bool(include_ident))) => {
                DescrTree::NonReservedSymbol { val, include_ident }
            }
            _ => return ni("ParserDescr.nonReservedSymbol arguments"),
        },
        "cat" => match (next(), next()) {
            (Some(D::Name(cat)), Some(D::Nat(p0))) => DescrTree::Cat {
                cat,
                prec: prec(p0)?,
            },
            _ => return ni("ParserDescr.cat arguments"),
        },
        "parser" => match next() {
            Some(D::Name(decl)) => DescrTree::Parser { decl },
            _ => return ni("ParserDescr.parser arguments"),
        },
        "nodeWithAntiquot" => match (next(), next(), next()) {
            (Some(D::Str(name)), Some(D::Name(kind)), Some(D::Descr(p))) => {
                DescrTree::NodeWithAntiquot {
                    name,
                    kind,
                    p: Box::new(p),
                }
            }
            _ => return ni("ParserDescr.nodeWithAntiquot arguments"),
        },
        "sepBy" | "sepBy1" => match (next(), next(), next(), next()) {
            (Some(D::Descr(p)), Some(D::Str(sep)), Some(D::Descr(psep)), Some(D::Bool(a))) => {
                let (p, psep) = (Box::new(p), Box::new(psep));
                if ctor == "sepBy" {
                    DescrTree::SepBy {
                        p,
                        sep,
                        psep,
                        allow_trailing_sep: a,
                    }
                } else {
                    DescrTree::SepBy1 {
                        p,
                        sep,
                        psep,
                        allow_trailing_sep: a,
                    }
                }
            }
            _ => return ni("ParserDescr.sepBy arguments"),
        },
        "unicodeSymbol" => match (next(), next(), next()) {
            (Some(D::Str(val)), Some(D::Str(ascii)), Some(D::Bool(preserve_for_pp))) => {
                DescrTree::UnicodeSymbol {
                    val,
                    ascii,
                    preserve_for_pp,
                }
            }
            _ => return ni("ParserDescr.unicodeSymbol arguments"),
        },
        other => return ni(format!("ParserDescr.{other}")),
    };
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_constructor_of_parser_descr_is_listed_once() {
        let names: std::collections::BTreeSet<&str> = CTORS.iter().map(|(c, _)| *c).collect();
        assert_eq!(names.len(), CTORS.len());
        assert!(ctor_of(&Name::dotted("Lean.ParserDescr.node")).is_some());
        assert!(ctor_of(&Name::dotted("Lean.ParserDescr.casesOn")).is_none());
        assert!(ctor_of(&Name::dotted("Lean.Parser.node")).is_none());
    }

    #[test]
    fn the_default_of_allow_trailing_sep_is_false() {
        let tree = build(
            "sepBy",
            vec![
                Datum::Descr(DescrTree::Const {
                    alias: Name::mk_simple("num"),
                }),
                Datum::Str(",".to_owned()),
                Datum::Descr(DescrTree::Symbol {
                    val: ", ".to_owned(),
                }),
                Datum::Bool(false),
            ],
        );
        assert!(matches!(
            tree,
            Ok(DescrTree::SepBy {
                allow_trailing_sep: false,
                ..
            })
        ));
        assert!(build("node", vec![Datum::Nat(1)]).is_err());
    }
}
