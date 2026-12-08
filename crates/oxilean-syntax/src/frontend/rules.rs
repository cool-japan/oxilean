//! **The macros and elaborators of the file's own command kinds** (design W11, M2, the
//! no-handler rule; step S2b): what `elabCommand` (`Lean/Elab/Command.lean`, lines 774-860)
//! would find for a command whose kind the file registered: a macro the port can instantiate
//! ([`crate::command::cmd_macro::CommandMacro`]), a macro or elaborator written as Lean code, or
//! nothing (Lean's "elaboration function for `k` has not been implemented").
//!
//! A kind the file registers can only get its macros and elaborators from the file itself (an
//! imported module cannot name a kind that did not exist when it was compiled), so the rules
//! the file's commands declare are all there is. The file can also add rules for an imported
//! kind (`macro_rules | `(#check $x) => …`, `@[command_elab Lean.Parser.Command.check]`):
//! `elabCommand` tries the macros first (`expandMacroImpl?`, `Lean/Elab/Command.lean`, line
//! 794) and the newest elaborator first, so such a command's effect is not the toolchain's
//! ([`OwnRules::has_foreign_rules`]).

use crate::command::cmd_macro::{resolve_syntax_kind, rule_targets, CommandMacro};
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::HashMap;
use std::sync::Arc;

/// One macro or elaborator of a kind, in the order the file declares them.
#[derive(Clone, Debug)]
pub(crate) enum KindRule {
    /// The rule of a `macro` command (`elabMacro`'s `macro_rules`), with its template.
    Template(Arc<CommandMacro>),
    /// A rule whose expansion or elaboration is Lean code (`elab`, `elab_rules`, `macro_rules`
    /// with a pattern of its own, a `notation` or mixfix command, whose template the command
    /// side does not instantiate for commands).
    Opaque,
}

/// The rules of the file's own kinds so far.
#[derive(Clone, Debug, Default)]
pub(crate) struct OwnRules {
    by_kind: HashMap<Name, Vec<KindRule>>,
    /// A rule was declared whose kind is not read from the tree (`(kind := k)`, an elaborator
    /// attribute): any own kind may have it.
    unknown_targets: bool,
}

/// What a command of an own kind does when it is elaborated.
#[derive(Clone, Debug)]
pub(crate) enum OwnElaboration<'a> {
    /// No macro and no elaborator: Lean's error, no effect.
    NoElaborator,
    /// Exactly one rule, the template of a `macro` command, and nothing else that could apply.
    Template(&'a Arc<CommandMacro>),
    /// Rules the port cannot follow; `template` says whether one of them is a `macro`'s.
    Unknown {
        /// One of the rules comes from a `macro`, `notation` or mixfix command.
        macro_like: bool,
    },
}

impl OwnRules {
    /// The rules after one more command of the file (`stx`, a leaf of the tracker, elaborated in
    /// the namespace `curr_namespace`): the pattern kinds, `(kind := k)` and elaborator
    /// attributes of the command ([`rule_targets`]), the named kinds resolved by
    /// [`resolve_syntax_kind`] over `is_kind` (`isValidSyntaxNodeKind`). A name that does not
    /// resolve is Lean's error ("invalid syntax node kind") only when `is_kind` is exact; the
    /// port's `is_kind` reads the active kinds, so an unresolved name is kept as an unknown
    /// target.
    pub(crate) fn note_command(
        &mut self,
        stx: &Syntax,
        curr_namespace: &Name,
        is_kind: &dyn Fn(&Name) -> bool,
    ) {
        let targets = rule_targets(stx);
        self.unknown_targets |= targets.unknown;
        let mut kinds = targets.kinds;
        for k in &targets.explicit_kinds {
            match resolve_syntax_kind(k, curr_namespace, None, is_kind) {
                Some(resolved) => kinds.push(resolved),
                None => self.unknown_targets = true,
            }
        }
        for a in &targets.attributes {
            match resolve_syntax_kind(&a.kind, curr_namespace, Some(&a.default_namespace), is_kind)
            {
                Some(resolved) => kinds.push(resolved),
                None => self.unknown_targets = true,
            }
        }
        for kind in kinds {
            self.by_kind.entry(kind).or_default().push(KindRule::Opaque);
        }
    }

    /// `true` when a command of the kind `kind`, which the file did not register, may be
    /// expanded or elaborated by a rule of the file: the file declared one for `kind`, or one
    /// whose kind the port does not know.
    pub(crate) fn has_foreign_rules(&self, kind: &Name) -> bool {
        self.unknown_targets || self.by_kind.get(kind).is_some_and(|r| !r.is_empty())
    }

    /// A kind registered by a command that also declares its macro or elaborator (`macro`,
    /// `elab`, `notation`, mixfix, `binder_predicate`).
    pub(crate) fn note_rule(&mut self, kind: &Name, rule: KindRule) {
        self.by_kind.entry(kind.clone()).or_default().push(rule);
    }

    /// How a command of the own kind `kind` is elaborated.
    pub(crate) fn elaboration(&self, kind: &Name) -> OwnElaboration<'_> {
        let rules = self
            .by_kind
            .get(kind)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let macro_like = rules.iter().any(|r| matches!(r, KindRule::Template(_)));
        match rules {
            [] if !self.unknown_targets => OwnElaboration::NoElaborator,
            [KindRule::Template(m)] if !self.unknown_targets => OwnElaboration::Template(m),
            _ => OwnElaboration::Unknown { macro_like },
        }
    }
}
