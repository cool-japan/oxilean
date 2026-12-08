//! **The trees the syntax quotations of Lean's command elaborators build** (task 4.2).
//!
//! `macro`, `elab`, `notation`, the mixfix commands and `binder_predicate` are elaborated in Lean
//! by building, with a syntax quotation, the tree of another command (`syntax …`, or `notation …`
//! for a mixfix command) and elaborating that. This module builds the same trees, node for node,
//! so that the handler of the built command ([`super::syntax_cmd::elab_syntax`],
//! [`super::notation::elab_notation`]) reads them at the argument positions of the parser:
//!
//! * `syntax` (`Lean/Parser/Syntax.lean`, `Command.«syntax»`): `optional docComment`,
//!   `optional Term.attributes`, `Term.attrKind`, `"syntax "`, `optPrecedence`, `optNamedName`,
//!   `optNamedPrio`, `many1 (syntaxParser argPrec)`, `" : "`, `ident` — ten arguments;
//! * `notation` (`Command.«notation»`): the first three as above, `"notation"`, `optPrecedence`,
//!   `optNamedName`, `optNamedPrio`, `many notationItem`, `darrow`, `termParser` — ten arguments.
//!
//! Source information is not reproduced: none of the readers of these trees looks at it.
//! Identifiers a quotation introduces (`term` in `` `(stx| term $[:$prec?]?) ``, `group`, `lhs`,
//! `rhs`, `arg`) carry macro scopes in Lean; every reader of them here erases macro scopes or
//! does not read their name (`mkNameFromParserSyntax` skips identifiers), so they are built
//! without scopes.

use crate::name::Name;
use crate::parser::Prio;
use crate::syntax::{kinds, Syntax};
use std::sync::OnceLock;

/// The node kinds the built trees use.
pub struct QuoteKinds {
    /// `Lean.Parser.Command.syntax`.
    pub syntax: Name,
    /// `Lean.Parser.Command.notation`.
    pub notation: Name,
    /// `Lean.Parser.precedence` (`":" >> precedenceParser maxPrec`).
    pub precedence: Name,
    /// `Lean.Parser.Command.namedPrio`.
    pub named_prio: Name,
    /// `Lean.Parser.Command.identPrec`.
    pub ident_prec: Name,
    /// `Lean.Parser.Syntax.cat`.
    pub stx_cat: Name,
    /// `Lean.Parser.Syntax.atom`.
    pub stx_atom: Name,
    /// `Lean.Parser.Syntax.unary`.
    pub stx_unary: Name,
    /// `Lean.Parser.Term.app`.
    pub app: Name,
    /// `Lean.Parser.Term.attributes`.
    pub attributes: Name,
    /// `Lean.Parser.Term.attrInstance`.
    pub attr_instance: Name,
    /// `Lean.Parser.Term.attrKind`.
    pub attr_kind: Name,
    /// `Lean.Parser.Attr.simple`.
    pub attr_simple: Name,
}

/// The kinds of [`QuoteKinds`].
pub fn quote_kinds() -> &'static QuoteKinds {
    static CELL: OnceLock<QuoteKinds> = OnceLock::new();
    CELL.get_or_init(|| QuoteKinds {
        syntax: Name::dotted("Lean.Parser.Command.syntax"),
        notation: Name::dotted("Lean.Parser.Command.notation"),
        precedence: Name::dotted("Lean.Parser.precedence"),
        named_prio: Name::dotted("Lean.Parser.Command.namedPrio"),
        ident_prec: Name::dotted("Lean.Parser.Command.identPrec"),
        stx_cat: Name::dotted("Lean.Parser.Syntax.cat"),
        stx_atom: Name::dotted("Lean.Parser.Syntax.atom"),
        stx_unary: Name::dotted("Lean.Parser.Syntax.unary"),
        app: Name::dotted("Lean.Parser.Term.app"),
        attributes: Name::dotted("Lean.Parser.Term.attributes"),
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
    })
}

/// An atom.
pub fn atom(s: &str) -> Syntax {
    Syntax::mk_atom(s)
}

/// A null node.
pub fn null(args: Vec<Syntax>) -> Syntax {
    Syntax::mk_null_node(args)
}

/// `quote (n : Nat)` (`Lean.Syntax.mkNumLit (toString n)`): a `num` literal.
pub fn num_lit(n: u64) -> Syntax {
    Syntax::mk_node(kinds::num_lit().clone(), vec![atom(&n.to_string())])
}

/// `ident` (`mkIdent n`).
pub fn ident(n: &str) -> Syntax {
    Syntax::mk_ident(Name::mk_simple(n))
}

/// `«precedence»`: `":" prec`.
pub fn precedence(prec: Syntax) -> Syntax {
    Syntax::mk_node(quote_kinds().precedence.clone(), vec![atom(":"), prec])
}

/// `$[: $prec?]?` (`optPrecedence`): the optional node around [`precedence`].
pub fn opt_precedence(prec: Option<Syntax>) -> Syntax {
    null(prec.map(precedence).into_iter().collect())
}

/// `(priority := $(quote prio):num)` (`optNamedPrio` with a value): `namedPrio` is `atomic (" ("
/// >> nonReservedSymbol "priority") >> " := " >> withoutPosition priorityParser >> ")"`.
pub fn named_prio_num(prio: Prio) -> Syntax {
    null(vec![Syntax::mk_node(
        quote_kinds().named_prio.clone(),
        vec![
            atom("("),
            atom("priority"),
            atom(":="),
            num_lit(u64::from(prio)),
            atom(")"),
        ],
    )])
}

/// `` `(stx| term $[:$prec?]?) ``: the category item `term` with the optional precedence node
/// `opt_prec` (`optPrecedence`, kept as written).
pub fn stx_term_cat(opt_prec: Syntax) -> Syntax {
    Syntax::mk_node(quote_kinds().stx_cat.clone(), vec![ident("term"), opt_prec])
}

/// `` `(stx| $s:str) ``: the `Syntax.atom` item around the string literal `s`.
pub fn stx_atom(s: Syntax) -> Syntax {
    Syntax::mk_node(quote_kinds().stx_atom.clone(), vec![s])
}

/// `` `(stx| alias($p)) ``: `Lean.Parser.Syntax.unary` = `ident "(" many1 stx ")"`, the `many1`
/// holding the one item.
pub fn stx_unary(alias: &str, p: Syntax) -> Syntax {
    Syntax::mk_node(
        quote_kinds().stx_unary.clone(),
        vec![ident(alias), atom("("), null(vec![p]), atom(")")],
    )
}

/// `identPrec`: `ident optPrecedence`.
pub fn ident_prec(id: Syntax, opt_prec: Syntax) -> Syntax {
    Syntax::mk_node(quote_kinds().ident_prec.clone(), vec![id, opt_prec])
}

/// `` `($f $args*) `` (`Term.app`): the function and the null node of the arguments.
pub fn app(f: Syntax, args: Vec<Syntax>) -> Syntax {
    Syntax::mk_node(quote_kinds().app.clone(), vec![f, null(args)])
}

/// The parts of a `syntax` command as Lean's quotations fill them.
#[derive(Clone, Debug)]
pub struct SyntaxCommandParts {
    /// `$[$doc?:docComment]?`: the optional node of the doc comment.
    pub doc: Syntax,
    /// `$[@[$attrs?,*]]?`: the optional node of `Term.attributes`.
    pub attrs: Syntax,
    /// `$attrKind:attrKind`.
    pub attr_kind: Syntax,
    /// `$[: $prec?]?`: the optional node of `«precedence»`.
    pub prec: Syntax,
    /// `$[(name := $name?)]?`: the optional node of `namedName`.
    pub name: Syntax,
    /// The optional node of `namedPrio`: `(priority := $(quote prio))` as `macro`, `elab` and
    /// `notation` quote the evaluated priority ([`named_prio_num`]), or the node as written
    /// (`notation3` passes `$(prio?)?` on).
    pub prio: Syntax,
    /// `$[$stxParts]*`.
    pub items: Vec<Syntax>,
    /// `$cat`: the category identifier.
    pub cat: Syntax,
}

/// The tree of `$[doc]? $[@[attrs]]? $attrKind syntax $[: prec]? $[(name := n)]? $[(priority :=
/// p)]? $[items]* : $cat`.
pub fn syntax_command(parts: SyntaxCommandParts) -> Syntax {
    Syntax::mk_node(
        quote_kinds().syntax.clone(),
        vec![
            parts.doc,
            parts.attrs,
            parts.attr_kind,
            atom("syntax"),
            parts.prec,
            parts.name,
            parts.prio,
            null(parts.items),
            atom(":"),
            parts.cat,
        ],
    )
}

/// The parts of a `notation` command as the mixfix macro fills them.
#[derive(Clone, Debug)]
pub struct NotationCommandParts {
    /// The optional node of the doc comment.
    pub doc: Syntax,
    /// The optional node of `Term.attributes`.
    pub attrs: Syntax,
    /// `Term.attrKind`.
    pub attr_kind: Syntax,
    /// `$[: $prec?]?`.
    pub prec: Syntax,
    /// `$[(name := $name)]?`.
    pub name: Syntax,
    /// `$[(priority := $prio)]?` (kept as written).
    pub prio: Syntax,
    /// The notation items.
    pub items: Vec<Syntax>,
    /// The right-hand side.
    pub rhs: Syntax,
}

/// The tree of `$[doc]? $[@[attrs]]? $attrKind notation $[: prec]? $[(name := n)]? $[(priority
/// := p)]? $items* => $rhs`.
pub fn notation_command(parts: NotationCommandParts) -> Syntax {
    Syntax::mk_node(
        quote_kinds().notation.clone(),
        vec![
            parts.doc,
            parts.attrs,
            parts.attr_kind,
            atom("notation"),
            parts.prec,
            parts.name,
            parts.prio,
            null(parts.items),
            atom("=>"),
            parts.rhs,
        ],
    )
}

/// `mkAttrKindGlobal` (`Lean/Parser/Term.lean`): the `attrKind` node without a keyword.
pub fn attr_kind_global() -> Syntax {
    Syntax::mk_node(quote_kinds().attr_kind.clone(), vec![null(Vec::new())])
}
