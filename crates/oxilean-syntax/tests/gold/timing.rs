//! **The snapshot timing of the mode-G driver** (W8 leftovers L1 c; W9 instrument, I2), shared
//! by `context_snapshot_timing` (`tests/gold_context.rs`) and its planted fault
//! (`tests/gold_faults.rs`, feature `instrument-faults`).
//!
//! Every command is prepared as the gates prepare it and timed: the snapshot, three category
//! tables, the token table and the `open … in` activations of the command through
//! `ParserEnv::activate_scoped` (the per-command budget of the instrument, 150 microseconds).
//! At every 50th command and the last of each file the incremental state is compared with
//! values **rebuilt from the active entries themselves** (`OrderedState::build_tables`, filing
//! the entries oldest first in Lean's order; `build_token_table` and `build_token_counts` from
//! the entries' collected tokens; `build_kind_counts` from their kinds): a count that was not
//! decremented is a difference of the comparison itself (the W8 check, F2, found that a table
//! rebuilt from the same counts could not see it). The sums of the token tables and of the
//! table lists over the comparison points stay pinned.

use super::context::{finish_from, prepare_planted, read_tree_text, FileRecords};
use super::gates::{driver_state, Plant, Setup};
use super::reader::{corpus_files, GoldFile, SetCache};
use super::report::check;
use super::scoped::parse_time_opened_namespaces;
use super::table::Gate;
use oxilean_syntax::env::{resolve_namespace, OrderedState};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{ParserCategory, TableEntry};
use std::time::{Duration, Instant};

/// The names of the expectations of the timing pass.
pub mod names {
    /// The comparison of the incremental state with the one rebuilt from the entries.
    pub const REBUILT_DIFFERENT: &str = "incremental tables, token table, token counts or kind counts different from those rebuilt from the active entries";
    /// The comparison points.
    pub const COMPARED: &str = "commands compared with the state rebuilt from the active entries (every 50th and the last of a file)";
    /// The pinned sum of the token tables.
    pub const TOKENS: &str = "tokens in the token tables, summed over the comparison points";
    /// The pinned sum of the indexed lists.
    pub const INDEXED: &str = "entries in indexed lists, summed over the comparison points";
    /// The pinned sum of the unindexed lists.
    pub const UNINDEXED: &str = "entries in unindexed lists, summed over the comparison points";
    /// The budget.
    pub const BUDGET: &str = "at most 150 microseconds per command";
}

/// The pins of the timing pass (L1 c): the comparison points (every 50th command and the last
/// of each file) and the totals over them of the token-table sizes and of the entries in
/// indexed and unindexed lists, from the first run with compiled information (W8 leftovers;
/// the progress log has the run).
pub mod pins {
    /// Comparison points.
    pub const COMPARED: u64 = 23_067;
    /// Tokens in the token tables, summed over the comparison points.
    pub const TOKENS: u64 = 16_614_263;
    /// Entries in indexed lists (`leading_table`, `trailing_table`), summed.
    pub const INDEXED: u64 = 51_380_258;
    /// Entries in unindexed lists (`leading_parsers`, `trailing_parsers`), summed.
    pub const UNINDEXED: u64 = 412_666;
    /// Commands timed (I4: reported, deterministic).
    pub const COMMANDS: u64 = 443_238;
    /// Namespaces the `open … in` of the commands activate (I4).
    pub const ACTIVATIONS: u64 = 27_020;
    /// Files driven (I4).
    pub const FILES: u64 = 9_308;
}

/// The lists of a category's tables, by token (sorted), for comparing two tables.
fn table_lists(c: &ParserCategory) -> Vec<(String, Vec<String>)> {
    let names = |l: &[TableEntry]| l.iter().map(|e| e.decl_name.to_string()).collect();
    let t = &c.tables;
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (k, l) in t.leading_table.iter() {
        out.push((format!("L{k}"), names(l)));
    }
    for (k, l) in t.trailing_table.iter() {
        out.push((format!("T{k}"), names(l)));
    }
    out.sort();
    out.push(("L*".to_owned(), names(&t.leading_parsers)));
    out.push(("T*".to_owned(), names(&t.trailing_parsers)));
    out
}

/// What differs between the incremental state and the one rebuilt from its entries (`None`:
/// nothing).
pub fn rebuilt_difference(state: &OrderedState) -> Option<&'static str> {
    let rebuilt = state.build_tables();
    let tables_same = rebuilt.len() == state.tables().len()
        && rebuilt.iter().all(|(n, c)| {
            state
                .tables()
                .get(n)
                .is_some_and(|inc| inc.kinds == c.kinds && table_lists(inc) == table_lists(c))
        });
    if !tables_same {
        return Some("category tables");
    }
    if state.token_table().values() != state.build_token_table().values() {
        return Some("token table");
    }
    if *state.token_counts() != state.build_token_counts() {
        return Some("token counts");
    }
    if *state.kind_counts() != state.build_kind_counts() {
        return Some("kind counts");
    }
    None
}

/// One timing pass with the planted faults of `plant`.
pub fn snapshot_timing(s: &Setup, name: &str, plant: Plant) -> Gate {
    let pass_started = Instant::now();
    let mut gate = Gate::start(&s.out, name);
    let mut sets = SetCache::new(&s.gold_root, 16);
    let cats = [
        Name::mk_simple("term"),
        Name::mk_simple("command"),
        Name::mk_simple("tactic"),
    ];
    let (mut commands, mut compared, mut differing, mut activations) = (0u64, 0u64, 0u64, 0u64);
    let (mut tokens, mut indexed, mut unindexed, mut empty) = (0u64, 0u64, 0u64, 0u64);
    let (mut header_spent, mut files) = (Duration::ZERO, 0u64);
    let mut spent = Duration::ZERO;
    for path in corpus_files(&s.gold_root) {
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        if records.header.import_failed {
            continue;
        }
        let order = s.data.order(&records.header);
        let header_started = Instant::now();
        let mut st = driver_state(&s.data, &s.dump, &records, &order, &mut sets, &plant);
        header_spent += header_started.elapsed();
        files += 1;
        let input = s.data.input(&records.key);
        let view = records.view();
        for k in 0..records.len() {
            let started = Instant::now();
            let p = prepare_planted(&mut st, &view, k, &input, plant.driver);
            let env = p.context.env.clone();
            for c in &cats {
                std::hint::black_box(env.category(c).map(|c| c.kinds.len()));
            }
            std::hint::black_box(env.token_table());
            let tree = read_tree_text(&records.key, k, &records.oracle(k).tree);
            let mut ids = Vec::new();
            parse_time_opened_namespaces(&tree, &mut ids);
            let mut chain = env.clone();
            for id in &ids {
                for ns in resolve_namespace(
                    &|x| env.is_namespace(x),
                    &p.context.curr_namespace,
                    &p.context.open_decls,
                    id,
                ) {
                    activations += 1;
                    if let Some(next) = chain.activate_scoped(&ns) {
                        chain = next;
                    }
                }
            }
            std::hint::black_box(chain.token_table());
            spent += started.elapsed();
            commands += 1;
            if env.token_table().is_empty() {
                empty += 1;
            }
            if k % 50 == 0 || k + 1 == records.len() {
                compared += 1;
                let state = &st.source.state;
                tokens += state.token_table().len() as u64;
                for c in state.tables().values() {
                    let t = &c.tables;
                    indexed += t
                        .leading_table
                        .iter()
                        .chain(t.trailing_table.iter())
                        .map(|(_, l)| l.len() as u64)
                        .sum::<u64>();
                    unindexed += (t.leading_parsers.len() + t.trailing_parsers.len()) as u64;
                }
                if let Some(what) = rebuilt_difference(state) {
                    differing += 1;
                    gate.sample(format!(
                        "{} cmd {k}: incremental {what} differ from the rebuilt ones",
                        records.key
                    ));
                }
            }
            finish_from(&mut st, &view, p);
        }
    }
    let per_command = u64::try_from(spent.as_micros())
        .unwrap_or(u64::MAX)
        .checked_div(commands)
        .unwrap_or(0);
    gate.pin("commands", pins::COMMANDS, commands);
    gate.pin(
        "open … in namespaces activated",
        pins::ACTIVATIONS,
        activations,
    );
    gate.report(
        "microseconds per command (snapshot, categories, token table, open … in)",
        per_command,
    );
    gate.expect(names::BUDGET, 1, u64::from(per_command <= 150));
    gate.expect(check::EMPTY_TOKEN_TABLE, 0, empty);
    gate.expect(names::COMPARED, pins::COMPARED, compared);
    gate.expect(names::TOKENS, pins::TOKENS, tokens);
    gate.expect(names::INDEXED, pins::INDEXED, indexed);
    gate.expect(names::UNINDEXED, pins::UNINDEXED, unindexed);
    gate.expect(names::REBUILT_DIFFERENT, 0, differing);
    let header_micros = u64::try_from(header_spent.as_micros()).unwrap_or(u64::MAX);
    gate.report(
        "microseconds per file for the header state (driver_state: tracker, constants, StateSource)",
        header_micros.checked_div(files).unwrap_or(0),
    );
    gate.report(
        "microseconds per command for the header state, amortized",
        header_micros.checked_div(commands).unwrap_or(0),
    );
    gate.pin("files", pins::FILES, files);
    super::headers::report_stats(&mut gate, &sets.headers.stats);
    gate.report("seconds (whole pass)", pass_started.elapsed().as_secs());
    // The load of the machine during the pass (timings of different runs are comparable only
    // under similar load).
    if let Ok(out) = std::process::Command::new("uptime").output() {
        gate.note(format!(
            "uptime at the end: {}",
            String::from_utf8_lossy(&out.stdout).trim()
        ));
    }
    gate.note(format!(
        "machine: {} {}, {} logical CPUs",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get())
    ));
    gate
}
