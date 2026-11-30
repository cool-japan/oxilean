//! The notation commands in effect at a declaration.
//!
//! [`NotationIndex`] holds, for every file of a source tree, its notation
//! commands with their scope ([`super::notation_scopes`]) and the import
//! graph ([`super::notation_imports`]). The query is in two steps so that the
//! per-file part is computed once:
//!
//! 1. [`NotationIndex::file_env`] — for one file: the global commands of the
//!    files it sees by import, and their scoped commands grouped by
//!    namespace, each list in the deterministic order below.
//! 2. [`FileEnv::at_line`] — for one declaration of that file (its 1-based
//!    start line, [`super::extract::ExtractedDecl::line`]): a binary search
//!    for its command and its scope state, then
//!    - the imported global commands (shared, not copied),
//!    - the imported scoped commands whose namespace is activated there
//!      (by `namespace`, `open`, `open scoped`, `open … hiding`, or an
//!      `open … in` / `open scoped … in` prefix of the declaration itself),
//!    - the file's own commands declared before the declaration's command:
//!      the global ones, the scoped ones whose namespace is activated, and
//!      the local ones whose scope is still open.
//!
//! Order: by the position of the declaring file in the topological order of
//! the import graph ([`super::notation_imports::ModuleGraph::topo`]: every
//! file after the files it imports), then by line. The declaration's own
//! file comes after every file it imports, so its commands come last.
//!
//! `macro_rules` and `elab_rules` are listed too (they give meaning to
//! syntax); [`super::notation_cmds::CmdKind::adds_syntax`] tells them apart.
//!
//! Imports that name no file of the tree (`Init.*`, `Lean.*`, `Std.*`, and
//! the dependencies when their sources are not part of the tree) contribute
//! nothing: core notation comes from Lean's own tables, not from here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::notation_cmds::{file_commands, AttrKind, FileCommands};
use super::notation_imports::{
    corpus_files, dependency_files, parse_header, Header, ModuleGraph, SourceFile,
};
use super::notation_scopes::{
    namespace_set, track_scopes, FileScopes, NamespaceSet, NoNamespaces, NotationCmd, ScopeAt,
};

/// Stack size of one worker thread.
const WORKER_STACK_BYTES: usize = 16 * 1024 * 1024;

/// A notation command of the index: the file and the index into its
/// [`FileScopes::notations`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct CmdRef {
    /// Index of the file in the graph.
    pub(super) file: u32,
    /// Index of the command in the file.
    pub(super) index: u32,
}

/// `f` applied to every item, on every available core, results in order.
///
/// Falls back to the calling thread when a worker cannot be spawned or
/// fails.
pub(super) fn parallel_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(items.len().max(1));
    let mut slots: Vec<Option<R>> = items.iter().map(|_| None).collect();
    let f = &f;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .filter_map(|worker| {
                std::thread::Builder::new()
                    .name(format!("notation-{worker}"))
                    .stack_size(WORKER_STACK_BYTES)
                    .spawn_scoped(scope, move || {
                        items
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| i % workers == worker)
                            .map(|(i, item)| (i, f(item)))
                            .collect::<Vec<_>>()
                    })
                    .ok()
            })
            .collect();
        for handle in handles {
            if let Ok(done) = handle.join() {
                for (i, result) in done {
                    slots[i] = Some(result);
                }
            }
        }
    });
    slots
        .into_iter()
        .enumerate()
        .map(|(i, slot)| slot.unwrap_or_else(|| f(&items[i])))
        .collect()
}

/// Notation commands and scopes of a whole source tree.
#[derive(Clone, Debug, Default)]
pub(super) struct NotationIndex {
    /// The import graph.
    pub(super) graph: ModuleGraph,
    /// The scopes and notation commands of every file (graph order).
    pub(super) scopes: Vec<FileScopes>,
    /// The namespaces the oracle of the `open` resolution knows.
    pub(super) namespaces: NamespaceSet,
    /// Files that could not be read (they count as empty).
    pub(super) unreadable: Vec<String>,
}

impl NotationIndex {
    /// The index of a Mathlib checkout (its `Mathlib`, `Archive` and
    /// `Counterexamples` libraries) and, when `deps` is given, of every
    /// package directory below it.
    pub(super) fn load_corpus(checkout: &Path, deps: Option<&Path>) -> NotationIndex {
        let mut files = corpus_files(checkout);
        if let Some(deps) = deps {
            files.extend(dependency_files(deps));
        }
        NotationIndex::load(files)
    }

    /// The index of `files`, read from disk.
    pub(super) fn load(files: Vec<SourceFile>) -> NotationIndex {
        let read: Vec<Option<(Header, FileCommands)>> = parallel_map(&files, |file| {
            let text = std::fs::read_to_string(&file.path).ok()?;
            Some((parse_header(&text), file_commands(&text)))
        });
        let unreadable = files
            .iter()
            .zip(&read)
            .filter(|(_, r)| r.is_none())
            .map(|(f, _)| f.key.clone())
            .collect();
        let (headers, commands): (Vec<Header>, Vec<FileCommands>) =
            read.into_iter().map(Option::unwrap_or_default).unzip();
        let mut index = NotationIndex::from_parts(files, headers, commands);
        index.unreadable = unreadable;
        index
    }

    /// The index of `files` whose contents are `texts` (same order).
    pub(super) fn from_texts(files: Vec<SourceFile>, texts: &[String]) -> NotationIndex {
        let headers = texts.iter().map(|t| parse_header(t)).collect();
        let commands = texts.iter().map(|t| file_commands(t)).collect();
        NotationIndex::from_parts(files, headers, commands)
    }

    fn from_parts(
        files: Vec<SourceFile>,
        headers: Vec<Header>,
        commands: Vec<FileCommands>,
    ) -> NotationIndex {
        // Pass 1: which namespaces the tree creates (no resolution needed).
        let declared: Vec<BTreeSet<String>> =
            parallel_map(&commands, |c| track_scopes(c, &NoNamespaces).declared);
        let namespaces = namespace_set(&declared);
        // Pass 2: the scopes, with `open` resolved against them.
        let scopes = parallel_map(&commands, |c| track_scopes(c, &namespaces));
        let graph = ModuleGraph::build(files, headers);
        NotationIndex {
            graph,
            scopes,
            namespaces,
            unreadable: Vec::new(),
        }
    }

    /// The command `r`.
    pub(super) fn cmd(&self, r: CmdRef) -> Option<&NotationCmd> {
        self.scopes
            .get(r.file as usize)?
            .notations
            .get(r.index as usize)
    }

    /// Index of the file with key `key`.
    pub(super) fn file_index(&self, key: &str) -> Option<usize> {
        self.graph.index_of(key)
    }

    /// The commands of file `file` that every file importing it sees,
    /// with their attribute kind.
    fn exported(&self, file: usize) -> impl Iterator<Item = (CmdRef, &NotationCmd)> {
        self.scopes
            .get(file)
            .map(|s| s.notations.as_slice())
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter(|(_, n)| n.attr_kind != AttrKind::Local)
            .map(move |(i, n)| {
                let r = CmdRef {
                    file: file as u32,
                    index: i as u32,
                };
                (r, n)
            })
    }

    /// The per-file part of the query; see the module documentation.
    pub(super) fn file_env(&self, file: usize) -> FileEnv<'_> {
        let mut imported_global = Vec::new();
        let mut imported_scoped: BTreeMap<String, Vec<CmdRef>> = BTreeMap::new();
        if let Some(visible) = self.graph.visible(file) {
            for &other in &self.graph.topo {
                if !visible.contains(other) {
                    continue;
                }
                for (r, n) in self.exported(other) {
                    match n.attr_kind {
                        AttrKind::Global => imported_global.push(r),
                        AttrKind::Scoped => imported_scoped
                            .entry(n.scope_ns.clone())
                            .or_default()
                            .push(r),
                        AttrKind::Local => {}
                    }
                }
            }
        }
        FileEnv {
            index: self,
            file,
            imported_global,
            imported_scoped,
        }
    }

    /// Position of `r` in the order of the query.
    pub(super) fn order_key(&self, r: CmdRef) -> (usize, u32) {
        let pos = self
            .graph
            .topo_pos
            .get(r.file as usize)
            .copied()
            .unwrap_or(usize::MAX);
        (pos, r.index)
    }
}

/// The per-file part of the query.
#[derive(Clone, Debug)]
pub(super) struct FileEnv<'a> {
    index: &'a NotationIndex,
    /// The file.
    pub(super) file: usize,
    /// Global commands of the files seen by import, in query order.
    pub(super) imported_global: Vec<CmdRef>,
    /// Scoped commands of the files seen by import, by namespace, each list
    /// in query order.
    pub(super) imported_scoped: BTreeMap<String, Vec<CmdRef>>,
}

impl<'a> FileEnv<'a> {
    /// The scope state at 1-based line `line` of the file.
    pub(super) fn scope_at(&self, line: usize) -> Option<ScopeAt<'a>> {
        Some(self.index.scopes.get(self.file)?.scope_at(line))
    }

    /// The commands in effect for the declaration whose command contains
    /// 1-based line `line`.
    pub(super) fn at_line(&self, line: usize) -> InEffect<'_> {
        let Some(scopes) = self.index.scopes.get(self.file) else {
            return InEffect {
                imported_global: &self.imported_global,
                scoped: Vec::new(),
                own: Vec::new(),
            };
        };
        let scope = scopes.scope_at(line);
        let mut scoped: Vec<CmdRef> = Vec::new();
        for ns in scope.active() {
            if let Some(list) = self.imported_scoped.get(&ns) {
                scoped.extend_from_slice(list);
            }
        }
        scoped.sort_by_key(|r| self.index.order_key(*r));
        let own = scopes
            .own_in_effect(&scope)
            .into_iter()
            .map(|i| CmdRef {
                file: self.file as u32,
                index: i as u32,
            })
            .collect();
        InEffect {
            imported_global: &self.imported_global,
            scoped,
            own,
        }
    }

    /// The index this environment belongs to.
    pub(super) fn index(&self) -> &'a NotationIndex {
        self.index
    }
}

/// The notation commands in effect at one declaration.
#[derive(Clone, Debug)]
pub(super) struct InEffect<'e> {
    /// Global commands of the imported files (shared by the whole file).
    pub(super) imported_global: &'e [CmdRef],
    /// Scoped commands of the imported files whose namespace is activated.
    pub(super) scoped: Vec<CmdRef>,
    /// The file's own commands in effect.
    pub(super) own: Vec<CmdRef>,
}

impl InEffect<'_> {
    /// Number of commands.
    pub(super) fn len(&self) -> usize {
        self.imported_global.len() + self.scoped.len() + self.own.len()
    }

    /// Whether no command is in effect.
    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every command, in query order: the imported ones (global and scoped
    /// merged) by topological position and line, then the file's own.
    pub(super) fn ordered(&self, index: &NotationIndex) -> Vec<CmdRef> {
        let mut out = Vec::with_capacity(self.len());
        let (mut a, mut b) = (0usize, 0usize);
        let global = self.imported_global;
        while a < global.len() || b < self.scoped.len() {
            let take_global = match (global.get(a), self.scoped.get(b)) {
                (Some(g), Some(s)) => index.order_key(*g) <= index.order_key(*s),
                (Some(_), None) => true,
                _ => false,
            };
            if take_global {
                out.push(global[a]);
                a += 1;
            } else {
                out.push(self.scoped[b]);
                b += 1;
            }
        }
        out.extend_from_slice(&self.own);
        out
    }
}
