//! **Gates 1 and 2 of task 2.1**: every active kind of every gold state resolves to a `parser`
//! record of the grammar dump, by (category, declaration), and the token table derived from the
//! resolved records equals gold's before every command.
//!
//! The state is the library's [`OrderedState`]: the header's entries are inserted with their
//! import tier, each command's `akind_add` / `akind_del` change it, and its counted token table
//! is compared with gold's table (the header's `_tokensets` file plus `tok_add` minus
//! `tok_del`). Only the state fields of records `0..=i` are read for command `i`; no tree.
//!
//! * `gate_v1` (`#[ignore]`): with the study's dump of format 1 (`OXILEAN_GRAMMAR_ROOT` naming
//!   it): the reviewers' measurement, 443,083 of 443,083 resolvable commands, 3,330 of 3,330
//!   header pairs, unresolved exactly 20 kinds in 11 files and 155 commands. Format 1 cannot be
//!   compiled (its `expr` leaves), so tokens come from the records' stored `tokens`.
//! * `gate_v2` (`#[ignore]`): with dump v2: 443,238 of 443,238, nothing unresolved, every
//!   resolved entry a registration, the tokens compiled from every record equal to the stored
//!   ones.
//! * `fault_by_kind`, `fault_private_defs` (`#[ignore]`, format 2): the planted faults of
//!   review-modes F7 make gate 2 fail.
//!
//! Tables go to `OXILEAN_SYNTAX_OUT/w8d-state/`.

mod gold;

use gold::dump::{DumpRoot, Resolution, Resolved, Source};
use gold::reader::{corpus_files, split_entry, GoldFile, SetCache};
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::env::{ActiveParser, CategoryDecl, EntryTier, OrderedState};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::LeadingIdentBehavior;
use oxilean_syntax::parser::Parser;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// The counts of one pass.
#[derive(Default, Debug)]
struct Pass {
    files: u64,
    import_failed: u64,
    commands: u64,
    equal: u64,
    differ: u64,
    unresolved_commands: u64,
    unresolved_files: u64,
    /// `cat:kind` → (commands, files) while active and unresolved.
    unresolved_kinds: BTreeMap<String, (u64, BTreeSet<String>)>,
    header_pairs: u64,
    header_pairs_equal: u64,
    /// Active entries resolved without a registration (a `def`).
    unregistered: HashSet<String>,
    /// Records whose compiled tokens differ from the stored ones.
    compiled_differs: HashSet<String>,
    /// Header entries resolved from the per-file dump (expected none).
    header_from_file: u64,
    /// Deletions of entries that were not active.
    bad_deletes: u64,
    /// Category names without a `category` record.
    unknown_categories: BTreeSet<String>,
    /// Resolved entries per source.
    sources: BTreeMap<String, u64>,
    /// Commands whose kind sets (all categories, and `term` against `_kindsets` with
    /// `kind_add`/`kind_del`) differ from gold's.
    kinds_differ: u64,
    /// Header pairs whose kind sets equal gold's.
    header_pairs_kinds_equal: u64,
    /// Gold kinds that the state's compiled kind set (`has_kind`) does not hold.
    kinds_not_compiled: u64,
    /// The first kind-set differences.
    kind_samples: Vec<String>,
}

/// The kind sets of the state's category tables (`ParserCategory.kinds`, the declarations
/// filed in each category, kept incrementally by [`OrderedState`]) against gold's: every
/// `<category>:<kind>` of `all`, and the `term` kinds of `term` (gold keeps both streams:
/// `_allkindsets` with `akind_*`, `_kindsets` with `kind_*`; `gold-tools-v2/Main.lean`,
/// `termKindList` and `allKindList`, read `cat.kinds`). Also counts the gold kinds the
/// compiled kind set does not hold. `Ok(())` when equal, else a description.
fn kinds_equal(
    state: &OrderedState,
    all: &BTreeSet<String>,
    term: &BTreeSet<String>,
    not_compiled: &mut u64,
) -> Result<(), String> {
    let mut have: BTreeSet<String> = BTreeSet::new();
    let mut have_term: BTreeSet<String> = BTreeSet::new();
    let term_name = Name::dotted("term");
    for (cat, category) in state.tables() {
        for kind in category.kinds.iter() {
            have.insert(format!("{cat}:{kind}"));
            if *cat == term_name {
                have_term.insert(kind.to_string());
            }
        }
    }
    for entry in all {
        let (_, kind) = parse_entry(entry);
        if !state.has_kind(&kind) {
            *not_compiled += 1;
        }
    }
    if have != *all {
        let extra: Vec<&String> = have.difference(all).take(3).collect();
        let missing: Vec<&String> = all.difference(&have).take(3).collect();
        return Err(format!("all kinds: extra {extra:?}, missing {missing:?}"));
    }
    if have_term != *term {
        let extra: Vec<&String> = have_term.difference(term).take(3).collect();
        let missing: Vec<&String> = term.difference(&have_term).take(3).collect();
        return Err(format!("term kinds: extra {extra:?}, missing {missing:?}"));
    }
    Ok(())
}

/// The category declaration the gate files a gold category with (the gate compares kinds and
/// tokens; declaration and behaviour are not read).
fn category_decl() -> CategoryDecl {
    CategoryDecl {
        decl_name: Name::anonymous(),
        behavior: LeadingIdentBehavior::Default,
    }
}

/// An information-only parser: the instrument reads its information (first tokens, tokens,
/// kinds); its function is never run by the instrument.
fn info_parser(r: &Resolved) -> Parser {
    Parser::new((*r.info).clone(), Arc::new(|_, _| {}))
}

fn parse_entry(entry: &str) -> (Name, Name) {
    let (cat, kind) = split_entry(entry);
    (
        Name::from_display(cat).expect("a category name"),
        Name::from_display(kind).expect("a kind name"),
    )
}

fn active(r: &Resolved, cat: &Name, decl: &Name) -> ActiveParser {
    let (leading, prio) = r.spec.as_ref().map_or((true, 0), |s| (s.leading, s.prio));
    ActiveParser {
        cat: cat.clone(),
        decl: decl.clone(),
        leading,
        prio,
        parser: info_parser(r),
    }
}

fn note_resolved(pass: &mut Pass, entry: &str, r: &Resolved) {
    if r.source == Source::Def {
        pass.unregistered.insert(entry.to_owned());
    }
    if r.compiled_differs {
        pass.compiled_differs.insert(entry.to_owned());
    }
    *pass.sources.entry(format!("{:?}", r.source)).or_insert(0) += 1;
}

fn tokens_equal(state: &OrderedState, gold: &BTreeSet<String>) -> bool {
    state.token_counts().len() == gold.len()
        && state
            .token_counts()
            .keys()
            .zip(gold.iter())
            .all(|(a, b)| a == b)
}

fn run_pass(dump: &DumpRoot, gold_root: &Path, how: Resolution, out: &Path, name: &str) -> Pass {
    let mut pass = Pass::default();
    let mut sets = SetCache::new(gold_root, 16);
    let mut seen_pairs: HashSet<(String, String)> = HashSet::new();
    let mut rows = Table::create(
        out,
        name,
        &[
            "file",
            "mode",
            "commands",
            "equal",
            "differ",
            "unresolved_commands",
            "local_dump",
            "seconds",
        ],
    );
    let builtin = |m: &Name| dump.core_modules.get(m).copied();
    let module = |m: &Name| dump.mathlib_modules.get(m).copied();
    for path in corpus_files(gold_root) {
        let started = Instant::now();
        let mut file = GoldFile::open(gold_root, &path);
        if file.header.import_failed {
            pass.import_failed += 1;
            continue;
        }
        pass.files += 1;
        let mut fd = dump.file(&file.key);
        let mut state = OrderedState::new();
        let mut unresolved: BTreeSet<String> = BTreeSet::new();
        for cat in &file.header.categories {
            let name = Name::from_display(cat).expect("a category");
            if !fd.has_category(&name) {
                pass.unknown_categories.insert(cat.clone());
            }
            state.add_category(name, category_decl());
        }
        let mut gold_kinds: BTreeSet<String> = sets
            .get("_allkindsets", &file.header.allkindset)
            .iter()
            .cloned()
            .collect();
        let mut gold_term: BTreeSet<String> = sets
            .get("_kindsets", &file.header.kindset)
            .iter()
            .cloned()
            .collect();
        for entry in sets.get("_allkindsets", &file.header.allkindset).iter() {
            let (cat, decl) = parse_entry(entry);
            match fd.resolve(&cat, &decl, how) {
                Some(r) => {
                    note_resolved(&mut pass, entry, &r);
                    if r.source == Source::File {
                        pass.header_from_file += 1;
                    }
                    let tier = r
                        .spec
                        .as_ref()
                        .and_then(|s| s.import_tier(&builtin, &module))
                        .unwrap_or(EntryTier::Imported {
                            module: u32::MAX,
                            reg_index: 0,
                        });
                    state
                        .insert(tier, active(&r, &cat, &decl))
                        .unwrap_or_else(|e| panic!("{}: header: {e}", file.key));
                }
                None => {
                    unresolved.insert(entry.clone());
                }
            }
        }
        let mut gold_tokens: BTreeSet<String> = sets
            .get("_tokensets", &file.header.tokenset)
            .iter()
            .cloned()
            .collect();
        let pair = (file.header.allkindset.clone(), file.header.tokenset.clone());
        if unresolved.is_empty() && seen_pairs.insert(pair) {
            pass.header_pairs += 1;
            if tokens_equal(&state, &gold_tokens) {
                pass.header_pairs_equal += 1;
            }
            if kinds_equal(
                &state,
                &gold_kinds,
                &gold_term,
                &mut pass.kinds_not_compiled,
            )
            .is_ok()
            {
                pass.header_pairs_kinds_equal += 1;
            }
        }
        let mut kinds_last: Option<bool> = None;
        let (mut commands, mut equal, mut differ, mut unres_cmds) = (0u64, 0u64, 0u64, 0u64);
        let mut last: Option<bool> = None;
        let mut in_file = 0u32;
        while let Some(c) = file.next_command() {
            commands += 1;
            let mut kinds_changed = kinds_last.is_none();
            for cat in c.cat_del.iter() {
                state.remove_category(&Name::from_display(cat).expect("a category"));
                kinds_changed = true;
            }
            for cat in c.cat_add.iter() {
                let name = Name::from_display(cat).expect("a category");
                if !fd.has_category(&name) {
                    pass.unknown_categories.insert(cat.clone());
                }
                state.add_category(name, category_decl());
                kinds_changed = true;
            }
            for k in &c.akind_del {
                gold_kinds.remove(k);
                kinds_changed = true;
            }
            for k in &c.akind_add {
                gold_kinds.insert(k.clone());
                kinds_changed = true;
            }
            for k in &c.kind_del {
                gold_term.remove(k);
                kinds_changed = true;
            }
            for k in &c.kind_add {
                gold_term.insert(k.clone());
                kinds_changed = true;
            }
            let mut changed = last.is_none();
            for entry in &c.akind_del {
                if unresolved.remove(entry) {
                    continue;
                }
                let (cat, decl) = parse_entry(entry);
                match state.remove(&cat, &decl) {
                    Ok(_) => changed = true,
                    Err(_) => pass.bad_deletes += 1,
                }
            }
            for entry in &c.akind_add {
                let (cat, decl) = parse_entry(entry);
                match fd.resolve(&cat, &decl, how) {
                    Some(r) => {
                        note_resolved(&mut pass, entry, &r);
                        let tier = EntryTier::InFile {
                            step: u32::try_from(c.i).unwrap_or(u32::MAX),
                            activation: 0,
                            module: 0,
                            index: in_file,
                        };
                        in_file += 1;
                        state
                            .insert(tier, active(&r, &cat, &decl))
                            .unwrap_or_else(|e| panic!("{} cmd {}: {e}", file.key, c.i));
                        changed = true;
                    }
                    None => {
                        unresolved.insert(entry.clone());
                    }
                }
            }
            for t in &c.tok_add {
                gold_tokens.insert(t.clone());
                changed = true;
            }
            for t in &c.tok_del {
                gold_tokens.remove(t);
                changed = true;
            }
            if !unresolved.is_empty() {
                unres_cmds += 1;
                for e in &unresolved {
                    let slot = pass.unresolved_kinds.entry(e.clone()).or_default();
                    slot.0 += 1;
                    slot.1.insert(file.key.clone());
                }
                last = None;
                kinds_last = None;
                continue;
            }
            if changed {
                last = Some(tokens_equal(&state, &gold_tokens));
            }
            if kinds_changed {
                let verdict = kinds_equal(
                    &state,
                    &gold_kinds,
                    &gold_term,
                    &mut pass.kinds_not_compiled,
                );
                if let Err(e) = &verdict {
                    if pass.kind_samples.len() < 20 {
                        pass.kind_samples
                            .push(format!("{} command {}: {e}", file.key, c.i));
                    }
                }
                kinds_last = Some(verdict.is_ok());
            }
            if kinds_last != Some(true) {
                pass.kinds_differ += 1;
            }
            if last == Some(true) {
                equal += 1;
            } else {
                differ += 1;
            }
        }
        pass.commands += commands;
        pass.equal += equal;
        pass.differ += differ;
        pass.unresolved_commands += unres_cmds;
        if unres_cmds > 0 {
            pass.unresolved_files += 1;
        }
        rows.row(&[
            file.key.clone(),
            file.header.mode.clone(),
            commands.to_string(),
            equal.to_string(),
            differ.to_string(),
            unres_cmds.to_string(),
            fd.local.is_some().to_string(),
            format!("{:.3}", started.elapsed().as_secs_f64()),
        ]);
    }
    pass
}

fn write_unresolved(out: &Path, name: &str, pass: &Pass) {
    let lines: Vec<String> = pass
        .unresolved_kinds
        .iter()
        .map(|(k, (cmds, files))| {
            format!(
                "{k}\t{cmds}\t{}",
                files.iter().cloned().collect::<Vec<_>>().join(",")
            )
        })
        .collect();
    write_list(out, &format!("{name}.unresolved"), &lines);
}

/// The pinned reported counts of a resolution pass (W9 instrument, I4): files, files whose
/// import failed, commands, and the resolutions by source; from the last runs before the first
/// W9 measurement (format 1: `w8f-leftovers`; format 2: the data step, `w9-data-work`).
struct StatePins {
    files: u64,
    import_failed: u64,
    commands: u64,
    sources: [(&'static str, u64); 3],
}

const V1_PINS: StatePins = StatePins {
    files: 9308,
    import_failed: 24,
    commands: 443238,
    sources: [("Core", 9_890_033), ("File", 934), ("Mathlib", 5261017)],
};

const V2_PINS: StatePins = StatePins {
    files: 9308,
    import_failed: 24,
    commands: 443238,
    sources: [("Core", 9890058), ("File", 946), ("Mathlib", 5261000)],
};

fn report_common(gate: &mut Gate, pass: &Pass, pins: &StatePins) {
    gate.pin("files", pins.files, pass.files);
    gate.pin(
        "files with import_failed (no commands)",
        pins.import_failed,
        pass.import_failed,
    );
    gate.pin("commands", pins.commands, pass.commands);
    gate.expect("commands whose token table differs", 0, pass.differ);
    gate.expect("deletions of inactive entries", 0, pass.bad_deletes);
    gate.expect(
        "header entries resolved from the per-file dump",
        0,
        pass.header_from_file,
    );
    gate.expect(
        "categories without a category record",
        0,
        pass.unknown_categories.len() as u64,
    );
    for (source, n) in &pass.sources {
        let pin = pins
            .sources
            .iter()
            .find(|(s, _)| *s == source.as_str())
            .map_or(0, |(_, p)| *p);
        gate.pin(&format!("resolutions from {source}"), pin, *n);
    }
    for c in &pass.unknown_categories {
        gate.sample(format!("category without record: {c}"));
    }
}

#[test]
#[ignore = "reads the gold dump and a format-1 grammar dump"]
fn gate_v1() {
    let gold_root = gold::gold_root();
    let dump = DumpRoot::from_env();
    // An ignored gate never passes without having measured (W8 leftovers, L2; check F3).
    assert!(
        dump.format == 1,
        "gate_v1 needs a format-1 dump: OXILEAN_GRAMMAR_ROOT must name one (it names a format-{} dump)",
        dump.format
    );
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, "gate1-v1-resolution-tokens");
    let pass = run_pass(&dump, &gold_root, Resolution::Decl, &out, "gate1-v1-files");
    write_unresolved(&out, "gate1-v1", &pass);
    report_common(&mut gate, &pass, &V1_PINS);
    gate.expect(
        "commands with every active kind resolved and equal tokens",
        443_083,
        pass.equal,
    );
    gate.expect("header pairs", 3_330, pass.header_pairs);
    gate.expect(
        "header pairs with equal tokens",
        3_330,
        pass.header_pairs_equal,
    );
    gate.expect("unresolved kinds", 20, pass.unresolved_kinds.len() as u64);
    gate.expect("files with unresolved commands", 11, pass.unresolved_files);
    gate.expect(
        "commands with an unresolved active kind",
        155,
        pass.unresolved_commands,
    );
    gate.note(
        "format 1: tokens from the records' stored `tokens` (its expr leaves cannot be compiled)",
    );
    gate.finish();
}

fn gate_v2_checks(gate: &mut Gate, pass: &Pass) {
    report_common(gate, pass, &V2_PINS);
    gate.expect(
        "commands with every active kind resolved and equal tokens",
        443_238,
        pass.equal,
    );
    gate.expect("header pairs", 3_330, pass.header_pairs);
    gate.expect(
        "header pairs with equal tokens",
        3_330,
        pass.header_pairs_equal,
    );
    gate.expect(
        "header pairs with equal kinds (all categories and term)",
        3_330,
        pass.header_pairs_kinds_equal,
    );
    gate.expect("commands whose kind set differs", 0, pass.kinds_differ);
    gate.expect(
        "gold kinds the compiled kind set does not hold (checks)",
        0,
        pass.kinds_not_compiled,
    );
    for e in &pass.kind_samples {
        gate.sample(format!("kinds: {e}"));
    }
    gate.expect("unresolved kinds", 0, pass.unresolved_kinds.len() as u64);
    gate.expect(
        "commands with an unresolved active kind",
        0,
        pass.unresolved_commands,
    );
    gate.expect(
        "active entries resolved without a registration",
        0,
        pass.unregistered.len() as u64,
    );
    gate.expect(
        "records whose compiled tokens differ from the stored ones",
        0,
        pass.compiled_differs.len() as u64,
    );
    for e in pass.unregistered.iter().take(20) {
        gate.sample(format!("unregistered: {e}"));
    }
    for e in pass.compiled_differs.iter().take(20) {
        gate.sample(format!("compiled tokens differ: {e}"));
    }
}

fn v2() -> (std::path::PathBuf, DumpRoot) {
    let gold_root = gold::gold_root();
    let dump = DumpRoot::from_env();
    assert!(
        dump.format >= 2,
        "needs a format-2 dump (OXILEAN_GRAMMAR_ROOT)"
    );
    (gold_root, dump)
}

#[test]
#[ignore = "reads the gold dump and the grammar dump v2"]
fn gate_v2() {
    let (gold_root, dump) = v2();
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, "gate2-v2-resolution-tokens");
    let pass = run_pass(&dump, &gold_root, Resolution::Decl, &out, "gate2-v2-files");
    write_unresolved(&out, "gate2-v2", &pass);
    gate_v2_checks(&mut gate, &pass);
    gate.finish();
}

/// Runs gate 2 with a planted fault: exactly the checks named in `breaks` must fail, every
/// other must hold ([`Gate::assert_caught`]).
fn planted(how: Resolution, name: &str, breaks: &[&str]) {
    let (gold_root, dump) = v2();
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, name);
    let pass = run_pass(&dump, &gold_root, how, &out, &format!("{name}-files"));
    gate_v2_checks(&mut gate, &pass);
    gate.assert_caught(breaks);
}

#[test]
#[ignore = "reads the gold dump and the grammar dump v2"]
fn fault_by_kind() {
    planted(
        Resolution::ByKind,
        "fault-by-kind",
        &[
            "commands with every active kind resolved and equal tokens",
            "header pairs",
            "header pairs with equal tokens",
            "header pairs with equal kinds (all categories and term)",
            "unresolved kinds",
            "commands with an unresolved active kind",
            gold::table::PINS_MOVED,
        ],
    );
}

#[test]
#[ignore = "reads the gold dump and the grammar dump v2"]
fn fault_private_defs() {
    planted(
        Resolution::PrivateDefs,
        "fault-private-defs",
        &[
            "commands with every active kind resolved and equal tokens",
            "unresolved kinds",
            "commands with an unresolved active kind",
            "active entries resolved without a registration",
            gold::table::PINS_MOVED,
        ],
    );
}

/// Hermetic: the resolution rules on the study fixtures' toolchain grammar, without corpus.
#[test]
fn resolution_is_by_declaration_not_kind() {
    // The embedded toolchain dump has records whose kind is not their declaration; resolving by
    // kind loses them (the hermetic face of `fault_by_kind`).
    let text = oxilean_syntax::grammar::embedded::CORE_JSONL;
    let raw = gold::dump::RawLayer::parse(text, "core.jsonl");
    let mut by_kind_lost = 0;
    let mut kinds: HashMap<(Name, Name), usize> = HashMap::new();
    for p in &raw.parsers {
        if let Some(k) = &p.kind {
            *kinds.entry((p.cat.clone(), k.clone())).or_insert(0) += 1;
        }
    }
    for p in &raw.parsers {
        let found = kinds.contains_key(&(p.cat.clone(), p.decl.clone()));
        if !found {
            by_kind_lost += 1;
        }
    }
    assert!(
        by_kind_lost > 0,
        "resolution by kind would find every record"
    );
}
