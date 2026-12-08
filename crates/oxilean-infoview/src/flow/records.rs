//! The term information of one declaration, indexed by byte range: what the data-flow DAG is
//! built from (the records of step 3a: `TermInfo`, `NotElaborated`, `BinderInfo`, `RefInfo`).

use oxilean_elab::infer::contains_mvar_approx;
use oxilean_elab::info_tree::{
    BinderData, BinderOrigin, Info, InfoData, InfoTree, LocalContextEntry, RefTarget,
};
use oxilean_kernel::FVarId;
use std::collections::HashMap;

/// A byte range `[start, end)`.
pub type Bytes = (usize, usize);

/// A binder record: the name's range and its data.
#[derive(Clone, Copy, Debug)]
pub struct BinderRec<'a> {
    /// The name's byte range.
    pub range: Bytes,
    /// The record.
    pub data: &'a BinderData,
}

/// A reference to a local, with the range of its binder's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalRef {
    /// The reference's byte range.
    pub range: Bytes,
    /// The binder name's byte range.
    pub def: Bytes,
}

/// The records of one declaration's command tree.
#[derive(Debug, Default)]
pub struct Records<'a> {
    /// The first term record (`TermInfo` or `NotElaborated`, parentheses left out) at each range,
    /// in tree order.
    terms: HashMap<Bytes, &'a Info>,
    /// The term ranges by start, for the parenthesis-tolerant lookup.
    by_start: HashMap<usize, Vec<usize>>,
    /// Every binder record, in tree order.
    pub binders: Vec<BinderRec<'a>>,
    /// Every reference to a local whose binder's name range is known, in tree order.
    pub local_refs: Vec<LocalRef>,
    /// The printed type of every local a binder record made (none when the type holds an
    /// unsolved metavariable).
    fvar_types: HashMap<FVarId, Option<String>>,
}

fn visit<'a>(tree: &'a InfoTree, f: &mut dyn FnMut(&'a Info)) {
    match tree {
        InfoTree::Node { info, children } => {
            f(info);
            for c in children {
                visit(c, f);
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                visit(c, f);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// The form of a term record (`None` for any other record).
pub fn form_of(info: &Info) -> Option<&'static str> {
    match &info.data {
        InfoData::TermInfo(t) => Some(t.form),
        InfoData::NotElaborated(n) => Some(n.form),
        _ => None,
    }
}

/// The printed type of a binder record, when known and free of unsolved metavariables.
pub fn binder_type(b: &BinderData) -> Option<String> {
    if b.ty.as_ref().is_some_and(contains_mvar_approx) {
        return None;
    }
    b.ty_text.clone()
}

impl<'a> Records<'a> {
    /// The records of the command tree `tree` (none for `None`).
    pub fn new(tree: Option<&'a InfoTree>) -> Self {
        let mut out = Records::default();
        let Some(tree) = tree else {
            return out;
        };
        visit(tree, &mut |info| match &info.data {
            InfoData::TermInfo(_) | InfoData::NotElaborated(_) => {
                // The parenthesis records of the recorder (`paren`) stand around the record of
                // the term inside: the surface tree has no node for them.
                if form_of(info) == Some("paren") {
                    return;
                }
                let r = info.stx_range;
                if let std::collections::hash_map::Entry::Vacant(v) = out.terms.entry(r) {
                    v.insert(info);
                    out.by_start.entry(r.0).or_default().push(r.1);
                }
            }
            InfoData::BinderInfo(b) => {
                if let Some(fvar) = b.fvar {
                    out.fvar_types.entry(fvar).or_insert_with(|| binder_type(b));
                }
                out.binders.push(BinderRec {
                    range: info.stx_range,
                    data: b,
                });
            }
            InfoData::RefInfo(r) => {
                if let RefTarget::Local { def: Some(def), .. } = r.target {
                    out.local_refs.push(LocalRef {
                        range: info.stx_range,
                        def,
                    });
                }
            }
            _ => {}
        });
        out
    }

    /// Whether any term record exists.
    pub fn has_terms(&self) -> bool {
        !self.terms.is_empty()
    }

    /// The term record of the surface node at byte range `r` of `text`: the record at `r`
    /// itself; else one whose range differs from `r` only by surrounding parentheses or
    /// whitespace (the recorder widens a term over the parentheses around it and cuts a
    /// bracketed term at its closing bracket).
    pub fn term(&self, text: &str, r: Bytes) -> Option<&'a Info> {
        if let Some(info) = self.terms.get(&r) {
            return Some(info);
        }
        let only = |s: usize, e: usize, allowed: &[char]| -> bool {
            s <= e
                && text
                    .get(s..e)
                    .is_some_and(|t| t.chars().all(|c| c.is_whitespace() || allowed.contains(&c)))
        };
        let mut best: Option<((usize, usize, usize), &'a Info)> = None;
        for (&start, ends) in &self.by_start {
            // The record may start before `r` (over opening parentheses) or after it (inside
            // parentheses or whitespace the surface span includes).
            let start_ok = if start <= r.0 {
                only(start, r.0, &['('])
            } else {
                only(r.0, start, &['('])
            };
            if !start_ok {
                continue;
            }
            for &end in ends {
                let end_ok = if end >= r.1 {
                    only(r.1, end, &[')'])
                } else {
                    only(end, r.1, &[')', ']', '⟩'])
                };
                if end_ok && end > start {
                    // Nearest first; ties by position, so that the choice does not depend on
                    // the order of the hash map.
                    let distance = (start.abs_diff(r.0) + end.abs_diff(r.1), start, end);
                    if best.is_none_or(|(d, _)| distance < d) {
                        if let Some(info) = self.terms.get(&(start, end)) {
                            best = Some((distance, info));
                        }
                    }
                }
            }
        }
        best.map(|(_, info)| info)
    }

    /// The cause of the first `NotElaborated` record (by position) inside `within`.
    pub fn not_elaborated_in(&self, within: Bytes) -> Option<String> {
        self.terms
            .iter()
            .filter(|(r, _)| r.0 >= within.0 && r.1 <= within.1)
            .filter_map(|(r, info)| match &info.data {
                InfoData::NotElaborated(n) => Some((*r, n.cause.clone())),
                _ => None,
            })
            .min_by_key(|(r, _)| *r)
            .map(|(_, cause)| cause)
    }

    /// The first binder record of `name` whose range lies in `within`, starts at or after
    /// `from`, and whose origin is one of `origins`.
    pub fn binder_in(
        &self,
        name: &str,
        within: Bytes,
        from: usize,
        origins: &[BinderOrigin],
    ) -> Option<BinderRec<'a>> {
        self.binders
            .iter()
            .filter(|b| {
                b.range.0 >= from.max(within.0)
                    && b.range.1 <= within.1
                    && origins.contains(&b.data.origin)
                    && binder_named(&b.data.name.to_string(), name)
            })
            .min_by_key(|b| b.range.0)
            .copied()
    }

    /// The first binder record at name range `range`.
    pub fn binder_at(&self, range: Bytes) -> Option<BinderRec<'a>> {
        self.binders.iter().find(|b| b.range == range).copied()
    }

    /// The printed type of a local of a recorded context: the type of the binder record that
    /// made it, when known and free of unsolved metavariables.
    pub fn local_type(&self, entry: &LocalContextEntry) -> Option<String> {
        if contains_mvar_approx(&entry.ty) {
            return None;
        }
        entry
            .fvar
            .and_then(|f| self.fvar_types.get(&f).cloned())
            .flatten()
    }
}

/// Whether a binder recorded as `recorded` is the one written `written`: the same name, or a
/// `_` the elaborator named as Lean does (`x✝`, inaccessible).
fn binder_named(recorded: &str, written: &str) -> bool {
    recorded == written || (written == "_" && recorded.contains('\u{271d}'))
}
