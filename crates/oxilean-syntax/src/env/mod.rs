//! The native environment of the parser: the data model of Lean's scoped extension.
//!
//! In mode N (no gold data) this crate keeps, between commands, the state Lean keeps in its
//! environment for the parser: the parser extension (tokens, kinds, categories with their
//! tables), the namespaces, the scopes of the file. This module is where that state lives and
//! where [`crate::parser::ParserEnv`] is implemented for it.
//!
//! # What is here
//!
//! The parts of Lean's environment the parser reads, each following the Lean source named:
//!
//! * [`state::OrderedState`]: the parser extension state as a set of active entries, each with
//!   the time it entered ([`EntryTier`]: builtin, imported by module order and `reg_index`,
//!   in-file by command and activation, `open … in`), with counted tokens and kinds and the
//!   category tables built in Lean's order (every list newest first). Measured: the tables of the
//!   environments `import Lean, Lake` and `import Mathlib` rebuilt from the dump equal real
//!   Lean's, list for list (test `gold_order`).
//! * [`scoped::EntrySpec`] (a registration with its module and `reg_index`),
//!   [`scoped::ScopedIndex`] (`scopedEntries`: per namespace in activation order) and
//!   [`scoped::activate`] (`activateScoped` on the parser extension).
//! * [`names::NamespaceSet`] (`isNamespace`, `registerNamespace`), [`names::ConstTable`] and
//!   [`names::resolve_global_name`] (`resolveGlobalName`).
//! * [`decls`]: the declarations name resolution sees (`env.contains`, `isProtected`, the
//!   aliases of `export`), from the per-module data of the grammar dump and the file's own
//!   commands ([`decls::FileDecls`]).
//! * [`view::StateEnv`]: the implementation of [`crate::parser::ParserEnv`] over these parts,
//!   with the parsers made by an injected [`view::ParserBuilder`].
//! * [`context::ContextTracker`]: the scope stack of the file with options (`namespace` /
//!   `section` / `end` with its failing cases, `… in` with rule E41's quirks), `open` and
//!   `export` in all forms with Lean's resolution of namespaces and declarations, the
//!   namespaces and constants declarations register, and per command the namespaces it
//!   activated in Lean's order ([`context::CommandEffects`]); the parser context of the next
//!   command ([`context::ContextTracker::module_context`]).
//! * [`names::ModuleNamespaces`]: the namespaces each module registers, so that a file sees
//!   those of the modules whose data it loads.
//! * The option readers of the parser ([`context::doc_comment_is_verso`],
//!   [`context::module_doc_is_verso`], [`context::set_option_value`]).
//!
//! * [`stack::ParserStateStack`] (mode N, wave W11): the parser extension's state stack, one
//!   [`state::OrderedState`] per open scope (`pushScope`, `popScope`, `addEntry`,
//!   `addScopedEntry`, `addLocalEntry` with the local-scope delimiter `setDelimitsLocal`,
//!   `activateScoped`; `Lean/ScopedEnvExtension.lean`): local entries leave the state when their
//!   scope ends, as in Lean, by popping the level they were added to.
//!
//! The module loop of mode N that applies the entries of the file's own syntax commands to the
//! stack is the driver of [`crate::frontend`] (wave W11, steps S2 and S2b), not this module.
//!
//! Rules of the studies implemented here: **E41** (options, namespaces and open declarations in
//! the parser context), **E47** (scoped and local syntax), **C50-C56** (the commands that change
//! scopes: `namespace`, `section`, `end`, `open`, `set_option`, the `in` combinator).
//!
//! # Namespaces: two measured facts
//!
//! `open N`, `namespace`-relative resolution and `_root_.N` ask Lean's `isNamespace`, which reads
//! the namespace extension of the environment. Two facts of real Lean that the model must keep
//! (measured by the Mathlib dump, item 7b of its result, `w8b-dump-mathlib.result.json`, with the
//! format notes it requested; the records are [`crate::grammar::NamespacesRecord`]):
//!
//! * **visibility follows public imports.** A namespace registered by a module is a namespace in
//!   a file only if that module is reached from the file's header through public imports: the
//!   non-public imports of a dependency are not loaded. Four of six `open` targets that the
//!   whole import graph would resolve are `unknown namespace` for Lean for this reason; the
//!   closure is computed in [`crate::module`];
//! * **the environment dump has no namespaces that only theorems create.** The namespaces
//!   records of an environment dump come from `.olean` files built with asynchronous
//!   elaboration, so a prefix registered only by a theorem (or its auxiliary constants) on an
//!   asynchronous branch is absent there, and Lean's `isNamespace` is `false` for it after
//!   import (the other two of the six). A per-file dump, made with `Elab.async = false`, does
//!   contain such prefixes for the file itself: for the state after import use the
//!   environment's records, for the file's own commands the in-file behaviour.
//!
//! # Types this track must use
//!
//! [`crate::parser::ParserCategory`], [`crate::parser::PrattParsingTables`],
//! [`crate::parser::TableEntry`] and [`crate::parser::TokenMap`] for the tables (lists newest
//! first); [`crate::token::TokenTable`]; [`crate::parser::KindSet`];
//! [`crate::parser::OpenDecl`] and [`crate::parser::Options`];
//! the records of [`crate::grammar`] as input.
//!
//! # Sharing
//!
//! Every command boundary takes a snapshot ([`crate::parser::EnvRef`]) and every `section`,
//! `namespace` and `… in` copies the top state. All large parts are therefore behind [`Arc`]
//! and are copied on write: a snapshot costs a few reference counts, and a change copies the
//! one map or category it touches. The tables that grow with every command (the file's own
//! constants, aliases, namespaces and what `env::generated` records of them) are trees whose
//! copies share their nodes (`env::shared`): there a change copies the path to its key.

pub mod context;
pub mod decls;
pub mod generated;
pub(crate) mod ident;
pub(crate) mod known;
pub mod names;
pub mod scoped;
pub(crate) mod shared;
pub mod stack;
pub mod state;
pub mod structure_parents;
pub mod structures;
pub mod view;

#[cfg(feature = "instrument-faults")]
pub use context::TrackerFault;
pub use context::{
    resolve_namespace, Activated, CommandEffects, CommandExpander, ContextTracker,
    DeclRegistration, EffectSet, ElabIssue, ElabStep, LeanRegistration, NoObserver, ScopeObserver,
};
pub use decls::{FileDecls, ImportedDecls, ModuleDecls, ModuleView, OwnDecls};
pub use names::{resolve_global_name, ConstTable, Declarations, ModuleNamespaces, NamespaceSet};
pub use scoped::{
    activate, Activation, ActivationError, EntrySpec, Placed, ScopedIndex, ScopedItem,
};
#[cfg(feature = "instrument-faults")]
pub use state::StateFault;
pub use state::{ActiveParser, CategoryDecl, EntryKey, OrderedState, RetierError, StateError};
pub use view::{mk_private_name, ParserBuilder, StackEval, StateEnv};

use crate::name::Name;
use crate::parser::{OpenDecl, Options};
use std::sync::Arc;

/// How an entry was added: Lean's `AttributeKind`, with the namespace of a scoped entry
/// (`ScopedEnvExtension.Entry` has `global` and `scoped ns`; local entries are never stored).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryScope {
    /// In force everywhere the module is imported, and in the rest of the file.
    Global,
    /// In force where the namespace is active.
    Scoped(Name),
    /// In force until the enclosing scope of the file ends.
    Local,
}

/// **When an entry entered the parser extension state**: the key of Lean's insertion order
/// (rule E25a; review-modes F2). The variants are ordered as Lean inserts: all builtin entries
/// (registered by the binary's initialisation) before all imported ones (replayed module by
/// module when the header is processed), those before the entries of the file's commands, and
/// those before what an `open … in` of the command being parsed activates. Inside a variant the
/// fields order lexicographically, in the order they are declared.
///
/// A table list is newest first, so the entry with the greatest tier comes first in its list
/// ([`state::OrderedState`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryTier {
    /// Registered by Lean's own initialisation (`@[builtin_…_parser]`, builtin categories).
    Builtin {
        /// The position of the registering module in the binary's initialisation order (the
        /// module order of the toolchain environment, `core.modules.txt`).
        module: u32,
        /// The position among that module's builtin registrations (`reg_index`).
        reg_index: u32,
    },
    /// Replayed from an imported module (`addImportedFn`).
    Imported {
        /// The position of the module in the file's module order ([`crate::module::order`]).
        module: u32,
        /// The position of the entry among the entries of that module (`reg_index`).
        reg_index: u32,
    },
    /// Added while the file's commands were elaborated: syntax the file declares, and scoped
    /// entries activated by `open` / `namespace`.
    InFile {
        /// The number of the command whose elaboration added it (the state shows it from the
        /// next command on).
        step: u32,
        /// For a scoped entry, the position of its namespace among the namespaces the command
        /// activated, in activation order; 0 for entries the command declares.
        activation: u32,
        /// For an activated scoped entry, the position of its module in the module order (the
        /// file itself after every imported module); for a declared entry 0.
        module: u32,
        /// The entry's place among those of the same step, activation and module (`reg_index`,
        /// or the order of declaration for a local entry, which has none).
        index: u32,
    },
    /// Activated for the command being parsed only, by an `open … in` around it.
    OpenIn {
        /// The number of the activation within the command, in order.
        seq: u32,
        /// The position of the entry's module in the module order.
        module: u32,
        /// Its `reg_index` (or declaration order).
        index: u32,
    },
}

/// The part of `Lean.Elab.Command.Scope` the parser reads: what `namespace`, `section`, `open`
/// and `set_option` change for the commands that follow.
#[derive(Clone, Debug, Default)]
pub struct CommandScope {
    /// `header`: the name given to `namespace` or `section` (`""` for an anonymous section and
    /// for the outermost scope); `end` checks it.
    pub header: String,
    /// `opts`.
    pub options: Options,
    /// `currNamespace`.
    pub curr_namespace: Name,
    /// `openDecls`, newest first.
    pub open_decls: Arc<[OpenDecl]>,
    /// Whether the scope was opened by `namespace` (as opposed to `section`); a compound
    /// `namespace A.B` opens one scope per component.
    pub is_namespace: bool,
    /// `isPublic`: inside a `public section` (inherited by every scope opened inside it,
    /// `addScope`, `Lean/Elab/BuiltinCommand.lean`, line 56). A declaration command of a
    /// `module` file runs with exporting on there (`elabDeclaration`,
    /// `Lean/Elab/Declaration.lean`, line 162), so its declarations are public unless `private`.
    pub is_public: bool,
    /// `isMeta`: inside a `meta section` (inherited likewise, line 57).
    pub is_meta: bool,
    /// `attrs` holds `expose`: inside an `@[expose] section` (inherited likewise, line 58; no other
    /// attribute stands there). In a `module` file the body of a public definition is elaborated on
    /// the exported environment there (`Lean/Elab/MutualDef.lean`, lines 1360-1389); of a `meta`
    /// one only where [`CommandScope::is_meta`] holds as well.
    pub is_exposed: bool,
    /// Not a field of Lean's `Scope`: `Some` when the command is an element of a `mutual` block,
    /// with the local declaration of every element of the block (short name, full user name).
    /// The element is elaborated in the current namespace whatever its name (no
    /// `expandNamespacedDeclaration`, `Lean/Elab/Declaration.lean:252-270`). Set only in the
    /// scope of a leaf the tracker gives its observer.
    pub mutual_locals: Option<Arc<[(Name, Name)]>>,
}

/// A parser-typed constant the environment knows (a `const` record of the dump, or a
/// declaration of the file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParserConstInfo {
    /// The module that declares it; `None` for a declaration of the file being parsed.
    pub module: Option<Name>,
    /// `true` for `ParserDescr`/`TrailingParserDescr`.
    pub is_descr: bool,
    /// `true` for a leading parser.
    pub leading: bool,
}
