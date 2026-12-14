//! **The context tracker**: what the parser needs before a command besides the tables, computed
//! from the trees of the commands before it (task 2.2; used by mode G now and by mode N later).
//!
//! Lean parses command *i* with the parser context the frontend builds from the innermost scope
//! after commands `0 … i−1` were elaborated (`Language/Lean.lean`, `parseCmd`; rule E41 item 1):
//! the **options**, the **current namespace** and the **open declarations**, next to an
//! environment whose parser state depends on which namespaces have been **activated**. This
//! module keeps that part of the elaborator's state and changes it the way the elaborators of
//! the commands that touch it do, each a port of the Lean (or Mathlib) code named:
//!
//! | command kind | Lean code ported |
//! |---|---|
//! | `Lean.Parser.Command.namespace` | `elabNamespace`, `addNamespace`, `addScopes`, `addScope` (`Elab/BuiltinCommand.lean`) |
//! | `Lean.Parser.Command.section` | `elabSection` |
//! | `Lean.Parser.Command.end` | `elabEnd` with every failing case (no scope is popped then) |
//! | `Lean.Parser.Command.open` | `elabOpen`, `elabOpenDecl`, `resolveId`, `resolveNameUsingNamespacesCore` (`Elab/Open.lean`), `resolveNamespace`, `resolveUniqueNamespace`, `resolveGlobalConstNoOverloadCore` (`ResolveName.lean`) |
//! | `Lean.Parser.Command.export` | `elabExport` (`Elab/BuiltinCommand.lean`): the aliases it adds |
//! | `Lean.Parser.Command.set_option` | `elabSetOption` (`Elab/SetOption.lean`) |
//! | `Lean.Parser.Command.in` | `expandInCmd`: `section C₁ end_local_scope C₂ end` |
//! | `Lean.Parser.Command.withWeakNamespace` | `withWeakNamespace`, `elabWithWeakNamespace` (`Elab/Command/WithWeakNamespace.lean`, lines 26-37; the parser is `Parser/Command.lean`, line 378) |
//! | `Lean.Elab.Command.commandWith_weak_namespace__` | Mathlib's `withWeakNamespace` and its `elab` (`Mathlib/Util/WithWeakNamespace.lean`, lines 36-45): the same function as the toolchain's |
//! | `choice` | `elabChoice`, `elabChoiceAux` (`Elab/BuiltinCommand.lean`, lines 275-286): only the first alternative is elaborated (`elabCommand` logs every exception, so the next alternative is never tried; fixture `tests/fixtures/with_weak_namespace_choice.lean`) |
//! | `Mathlib.Tactic.scopedNS` | the `macro_rules` of `Mathlib/Tactic/ScopedNS.lean` and `Mathlib/Util/Notation3.lean` (to `with_weak_namespace`) |
//! | `Lean.Parser.Command.mutual` | its declarations, in order |
//! | declarations (`declaration`, Mathlib's `lemma`, `classAbbrev`, Batteries' `alias`) | the namespaces their names register: `expandNamespacedDeclaration`, `registerNamePrefixes` (`AddDecl.lean`), see [`DeclRegistration`]; the constants they add (`mkDeclName`, `mkPrivateName`) |
//! | the syntax-defining commands | the prefixes of the declarations they add ([`syntax_declaration_prefixes`]) |
//!
//! Every other command leaves this state as it is. (In the gold dump, only `namespace`, `end`,
//! `open`, `set_option` and one `… in section` change the current namespace, the open
//! declarations or the options; scope depth changes come from `namespace`, `section` and `end`.)
//!
//! # State
//!
//! [`ContextTracker`] holds Lean's scope list (`Command.State.scopes`) and, in lockstep, the
//! active namespaces of each level of the scoped extensions' state stacks (`pushScope` /
//! `popScope` run with every scope change); and the registered namespaces
//! ([`NamespaceSet`]: imported ones plus the file's, which no `end` removes).
//!
//! After each command [`ContextTracker::elaborate`] returns the [`CommandEffects`]: the
//! namespaces whose scoped entries the command activated **and that are still active
//! afterwards**, in the order Lean activated them (rule E25a: `open A B` activates `A` then `B`,
//! `namespace A.B` activates `A` then `A.B`; an activation inside the `section … end` of an
//! `… in` expansion is gone after it), the namespaces it registered, the elaboration errors it
//! predicts (an unknown namespace, a failing `end`, an ill-typed option), and which of the
//! current namespace, open declarations, options and scope depth changed.
//!
//! # Declarations
//!
//! `open X (a)`, `open X renaming a → b`, `open X hiding a` and `export X (a)` resolve `a` as a
//! declaration (`resolveId`: `env.contains (X ++ a)`, else `resolveGlobalConstNoOverloadCore`,
//! which follows the aliases `export` added and takes protected names and private names into
//! account). The tracker asks a [`FileDecls`]: the constants and aliases of the imported modules
//! whose data the file loads (built from data by the caller) and the file's own, which the
//! tracker adds from the trees of the commands it elaborates (the declared name, made private
//! by `private`; the aliases of `export`).
//!
//! # What the tracker cannot know
//!
//! * **Generated declarations.** Constants and namespaces that attributes, `where` clauses,
//!   structure fields and constructors, equation compilers or `run_cmd` add (`to_additive`,
//!   `foo.match_1`, `Foo.mk`, …) exist in real Lean; the tracker registers the names as written
//!   (and, for a structure-like type, the namespace of its name).
//! * **Reserved names** (`f.eq_1`, `f.induct`): `containsDeclOrReserved` accepts them before they
//!   are realized; the data has no definitions to decide the predicates
//!   ([`crate::env::decls::is_reserved_name_candidate`]).
//! * **Option declarations.** `set_option` fails for an unknown option or a value of the wrong
//!   type. The tracker knows the types of `doc.verso` and `doc.verso.module` (Bool) only and
//!   accepts every other option with the value as written.

mod decls;
mod open;
mod options;
#[cfg(test)]
mod tests;

pub use crate::parser::resolve_namespace;
pub use decls::{
    declared_names, full_declared_name, is_namespace_name, name_prefixes, scope_names,
    syntax_declaration_prefixes, DeclRegistration, DeclaredName, LeanRegistration, Member,
    StructureLike, Visibility,
};
pub use options::{
    doc_comment_is_verso, module_doc_is_verso, option_value_to_data_value, set_option_value,
    verso_module_name, verso_name, VERSO, VERSO_MODULE,
};

use super::decls::FileDecls;
use super::names::NamespaceSet;
use super::view::mk_private_name;
use super::CommandScope;
use crate::name::{Name, NameView};
use crate::parser::{EnvRef, OpenDecl, Options, ParserModuleContext};
use crate::syntax::Syntax;
use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, OnceLock};

/// A deliberate defect, for the instruments' planted-fault tests only (cargo feature
/// `instrument-faults`, off by default): each must make one of their gates fail.
/// [`TrackerFault::None`] is the tracker.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrackerFault {
    /// No fault.
    #[default]
    None,
    /// FAULT: `resolveNamespace` searches the open declarations oldest first.
    OpenOldestFirst,
    /// FAULT: `end` pops the scopes but keeps the options of the scope it ends.
    OptionsKeptAtEnd,
    /// FAULT: `open` of a one-identifier, two-or-more-component name drops the namespace when it
    /// was not registered by the file (Verifier 1's `drop-unscoped-long-single`, generalised:
    /// such an `open` reports `unknown namespace`).
    DropUnscopedLongSingle,
    /// FAULT: `open N hiding …` activates nothing (the parse-time rule of `withOpenDeclFnCore`
    /// applied at elaboration, where `elabOpenDecl` calls `activateScoped`; W9 instrument 2,
    /// K5).
    HidingActivatesNothing,
    /// FAULT: the file's own declarations without a visibility modifier are public in a
    /// `module` file too (`isInferredPublic` as in a file that is not a `module`; the tracker
    /// before W11 S2b instance 4).
    OwnRegularPublic,
    /// FAULT: a namespaced declaration (`def Foo.p`) is elaborated in the current scope, not
    /// inside `namespace Foo … end Foo` (`expandNamespacedDeclaration` skipped).
    NoNamespacedExpansion,
    /// FAULT: the observer is not told `set_delimits_local` (`end_local_scope`): a local entry
    /// of a namespaced declaration or of the command after `… in` ends with its scope.
    SkipDelimitsLocal,
    /// FAULT: the observer is given the outermost scope for every leaf (the scope a wrapper such
    /// as `… in` or `with_weak_namespace` sets up is lost).
    LeafOuterScope,
    /// FAULT: `scoped[NS] cmd` elaborates `cmd` as written (the tracker before W11 S2b instance
    /// 4): its attribute kind is not made `scoped`.
    ScopedNsUnchanged,
    /// FAULT: the preamble of a `mutual` block (`open`, `set_option`, …) is elaborated in the
    /// current scope, not inside `section … end` (`expandMutualPreamble` skipped; step S4f,
    /// finding A-F6).
    MutualPreambleUnscoped,
    /// FAULT: the written auxiliary names (`where` / `let rec` declarations, named parents) are
    /// not recorded for rule (a)'s narrowing of [`crate::env::generated`] (step S4t): an
    /// uppercase name below a constant is read as free where Lean declared it.
    WrittenAuxDropped,
}

/// A namespace activated by a command (`activateScoped`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activated {
    /// The namespace.
    pub ns: Name,
    /// The depth of the scope level it was activated in (0 = the file's outermost scope).
    pub depth: usize,
}

/// An elaboration error the tracker predicts (Lean logs it and goes on with the next command;
/// the effect of the failing command up to the error stays, the rest does not happen).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ElabIssue {
    /// `unknown namespace` (`resolveNamespaceCore`): the identifier names no namespace.
    UnknownNamespace(Name),
    /// `ambiguous namespace` (`resolveUniqueNamespace` for `hiding` and `renaming`).
    AmbiguousNamespace(Name, Vec<Name>),
    /// `unknown constant` (`resolveId`, `resolveGlobalConstNoOverloadCore`): the declaration an
    /// `open`/`export` names does not exist.
    UnknownConstant(Name),
    /// `ambiguous identifier` (`resolveNameUsingNamespacesCore`, `ensureNoOverload`): the
    /// identifier names a declaration in several of the namespaces.
    AmbiguousIdentifier(Name, Vec<Name>),
    /// `failed to open` (`resolveNameUsingNamespacesCore`): every namespace failed, with more
    /// than one error.
    FailedToOpen(Name),
    /// `invalid 'export', self export`.
    SelfExport,
    /// `end` with no scope to end.
    NoScope,
    /// `end` without a name in a named scope.
    MissingEndName(Name),
    /// `end` with a name of more components than there are scopes.
    EndTooManyComponents(Name),
    /// `end N` whose name is not that of the innermost scopes.
    EndNameMismatch {
        /// The name given.
        given: Name,
        /// The name of the scopes it would end.
        expected: Name,
    },
    /// `namespace`/`section` with a numeric component (`invalid scope`).
    InvalidScope(Name),
    /// `set_option` with a value of the wrong type for a known option, or a value that is no
    /// literal.
    BadOptionValue(Name),
    /// `scoped[NS] cmd` whose command no rule of the macro accepts.
    UnsupportedScopedNs,
    /// A command of a kind the tracker follows whose tree its elaborator's quotation pattern
    /// does not match (`throwUnsupportedSyntax`, then `elabCommand`'s "unexpected syntax"): a
    /// tree a macro made (step S4c), never one the parser makes.
    UnexpectedSyntax,
}

impl fmt::Display for ElabIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElabIssue::UnknownNamespace(n) => write!(f, "unknown namespace `{n}`"),
            ElabIssue::AmbiguousNamespace(n, c) => {
                write!(f, "ambiguous namespace `{n}`: {}", join(c))
            }
            ElabIssue::UnknownConstant(n) => write!(f, "unknown constant `{n}`"),
            ElabIssue::AmbiguousIdentifier(n, c) => {
                write!(f, "ambiguous identifier `{n}`: {}", join(c))
            }
            ElabIssue::FailedToOpen(n) => write!(f, "failed to open `{n}`"),
            ElabIssue::SelfExport => f.write_str("invalid 'export', self export"),
            ElabIssue::NoScope => f.write_str("invalid `end`: no current scope"),
            ElabIssue::MissingEndName(n) => write!(f, "missing name after `end`: `{n}`"),
            ElabIssue::EndTooManyComponents(n) => {
                write!(f, "invalid name after `end`: `{n}` has too many components")
            }
            ElabIssue::EndNameMismatch { given, expected } => {
                write!(
                    f,
                    "invalid name after `end`: expected `{expected}`, found `{given}`"
                )
            }
            ElabIssue::InvalidScope(n) => write!(f, "invalid scope `{n}`"),
            ElabIssue::BadOptionValue(n) => write!(f, "bad value for option `{n}`"),
            ElabIssue::UnsupportedScopedNs => f.write_str("scoped[NS]: unsupported command"),
            ElabIssue::UnexpectedSyntax => f.write_str("unexpected syntax"),
        }
    }
}

fn join(names: &[Name]) -> String {
    names
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Which parts of the parser context a command changed: the comparison the gold dump records as
/// `effects` (head scope before and after: current namespace, open declarations, options, the
/// number of scopes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectSet {
    /// The current namespace changed.
    pub namespace: bool,
    /// The open declarations changed.
    pub open: bool,
    /// The options changed.
    pub options: bool,
    /// The number of scopes changed.
    pub scope_depth: bool,
}

/// What elaborating one command did to the tracked context.
#[derive(Clone, Debug, Default)]
pub struct CommandEffects {
    /// The effective activations (the namespace was not active in that level yet) that are
    /// still in force after the command, in activation order.
    pub activations: Vec<Activated>,
    /// Effective activations that a scope pop of the same command undid.
    pub transient_activations: Vec<Activated>,
    /// Namespaces the command registered.
    pub registered: Vec<Name>,
    /// Predicted elaboration errors.
    pub issues: Vec<ElabIssue>,
    /// What changed.
    pub changed: EffectSet,
}

/// One level of the scope stack: Lean's `Scope` and the active namespaces of the scoped
/// extensions' level pushed with it.
#[derive(Clone, Debug)]
struct Level {
    scope: CommandScope,
    active: Arc<BTreeSet<Name>>,
    id: u64,
}

/// The flags `section` gives the scopes it opens (`addScope`'s `isPublic` and `isMeta`).
#[derive(Clone, Copy, Debug, Default)]
struct ScopeFlags {
    is_public: bool,
    is_meta: bool,
}

/// `isDeprecatedDeclSyntax` (`Lean/Elab/BuiltinCommand.lean`, lines 545-552): `C₂` of
/// `C₁ in C₂` is a declaration with `@[deprecated …]` among its attributes (through nested
/// `… in`).
fn is_deprecated_decl_syntax(cmd: &Syntax) -> bool {
    let k = kinds();
    if cmd.is_of_kind(&k.in_) {
        is_deprecated_decl_syntax(cmd.get_arg(2))
    } else if cmd.is_of_kind(&k.declaration) {
        first_of_optional(cmd.get_arg(0).get_arg(1)).is_some_and(|attrs| {
            attrs
                .get_arg(1)
                .get_args()
                .iter()
                .step_by(2)
                .any(|a| a.get_arg(1).is_of_kind(&k.deprecated))
        })
    } else {
        false
    }
}

/// The names of the command kinds the tracker elaborates.
struct Kinds {
    namespace: Name,
    section: Name,
    end: Name,
    open: Name,
    set_option: Name,
    in_: Name,
    with_weak_namespace: Name,
    with_weak_namespace_mathlib: Name,
    scoped_ns: Name,
    mutual: Name,
    export: Name,
    declaration: Name,
    end_local_scope: Name,
    without_check_deprecated: Name,
    deprecated: Name,
}

fn kinds() -> &'static Kinds {
    static KINDS: OnceLock<Kinds> = OnceLock::new();
    KINDS.get_or_init(|| Kinds {
        namespace: Name::dotted("Lean.Parser.Command.namespace"),
        section: Name::dotted("Lean.Parser.Command.section"),
        end: Name::dotted("Lean.Parser.Command.end"),
        open: Name::dotted("Lean.Parser.Command.open"),
        set_option: Name::dotted("Lean.Parser.Command.set_option"),
        in_: Name::dotted("Lean.Parser.Command.in"),
        with_weak_namespace: Name::dotted("Lean.Parser.Command.withWeakNamespace"),
        with_weak_namespace_mathlib: Name::dotted("Lean.Elab.Command.commandWith_weak_namespace__"),
        scoped_ns: Name::dotted("Mathlib.Tactic.scopedNS"),
        mutual: Name::dotted("Lean.Parser.Command.mutual"),
        export: Name::dotted("Lean.Parser.Command.export"),
        declaration: Name::dotted("Lean.Parser.Command.declaration"),
        end_local_scope: Name::dotted("Lean.Parser.Command.InternalSyntax.end_local_scope"),
        without_check_deprecated: Name::dotted(
            "Lean.Parser.Command.InternalSyntax.without_check_deprecated",
        ),
        deprecated: Name::dotted("Lean.deprecated"),
    })
}

/// Whether `elabCommand` of the tracker takes a command of `kind` apart itself (its scope
/// operations, a toolchain macro it follows) instead of leaving it as a leaf.
pub(crate) fn takes_apart(kind: &Name) -> bool {
    let k = kinds();
    [
        &k.namespace,
        &k.section,
        &k.end,
        &k.open,
        &k.set_option,
        &k.in_,
        &k.with_weak_namespace,
        &k.with_weak_namespace_mathlib,
        &k.scoped_ns,
        &k.mutual,
        &k.export,
        &k.declaration,
    ]
    .contains(&kind)
        || kind == crate::syntax::kinds::choice()
}

/// One scope operation of a command, in Lean's order ([`ContextTracker::elaborate_with`]).
#[derive(Clone, Debug)]
enum ScopeOp {
    Push,
    Pop,
    Activate(Name),
    SetDelimitsLocal(usize),
    Leaf { stx: Syntax, scope: CommandScope },
}

/// **What a command does to the scoped environment extensions**, as the tracker elaborates it
/// ([`ContextTracker::elaborate_with`]): mode N applies these to the parser extension's state
/// stack ([`crate::env::stack::ParserStateStack`]) and runs the command handlers at the leaves.
/// Lean's sources: `addScope` / `popScopes` (`pushScope`, `popScope`), `activateScoped`
/// (`namespace`, `open`), `expandInCmd` (`section C₁ end_local_scope 1 C₂ end`,
/// `Elab/BuiltinCommand.lean:555-566`; `end_local_scope` is `setDelimitsLocal`,
/// `Elab/BuiltinCommand.lean:123-125`).
pub trait ScopeObserver {
    /// `pushScope` (a scope was added: `namespace`, `section`, the section of `… in`).
    fn push_scope(&mut self);
    /// `popScope` (one scope ended).
    fn pop_scope(&mut self);
    /// `activateScoped ns` on the innermost scope (the namespace was not active there).
    fn activate(&mut self, ns: &Name);
    /// `setDelimitsLocal depth`.
    fn set_delimits_local(&mut self, depth: usize);
    /// A command the tracker does not take apart, elaborated in `scope` (the innermost scope
    /// at that point).
    fn leaf(&mut self, stx: &Syntax, scope: &CommandScope);
}

/// **The macro step of `elabCommand`** (`Lean/Elab/Command.lean`, lines 794-803:
/// `expandMacroImpl?`, then `elabCommand` on the expansion in the command's place) for the
/// commands the tracker does not take apart: mode N gives the expansions of the command macros
/// the file defined ([`crate::command::cmd_macro`]); [`ContextTracker::elaborate_with`] and
/// [`ContextTracker::elaborate`] expand nothing (mode G reads gold's deltas).
pub trait CommandExpander {
    /// The expansion of `stx` (elaborated in `scope`), or `None` when no macro of the expander
    /// applies (the command is then a leaf).
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope, NoObserver};
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::syntax::Syntax;
    /// use std::sync::Arc;
    /// // An expander that replaces every leaf by one command (here `namespace B`).
    /// struct Replace(Syntax);
    /// impl CommandExpander for Replace {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         Some(self.0.clone())
    ///     }
    /// }
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("#check 1\nnamespace B\n", &FileConfig::plain("A.lean"));
    /// let mut tracker = out.header.after.scopes.clone();
    /// let expander = Arc::new(Replace(out.commands[1].output.syntax.clone()));
    /// tracker.elaborate_expanding(&out.commands[0].output.syntax, &mut NoObserver, expander);
    /// assert_eq!(tracker.curr_namespace().to_string(), "B");
    /// ```
    fn expand(&self, stx: &Syntax, scope: &CommandScope) -> Option<Syntax>;

    /// [`CommandExpander::expand`] with the namespaces whose scoped entries are in force at the
    /// command (`activateScoped` on the innermost level: the scoped macros of an imported
    /// module apply only there). The tracker calls this one; by default it is `expand`.
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope};
    /// use oxilean_syntax::name::Name;
    /// use oxilean_syntax::syntax::Syntax;
    /// use std::collections::BTreeSet;
    /// struct Never;
    /// impl CommandExpander for Never {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         None
    ///     }
    /// }
    /// let active: BTreeSet<Name> = BTreeSet::new();
    /// assert!(Never
    ///     .expand_in(&Syntax::Missing, &CommandScope::default(), &active)
    ///     .is_none());
    /// ```
    fn expand_in(
        &self,
        stx: &Syntax,
        scope: &CommandScope,
        active: &BTreeSet<Name>,
    ) -> Option<Syntax> {
        let _ = active;
        self.expand(stx, scope)
    }

    /// The macros `expandMacroImpl?` tries before those of the kinds the tracker takes apart
    /// itself (`Lean/Elab/Util.lean`, lines 160-170: the entries of `macroAttribute`, newest
    /// first; a module's own entries for a kind of the toolchain or of an import come before
    /// the toolchain's): the expansion of `stx` by one of them, or `None` when none applies
    /// (the tracker then follows the command as without them). The tracker asks this first for
    /// every command node it elaborates. By default `None`.
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope};
    /// use oxilean_syntax::name::Name;
    /// use oxilean_syntax::syntax::Syntax;
    /// use std::collections::BTreeSet;
    /// struct Never;
    /// impl CommandExpander for Never {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         None
    ///     }
    /// }
    /// let active: BTreeSet<Name> = BTreeSet::new();
    /// assert!(Never
    ///     .expand_first(&Syntax::Missing, &CommandScope::default(), &active)
    ///     .is_none());
    /// ```
    fn expand_first(
        &self,
        stx: &Syntax,
        scope: &CommandScope,
        active: &BTreeSet<Name>,
    ) -> Option<Syntax> {
        let _ = (stx, scope, active);
        None
    }

    /// One step of `elabCommand` that moves Lean's `nextMacroScope` ([`ElabStep`]), told in the
    /// order the tracker follows the command: an expander that instantiates templates counts
    /// the scopes with it (the expansions' own steps it counts itself). By default nothing.
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope, ElabStep};
    /// use oxilean_syntax::name::Name;
    /// use oxilean_syntax::syntax::Syntax;
    /// struct Never;
    /// impl CommandExpander for Never {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         None
    ///     }
    /// }
    /// Never.elab_step(ElabStep::Command(&Name::mk_simple("k")));
    /// ```
    fn elab_step(&self, step: ElabStep<'_>) {
        let _ = step;
    }

    /// The command a toolchain command carries and that its elaborator elaborates in place
    /// (`#guard_msgs in cmd`, `#time cmd`, `#info_trees in cmd`, `#with_exporting cmd`, a
    /// written `without_check_deprecated cmd`), with whether the elaborator uses
    /// `elabCommandTopLevel` (a fresh quotation context and macro scope counter, restored when
    /// it ends: `Lean/Elab/Command.lean`, lines 894-937) instead of `elabCommand`; `None` for
    /// any other command, which the tracker then follows as a leaf. By default `None` (mode G
    /// reads gold's deltas for these commands).
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope};
    /// use oxilean_syntax::syntax::Syntax;
    /// struct Never;
    /// impl CommandExpander for Never {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         None
    ///     }
    /// }
    /// assert!(Never.carried(&Syntax::Missing).is_none());
    /// ```
    fn carried<'s>(&self, stx: &'s Syntax) -> Option<(&'s Syntax, bool)> {
        let _ = stx;
        None
    }
}

/// **A step of `elabCommand` that takes macro scopes** (step S4d, entry 1), as the tracker
/// follows a command ([`CommandExpander::elab_step`]). Lean 4.37 (`Lean/Elab/Command.lean`,
/// `Lean/Elab/Util.lean`):
/// * `elabCommand` runs under `withFreshMacroScope` (line 780): one scope for every command it
///   is called on, null nodes (lists of commands) included;
/// * `expandMacroImpl?` (`Util.lean`, lines 160-170) runs every macro entry of the kind, newest
///   first, under `withFreshMacroScope`, until one does not throw `unsupportedSyntax`; the scope
///   of an entry that threw stays taken (the macro state is not backtracked), so every entry
///   tried takes one;
/// * an elaborator that throws `unsupportedSyntax` gives its scopes back (`elabCommandUsing`,
///   lines 723-737: `set s`), and an elaborator that calls `withInitQuotContext` restores the
///   counter when it ends (lines 894-912); what else an elaborator takes is its own.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ElabStep<'a> {
    /// `elabCommand` is called on a command of this kind (or on a null node).
    Command(&'a Name),
    /// The macros of the toolchain for this kind are tried, newest first, up to the one named
    /// (it expands: `expandInCmd`, `expandNamespacedDeclaration`), or all of them (`None`: none
    /// expands; the kind's elaborator runs next).
    MacrosTried {
        /// The command kind.
        kind: &'a Name,
        /// The declaration of the macro that expands, if one does.
        expanding: Option<&'a str>,
    },
    /// The elaborator of this kind starts (the tracker's own port, or a leaf's elaborator).
    Elaborated(&'a Name),
    /// `elabCommandTopLevel` starts on this carried command ([`CommandExpander::carried`]):
    /// `withInitQuotContext` with the hash of its source text gives it its own quotation
    /// context and starts its scopes at `firstFrontendMacroScope + 1`; without source text
    /// nothing changes.
    TopLevelBegin(&'a Syntax),
    /// The `elabCommandTopLevel` of the last [`ElabStep::TopLevelBegin`] ends: its
    /// `withInitQuotContext` restores the counter (`finally`) and the quotation context.
    TopLevelEnd,
}

/// `maxRecDepth`'s default (`defaultMaxRecDepth`, `Init/Prelude.lean`, line 5007).
const MAX_EXPANSION_DEPTH: usize = 512;

/// The observer that does nothing ([`ContextTracker::elaborate`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoObserver;

impl ScopeObserver for NoObserver {
    fn push_scope(&mut self) {}
    fn pop_scope(&mut self) {}
    fn activate(&mut self, _ns: &Name) {}
    fn set_delimits_local(&mut self, _depth: usize) {}
    fn leaf(&mut self, _stx: &Syntax, _scope: &CommandScope) {}
}

/// **The context tracker** (see the [module documentation](self)).
#[derive(Clone, Debug)]
pub struct ContextTracker {
    levels: Vec<Level>,
    namespaces: NamespaceSet,
    registration: Arc<dyn DeclRegistration>,
    decls: FileDecls,
    #[cfg(feature = "instrument-faults")]
    fault: TrackerFault,
    next_id: u64,
    effects: CommandEffects,
    activated: Vec<(Name, usize, u64)>,
    /// The scope operations of the command being elaborated, in Lean's order, recorded only
    /// for [`ContextTracker::elaborate_with`].
    ops: Option<Vec<ScopeOp>>,
    /// The macro step of the command being elaborated ([`ContextTracker::elaborate_expanding`]).
    expander: Option<Arc<dyn CommandExpander + Send + Sync>>,
    /// Nested expansions of the command being elaborated (`withIncRecDepth`).
    expansion_depth: usize,
}

impl std::fmt::Debug for dyn CommandExpander + Send + Sync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommandExpander")
    }
}

impl ContextTracker {
    /// The context at the start of a file: one scope with the given options (the package's
    /// options; the parser reads none of the corpus's lakefile options), the root namespace,
    /// nothing open, nothing active; the namespaces and declarations of the imports; the rule
    /// by which declarations register namespaces ([`LeanRegistration`] for Lean's elaborator).
    pub fn new(
        options: Options,
        namespaces: NamespaceSet,
        registration: Arc<dyn DeclRegistration>,
        decls: FileDecls,
    ) -> ContextTracker {
        ContextTracker {
            levels: vec![Level {
                scope: CommandScope {
                    options,
                    ..CommandScope::default()
                },
                active: Arc::new(BTreeSet::new()),
                id: 0,
            }],
            namespaces,
            registration,
            decls,
            #[cfg(feature = "instrument-faults")]
            fault: TrackerFault::None,
            next_id: 1,
            effects: CommandEffects::default(),
            activated: Vec::new(),
            ops: None,
            expander: None,
            expansion_depth: 0,
        }
    }

    /// The tracker with a planted fault ([`TrackerFault`]; instruments' fault tests only).
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: TrackerFault) -> ContextTracker {
        self.fault = fault;
        self
    }

    /// The declarations the next command sees (imported ones and the file's own so far).
    pub fn declarations(&self) -> &FileDecls {
        &self.decls
    }

    /// Step S4t ([`crate::env::generated`]): starts a fresh record of conclusions from absence
    /// and returns the predicate sharing it (the caller takes the hits); `None` when the
    /// declarations carry no predicate (mode G).
    pub fn fresh_generated_record(&mut self) -> Option<crate::env::generated::GeneratedDoubt> {
        let g = self.decls.generated.as_ref()?.with_fresh_record();
        self.decls.generated = Some(g.clone());
        Some(g)
    }

    fn head(&self) -> &Level {
        // `levels` is never empty: `pop` keeps the last level.
        &self.levels[self.levels.len() - 1]
    }

    fn head_mut(&mut self) -> &mut Level {
        let last = self.levels.len() - 1;
        &mut self.levels[last]
    }

    /// The first half of `withWeakNamespace` for a copy of the tracker that is used to compute
    /// the scope a command is elaborated in (task 4.4, `with_weak_namespace` before `… in`):
    /// registers the namespace `ns` (already resolved) and makes it the current namespace of the
    /// innermost scope, without activating or opening anything. The caller never restores the
    /// old namespace: it works on a clone and reads the scope afterwards.
    pub fn enter_weak_namespace(&mut self, ns: &Name) {
        self.register_one(ns);
        self.head_mut().scope.curr_namespace = ns.clone();
    }

    /// The options of the innermost scope.
    pub fn options(&self) -> &Options {
        &self.head().scope.options
    }

    /// The current namespace.
    pub fn curr_namespace(&self) -> &Name {
        &self.head().scope.curr_namespace
    }

    /// The open declarations, newest first (Lean's list order).
    pub fn open_decls(&self) -> &Arc<[OpenDecl]> {
        &self.head().scope.open_decls
    }

    /// The open declarations as the gold dump writes them: oldest first, each in Lean's
    /// `toString` form.
    pub fn open_strings(&self) -> Vec<String> {
        self.open_decls()
            .iter()
            .rev()
            .map(|d| d.to_string())
            .collect()
    }

    /// The number of scopes (`scopes.length`, 1 at the top level).
    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// The headers of the scopes, outermost first (`""` for anonymous sections and the top).
    pub fn headers(&self) -> Vec<&str> {
        self.levels
            .iter()
            .map(|l| l.scope.header.as_str())
            .collect()
    }

    /// The namespaces active in the innermost level.
    pub fn active_namespaces(&self) -> &BTreeSet<Name> {
        &self.head().active
    }

    /// The registered namespaces.
    pub fn namespaces(&self) -> &NamespaceSet {
        &self.namespaces
    }

    /// `env.isNamespace ns`.
    pub fn is_namespace(&self, ns: &Name) -> bool {
        self.namespaces.contains(ns)
    }

    /// The parser context for the next command: Lean's `{ env, options := scope.opts,
    /// currNamespace, openDecls }` with the environment snapshot given.
    pub fn module_context(&self, env: EnvRef) -> ParserModuleContext {
        let scope = &self.head().scope;
        ParserModuleContext {
            env,
            options: scope.options.clone(),
            curr_namespace: scope.curr_namespace.clone(),
            open_decls: scope.open_decls.clone(),
        }
    }

    /// Elaborates the scope effects of one command (its tree as parsed) and returns them.
    pub fn elaborate(&mut self, stx: &Syntax) -> CommandEffects {
        self.elaborate_core(stx)
    }

    /// [`ContextTracker::elaborate`], and then the scope operations of the command handed to
    /// `observer` in the order Lean performs them on the scoped environment extensions
    /// (`pushScope`, `popScope`, `activateScoped`, `setDelimitsLocal`), with every command the
    /// tracker does not take apart (a leaf: a declaration, a syntax command, `#check`, …) handed
    /// over at its place with the scope it is elaborated in ([`ScopeObserver`]). The tracker's
    /// own state and the returned effects are those of [`ContextTracker::elaborate`].
    pub fn elaborate_with(
        &mut self,
        stx: &Syntax,
        observer: &mut dyn ScopeObserver,
    ) -> CommandEffects {
        self.ops = Some(Vec::new());
        let effects = self.elaborate_core(stx);
        let ops = self.ops.take().unwrap_or_default();
        for op in &ops {
            match op {
                ScopeOp::Push => observer.push_scope(),
                ScopeOp::Pop => observer.pop_scope(),
                ScopeOp::Activate(ns) => observer.activate(ns),
                ScopeOp::SetDelimitsLocal(depth) => {
                    #[cfg(feature = "instrument-faults")]
                    if self.fault == TrackerFault::SkipDelimitsLocal {
                        continue;
                    }
                    observer.set_delimits_local(*depth)
                }
                ScopeOp::Leaf { stx, scope } => {
                    #[cfg(feature = "instrument-faults")]
                    if self.fault == TrackerFault::LeafOuterScope {
                        observer.leaf(stx, &self.levels[0].scope);
                        continue;
                    }
                    observer.leaf(stx, scope)
                }
            }
        }
        effects
    }

    /// [`ContextTracker::elaborate_with`] with the macro step of `elabCommand`: every command
    /// the tracker does not take apart is first offered to `expander`, and an expansion is
    /// elaborated in the command's place (a null node is a list of commands, elaborated in
    /// order), with its scope operations and leaves handed to `observer` like the command's
    /// own.
    ///
    /// ```
    /// use oxilean_syntax::env::{CommandExpander, CommandScope, NoObserver};
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::syntax::Syntax;
    /// use std::sync::Arc;
    /// // An expander that replaces every leaf by one command (here `namespace B`).
    /// struct Replace(Syntax);
    /// impl CommandExpander for Replace {
    ///     fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
    ///         Some(self.0.clone())
    ///     }
    /// }
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("#check 1\nnamespace B\n", &FileConfig::plain("A.lean"));
    /// let mut tracker = out.header.after.scopes.clone();
    /// let expander = Arc::new(Replace(out.commands[1].output.syntax.clone()));
    /// tracker.elaborate_expanding(&out.commands[0].output.syntax, &mut NoObserver, expander);
    /// assert_eq!(tracker.curr_namespace().to_string(), "B");
    /// ```
    pub fn elaborate_expanding(
        &mut self,
        stx: &Syntax,
        observer: &mut dyn ScopeObserver,
        expander: Arc<dyn CommandExpander + Send + Sync>,
    ) -> CommandEffects {
        self.expander = Some(expander);
        let effects = self.elaborate_with(stx, observer);
        self.expander = None;
        effects
    }

    /// The active namespaces of every level, outermost first (the sets the scoped
    /// extensions' state stacks hold; mode N checks its stack against them).
    pub fn active_by_level(&self) -> Vec<&BTreeSet<Name>> {
        self.levels.iter().map(|l| &*l.active).collect()
    }

    fn record(&mut self, op: impl FnOnce(&ContextTracker) -> ScopeOp) {
        if self.ops.is_some() {
            let op = op(self);
            if let Some(ops) = &mut self.ops {
                ops.push(op);
            }
        }
    }

    fn elaborate_core(&mut self, stx: &Syntax) -> CommandEffects {
        self.effects = CommandEffects::default();
        self.activated.clear();
        let before = (
            self.curr_namespace().clone(),
            self.open_decls().clone(),
            self.options().clone(),
            self.depth(),
        );
        self.elab_command(stx);
        let alive: Vec<u64> = self.levels.iter().map(|l| l.id).collect();
        let mut effects = std::mem::take(&mut self.effects);
        for (ns, depth, id) in self.activated.drain(..) {
            let a = Activated { ns, depth };
            if alive.contains(&id) {
                effects.activations.push(a);
            } else {
                effects.transient_activations.push(a);
            }
        }
        effects.changed = EffectSet {
            namespace: *self.curr_namespace() != before.0,
            open: **self.open_decls() != *before.1,
            options: *self.options() != before.2,
            scope_depth: self.depth() != before.3,
        };
        effects
    }

    /// `elabCommand` on the commands this module knows; anything else has no effect here
    /// besides the namespaces its declarations register.
    ///
    /// A `choice` node (two parsers of the command category read the same text: with Mathlib
    /// imported, `with_weak_namespace` is one) is elaborated by `elabChoice`
    /// (`Elab/BuiltinCommand.lean`, lines 275-286): `elabChoiceAux` elaborates the first
    /// alternative with `elabCommand` and would try the next one only on an `unsupportedSyntax`
    /// exception, but `elabCommand` logs every exception (`withLogging`, `Elab/Util.lean`,
    /// lines 274-276), so the first alternative is the only one ever elaborated, also when it
    /// has no elaborator or throws `unsupportedSyntax` (fixture
    /// `tests/fixtures/with_weak_namespace_choice.lean`: Lean's answer is the first
    /// alternative's or an error, never the second's).
    fn elab_command(&mut self, stx: &Syntax) {
        let Syntax::Node(node) = stx else { return };
        let k = kinds();
        let kind = &node.kind;
        // `elabCommand`'s `withFreshMacroScope` (`Lean/Elab/Command.lean`, line 780).
        self.step(ElabStep::Command(kind));
        // `expandMacroImpl?`'s newest entries: the expander's, before the toolchain's macros the
        // tracker follows below.
        if kind != crate::syntax::kinds::choice() && kind != crate::syntax::kinds::null() {
            if let Some(expansion) = self.expand_first(stx) {
                self.elab_expansion(&expansion);
                return;
            }
        }
        if let Some((cmd, top_level)) = self.carried(stx) {
            // A toolchain command whose elaborator elaborates a carried command in place
            // (`elabGuardMsgs` / `elabGuardPanic`: `runAndCollectMessages` =
            // `elabCommandTopLevel cmd`, `Lean/Elab/GuardMsgs.lean`, lines 196-213, 287-289;
            // `elabTimeCmd`, `Lean/Elab/Time.lean`, lines 23-27; `elabInfoTrees`,
            // `Lean/Elab/InfoTrees.lean`, lines 18-23; `elabWithExporting`,
            // `Lean/Elab/BuiltinCommand.lean`, lines 754-758; `elabWithoutCheckDeprecated`,
            // lines 538-540). No toolchain macro of these kinds; the elaborators take no macro
            // scope of their own besides the carried command's `elabCommand`.
            self.step(ElabStep::MacrosTried {
                kind,
                expanding: None,
            });
            if top_level {
                self.step(ElabStep::TopLevelBegin(cmd));
            }
            self.elab_command(cmd);
            if top_level {
                self.step(ElabStep::TopLevelEnd);
            }
            return;
        }
        if self.scope_free(kind) {
            // No macro of the toolchain for these kinds expands; their elaborators run.
            self.step(ElabStep::MacrosTried {
                kind,
                expanding: None,
            });
            self.step(ElabStep::Elaborated(kind));
        } else if [
            crate::syntax::kinds::choice(),
            &k.with_weak_namespace,
            &k.with_weak_namespace_mathlib,
            &k.scoped_ns,
            &k.mutual,
            &k.export,
        ]
        .contains(&kind)
        {
            // Elaborators (or macros) whose own scopes the tracker does not count.
            self.step(ElabStep::Elaborated(kind));
        }
        if kind == crate::syntax::kinds::choice() {
            if let Some(first) = node.args.first() {
                self.elab_command(first);
            }
        } else if *kind == k.namespace {
            let header = stx.get_arg(1).get_id().clone();
            if !header.is_anonymous() {
                self.add_scopes(&header, true);
            }
        } else if *kind == k.section {
            // `sectionHeader`: `@[expose]`?, `public`?, `noncomputable`?, `meta`?
            // (`Lean/Parser/Command.lean`, lines 336-340; `elabSection`,
            // `Lean/Elab/BuiltinCommand.lean`, lines 109-121).
            let section_header = stx.get_arg(0);
            let flags = ScopeFlags {
                is_public: !section_header.get_arg(1).is_none(),
                is_meta: !section_header.get_arg(3).is_none(),
            };
            match first_of_optional(stx.get_arg(2)) {
                Some(h) => {
                    let header = h.get_id().clone();
                    self.add_scopes_with(&header, false, flags);
                }
                None => {
                    let ns = self.curr_namespace().clone();
                    self.add_scope_with(false, String::new(), ns, flags);
                }
            }
        } else if *kind == k.end {
            // `elabEnd`'s pattern `` `(end $[$header? $[.%$trailingDotTk?$_]?]?) ``
            // (`Lean/Elab/BuiltinCommand.lean`, lines 244-246): the optional holds the
            // identifier and the optional trailing dot (`identWithPartialTrailingDot`); a tree
            // of another shape (only a macro makes one) is `throwUnsupportedSyntax`.
            if !end_matches(stx) {
                self.effects.issues.push(ElabIssue::UnexpectedSyntax);
                return;
            }
            let header = first_of_optional(stx.get_arg(1)).map(|h| h.get_id().clone());
            self.elab_end(header.as_ref());
        } else if *kind == k.open {
            self.elab_open(stx.get_arg(1));
        } else if *kind == k.set_option {
            self.elab_set_option(stx.get_arg(1), stx.get_arg(3));
        } else if *kind == k.in_ {
            // `expandInCmd`: `section C₁ end_local_scope C₂ end`, one quotation of four
            // commands (a null node), `C₁` inside `without_check_deprecated` when `C₂` is a
            // deprecated declaration (`Elab/BuiltinCommand.lean`, lines 545-566).
            self.step(ElabStep::MacrosTried {
                kind,
                expanding: Some("Lean.Elab.Command.expandInCmd"),
            });
            self.step(ElabStep::Command(crate::syntax::kinds::null()));
            self.synthesized_step(&k.section);
            let ns = self.curr_namespace().clone();
            self.add_scope(false, String::new(), ns);
            if is_deprecated_decl_syntax(stx.get_arg(2)) {
                self.step(ElabStep::Command(&k.without_check_deprecated));
                self.step(ElabStep::Elaborated(&k.without_check_deprecated));
            }
            self.elab_command(stx.get_arg(0));
            // `end_local_scope 1` (`elabEndLocalScope`, `Elab/BuiltinCommand.lean:123-125`).
            self.synthesized_step(&k.end_local_scope);
            self.record(|_| ScopeOp::SetDelimitsLocal(1));
            self.elab_command(stx.get_arg(2));
            self.synthesized_step(&k.end);
            self.elab_end(None);
        } else if *kind == k.with_weak_namespace || *kind == k.with_weak_namespace_mathlib {
            // Both parsers read `"with_weak_namespace " ident command`: the identifier is
            // argument 1, the command argument 2 (fixture `with_weak_namespace_choice`).
            let ns = stx.get_arg(1).get_id().clone();
            self.with_weak_namespace(&ns, stx.get_arg(2));
        } else if *kind == k.scoped_ns {
            self.elab_scoped_ns(stx);
        } else if *kind == k.mutual {
            let elems = stx.get_arg(1).get_args();
            match self.mutual_preamble(elems) {
                Some(_) => {
                    // `expandMutualPreamble` (`Lean/Elab/Declaration.lean`, lines 279-286):
                    // `section`, the preamble, `mutual` with the rest, `end`, so the preamble's
                    // `open` and `set_option` end with the block. The tracker does not count the
                    // scopes of `mutual` (above): none are told here either.
                    let ns = self.curr_namespace().clone();
                    self.add_scope(false, String::new(), ns);
                    for cmd in elems {
                        self.elab_command(cmd);
                    }
                    self.elab_end(None);
                }
                None => {
                    for decl in elems {
                        self.elab_command(decl);
                    }
                }
            }
        } else if *kind == k.export {
            self.elab_export(stx);
        } else if let Some((ns, decl)) = self
            .expands_namespaced_declarations()
            .then(|| decls::expand_decl_namespace(stx))
            .flatten()
        {
            // `expandNamespacedDeclaration` (`Lean/Elab/Declaration.lean`, lines 150-158):
            // `namespace ns end_local_scope depth decl end ns`. Followed only when the scope
            // operations are observed ([`ContextTracker::elaborate_with`]): the namespaces it
            // registers and the declared names are the same either way (the declaration's own
            // registration, [`DeclRegistration`]), and its activations do not outlive it.
            self.expansion_depth += 1;
            // `namespace ns`, `end_local_scope depth`, the declaration and `end ns`: one
            // quotation of four commands (a null node).
            self.step(ElabStep::MacrosTried {
                kind,
                expanding: Some("Lean.Elab.Command.expandNamespacedDeclaration"),
            });
            self.step(ElabStep::Command(crate::syntax::kinds::null()));
            self.synthesized_step(&k.namespace);
            self.add_scopes(&ns, true);
            let depth = ns.get_num_parts();
            self.synthesized_step(&k.end_local_scope);
            self.record(|_| ScopeOp::SetDelimitsLocal(depth));
            self.elab_command(&decl);
            self.synthesized_step(&k.end);
            self.elab_end(Some(&ns));
            self.expansion_depth -= 1;
        } else if let Some(expansion) = self.expand(stx) {
            self.elab_expansion(&expansion);
        } else {
            // No macro expanded it: the toolchain's macros of the kind were all tried, then
            // its elaborator runs.
            self.step(ElabStep::MacrosTried {
                kind,
                expanding: None,
            });
            self.step(ElabStep::Elaborated(kind));
            self.record(|t| ScopeOp::Leaf {
                stx: stx.clone(),
                scope: t.head().scope.clone(),
            });
            self.register_declarations(stx);
        }
    }

    /// `elabCommand` after `expandMacroImpl?` expanded the command: the expansion in its place;
    /// a null node is a list of commands (`args.forM elabCommand`).
    fn elab_expansion(&mut self, expansion: &Syntax) {
        self.expansion_depth += 1;
        if expansion.is_of_kind(crate::syntax::kinds::null()) {
            self.step(ElabStep::Command(crate::syntax::kinds::null()));
            for cmd in expansion.get_args() {
                self.elab_command(cmd);
            }
        } else {
            self.elab_command(expansion);
        }
        self.expansion_depth -= 1;
    }

    /// `splitMutualPreamble` (`Lean/Elab/Declaration.lean`, lines 193-212): the number of
    /// leading `variable`, `universe`, `#check`, `set_option` and `open` commands of a `mutual`
    /// block's elements, when there is at least one and at least one element follows them.
    /// Followed only with an expander (mode N; mode G reads gold's deltas for `mutual`).
    fn mutual_preamble(&self, elems: &[Syntax]) -> Option<usize> {
        self.expander.as_ref()?;
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::MutualPreambleUnscoped {
            return None;
        }
        let k = kinds();
        let preamble = |stx: &Syntax| {
            let kind = stx.get_kind();
            kind == k.open
                || kind == k.set_option
                || kind == Name::dotted("Lean.Parser.Command.variable")
                || kind == Name::dotted("Lean.Parser.Command.universe")
                || kind == Name::dotted("Lean.Parser.Command.check")
        };
        let n = elems.iter().take_while(|e| preamble(e)).count();
        (n > 0 && n < elems.len()).then_some(n)
    }

    /// The expander's expansion of `stx` by the macros tried before the toolchain's
    /// ([`CommandExpander::expand_first`]; none without an expander or past the depth limit).
    fn expand_first(&self, stx: &Syntax) -> Option<Syntax> {
        let expander = self.expander.as_ref()?;
        if self.expansion_depth >= MAX_EXPANSION_DEPTH {
            return None;
        }
        let head = self.head();
        expander.expand_first(stx, &head.scope, &head.active)
    }

    /// The command a carrier elaborates in place ([`CommandExpander::carried`]; none without
    /// an expander).
    fn carried<'s>(&self, stx: &'s Syntax) -> Option<(&'s Syntax, bool)> {
        self.expander.as_ref()?.carried(stx)
    }

    /// Tells the expander one step of `elabCommand` ([`CommandExpander::elab_step`]).
    fn step(&self, step: ElabStep<'_>) {
        if let Some(expander) = &self.expander {
            expander.elab_step(step);
        }
    }

    /// The steps of a command a toolchain macro's quotation made (`section`, `end_local_scope`,
    /// `end`, `namespace`), whose elaborator the tracker follows.
    fn synthesized_step(&self, kind: &Name) {
        self.step(ElabStep::Command(kind));
        self.step(ElabStep::MacrosTried {
            kind,
            expanding: None,
        });
        self.step(ElabStep::Elaborated(kind));
    }

    /// The kinds the tracker elaborates itself with no macro of the toolchain expanding
    /// (`namespace`, `section`, `end`, `open`, `set_option`).
    fn scope_free(&self, kind: &Name) -> bool {
        let k = kinds();
        [&k.namespace, &k.section, &k.end, &k.open, &k.set_option].contains(&kind)
    }

    /// Whether `expandNamespacedDeclaration` is followed: only when the scope operations are
    /// observed.
    fn expands_namespaced_declarations(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::NoNamespacedExpansion {
            return false;
        }
        self.ops.is_some()
    }

    /// The expander's expansion of a command the tracker does not take apart (none without an
    /// expander).
    fn expand(&self, stx: &Syntax) -> Option<Syntax> {
        let expander = self.expander.as_ref()?;
        // `withIncRecDepth` with the default `maxRecDepth` (512): Lean throws "maximum recursion
        // depth has been reached"; here the command stays a leaf, which mode N reports as a
        // macro it did not expand.
        if self.expansion_depth >= MAX_EXPANSION_DEPTH {
            return None;
        }
        let head = self.head();
        expander.expand_in(stx, &head.scope, &head.active)
    }

    /// `registerNamespace` with the effect recorded.
    fn register_one(&mut self, ns: &Name) {
        if self.namespaces.register_one(ns) {
            self.effects.registered.push(ns.clone());
        }
    }

    /// `activateScoped ns` on the innermost level.
    fn activate(&mut self, ns: &Name) {
        let depth = self.levels.len() - 1;
        let level = self.head_mut();
        if level.active.contains(ns) {
            return;
        }
        Arc::make_mut(&mut level.active).insert(ns.clone());
        let id = level.id;
        self.activated.push((ns.clone(), depth, id));
        self.record(|_| ScopeOp::Activate(ns.clone()));
    }

    /// `addScope isNewNamespace header newNamespace`.
    fn add_scope(&mut self, is_new_namespace: bool, header: String, new_namespace: Name) {
        self.add_scope_with(
            is_new_namespace,
            header,
            new_namespace,
            ScopeFlags::default(),
        );
    }

    /// `addScope isNewNamespace header newNamespace isNoncomputable isPublic isMeta`
    /// (`Lean/Elab/BuiltinCommand.lean`, lines 48-63): the new scope is public (meta) when the
    /// enclosing one is or the section says so.
    fn add_scope_with(
        &mut self,
        is_new_namespace: bool,
        header: String,
        new_namespace: Name,
        flags: ScopeFlags,
    ) {
        self.register_one(&new_namespace);
        let mut level = self.head().clone();
        level.scope.header = header;
        level.scope.curr_namespace = new_namespace.clone();
        level.scope.is_namespace = is_new_namespace;
        level.scope.is_public = level.scope.is_public || flags.is_public;
        level.scope.is_meta = level.scope.is_meta || flags.is_meta;
        level.id = self.next_id;
        self.next_id += 1;
        self.levels.push(level);
        self.record(|_| ScopeOp::Push);
        if is_new_namespace {
            self.activate(&new_namespace);
        }
    }

    /// `addScopes header isNewNamespace`: one scope per component, outermost first. A numeric
    /// component anywhere makes it throw `invalid scope` before any scope is added (the
    /// recursion of `addScopes.go` reaches the numeric component before it returns to add the
    /// first scope).
    fn add_scopes(&mut self, header: &Name, is_new_namespace: bool) {
        self.add_scopes_with(header, is_new_namespace, ScopeFlags::default());
    }

    /// `addScopes header isNewNamespace isNoncomputable isPublic isMeta`: every scope gets the
    /// flags.
    fn add_scopes_with(&mut self, header: &Name, is_new_namespace: bool, flags: ScopeFlags) {
        if !decls::is_namespace_name(header) {
            if !header.is_anonymous() {
                self.effects
                    .issues
                    .push(ElabIssue::InvalidScope(header.clone()));
            }
            return;
        }
        for c in header.components() {
            if let crate::name::NameComponent::Str(s) = c {
                let curr = self.curr_namespace().clone();
                let new_namespace = if is_new_namespace {
                    Name::mk_str(&curr, s)
                } else {
                    curr
                };
                self.add_scope_with(is_new_namespace, s.to_owned(), new_namespace, flags);
            }
        }
    }

    /// `popScopes n` together with the scope list (`scopes.drop n`); the outermost level stays.
    fn pop_scopes(&mut self, n: usize) {
        for _ in 0..n {
            if self.levels.len() > 1 {
                let ended = self.levels.pop();
                self.record(|_| ScopeOp::Pop);
                #[cfg(feature = "instrument-faults")]
                if let (TrackerFault::OptionsKeptAtEnd, Some(ended)) = (self.fault, &ended) {
                    self.head_mut().scope.options = ended.scope.options.clone();
                }
                drop(ended);
            }
        }
    }

    /// `nameOfScopes scopes n`: the headers of the innermost `n` scopes as a name, truncated at
    /// the first anonymous scope going outwards (`nameOfScopes (s :: ss) (n+1) = if s.header ==
    /// "" then anonymous else .str (nameOfScopes ss n) s.header`).
    fn name_of_scopes(&self, n: usize) -> Name {
        let headers: Vec<&str> = self
            .levels
            .iter()
            .rev()
            .take(n)
            .map(|l| l.scope.header.as_str())
            .take_while(|h| !h.is_empty())
            .collect();
        headers
            .iter()
            .rev()
            .fold(Name::anonymous(), |acc, h| Name::mk_str(&acc, h))
    }

    /// `elabEnd`.
    fn elab_end(&mut self, header: Option<&Name>) {
        let num_scopes = self.levels.len();
        if num_scopes == 1 {
            self.effects.issues.push(ElabIssue::NoScope);
            return;
        }
        let end_size = header.map_or(1, Name::get_num_parts);
        match header {
            None => {
                let innermost = &self.head().scope.header;
                if !innermost.is_empty() {
                    let name = Name::mk_simple(innermost);
                    self.effects.issues.push(ElabIssue::MissingEndName(name));
                    return;
                }
            }
            Some(header) => {
                if end_size >= num_scopes {
                    self.effects
                        .issues
                        .push(ElabIssue::EndTooManyComponents(header.clone()));
                    return;
                }
                let scopes_name = self.name_of_scopes(end_size);
                if scopes_name != *header {
                    self.effects.issues.push(ElabIssue::EndNameMismatch {
                        given: header.clone(),
                        expected: scopes_name,
                    });
                    return;
                }
            }
        }
        self.pop_scopes(end_size);
    }

    /// `withWeakNamespace ns cmd` (the toolchain's, `Elab/Command/WithWeakNamespace.lean`,
    /// lines 26-31, and Mathlib's, `Mathlib/Util/WithWeakNamespace.lean`, lines 36-41, are the
    /// same function; `resolveNamespaceRelative` and Mathlib's `resolveNamespace` likewise).
    fn with_weak_namespace(&mut self, ns: &Name, cmd: &Syntax) {
        let old = self.curr_namespace().clone();
        let ns = resolve_namespace_relative(&old, ns);
        self.register_one(&ns);
        self.head_mut().scope.curr_namespace = ns;
        self.elab_command(cmd);
        self.head_mut().scope.curr_namespace = old;
    }

    /// The `macro_rules` of `scoped[NS] cmd` (`Mathlib/Tactic/ScopedNS.lean`): for `notation`,
    /// the mixfix commands and (with no documentation comment and no attributes) `attribute`,
    /// `with_weak_namespace _root_.NS` around the command made `scoped`.
    fn elab_scoped_ns(&mut self, stx: &Syntax) {
        let ns = stx.get_arg(4).get_id().clone();
        let cmd = stx.get_arg(6);
        if !decls::scoped_ns_accepts(stx, cmd) {
            self.effects.issues.push(ElabIssue::UnsupportedScopedNs);
            return;
        }
        let root = Name::mk_simple("_root_").append(&ns);
        // The command the rule makes: the outer documentation and attributes moved in and the
        // attribute kind `scoped` (`notation`, the mixfix commands, `notation3`), or every
        // attribute of `attribute [...]` made `scoped`.
        let made = match crate::command::wrap::scoped_ns_arm(stx) {
            crate::command::wrap::ScopedNsArm::Command(inner) => inner,
            crate::command::wrap::ScopedNsArm::Attribute(_) => {
                crate::command::wrap::scoped_attribute_command(cmd)
            }
            // No arm of Mathlib's `macro_rules` matches (an `attribute` element with its own
            // attribute kind, an erasure: `Mathlib/Tactic/ScopedNS.lean`, lines 57-59): the
            // macro throws `unsupportedSyntax`, no elaborator runs, nothing happens (step S4f,
            // finding B5).
            crate::command::wrap::ScopedNsArm::None => {
                #[cfg(feature = "instrument-faults")]
                if self.fault == TrackerFault::ScopedNsUnchanged {
                    self.with_weak_namespace(&root, cmd);
                    return;
                }
                self.effects.issues.push(ElabIssue::UnsupportedScopedNs);
                return;
            }
        };
        #[cfg(feature = "instrument-faults")]
        let made = if self.fault == TrackerFault::ScopedNsUnchanged {
            cmd.clone()
        } else {
            made
        };
        self.with_weak_namespace(&root, &made);
    }

    /// Step S4t ([`crate::env::generated`], rule (b)): the namespaces in which the command runs
    /// an instance-name generator: an `instance` without a name (`mkInstanceName`,
    /// `Lean/Elab/DeclNameGen.lean:270-278`), a `deriving` clause or command and the delta
    /// deriving (`mkInstName`, `Lean/Elab/Deriving/Util.lean:103-109`; `mkInstanceNameOfType`,
    /// `Lean/Elab/DeclNameGen.lean:291-304`): the current namespace, and for a namespaced
    /// declaration (`structure A.S … deriving C`) the namespace `expandNamespacedDeclaration`
    /// opens around it.
    fn note_instance_generators(&mut self, stx: &Syntax, curr: &Name, declared: &[DeclaredName]) {
        let anonymous_instance = declared.iter().any(|d| d.name.is_anonymous());
        let deriving = has_deriving_node(stx);
        if !anonymous_instance && !deriving {
            return;
        }
        let what = if anonymous_instance {
            "an instance without a name"
        } else {
            "a deriving"
        };
        let mut spaces = vec![curr.clone()];
        for d in declared {
            if let Some(full) = full_declared_name(curr, d) {
                let pre = full.get_prefix();
                if !spaces.contains(&pre) {
                    spaces.push(pre);
                }
            }
        }
        if let Some(g) = self.decls.generated.as_mut() {
            for ns in &spaces {
                g.note_instance_generator(ns, what);
            }
        }
    }

    /// Step S4t ([`crate::env::generated`], rule (a)'s narrowing): the auxiliary names the
    /// command's text gives below a constant, which Lean declares and the port does not enter:
    /// the name of every `let rec` and `where` declaration (`letRecDecl`,
    /// `Lean/Parser/Term.lean:839-844, 864-865`: `letDecl`'s `letIdDecl` / `letEqnsDecl`, whose
    /// `letId` holds the `binderIdent`, `:568-601`; Lean names it `declName ++ id`,
    /// `Lean/Elab/LetRec.lean:50`) and of every named parent (`structParent`,
    /// `Lean/Parser/Command.lean:306-307`: `extends h : P` declares the projection `S.h`).
    ///
    /// Also the structures whose fields Lean flattens from parents (a declaration with an
    /// `extends` clause, and Mathlib's `class abbrev`, which expands to a `class` with
    /// parents): `checkIfShadowingStructureField` (`Lean/Elab/DeclModifiers.lean:256-264`,
    /// called by `mkDeclName`) refuses `S.X` for every field `X` of
    /// `getStructureFieldsFlattened`, the inherited ones included, which the port does not
    /// enter (fixture `pl_gen_inherit`); and the computed fields of an inductive
    /// (`computedField`, `Lean/Parser/Command.lean:244-245`; `declName ++ fieldId`,
    /// `Lean/Elab/MutualInductive.lean:1643`).
    fn note_written_aux_names(&mut self, stx: &Syntax, curr: &Name, declared: &[DeclaredName]) {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::WrittenAuxDropped {
            return;
        }
        static KINDS: OnceLock<[Name; 4]> = OnceLock::new();
        let kinds = KINDS.get_or_init(|| {
            [
                Name::dotted("Lean.Parser.Term.letRecDecl"),
                Name::dotted("Lean.Parser.Command.structParent"),
                Name::dotted("Lean.Parser.Command.computedField"),
                Name::dotted("Lean.Parser.Command.extends"),
            ]
        });
        let mut found: Vec<Name> = Vec::new();
        let mut extends = false;
        let mut stack = vec![stx];
        while let Some(t) = stack.pop() {
            let kind = t.get_kind();
            let id = if kind == kinds[0] {
                // letRecDecl: docComment?, attributes?, letDecl, suffix; letDecl: the declaration;
                // its first child the `letId` node (a pattern declaration: the pattern's first
                // child, wider than Lean, never narrower).
                Some(t.get_arg(2).get_arg(0).get_arg(0).get_arg(0))
            } else if kind == kinds[1] {
                Some(t.get_arg(0).get_arg(0))
            } else if kind == kinds[2] {
                Some(t.get_arg(1))
            } else {
                extends |= kind == kinds[3];
                None
            };
            if let Some(id) = id.filter(|id| id.is_ident()) {
                found.push(id.get_id().clone());
            }
            stack.extend(t.get_args().iter());
        }
        let extending: Vec<Name> = declared
            .iter()
            .filter(|d| match d.structure_like {
                StructureLike::ClassAbbrev => true,
                StructureLike::Type => extends,
                StructureLike::No => false,
            })
            .filter_map(|d| full_declared_name(curr, d))
            .collect();
        if let Some(g) = self.decls.generated.as_mut() {
            for n in &found {
                g.note_written_aux(n);
            }
            for n in &extending {
                g.note_extending(n);
            }
        }
    }

    /// The namespaces the declarations of a command register (and those of the declarations
    /// a syntax-defining command adds), and the constants it declares (`mkDeclName`: the full
    /// name, `mkPrivateName env n` for a `private` one).
    fn register_declarations(&mut self, stx: &Syntax) {
        let curr = self.curr_namespace().clone();
        let exporting = self.head().scope.is_public;
        let is_module = self.decls.is_module;
        #[cfg(feature = "instrument-faults")]
        let is_module = is_module && self.fault != TrackerFault::OwnRegularPublic;
        let mut names = Vec::new();
        let declared = declared_names(stx);
        if self.decls.generated.is_some() {
            self.note_instance_generators(stx, &curr, &declared);
            self.note_written_aux_names(stx, &curr, &declared);
        }
        for d in declared {
            self.registration
                .namespaces_of(&curr, &d, &mut |n| names.push(n.clone()));
            if let Some(full) = full_declared_name(&curr, &d) {
                let main = &self.decls.main_module;
                let private = |n: Name, p: bool| if p { mk_private_name(main, &n) } else { n };
                let visibility = if d.private {
                    Visibility::Private
                } else if d.public {
                    Visibility::Public
                } else {
                    Visibility::Regular
                };
                let is_private = !visibility.is_inferred_public(exporting, is_module);
                // A member is `parent ++ m` with the member's own `applyVisibility` under
                // `withExporting (isExporting := !isPrivateName parent)`
                // (`Lean/Elab/Inductive.lean`, lines 35 and 79; `Lean/Elab/Structure.lean`,
                // lines 237-241, 282, 389, 424): private when the parent is, else when `private`.
                let members: Vec<(Name, bool)> = d
                    .members
                    .iter()
                    .map(|m| {
                        let p = is_private || m.private;
                        (private(full.append(&m.name), p), m.protected)
                    })
                    .collect();
                let constant = private(full, is_private);
                self.decls.own.add_const(constant, d.protected);
                for (m, protected) in members {
                    self.decls.own.add_const(m, protected);
                }
            }
        }
        decls::syntax_declaration_prefixes(stx, &curr, &mut |n| names.push(n.clone()));
        if let Some((constant, visibility)) = decls::syntax_declared_constant(stx, &curr) {
            // `elabSyntaxAbbrev` (`Lean/Elab/Syntax.lean`, lines 487-494) and the `meta def` of
            // `elabSyntax` (lines 473-478) go through `elabDeclaration` (exporting the scope's).
            let constant = if !visibility.is_inferred_public(exporting, is_module) {
                mk_private_name(&self.decls.main_module, &constant)
            } else {
                constant
            };
            self.decls.own.add_const(constant, false);
        }
        for n in names {
            self.register_one(&n);
        }
    }
}

/// Step S4t: the command has a `deriving` clause or is the `deriving instance` command (a node
/// of kind `Lean.Parser.Command.deriving` or `Lean.Parser.Command.derivingClass`).
fn has_deriving_node(stx: &Syntax) -> bool {
    static KINDS: OnceLock<[Name; 2]> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        [
            Name::dotted("Lean.Parser.Command.deriving"),
            Name::dotted("Lean.Parser.Command.derivingClass"),
        ]
    });
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        let kind = t.get_kind();
        if kinds.contains(&kind) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}

/// The first child of an `optional` node that is present (`$[$x $[…]?]?` in a quotation
/// pattern): `None` for the empty null node.
fn first_of_optional(stx: &Syntax) -> Option<&Syntax> {
    stx.get_args().first()
}

/// Whether `stx` (of kind `end`) matches `` `(end $[$header? $[.%$trailingDotTk?$_]?]?) ``:
/// two children; the optional empty, or an identifier and an optional that is empty or holds
/// two children (a quotation pattern compares kinds and arities, not atoms' text).
fn end_matches(stx: &Syntax) -> bool {
    if stx.get_num_args() != 2 {
        return false;
    }
    let null = crate::syntax::kinds::null();
    let opt = stx.get_arg(1);
    if !opt.is_of_kind(null) {
        return false;
    }
    match opt.get_args() {
        [] => true,
        [id, dot] => id.is_ident() && (dot.is_node_of(null, 0) || dot.is_node_of(null, 2)),
        _ => false,
    }
}

/// `resolveNamespaceRelative ns n`: `n` relative to `ns`, with `_root_` as the root.
pub fn resolve_namespace_relative(ns: &Name, n: &Name) -> Name {
    if *n == Name::mk_simple("_root_") {
        return Name::anonymous();
    }
    match n.view() {
        NameView::Str(p, s) => Name::mk_str(&resolve_namespace_relative(ns, p), s),
        NameView::Num(p, i) => Name::mk_num(&resolve_namespace_relative(ns, p), i),
        NameView::Anonymous => ns.clone(),
    }
}
