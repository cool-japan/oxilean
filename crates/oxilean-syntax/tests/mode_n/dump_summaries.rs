//! **Summaries made from the grammar dump's records** (design W11, M4 stage b1; test code): the
//! second producer of [`ModuleSummary`]s beside the source (step S4), for the modules of
//! Mathlib and its packages.
//!
//! Inputs, read from disk: `OXILEAN_GRAMMAR_ROOT/mathlib.{jsonl,consts.jsonl,mappings.jsonl,
//! aliases.jsonl,namespaces.jsonl,declnames.tsv,exports.jsonl}` (the environment of `import
//! Mathlib` without the toolchain's modules) and `OXILEAN_MODORDER_ROOT/allroots.graph.txt`
//! (every module's header: `is_module` and its imports, read from the `.olean` files by w7's
//! modorder tool). Grouping, by the field that names the module whose `.olean` holds the entry:
//!
//! * parser registrations by `reg_module` (the module that registers them), in `reg_index`
//!   order;
//! * categories with `new_here` (the dump repeats the toolchain's with `new_here: false`),
//!   definitions, parser-typed constants, character mappings and namespaces by `module`;
//! * aliases with `new_here` by `decl_module` (the dump repeats the toolchain's 75);
//! * declarations and `export` aliases by `module`.
//!
//! Every module of the graph that is not a toolchain module gets a summary (most have no
//! record: they register nothing); none is made for a toolchain module.

use crate::gold;
use oxilean_syntax::frontend::summary::{
    ModuleSummary, SummaryAlias, SummaryCategory, SummaryConst, SummaryDecl, SummaryExport,
    SummaryImport, SummaryParser, SummaryScope,
};
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::grammar::{
    ConstRecord, GrammarLayer, LayerKind, MappingRecord, NamespacesRecord, Scope,
};
use oxilean_syntax::name::Name;
use std::collections::HashMap;
use std::path::Path;

/// What the producer read.
#[derive(Clone, Debug, Default)]
pub struct DumpCounts {
    /// Modules of the graph (all).
    pub graph_modules: usize,
    /// Summaries made (graph modules that are not toolchain modules).
    pub summaries: usize,
    /// Parser registrations, categories, definitions, constants, mappings, aliases, namespace
    /// names, declarations and `export` aliases placed in a summary.
    pub parsers: usize,
    /// Categories placed.
    pub categories: usize,
    /// Definitions placed.
    pub defs: usize,
    /// Constants placed.
    pub consts: usize,
    /// Mappings placed.
    pub mappings: usize,
    /// Aliases placed.
    pub aliases: usize,
    /// Namespace names placed.
    pub namespaces: usize,
    /// Declarations placed.
    pub decls: usize,
    /// `export` aliases placed.
    pub exports: usize,
    /// Records whose module has no summary (not a graph module, or a toolchain module), by kind.
    pub unplaced: Vec<String>,
}

/// Whether `module` has a summary; counts the record of `kind` as unplaced otherwise.
fn place(
    summaries: &HashMap<Name, ModuleSummary>,
    unplaced: &mut HashMap<String, usize>,
    kind: &str,
    module: &Name,
) -> bool {
    let known = summaries.contains_key(module);
    if !known {
        *unplaced.entry(kind.to_owned()).or_insert(0) += 1;
    }
    known
}

fn read(root: &Path, name: &str) -> String {
    let path = root.join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `is_module` of every module of `allroots.graph.txt`.
pub fn graph_is_module(text: &str) -> HashMap<Name, bool> {
    text.lines()
        .filter(|l| l.starts_with("G "))
        .filter_map(|l| {
            let mut words = l[2..].split(' ');
            let module = Name::from_display(words.next()?).ok()?;
            let flag = words.find_map(|w| w.strip_prefix("is_module="))?;
            Some((module, flag == "true" || flag == "1"))
        })
        .collect()
}

/// The summaries of every non-toolchain module of the graph, from the dump's records; with
/// `with_decls` false the declarations and `export` aliases are left out (they are not read by
/// the parser state after a header).
pub fn dump_summaries(
    grammar_root: &Path,
    graph_text: &str,
    toolchain: &Toolchain,
    with_decls: bool,
) -> (Vec<ModuleSummary>, DumpCounts) {
    let graph = gold::read_module_graph(graph_text);
    let is_module = graph_is_module(graph_text);
    let mut counts = DumpCounts {
        graph_modules: graph.len(),
        ..DumpCounts::default()
    };
    let mut summaries: HashMap<Name, ModuleSummary> = HashMap::new();
    for (module, imports) in &graph {
        if toolchain.graph().get(module).is_some() {
            continue;
        }
        let mut s = ModuleSummary::new(
            module.clone(),
            is_module.get(module).copied().unwrap_or(false),
        );
        s.imports = imports.iter().map(SummaryImport::from).collect();
        summaries.insert(module.clone(), s);
    }
    counts.summaries = summaries.len();
    let mut unplaced: HashMap<String, usize> = HashMap::new();
    let mut known_modules: Vec<Name> = summaries.keys().cloned().collect();
    known_modules.sort();
    // Records of the parser side.
    let mut layer = GrammarLayer::new(LayerKind::Mathlib);
    for file in ["mathlib.jsonl", "mathlib.aliases.jsonl"] {
        layer
            .add_text(&read(grammar_root, file))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let mut parsers: Vec<(Name, SummaryParser)> = Vec::new();
    for entry in layer.parsers() {
        let scope = match entry.scope {
            Scope::Global => SummaryScope::Global,
            Scope::Scoped => SummaryScope::Scoped(entry.ns.clone().unwrap_or_default()),
            Scope::Local => panic!("a local registration in the environment dump"),
        };
        let reg_index = entry
            .reg_index
            .unwrap_or_else(|| panic!("{}:{} without reg_index", entry.cat, entry.decl));
        parsers.push((
            entry.reg_module.clone(),
            SummaryParser {
                cat: entry.cat.clone(),
                decl: entry.decl.clone(),
                kind: entry.kind.clone(),
                leading: entry.leading,
                prec: entry.prec,
                lhs_prec: entry.lhs_prec,
                prio: entry.prio,
                origin: entry.origin.clone(),
                scope,
                reg_index,
                decl_module: entry.module.clone(),
                file: entry.file.clone(),
                line: entry.line,
                refs: entry.refs.clone(),
                tree_form: entry.tree_form.clone(),
                tree: entry.tree.clone(),
            },
        ));
    }
    let mut cats = Vec::new();
    for c in layer.categories() {
        if c.new_here {
            cats.push((
                c.module.clone(),
                SummaryCategory {
                    name: c.name.clone(),
                    decl: c.decl.clone(),
                    behavior: c.behavior,
                    reg_index: c.reg_index,
                },
            ));
        }
    }
    let defs: Vec<_> = layer.defs().cloned().collect();
    let aliases: Vec<_> = layer.aliases().filter(|a| a.new_here).cloned().collect();
    for (module, p) in parsers {
        if place(&summaries, &mut unplaced, "parser", &module) {
            counts.parsers += 1;
            if let Some(s) = summaries.get_mut(&module) {
                s.parsers.push(p);
            }
        }
    }
    for (module, c) in cats {
        if place(&summaries, &mut unplaced, "category", &module) {
            counts.categories += 1;
            if let Some(s) = summaries.get_mut(&module) {
                s.categories.push(c);
            }
        }
    }
    for d in defs {
        if place(&summaries, &mut unplaced, "def", &d.module) {
            counts.defs += 1;
            if let Some(s) = summaries.get_mut(&d.module) {
                s.defs.push(d);
            }
        }
    }
    for a in aliases {
        if place(&summaries, &mut unplaced, "alias", &a.decl_module) {
            counts.aliases += 1;
            if let Some(s) = summaries.get_mut(&a.decl_module) {
                s.aliases.push(SummaryAlias {
                    record: a,
                    meta_initializer: None,
                });
            }
        }
    }
    for line in read(grammar_root, "mathlib.consts.jsonl").lines() {
        if line.trim().is_empty() {
            continue;
        }
        let c: ConstRecord = serde_json::from_str(line).unwrap_or_else(|e| panic!("const: {e}"));
        if place(&summaries, &mut unplaced, "const", &c.module) {
            counts.consts += 1;
            if let Some(s) = summaries.get_mut(&c.module) {
                // The grammar dump does not record `isMarkedMeta`.
                s.consts.push(SummaryConst {
                    name: c.name,
                    ty: c.ty,
                    meta: None,
                });
            }
        }
    }
    for line in read(grammar_root, "mathlib.mappings.jsonl").lines() {
        if line.trim().is_empty() {
            continue;
        }
        let m: MappingRecord =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("mapping: {e}"));
        if place(&summaries, &mut unplaced, "mapping", &m.module) {
            counts.mappings += 1;
            if let Some(s) = summaries.get_mut(&m.module) {
                s.mappings.push(m);
            }
        }
    }
    for line in read(grammar_root, "mathlib.namespaces.jsonl").lines() {
        if line.trim().is_empty() {
            continue;
        }
        let n: NamespacesRecord =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("namespaces: {e}"));
        if place(&summaries, &mut unplaced, "namespaces", &n.module) {
            counts.namespaces += n.names.len();
            if let Some(s) = summaries.get_mut(&n.module) {
                s.namespaces.extend(n.names);
            }
        }
    }
    if with_decls {
        let tsv = read(grammar_root, "mathlib.declnames.tsv");
        for line in tsv.lines().skip(1) {
            let mut cols = line.split('\t');
            let (Some(name), Some(module), Some(protected), Some(exported)) =
                (cols.next(), cols.next(), cols.next(), cols.next())
            else {
                panic!("declnames line {line:?}");
            };
            let module = Name::from_display(module).unwrap_or_else(|e| panic!("{module}: {e:?}"));
            if place(&summaries, &mut unplaced, "decl", &module) {
                counts.decls += 1;
                let name = oxilean_syntax::frontend::decls::read_name_field(name)
                    .unwrap_or_else(|e| panic!("{e}"));
                if let Some(s) = summaries.get_mut(&module) {
                    s.decls.push(SummaryDecl {
                        name,
                        protected: protected == "1",
                        exported: exported == "1",
                    });
                }
            }
        }
        #[derive(serde::Deserialize)]
        struct ExportLine {
            module: Name,
            alias: Name,
            target: Name,
        }
        for line in read(grammar_root, "mathlib.exports.jsonl").lines() {
            if line.trim().is_empty() {
                continue;
            }
            let e: ExportLine =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("export: {e}"));
            if place(&summaries, &mut unplaced, "export", &e.module) {
                counts.exports += 1;
                if let Some(s) = summaries.get_mut(&e.module) {
                    s.exports.push(SummaryExport {
                        alias: e.alias,
                        target: e.target,
                    });
                }
            }
        }
    }
    let mut unplaced: Vec<String> = unplaced
        .into_iter()
        .map(|(k, n)| format!("{k}: {n}"))
        .collect();
    unplaced.sort();
    counts.unplaced = unplaced;
    let mut out: Vec<ModuleSummary> = Vec::with_capacity(known_modules.len());
    for m in known_modules {
        if let Some(mut s) = summaries.remove(&m) {
            s.parsers.sort_by_key(|p| p.reg_index);
            out.push(s);
        }
    }
    (out, counts)
}
