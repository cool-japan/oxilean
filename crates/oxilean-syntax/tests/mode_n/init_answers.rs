//! **Measured answers for the initializers of imported modules** (wave W11, step S4g, entry 1;
//! test code): which modules' `[init]` declarations, run by Lean in an importer, add nothing to
//! the importer's parser state beyond what the module's summary records, as far as real Lean's
//! probe can see. This module derives that set from real Lean's own run.
//!
//! **What an answer is since step S4m: evidence, never Known.** Until step S4m the library
//! took the set (`Frontend::with_measured_initializers`) and lifted the `Initializer` entries of
//! the modules in it, so the corpus figures "with answers" counted rows as known through answers
//! (4,120 of S4k; S4l's 3,809 stands, S4m measured it again without them). Three reviews in a row found a hole in that mechanism
//! (registrations outside the closed set, environment extensions, and finding F1 of the final
//! check of S4l: an initializer that starts a task which registers a linter after the
//! initializer returned; fixtures `ImpR.TaskInit` and `u_task_init`, whose record below shows
//! nothing written while real Lean runs the linter after every command of the importer). Real
//! Lean cannot enumerate what an initializer left running, so no record can show "nothing in
//! force": the function is removed (the orchestrator's correction of 2026-12-11 to D5 of the
//! W11 user-code decision), and every `Initializer` entry of an import stays in force whatever
//! a record says. The probe, its fixture records and this reader stay as documented evidence
//! tooling for rows the opt-in Assumed passes over.
//!
//! **What the probe shows, and what it cannot.** It shows, for the references of the toolchain
//! (`IO.Ref` / `ST.Ref` opaques of `Init`, `Std`, `Lean`, `Lake`) and the keyed tables of
//! `KeyedDeclsAttribute`, compared by pointer while the old values are held, which ones the
//! module's initializers wrote **up to the moment they returned**. It cannot show a task they
//! started (`IO.asTask`, `BaseIO.asTask`, a dedicated thread) and what that task does later, a
//! runtime global that is not a reference (the standard streams of `IO.setStdout`), or any
//! other effect after the run.
//!
//! **The record** (one per module, `<Module>.tsv`): the output of
//! `tests/fixtures/frontend/init_probe/InitProbe.lean`, run by real Lean as
//! `lean --run InitProbe.lean <Module> <out>`, one module per process. In one environment it
//! imports the module with every initializer of the closure run except the module's own (the
//! module is put into `interpretedModInits` first, the guard of `runInitAttrForMod`,
//! `Lean/Compiler/InitAttr.lean`, lines 214-216), takes a snapshot of the process-wide tables,
//! then runs the module's own initializers alone (`runInitAttrsForModules`, lines 250-256, inside
//! `withImporting` as `importModules` does) and takes a second one. The importer is a plain file,
//! so every `[init]` declaration runs (`initRuntime`, line 195); a module-file importer runs a
//! subset, which adds no more. Lines: `module`, `init_entries` (the module's `regularInitAttr`
//! entries), `ran` (the module is in `interpretedModInits` afterwards), then `+<component> …` for
//! what the second snapshot has and the first has not, `-<component> …` the reverse.
//!
//! **The components** of the importer's state and where each answer comes from:
//!
//! | Component | Lean's table | Answer |
//! |---|---|---|
//! | parser aliases | `parserAliasesRef` (`Lean/Parser/Extension.lean`, line 233) | record lines `alias`; an alias the module's summary records (`register_parser_alias`) is the summary's |
//! | tokens | `builtinTokenTable` (line 20, read by `ParserExtension.mkInitial`, lines 401-407) | record lines `token` |
//! | node kinds | `builtinSyntaxNodeKindSetRef` (line 23) | record lines `kind` |
//! | categories and their parsers | `builtinParserCategoriesRef` (line 40) | record lines `category`, `catkind`, `catparsers` |
//! | parser attribute hooks | `parserAttributeHooks` (line 340) | record line `hooks` |
//! | command macros and elaborators | `macroAttribute` / `commandElabAttribute` `tableRef` (`Lean/KeyedDeclsAttribute.lean`, lines 85, 105, 119-122) | record lines `macro`, `command_elab` |
//! | parser registrations, scoped entries, namespaces, constants, declarations | the environment's extensions | none needed: an initializer is `IO Unit` evaluated without the environment (`evalConst (IO Unit)`, `InitAttr.lean`, line 229) |
//!
//! **What is planted for later runs** (step S4l, entry 3 (b); findings A3 and A4 of the review
//! of S4i to S4k). The parser tables above say what the run adds that the parser reads; they say
//! nothing about the functions the run stores for Lean to run later (a stateful linter around
//! every command, `Lean/Elab/Command.lean:202-213, 425-433`; an equation getter,
//! `Lean/Meta/Eqns.lean:137-140`; a deriving handler, `Lean/Elab/Deriving/Basic.lean:282-309`).
//! The probe of step S4l (record line `version initprobe-2`) therefore also holds the value of
//! EVERY reference of the toolchain in the import's closure (an `opaque` of type `IO.Ref _` or
//! `ST.Ref _ _` in a module of `Init`, `Std`, `Lean`, `Lake`, and the `tableRef` of every
//! `KeyedDeclsAttribute`) across the module's run and lists each one written: `wrote <ref> data`
//! when the door tool's registry table (`tools/lean-grammar-dump/doors/doors.seeds.tsv`, a
//! `registry … cut` row whose reason starts with `data:`, checked by the tool against the value
//! type) shows it holds no function, `wrote <ref> plant` otherwise (a reference without a row
//! included). A control run of the harness without a module names the references the harness
//! itself writes (`noise`), and the guard the probe sets is `harness`; neither is judged. This
//! is exact for what ran, under the premise INIT-REFS: what toolchain code of an initializer can
//! write that outlives the run is a reference of the toolchain or a keyed table (a reference
//! declared outside the toolchain is read only by code outside the toolchain, itself an entry of
//! user code in its importers). It does not depend on the door tool's registry search (premise
//! REG-BOUND): `statefulLintersRef` and `moduleLintersRef`, which that search does not list, are
//! held and judged like every other reference. "Exact for what ran" means: up to the
//! initializer's return (see above; a task it started is not seen, `ImpR.TaskInit.tsv`).
//!
//! A module is answered when its record is of this probe (`version initprobe-2`; a record of the
//! probe of step S4g lifts nothing), says the initializers ran, lists no reference it could not
//! read, every written reference is `data`, and every `+`/`-` line is an added alias its summary
//! records. A module without a record, or whose record shows anything else, is not answered.
//! Since step S4m no answer lifts anything in the library; before, it never lifted the entries
//! [`oxilean_syntax::frontend::summary::UserCodeEntry::StoredFunction`] that the text shows
//! (step S4h, and since step S4l every registration of a `reg` row of the door table).

use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::name::Name;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The version line of the probe whose records may answer a module (step S4l): a record
/// without it (the probe of step S4g, which looked at the parser's tables only) lifts nothing.
pub const PROBE_VERSION: &str = "initprobe-2";

/// One module's record of the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeRecord {
    /// The probe's version line (`None` for a record of step S4g's probe).
    pub version: Option<String>,
    /// The module.
    pub module: Name,
    /// Its `regularInitAttr` entries.
    pub init_entries: usize,
    /// Whether its initializers ran in the probe.
    pub ran: bool,
    /// `(added, component, rest of the line)`: what the module's initializers changed.
    pub changes: Vec<(bool, String, String)>,
    /// The references of the toolchain the module's initializers wrote, with the probe's class
    /// (`data`: a registry the door tool's table shows to hold no function; `plant`: any other).
    pub written: Vec<(String, String)>,
    /// The references the probe could not read.
    pub unreadable: Vec<String>,
}

/// A deliberate defect of the derivation, for its planted-fault test only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeriveFault {
    /// No fault.
    #[default]
    None,
    /// FAULT: the `alias` lines of a record are not read (nor, in a record of step S4l's
    /// probe, the writes of the alias tables `…AliasesRef`), so a module whose initializer
    /// registers a parser alias is answered.
    AliasesIgnored,
    /// FAULT: a record whose only change is a linter added (`info_linters` of step S4g's probe,
    /// `wrote Lean.Elab.Command.lintersRef plant` of step S4l's) answers its module (the
    /// derivation of step S4g), although the linter is a function the initializer stores.
    LintersAccepted,
    /// FAULT: the `wrote … plant` lines are not read (step S4l), so a module whose initializer
    /// stores a function in a reference of the toolchain is answered.
    PlantsIgnored,
}

/// The record of one probe output, or why it is not one.
pub fn parse_probe(text: &str) -> Result<ProbeRecord, String> {
    let mut version = None;
    let mut written = Vec::new();
    let mut unreadable = Vec::new();
    let mut module = None;
    let mut init_entries = None;
    let mut ran = None;
    let mut changes = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix('+').or_else(|| line.strip_prefix('-')) {
            let (component, tail) = rest.split_once('\t').unwrap_or((rest, ""));
            changes.push((line.starts_with('+'), component.to_owned(), tail.to_owned()));
            continue;
        }
        let (key, value) = line
            .split_once('\t')
            .ok_or_else(|| format!("not a record line: {line:?}"))?;
        match key {
            "module" => {
                module = Some(Name::from_display(value).map_err(|e| format!("{value}: {e:?}"))?);
            }
            "init_entries" => {
                init_entries = Some(value.parse::<usize>().map_err(|e| format!("{e}"))?);
            }
            "ran" => ran = Some(value == "true"),
            "version" => version = Some(value.to_owned()),
            "wrote" => {
                let (reference, class) = value
                    .split_once('\t')
                    .ok_or_else(|| format!("not a record line: {line:?}"))?;
                written.push((reference.to_owned(), class.to_owned()));
            }
            "unreadable" => unreadable.push(value.to_owned()),
            // The count of references, the harness's own writes and the list of references
            // (`INITPROBE_LIST_REFS`): information only.
            "refs" | "noise" | "harness" | "ref" => {}
            _ => return Err(format!("unknown record line: {line:?}")),
        }
    }
    Ok(ProbeRecord {
        version,
        written,
        unreadable,
        module: module.ok_or("no module line")?,
        init_entries: init_entries.ok_or("no init_entries line")?,
        ran: ran.ok_or("no ran line")?,
        changes,
    })
}

/// The records of a directory of probe outputs (`<Module>.tsv`), by module.
pub fn read_probe_dir(dir: &Path) -> HashMap<Name, ProbeRecord> {
    let mut out = HashMap::new();
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("tsv") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let record = parse_probe(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        out.insert(record.module.clone(), record);
    }
    out
}

/// Whether the record says the module's initializers add nothing to the importer's parser state
/// beyond `summary_aliases` (the aliases its summary records). See the
/// [module documentation](self).
pub fn adds_nothing(record: &ProbeRecord, summary_aliases: &[Name], fault: DeriveFault) -> bool {
    record.ran
        && record.version.as_deref() == Some(PROBE_VERSION)
        && record.unreadable.is_empty()
        && record.written.iter().all(|(reference, class)| {
            class == "data"
                || fault == DeriveFault::PlantsIgnored
                || (fault == DeriveFault::LintersAccepted
                    && reference == "Lean.Elab.Command.lintersRef")
                || (fault == DeriveFault::AliasesIgnored && reference.ends_with("AliasesRef"))
        })
        && record
            .changes
            .iter()
            .all(|(added, component, rest)| match component.as_str() {
                // A linter added: a function the initializer stores, run after every command
                // (step S4h): the record does not answer for it.
                "info_linters" if fault == DeriveFault::LintersAccepted => true,
                "alias" if fault == DeriveFault::AliasesIgnored => true,
                "alias" => {
                    *added && Name::from_display(rest).is_ok_and(|a| summary_aliases.contains(&a))
                }
                _ => false,
            })
}

/// The answered modules among `summaries` (a file's import closure): those with a record that
/// [`adds_nothing`] accepts against the module's own summary.
pub fn answered<'s>(
    records: &HashMap<Name, ProbeRecord>,
    summaries: impl IntoIterator<Item = &'s ModuleSummary>,
    fault: DeriveFault,
) -> HashSet<Name> {
    summaries
        .into_iter()
        .filter(|s| s.user_code.as_ref().is_some_and(|i| !i.is_empty()))
        .filter_map(|s| {
            let record = records.get(&s.module)?;
            let aliases: Vec<Name> = s.aliases.iter().map(|a| a.record.alias.clone()).collect();
            adds_nothing(record, &aliases, fault).then(|| s.module.clone())
        })
        .collect()
}
