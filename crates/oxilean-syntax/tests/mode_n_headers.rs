//! **Gate G-B1 of wave W11** (step S3) and the summaries of the dump.
//!
//! * `every_toolchain_summary_reads_back_equal` (default run): every summary the toolchain makes
//!   from the shipped records serializes to JSON and reads back equal.
//! * `g_b1_every_header_from_dump_summaries` (`#[ignore]`: `OXILEAN_GRAMMAR_ROOT`,
//!   `OXILEAN_MODORDER_ROOT`, `OXILEAN_GOLD_ROOT`, `MATHLIB4_ROOT`): the state after the header of
//!   every gold file whose import did not fail, with summaries made from the grammar dump's
//!   records over the shipped toolchain ([`mode_n::dump_summaries`], [`mode_n::headers`]), against
//!   gold's `tokenset`, `allkindset` and `categories`; the import lines read from the source
//!   against gold's header. Expected (design W11, M7, from the gold dump; the design's Python
//!   model of the same rules gives 9,307 and names the input of the last one, the toolchain
//!   modules outside `import Lean, Lake`): 9,308 files, 9,308 equal, 9,308 with gold's import
//!   lines. Summary `<OXILEAN_SYNTAX_OUT>/w11/g-b1.summary.json`, rows `g-b1.tsv`.
//! * `g_b1_fault_all_imports_public_is_caught` (`#[ignore]`, feature `instrument-faults`): every
//!   import read as `public` (rule 3 lost) must make files differ.
//! * `dump_summary_sizes` (`#[ignore]`: `OXILEAN_GRAMMAR_ROOT`, `OXILEAN_MODORDER_ROOT`): the
//!   serialized size (JSON) of the dump-made summaries with and without declarations, and the
//!   time to read them back (design W11, M4: the first figure of the format decision).

mod gold;
mod mode_n;

use mode_n::dump_summaries::dump_summaries;
use mode_n::headers::{cached, header_pass, Inputs};
use oxilean_syntax::frontend::cache::HeaderStateCache;
use oxilean_syntax::frontend::layered::Layered;
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use std::sync::Mutex;
use std::time::Instant;

#[test]
fn every_toolchain_summary_reads_back_equal() {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let mut n = 0;
    for m in toolchain.graph().modules() {
        if let Some(s) = toolchain.summary(&m.module) {
            let text = s.to_json().expect("serializes");
            let back = ModuleSummary::from_json(&text).expect("reads back");
            assert_eq!(back, *s, "{}", m.module);
            n += 1;
        }
    }
    // Every module of `import Lean, Lake` has a summary (its header at least).
    assert_eq!(n, 2_620, "toolchain summaries");
    eprintln!("{n} toolchain summaries read back equal");
}

fn graph_text() -> String {
    let root = gold::dir_var(gold::ENV_MODORDER_ROOT);
    let path = root.join("allroots.graph.txt");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn layered(with_decls: bool) -> Layered {
    let grammar_root = gold::dir_var(gold::ENV_GRAMMAR_ROOT);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let t = Instant::now();
    let (summaries, counts) = dump_summaries(&grammar_root, &graph_text(), &toolchain, with_decls);
    eprintln!(
        "dump summaries: {} in {:.1} s, {counts:?}",
        summaries.len(),
        t.elapsed().as_secs_f64()
    );
    let t = Instant::now();
    let source = Layered::new(toolchain, summaries).expect("the summaries layer");
    eprintln!(
        "layered: {} summaries in {:.1} s, duplicates {:?}",
        source.len(),
        t.elapsed().as_secs_f64(),
        source.duplicates()
    );
    source
}

#[test]
#[ignore = "reads the grammar dump, the module graph, the gold dump and the corpus sources"]
fn g_b1_every_header_from_dump_summaries() {
    let started = Instant::now();
    let source = layered(true);
    let inputs = Inputs::from_env();
    let out = gold::out_dir("w11");
    let table = Mutex::new(gold::table::Table::create(
        &out,
        "g-b1",
        &["file", "state", "what", "data_not_shipped"],
    ));
    let cache = HeaderStateCache::default();
    let build = cached(&cache);
    let pass = header_pass(&source, &build, &inputs, &table);
    let mut gate = gold::table::Gate::start(&out, "g-b1");
    gate.expect("files whose import did not fail", 9_308, pass.files as u64);
    gate.expect(
        "files equal to gold in tokenset, allkindset and categories",
        9_308,
        pass.equal as u64,
    );
    gate.expect(
        "files whose import lines and `module` flag equal gold's header",
        9_308,
        pass.imports_equal as u64,
    );
    gate.report(
        "files with a header issue (import failure, parser not built, declarations)",
        pass.with_issues as u64,
    );
    gate.report(
        "files loading a module whose data the source does not have",
        pass.data_not_shipped as u64,
    );
    let d = source.duplicates();
    gate.report(
        "parser keys registered by two summaries",
        d.parser_keys.len() as u64,
    );
    gate.report("definitions in two summaries", d.defs.len() as u64);
    let stats = cache.stats();
    gate.report("header states filed", stats.filed);
    gate.report("header states served, same times", stats.served_same_times);
    gate.report("header states served, re-stamped", stats.served_retiered);
    gate.report("header states, re-stamping refused", stats.retier_refused);
    gate.report("seconds", started.elapsed().as_secs());
    for line in pass.differ.iter().take(50) {
        gate.sample(line.clone());
    }
    eprintln!(
        "G-B1: {} files, {} equal, {} imports equal, {} with issues, {} data not shipped, {stats:?}, {} s",
        pass.files,
        pass.equal,
        pass.imports_equal,
        pass.with_issues,
        pass.data_not_shipped,
        started.elapsed().as_secs()
    );
    for line in pass.differ.iter().take(50) {
        eprintln!("  {line}");
    }
    gate.finish();
}

#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "reads the grammar dump, the module graph, the gold dump and the corpus sources"]
fn g_b1_fault_all_imports_public_is_caught() {
    use oxilean_syntax::frontend::header::{HeaderFault, HeaderState};
    let source = layered(false);
    let inputs = Inputs::from_env();
    let out = gold::out_dir("w11");
    let table = Mutex::new(gold::table::Table::create(
        &out,
        "g-b1-fault-all-public",
        &["file", "state", "what", "data_not_shipped"],
    ));
    let build = |s: &Layered, h: &_, m| {
        HeaderState::build_from_with_fault(s, h, m, HeaderFault::AllImportsPublic)
    };
    let pass = header_pass(&source, &build, &inputs, &table);
    let different = pass.files - pass.equal;
    eprintln!(
        "G-B1 under AllImportsPublic: {} files, {different} differ",
        pass.files
    );
    assert!(different > 0, "the planted fault was not caught");
}

#[test]
#[ignore = "reads the grammar dump and the module graph"]
fn dump_summary_sizes() {
    let grammar_root = gold::dir_var(gold::ENV_GRAMMAR_ROOT);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let graph = graph_text();
    for with_decls in [false, true] {
        let (summaries, _) = dump_summaries(&grammar_root, &graph, &toolchain, with_decls);
        let texts: Vec<String> = summaries
            .iter()
            .map(|s| s.to_json().expect("serializes"))
            .collect();
        let bytes: usize = texts.iter().map(String::len).sum();
        let largest = texts.iter().map(String::len).max().unwrap_or(0);
        let t = Instant::now();
        for text in &texts {
            let back = ModuleSummary::from_json(text).expect("reads back");
            assert!(!back.module.is_anonymous());
        }
        eprintln!(
            "summaries (declarations {with_decls}): {} files, {bytes} bytes JSON, largest {largest}, read back in {:.2} s",
            texts.len(),
            t.elapsed().as_secs_f64()
        );
    }
}
