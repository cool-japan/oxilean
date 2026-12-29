//! **The local declarations a structure's parent can resolve to** (step S4v, eighth run,
//! finding A-H6b of the check of the seventh run and the search of its class): Lean's
//! `resolveName` asks the local context before the global names (`resolveLocalName`,
//! `Lean/ResolveName.lean:477-604`, called by `Term.resolveName`,
//! `Lean/Elab/Term/TermElabM.lean:2313`), and the parents of a `structure` are elaborated with
//! these locals in scope:
//! - the structure being declared and the other elements of its `mutual` block (auxiliary
//!   declarations; [`aux_local_matches`]). `structure P extends P` finds itself, and Lean skips
//!   that parent with a warning (`withParents`, `Lean/Elab/Structure.lean:877-880`; real Lean:
//!   `pl_gen_selfparent`); another element of the block makes it refuse the block (`:881-882`);
//! - the binders of the header, the section variables, the auto-bound names of the header, and
//!   the fields and projections of the parents before it ([`HeaderNames`]): an ordinary local
//!   at ANY prefix of the identifier wins outright, so `h.Foo` with a local `h : C` is a field
//!   of `C` and not the constant `h.Foo` (real Lean: `pl_gen_parentbinder`,
//!   `pl_gen_parentvar`, `pl_gen_parentfield`), and an atomic local can coerce to a structure
//!   (`pl_gen_parentcoe`). The port reads the names of these locals, never their types: where
//!   one can match, the structure gets no record (the wide rule).

use super::DeclaredName;
use crate::command::names::private_to_user_name;
use crate::name::{Name, NameView};
use crate::syntax::Syntax;
use std::collections::BTreeSet;

/// The names written in declaration headers or `variable` commands, macro scopes erased.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HeaderNames {
    /// The names bound by the binders.
    pub(super) binders: BTreeSet<Name>,
    /// Every identifier, those of the binder types included: one that names no constant is
    /// auto-bound (`Lean/Elab/AutoBound.lean`) and is then a local too.
    pub(super) idents: BTreeSet<Name>,
    /// A macro or elaborator from outside the toolchain can have rewritten the binders of a
    /// `variable` command in force: a name it makes up can be bound, or auto-bound, and the
    /// text does not show it (real Lean: `pl_gen_parentautovar`).
    pub(super) hidden: bool,
}

impl HeaderNames {
    /// Whether no binder was read.
    pub(super) fn is_empty(&self) -> bool {
        !self.hidden && self.binders.is_empty() && self.idents.is_empty()
    }

    /// The names of both.
    pub(super) fn extend(&mut self, other: HeaderNames) {
        self.binders.extend(other.binders);
        self.idents.extend(other.idents);
        self.hidden |= other.hidden;
    }

    /// Adds the names of a signature or of the binders of a `variable` command: of a
    /// `bracketedBinder` (`Lean/Parser/Term.lean`: `explicitBinder`, `implicitBinder`,
    /// `strictImplicitBinder`, `instBinder`) the binder's own names, of any other form every
    /// identifier.
    pub(super) fn read(&mut self, stx: &Syntax) {
        if stx.is_ident() {
            let n = stx.get_id().erase_macro_scopes();
            self.binders.insert(n.clone());
            self.idents.insert(n);
            return;
        }
        let known = [
            "Lean.Parser.Term.explicitBinder",
            "Lean.Parser.Term.implicitBinder",
            "Lean.Parser.Term.strictImplicitBinder",
            "Lean.Parser.Term.instBinder",
        ]
        .iter()
        .any(|k| stx.is_of_kind(&Name::dotted(k)));
        if known {
            for id in stx.get_arg(1).top_down(false).filter(|s| s.is_ident()) {
                self.binders.insert(id.get_id().erase_macro_scopes());
            }
            for id in stx.top_down(false).filter(|s| s.is_ident()) {
                self.idents.insert(id.get_id().erase_macro_scopes());
            }
        } else {
            for a in stx.get_args() {
                self.read(a);
            }
        }
    }

    /// Whether a local of these names can match the prefix `p` of a parent's identifier.
    /// `whole`: `p` is the whole identifier. An auto-bound name is then left out: it is one only
    /// when the identifier names no constant, and then the parent is that local, whose type is a
    /// sort (`extends` fails and Lean holds no structure of the name) or needs a coercion to a
    /// sort of a foreign instance (a gap of the driver's plain context). Binders a macro can have
    /// written ([`Self::hidden`]) can match anything.
    pub(super) fn may_bind(&self, p: &Name, whole: bool) -> bool {
        self.hidden || self.binders.contains(p) || (!whole && self.idents.contains(p))
    }
}

/// The names of the header of the declaration `stx` (its `optDeclSig`: the binders and the
/// type).
pub(super) fn header_names(stx: &Syntax) -> HeaderNames {
    let mut names = HeaderNames::default();
    names.read(stx.get_arg(1).get_arg(2));
    names
}

/// The short name `mkDeclName` (`Lean/Elab/DeclModifiers.lean:266-292`) gives the declaration
/// `d` in the namespace `curr`: the user name of its local declaration. `_root_.A.S`: `S`; a
/// `protected` declaration: the last component of its namespace before it (`M.P`); else the name
/// as written.
pub(super) fn declared_local_name(curr: &Name, d: &DeclaredName) -> Name {
    local_name(curr, &d.name, d.protected)
}

/// [`declared_local_name`] on the name alone.
fn local_name(curr: &Name, name: &Name, protected: bool) -> Name {
    let root = Name::mk_simple("_root_");
    let (ns, short) = if root.is_prefix_of(name) {
        let short = name.last_str().map(Name::mk_simple).unwrap_or_default();
        let ns = name.get_prefix();
        (ns.replace_prefix(&root, &Name::anonymous()), short)
    } else {
        (curr.clone(), name.clone())
    };
    match ns.view() {
        NameView::Str(_, s) if protected => Name::mk_simple(s).append(&short),
        _ => short,
    }
}

/// The namespace the body of the definition `def written` is elaborated in, which a command
/// writes in the namespace `curr`, and the local declaration the body sees for the definition
/// itself: [`declaration_locals`] where there is no tree. `full` is the constant's user name.
pub(crate) fn written_definition_local(
    curr: &Name,
    written: &Name,
    full: Name,
) -> (Name, (Name, Name)) {
    let (ns, name) = match super::decls::declared_namespace(written) {
        Some((pre, name)) => (curr.append(&pre), name),
        None => (curr.clone(), written.clone()),
    };
    let short = local_name(&ns, &name, false);
    (ns, (short, full))
}

/// Whether the auxiliary declaration `short` of the constant `full` (a user name) matches the
/// whole identifier `given` in the namespace `curr` (`matchAuxRecDecl?` of `resolveLocalName`,
/// `Lean/ResolveName.lean:495-572`, and the exact second search, `:584-588`).
///
/// A match on a PREFIX of the identifier needs no answer here: an auxiliary declaration with a
/// component left over loses to a global constant with fewer left (`:619-624`), and the port
/// follows a parent only where the global resolution leaves none.
pub(super) fn aux_local_matches(curr: &Name, short: &Name, full: &Name, given: &Name) -> bool {
    if short == given {
        return true;
    }
    if curr.is_prefix_of(full) {
        return short.is_suffix_of(given) && given.is_suffix_of(full);
    }
    let mut ns = curr.clone();
    loop {
        if ns.append(given) == *full {
            return true;
        }
        if !ns.is_str() {
            return false;
        }
        ns = ns.get_prefix();
    }
}

/// The local declarations the BODY of the definition `stx` sees for the definitions being
/// elaborated (`Term.withAuxDecl`, `Lean/Elab/MutualDef.lean`), as (short name, full user name):
/// those of every element of its `mutual` block (`mutual`), else its own, in the namespace
/// `expandNamespacedDeclaration` opens for it. `curr` is the namespace of the command.
pub(crate) fn declaration_locals(
    curr: &Name,
    stx: &Syntax,
    mutual: Option<&[(Name, Name)]>,
) -> Vec<(Name, Name)> {
    if let Some(block) = mutual {
        return block.to_vec();
    }
    super::declared_names(stx)
        .into_iter()
        .filter_map(|d| {
            let full = super::full_declared_name(curr, &d)?;
            let (ns, d) = match super::decls::declared_namespace(&d.name) {
                Some((pre, name)) => (curr.append(&pre), DeclaredName { name, ..d }),
                None => (curr.clone(), d),
            };
            Some((declared_local_name(&ns, &d), full))
        })
        .collect()
}

/// The constants an identifier denotes and the fields each leaves, as
/// [`crate::env::resolve_global_name`] answers.
pub(crate) type GlobalAnswer<'a> = &'a dyn Fn(&Name) -> Vec<(Name, Vec<String>)>;

/// The [`GlobalAnswer`] of a caller that has none, or whose answer is in doubt.
pub(crate) fn no_global_answer(_id: &Name) -> Vec<(Name, Vec<String>)> {
    Vec::new()
}

/// Whether the identifier `id` of a term elaborated in the namespace `ns` can name one of the
/// local declarations `locals`, whole or with a field access.
///
/// They stand for constants that are still being defined, so they compete with the constants
/// (the end of `loop` in `resolveLocalName`, `Lean/ResolveName.lean:610-625`): the longest prefix
/// of `id` that matches one counts, and with no component left over the local wins. With some
/// left, **any constant that leaves fewer wins**: in `def f := .. f.alts ..` the identifier is
/// the constant `f.alts`, where there is one, and the field `alts` of the local where there is
/// none (real Lean: `p11_longer_body`, `p11_longer_item`; `p11_longer_body_behind`).
///
/// `global` is the answer the caller has for `id`, macro scopes included; an empty one, or one
/// in doubt, leaves the local in question. The constants of `locals` themselves do not count:
/// Lean adds none of them before the last body of the block is elaborated
/// (`Lean/Elab/MutualDef.lean:1402`, `:1448`), and where one stands from an earlier command Lean
/// refuses the block for its name.
///
/// Wider than Lean: a parameter of the same name wins there, and the names are compared without
/// the scopes a macro's template put on them. (A match Lean does not have is never shorter than
/// Lean's, so a constant that wins here wins there.)
pub(crate) fn may_name_local(
    ns: &Name,
    locals: &[(Name, Name)],
    id: &Name,
    global: GlobalAnswer<'_>,
) -> bool {
    let plain =
        |(short, full): &(Name, Name)| (short.erase_macro_scopes(), full.erase_macro_scopes());
    let locals: Vec<(Name, Name)> = locals.iter().map(plain).collect();
    let mut p = id.erase_macro_scopes();
    let mut left = 0;
    while !p.is_anonymous() {
        if locals
            .iter()
            .any(|(short, full)| aux_local_matches(ns, short, full, &p))
        {
            let of_block = |n: &Name| {
                let n = private_to_user_name(n).erase_macro_scopes();
                locals.iter().any(|(_, full)| *full == n)
            };
            return left == 0
                || !global(id)
                    .iter()
                    .any(|(n, fields)| fields.len() < left && !of_block(n));
        }
        p = p.get_prefix();
        left += 1;
    }
    false
}

/// Whether an identifier of the term `body` can name one of `locals` ([`may_name_local`]). The
/// identifier of `.id` (`Lean.Parser.Term.dotIdent`) is left out: Lean looks it up below the
/// expected type's name, the global constants before the local declarations
/// (`resolveDottedIdentFn`, `Lean/Elab/App.lean:2055-2065`), so `def superscript … :=
/// Superscript.scriptParser .superscript …` (`Mathlib/Util/Superscript.lean:246`) does not name
/// itself.
pub(crate) fn body_may_name_local(
    ns: &Name,
    locals: &[(Name, Name)],
    body: &Syntax,
    global: GlobalAnswer<'_>,
) -> bool {
    let dot_ident = Name::dotted("Lean.Parser.Term.dotIdent");
    let mut stack = vec![body];
    while let Some(s) = stack.pop() {
        if s.is_ident() {
            if may_name_local(ns, locals, s.get_id(), global) {
                return true;
            }
        } else if !s.is_of_kind(&dot_ident) {
            stack.extend(s.get_args());
        }
    }
    false
}
