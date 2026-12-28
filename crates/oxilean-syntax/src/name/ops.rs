//! Operations on names: prefixes and suffixes, appending, macro scopes.
//!
//! Sources: `Init/Prelude.lean` (`appendCore`, `append`, macro scopes), `Init/Meta/Defs.lean`
//! (`replacePrefix`, `eraseSuffix?`, `appendAfter`, …) and `Lean/Data/Name.lean` (`isPrefixOf`,
//! `isSuffixOf`, …). Every function was compared with real Lean (`tests/name_lean.rs`).
//!
//! # Where Lean panics
//!
//! Some of these functions `panic` in Lean on malformed input. A Lean `panic` prints a message and
//! **continues with the default value of the result type**; the functions here return that same
//! value (the anonymous name, or a view whose fields are all anonymous) and say so in their
//! documentation, so that the port computes what Lean computes.

use super::{Name, NameComponent, NameView};

/// The parts of a name that carries macro scopes (`Lean.MacroScopesView`).
///
/// A hygienic name has the form `<name>._@.(<module>.<scopes>)*.<ctx>._hyg.<scopes>`
/// (`Init/Prelude.lean`, note "Macro Scope Representation").
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MacroScopesView {
    /// The original (unhygienic) name.
    pub name: Name,
    /// The components `(<module>.<scopes>)*` of the imports, concatenated.
    pub imported: Name,
    /// The context name, a globally unique prefix.
    pub ctx: Name,
    /// The macro scopes, oldest first.
    pub scopes: Vec<u64>,
}

impl MacroScopesView {
    /// `MacroScopesView.review`: the name encoded by the view.
    pub fn review(&self) -> Name {
        if self.scopes.is_empty() {
            return self.name.clone();
        }
        let base = Name::mk_str(&self.name, "_@")
            .append_core(&self.imported)
            .append_core(&self.ctx);
        let base = Name::mk_str(&base, "_hyg");
        self.scopes
            .iter()
            .fold(base, |acc, scope| Name::mk_num(&acc, *scope))
    }
}

/// `assembleParts`: the name made of the given last components, in order.
fn assemble_parts(parts: &[NameComponent<'_>]) -> Name {
    parts.iter().fold(Name::anonymous(), |acc, part| {
        Name::mk_component(&acc, *part)
    })
}

/// `Lean.addMacroScope ctx n scp`: `n` with one more macro scope, in the context `ctx`.
pub fn add_macro_scope(ctx: &Name, n: &Name, scope: u64) -> Name {
    if n.has_macro_scopes() {
        let view = n.extract_macro_scopes();
        if view.ctx == *ctx {
            Name::mk_num(n, scope)
        } else {
            let imported = view
                .scopes
                .iter()
                .fold(view.imported.append_core(&view.ctx), |acc, s| {
                    Name::mk_num(&acc, *s)
                });
            MacroScopesView {
                name: view.name,
                imported,
                ctx: ctx.clone(),
                scopes: vec![scope],
            }
            .review()
        }
    } else {
        let base = Name::mk_str(&Name::mk_str(n, "_@").append_core(ctx), "_hyg");
        Name::mk_num(&base, scope)
    }
}

impl Name {
    /// `Name.appendCore`: `self` followed by the components of `other`, with no regard for macro
    /// scopes.
    pub fn append_core(&self, other: &Name) -> Name {
        if other.is_anonymous() {
            return self.clone();
        }
        other
            .components()
            .into_iter()
            .fold(self.clone(), |acc, c| Name::mk_component(&acc, c))
    }

    /// `Name.append`, Lean's `a ++ b` on names: appends and keeps the macro scopes of whichever
    /// argument has them at the end of the result.
    ///
    /// When **both** arguments have macro scopes Lean panics ("invalid `Name.append`, both
    /// arguments have macro scopes") and continues with the anonymous name; this function returns
    /// the anonymous name in that case (checked with real Lean).
    pub fn append(&self, other: &Name) -> Name {
        match (self.has_macro_scopes(), other.has_macro_scopes()) {
            (true, true) => Name::anonymous(),
            (true, false) => {
                let mut view = self.extract_macro_scopes();
                view.name = view.name.append_core(other);
                view.review()
            }
            (false, true) => {
                let mut view = other.extract_macro_scopes();
                view.name = self.append_core(&view.name);
                view.review()
            }
            (false, false) => self.append_core(other),
        }
    }

    /// `self ++ other` ([`Name::append`]), or `None` where BOTH names have macro scopes and Lean
    /// panics.
    ///
    /// Lean goes on with the anonymous name there, so a constant declared under such a name is
    /// anonymous and what Lean declares below it stands at the root. A caller that names a
    /// constant asks this function, never the result of [`Name::append`]: a name is anonymous for
    /// other reasons too (an `instance` without a name).
    ///
    /// ```
    /// use oxilean_syntax::name::{add_macro_scope, Name};
    /// let scoped = |s: &str| add_macro_scope(&Name::mk_simple("M"), &Name::mk_simple(s), 1);
    /// let f = Name::mk_simple("f");
    /// assert_eq!(f.joined(&scoped("go")), Some(f.append(&scoped("go"))));
    /// assert_eq!(scoped("f").joined(&scoped("go")), None);
    /// ```
    pub fn joined(&self, other: &Name) -> Option<Name> {
        if self.has_macro_scopes() && other.has_macro_scopes() {
            return None;
        }
        Some(self.append(other))
    }

    /// `Name.hasMacroScopes`: the last string component, skipping trailing numbers, is `_hyg`.
    pub fn has_macro_scopes(&self) -> bool {
        let mut current = self;
        loop {
            match current.view() {
                NameView::Str(_, s) => return s == "_hyg",
                NameView::Num(p, _) => current = p,
                NameView::Anonymous => return false,
            }
        }
    }

    /// `Name.eraseMacroScopes`: the name without its macro scopes (everything from `_@` on is
    /// dropped). A name that ends like a hygienic name but has no `_@` component becomes the
    /// anonymous name, as in Lean.
    pub fn erase_macro_scopes(&self) -> Name {
        if !self.has_macro_scopes() {
            return self.clone();
        }
        let mut current = self;
        loop {
            match current.view() {
                NameView::Str(p, s) => {
                    if s == "_@" {
                        return p.clone();
                    }
                    current = p;
                }
                NameView::Num(p, _) => current = p,
                NameView::Anonymous => return Name::anonymous(),
            }
        }
    }

    /// `Lean.extractMacroScopes`: splits a hygienic name into its parts; `view.review()` gives the
    /// name back. A name without macro scopes is returned as `name` with everything else empty.
    ///
    /// For a name that ends like a hygienic name but is not well formed (no `_@` component) Lean
    /// panics and continues with the default view; this function returns that view (all names
    /// anonymous, no scopes).
    pub fn extract_macro_scopes(&self) -> MacroScopesView {
        if !self.has_macro_scopes() {
            return MacroScopesView {
                name: self.clone(),
                ..MacroScopesView::default()
            };
        }
        // extractMacroScopesAux: the trailing numbers are the scopes, then comes `_hyg`.
        let mut scopes = Vec::new();
        let mut current = self;
        let after_hyg = loop {
            match current.view() {
                NameView::Num(p, scope) => {
                    scopes.push(scope);
                    current = p;
                }
                NameView::Str(p, _) => break p,
                NameView::Anonymous => return MacroScopesView::default(),
            }
        };
        scopes.reverse();
        // extractMainModule: string components up to `_@` (then there are no imports) or up to
        // the first number (then the imports follow, towards the root).
        let mut parts: Vec<NameComponent<'_>> = Vec::new();
        let mut current = after_hyg;
        loop {
            match current.view() {
                NameView::Str(p, s) => {
                    if s == "_@" {
                        parts.reverse();
                        return MacroScopesView {
                            name: p.clone(),
                            imported: Name::anonymous(),
                            ctx: assemble_parts(&parts),
                            scopes,
                        };
                    }
                    parts.push(NameComponent::Str(s));
                    current = p;
                }
                NameView::Num(..) => break,
                NameView::Anonymous => return MacroScopesView::default(),
            }
        }
        parts.reverse();
        let ctx = assemble_parts(&parts);
        // extractImported: everything up to `_@` is the imported part.
        let mut imported: Vec<NameComponent<'_>> = Vec::new();
        loop {
            match current.view() {
                NameView::Str(p, s) => {
                    if s == "_@" {
                        imported.reverse();
                        return MacroScopesView {
                            name: p.clone(),
                            imported: assemble_parts(&imported),
                            ctx,
                            scopes,
                        };
                    }
                    imported.push(NameComponent::Str(s));
                    current = p;
                }
                NameView::Num(p, i) => {
                    imported.push(NameComponent::Num(i));
                    current = p;
                }
                NameView::Anonymous => return MacroScopesView::default(),
            }
        }
    }

    /// `Name.modifyBase`: applies `f` to the name without its macro scopes and puts them back.
    pub fn modify_base(&self, f: impl FnOnce(&Name) -> Name) -> Name {
        if self.has_macro_scopes() {
            let mut view = self.extract_macro_scopes();
            view.name = f(&view.name);
            view.review()
        } else {
            f(self)
        }
    }

    /// `Name.appendAfter`: appends `suffix` to the last string component (a new component when
    /// the name does not end in a string), below the macro scopes.
    pub fn append_after(&self, suffix: &str) -> Name {
        self.modify_base(|n| match n.view() {
            NameView::Str(p, s) => Name::mk_str(p, &format!("{s}{suffix}")),
            _ => Name::mk_str(n, suffix),
        })
    }

    /// `Name.appendIndexAfter`: appends `_<index>` to the last string component (a new component
    /// `_<index>` when the name does not end in a string), below the macro scopes.
    pub fn append_index_after(&self, index: u64) -> Name {
        self.modify_base(|n| match n.view() {
            NameView::Str(p, s) => Name::mk_str(p, &format!("{s}_{index}")),
            _ => Name::mk_str(n, &format!("_{index}")),
        })
    }

    /// `Name.appendBefore`: puts `prefix` in front of the last string component, below the macro
    /// scopes (for a name ending in a number the new component goes before the number).
    pub fn append_before(&self, prefix: &str) -> Name {
        self.modify_base(|n| match n.view() {
            NameView::Anonymous => Name::mk_simple(prefix),
            NameView::Str(p, s) => Name::mk_str(p, &format!("{prefix}{s}")),
            NameView::Num(p, i) => Name::mk_num(&Name::mk_str(p, prefix), i),
        })
    }

    /// `Name.updatePrefix`: the last component of `self` on the prefix `new_prefix` (anonymous for
    /// the anonymous name).
    pub fn update_prefix(&self, new_prefix: &Name) -> Name {
        match self.view() {
            NameView::Anonymous => Name::anonymous(),
            NameView::Str(_, s) => Name::mk_str(new_prefix, s),
            NameView::Num(_, i) => Name::mk_num(new_prefix, i),
        }
    }

    /// `Name.isPrefixOf`: `self` is `other` or one of its prefixes. The anonymous name is a prefix
    /// of every name.
    pub fn is_prefix_of(&self, other: &Name) -> bool {
        let depth = self.get_num_parts();
        let mut other_depth = other.get_num_parts();
        let mut current = other;
        while other_depth > depth {
            match current.view() {
                NameView::Str(p, _) | NameView::Num(p, _) => current = p,
                NameView::Anonymous => return false,
            }
            other_depth -= 1;
        }
        other_depth == depth && self == current
    }

    /// `Name.isSuffixOf`: the components of `self` are the last components of `other`.
    pub fn is_suffix_of(&self, other: &Name) -> bool {
        let (mut a, mut b) = (self, other);
        loop {
            match (a.view(), b.view()) {
                (NameView::Anonymous, _) => return true,
                (NameView::Str(p1, s1), NameView::Str(p2, s2)) if s1 == s2 => {
                    a = p1;
                    b = p2;
                }
                (NameView::Num(p1, i1), NameView::Num(p2, i2)) if i1 == i2 => {
                    a = p1;
                    b = p2;
                }
                _ => return false,
            }
        }
    }

    /// `Name.replacePrefix`: `self` with its prefix `query` replaced by `new_prefix`; `self`
    /// unchanged when `query` is not a prefix of it. (`removeRoot` is
    /// `replace_prefix(_root_, anonymous)`.)
    pub fn replace_prefix(&self, query: &Name, new_prefix: &Name) -> Name {
        match self.view() {
            NameView::Anonymous => {
                if query.is_anonymous() {
                    new_prefix.clone()
                } else {
                    Name::anonymous()
                }
            }
            NameView::Str(p, s) => {
                if self == query {
                    new_prefix.clone()
                } else {
                    Name::mk_str(&p.replace_prefix(query, new_prefix), s)
                }
            }
            NameView::Num(p, i) => {
                if self == query {
                    new_prefix.clone()
                } else {
                    Name::mk_num(&p.replace_prefix(query, new_prefix), i)
                }
            }
        }
    }

    /// `Name.eraseSuffix?`: `Some(n)` when `self == n ++ suffix`.
    pub fn erase_suffix(&self, suffix: &Name) -> Option<Name> {
        let (mut a, mut b) = (self, suffix);
        loop {
            match (a.view(), b.view()) {
                (_, NameView::Anonymous) => return Some(a.clone()),
                (NameView::Str(p1, s1), NameView::Str(p2, s2)) if s1 == s2 => {
                    a = p1;
                    b = p2;
                }
                (NameView::Num(p1, i1), NameView::Num(p2, i2)) if i1 == i2 => {
                    a = p1;
                    b = p2;
                }
                _ => return None,
            }
        }
    }

    /// `Name.hasNum`: some component is a number.
    pub fn has_num(&self) -> bool {
        let mut current = self;
        loop {
            match current.view() {
                NameView::Anonymous => return false,
                NameView::Num(..) => return true,
                NameView::Str(p, _) => current = p,
            }
        }
    }

    /// `Name.isInaccessibleUserName`: the last string component (skipping trailing numbers)
    /// contains `✝` or is `_inaccessible`.
    pub fn is_inaccessible_user_name(&self) -> bool {
        let mut current = self;
        loop {
            match current.view() {
                NameView::Str(_, s) => return s.contains('✝') || s == "_inaccessible",
                NameView::Num(p, _) => current = p,
                NameView::Anonymous => return false,
            }
        }
    }

    /// `Name.isInternal`: some string component starts with `_`.
    pub fn is_internal(&self) -> bool {
        let mut current = self;
        loop {
            match current.view() {
                NameView::Str(p, s) => {
                    if s.starts_with('_') {
                        return true;
                    }
                    current = p;
                }
                NameView::Num(p, _) => current = p,
                NameView::Anonymous => return false,
            }
        }
    }
}
