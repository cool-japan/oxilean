//! Editor queries answered from the term information of the info tree (see [`super::terms`]):
//! hover, go-to-definition and references.
//!
//! A symbol is identified by what it refers to, not by its spelling: a local by the range of its
//! binder's name (two locals of the same name are two symbols; a shadowing local is not the one
//! it shadows), a constant by its full name.

use oxilean_kernel::{FVarId, Name};

use super::terms::RefTarget;
use super::types::{HoverInfo, InfoData, InfoTree, LocalContextEntry};

/// What a symbol refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolKey {
    /// A local bound at the binder name range `def` (or, when its binder is not written, the
    /// local `fvar`).
    Local {
        /// The binder's name range.
        def: Option<(usize, usize)>,
        /// The local.
        fvar: Option<FVarId>,
    },
    /// A constant.
    Const(String),
}

/// A symbol at a position: a reference or a binder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolSite {
    /// Its name.
    pub name: Name,
    /// The range of the name at the position.
    pub range: (usize, usize),
    /// What it refers to.
    pub key: SymbolKey,
    /// The range of its definition (the binder's name, the declared name), when it is in the
    /// file.
    pub def: Option<(usize, usize)>,
}

fn holds(range: (usize, usize), pos: usize) -> bool {
    range.0 <= pos && pos < range.1.max(range.0 + 1)
}

/// Every node of `trees`, in order.
fn visit<'a>(trees: &'a [InfoTree], f: &mut dyn FnMut(&'a super::types::Info)) {
    for t in trees {
        match t {
            InfoTree::Node { info, children } => {
                f(info);
                visit(children, f);
            }
            InfoTree::Context { children, .. } => visit(children, f),
            InfoTree::Hole { .. } => {}
        }
    }
}

fn site_of(info: &super::types::Info) -> Option<SymbolSite> {
    match &info.data {
        InfoData::RefInfo(r) => {
            let key = match &r.target {
                RefTarget::Local { fvar, def } => SymbolKey::Local {
                    def: *def,
                    fvar: if def.is_some() { None } else { Some(*fvar) },
                },
                RefTarget::Const { .. } => SymbolKey::Const(r.name.to_string()),
            };
            Some(SymbolSite {
                name: r.name.clone(),
                range: info.stx_range,
                key,
                def: r.target.def(),
            })
        }
        InfoData::BinderInfo(b) => {
            let key = match b.origin {
                super::terms::BinderOrigin::Declaration => SymbolKey::Const(b.name.to_string()),
                _ => SymbolKey::Local {
                    def: Some(info.stx_range),
                    fvar: None,
                },
            };
            Some(SymbolSite {
                name: b.name.clone(),
                range: info.stx_range,
                key,
                def: Some(info.stx_range),
            })
        }
        _ => None,
    }
}

/// The symbol at the byte offset `pos`: the reference or binder whose range holds it (the
/// smallest one).
pub fn symbol_at(trees: &[InfoTree], pos: usize) -> Option<SymbolSite> {
    let mut best: Option<SymbolSite> = None;
    visit(trees, &mut |info| {
        if !holds(info.stx_range, pos) {
            return;
        }
        if let Some(site) = site_of(info) {
            let len = site.range.1 - site.range.0;
            if best.as_ref().is_none_or(|b| len < b.range.1 - b.range.0) {
                best = Some(site);
            }
        }
    });
    best
}

/// The definition of the symbol at `pos` (see [`symbol_at`]): its binder for a local, its
/// declared name for a constant of the file. `None` when nothing is there; a site whose `def` is
/// `None` refers to something outside the file (or a local whose binder the source does not
/// write).
pub fn find_definition(trees: &[InfoTree], pos: usize) -> Option<SymbolSite> {
    symbol_at(trees, pos)
}

/// Every range in `trees` naming the symbol `key`: its references, and its definition when
/// `include_declaration`. Sorted, without duplicates.
pub fn find_references(
    trees: &[InfoTree],
    key: &SymbolKey,
    include_declaration: bool,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    visit(trees, &mut |info| {
        let Some(site) = site_of(info) else {
            return;
        };
        let is_binder = matches!(info.data, InfoData::BinderInfo(_));
        if is_binder && !include_declaration {
            return;
        }
        if &site.key == key {
            out.push(site.range);
        }
    });
    out.sort();
    out.dedup();
    out
}

/// The references to the symbol at `pos` (see [`symbol_at`], [`find_references`]).
pub fn references_at(
    trees: &[InfoTree],
    pos: usize,
    include_declaration: bool,
) -> Vec<(usize, usize)> {
    match symbol_at(trees, pos) {
        Some(site) => find_references(trees, &site.key, include_declaration),
        None => Vec::new(),
    }
}

/// The entries of the `Context` nodes of `trees` enclosing `pos`, outermost first (for a tree
/// whose terms carry no local context of their own).
fn enclosing_context(trees: &[InfoTree], pos: usize, out: &mut Vec<LocalContextEntry>) {
    for t in trees {
        match t {
            InfoTree::Context {
                lctx,
                children,
                range,
                ..
            } => {
                if range.is_none_or(|r| holds(r, pos)) {
                    out.extend(lctx.iter().cloned());
                    enclosing_context(children, pos, out);
                }
            }
            InfoTree::Node { info, children } => {
                if holds(info.stx_range, pos) {
                    enclosing_context(children, pos, out);
                }
            }
            InfoTree::Hole { .. } => {}
        }
    }
}

/// Hover information at `pos`: the innermost term (its printed form and type, the expected type,
/// the local context), the binder or reference under the cursor (its name and type), and the
/// state after the innermost tactic.
pub fn hover_info(tree: &InfoTree, pos: usize) -> Option<HoverInfo> {
    hover_info_in(std::slice::from_ref(tree), pos)
}

/// [`hover_info`] over several trees (a file's commands).
pub fn hover_info_in(trees: &[InfoTree], pos: usize) -> Option<HoverInfo> {
    let mut term: Option<&super::types::Info> = None;
    let mut named: Option<&super::types::Info> = None;
    let mut tactic: Option<&super::types::Info> = None;
    let mut other: Option<&super::types::Info> = None;
    let smaller = |a: Option<&super::types::Info>, b: &super::types::Info| {
        a.is_none_or(|a| b.range_len() < a.range_len())
    };
    visit(trees, &mut |info| {
        if !holds(info.stx_range, pos) {
            return;
        }
        match &info.data {
            InfoData::TermInfo(_) | InfoData::NotElaborated(_) if smaller(term, info) => {
                term = Some(info);
            }
            InfoData::BinderInfo(_) | InfoData::RefInfo(_) if smaller(named, info) => {
                named = Some(info);
            }
            InfoData::TacticInfo { .. }
                if tactic.is_none_or(|t| info.range_len() <= t.range_len()) =>
            {
                tactic = Some(info);
            }
            InfoData::FieldInfo { .. } | InfoData::LevelInfo { .. } if smaller(other, info) => {
                other = Some(info);
            }
            _ => {}
        }
    });
    let range = [named, term, tactic, other]
        .into_iter()
        .flatten()
        .map(|i| i.stx_range)
        .min_by_key(|r| r.1 - r.0)?;
    let mut hover = HoverInfo::new(range);
    if let Some(info) = term {
        match &info.data {
            InfoData::TermInfo(t) => {
                hover.expr = Some(t.expr.clone());
                hover.ty = t.ty.clone();
                hover.local_context = t.lctx.iter().cloned().collect::<Vec<LocalContextEntry>>();
                if let Some(text) = &t.text {
                    hover.expr_text = text.expr.clone();
                    hover.type_text = text.ty.clone();
                    hover.expected_text = text.expected.clone();
                }
            }
            InfoData::NotElaborated(n) => {
                hover.not_elaborated = Some(format!("{} ({})", n.cause, n.form));
                hover.local_context = n.lctx.iter().cloned().collect();
            }
            _ => {}
        }
    }
    if let Some(info) = named {
        match &info.data {
            InfoData::BinderInfo(b) => {
                hover.name = Some(b.name.clone());
                hover.ty = b.ty.clone();
                hover.type_text = b.ty_text.clone();
                hover.expected_text = None;
                if term.is_none() {
                    hover.local_context = b.lctx.iter().cloned().collect();
                }
            }
            InfoData::RefInfo(r) => {
                hover.name = Some(r.name.clone());
                if r.ty.is_some() {
                    hover.ty = r.ty.clone();
                    hover.type_text = r.ty_text.clone();
                }
                hover.doc = r.doc.clone();
            }
            _ => {}
        }
    }
    if let Some(info) = other {
        if let InfoData::FieldInfo {
            struct_name,
            field_name,
            field_type,
        } = &info.data
        {
            hover.name = Some(struct_name.clone().append_str(format!("{}", field_name)));
            if let Some(ty) = field_type {
                hover.ty = Some(ty.clone());
            }
        }
    }
    if hover.local_context.is_empty() {
        enclosing_context(trees, pos, &mut hover.local_context);
    }
    if let Some(InfoData::TacticInfo { state_after, .. }) = tactic.map(|t| &t.data) {
        hover.tactic_state = Some(state_after.clone());
    }
    hover.has_content().then_some(hover)
}
