//! **The core macro rules of the category `stx`** (C-e): what `Term.expandMacro?` gives for the
//! syntax kinds that `toParserDescr` does not handle itself.
//!
//! The rules are core's (`Init/Notation.lean`, lines 212-258); no file of the pinned Mathlib or
//! of its packages declares a parser or `macro_rules` in `stx` (the census of task 4.1 counts
//! 0). Each expansion builds the node the quotation of the rule builds, so that
//! [`super::descr`] reads it at the same argument positions as user-written syntax:
//!
//! | kind (written) | expansion |
//! |---|---|
//! | `«stx_+»` (`p+`) | `many1(p)` |
//! | `«stx_*»` (`p*`) | `many(p)` |
//! | `stx_?` (`p?`) | `optional(p)` |
//! | `«stx_<|>_»` (`p <|> q`) | `orelse(p, q)` |
//! | `«stx_,*»` (`p,*`) | `sepBy(p, ",", ", ")` |
//! | `«stx_,+»` (`p,+`) | `sepBy1(p, ",", ", ")` |
//! | `«stx_,*,?»` (`p,*,?`) | `sepBy(p, ",", ", ", allowTrailingSep)` |
//! | `«stx_,+,?»` (`p,+,?`) | `sepBy1(p, ",", ", ", allowTrailingSep)` |
//! | `stx!_` (`!p`) | `notFollowedBy(p)` |
//!
//! In `orelse($p₁, $p₂)` each antiquotation fills a `many1 syntaxParser`, so each argument
//! is a null node holding the one item; `processAlias` relies on that (#1275).

use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::OnceLock;

/// The node kinds of the `stx` category's parsers and macros.
pub struct StxKinds {
    /// `Lean.Parser.Syntax.paren`.
    pub paren: Name,
    /// `Lean.Parser.Syntax.cat`.
    pub cat: Name,
    /// `Lean.Parser.Syntax.unary`.
    pub unary: Name,
    /// `Lean.Parser.Syntax.binary`.
    pub binary: Name,
    /// `Lean.Parser.Syntax.sepBy`.
    pub sep_by: Name,
    /// `Lean.Parser.Syntax.sepBy1`.
    pub sep_by1: Name,
    /// `Lean.Parser.Syntax.atom`.
    pub atom: Name,
    /// `Lean.Parser.Syntax.nonReserved`.
    pub non_reserved: Name,
    /// `Lean.Parser.Syntax.unicodeAtom`.
    pub unicode_atom: Name,
    /// `«stx_+»`.
    pub many1: Name,
    /// `«stx_*»`.
    pub many: Name,
    /// `stx_?`.
    pub optional: Name,
    /// `«stx_<|>_»`.
    pub orelse: Name,
    /// `«stx_,*»`.
    pub sep_by_comma: Name,
    /// `«stx_,+»`.
    pub sep_by1_comma: Name,
    /// `«stx_,*,?»`.
    pub sep_by_comma_trailing: Name,
    /// `«stx_,+,?»`.
    pub sep_by1_comma_trailing: Name,
    /// `stx!_`.
    pub not_followed_by: Name,
}

/// The kinds of [`StxKinds`].
pub fn stx_kinds() -> &'static StxKinds {
    static CELL: OnceLock<StxKinds> = OnceLock::new();
    CELL.get_or_init(|| StxKinds {
        paren: Name::dotted("Lean.Parser.Syntax.paren"),
        cat: Name::dotted("Lean.Parser.Syntax.cat"),
        unary: Name::dotted("Lean.Parser.Syntax.unary"),
        binary: Name::dotted("Lean.Parser.Syntax.binary"),
        sep_by: Name::dotted("Lean.Parser.Syntax.sepBy"),
        sep_by1: Name::dotted("Lean.Parser.Syntax.sepBy1"),
        atom: Name::dotted("Lean.Parser.Syntax.atom"),
        non_reserved: Name::dotted("Lean.Parser.Syntax.nonReserved"),
        unicode_atom: Name::dotted("Lean.Parser.Syntax.unicodeAtom"),
        many1: Name::mk_simple("stx_+"),
        many: Name::mk_simple("stx_*"),
        optional: Name::mk_simple("stx_?"),
        orelse: Name::mk_simple("stx_<|>_"),
        sep_by_comma: Name::mk_simple("stx_,*"),
        sep_by1_comma: Name::mk_simple("stx_,+"),
        sep_by_comma_trailing: Name::mk_simple("stx_,*,?"),
        sep_by1_comma_trailing: Name::mk_simple("stx_,+,?"),
        not_followed_by: Name::mk_simple("stx!_"),
    })
}

/// The kinds the macro port keys on (all in the category `stx`).
pub fn keyed_kinds() -> Vec<&'static Name> {
    let k = stx_kinds();
    vec![
        &k.many1,
        &k.many,
        &k.optional,
        &k.orelse,
        &k.sep_by_comma,
        &k.sep_by1_comma,
        &k.sep_by_comma_trailing,
        &k.sep_by1_comma_trailing,
        &k.not_followed_by,
    ]
}

fn atom(s: &str) -> Syntax {
    Syntax::mk_atom(s)
}

fn null(args: Vec<Syntax>) -> Syntax {
    Syntax::mk_null_node(args)
}

/// A `str` literal node for the value `s` (`quote`, [`super::lit::mk_str_lit`]).
fn str_lit(s: &str) -> Syntax {
    super::lit::mk_str_lit(s)
}

/// `alias(p)`: `Lean.Parser.Syntax.unary` = ident, "(", many1 stx, ")".
fn unary(alias: &str, p: &Syntax) -> Syntax {
    Syntax::mk_node(
        stx_kinds().unary.clone(),
        vec![
            Syntax::mk_ident(Name::mk_simple(alias)),
            atom("("),
            null(vec![p.clone()]),
            atom(")"),
        ],
    )
}

/// `alias(p, q)`: `Lean.Parser.Syntax.binary` = ident, "(", many1 stx, ", ", many1 stx, ")".
fn binary(alias: &str, p: &Syntax, q: &Syntax) -> Syntax {
    Syntax::mk_node(
        stx_kinds().binary.clone(),
        vec![
            Syntax::mk_ident(Name::mk_simple(alias)),
            atom("("),
            null(vec![p.clone()]),
            atom(", "),
            null(vec![q.clone()]),
            atom(")"),
        ],
    )
}

/// `sepBy(x, ",", ", "[, allowTrailingSep])` or `sepBy1(…)`: "sepBy(", many1 stx, ", ", str,
/// optional (", " many1 stx), optional (", " "allowTrailingSep"), ")".
fn sep_by(one: bool, x: &Syntax, trailing: bool) -> Syntax {
    let k = stx_kinds();
    let (kind, open) = if one {
        (&k.sep_by1, "sepBy1(")
    } else {
        (&k.sep_by, "sepBy(")
    };
    let psep = Syntax::mk_node(k.atom.clone(), vec![str_lit(", ")]);
    let allow = if trailing {
        null(vec![atom(", "), atom("allowTrailingSep")])
    } else {
        null(vec![])
    };
    Syntax::mk_node(
        kind.clone(),
        vec![
            atom(open),
            null(vec![x.clone()]),
            atom(", "),
            str_lit(","),
            null(vec![atom(", "), null(vec![psep])]),
            allow,
            atom(")"),
        ],
    )
}

/// The expansion of a core `stx` macro, `None` when `stx` is not one of them.
pub fn expand(stx: &Syntax) -> Option<Syntax> {
    let k = stx_kinds();
    let kind = stx.get_kind();
    let p = stx.get_arg(0);
    Some(if kind == k.many1 {
        unary("many1", p)
    } else if kind == k.many {
        unary("many", p)
    } else if kind == k.optional {
        unary("optional", p)
    } else if kind == k.orelse {
        binary("orelse", p, stx.get_arg(2))
    } else if kind == k.sep_by_comma {
        sep_by(false, p, false)
    } else if kind == k.sep_by1_comma {
        sep_by(true, p, false)
    } else if kind == k.sep_by_comma_trailing {
        sep_by(false, p, true)
    } else if kind == k.sep_by1_comma_trailing {
        sep_by(true, p, true)
    } else if kind == k.not_followed_by {
        unary("notFollowedBy", stx.get_arg(1))
    } else {
        return None;
    })
}
