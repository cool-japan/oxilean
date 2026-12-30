//! **The types of a template's antiquotations** (step S4w, part B, entry S4w-90): the coercions
//! Lean puts in when it elaborates the right-hand side of a `macro`, or why there is none.
//!
//! `elabMacro` writes a `macro_rules` whose pattern gives each variable a type
//! ([`super::macro_arg::variable_type`]), and `quoteSyntax` wants, at each place of the
//! quotation, a type of the place (`Lean/Elab/Quotation.lean`). The places where a term of the
//! template is read, each with its cell of real Lean:
//!
//! | place | wanted | cells |
//! |---|---|---|
//! | `$t`, `$t:k`, `$(e)` (lines 137-138) | `TSyntax ks`, `ks` the kinds of the place, more than one for a choice | `p11_type_category`, `p11_type_term`, `p11_type_decl_id` |
//! | `$t*` (line 163) | `TSyntaxArray ks` | `p11_type_many` |
//! | `$t,*` (lines 164-166) | `TSepArray ks sep` | `p11_type_sep_by` |
//! | `$t ?` (lines 160-162; only a variable whose name ends in `?` or a term in parentheses can stand there) | `Option (TSyntax ks)` | none: the second is not instantiated |
//! | `t.getId` in a term | `TSyntax ident` (`TSyntax.getId`), or `Syntax` | `p11_type_get_id` |
//! | `mkIdent n`, `quote v` in a term | their own type, `TSyntax ident`; `TSyntax k` with `Quote α k` (`Init/Meta/Defs.lean`, lines 1426-1454) | `p11_type_mk_ident`, `p11_type_quote` |
//!
//! A token antiquotation, an antiquotation splice `$[…]` and a nested quotation are not
//! instantiated anyway ([`TemplateError::Splice`], [`TemplateError::NestedQuotation`]).
//!
//! Where a coercion keeps the syntax the template stays as it is; where it puts a node around it
//! ([`super::coercions`]) the node goes into the template. Where the port shows none, the template
//! is not instantiated ([`TemplateError::AntiquotType`]): Lean has refused the `macro_rules`, or a
//! coercion makes something the port does not make (the separators of an array).

use super::cmd_macro::TemplateError;
use super::coercions::{fill, Coerced};
use super::macro_eval::{term_type, Func, TermType};
use crate::name::Name;
use crate::syntax::{kinds, Syntax};
use std::collections::HashMap;

/// The type Lean gives a pattern variable (`getHeadInfo`, `Lean/Elab/Quotation.lean`, lines
/// 353-406).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VarType {
    /// `Syntax`: a token.
    Token,
    /// `TSyntax k`.
    One(Name),
    /// `Option (TSyntax k)`.
    Optional(Name),
    /// `TSyntaxArray k`.
    Many(Name),
    /// `TSepArray k sep`.
    SepBy {
        /// The kind of an element.
        kind: Name,
        /// The separator.
        sep: String,
        /// `allowTrailingSep`.
        trailing: bool,
    },
}

/// What the types of a template are decided with.
pub(super) struct Types<'a> {
    /// The pattern variables whose type is known.
    pub(super) vars: &'a HashMap<Name, VarType>,
    /// The functions of the antiquotation terms.
    pub(super) funcs: &'a HashMap<Name, Func>,
    /// [`super::coercions::coerce`] where the macro is defined.
    pub(super) coerce: &'a Coerce<'a>,
}

/// The question whether `TSyntax k` (`None`: `Syntax`) coerces to the kinds of a place.
type Coerce<'a> = dyn Fn(Option<&Name>, &[Name]) -> Option<Coerced> + 'a;

impl Types<'_> {
    /// The template with the coercions Lean puts in. Only for one whose antiquotations are
    /// checked: none is escaped, none is a splice but a suffix splice in a null node.
    pub(super) fn template(&self, stx: &Syntax) -> Result<Syntax, TemplateError> {
        let Syntax::Node(node) = stx else {
            return Ok(stx.clone());
        };
        if stx.is_antiquots() {
            return self.antiquotation(stx);
        }
        let in_null = node.kind == *kinds::null();
        let mut args = Vec::with_capacity(node.args.len());
        for arg in node.args.iter() {
            args.push(if in_null && arg.is_antiquot_suffix_splice() {
                self.suffix_splice(arg)?;
                arg.clone()
            } else {
                self.template(arg)?
            });
        }
        Ok(Syntax::node(node.info, node.kind.clone(), args))
    }

    /// `$t`: `@TSyntax.raw ks t`.
    fn antiquotation(&self, stx: &Syntax) -> Result<Syntax, TemplateError> {
        let antiquot = stx.get_canonical_antiquot();
        let term = antiquot.get_arg(2);
        let place = place_kinds(stx);
        let error = || mismatch(term, &place);
        let from = match term_type(term, self.vars, self.funcs, &|k| self.names(k)) {
            Some(TermType::Var(VarType::One(k))) => Some(k),
            Some(TermType::Quote(k)) if place.len() == 1 => Some(k),
            Some(TermType::Var(VarType::Token)) => None,
            _ => return Err(error()),
        };
        match (self.coerce)(from.as_ref(), &place).ok_or_else(error)? {
            Coerced::Same => Ok(stx.clone()),
            Coerced::Tree(tree) => {
                // The antiquotation of the term's own kind, in the node Lean puts around it.
                let kind = Name::mk_str(&from.unwrap_or_default(), "antiquot");
                let own = Syntax::mk_node(kind, antiquot.get_args().to_vec());
                Ok(fill(&tree, &own))
            }
        }
    }

    /// Whether `TSyntax.getId` takes a variable of the type `TSyntax k`.
    fn names(&self, k: &Name) -> bool {
        let ident = std::slice::from_ref(kinds::ident());
        matches!((self.coerce)(Some(k), ident), Some(Coerced::Same))
    }

    /// `$t*`, `$t,*`, `$t ?`: whether the children of what is bound to `t` are what Lean puts
    /// there.
    fn suffix_splice(&self, splice: &Syntax) -> Result<(), TemplateError> {
        let inner = splice.get_arg(0);
        let term = inner.get_canonical_antiquot().get_arg(2);
        let place = place_kinds(inner);
        let elements_stay =
            |k: &Name| matches!((self.coerce)(Some(k), &place), Some(Coerced::Same));
        let suffix = splice.antiquot_suffix_splice();
        let is = |kind: &str| suffix.is_some_and(|k| k.eq_str(kind));
        let found = match term {
            Syntax::Ident(id) => self.vars.get(&id.val),
            _ => None,
        };
        let stays = match found {
            Some(VarType::Optional(k)) => is("optional") && elements_stay(k),
            Some(VarType::Many(k)) => is("many") && elements_stay(k),
            Some(VarType::SepBy {
                kind,
                sep,
                trailing,
            }) => {
                // `getSepFromSplice`: the suffix without its `*`. The same type is the same
                // value; another kind goes over `getElems` and `ofElems` (`Init/Meta/Defs.lean`,
                // lines 856 and 1602), which drop a separator at the end.
                let written = match splice.get_arg(1) {
                    Syntax::Atom(a) => a.val.strip_suffix('*'),
                    _ => None,
                };
                let same_type = place == std::slice::from_ref(kind);
                is("sepBy")
                    && written == Some(sep.as_str())
                    && (same_type || (!trailing && elements_stay(kind)))
            }
            Some(VarType::Token | VarType::One(_)) | None => false,
        };
        if stays {
            Ok(())
        } else {
            Err(mismatch(term, &place))
        }
    }
}

/// `antiquotKinds` without the marks of pseudo kinds.
fn place_kinds(stx: &Syntax) -> Vec<Name> {
    stx.antiquot_kinds().into_iter().map(|(k, _)| k).collect()
}

fn mismatch(term: &Syntax, place: &[Name]) -> TemplateError {
    let term = match term {
        Syntax::Ident(id) => id.val.to_string(),
        _ => term.get_kind().to_string(),
    };
    let place: Vec<String> = place.iter().map(Name::to_string).collect();
    TemplateError::AntiquotType {
        term,
        place: place.join(", "),
    }
}
