//! The name operations Lean's inductive construction uses (decision G11.c).
//!
//! * [`append_after`] and [`append_index_after`]: Lean's `Name.appendAfter` and
//!   `Name.appendIndexAfter` (`Init/Meta/Defs.lean:316-326`), which work on the
//!   name with its macro scopes taken off (`Name.modifyBase`, `:309-314`). The
//!   kernel reaches them through `name::append_after(char const *)` and
//!   `name::append_after(size_t)` (`src/util/name.cpp:188-197`).
//! * [`replace_prefix`]: the kernel's own `name::replace_prefix`
//!   (`src/util/name.cpp:199-211`), plain recursion over the components with
//!   no view of macro scopes.
//!
//! The macro-scope view (`Name.hasMacroScopes`, `extractMacroScopes`,
//! `MacroScopesView.review`, `Name.appendCore`) is ported from
//! `Init/Prelude.lean:5801-5894` as far as `modifyBase` needs it.

use crate::{Name, NameView};

/// Lean `Name.hasMacroScopes` (`Init/Prelude.lean:5801-5804`): the last
/// string component, past any numeric ones, is `_hyg`.
#[must_use]
pub fn has_macro_scopes(n: &Name) -> bool {
    match n.view() {
        NameView::Str(_, s) => s == "_hyg",
        NameView::Num(p, _) => has_macro_scopes(p),
        NameView::Anonymous => false,
    }
}

/// Lean `MacroScopesView` (`Init/Prelude.lean:5837-5847`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MacroScopesView {
    /// The original (unhygienic) name.
    pub name: Name,
    /// The components `(<module_name>.<scopes>)*` of the imports.
    pub imported: Name,
    /// The context name.
    pub ctx: Name,
    /// The macro scopes.
    pub scopes: Vec<u64>,
}

/// Lean `Name.appendCore` (`Init/Prelude.lean`): the components of `n2`
/// appended to `n1`.
#[must_use]
pub fn append_core(n1: &Name, n2: &Name) -> Name {
    match n2.view() {
        NameView::Anonymous => n1.clone(),
        NameView::Str(p, s) => Name::mk_str(append_core(n1, p), s),
        NameView::Num(p, k) => Name::mk_num(append_core(n1, p), k),
    }
}

/// Lean `MacroScopesView.review` (`Init/Prelude.lean:5852-5857`).
#[must_use]
pub fn review(view: &MacroScopesView) -> Name {
    if view.scopes.is_empty() {
        return view.name.clone();
    }
    let base = Name::mk_str(
        append_core(
            &append_core(&Name::mk_str(view.name.clone(), "_@"), &view.imported),
            &view.ctx,
        ),
        "_hyg",
    );
    view.scopes
        .iter()
        .fold(base, |acc, scope| Name::mk_num(acc, *scope))
}

/// One component of a name, kept by `extractMacroScopes` while it walks
/// towards the root.
#[derive(Clone)]
enum Part {
    Str(String),
    Num(u64),
}

/// Lean's private `assembleParts` (`Init/Prelude.lean:5859-5863`).
fn assemble_parts(parts: &[Part], acc: Name) -> Name {
    parts.iter().fold(acc, |acc, part| match part {
        Part::Str(s) => Name::mk_str(acc, s.clone()),
        Part::Num(k) => Name::mk_num(acc, *k),
    })
}

/// The value of a Lean `panic` in these functions: `default` of
/// `MacroScopesView` (`Init/Prelude.lean:5849-5850`). Reached only by a name
/// that `hasMacroScopes` but has no `_@` component, which Lean never builds.
fn panic_view() -> MacroScopesView {
    MacroScopesView::default()
}

/// Lean's private `extractImported` (`Init/Prelude.lean:5865-5871`); `parts`
/// holds the components seen so far, outermost last-seen first.
fn extract_imported(
    scopes: &[u64],
    main_module: &Name,
    n: &Name,
    parts: Vec<Part>,
) -> MacroScopesView {
    let mut parts = parts;
    let mut cur = n.clone();
    loop {
        let next = match cur.view() {
            NameView::Str(p, s) => {
                if s == "_@" {
                    parts.reverse();
                    return MacroScopesView {
                        name: p.clone(),
                        ctx: main_module.clone(),
                        imported: assemble_parts(&parts, Name::anonymous()),
                        scopes: scopes.to_vec(),
                    };
                }
                parts.push(Part::Str(s.to_string()));
                p.clone()
            }
            NameView::Num(p, k) => {
                parts.push(Part::Num(k));
                p.clone()
            }
            NameView::Anonymous => return panic_view(),
        };
        cur = next;
    }
}

/// Lean's private `extractMainModule` (`Init/Prelude.lean:5873-5879`).
fn extract_main_module(scopes: &[u64], n: &Name) -> MacroScopesView {
    // `parts` collects the components from the inside out; Lean conses them
    // onto a list, so the list's order is the outside-in order reversed.
    let mut parts: Vec<Part> = Vec::new();
    let mut cur = n.clone();
    loop {
        let next = match cur.view() {
            NameView::Str(p, s) => {
                if s == "_@" {
                    parts.reverse();
                    return MacroScopesView {
                        name: p.clone(),
                        ctx: assemble_parts(&parts, Name::anonymous()),
                        imported: Name::anonymous(),
                        scopes: scopes.to_vec(),
                    };
                }
                parts.push(Part::Str(s.to_string()));
                p.clone()
            }
            NameView::Num(_, _) => {
                parts.reverse();
                let main_module = assemble_parts(&parts, Name::anonymous());
                return extract_imported(scopes, &main_module, &cur, Vec::new());
            }
            NameView::Anonymous => return panic_view(),
        };
        cur = next;
    }
}

/// Lean `extractMacroScopes` (`Init/Prelude.lean:5881-5894`).
#[must_use]
pub fn extract_macro_scopes(n: &Name) -> MacroScopesView {
    if !has_macro_scopes(n) {
        return MacroScopesView {
            name: n.clone(),
            scopes: Vec::new(),
            imported: Name::anonymous(),
            ctx: Name::anonymous(),
        };
    }
    // `extractMacroScopesAux`: the numeric components are the scopes, then
    // the `_hyg` component.
    let mut scopes: Vec<u64> = Vec::new();
    let mut cur = n.clone();
    loop {
        let next = match cur.view() {
            NameView::Num(p, k) => {
                scopes.push(k);
                p.clone()
            }
            NameView::Str(p, _) => {
                scopes.reverse();
                return extract_main_module(&scopes, p);
            }
            NameView::Anonymous => return panic_view(),
        };
        cur = next;
    }
}

/// Lean `Name.modifyBase` (`Init/Meta/Defs.lean:309-314`): apply `f` to the
/// name without its macro scopes and put the scopes back.
pub fn modify_base(n: &Name, f: impl FnOnce(&Name) -> Name) -> Name {
    if has_macro_scopes(n) {
        let mut view = extract_macro_scopes(n);
        view.name = f(&view.name);
        review(&view)
    } else {
        f(n)
    }
}

/// Lean `Name.appendAfter` (`Init/Meta/Defs.lean:316-320`), the kernel's
/// `name::append_after(char const *)` (`src/util/name.cpp:188-191`).
#[must_use]
pub fn append_after(n: &Name, suffix: &str) -> Name {
    modify_base(n, |base| match base.view() {
        NameView::Str(p, s) => Name::mk_str(p.clone(), format!("{s}{suffix}")),
        _ => Name::mk_str(base.clone(), suffix),
    })
}

/// Lean `Name.appendIndexAfter` (`Init/Meta/Defs.lean:322-326`), the kernel's
/// `name::append_after(size_t)` (`src/util/name.cpp:193-195`).
#[must_use]
pub fn append_index_after(n: &Name, idx: u64) -> Name {
    modify_base(n, |base| match base.view() {
        NameView::Str(p, s) => Name::mk_str(p.clone(), format!("{s}_{idx}")),
        _ => Name::mk_str(base.clone(), format!("_{idx}")),
    })
}

/// The kernel's `name::replace_prefix` (`src/util/name.cpp:199-211`): the
/// name with its prefix `prefix` replaced by `new_prefix`; plain recursion
/// over the components, no macro-scope view.
#[must_use]
pub fn replace_prefix(n: &Name, prefix: &Name, new_prefix: &Name) -> Name {
    if n == prefix {
        return new_prefix.clone();
    }
    match n.view() {
        NameView::Anonymous => n.clone(),
        NameView::Str(p, s) => {
            let new_p = replace_prefix(p, prefix, new_prefix);
            if &new_p == p {
                n.clone()
            } else {
                Name::mk_str(new_p, s)
            }
        }
        NameView::Num(p, k) => {
            let new_p = replace_prefix(p, prefix, new_prefix);
            if &new_p == p {
                n.clone()
            } else {
                Name::mk_num(new_p, k)
            }
        }
    }
}

/// Lean `is_prefix_of(prefix, n)` (`src/util/name.cpp`): `prefix` is `n` or
/// one of its prefixes.
#[must_use]
pub fn is_prefix_of(prefix: &Name, n: &Name) -> bool {
    let mut cur = n.clone();
    loop {
        if &cur == prefix {
            return true;
        }
        let next = match cur.view() {
            NameView::Anonymous => return false,
            NameView::Str(p, _) | NameView::Num(p, _) => p.clone(),
        };
        cur = next;
    }
}

/// `I + name("rec")`: Lean `mk_rec_name` (`src/kernel/inductive.cpp:23-25`).
#[must_use]
pub fn mk_rec_name(ind: &Name) -> Name {
    Name::mk_str(ind.clone(), "rec")
}
