//! **The type of a definition, as far as the evaluator needs it** (task 4.5, C-s/C-t).
//!
//! The grammar dump counts a constant as parser-typed when its type, after its binders, is
//! `Lean.Parser.Parser` or `Lean.Parser.TrailingParser` (`GD.Walk.resultIsParser`: the type
//! constants themselves, not unfolded), and as a scalar when its type reduces to `Nat`,
//! `String`, `Name` or `Bool` (`GD.Walk.closedScalar`, after `whnfR`: `Lean.SyntaxNodeKind` is a
//! reducible abbreviation of `Lean.Name`). Two ways a definition gets its type:
//!
//! * **written** (`def p : Parser := …`, `def f (p : Parser) : Parser := …`): the type term is
//!   elaborated: an identifier is resolved (`resolveGlobalName` in the namespace of the
//!   declaration with the open declarations: `Parser` under `open Lean.Parser` is
//!   `Lean.Parser.Parser`, under `open Std.Internal.Parsec.String` another constant), an arrow
//!   `A → B` is a function type ([`type_of_term`]);
//! * **inferred** from the body when no type is written (`def x := nonReservedSymbol "⊢ "`,
//!   `def p := leading_parser …`): **the rule that recognises a parser-typed definition without a
//!   type ascription** ([`infer_body`]). Lean infers the type of the body; for the forms a
//!   parser definition is written in that type is:
//!
//!   | body | type |
//!   |---|---|
//!   | `leading_parser …` | `Parser` (`elabLeadingParserMacro`, `Lean/Elab/BuiltinNotation.lean` line 183: `withCache`/`withAntiquot` of type `Parser`) |
//!   | `trailing_parser …` | `TrailingParser` (`trailingNode`) |
//!   | `f a …` or `f` | the result type of `f` after the arguments given: a parser-typed constant (a signature of the layers, [`super::sig`]) gives `Parser`/`TrailingParser`, or a function into one when arguments are missing; a parameter of the definition its own type |
//!   | `p >> q`, `p <\|> q` | the type of `p` when it is a parser (`instance : AndThen Parser`, `instance : OrElse Parser`) |
//!   | `(e)`, `f <\| x`, `x \|> f`, `let x := v; e` | the type of `e`, of `f x` |
//!   | `fun x => e` | a function type into the type of `e` |
//!   | a string, numeral or name literal, `true`, `false` | `String`, `Nat`, `Name`, `Bool` |
//!
//!   A head constant that no layer knows as parser-typed is not parser-typed: every
//!   parser-typed constant of the toolchain has a signature (`data/core.signatures.jsonl`), every
//!   one of Mathlib and its packages a `def` record (grammar dump v2, W9), and every one of the
//!   file is produced by this handler. A head that is a constant of the file this handler could
//!   not classify leaves the type undecided ("not implemented"). Any other form of body is not
//!   parser-typed. The rule is measured against the dump's list of parser-typed constants over
//!   every declaration of the corpus (`tests/command_parser_gate.rs`).

use super::elab::{consts, resolve_global_in, Elab, LocalRef};
use super::sig::ConstInfo;
use crate::grammar::ExprTree;
use crate::name::Name;
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::Syntax;

use super::super::outcome::{Binder, HandlerError, ParserSig, SigParam};

/// The result of a step: the port does not cover the input, or Lean rejects it.
pub type R<T> = Result<T, HandlerError>;

fn ni<T>(msg: impl Into<String>) -> R<T> {
    Err(HandlerError::NotImplemented(msg.into()))
}

/// A scalar type (`closedScalar`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarTy {
    /// `Nat`.
    Nat,
    /// `String`.
    Str,
    /// `Lean.Name` (and `Lean.SyntaxNodeKind`, its reducible abbreviation).
    Name,
    /// `Bool`.
    Bool,
}

/// What the evaluator knows about a type.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeShape {
    /// `Parser` / `TrailingParser` after `arity` binders (0: the type itself).
    Parser {
        /// `TrailingParser`.
        trailing: bool,
        /// The number of binders before it.
        arity: usize,
    },
    /// A scalar.
    Scalar(ScalarTy),
    /// Any other type (with its printed form when the evaluator can print it).
    Other(Option<String>),
}

impl TypeShape {
    /// Whether the type produces a parser after its binders (`resultIsParser`).
    pub fn is_parser(&self) -> bool {
        matches!(self, TypeShape::Parser { .. })
    }
}

/// The constants of the types the evaluator tests for (fixed by Lean's sources: the parser types
/// of `Lean/Parser/Types.lean`, the scalar types of `GD.Walk.closedScalar`).
pub mod type_consts {
    use crate::name::Name;
    use std::sync::OnceLock;

    macro_rules! constant {
        ($fn_name:ident, $text:literal) => {
            #[doc = concat!("`", $text, "`.")]
            pub fn $fn_name() -> &'static Name {
                static CELL: OnceLock<Name> = OnceLock::new();
                CELL.get_or_init(|| Name::dotted($text))
            }
        };
    }

    constant!(parser, "Lean.Parser.Parser");
    constant!(trailing_parser, "Lean.Parser.TrailingParser");
    constant!(nat, "Nat");
    constant!(string, "String");
    constant!(name, "Lean.Name");
    constant!(syntax_node_kind, "Lean.SyntaxNodeKind");
    constant!(bool, "Bool");
}

/// The shape of a resolved type constant.
pub fn shape_of_const(n: &Name) -> TypeShape {
    if n == type_consts::parser() {
        return TypeShape::Parser {
            trailing: false,
            arity: 0,
        };
    }
    if n == type_consts::trailing_parser() {
        return TypeShape::Parser {
            trailing: true,
            arity: 0,
        };
    }
    let scalar = if n == type_consts::nat() {
        Some(ScalarTy::Nat)
    } else if n == type_consts::string() {
        Some(ScalarTy::Str)
    } else if n == type_consts::name() || n == type_consts::syntax_node_kind() {
        Some(ScalarTy::Name)
    } else if n == type_consts::bool() {
        Some(ScalarTy::Bool)
    } else {
        None
    };
    match scalar {
        Some(s) => TypeShape::Scalar(s),
        None => TypeShape::Other(Some(n.to_string())),
    }
}

/// The printed name of a scalar type (as `ppExpr` prints the type of a parameter, full names).
pub fn scalar_name(s: ScalarTy) -> &'static str {
    match s {
        ScalarTy::Nat => "Nat",
        ScalarTy::Str => "String",
        ScalarTy::Name => "Lean.Name",
        ScalarTy::Bool => "Bool",
    }
}

fn kind_str(stx: &Syntax) -> String {
    stx.get_kind().to_string()
}

/// **The type a type term denotes** (and its printed form, full names): an identifier resolved
/// in the declaration's namespace (`elabType` of an identifier: a unique global constant; an
/// ambiguous one is "not implemented"), `(T)`, an arrow `A → B` or a dependent arrow `(x : A) →
/// B` (a binder more before the result). Other type terms (applications included) are types
/// that are neither parsers nor scalars, printed only when the evaluator can print them.
pub fn type_of_term(elab: &Elab<'_>, stx: &Syntax) -> R<(TypeShape, Option<String>)> {
    if stx.is_ident() {
        let id = stx.get_id().erase_macro_scopes();
        let found = resolve_global_in(elab.env, &elab.ns, &id);
        let consts: Vec<&Name> = found
            .iter()
            .filter(|(_, projs)| projs.is_empty())
            .map(|(n, _)| n)
            .collect();
        return match consts.as_slice() {
            [one] => {
                let shape = shape_of_const(one);
                let printed = Some(one.to_string());
                Ok((shape, printed))
            }
            // Not a constant: a section variable or an auto-bound implicit (`α`), a local of
            // the definition's context whose value is a type. Lean's `Parser` and the other
            // types the evaluator reads are constants, so the type is none of them.
            [] if found.is_empty() => Ok((TypeShape::Other(None), None)),
            // A field access on a constant (`F.FullyFaithful`: `elabAppArgs` of the field, an
            // application). `mkParserOfConstant` (`Lean/Parser/Extension.lean`) and the
            // parser-typed test take the type syntactically: an application is no parser type.
            [] => Ok((TypeShape::Other(None), None)),
            _ => {
                // An ambiguous type: Lean's overload resolution keeps the candidates that are
                // types; when one of them is a parser type the port does not decide.
                if consts.iter().any(|n| shape_of_const(n).is_parser()) {
                    ni(format!("ambiguous type identifier '{id}'"))
                } else {
                    Ok((TypeShape::Other(None), None))
                }
            }
        };
    }
    match kind_str(stx).as_str() {
        "Lean.Parser.Term.paren" => type_of_term(elab, stx.get_arg(1)),
        "Lean.Parser.Term.arrow" => {
            let (dom, dom_pp) = type_of_term(elab, stx.get_arg(0))?;
            let (cod, cod_pp) = type_of_term(elab, stx.get_arg(2))?;
            let printed = match (dom_pp, &cod_pp) {
                (Some(a), Some(b)) => {
                    let a = if matches!(dom, TypeShape::Other(_)) && a.contains(' ') {
                        format!("({a})")
                    } else {
                        a
                    };
                    Some(format!("{a} → {b}"))
                }
                _ => None,
            };
            let shape = match cod {
                TypeShape::Parser { trailing, arity } => TypeShape::Parser {
                    trailing,
                    arity: arity + 1,
                },
                _ => TypeShape::Other(printed.clone()),
            };
            Ok((shape, printed))
        }
        "Lean.Parser.Term.depArrow" => {
            let binder = stx.get_arg(0);
            let n = binder.get_arg(1).get_num_args().max(1);
            let (cod, _) = type_of_term(elab, stx.get_arg(2))?;
            let shape = match cod {
                TypeShape::Parser { trailing, arity } => TypeShape::Parser {
                    trailing,
                    arity: arity + n,
                },
                _ => TypeShape::Other(None),
            };
            Ok((shape, None))
        }
        _ => Ok((TypeShape::Other(None), None)),
    }
}

/// What [`infer_body`] finds.
#[derive(Clone, Debug, PartialEq)]
pub enum Inferred {
    /// A type the evaluator knows ([`TypeShape`]).
    Shape(TypeShape),
    /// The type depends on a constant of the file this handler could not classify.
    Undecided(String),
}

fn parser_shape(trailing: bool, arity: usize) -> Inferred {
    Inferred::Shape(TypeShape::Parser { trailing, arity })
}

fn other() -> Inferred {
    Inferred::Shape(TypeShape::Other(None))
}

/// The number of explicit arguments a parser-typed constant still takes after `given` written
/// ones (the arguments with defaults count as given when nothing explicit follows them).
fn remaining_arity(sig: &ParserSig, given: usize) -> usize {
    let explicit: Vec<&SigParam> = sig
        .params
        .iter()
        .filter(|p| p.binder == Binder::Default)
        .collect();
    if given >= explicit.len() {
        return 0;
    }
    // `elabAppArgs` fills the trailing parameters with defaults (`optParam`, `autoParam`) when
    // no explicit argument follows them.
    let rest = &explicit[given..];
    if rest.iter().all(|p| p.default.is_some()) {
        0
    } else {
        rest.len()
    }
}

/// **The type of a body without a type ascription** (the rule of the module documentation).
pub fn infer_body(elab: &mut Elab<'_>, stx: &Syntax) -> R<Inferred> {
    if stx.is_ident() {
        return infer_app(elab, stx, 0);
    }
    if is_str_lit(stx).is_some() {
        return Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Str)));
    }
    if is_nat_lit(stx).is_some() {
        return Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Nat)));
    }
    match kind_str(stx).as_str() {
        "Lean.Parser.Term.leading_parser" => Ok(parser_shape(false, 0)),
        "Lean.Parser.Term.trailing_parser" => Ok(parser_shape(true, 0)),
        "Lean.Parser.Term.paren" => infer_body(elab, stx.get_arg(1)),
        "Lean.Parser.Term.app" => {
            let n = stx.get_arg(1).get_num_args();
            infer_app(elab, stx.get_arg(0), n)
        }
        "«term_<|_»" => infer_applied(elab, stx.get_arg(0)),
        "«term_|>_»" => infer_applied(elab, stx.get_arg(2)),
        "«term_>>_»" | "«term_<|>_»" => match infer_body(elab, stx.get_arg(0))? {
            Inferred::Shape(TypeShape::Parser { arity: 0, .. }) => Ok(parser_shape(false, 0)),
            Inferred::Undecided(r) => Ok(Inferred::Undecided(r)),
            _ => Ok(other()),
        },
        "Lean.Parser.Term.quotedName" | "name" => {
            Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Name)))
        }
        "Lean.Parser.Term.trueVal" | "Lean.Parser.Term.falseVal" => {
            Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Bool)))
        }
        "Lean.Parser.Term.fun" => {
            if kind_str(stx.get_arg(1)) != "Lean.Parser.Term.basicFun" {
                return Ok(other());
            }
            elab.with_fun(stx, |e, body, vars| {
                Ok(match infer_body(e, body)? {
                    Inferred::Shape(TypeShape::Parser { trailing, arity }) => {
                        parser_shape(trailing, arity + vars)
                    }
                    Inferred::Undecided(r) => Inferred::Undecided(r),
                    Inferred::Shape(_) => other(),
                })
            })
        }
        "Lean.Parser.Term.let" => elab.with_let(stx, |e, body| infer_body(e, body)),
        _ => Ok(other()),
    }
}

/// The type of `f x` where `f` is a term (`f <| x`, `x |> f`).
fn infer_applied(elab: &mut Elab<'_>, f: &Syntax) -> R<Inferred> {
    if f.is_ident() {
        return infer_app(elab, f, 1);
    }
    match kind_str(f).as_str() {
        "Lean.Parser.Term.app" => {
            let n = f.get_arg(1).get_num_args() + 1;
            infer_app(elab, f.get_arg(0), n)
        }
        "Lean.Parser.Term.paren" => infer_applied(elab, f.get_arg(1)),
        _ => Ok(other()),
    }
}

/// The type of `head` applied to `given` arguments.
fn infer_app(elab: &mut Elab<'_>, head: &Syntax, given: usize) -> R<Inferred> {
    if !head.is_ident() {
        if given == 0 {
            return infer_body(elab, head);
        }
        return match infer_body(elab, head)? {
            Inferred::Shape(TypeShape::Parser { trailing, arity }) if arity >= given => {
                Ok(parser_shape(trailing, arity - given))
            }
            Inferred::Undecided(r) => Ok(Inferred::Undecided(r)),
            _ => Ok(other()),
        };
    }
    let id = head.get_id().erase_macro_scopes();
    match elab.local_ref(&id) {
        Some(LocalRef::Param(i)) => {
            return Ok(match elab.params[i].shape {
                TypeShape::Parser { trailing, arity } if arity >= given => {
                    parser_shape(trailing, arity - given)
                }
                TypeShape::Scalar(s) if given == 0 => Inferred::Shape(TypeShape::Scalar(s)),
                _ => other(),
            });
        }
        // A `fun` variable: its written type (`fun x : T => …`); without one Lean infers it by
        // unification, which the evaluator does not do.
        Some(LocalRef::Var(shape)) => {
            return Ok(match shape {
                Some(TypeShape::Parser { trailing, arity }) if arity >= given => {
                    parser_shape(trailing, arity - given)
                }
                Some(TypeShape::Scalar(s)) if given == 0 => Inferred::Shape(TypeShape::Scalar(s)),
                _ => other(),
            })
        }
        Some(LocalRef::Let { at, value }) => {
            let inner = elab.in_let(at, |e| infer_body(e, &value))?;
            return Ok(match inner {
                Inferred::Shape(TypeShape::Parser { trailing, arity }) if arity >= given => {
                    parser_shape(trailing, arity - given)
                }
                Inferred::Undecided(r) => Inferred::Undecided(r),
                _ => other(),
            });
        }
        None => {}
    }
    let found = resolve_global_in(elab.env, &elab.ns, &id);
    let mut parsers = Vec::new();
    let mut scalar: Option<ExprTree> = None;
    let mut big_nat = false;
    for (n, projs) in &found {
        if !projs.is_empty() {
            continue;
        }
        match elab.env.const_info(n) {
            Some(ConstInfo::Parser(sig)) => parsers.push(sig),
            Some(ConstInfo::Foreign) => {
                return Ok(Inferred::Undecided(format!(
                    "the type of the in-file constant {n} is not known"
                )))
            }
            Some(ConstInfo::Scalar(leaf)) if given == 0 => scalar = Some(leaf),
            Some(ConstInfo::NatBeyondU64) if given == 0 => big_nat = true,
            _ => {}
        }
    }
    if given == 0
        && found
            .iter()
            .any(|(n, p)| p.is_empty() && (n == consts::bool_true() || n == consts::bool_false()))
    {
        return Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Bool)));
    }
    match parsers.as_slice() {
        [one] => Ok(parser_shape(one.trailing, remaining_arity(one, given))),
        [] if big_nat && scalar.is_none() => Ok(Inferred::Shape(TypeShape::Scalar(ScalarTy::Nat))),
        [] => Ok(match scalar {
            Some(ExprTree::Nat { .. }) => Inferred::Shape(TypeShape::Scalar(ScalarTy::Nat)),
            Some(ExprTree::Str { .. }) => Inferred::Shape(TypeShape::Scalar(ScalarTy::Str)),
            Some(ExprTree::Name { .. }) => Inferred::Shape(TypeShape::Scalar(ScalarTy::Name)),
            Some(ExprTree::Bool { .. }) => Inferred::Shape(TypeShape::Scalar(ScalarTy::Bool)),
            _ => other(),
        }),
        _ => ni(format!("ambiguous parser identifier '{id}'")),
    }
}
