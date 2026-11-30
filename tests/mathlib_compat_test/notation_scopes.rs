//! Lean's scope state at every command of a file, and the notation commands
//! with their scope.
//!
//! [`track_scopes`] replays the scope commands found by
//! [`super::notation_cmds::file_commands`] the way the Lean 4 elaborator
//! (v4.37.0-rc1) does:
//!
//! - `namespace A.B` pushes one scope per component and activates the scoped
//!   entries of `A` and of `A.B` (`Lean/Elab/BuiltinCommand.lean`,
//!   `addScopes`); a component `_root_` is taken literally, as Lean does
//!   (`namespace _root_.X` inside `Foo` gives `Foo._root_.X`).
//! - `section`, `section A.B` (one scope per component),
//!   `noncomputable section`, `public section`, `@[expose] public section`,
//!   `meta section` and their combinations push scopes without changing the
//!   namespace.
//! - `end`, `end A.B` pop as many scopes as the name has components (one
//!   without a name); the file scope is never popped. `mutual … end` is not
//!   a scope: its `end` pops nothing.
//! - `open A B`, `open scoped A B` and `open A hiding x` activate the scoped
//!   entries of the namespaces they name; `open A (x)` and
//!   `open A renaming x → y` do not (`Lean/Elab/Open.lean`). Everything an
//!   `open` activates reverts at the `end` of the scope it was written in.
//! - `open … in` lasts for exactly the command after it. Its activation is
//!   the parser's (`Lean/Parser/Extension.lean`, `withOpenDeclFnCore`): the
//!   simple and the `scoped` forms activate, `hiding` does not (a TODO in
//!   Lean), `(x)` and `renaming` do not.
//! - A namespace name in `open` is resolved as Lean does
//!   (`Lean/ResolveName.lean`, `resolveNamespace`): the innermost
//!   `current-namespace-prefix ++ name` that is a namespace, plus
//!   `N ++ name` for every simple `open N` in effect (those of the same
//!   `open` command included, left to right). Which namespaces exist is
//!   asked of a [`NamespaceOracle`]. When no candidate exists the name is
//!   taken as written (Lean would report an error); [`ResolutionStats`]
//!   counts how often each case happens.
//! - A `local` command lives in the scope that is innermost when it is
//!   declared — under an `… in` prefix that is the scope around the command,
//!   because `cmd₁ in cmd₂` expands to
//!   `section cmd₁ end_local_scope 1 cmd₂ end` — and is visible until that
//!   scope ends. `cmd₁ in section` keeps the section the prefix opened:
//!   the prefixes' `open`s last until its `end`, and its local commands
//!   reach the scope around it until an `open` in it activates a namespace
//!   (Lean's `delimitsLocal`; all three checked with Lean, `t5`/`t6`).
//! - A `scoped` command is stored under the current namespace, a
//!   `scoped[NS]` one under `NS` (Mathlib's macro wraps the command in
//!   `with_weak_namespace _root_.NS`), and is visible wherever its
//!   namespace is activated.
//! - Mathlib's `name_poly_vars X, Y over R` and `name_power_vars …` elaborate
//!   one `local notation3 "X" => …` per variable; they are listed as such,
//!   with [`NotationCmd::generated_by`] naming the command.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::notation_cmds::{
    file_commands, AttrKind, AttrKindSyntax, CmdKind, DocComment, FileCommands, InPrefix, OpenDecl,
};

/// Keywords of declarations whose name makes its prefixes namespaces.
const DECL_KEYWORDS: [&str; 11] = [
    "def",
    "theorem",
    "lemma",
    "abbrev",
    "structure",
    "class",
    "inductive",
    "axiom",
    "opaque",
    "irreducible_def",
    "instance",
];

/// Which namespaces exist, for the resolution of names in `open`.
pub(super) trait NamespaceOracle {
    /// Whether `name` is a namespace.
    fn is_namespace(&self, name: &str) -> bool;
}

/// An oracle that knows no namespace: every name in `open` is taken as
/// written.
pub(super) struct NoNamespaces;

impl NamespaceOracle for NoNamespaces {
    fn is_namespace(&self, _name: &str) -> bool {
        false
    }
}

/// A set of namespaces.
#[derive(Clone, Debug, Default)]
pub(super) struct NamespaceSet {
    names: HashSet<String>,
}

impl NamespaceSet {
    /// Add `name` and every prefix of it (`A.B.C` adds `A`, `A.B`, `A.B.C`),
    /// as `Environment.registerNamespace` does.
    pub(super) fn insert_with_prefixes(&mut self, name: &str) {
        let mut end = 0usize;
        for part in name.split('.') {
            if part.is_empty() {
                return;
            }
            end += part.len();
            self.names.insert(name[..end].to_string());
            end += 1;
        }
    }

    /// Number of namespaces.
    pub(super) fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether the set is empty.
    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

impl NamespaceOracle for NamespaceSet {
    fn is_namespace(&self, name: &str) -> bool {
        self.names.contains(name)
    }
}

/// How the names in `open` commands were resolved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ResolutionStats {
    /// Names resolved (each namespace name of each `open`, `… in` included).
    pub(super) names: usize,
    /// Names that resolved to exactly the name as written.
    pub(super) as_written: usize,
    /// Names that resolved to something else than (only) the name as
    /// written: a namespace relative to the current one, or several.
    pub(super) differs: usize,
    /// Names that resolved to several namespaces.
    pub(super) several: usize,
    /// Names with no existing candidate, taken as written.
    pub(super) unresolved: usize,
    /// Names for which "every existing `prefix ++ name`" (instead of Lean's
    /// innermost one) gives another set.
    pub(super) all_prefixes_differs: usize,
}

impl ResolutionStats {
    /// Add `other` to `self`.
    pub(super) fn add(&mut self, other: &ResolutionStats) {
        self.names += other.names;
        self.as_written += other.as_written;
        self.differs += other.differs;
        self.several += other.several;
        self.unresolved += other.unresolved;
        self.all_prefixes_differs += other.all_prefixes_differs;
    }
}

/// A notation-like command with its scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NotationCmd {
    /// The keyword.
    pub(super) kind: CmdKind,
    /// 1-based line of the keyword.
    pub(super) line: usize,
    /// 1-based first line of the command (its first prefix or attribute).
    pub(super) start_line: usize,
    /// 1-based last non-blank line.
    pub(super) end_line: usize,
    /// Global, scoped or local.
    pub(super) attr_kind: AttrKind,
    /// The namespace the command is declared in (the enclosing one; for
    /// `scoped[NS]` Lean elaborates the command inside `NS`, but the
    /// enclosing namespace is the one reported, as the inventory does).
    pub(super) namespace: String,
    /// For a scoped command, the namespace it is stored under; empty
    /// otherwise.
    pub(super) scope_ns: String,
    /// The command from its keyword to its end, comments blanked, lines
    /// trimmed and joined by one space.
    pub(super) text: String,
    /// What stands between the start of the command and its keyword.
    pub(super) prefix_text: String,
    /// The doc comment in front of the command.
    pub(super) doc: Option<DocComment>,
    /// The text inside each `@[…]`.
    pub(super) attributes: Vec<String>,
    /// The `… in` prefixes, in order.
    pub(super) in_prefixes: Vec<InPrefix>,
    /// The modifiers.
    pub(super) modifiers: Vec<String>,
    /// Index of the command in the file.
    pub(super) command: usize,
    /// The scope the command lives in (for a local command, the scope it is
    /// visible in).
    pub(super) frame: u32,
    /// For a command that another command elaborates (Mathlib's
    /// `name_poly_vars` and `name_power_vars`), that command's keyword.
    pub(super) generated_by: Option<&'static str>,
}

/// Lean's scope state at a point of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ScopeState {
    /// The current namespace.
    pub(super) namespace: String,
    /// The activated namespaces, sorted.
    pub(super) active: Vec<String>,
    /// The scopes, outermost first (the file scope is `0`).
    pub(super) frames: Vec<u32>,
    /// The header of every scope after the file scope: the namespace or
    /// section name component, empty for an anonymous section.
    pub(super) headers: Vec<String>,
}

impl ScopeState {
    /// Whether `ns` is activated.
    pub(super) fn is_active(&self, ns: &str) -> bool {
        self.active.binary_search_by(|a| a.as_str().cmp(ns)).is_ok()
    }
}

/// The scope state in effect for one command.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScopeAt<'a> {
    /// Index of the command, `None` before the first one.
    pub(super) command: Option<usize>,
    /// The state the command is parsed in (before its own effect).
    pub(super) state: &'a ScopeState,
    /// Namespaces its `open … in` prefixes activate for it.
    pub(super) extra: &'a [String],
}

impl ScopeAt<'_> {
    /// Whether `ns` is activated for the command.
    pub(super) fn is_active(&self, ns: &str) -> bool {
        self.state.is_active(ns) || self.extra.iter().any(|e| e == ns)
    }

    /// Every activated namespace, sorted.
    pub(super) fn active(&self) -> Vec<String> {
        let mut all: BTreeSet<String> = self.state.active.iter().cloned().collect();
        all.extend(self.extra.iter().cloned());
        all.into_iter().collect()
    }
}

/// The scopes of one file and its notation commands.
#[derive(Clone, Debug, Default)]
pub(super) struct FileScopes {
    /// 0-based first and last line of every command.
    pub(super) spans: Vec<(usize, usize)>,
    /// The distinct scope states.
    pub(super) states: Vec<ScopeState>,
    /// For every command, the index of the state it is parsed in.
    pub(super) state_of: Vec<usize>,
    /// For the commands with `open … in` prefixes, the namespaces those
    /// activate (and that were not active already).
    pub(super) extra_active: BTreeMap<usize, Vec<String>>,
    /// The notation-like commands, in order.
    pub(super) notations: Vec<NotationCmd>,
    /// The namespace names written in the file's `open` commands and
    /// `open … in` prefixes (not the names of `hiding`, `renaming` or `(…)`
    /// lists).
    pub(super) opens: BTreeSet<String>,
    /// Namespaces the file creates: `namespace` commands, prefixes of
    /// declaration names, `scoped[NS]`.
    pub(super) declared: BTreeSet<String>,
    /// How the names of `open` were resolved.
    pub(super) resolution: ResolutionStats,
    /// Number of `end` commands that found no scope to close (or a `mutual`
    /// to close), and of `end`s whose name did not match.
    pub(super) unmatched_ends: usize,
}

/// The scope state when the file starts.
static FILE_STATE: ScopeState = ScopeState {
    namespace: String::new(),
    active: Vec::new(),
    frames: Vec::new(),
    headers: Vec::new(),
};

impl FileScopes {
    /// Index of the command that 1-based line `line` belongs to.
    pub(super) fn command_at(&self, line: usize) -> Option<usize> {
        let line0 = line.saturating_sub(1);
        let after = self.spans.partition_point(|(start, _)| *start <= line0);
        after.checked_sub(1)
    }

    /// The scope state for the command at 1-based line `line`.
    pub(super) fn scope_at(&self, line: usize) -> ScopeAt<'_> {
        match self.command_at(line) {
            Some(command) => self.scope_of(command),
            None => ScopeAt {
                command: None,
                state: self.states.first().unwrap_or(&FILE_STATE),
                extra: &[],
            },
        }
    }

    /// The scope state for command `command`.
    pub(super) fn scope_of(&self, command: usize) -> ScopeAt<'_> {
        let state = self
            .state_of
            .get(command)
            .and_then(|&i| self.states.get(i))
            .unwrap_or(&FILE_STATE);
        let extra = self
            .extra_active
            .get(&command)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        ScopeAt {
            command: Some(command),
            state,
            extra,
        }
    }

    /// Indices into [`FileScopes::notations`] of this file's commands in
    /// effect at `scope`: those declared in earlier commands that are global,
    /// scoped in an activated namespace, or local to a scope still open.
    pub(super) fn own_in_effect(&self, scope: &ScopeAt<'_>) -> Vec<usize> {
        let Some(command) = scope.command else {
            return Vec::new();
        };
        let before = self.notations.partition_point(|n| n.command < command);
        (0..before)
            .filter(|&i| {
                let n = &self.notations[i];
                match n.attr_kind {
                    AttrKind::Global => true,
                    AttrKind::Scoped => scope.is_active(&n.scope_ns),
                    AttrKind::Local => scope.state.frames.contains(&n.frame),
                }
            })
            .collect()
    }
}

/// One scope of the replay.
#[derive(Clone, Debug)]
struct Frame {
    id: u32,
    header: String,
    namespace: String,
    active: BTreeSet<String>,
    /// Simple open declarations in effect: namespace and hidden names.
    opens: Vec<(String, Vec<String>)>,
    /// Lean's `delimitsLocal`: a local command declared while this scope is
    /// innermost lives in it. `false` for the section an `… in` prefix opens
    /// in front of `section` (`end_local_scope`), until an `open` activates
    /// a namespace in it (`activateScoped` sets the flag again).
    delimits_local: bool,
}

/// `prefix ++ name` as names (`prefix` may be empty).
fn join_name(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

/// The namespace that contains `ns` (`A.B` → `A`, `A` → ``).
fn parent_name(ns: &str) -> &str {
    ns.rfind('.').map_or("", |at| &ns[..at])
}

/// Resolve the namespace name `id` written in an `open` (Lean's
/// `ResolveName.resolveNamespace`). Returns the namespaces and records the
/// case in `stats`.
fn resolve_namespace(
    id: &str,
    current: &str,
    opens: &[(String, Vec<String>)],
    oracle: &dyn NamespaceOracle,
    stats: &mut ResolutionStats,
) -> Vec<String> {
    let written = id.strip_prefix("_root_.").unwrap_or(id).to_string();
    let mut found: Vec<String> = Vec::new();
    let mut every_prefix: Vec<String> = Vec::new();
    let mut ns = current;
    loop {
        let candidate = if ns.is_empty() {
            written.clone()
        } else {
            join_name(ns, id)
        };
        if oracle.is_namespace(&candidate) {
            if found.is_empty() {
                found.push(candidate.clone());
            }
            every_prefix.push(candidate);
        }
        if ns.is_empty() {
            break;
        }
        ns = parent_name(ns);
    }
    for (open, hidden) in opens.iter().rev() {
        let candidate = join_name(open, id);
        if oracle.is_namespace(&candidate) && !hidden.iter().any(|h| h == id) {
            if !found.contains(&candidate) {
                found.push(candidate.clone());
            }
            if !every_prefix.contains(&candidate) {
                every_prefix.push(candidate);
            }
        }
    }
    stats.names += 1;
    let lean_set: BTreeSet<&String> = found.iter().collect();
    let prefix_set: BTreeSet<&String> = every_prefix.iter().collect();
    if lean_set != prefix_set {
        stats.all_prefixes_differs += 1;
    }
    if found.is_empty() {
        stats.unresolved += 1;
        stats.as_written += 1;
        return vec![written];
    }
    if found.len() > 1 {
        stats.several += 1;
    }
    if found.len() == 1 && found[0] == written {
        stats.as_written += 1;
    } else {
        stats.differs += 1;
    }
    found
}

/// The replay of one file.
struct Replay<'o> {
    oracle: &'o dyn NamespaceOracle,
    frames: Vec<Frame>,
    next_id: u32,
    mutual: usize,
    out: FileScopes,
}

impl Replay<'_> {
    fn top(&self) -> &Frame {
        // The file scope is never popped, so the stack is never empty.
        &self.frames[self.frames.len() - 1]
    }

    fn top_mut(&mut self) -> &mut Frame {
        let last = self.frames.len() - 1;
        &mut self.frames[last]
    }

    /// The current state as a [`ScopeState`].
    fn snapshot(&self) -> ScopeState {
        let top = self.top();
        ScopeState {
            namespace: top.namespace.clone(),
            active: top.active.iter().cloned().collect(),
            frames: self.frames.iter().map(|f| f.id).collect(),
            headers: self
                .frames
                .iter()
                .skip(1)
                .map(|f| f.header.clone())
                .collect(),
        }
    }

    /// Index of the current state in `out.states`, adding it when it differs
    /// from the last one.
    fn current_state(&mut self) -> usize {
        let snapshot = self.snapshot();
        if self.out.states.last() != Some(&snapshot) {
            self.out.states.push(snapshot);
        }
        self.out.states.len() - 1
    }

    fn push(&mut self, header: &str, namespace: String, activate: bool) {
        let mut frame = self.top().clone();
        frame.id = self.next_id;
        self.next_id += 1;
        frame.header = header.to_string();
        frame.delimits_local = true;
        if activate {
            frame.active.insert(namespace.clone());
            self.out.declared.insert(namespace.clone());
        }
        frame.namespace = namespace;
        self.frames.push(frame);
    }

    fn namespace_cmd(&mut self, name: &str) {
        for part in name.split('.').filter(|p| !p.is_empty()) {
            let namespace = join_name(&self.top().namespace, part);
            self.push(part, namespace, true);
        }
    }

    fn section_cmd(&mut self, name: &str) {
        let namespace = self.top().namespace.clone();
        if name.is_empty() {
            self.push("", namespace, false);
        } else {
            for part in name.split('.').filter(|p| !p.is_empty()) {
                self.push(part, namespace.clone(), false);
            }
        }
    }

    fn end_cmd(&mut self, name: &str) {
        if self.mutual > 0 {
            self.mutual -= 1;
            return;
        }
        let parts: Vec<&str> = name.split('.').filter(|p| !p.is_empty()).collect();
        let count = parts.len().max(1);
        let poppable = self.frames.len() - 1;
        if count > poppable {
            self.out.unmatched_ends += 1;
        } else {
            let headers: Vec<&str> = self.frames[self.frames.len() - count..]
                .iter()
                .map(|f| f.header.as_str())
                .collect();
            let expected: Vec<&str> = if parts.is_empty() { vec![""] } else { parts };
            if headers != expected {
                self.out.unmatched_ends += 1;
            }
        }
        let keep = self.frames.len() - count.min(poppable);
        self.frames.truncate(keep);
    }

    /// Apply the `open` declaration `decl` to `frame` (elaboration: `hiding`
    /// activates) or, with `parser_only`, as an `… in` prefix (it does not).
    /// Returns the namespaces it activates.
    fn open_into(&mut self, frame: &mut Frame, decl: &OpenDecl, parser_only: bool) -> Vec<String> {
        let mut activated = Vec::new();
        for ns in decl.namespaces() {
            self.out.opens.insert(ns.to_string());
        }
        match decl {
            OpenDecl::Simple(names) => {
                for id in names {
                    let resolved = resolve_namespace(
                        id,
                        &frame.namespace,
                        &frame.opens,
                        self.oracle,
                        &mut self.out.resolution,
                    );
                    for ns in resolved {
                        frame.opens.push((ns.clone(), Vec::new()));
                        activated.push(ns.clone());
                        frame.active.insert(ns);
                    }
                }
            }
            OpenDecl::Scoped(names) => {
                for id in names {
                    let resolved = resolve_namespace(
                        id,
                        &frame.namespace,
                        &frame.opens,
                        self.oracle,
                        &mut self.out.resolution,
                    );
                    for ns in resolved {
                        activated.push(ns.clone());
                        frame.active.insert(ns);
                    }
                }
            }
            OpenDecl::Hiding(id, hidden) => {
                let resolved = resolve_namespace(
                    id,
                    &frame.namespace,
                    &frame.opens,
                    self.oracle,
                    &mut self.out.resolution,
                );
                // `resolveUniqueNamespace`: Lean reports an error when the
                // name is ambiguous; the first interpretation is taken.
                if let Some(ns) = resolved.into_iter().next() {
                    frame.opens.push((ns.clone(), hidden.clone()));
                    if !parser_only {
                        activated.push(ns.clone());
                        frame.active.insert(ns);
                    }
                }
            }
            OpenDecl::Only(id, _) | OpenDecl::Renaming(id) => {
                // Resolved (for the statistics) but neither opened nor
                // activated.
                resolve_namespace(
                    id,
                    &frame.namespace,
                    &frame.opens,
                    self.oracle,
                    &mut self.out.resolution,
                );
            }
        }
        activated
    }

    fn open_cmd(&mut self, decl: &OpenDecl) {
        let mut frame = self.top().clone();
        let before = frame.active.len();
        self.open_into(&mut frame, decl, false);
        if frame.active.len() > before {
            frame.delimits_local = true;
        }
        *self.top_mut() = frame;
    }

    /// `cmd₁ in section`: Lean expands it to
    /// `section cmd₁ end_local_scope 1 section end`, so the section that
    /// stays open is the one the prefixes ran in (their `open`s activate as
    /// commands do), and its local commands reach the scope around it.
    fn section_with_prefixes(&mut self, prefixes: &[InPrefix]) {
        let namespace = self.top().namespace.clone();
        self.push("", namespace, false);
        let mut frame = self.top().clone();
        for prefix in prefixes {
            if let InPrefix::Open(decl) = prefix {
                self.open_into(&mut frame, decl, false);
            }
        }
        frame.delimits_local = false;
        *self.top_mut() = frame;
    }

    /// The scope a local command declared now lives in: the innermost one
    /// that delimits local commands.
    fn local_frame(&self) -> u32 {
        self.frames
            .iter()
            .rev()
            .find(|f| f.delimits_local)
            .map_or(0, |f| f.id)
    }

    /// The namespaces the `open … in` prefixes of a command activate for it
    /// and that were not active.
    fn in_prefix_activation(&mut self, prefixes: &[InPrefix]) -> Vec<String> {
        let mut frame = self.top().clone();
        let before = frame.active.clone();
        for prefix in prefixes {
            if let InPrefix::Open(decl) = prefix {
                self.open_into(&mut frame, decl, true);
            }
        }
        frame
            .active
            .into_iter()
            .filter(|ns| !before.contains(ns))
            .collect()
    }

    /// Record the namespaces a declaration named `name` creates.
    fn declaration(&mut self, keyword: &str, after_keyword: &str) {
        let mut words = after_keyword.split_whitespace();
        let mut name = words.next().unwrap_or("");
        if keyword == "class" && matches!(name, "inductive" | "abbrev") {
            name = words.next().unwrap_or("");
        }
        let name: String = name
            .chars()
            .take_while(|c| {
                c.is_alphanumeric()
                    || matches!(c, '_' | '\'' | '!' | '?' | '.' | '\u{AB}' | '\u{BB}')
            })
            .collect();
        if name.is_empty() || name.starts_with('.') {
            return;
        }
        let full = match name.strip_prefix("_root_.") {
            Some(rest) => rest.to_string(),
            None => join_name(&self.top().namespace, &name),
        };
        let keeps_itself = matches!(keyword, "structure" | "class" | "inductive");
        let namespace = if keeps_itself {
            full.as_str()
        } else {
            parent_name(&full)
        };
        if !namespace.is_empty() {
            self.out.declared.insert(namespace.to_string());
        }
    }
}

/// Replay the scope commands of `commands`; see the module documentation.
pub(super) fn track_scopes(commands: &FileCommands, oracle: &dyn NamespaceOracle) -> FileScopes {
    let mut replay = Replay {
        oracle,
        frames: vec![Frame {
            id: 0,
            header: String::new(),
            namespace: String::new(),
            active: BTreeSet::new(),
            opens: Vec::new(),
            delimits_local: true,
        }],
        next_id: 1,
        mutual: 0,
        out: FileScopes::default(),
    };
    for (index, command) in commands.commands.iter().enumerate() {
        let head = &command.head;
        replay.out.spans.push((command.start, command.end));
        let state = replay.current_state();
        replay.out.state_of.push(state);
        if head
            .in_prefixes
            .iter()
            .any(|p| matches!(p, InPrefix::Open(_)))
        {
            let extra = replay.in_prefix_activation(&head.in_prefixes);
            if !extra.is_empty() {
                replay.out.extra_active.insert(index, extra);
            }
        }
        let after = head.after_keyword();
        // A scope command under an `… in` prefix runs inside the section the
        // prefix opens, so it has no lasting effect.
        let lasting = head.in_prefixes.is_empty();
        match head.keyword.as_str() {
            "namespace" if lasting => {
                replay.namespace_cmd(after.split_whitespace().next().unwrap_or(""))
            }
            "section" if lasting => {
                replay.section_cmd(after.split_whitespace().next().unwrap_or(""))
            }
            "section" => replay.section_with_prefixes(&head.in_prefixes),
            "end" if lasting => replay.end_cmd(after.split_whitespace().next().unwrap_or("")),
            "mutual" => replay.mutual += 1,
            "open" if lasting => {
                let decl = super::notation_cmds::parse_open(after);
                replay.open_cmd(&decl);
            }
            "open" => {
                // Recorded for the list of opened names only.
                let decl = super::notation_cmds::parse_open(after);
                let mut frame = replay.top().clone();
                replay.open_into(&mut frame, &decl, false);
            }
            keyword if DECL_KEYWORDS.contains(&keyword) => replay.declaration(keyword, after),
            _ => {}
        }
        if let AttrKindSyntax::ScopedIn(ns) = &head.attr_kind {
            replay.out.declared.insert(ns.clone());
        }
        if let Some(kind) = head.notation_kind() {
            let local_frame = replay.local_frame();
            let top = replay.top();
            let (attr_kind, scope_ns) = match &head.attr_kind {
                AttrKindSyntax::None => (AttrKind::Global, String::new()),
                AttrKindSyntax::Scoped => (AttrKind::Scoped, top.namespace.clone()),
                AttrKindSyntax::ScopedIn(ns) => (AttrKind::Scoped, ns.clone()),
                AttrKindSyntax::Local => (AttrKind::Local, String::new()),
            };
            let cmd = NotationCmd {
                kind,
                line: head.keyword_line + 1,
                start_line: command.start + 1,
                end_line: command.end + 1,
                attr_kind,
                namespace: top.namespace.clone(),
                scope_ns,
                text: head.text.clone(),
                prefix_text: head.prefix_text.clone(),
                doc: head.doc.clone(),
                attributes: head.attributes.clone(),
                in_prefixes: head.in_prefixes.clone(),
                modifiers: head.modifiers.clone(),
                command: index,
                frame: if attr_kind == AttrKind::Local {
                    local_frame
                } else {
                    top.id
                },
                generated_by: None,
            };
            replay.out.notations.push(cmd);
        }
        if let Some(generator) = GENERATORS.iter().find(|g| g.0 == head.keyword) {
            if head.in_prefixes.is_empty() {
                let generated = generated_notations(generator, after);
                let (namespace, frame) = (replay.top().namespace.clone(), replay.local_frame());
                for text in generated {
                    replay.out.notations.push(NotationCmd {
                        kind: CmdKind::Notation3,
                        line: head.keyword_line + 1,
                        start_line: command.start + 1,
                        end_line: command.end + 1,
                        attr_kind: AttrKind::Local,
                        namespace: namespace.clone(),
                        scope_ns: String::new(),
                        text,
                        prefix_text: "local".to_string(),
                        doc: None,
                        attributes: Vec::new(),
                        in_prefixes: Vec::new(),
                        modifiers: Vec::new(),
                        command: index,
                        frame,
                        generated_by: Some(generator.0),
                    });
                }
            }
        }
    }
    replay.out
}

/// Mathlib commands that elaborate one `local notation3` per variable
/// (`Mathlib/Tactic/Ring/NamePolyVars.lean`, `NamePowerVars.lean`): the
/// keyword and the function of the right-hand side.
const GENERATORS: [(&str, &str); 2] = [
    ("name_poly_vars", "MvPolynomial.X"),
    ("name_power_vars", "MvPowerSeries.X"),
];

/// The notation commands `name_poly_vars X, Y over R` elaborates, as Lean's
/// macro writes them (without the `local`):
/// `notation3 "X" => MvPolynomial.X (R := R) (σ := Fin 2) (0 : Fin 2)`.
fn generated_notations(generator: &(&str, &str), after_keyword: &str) -> Vec<String> {
    let Some(at) = super::scan::top_level_word(after_keyword, "over") else {
        return Vec::new();
    };
    let ring = super::notation_cmds::collapse(&after_keyword[at + "over".len()..]);
    let vars: Vec<&str> = after_keyword[..at]
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let size = vars.len();
    vars.iter()
        .enumerate()
        .map(|(idx, var)| {
            format!(
                "notation3 \"{var}\" => {} (R := {ring}) (σ := Fin {size}) ({idx} : Fin {size})",
                generator.1
            )
        })
        .collect()
}

/// [`track_scopes`] on the commands of `src`.
pub(super) fn analyze_file(src: &str, oracle: &dyn NamespaceOracle) -> FileScopes {
    track_scopes(&file_commands(src), oracle)
}

/// Every notation-like command of `src`, in order, with its scope. The
/// namespace resolution of `open` does not matter for this list, so no
/// namespace oracle is needed.
pub(super) fn find_notation_cmds(src: &str) -> Vec<NotationCmd> {
    analyze_file(src, &NoNamespaces).notations
}

/// Expanded set of namespaces the files with `declared` sets create, for
/// [`NamespaceSet`]: every declared namespace and its prefixes.
pub(super) fn namespace_set<'a>(
    declared: impl IntoIterator<Item = &'a BTreeSet<String>>,
) -> NamespaceSet {
    let mut set = NamespaceSet::default();
    for names in declared {
        for name in names {
            set.insert_with_prefixes(name);
        }
    }
    set
}
