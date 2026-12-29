//! **A rule that MAKES an attribute** (fix turn 7 of package 9 of step S4w; findings T6-1, T6-2
//! and T6-3 of the check of fix turn 6). `elabAttr` (`Lean/Elab/Attributes.lean`, lines 51-62)
//! expands the macros of an attribute's node before it takes the attribute's name, wherever
//! Lean meets the node: in the modifiers of a declaration, on a `let rec` that a template, a
//! tactic default or a stored term holds. So the attribute an entry comes from may be written
//! nowhere: `scoped macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)` turns
//! an attribute of a harmless name into `macro`, at a place that was asked before the rule was
//! in force, or that no command of the file shows.
//!
//! Therefore a rule is judged by the attribute it makes, **at its own command**, whatever its
//! order, its attribute kind (`local`, `scoped`), its module and its later activation
//! ([`attribute_made`], the one function that decides it):
//!
//! | The rule makes an attribute when | |
//! |---|---|
//! | the kind it is written for is one of the category `attr` | `macro … : attr`; the kind of a pattern's quotation; `(kind := k)` as `resolveSyntaxKind` resolves it, the parsers of every scope counted |
//! | its right side is the quotation of an attribute | by the NODE: `` `(attr| …) ``, `` `(Lean.Parser.Attr.macro| …) ``, an antiquotation that stands for one |
//! | one of the two cannot be told | an antiquotation in the place of the category or the kind, a kind that does not resolve, a pattern that is no quotation |
//!
//! Such a rule is user code in force, unless its right side is exactly one attribute, written
//! out, of class N of the door table (Lean evaluates nothing of the user for it), without an
//! attribute inside it and without an antiquotation that may stand for one
//! ([`written_harmless`]). Parser attributes are not exempt: the port follows one from the
//! declaration that carries it, and a rule shows no declaration. An attribute of class
//! `R-if-simproc` (`simp`) is not of class N here: the rule does not say what it is put on.
//!
//! With that, an attribute node that Lean expands gives a harmless attribute or was judged at
//! the rule.
//!
//! # An attribute that a rule only places
//!
//! A rule can put a node into an instance that holds no attribute of its own: a splice
//! (`` `(zzl [$xs:attrInstance,*]) => `(let rec @[$xs,*] …) ``) takes the elements of the list
//! whatever they are (`Lean/Elab/Quotation.lean`, lines 376-386: the kind goes into the type of
//! the variable, nothing is checked), and an attribute inside another one can be given back
//! alone. Hence the sentence that this module holds: **an attribute Lean applies is made by a
//! rule, or it is written in some command, and then that command asks it**, in an instance
//! ([`super::attribute_entry`]) or in none ([`outside_an_instance`]), in a command or on the
//! right side of a rule.
//!
//! In no instance every node of the category `attr` is asked, and every other node whose kind
//! ends in the name of an attribute that runs user code: `elabAttr` takes the name from the last
//! component of the kind (line 61) and looks at no category. Whether the attribute then takes
//! the node is the handler's question, by reading:
//!
//! | Handler | A node of a foreign kind |
//! |---|---|
//! | `getIdent?`, `getId`, `getPrio`, `ensureNoArgs` (`Lean/Attributes.lean`, lines 119-164): the keyed attributes (`macro`, `term_elab`; `Lean/KeyedDeclsAttribute.lean`, line 32), the parser attributes (`Lean/Parser/Extension.lean`, lines 582 and 613), `init`, the tag attributes | refused: "Unexpected attribute argument" |
//! | `doc_role` and the other parts of docstrings (`Lean/Elab/DocString.lean`, lines 983-986: `else pure decl`), `frameproc` (`Lean/Elab/Tactic/VCGen/FrameProcAttr.lean`, line 63), `simprocAttr` (`Lean/Meta/Tactic/Simp/Simproc.lean`, lines 349-354: `stx[1]` alone) | taken (`t8_role`) |
//!
//! The question does not tell the two apart: the refused ones cost a gap where Lean reports an
//! error. Not asked are the toolchain's own parsers of another category. Three end in such a
//! name (held by a unit test): `Command.macro`, which is refused, and the tactics
//! `Tactic.lia` and `Tactic.Grind.lia`, whose attribute has the handler of `grind`
//! (`Lean/Meta/Tactic/Grind/Attr.lean`, lines 385-401: `registerAttr`), which evaluates nothing
//! of the user (the door table still has `lia` as undecided: a written `@[lia]` is a gap). A name
//! that no attribute of the toolchain has is asked of the category `attr` alone: the handler of a
//! user's attribute is registered by an initializer, user code in force from the header of every
//! importer on.
//!
//! # What stays another question
//!
//! That the use of an attribute under a rule in force stays a gap
//! ([`super::attribute_as_elaborated`]) is another question: which NAME Lean applies there
//! (`ext` and `simps`-like attributes declare constants).
//!
//! The kinds of the category `attr` are its parsers' declarations (`ParserCategory.kinds`): a
//! node of another kind can come only from a parser registered by hand with `@[attr_parser]`,
//! which is user code in force itself ([`super::attribute_entry`]).

use super::{
    attribute_name, attribute_verdict, kind_is, AttrRegistration, RegistrationContext,
    ATTR_INSTANCE,
};
use crate::command::cmd_macro::{quotation_body, resolve_syntax_kind_in};
use crate::frontend::meta_marks::toolchain_module_of;
use crate::name::Name;
use crate::syntax::{kinds, Syntax};

/// The category of the attributes.
const ATTR: &str = "attr";

/// Whether something is, or may stand for, an attribute.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum IsAttr {
    /// One of the category `attr`.
    Yes,
    /// None.
    No,
    /// Not to be told.
    Unknown,
}

impl IsAttr {
    fn of(yes: bool) -> IsAttr {
        if yes {
            IsAttr::Yes
        } else {
            IsAttr::No
        }
    }

    /// The wider of two answers.
    fn or(self, other: IsAttr) -> IsAttr {
        match (self, other) {
            (IsAttr::Yes, _) | (_, IsAttr::Yes) => IsAttr::Yes,
            (IsAttr::Unknown, _) | (_, IsAttr::Unknown) => IsAttr::Unknown,
            _ => IsAttr::No,
        }
    }
}

/// Whether a node stands for an attribute or an attribute instance: by its kind; an
/// antiquotation (a splice, a choice of several) by the kinds it is of.
fn node_is_attr(stx: &Syntax, ctx: &RegistrationContext<'_>) -> IsAttr {
    let instance = Name::from_parts(&ATTR_INSTANCE);
    let of_kind = |k: &Name| IsAttr::of(k.eq_str(ATTR) || *k == instance || (ctx.is_attr_kind)(k));
    if !matches!(stx, Syntax::Node(_)) {
        return IsAttr::No;
    }
    if stx.is_of_kind(kinds::choice()) {
        return stx
            .get_args()
            .iter()
            .fold(IsAttr::No, |a, s| a.or(node_is_attr(s, ctx)));
    }
    if let Some((k, _)) = stx.antiquot_kind() {
        return if k.is_anonymous() {
            IsAttr::Unknown
        } else {
            of_kind(&k)
        };
    }
    if let Some(k) = stx
        .antiquot_splice_kind()
        .or_else(|| stx.antiquot_suffix_splice())
    {
        return of_kind(k);
    }
    of_kind(&stx.get_kind())
}

/// The content of a quotation (`` `(…) ``, `` `(cat| …) ``, `` `(k| …) ``), with whether the
/// quotation says the category `attr`; `None` when `stx` is no quotation.
fn quotation_content(stx: &Syntax) -> Option<(&Syntax, bool)> {
    let quot_kind = Name::from_parts(&[ATTR, "quot"]);
    // `` `(cat| …) `` is a node of kind `cat.quot` in one of `Term.quot`.
    let inner = match stx.get_args() {
        [one] if matches!(one, Syntax::Node(_)) && quotation_body(one).is_some() => one,
        _ => stx,
    };
    let says = stx.is_of_kind(&quot_kind) || inner.is_of_kind(&quot_kind);
    matches!(inner, Syntax::Node(_))
        .then(|| quotation_body(inner))
        .flatten()
        .map(|content| (content, says))
}

/// Whether a quotation is one of an attribute.
fn quotation_is_attr(stx: &Syntax, ctx: &RegistrationContext<'_>) -> Option<IsAttr> {
    quotation_content(stx).map(|(content, says)| {
        if says {
            IsAttr::Yes
        } else {
            node_is_attr(content, ctx)
        }
    })
}

/// Whether the kind the rule of the `at`-th right side of `cmd` is written for is one of the
/// category `attr` (the right sides in the order of [`super::rule_right_sides`]).
fn written_for(cmd: &Syntax, at: usize, ctx: &RegistrationContext<'_>) -> IsAttr {
    match cmd.get_kind().last_str() {
        // `macroTail := atomic (" : " >> ident) >> darrow >> macroRhs`
        // (`Lean/Parser/Syntax.lean`, line 118).
        Some("macro") => match cmd.get_args().last().map(|tail| tail.get_arg(1)) {
            Some(cat) if cat.is_ident() => {
                IsAttr::of(cat.get_id().erase_macro_scopes().eq_str(ATTR))
            }
            _ => IsAttr::Unknown,
        },
        Some("macro_rules") => {
            let explicit = cmd.get_args().iter().find(|a| {
                a.is_of_kind(kinds::null())
                    && a.get_args().first().is_some_and(|p| p.is_token("("))
                    && a.get_arg(1).is_token("kind")
            });
            if let Some(kind) = explicit.map(|a| a.get_arg(3)) {
                if !kind.is_ident() {
                    return IsAttr::Unknown;
                }
                // `resolveSyntaxKind` (`Lean/Elab/Syntax.lean`, line 379). A constant of an
                // import that may be no kind (`N.X.c` of `syntax X.c := …`) does not take the name
                // from the attribute's kind `X.c` for certain (step S4w, part B, entry S4w-73;
                // input `p11_attr_other_imp`).
                let (module, ns, test) = (ctx.module, ctx.namespace, ctx.is_kind);
                return resolve_syntax_kind_in(module, kind.get_id(), ns, None, test.may_hold)
                    .filter(|k| !(test.in_doubt)(k))
                    .map_or(IsAttr::Unknown, |k| IsAttr::of((ctx.is_attr_kind)(&k)));
            }
            let alt = Name::from_parts(&["Lean", "Parser", "Term", "matchAlt"]);
            let patterns = cmd
                .top_down(false)
                .filter(|n| n.is_of_kind(&alt))
                .nth(at)
                .map(|n| n.get_arg(1).get_args());
            // `"|" sepBy1 (sepBy1 term ", ") " | " " => " rhs`.
            let mut out = IsAttr::No;
            let mut any = false;
            for group in patterns.unwrap_or_default().iter().step_by(2) {
                for pattern in group.get_args().iter().step_by(2) {
                    any = true;
                    out = out.or(quotation_is_attr(pattern, ctx).unwrap_or(IsAttr::Unknown));
                }
            }
            if any {
                out
            } else {
                IsAttr::Unknown
            }
        }
        // `notation`, the mixfix commands and `binder_predicate` make their own kind, of `term`
        // or `binderPred`.
        _ => IsAttr::No,
    }
}

/// The right side of a rule without `macro`'s node around it (`macroRhs`).
fn bare(rhs: &Syntax) -> &Syntax {
    if kind_is(rhs, &["Lean", "Parser", "Command", "macroRhs"]) {
        rhs.get_arg(0)
    } else {
        rhs
    }
}

/// The attribute that IS a rule's right side (`` `(attr| …) ``): [`attribute_made`] judges it.
pub(super) fn right_side_attribute<'a>(
    rhs: &'a Syntax,
    ctx: &RegistrationContext<'_>,
) -> Option<&'a Syntax> {
    quotation_content(bare(rhs))
        .map(|(content, _)| content)
        .filter(|content| node_is_attr(content, ctx) == IsAttr::Yes)
}

/// **An attribute written in no instance**: the name `elabAttr` would take from the node `stx`
/// if a rule put it into one (the module documentation), when applying it is user code in force;
/// `None` for every other node. The attribute of an instance is [`super::attribute_entry`]'s,
/// which knows where the instance stands.
pub(super) fn outside_an_instance(stx: &Syntax, ctx: &RegistrationContext<'_>) -> Option<Name> {
    #[cfg(feature = "instrument-faults")]
    if super::planted::is(super::planted::Fault::AttributeOutsideInstanceNotAsked) {
        return None;
    }
    let kind = stx.get_kind();
    if stx.is_of_kind(kinds::null()) || stx.is_any_antiquot() {
        return None;
    }
    let name = attribute_name(stx).unwrap_or_else(Name::anonymous);
    // What a rule puts it on is a function of a `let rec`, no simproc declaration (an
    // `attribute` command that a rule makes is asked when the port has expanded the rule).
    match attribute_verdict(&name, Some(false))? {
        AttrRegistration::Runs { .. } if toolchain_module_of(&kind).is_none() => Some(name),
        _ => (ctx.is_attr_kind)(&kind).then_some(name),
    }
}

/// Whether `attr` is one attribute, written out, of class N, with no attribute inside it and no
/// antiquotation that may stand for one.
fn written_harmless(attr: &Syntax, ctx: &RegistrationContext<'_>) -> bool {
    if !matches!(attr, Syntax::Node(_))
        || attr.is_of_kind(kinds::choice())
        || attr.is_any_antiquot()
        || node_is_attr(attr, ctx) != IsAttr::Yes
    {
        return false;
    }
    attribute_name(attr).is_some_and(|name| attribute_verdict(&name, None).is_none())
        && attr
            .top_down(false)
            .skip(1)
            .all(|n| node_is_attr(n, ctx) == IsAttr::No)
}

/// **The attribute a rule makes**, as the reason of its entry; `None` when the rule makes none,
/// or exactly one harmless attribute that is written out (the module documentation). `at` is
/// the place of `rhs` among [`super::rule_right_sides`] of `cmd`. Asked by
/// [`super::registrations`] at the rule's own command, the only place where a rule is judged:
/// an importer reads the entry that is recorded there (`ModuleSummary::user_code`).
pub(super) fn attribute_made(
    cmd: &Syntax,
    at: usize,
    rhs: &Syntax,
    ctx: &RegistrationContext<'_>,
) -> Option<String> {
    #[cfg(feature = "instrument-faults")]
    if super::planted::is(super::planted::Fault::RuleAttributeNotAsked) {
        return None;
    }
    let rhs = bare(rhs);
    let target = written_for(cmd, at, ctx);
    // A right side that is no quotation is a term: `notation`'s, or code (an entry already).
    let made = quotation_is_attr(rhs, ctx).unwrap_or(IsAttr::No);
    if target == IsAttr::No && made == IsAttr::No {
        return None;
    }
    #[cfg(feature = "instrument-faults")]
    let always = super::planted::is(super::planted::Fault::RuleAttributeAlwaysEntry);
    #[cfg(not(feature = "instrument-faults"))]
    let always = false;
    let content = quotation_content(rhs).map(|(content, _)| content);
    if !always && content.is_some_and(|c| written_harmless(c, ctx)) {
        return None;
    }
    Some(match (target, made) {
        (_, IsAttr::Yes) => match content.filter(|c| !c.is_any_antiquot()) {
            Some(c) => match attribute_name(c) {
                Some(name) if !name.is_anonymous() => format!("attribute {name} on the right side"),
                _ => "attribute on the right side".to_owned(),
            },
            None => "attribute on the right side".to_owned(),
        },
        (IsAttr::Yes, _) => "rule of an attribute".to_owned(),
        _ => "may be a rule of an attribute".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::usercode::{door_table, AttrClass};

    /// The toolchain's parsers of another category than `attr` whose kind ends in the name of an
    /// attribute that runs user code: the module documentation gives the reason for each.
    #[test]
    fn toolchain_kinds_that_end_in_an_attributes_name() {
        let toolchain =
            crate::frontend::toolchain::Toolchain::shipped().expect("the shipped toolchain builds");
        // (category, kind): the builtin parsers, and those the modules register.
        let mut parsers: Vec<(Name, Name)> = toolchain
            .builtin_entries()
            .iter()
            .map(|e| (e.cat.clone(), e.decl.clone()))
            .collect();
        for m in toolchain.graph().modules() {
            for p in toolchain.summary(&m.module).iter().flat_map(|s| &s.parsers) {
                let kind = p.kind.clone().unwrap_or_else(|| p.decl.clone());
                parsers.push((p.cat.clone(), kind));
            }
        }
        let mut found = Vec::new();
        let mut attributes = 0usize;
        for (cat, kind) in parsers {
            let runs = kind.last_str().is_some_and(|last| {
                matches!(
                    door_table().attrs.get(&Name::mk_simple(last)),
                    Some(AttrClass::Runs { .. })
                )
            });
            if cat.eq_str(ATTR) {
                attributes += usize::from(runs);
            } else if runs {
                assert!(toolchain_module_of(&kind).is_some(), "{kind}");
                found.push(kind.to_string());
            }
        }
        found.sort();
        assert_eq!(
            found,
            [
                "Lean.Parser.Command.macro",
                "Lean.Parser.Tactic.Grind.lia",
                "Lean.Parser.Tactic.lia",
            ]
        );
        assert!(attributes > 10, "{attributes} attributes of class R");
    }
}
