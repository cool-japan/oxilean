//! **Module summaries from source and the initializer rule of parser aliases** (wave W11, step
//! S4), checked against real Lean on files written for it.
//!
//! The fixtures (`tests/fixtures/frontend/alias/`): eleven declaring modules
//! (`src/AliasT/*.lean`, the build order in `MODULES.txt`) and twenty-six importers
//! (`use/*.lean`). Real Lean built the declaring modules with `lean -o` (one process each) and
//! answered every importer with `goldparse` of `gold-tools-v2` (`gold/<id>.jsonl`, the header's
//! `stats.seconds` removed) and with `lean` itself (`lean/<id>.txt`, its messages; the only
//! answer for `s_plain_pub_server`, run with `-DElab.inServer=true`). The generator is
//! `handover/w11-s4-work/alias/gen-alias.sh` of the corpus directory; the regeneration test
//! here ([`alias_fixtures_regenerate`]) runs the same commands when `OXILEAN_LEAN_BIN` is set
//! (and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the toolchain's `lib/lean` in the
//! caller's `LEAN_PATH`, as `tests/frontend_files_lean.rs` runs it).
//!
//! The test reads every declaring module from its text alone ([`Frontend::parse_file`], in
//! build order, each over the summaries of the modules before it), makes its summary
//! ([`ModuleSummary::of_run`]), and reads every importer over the summaries of its import
//! closure ([`Layered`]): the header (import failure and message), every command's tree, and
//! the messages of the rules under test ("parser `…` was not found", "… must be marked or
//! imported as `meta` …", "alias `…` has already been declared") must be real Lean's.
//!
//! The rows the design measured (W11 M4, `w11-design-work/alias/results.txt`) are the first
//! thirteen importers; the step added `meta initialize` (`m_metainit_pub`), a module without
//! data reached at compile time (`m_midpriv_meta`: its plain `initialize` runs), the language
//! server (`s_plain_pub_server`), duplicate aliases (`n_dup_*`), the `meta` marks of imported
//! parser constants (`m_mark_*`, `n_mark`), and two modules that define the same parser
//! constant and are never imported together (`m_same_a`, `m_same_b`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::DataValue;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/alias")
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules in build order.
fn modules() -> Vec<String> {
    read(&dir().join("MODULES.txt"))
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The importers.
fn importers() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(dir().join("use"))
        .unwrap_or_else(|e| panic!("use/: {e}"))
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".lean").map(str::to_owned)
        })
        .collect();
    ids.sort();
    ids
}

/// What a run of the driver says about the rules under test.
fn is_rule_message(text: &str) -> bool {
    text.contains("was not found")
        || text.contains("must be marked or imported as `meta`")
        || text.contains("has already been declared")
}

/// The summaries of every declaring module, each read from its source over the summaries of the
/// modules before it.
fn summaries(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<ModuleSummary> {
    let mut done: Vec<ModuleSummary> = Vec::new();
    for m in modules() {
        let text = read(&dir().join("src/AliasT").join(format!("{m}.lean")));
        let frontend = frontend_of(closure_of(&done, &text));
        let mut config = FileConfig::plain(&format!("AliasT/{m}.lean"));
        config.main_module = Name::dotted(&format!("AliasT.{m}"));
        let out = frontend.parse_file(&text, &config);
        done.push(ModuleSummary::of_run(&out));
    }
    done
}

/// The summaries of the import closure of a file (the `AliasT.*` modules its header names, and
/// theirs).
fn closure_of(all: &[ModuleSummary], text: &str) -> Vec<ModuleSummary> {
    let by: BTreeMap<String, &ModuleSummary> =
        all.iter().map(|s| (s.module.to_string(), s)).collect();
    let mut stack: Vec<String> = text
        .lines()
        .filter_map(|l| l.split_whitespace().last())
        .filter(|w| w.starts_with("AliasT."))
        .map(str::to_owned)
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(m) = stack.pop() {
        if !seen.insert(m.clone()) {
            continue;
        }
        if let Some(s) = by.get(&m) {
            stack.extend(s.imports.iter().map(|i| i.module.to_string()));
        }
    }
    all.iter()
        .filter(|s| seen.contains(&s.module.to_string()))
        .cloned()
        .collect()
}

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// Every difference on the importers, with `frontend_of` making the driver over summaries.
fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<Difference> {
    let all = summaries(frontend_of);
    let mut out = Vec::new();
    for id in importers() {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let frontend = frontend_of(closure_of(&all, &text));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(&id);
        if id.starts_with("s_") {
            config.options = config
                .options
                .set(Name::dotted("Elab.inServer"), DataValue::OfBool(true));
        }
        let run = frontend.parse_file(&text, &config);
        if id.starts_with("s_") {
            compare_with_lean_messages(&id, &run, &mut out);
        } else {
            compare_with_gold(&id, &run, &mut out);
        }
    }
    out
}

/// The rule messages of a run as `(line, text)` (header messages at line 1).
fn rule_messages(run: &FileOutput, text: &str) -> BTreeSet<(usize, String)> {
    let line_of = |pos: usize| text[..pos.min(text.len())].matches('\n').count() + 1;
    let mut out = BTreeSet::new();
    for m in &run.header.header_messages {
        if is_rule_message(&m.data) {
            out.insert((1, m.data.clone()));
        }
    }
    for c in &run.commands {
        let line = c.range.map_or(0, |(s, _)| line_of(s.byte_idx()));
        for m in c.effect_messages.iter().chain(c.output.messages.iter()) {
            if is_rule_message(&m.data) {
                out.insert((line, m.data.clone()));
            }
        }
    }
    out
}

fn compare_with_gold(id: &str, run: &FileOutput, out: &mut Vec<Difference>) {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let gold = read(&dir().join("gold").join(format!("{id}.jsonl")));
    let mut records = gold
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).expect("a gold record"));
    let Some(header) = records.next() else {
        out.push((id.to_owned(), "no gold header".to_owned()));
        return;
    };
    let mut lean: BTreeSet<(usize, String)> = BTreeSet::new();
    for e in header["header_errors"].as_array().into_iter().flatten() {
        let msg = e["msg"].as_str().unwrap_or_default();
        if is_rule_message(msg) {
            lean.insert((1, msg.to_owned()));
        }
    }
    let import_failed = header["import_failed"].as_bool().unwrap_or(false);
    if import_failed == run.header.header_messages.is_empty() {
        out.push((
            id.to_owned(),
            format!(
                "import failed: lean {import_failed}, ours {:?}",
                run.header.header_messages
            ),
        ));
    }
    if run
        .header
        .after
        .unknown
        .as_ref()
        .is_some_and(|g| !rule_e_gap(&format!("{:?}", g.cause)))
    {
        out.push((
            id.to_owned(),
            format!("header state not known: {:?}", run.header.after.unknown),
        ));
    }
    for (i, c) in records.enumerate() {
        for e in c["errors"].as_array().into_iter().flatten() {
            let msg = e["msg"].as_str().unwrap_or_default();
            if is_rule_message(msg) {
                let line = usize::try_from(c["line"].as_u64().unwrap_or(0)).unwrap_or(0);
                lean.insert((line, msg.to_owned()));
            }
        }
        let Some(step) = run.commands.get(i) else {
            out.push((id.to_owned(), format!("c{i}: missing")));
            continue;
        };
        let ours = print(&step.output.syntax);
        let tree = c["tree"].as_str().unwrap_or_default();
        if ours != tree {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {ours}\nlean {tree}"),
            ));
        }
        if step
            .after
            .unknown
            .as_ref()
            .is_some_and(|g| !rule_e_gap(&format!("{:?}", g.cause)))
        {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
    let ours = rule_messages(run, &text);
    if ours != lean {
        out.push((
            id.to_owned(),
            format!("messages: ours {ours:?}, lean {lean:?}"),
        ));
    }
}

/// The importers `goldparse` cannot answer (an option on the command line): the rule messages
/// of `lean`'s own output.
fn compare_with_lean_messages(id: &str, run: &FileOutput, out: &mut Vec<Difference>) {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let lean_out = read(&dir().join("lean").join(format!("{id}.txt")));
    let lean: BTreeSet<(usize, String)> = lean_out
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix(&format!("{id}.lean:"))?;
            let (line, rest) = rest.split_once(':')?;
            let (_, rest) = rest.split_once(": error: ")?;
            is_rule_message(rest).then(|| (line.parse().unwrap_or(0), rest.to_owned()))
        })
        .collect();
    let ours = rule_messages(run, &text);
    if ours != lean {
        out.push((
            id.to_owned(),
            format!("messages: ours {ours:?}, lean {lean:?}"),
        ));
    }
    if run.commands.iter().any(|c| {
        c.after
            .unknown
            .as_ref()
            .is_some_and(|g| !rule_e_gap(&format!("{:?}", g.cause)))
    }) {
        out.push((id.to_owned(), "a state not known".to_owned()));
    }
}

/// Rule E (step S4i): every declaring module applies `@[combinator_parenthesizer w11…P]`
/// (and `combinator_formatter`), whose row in the door table is `R`
/// (`Lean.ParserCompiler.CombinatorAttribute.runDeclFor` evaluates the tagged constant): the
/// state is the gap `UserCodeInForce` from there on, in the module and in every importer. The
/// alias rules under test are unchanged: the trees after the gap are still compared with
/// Lean's, and so are the rule messages.
fn rule_e_gap(cause: &str) -> bool {
    common::is_rule_e_attribute_gap(cause, &["combinator_parenthesizer", "combinator_formatter"])
}

/// Every declaring module is followed to its end: its summary is complete but for rule E's gap
/// (see [`rule_e_gap`]), and the aliases are recorded.
#[test]
fn declaring_modules_have_complete_summaries() {
    let all = summaries(&|s| Frontend::new(layered(s)));
    let partial: Vec<String> = all
        .iter()
        .filter(|s| s.status != Default::default())
        .filter(|s| !rule_e_gap(&format!("{:?}", s.status)))
        .map(|s| format!("{}: {:?}", s.module, s.status))
        .collect();
    assert!(partial.is_empty(), "{partial:#?}");
    let alias_of = |m: &str| {
        all.iter()
            .find(|s| s.module.to_string() == m)
            .map(|s| {
                s.aliases
                    .iter()
                    .map(|a| (a.record.alias.to_string(), a.meta_initializer))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    assert_eq!(
        alias_of("AliasT.Plain"),
        [("w11pP".to_owned(), Some(false))]
    );
    assert_eq!(alias_of("AliasT.Meta"), [("w11mP".to_owned(), Some(true))]);
    assert_eq!(
        alias_of("AliasT.MetaInit"),
        [("w11iP".to_owned(), Some(true))]
    );
    assert_eq!(alias_of("AliasT.Dup2"), [("w11dP".to_owned(), Some(false))]);
    let mark = all
        .iter()
        .find(|s| s.module.to_string() == "AliasT.MarkP")
        .map(|s| {
            s.consts
                .iter()
                .map(|c| (c.name.to_string(), c.meta))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert_eq!(
        mark,
        [
            ("w11myp".to_owned(), Some(false)),
            ("w11mym".to_owned(), Some(true))
        ]
    );
}

/// **The gate**: every importer read over the summaries of its closure equals real Lean.
#[test]
fn importers_equal_real_lean() {
    let d = differences(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
}

/// Two modules that define the same parser constant under one source (not one Lean
/// environment): a file that loads one of them gets a named gap instead of the other's
/// definition.
#[test]
fn same_constant_in_two_summaries_is_a_named_gap() {
    let all = summaries(&|s| Frontend::new(layered(s)));
    let source = layered(all);
    let frontend = Frontend::new(source);
    for id in ["m_same_a", "m_same_b"] {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let run = frontend.parse_file(&text, &FileConfig::plain(&format!("{id}.lean")));
        assert!(
            run.header.after.unknown.is_some(),
            "{id}: the duplicate definition is not named"
        );
    }
}

/// The regeneration: real Lean builds the declaring modules (`lean -o`, below
/// `std::env::temp_dir()`) and answers every importer with the recorded output.
#[test]
fn alias_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-alias-{}", std::process::id()));
    std::fs::create_dir_all(build.join("AliasT")).expect("the build directory");
    // The caller's `LEAN_PATH` (the toolchain's `lib/lean`, which `goldparse` needs) with the
    // build directory after it.
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    for m in modules() {
        let status = std::process::Command::new(&lean)
            .arg("-o")
            .arg(build.join(format!("AliasT/{m}.olean")))
            .arg("-i")
            .arg(build.join(format!("AliasT/{m}.ilean")))
            .arg(format!("AliasT/{m}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{m}: lean -o failed");
    }
    for id in importers() {
        let mut cmd = std::process::Command::new(&lean);
        if id.starts_with("s_") {
            cmd.arg("-DElab.inServer=true");
        }
        let output = cmd
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
        let Some(goldparse) = &goldparse else {
            continue;
        };
        if id.starts_with("s_") {
            continue;
        }
        let out = build.join("gold");
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(&out)
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("use"))
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{id}: goldparse failed");
        let strip = |text: &str| -> Vec<serde_json::Value> {
            text.lines()
                .map(|l| {
                    let mut v: serde_json::Value = serde_json::from_str(l).expect("JSON");
                    if let Some(s) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
                        s.remove("seconds");
                    }
                    v
                })
                .collect()
        };
        let fresh = strip(&read(&out.join(format!("{id}.jsonl"))));
        let recorded = strip(&read(&dir().join("gold").join(format!("{id}.jsonl"))));
        assert!(fresh == recorded, "{id}: goldparse's answer changed");
    }
    let _ = std::fs::remove_dir_all(&build);
}

/// The planted fault `NoAliasRule` (every alias of every summary in force): exactly the
/// importers where real Lean does not find the alias change.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_alias_rule_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let d = differences(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::NoAliasRule));
    let files: BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    eprintln!("NoAliasRule: {d:#?}");
    let expected: BTreeSet<&str> = ["m_midpriv_pub", "m_plain_priv", "m_plain_pub", "t_mid_pub"]
        .into_iter()
        .collect();
    assert_eq!(files, expected);
}

/// The planted fault `NoSummaryMarks` (the `meta` marks of summaries ignored): the marked
/// constants imported for run time are refused: `w11mym` (`meta def`) in `m_mark_pub`, and
/// `w11same` (a `def` in a `public meta section`) in `m_same_a` and `m_same_b`.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_summary_marks_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let d = differences(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::NoSummaryMarks));
    let files: BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    eprintln!("NoSummaryMarks: {d:#?}");
    let expected: BTreeSet<&str> = ["m_mark_pub", "m_same_a", "m_same_b"].into_iter().collect();
    assert_eq!(files, expected);
}

/// A declaring module with a global and a local `syntax`: its summary exports the global one
/// only; under the planted fault `ExportLocalEntries` the local one too.
fn exported_parsers(frontend: &Frontend) -> usize {
    let mut config = FileConfig::plain("My/Loc.lean");
    config.main_module = Name::dotted("My.Loc");
    let text = "import Lean\nsyntax \"w11g\" : term\nlocal syntax \"w11l\" : term\n\
                section\nlocal syntax \"w11s\" : term\nend\n";
    ModuleSummary::of_run(&frontend.parse_file(text, &config))
        .parsers
        .len()
}

#[test]
fn local_entries_are_not_exported() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    assert_eq!(exported_parsers(&frontend), 1);
}

#[cfg(feature = "instrument-faults")]
#[test]
fn planted_export_local_entries_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::ExportLocalEntries);
    assert_eq!(exported_parsers(&frontend), 3);
}
