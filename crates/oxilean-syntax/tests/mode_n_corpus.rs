//! **The mode-N corpus gates of wave W11, step S4** (all `#[ignore]`: they read the gold dump,
//! the module graph and the corpus sources).
//!
//! * `g_graph_every_header_equals_the_module_graph` (`OXILEAN_MODORDER_ROOT`,
//!   `OXILEAN_GOLD_ROOT`, `MATHLIB4_ROOT`): the import edges of every gold module, read from its
//!   header in mode N ([`mode_n::graph`]), against `allroots.graph.txt`. Expected (written into
//!   the step's log before the first run, from an independent pass of Python over the gold
//!   headers and the graph): 9,308 headers, 9,159 modules in the graph, 9,159 equal; the 149
//!   modules the graph does not have are listed (`<OXILEAN_SYNTAX_OUT>/w11/g-graph.*`).
//! * `g_graph_fault_drop_all_is_caught` (the same variables): `import all` read as a plain
//!   import makes exactly the 28 gold modules of the graph with an `all` edge differ.
//! * `mode_n_corpus_run` (`OXILEAN_GOLD_ROOT`, `MATHLIB4_ROOT`, `OXILEAN_MODE_N_ROOTS`; optional
//!   `OXILEAN_MODE_N_LIMIT`, `OXILEAN_MODE_N_THREADS`, `OXILEAN_SUMMARY_DIR`,
//!   `OXILEAN_GRAMMAR_ROOT` with `OXILEAN_MODORDER_ROOT` to compare the summaries with the
//!   dump's): the corpus driver of mode N ([`mode_n::corpus`]); it reports what it counted (the
//!   expectation of a bounded run is written into the step's log before the run).
//! * `g_b2_every_header_from_source_summaries` (`OXILEAN_SUMMARY_DIR` filled by a corpus run,
//!   `OXILEAN_GOLD_ROOT`, `MATHLIB4_ROOT`; `OXILEAN_GRAMMAR_ROOT` with `OXILEAN_MODORDER_ROOT`
//!   for the modules the directory does not have): gate G-B2, the state after the header of
//!   every gold file with the summaries made from source, against gold's sets
//!   ([`mode_n::headers`]). The modules the directory has no summary of are taken from the dump
//!   and counted; the files whose import closure holds a `Partial` summary are counted and
//!   listed before the comparison and left out of it. Expected (design W11, M7): every file
//!   compared is equal. `g_b2_fault_export_local_is_caught` (feature `instrument-faults`): the
//!   same over the summaries a corpus run made under `OXILEAN_MODE_N_FAULT=export-local`
//!   (directory `OXILEAN_SUMMARY_DIR_FAULT`): files must differ.
//! * `source_summary_sizes` (`OXILEAN_SUMMARY_DIR`): the size of the summaries made from source
//!   and the time to read them back.

mod gold;
mod mode_n;

use mode_n::corpus::{corpus_run, CorpusConfig};
use mode_n::graph::{graph_pass, GraphFault};
use mode_n::headers::Inputs;
use std::sync::Mutex;
use std::time::Instant;

fn graph_text() -> String {
    let root = gold::dir_var(gold::ENV_MODORDER_ROOT);
    let path = root.join("allroots.graph.txt");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
#[ignore = "reads the module graph, the gold dump and the corpus sources"]
fn g_graph_every_header_equals_the_module_graph() {
    let started = Instant::now();
    let inputs = Inputs::from_env();
    let out = gold::out_dir("w11");
    let table = Mutex::new(gold::table::Table::create(
        &out,
        "g-graph",
        &["file", "module", "state", "detail"],
    ));
    let pass = graph_pass(&inputs, &graph_text(), None, &table);
    let list = gold::table::write_list(&out, "g-graph-not-in-graph", &pass.not_in_graph);
    let mut gate = gold::table::Gate::start(&out, "g-graph");
    gate.expect(
        "gold headers whose import did not fail",
        9_308,
        pass.files as u64,
    );
    gate.expect("modules the graph has", 9_159, pass.in_graph as u64);
    gate.expect(
        "modules whose edges equal the graph's",
        9_159,
        pass.equal as u64,
    );
    gate.exceptions(
        &list,
        pass.not_in_graph.len(),
        "not reachable from the roots of allroots.lean (Archive, Counterexamples, package modules)",
    );
    gate.report("seconds", started.elapsed().as_secs());
    for line in pass.differ.iter().take(50) {
        gate.sample(line.clone());
    }
    eprintln!(
        "G-GRAPH: {} headers, {} in graph, {} equal, {} not in graph, {} s",
        pass.files,
        pass.in_graph,
        pass.equal,
        pass.not_in_graph.len(),
        started.elapsed().as_secs()
    );
    for line in pass.differ.iter().take(20) {
        eprintln!("  {line}");
    }
    gate.finish();
}

#[test]
#[ignore = "reads the module graph, the gold dump and the corpus sources"]
fn g_graph_fault_drop_all_is_caught() {
    let inputs = Inputs::from_env();
    let out = gold::out_dir("w11");
    let table = Mutex::new(gold::table::Table::create(
        &out,
        "g-graph-fault-drop-all",
        &["file", "module", "state", "detail"],
    ));
    let pass = graph_pass(&inputs, &graph_text(), Some(GraphFault::DropAll), &table);
    let different = pass.in_graph - pass.equal;
    eprintln!("G-GRAPH under DropAll: {different} modules differ");
    assert_eq!(different, 28, "the planted fault's witnesses");
}

#[test]
#[ignore = "reads the gold dump and the corpus sources; runs every file of the bound"]
fn mode_n_corpus_run() {
    use oxilean_syntax::frontend::toolchain::Toolchain;
    let started = Instant::now();
    let inputs = Inputs::from_env();
    let cfg = CorpusConfig::from_env();
    let dump = std::env::var_os(gold::ENV_GRAMMAR_ROOT).map(|_| {
        let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
        let grammar_root = gold::dir_var(gold::ENV_GRAMMAR_ROOT);
        let (summaries, _) =
            mode_n::dump_summaries::dump_summaries(&grammar_root, &graph_text(), &toolchain, false);
        summaries
            .into_iter()
            .map(|s| (s.module.clone(), s))
            .collect::<std::collections::HashMap<_, _>>()
    });
    let run = corpus_run(&inputs, &cfg, dump.as_ref());
    let mut gate = gold::table::Gate::start(&cfg.out, "mode-n-corpus");
    gate.report("modules in the bound", run.closure as u64);
    gate.report("files run now", run.run as u64);
    gate.report("files resumed", run.resumed as u64);
    gate.report(
        "files whose import failed in gold",
        run.import_failed as u64,
    );
    gate.report("command rows", run.commands as u64);
    gate.report("rows in a known state, identical", run.identical as u64);
    gate.report("rows in a known state, not identical", run.different as u64);
    gate.report("rows under a carried state gap", run.carried as u64);
    gate.report("partial summaries", run.partial as u64);
    // The three figures (step S4j; decision D3.5): known (the gate: different must be 0),
    // assumed by the mode of the gold record (only `full` is evidence that the assumption held:
    // in a `scoped` record Lean did not run the user's code either), gap.
    gate.report("rows under a real gap", run.gap as u64);
    gate.report("assumed summaries", run.assumed_summaries as u64);
    let modes: std::collections::BTreeSet<&String> = run
        .assumed_identical
        .keys()
        .chain(run.assumed_different.keys())
        .collect();
    for mode in modes {
        gate.report(
            &format!("rows assumed, identical, gold mode {mode}"),
            run.assumed_identical.get(mode).copied().unwrap_or(0) as u64,
        );
        gate.report(
            &format!("rows assumed, not identical, gold mode {mode}"),
            run.assumed_different.get(mode).copied().unwrap_or(0) as u64,
        );
    }
    for (cause, n) in &run.assumed_engine_gaps {
        gate.report(
            &format!("rows under a real gap: an Assumed state, the command ends in the engine gap `{cause}`"),
            *n as u64,
        );
    }
    eprintln!(
        "THREE FIGURES (assume={}): known {} identical / {} different; assumed {:?} identical / {:?} different; gap {}",
        run.assume,
        run.identical,
        run.different,
        run.assumed_identical,
        run.assumed_different,
        run.gap
    );
    gate.report("summaries equal to the dump's", run.summaries_equal as u64);
    gate.report(
        "summaries different from the dump's",
        run.summaries_different as u64,
    );
    gate.report("seconds", started.elapsed().as_secs());
    gate.report(
        "seconds of the header step, summed over the files",
        run.header_seconds as u64,
    );
    for (figure, (sum, largest, module)) in &run.opens.figures {
        gate.note(format!(
            "possible opens: {figure}: sum {sum}, largest {largest} {module}"
        ));
    }
    for (cause, n) in run.causes.iter().take(20) {
        gate.note(format!("{n} partial: {cause}"));
    }
    for line in run.samples.iter().take(50) {
        gate.sample(line.clone());
    }
    eprintln!(
        "mode-N corpus run: {run:#?} in {} s",
        started.elapsed().as_secs()
    );
    gate.finish();
}

/// The summaries of a directory (`<Module/Path>.summary.json`, any depth).
fn read_summary_dir(
    dir: &std::path::Path,
) -> Vec<oxilean_syntax::frontend::summary::ModuleSummary> {
    use oxilean_syntax::frontend::summary::ModuleSummary;
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let rd = std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display()));
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else if path.to_string_lossy().ends_with(".summary.json") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                out.push(
                    ModuleSummary::from_json(&text)
                        .unwrap_or_else(|e| panic!("{}: {e}", path.display())),
                );
            }
        }
    }
    out
}

/// What G-B2 measured: (files compared, equal, left out for a partial closure).
fn g_b2(dir_var: &str, name: &str) -> (usize, usize, usize) {
    use mode_n::headers::{cached, header_pass};
    use oxilean_syntax::frontend::cache::HeaderStateCache;
    use oxilean_syntax::frontend::layered::Layered;
    use oxilean_syntax::frontend::summary::SummaryStatus;
    use oxilean_syntax::frontend::toolchain::Toolchain;
    use oxilean_syntax::name::Name;
    use std::collections::{HashMap, HashSet};
    let started = Instant::now();
    let dir = gold::dir_var(dir_var);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let mut summaries = read_summary_dir(&dir);
    let from_source = summaries.len();
    let have: HashSet<Name> = summaries.iter().map(|s| s.module.clone()).collect();
    let mut from_dump = 0;
    if std::env::var_os(gold::ENV_GRAMMAR_ROOT).is_some() {
        let grammar_root = gold::dir_var(gold::ENV_GRAMMAR_ROOT);
        let (dump, _) =
            mode_n::dump_summaries::dump_summaries(&grammar_root, &graph_text(), &toolchain, true);
        for s in dump {
            if !have.contains(&s.module) {
                from_dump += 1;
                summaries.push(s);
            }
        }
    }
    let imports: HashMap<Name, Vec<Name>> = summaries
        .iter()
        .map(|s| {
            (
                s.module.clone(),
                s.imports.iter().map(|i| i.module.clone()).collect(),
            )
        })
        .collect();
    let partial: HashSet<Name> = summaries
        .iter()
        .filter(|s| matches!(s.status, SummaryStatus::Partial { .. }))
        .map(|s| s.module.clone())
        .collect();
    let source = Layered::new(toolchain, summaries).expect("the summaries layer");
    let mut inputs = Inputs::from_env();
    // The files whose import closure holds a partial summary: listed, left out.
    let mut left_out = Vec::new();
    inputs.files.retain(|path| {
        let file = gold::reader::GoldFile::open(&inputs.gold_root, path);
        let module = Name::from_display(&file.header.module).unwrap_or_else(|_| Name::anonymous());
        let mut seen: HashSet<&Name> = HashSet::new();
        let mut todo: Vec<&Name> = imports.get(&module).into_iter().flatten().collect();
        let mut hit = None;
        while let Some(m) = todo.pop() {
            if !seen.insert(m) {
                continue;
            }
            if partial.contains(m) {
                hit = Some(m.clone());
                break;
            }
            todo.extend(imports.get(m).into_iter().flatten());
        }
        match hit {
            Some(m) if !file.header.import_failed => {
                left_out.push(format!("{} (imports {m})", file.key));
                false
            }
            _ => true,
        }
    });
    left_out.sort();
    let out = gold::out_dir("w11");
    let list = gold::table::write_list(&out, &format!("{name}-partial-closures"), &left_out);
    let table = Mutex::new(gold::table::Table::create(
        &out,
        name,
        &["file", "state", "what", "data_not_shipped"],
    ));
    let cache = HeaderStateCache::default();
    let build = cached(&cache);
    let pass = header_pass(&source, &build, &inputs, &table);
    let mut gate = gold::table::Gate::start(&out, name);
    gate.report("summaries from source", from_source as u64);
    gate.report(
        "summaries from the dump (no source summary)",
        from_dump as u64,
    );
    gate.report("partial summaries", partial.len() as u64);
    gate.exceptions(
        &list,
        left_out.len(),
        "the import closure holds a Partial summary",
    );
    gate.expect(
        "files compared",
        9_308_u64.saturating_sub(left_out.len() as u64),
        pass.files as u64,
    );
    gate.report("files equal to gold's sets", pass.equal as u64);
    gate.report("files with gold's import lines", pass.imports_equal as u64);
    gate.report("seconds", started.elapsed().as_secs());
    for line in pass.differ.iter().take(50) {
        gate.sample(line.clone());
    }
    eprintln!(
        "{name}: {from_source} from source, {from_dump} from the dump, {} partial, {} left out, {} compared, {} equal, {} s",
        partial.len(),
        left_out.len(),
        pass.files,
        pass.equal,
        started.elapsed().as_secs()
    );
    for line in pass.differ.iter().take(20) {
        eprintln!("  {line}");
    }
    let measured = (pass.files, pass.equal, left_out.len());
    gate.finish();
    measured
}

#[test]
#[ignore = "reads the summaries of a corpus run, the gold dump and the corpus sources"]
fn g_b2_every_header_from_source_summaries() {
    let (files, equal, _) = g_b2("OXILEAN_SUMMARY_DIR", "g-b2");
    assert_eq!(equal, files, "G-B2: every file compared equals gold's sets");
}

#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "reads the summaries of a corpus run under the fault, the gold dump and the sources"]
fn g_b2_fault_export_local_is_caught() {
    let (files, equal, _) = g_b2("OXILEAN_SUMMARY_DIR_FAULT", "g-b2-fault-export-local");
    assert!(
        equal < files,
        "the planted fault ExportLocalEntries was not caught"
    );
}

#[test]
#[ignore = "reads the summaries of a corpus run"]
fn source_summary_sizes() {
    let dir = gold::dir_var("OXILEAN_SUMMARY_DIR");
    let t = Instant::now();
    let summaries = read_summary_dir(&dir);
    let read = t.elapsed().as_secs_f64();
    let mut bytes = 0usize;
    let mut decls = 0usize;
    for s in &summaries {
        bytes += s.to_json().map(|j| j.len()).unwrap_or(0);
        decls += s.decls.len();
    }
    eprintln!(
        "source summaries: {} files, {bytes} bytes of JSON, {decls} declarations, read back in {read:.2} s",
        summaries.len()
    );
}

/// The orchestrator's ruling of step S4v's third run on the run table (default-run, two
/// planted rows): an Assumed row whose tree differs from Lean's still counts as different; an
/// Assumed-state row whose command ends in a named gap of the engine counts as a gap, with its
/// cause. The other counts are as before (a known row identical, a known row different, a row
/// under a carried gap).
#[test]
fn planted_rows_are_classified() {
    use mode_n::corpus::{count_row, CorpusRun};
    let mut t = CorpusRun::default();
    let mut listed = String::new();
    let assumed = "UserCodeAssumed { entries: 1 }";
    for line in [
        format!("M\t0\tk\tdifferent\t{assumed}\ttree: ours x"),
        format!("M\t1\tk\tengine-gap\t{assumed}\tgenerated name at parse"),
        format!("M\t2\tk\tidentical\t{assumed}\t"),
        "M\t3\tk\tidentical\tknown\t".to_owned(),
        "M\t4\tk\tdifferent\tknown\ttree: ours y".to_owned(),
        "M\t5\tk\tidentical\tContextNotPlain\t".to_owned(),
    ] {
        count_row(&mut t, "full", &line, &mut listed);
    }
    assert_eq!(t.commands, 6);
    assert_eq!(t.assumed_different.get("full"), Some(&1));
    assert_eq!(t.assumed_identical.get("full"), Some(&1));
    assert_eq!(t.gap, 2);
    assert_eq!(
        t.assumed_engine_gaps.get("generated name at parse"),
        Some(&1)
    );
    assert_eq!((t.identical, t.different), (1, 1));
    assert_eq!(t.carried, 4);
    assert_eq!(listed.lines().count(), 1);
    assert!(listed.starts_with("M\t0\t"), "{listed}");
}
