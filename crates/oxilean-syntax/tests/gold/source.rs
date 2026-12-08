//! **The environment the mode-G driver hands the parser** ([`StateSource`]): per file, the
//! ordered state of task 2.1 built from gold's entries (header sets, then `akind_add` /
//! `akind_del` per record), with the in-file entries placed by the **tracker's** activations of
//! the command before (exact namespace names, Lean's activation order), the scoped index, the
//! parser-typed constants, and a [`StateEnv`] over them whose namespaces and declarations are the
//! tracker's.
//!
//! # Parsers
//!
//! Every entry (header, command, scoped activation) gets the parser of its record from the
//! file's [`CompiledParsers`]: the information the crate's compiler computes, a stand-in
//! function (W8 leftovers, L1). An entry whose parser cannot be built is not filed and is
//! counted ([`StateSource::filing_failures`]).
//!
//! # Parser-typed constants (L3)
//!
//! The constant table of the environment view holds the `const` records of the toolchain and
//! Mathlib dumps of the modules the file loads (`has_data`), and the file's own constants (its
//! per-file dump's `const` records, else the Mathlib environment's of its module) from the
//! command on before which the context tracker has declared them (`env.contains`, from the
//! trees of the earlier commands).
//!
//! # The file's own scoped entries (L4)
//!
//! In Lean an entry of a `scoped` registration exists in the scoped index from the command that
//! registers it. The driver learns which command that is from the record's position: a record of
//! the per-file dump names the line of the command that added it (`cmd_line`), a record of the
//! environment dump the lines of its declaration (`line`, `end_line`, in the file `file`). After
//! command `k` was parsed, [`StateSource::register_answered`] enters every pending entry whose
//! position lies in command `k`'s lines (the only oracle fields it reads are those lines, of the
//! command already answered). [`StateSource::step`] then checks the rule against gold: an entry
//! gold lists right after its registering command was active at once (its namespace was open);
//! one gold names later came in through an activation and is checked like an imported one; one
//! gold names **before** its registering command would refute the rule (counted).

use super::builder::{CompiledParsers, InfoPlant, RecordOrigin};
use super::dump::{spec_of, DumpRoot, FileDump, RawParser, Resolution, Source};
use super::headers::{BuiltHeader, HeaderCache, HeaderEntry, HeaderMode};
use super::reader::{split_entry, GoldHeader, PreCommand, SetCache};
use oxilean_syntax::env::{
    ActiveParser, CategoryDecl, ConstTable, ContextTracker, Declarations, EntryScope, EntryTier,
    OrderedState, ParserConstInfo, Placed, ScopedIndex, ScopedItem, StateEnv,
};
use oxilean_syntax::grammar::Record;
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::EnvRef;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// The `const` records of a dump file (`core.consts.jsonl`, `mathlib.consts.jsonl`, or the
/// `const` lines of a per-file dump).
pub fn const_records(path: &Path) -> Vec<(Name, ParserConstInfo)> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| l.contains("\"type\":\"const\""))
        .filter_map(|l| match Record::from_json_line(l) {
            Ok(Record::Const(c)) => Some((
                c.name.clone(),
                ParserConstInfo {
                    module: Some(c.module.clone()),
                    is_descr: c.is_descr(),
                    leading: c.is_leading(),
                },
            )),
            Ok(_) => None,
            Err(e) => panic!("{}: {e}", path.display()),
        })
        .collect()
}

/// The `const` records of the toolchain and Mathlib dumps.
pub fn environment_consts(dump: &DumpRoot) -> Vec<(Name, ParserConstInfo)> {
    ["core", "mathlib"]
        .iter()
        .flat_map(|e| const_records(&dump.root.join(format!("{e}.consts.jsonl"))))
        .collect()
}

/// A planted defect of the constant table (fault tests only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstPlant {
    /// No fault.
    None,
    /// FAULT: the file's own constants are known from the first command on.
    OwnFromStart,
    /// FAULT: the environment view gets an empty constant table (the driver before W8
    /// leftovers L3).
    Empty,
}

/// The parser-typed constants of one file: the imported ones, and the file's own with the rule
/// of their declaration.
#[derive(Clone)]
pub struct FileConsts {
    imported: ConstTable,
    own: Vec<(Name, ParserConstInfo)>,
}

impl FileConsts {
    /// The constants of the file `key` with module order `order` (`env`: the environment
    /// dumps' records, [`environment_consts`]).
    pub fn of_file(
        dump: &DumpRoot,
        env: &[(Name, ParserConstInfo)],
        key: &str,
        header: &GoldHeader,
        order: &ModuleOrder,
    ) -> FileConsts {
        let mut imported = ConstTable::new();
        for (name, info) in env {
            if info
                .module
                .as_ref()
                .is_some_and(|m| order.get(m).is_some_and(|i| i.has_data))
            {
                imported.insert(name.clone(), info.clone());
            }
        }
        let local = dump.local_path(key);
        let own = if local.exists() {
            const_records(&local)
        } else {
            let main = Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous());
            env.iter()
                .filter(|(_, i)| i.module.as_ref() == Some(&main))
                .cloned()
                .collect()
        };
        FileConsts { imported, own }
    }

    /// No constants (unit tests of the driver).
    pub fn none() -> FileConsts {
        FileConsts {
            imported: ConstTable::new(),
            own: Vec::new(),
        }
    }
}

/// Activation checks of one record ([`StateSource::step`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct ActivationCheck {
    /// Scoped entries gold added (imported, or of the file and registered before) whose
    /// namespace the tracker did not activate at the command before.
    pub missed: u64,
    /// Namespaces the tracker activated at the command before that have scoped entries not
    /// active before, of which gold added none.
    pub wrong: u64,
    /// Activations of the command before checked.
    pub checked: u64,
    /// In-file scoped entries gold added right after their registering command (active at
    /// once: their namespace was open).
    pub active_at_registration: u64,
    /// Of the entries checked against the activations, those of the file itself.
    pub in_file_checked: u64,
    /// In-file scoped entries gold added before their registering command (refutes the rule).
    pub named_before_registration: u64,
}

/// Where the registration of an in-file scoped record is, by its position.
#[derive(Clone, Debug)]
pub enum RegisteredAt {
    /// The line of the command that added it (per-file dump: `cmd_line`).
    CommandLine(usize),
    /// The lines of its declaration (environment dump: `line`, `end_line`).
    Declaration(usize, usize),
    /// The record gives no position in this file (the reason).
    Unknown(&'static str),
}

impl RegisteredAt {
    fn of(raw: &RawParser, key: &str, from_file_dump: bool) -> RegisteredAt {
        if from_file_dump {
            if let Some(l) = raw.cmd_line {
                return RegisteredAt::CommandLine(l);
            }
        }
        // The environment dump writes the file relative to its package's source root
        // (`Batteries/Tactic/Init.lean`), gold's key relative to the corpus root
        // (`batteries/Batteries/Tactic/Init.lean`): the same file when the key ends with it.
        let same_file =
            |f: &str| f == key || key.strip_suffix(f).is_some_and(|dir| dir.ends_with('/'));
        match (raw.line, raw.file.as_deref()) {
            (Some(l), Some(f)) if same_file(f) => {
                RegisteredAt::Declaration(l, raw.end_line.unwrap_or(l))
            }
            (Some(_), _) => RegisteredAt::Unknown("the declaration is in another file"),
            (None, _) => RegisteredAt::Unknown("the record has no line"),
        }
    }

    /// Whether a command of lines `line ..= end_line` holds the position.
    fn within(&self, line: usize, end_line: usize) -> bool {
        match *self {
            RegisteredAt::CommandLine(l) => line <= l && l <= end_line,
            RegisteredAt::Declaration(a, b) => line <= a && b <= end_line,
            RegisteredAt::Unknown(_) => false,
        }
    }
}

/// An in-file scoped entry: its namespace, its place, its position, and the command that
/// registered it (once known).
#[derive(Clone, Debug)]
pub struct InFileEntry {
    ns: Name,
    placed: Placed,
    at: RegisteredAt,
    by: Option<usize>,
}

/// Registration counts of a file ([`StateSource::register_answered`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct RegistrationCounts {
    /// In-file scoped records of the file.
    pub records: u64,
    /// Entered into the scoped index at their registering command.
    pub registered: u64,
    /// Records whose position lies in more than one command.
    pub ambiguous: u64,
}

/// The ordered state of one file from gold's entries, in-file entries placed by the tracker's
/// activations. Cloning shares the file's dump view and module order.
#[derive(Clone)]
pub struct StateSource<'d> {
    /// The file's view of the grammar dump.
    pub fd: Rc<RefCell<FileDump<'d>>>,
    dump: &'d DumpRoot,
    key: Arc<str>,
    /// The state of the current command.
    pub state: OrderedState,
    /// The file's module order.
    pub order: Rc<ModuleOrder>,
    /// The scoped registrations per namespace: the loaded modules' (by module order) and the
    /// file's own registered so far (after every imported module).
    pub scoped: Arc<ScopedIndex>,
    /// The file's own scoped entries by (category, declaration).
    in_file: Arc<HashMap<(Name, Name), InFileEntry>>,
    /// Entries registered by the command answered last (read by the next [`Self::step`]).
    just_registered: Vec<(Name, Name)>,
    /// The registration counts so far.
    pub registrations: RegistrationCounts,
    /// The parser-typed constants of the environment view.
    pub consts: Arc<ConstTable>,
    own_consts: Arc<Vec<(Name, ParserConstInfo)>>,
    /// The file's own constants entered so far.
    pub own_consts_known: u64,
    const_plant: ConstPlant,
    main_module: Name,
    /// The file's builder of parsers.
    pub builder: Arc<CompiledParsers>,
    /// Entries gold lists that no record resolves.
    pub unresolved: u64,
    /// Entries whose parser could not be built (not filed).
    pub filing_failures: u64,
    /// The activation checks of the last record stepped.
    pub last_check: ActivationCheck,
    /// The scoped activations of the snapshots that failed to build a parser (R18).
    pub activation_failures: Arc<std::sync::atomic::AtomicU64>,
    /// Entries filed since the last [`StateSource::take_filings`] whose record had not been
    /// looked up in a state's tables yet (I3).
    new_filings: Vec<(RecordOrigin, Name, Name)>,
    /// The file's own records already looked up (I3).
    file_filed: Arc<std::collections::HashSet<(Name, Name)>>,
}

impl<'d> StateSource<'d> {
    /// The state after the header of the file `key`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dump: &'d DumpRoot,
        key: &str,
        header: &GoldHeader,
        order: ModuleOrder,
        consts: FileConsts,
        const_plant: ConstPlant,
        info_plant: InfoPlant,
        sets: &mut SetCache,
    ) -> StateSource<'d> {
        let fd = dump.file(key);
        let main_module = Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous());
        let mut index = ScopedIndex::new();
        let mut own: Vec<&RawParser> = Vec::new();
        for raw in dump.core.parsers.iter().chain(dump.mathlib.parsers.iter()) {
            let Some(ns) = raw.ns.as_ref().filter(|_| raw.scope == "scoped") else {
                continue;
            };
            if raw.reg_module == main_module {
                // The file's own scoped syntax, as the Mathlib environment holds it.
                own.push(raw);
                continue;
            }
            if !order.get(&raw.reg_module).is_some_and(|m| m.has_data) {
                continue;
            }
            index.add_imported(
                ns.clone(),
                Placed {
                    item: ScopedItem::Parser(Arc::new(spec_of(raw))),
                    module: module_pos(&raw.reg_module, &order),
                    index: raw.reg_index.unwrap_or(0),
                },
            );
        }
        // The file's own scoped entries enter the index at their registering command (L4).
        let mut in_file = HashMap::new();
        let local_scoped = fd.local.as_ref().map(|l| {
            l.parsers
                .iter()
                .filter(|r| r.scope == "scoped")
                .collect::<Vec<_>>()
        });
        let from_file_dump = local_scoped.is_some();
        if let Some(local) = local_scoped.or(Some(own)) {
            for raw in local {
                if let Some(ns) = &raw.ns {
                    in_file.insert(
                        (raw.cat.clone(), raw.decl.clone()),
                        InFileEntry {
                            ns: ns.clone(),
                            placed: Placed {
                                item: ScopedItem::Parser(Arc::new(spec_of(raw))),
                                module: u32::MAX,
                                index: raw.reg_index.unwrap_or(0),
                            },
                            at: RegisteredAt::of(raw, key, from_file_dump),
                            by: None,
                        },
                    );
                }
            }
        }
        let builder = Arc::new(CompiledParsers::for_file(
            dump,
            fd.grammar(),
            &order,
            info_plant,
        ));
        let records = in_file.len() as u64;
        let mut src = StateSource {
            fd: Rc::new(RefCell::new(fd)),
            dump,
            key: Arc::from(key),
            state: OrderedState::new(),
            order: Rc::new(order),
            scoped: Arc::new(index),
            in_file: Arc::new(in_file),
            just_registered: Vec::new(),
            registrations: RegistrationCounts {
                records,
                ..RegistrationCounts::default()
            },
            consts: Arc::new(match const_plant {
                ConstPlant::Empty => ConstTable::new(),
                _ => consts.imported,
            }),
            own_consts: Arc::new(match const_plant {
                ConstPlant::Empty => Vec::new(),
                _ => consts.own,
            }),
            own_consts_known: 0,
            const_plant,
            main_module,
            builder,
            unresolved: 0,
            filing_failures: 0,
            last_check: ActivationCheck::default(),
            activation_failures: Arc::default(),
            new_filings: Vec::new(),
            file_filed: Arc::default(),
        };
        // The header state (I5): from the pass's cache of header states when one with the same
        // categories and entries in the same order was built, re-stamped with this file's times.
        let categories: Vec<(Name, CategoryDecl)> = header
            .categories
            .iter()
            .map(|cat| src.category_decl(cat))
            .collect();
        let entries: Vec<HeaderEntry> = sets
            .get("_allkindsets", &header.allkindset)
            .iter()
            .filter_map(|entry| src.resolve_header(entry))
            .collect();
        let mut cache = std::mem::replace(&mut sets.headers, HeaderCache::new(HeaderMode::Off, 0));
        let built = cache.serve(
            &categories,
            &entries,
            (&header.allkindset, &header.tokenset),
            &mut || {
                let mut fresh = src.clone();
                for (name, decl) in &categories {
                    fresh.state.add_category(name.clone(), decl.clone());
                }
                for e in &entries {
                    fresh.file_entry(e.tier, &e.cat, &e.decl, e.leading, e.prio);
                }
                src.new_filings.append(&mut fresh.new_filings);
                BuiltHeader {
                    state: fresh.state,
                    filing_failures: fresh.filing_failures,
                }
            },
        );
        sets.headers = cache;
        src.state = built.state;
        src.filing_failures += built.filing_failures;
        src
    }

    /// The digest of what the header build gives the file (I5, the proof gate of the header
    /// cache): the entries in order (time, category, declaration, leading, priority, and the
    /// information: first tokens, collected tokens, kinds), the token table and counts, the
    /// kinds, the categories with their declarations and table lists, the active scopes, the
    /// scoped index (namespaces, places, items), the filing failures and the constants (every
    /// constant of `env` looked up in the table, and the file's own).
    pub fn header_digest(&self, env: &[(Name, ParserConstInfo)]) -> u64 {
        let mut h = DefaultHasher::new();
        let st = &self.state;
        for (tier, a) in st.entries() {
            (format!("{tier:?}"), &a.cat, &a.decl, a.leading, a.prio).hash(&mut h);
            let info = &a.parser.info;
            format!("{:?}", info.first_tokens).hash(&mut h);
            for t in info.tokens() {
                t.to_string().hash(&mut h);
            }
            let mut kinds: Vec<String> = info.kinds().iter().map(|k| k.to_string()).collect();
            kinds.sort();
            kinds.hash(&mut h);
        }
        st.token_table().values().hash(&mut h);
        st.token_counts().hash(&mut h);
        let mut kinds: Vec<(String, u32)> = st
            .kind_counts()
            .iter()
            .map(|(k, n)| (k.to_string(), *n))
            .collect();
        kinds.sort();
        kinds.hash(&mut h);
        for (name, decl) in st.categories() {
            (name, format!("{decl:?}")).hash(&mut h);
        }
        for (name, cat) in st.tables() {
            name.hash(&mut h);
            let t = &cat.tables;
            let names = |l: &[oxilean_syntax::parser::TableEntry]| -> Vec<String> {
                l.iter().map(|e| e.decl_name.to_string()).collect()
            };
            let mut lists: Vec<(String, Vec<String>)> = Vec::new();
            for (k, l) in t.leading_table.iter() {
                lists.push((format!("L{k}"), names(l)));
            }
            for (k, l) in t.trailing_table.iter() {
                lists.push((format!("T{k}"), names(l)));
            }
            lists.sort();
            lists.hash(&mut h);
            names(&t.leading_parsers).hash(&mut h);
            names(&t.trailing_parsers).hash(&mut h);
            let mut kinds: Vec<String> = cat.kinds.iter().map(|k| k.to_string()).collect();
            kinds.sort();
            kinds.hash(&mut h);
        }
        st.active_scopes().hash(&mut h);
        for ns in self.scoped.namespaces() {
            ns.hash(&mut h);
            for p in self.scoped.entries(ns) {
                (p.module, p.index, format!("{:?}", p.item)).hash(&mut h);
            }
        }
        self.filing_failures.hash(&mut h);
        self.unresolved.hash(&mut h);
        for (name, _) in env {
            (name, self.consts.get(name).map(|i| format!("{i:?}"))).hash(&mut h);
        }
        for (name, info) in self.own_consts.iter() {
            (name, format!("{info:?}")).hash(&mut h);
        }
        h.finish()
    }

    /// The declaration of a gold category from the dump (`addParserCategory`; every category
    /// gold names has a record, gate 2).
    fn category_decl(&self, cat: &str) -> (Name, CategoryDecl) {
        let name = Name::from_display(cat).expect("a category");
        let decl = self
            .fd
            .borrow()
            .category_decl(&name)
            .unwrap_or_else(|| panic!("category {cat} has no record in the dump"));
        (name, decl)
    }

    /// The gold key of the file.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The position of a module in the file's order (unknown modules after every known one).
    pub fn module_pos(&self, m: &Name) -> u32 {
        module_pos(m, &self.order)
    }

    /// Files the entry with the parser of its record; a parser that cannot be built is counted
    /// and the entry is not filed.
    fn file_entry(&mut self, tier: EntryTier, cat: &Name, decl: &Name, leading: bool, prio: u32) {
        match self.builder.parser(cat, decl) {
            Ok(parser) => {
                self.state
                    .insert(
                        tier,
                        ActiveParser {
                            cat: cat.clone(),
                            decl: decl.clone(),
                            leading,
                            prio,
                            parser,
                        },
                    )
                    .unwrap_or_else(|e| panic!("{}: {e}", self.key));
                if let Some(origin) = self.builder.origin(cat, decl) {
                    let looked_up = match origin {
                        RecordOrigin::File => {
                            self.file_filed.contains(&(cat.clone(), decl.clone()))
                        }
                        o => self.builder.base().was_filed(o, cat, decl),
                    };
                    if !looked_up {
                        self.new_filings.push((origin, cat.clone(), decl.clone()));
                    }
                }
            }
            Err(_) => self.filing_failures += 1,
        }
    }

    /// The first filings since the last call (each record once per pass, a file's own once per
    /// file), looked up in the current state's tables: (origin, category, declaration, where
    /// the tables hold it). Called by the measuring path only, so that a fork's filings (the
    /// removal check's) mark nothing.
    pub fn take_filings(&mut self) -> Vec<(RecordOrigin, Name, Name, Option<String>)> {
        let pending = std::mem::take(&mut self.new_filings);
        let mut out = Vec::new();
        for (origin, cat, decl) in pending {
            let first = match origin {
                RecordOrigin::File => {
                    Arc::make_mut(&mut self.file_filed).insert((cat.clone(), decl.clone()))
                }
                o => self.builder.base().first_filing(o, &cat, &decl),
            };
            if first {
                let at = super::reference::filed_in_state(&self.state, &cat, &decl);
                out.push((origin, cat, decl, at));
            }
        }
        out
    }

    fn resolve_header(&mut self, entry: &str) -> Option<HeaderEntry> {
        let (cat, decl) = split_entry(entry);
        let cat = Name::from_display(cat).expect("a category");
        let decl = Name::from_display(decl).expect("a name");
        let Some(r) = self.fd.borrow_mut().resolve(&cat, &decl, Resolution::Decl) else {
            self.unresolved += 1;
            return None;
        };
        let spec = r.spec.as_ref().expect("a registration");
        let reg_index = spec.reg_index.unwrap_or(0);
        let tier = if spec.builtin {
            EntryTier::Builtin {
                module: self
                    .dump
                    .core_modules
                    .get(&spec.reg_module)
                    .copied()
                    .unwrap_or(u32::MAX),
                reg_index,
            }
        } else {
            EntryTier::Imported {
                module: self.module_pos(&spec.reg_module),
                reg_index,
            }
        };
        let origin = self.builder.origin(&cat, &decl);
        Some(HeaderEntry {
            tier,
            cat,
            decl,
            leading: spec.leading,
            prio: spec.prio,
            origin,
        })
    }

    /// After command `k` (lines `line ..= end_line`) was answered: every in-file scoped entry
    /// whose position lies in it is registered (enters the scoped index); an entry registered
    /// by an earlier command whose position lies in this one too is counted as ambiguous.
    pub fn register_answered(&mut self, k: usize, line: usize, end_line: usize) {
        let hits: Vec<(Name, Name)> = self
            .in_file
            .iter()
            .filter(|(_, e)| e.at.within(line, end_line))
            .map(|(key, _)| key.clone())
            .collect();
        for key in hits {
            let entries = Arc::make_mut(&mut self.in_file);
            let Some(e) = entries.get_mut(&key) else {
                continue;
            };
            if e.by.is_some() {
                self.registrations.ambiguous += 1;
                continue;
            }
            e.by = Some(k);
            let (ns, placed) = (e.ns.clone(), e.placed.clone());
            Arc::make_mut(&mut self.scoped).add_in_file(ns, placed);
            self.registrations.registered += 1;
            self.just_registered.push(key);
        }
    }

    /// The in-file scoped records no command registered, with the reason their position gives.
    pub fn unregistered(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .in_file
            .iter()
            .filter(|(_, e)| e.by.is_none())
            .map(|((cat, decl), e)| format!("{}\t{cat}:{decl}\t{:?}", self.key, e.at))
            .collect();
        out.sort();
        out
    }

    /// Enters the file's own constants the tracker has declared (from the trees of the earlier
    /// commands) into the constant table; a digest of what entered.
    pub fn declare_consts(&mut self, tracker: &ContextTracker) -> u64 {
        let mut h = DefaultHasher::new();
        let from_start = self.const_plant == ConstPlant::OwnFromStart;
        let ready: Vec<(Name, ParserConstInfo)> = self
            .own_consts
            .iter()
            .filter(|(name, _)| from_start || tracker.declarations().contains(name))
            .cloned()
            .collect();
        if ready.is_empty() {
            return 0;
        }
        let consts = Arc::make_mut(&mut self.consts);
        for (name, info) in &ready {
            if !consts.contains(name) {
                consts.insert(
                    name.clone(),
                    ParserConstInfo {
                        module: None,
                        ..info.clone()
                    },
                );
                self.own_consts_known += 1;
                name.hash(&mut h);
            }
        }
        Arc::make_mut(&mut self.own_consts).retain(|(n, _)| !ready.iter().any(|(r, _)| r == n));
        h.finish()
    }

    /// Applies record `pre`'s entries: removed ones, then added ones at
    /// `InFile { step: i, activation, module, index }`, `activation` being the position of the
    /// entry's namespace among `entering` (the tracker's activations of command `i − 1`).
    /// Checks the in-file registrations against gold (see the module documentation). Returns a
    /// digest of what was placed.
    pub fn step(&mut self, pre: &PreCommand, entering: &[Name]) -> u64 {
        let mut h = DefaultHasher::new();
        let just = std::mem::take(&mut self.just_registered);
        for key in &just {
            (4u8, key).hash(&mut h);
        }
        // Namespaces the tracker activated whose registered entries are not all active yet.
        let pending: Vec<&Name> = entering
            .iter()
            .filter(|ns| {
                self.scoped.entries(ns).iter().any(|p| {
                    matches!(&p.item, ScopedItem::Parser(spec)
                        if !self.state.contains(&spec.cat, &spec.decl))
                })
            })
            .collect();
        let mut check = ActivationCheck {
            checked: entering.len() as u64,
            ..ActivationCheck::default()
        };
        let mut added_ns: Vec<Name> = Vec::new();
        for entry in &pre.akind_del {
            let (cat, decl) = split_entry(entry);
            let cat = Name::from_display(cat).expect("a category");
            let decl = Name::from_display(decl).expect("a name");
            self.state.remove(&cat, &decl).ok();
            (0u8, entry).hash(&mut h);
        }
        for cat in &pre.cat_del {
            self.state
                .remove_category(&Name::from_display(cat).expect("a category"));
            (2u8, cat).hash(&mut h);
        }
        for cat in &pre.cat_add {
            let (name, decl) = self.category_decl(cat);
            self.state.add_category(name, decl);
            (3u8, cat).hash(&mut h);
        }
        for entry in &pre.akind_add {
            let (cat, decl) = split_entry(entry);
            let cat = Name::from_display(cat).expect("a category");
            let decl = Name::from_display(decl).expect("a name");
            let Some(r) = self.fd.borrow_mut().resolve(&cat, &decl, Resolution::Decl) else {
                self.unresolved += 1;
                continue;
            };
            let spec = r.spec.as_ref().expect("a registration");
            if let EntryScope::Scoped(ns) = &spec.scope {
                let key = (cat.clone(), decl.clone());
                let own = self.in_file.get(&key).map(|e| e.by.is_some());
                match own {
                    _ if just.contains(&key) => check.active_at_registration += 1,
                    Some(false) => {
                        // Named before its registering command: the rule is refuted for it.
                        // It enters the index now so that the state stays Lean's.
                        check.named_before_registration += 1;
                        let entries = Arc::make_mut(&mut self.in_file);
                        if let Some(e) = entries.get_mut(&key) {
                            e.by = Some(pre.i);
                            let (ns, placed) = (e.ns.clone(), e.placed.clone());
                            Arc::make_mut(&mut self.scoped).add_in_file(ns, placed);
                        }
                    }
                    _ => {
                        if own.is_some() {
                            check.in_file_checked += 1;
                        }
                        if !entering.contains(ns) {
                            check.missed += 1;
                        }
                        added_ns.push(ns.clone());
                    }
                }
            }
            let activation = match &spec.scope {
                EntryScope::Scoped(ns) => entering
                    .iter()
                    .position(|a| a == ns)
                    .unwrap_or(entering.len()),
                _ => entering.len(),
            };
            let tier = EntryTier::InFile {
                step: u32::try_from(pre.i).unwrap_or(u32::MAX),
                activation: u32::try_from(activation).unwrap_or(u32::MAX),
                module: if r.source == Source::File {
                    u32::MAX
                } else {
                    self.module_pos(&spec.reg_module)
                },
                index: spec.reg_index.unwrap_or(0),
            };
            self.state.remove(&cat, &decl).ok();
            self.file_entry(tier, &cat, &decl, spec.leading, spec.prio);
            (1u8, entry, tier).hash(&mut h);
        }
        check.wrong = pending.iter().filter(|ns| !added_ns.contains(ns)).count() as u64;
        self.last_check = check;
        h.finish()
    }

    /// A snapshot over the current state whose scoped index is `scoped` and whose activated
    /// namespaces are `active` (the planted fault of the `open … in` reference only).
    pub fn snapshot_with_scoped(
        &self,
        tracker: &ContextTracker,
        active: &[Name],
        scoped: Arc<ScopedIndex>,
    ) -> EnvRef {
        let mut state = self.state.clone();
        state.set_active_scopes(active.iter().cloned().collect());
        let mut env = StateEnv::new(
            state,
            scoped,
            tracker.namespaces().clone(),
            self.consts.clone(),
            self.main_module.clone(),
            self.builder.clone(),
        );
        env.decls = Some(tracker.declarations().clone());
        Arc::new(env.with_activation_failures(self.activation_failures.clone()))
    }

    /// The environment snapshot over the current state with the tracker's namespaces and
    /// declarations.
    pub fn snapshot(&self, tracker: &ContextTracker) -> EnvRef {
        let mut state = self.state.clone();
        state.set_active_scopes(tracker.active_namespaces().clone());
        let mut env = StateEnv::new(
            state,
            self.scoped.clone(),
            tracker.namespaces().clone(),
            self.consts.clone(),
            self.main_module.clone(),
            self.builder.clone(),
        );
        env.decls = Some(tracker.declarations().clone());
        Arc::new(env.with_activation_failures(self.activation_failures.clone()))
    }
}

/// The position of a module in an order (unknown modules after every known one).
pub fn module_pos(m: &Name, order: &ModuleOrder) -> u32 {
    order
        .position(m)
        .map_or(u32::MAX - 1, |p| u32::try_from(p).unwrap_or(u32::MAX - 1))
}
