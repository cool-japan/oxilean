//! **Module summaries** (task 5.3, design W11 M4): what a module gives the files that import it,
//! by Lean's export rules, in a form that can be written to a file and read back.
//!
//! What Lean exports of a module, and so what a [`ModuleSummary`] holds:
//!
//! * the parser extension's **new entries** in registration order, global and scoped, never the
//!   local ones (`Lean/ScopedEnvExtension.lean:120-153`: `addEntryFn` puts global and scoped
//!   entries into `newEntries`; `addLocalEntry`, lines 262-290, changes the state stack only;
//!   `exportEntriesFn`, lines 155-170, exports `newEntries` at every `.olean` level because the
//!   parser extension sets no `exportEntry?`, `Lean/Parser/Extension.lean:409-415`): the
//!   categories ([`SummaryCategory`]) and the parser registrations ([`SummaryParser`], with the
//!   tree the importer compiles);
//! * the parser-typed constants the module declares ([`SummaryConst`]) with the definitions of
//!   the walked ones (`def` records: what `mkParserOfConstant` evaluates) and the character
//!   mappings they read;
//! * the parser aliases its initializers register ([`SummaryAlias`]; in force in an importer by
//!   the initializer rule of `Lean/Compiler/InitAttr.lean:192-233`, step S4);
//! * the namespaces it adds (`namespacesExt`, `Lean/Namespace.lean:23-58`);
//! * its declarations with their `protected` and `exported` flags ([`SummaryDecl`]) and its
//!   `export` aliases ([`SummaryExport`]);
//! * its own header: whether it is a `module`, and its imports (the edges of the module graph).
//!
//! A summary says whether its producer followed the whole module ([`SummaryStatus`]). Two
//! producers exist: the shipped toolchain records ([`super::toolchain::Toolchain`], every
//! toolchain module) and, in the tests, the grammar dump's records of Mathlib grouped by module.
//! A third producer is the driver's run over the module's own source
//! ([`ModuleSummary::of_run`], step S4 of the design).
//!
//! The serialized form is JSON ([`ModuleSummary::to_json`], [`ModuleSummary::from_json`]); a
//! reader refuses a summary of another format version.
//!
//! ```
//! use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryImport};
//! use oxilean_syntax::name::Name;
//!
//! let mut summary = ModuleSummary::new(Name::dotted("My.Notation"), false);
//! summary.imports.push(SummaryImport::plain(Name::dotted("Init")));
//! summary.namespaces.push(Name::dotted("My"));
//! let text = summary.to_json().expect("a summary serializes");
//! assert_eq!(ModuleSummary::from_json(&text), Ok(summary));
//! ```

use crate::grammar::{AliasRecord, DefRecord, MappingRecord, Scope, Tree};
use crate::module::Import;
use crate::name::{Name, NameComponent};
use crate::parser::{LeadingIdentBehavior, Prec, Prio};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The format version of [`ModuleSummary`]; changed with any change of the summary types.
/// Format 11 (step S4l): the types are those of format 10, but `user_code` holds entries a
/// writer of format 10 did not record (the stored functions of `reg` rows outside the closed
/// set, the rules with an in-force marker or a code right side of `binder_predicate`), so a
/// summary of format 10 is refused: read as format 11 it would leave importers known.
/// Format 13 (step S4o): the types are those of format 12, but `foreign_instances` follows the
/// class-head rule of [`crate::frontend::plain`]'s entry 4 (an instance from outside the
/// toolchain is harmless only when its class is declared outside the toolchain); a writer of
/// format 12 left out instances of toolchain classes at user types, so a summary of format 12
/// is refused: read as format 13 it would leave importers known.
/// Format 14 (step S4p): the types are those of format 13, but `foreign_instances` leaves out
/// the instances the class table narrows (an instance of a one-parameter toolchain class at a
/// user type, [`crate::frontend::plain`]'s entry 4). A summary of format 13 lists more
/// instances (the wide side), so reading it would not make a wrong known state; it is refused
/// all the same, so that every figure is computed by one rule and a cached summary is rebuilt.
/// Format 15 (step S4s, entry 0): `user_code` holds no `deriving` entry any more (the entry kind
/// is gone: a `deriving` clause registers no user code whatever its class, the module
/// documentation of `frontend::usercode`), and `foreign_instances` holds the instances of the
/// `RpcEncodable` handler's packet type; a summary of format 14 may hold the old entry.
/// Format 16 (step S4t, `env::generated`): `instance_namespaces`, the namespaces in which the
/// module ran an instance-name generator, `aux_names`, its written `where` / `let rec` /
/// parent / computed-field names, and `extending`, its structures with parents; a summary of format 15 has none, which an importer
/// reads as "every namespace" (the wide side), refused all the same so that a cached summary is
/// rebuilt.
/// Format 17 (step S4v, `env::generated` rule (f)): `touched`, the constants a declaring
/// attribute or command of the module was applied to (`attribute [ext] C`, `deriving instance
/// … for T`, `gen_injective_theorems% T`); a summary without it is read as "every constant"
/// (the wide side), refused all the same so that a cached summary is rebuilt.
/// Format 18 (step S4v, entry 4): `parentless`, the module's structures without parents, and
/// `parentless_extra`, the conditional members of their closed lists (`S.ext`, `S.ext_iff`
/// under `@[ext]`; `S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause); a summary without
/// them is read as "no structure known to be without parents" (the wide side), refused all
/// the same so that a cached summary is rebuilt.
/// Format 19 (step S4v, third run, item 1): `decl_kinds`, the kind of each constant a
/// declaration command of the module made (`def`, `theorem`, `abbrev`, `opaque`, `axiom`,
/// `instance`, `inductive`, `class inductive`, `structure`); a summary without it is read as
/// "no constant of a known kind" (the wide side), refused all the same so that a cached summary
/// is rebuilt.
/// Format 20 (step S4v, third run, item 2): `decl_structs`, what Lean's structure extension
/// holds for each structure of the module whose parents the port could follow (direct fields,
/// subobjects, parents, flattened fields); a summary without it is read as "no structure with
/// a record" (the wide side), refused all the same so that a cached summary is rebuilt.
/// Format 21 (step S4v, seventh run): `possible_exports`, the targets an `export` alias of
/// the module may have in Lean besides the port's; and the meaning of `touched` and
/// `decl_structs` changed in the sixth and seventh run (the touched set is the enumeration
/// over the open declarations and aliases Lean may hold; a record is made only when every
/// parent is certain or the only candidate), so a summary of format 20 is refused and rebuilt.
/// Format 22 (step S4v, eighth run): no new field; the meaning of `decl_kinds`, `decl_structs`
/// and `instance_namespaces` changed. A name that entered again has neither a kind nor a
/// record, an element of a `mutual` block is elaborated in the namespace of the block, and a
/// parent that a local declaration may answer gives no record; a summary of format 21 is
/// refused and rebuilt.
/// Format 23 (step S4v, eighth run, the findings of its check): `rewritten`, the definitions a
/// macro or elaborator from outside the toolchain can have rewritten, and `variable_let_recs`,
/// the `let rec` names of `variable` commands; and `decl_structs` has no record of a structure
/// whose parents such a rule can have rewritten. A summary of format 22 is refused and rebuilt.
/// Format 24 (step S4v, eighth run, its second fix round): `rewritten` also holds the names a
/// `with_decl_name%` term sets, constants or not, and the anonymous name when a macro may set
/// any. A summary of format 23 is refused and rebuilt.
/// Format 25 (step S4v, eighth run, its third fix round): `variable_let_recs` also holds the
/// names the module's templates write, the anonymous name when a template names a `let rec` by an
/// antiquotation, and the names of the module's imports; it no longer holds the other
/// identifiers of a `variable` command. A summary of format 24 is refused and rebuilt.
/// Format 26 (step S4v, eighth run, its fourth fix round): `stored_tactics`; `variable_let_recs`
/// also holds the `let rec` names of stored tactics and the `x_iff` of a `let rec x` with an
/// attribute, `aux_names` the latter too, `rewritten` the anonymous name for a `with_decl_name%`
/// of a stored tactic; `decl_kinds` and `namespaces` include the constants the handlers of the
/// syntax commands declare. A summary of format 25 is refused and rebuilt.
/// Format 27 (step S4v, ninth run): `touched_patterns`, for a touched set that stands for more
/// names than the writer lists in `touched`; every other field is as in format 26. A summary of
/// format 26 is refused and rebuilt.
/// Format 28 (step S4w): `possible_export_sets`, for an `export` alias with more targets than
/// the writer lists in `possible_exports`; and a pattern of `touched_patterns` may hold such a set
/// (`targets`: what an attribute touches through an alias, or through an `open N (x)`, with too
/// many targets to list). Every other field is as in format 27, and both forms say the same names.
/// A reader of format 27 would pass over the sets, so a summary of either format is refused by the
/// other's reader and rebuilt.
/// Format 29 (step S4w, the third fix of part A): the fields of format 28 with the same meaning. The
/// automaton of a set is written in its smallest form (`TargetBuilder::finish`), and an alias whose
/// `export` adds no target to its list keeps the list (`possible_exports`) where the writer of
/// format 28 wrote a set: the same names in fewer bytes, so the two writers differ in the bytes of
/// a summary with a set. A summary of format 28 is refused and rebuilt.
/// Format 30 (step S4w, part B, package 9): no new field; the meaning of
/// [`SummaryCommandRule::scope`] changed for the rule a definer command writes. The rule of a
/// `scoped macro`, of an `elab` and of a `binder_predicate` is recorded GLOBAL whatever kind the
/// command has (`Lean/Elab/Macro.lean`, lines 32-36; `Lean/Elab/ElabRules.lean`, `elabElab`;
/// `Lean/Elab/BinderPredicates.lean`, line 29), where the writer of format 29 recorded the kind
/// of the command: a rule scoped in the command's namespace, and no rule at all for a `local
/// elab` or a `local binder_predicate`. The old writer erred on the narrow side both times (a
/// rule that Lean has in force everywhere was read as in force inside one namespace only, or
/// not at all: an importer could call a command "without elaborator" that Lean elaborates). The
/// kind of such a rule may be private to its module (the kind of a `local` syntax,
/// `mkPrivateName`): the text of `ImportedRules::foreign_rule` (`src/frontend/cmdkinds.rs`)
/// says what a reader makes of it. And the fields that carried macros written as Lean code are
/// gone (fix turn 6 of that package): `code` of an entry of [`ModuleSummary::command_rules`]
/// (since format 4) and `macro_codes` (since format 6). A `macro` attribute outside the
/// toolchain, whatever body its definition has, is an entry of user code in force
/// ([`ModuleSummary::user_code`]), which every importer reads at its header; its rule is
/// recorded without a body. A summary of format 29 is refused and rebuilt.
///
/// Format 31 (step S4w, part B): one new field and other values. `constants` of a
/// macro's template ([`crate::command::cmd_macro::TemplateRecord`]) holds the constants its
/// identifiers denote where the macro is written, for the names whose reader is the parser
/// extension or a definition (S4w-75, S4w-76): a use in another namespace reads them. The scope of
/// a `scoped` parser that a command with a dotted name makes (`scoped syntax (name := X.c)` in `N`)
/// is `N.X`, where the writer of format 30 recorded `N` (entry S4w-74); the fields of a structure
/// a template declares are recorded without the template's macro scopes (S4w-67); a rule Lean
/// refuses for its kind is not recorded, and one it writes for another kind, or matches in a way
/// of its own, is recorded without its template (S4w-73, S4w-77); a
/// declaration Lean refuses for its name below `_root_` is not recorded (S4w-72). An importer
/// that read the old values would hold a parser active that Lean does not. A summary of format
/// 30 is refused and rebuilt.
///
/// Format 32 (step S4w, part B): no new field, other values. A declaration that Lean refuses, or
/// may refuse, because a `variable` command in force declares its universe (S4w-108) is recorded in
/// doubt, where the writer of format 31 recorded its constants. An attribute with user code, or a
/// term that runs some, in the term of an antiquotation is an entry of the user code in force
/// (S4w-65). An attribute on a function of `where`, a `let rec`, and an `initialize` counts for the
/// constant it is given to: an instance of a parser class and a hatch of the text evaluation are
/// recorded that were not (S4w-43). A name that may become `autoParam` is an entry of the user code
/// in force wherever it stands (S4w-70). An identifier a template wrote is read as what it denotes
/// where the macro is defined: the class of an instance, the type of a section variable, the
/// function of an `initialize`; `simprocs` is `None` when a declaration was made a simproc whose
/// name is not known (S4w-81). A rule that Lean refuses because the term of an antiquotation in its
/// template has another type than its place is recorded as one without a template, and a template
/// holds the node that a coercion puts around such a term (S4w-90). A summary of format 31 is
/// refused and rebuilt.
pub const SUMMARY_FORMAT: u32 = 32;

/// One import of a module's header (`Lean.Import`), as the module graph keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SummaryImport {
    /// The imported module.
    pub module: Name,
    /// `importAll` (`import all M`).
    #[serde(default)]
    pub all: bool,
    /// `isExported` (`public import M`, or any import of a file that is not a `module`).
    pub exported: bool,
    /// `isMeta` (`meta import M`).
    #[serde(default)]
    pub meta: bool,
}

impl SummaryImport {
    /// An import with Lean's defaults (`importAll := false`, `isExported := true`, `isMeta :=
    /// false`).
    pub fn plain(module: Name) -> SummaryImport {
        SummaryImport {
            module,
            all: false,
            exported: true,
            meta: false,
        }
    }

    /// The import as the module order reads it.
    pub fn to_import(&self) -> Import {
        Import {
            module: self.module.clone(),
            import_all: self.all,
            is_exported: self.exported,
            is_meta: self.meta,
        }
    }
}

impl From<&Import> for SummaryImport {
    fn from(i: &Import) -> SummaryImport {
        SummaryImport {
            module: i.module.clone(),
            all: i.import_all,
            exported: i.is_exported,
            meta: i.is_meta,
        }
    }
}

/// A category the module declares (`declare_syntax_cat`, `registerParserCategory`: a global
/// entry of the parser extension).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryCategory {
    /// The category.
    pub name: Name,
    /// Its declaration (`Lean.Parser.Category.<name>`).
    pub decl: Name,
    /// Its leading identifier behaviour.
    pub behavior: LeadingIdentBehavior,
    /// Its position among the module's entries, when the producer knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reg_index: Option<u32>,
}

/// Where a registration is in force (Lean's `AttributeKind` of an exported entry: a local entry
/// is never exported).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind", content = "ns")]
pub enum SummaryScope {
    /// In force wherever the module is loaded.
    Global,
    /// In force while the namespace is open.
    Scoped(Name),
}

/// A macro or command elaborator entry the module adds (an exported entry of `macroAttribute`
/// or `commandElabAttribute`, `Lean/KeyedDeclsAttribute.lean`: global and scoped entries, never
/// the local ones), in the order the module adds them. `elabCommand` tries an importer's macros
/// and elaborators of a kind before the ones of the modules it imports (the table lists the
/// newest first).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SummaryCommandRule {
    /// The kind; `None` when the producer could not name it (an unresolved `(kind := k)` or
    /// attribute argument): any kind may then have the rule.
    pub kind: Option<Name>,
    /// An elaborator (`elab`, `elab_rules`, `@[command_elab]`), not a macro (`macro`,
    /// `macro_rules`, `notation`, the mixfix commands, `@[macro]`).
    pub elab: bool,
    /// Where the entry is in force.
    pub scope: SummaryScope,
    /// The template of a `macro` command's rule (format 5): what the importers instantiate on
    /// their commands of the kind ([`crate::command::cmd_macro::CommandMacro::record`]). `None`
    /// for every other rule (`macro_rules`, `notation`, the mixfix commands, and a macro written
    /// as Lean code, `@[macro k] def f : Macro := …`, which is an entry of
    /// [`ModuleSummary::user_code`] too).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<crate::command::cmd_macro::TemplateRecord>,
}

impl SummaryCommandRule {
    /// A rule without template (an elaborator, or a macro the summary does not
    /// record).
    ///
    /// ```
    /// use oxilean_syntax::frontend::summary::{SummaryCommandRule, SummaryScope};
    /// use oxilean_syntax::name::Name;
    /// let r = SummaryCommandRule::new(Some(Name::dotted("a.b")), true, SummaryScope::Global);
    /// assert!(r.elab && r.template.is_none());
    /// ```
    pub fn new(kind: Option<Name>, elab: bool, scope: SummaryScope) -> SummaryCommandRule {
        SummaryCommandRule {
            kind,
            elab,
            scope,
            template: None,
        }
    }

    /// The same rule without its template.
    pub fn without_template(mut self) -> SummaryCommandRule {
        self.template = None;
        self
    }
}

/// A parser registration of the module (an exported entry of the parser extension): the
/// registration and the tree the importer compiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryParser {
    /// The category.
    pub cat: Name,
    /// The declaration registered.
    pub decl: Name,
    /// The node kind at the top of the tree, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Name>,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// The precedence of the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prec: Option<Prec>,
    /// The precedence of the left operand of a trailing parser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lhs_prec: Option<Prec>,
    /// The priority of the registration.
    pub prio: Prio,
    /// How it was registered: `descr` (a description) or `parser` (a parser-typed constant
    /// registered by a parser attribute). Builtin registrations are never in a summary: Lean's
    /// own initialisation registers them in every file.
    pub origin: String,
    /// Global or scoped.
    pub scope: SummaryScope,
    /// Its position among the module's entries (the order of registration).
    pub reg_index: u32,
    /// The module of the declaration (it may differ from the registering module).
    pub decl_module: Name,
    /// The source file of the declaration, when known (empty otherwise).
    #[serde(default)]
    pub file: String,
    /// The first line of the declaration, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Every definition and primitive the tree mentions.
    #[serde(default)]
    pub refs: Vec<Name>,
    /// `descr` or `expr`: the form of the tree.
    pub tree_form: String,
    /// The tree.
    pub tree: Tree,
}

/// A parser-typed constant the module declares (`Parser`, `TrailingParser`, `ParserDescr`,
/// `TrailingParserDescr`): what `syntax` and `ParserDescr.parser` resolve a name to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryConst {
    /// The constant (a private name in its `_private.` form).
    pub name: Name,
    /// The head of its type.
    pub ty: Name,
    /// `isMarkedMeta`: declared `meta` (or in a `meta section`, or generated by a syntax
    /// command); `None` when the producer does not know (the grammar dump's records). In a
    /// `module` importer an unmarked constant is usable as a parser only when its module's IR
    /// phases are not `.runtime` (`getIRPhases`, `Lean/Compiler/MetaAttr.lean`, lines 79-96).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<bool>,
}

/// A parser alias the module's initializers register (`register_parser_alias`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryAlias {
    /// The alias as the grammar dump records it.
    #[serde(flatten)]
    pub record: AliasRecord,
    /// Whether the `initialize` that registers it is `meta` (written in a `meta section` or as
    /// `meta initialize`); `None` when the producer does not know (the grammar dump's records do
    /// not say). Step S4 decides with it whether the alias is in force in an importer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_initializer: Option<bool>,
}

/// When Lean runs a function a registration stored (step S4h; the run times of the fields of
/// the toolchain's registrations, `frontend::initializers`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CodeRunTime {
    /// When a file imports the module (`addImportedFn`, `addImportedEntry`, `finalizeImport`).
    Import,
    /// At `open` / `namespace` of a namespace with scoped entries (`activateScoped`,
    /// `Lean/ScopedEnvExtension.lean`, lines 305-315).
    OpenNamespace,
    /// Where the attribute is applied or an entry is added (`add`, `getParam`, `addEntryFn`).
    Apply,
    /// At `attribute [-a]` (`erase`, `Lean/Attributes.lean`, lines 555-557).
    Erase,
    /// When the module's entries are exported at the end of a file (`exportEntriesFn`).
    Export,
    /// At a time not tied to one command, or not classified.
    Any,
}

/// **An entry of user code in force** (step S4h; design W11 user-code decision, D3.2 and
/// D3.5): code written outside the toolchain that Lean runs in a file importing the module,
/// where the port only reads text. An importer in which it is in force is the gap
/// [`super::StateGapCause::UserCodeInForce`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "entry")]
#[non_exhaustive]
pub enum UserCodeEntry {
    /// An `[init]` declaration (`initialize`, `@[init]`) that runs code at the import other
    /// than `register_parser_alias` items and calls of the closed set of registrations whose
    /// arguments run no code (`frontend::initializers`). No caller's answer
    /// lifts it (step S4m: a probe of real Lean cannot see what an initializer left running,
    /// such as a task it started).
    Initializer {
        /// The module.
        module: Name,
        /// What it is, in words.
        why: String,
    },
    /// A function an initializer's closed-set registration stores, which Lean runs later
    /// (`runs`). Nothing lifts it (no caller's answer lifts any entry since step S4m).
    StoredFunction {
        /// The module.
        module: Name,
        /// The registration function (`Lean.registerBuiltinAttribute`, ...).
        registration: Name,
        /// The parameter or field the function is given for (`add`, `addImportedFn`, ...).
        field: Name,
        /// When Lean runs it.
        runs: Vec<CodeRunTime>,
    },
    /// A constant tagged with an attribute whose `add`, `erase` or import evaluates it (step
    /// S4i, case 2 of rule E): an attribute that is no toolchain attribute (a user attribute,
    /// or a name that resolves to nothing), an `R` row of the door table (`undecided`
    /// included), or an `R-if-simproc` row on a simproc declaration (or a constant the port
    /// cannot tell); by `@[…]`, `attribute […]`, their `local` / `scoped` forms, or
    /// `attribute [-a]`.
    Attribute {
        /// The attribute, as `elabAttr` names it.
        attr: Name,
        /// The tagged constant as written (anonymous when the port cannot name it).
        decl: Name,
        /// The module.
        module: Name,
    },
    /// A rule whose expansion or elaboration is Lean code (step S4i, case 3): `elab`,
    /// `elab_rules`, a `macro` / `macro_rules` whose right side is not a template, a simproc
    /// declaration, `deprecated_syntax` with replacement code; or a template rule whose right
    /// side holds a door (finding K1/K2 of the door rounds).
    Rule {
        /// The command kind that declares it.
        kind: Name,
        /// Why it is code: the door kind on its right side, or the form.
        why: String,
        /// The module.
        module: Name,
    },
    /// A declaration form that feeds an evaluation site of the door table (step S4i, `site`
    /// rows `decl:<form>`): an explicit `autoParam T c` binder.
    DeclarationForm {
        /// The form (`autoParam`).
        form: String,
        /// The module.
        module: Name,
    },
}

impl UserCodeEntry {
    /// The module whose summary records the entry.
    pub fn module(&self) -> &Name {
        match self {
            UserCodeEntry::Initializer { module, .. }
            | UserCodeEntry::StoredFunction { module, .. }
            | UserCodeEntry::Attribute { module, .. }
            | UserCodeEntry::Rule { module, .. }
            | UserCodeEntry::DeclarationForm { module, .. } => module,
        }
    }

    /// Whether the entry is an initializer's (it runs in an importer only where Lean runs the
    /// module's initializers: [`super::alias::alias_in_force`]); the entries of step S4i are
    /// in force in every importer.
    pub fn is_initializer_entry(&self) -> bool {
        matches!(
            self,
            UserCodeEntry::Initializer { .. } | UserCodeEntry::StoredFunction { .. }
        )
    }
}

/// An attribute a module's initializer registers (format 9; decision D4.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryAttributeDef {
    /// The attribute's name (the `name` field or argument of the registration).
    pub attr: Name,
    /// The registering declaration (anonymous for an `initialize` without a name).
    pub decl: Name,
}

/// An entry of user code of the module ([`UserCodeEntry`], format 8): Lean runs it (or the
/// initializer that stores it) in an importer where [`super::alias::alias_in_force`] says the
/// initializer runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryUserCode {
    /// Whether the declaration is `meta` (`meta initialize`, or inside a `meta section`).
    pub meta: bool,
    /// The entry.
    #[serde(flatten)]
    pub entry: UserCodeEntry,
}

/// **A hatch through which Lean's compiled code of a constant differs from its text** (step
/// S4h, S-U0 of the W11 user-code decision, finding A11). Where the port evaluates a user's
/// definition from its text (a `ParserDescr`, `Parser` or scalar constant a `syntax` rule names
/// or a parser attribute registers), Lean evaluates the compiled constant
/// (`mkParserOfConstantUnsafe`, `Lean/Parser/Extension.lean`, lines 268-290, reached from
/// `compileParserDescr` at line 312 and, in every importer, from `mkLazyImportedParser`, lines
/// 371 and 398). The two agree under the premise that the compiled code of a definition
/// computes the value its text denotes, except where Lean lets the compiled code differ from
/// the text: these attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextEvalHatch {
    /// `@[implemented_by f]` (`Lean/Compiler/ImplementedByAttr.lean`, lines 46-67: a
    /// parametric attribute; `attribute [implemented_by f] c` after the definition is accepted
    /// in the same module and refused for a declaration of an imported module,
    /// `Lean/Attributes.lean`, line 327).
    ImplementedBy,
    /// `@[extern …]` (`Lean/Compiler/ExternAttr.lean`, lines 61-72: a parametric attribute,
    /// the same rules as `implemented_by`).
    Extern,
    /// `@[csimp]` on a lemma `@f = @g` (`Lean/Compiler/CSimpAttr.lean`, lines 55-60, 83-88
    /// and 104-113): code compiled after it calls `g` for `f`; given in any module, also by
    /// `attribute [csimp]`, for any constant `f`, the toolchain's included.
    Csimp,
}

impl TextEvalHatch {
    /// The attribute's name as written.
    pub fn attribute(self) -> &'static str {
        match self {
            TextEvalHatch::ImplementedBy => "implemented_by",
            TextEvalHatch::Extern => "extern",
            TextEvalHatch::Csimp => "csimp",
        }
    }
}

/// A hatch the module declares ([`TextEvalHatch`], format 8): the constant whose compiled code
/// differs from its text, as written (the name a constant must end with), or `None` when the
/// port cannot say which constant (a `csimp` lemma whose left side it does not read): then
/// every constant.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SummaryTextHatch {
    /// The constant (`None`: any constant).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Name>,
    /// The attribute.
    pub hatch: TextEvalHatch,
}

impl SummaryTextHatch {
    /// Whether the hatch may apply to `constant`: the written name's components are the last
    /// components of `constant` (`_root_` removed). Resolution of the written name gives the
    /// current namespace or an opened one before it, or a private prefix: a superset of what
    /// Lean resolves to.
    ///
    /// ```
    /// use oxilean_syntax::frontend::summary::{SummaryTextHatch, TextEvalHatch};
    /// use oxilean_syntax::name::Name;
    /// let h = SummaryTextHatch { target: Some(Name::dotted("B.c")), hatch: TextEvalHatch::Csimp };
    /// assert!(h.applies_to(&Name::dotted("A.B.c")));
    /// assert!(!h.applies_to(&Name::dotted("A.c")));
    /// ```
    pub fn applies_to(&self, constant: &Name) -> bool {
        let Some(target) = &self.target else {
            return true;
        };
        let target = target.erase_macro_scopes();
        let constant = constant.erase_macro_scopes();
        let mut written = target.components();
        if matches!(written.first(), Some(NameComponent::Str("_root_"))) {
            written.remove(0);
        }
        let full = constant.components();
        !written.is_empty()
            && written.len() <= full.len()
            && full[full.len() - written.len()..] == written[..]
    }
}

/// The constants a text-evaluated constant of the module read ([`TextEvalHatch`], format 8):
/// every constant the command that declared it looked up while computing it, and theirs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryTextDeps {
    /// The constant.
    pub constant: Name,
    /// What its value read, sorted.
    pub deps: Vec<Name>,
}

/// The first text-evaluated constant of a module whose compiled code differs from its text
/// under the hatches in force at the end of the module (format 8): its importers evaluate
/// the compiled constant (`mkLazyImportedParser`), so their state is the gap
/// [`super::StateGapCause::TextEvaluationDiffers`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextEvalDiff {
    /// The constant whose value the port computed from text.
    pub constant: Name,
    /// The constant under the hatch it reads (itself or one it read).
    pub through: Name,
    /// The hatch.
    pub hatch: SummaryTextHatch,
}

/// A declaration of the module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryDecl {
    /// The full name (a private name in its `_private.` form).
    pub name: Name,
    /// `protected`.
    #[serde(default)]
    pub protected: bool,
    /// In the module's exported part (what a `module` importer sees without `import all`).
    pub exported: bool,
}

/// An `export` alias of the module (`aliasExtension` entry): `alias ↦ target`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryExport {
    /// The alias.
    pub alias: Name,
    /// The declaration it stands for.
    pub target: Name,
}

/// The targets an `export` alias of the module may have in Lean, as a set (step S4w).
///
/// ```
/// use oxilean_syntax::frontend::summary::SummaryExportSet;
/// // A set always comes with the alias it belongs to.
/// assert!(serde_json::from_str::<SummaryExportSet>("{}").is_err());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryExportSet {
    /// The alias.
    pub alias: Name,
    /// The declarations it can stand for.
    pub targets: crate::env::generated::TargetSet,
}

/// Whether the producer followed the whole module.
///
/// `#[non_exhaustive]` since format 10 (step S4j): a match needs a wildcard arm.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "status")]
#[non_exhaustive]
pub enum SummaryStatus {
    /// Everything the module exports is in the summary.
    #[default]
    Complete,
    /// The producer reached a command whose effect it cannot know: what follows it is missing
    /// or not known to be Lean's.
    Partial {
        /// The index of that command (0-based, header excluded); `None` for the header.
        command_index: Option<usize>,
        /// Why, in words (the named cause of [`super::StateGapCause`]).
        cause: String,
    },
    /// **Assumed** (format 10; step S4j, D3.5): the run was made under
    /// [`super::Frontend::assume_user_code`] and every gap it met was user code
    /// ([`super::StateGapCause::UserCodeAssumed`]); the summary is complete under the
    /// assumption that this code left the parser state alone. An importer reads it as
    /// [`super::StateGapCause::UserCodeAssumed`] under the opt-in and as
    /// [`super::StateGapCause::ImportedSummaryPartial`] without it.
    Assumed {
        /// The command where the first user-code cause was passed over (0-based, header
        /// excluded); `None` for the header.
        first_command: Option<usize>,
        /// The first user-code cause, in words ([`super::AssumedUserCode::summary_text`]).
        entry: String,
    },
}

/// **What a module gives its importers** (see the [module documentation](self)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ModuleSummary {
    /// [`SUMMARY_FORMAT`].
    pub format: u32,
    /// The module.
    pub module: Name,
    /// Its header says `module`.
    pub is_module: bool,
    /// Its imports as `HeaderSyntax.imports` gives them (`Init` included unless it is a
    /// `prelude` module).
    pub imports: Vec<SummaryImport>,
    /// Its declared categories, in registration order.
    #[serde(default)]
    pub categories: Vec<SummaryCategory>,
    /// Its global and scoped parser registrations, in registration order.
    #[serde(default)]
    pub parsers: Vec<SummaryParser>,
    /// Its parser-typed constants.
    #[serde(default)]
    pub consts: Vec<SummaryConst>,
    /// The definitions of its parser-typed constants (`def` records: descriptions, walked bodies,
    /// opaque ones).
    #[serde(default)]
    pub defs: Vec<DefRecord>,
    /// Its character mappings (`mapping` records).
    #[serde(default)]
    pub mappings: Vec<MappingRecord>,
    /// The parser aliases it registers.
    #[serde(default)]
    pub aliases: Vec<SummaryAlias>,
    /// The namespaces it adds.
    #[serde(default)]
    pub namespaces: Vec<Name>,
    /// Its declarations.
    #[serde(default)]
    pub decls: Vec<SummaryDecl>,
    /// Its `export` aliases.
    #[serde(default)]
    pub exports: Vec<SummaryExport>,
    /// The targets an `export` alias of the module may have in Lean besides the one of
    /// [`Self::exports`] (format 21, step S4v, seventh run): the identifier of the `export`
    /// resolved through a constant the port entered from text, which Lean may not hold
    /// (`env::context::open`). Read only by the enumeration of the names Lean's resolution
    /// can ask (`env::names::resolution_asks` over `FileDecls::lean_view`), never by the
    /// resolution itself. Sorted; empty for a producer that reads Lean's own alias table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_exports: Vec<SummaryExport>,
    /// The same targets for an alias that has more than 4,096 of them (format 28, step S4w; none of its
    /// targets is in [`Self::possible_exports`] then): a set stands for its names as if they were
    /// listed. Sorted by alias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_export_sets: Vec<SummaryExportSet>,
    /// The macro and command elaborator entries it adds ([`SummaryCommandRule`]); `None` when
    /// the producer does not record them (the grammar dump's records, the toolchain's summaries:
    /// the toolchain's entries are `data/core.cmdkinds.jsonl`). An importer of a module whose
    /// summary does not say cannot know what a command of a kind registered there does.
    #[serde(default)]
    pub command_rules: Option<Vec<SummaryCommandRule>>,
    /// Its entries of user code in force in importers ([`SummaryUserCode`], format 8; step S4h,
    /// replacing format 7's `initializers`): the `[init]` declarations whose code the port does
    /// not follow and the functions its initializers' registrations store. `None` when the
    /// producer does not record them: the grammar dump's records and the toolchain's summaries
    /// were taken after Lean ran the initializers, so what they registered is in the records
    /// themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_code: Option<Vec<SummaryUserCode>>,
    /// The hatches of text evaluation the module declares ([`SummaryTextHatch`], format 8;
    /// step S4h). `None` when the producer does not record them (the grammar dump's records
    /// and the toolchain's summaries: the toolchain's values are taken from Lean's dump and
    /// native ports, never evaluated from text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_eval_hatches: Option<Vec<SummaryTextHatch>>,
    /// What the module's text-evaluated constants read ([`SummaryTextDeps`], format 8), sorted
    /// by constant; `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_eval_deps: Option<Vec<SummaryTextDeps>>,
    /// The first text-evaluated constant whose compiled code differs from its text at the end
    /// of the module ([`TextEvalDiff`], format 8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_eval_differs: Option<TextEvalDiff>,
    /// The tactic kinds of the `by` default values (`binderTactic`) of the module's binders and
    /// structure fields (format 9; step S4i, RunAt of rule E): Lean runs that tactic at every
    /// use site, whose tree does not show it. Sorted; `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_tactic_kinds: Option<Vec<Name>>,
    /// The simproc declarations of the module (`simproc`, `simproc_decl`, `dsimproc`,
    /// `dsimproc_decl`; format 9): an `attribute [simp] c` in an importer on one of them makes
    /// Lean evaluate it (the `R-if-simproc` rows). Sorted; `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simprocs: Option<Vec<Name>>,
    /// The attributes the module's initializers register, with the declaration that registers
    /// each (format 9; decision D4.1). An attribute that is no toolchain attribute is a
    /// registration of user code wherever it is applied; this names where it comes from.
    /// `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attributes_defined: Option<Vec<SummaryAttributeDef>>,
    /// The structures, inductive types and classes the module declares, by full name (format
    /// 12; step S4n, entry 4): a rigid head no goal of the toolchain's terms names, so an
    /// instance whose class or argument has one cannot match such a goal. `None` when not
    /// recorded (then none counts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_types: Option<Vec<Name>>,
    /// The instances the module makes whose conclusion the port cannot show harmless (format
    /// 12; step S4n, entry 4; [`super::plain::PlainCondition::ForeignInstance`]), described.
    /// `None` when not recorded: an importer outside the toolchain counts one in force.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_instances: Option<Vec<String>>,
    /// The namespaces in which the module ran an instance-name generator (an `instance` without
    /// a name, a `deriving`; format 16, step S4t, [`crate::env::generated`] rule (b)): an
    /// importer doubts a conclusion from the absence of an `inst…` name there. Sorted; `None`
    /// when not recorded (then every namespace is in doubt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_namespaces: Option<Vec<Name>>,
    /// The written auxiliary names of the module (format 16, step S4t, [`crate::env::generated`]
    /// rule (a)'s narrowing): every component of the name of a `where` / `let rec` declaration
    /// and of a named parent, which Lean declares below a constant and the port does not enter.
    /// Sorted; `None` when not recorded (then every component below one of the module's
    /// constants is in doubt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aux_names: Option<Vec<String>>,
    /// The module's structures whose fields Lean flattens from parents (format 16, step S4t,
    /// rule (a)'s narrowing: an `extends` clause, `class abbrev`): an importer doubts every
    /// component right below one (an inherited field). Sorted; `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extending: Option<Vec<Name>>,
    /// The constants a declaring attribute or command of the module was applied to (format 17,
    /// step S4v, rule (f) of `env::generated`): an importer doubts the names a generator of the
    /// attribute or command can have made below or beside one. Sorted; `None` when not
    /// recorded (then every constant is in doubt as touched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touched: Option<Vec<Name>>,
    /// The touched constants of [`Self::touched`] that the module reached through open
    /// declarations at or below a rewritten definition, where they are more than 4,096 (format
    /// 27, step S4v, ninth run): a pattern stands for its names as if they were listed. Empty
    /// when all are listed, and when `touched` is `None`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched_patterns: Vec<crate::env::generated::TouchedPattern>,
    /// The module's structures without parents (format 18, step S4v, entry 4 of
    /// `env::generated`): below one an importer doubts a lowercase component only when it is on
    /// rule (a)'s closed list. Sorted; `None` when not recorded (the wide side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parentless: Option<Vec<Name>>,
    /// The conditional members of those structures' closed lists (format 18): `S.ext`,
    /// `S.ext_iff` under `@[ext]`, `S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause.
    /// Sorted; `None` when not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parentless_extra: Option<Vec<Name>>,
    /// The kind of each constant a declaration command of the module made (format 19, step
    /// S4v, third run: rule (a) of `env::generated` per kind of constant): below one an
    /// importer doubts a lowercase component only when it is on the list of the kind. The
    /// constant's own name (private form included), sorted; `None` when not recorded (the
    /// wide side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decl_kinds: Option<Vec<(Name, crate::env::generated::DeclKind)>>,
    /// What Lean's structure extension holds for each structure of the module whose parents
    /// the port could follow (format 20, step S4v, third run, item 2:
    /// `env::structure_parents`): below a structure with parents an importer doubts a
    /// component only as a flattened field, a parent projection or a generated name; a
    /// structure that extends one reads its fields here. The constant's own name (private
    /// form included), sorted; `None` when not recorded (the wide side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decl_structs: Option<Vec<(Name, crate::env::structures::StructureRecord)>>,
    /// The module's definitions that a macro or elaborator from outside the toolchain can have
    /// rewritten (format 23, step S4v, eighth run, finding A-M2 of its check): an importer, who
    /// may not see the rule (a `local` one, one of a module it does not load), doubts every
    /// component below one, which can be a `let rec` of the expansion. Since format 24 also the
    /// names `with_decl_name%` sets (the anonymous one: every name). User names, sorted;
    /// `None` when not recorded (then every constant of the module counts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewritten: Option<Vec<Name>>,
    /// The names of the `let rec` declarations in binders of the module's `variable` commands
    /// (format 23, step S4v, eighth run): constants of the root namespace once a definition
    /// follows. Since format 25 also those its templates write, the anonymous name when a
    /// template takes one from an antiquotation, and those of its imports. Sorted; `None` when
    /// not recorded (then every name is in doubt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable_let_recs: Option<Vec<Name>>,
    /// Whether the module or one of its imports stores a tactic (an `autoParam`) that the
    /// declaration using it elaborates (format 26, step S4v, eighth run, finding R2A-2): then
    /// the names of `variable_let_recs` can lie below any declaration. `None` when not recorded
    /// (the wide side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_tactics: Option<crate::env::generated::StoredTactic>,
    /// Whether the producer followed the whole module. A JSON summary without the key reads
    /// [`SummaryStatus::Complete`], and one without `text_eval_differs` reads "no difference"
    /// (finding R2A-N1 of the second review of S4i to S4k): the driver trusts these two keys
    /// to come from the port's own writer ([`crate::frontend::export`] always writes the
    /// status and writes `text_eval_differs` whenever it found a difference); the other facts of rule E (`user_code`, `auto_tactic_kinds`,
    /// `text_eval_hatches`) read `None` when absent and give a gap outside the toolchain.
    #[serde(default)]
    pub status: SummaryStatus,
    /// Whether the run that made the summary passed over user code
    /// ([`super::Frontend::assume_user_code`], format 10): the status of such a run is
    /// [`SummaryStatus::Assumed`] where only user code stood in the way, and its
    /// [`SummaryStatus::Partial`] names the first gap that is not user code; without the opt-in
    /// a [`SummaryStatus::Partial`] names the first gap of any kind (a later real gap can hide
    /// behind a user-code cause). The contents besides the status are the same either way: the
    /// driver computes the same state with and without the opt-in.
    #[serde(default)]
    pub assumed_user_code: bool,
}

/// Why a serialized summary does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SummaryError {
    /// The text is not a summary.
    Json(String),
    /// The summary is of another format version.
    Format {
        /// The version the text carries.
        found: u32,
        /// [`SUMMARY_FORMAT`].
        expected: u32,
    },
}

impl fmt::Display for SummaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SummaryError::Json(e) => write!(f, "summary: {e}"),
            SummaryError::Format { found, expected } => {
                write!(f, "summary format {found}, this reader reads {expected}")
            }
        }
    }
}

impl std::error::Error for SummaryError {}

/// The format field alone, read before the rest.
#[derive(Deserialize)]
struct FormatOnly {
    format: u32,
}

impl ModuleSummary {
    /// The summary of a module that exports nothing yet.
    pub fn new(module: Name, is_module: bool) -> ModuleSummary {
        ModuleSummary {
            format: SUMMARY_FORMAT,
            module,
            is_module,
            imports: Vec::new(),
            categories: Vec::new(),
            parsers: Vec::new(),
            consts: Vec::new(),
            defs: Vec::new(),
            mappings: Vec::new(),
            aliases: Vec::new(),
            namespaces: Vec::new(),
            decls: Vec::new(),
            exports: Vec::new(),
            possible_exports: Vec::new(),
            possible_export_sets: Vec::new(),
            command_rules: None,
            user_code: None,
            text_eval_hatches: None,
            text_eval_deps: None,
            text_eval_differs: None,
            auto_tactic_kinds: None,
            instance_namespaces: None,
            aux_names: None,
            extending: None,
            touched: None,
            touched_patterns: Vec::new(),
            parentless: None,
            parentless_extra: None,
            decl_kinds: None,
            decl_structs: None,
            rewritten: None,
            variable_let_recs: None,
            stored_tactics: None,
            simprocs: None,
            attributes_defined: None,
            user_types: None,
            foreign_instances: None,
            status: SummaryStatus::Complete,
            assumed_user_code: false,
        }
    }

    /// The imports as the module order reads them.
    pub fn import_list(&self) -> Vec<Import> {
        self.imports.iter().map(SummaryImport::to_import).collect()
    }

    /// The serialized form (one JSON object).
    pub fn to_json(&self) -> Result<String, SummaryError> {
        serde_json::to_string(self).map_err(|e| SummaryError::Json(e.to_string()))
    }

    /// Reads a summary written by [`ModuleSummary::to_json`]; a summary of another format version
    /// is refused.
    pub fn from_json(text: &str) -> Result<ModuleSummary, SummaryError> {
        let format: FormatOnly =
            serde_json::from_str(text).map_err(|e| SummaryError::Json(e.to_string()))?;
        if format.format != SUMMARY_FORMAT {
            return Err(SummaryError::Format {
                found: format.format,
                expected: SUMMARY_FORMAT,
            });
        }
        let summary: ModuleSummary =
            serde_json::from_str(text).map_err(|e| SummaryError::Json(e.to_string()))?;
        let sets = &summary.possible_export_sets;
        if let Some(s) = sets.iter().find(|s| !s.targets.is_well_formed()) {
            return Err(SummaryError::Json(format!(
                "possible_export_sets: the set of {} was not written by this format",
                s.alias
            )));
        }
        let mut patterns = summary.touched_patterns.iter();
        if patterns.any(|p| p.targets.as_ref().is_some_and(|t| !t.is_well_formed())) {
            return Err(SummaryError::Json(
                "touched_patterns: a set of targets was not written by this format".to_string(),
            ));
        }
        Ok(summary)
    }

    /// The records of the summary as lines of the grammar dump (`parser`, `def`, `const`,
    /// `alias`, `mapping` and `category` records), for a [`crate::grammar::GrammarLayer`] that
    /// compiles its parsers. The counts of a `category` record (`kinds`, table sizes) are the
    /// dump's statistics, which no reader of a layer uses: they are written as 0.
    pub fn layer_lines(&self) -> Result<String, SummaryError> {
        let mut out = String::new();
        let mut push = |value: serde_json::Value| -> Result<(), SummaryError> {
            let line =
                serde_json::to_string(&value).map_err(|e| SummaryError::Json(e.to_string()))?;
            out.push_str(&line);
            out.push('\n');
            Ok(())
        };
        let tagged = |kind: &str, value: serde_json::Value| -> serde_json::Value {
            let mut value = value;
            if let serde_json::Value::Object(map) = &mut value {
                map.insert("type".to_owned(), serde_json::Value::from(kind));
            }
            value
        };
        for c in &self.categories {
            push(serde_json::json!({
                "type": "category",
                "name": c.name,
                "behavior": c.behavior,
                "origin": "declared",
                "decl": c.decl,
                "module": self.module,
                "scope": Scope::Global,
                "new_here": true,
                "kinds": 0,
                "leading_table_entries": 0,
                "leading_any": 0,
                "trailing_table_entries": 0,
                "trailing_any": 0,
            }))?;
        }
        for p in &self.parsers {
            let (scope, ns) = match &p.scope {
                SummaryScope::Global => (Scope::Global, None),
                SummaryScope::Scoped(ns) => (Scope::Scoped, Some(ns)),
            };
            push(serde_json::json!({
                "type": "parser",
                "cat": p.cat,
                "decl": p.decl,
                "kind": p.kind,
                "leading": p.leading,
                "prec": p.prec,
                "lhs_prec": p.lhs_prec,
                "prio": p.prio,
                "origin": p.origin,
                "scope": scope,
                "ns": ns,
                "reg_module": self.module,
                "reg_index": p.reg_index,
                "module": p.decl_module,
                "file": p.file,
                "line": p.line,
                "refs": p.refs,
                "tree_form": p.tree_form,
                "tree": to_value(&p.tree)?,
            }))?;
        }
        for d in &self.defs {
            push(tagged("def", to_value(d)?))?;
        }
        for c in &self.consts {
            push(serde_json::json!({
                "type": "const",
                "name": c.name,
                "module": self.module,
                "ty": c.ty,
            }))?;
        }
        for a in &self.aliases {
            push(tagged("alias", to_value(&a.record)?))?;
        }
        for m in &self.mappings {
            push(tagged("mapping", to_value(m)?))?;
        }
        Ok(out)
    }
}

/// A record as a JSON value.
fn to_value<T: Serialize>(record: &T) -> Result<serde_json::Value, SummaryError> {
    serde_json::to_value(record).map_err(|e| SummaryError::Json(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::{DescrTree, GrammarLayer, LayerKind};

    fn notation_summary() -> ModuleSummary {
        let mut s = ModuleSummary::new(Name::dotted("My.Notation"), true);
        s.imports.push(SummaryImport::plain(Name::dotted("Init")));
        s.categories.push(SummaryCategory {
            name: Name::dotted("myCat"),
            decl: Name::dotted("Lean.Parser.Category.myCat"),
            behavior: LeadingIdentBehavior::Default,
            reg_index: Some(0),
        });
        s.parsers.push(SummaryParser {
            cat: Name::dotted("term"),
            decl: Name::dotted("My.termW11tok"),
            kind: Some(Name::dotted("My.termW11tok")),
            leading: true,
            prec: Some(1024),
            lhs_prec: None,
            prio: 1000,
            origin: "descr".to_owned(),
            scope: SummaryScope::Scoped(Name::dotted("My")),
            reg_index: 1,
            decl_module: Name::dotted("My.Notation"),
            file: String::new(),
            line: None,
            refs: Vec::new(),
            tree_form: "descr".to_owned(),
            tree: Tree::Descr(DescrTree::Symbol {
                val: "w11tok".to_owned(),
            }),
        });
        s.consts.push(SummaryConst {
            name: Name::dotted("My.termW11tok"),
            ty: Name::dotted("Lean.ParserDescr"),
            meta: Some(true),
        });
        s.decls.push(SummaryDecl {
            name: Name::dotted("My.termW11tok"),
            protected: false,
            exported: true,
        });
        s.exports.push(SummaryExport {
            alias: Name::dotted("w11"),
            target: Name::dotted("My.termW11tok"),
        });
        s.status = SummaryStatus::Partial {
            command_index: Some(3),
            cause: "a cause".to_owned(),
        };
        s
    }

    #[test]
    fn a_summary_reads_back_equal() {
        let s = notation_summary();
        let text = s.to_json().expect("serializes");
        assert_eq!(ModuleSummary::from_json(&text), Ok(s));
    }

    #[test]
    fn another_format_is_refused() {
        let mut s = notation_summary();
        s.format = SUMMARY_FORMAT + 1;
        let text = s.to_json().expect("serializes");
        assert_eq!(
            ModuleSummary::from_json(&text),
            Err(SummaryError::Format {
                found: SUMMARY_FORMAT + 1,
                expected: SUMMARY_FORMAT
            })
        );
        assert!(matches!(
            ModuleSummary::from_json("{}"),
            Err(SummaryError::Json(_))
        ));
    }

    #[test]
    fn layer_lines_load_as_a_grammar_layer() {
        let s = notation_summary();
        let text = s.layer_lines().expect("lines");
        let layer = GrammarLayer::parse(LayerKind::Mathlib, &text).expect("the lines load");
        let entry = layer
            .parser(&Name::dotted("term"), &Name::dotted("My.termW11tok"))
            .expect("the parser record");
        assert_eq!(entry.reg_module, Name::dotted("My.Notation"));
        assert_eq!(entry.ns, Some(Name::dotted("My")));
        assert_eq!(entry.reg_index, Some(1));
        assert_eq!(layer.categories().count(), 1);
        assert_eq!(layer.consts().count(), 1);
    }
}
