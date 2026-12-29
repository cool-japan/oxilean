//! **The pass of the corpus gates of the syntax commands** (tasks 4.1 and 4.2), shared by
//! `tests/command_gate.rs` (task 4.1) and `tests/command_notation_gate.rs` (task 4.2); included
//! with `#[path]` by binaries that also declare `mod command;` and `mod gold;`.
//!
//! Every command of gold whose node kind has a handler in the pass's registry runs its handler
//! from its **tree** and the environment before it, as the mode-G driver prepares it, in file
//! order; the commands of the pass's owner are measured (see `tests/command_gate.rs` for the
//! fields). The constants and names the other handled commands declare enter the overlay and
//! `env.contains` for the later commands; the records of a command are consulted for
//! `env.contains` only when no handler declared its constants (counted).
//!
//! **Records are attributed by line** (the W9 gatekeeper's GK-13, from verifier 1's W9C-R7): the
//! dump's parser, category and `def` records carry the line of the declaring command, not its
//! index, so two commands that start on one line can exchange records (the mini corpus has one
//! such pair: `w9c_c05_scoped.lean` #27/#28, listed in its `not-equal.tsv` with this cause).
//!
//! **A gate of this pass is valid only together with its planted-fault passes** (GK-13, from
//! verifier 3's X_SELF_COMPARE and X_FT_FROM_RECORD): a field computed from the record it is
//! compared with, or a value compared with itself, passes the comparison; only a fault that
//! changes the computed value and is caught (`command_*fault_*`, `Gate::assert_caught`) shows
//! that the field is computed from the tree.

#![allow(dead_code)]

use crate::command::{
    compare_alias, compare_category, compare_def, compare_delta, compare_expr_parser,
    compare_parser, compare_pdef, foreign_reason, foreign_root, ref_closure, tree_refs, FieldCheck,
    Overlay, Tally, CATEGORY_FIELDS, DEF_FIELDS, DELTA_FIELDS, PARSER_FIELDS,
};
use crate::gold;
use crate::gold::context::{finish_from, prepare, read_tree_text, FileRecords};
use crate::gold::gates::{driver_state, Plant, Setup};
use crate::gold::reader::{corpus_files, GoldFile, SetCache};
use crate::gold::table::{Gate, Table};
use oxilean_syntax::command::env::ScopeStep;
use oxilean_syntax::command::env::{category_delta, in_force, table_delta};
use oxilean_syntax::command::pdef::decl::declaration_kind;
use oxilean_syntax::command::pdef::vars::{is_scope_kind, SectionVars};
use oxilean_syntax::command::pdef::{core_const_info, sig_of_def_record, ConstInfo, FileConsts};
use oxilean_syntax::command::scope::tracker_scope_steps;
use oxilean_syntax::command::{ConstValue, ModuleContextEnv, Outcome, Registry};
use oxilean_syntax::env::Declarations;
use oxilean_syntax::grammar::{
    Compiler, ConstSource, DescrTree, Grammar, GrammarCompiler, InfoAlgebra, Tree,
};
use oxilean_syntax::name::Name;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// What a pass measuring task 4.5 adds: the census decides the measured commands (by
/// origin), the fields listed as not computable before the first run are counted apart, and
/// every declaration the handler classifies is tallied (parser-typed constants found,
/// declarations left undecided).
#[derive(Clone, Debug, Default)]
pub struct PdefSpec {
    /// The measured commands by origin (`file<TAB>index`).
    pub measured: HashSet<String>,
    /// `(constant, field)` of the `def` records not computable (written before the first run).
    pub not_computable: HashSet<(String, String)>,
    /// Every file is read (the classification of every declaration of the corpus), not only the
    /// files with a measured command.
    pub every_file: bool,
}

/// What the evaluator of task 4.5 knows about the constants of other modules: the toolchain's
/// signatures, the `def` records of the layers (parameters without defaults), the parsers the
/// layers register with a walked value, the character mappings.
pub struct OtherConsts {
    base: Arc<Grammar>,
    expr_parsers: HashMap<Name, bool>,
}

impl OtherConsts {
    pub fn new(base: Arc<Grammar>) -> OtherConsts {
        let mut expr_parsers = HashMap::new();
        for layer in base.layers() {
            for e in layer.parsers() {
                if matches!(e.tree, Tree::Expr(_)) {
                    expr_parsers.insert(e.decl.clone(), e.leading);
                }
            }
        }
        OtherConsts { base, expr_parsers }
    }

    pub fn get(&self, n: &Name) -> Option<ConstInfo> {
        if let Some(i) = core_const_info(n) {
            return Some(i);
        }
        for layer in self.base.layers().iter().rev() {
            if let Some(def) = layer.def(n) {
                let trailing = self.base.leading(n) == Some(false);
                return sig_of_def_record(def, trailing).map(|s| ConstInfo::Parser(Arc::new(s)));
            }
        }
        if let Some(&leading) = self.expr_parsers.get(n) {
            return Some(ConstInfo::Parser(Arc::new(
                oxilean_syntax::command::outcome::ParserSig {
                    name: n.clone(),
                    class: oxilean_syntax::command::outcome::ParserClass::Comb,
                    trailing: !leading,
                    params: Arc::from(Vec::new()),
                },
            )));
        }
        self.base.mapping(n).map(|_| ConstInfo::Mapping)
    }
}

/// The planted defects of a pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct CmdPlant {
    /// A defect of the handlers.
    #[cfg(feature = "instrument-faults")]
    pub fault: Option<oxilean_syntax::command::CommandFault>,
    /// FAULT: the overlay serves the file's own constants from the Mathlib layer.
    pub hiding_off: bool,
    /// FAULT: the census also owns `… in` around an owned command.
    pub own_in: bool,
    /// FAULT (task 4.3): the census also owns `scoped[NS] attribute …` (no syntax-defining
    /// command inside).
    pub own_scoped_attribute: bool,
}

/// The records of the measured file, by command.
struct FileIndex {
    parsers: HashMap<usize, Vec<Value>>,
    defs: HashMap<usize, Vec<Value>>,
    categories: HashMap<String, Value>,
    /// Declarations of records, by command.
    decls: Vec<(usize, Name)>,
    hidden: HashSet<Name>,
    hidden_categories: HashSet<Name>,
    unattributed: u64,
}

fn rec_type(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).unwrap_or("")
}

fn rec_u(v: &Value, f: &str) -> Option<usize> {
    v.get(f)
        .and_then(Value::as_u64)
        .and_then(|x| usize::try_from(x).ok())
}

fn rec_name(v: &Value, f: &str) -> Option<Name> {
    v.get(f)
        .and_then(Value::as_str)
        .and_then(|s| Name::from_display(s).ok())
}

fn build_index(records: &FileRecords, local: Option<String>, mathlib: &[Value]) -> FileIndex {
    let lines: Vec<(usize, usize)> = (0..records.len())
        .map(|j| (records.oracle(j).line, records.oracle(j).end_line))
        .collect();
    let by_cmd_line = |line: usize| lines.iter().position(|(l, _)| *l == line);
    let by_line = |line: usize| lines.iter().position(|(l, e)| *l <= line && line <= *e);
    let mut ix = FileIndex {
        parsers: HashMap::new(),
        defs: HashMap::new(),
        categories: HashMap::new(),
        decls: Vec::new(),
        hidden: HashSet::new(),
        hidden_categories: HashSet::new(),
        unattributed: 0,
    };
    let mut seen_parsers: HashSet<(String, String)> = HashSet::new();
    let local_values: Vec<Value> = local
        .map(|t| {
            t.lines()
                .filter(|l| !l.is_empty())
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default();
    for v in mathlib {
        match rec_type(v) {
            "parser" => {
                if let Some(d) = rec_name(v, "decl") {
                    ix.hidden.insert(d);
                }
            }
            "def" => {
                if let Some(d) = rec_name(v, "name") {
                    ix.hidden.insert(d);
                }
            }
            "category" => {
                if let Some(d) = rec_name(v, "name") {
                    ix.hidden_categories.insert(d);
                }
            }
            _ => {}
        }
    }
    for v in &local_values {
        let field = if rec_type(v) == "def" { "name" } else { "decl" };
        if matches!(rec_type(v), "parser" | "def") {
            if let Some(d) = rec_name(v, field) {
                ix.hidden.insert(d);
            }
        }
    }
    for (from_local, v) in local_values
        .iter()
        .map(|v| (true, v))
        .chain(mathlib.iter().map(|v| (false, v)))
    {
        let ty = rec_type(v);
        if ty == "category" {
            if let Some(n) = v.get("name").and_then(Value::as_str) {
                ix.categories
                    .entry(n.to_owned())
                    .or_insert_with(|| v.clone());
            }
            continue;
        }
        if ty != "parser" && ty != "def" {
            continue;
        }
        let at = match (rec_u(v, "cmd_line"), rec_u(v, "line")) {
            (Some(c), _) if from_local => by_cmd_line(c),
            (_, Some(l)) => by_line(l),
            _ => None,
        };
        let Some(at) = at else {
            ix.unattributed += 1;
            continue;
        };
        if ty == "parser" {
            let key = (
                v.get("cat")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                v.get("decl")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            );
            if !seen_parsers.insert(key) {
                continue;
            }
            if let Some(d) = rec_name(v, "decl") {
                ix.decls.push((at, d));
            }
            ix.parsers.entry(at).or_default().push(v.clone());
        } else {
            if let Some(d) = rec_name(v, "name") {
                ix.decls.push((at, d));
            }
            ix.defs.entry(at).or_default().push(v.clone());
        }
    }
    ix
}

fn mathlib_by_module(s: &Setup) -> HashMap<String, Vec<Value>> {
    let path = s.dump.root.join("mathlib.jsonl");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out: HashMap<String, Vec<Value>> = HashMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if !matches!(rec_type(&v), "parser" | "def" | "category") {
            continue;
        }
        if let Some(m) = v.get("module").and_then(Value::as_str) {
            out.entry(m.to_owned()).or_default().push(v);
        }
    }
    out
}

pub struct PassOut {
    pub tally: Tally,
    pub files: u64,
    pub import_failed_owned: u64,
    pub in_wrapped: u64,
    pub contains_from_records: u64,
    pub unattributed: u64,
    pub foreign_refs: u64,
    /// The measured commands by origin (`file<TAB>index`), in pass order.
    pub owned_origins: Vec<String>,
    /// Of them, the last command of a file (no next record shows its delta).
    pub last_origins: Vec<String>,
    /// Task 4.5: the parser-typed constants the declaration handler found, by origin
    /// (`file<TAB>index<TAB>name`), every handled declaration.
    pub pdef_found: Vec<String>,
    /// Task 4.5: the declarations the handler left undecided (`file<TAB>index<TAB>reason`).
    pub pdef_undecided: Vec<String>,
    /// Task 4.5: the aliases in force in their declaring file (summed over the files).
    pub in_file_aliases: u64,
    /// Task 4.5: the fields not compared because listed as not computable.
    pub not_computable: Vec<String>,
    /// Task 4.5: scalar constants and mapping types the handler declared for later commands.
    pub scalars: u64,
    pub mapping_types: u64,
    /// The files read.
    pub files_read: u64,
    /// Every measured command: origin (`file<TAB>index`), the kind of the command it finally
    /// carries (through the wrappers), equal in every field, outcome.
    pub measured_cmds: Vec<MeasuredCmd>,
    /// The measured commands whose `parser` record holds transitive references in `refs` (the
    /// dump walker's dependency set; counted as "refs records holding transitive references"),
    /// by origin (`file<TAB>index<TAB>line`).
    pub transitive_refs: Vec<String>,
}

/// One measured command (for the gate over every census command, G-x).
#[derive(Clone, Debug)]
pub struct MeasuredCmd {
    pub origin: String,
    pub inner_kind: String,
    pub equal: bool,
    pub outcome: &'static str,
    /// The reason of a `not-implemented` outcome, the message of an `elab-error`, else empty
    /// (the mini gate lists the differences with it, `tests/command_mini_gate.rs`).
    pub detail: String,
}

fn owned(registry: &Registry, owner: &str, kind: &str, plant: &CmdPlant) -> bool {
    let Ok(k) = Name::from_display(kind) else {
        return false;
    };
    registry.owner(&k) == Some(owner) || (plant.own_in && kind == "Lean.Parser.Command.in")
}

/// What a pass measures: the handlers run (every command of a kind with a handler, in file order,
/// so that their constants and names enter the environment of the later commands) and the owner
/// whose commands are measured.
pub struct PassSpec<'r> {
    /// The handlers run.
    pub registry: &'r Registry,
    /// The owner tag of the measured kinds.
    pub owner: &'static str,
    /// A file is read only when its gold text holds one of these strings (`None`: every file).
    pub file_filter: Option<&'static [&'static str]>,
    /// Task 4.5: the census decides the measured commands ([`PdefSpec`]).
    pub pdef: Option<&'r PdefSpec>,
    /// G-OBS: every measured command is also elaborated through the context tracker's observer
    /// (`ContextTracker::elaborate_with`), each leaf by its handler in the leaf's scope, and the
    /// outcome compared with the wrapper path's ([`ObserverTally`]).
    pub observer: Option<&'r std::cell::RefCell<ObserverTally>>,
}

/// G-OBS: the comparison of the observer path with the wrapper path.
#[derive(Debug, Default)]
pub struct ObserverTally {
    /// Measured commands compared.
    pub compared: u64,
    /// Compared commands whose outcome (label, parser registrations, categories) is the same.
    pub equal: u64,
    /// Local registrations of the observer path that do not reach the command's outer scope
    /// (`addLocalEntry` stops at a level that delimits local entries and ends with the
    /// command: the section of `… in`), which the wrapper path reports.
    pub local_removed: u64,
    /// `origin<TAB>wrapper<TAB>observer` of the commands that differ.
    pub diffs: Vec<String>,
    /// The planted fault of the context tracker the observer path runs with (the fault test of
    /// G-OBS).
    #[cfg(feature = "instrument-faults")]
    pub tracker_fault: Option<oxilean_syntax::env::TrackerFault>,
}

/// What the observer sees of one command: the leaves with their scopes, and for each leaf
/// whether a local entry added there reaches the outermost level of the command
/// (`stateStackModify`, `Lean/ScopedEnvExtension.lean`, lines 270-281: the top level, and
/// below it while `delimitsLocal` is false; `setDelimitsLocal`, lines 242-254).
struct LeafCollector {
    delimits: Vec<bool>,
    leaves: Vec<(
        oxilean_syntax::syntax::Syntax,
        oxilean_syntax::env::CommandScope,
        bool,
    )>,
}

impl oxilean_syntax::env::context::ScopeObserver for LeafCollector {
    fn push_scope(&mut self) {
        self.delimits.push(true);
    }
    fn pop_scope(&mut self) {
        if self.delimits.len() > 1 {
            self.delimits.pop();
        }
    }
    fn activate(&mut self, _ns: &Name) {}
    fn set_delimits_local(&mut self, depth: usize) {
        let n = self.delimits.len();
        for d in self.delimits.iter_mut().skip(n.saturating_sub(depth)) {
            *d = false;
        }
    }
    fn leaf(
        &mut self,
        stx: &oxilean_syntax::syntax::Syntax,
        scope: &oxilean_syntax::env::CommandScope,
        _moment: &oxilean_syntax::env::context::LeafMoment<'_>,
    ) {
        // The level a local entry stops at: the top, then down while it does not delimit.
        let mut i = self.delimits.len() - 1;
        while i > 0 && !self.delimits[i] {
            i -= 1;
        }
        self.leaves.push((stx.clone(), scope.clone(), i == 0));
    }
}

/// The projection compared by G-OBS: the outcome's label, its parser registrations and
/// categories (in order).
fn observed_projection(outcome: &Outcome) -> (String, Vec<String>, Vec<String>) {
    match outcome {
        Outcome::Registered(e) | Outcome::NoParserEffect(e) => (
            outcome.label().to_owned(),
            e.parsers.iter().map(|p| format!("{p:?}")).collect(),
            e.categories.iter().map(|c| format!("{c:?}")).collect(),
        ),
        Outcome::ElabError(m) => (format!("elab-error {m}"), Vec::new(), Vec::new()),
        Outcome::NotImplemented(r) => (format!("not-implemented {}", r.0), Vec::new(), Vec::new()),
    }
}

fn inner_kind(tree: &oxilean_syntax::syntax::Syntax) -> Name {
    tree.get_arg(2).get_kind()
}

#[allow(clippy::too_many_lines)]
pub fn run_pass(
    s: &Setup,
    spec: &PassSpec<'_>,
    plant: CmdPlant,
    rows: &mut Table,
    diffs: &mut Table,
) -> PassOut {
    let registry = spec.registry;
    let mathlib = mathlib_by_module(s);
    let base = s
        .dump
        .grammar
        .clone()
        .expect("a format-2 dump has a grammar");
    let mut sets = SetCache::new(&s.gold_root, 16);
    let mut out = PassOut {
        tally: Tally::default(),
        files: 0,
        import_failed_owned: 0,
        in_wrapped: 0,
        contains_from_records: 0,
        unattributed: 0,
        foreign_refs: 0,
        owned_origins: Vec::new(),
        last_origins: Vec::new(),
        pdef_found: Vec::new(),
        pdef_undecided: Vec::new(),
        in_file_aliases: 0,
        not_computable: Vec::new(),
        scalars: 0,
        mapping_types: 0,
        files_read: 0,
        measured_cmds: Vec::new(),
        transitive_refs: Vec::new(),
    };
    let other = OtherConsts::new(base.clone());
    let alias_recs = mathlib_aliases_by_module(s);
    for path in corpus_files(&s.gold_root) {
        if let Some(needles) = spec.file_filter {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if !needles.iter().any(|n| text.contains(n)) {
                continue;
            }
        }
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        let key = records.key.clone();
        let view = records.view();
        let owned_at: Vec<usize> = (0..records.len())
            .filter(|&j| {
                let kind = &records.oracle(j).kind;
                let wrapper = Name::from_display(kind).is_ok_and(|k| registry.is_wrapper(&k));
                let tree = (kind == "Lean.Parser.Command.in" || wrapper)
                    .then(|| read_tree_text(&key, j, &records.oracle(j).tree));
                if kind == "Lean.Parser.Command.in" {
                    if let Some(t) = &tree {
                        // With `… in` a wrapper of the registry, the command it finally carries;
                        // otherwise its argument 2.
                        let carried = if wrapper {
                            registry.innermost(t).get_kind()
                        } else {
                            inner_kind(t)
                        };
                        if registry.owner(&carried) == Some(spec.owner) {
                            out.in_wrapped += 1;
                        }
                    }
                }
                if let Some(pd) = spec.pdef {
                    return pd.measured.contains(&format!("{key}\t{j}"));
                }
                match &tree {
                    // A wrapper (task 4.3) is owned when the command it carries has a handler
                    // of its own: the census's syntax-defining commands inside `… in` and
                    // `scoped[NS]`.
                    Some(t) if wrapper => {
                        registry.owner(&t.get_kind()) == Some(spec.owner)
                            && (registry.handles(t)
                                || (plant.own_scoped_attribute
                                    && kind == "Mathlib.Tactic.scopedNS"
                                    && registry.innermost(t).get_kind().to_string()
                                        == "Lean.Parser.Command.attribute"))
                    }
                    Some(t) if kind == "Lean.Parser.Command.in" => {
                        plant.own_in && registry.owner(&inner_kind(t)) == Some(spec.owner)
                    }
                    _ => owned(registry, spec.owner, kind, &plant),
                }
            })
            .collect();
        let every_file = spec.pdef.is_some_and(|pd| pd.every_file);
        if owned_at.is_empty() && !every_file {
            continue;
        }
        out.files_read += 1;
        if records.header.import_failed {
            out.import_failed_owned += owned_at.len() as u64;
            out.tally.owned += owned_at.len() as u64;
            for _ in &owned_at {
                *out.tally
                    .not_implemented
                    .entry("import of the file failed".into())
                    .or_insert(0) += 1;
            }
            continue;
        }
        if !owned_at.is_empty() {
            out.files += 1;
        }
        let main_module =
            Name::from_display(&records.header.module).unwrap_or_else(|_| Name::anonymous());
        let local_path = s.dump.local_path(&key);
        let local = local_path
            .exists()
            .then(|| std::fs::read_to_string(&local_path).unwrap_or_default());
        let ix = build_index(
            &records,
            local,
            mathlib
                .get(&records.header.module)
                .map_or(&[][..], Vec::as_slice),
        );
        out.unattributed += ix.unattributed;
        let overlay = Arc::new(Overlay::new(
            base.clone(),
            ix.hidden.clone(),
            ix.hidden_categories.clone(),
            !plant.hiding_off,
        ));
        let compiler = Compiler::new(InfoAlgebra, overlay.clone());
        let order = s.data.order(&records.header);
        let mut st = driver_state(&s.data, &s.dump, &records, &order, &mut sets, &Plant::NONE);
        let input = s.data.input(&key);
        let mut own_names: HashSet<Name> = HashSet::new();
        let owned_set: HashSet<usize> = owned_at.iter().copied().collect();
        // The commands whose handler declared their constants (their records are not consulted
        // for `env.contains`).
        let mut by_handler: HashSet<usize> = HashSet::new();
        let mut file_owned = 0u64;
        let mut file_equal = 0u64;
        let mut file_consts = FileConsts::new();
        let mut vars = SectionVars::new();
        let module_aliases = alias_recs
            .get(&records.header.module)
            .map_or(&[][..], Vec::as_slice);
        for k in 0..records.len() {
            let p = prepare(&mut st, view.pre(k), &input);
            let measured = owned_set.contains(&k);
            let kind_name = Name::from_display(&view.oracle(k).kind).ok();
            let handled = measured
                || kind_name
                    .as_ref()
                    .is_some_and(|kind| registry.owner(kind).is_some());
            let vars_now = vars.innermost();
            if kind_name.as_ref().is_some_and(is_scope_kind) {
                let oracle = view.oracle(k);
                vars.apply(&read_tree_text(&key, k, &oracle.tree));
            }
            if handled {
                let oracle = view.oracle(k);
                if measured {
                    file_owned += 1;
                    out.tally.owned += 1;
                    *out.tally.by_kind.entry(oracle.kind.clone()).or_insert(0) += 1;
                    out.owned_origins.push(format!("{key}\t{k}"));
                    if k + 1 == records.len() {
                        out.last_origins.push(format!("{key}\t{k}"));
                    }
                }
                let where_ = format!("{key}\t{k}\t{}", oracle.line);
                let tree = read_tree_text(&key, k, &oracle.tree);
                let from_records = Cell::new(0u64);
                let other_before: HashSet<&Name> = ix
                    .decls
                    .iter()
                    .filter(|(j, _)| *j < k && !by_handler.contains(j))
                    .map(|(_, n)| n)
                    .collect();
                let decls = st.tracker.declarations();
                let contains = |n: &Name| {
                    if decls.contains(n) || own_names.contains(n) {
                        return true;
                    }
                    let hit = other_before.contains(n);
                    if hit {
                        from_records.set(from_records.get() + 1);
                    }
                    hit
                };
                let in_scope = |steps: &[ScopeStep]| tracker_scope_steps(&st.tracker, steps);
                let consts = |n: &Name| -> Option<ConstInfo> {
                    if let Some(i) = file_consts.get(n) {
                        return Some(i);
                    }
                    if overlay.is_foreign_in_file(n) {
                        return Some(ConstInfo::Foreign);
                    }
                    other.get(n)
                };
                #[allow(unused_mut)]
                let mut env = ModuleContextEnv::new(&p.context, main_module.clone(), &contains)
                    .with_in_scope(&in_scope)
                    .with_declarations(decls)
                    .with_consts(&consts)
                    .with_section_variable_names(vars_now.clone());
                #[cfg(feature = "instrument-faults")]
                {
                    env = env.with_fault(plant.fault);
                }
                let outcome = registry.handle(&env, &tree).unwrap_or_else(|| {
                    Outcome::NotImplemented(oxilean_syntax::command::NotImplemented(format!(
                        "no handler for {}",
                        tree.get_kind()
                    )))
                });
                if let (true, Some(tally)) = (measured, spec.observer) {
                    #[allow(unused_mut)]
                    let mut tracker = st.tracker.clone();
                    #[cfg(feature = "instrument-faults")]
                    if let Some(f) = tally.borrow().tracker_fault {
                        tracker = tracker.with_fault(f);
                    }
                    let mut collector = LeafCollector {
                        delimits: vec![true],
                        leaves: Vec::new(),
                    };
                    tracker.elaborate_with(&tree, &mut collector);
                    let wrapper = observed_projection(&outcome);
                    let mut label: Option<String> = None;
                    let mut parsers = Vec::new();
                    let mut categories = Vec::new();
                    let mut removed = 0u64;
                    for (leaf, scope, reaches_outer) in &collector.leaves {
                        let context = oxilean_syntax::parser::ParserModuleContext {
                            env: p.context.env.clone(),
                            options: scope.options.clone(),
                            curr_namespace: scope.curr_namespace.clone(),
                            open_decls: scope.open_decls.clone(),
                        };
                        #[allow(unused_mut)]
                        let mut leaf_env =
                            ModuleContextEnv::new(&context, main_module.clone(), &contains)
                                .with_declarations(decls)
                                .with_consts(&consts)
                                .with_section_variable_names(vars_now.clone());
                        #[cfg(feature = "instrument-faults")]
                        {
                            leaf_env = leaf_env.with_fault(plant.fault);
                        }
                        let Some(o) = registry.handle(&leaf_env, leaf) else {
                            continue;
                        };
                        let (l, ps, cs) = observed_projection(&o);
                        if let Outcome::Registered(e) = &o {
                            if !reaches_outer {
                                removed += e
                                    .parsers
                                    .iter()
                                    .filter(|r| {
                                        r.attr_kind == oxilean_syntax::command::AttrKind::Local
                                    })
                                    .count() as u64;
                            }
                        }
                        // The outcome of the whole command: the first error or gap of a leaf,
                        // else registered when a leaf registered.
                        let failed = |x: &str| {
                            x.starts_with("elab-error") || x.starts_with("not-implemented")
                        };
                        label = match label.take() {
                            Some(a) if failed(&a) => Some(a),
                            Some(_) if failed(&l) => Some(l),
                            Some(a) if a == "registered" => Some(a),
                            _ => Some(l),
                        };
                        parsers.extend(ps);
                        categories.extend(cs);
                    }
                    let observed = (
                        label.unwrap_or_else(|| "no-leaf".to_owned()),
                        parsers,
                        categories,
                    );
                    let mut t = tally.borrow_mut();
                    t.compared += 1;
                    t.local_removed += removed;
                    if observed == wrapper {
                        t.equal += 1;
                    } else {
                        t.diffs
                            .push(format!("{key}\t{k}\t{wrapper:?}\t{observed:?}"));
                    }
                }
                // The names the handler declared enter `env.contains` whatever the measurement
                // makes of the command (a reference to another task's constant only stops the
                // comparison, not the declaration).
                if let Outcome::Registered(e) | Outcome::NoParserEffect(e) = &outcome {
                    by_handler.insert(k);
                    for c in &e.constants {
                        own_names.insert(c.name.clone());
                    }
                    if !measured {
                        overlay.add_effect(e);
                    }
                    file_consts.apply(e);
                }
                if spec.pdef.is_some()
                    && registry.innermost(&tree).get_kind() == *declaration_kind()
                {
                    match &outcome {
                        Outcome::Registered(e) | Outcome::NoParserEffect(e) => {
                            for c in &e.constants {
                                match &c.value {
                                    ConstValue::Parser(_) => {
                                        out.pdef_found.push(format!("{key}\t{k}\t{}", c.name))
                                    }
                                    ConstValue::Scalar(_) => out.scalars += 1,
                                    ConstValue::MappingType => out.mapping_types += 1,
                                    _ => {}
                                }
                            }
                        }
                        Outcome::NotImplemented(r) => {
                            out.pdef_undecided.push(format!("{key}\t{k}\t{}", r.0));
                        }
                        Outcome::ElabError(m) => {
                            out.pdef_undecided
                                .push(format!("{key}\t{k}\telab error: {m}"));
                        }
                    }
                }
                if !measured {
                    finish_from(&mut st, &view, p);
                    continue;
                }
                out.contains_from_records += from_records.get();
                let (equal, outcome) = measure_command(
                    &where_,
                    &outcome,
                    &ix,
                    k,
                    &overlay,
                    &compiler,
                    &p,
                    (k + 1 < records.len()).then(|| view.pre(k + 1)),
                    !oracle.errors.is_empty(),
                    &Pdef45 {
                        lines: (oracle.line, oracle.end_line),
                        spec: spec.pdef,
                        aliases: module_aliases,
                    },
                    &mut out,
                    diffs,
                );
                out.tally.outcome(&outcome);
                out.measured_cmds.push(MeasuredCmd {
                    origin: format!("{key}\t{k}"),
                    inner_kind: registry.innermost(&tree).get_kind().to_string(),
                    equal,
                    outcome: outcome.label(),
                    detail: match &outcome {
                        Outcome::NotImplemented(r) => r.0.clone(),
                        Outcome::ElabError(m) => m.text.clone(),
                        _ => String::new(),
                    },
                });
                if equal {
                    file_equal += 1;
                    out.tally.commands_equal += 1;
                } else {
                    out.tally.commands_differ += 1;
                }
            }
            finish_from(&mut st, &view, p);
        }
        out.in_file_aliases += overlay.in_file_aliases() as u64;
        if !owned_at.is_empty() {
            rows.row(&[key.clone(), file_owned.to_string(), file_equal.to_string()]);
        }
    }
    out
}

/// The `alias` records of the Mathlib dump registered by each module (`new_here`), by module.
fn mathlib_aliases_by_module(s: &Setup) -> HashMap<String, Vec<Value>> {
    let path = s.dump.root.join("mathlib.aliases.jsonl");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out: HashMap<String, Vec<Value>> = HashMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("new_here").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        if let Some(m) = v.get("decl_module").and_then(Value::as_str) {
            out.entry(m.to_owned()).or_default().push(v);
        }
    }
    out
}

/// What the measurement of a command of task 4.5 needs besides the records.
struct Pdef45<'a> {
    /// The command's first and last line.
    lines: (usize, usize),
    spec: Option<&'a PdefSpec>,
    /// The `alias` records the module registers.
    aliases: &'a [Value],
}

/// Measures one owned command; returns whether every compared field is equal and the outcome
/// (a reference to an in-file constant no handler produced turns the outcome into "not
/// implemented").
#[allow(clippy::too_many_arguments)]
fn measure_command(
    where_: &str,
    outcome: &Outcome,
    ix: &FileIndex,
    k: usize,
    overlay: &Arc<Overlay>,
    compiler: &Compiler<InfoAlgebra, Arc<Overlay>>,
    p: &gold::context::Prepared,
    next: Option<&gold::reader::PreCommand>,
    lean_error: bool,
    pd: &Pdef45<'_>,
    out: &mut PassOut,
    diffs: &mut Table,
) -> (bool, Outcome) {
    let effect = match outcome {
        Outcome::Registered(e) | Outcome::NoParserEffect(e) => e,
        Outcome::NotImplemented(_) => return (false, outcome.clone()),
        Outcome::ElabError(m) => {
            // Lean's verdict: an error of the command and no record of it.
            if lean_error && !ix.parsers.contains_key(&k) && !ix.defs.contains_key(&k) {
                out.tally.elab_agree += 1;
                return (true, outcome.clone());
            }
            out.tally.elab_disagree += 1;
            out.tally.samples.push(format!("{where_}\telab-error\t{m}"));
            return (false, outcome.clone());
        }
    };
    // Errors the handler says Lean logs while the effect stands (task 4.5: a parser attribute
    // Lean rejects): Lean must have reported an error for the command.
    if !effect.errors.is_empty() && !lean_error {
        out.tally.elab_disagree += 1;
        out.tally.samples.push(format!(
            "{where_}\tlogged errors Lean did not report\t{}",
            effect.errors.join("; ")
        ));
    }
    // The handler's constants enter the overlay whatever the measurement makes of the command:
    // a later command referring to them reaches the same foreign root, not them.
    overlay.add_effect(effect);
    // References (transitively) to constants of the file that no handler produced.
    let mut refs_all = Vec::new();
    for c in &effect.constants {
        match &c.value {
            ConstValue::Descr { tree, .. } => tree_refs(tree, &mut refs_all),
            ConstValue::Parser(def) => {
                if let Some(body) = &def.record.body {
                    refs_all.extend(oxilean_syntax::command::pdef::tree_deps(body));
                }
            }
            _ => {}
        }
    }
    if let Some((root, via)) = foreign_root(overlay, &refs_all) {
        out.foreign_refs += 1;
        return (
            false,
            Outcome::NotImplemented(oxilean_syntax::command::NotImplemented(foreign_reason(
                &root,
                via.as_ref(),
            ))),
        );
    }
    let mut checks: Vec<FieldCheck> = Vec::new();
    let mut tok_add = BTreeSet::new();
    let mut akind_add = BTreeSet::new();
    let mut cat_add = BTreeSet::new();
    let env = &*p.context.env;
    let active: HashSet<&Name> = p.active.iter().collect();
    let parser_recs = ix.parsers.get(&k).map_or(&[][..], Vec::as_slice);
    // The converse of the check above (w9c-fixes, from the mini corpus's `prelude` file): Lean
    // reported an error for the command and wrote none of its parser records, while the handler
    // registered parsers without logging an error. Lean's registration did not happen; the
    // command is not equal (the field `lean_error` differs).
    if lean_error
        && effect.errors.is_empty()
        && !effect.parsers.is_empty()
        && parser_recs.is_empty()
        && !ix.defs.contains_key(&k)
    {
        out.tally.samples.push(format!(
            "{where_}\tregistered where Lean reported an error and wrote no record"
        ));
        checks.push(FieldCheck {
            field: "lean_error",
            equal: false,
            lean: "an error, no parser record".to_owned(),
            ours: format!("{} registrations, no error", effect.parsers.len()),
        });
    }
    if parser_recs.len() != effect.parsers.len() {
        out.tally.shape(format!(
            "parser records {} vs registrations {}",
            parser_recs.len(),
            effect.parsers.len()
        ));
    }
    for reg in &effect.parsers {
        let info = match compiler.compile_descr(&reg.tree) {
            Ok(info) => info,
            Err(e) => {
                out.tally.shape("compile error");
                out.tally.samples.push(format!("{where_}\tcompile\t{e}"));
                return (false, outcome.clone());
            }
        };
        let rec = parser_recs.iter().find(|r| {
            r.get("decl").and_then(Value::as_str) == Some(&reg.decl.to_string())
                && r.get("cat").and_then(Value::as_str) == Some(&reg.cat.to_string())
        });
        let rec = rec.or(if parser_recs.len() == 1 {
            parser_recs.first()
        } else {
            None
        });
        let mut refs = Vec::new();
        tree_refs(&reg.tree, &mut refs);
        // A parser attribute on a parser-typed definition (task 4.5): the record's tree is the
        // walked value of the constant.
        let own_body = match &*reg.tree {
            DescrTree::Parser { decl } => effect.constants.iter().find_map(|c| match &c.value {
                ConstValue::Parser(def) if &c.name == decl => def.record.body.as_ref(),
                _ => None,
            }),
            _ => None,
        };
        match (rec, own_body) {
            (Some(rec), Some(body)) => checks.extend(compare_expr_parser(reg, &info, body, rec)),
            (Some(rec), None) => checks.extend(compare_parser(
                reg,
                &info,
                &refs,
                &ref_closure(overlay.as_ref(), &refs),
                rec,
            )),
            (None, _) => {
                out.tally.shape("no parser record for a registration");
                if out.tally.samples.len() < 200 {
                    out.tally.samples.push(format!(
                        "{where_}\tshape\tno parser record for {} in {}",
                        reg.decl, reg.cat
                    ));
                }
            }
        }
        let d = table_delta(
            env,
            reg,
            &info,
            in_force(&reg.attr_kind, &|ns| active.contains(ns)),
        );
        tok_add.extend(d.tokens);
        akind_add.extend(d.kinds);
    }
    for cat in &effect.categories {
        cat_add.extend(category_delta(env, cat).categories);
        match ix.categories.get(&cat.name.to_string()) {
            Some(rec) => checks.extend(compare_category(cat, rec)),
            None => out.tally.shape("no category record"),
        }
    }
    if effect.parsers.is_empty() && effect.categories.is_empty() {
        // A syntax abbreviation: its `def` record.
        let def_recs = ix.defs.get(&k).map_or(&[][..], Vec::as_slice);
        for c in &effect.constants {
            let ConstValue::Descr { trailing, tree } = &c.value else {
                continue;
            };
            let rec = def_recs
                .iter()
                .find(|r| r.get("name").and_then(Value::as_str) == Some(&c.name.to_string()))
                .or(if def_recs.len() == 1 {
                    def_recs.first()
                } else {
                    None
                });
            match rec {
                Some(rec) => checks.extend(compare_def(&c.name, tree, *trailing, rec)),
                None => out.tally.def_not_dumped += 1,
            }
        }
    }
    // Task 4.5: the `def` records of the parser-typed definitions (an attribute-registered
    // one has its `parser` record instead), the `alias` records of the module.
    let def_recs = ix.defs.get(&k).map_or(&[][..], Vec::as_slice);
    for c in &effect.constants {
        let ConstValue::Parser(def) = &c.value else {
            continue;
        };
        let name = c.name.to_string();
        let rec = def_recs
            .iter()
            .find(|r| r.get("name").and_then(Value::as_str) == Some(name.as_str()));
        match rec {
            Some(rec) => {
                let not_computable = |n: &Name, f: &str| {
                    pd.spec
                        .is_some_and(|s| s.not_computable.contains(&(n.to_string(), f.to_owned())))
                };
                let (c, skipped) = compare_pdef(def, rec, pd.lines, &not_computable);
                checks.extend(c);
                for f in skipped {
                    out.not_computable.push(format!("{where_}\t{name}\t{f}"));
                }
            }
            None if effect.parsers.iter().any(|r| r.decl == c.name) => {}
            None => out
                .tally
                .shape("parser-typed definition without a def or parser record"),
        }
    }
    for a in &effect.aliases {
        let alias = a.alias.to_string();
        let rec = pd
            .aliases
            .iter()
            .find(|r| r.get("alias").and_then(Value::as_str) == Some(alias.as_str()));
        match rec {
            Some(rec) => checks.extend(compare_alias(a, rec)),
            None => out
                .tally
                .shape("alias without an alias record of the module"),
        }
    }
    match next {
        Some(n) => {
            out.tally.delta_compared += 1;
            checks.extend(compare_delta(
                [
                    &n.tok_add,
                    &n.tok_del,
                    &n.akind_add,
                    &n.akind_del,
                    &n.cat_add,
                    &n.cat_del,
                ],
                &tok_add,
                &akind_add,
                &cat_add,
            ));
        }
        None => out.tally.delta_not_observable += 1,
    }
    if checks.iter().any(|c| c.field == "refs.transitive") {
        out.transitive_refs.push(where_.to_owned());
    }
    for c in checks.iter().filter(|c| !c.equal) {
        diffs.row(&[
            where_.to_owned(),
            c.field.to_owned(),
            c.lean.clone(),
            c.ours.clone(),
        ]);
    }
    (out.tally.checks(where_, &checks), outcome.clone())
}

/// The expectations and pins of a pass: `census_owned` and `census_last` from the census written
/// before the pass, `pinned` the gate's pins, `named` the pinned per-name counts (see
/// [`pin_named`]).
pub fn record(
    gate: &mut Gate,
    out: &PassOut,
    census_owned: u64,
    census_last: u64,
    pinned: fn(&str) -> u64,
    named: &[(&str, u64)],
) {
    let t = &out.tally;
    let pin = |gate: &mut Gate, what: &str, measured: u64| {
        gate.pin(what, pinned(what), measured);
    };
    gate.expect("owned commands", census_owned, t.owned);
    gate.expect(
        "owned commands without a measured delta (last of file)",
        census_last,
        t.delta_not_observable,
    );
    gate.expect(
        "owned commands in files whose import failed",
        0,
        out.import_failed_owned,
    );
    gate.expect(
        "record-shape problems",
        0,
        t.record_shape.values().sum::<u64>(),
    );
    for (group, fields) in [
        ("parser", &PARSER_FIELDS[..]),
        ("def", &DEF_FIELDS[..]),
        ("category", &CATEGORY_FIELDS[..]),
        ("delta", &DELTA_FIELDS[..]),
    ] {
        for f in fields {
            gate.expect(
                &format!("{f} differences"),
                0,
                t.differ.get(f).copied().unwrap_or(0),
            );
            pin(
                gate,
                &format!("{group} compared"),
                t.compared.get(f).copied().unwrap_or(0),
            );
        }
    }
    gate.expect(
        "elaboration errors where Lean reported none or wrote records",
        0,
        t.elab_disagree,
    );
    pin(gate, "elaboration errors agreeing with Lean", t.elab_agree);
    pin(
        gate,
        "abbreviations without a def record in the dump",
        t.def_not_dumped,
    );
    pin(
        gate,
        "refs records holding transitive references (dump walker)",
        t.compared.get("refs.transitive").copied().unwrap_or(0),
    );
    pin(gate, "commands equal in every field", t.commands_equal);
    pin(
        gate,
        "commands with a difference or not measured",
        t.commands_differ,
    );
    pin(gate, "files", out.files);
    pin(
        gate,
        "`… in` around an owned kind (task 4.3)",
        out.in_wrapped,
    );
    pin(
        gate,
        "contains answers from records of earlier commands of other tasks",
        out.contains_from_records,
    );
    pin(gate, "records attributed to no command", out.unattributed);
    for o in [
        "registered",
        "no-parser-effect",
        "not-implemented",
        "elab-error",
    ] {
        pin(
            gate,
            &format!("outcome {o}"),
            t.outcomes.get(o).copied().unwrap_or(0),
        );
    }
    pin(
        gate,
        "not implemented (total)",
        t.not_implemented.values().sum::<u64>(),
    );
    pin(
        gate,
        "elaboration errors (total)",
        t.elab_errors.values().sum::<u64>(),
    );
    let mut measured: Vec<(String, u64)> = Vec::new();
    measured.extend(t.by_kind.iter().map(|(k, n)| (format!("owned {k}"), *n)));
    measured.extend(
        t.not_implemented
            .iter()
            .map(|(r, n)| (format!("not implemented: {r}"), *n)),
    );
    measured.extend(
        t.elab_errors
            .iter()
            .map(|(r, n)| (format!("elaboration error: {r}"), *n)),
    );
    pin_named(gate, named, &measured);
    for (r, n) in &t.not_implemented {
        gate.note(format!("not implemented: {r}: {n}"));
    }
    for (r, n) in &t.elab_errors {
        gate.note(format!("elaboration error: {r}: {n}"));
    }
    for (r, n) in &t.record_shape {
        gate.note(format!("record shape: {r}: {n}"));
    }
    for (k, n) in &t.by_kind {
        gate.note(format!("owned {k}: {n}"));
    }
    for sample in &t.samples {
        gate.sample(sample.clone());
    }
}

/// **The per-name counts of a pass** (W9 instrument 2, K1): the owned commands by kind, the
/// not-implemented outcomes by reason and the elaboration errors by reason, each pinned under
/// its name (`owned <kind>`, `not implemented: <reason>`, `elaboration error: <reason>`).
/// `named` holds the pinned ones; a name the pass meets that is not listed is pinned at 0, a
/// listed name the pass does not meet is measured 0, so a count moving between names, a new
/// name and a name gone all move a pin (the totals are pinned by [`record`] as well).
pub fn pin_named(gate: &mut Gate, named: &[(&str, u64)], measured: &[(String, u64)]) {
    let mut names: BTreeSet<String> = named.iter().map(|(n, _)| (*n).to_owned()).collect();
    names.extend(measured.iter().map(|(n, _)| n.clone()));
    for name in &names {
        let pin = named.iter().find(|(n, _)| n == name).map_or(0, |(_, v)| *v);
        let got = measured
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, v)| *v);
        gate.pin(name, pin, got);
    }
}
