//! The notation definition (D3): what one `infixl` / `notation` / … command
//! declares, independent of where it is registered.

use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::ast_impl::{Located, SurfaceExpr};

/// Lean's precedence constants (`Lean/Parser/Types.lean`, `Init/Notation.lean`).
pub mod prec {
    /// `max`: identifiers, literals, atom-like notations.
    pub const MAX: u32 = 1024;
    /// `arg`: the precedence of an application argument.
    pub const ARG: u32 = 1023;
    /// `lead`: the precedence of application and of non-atom-like notations.
    pub const LEAD: u32 = 1022;
    /// `min`: the lowest precedence of a term parser.
    pub const MIN: u32 = 10;
    /// `min1`: `min + 1`.
    pub const MIN1: u32 = 11;
    /// The precedence of `→` (`Lean/Parser/Term.lean`, `arrow`).
    pub const ARROW: u32 = 25;
}

/// Lean's priority constants (`Init/Notation.lean`).
pub mod prio {
    /// `default`
    pub const DEFAULT: u32 = 1000;
    /// `low`
    pub const LOW: u32 = 100;
    /// `mid`
    pub const MID: u32 = 500;
    /// `high`
    pub const HIGH: u32 = 10000;
}

/// The command a notation was declared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotationKind {
    /// `infixl:p op => f` — `lhs:p op rhs:(p+1)`
    Infixl,
    /// `infix:p op => f` — `lhs:(p+1) op rhs:(p+1)`
    Infix,
    /// `infixr:p op => f` — `lhs:(p+1) op rhs:p`
    Infixr,
    /// `prefix:p op => f` — `op arg:p`
    Prefix,
    /// `postfix:p op => f` — `arg:p op`
    Postfix,
    /// `notation[:p] items => rhs`
    Notation,
}

impl NotationKind {
    /// The command keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            NotationKind::Infixl => "infixl",
            NotationKind::Infix => "infix",
            NotationKind::Infixr => "infixr",
            NotationKind::Prefix => "prefix",
            NotationKind::Postfix => "postfix",
            NotationKind::Notation => "notation",
        }
    }
    /// Whether the command is one of the mixfix commands.
    pub fn is_mixfix(self) -> bool {
        !matches!(self, NotationKind::Notation)
    }
}

/// Where a notation is visible once registered (Lean's `attrKind`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NotationScope {
    /// Active from its declaration on, in every scope level.
    Global,
    /// Stored under a namespace, active while that namespace is activated.
    /// `None` is the namespace current at registration (`scoped`); `Some`
    /// names it explicitly (Mathlib's `scoped[NS]`).
    Scoped(Option<String>),
    /// Active until the enclosing `section` / `namespace` ends.
    Local,
}

/// Where a notation definition comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Lean core, `file:line` of the Lean sources.
    Core {
        /// Source file (relative to Lean's `src/lean`).
        file: String,
        /// First line of the command.
        line: usize,
    },
    /// A source file read by OxiLean.
    Source {
        /// Source file.
        file: String,
        /// First line of the command.
        line: usize,
    },
    /// Text given directly (tests, REPL).
    Text,
}

/// An atom of a notation: a token the notation matches literally.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Atom {
    /// The atom as written, with its spacing (`" + "`); the printer uses it.
    pub spelling: String,
    /// The token texts the atom matches, trimmed: one, or two for
    /// `unicode(" ≤ ", " <= ")` (the main spelling first). Each is a token of
    /// the table while the notation is active.
    pub texts: Vec<String>,
    /// The keys of those tokens (see [`crate::tokens::keys::atom_key`]).
    pub keys: Vec<String>,
}

impl Atom {
    /// An atom written `spelling` (spacing kept), matching the trimmed text.
    pub fn new(spelling: &str) -> Self {
        Self::with_alternatives(spelling, &[])
    }
    /// An atom with alternative spellings (`unicode(main, ascii)`).
    pub fn with_alternatives(spelling: &str, alternatives: &[&str]) -> Self {
        let mut texts = vec![spelling.trim().to_string()];
        for alt in alternatives {
            let alt = alt.trim().to_string();
            if !texts.contains(&alt) {
                texts.push(alt);
            }
        }
        let mut keys: Vec<String> = Vec::new();
        for text in &texts {
            let key = crate::tokens::keys::atom_key(text);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        Atom {
            spelling: spelling.to_string(),
            texts,
            keys,
        }
    }
    /// The trimmed text of the main spelling.
    pub fn text(&self) -> &str {
        self.texts.first().map_or("", String::as_str)
    }
    /// The key the notation tables index this atom by (the main spelling).
    pub fn key(&self) -> &str {
        self.keys.first().map_or("", String::as_str)
    }
    /// Whether a token with key `key` is this atom.
    pub fn matches(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key)
    }
}

/// One item of a notation's syntax.
///
/// W6 reads atoms and term placeholders. Later stages add binders,
/// identifiers, optional and repeated groups as further variants; every
/// function matching on items does so exhaustively, so a new variant shows
/// each place that has to learn it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NotationItem {
    /// A literal token.
    Atom(Atom),
    /// A term parsed at precedence `prec`, bound to `name` in the expansion.
    Term {
        /// The placeholder's name (`lhs`, `rhs`, `arg` for mixfix commands).
        name: String,
        /// The precedence the term is parsed at.
        prec: u32,
    },
}

/// What a notation stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Expansion {
    /// A mixfix command: the function applied to the arguments in order
    /// (`infixl:65 " + " => HAdd.hAdd` stands for `HAdd.hAdd lhs rhs`).
    Apply(String),
    /// A `notation` command: the right-hand side, a term over the placeholder
    /// names.
    Term(String),
    /// A builtin term form of Lean that is no macro (its elaborator is a function of Lean's
    /// elaborator, `@[builtin_term_elab]`): the name of its parser (`Lean.Parser.Term.subst`).
    /// OxiLean's parser reads it; it has no expansion.
    Builtin(String),
}

impl Expansion {
    /// The text after `=>`.
    pub fn text(&self) -> &str {
        match self {
            Expansion::Apply(s) | Expansion::Term(s) | Expansion::Builtin(s) => s,
        }
    }
}

/// The tree shape a notation produces in the parser.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TreeShape {
    /// A [`SurfaceExpr::Notation`] node holding the definition and the
    /// arguments.
    Notation,
    /// The shape OxiLean's parser gave this operator before notations were
    /// table-driven: `App(App(Var(head), a), b)` for a binary operator,
    /// `App(Var(head), a)` for a prefix one. Only the core definitions of
    /// those operators have it (see `core_table::LEGACY_HEADS`).
    Legacy(String),
}

/// One notation definition (D3): name, precedences, items, expansion,
/// priority, scope and origin.
#[derive(Debug)]
pub struct NotationDef {
    /// The parser name: given with `(name := n)` or generated from the items
    /// as Lean does (`term_+_`). Without the namespace prefix.
    pub name: String,
    /// The command it was declared with.
    pub kind: NotationKind,
    /// The precedence of the notation as a whole.
    pub prec: u32,
    /// The precedence the left operand must have, for a trailing notation
    /// (one whose first item is a term): that item's precedence.
    pub lhs_prec: Option<u32>,
    /// The items in order.
    pub items: Vec<NotationItem>,
    /// What the notation stands for.
    pub expansion: Expansion,
    /// The priority (ties between equally long parses go to the higher one).
    pub priority: u32,
    /// The scope it was declared with.
    pub scope: NotationScope,
    /// Where it comes from.
    pub origin: Origin,
    /// The tree it produces.
    pub shape: TreeShape,
    /// The expansion parsed into a term (filled on first use).
    parsed: OnceLock<Result<Located<SurfaceExpr>, String>>,
}

impl Clone for NotationDef {
    fn clone(&self) -> Self {
        NotationDef {
            name: self.name.clone(),
            kind: self.kind,
            prec: self.prec,
            lhs_prec: self.lhs_prec,
            items: self.items.clone(),
            expansion: self.expansion.clone(),
            priority: self.priority,
            scope: self.scope.clone(),
            origin: self.origin.clone(),
            shape: self.shape.clone(),
            parsed: OnceLock::new(),
        }
    }
}

impl PartialEq for NotationDef {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.kind == other.kind
            && self.prec == other.prec
            && self.lhs_prec == other.lhs_prec
            && self.items == other.items
            && self.expansion == other.expansion
            && self.priority == other.priority
            && self.scope == other.scope
            && self.origin == other.origin
            && self.shape == other.shape
    }
}

impl NotationDef {
    /// A definition from its parts; the parser name is generated when
    /// `name` is `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: Option<String>,
        kind: NotationKind,
        prec: u32,
        items: Vec<NotationItem>,
        expansion: Expansion,
        priority: u32,
        scope: NotationScope,
        origin: Origin,
    ) -> Self {
        let lhs_prec = match items.first() {
            Some(NotationItem::Term { prec, .. }) => Some(*prec),
            _ => None,
        };
        let name = name.unwrap_or_else(|| generated_name(&items));
        NotationDef {
            name,
            kind,
            prec,
            lhs_prec,
            items,
            expansion,
            priority,
            scope,
            origin,
            shape: TreeShape::Notation,
            parsed: OnceLock::new(),
        }
    }
    /// Whether the notation is trailing (its first item is a term).
    pub fn is_trailing(&self) -> bool {
        self.lhs_prec.is_some()
    }
    /// The atom the notation tables index it by: the first atom of a leading
    /// notation, the first atom after the left operand of a trailing one
    /// (`None` when that item is not an atom).
    pub fn index_atom(&self) -> Option<&Atom> {
        let skip = usize::from(self.is_trailing());
        match self.items.get(skip) {
            Some(NotationItem::Atom(atom)) => Some(atom),
            _ => None,
        }
    }
    /// Every atom of the notation (each spelling is a token).
    pub fn atoms(&self) -> impl Iterator<Item = &Atom> {
        self.items.iter().filter_map(|item| match item {
            NotationItem::Atom(atom) => Some(atom),
            NotationItem::Term { .. } => None,
        })
    }
    /// The placeholder names, in order.
    pub fn placeholders(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter_map(|item| match item {
                NotationItem::Term { name, .. } => Some(name.as_str()),
                NotationItem::Atom(_) => None,
            })
            .collect()
    }
    /// The number of term arguments.
    pub fn arity(&self) -> usize {
        self.placeholders().len()
    }
    /// The cache of the parsed expansion.
    pub(crate) fn parsed_cell(&self) -> &OnceLock<Result<Located<SurfaceExpr>, String>> {
        &self.parsed
    }
}

/// Lean's `mkNameFromParserSyntax` for a term-level syntax: `term`, then for
/// each item the trimmed atom with whitespace replaced by `_` and the first
/// letter capitalised, or `_` for a placeholder (`Lean/Elab/Syntax.lean`).
pub fn generated_name(items: &[NotationItem]) -> String {
    let mut name = String::from("term");
    for item in items {
        match item {
            NotationItem::Atom(atom) => {
                let text: String = atom
                    .text()
                    .chars()
                    .map(|c| if c.is_whitespace() { '_' } else { c })
                    .collect();
                let mut chars = text.chars();
                if let Some(first) = chars.next() {
                    name.push(first.to_ascii_uppercase());
                    name.extend(chars);
                }
            }
            NotationItem::Term { .. } => name.push('_'),
        }
    }
    name
}

/// A shared handle to a notation definition, as the tree holds it. Two
/// handles are equal when they are the same definition or equal ones.
#[derive(Clone, Debug)]
pub struct NotationRef(pub Arc<NotationDef>);

impl PartialEq for NotationRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl std::ops::Deref for NotationRef {
    type Target = NotationDef;
    fn deref(&self) -> &NotationDef {
        &self.0
    }
}

/// A notation command that could not be read or registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotationError {
    /// A command of a kind (or with a feature) the reader does not support
    /// yet: the command keyword and why.
    Unsupported {
        /// The command keyword (`syntax`, `macro`, `notation3`, …).
        kind: String,
        /// Why it is not read.
        reason: String,
    },
    /// The text is not a well-formed command of a supported kind.
    Malformed {
        /// What is wrong.
        message: String,
    },
}

impl NotationError {
    /// An unsupported command.
    pub fn unsupported(kind: &str, reason: &str) -> Self {
        NotationError::Unsupported {
            kind: kind.to_string(),
            reason: reason.to_string(),
        }
    }
    /// A malformed command.
    pub fn malformed(message: impl Into<String>) -> Self {
        NotationError::Malformed {
            message: message.into(),
        }
    }
}

impl fmt::Display for NotationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotationError::Unsupported { kind, reason } => {
                write!(f, "unsupported notation command `{kind}`: {reason}")
            }
            NotationError::Malformed { message } => {
                write!(f, "malformed notation command: {message}")
            }
        }
    }
}

impl std::error::Error for NotationError {}

/// A command read from text, ready to be registered (D4: reading and
/// registering are separate steps, so one read definition can be registered
/// in many environments).
///
/// Later stages add a variant per table a command fills (binder
/// predicates, syntax categories); registering matches exhaustively.
#[derive(Clone, Debug)]
pub enum ReadCommand {
    /// A notation of the term category (its `scope` is the command's
    /// attribute kind).
    Notation(Arc<NotationDef>),
}
