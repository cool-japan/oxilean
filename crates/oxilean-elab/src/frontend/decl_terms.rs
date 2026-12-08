//! The term information of one declaration of an elaborated file (recorded with
//! `FrontendOptions::term_info`): the entry point for views that show the terms of the
//! declaration under the cursor.

use super::types::{DeclElab, DeclStatus, FileElab, Severity};
use crate::info_tree::{
    BinderData, Info, InfoData, InfoTree, NotElaboratedData, RefData, TermData,
};

/// Why a declaration has (some) terms that were not elaborated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermsOutcome {
    /// Every term of the declaration was elaborated (its `NotElaborated` list is empty).
    Elaborated,
    /// Some terms are `NotElaborated` nodes (see [`DeclTerms::not_elaborated`]): the elaborator
    /// stopped at them, naming the cause (a construct of the missing elaborator core, an unknown
    /// name, …); the terms after the first one in the same command were not reached.
    Partly,
    /// The command failed before any of its terms was recorded: the first error's message.
    NotReached(String),
    /// The command declares nothing to elaborate (`open`, `namespace`, …).
    NoDeclaration,
    /// The file was elaborated without `FrontendOptions::term_info`.
    NotRecorded,
}

/// The term information of one declaration.
#[derive(Clone, Debug)]
pub struct DeclTerms<'a> {
    /// The declaration's index in [`FileElab::decls`].
    pub index: usize,
    /// The declaration.
    pub decl: &'a DeclElab,
    /// Its info tree (the `CommandInfo` root), when the file has one for it.
    pub tree: Option<&'a InfoTree>,
    /// What was recorded.
    pub outcome: TermsOutcome,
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

impl<'a> DeclTerms<'a> {
    fn collect<T>(&self, pick: impl Fn(&'a Info) -> Option<T>) -> Vec<((usize, usize), T)> {
        let mut out = Vec::new();
        if let Some(tree) = self.tree {
            visit(tree, &mut |info| {
                if let Some(x) = pick(info) {
                    out.push((info.stx_range, x));
                }
            });
        }
        out
    }

    /// Every elaborated term (byte range, data), in tree order (outer before inner).
    pub fn terms(&self) -> Vec<((usize, usize), &'a TermData)> {
        self.collect(|i| match &i.data {
            InfoData::TermInfo(t) => Some(&**t),
            _ => None,
        })
    }

    /// Every binder name (byte range of the name, data), once per range: a declaration's
    /// parameters are elaborated twice (in its type and around its body) and recorded each time;
    /// the first record (the type's) is kept.
    pub fn binders(&self) -> Vec<((usize, usize), &'a BinderData)> {
        let mut seen = std::collections::HashSet::new();
        self.collect(|i| match &i.data {
            InfoData::BinderInfo(b) => Some(&**b),
            _ => None,
        })
        .into_iter()
        .filter(|(range, b)| seen.insert((*range, b.name.clone())))
        .collect()
    }

    /// Every reference to a local or a constant (byte range of the name, data).
    pub fn references(&self) -> Vec<((usize, usize), &'a RefData)> {
        self.collect(|i| match &i.data {
            InfoData::RefInfo(r) => Some(&**r),
            _ => None,
        })
    }

    /// Every term that was not elaborated (byte range, surface form and cause).
    pub fn not_elaborated(&self) -> Vec<((usize, usize), &'a NotElaboratedData)> {
        self.collect(|i| match &i.data {
            InfoData::NotElaborated(n) => Some(&**n),
            _ => None,
        })
    }

    /// The innermost term (elaborated or not) whose range holds the byte offset `byte`.
    pub fn term_at(&self, byte: usize) -> Option<(&'a Info, Option<&'a TermData>)> {
        let mut best: Option<&'a Info> = None;
        if let Some(tree) = self.tree {
            visit(tree, &mut |info| {
                let (s, e) = info.stx_range;
                let holds = s <= byte && byte < e.max(s + 1);
                if holds
                    && matches!(
                        info.data,
                        InfoData::TermInfo(_) | InfoData::NotElaborated(_)
                    )
                    && best.is_none_or(|b| info.range_len() <= b.range_len())
                {
                    best = Some(info);
                }
            });
        }
        best.map(|info| match &info.data {
            InfoData::TermInfo(t) => (info, Some(&**t)),
            _ => (info, None),
        })
    }
}

fn has_terms(tree: &InfoTree) -> bool {
    let mut found = false;
    visit(tree, &mut |info| {
        found |= matches!(
            info.data,
            InfoData::TermInfo(_)
                | InfoData::NotElaborated(_)
                | InfoData::BinderInfo(_)
                | InfoData::RefInfo(_)
        );
    });
    found
}

/// The term information of the declaration whose command holds the byte offset `byte` (the
/// innermost one when commands nest); `None` when no command is there.
pub fn decl_terms_at(file: &FileElab, byte: usize) -> Option<DeclTerms<'_>> {
    let (index, _) = file
        .decls_at_byte(byte)
        .min_by_key(|(_, d)| d.bytes.end - d.bytes.start)?;
    decl_terms(file, index)
}

/// The term information of declaration `index` of `file`.
pub fn decl_terms(file: &FileElab, index: usize) -> Option<DeclTerms<'_>> {
    let decl = file.decls.get(index)?;
    let tree = file.info_trees.iter().find(|t| match t {
        InfoTree::Node { info, .. } => {
            matches!(info.data, InfoData::CommandInfo { .. })
                && info.stx_range == (decl.bytes.start, decl.bytes.end)
        }
        _ => false,
    });
    let first_error = || {
        file.diagnostics
            .iter()
            .find(|d| d.decl == Some(index) && d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .unwrap_or_default()
    };
    let mut terms = DeclTerms {
        index,
        decl,
        tree,
        outcome: TermsOutcome::Elaborated,
    };
    terms.outcome = if decl.status == DeclStatus::NoDeclaration {
        TermsOutcome::NoDeclaration
    } else if !file.term_info {
        TermsOutcome::NotRecorded
    } else if !tree.is_some_and(has_terms) {
        TermsOutcome::NotReached(first_error())
    } else if !terms.not_elaborated().is_empty() {
        TermsOutcome::Partly
    } else {
        TermsOutcome::Elaborated
    };
    Some(terms)
}
