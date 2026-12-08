//! **Gates G-IMP and G-A2 of wave W11** (step S1), and the regeneration of the shipped
//! declarations: the toolchain's shipped data and the state after a header against corpus data
//! outside the repository.
//!
//! * `g_imp_shipped_edges_equal_the_module_graph` (default run; skipped without
//!   `OXILEAN_MODORDER_ROOT`): `data/core.imports.jsonl` against w7's module graph
//!   (`allroots.graph.txt`, an independent producer that read the `.olean` headers of a Mathlib
//!   build): for every toolchain module the graph has, `is_module` and every edge with its three
//!   flags. Expected (design W11, counted from the graph): 2,620 modules, 11,673 edges equal; the
//!   37 other modules of the file are not in the graph. With the feature `instrument-faults` the
//!   planted fault (every `exported` read as `false`) must leave exactly 11,673 − 7,124 = 4,549
//!   edges equal.
//! * `decls_regenerate_from_the_dump` (default run; skipped without `OXILEAN_GRAMMAR_ROOT`): the
//!   encoder of `src/frontend/decls.rs` on the dump's `core.declnames.tsv` and
//!   `core.exports.jsonl` gives `data/core.decls.txt` byte for byte (the shipped file was written by
//!   an independent writer, `w11-s1-work/encode_decls.py`), and the shipped file reads back to the
//!   dump's numbers of constants and aliases.
//! * `g_a2_toolchain_only_gold_files` (`#[ignore]`: `OXILEAN_GOLD_ROOT`, `MATHLIB4_ROOT`): the gold
//!   files whose imports are all toolchain modules; for each, the header parsed from the source,
//!   [`HeaderState::build`], and the state compared with gold's `tokenset`, `allkindset` and
//!   `categories`. Expected: 152 files, 152 equal (design W11, M7).

mod gold;

use gold::reader::{corpus_files, GoldFile, GoldState, SetCache};
use oxilean_syntax::api::CommandParser;
use oxilean_syntax::frontend::decls;
use oxilean_syntax::frontend::header::HeaderState;
use oxilean_syntax::frontend::imports::{HeaderSyntax, ToolchainGraph};
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::grammar::embedded;
use oxilean_syntax::module::ImportGraph;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserEnv};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// The directory named by `var`, or `None` after printing why the test is skipped.
fn optional_dir(var: &str) -> Option<PathBuf> {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(dir) if dir.is_dir() => Some(dir),
        _ => {
            eprintln!("skipped: {var} is not set");
            None
        }
    }
}

/// `is_module` of every module of `allroots.graph.txt`.
fn graph_is_module(text: &str) -> HashMap<Name, bool> {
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

/// (modules compared, `is_module` equal, edges equal, edges in all) of `ours` against the graph.
fn compare_edges(ours: &ToolchainGraph, text: &str) -> (usize, usize, usize, usize) {
    let graph = gold::read_module_graph(text);
    let is_module = graph_is_module(text);
    let (mut modules, mut same_kind, mut equal, mut all) = (0, 0, 0, 0);
    for m in ours.modules() {
        let Some(theirs) = graph.imports_of(&m.module) else {
            continue;
        };
        modules += 1;
        if is_module.get(&m.module) == Some(&m.is_module) {
            same_kind += 1;
        }
        all += m.imports.len();
        equal += m.imports.iter().zip(theirs).filter(|(a, b)| a == b).count();
        assert_eq!(
            m.imports.len(),
            theirs.len(),
            "{}: number of imports",
            m.module
        );
    }
    (modules, same_kind, equal, all)
}

fn graph_text() -> Option<String> {
    let root = optional_dir(gold::ENV_MODORDER_ROOT)?;
    let path = root.join("allroots.graph.txt");
    Some(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

#[test]
fn g_imp_shipped_edges_equal_the_module_graph() {
    let Some(text) = graph_text() else { return };
    let ours = ToolchainGraph::shipped().expect("the shipped edges read");
    assert_eq!(ours.len(), 2_657, "modules in the file");
    let (modules, same_kind, equal, all) = compare_edges(&ours, &text);
    eprintln!(
        "G-IMP: {modules} modules, is_module equal {same_kind}, edges equal {equal} of {all}"
    );
    assert_eq!(
        (modules, same_kind, equal, all),
        (2_620, 2_620, 11_673, 11_673)
    );
}

#[cfg(feature = "instrument-faults")]
#[test]
fn g_imp_fault_exported_false_is_caught() {
    use oxilean_syntax::frontend::imports::ImportsFault;
    let Some(text) = graph_text() else { return };
    let ours =
        ToolchainGraph::parse_with_fault(embedded::CORE_IMPORTS, ImportsFault::ExportedFalse)
            .expect("the shipped edges read");
    let (_, _, equal, all) = compare_edges(&ours, &text);
    assert_eq!((equal, all), (11_673 - 7_124, 11_673));
}

#[test]
fn decls_regenerate_from_the_dump() {
    let Some(root) = optional_dir(gold::ENV_GRAMMAR_ROOT) else {
        return;
    };
    let read = |name: &str| {
        let path = root.join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let tsv = read("core.declnames.tsv");
    let exports = read("core.exports.jsonl");
    let text = decls::encode(&tsv, &exports).expect("the dump encodes");
    assert!(
        text == embedded::CORE_DECLS,
        "data/core.decls.txt is not the encoding of the dump"
    );
    let names: HashSet<&str> = tsv
        .lines()
        .skip(1)
        .filter_map(|l| l.split('\t').next())
        .collect();
    let aliases: HashSet<String> = exports
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|v| v["alias"].to_string())
        .collect();
    let index = decls::decode(embedded::CORE_DECLS).expect("the shipped declarations read");
    assert_eq!(index.len(), names.len(), "distinct constant names");
    assert_eq!(index.alias_count(), aliases.len(), "distinct alias names");
    eprintln!(
        "decls: {} distinct names, {} alias names, {} modules",
        index.len(),
        index.alias_count(),
        index.modules().len()
    );
}

/// The sets of `env` as gold writes them.
fn sets(env: &dyn ParserEnv) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut cats = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for c in env.category_names() {
        cats.insert(c.to_string());
        if let Some(cat) = env.category(&c) {
            for kind in cat.kinds.iter() {
                kinds.insert(format!("{c}:{kind}"));
            }
        }
    }
    let tokens = env
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
    (tokens, kinds, cats)
}

/// The gold files whose imports are all toolchain modules, with the number that differ from
/// gold (the samples printed).
fn toolchain_only(
    build: &dyn Fn(&Toolchain, &HeaderSyntax, Name) -> HeaderState,
) -> (usize, Vec<String>) {
    let gold_root = gold::gold_root();
    let mathlib = gold::dir_var(gold::ENV_MATHLIB4_ROOT);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let mut sets_cache = SetCache::new(&gold_root, 64);
    let mut files = 0;
    let mut differ = Vec::new();
    for path in corpus_files(&gold_root) {
        let file = GoldFile::open(&gold_root, &path);
        let h = &file.header;
        if h.import_failed {
            continue;
        }
        let toolchain_imports = h.imports.iter().all(|i| {
            Name::from_display(&i.module)
                .ok()
                .is_some_and(|m| toolchain.graph().get(&m).is_some())
        });
        if !toolchain_imports {
            continue;
        }
        files += 1;
        let source = gold::sources::read_source(&mathlib, &file.key);
        let input = InputContext::new(&source.text, &file.key);
        let header = toolchain.frontend().parse_header(&input);
        let syntax = HeaderSyntax::read(&header.syntax);
        let main_module = Name::from_display(&h.module).unwrap_or_else(|_| Name::anonymous());
        let state = build(&toolchain, &syntax, main_module);
        let (tokens, kinds, cats) = sets(&state.env);
        let want = GoldState::after_header(h, &mut sets_cache);
        let mut what = Vec::new();
        if tokens != want.tokens {
            what.push("tokens");
        }
        if kinds != want.kinds {
            what.push("kinds");
        }
        if cats != want.categories {
            what.push("categories");
        }
        if !state.issues.is_empty() {
            what.push("issues");
        }
        if !what.is_empty() {
            differ.push(format!(
                "{}: {} (data not shipped: {:?})",
                file.key,
                what.join(", "),
                state.data_not_shipped
            ));
        }
    }
    (files, differ)
}

#[test]
#[ignore = "reads the gold dump and the corpus sources (OXILEAN_GOLD_ROOT, MATHLIB4_ROOT)"]
fn g_a2_toolchain_only_gold_files() {
    let (files, differ) = toolchain_only(&HeaderState::build);
    eprintln!(
        "G-A2: {files} toolchain-only files, {} equal",
        files - differ.len()
    );
    for d in &differ {
        eprintln!("  {d}");
    }
    assert_eq!(files, 152, "toolchain-only files");
    assert!(differ.is_empty(), "{} files differ", differ.len());
}

#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "reads the gold dump and the corpus sources (OXILEAN_GOLD_ROOT, MATHLIB4_ROOT)"]
fn g_a2_fault_ignore_has_data_is_caught() {
    use oxilean_syntax::frontend::header::HeaderFault;
    let (files, differ) = toolchain_only(&|t, s, m| {
        HeaderState::build_with_fault(t, s, m, HeaderFault::IgnoreHasData)
    });
    eprintln!(
        "G-A2 under IgnoreHasData: {} of {files} files differ",
        differ.len()
    );
    assert!(!differ.is_empty());
}
