//! The import graph of a source tree and which files each file sees.
//!
//! The header of a Lean 4 file (`Lean/Parser/Module/Syntax.lean`) is
//! `module`? `prelude`? then any number of
//! `public`? `meta`? `import` `all`? *ident*. [`parse_header`] reads it after
//! the comments are blanked and stops at the first token that does not fit.
//!
//! Which imported files' notation commands a file sees follows Lean's
//! `importModulesCore` (`Lean/Environment.lean`, v4.37.0-rc1):
//!
//! - a file without `module` imports everything transitively (its import
//!   level is `private`, so every module is imported with `importAll`);
//! - a `module` file sees its direct imports, and through an imported file
//!   `X` only what `X` imports with `public import` (transitively), except
//!   that an `import all X` also lets it see what `X` imports privately
//!   (with the same rule one level down). `meta` changes only whether IR is
//!   loaded, not what is visible.
//!
//! An entry of the notation table (Lean's parser extension) is exported at
//! every level, so a command declared outside a `public section` is visible
//! to importers as well; only the import edges decide. Checked with Lean on
//! small module files (see the report of this port).
//!
//! An import whose module is not a file of the tree (`Init.*`, `Lean.*`,
//! `Std.*`, or a dependency whose sources were not given) is recorded in
//! [`ModuleGraph::external`] and contributes no file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::notation_cmds::blank_source;

/// The modifiers of one `import`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ImportFlags {
    /// `public import`.
    pub(super) public: bool,
    /// `meta import`.
    pub(super) meta: bool,
    /// `import all`.
    pub(super) all: bool,
}

/// One `import` of a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Import {
    /// The module name.
    pub(super) module: String,
    /// Its modifiers.
    pub(super) flags: ImportFlags,
}

/// The header of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Header {
    /// The file starts with `module` (the module system is on).
    pub(super) is_module: bool,
    /// `prelude` (no implicit `import Init`).
    pub(super) prelude: bool,
    /// The imports, in order.
    pub(super) imports: Vec<Import>,
}

/// Read the header of `src`.
pub(super) fn parse_header(src: &str) -> Header {
    let blanked = blank_source(src);
    let mut words = blanked.text.split_whitespace().peekable();
    let mut header = Header::default();
    if words.peek() == Some(&"module") {
        header.is_module = true;
        words.next();
    }
    if words.peek() == Some(&"prelude") {
        header.prelude = true;
        words.next();
    }
    loop {
        let mut flags = ImportFlags::default();
        if words.peek() == Some(&"public") {
            flags.public = true;
            words.next();
        }
        if words.peek() == Some(&"meta") {
            flags.meta = true;
            words.next();
        }
        if words.peek() != Some(&"import") {
            break;
        }
        words.next();
        if words.peek() == Some(&"all") {
            flags.all = true;
            words.next();
        }
        let Some(module) = words.next() else {
            break;
        };
        header.imports.push(Import {
            module: module.trim_end_matches('.').to_string(),
            flags,
        });
    }
    header
}

/// One source file of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceFile {
    /// The name the reports use: the path relative to the checkout for the
    /// corpus (`Mathlib/Order/Basic.lean`), `<package>/<path>` for a
    /// dependency (`batteries/Batteries/Data/List/Basic.lean`).
    pub(super) key: String,
    /// The file on disk.
    pub(super) path: PathBuf,
    /// The module name (`Mathlib.Order.Basic`).
    pub(super) module: String,
}

/// Every `.lean` file below `dir`, sorted.
fn lean_files_below(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            lean_files_below(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("lean") {
            out.push(path);
        }
    }
}

/// `path` relative to `base`, with `/` separators.
fn relative(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The files of the library `lib` of the package at `root`: `<root>/<lib>.lean`
/// and every `.lean` file below `<root>/<lib>/`. Keys are `key_prefix`
/// followed by the path relative to `root`.
pub(super) fn library_files(root: &Path, lib: &str, key_prefix: &str) -> Vec<SourceFile> {
    let mut paths = Vec::new();
    let top = root.join(format!("{lib}.lean"));
    if top.is_file() {
        paths.push(top);
    }
    lean_files_below(&root.join(lib), &mut paths);
    paths
        .into_iter()
        .map(|path| {
            let rel = relative(root, &path);
            let module = rel.trim_end_matches(".lean").replace('/', ".");
            SourceFile {
                key: format!("{key_prefix}{rel}"),
                path,
                module,
            }
        })
        .collect()
}

/// The libraries of the package at `root`: every `X` with a file `X.lean`
/// and a directory `X/` at the top of the package, sorted.
pub(super) fn package_libraries(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut libs: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let stem = path.file_stem()?.to_str()?.to_string();
            let is_lean = path.extension().and_then(|x| x.to_str()) == Some("lean");
            (is_lean && path.is_file() && root.join(&stem).is_dir()).then_some(stem)
        })
        .collect();
    libs.sort();
    libs
}

/// The files of the Mathlib checkout `checkout`: the libraries `Mathlib`,
/// `Archive` and `Counterexamples` (those present).
pub(super) fn corpus_files(checkout: &Path) -> Vec<SourceFile> {
    ["Mathlib", "Archive", "Counterexamples"]
        .iter()
        .flat_map(|lib| library_files(checkout, lib, ""))
        .collect()
}

/// The files of every package directory below `deps` (sorted by name), each
/// with the libraries of [`package_libraries`]; keys are
/// `<package directory>/<path>`.
pub(super) fn dependency_files(deps: &Path) -> Vec<SourceFile> {
    let Ok(entries) = std::fs::read_dir(deps) else {
        return Vec::new();
    };
    let mut packages: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    packages.sort();
    let mut files = Vec::new();
    for package in packages {
        let Some(name) = package
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            continue;
        };
        for lib in package_libraries(&package) {
            files.extend(library_files(&package, &lib, &format!("{name}/")));
        }
    }
    files
}

/// A set of file indices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    /// An empty set for indices below `n`.
    pub(super) fn new(n: usize) -> BitSet {
        BitSet {
            words: vec![0; n.div_ceil(64)],
        }
    }

    /// Add `i`.
    pub(super) fn insert(&mut self, i: usize) {
        if let Some(word) = self.words.get_mut(i / 64) {
            *word |= 1 << (i % 64);
        }
    }

    /// Whether `i` is in the set.
    pub(super) fn contains(&self, i: usize) -> bool {
        self.words
            .get(i / 64)
            .is_some_and(|word| word & (1 << (i % 64)) != 0)
    }

    /// Add every element of `other`.
    pub(super) fn union_with(&mut self, other: &BitSet) {
        for (a, b) in self.words.iter_mut().zip(&other.words) {
            *a |= *b;
        }
    }

    /// Number of elements.
    pub(super) fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// The elements, ascending.
    pub(super) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(k, &word)| {
            (0..64)
                .filter(move |b| word & (1 << b) != 0)
                .map(move |b| k * 64 + b)
        })
    }
}

/// The import graph of a set of files.
#[derive(Clone, Debug, Default)]
pub(super) struct ModuleGraph {
    /// The files.
    pub(super) files: Vec<SourceFile>,
    /// Their headers.
    pub(super) headers: Vec<Header>,
    /// For every file, its imports that are files of the graph, in order.
    pub(super) edges: Vec<Vec<(usize, ImportFlags)>>,
    /// For every file, the imported module names that are not files of the
    /// graph.
    pub(super) external: Vec<Vec<String>>,
    /// The files in a topological order: every file after the files it
    /// imports (depth-first post-order from the files in index order).
    pub(super) topo: Vec<usize>,
    /// Position of every file in [`ModuleGraph::topo`].
    pub(super) topo_pos: Vec<usize>,
    /// Import edges that close a cycle (ignored; a valid tree has none).
    pub(super) cycle_edges: usize,
    /// Files whose module name another file already has (the later one is
    /// not reachable by import).
    pub(super) duplicate_modules: usize,
    by_key: HashMap<String, usize>,
    visible: Vec<BitSet>,
    transitive: Vec<BitSet>,
}

impl ModuleGraph {
    /// The graph of `files` with their `headers` (same order).
    pub(super) fn build(files: Vec<SourceFile>, headers: Vec<Header>) -> ModuleGraph {
        let n = files.len();
        let mut by_module: HashMap<&str, usize> = HashMap::new();
        let mut duplicate_modules = 0usize;
        for (i, file) in files.iter().enumerate() {
            if by_module.insert(file.module.as_str(), i).is_some() {
                duplicate_modules += 1;
            }
        }
        // The first file with a module name wins.
        for (i, file) in files.iter().enumerate().rev() {
            by_module.insert(file.module.as_str(), i);
        }
        let mut edges = Vec::with_capacity(n);
        let mut external = Vec::with_capacity(n);
        for i in 0..n {
            let mut own = Vec::new();
            let mut ext = Vec::new();
            for import in headers.get(i).map(|h| h.imports.as_slice()).unwrap_or(&[]) {
                match by_module.get(import.module.as_str()) {
                    Some(&j) if j != i => own.push((j, import.flags)),
                    _ => ext.push(import.module.clone()),
                }
            }
            edges.push(own);
            external.push(ext);
        }
        let by_key = files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.key.clone(), i))
            .collect();
        let mut graph = ModuleGraph {
            files,
            headers,
            edges,
            external,
            duplicate_modules,
            by_key,
            ..ModuleGraph::default()
        };
        graph.order();
        graph.closures();
        graph
    }

    /// Fill [`ModuleGraph::topo`] and [`ModuleGraph::topo_pos`].
    fn order(&mut self) {
        let n = self.files.len();
        // 0: not visited, 1: on the stack, 2: done.
        let mut mark = vec![0u8; n];
        let mut topo = Vec::with_capacity(n);
        for root in 0..n {
            if mark[root] != 0 {
                continue;
            }
            let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
            mark[root] = 1;
            while let Some(top) = stack.last_mut() {
                let (node, next) = *top;
                if let Some(&(child, _)) = self.edges[node].get(next) {
                    top.1 += 1;
                    match mark[child] {
                        0 => {
                            mark[child] = 1;
                            stack.push((child, 0));
                        }
                        1 => self.cycle_edges += 1,
                        _ => {}
                    }
                } else {
                    mark[node] = 2;
                    topo.push(node);
                    stack.pop();
                }
            }
        }
        let mut topo_pos = vec![0; n];
        for (pos, &file) in topo.iter().enumerate() {
            topo_pos[file] = pos;
        }
        self.topo = topo;
        self.topo_pos = topo_pos;
    }

    /// Fill the visibility sets; see the module documentation.
    fn closures(&mut self) {
        let n = self.files.len();
        let mut transitive = vec![BitSet::new(n); n];
        let mut exported = vec![BitSet::new(n); n];
        let mut all = vec![BitSet::new(n); n];
        for &i in &self.topo {
            let mut t = BitSet::new(n);
            let mut e = BitSet::new(n);
            let mut a = BitSet::new(n);
            for &(j, flags) in &self.edges[i] {
                if self.topo_pos[j] >= self.topo_pos[i] {
                    continue; // a cycle edge
                }
                t.insert(j);
                t.union_with(&transitive[j]);
                a.insert(j);
                a.union_with(if flags.all { &all[j] } else { &exported[j] });
                if flags.public {
                    e.insert(j);
                    e.union_with(&exported[j]);
                }
            }
            transitive[i] = t;
            exported[i] = e;
            all[i] = a;
        }
        drop(exported);
        let visible = all
            .into_iter()
            .enumerate()
            .map(|(i, a)| {
                let is_module = self.headers.get(i).is_some_and(|h| h.is_module);
                if is_module {
                    a
                } else {
                    transitive[i].clone()
                }
            })
            .collect();
        self.visible = visible;
        self.transitive = transitive;
    }

    /// Index of the file with key `key`.
    pub(super) fn index_of(&self, key: &str) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    /// Whether file `from` sees the notation commands of file `to` (by
    /// import; a file does not see itself through this).
    pub(super) fn sees(&self, from: usize, to: usize) -> bool {
        self.visible.get(from).is_some_and(|s| s.contains(to))
    }

    /// The files `from` sees by import.
    pub(super) fn visible(&self, from: usize) -> Option<&BitSet> {
        self.visible.get(from)
    }

    /// Every file `from` reaches through imports of any kind, as if every
    /// import were transitive (the model of the inventory's `imports.py`).
    pub(super) fn transitive(&self, from: usize) -> Option<&BitSet> {
        self.transitive.get(from)
    }
}
