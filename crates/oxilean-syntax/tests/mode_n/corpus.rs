//! **The corpus driver of mode N** (design W11, M4; test code): gold modules read from their
//! text alone, in dependency order, each over the summaries its imports' runs made.
//!
//! The bound: the import closure (gold modules only; toolchain modules come from the shipped
//! data) of the root modules `OXILEAN_MODE_N_ROOTS` (comma-separated; `*` for every gold module),
//! at most
//! `OXILEAN_MODE_N_LIMIT` files (default: no limit). The graph is made from the headers parsed in
//! mode N ([`HeaderSyntax::imports`], gate G-GRAPH checks it against the `.olean` headers). The
//! files run in Kahn's order on `OXILEAN_MODE_N_THREADS` workers (default 8) of
//! `std::thread::scope`, each with a 1 GiB stack and the engine's depth limit raised to 44,739
//! (decision O4, as the mode-G pass runs). A module is ready when every gold module it imports
//! has a summary.
//!
//! One file: the summaries of its import closure over the shipped toolchain ([`Layered`]: each
//! file sees exactly the modules it imports, as in Lean), [`Frontend::parse_file`] with gold's
//! initial options and the file's module name, the commands compared with gold as they come
//! (tree, range; the driver's state known or carried under a named cause), the summary made
//! ([`ModuleSummary::of_run`]) and kept in memory and in `OXILEAN_SUMMARY_DIR`
//! (`<Module/Path>.summary.json`; default a directory below `std::env::temp_dir()`), and the
//! file's rows written to `<OXILEAN_SYNTAX_OUT>/w11/mode-n/rows/<module>.tsv`.
//!
//! **Resumable by file**: a module whose rows file and summary file both exist is not run again;
//! its summary is read back. The rows of every module of the run are put together into
//! `<OXILEAN_SYNTAX_OUT>/w11/mode-n-commands.tsv` (columns `file`, `i`, `kind`, `outcome`,
//! `state`, `detail`) at the end, in the order the modules finished.
//!
//! When `OXILEAN_GRAMMAR_ROOT` is set, every summary made from source is compared with the one
//! made from the grammar dump's records ([`super::dump_summaries`]): the parser registrations
//! (category, declaration, scope), the categories, the parser-typed constants and the aliases
//! (`summary-compare.tsv`). The dump's summaries also stand in for the modules a gold file
//! imports that have no gold file (`Qq`, and the other packages outside the gold dump): they
//! are counted ([`CorpusRun::from_dump`]); without the dump such an import has no summary.
//!
//! **The measured list** (design W11, M2 "Commands without a handler", case 3): the command kinds
//! whose every command in the gold dump has an empty `scoped_reason` (the sweep of
//! `gold-full/_FORMAT.txt` found every command that changes the parser or scope state with a
//! non-empty one) are given to every file's driver ([`Frontend::with_measured_no_effect`],
//! [`measured_no_effect_kinds`]): a command the file defines with Lean code (`elab`) whose kind
//! is in the list keeps the state known. Corpus-side data, computed from `OXILEAN_GOLD_ROOT` at
//! the start of the run, never shipped. The list also answers for the toolchain's code runners
//! (`#eval`, `run_cmd`, …, step S4f): without it they are the named gap. With
//! `OXILEAN_MODE_N_NO_MEASURED=1` the run gives the driver an empty list.
//!
//! **Measured answers for initializers: evidence, never Known** (step S4g, withdrawn for
//! the status Known in step S4m). Until step S4m the variable `OXILEAN_MODE_N_INIT_ANSWERS`
//! named a directory of real Lean's probe records (`<Module>.tsv`, [`super::init_answers`]) and
//! the modules they answered were given to the driver (`Frontend::with_measured_initializers`),
//! which then lifted their `Initializer` entries: the figure 4,120 (S4k) of the run
//! "with answers" counted rows as known through those answers (S4l's 3,809 stands: S4m measured
//! it again without them, and no row of it rested on one). The final check of S4l
//! showed with real Lean (finding F1, `handover/w11-s4l-final/probes/TaskInit2.lean`) that an
//! initializer can start a task that registers a linter after it returned: the probe compares
//! references and keyed tables by pointer at the moment the initializer returns and cannot see
//! tasks, runtime globals that are not references (the streams of `IO.setStdout`) or any later
//! effect. So the orchestrator's correction of 2026-12-11 to D5 of the user-code decision:
//! no caller's answer about initializers gives the status Known; the function and the variable
//! are removed, and every `Initializer` entry of an import stays in force. The probe and the
//! reader stay as documented evidence tooling for the opt-in Assumed
//! ([`super::init_answers`]); this run does not read them.
//!
//! **The opt-in Assumed** (step S4j): with `OXILEAN_MODE_N_ASSUME=1` every file runs under
//! `Frontend::assume_user_code(true)` (its summaries made under the opt-in), and the run reports
//! the three figures: known (identical / different: the gate, different must be 0), assumed
//! (identical / different, split by the mode of the file's gold record, `full` or `scoped`,
//! read from the record itself: only `full` records ran the user's code), and the rows under a
//! real gap; every assumed row that differs is listed in
//! `<OXILEAN_SYNTAX_OUT>/w11/mode-n-assumed-different.tsv` (file, command index, kind, gold
//! mode, the state with the first user-code entry passed over, the outcome, the first
//! difference).
//!
//! Under the feature `instrument-faults`, `OXILEAN_MODE_N_FAULT=export-local` runs every file
//! with the planted fault `ExportLocalEntries` (gate G-B2's fault).
//!
//! **Progress** (step S4v, ninth run): one line on stderr when a file starts (`START module worker
//! w at s`) and one when it ends (`DONE …`, with the figures of its open declarations that are not
//! 0), in seconds since the workers started, so a file that stalls is named (its figures are not
//! known: they are those of files that ended); at the end the summed wall time of the header step and the figures of
//! `ContextTracker::possible_opens_report` (sum, largest, its module).
//!
//! Memory: the peak of the whole process is what `/usr/bin/time -l` prints; a figure per worker
//! is not measured (no per-thread figure on this platform without a new dependency).

use crate::gold;
use crate::gold::reader::GoldFile;
use crate::mode_n::headers::Inputs;
use oxilean_syntax::api::{is_terminal_command, CommandParser};
use oxilean_syntax::canon::print;
use oxilean_syntax::env::context::PossibleOpensReport;
use oxilean_syntax::frontend::imports::HeaderSyntax;
use oxilean_syntax::frontend::layered::Layered;
use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryScope, SummaryStatus};
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{CommandStep, FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::InputContext;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// The engine's depth limit of the corpus driver (the mode-G pass's, for a 1 GiB stack).
pub const CORPUS_MAX_DEPTH: usize = 44_739;

/// The bound and the places of a run.
#[derive(Clone, Debug)]
pub struct CorpusConfig {
    /// The root modules.
    pub roots: Vec<Name>,
    /// At most this many files are run.
    pub limit: usize,
    /// Workers.
    pub threads: usize,
    /// Where summaries are written.
    pub summary_dir: PathBuf,
    /// `<OXILEAN_SYNTAX_OUT>/w11`.
    pub out: PathBuf,
    /// The planted fault `ExportLocalEntries` (`OXILEAN_MODE_N_FAULT=export-local`).
    pub export_local: bool,
}

impl CorpusConfig {
    /// From the environment (`OXILEAN_MODE_N_ROOTS` is required).
    pub fn from_env() -> CorpusConfig {
        let roots: Vec<Name> = std::env::var("OXILEAN_MODE_N_ROOTS")
            .expect("OXILEAN_MODE_N_ROOTS names the root modules of the run")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "*")
            .map(|s| Name::from_display(s).unwrap_or_else(|e| panic!("{s}: {e:?}")))
            .collect();
        let limit = std::env::var("OXILEAN_MODE_N_LIMIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(usize::MAX);
        let threads = std::env::var("OXILEAN_MODE_N_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|n| *n > 0)
            .unwrap_or(8);
        let summary_dir = std::env::var_os("OXILEAN_SUMMARY_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("oxilean-mode-n-summaries"));
        CorpusConfig {
            roots,
            limit,
            threads,
            summary_dir,
            out: gold::out_dir("w11"),
            export_local: std::env::var("OXILEAN_MODE_N_FAULT").as_deref() == Ok("export-local"),
        }
    }
}

/// What a run counted.
#[derive(Debug, Default, Clone)]
pub struct CorpusRun {
    /// Modules in the bound (the closure of the roots).
    pub closure: usize,
    /// Files run now.
    pub run: usize,
    /// Files whose rows and summary a previous run left (read back).
    pub resumed: usize,
    /// Files whose import failed in gold (no command records).
    pub import_failed: usize,
    /// Command rows compared.
    pub commands: usize,
    /// Rows in a known state, identical to gold.
    pub identical: usize,
    /// Rows in a known state, not identical.
    pub different: usize,
    /// Rows under a carried state gap (any outcome).
    pub carried: usize,
    /// Summaries with a `Partial` status.
    pub partial: usize,
    /// First causes of the partial summaries, with their counts.
    pub causes: Vec<(String, usize)>,
    /// Summaries compared with the dump's: equal / different.
    pub summaries_equal: usize,
    /// Summaries that differ from the dump's.
    pub summaries_different: usize,
    /// One line per known-state row that differs (first ones).
    pub samples: Vec<String>,
    /// Modules without a gold file whose dump-made summary a file of the run loaded.
    pub from_dump: usize,
    /// Whether the run passed over user code (`OXILEAN_MODE_N_ASSUME=1`,
    /// `Frontend::assume_user_code`, step S4j).
    pub assume: bool,
    /// Rows in an Assumed state, identical to gold, by the mode of the file's gold record
    /// (`full` / `scoped`, read from the record's header).
    pub assumed_identical: std::collections::BTreeMap<String, usize>,
    /// Rows in an Assumed state, not identical, by the mode of the gold record.
    pub assumed_different: std::collections::BTreeMap<String, usize>,
    /// Rows under a real gap (neither known nor Assumed).
    pub gap: usize,
    /// Summaries with an `Assumed` status.
    pub assumed_summaries: usize,
    /// Rows in an Assumed state whose command ends in a named gap of the engine, by the gap's
    /// name: gap rows (part of [`CorpusRun::gap`]; [`count_row`]).
    pub assumed_engine_gaps: std::collections::BTreeMap<String, usize>,
    /// The wall time of the header step (the state of the imports), summed over the files run.
    pub header_seconds: f64,
    /// What the possible open declarations were kept as and cost.
    pub opens: OpensTotal,
}

/// The figures of `PossibleOpensReport` over the files of a run: the sum and the largest value
/// with its module.
#[derive(Debug, Default, Clone)]
pub struct OpensTotal {
    /// Figure → (sum, largest, the module of the largest).
    pub figures: std::collections::BTreeMap<&'static str, (usize, usize, String)>,
}

impl OpensTotal {
    /// The figures of one file by name.
    fn of(r: &PossibleOpensReport) -> [(&'static str, usize); 18] {
        [
            ("steps", r.steps),
            ("roots", r.roots),
            ("plain entries", r.plain),
            ("unsettled entries", r.unsettled),
            ("touched patterns", r.patterns),
            ("deferred opens", r.deferred),
            ("deferred evaluations", r.evaluations),
            ("predicate questions", r.questions),
            ("list read by an export", r.largest_export),
            ("list read by a deferred open", r.largest_deferred),
            ("list read by a computed open", r.largest_explicit),
            ("list read by a structure parent", r.largest_parent),
            ("entries written out for a number", r.largest_numbered),
            ("sets of targets", r.sets),
            ("states of a set of targets", r.largest_set),
            ("entries followed one by one for a set", r.largest_followed),
            ("walks behind the first entries", r.narrowed),
            ("names read out of an imported set", r.largest_walked),
        ]
    }

    fn add(&mut self, module: &Name, r: &PossibleOpensReport) {
        for (figure, n) in OpensTotal::of(r) {
            let e = self.figures.entry(figure).or_default();
            e.0 += n;
            if n > e.1 {
                e.1 = n;
                e.2 = module.to_string();
            }
        }
    }
}

/// `Frontend::parse_file`, its loop written out over the same public steps, with the wall time
/// of the header step.
fn parse_file_timed(frontend: &Frontend, text: &str, config: &FileConfig) -> (FileOutput, f64) {
    let text = oxilean_syntax::module::crlf_to_lf(text);
    let input = InputContext::new(&text, &config.file_name);
    let t = Instant::now();
    let header = frontend.header(&input, config);
    let seconds = t.elapsed().as_secs_f64();
    let mut commands: Vec<CommandStep> = Vec::new();
    while header.header_messages.is_empty() {
        let before = commands.last().map_or(&header.after, |c| &c.after);
        let step = frontend.command(&input, before, config);
        let terminal = is_terminal_command(&step.output.syntax);
        commands.push(step);
        if terminal {
            break;
        }
    }
    let out = FileOutput {
        header,
        commands,
        text_len: text.len(),
    };
    (out, seconds)
}

/// **One row of a file's table into the totals** (`file, i, kind, outcome, state, detail`;
/// `mode`: the mode of the file's gold record; `assumed_different`: the listing of the Assumed
/// rows that differ).
///
/// A row in a known state is identical or different (the gate); a row in an Assumed state
/// (`UserCodeAssumed…`) is identical or different by the mode of the gold record; every other
/// row is under a real gap. The orchestrator's ruling of step S4v's third run: a command that
/// ends in a named gap of the engine (outcome `engine-gap`) claims no tree, so in an Assumed
/// state it is a GAP row (counted in [`CorpusRun::gap`] and, with its cause, in
/// [`CorpusRun::assumed_engine_gaps`]), not an Assumed row that differs: nobody claimed its
/// tree. No other count changes.
pub fn count_row(t: &mut CorpusRun, mode: &str, line: &str, assumed_different: &mut String) {
    let cols: Vec<&str> = line.split('\t').collect();
    let (outcome, state) = (cols.get(3).copied(), cols.get(4).copied());
    t.commands += 1;
    let assumed_state = state.is_some_and(|st| st.starts_with("UserCodeAssumed"));
    if state != Some("known") {
        t.carried += 1;
    }
    if assumed_state && outcome == Some("engine-gap") {
        t.gap += 1;
        let cause = cols.get(5).copied().unwrap_or_default().to_owned();
        *t.assumed_engine_gaps.entry(cause).or_default() += 1;
    } else if assumed_state {
        if outcome == Some("identical") {
            *t.assumed_identical.entry(mode.to_owned()).or_default() += 1;
        } else {
            *t.assumed_different.entry(mode.to_owned()).or_default() += 1;
            // file, i, kind, mode, the first entry in force, the first difference.
            assumed_different.push_str(&format!(
                "{}\t{}\t{}\t{mode}\t{}\t{}\t{}\n",
                cols.first().copied().unwrap_or_default(),
                cols.get(1).copied().unwrap_or_default(),
                cols.get(2).copied().unwrap_or_default(),
                state.unwrap_or_default(),
                outcome.unwrap_or_default(),
                cols.get(5).copied().unwrap_or_default(),
            ));
        }
    } else if state != Some("known") {
        t.gap += 1;
    } else if outcome == Some("identical") {
        t.identical += 1;
    } else {
        t.different += 1;
        if t.samples.len() < 50 {
            t.samples.push(line.to_owned());
        }
    }
}

struct Entry {
    path: PathBuf,
    key: String,
    failed: bool,
    mode: String,
}

fn module_path(module: &Name) -> String {
    module.to_string().replace('.', "/")
}

fn rows_path(cfg: &CorpusConfig, module: &Name) -> PathBuf {
    cfg.out
        .join("mode-n/rows")
        .join(format!("{}.tsv", module_path(module)))
}

fn summary_path(cfg: &CorpusConfig, module: &Name) -> PathBuf {
    cfg.summary_dir
        .join(format!("{}.summary.json", module_path(module)))
}

fn write_atomic(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).unwrap_or_else(|e| panic!("{}: {e}", tmp.display()));
    std::fs::rename(&tmp, path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

fn cell(text: &str) -> String {
    let t: String = text
        .chars()
        .map(|c| if c == '\t' || c == '\n' { ' ' } else { c })
        .collect();
    t.chars().take(400).collect()
}

/// The rows of one file (and the comparison counts) from its run.
fn compare(entry: &Entry, gold_root: &Path, out: &oxilean_syntax::frontend::FileOutput) -> String {
    let mut rows = String::new();
    if entry.failed {
        return rows;
    }
    let mut file = GoldFile::open(gold_root, &entry.path);
    let mut i = 0;
    while let Some(c) = file.next_command() {
        let before = if i == 0 {
            &out.header.after
        } else {
            match out.commands.get(i - 1) {
                Some(s) => &s.after,
                None => &out.header.after,
            }
        };
        let state = match &before.unknown {
            None => "known".to_owned(),
            Some(gap) => cell(&format!("{:?}", gap.cause)),
        };
        let (outcome, detail) = match out.commands.get(i) {
            None => ("missing", String::new()),
            Some(step) => {
                if let Some(gap) = &step.output.gap {
                    ("engine-gap", gap.name())
                } else {
                    let tree = print(&step.output.syntax);
                    let range = step
                        .range
                        .map(|(s, e)| [s.byte_idx(), e.byte_idx()])
                        .unwrap_or([0, 0]);
                    if tree != c.tree {
                        ("different", format!("tree: ours {tree}"))
                    } else if range != c.range {
                        (
                            "different",
                            format!("range: ours {range:?} gold {:?}", c.range),
                        )
                    } else {
                        ("identical", String::new())
                    }
                }
            }
        };
        rows.push_str(&format!(
            "{}\t{i}\t{}\t{outcome}\t{state}\t{}\n",
            entry.key,
            c.kind,
            cell(&detail)
        ));
        i += 1;
    }
    rows
}

/// The differences between a summary from source and the dump's (empty when equal).
pub fn summary_differences(ours: &ModuleSummary, dump: &ModuleSummary) -> Vec<String> {
    let scope = |s: &SummaryScope| match s {
        SummaryScope::Global => "global".to_owned(),
        SummaryScope::Scoped(ns) => format!("scoped {ns}"),
    };
    let parsers = |s: &ModuleSummary| -> BTreeSet<String> {
        s.parsers
            .iter()
            .map(|p| format!("{}:{}:{}", p.cat, p.decl, scope(&p.scope)))
            .collect()
    };
    let cats = |s: &ModuleSummary| -> BTreeSet<String> {
        s.categories.iter().map(|c| c.name.to_string()).collect()
    };
    let consts = |s: &ModuleSummary| -> BTreeSet<String> {
        s.consts
            .iter()
            .map(|c| format!("{}:{}", c.name, c.ty))
            .collect()
    };
    let aliases = |s: &ModuleSummary| -> BTreeSet<String> {
        s.aliases
            .iter()
            .map(|a| a.record.alias.to_string())
            .collect()
    };
    // Character mappings: the record as JSON (both directions); the dump writes a record only
    // for a mapping a parser names, the source one for every mapping the module defines.
    let mappings = |s: &ModuleSummary| -> BTreeSet<String> {
        s.mappings
            .iter()
            .map(|m| serde_json::to_string(m).unwrap_or_default())
            .collect()
    };
    let mut out = Vec::new();
    let mut diff = |what: &str, a: BTreeSet<String>, b: BTreeSet<String>| {
        let extra: Vec<&String> = a.difference(&b).take(3).collect();
        let missing: Vec<&String> = b.difference(&a).take(3).collect();
        if !extra.is_empty() || !missing.is_empty() {
            out.push(format!("{what}: +{extra:?} -{missing:?}"));
        }
    };
    diff("parsers", parsers(ours), parsers(dump));
    diff("categories", cats(ours), cats(dump));
    diff("consts", consts(ours), consts(dump));
    diff("aliases", aliases(ours), aliases(dump));
    diff("mappings", mappings(ours), mappings(dump));
    out
}

struct Sched {
    ready: VecDeque<Name>,
    indeg: HashMap<Name, usize>,
    dependants: HashMap<Name, Vec<Name>>,
    started: usize,
    running: usize,
    finished: Vec<Name>,
}

/// The measured list of the run (see the [module documentation](self)): the kinds of the gold
/// commands of `files` whose every command has an empty `scoped_reason`.
pub fn measured_no_effect_kinds(files: &[PathBuf]) -> HashSet<Name> {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(rename = "type")]
        ty: String,
        #[serde(default)]
        kind: String,
        #[serde(default)]
        scoped_reason: String,
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut scoped: HashSet<String> = HashSet::new();
    for path in files {
        let text =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for line in text.lines() {
            let Ok(row) = serde_json::from_str::<Row>(line) else {
                continue;
            };
            if row.ty != "cmd" {
                continue;
            }
            if !row.scoped_reason.is_empty() {
                scoped.insert(row.kind.clone());
            }
            seen.insert(row.kind);
        }
    }
    seen.difference(&scoped)
        .filter_map(|k| Name::from_display(k).ok())
        .collect()
}

/// The run (see the [module documentation](self)). `dump`: the dump-made summaries to compare
/// with, when given.
pub fn corpus_run(
    inputs: &Inputs,
    cfg: &CorpusConfig,
    dump: Option<&HashMap<Name, ModuleSummary>>,
) -> CorpusRun {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    // `OXILEAN_MODE_N_NO_MEASURED=1`: the run without the caller's answers (step S4f), every
    // code runner and file-defined elaborator a named gap.
    let measured = if std::env::var("OXILEAN_MODE_N_NO_MEASURED").as_deref() == Ok("1") {
        Arc::new(HashSet::new())
    } else {
        Arc::new(measured_no_effect_kinds(&inputs.files))
    };
    eprintln!(
        "measured list: {} command kinds without effect",
        measured.len()
    );
    // `OXILEAN_MODE_N_ASSUME=1`: the run under the opt-in Assumed (step S4j), which gives the
    // three figures known / assumed / gap.
    let assume = std::env::var("OXILEAN_MODE_N_ASSUME").as_deref() == Ok("1");
    eprintln!("assume user code: {assume}");
    let assumed_rows: Mutex<String> = Mutex::new(String::new());
    // The gold modules.
    let mut entries: HashMap<Name, Entry> = HashMap::new();
    for path in &inputs.files {
        let file = GoldFile::open(&inputs.gold_root, path);
        let module = Name::from_display(&file.header.module).unwrap_or_else(|_| Name::anonymous());
        entries.insert(
            module,
            Entry {
                path: path.clone(),
                key: file.key.clone(),
                failed: file.header.import_failed,
                mode: file.header.mode.clone(),
            },
        );
    }
    // The graph from the headers read in mode N, over the closure of the roots: `deps` the gold
    // modules (the schedule), `outside` the imports without a gold file.
    let mut deps: HashMap<Name, Vec<Name>> = HashMap::new();
    let mut outside: HashMap<Name, Vec<Name>> = HashMap::new();
    // `OXILEAN_MODE_N_ROOTS=*`: every gold module.
    let mut stack: Vec<Name> = if cfg.roots.is_empty() {
        entries.keys().cloned().collect()
    } else {
        cfg.roots.clone()
    };
    while let Some(m) = stack.pop() {
        if deps.contains_key(&m) {
            continue;
        }
        let Some(entry) = entries.get(&m) else {
            continue;
        };
        let text = gold::sources::read_source(&inputs.mathlib, &entry.key).text;
        let input = InputContext::new(&text, &entry.key);
        let header = toolchain.frontend().parse_header(&input);
        let (imports, others): (Vec<Name>, Vec<Name>) = HeaderSyntax::read(&header.syntax)
            .imports()
            .into_iter()
            .map(|i| i.module)
            .partition(|i| entries.contains_key(i));
        outside.insert(m.clone(), others);
        stack.extend(imports.iter().cloned());
        let mut unique = Vec::new();
        for i in imports {
            if !unique.contains(&i) {
                unique.push(i);
            }
        }
        deps.insert(m, unique);
    }
    let mut sched = Sched {
        ready: VecDeque::new(),
        indeg: HashMap::new(),
        dependants: HashMap::new(),
        started: 0,
        running: 0,
        finished: Vec::new(),
    };
    let mut modules: Vec<&Name> = deps.keys().collect();
    modules.sort();
    for m in &modules {
        let d = &deps[*m];
        sched.indeg.insert((*m).clone(), d.len());
        for x in d {
            sched
                .dependants
                .entry(x.clone())
                .or_default()
                .push((*m).clone());
        }
        if d.is_empty() {
            sched.ready.push_back((*m).clone());
        }
    }
    let total = CorpusRun {
        closure: deps.len(),
        ..CorpusRun::default()
    };
    let store: Mutex<HashMap<Name, Arc<ModuleSummary>>> = Mutex::new(HashMap::new());
    let sched = Mutex::new(sched);
    let wake = Condvar::new();
    let total = Mutex::new(total);
    let began = Instant::now();
    let causes: Mutex<HashMap<String, usize>> = Mutex::new(HashMap::new());
    let compare_rows = Mutex::new(String::new());
    let deps = &deps;
    let outside = &outside;
    let entries = &entries;
    let used_from_dump: Mutex<HashSet<Name>> = Mutex::new(HashSet::new());
    std::thread::scope(|scope| {
        for w in 0..cfg.threads {
            let began = &began;
            let (sched, wake, store, total, causes) = (&sched, &wake, &store, &total, &causes);
            let (compare_rows, assumed_rows) = (&compare_rows, &assumed_rows);
            let (used_from_dump, toolchain, measured) = (&used_from_dump, &toolchain, &measured);
            let worker = move || loop {
                let module = {
                    let mut s = sched.lock().unwrap_or_else(|p| p.into_inner());
                    loop {
                        if s.started >= cfg.limit {
                            s.ready.clear();
                        }
                        if let Some(m) = s.ready.pop_front() {
                            s.started += 1;
                            s.running += 1;
                            break Some(m);
                        }
                        if s.running == 0 {
                            break None;
                        }
                        s = wake.wait(s).unwrap_or_else(|p| p.into_inner());
                    }
                };
                let Some(module) = module else {
                    wake.notify_all();
                    return;
                };
                eprintln!(
                    "START {module} worker {w} at {:.1} s",
                    began.elapsed().as_secs_f64()
                );
                let mut opens = None;
                let entry = &entries[&module];
                let rows_file = rows_path(cfg, &module);
                let summary_file = summary_path(cfg, &module);
                let resumed = rows_file.exists() && summary_file.exists();
                let (summary, rows) = if resumed {
                    let text = std::fs::read_to_string(&summary_file)
                        .unwrap_or_else(|e| panic!("{}: {e}", summary_file.display()));
                    let summary = ModuleSummary::from_json(&text)
                        .unwrap_or_else(|e| panic!("{}: {e}", summary_file.display()));
                    let rows = std::fs::read_to_string(&rows_file)
                        .unwrap_or_else(|e| panic!("{}: {e}", rows_file.display()));
                    (summary, rows)
                } else {
                    // The summaries of the import closure.
                    let closure: Vec<ModuleSummary> = {
                        let st = store.lock().unwrap_or_else(|p| p.into_inner());
                        let mut seen: HashSet<Name> = HashSet::new();
                        let mut todo: Vec<Name> = deps[&module].clone();
                        todo.extend(outside[&module].iter().cloned());
                        let mut out = Vec::new();
                        let mut dumped = Vec::new();
                        while let Some(m) = todo.pop() {
                            if !seen.insert(m.clone()) {
                                continue;
                            }
                            if let Some(s) = st.get(&m) {
                                out.push((**s).clone());
                                todo.extend(deps.get(&m).into_iter().flatten().cloned());
                                todo.extend(outside.get(&m).into_iter().flatten().cloned());
                            } else if let Some(s) = dump
                                .filter(|_| !entries.contains_key(&m))
                                .and_then(|d| d.get(&m))
                            {
                                out.push(s.clone());
                                todo.extend(s.imports.iter().map(|i| i.module.clone()));
                                dumped.push(m.clone());
                            }
                        }
                        used_from_dump
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .extend(dumped);
                        out
                    };
                    let source = Layered::new(toolchain.clone(), closure)
                        .unwrap_or_else(|e| panic!("{module}: {e}"));
                    let frontend = with_fault(Frontend::new(Arc::new(source)), cfg.export_local)
                        .with_measured_no_effect(measured.clone())
                        .assume_user_code(assume);
                    let text = gold::sources::read_source(&inputs.mathlib, &entry.key).text;
                    let mut config = FileConfig::plain(&entry.key);
                    config.main_module = module.clone();
                    config.options = gold::context::initial_options(&entry.key, &entry.mode);
                    config.max_depth = CORPUS_MAX_DEPTH;
                    let (out, header_seconds) = parse_file_timed(&frontend, &text, &config);
                    let last = out.commands.last().map_or(&out.header.after, |c| &c.after);
                    opens = Some((last.scopes.possible_opens_report(), header_seconds));
                    let rows = compare(entry, &inputs.gold_root, &out);
                    let summary = ModuleSummary::of_run(&out);
                    let json = summary
                        .to_json()
                        .unwrap_or_else(|e| panic!("{module}: {e}"));
                    write_atomic(&summary_file, &json);
                    write_atomic(&rows_file, &rows);
                    (summary, rows)
                };
                // Counts.
                {
                    let mut t = total.lock().unwrap_or_else(|p| p.into_inner());
                    if resumed {
                        t.resumed += 1;
                    } else {
                        t.run += 1;
                    }
                    if let Some((report, header_seconds)) = &opens {
                        t.header_seconds += header_seconds;
                        t.opens.add(&module, report);
                    }
                    t.import_failed += usize::from(entry.failed);
                    let mut assumed = assumed_rows.lock().unwrap_or_else(|p| p.into_inner());
                    for line in rows.lines() {
                        count_row(&mut t, &entry.mode, line, &mut assumed);
                    }
                    drop(assumed);
                    if matches!(summary.status, SummaryStatus::Assumed { .. }) {
                        t.assumed_summaries += 1;
                    }
                    if let SummaryStatus::Partial { cause, .. } = &summary.status {
                        t.partial += 1;
                        let short: String = cause.chars().take(80).collect();
                        *causes
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .entry(short)
                            .or_default() += 1;
                    }
                    if let Some(d) = dump.and_then(|d| d.get(&module)) {
                        let diffs = summary_differences(&summary, d);
                        if diffs.is_empty() {
                            t.summaries_equal += 1;
                        } else {
                            t.summaries_different += 1;
                        }
                        compare_rows
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push_str(&format!(
                                "{module}\t{}\t{}\n",
                                if diffs.is_empty() {
                                    "equal"
                                } else {
                                    "different"
                                },
                                cell(&diffs.join("; "))
                            ));
                    }
                }
                // The file's own figures: a file that ends slowly names its cause.
                let figures: String = opens.iter().flat_map(|(r, _)| OpensTotal::of(r)).fold(
                    String::new(),
                    |line, (figure, n)| {
                        if n == 0 {
                            line
                        } else {
                            format!("{line}; {figure} {n}")
                        }
                    },
                );
                store
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(module.clone(), Arc::new(summary));
                let mut s = sched.lock().unwrap_or_else(|p| p.into_inner());
                s.running -= 1;
                s.finished.push(module.clone());
                eprintln!(
                    "DONE {module} worker {w} at {:.1} s{}{figures}",
                    began.elapsed().as_secs_f64(),
                    if resumed { " (resumed)" } else { "" }
                );
                if let Some(ds) = s.dependants.get(&module).cloned() {
                    for d in ds {
                        if let Some(n) = s.indeg.get_mut(&d) {
                            *n -= 1;
                            if *n == 0 {
                                s.ready.push_back(d);
                            }
                        }
                    }
                }
                drop(s);
                wake.notify_all();
            };
            std::thread::Builder::new()
                .name(format!("mode-n-{w}"))
                .stack_size(1 << 30)
                .spawn_scoped(scope, worker)
                .unwrap_or_else(|e| panic!("worker {w}: {e}"));
        }
    });
    // The rows of the run, in the order the modules finished.
    let s = sched.into_inner().unwrap_or_else(|p| p.into_inner());
    let all = cfg.out.join("mode-n-commands.tsv");
    let mut f = std::fs::File::create(&all).unwrap_or_else(|e| panic!("{}: {e}", all.display()));
    let _ = writeln!(f, "file\ti\tkind\toutcome\tstate\tdetail");
    for m in &s.finished {
        if let Ok(rows) = std::fs::read_to_string(rows_path(cfg, m)) {
            let _ = f.write_all(rows.as_bytes());
        }
    }
    let assumed_text = assumed_rows.into_inner().unwrap_or_else(|p| p.into_inner());
    if assume {
        write_atomic(
            &cfg.out.join("mode-n-assumed-different.tsv"),
            &format!("file\ti\tkind\tgold_mode\tstate\toutcome\tdetail\n{assumed_text}"),
        );
    }
    let compare_text = compare_rows.into_inner().unwrap_or_else(|p| p.into_inner());
    if dump.is_some() {
        write_atomic(&cfg.out.join("summary-compare.tsv"), &compare_text);
    }
    let mut t = total.into_inner().unwrap_or_else(|p| p.into_inner());
    let mut c: Vec<(String, usize)> = causes
        .into_inner()
        .unwrap_or_else(|p| p.into_inner())
        .into_iter()
        .collect();
    c.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    t.causes = c;
    t.assume = assume;
    t.from_dump = used_from_dump
        .into_inner()
        .unwrap_or_else(|p| p.into_inner())
        .len();
    t
}

#[cfg(feature = "instrument-faults")]
fn with_fault(frontend: Frontend, export_local: bool) -> Frontend {
    if export_local {
        frontend.with_fault(oxilean_syntax::frontend::FrontendFault::ExportLocalEntries)
    } else {
        frontend
    }
}

#[cfg(not(feature = "instrument-faults"))]
fn with_fault(frontend: Frontend, export_local: bool) -> Frontend {
    assert!(
        !export_local,
        "OXILEAN_MODE_N_FAULT needs the feature `instrument-faults`"
    );
    frontend
}

/// The time of the run (for the log).
pub fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let t = Instant::now();
    let v = f();
    (v, t.elapsed().as_secs_f64())
}
