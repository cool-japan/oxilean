//! **The gates of task 2.2, the context tracker and the mode-G driver**, over the whole gold
//! dump ([`gold::context`], [`gold::source`], [`gold::gates`]).
//!
//! Run `context_causes` first: it writes the cause lists (every reason outside the engine why a
//! command may differ, each decided by a rule from data, never from gold's `ns`, `open` or
//! `effects`, nor from the tracker's issues) and the origin lists to
//! `OXILEAN_SYNTAX_OUT/w8d-context/`, with the classes' origins and sizes pinned.
//! `context_gates` reads them back and measures, in one pass, the checks of [`gold::gates`]:
//! ns/open, effects, choice order, Verso, removal (a fork at every command plus the two-cut
//! prefix cross-check), the derived start position, the comparison through
//! `CommandParser::parse_command` (stand-in, echo, echo with one atom changed), the snapshot
//! the parser receives against gold's state (token table, kind sets, never empty), activations
//! (with the in-file registrations by position) and `open … in` activation through
//! `ParserEnv::activate_scoped`. `context_snapshot_timing` times the per-command snapshot work
//! and checks the incremental tables against `build_tables` on states with entries.
//!
//! Every gate fails when a variable it needs is missing. Run the passes one at a time
//! (`--exact <name>`).
//!
//! Planted faults of the driver, of the parsers' information, of the constant table and of the
//! cause lists are here; each asserts which expectations it breaks, by name, and that every
//! other holds ([`gold::table::Gate::assert_caught`]). The tracker's planted faults need the
//! feature `instrument-faults` and are in `tests/gold_faults.rs`:
//!
//! * `fault_reads_tree_under_test`: the tracker elaborates the tree of the command under test
//!   before preparing it;
//! * `fault_peek_alias`: for `Batteries.Tactic.Alias.alias` commands the driver reads the tree
//!   under test and sets `doc.verso` from it;
//! * `fault_copy_kind`: the driver copies gold's kind of the command under test into the
//!   options;
//! * `fault_class_inflation`: one command more in a class than its rule gives;
//! * `fault_info_absent`: every entry filed without information (the driver before W8
//!   leftovers L1);
//! * `fault_info_drop_one_token`: one token removed from one record's information;
//! * `fault_dynamic_quotations`: the enclosing `open … in` ignored, the file's constants known
//!   from the start, an empty constant table (the driver before L3).

mod gold;

use gold::builder::InfoPlant;
use gold::context::{doc_comments, finish_from, prepare_planted, DriverFault, FileRecords};
use gold::dynquot::DynQuotFault;
use gold::gates::{candidates, driver_state, fault, measure, setup, write_causes, Plant};
use gold::reader::{corpus_files, GoldFile, SetCache};
use gold::report::check;
use gold::scoped::parse_time_opened_namespaces;
use gold::table::Gate;
use oxilean_syntax::env::resolve_namespace;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{OpenDecl, ParserCategory, TableEntry};
use std::time::{Duration, Instant};

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph; writes the cause lists"]
fn context_causes() {
    let s = setup();
    write_causes(&s).finish();
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2, the module graph and the cause lists"]
fn context_gates() {
    let s = setup();
    measure(&s, "context-gates", Plant::NONE, true).0.finish();
}

/// R10 (1): every `dynamicQuot` node's identifier resolved by `resolve_parser_name` of the
/// driver's snapshot in the command's context, exactly once, agreeing with gold's quoted
/// subtree ([`gold::dynquot`]).
#[test]
#[ignore = "reads the gold dump, the grammar dump v2 (with the const records) and the module graph"]
fn gate_dynamic_quotations() {
    let s = setup();
    gold::dynquot::gate(&s, "gate-dynamic-quotations", DynQuotFault::None).finish();
}

/// The dynamic-quotation gate's planted faults must break exactly the expectations named.
#[test]
#[ignore = "planted faults of the dynamic-quotation gate over the gold dump"]
fn fault_dynamic_quotations() {
    use gold::dynquot::check::{AGREE, DISAGREE, IN_FILE_CONSTS, UNRESOLVED};
    let s = setup();
    let faults: [(&str, DynQuotFault, &[&str]); 3] = [
        (
            "fault-dynquot-outer-opens-only",
            DynQuotFault::OuterOpensOnly,
            &[UNRESOLVED, AGREE],
        ),
        (
            "fault-dynquot-own-constants-from-start",
            DynQuotFault::OwnConstantsFromStart,
            &[IN_FILE_CONSTS],
        ),
        (
            "fault-dynquot-empty-const-table",
            DynQuotFault::EmptyConstTable,
            &[UNRESOLVED, AGREE, DISAGREE, IN_FILE_CONSTS],
        ),
    ];
    for (name, fault, breaks) in faults {
        gold::dynquot::gate(&s, name, fault).assert_caught(breaks);
    }
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_reads_tree_under_test() {
    let s = setup();
    fault(
        &s,
        "fault-reads-tree-under-test",
        Plant {
            driver: DriverFault::ReadTreeUnderTest,
            ..Plant::NONE
        },
        &[
            check::NS_OPEN,
            check::REMOVAL_IDENTICAL,
            check::REMOVAL_READS,
        ],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_peek_alias() {
    let s = setup();
    fault(
        &s,
        "fault-peek-alias",
        Plant {
            driver: DriverFault::PeekKind("Batteries.Tactic.Alias.alias"),
            ..Plant::NONE
        },
        &[check::REMOVAL_IDENTICAL, check::REMOVAL_READS],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_copy_kind() {
    let s = setup();
    fault(
        &s,
        "fault-copy-kind",
        Plant {
            driver: DriverFault::CopyKind,
            ..Plant::NONE
        },
        &[check::REMOVAL_IDENTICAL, check::REMOVAL_READS],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_class_inflation() {
    let s = setup();
    let size = check::class_size("generated-namespace");
    fault(
        &s,
        "fault-class-inflation",
        Plant {
            inflate_class: true,
            ..Plant::NONE
        },
        &[size.as_str()],
    );
}

/// L1: entries filed without information (the instrument before W8 leftovers): every token
/// table is empty, so the token comparison and the non-empty assertion fail; kinds, choices and
/// the `open … in` agreement do not depend on the information and hold.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_absent() {
    let s = setup();
    fault(
        &s,
        "fault-info-absent",
        Plant {
            info: InfoPlant::Absent,
            ..Plant::NONE
        },
        &[check::SNAPSHOT_TOKENS, check::EMPTY_TOKEN_TABLE],
    );
}

/// L1: one token removed from one record's information (the record and token chosen by the
/// rule of `BaseParsers::lone_token`): the snapshot's token table misses it wherever that
/// record is active.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_drop_one_token() {
    let s = setup();
    let lone = gold::builder::BaseParsers::lone_token(&s.dump);
    eprintln!("fault-info-drop-one-token: {lone:?}");
    assert!(lone.is_some(), "the rule of lone_token finds no record");
    fault(
        &s,
        "fault-info-drop-one-token",
        Plant {
            info: InfoPlant::DropOneToken,
            ..Plant::NONE
        },
        &[check::SNAPSHOT_TOKENS],
    );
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

/// The pins of `context_snapshot_timing` (L1 c): the comparison points (every 50th command and
/// the last of each file) and the totals over them of the token-table sizes and of the entries
/// in indexed and unindexed lists, from the first run with compiled information (W8 leftovers;
/// the progress log has the run).
mod timing_pins {
    /// Comparison points.
    pub const COMPARED: u64 = 23_067;
    /// Tokens in the token tables, summed over the comparison points.
    pub const TOKENS: u64 = 16_614_263;
    /// Entries in indexed lists (`leading_table`, `trailing_table`), summed.
    pub const INDEXED: u64 = 51_380_258;
    /// Entries in unindexed lists (`leading_parsers`, `trailing_parsers`), summed.
    pub const UNINDEXED: u64 = 412_666;
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph; times the snapshots"]
fn context_snapshot_timing() {
    let pass_started = Instant::now();
    let s = setup();
    let mut gate = Gate::start(&s.out, "context-snapshot-timing");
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
        let mut st = driver_state(&s.data, &s.dump, &records, &order, &mut sets, &Plant::NONE);
        header_spent += header_started.elapsed();
        files += 1;
        let input = s.data.input(&records.key);
        let view = records.view();
        for k in 0..records.len() {
            let started = Instant::now();
            let p = prepare_planted(&mut st, &view, k, &input, DriverFault::None);
            let env = p.context.env.clone();
            for c in &cats {
                std::hint::black_box(env.category(c).map(|c| c.kinds.len()));
            }
            std::hint::black_box(env.token_table());
            let tree = gold::context::read_tree_text(&records.key, k, &records.oracle(k).tree);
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
                let rebuilt = state.build_tables();
                let same = rebuilt.len() == state.tables().len()
                    && rebuilt.iter().all(|(n, c)| {
                        state.tables().get(n).is_some_and(|inc| {
                            inc.kinds == c.kinds && table_lists(inc) == table_lists(c)
                        })
                    })
                    && state.token_table().values() == state.build_token_table().values();
                if !same {
                    differing += 1;
                    gate.sample(format!(
                        "{} cmd {k}: incremental tables differ from build_tables",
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
    gate.report("commands", commands);
    gate.report("open … in namespaces activated", activations);
    gate.report(
        "microseconds per command (snapshot, categories, token table, open … in)",
        per_command,
    );
    gate.expect(
        "at most 150 microseconds per command",
        1,
        u64::from(per_command <= 150),
    );
    gate.expect(check::EMPTY_TOKEN_TABLE, 0, empty);
    gate.expect(
        "commands compared with build_tables and a rebuilt token table (every 50th and the last of a file)",
        timing_pins::COMPARED,
        compared,
    );
    gate.expect(
        "tokens in the token tables, summed over the comparison points",
        timing_pins::TOKENS,
        tokens,
    );
    gate.expect(
        "entries in indexed lists, summed over the comparison points",
        timing_pins::INDEXED,
        indexed,
    );
    gate.expect(
        "entries in unindexed lists, summed over the comparison points",
        timing_pins::UNINDEXED,
        unindexed,
    );
    gate.expect(
        "incremental tables or token table different from the rebuilt ones",
        0,
        differing,
    );
    gate.report(
        "microseconds per file for the header state (StateSource::new, with the tracker)",
        u64::try_from(header_spent.as_micros())
            .unwrap_or(u64::MAX)
            .checked_div(files)
            .unwrap_or(0),
    );
    gate.report("files", files);
    gate.report("seconds (whole pass)", pass_started.elapsed().as_secs());
    gate.note(format!(
        "machine: {} {}, {} logical CPUs",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get())
    ));
    gate.finish();
}

#[test]
fn doc_comment_reading_follows_set_option_in() {
    use oxilean_syntax::canon::read_tree;
    use oxilean_syntax::parser::Options;
    let doc = |body: &str| {
        format!("(Lean.Parser.Command.docComment \"/--\" (Lean.Parser.Command.{body} \"x -/\"))")
    };
    let text = format!(
        "(Lean.Parser.Command.in (Lean.Parser.Command.set_option \"set_option\" doc.verso [] \"true\") \"in\" (Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [{}] [] [] [] [] [] []) x))",
        doc("versoCommentBody")
    );
    let tree = read_tree(&text).expect("a tree").syntax;
    let mut out = Vec::new();
    doc_comments(&tree, &Options::new(), &Name::anonymous(), &mut out);
    assert_eq!(out.len(), 1);
    assert!(out[0].predicted && out[0].actual);
    let plain = read_tree(&doc("commentBody")).expect("a tree").syntax;
    let mut out = Vec::new();
    doc_comments(&plain, &Options::new(), &Name::anonymous(), &mut out);
    assert!(!out[0].predicted && !out[0].actual);
}

/// L8: gold's `open` strings go through the library's single `resolve_namespace`: newest first,
/// a simple declaration that hides the name takes no part, `open _root_` (`[anonymous]`) opens
/// the root namespace, and `_root_.X` is looked up from the root (and still through the open
/// declarations, as Lean's `resolveNamespaceUsingOpenDecls` does).
#[test]
fn gold_open_strings_resolve_through_the_library() {
    use gold::scoped::gold_open_decls;
    let open: Vec<String> = ["[anonymous]", "A", "B hiding [X]", "y → A.y"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let decls = gold_open_decls(&open);
    assert_eq!(
        decls.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["y → A.y", "B hiding [X]", "A", "[anonymous]"]
    );
    let namespaces = ["X", "A.X", "B.X", "C.X", "_root_.X"].map(Name::dotted);
    let is_ns = |n: &Name| namespaces.contains(n);
    let found = resolve_namespace(&is_ns, &Name::dotted("C"), &decls, &Name::dotted("X"));
    let shown: Vec<String> = found.iter().map(ToString::to_string).collect();
    // Scope: `C.X`; then `A.X` and `X` (via `[anonymous]`); `B.X` is hidden.
    assert_eq!(shown, ["C.X", "A.X", "X"]);
    let rooted = resolve_namespace(
        &is_ns,
        &Name::dotted("C"),
        &decls,
        &Name::dotted("_root_.X"),
    );
    let shown: Vec<String> = rooted.iter().map(ToString::to_string).collect();
    // The scope search ends at the root with `_root_` removed: `X`; the open declarations
    // add `[anonymous] ++ _root_.X` (a namespace here).
    assert_eq!(shown, ["X", "_root_.X"]);
}

#[test]
fn open_candidates_cover_scope_and_simple_opens() {
    let open = [OpenDecl::Simple {
        ns: Name::dotted("O"),
        except: vec![],
    }];
    let c = candidates(&Name::dotted("A.B"), &open, &Name::dotted("X"));
    let shown: Vec<String> = c.iter().map(|n| n.to_string()).collect();
    assert_eq!(shown, ["A.B.X", "A.X", "X", "O.X"]);
}

/// L4 (and R8): a scoped entry of the file itself exists from its registering command on, the
/// command whose lines hold the record's position. Before it (`open NS in …` at command 0)
/// activating `NS` adds nothing; once command 1 (line 2, the record's `cmd_line`) is answered
/// the entry is in the scoped index, and gold listing it right after is an entry active at
/// once. Its parser carries the information compiled from its record. Built on a minimal dump
/// (the embedded toolchain grammar and a per-file dump) and gold file in a temporary directory.
#[test]
fn an_in_file_scoped_entry_exists_from_its_registering_command() {
    use gold::dump::DumpRoot;
    use gold::source::{ConstPlant, FileConsts, StateSource};
    use oxilean_syntax::grammar::embedded;
    use oxilean_syntax::module::ModuleOrder;
    let root = std::env::temp_dir().join(format!("oxilean-syntax-l4-{}", std::process::id()));
    let (dump_dir, gold_dir) = (root.join("dump"), root.join("gold"));
    let write = |path: std::path::PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(&path, text).expect("written");
    };
    write(dump_dir.join("core.jsonl"), embedded::CORE_JSONL);
    write(dump_dir.join("core.aliases.jsonl"), embedded::CORE_ALIASES);
    write(dump_dir.join("core.consts.jsonl"), embedded::CORE_CONSTS);
    write(
        dump_dir.join("core.mappings.jsonl"),
        embedded::CORE_MAPPINGS,
    );
    write(dump_dir.join("mathlib.jsonl"), "");
    let scoped = r#"{"attr_kind":"scoped","cat":"term","cmd_kind":"Lean.Parser.Command.notation","cmd_line":2,"decl":"NS.«term⊠»","end_line":2,"file":"F.lean","filed":"tokens","first_tokens":{"k":"tokens","toks":["⊠"]},"kind":"NS.«term⊠»","leading":true,"lhs_prec":null,"line":2,"module":"F","ns":"NS","origin":"descr","package":"mathlib","prec":1024,"prio":1000,"refs":[],"reg_index":0,"reg_module":"F","scope":"scoped","tokens":["⊠"],"tree":{"c":"node","kind":"NS.«term⊠»","p":{"c":"symbol","val":"⊠"},"prec":1024},"tree_form":"descr","type":"parser"}"#;
    let header = r#"{"file":"F.lean","format":2,"import_failed":false,"lean_version":"4.37.0-rc1","mode":"full","module":"F","rerun_reasons":[],"stats":{"commands":4,"defs":0,"errors":[],"parsers":1,"seconds":0.1},"type":"header"}"#;
    write(
        dump_dir.join("local").join("packages").join("F.jsonl"),
        &format!("{header}\n{scoped}\n"),
    );
    write(gold_dir.join("_allkindsets").join("e.txt"), "");
    let command = |i: usize, line: usize, akind_add: &str| {
        format!(
            r#"{{"i":{i},"kind":"k","range":[0,0],"line":{line},"col":0,"end_line":{line},"ns":"","open":[],"tok_add":[],"tok_del":[],"kind_add":[],"kind_del":[],"akind_add":[{akind_add}],"akind_del":[],"cat_add":[],"cat_del":[],"elab":true,"tree":""}}"#
        )
    };
    write(
        gold_dir.join("F.jsonl"),
        &[
            r#"{"file":"F.lean","module":"F","is_module":false,"imports":[],"import_failed":false,"header_range":[0,0],"header_tree":"","mode":"full","allkindset":"e","categories":["term"]}"#.to_owned(),
            command(0, 1, ""),
            command(1, 2, ""),
            command(2, 3, r#""term:NS.«term⊠»""#),
            command(3, 4, ""),
        ]
        .join("\n"),
    );
    let dump = DumpRoot::load(&dump_dir);
    let records = FileRecords::load(GoldFile::open(&gold_dir, &gold_dir.join("F.jsonl")));
    let mut sets = SetCache::new(&gold_dir, 4);
    let mut source = StateSource::new(
        &dump,
        &records.key,
        &records.header,
        ModuleOrder::default(),
        FileConsts::none(),
        ConstPlant::None,
        InfoPlant::None,
        &mut sets,
    );
    let ns = Name::mk_simple("NS");
    let (term, tok) = (
        Name::mk_simple("term"),
        Name::from_display("NS.«term⊠»").expect("a name"),
    );
    let view = records.view();
    // Command 0 is `open NS in …`: the tracker activates NS for command 1's state.
    source.step(view.pre(0), &[]);
    source.register_answered(0, 1, 1);
    source.step(view.pre(1), std::slice::from_ref(&ns));
    assert!(
        !source.state.contains(&term, &tok),
        "activated before its registration"
    );
    assert_eq!(source.last_check.wrong, 0);
    assert!(source.scoped.entries(&ns).is_empty());
    // Command 1 (line 2) registers it.
    source.register_answered(1, 2, 2);
    assert_eq!(source.registrations.registered, 1);
    assert_eq!(source.scoped.entries(&ns).len(), 1);
    source.step(view.pre(2), &[]);
    assert_eq!(source.last_check.active_at_registration, 1);
    assert_eq!(source.last_check.named_before_registration, 0);
    assert_eq!(source.last_check.missed, 0);
    assert_eq!(
        source.builder.info(&term, &tok).err(),
        None,
        "the record compiles"
    );
    assert!(source.state.contains(&term, &tok));
    assert!(
        source.state.token_table().contains("⊠"),
        "the entry carries its compiled information"
    );
    assert_eq!(source.filing_failures, 0);
    assert!(source.unregistered().is_empty());
    std::fs::remove_dir_all(&root).ok();
}
