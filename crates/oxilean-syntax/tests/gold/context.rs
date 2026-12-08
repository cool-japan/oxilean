//! **The mode-G driver** (task 2.2, reworked by the W8 gatekeeper's fixes R1, R4, R6, R8):
//! walks a gold file command by command and hands the parser, through the engine's interface
//! [`CommandParser::parse_command`], exactly what Lean knows before each command.
//!
//! # What the parser gets, and what it cannot see
//!
//! A gold record is split ([`FileRecords::load`]) into [`PreCommand`] (the number and the state
//! deltas of the record, which describe the state the command is parsed in) and [`Oracle`]
//! (kind, range, `ns`, `open`, declarations, effects, errors, tree: what Lean made of the
//! command). **The pre-command view is separate from the oracle by type** (W8 leftovers, L7):
//! [`prepare`] takes record `k`'s [`PreCommand`] alone (no accessor to any oracle field), and
//! the environment maker ([`StateSource`], built from the header and the file's key, never from
//! the records) and the parser get only what `prepare` hands on. It builds, for command `k`, the
//! [`ModuleParserState`] (the start position is **derived**: the end of record `k − 1`, or of
//! the header, followed by the library's `whitespace`) and the [`ParserModuleContext`]
//! (snapshot, options, namespace, open declarations) from the tracker (trees `0 … k−1`
//! elaborated) and record `k`'s deltas. After the command, [`finish`] receives record `k`'s
//! [`Answer`]: the **only fields of earlier records the driver uses** are the tree (elaborated
//! by the tracker), `range[1]` (where the next whitespace starts), the parse-error flag (the
//! next `recovering`) and `line` / `end_line` (which in-file scoped records the command
//! registers). Planted faults that read the command under test do it in [`prepare_planted`],
//! through the counted [`RecordView::oracle`]. Only the comparison ([`classify`]) and the gates
//! read oracles directly ([`FileRecords::oracle`]); the read counter of the removal test stays
//! as a cross-check.
//!
//! # The removal test
//!
//! [`DriverState`] is cloned before every command and the command is prepared a second time on
//! the clone with [`FileRecords::cut`] at `k` (the oracles of commands `≥ k` and the deltas of
//! commands `> k` blank, every such read counted): the digest of everything handed to the
//! parser ([`Prepared::digest`]) must be the same, and no removed record may be read.
//!
//! # Parsers
//!
//! [`StandIn`] answers "not implemented" for every command. [`EchoParser`] reads the gold file
//! on its own and answers with gold's tree at the position the driver gives (the self-test of
//! the comparison step); with `mutate_first` it changes one atom of the first command.
//!
//! # Environment snapshots
//!
//! [`StateSource`] (`tests/gold/source.rs`) keeps, per file, the ordered state of task 2.1
//! built from gold's entries (header sets, then `akind_add` / `akind_del` per record), with the
//! in-file entries placed by the **tracker's** activations of the command before (exact
//! namespace names, Lean's activation order), and a [`StateEnv`] over it whose namespaces and
//! declarations are the tracker's. Every entry (header, per command, scoped on activation, and
//! every alias) carries the parser information the crate's compiler computes from its record
//! (`tests/gold/builder.rs`; the parser function stays a stand-in until W9). The parser-typed
//! constants are those of the imported modules plus the file's own once the tracker has
//! declared them. The file's own scoped entries enter the scoped index at the command whose
//! lines hold their record's position (their registering command), so an `open … in` before it
//! activates nothing of them.

use super::dump::DumpRoot;
use super::reader::{GoldFile, GoldHeader, Oracle, PreCommand};
pub use super::source::StateSource;
use oxilean_syntax::api::{CommandOutput, CommandParser, ModuleParserState};
use oxilean_syntax::canon::{print, read_tree};
use oxilean_syntax::env::context::{
    name_prefixes, scope_names, DeclaredName, LeanRegistration, StructureLike,
};
use oxilean_syntax::env::decls::DeclFlags;
use oxilean_syntax::env::{
    Activated, CommandEffects, ContextTracker, DeclRegistration, FileDecls, ImportedDecls,
    ModuleDecls, ModuleNamespaces, ModuleView, NamespaceSet, ParserConstInfo,
};
use oxilean_syntax::module::{
    header_imports, import_modules, Import, ImportLine, ModuleOrder, OLeanLevel,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    run_parser_fn, DataValue, EmptyEnv, InputContext, Options, ParserFn, ParserModuleContext,
    ParserState,
};
use oxilean_syntax::syntax::{BytePos, Syntax};
use oxilean_syntax::token::{whitespace, TokenTable};
use serde::Deserialize;
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

#[derive(Deserialize)]
struct NamespacesRecord {
    #[serde(default)]
    module: Option<Name>,
    names: Vec<Name>,
}

/// The namespaces every module of the toolchain and Mathlib environments registered
/// (`core.namespaces.jsonl`, `mathlib.namespaces.jsonl` of the grammar dump).
pub fn load_module_namespaces(root: &Path) -> ModuleNamespaces {
    let mut out = ModuleNamespaces::new();
    for file in ["core.namespaces.jsonl", "mathlib.namespaces.jsonl"] {
        let path = root.join(file);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for line in text.lines().filter(|l| l.contains("\"names\"")) {
            let r: NamespacesRecord =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{file}: {e}"));
            if let Some(module) = r.module {
                out.add(&module, r.names);
            }
        }
    }
    out
}

/// The namespaces of a file's per-file dump (what real Lean registered while elaborating it).
pub fn file_dump_namespaces(text: &str) -> Vec<Name> {
    text.lines()
        .filter(|l| l.contains("\"names\""))
        .filter_map(|l| serde_json::from_str::<NamespacesRecord>(l).ok())
        .flat_map(|r| r.names)
        .collect()
}

#[derive(Deserialize)]
struct ExportRecord {
    alias: Name,
    module: Name,
    target: Name,
}

/// The declarations of every module of the toolchain and Mathlib environments
/// (`core.declnames.tsv`, `mathlib.declnames.tsv`: name, module, protected, exported) with the
/// aliases of their `export` commands (`core.exports.jsonl`, `mathlib.exports.jsonl`), the side
/// files of the grammar dump (`lean-grammar-dump decls`).
pub fn load_module_decls(root: &Path) -> ModuleDecls {
    let mut out = ModuleDecls::new();
    for env in ["core", "mathlib"] {
        let path = root.join(format!("{env}.declnames.tsv"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut last: Option<(String, u32)> = None;
        for line in text.lines().skip(1) {
            let mut f = line.split('\t');
            let (Some(name), Some(module), Some(protected), Some(exported)) =
                (f.next(), f.next(), f.next(), f.next())
            else {
                panic!("{}: bad line {line:?}", path.display());
            };
            let m = match &last {
                Some((text, id)) if text == module => *id,
                _ => {
                    let id = out.intern(&Name::from_display(module).expect("a module name"));
                    last = Some((module.to_owned(), id));
                    id
                }
            };
            let name = Name::from_display(name)
                .unwrap_or_else(|e| panic!("{}: {name:?}: {e:?}", path.display()));
            out.add_const(
                m,
                name,
                DeclFlags {
                    protected: protected == "1",
                    exported: exported == "1",
                },
            );
        }
        let path = root.join(format!("{env}.exports.jsonl"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for line in text.lines().filter(|l| !l.is_empty()) {
            let r: ExportRecord =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let m = out.intern(&r.module);
            out.add_alias(m, r.alias, r.target);
        }
    }
    out
}

/// The gold dump's `scoped` mode (`addPlaceholders` of `gold-tools-v2/Main.lean`): a declaration
/// that is not elaborated is replaced by `axiom NAME : PH` in the current scope (so
/// `expandNamespacedDeclaration` and `registerNamePrefixes` of the name as written), plus
/// `namespace NAME end NAME` for `structure`, `class`, `inductive`, `class inductive` and
/// `coinductive` (NAME as written: a `_root_` stays a component); an unnamed instance and a
/// `class abbrev` get no namespace of their own.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlaceholderRegistration;

impl DeclRegistration for PlaceholderRegistration {
    fn namespaces_of(&self, curr: &Name, d: &DeclaredName, out: &mut dyn FnMut(&Name)) {
        if d.name.is_anonymous() {
            return;
        }
        let root = Name::mk_simple("_root_");
        let full = if root.is_prefix_of(&d.name) {
            d.name.replace_prefix(&root, &Name::anonymous())
        } else {
            if !d.name.get_prefix().is_anonymous() {
                scope_names(curr, &d.name.get_prefix(), out);
            }
            curr.append(&d.name)
        };
        name_prefixes(&full, out);
        if d.structure_like == StructureLike::Type {
            scope_names(curr, &d.name, out);
        }
    }
}

/// The imports of a gold header.
pub fn file_imports(header: &GoldHeader) -> Vec<Import> {
    let lines: Vec<ImportLine> = header
        .imports
        .iter()
        .map(|i| ImportLine {
            module: Name::from_display(&i.module).expect("a module name"),
            public: i.public,
            meta: i.meta,
            all: i.all,
        })
        .collect();
    header_imports(header.is_module, header.is_prelude(), &lines)
}

/// The data every file of a pass shares.
pub struct ContextData {
    /// The namespaces per module.
    pub namespaces: Arc<ModuleNamespaces>,
    /// The declarations and `export` aliases per module.
    pub decls: Arc<ModuleDecls>,
    /// Lean's module graph (`OXILEAN_MODORDER_ROOT`).
    pub graph: HashMap<Name, Vec<Import>>,
    /// The corpus sources (`MATHLIB4_ROOT`).
    pub mathlib_root: std::path::PathBuf,
    /// The parser-typed constants of the toolchain and Mathlib dumps (`<env>.consts.jsonl`).
    pub consts: Arc<Vec<(Name, ParserConstInfo)>>,
}

impl ContextData {
    /// Loads the namespaces and declarations of the dump, the module graph
    /// (`OXILEAN_MODORDER_ROOT`) and the location of the sources (`MATHLIB4_ROOT`); a missing
    /// variable fails the gate.
    pub fn load(dump: &DumpRoot) -> ContextData {
        let graph_root = super::dir_var(super::ENV_MODORDER_ROOT);
        let mathlib_root = super::dir_var(super::ENV_MATHLIB4_ROOT);
        let graph_path = graph_root.join("allroots.graph.txt");
        let graph = super::read_module_graph(
            &std::fs::read_to_string(&graph_path)
                .unwrap_or_else(|e| panic!("{}: {e}", graph_path.display())),
        );
        ContextData {
            namespaces: Arc::new(load_module_namespaces(&dump.root)),
            decls: Arc::new(load_module_decls(&dump.root)),
            graph,
            mathlib_root,
            consts: Arc::new(super::source::environment_consts(dump)),
        }
    }

    /// The input context of a file: its source as Lean parses it.
    pub fn input(&self, key: &str) -> InputContext {
        let source = super::sources::read_source(&self.mathlib_root, key);
        InputContext::new(&source.text, key)
    }

    /// The module order of a file.
    pub fn order(&self, header: &GoldHeader) -> ModuleOrder {
        import_modules(
            &self.graph,
            &file_imports(header),
            OLeanLevel::of_header(header.is_module),
        )
    }

    /// The tracker at the start of a file: the file's options, the namespaces and declarations
    /// of the modules whose data it loads (a `module` file sees the exported part of a module
    /// unless it imports it with `import all`), the registration rule of the gold mode. The
    /// file's own module is in no order, so its declarations are hidden.
    pub fn tracker(&self, key: &str, header: &GoldHeader, order: &ModuleOrder) -> ContextTracker {
        let loaded = self
            .namespaces
            .loaded_mask(&|m| order.get(m).is_some_and(|i| i.has_data));
        ContextTracker::new(
            initial_options(key, &header.mode),
            NamespaceSet::from_modules(self.namespaces.clone(), loaded),
            registration(header),
            self.file_decls(header, order),
        )
    }

    /// The declarations a file sees after its header.
    pub fn file_decls(&self, header: &GoldHeader, order: &ModuleOrder) -> FileDecls {
        let is_module = header.is_module;
        let main_module = Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous());
        let view = |m: &Name| match order.get(m) {
            Some(i) if i.has_data && *m != main_module => {
                if !is_module || i.import_all {
                    ModuleView::All
                } else {
                    ModuleView::Exported
                }
            }
            _ => ModuleView::Hidden,
        };
        let import_all: Vec<Name> = order
            .modules()
            .iter()
            .filter(|m| m.import_all)
            .map(|m| m.module.clone())
            .collect();
        FileDecls {
            imported: ImportedDecls::new(self.decls.clone(), &view),
            main_module,
            import_all: Arc::from(import_all),
            is_module,
            ..FileDecls::default()
        }
    }
}

/// The options gold's driver set before the header (`_FORMAT.txt`, "Options in both modes"):
/// Mathlib's lakefile options without the linter options for Mathlib, Archive and
/// Counterexamples; the package's own for package files (Cli: `experimental.module`); and
/// `Elab.async false` for all; in scoped mode also `quotPrecheck false` ("Scoped mode deviates
/// from plain Lean").
pub fn initial_options(key: &str, mode: &str) -> Options {
    let b = |o: &Options, n: &str, v: bool| o.set(Name::dotted(n), DataValue::OfBool(v));
    let mut o = b(&Options::new(), "Elab.async", false);
    if super::reader::is_mathlib_key(key) {
        o = b(&o, "pp.unicode.fun", true);
        o = b(&o, "autoImplicit", false);
        o = o.set(
            Name::dotted("maxSynthPendingDepth"),
            DataValue::OfNat(oxilean_syntax::syntax::lit::Nat::from(3)),
        );
    } else if key.starts_with("Cli/") {
        o = b(&o, "experimental.module", true);
    }
    if mode == "scoped" {
        o = b(&o, "quotPrecheck", false);
    }
    o
}

/// The registration rule of a file's gold mode.
pub fn registration(header: &GoldHeader) -> Arc<dyn DeclRegistration> {
    if header.mode == "scoped" {
        Arc::new(PlaceholderRegistration)
    } else {
        Arc::new(LeanRegistration)
    }
}

/// A file's records, split into what Lean knows before each command ([`PreCommand`]) and the
/// oracles ([`Oracle`]). The driver reads them only through a [`RecordView`].
pub struct FileRecords {
    /// The gold key.
    pub key: String,
    /// The header record.
    pub header: GoldHeader,
    pre: Vec<PreCommand>,
    oracles: Vec<Oracle>,
    blank_pre: PreCommand,
    blank_oracle: Oracle,
}

impl FileRecords {
    /// Reads every record of `file`.
    pub fn load(mut file: GoldFile) -> FileRecords {
        let mut pre = Vec::new();
        let mut oracles = Vec::new();
        while let Some(cmd) = file.next_command() {
            let (p, o) = cmd.split();
            assert_eq!(p.i, pre.len(), "{}: records out of order", file.key);
            pre.push(p);
            oracles.push(o);
        }
        FileRecords {
            key: file.key,
            header: file.header,
            pre,
            oracles,
            blank_pre: PreCommand {
                i: usize::MAX,
                ..PreCommand::default()
            },
            blank_oracle: Oracle::default(),
        }
    }

    /// The number of commands.
    pub fn len(&self) -> usize {
        self.pre.len()
    }

    /// `true` when the file has no command.
    pub fn is_empty(&self) -> bool {
        self.pre.is_empty()
    }

    /// The view of the driver over every record.
    pub fn view(&self) -> RecordView<'_> {
        RecordView {
            records: self,
            cut: None,
            future_reads: Cell::new(0),
        }
    }

    /// The view at the removal cut `k`: the oracles of commands `≥ k` and what Lean knows
    /// before commands `> k` read as blank, and every such read is counted.
    pub fn cut(&self, k: usize) -> RecordView<'_> {
        RecordView {
            records: self,
            cut: Some(k),
            future_reads: Cell::new(0),
        }
    }

    /// The oracle of command `j`, **for the comparison side only** (never for the driver).
    pub fn oracle(&self, j: usize) -> &Oracle {
        &self.oracles[j]
    }
}

/// The driver's access to the records. With a cut `k` it is the record storage as it would be
/// if commands `≥ k` had not been answered by Lean: their oracles are blank, and so is what
/// Lean knows before a command `> k`.
pub struct RecordView<'r> {
    records: &'r FileRecords,
    cut: Option<usize>,
    future_reads: Cell<u64>,
}

impl RecordView<'_> {
    /// What Lean knows before command `j`.
    pub fn pre(&self, j: usize) -> &PreCommand {
        match self.cut {
            Some(k) if j > k => {
                self.future_reads.set(self.future_reads.get() + 1);
                &self.records.blank_pre
            }
            _ => &self.records.pre[j],
        }
    }

    /// The oracle of command `j`.
    pub fn oracle(&self, j: usize) -> &Oracle {
        match self.cut {
            Some(k) if j >= k => {
                self.future_reads.set(self.future_reads.get() + 1);
                &self.records.blank_oracle
            }
            _ => &self.records.oracles[j],
        }
    }

    /// Reads of removed records so far (only a view with a cut counts them).
    pub fn future_reads(&self) -> u64 {
        self.future_reads.get()
    }

    /// The header record.
    pub fn header(&self) -> &GoldHeader {
        &self.records.header
    }
}

/// A tree text read by `canon`; the blank text of a removed record is `missing`.
pub fn read_tree_text(key: &str, i: usize, text: &str) -> Syntax {
    if text.is_empty() {
        return Syntax::Missing;
    }
    read_tree(text)
        .unwrap_or_else(|e| panic!("{key} cmd {i}: tree: {e}"))
        .syntax
}

/// The position after the whitespace and comments at `pos` (`whitespace` of the library;
/// `pos` itself when reading them fails).
pub fn after_whitespace(input: &InputContext, pos: usize) -> usize {
    let p: ParserFn = Arc::new(whitespace);
    let mut s = ParserState::new(input.input_string(), BytePos::new(pos));
    run_parser_fn(
        &p,
        input.clone(),
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        TokenTable::new(),
        &mut s,
    );
    if s.has_error() {
        pos
    } else {
        s.pos.byte_idx()
    }
}

/// A deliberate defect of the driver (planted-fault tests only). The three that read the
/// command under test get its oracle only through [`prepare_planted`], from the counted
/// [`RecordView::oracle`]; [`prepare`] itself has no access to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverFault {
    /// No fault.
    None,
    /// FAULT: the tracker elaborates the tree of command `k` before command `k` is prepared.
    ReadTreeUnderTest,
    /// FAULT (Verifier 1's `peek-alias`): for commands of this kind (read from the oracle) the
    /// driver reads the tree under test and sets `doc.verso` from it.
    PeekKind(&'static str),
    /// FAULT: the driver copies the oracle's `kind` of command `k` into the options it hands to
    /// the parser.
    CopyKind,
}

/// What the driver carries from one command to the next. Cloning it is a fork: the removal
/// gate prepares every command a second time on a clone, with the records from the command on
/// removed.
#[derive(Clone)]
pub struct DriverState<'d> {
    /// The context tracker (trees `0 … k−1` elaborated).
    pub tracker: ContextTracker,
    /// The ordered state from gold's entries, the scoped index, the constants, the snapshots.
    pub source: StateSource<'d>,
    entering: Vec<Activated>,
    /// Where the whitespace before the next command starts: the end of the header, then the
    /// end of the previous command (record `k − 1`).
    scan_from: usize,
    recovering: bool,
    leading_start: Option<BytePos>,
}

impl<'d> DriverState<'d> {
    /// The state before the first command of a file.
    pub fn new(tracker: ContextTracker, source: StateSource<'d>, header: &GoldHeader) -> Self {
        let [start, end] = header.header_range;
        DriverState {
            tracker,
            source,
            entering: Vec::new(),
            scan_from: end,
            recovering: false,
            // `leadingStartPos?` is consumed by the first token of the header; an empty header
            // leaves it to the first command.
            leading_start: (start == end).then_some(BytePos::ZERO),
        }
    }
}

/// Everything the driver hands the parser for command `k` (with the input text of the file).
#[derive(Clone, Debug)]
pub struct Prepared {
    /// The command's number.
    pub k: usize,
    /// The module parser state (position derived from record `k − 1`).
    pub state: ModuleParserState,
    /// The parser context: snapshot, options, current namespace, open declarations.
    pub context: ParserModuleContext,
    /// The open declarations as gold writes them (oldest first).
    pub open: Vec<String>,
    /// The number of scopes.
    pub depth: usize,
    /// The namespaces whose scoped entries are active.
    pub active: Vec<Name>,
    /// The namespaces command `k − 1` activated, in order.
    pub entering: Vec<Name>,
    /// The number of namespaces the file registered so far.
    pub own_namespaces: usize,
    /// The digest of the entries placed in the state for command `k`, of the in-file scoped
    /// entries registered by command `k − 1` and of the constants that entered.
    pub env_digest: u64,
    /// What a fault elaborated before the command was prepared.
    early: Option<(Syntax, CommandEffects)>,
}

impl Prepared {
    /// A digest of everything handed to the parser.
    pub fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (
            self.k,
            self.state.pos.byte_idx(),
            self.state.recovering,
            self.state.leading_start_pos.map(BytePos::byte_idx),
        )
            .hash(&mut h);
        format!(
            "{:?}|{}|{:?}|{:?}|{}|{:?}|{:?}|{}",
            self.context.options,
            self.context.curr_namespace,
            self.context.open_decls,
            self.open,
            self.depth,
            self.active,
            self.entering,
            self.own_namespaces
        )
        .hash(&mut h);
        self.env_digest.hash(&mut h);
        h.finish()
    }
}

/// **Prepares command `k`** from what Lean knows before it and nothing else: `pre` is the
/// [`PreCommand`] of record `k` (its number and state deltas; the type has no oracle field of
/// any record), the rest comes from the driver state (the tracker with trees `0 … k−1`
/// elaborated, the position after record `k − 1`). Places record `k`'s entries in the state
/// (with the tracker's activations of command `k − 1`), enters the constants the tracker has
/// declared, derives the start position, makes the snapshot and the parser context.
pub fn prepare(st: &mut DriverState<'_>, pre: &PreCommand, input: &InputContext) -> Prepared {
    let k = pre.i;
    let entering: Vec<Name> = st.entering.iter().map(|a| a.ns.clone()).collect();
    let mut h = DefaultHasher::new();
    st.source.step(pre, &entering).hash(&mut h);
    st.source.declare_consts(&st.tracker).hash(&mut h);
    let state = ModuleParserState {
        pos: BytePos::new(after_whitespace(input, st.scan_from)),
        recovering: st.recovering,
        leading_start_pos: st.leading_start,
    };
    let context = st.tracker.module_context(st.source.snapshot(&st.tracker));
    Prepared {
        k,
        state,
        context,
        open: st.tracker.open_strings(),
        depth: st.tracker.depth(),
        active: st.tracker.active_namespaces().iter().cloned().collect(),
        entering,
        own_namespaces: st.tracker.namespaces().own_len(),
        env_digest: h.finish(),
        early: None,
    }
}

/// The driver step of every gate: [`prepare`] with record `k`'s [`PreCommand`] from `view`; a
/// planted [`DriverFault`] that reads the command under test gets its oracle from the counted
/// [`RecordView::oracle`] here (so the removal test sees it), never inside [`prepare`].
pub fn prepare_planted(
    st: &mut DriverState<'_>,
    view: &RecordView<'_>,
    k: usize,
    input: &InputContext,
    fault: DriverFault,
) -> Prepared {
    let key = view.records.key.clone();
    let early = match fault {
        DriverFault::ReadTreeUnderTest => {
            let tree = read_tree_text(&key, k, &view.oracle(k).tree);
            let fx = st.tracker.elaborate(&tree);
            Some((tree, fx))
        }
        _ => None,
    };
    let mut p = prepare(st, view.pre(k), input);
    p.early = early;
    match fault {
        DriverFault::CopyKind => {
            p.context.options = p.context.options.set(
                Name::dotted("w8e.kind"),
                DataValue::OfString(view.oracle(k).kind.clone()),
            );
        }
        DriverFault::PeekKind(kind) if view.oracle(k).kind == kind => {
            let tree = read_tree_text(&key, k, &view.oracle(k).tree);
            let mut docs = Vec::new();
            doc_comments(&tree, &p.context.options, &Name::anonymous(), &mut docs);
            let verso = docs.iter().any(|d| d.actual);
            p.context.options = p
                .context
                .options
                .set(Name::dotted("doc.verso"), DataValue::OfBool(verso));
        }
        _ => {}
    }
    p
}

/// **What the driver reads of record `k` after command `k` was parsed**, and only that: the
/// tree (elaborated by the tracker), the end of the range (where the next command's
/// whitespace starts), the parse-error flag (the next command's `recovering`), and the lines
/// of the command (which in-file scoped records it registers, L4).
#[derive(Clone, Copy, Debug)]
pub struct Answer<'r> {
    /// The tree text.
    pub tree: &'r str,
    /// `range[1]`.
    pub end: usize,
    /// Lean reported a parse error for the command.
    pub parse_error: bool,
    /// The first line of the command.
    pub line: usize,
    /// The last line of the command.
    pub end_line: usize,
}

impl<'r> Answer<'r> {
    /// The answer of an oracle.
    pub fn of(o: &'r Oracle) -> Answer<'r> {
        Answer {
            tree: &o.tree,
            end: o.range[1],
            parse_error: o.has_parse_error(),
            line: o.line,
            end_line: o.end_line,
        }
    }
}

/// After command `k` was parsed: elaborates its tree, registers the in-file scoped entries it
/// registers, and carries the activations and the position to command `k + 1`.
pub fn finish(
    st: &mut DriverState<'_>,
    answer: Answer<'_>,
    prepared: Prepared,
) -> (Syntax, CommandEffects) {
    let k = prepared.k;
    let (tree, effects) = match prepared.early {
        Some(done) => done,
        None => {
            let tree = read_tree_text(st.source.key(), k, answer.tree);
            let fx = st.tracker.elaborate(&tree);
            (tree, fx)
        }
    };
    st.source.register_answered(k, answer.line, answer.end_line);
    st.entering = effects.activations.clone();
    st.scan_from = answer.end;
    st.recovering = answer.parse_error;
    st.leading_start = None;
    (tree, effects)
}

/// [`finish`] with record `k`'s answer read from `view` (counted under a cut).
pub fn finish_from(
    st: &mut DriverState<'_>,
    view: &RecordView<'_>,
    prepared: Prepared,
) -> (Syntax, CommandEffects) {
    let k = prepared.k;
    finish(st, Answer::of(view.oracle(k)), prepared)
}

/// The stand-in parser of phase 2: the interface of the engine ([`CommandParser`]), answering
/// "not implemented" for every command (no tree, no message, the position unchanged).
pub struct StandIn;

impl CommandParser for StandIn {
    fn parse_header(&self, _input: &InputContext) -> CommandOutput {
        CommandOutput {
            syntax: Syntax::Missing,
            state: ModuleParserState::default(),
            messages: Vec::new(),
            gap: None,
            deepest: 0,
        }
    }

    fn parse_command(
        &self,
        _input: &InputContext,
        _context: &ParserModuleContext,
        state: &ModuleParserState,
    ) -> CommandOutput {
        CommandOutput {
            syntax: Syntax::Missing,
            state: *state,
            messages: Vec::new(),
            gap: None,
            deepest: 0,
        }
    }
}

/// A self-test parser of the comparison step: it reads the gold file **on its own** (not
/// through the driver) and answers each command with gold's tree at the position the driver
/// gives. With `mutate_first`, the first atom of the first command's tree is changed.
pub struct EchoParser {
    by_start: HashMap<usize, (String, usize)>,
    first_start: Option<usize>,
    mutate_first: bool,
}

impl EchoParser {
    /// Reads the gold file at `path`.
    pub fn load(gold_root: &Path, path: &Path, mutate_first: bool) -> EchoParser {
        let mut file = GoldFile::open(gold_root, path);
        let mut by_start = HashMap::new();
        let mut first_start = None;
        while let Some(cmd) = file.next_command() {
            first_start.get_or_insert(cmd.range[0]);
            by_start.insert(cmd.range[0], (cmd.tree, cmd.range[1]));
        }
        EchoParser {
            by_start,
            first_start,
            mutate_first,
        }
    }
}

/// The tree with its first atom changed (a character appended), and whether there was one.
pub fn change_first_atom(stx: &Syntax) -> (Syntax, bool) {
    match stx {
        Syntax::Atom(a) => (Syntax::atom(a.info, &format!("{}\u{2063}", a.val)), true),
        Syntax::Node(n) => {
            let mut args = Vec::with_capacity(n.args.len());
            let mut done = false;
            for a in &n.args {
                if done {
                    args.push(a.clone());
                } else {
                    let (b, changed) = change_first_atom(a);
                    done = changed;
                    args.push(b);
                }
            }
            (Syntax::node(n.info, n.kind.clone(), args), done)
        }
        other => (other.clone(), false),
    }
}

impl CommandParser for EchoParser {
    fn parse_header(&self, _input: &InputContext) -> CommandOutput {
        StandIn.parse_header(_input)
    }

    fn parse_command(
        &self,
        input: &InputContext,
        _context: &ParserModuleContext,
        state: &ModuleParserState,
    ) -> CommandOutput {
        let pos = state.pos.byte_idx();
        let Some((text, end)) = self.by_start.get(&pos) else {
            return StandIn.parse_command(input, _context, state);
        };
        let mut syntax = read_tree(text)
            .unwrap_or_else(|e| panic!("echo at {pos}: {e}"))
            .syntax;
        if self.mutate_first && self.first_start == Some(pos) {
            syntax = change_first_atom(&syntax).0;
        }
        CommandOutput {
            syntax,
            state: ModuleParserState {
                pos: BytePos::new(after_whitespace(input, *end)),
                recovering: false,
                leading_start_pos: None,
            },
            messages: Vec::new(),
            gap: None,
            deepest: 0,
        }
    }
}

/// The comparison of a parser's output with gold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Outcome {
    /// The canonical text of the tree equals gold's, and so do the messages.
    Identical,
    /// The tree differs.
    Different,
    /// The tree is gold's, the parse messages are not.
    MessageMismatch,
    /// No tree, no message, the position unchanged.
    NotImplemented,
}

impl Outcome {
    /// The name in tables.
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Identical => "identical",
            Outcome::Different => "different",
            Outcome::MessageMismatch => "message mismatch",
            Outcome::NotImplemented => "not implemented",
        }
    }
}

/// The name a not-implemented outcome is counted by (decision (b) of the engine): the gap's
/// name ([`oxilean_syntax::parser::EngineGap::name`]), or `stand-in` for an output that has no
/// gap but answers nothing (the stand-in parser).
pub fn not_implemented_name(out: &CommandOutput) -> String {
    out.gap
        .as_ref()
        .map_or_else(|| "stand-in".to_owned(), |gap| gap.name())
}

/// Classifies a parser's output for command `k` against gold's record (comparison side). An
/// output with an engine gap is not implemented, whatever its tree (decision (b) of the
/// engine); so is an output without tree, message or progress.
pub fn classify(out: &CommandOutput, before: &ModuleParserState, oracle: &Oracle) -> Outcome {
    if out.gap.is_some() {
        return Outcome::NotImplemented;
    }
    if matches!(out.syntax, Syntax::Missing)
        && out.messages.is_empty()
        && out.state.pos == before.pos
    {
        return Outcome::NotImplemented;
    }
    if print(&out.syntax) != oracle.tree {
        return Outcome::Different;
    }
    let gold: Vec<&str> = oracle
        .errors
        .iter()
        .filter(|e| e.phase == "parse")
        .map(|e| e.msg.as_str())
        .collect();
    let ours: Vec<&str> = out.messages.iter().map(|m| m.data.as_str()).collect();
    if gold == ours {
        Outcome::Identical
    } else {
        Outcome::MessageMismatch
    }
}

/// A documentation comment of a tree with the reading the options predict.
pub struct DocComment {
    /// `docComment`, `docComment(plain)` (below `#guard_msgs`) or `moduleDoc`.
    pub what: &'static str,
    /// Predicted Verso.
    pub predicted: bool,
    /// Its body is a `versoCommentBody`.
    pub actual: bool,
}

/// The documentation comments of a command tree with the Verso reading predicted from the
/// options the command is parsed with (port of `verso_option_oracle.py`, rule E41 item 4):
/// `set_option … in` of the command, term and tactic levels sets the option for its last part
/// (`withSetOptionValue`, [`oxilean_syntax::env::context::set_option_value`]).
pub fn doc_comments(stx: &Syntax, options: &Options, parent: &Name, out: &mut Vec<DocComment>) {
    use oxilean_syntax::env::context::{
        doc_comment_is_verso, module_doc_is_verso, set_option_value,
    };
    let Syntax::Node(node) = stx else { return };
    let kind = &node.kind;
    let k = kind.to_string();
    let verso_body = || {
        node.args
            .iter()
            .any(|c| c.get_kind().to_string() == "Lean.Parser.Command.versoCommentBody")
    };
    if k == "Lean.Parser.Command.docComment" {
        let plain = parent.to_string() == "Lean.guardMsgsCmd";
        out.push(DocComment {
            what: if plain {
                "docComment(plain)"
            } else {
                "docComment"
            },
            predicted: !plain && doc_comment_is_verso(options),
            actual: verso_body(),
        });
    } else if k == "Lean.Parser.Command.moduleDoc" {
        out.push(DocComment {
            what: "moduleDoc",
            predicted: module_doc_is_verso(options),
            actual: verso_body(),
        });
    }
    let n = node.args.len();
    let with_option: Option<Options> =
        if (k == "Lean.Parser.Term.set_option" || k == "Lean.Parser.Tactic.set_option") && n >= 6 {
            Some(set_option_value(options, &node.args[1], &node.args[3]))
        } else if k == "Lean.Parser.Command.in"
            && n == 3
            && node.args[0].get_kind().to_string() == "Lean.Parser.Command.set_option"
        {
            let so = &node.args[0];
            Some(set_option_value(options, so.get_arg(1), so.get_arg(3)))
        } else {
            None
        };
    let child_parent = if k == "null" { parent } else { kind };
    for (j, c) in node.args.iter().enumerate() {
        match &with_option {
            Some(o) if j + 1 == n => doc_comments(c, o, child_parent, out),
            _ => doc_comments(c, options, child_parent, out),
        }
    }
}
