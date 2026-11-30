//! The syntax environment (D1): the token table, the tables of leading and
//! trailing notations, and the scope state that decides which notations are
//! active.
//!
//! The scope model is Lean's (`Lean/ScopedEnvExtension.lean`): the active
//! state is a stack of levels. A global notation is added to every level; a
//! scoped one is stored under its namespace and added to every level where
//! that namespace is activated (and to any level that activates it later); a
//! local one is added to the top level only. Pushing a level copies the top;
//! popping drops it, which restores the previous activations, locals and
//! tokens exactly. A token exists only while a builtin form or an active
//! notation declares it.
//!
//! The environment is cheap to clone: a frozen, shared base layer (the core
//! notations, or core plus every global notation of a corpus) and small
//! copy-on-write overlays per level.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::reader::read_command;
use super::types::{NotationDef, NotationError, NotationScope, Origin, ReadCommand};

/// A notation as registered: the definition and its registration serial
/// (earlier registrations win ties).
#[derive(Clone, Debug)]
pub struct Registered {
    /// The definition.
    pub def: Arc<NotationDef>,
    /// The registration order within the environment.
    pub serial: u64,
}

/// The tokens that start with one character, longest first, each with the
/// number of declarations that use it.
type TokenBucket = Vec<(Box<[char]>, usize)>;

/// Longest-match token table: tokens grouped by their first character,
/// longest first.
#[derive(Clone, Debug, Default)]
pub struct TokenTable {
    by_first: HashMap<char, TokenBucket>,
}

impl TokenTable {
    /// Add one occurrence of `token` (a token stays while any declaration of
    /// it remains).
    fn add(&mut self, token: &str) {
        let chars: Box<[char]> = token.chars().collect();
        let Some(&first) = chars.first() else {
            return;
        };
        let bucket = self.by_first.entry(first).or_default();
        if let Some(slot) = bucket.iter_mut().find(|(t, _)| *t == chars) {
            slot.1 += 1;
            return;
        }
        bucket.push((chars, 1));
        bucket.sort_by_key(|t| std::cmp::Reverse(t.0.len()));
    }
    /// The length (in chars) of the longest token that `input` starts with.
    pub fn longest_match(&self, input: &[char]) -> Option<usize> {
        let first = input.first()?;
        self.by_first
            .get(first)?
            .iter()
            .find(|(t, _)| input.starts_with(t))
            .map(|(t, _)| t.len())
    }
    /// Whether `token` is in the table.
    pub fn contains(&self, token: &str) -> bool {
        let chars: Vec<char> = token.chars().collect();
        chars.first().is_some_and(|first| {
            self.by_first
                .get(first)
                .is_some_and(|bucket| bucket.iter().any(|(t, _)| **t == *chars))
        })
    }
    /// Every token, sorted.
    pub fn tokens(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .by_first
            .values()
            .flatten()
            .map(|(t, _)| t.iter().collect())
            .collect();
        out.sort();
        out
    }
}

/// One layer of tables.
#[derive(Clone, Debug, Default)]
pub struct Tables {
    tokens: TokenTable,
    leading: HashMap<String, Vec<Registered>>,
    trailing: HashMap<String, Vec<Registered>>,
}

impl Tables {
    fn insert(&mut self, reg: &Registered) {
        for atom in reg.def.atoms() {
            for text in &atom.texts {
                self.tokens.add(text);
            }
        }
        if let Some(atom) = reg.def.index_atom() {
            let table = if reg.def.is_trailing() {
                &mut self.trailing
            } else {
                &mut self.leading
            };
            for key in &atom.keys {
                let bucket = table.entry(key.clone()).or_default();
                if !bucket.iter().any(|r| r.serial == reg.serial) {
                    bucket.push(reg.clone());
                }
            }
        }
    }
    fn merge(&mut self, other: &Tables) {
        for bucket in other.tokens.by_first.values() {
            for (t, n) in bucket {
                let text: String = t.iter().collect();
                for _ in 0..*n {
                    self.tokens.add(&text);
                }
            }
        }
        for (key, regs) in &other.leading {
            self.leading
                .entry(key.clone())
                .or_default()
                .extend(regs.iter().cloned());
        }
        for (key, regs) in &other.trailing {
            self.trailing
                .entry(key.clone())
                .or_default()
                .extend(regs.iter().cloned());
        }
    }
}

/// A simple `open` of a namespace (Lean's `OpenDecl.simple ns except`):
/// what later `open` commands resolve names against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDecl {
    /// The namespace opened.
    pub namespace: String,
    /// The names `hiding` left out.
    pub except: Vec<String>,
}

/// One scope level.
#[derive(Clone, Debug, Default)]
struct Level {
    overlay: Arc<Tables>,
    active: Arc<BTreeSet<String>>,
    namespace: String,
    /// The simple opens of this level, most recent first (Lean's
    /// `Scope.openDecls`).
    opens: Arc<Vec<OpenDecl>>,
}

/// The syntax environment (see the module documentation).
#[derive(Clone, Debug)]
pub struct SyntaxEnv {
    base: Arc<Tables>,
    levels: Vec<Level>,
    scoped: Arc<HashMap<String, Vec<Registered>>>,
    serial: u64,
    /// The namespaces known to exist (Lean's `isNamespace`): those entered
    /// with `namespace`, those a scoped notation is stored under, and the
    /// prefixes of declared names (see [`SyntaxEnv::register_namespace`]).
    namespaces: Arc<BTreeSet<String>>,
}

impl Default for SyntaxEnv {
    fn default() -> Self {
        Self::empty()
    }
}

impl SyntaxEnv {
    /// An environment with no tokens and no notations.
    pub fn empty() -> Self {
        SyntaxEnv {
            base: Arc::new(Tables::default()),
            levels: vec![Level::default()],
            scoped: Arc::new(HashMap::new()),
            serial: 0,
            namespaces: Arc::new(BTreeSet::new()),
        }
    }
    /// The core environment: OxiLean's builtin tokens and Lean core's
    /// term-level notations. Built once per process.
    pub fn core() -> SyntaxEnv {
        super::core_table::core_env().clone()
    }
    fn top(&self) -> &Level {
        // `levels` is never empty: `pop_scope` keeps the outermost level.
        &self.levels[self.levels.len() - 1]
    }
    fn top_mut(&mut self) -> &mut Level {
        let last = self.levels.len() - 1;
        &mut self.levels[last]
    }
    /// Add a token that a builtin form declares (it never goes away).
    pub fn add_builtin_token(&mut self, token: &str) {
        for level in &mut self.levels {
            Arc::make_mut(&mut level.overlay).tokens.add(token);
        }
    }
    /// Read one command and register it (D4). OxiLean's own notation
    /// commands go through this function as well.
    pub fn add_command(&mut self, text: &str) -> Result<Arc<NotationDef>, NotationError> {
        self.add_command_from(text, Origin::Text)
    }
    /// [`SyntaxEnv::add_command`] with the origin recorded in the definition.
    pub fn add_command_from(
        &mut self,
        text: &str,
        origin: Origin,
    ) -> Result<Arc<NotationDef>, NotationError> {
        let cmd = read_command(text, origin)?;
        self.register(&cmd)
    }
    /// Register a read command (the definition is shared, not copied).
    pub fn register(&mut self, cmd: &ReadCommand) -> Result<Arc<NotationDef>, NotationError> {
        match cmd {
            ReadCommand::Notation(def) => {
                if def.scope == NotationScope::Scoped(None) && self.current_namespace().is_empty() {
                    // Lean: "scoped attributes must be used inside namespaces".
                    return Err(NotationError::malformed(
                        "a `scoped` notation outside a namespace",
                    ));
                }
                // The right-hand side is read in the environment before the
                // command (core notations: lazily, with the core
                // environment, which they are part of).
                if !matches!(def.origin, Origin::Core { .. }) {
                    super::expand::prepare_expansion(def, self);
                }
                self.declare(def.clone());
                Ok(def.clone())
            }
        }
    }
    /// Declare a notation with the scope it carries.
    pub fn declare(&mut self, def: Arc<NotationDef>) {
        self.serial += 1;
        let reg = Registered {
            def,
            serial: self.serial,
        };
        match &reg.def.scope {
            NotationScope::Global => {
                for level in &mut self.levels {
                    Arc::make_mut(&mut level.overlay).insert(&reg);
                }
            }
            NotationScope::Local => {
                Arc::make_mut(&mut self.top_mut().overlay).insert(&reg);
            }
            NotationScope::Scoped(ns) => {
                let ns = match ns {
                    Some(ns) => ns.clone(),
                    None => self.top().namespace.clone(),
                };
                self.register_namespace(&ns);
                Arc::make_mut(&mut self.scoped)
                    .entry(ns.clone())
                    .or_default()
                    .push(reg.clone());
                for level in &mut self.levels {
                    if level.active.contains(&ns) {
                        Arc::make_mut(&mut level.overlay).insert(&reg);
                    }
                }
            }
        }
    }
    /// Activate a namespace in the current level (`open ns`, `open scoped
    /// ns`): its scoped notations become active, and so do those declared
    /// under it later while this level lasts.
    pub fn activate(&mut self, ns: &str) {
        if self.top().active.contains(ns) {
            return;
        }
        let regs: Vec<Registered> = self.scoped.get(ns).cloned().unwrap_or_default();
        let top = self.top_mut();
        Arc::make_mut(&mut top.active).insert(ns.to_string());
        let overlay = Arc::make_mut(&mut top.overlay);
        for reg in &regs {
            overlay.insert(reg);
        }
    }
    /// Push a scope level (`section`, the start of `open … in`).
    pub fn push_scope(&mut self) {
        let top = self.top().clone();
        self.levels.push(top);
    }
    /// Pop a scope level (`end`): the previous activations, opens, locals
    /// and tokens come back exactly; global and scoped declarations made
    /// inside stay.
    pub fn pop_scope(&mut self) {
        if self.levels.len() > 1 {
            self.levels.pop();
        }
    }
    /// Pop `n` scope levels (`end a.b` closes two).
    pub fn exit_scopes(&mut self, n: usize) {
        for _ in 0..n {
            self.pop_scope();
        }
    }
    /// The number of scope levels (1 at the top of a file).
    pub fn depth(&self) -> usize {
        self.levels.len()
    }
    /// `namespace a.b.c`: one level per component, as Lean's `addScopes`
    /// does: for `a`, then `a.b`, then `a.b.c` (relative to the current
    /// namespace), register the namespace, push a level, make it the
    /// current namespace and activate it. `end c`, `end b.c` or `end a.b.c`
    /// then close one, two or three of the levels.
    pub fn enter_namespace(&mut self, name: &str) {
        for part in name.split('.') {
            let full = if self.top().namespace.is_empty() {
                part.to_string()
            } else {
                format!("{}.{}", self.top().namespace, part)
            };
            self.register_namespace(&full);
            self.push_scope();
            self.top_mut().namespace = full.clone();
            self.activate(&full);
        }
    }
    /// Record that the namespace `name` and its prefixes exist (Lean
    /// registers every prefix of a declared name, and the namespace of every
    /// `namespace` command).
    pub fn register_namespace(&mut self, name: &str) {
        let mut prefix = String::new();
        for part in name.split('.') {
            if part.is_empty() {
                return;
            }
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            if !self.namespaces.contains(&prefix) {
                Arc::make_mut(&mut self.namespaces).insert(prefix.clone());
            }
        }
    }
    /// Whether `name` is a known namespace.
    pub fn is_namespace(&self, name: &str) -> bool {
        self.namespaces.contains(name)
    }
    /// The namespaces an `open id` refers to, as Lean's `resolveNamespace`
    /// computes them (`Lean/ResolveName.lean`): the innermost of `ns.id`,
    /// `parent(ns).id`, …, `id` that exists, where `ns` is the current
    /// namespace (a leading `_root_.` restricts the search to the root),
    /// followed by `o.id` for every simple open `o` of the current scope
    /// whose `hiding` list does not name `id`. Empty when none exists.
    pub fn resolve_namespace(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut ns = self.top().namespace.as_str();
        loop {
            if ns.is_empty() {
                let root = id.strip_prefix("_root_.").unwrap_or(id);
                if self.is_namespace(root) {
                    out.push(root.to_string());
                }
                break;
            }
            let candidate = format!("{ns}.{id}");
            if self.is_namespace(&candidate) {
                out.push(candidate);
                break;
            }
            ns = match ns.rfind('.') {
                Some(i) => &ns[..i],
                None => "",
            };
        }
        for open in self.top().opens.iter() {
            let candidate = format!("{}.{id}", open.namespace);
            if self.is_namespace(&candidate) && !open.except.iter().any(|e| e == id) {
                out.push(candidate);
            }
        }
        out
    }
    /// `open ns` / `open ns hiding …` for a resolved namespace: activate its
    /// scoped notations and record the simple open for later resolution.
    pub fn open_namespace(&mut self, ns: &str, except: &[String]) {
        self.activate(ns);
        Arc::make_mut(&mut self.top_mut().opens).insert(
            0,
            OpenDecl {
                namespace: ns.to_string(),
                except: except.to_vec(),
            },
        );
    }
    /// The simple opens of the current scope, most recent first.
    pub fn opens(&self) -> &[OpenDecl] {
        &self.top().opens
    }
    /// The current namespace (empty at the top level).
    pub fn current_namespace(&self) -> &str {
        &self.top().namespace
    }
    /// Whether a namespace is activated in the current level.
    pub fn is_active(&self, ns: &str) -> bool {
        self.top().active.contains(ns)
    }
    /// Freeze the current state into a new base layer, so that clones made
    /// from the result share it (e.g. core plus every global notation of a
    /// corpus, cloned once per file). Scope state is kept.
    pub fn frozen(&self) -> SyntaxEnv {
        let mut base = (*self.base).clone();
        base.merge(&self.top().overlay);
        SyntaxEnv {
            base: Arc::new(base),
            levels: vec![Level {
                overlay: Arc::new(Tables::default()),
                active: self.top().active.clone(),
                namespace: self.top().namespace.clone(),
                opens: self.top().opens.clone(),
            }],
            scoped: self.scoped.clone(),
            serial: self.serial,
            namespaces: self.namespaces.clone(),
        }
    }
    /// The length in chars of the longest active token at the start of
    /// `input`.
    pub fn longest_token(&self, input: &[char]) -> Option<usize> {
        let a = self.base.tokens.longest_match(input);
        let b = self.top().overlay.tokens.longest_match(input);
        match (a, b) {
            (Some(x), Some(y)) => Some(x.max(y)),
            (x, None) => x,
            (None, y) => y,
        }
    }
    /// Whether `text` is an active token.
    pub fn is_token(&self, text: &str) -> bool {
        self.base.tokens.contains(text) || self.top().overlay.tokens.contains(text)
    }
    /// Every active token, sorted and deduplicated.
    pub fn tokens(&self) -> Vec<String> {
        let mut all = self.base.tokens.tokens();
        all.extend(self.top().overlay.tokens.tokens());
        all.sort();
        all.dedup();
        all
    }
    /// The active leading notations whose first atom has key `key`, in
    /// registration order.
    pub fn leading(&self, key: &str) -> Vec<Registered> {
        Self::lookup(&self.base.leading, &self.top().overlay.leading, key)
    }
    /// The active trailing notations whose first atom after the left operand
    /// has key `key`, in registration order.
    pub fn trailing(&self, key: &str) -> Vec<Registered> {
        Self::lookup(&self.base.trailing, &self.top().overlay.trailing, key)
    }
    /// Whether any active leading notation is keyed by `key`.
    pub fn has_leading(&self, key: &str) -> bool {
        self.base.leading.contains_key(key) || self.top().overlay.leading.contains_key(key)
    }
    /// Whether any active trailing notation is keyed by `key`.
    pub fn has_trailing(&self, key: &str) -> bool {
        self.base.trailing.contains_key(key) || self.top().overlay.trailing.contains_key(key)
    }
    fn lookup(
        base: &HashMap<String, Vec<Registered>>,
        overlay: &HashMap<String, Vec<Registered>>,
        key: &str,
    ) -> Vec<Registered> {
        let mut out: Vec<Registered> = Vec::new();
        if let Some(regs) = base.get(key) {
            out.extend(regs.iter().cloned());
        }
        if let Some(regs) = overlay.get(key) {
            for reg in regs {
                if !out.iter().any(|r| r.serial == reg.serial) {
                    out.push(reg.clone());
                }
            }
        }
        out.sort_by_key(|r| r.serial);
        out
    }
    /// Every active notation (each once), in registration order.
    pub fn active_notations(&self) -> Vec<Arc<NotationDef>> {
        let mut regs: Vec<Registered> = Vec::new();
        for table in [
            &self.base.leading,
            &self.base.trailing,
            &self.top().overlay.leading,
            &self.top().overlay.trailing,
        ] {
            for bucket in table.values() {
                for reg in bucket {
                    if !regs.iter().any(|r| r.serial == reg.serial) {
                        regs.push(reg.clone());
                    }
                }
            }
        }
        regs.sort_by_key(|r| r.serial);
        regs.into_iter().map(|r| r.def).collect()
    }
}
