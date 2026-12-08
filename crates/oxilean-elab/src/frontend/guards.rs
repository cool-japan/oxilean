//! The reading guards of [`crate::verdict::VerdictCx`] (R1 to R3), computed while the file is
//! parsed, and the context the frontend installs for every command.
//!
//! - R1 `tail_unread` (per command): the attempt after this command failed to parse and does
//!   not start with a command of Lean. The text may belong to this command (a `where` clause, a
//!   `termination_by`, an alternative the parser cut).
//! - R2 `names_open` (rest of the file): a command that may bind names was not read: a command
//!   that failed to parse and has no readable declared name, or a failed `variable` / `open` /
//!   `export` / `universe`. A failed declaration with a readable name is a file gap only.
//! - R3 `syntax_changed` (rest of the file): a command that can change what later text means
//!   and that OxiLean does not interpret (`macro`, `syntax`, `elab`, … that failed, an instance
//!   of a coercion class, `attribute [coe]`), or a failed text at the start of a line whose
//!   first word is neither a command of Lean nor one of its keywords.

use oxilean_parse::{CommandStart, Decl, Located};

/// The guards that hold for one command (1-based lines of the command that set them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Guards {
    /// R1.
    pub(super) tail_unread: Option<usize>,
    /// R2.
    pub(super) names_open: Option<usize>,
    /// R3.
    pub(super) syntax_changed: Option<usize>,
}

/// The commands whose failure leaves names unread (R2), besides a failed command that declares
/// no readable name.
const NAME_BINDING_COMMANDS: &[&str] = &["variable", "open", "export", "universe"];

/// The commands that change what later text means, which OxiLean does not interpret (R3).
const SYNTAX_CHANGING_COMMANDS: &[&str] = &[
    "macro",
    "macro_rules",
    "syntax",
    "declare_syntax_cat",
    "elab",
    "elab_rules",
    "binder_predicate",
    "unif_hint",
    "notation",
    "infix",
    "infixl",
    "infixr",
    "prefix",
    "postfix",
];

/// The classes whose instances insert coercions (R3: a user instance of one changes which terms
/// Lean accepts).
const COERCION_CLASSES: &[&str] = &[
    "Coe", "CoeTC", "CoeOut", "CoeOTC", "CoeHead", "CoeHTC", "CoeTail", "CoeHTCT", "CoeDep",
    "CoeT", "CoeFun", "CoeSort", "NatCast", "IntCast", "OfNat",
];

/// The state of the guards while the file is parsed, in source order.
#[derive(Clone, Debug, Default)]
pub(super) struct GuardState {
    /// R2 and R3 set so far (for every later command).
    file: Guards,
    /// Whether an attempt failed since the last command that parsed: the attempts after the
    /// first failure belong to the failed text, not to the command before it.
    failed_since_command: bool,
}

impl GuardState {
    /// The guards a command parsed now starts with; it is clean again.
    pub(super) fn command_parsed(&mut self, cmd: &Located<Decl>) -> Guards {
        self.failed_since_command = false;
        let here = self.file;
        if changes_syntax(&cmd.value) {
            self.file.syntax_changed.get_or_insert(cmd.span.line);
        }
        here
    }

    /// A scope command (`namespace`, `section`, `end`) parsed: the text after it is clean.
    pub(super) fn scope_parsed(&mut self) {
        self.failed_since_command = false;
    }

    /// A failed parse attempt at `line` that started at `start` and declared `declared_name`
    /// (read before the attempt). Returns whether the command before it gets R1.
    pub(super) fn attempt_failed(
        &mut self,
        start: &CommandStart,
        declared_name: bool,
        line: usize,
    ) -> bool {
        let first = !self.failed_since_command;
        self.failed_since_command = true;
        match start {
            CommandStart::Command(word) => {
                if SYNTAX_CHANGING_COMMANDS.contains(&word.as_str()) {
                    self.file.syntax_changed.get_or_insert(line);
                }
                if !declared_name || NAME_BINDING_COMMANDS.contains(&word.as_str()) {
                    self.file.names_open.get_or_insert(line);
                }
                false
            }
            CommandStart::Other { word, line_start } => {
                let keyword = oxilean_parse::tokens::lean_table::lean_token(word).is_some();
                let is_word = word.chars().next().is_some_and(char::is_alphabetic);
                if *line_start && is_word && !keyword {
                    self.file.syntax_changed.get_or_insert(line);
                }
                first
            }
        }
    }
}

/// Whether a command that parsed changes what later text means in a way OxiLean does not
/// interpret: an instance of a coercion class, `attribute [coe]`, `@[coe]`.
fn changes_syntax(decl: &Decl) -> bool {
    match decl {
        Decl::InstanceDecl { class_name, .. } => {
            let last = class_name.rsplit('.').next().unwrap_or(class_name);
            COERCION_CLASSES.contains(&last)
        }
        Decl::AttributeCommand { attrs, .. } => attrs.iter().any(|a| a == "coe"),
        Decl::Attribute { attrs, decl } => {
            attrs.iter().any(|a| a == "coe") || changes_syntax(&decl.value)
        }
        Decl::Namespace { decls, .. }
        | Decl::SectionDecl { decls, .. }
        | Decl::Mutual { decls } => decls.iter().any(|d| changes_syntax(&d.value)),
        _ => false,
    }
}

/// The names a use of which, inside `decl`, is recursion: its own name (as written and in
/// `namespace`) and those of its `mutual` group.
pub(super) fn own_names(decl: &Decl, namespace: Option<&str>) -> Vec<String> {
    let mut written: Vec<String> = Vec::new();
    collect_names(decl, &mut written);
    let mut out = Vec::new();
    for name in written {
        if let Some(ns) = namespace {
            out.push(format!("{ns}.{name}"));
        }
        out.push(name);
    }
    out
}

fn collect_names(decl: &Decl, out: &mut Vec<String>) {
    match decl {
        Decl::Mutual { decls } => {
            for d in decls {
                collect_names(&d.value, out);
            }
        }
        Decl::Attribute { decl, .. } => collect_names(&decl.value, out),
        // Scopes, notations and derived instances name no term the command could recurse on.
        Decl::Namespace { .. }
        | Decl::SectionDecl { .. }
        | Decl::NotationDecl { .. }
        | Decl::Derive { .. } => {}
        other => {
            if let Some(name) = other.name() {
                out.push(name.to_string());
            }
        }
    }
}
