//! **The gates of task 2.2** (the context tracker and the mode-G driver), shared by
//! `tests/gold_context.rs` (the gates and the driver's planted faults) and
//! `tests/gold_faults.rs` (the tracker's planted faults, feature `instrument-faults`).
//!
//! [`write_causes`] writes the exception classes **before** the measurement, each decided by a
//! rule from data (never from the tracker's issues, `ns`, `open` or `effects`), and [`measure`]
//! drives every file once and measures:
//!
//! 1. **ns / open**: plain equality of gold's `ns` and `open` with the tracker's for every
//!    command; a class excuses only the field it explains;
//! 2. **effects** (not fed back): the parts of the state the tracker says changed equal gold's
//!    `effects` for every command gold elaborated;
//! 3. **choice order** and 4. **Verso**, as before the rework;
//! 5. **removal**: every command prepared a second time on a fork with the records from the
//!    command on removed — identical digest, no removed record read — plus the two-cut prefix
//!    re-drive as cross-check (from a clone of the file's state before its first command; the
//!    header state itself is proved by the header cache's own gate, I5);
//! 6. **derived start**: the start position the driver derives equals gold's `range[0]`;
//! 7. **comparison**: the stand-in through `CommandParser::parse_command` (every command not
//!    implemented) and the two self-tests (echo: every command identical; echo with one atom
//!    of every file's first command changed: exactly one difference per file);
//! 8. **activations**: imported and in-file scoped entries against the tracker's activations;
//!    in-file entries registered at their registering command, the command whose lines hold
//!    the record's position (W8 leftovers, L4), with every record registered and none named by
//!    gold before it;
//! 9. **open … in**: for every command with an open declaration (an `open` command or an
//!    inner `open … in`), the parse-time activations through
//!    `ParserEnv::activate_scoped` agree with the direct ones (namespaces and token tables).
//!    Both routes build the entries through the same builder and `env::activate`; the
//!    **independent reference** (W9 instrument, I1, [`super::reference::open_in_reference`])
//!    computes, without the builder, the scoped index or `activate`, the entries the
//!    activations add from the dump's raw scoped records (stored tokens, category,
//!    declaration, in Lean's activation order) and requires the direct route's added entries
//!    and both token tables to equal it;
//! 10. **snapshot against gold** (W8 leftovers, L1): the token table and the kind sets of the
//!     snapshot the parser receives equal gold's state for every command, and no token table is
//!     empty; every entry is filed with the information the compiler computes from its record,
//!     and filing, alias and activation failures are counted (pinned 0);
//! 11. **records** (W9 instrument, I3, [`super::reference::RecordCheck`]): every record the
//!     builder hands out (header, per command, on activation) and every alias, compared with
//!     Lean's stored record: tokens in order, first tokens, and the filing (Lean's
//!     `addLeadingParser` / `addTrailingParser` keys) where the state first files it.
//!
//! Every expectation has a name in [`super::report::check`]; a planted fault ([`fault`])
//! asserts exactly which of them it breaks.

use super::builder::InfoPlant;
use super::choice::{choices, index, is_antiquot, is_open_decl, join, predict, KindIndex};
use super::context::{
    classify, doc_comments, finish_from, prepare_planted, ContextData, DriverFault, DriverState,
    EchoParser, FileRecords, Outcome, StandIn, StateSource,
};
use super::dump::DumpRoot;
use super::reader::{corpus_files, GoldFile, SetCache};
use super::reference::{
    compare_open_in, imported_scoped, in_file_scoped, open_in_added, open_in_reference, token_set,
    RecordCheck,
};
pub use super::report::{report, Counts};
use super::scoped::{opened_namespaces, parse_time_opened_namespaces};
pub use super::side::GoldSide;
use super::source::{module_pos, ConstPlant, FileConsts};
use super::table::{write_list, Gate, Table};
use oxilean_syntax::api::CommandParser;
use oxilean_syntax::env::{
    activate, resolve_namespace, ActivationError, ContextTracker, EntrySpec, EntryTier,
    OrderedState, ParserBuilder, Placed, ScopedIndex, ScopedItem,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{EnvRef, OpenDecl, ParserModuleContext};
use oxilean_syntax::syntax::Syntax;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The output directory below `OXILEAN_SYNTAX_OUT`.
pub const OUT: &str = "w8d-context";

/// The exception classes: name, rule, the field it excuses.
pub const CLASSES: [(&str, &str, &str); 4] = [
    (
        "generated-namespace",
        "an `open` (any form, also of an `… in`) with an identifier none of whose candidates \
         (scope prefixes ++ id, simple open declarations ++ id) is a namespace before the command \
         (registered by no import and by no earlier tree) and one of whose candidates the \
         environment dump or the per-file dump lists for the file's own module: the command and \
         the rest of its scope (names of generated declarations, D10)",
        "the open-declaration entries the origin command added (gold's open list after it minus \
         before it), and the `open` effect of a command of the span whose change of gold's open \
         list consists of those entries only",
    ),
    (
        "module-outside-dump",
        "files that load a module (has_data) that is in neither environment of the grammar dump \
         (`core.modules.txt`, `mathlib.modules.txt`): every command",
        "every field",
    ),
    (
        "open-in-without-file-dump",
        "commands with an `open … in` (any level) in a file whose module is in neither \
         environment dump and that has no per-file dump, after an earlier command of the file \
         registered scoped or local syntax (the file's own scoped entries are unknown)",
        "the choice and activation checks of the command",
    ),
    (
        "import-failed",
        "files whose header failed (no state): every command; not driven",
        "the whole file (not driven)",
    ),
];

/// The pinned origins of the classes (R2): every origin command or file.
pub const PINNED_ORIGINS: [(&str, &[&str]); 4] = [
    (
        "generated-namespace",
        &["Mathlib/CategoryTheory/Limits/Shapes/Pullback/Cospan.lean\t20"],
    ),
    (
        "module-outside-dump",
        &[
            "importGraph/ImportGraphLake/CurrentModule.lean",
            "importGraph/ImportGraphLake/Workspace.lean",
        ],
    ),
    ("open-in-without-file-dump", &[]),
    (
        "import-failed",
        &[
            "Archive/Examples/IfNormalization/Result.lean",
            "Archive/Examples/IfNormalization/WithoutAesop.lean",
            "Archive/Examples/Kuratowski.lean",
            "Archive/MiuLanguage/DecisionNec.lean",
            "Archive/MiuLanguage/DecisionSuf.lean",
            "Cli/Cli.lean",
            "Cli/Cli/Extensions.lean",
            "importGraph/ImportGraph.lean",
            "importGraph/ImportGraphLake.lean",
            "importGraph/ImportGraphLake/WorkspaceSummary.lean",
            "proofwidgets/ProofWidgets.lean",
            "proofwidgets/ProofWidgets/Component/GraphDisplay.lean",
            "proofwidgets/ProofWidgets/Component/InteractiveSvg.lean",
            "proofwidgets/ProofWidgets/Demos/ExprPresentation.lean",
            "proofwidgets/ProofWidgets/Demos/Graph/Basic.lean",
            "proofwidgets/ProofWidgets/Demos/Graph/ExprGraph.lean",
            "proofwidgets/ProofWidgets/Demos/Graph/Graphviz.lean",
            "proofwidgets/ProofWidgets/Demos/Graph/MVarGraph.lean",
            "proofwidgets/ProofWidgets/Demos/InteractiveSvg.lean",
            "proofwidgets/ProofWidgets/Demos/Maximizable.lean",
            "proofwidgets/ProofWidgets/Demos/Plot.lean",
            "proofwidgets/ProofWidgets/Demos/RbTree.lean",
            "proofwidgets/ProofWidgets/Demos/RefreshComponent.lean",
            "proofwidgets/ProofWidgets/Demos/Svg.lean",
        ],
    ),
];

/// The pinned class sizes (lines of each cause list).
pub const PINNED_SIZES: [(&str, u64); 4] = [
    ("generated-namespace", 62),
    ("module-outside-dump", 2),
    ("open-in-without-file-dump", 0),
    ("import-failed", 24),
];

/// The setup of a pass; a missing variable fails the gate (R14).
pub struct Setup {
    /// `OXILEAN_GOLD_ROOT`.
    pub gold_root: PathBuf,
    /// `OXILEAN_GRAMMAR_ROOT`.
    pub dump: DumpRoot,
    /// Namespaces, declarations, module graph, sources.
    pub data: ContextData,
    /// The output directory.
    pub out: PathBuf,
}

/// Reads the variables of the context gates; panics when one is missing.
pub fn setup() -> Setup {
    let gold_root = super::gold_root();
    let dump = DumpRoot::from_env();
    assert!(
        dump.format >= 2,
        "the context gates need a format-2 dump (OXILEAN_GRAMMAR_ROOT)"
    );
    let data = ContextData::load(&dump);
    Setup {
        gold_root,
        dump,
        data,
        out: super::out_dir(OUT),
    }
}

/// The tracker's planted fault (the feature `instrument-faults` only).
#[cfg(feature = "instrument-faults")]
pub type TrackerPlant = oxilean_syntax::env::TrackerFault;
/// Without the feature there is no tracker fault.
#[cfg(not(feature = "instrument-faults"))]
pub type TrackerPlant = std::convert::Infallible;

/// The ordered state's planted fault (the feature `instrument-faults` only).
#[cfg(feature = "instrument-faults")]
pub type StatePlant = oxilean_syntax::env::StateFault;
/// Without the feature there is no state fault.
#[cfg(not(feature = "instrument-faults"))]
pub type StatePlant = std::convert::Infallible;

/// The planted faults of one pass.
#[derive(Clone, Copy, Debug)]
pub struct Plant {
    /// A defect of the driver.
    pub driver: DriverFault,
    /// A defect of the tracker.
    pub tracker: Option<TrackerPlant>,
    /// FAULT: one command more in a cause list than its rule gives.
    pub inflate_class: bool,
    /// A defect of the parsers' information (L1).
    pub info: InfoPlant,
    /// A defect of the constant table (L3).
    pub consts: ConstPlant,
    /// FAULT (I1): one entry an `open … in` activation would add is dropped from the scoped
    /// index of one command's snapshot (both routes of the check see the same index).
    pub drop_activated: bool,
    /// A defect of the ordered state (I2), set after the header state is built.
    pub state: Option<StatePlant>,
}

impl Plant {
    /// No fault.
    pub const NONE: Plant = Plant {
        driver: DriverFault::None,
        tracker: None,
        inflate_class: false,
        info: InfoPlant::None,
        consts: ConstPlant::None,
        drop_activated: false,
        state: None,
    };
}

/// The driver state at the start of a file: the tracker, the header state (with the file's
/// parsers and constants), the start position. Shared by every pass over the driver.
pub fn driver_state<'d>(
    data: &ContextData,
    dump: &'d DumpRoot,
    records: &FileRecords,
    order: &oxilean_syntax::module::ModuleOrder,
    sets: &mut SetCache,
    plant: &Plant,
) -> DriverState<'d> {
    let tracker = tracker_with(data, records, order, plant);
    let consts = FileConsts::of_file(dump, &data.consts, &records.key, &records.header, order);
    let source = StateSource::new(
        dump,
        &records.key,
        &records.header,
        order.clone(),
        consts,
        plant.consts,
        plant.info,
        sets,
    );
    #[allow(unused_mut)]
    let mut st = DriverState::new(tracker, source, &records.header);
    #[cfg(feature = "instrument-faults")]
    if let Some(f) = plant.state {
        st.source.state = std::mem::take(&mut st.source.state).with_fault(f);
    }
    st
}

/// The tracker of a file with the planted fault.
pub fn tracker_with(
    data: &ContextData,
    records: &FileRecords,
    order: &oxilean_syntax::module::ModuleOrder,
    plant: &Plant,
) -> ContextTracker {
    #[allow(unused_mut)]
    let mut tracker = data.tracker(&records.key, &records.header, order);
    #[cfg(feature = "instrument-faults")]
    if let Some(f) = plant.tracker {
        tracker = tracker.with_fault(f);
    }
    #[cfg(not(feature = "instrument-faults"))]
    let _ = plant;
    tracker
}

/// The namespaces `id` could denote in Lean, whatever is registered: the scope candidates and
/// those through the simple open declarations.
pub fn candidates(curr: &Name, open: &[OpenDecl], id: &Name) -> Vec<Name> {
    let mut out = Vec::new();
    let mut scope = curr.clone();
    loop {
        out.push(scope.append(id));
        if scope.is_anonymous() {
            break;
        }
        scope = scope.get_prefix();
    }
    for d in open {
        if let OpenDecl::Simple { ns, .. } = d {
            out.push(ns.append(id));
        }
    }
    out
}

/// The kinds of the syntax-defining commands that can register scoped or local syntax.
const SYNTAX_COMMANDS: [&str; 7] = [
    "Lean.Parser.Command.notation",
    "Lean.Parser.Command.mixfix",
    "Lean.Parser.Command.syntax",
    "Lean.Parser.Command.macro",
    "Lean.Parser.Command.elab",
    "Lean.Parser.Command.binderPredicate",
    "Mathlib.Notation3.notation3",
];

/// Whether a command tree registers scoped or local syntax: a syntax-defining command (at any
/// depth below `in` and `mutual`) whose attribute kind is `scoped` or `local`, or Mathlib's
/// `scoped[NS]`.
fn registers_scoped_syntax(stx: &Syntax) -> bool {
    let Syntax::Node(n) = stx else { return false };
    let kind = n.kind.to_string();
    if kind == "Mathlib.Tactic.scopedNS" {
        return true;
    }
    if SYNTAX_COMMANDS.contains(&kind.as_str()) {
        return n.args.iter().any(|a| {
            a.get_kind().to_string() == "Lean.Parser.Term.attrKind"
                && !a.get_arg(0).get_args().is_empty()
        });
    }
    n.args.iter().any(registers_scoped_syntax)
}

/// The namespaces of the file's own per-file dump.
fn file_dump_namespaces(s: &Setup, key: &str) -> HashSet<Name> {
    let mut out: HashSet<Name> = HashSet::new();
    if let Ok(text) = std::fs::read_to_string(s.dump.local_path(key)) {
        out.extend(super::context::file_dump_namespaces(&text));
    }
    out.remove(&Name::anonymous());
    out
}

/// Writes the cause lists (`cause-<class>.list`) and the origin lists
/// (`origin-<class>.list`): every rule decided from data before the measurement.
pub fn write_causes(s: &Setup) -> Gate {
    let started = Instant::now();
    let mut lists: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    let mut origins: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    for (name, _, _) in CLASSES {
        lists.insert(name, BTreeSet::new());
        origins.insert(name, BTreeSet::new());
    }
    let (mut files, mut commands) = (0u64, 0u64);
    for path in corpus_files(&s.gold_root) {
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        let key = records.key.clone();
        files += 1;
        let mut add = |class: &'static str, entry: String, origin: bool| {
            if origin {
                origins
                    .get_mut(class)
                    .expect("a class")
                    .insert(entry.clone());
            }
            lists.get_mut(class).expect("a class").insert(entry);
        };
        if records.header.import_failed {
            add("import-failed", key.clone(), true);
            continue;
        }
        let order = s.data.order(&records.header);
        if order.with_data().any(|m| {
            !s.dump.core_modules.contains_key(&m.module)
                && !s.dump.mathlib_modules.contains_key(&m.module)
        }) {
            add("module-outside-dump", key.clone(), true);
        }
        let module =
            Name::from_display(&records.header.module).unwrap_or_else(|_| Name::anonymous());
        let in_env_dump = s.dump.core_modules.contains_key(&module)
            || s.dump.mathlib_modules.contains_key(&module);
        let has_file_dump = s.dump.local_path(&key).exists();
        let file_ns = file_dump_namespaces(s, &key);
        let is_own = |n: &Name| {
            !n.is_anonymous()
                && (file_ns.contains(n) || s.data.namespaces.registered_by(n).any(|m| *m == module))
        };
        // The trees, read one after the other; the tracker gives the namespaces before each
        // command (registered by imports and earlier trees), never an issue.
        let mut tracker = s.data.tracker(&key, &records.header, &order);
        struct Seen {
            i: usize,
            generated: bool,
            open_in: bool,
            depth_before: usize,
        }
        let mut seen: Vec<Seen> = Vec::new();
        let mut scoped_registered = false;
        for k in 0..records.len() {
            let o = records.oracle(k);
            let tree = super::context::read_tree_text(&key, k, &o.tree);
            let mut ids = Vec::new();
            opened_namespaces(&tree, &mut ids);
            let open_in = !ids.is_empty() && o.kind != "Lean.Parser.Command.open";
            // An identifier none of whose candidates is a namespace yet, one of which the file's
            // own module registers: a namespace of generated declarations.
            // The identifiers of one `open` are resolved one after the other, each with the
            // namespaces the ones before it opened (`elabOpenDecl`).
            let mut opens: Vec<OpenDecl> = tracker.open_decls().to_vec();
            let mut generated = false;
            for id in &ids {
                let cands = candidates(tracker.curr_namespace(), &opens, id);
                let found: Vec<Name> = cands
                    .iter()
                    .filter(|n| tracker.is_namespace(n))
                    .cloned()
                    .collect();
                generated |= found.is_empty() && cands.iter().any(is_own);
                opens.extend(found.into_iter().map(|ns| OpenDecl::Simple {
                    ns,
                    except: Vec::new(),
                }));
            }
            seen.push(Seen {
                i: k,
                generated,
                open_in,
                depth_before: tracker.depth(),
            });
            if open_in && !in_env_dump && !has_file_dump && scoped_registered {
                add("open-in-without-file-dump", format!("{key}\t{k}"), true);
            }
            scoped_registered |= registers_scoped_syntax(&tree);
            tracker.elaborate(&tree);
        }
        commands += seen.len() as u64;
        // Spans: the origin and the rest of the scope it ends in (an `open … in` ends with its
        // command).
        let mut span: Option<usize> = None;
        for (k, c) in seen.iter().enumerate() {
            if let Some(depth) = span {
                if c.depth_before >= depth {
                    add("generated-namespace", format!("{key}\t{}", c.i), false);
                } else {
                    span = None;
                }
            }
            if c.generated {
                add("generated-namespace", format!("{key}\t{}", c.i), true);
                if !c.open_in {
                    let depth_after = seen.get(k + 1).map_or(usize::MAX, |n| n.depth_before);
                    span = Some(depth_after.max(1));
                }
            }
        }
    }
    let mut gate = Gate::start(&s.out, "context-causes");
    gate.pin("files", 9_332, files);
    gate.pin("commands", 443_238, commands);
    for (name, rule, excuses) in CLASSES {
        let entries: Vec<String> = lists[name].iter().cloned().collect();
        let path = write_list(&s.out, &format!("cause-{name}"), &entries);
        gate.exceptions(&path, entries.len(), &format!("{rule}; excuses: {excuses}"));
        let (cause_pin, origin_pin) = cause_pins(name);
        gate.pin(&format!("cause {name}"), cause_pin, entries.len() as u64);
        let o: Vec<String> = origins[name].iter().cloned().collect();
        write_list(&s.out, &format!("origin-{name}"), &o);
        gate.pin(&format!("origins {name}"), origin_pin, o.len() as u64);
    }
    let origin_lists: BTreeMap<&'static str, Vec<String>> = origins
        .iter()
        .map(|(k, v)| (*k, v.iter().cloned().collect()))
        .collect();
    let sizes: BTreeMap<&'static str, u64> =
        lists.iter().map(|(k, v)| (*k, v.len() as u64)).collect();
    pin_classes(&mut gate, &origin_lists, &sizes);
    gate.report("milliseconds", started.elapsed().as_millis() as u64);
    gate
}

/// The pinned origins and sizes of the classes, checked.
pub fn pin_classes(
    gate: &mut Gate,
    origins: &BTreeMap<&'static str, Vec<String>>,
    sizes: &BTreeMap<&'static str, u64>,
) {
    for (class, expected) in PINNED_ORIGINS {
        let measured: Vec<String> = origins.get(class).cloned().unwrap_or_default();
        let same = measured.iter().map(String::as_str).collect::<Vec<_>>() == expected;
        if !same {
            gate.sample(format!(
                "class {class}: origins {measured:?}, pinned {expected:?}"
            ));
        }
        gate.expect(
            &format!("class {class}: origins equal to the pinned list"),
            1,
            u64::from(same),
        );
    }
    for (class, size) in PINNED_SIZES {
        gate.expect(
            &format!("class {class}: size"),
            size,
            sizes.get(class).copied().unwrap_or(0),
        );
    }
}

/// The classes read back: per command and per file.
#[derive(Default)]
pub struct Causes {
    commands: HashMap<(String, usize), Vec<&'static str>>,
    files: HashMap<String, Vec<&'static str>>,
    /// Lines per class.
    pub counts: BTreeMap<&'static str, u64>,
    /// The origins per class.
    pub origins: BTreeMap<&'static str, Vec<String>>,
}

impl Causes {
    /// The classes of command `i` of `key`.
    pub fn classes(&self, key: &str, i: usize) -> Vec<&'static str> {
        let mut out = self.files.get(key).cloned().unwrap_or_default();
        if let Some(c) = self.commands.get(&(key.to_owned(), i)) {
            out.extend(c.iter().copied());
        }
        out
    }

    /// Reads the lists `write_causes` wrote; `inflate` adds one command to the first class (a
    /// planted fault).
    pub fn read(dir: &Path, inflate: bool) -> Causes {
        let mut causes = Causes::default();
        for (name, _, _) in CLASSES {
            let path = dir.join(format!("cause-{name}.list"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e} (run context_causes first)", path.display()));
            let mut lines: Vec<String> = text
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            if inflate && name == CLASSES[0].0 {
                lines.push("Mathlib/Logic/Basic.lean\t0".to_owned());
            }
            for line in &lines {
                match line.split_once('\t') {
                    Some((k, i)) => causes
                        .commands
                        .entry((k.to_owned(), i.parse().expect("a command number")))
                        .or_default()
                        .push(name),
                    None => causes.files.entry(line.clone()).or_default().push(name),
                }
            }
            causes.counts.insert(name, lines.len() as u64);
            let path = dir.join(format!("origin-{name}.list"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e} (run context_causes first)", path.display()));
            causes.origins.insert(
                name,
                text.lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect(),
            );
        }
        causes
    }
}

/// The parts of the state gold's `effects` names, without `parser`.
fn gold_effects(effects: &[String]) -> [bool; 4] {
    let has = |x: &str| effects.iter().any(|e| e == x);
    [
        has("namespace"),
        has("open"),
        has("options"),
        has("scope-depth"),
    ]
}

/// One file's row.
#[derive(Default)]
struct FileRow {
    ns_open_equal: u64,
    ns_open_different: u64,
    ns_open_excepted: u64,
    effects_different: u64,
    verso_different: u64,
    choice_different: u64,
    removal_different: u64,
}

const SCOPE_KINDS: [&str; 6] = [
    "Lean.Parser.Command.namespace",
    "Lean.Parser.Command.section",
    "Lean.Parser.Command.end",
    "Lean.Parser.Command.open",
    "Lean.Parser.Command.set_option",
    "Lean.Parser.Command.in",
];

fn hash_of(key: &str, salt: u64) -> u64 {
    let mut h = DefaultHasher::new();
    (key, salt).hash(&mut h);
    h.finish()
}

fn chain_next(prev: u64, digest: u64) -> u64 {
    let mut h = DefaultHasher::new();
    (prev, digest).hash(&mut h);
    h.finish()
}

/// The prefix re-drive of the cross-check: the file driven from the start with every record
/// from `k` on removed; the digest chain up to `k`. It starts from a clone of the file's state
/// before its first command (`initial`, which reads the header and the file's dumps only, never
/// a record; I5: the header state is not rebuilt for each cut, the proof gate of the header
/// cache compares served and scratch states).
fn prefix_chain(
    s: &Setup,
    records: &FileRecords,
    initial: &DriverState<'_>,
    plant: &Plant,
    k: usize,
) -> Vec<u64> {
    let mut st = initial.clone();
    let input = s.data.input(&records.key);
    let view = records.cut(k);
    let mut chain = Vec::new();
    let mut prev = 0u64;
    for j in 0..=k.min(records.len().saturating_sub(1)) {
        let p = prepare_planted(&mut st, &view, j, &input, plant.driver);
        prev = chain_next(prev, p.digest());
        chain.push(prev);
        finish_from(&mut st, &view, p);
    }
    chain
}

/// What the `open … in` check of one command saw.
pub struct OpenInSeen {
    /// The namespaces resolved, in order.
    pub resolved: Vec<Name>,
    /// Whether the two routes agree (namespaces and token tables).
    pub agree: bool,
    /// The state of the direct route after the activations.
    pub direct: OrderedState,
    /// The token table through `ParserEnv::activate_scoped`.
    pub through_tokens: BTreeSet<String>,
}

/// The namespaces the open declarations of `tree` activate at parse time, resolved in the
/// command's context (`openSimple` and `openScoped` only).
fn parse_time_resolved(tree: &Syntax, context: &ParserModuleContext) -> Vec<Name> {
    let (env, ns, open_decls) = (&context.env, &context.curr_namespace, &context.open_decls);
    let mut ids = Vec::new();
    parse_time_opened_namespaces(tree, &mut ids);
    ids.iter()
        .flat_map(|id| resolve_namespace(&|x| env.is_namespace(x), ns, open_decls, id))
        .collect()
}

/// The open-in activation check of one command (R10 (2)): the inner open declarations
/// resolved in the command's context, activated one after the other directly on the state and
/// through `ParserEnv::activate_scoped` of the snapshot; namespaces and token tables compared.
fn open_in_check(
    tree: &Syntax,
    context: &ParserModuleContext,
    state: &OrderedState,
    active: &[Name],
    scoped: &ScopedIndex,
    builder: &dyn ParserBuilder,
    failures: &mut u64,
) -> Option<OpenInSeen> {
    if !contains_open_decl(tree) {
        return None;
    }
    // Only `openSimple` and `openScoped` activate at parse time; the other forms activate
    // nothing, and the comparison then holds the snapshot's own tables. (An `open` command
    // itself is compared too: its namespaces through both paths.)
    let resolved = parse_time_resolved(tree, context);
    let mut st = state.clone();
    st.set_active_scopes(active.iter().cloned().collect());
    let mut chain: EnvRef = context.env.clone();
    let mut seq = 0u32;
    let mut agree = true;
    for ns in &resolved {
        let tier = |p: &Placed| EntryTier::OpenIn {
            seq,
            module: p.module,
            index: p.index,
        };
        let build = |spec: &EntrySpec| builder.entry_parser(spec);
        let direct = match activate(&mut st, scoped, ns, &build, &tier) {
            Ok(Some(_)) => !scoped.entries(ns).is_empty(),
            Ok(None) => false,
            Err(ActivationError::Parser(_)) => {
                *failures += 1;
                false
            }
            Err(e) => panic!("open … in: activation of {ns}: {e:?}"),
        };
        let through = chain.activate_scoped(ns);
        agree &= direct == through.is_some();
        if let Some(next) = through {
            chain = next;
            seq += 1;
        }
    }
    let through_tokens = token_set(&chain.token_table());
    agree &= through_tokens == token_set(&st.token_table());
    Some(OpenInSeen {
        resolved,
        agree,
        direct: st,
        through_tokens,
    })
}

/// The planted fault of the `open … in` reference: the scoped index without the first parser
/// entry that activating `resolved` (in order, over `state` with `active` activated) would add;
/// `None` when the activations add nothing.
fn index_without_first_added(
    scoped: &ScopedIndex,
    state: &OrderedState,
    active: &[Name],
    resolved: &[Name],
) -> Option<ScopedIndex> {
    let victim = resolved
        .iter()
        .filter(|ns| !active.contains(ns))
        .find_map(|ns| {
            scoped
                .entries(ns)
                .iter()
                .position(|p| {
                    matches!(&p.item, ScopedItem::Parser(spec)
                    if !state.contains(&spec.cat, &spec.decl))
                })
                .map(|i| (ns.clone(), i))
        })?;
    let mut out = ScopedIndex::new();
    for ns in scoped.namespaces() {
        for (i, p) in scoped.entries(ns).iter().enumerate() {
            if *ns == victim.0 && i == victim.1 {
                continue;
            }
            out.add_in_file(ns.clone(), p.clone());
        }
    }
    Some(out)
}

/// Whether a tree holds an open declaration (any of the five forms).
fn contains_open_decl(stx: &Syntax) -> bool {
    is_open_decl(stx) || matches!(stx, Syntax::Node(n) if n.args.iter().any(contains_open_decl))
}

/// One pass over the gold dump with the planted faults given; `prefix_cuts` adds the two-cut
/// prefix re-drive.
pub fn measure(s: &Setup, name: &str, plant: Plant, prefix_cuts: bool) -> (Gate, Counts) {
    measure_with(s, name, plant, prefix_cuts, None)
}

/// [`measure`] with the engine's run hooked in (phase 3b, [`super::engine`]): every command is
/// also parsed by the engine from the snapshot of step 7, and every header.
pub fn measure_with(
    s: &Setup,
    name: &str,
    plant: Plant,
    prefix_cuts: bool,
    mut engine: Option<&mut super::engine::EngineRun>,
) -> (Gate, Counts) {
    let causes = Causes::read(&s.out, plant.inflate_class);
    let started = Instant::now();
    let mut gate = Gate::start(&s.out, name);
    for (class, rule, excuses) in CLASSES {
        let path = s.out.join(format!("cause-{class}.list"));
        gate.exceptions(
            &path,
            usize::try_from(causes.counts.get(class).copied().unwrap_or(0)).unwrap_or(usize::MAX),
            &format!("{rule}; excuses: {excuses}"),
        );
    }
    let mut rows = Table::create(
        &s.out,
        &format!("{name}-files"),
        &[
            "file",
            "mode",
            "commands",
            "ns_open_equal",
            "ns_open_different",
            "ns_open_excepted",
            "effects_different",
            "verso_different",
            "choice_different",
            "removal_different",
            "prefix",
            "ms",
        ],
    );
    let mut diffs = Table::create(
        &s.out,
        &format!("{name}-differences"),
        &["file", "i", "what", "classes", "gold", "tracker"],
    );
    let mut per_command = Table::create(
        &s.out,
        &format!("{name}-commands"),
        &[
            "file",
            "i",
            "stand-in",
            "echo",
            "echo-one-atom",
            "removal",
            "start",
        ],
    );
    let mut env_index = KindIndex::new();
    index(&s.dump.core.parsers, false, &mut env_index);
    index(&s.dump.mathlib.parsers, false, &mut env_index);
    let mut sets = SetCache::new(&s.gold_root, 16);
    let mut n = Counts::default();
    let mut records_check = RecordCheck::new(&s.dump);
    let mut drop_done = false;
    for path in corpus_files(&s.gold_root) {
        let file_started = Instant::now();
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        if records.header.import_failed {
            continue;
        }
        let key = records.key.clone();
        n.files += 1;
        if !records.is_empty() {
            n.files_with_commands += 1;
        }
        let order = s.data.order(&records.header);
        let header_started = Instant::now();
        let mut st = driver_state(&s.data, &s.dump, &records, &order, &mut sets, &plant);
        let driver_micros = u64::try_from(header_started.elapsed().as_micros()).unwrap_or(u64::MAX);
        n.header_micros += driver_micros;
        let initial = if prefix_cuts { Some(st.clone()) } else { None };
        let mut kinds = env_index.clone();
        if let Some(local) = &st.source.fd.borrow().local {
            index(&local.parsers, true, &mut kinds);
        }
        n.alias_failures += st.source.builder.alias_failures.len() as u64;
        // I3: the records of the header's entries and the aliases of the file's environment.
        let main_module =
            Name::from_display(&records.header.module).unwrap_or_else(|_| Name::anonymous());
        check_records(&mut records_check, s, &mut st.source, &key, &mut gate);
        records_check.aliases(&st.source.builder, &key, &mut gate);
        let lines: Vec<(usize, usize)> = (0..records.len())
            .map(|j| (records.oracle(j).line, records.oracle(j).end_line))
            .collect();
        let own_scoped: Vec<&super::dump::RawParser> = s
            .dump
            .core
            .parsers
            .iter()
            .chain(s.dump.mathlib.parsers.iter())
            .filter(|r| r.scope == "scoped" && r.reg_module == main_module)
            .collect();
        let mut reference_scoped = None;
        let mut gold_side = GoldSide::new(&records, &mut sets);
        let input = s.data.input(&key);
        if let Some(run) = engine.as_deref_mut() {
            let msgs: Vec<&str> = records
                .header
                .header_errors
                .iter()
                .filter(|e| e.phase == "parse")
                .map(|e| e.msg.as_str())
                .collect();
            run.header(
                &key,
                &input,
                &records.header.header_tree,
                &msgs,
                driver_micros,
            );
        }
        let echo = EchoParser::load(&s.gold_root, &path, false);
        let echo_one = EchoParser::load(&s.gold_root, &path, true);
        let parsers: [(&'static str, &dyn CommandParser); 3] = [
            ("stand-in", &StandIn),
            ("echo", &echo),
            ("echo-one-atom", &echo_one),
        ];
        let view = records.view();
        let mut row = FileRow::default();
        let mut chain = Vec::new();
        let mut prev = 0u64;
        let mut scope_cmds = Vec::new();
        let mut one_atom_differences = 0u64;
        for k in 0..records.len() {
            // 5. removal: the fork, prepared with the records from k on removed.
            let mut fork = st.clone();
            let cut = records.cut(k);
            let fork_started = Instant::now();
            let fork_digest = prepare_planted(&mut fork, &cut, k, &input, plant.driver).digest();
            let fork_micros = u64::try_from(fork_started.elapsed().as_micros()).unwrap_or(u64::MAX);
            let future = cut.future_reads();
            drop(fork);
            let prepare_started = Instant::now();
            let p = prepare_planted(&mut st, &view, k, &input, plant.driver);
            let prepare_micros =
                u64::try_from(prepare_started.elapsed().as_micros()).unwrap_or(u64::MAX);
            if let Some(run) = engine.as_deref_mut() {
                run.fork(fork_micros);
            }
            // I3: the records command k's entries were filed with, where the state files them.
            check_records(&mut records_check, s, &mut st.source, &key, &mut gate);
            let digest = p.digest();
            // L1 (a), (b): what the parser receives against gold's state before command k.
            gold_side.step(view.pre(k));
            gold_side.compare(&p.context.env, &mut n, &mut gate, &key, k);
            let removal_same = digest == fork_digest && future == 0;
            n.removal_checks += 1;
            n.removal_future_reads += future;
            if removal_same {
                n.removal_identical += 1;
            } else {
                row.removal_different += 1;
                gate.sample(format!("{key} cmd {k}: removal changed the preparation ({future} removed records read)"));
            }
            prev = chain_next(prev, digest);
            chain.push(prev);
            let o = records.oracle(k);
            if SCOPE_KINDS.contains(&o.kind.as_str()) {
                scope_cmds.push(k);
            }
            n.commands += 1;
            let classes = causes.classes(&key, k);
            // 6. derived start.
            let start_equal = p.state.pos.byte_idx() == o.range[0];
            if start_equal {
                n.start_derived_equal += 1;
            } else {
                gate.sample(format!(
                    "{key} cmd {k}: derived start {} ≠ range[0] {}",
                    p.state.pos.byte_idx(),
                    o.range[0]
                ));
            }
            // 7. comparison through the engine's interface.
            let mut cells = vec![key.clone(), k.to_string()];
            for (pname, parser) in &parsers {
                let out = parser.parse_command(&input, &p.context, &p.state);
                let outcome = classify(&out, &p.state, o);
                *n.outcomes.entry((pname, outcome)).or_default() += 1;
                if *pname == "echo-one-atom" && outcome != Outcome::Identical {
                    one_atom_differences += 1;
                }
                cells.push(outcome.name().to_owned());
            }
            if let Some(run) = engine.as_deref_mut() {
                run.command(&key, k, &input, &p.context, &p.state, o, prepare_micros);
            }
            cells.push(if removal_same { "same" } else { "DIFFERENT" }.to_owned());
            cells.push(if start_equal { "equal" } else { "DIFFERENT" }.to_owned());
            per_command.row(&cells);
            // 8. activations.
            let a = st.source.last_check;
            let act_excused = classes.contains(&"open-in-without-file-dump")
                || classes.contains(&"module-outside-dump");
            n.activations_checked += a.checked;
            n.activations_in_file_checked += a.in_file_checked;
            n.active_at_registration += a.active_at_registration;
            n.named_before_registration += a.named_before_registration;
            if a.named_before_registration > 0 {
                gate.sample(format!(
                    "{key} cmd {k}: in-file scoped entries named before their registering command"
                ));
            }
            if a.missed + a.wrong > 0 {
                if act_excused {
                    n.activations_excepted += 1;
                } else {
                    n.activations_missed += a.missed;
                    n.activations_wrong += a.wrong;
                    gate.sample(format!("{key} cmd {k}: activations {a:?}"));
                }
                diffs.row(&[
                    key.clone(),
                    k.to_string(),
                    "activation".to_owned(),
                    classes.join(","),
                    String::new(),
                    format!("{a:?}"),
                ]);
            }
            let context_k = p.context.clone();
            let ns = p.context.curr_namespace.clone();
            let open_decls = p.context.open_decls.clone();
            let env = p.context.env.clone();
            let options = p.context.options.clone();
            let active = p.active.clone();
            let ours_open = p.open.clone();
            let state_k = st.source.state.clone();
            let scoped_k = st.source.scoped.clone();
            let builder_k = st.source.builder.clone();
            let effects_started = Instant::now();
            let (tree, effects) = finish_from(&mut st, &view, p);
            if let Some(run) = engine.as_deref_mut() {
                run.finish_command(
                    u64::try_from(effects_started.elapsed().as_micros()).unwrap_or(u64::MAX),
                );
            }
            // 1. ns / open. Gold writes the root namespace as "".
            let ours_ns = if ns.is_anonymous() {
                String::new()
            } else {
                ns.to_string()
            };
            let generated_mask: Option<Vec<String>> = classes
                .contains(&"generated-namespace")
                .then(|| origin_added(&records, &causes, &key, k));
            let everything = classes.contains(&"module-outside-dump");
            let equal = o.ns == ours_ns && o.open == ours_open;
            if equal {
                n.ns_open_equal += 1;
                row.ns_open_equal += 1;
            } else {
                let masked_equal = generated_mask.as_ref().is_some_and(|added| {
                    let gold: Vec<&String> = o.open.iter().filter(|e| !added.contains(e)).collect();
                    o.ns == ours_ns && gold == ours_open.iter().collect::<Vec<_>>()
                });
                if everything || masked_equal {
                    let class = if everything {
                        "module-outside-dump"
                    } else {
                        "generated-namespace"
                    };
                    *n.ns_open_excepted.entry(class).or_default() += 1;
                    row.ns_open_excepted += 1;
                } else {
                    n.ns_open_different += 1;
                    row.ns_open_different += 1;
                    gate.sample(format!(
                        "{key} cmd {k}: gold {} {:?}, tracker {ours_ns} {ours_open:?}",
                        o.ns, o.open
                    ));
                }
                diffs.row(&[
                    key.clone(),
                    k.to_string(),
                    "ns/open".to_owned(),
                    classes.join(","),
                    format!("{} {:?}", o.ns, o.open),
                    format!("{ours_ns} {ours_open:?}"),
                ]);
            }
            // 2. effects.
            let fx = &effects.changed;
            let ours = [fx.namespace, fx.open, fx.options, fx.scope_depth];
            if o.elab {
                let theirs = gold_effects(&o.effects);
                if theirs == ours {
                    n.effects_equal += 1;
                } else {
                    // In a generated-namespace span only the `open` effect is excused, and only
                    // when gold's change of the open list consists of the masked entries.
                    let only_open =
                        theirs[0] == ours[0] && theirs[2] == ours[2] && theirs[3] == ours[3];
                    // (The last command has no record after it: there the change is the end
                    // of the scope that holds the masked entries.)
                    let masked_change = generated_mask.as_ref().is_some_and(|added| {
                        let keep = |l: &[String]| -> Vec<String> {
                            l.iter().filter(|e| !added.contains(e)).cloned().collect()
                        };
                        if k + 1 < records.len() {
                            keep(&o.open) == keep(&records.oracle(k + 1).open)
                        } else {
                            theirs[3] && o.open.iter().any(|e| added.contains(e))
                        }
                    });
                    if everything || (only_open && !ours[1] && masked_change) {
                        n.effects_excepted += 1;
                    } else {
                        n.effects_different += 1;
                        row.effects_different += 1;
                        gate.sample(format!(
                            "{key} cmd {k}: effects gold {theirs:?} tracker {ours:?} {:?}",
                            effects.issues
                        ));
                    }
                    diffs.row(&[
                        key.clone(),
                        k.to_string(),
                        "effects [ns, open, options, depth]".to_owned(),
                        classes.join(","),
                        format!("{theirs:?}"),
                        format!("{ours:?} {:?}", effects.issues),
                    ]);
                }
            } else if ours.iter().any(|x| *x) {
                n.unelaborated_with_change += 1;
            }
            // 4. Verso.
            let mut docs = Vec::new();
            doc_comments(&tree, &options, &Name::anonymous(), &mut docs);
            for d in docs {
                let e = n.verso.entry(d.what.to_owned()).or_default();
                if d.predicted == d.actual {
                    e.0 += 1;
                } else {
                    e.1 += 1;
                    row.verso_different += 1;
                    diffs.row(&[
                        key.clone(),
                        k.to_string(),
                        format!("verso {}", d.what),
                        classes.join(","),
                        d.actual.to_string(),
                        d.predicted.to_string(),
                    ]);
                }
            }
            // 9. open … in, every command with an open declaration (planted: one entry an
            // activation would add dropped from this command's index, once in the pass).
            let (mut context_open, mut scoped_open) = (context_k.clone(), scoped_k.clone());
            if plant.drop_activated && !drop_done && contains_open_decl(&tree) {
                let resolved = parse_time_resolved(&tree, &context_k);
                if let Some(index) =
                    index_without_first_added(&scoped_k, &state_k, &active, &resolved)
                {
                    let index = std::sync::Arc::new(index);
                    context_open.env =
                        st.source
                            .snapshot_with_scoped(&st.tracker, &active, index.clone());
                    scoped_open = index;
                    drop_done = true;
                }
            }
            if let Some(seen) = open_in_check(
                &tree,
                &context_open,
                &state_k,
                &active,
                &scoped_open,
                &*builder_k,
                &mut n.activation_failures,
            ) {
                let (count, agree) = (seen.resolved.len() as u64, seen.agree);
                // I1: the reference from the dump's raw scoped records.
                let (imported, in_file) = reference_scoped.get_or_insert_with(|| {
                    let fd = st.source.fd.borrow();
                    let in_file = in_file_scoped(fd.local.as_ref(), &own_scoped, &key, &lines)
                        .into_iter()
                        .map(|(ns, l)| {
                            let l: Vec<(usize, super::dump::RawParser)> =
                                l.into_iter().map(|(j, r)| (j, r.clone())).collect();
                            (ns, l)
                        })
                        .collect::<HashMap<_, _>>();
                    (imported_scoped(&s.dump, &order, &main_module), in_file)
                });
                let in_file_refs: HashMap<Name, Vec<(usize, &super::dump::RawParser)>> = in_file
                    .iter()
                    .map(|(ns, l)| (ns.clone(), l.iter().map(|(j, r)| (*j, r)).collect()))
                    .collect();
                let mut before = state_k.clone();
                before.set_active_scopes(active.iter().cloned().collect());
                let reference =
                    open_in_reference(&before, &active, &seen.resolved, imported, &in_file_refs, k);
                n.open_in_ref_entries += reference.added.len() as u64;
                match compare_open_in(
                    &reference,
                    &open_in_added(&seen.direct),
                    &token_set(&seen.direct.token_table()),
                    &seen.through_tokens,
                ) {
                    Ok(()) => n.open_in_ref_agree += 1,
                    Err(why) => {
                        n.open_in_ref_disagree += 1;
                        gate.sample(format!("{key} cmd {k}: open … in reference: {why}"));
                    }
                }
                n.open_in_commands += 1;
                if o.kind != "Lean.Parser.Command.open" {
                    n.open_in_inner += 1;
                }
                let mut elab_ids = Vec::new();
                opened_namespaces(&tree, &mut elab_ids);
                if !elab_ids.is_empty() {
                    n.open_elab_activating += 1;
                }
                n.open_in_activations += count;
                if agree {
                    n.open_in_agree += 1;
                } else if act_excused {
                    n.open_in_excepted += 1;
                } else {
                    n.open_in_disagree += 1;
                    gate.sample(format!("{key} cmd {k}: open … in activation disagrees"));
                }
            }
            // 3. choice order.
            let mut found = Vec::new();
            choices(&tree, &mut Vec::new(), &mut found);
            for ch in found {
                n.choice_nodes += 1;
                if ch.kinds.iter().all(is_antiquot) {
                    n.choice_antiquot += 1;
                    continue;
                }
                if !ch.opens.is_empty() {
                    n.choice_open_in += 1;
                }
                let opened: Vec<Name> = ch
                    .opens
                    .iter()
                    .flatten()
                    .flat_map(|id| {
                        resolve_namespace(&|x| env.is_namespace(x), &ns, &open_decls, id)
                    })
                    .collect();
                let mut st2 = state_k.clone();
                st2.set_active_scopes(active.iter().cloned().collect());
                let mut seq = 0u32;
                for ns in &opened {
                    let tier = |p: &Placed| EntryTier::OpenIn {
                        seq,
                        module: p.module,
                        index: p.index,
                    };
                    // The record's parser itself, not `entry_parser`: the planted fault
                    // `ActivationAbsent` belongs to the `open … in` check (I1) only.
                    let build = |spec: &EntrySpec| builder_k.parser(&spec.cat, &spec.decl);
                    match activate(&mut st2, &scoped_k, ns, &build, &tier) {
                        Ok(Some(_)) => seq += 1,
                        Ok(None) => {}
                        Err(ActivationError::Parser(_)) => n.activation_failures += 1,
                        Err(e) => panic!("{key} cmd {k}: activation of {ns}: {e:?}"),
                    }
                }
                match predict(&ch.kinds, &kinds, &st2, &[], &order, &module_pos) {
                    Some((_, predicted, _)) if predicted == ch.kinds => n.choice_predicted += 1,
                    Some((cat, predicted, keys)) => {
                        if act_excused {
                            n.choice_excepted += 1;
                        } else {
                            n.choice_different += 1;
                            row.choice_different += 1;
                        }
                        diffs.row(&[
                            key.clone(),
                            k.to_string(),
                            format!("choice {cat}"),
                            classes.join(","),
                            join(&ch.kinds),
                            format!("{} [{keys}]", join(&predicted)),
                        ]);
                    }
                    None => {
                        n.choice_unmatched += 1;
                        gate.sample(format!("{key} cmd {k}: no category holds {:?}", ch.kinds));
                    }
                }
            }
        }
        check_records(&mut records_check, s, &mut st.source, &key, &mut gate);
        if one_atom_differences == 1 {
            n.echo_one_atom_files_one_difference += 1;
        } else if !records.is_empty() {
            gate.sample(format!(
                "{key}: echo with one atom changed gave {one_atom_differences} differences"
            ));
        }
        n.unresolved_entries += st.source.unresolved;
        n.filing_failures += st.source.filing_failures;
        n.own_consts_known += st.source.own_consts_known;
        let reg = st.source.registrations;
        n.in_file_records += reg.records;
        n.in_file_registered += reg.registered;
        n.registration_ambiguous += reg.ambiguous;
        n.unregistered.extend(st.source.unregistered());
        n.activation_failures += st
            .source
            .activation_failures
            .load(std::sync::atomic::Ordering::Relaxed);
        // 5'. the prefix cross-check: two cuts.
        let mut prefix = String::from("-");
        if let Some(initial) = initial.as_ref().filter(|_| !chain.is_empty()) {
            let len = chain.len();
            let mut at = vec![usize::try_from(hash_of(&key, 1) % len as u64).unwrap_or(0)];
            if !scope_cmds.is_empty() {
                let pick = usize::try_from(hash_of(&key, 2) % scope_cmds.len() as u64).unwrap_or(0);
                at.push(scope_cmds[pick]);
            }
            let mut results = Vec::new();
            for k in at {
                let cut_chain = prefix_chain(s, &records, initial, &plant, k);
                n.prefix_cuts += 1;
                let same = cut_chain.len() == k + 1 && cut_chain[..] == chain[..=k];
                if same {
                    n.prefix_identical += 1;
                } else {
                    gate.sample(format!(
                        "{key}: prefix re-drive cut at {k} changed what was prepared"
                    ));
                }
                results.push(format!("{k}:{}", if same { "same" } else { "DIFFERENT" }));
            }
            prefix = results.join(" ");
        }
        rows.row(&[
            key.clone(),
            records.header.mode.clone(),
            records.len().to_string(),
            row.ns_open_equal.to_string(),
            row.ns_open_different.to_string(),
            row.ns_open_excepted.to_string(),
            row.effects_different.to_string(),
            row.verso_different.to_string(),
            row.choice_different.to_string(),
            row.removal_different.to_string(),
            prefix,
            file_started.elapsed().as_millis().to_string(),
        ]);
    }
    write_list(&s.out, &format!("{name}-unregistered"), &n.unregistered);
    records_check.finish(&mut gate);
    report(&mut gate, &causes, &n, prefix_cuts, started);
    if let Some(run) = engine {
        run.report(&mut gate);
    }
    (gate, n)
}

/// The pinned sizes of a cause list and of its origins (W9 instrument, I4; from the last W8
/// run, `w8f-leftovers`, before the first W9 measurement).
fn cause_pins(name: &str) -> (u64, u64) {
    match name {
        "generated-namespace" => (62, 1),
        "module-outside-dump" => (2, 2),
        "open-in-without-file-dump" => (0, 0),
        "import-failed" => (24, 24),
        _ => (0, 0),
    }
}

/// I3: the records the file's builder handed out and the first filings since the last call,
/// compared with the dump's raw records.
fn check_records(
    check: &mut RecordCheck,
    s: &Setup,
    source: &mut StateSource<'_>,
    key: &str,
    gate: &mut Gate,
) {
    let handed = source.builder.take_handed();
    let filings = source.take_filings();
    let fd = source.fd.borrow();
    check.records(&s.dump, &fd, key, &handed, gate);
    check.filings(&s.dump, &fd, key, &filings, gate);
}

/// The open-declaration entries the origin command of a generated-namespace span added (gold's
/// open list after it minus before it), for command `k` of the span, the origin included
/// (comparison side).
fn origin_added(records: &FileRecords, causes: &Causes, key: &str, k: usize) -> Vec<String> {
    let origin = causes
        .origins
        .get("generated-namespace")
        .into_iter()
        .flatten()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(f, _)| *f == key)
        .filter_map(|(_, i)| i.parse::<usize>().ok())
        .filter(|i| *i <= k)
        .max();
    let Some(origin) = origin else {
        return Vec::new();
    };
    let before = &records.oracle(origin).open;
    let after = &records.oracle(origin + 1).open;
    after
        .iter()
        .filter(|e| !before.contains(e))
        .cloned()
        .collect()
}

/// A planted-fault pass: the checks named in `breaks` must fail and every other expectation
/// must hold ([`Gate::assert_caught`]).
pub fn fault(s: &Setup, name: &str, plant: Plant, breaks: &[&str]) -> Vec<String> {
    let (gate, _) = measure(s, name, plant, false);
    gate.assert_caught(breaks)
}
