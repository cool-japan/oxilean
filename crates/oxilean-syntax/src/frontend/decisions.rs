//! **One decision for every command kind of the toolchain** (design W11, M2, class 1, as
//! corrected by step S4f): what mode N does with a command whose kind is in
//! `data/core.cmdkinds.jsonl` and that no rule of an import or of the file expands or
//! elaborates first.
//!
//! The design's first text (class 1: "no parser effect unless the kind is in the closed list
//! of plan D4") was not true for a user's file: the D4 sweep measured the pinned corpus, not
//! every toolchain kind (`#guard_msgs in`, `#time`, `run_cmd`, `#eval`,
//! `declare_simp_like_tactic`, `register_sym_simp_attr` change the parser state; the S4d
//! review, findings A-F2 to A-F4, A-F9, B2). The rule now: a toolchain kind keeps the state
//! known without being followed only when the Lean source of its elaborator shows that it
//! neither elaborates a carried command, nor runs code the user wrote, nor registers anything
//! the driver's state holds (tokens, parsers, categories, parser aliases, namespaces and
//! scopes, declared names, command rules, options the parser or the header reads, macro scope
//! numbers beyond its own step). Every kind of the data has exactly one entry in
//! [`TOOLCHAIN_DECISIONS`]; the test `every_toolchain_kind_has_one_decision` checks the table
//! against the data both ways.
//!
//! Each entry names its Lean source at the pinned version (Lean v4.37.0-rc1, `src/lean/`).

use crate::name::Name;
use std::collections::HashMap;
use std::sync::OnceLock;

/// What mode N does with a command of a toolchain kind (see the module documentation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// The tracker (`env::context`) or the driver follows the command itself; the Lean
    /// function it ports.
    Tracker(&'static str),
    /// A handler of the command registry follows it; the Lean function its port follows.
    Handler(&'static str),
    /// The elaborator elaborates a carried command (argument `at` of the node) in place: with
    /// `elabCommandTopLevel` when `top_level` (a fresh quotation context and macro scope
    /// counter, `Lean/Elab/Command.lean`, lines 925-937), else with `elabCommand`.
    Carrier {
        /// The elaborator, file and line.
        elaborator: &'static str,
        /// The carried command's argument index.
        at: usize,
        /// `elabCommandTopLevel` instead of `elabCommand`.
        top_level: bool,
    },
    /// The toolchain's `deriving instance … for …` command (step S4s, entry 0), decided by the
    /// rule of the text that the module documentation of `frontend::usercode` argues from
    /// Lean's source: in a state the port calls known every deriving handler that can run is
    /// the toolchain's (a handler of user code is registered only during initialization, by an
    /// import's initializer that rule E counts at the importer's header), and the toolchain's
    /// handlers and the delta deriving add declarations only; the instances among them enter
    /// the plain context through `frontend::instances`, a foreign rule is the E4 check of the
    /// driver. No parser effect, whatever the caller's measured answers say; the Lean source.
    Deriving(&'static str),
    /// A macro of the toolchain whose expansion registers something and that the port does not
    /// expand: the named gap `MacroNotExpanded`; the Lean definition.
    MacroNotExpanded(&'static str),
    /// A macro of the toolchain the port expands by its hand port
    /// ([`super::toolchain_macros`], step S4g): the expansion is elaborated in the command's
    /// place. Reached here only when the port gave no expansion (the macro's error, or a
    /// command of another shape): the named gap `MacroNotExpanded`; the Lean definition.
    Expanded(&'static str),
    /// An elaborator of the toolchain that elaborates the command its quotation builds and
    /// otherwise changes nothing the driver's state holds, expanded by its hand port
    /// ([`super::toolchain_macros`], step S4g) like a macro. Reached here only when the port
    /// gave no expansion (a command of another shape): the named gap
    /// `ElabCommandEffectUnknown`; the Lean definition.
    ElabExpanded(&'static str),
    /// No macro and no elaborator in `lean` (an elaborator built into another binary, Lake's
    /// `builtin_command_elab`): Lean's "elaboration function … has not been implemented".
    NoElaborator(&'static str),
    /// The elaborator registers something the driver's state holds and the port does not
    /// follow it: the named gap `ElabCommandEffectUnknown`; the reason, with its source.
    Gap(&'static str),
    /// Without parser effect: the Lean source lines of the elaborator that show it.
    NoEffect(&'static str),
    /// A door of the door table (`data/doors.tsv`, a `kind … C` row; step S4i, rule E): the
    /// elaborator evaluates code taken from the command, the gap `UserCodeRunAt` from this
    /// command on whatever the caller's measured answers say; the evaluation site.
    Door(&'static str),
}

use Decision::{
    Carrier, Deriving, Door, ElabExpanded, Expanded, Gap, Handler, MacroNotExpanded, NoEffect,
    NoElaborator, Tracker,
};

/// The decision for every command kind of `data/core.cmdkinds.jsonl`, by kind.
pub(crate) const TOOLCHAIN_DECISIONS: &[(&str, Decision)] = &[
    // Lake's DSL: `scoped syntax` of `Lake.DSL` (lake/Lake/DSL/Syntax.lean) with
    // `builtin_command_elab` / `builtin_macro` entries that only the `lake` binary holds.
    ("Lake.DSL.cacheServiceCommand", NoElaborator("lake/Lake/DSL/Syntax.lean (scoped syntax); its elaborator is builtin_command_elab of the lake binary")),
    ("Lake.DSL.externLibCommand", NoElaborator("lake/Lake/DSL/Extern.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.inputDirCommand", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.inputFileCommand", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.leanExeCommand", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.leanLibCommand", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.libraryFacetDecl", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.metaIf", NoElaborator("lake/Lake/DSL/Meta.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.moduleFacetDecl", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.packageCommand", NoElaborator("lake/Lake/DSL/Package.lean:21 builtin_command_elab of the lake binary")),
    ("Lake.DSL.packageFacetDecl", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.postUpdateDecl", NoElaborator("lake/Lake/DSL/Package.lean:49 builtin_macro of the lake binary")),
    ("Lake.DSL.requireDecl", NoElaborator("lake/Lake/DSL/Require.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.scriptDecl", NoElaborator("lake/Lake/DSL/Script.lean builtin_command_elab of the lake binary")),
    ("Lake.DSL.targetCommand", NoElaborator("lake/Lake/DSL/Targets.lean builtin_command_elab of the lake binary")),
    // Lake's own declaration macros: their expansions declare constants.
    ("Lake.builtinFacetCommand", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (declarations)")),
    ("Lake.configDecl", MacroNotExpanded("lake/Lake/Config/Meta.lean expandConfigDecl (structure and instances)")),
    ("Lake.customDataDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lake.dataTypeDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lake.facetDataDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lake.familyDef", MacroNotExpanded("lake/Lake/Util/Family.lean macro_rules (axiom and instance)")),
    ("Lake.hydrateOpaqueTypeCmd", MacroNotExpanded("lake/Lake/Util/OpaqueType.lean macro_rules (declarations)")),
    ("Lake.libraryDataDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lake.moduleDataDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lake.nonemptyTypeCmd", MacroNotExpanded("lake/Lake/Util/OpaqueType.lean macro_rules (declarations)")),
    ("Lake.packageDataDecl", MacroNotExpanded("lake/Lake/Build/Data.lean macro_rules (instance)")),
    ("Lean.Elab.Command.aux_def", Gap("Lean/Elab/AuxDef.lean:40-47 elabCommand of a `meta def` with a name from mkAuxDefName (a declared name)")),
    ("Lean.Elab.Command.reprove", NoEffect("Lean/Util/Reprove.lean:27-55 reproveDecl runs the tactics and addAndCompile-s a declaration named by mkFreshUserName (macro scopes: not reachable from text; the counter is restored by withInitQuotContext); doors in its tactics are in the command tree; 62-67")),
    ("Lean.Elab.ConfigEval.declareCommandConfig", MacroNotExpanded("Lean/Elab/ConfigEval/Builtins.lean elabDeclareCommandConfig (declarations)")),
    ("Lean.Elab.ConfigEval.declareCoreConfigElab", MacroNotExpanded("Lean/Elab/ConfigEval/Builtins.lean elabDeclareCoreConfigElab (declarations)")),
    ("Lean.Elab.ConfigEval.declareTacticConfig", MacroNotExpanded("Lean/Elab/ConfigEval/Builtins.lean elabDeclareTacticConfig (declarations)")),
    ("Lean.Elab.ConfigEval.declareTermConfigElab", MacroNotExpanded("Lean/Elab/ConfigEval/Builtins.lean elabDeclareTermConfigElab (declarations)")),
    ("Lean.Elab.ConfigEval.defEvalConfigItemCmd", Gap("Lean/Elab/ConfigEval/Builtins.lean:77 declares the evaluation function (a declared name)")),
    ("Lean.Elab.ConfigEval.deriveEvalExprUsingMeta", Gap("Lean/Elab/ConfigEval/Builtins.lean:47 declares an instance (a declared name)")),
    ("Lean.Elab.ConfigEval.ensureEvalExprInstance", Gap("Lean/Elab/ConfigEval/Builtins.lean:33 may declare an instance (a declared name)")),
    ("Lean.Elab.ConfigEval.ensureEvalTermExprInstances", MacroNotExpanded("Lean/Elab/ConfigEval/Builtins.lean expandEnsureEvalTermExprInstance (scoped macro)")),
    ("Lean.Elab.ConfigEval.ensureEvalTermInstance", Gap("Lean/Elab/ConfigEval/Builtins.lean:26 may declare an instance (a declared name)")),
    ("Lean.Elab.Html.htmlCmd", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Data/Html/Elab.lean:141-143)")),
    ("Lean.Elab.Tactic.commandConfigElab", MacroNotExpanded("Lean/Elab/Tactic/Config.lean macro_rules (declarations)")),
    ("Lean.Elab.Tactic.configElab", MacroNotExpanded("Lean/Elab/Tactic/Config.lean macro_rules (declarations)")),
    ("Lean.Elab.Term.Quotation.commandElab_stx_quot_", MacroNotExpanded("Lean/Elab/Quotation.lean macro_rules (a command quotation used as a command)")),
    ("Lean.Grind.grindLintCheck", NoEffect("Lean/Elab/Tactic/Grind/Lint.lean:189 checks and logs (liftTermElabM, no modifyEnv)")),
    ("Lean.Grind.grindLintInspect", NoEffect("Lean/Elab/Tactic/Grind/Lint.lean:139 inspects and logs")),
    ("Lean.Grind.grindLintMute", NoEffect("Lean/Elab/Tactic/Grind/Lint.lean:60 modifyEnv of the grind lint extension only")),
    ("Lean.Grind.grindLintSkip", NoEffect("Lean/Elab/Tactic/Grind/Lint.lean:39 modifyEnv of the grind lint extension only")),
    ("Lean.Linter.«command_Register_linter_set_:=_»", ElabExpanded("Lean/Linter/Sets.lean:18-20, 34-38 insertLinterSet (linterSetsExt, not parser state), then elabCommand of `meta initialize name : Lean.Option Bool ← Lean.Linter.registerSet `name` (frontend::toolchain_macros)")),
    ("Lean.Meta.Grind._root_.Lean.Parser.Command.registerGrindAttr", Handler("Lean/Meta/Tactic/Grind/RegisterCommand.lean macro (command::generated::elab_register_grind_attr)")),
    ("Lean.Meta.Simp._root_.Lean.Parser.Command.registerSimpAttr", Handler("Lean/Meta/Tactic/Simp/RegisterCommand.lean macro (command::generated::elab_register_simp_attr)")),
    ("Lean.Meta.Sym.DSimp.commandDeclare_eval_bin__", MacroNotExpanded("Lean/Meta/Sym/DSimp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Meta.Sym.DSimp.commandDeclare_eval_bin_bitwise__", MacroNotExpanded("Lean/Meta/Sym/DSimp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Meta.Sym.DSimp.commandDeclare_eval_bin_bool_pred__", MacroNotExpanded("Lean/Meta/Sym/DSimp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Meta.Sym.Simp._root_.Lean.Parser.Command.registerSymSimpAttr", MacroNotExpanded("Lean/Meta/Sym/Simp/RegisterCommand.lean:15-21 (initialize and `syntax … : attr`)")),
    ("Lean.Meta.Sym.Simp.commandDeclare_eval_bin__", MacroNotExpanded("Lean/Meta/Sym/Simp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Meta.Sym.Simp.commandDeclare_eval_bin_bitwise__", MacroNotExpanded("Lean/Meta/Sym/Simp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Meta.Sym.Simp.commandDeclare_eval_bin_bool_pred__", MacroNotExpanded("Lean/Meta/Sym/Simp/EvalGround.lean macro_rules (declarations)")),
    ("Lean.Option.registerBuiltinOption", MacroNotExpanded("Lean/Data/Options.lean macro_rules (builtin_initialize: an option and a declared name)")),
    ("Lean.Option.registerOption", Expanded("Lean/Data/Options.lean:234-256 registerOption, declWithDeprecation (frontend::toolchain_macros: an `initialize` with Lean.Option.register)")),
    ("Lean.Parser.Command.InternalSyntax.end_local_scope", Tracker("Lean/Elab/BuiltinCommand.lean:123-125 elabEndLocalScope (env::context, setDelimitsLocal)")),
    ("Lean.Parser.Command.InternalSyntax.without_check_deprecated", Carrier { elaborator: "Lean/Elab/BuiltinCommand.lean:538-540 elabWithoutCheckDeprecated: elabCommand stx[1]", at: 1, top_level: false }),
    ("Lean.Parser.Command.addDocString", NoEffect("Lean/Elab/BuiltinCommand.lean:568-580 elabAddDeclDoc: the docstring extension only")),
    ("Lean.Parser.Command.assertNotExists", NoEffect("Lean/Elab/AssertExists.lean:133-156 checks and records an assertion")),
    ("Lean.Parser.Command.assertNotImported", NoEffect("Lean/Elab/AssertExists.lean:158-181 checks and records an assertion")),
    ("Lean.Parser.Command.attribute", Tracker("Lean/Elab/Declaration.lean:301-340 elabAttr (frontend::rules::OwnRules::note_command: macro / command_elab entries and erasures)")),
    ("Lean.Parser.Command.binderPredicate", Handler("Lean/Elab/BinderPredicates.lean:16 elabBinderPred (command::macro_cmd::elab_binder_predicate)")),
    ("Lean.Parser.Command.check", NoEffect("Lean/Elab/BuiltinCommand.lean:461-463 elabCheck: elaborates and logs")),
    ("Lean.Parser.Command.checkAssertions", NoEffect("Lean/Elab/AssertExists.lean:183-190 logs")),
    ("Lean.Parser.Command.check_failure", NoEffect("Lean/Elab/BuiltinCommand.lean:507-510 elabCheckFailure: elaborates and logs")),
    ("Lean.Parser.Command.classAbbrev", MacroNotExpanded("Init/NotationExtra.lean macro_rules (class and instance declarations)")),
    ("Lean.Parser.Command.contractDeclVal", NoEffect("Lean/Elab/Tactic/Do/Contract.lean:220-226 elabContractNotice: logs a notice")),
    ("Lean.Parser.Command.declaration", Tracker("Lean/Elab/Declaration.lean:149-161 expandNamespacedDeclaration, elabDeclaration (env::context; declarations with parser attributes: command::pdef)")),
    ("Lean.Parser.Command.deprecatedSyntax", NoEffect("Lean/Elab/BuiltinCommand.lean:841-855 elabDeprecatedSyntax: the two deprecated-syntax extensions only")),
    ("Lean.Parser.Command.deprecated_module", NoEffect("Lean/Elab/BuiltinCommand.lean:767-780 the deprecated-module extension only")),
    ("Lean.Parser.Command.deriving", Deriving("Lean/Elab/Deriving/Basic.lean:358-385 elabDeriving: delta deriving (:340-357, processDefDeriving :178-268) or the handlers of derivingHandlersRef (:290-309, registered only while initializing, :282-288); declarations and instances only (step S4s)")),
    ("Lean.Parser.Command.docs_to_verso", Door("door table: any-kind:Lean.Doc.given (Lean/Elab/BuiltinCommand.lean:294-300 elaborates the docstrings as Verso)")),
    ("Lean.Parser.Command.dumpAsyncEnvState", NoEffect("Lean/Elab/BuiltinCommand.lean:760-765 prints")),
    ("Lean.Parser.Command.elab", Handler("Lean/Elab/ElabRules.lean:83 elabElab (command::macro_cmd)")),
    ("Lean.Parser.Command.elab_rules", Handler("Lean/Elab/ElabRules.lean:72 elabElabRules (frontend::rules)")),
    ("Lean.Parser.Command.end", Tracker("Lean/Elab/BuiltinCommand.lean:244-273 elabEnd (env::context)")),
    ("Lean.Parser.Command.eoi", NoEffect("Lean/Elab/BuiltinCommand.lean:657-658 elabEoi: nothing")),
    ("Lean.Parser.Command.eval", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Elab/BuiltinEvalCommand.lean:301-304)")),
    ("Lean.Parser.Command.evalBang", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Elab/BuiltinEvalCommand.lean:306-309)")),
    ("Lean.Parser.Command.exit", NoEffect("Lean/Elab/BuiltinCommand.lean:651-652 logs a warning")),
    ("Lean.Parser.Command.export", Tracker("Lean/Elab/BuiltinCommand.lean:303-315 elabExport (env::context)")),
    ("Lean.Parser.Command.genInjectiveTheorems", Gap("Lean/Elab/GenInjective.lean:15-20 declares the injectivity theorems and ctorIdx (declared names)")),
    ("Lean.Parser.Command.grindAnnotated", NoEffect("Lean/Elab/Tactic/Grind/Annotated.lean:34-48 the grind-annotated extension only")),
    ("Lean.Parser.Command.grindPattern", NoEffect("Lean/Elab/Tactic/Grind/Main.lean:24-60 adds an E-matching pattern to the grind extension")),
    ("Lean.Parser.Command.guardCmd", Door("door table: Lean.Elab.Tactic.GuardExpr.evalGuardCmd (Lean/Elab/Tactic/Guard.lean:156-168 evaluates the user's Bool)")),
    ("Lean.Parser.Command.guardExprCmd", NoEffect("Lean/Elab/Tactic/Guard.lean:147-153 compares two terms")),
    ("Lean.Parser.Command.import", NoEffect("Lean/Elab/BuiltinCommand.lean:654-655 throws 'invalid import command'")),
    ("Lean.Parser.Command.importPath", NoEffect("Lean/Elab/AssertExists.lean:101-115 logs the import path")),
    ("Lean.Parser.Command.in", Tracker("Lean/Elab/BuiltinCommand.lean:545-566 expandInCmd (env::context)")),
    ("Lean.Parser.Command.include", NoEffect("Lean/Elab/BuiltinCommand.lean:582-595 modifyScope of includedVars only (not read by the parser)")),
    ("Lean.Parser.Command.initGrindNorm", NoEffect("Lean/Elab/Tactic/Grind/Main.lean:155-170 the grind normalizer extension only")),
    ("Lean.Parser.Command.init_quot", Gap("Lean/Elab/BuiltinCommand.lean:291-292 addDecl quotDecl (declares Quot, Quot.mk, Quot.lift, Quot.ind)")),
    ("Lean.Parser.Command.initialize", Handler("Lean/Elab/Declaration.lean:360 elabInitialize (command handlers: register_parser_alias)")),
    ("Lean.Parser.Command.macro", Handler("Lean/Elab/Macro.lean:18 elabMacro (command::macro_cmd, command::cmd_macro)")),
    ("Lean.Parser.Command.macro_rules", Handler("Lean/Elab/MacroRules.lean:46 elabMacroRules (frontend::rules)")),
    ("Lean.Parser.Command.mixfix", Handler("Lean/Elab/Notation.lean expandMixfix (command::notation::elab_mixfix)")),
    ("Lean.Parser.Command.moduleDoc", NoEffect("Lean/Elab/BuiltinCommand.lean:28-40 the module-doc extension only")),
    ("Lean.Parser.Command.mutual", Tracker("Lean/Elab/Declaration.lean:193-289 expandMutualPreamble / Element / Namespace, elabMutual (env::context)")),
    ("Lean.Parser.Command.namespace", Tracker("Lean/Elab/BuiltinCommand.lean:104-107 elabNamespace (env::context)")),
    ("Lean.Parser.Command.notation", Handler("Lean/Elab/Notation.lean:135 elabNotation (command::notation)")),
    ("Lean.Parser.Command.omit", NoEffect("Lean/Elab/BuiltinCommand.lean:597-638 modifyScope of omittedVars only (not read by the parser)")),
    ("Lean.Parser.Command.open", Tracker("Lean/Elab/BuiltinCommand.lean:317-322 elabOpen (env::context)")),
    ("Lean.Parser.Command.print", NoEffect("Lean/Elab/Print.lean:278-286 logs")),
    ("Lean.Parser.Command.printAxioms", NoEffect("Lean/Elab/Print.lean:300-313 logs")),
    ("Lean.Parser.Command.printEqns", NoEffect("Lean/Elab/Print.lean:315-320 logs (equation theorems are realized, not declared by name in the file)")),
    ("Lean.Parser.Command.printSig", NoEffect("Lean/Elab/Print.lean:288-298 logs")),
    ("Lean.Parser.Command.printTacTags", NoEffect("Lean/Elab/Tactic/Doc.lean:113-140 reads the parser extension and logs")),
    ("Lean.Parser.Command.recallCmd", NoEffect("Lean/Elab/Recall.lean:45-50 withoutModifyingEnv around the whole check")),
    ("Lean.Parser.Command.recallQuestionCmd", NoEffect("Lean/Elab/Recall.lean:34-43 logs a suggestion")),
    ("Lean.Parser.Command.recommended_spelling", NoEffect("Lean/Elab/RecommendedSpelling.lean:18-29 the recommended-spelling extension only")),
    ("Lean.Parser.Command.registerErrorExplanationStx", Door("door table: Lean.Elab.ErrorExplanation.elabRegisterErrorExplanation (Lean/Elab/ErrorExplanation.lean:98-120 evalExpr of the user's metadata)")),
    ("Lean.Parser.Command.registerSymDSimp", Gap("Lean/Elab/Tactic/Grind/RegisterSymDSimp.lean:20-60 elaborates the user's procedures and registers a variant; not shown to leave the state alone")),
    ("Lean.Parser.Command.registerSymSimp", Gap("Lean/Elab/Tactic/Grind/RegisterSymSimp.lean:24-70 elaborates the user's procedures and registers a variant; not shown to leave the state alone")),
    ("Lean.Parser.Command.registerTryTactic", Gap("Lean/Elab/Tactic/Try.lean:318-345 elabCommand of a generated `def _auxTryTactic<hash>` (a declared name)")),
    ("Lean.Parser.Command.register_tactic_tag", NoEffect("Lean/Elab/Tactic/Doc.lean:50-55 the tactic-tag extension only")),
    ("Lean.Parser.Command.section", Tracker("Lean/Elab/BuiltinCommand.lean:109-121 elabSection (env::context)")),
    ("Lean.Parser.Command.set_option", Tracker("Lean/Elab/BuiltinCommand.lean:522-526 elabSetOption (env::context)")),
    ("Lean.Parser.Command.showDeprecatedModules", NoEffect("Lean/Elab/BuiltinCommand.lean:782-795 logs")),
    ("Lean.Parser.Command.syntax", Handler("Lean/Elab/Syntax.lean:486 elabSyntax (command::syntax_cmd)")),
    ("Lean.Parser.Command.syntaxAbbrev", Handler("Lean/Elab/Syntax.lean:489 elabSyntaxAbbrev (command::syntax_cmd)")),
    ("Lean.Parser.Command.syntaxCat", Handler("Lean/Elab/Syntax.lean:308 elabDeclareSyntaxCat (command::syntax_cmd)")),
    ("Lean.Parser.Command.synth", NoEffect("Lean/Elab/BuiltinCommand.lean:512-520 synthesizes and logs")),
    ("Lean.Parser.Command.tactic_extension", NoEffect("Lean/Elab/Tactic/Doc.lean:34-48 the tactic-doc extension only")),
    ("Lean.Parser.Command.universe", NoEffect("Lean/Elab/BuiltinCommand.lean:288-289 addUnivLevel to the scope's levelNames (not read by the parser)")),
    ("Lean.Parser.Command.unlock_limits", Gap("Lean/Elab/BuiltinCommand.lean:528-534 sets maxHeartbeats, maxRecDepth, synthInstance.maxHeartbeats in the scope's options (the driver's scope options)")),
    ("Lean.Parser.Command.variable", Tracker("Lean/Elab/BuiltinCommand.lean:421-440 elabVariable (command::pdef::vars::SectionVars, the driver)")),
    ("Lean.Parser.Command.version", NoEffect("Lean/Elab/BuiltinCommand.lean:640-649 logs")),
    ("Lean.Parser.Command.where", NoEffect("Lean/Elab/BuiltinCommand.lean:660-680 logs")),
    ("Lean.Parser.Command.withExporting", Carrier { elaborator: "Lean/Elab/BuiltinCommand.lean:754-758 elabWithExporting: withExporting (elabCommand cmd)", at: 1, top_level: false }),
    ("Lean.Parser.Command.withWeakNamespace", Tracker("Lean/Elab/Command/WithWeakNamespace.lean:34 elabWithWeakNamespace (env::context)")),
    ("Lean.Parser.Tactic.declareSimpLikeTactic", MacroNotExpanded("Init/Meta.lean:46-65 (`syntax … : tactic` and a `@[macro] meta def`)")),
    ("Lean.Parser.Tactic.normCastAddElim", NoEffect("Lean/Elab/Tactic/NormCast.lean:279-286 adds a norm_cast lemma (simp extension) only")),
    ("Lean.Parser.cbvSimprocPattern", NoEffect("Lean/Elab/Tactic/CbvSimproc.lean:20-60 the cbv simproc extension only")),
    ("Lean.Parser.cbvSimprocPatternBuiltin", NoEffect("Lean/Elab/Tactic/CbvSimproc.lean:62-80 the builtin cbv simproc table only")),
    ("Lean.Parser.checkSimp", MacroNotExpanded("Lean/Elab/CheckTactic.lean expandCheckSimp (an `example`)")),
    ("Lean.Parser.checkSimpFailure", MacroNotExpanded("Lean/Elab/CheckTactic.lean expandCheckSimpFailure (an `example`)")),
    ("Lean.Parser.checkTactic", NoEffect("Lean/Elab/CheckTactic.lean:28-51 runs the tactic in runTermElabM and logs")),
    ("Lean.Parser.checkTacticFailure", NoEffect("Lean/Elab/CheckTactic.lean:53-70 runs the tactic in runTermElabM and logs")),
    ("Lean.Parser.commandSeal__", MacroNotExpanded("Init/Notation.lean macro_rules (`attribute [local irreducible]`)")),
    ("Lean.Parser.commandUnseal__", MacroNotExpanded("Init/Notation.lean macro_rules (`attribute [local semireducible]`)")),
    ("Lean.Parser.discrTreeKeyCmd", NoEffect("Lean/Elab/Tactic/DiscrTreeKey.lean:50-57 logs")),
    ("Lean.Parser.discrTreeSimpKeyCmd", NoEffect("Lean/Elab/Tactic/DiscrTreeKey.lean:59-66 logs")),
    ("Lean.Parser.resetGrindAttrs", NoEffect("Lean/Elab/Tactic/Grind/Main.lean:143-151 empties the grind extension")),
    ("Lean.Parser.simprocPattern", NoEffect("Lean/Elab/Tactic/Simproc.lean:19-46 the simproc extension only")),
    ("Lean.Parser.simprocPatternBuiltin", NoEffect("Lean/Elab/Tactic/Simproc.lean:48-60 the builtin simproc table only")),
    ("Lean.Parser.timeCmd", Carrier { elaborator: "Lean/Elab/Time.lean:23-27 elabTimeCmd: elabCommand stx", at: 1, top_level: false }),
    ("Lean.Parser.«command_Builtin_cbv_simproc_decl_(_):=_»", MacroNotExpanded("Init/CbvSimproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Builtin_dsimproc_decl_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Builtin_grind_propagator____:=_»", MacroNotExpanded("Init/Grind/Propagator.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Builtin_simproc_decl_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Cbv_simproc_decl_(_):=_»", MacroNotExpanded("Init/CbvSimproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Dsimproc_decl_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command_Grind_propagator___(_):=_»", Gap("Init/Grind/Propagator.lean: a command kind with no global macro or elaborator in the data (its macro is keyed by another kind); not shown to be Lean's message")),
    ("Lean.Parser.«command_Simproc_decl_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Builtin_cbv_simproc____(_):=_»", MacroNotExpanded("Init/CbvSimproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Builtin_dsimproc__[_]_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Builtin_simproc__[_]_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Cbv_simproc____(_):=_»", MacroNotExpanded("Init/CbvSimproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Dsimproc__[_]_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.Parser.«command__Simproc__[_]_(_):=_»", MacroNotExpanded("Init/Simproc.lean macro_rules (declarations)")),
    ("Lean.PostprocessTraces.postprocessStoredTracesCmd", Door("door table: Lean.Elab.PostprocessTraces.evalPostprocessor (Lean/PostprocessTraces/StoredTraces.lean:173-185)")),
    ("Lean.PostprocessTraces.postprocessTracesCmd", Door("door table: Lean.Elab.PostprocessTraces.evalPostprocessor (Lean/PostprocessTraces/PostprocessTracesCommand.lean:54-70)")),
    ("Lean.PostprocessTraces.storeTracesAsCmd", Gap("Lean/PostprocessTraces/StoredTraces.lean:127-150 addAndCompile of a definition (a declared name)")),
    ("Lean.Server.Test.Cancel.commandWait_for_cancel_once_command_", Gap("Lean/Server/Test/Cancel.lean: a server test command; not read")),
    ("Lean.Widget.showPanelWidgetsCmd", Door("door table: Lean.Widget.elabShowPanelWidgetsCmd (Lean/Widget/Commands.lean:63-108 evaluates the widget terms)")),
    ("Lean.Widget.widgetCmd", Door("door table: Lean.Widget.elabWidgetCmd (Lean/Widget/Commands.lean:110-125 evaluates the widget term)")),
    ("Lean._root_.Lean.Parser.Command.registerLabelAttr", Handler("Lean/LabelAttribute.lean macro (command::generated::elab_register_label_attr)")),
    ("Lean.commandDeclare_sint_simprocs_", MacroNotExpanded("Lean/Meta/Tactic/Simp/BuiltinSimprocs/SInt.lean macro_rules (declarations)")),
    ("Lean.commandDeclare_uint_simprocs_", MacroNotExpanded("Lean/Meta/Tactic/Simp/BuiltinSimprocs/UInt.lean macro_rules (declarations)")),
    ("Lean.guardMsgsCmd", Carrier { elaborator: "Lean/Elab/GuardMsgs.lean:196-213 elabGuardMsgs: runAndCollectMessages cmd = elabCommandTopLevel cmd", at: 4, top_level: true }),
    ("Lean.guardPanicCmd", Carrier { elaborator: "Lean/Elab/GuardMsgs.lean:287-289 elabGuardPanic: runAndCollectMessages cmd = elabCommandTopLevel cmd", at: 2, top_level: true }),
    ("Lean.infoTreesCmd", Carrier { elaborator: "Lean/Elab/InfoTrees.lean:18-23 elabInfoTrees: elabCommand cmd (when info trees are enabled)", at: 2, top_level: false }),
    ("Lean.reduceCmd", NoEffect("Lean/Elab/BuiltinCommand.lean:465-480 reduces and logs")),
    ("Lean.runCmd", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Elab/BuiltinEvalCommand.lean:311-318)")),
    ("Lean.runElab", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Elab/BuiltinEvalCommand.lean:320-327)")),
    ("Lean.runMeta", Door("door table: Lean.Elab.Command.elabEvalCoreUnsafe (Lean/Elab/BuiltinEvalCommand.lean:329-336)")),
    ("Lean.setLibrarySuggestionsCmd", Gap("Lean/LibrarySuggestions/Basic.lean:535-543 elabCommand of `public meta def` with a hygienic fresh name (a declared name and a macro scope)")),
    ("Lean.testExternCmd", Door("door table: Lean.elabTestExtern (Lean/Util/TestExtern.lean:25-40 evaluates the user's Bool)")),
    ("Lean.«command__Unif_hint____Where_|_-⊢__»", MacroNotExpanded("Init/NotationExtra.lean macro_rules (`@[unification_hint] def`)")),
    ("choice", Tracker("Lean/Elab/BuiltinCommand.lean:275-286 elabChoice (env::context: the first alternative)")),
    ("commandDeclare_bitwise_int_theorems__", MacroNotExpanded("Init/Data/SInt/Bitwise.lean macro_rules (theorems)")),
    ("commandDeclare_bitwise_uint_theorems__", MacroNotExpanded("Init/Data/UInt/Bitwise.lean macro_rules (theorems)")),
    ("commandDeclare_decidable_int_quantifiers__", MacroNotExpanded("Init/Data/SInt/Decidable.lean macro_rules (instances)")),
    ("commandDeclare_decidable_uint_quantifiers__", MacroNotExpanded("Init/Data/UInt/Decidable.lean macro_rules (instances)")),
    ("commandDeclare_int_theorems__", MacroNotExpanded("Init/Data/SInt/Lemmas.lean macro_rules (theorems)")),
    ("commandDeclare_uint_theorems__", MacroNotExpanded("Init/Data/UInt/Lemmas.lean macro_rules (theorems)")),
];

/// The decision for a toolchain command kind, `None` for a kind that is not in the data.
pub(crate) fn decision(kind: &Name) -> Option<Decision> {
    static CELL: OnceLock<HashMap<Name, Decision>> = OnceLock::new();
    CELL.get_or_init(|| {
        TOOLCHAIN_DECISIONS
            .iter()
            .map(|(k, d)| {
                (
                    Name::from_display(k).unwrap_or_else(|_| Name::dotted(k)),
                    *d,
                )
            })
            .collect()
    })
    .get(kind)
    .copied()
}

/// The carried command of a command whose kind is a carrier ([`Decision::Carrier`]), with
/// whether `elabCommandTopLevel` elaborates it.
pub(crate) fn carried(stx: &crate::syntax::Syntax) -> Option<(&crate::syntax::Syntax, bool)> {
    match decision(&stx.get_kind())? {
        Decision::Carrier { at, top_level, .. } => {
            let cmd = stx.get_arg(at);
            matches!(cmd, crate::syntax::Syntax::Node(_)).then_some((cmd, top_level))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of `data/core.cmdkinds.jsonl` has exactly one decision, and every decision is
    /// for a kind of the data.
    #[test]
    fn every_toolchain_kind_has_one_decision() {
        let data: std::collections::BTreeSet<Name> = super::super::cmdkinds::toolchain_kinds()
            .keys()
            .cloned()
            .collect();
        let mut table = std::collections::BTreeSet::new();
        for (k, _) in TOOLCHAIN_DECISIONS {
            let n = Name::from_display(k).unwrap_or_else(|_| Name::dotted(k));
            assert!(table.insert(n.clone()), "two decisions for {k}");
        }
        let missing: Vec<_> = data.difference(&table).collect();
        let extra: Vec<_> = table.difference(&data).collect();
        assert!(missing.is_empty(), "kinds without a decision: {missing:?}");
        assert!(
            extra.is_empty(),
            "decisions for kinds not in the data: {extra:?}"
        );
        // Step S4i: a command kind with a `kind … C` row of the door table is decided by the
        // table (never without effect), except Lake's two DSL kinds, whose elaborators are
        // `builtin_command_elab` entries of the `lake` binary only: in `lean` they have no
        // elaborator (Lean's "has not been implemented" error), so no code of the command runs.
        let lake_only = ["Lake.DSL.metaIf", "Lake.DSL.requireDecl"];
        let core = crate::grammar::embedded::FILES
            .iter()
            .find(|(n, _)| *n == "core.jsonl")
            .map(|(_, t)| *t)
            .expect("core.jsonl is shipped");
        let doors = &crate::frontend::usercode::door_table().kinds;
        assert_eq!(doors.len(), 33);
        for kind in doors.keys() {
            // Every row's kind is a kind of the grammar data (a command, tactic or term kind).
            assert!(
                core.contains(&format!("\"{kind}\"")),
                "door kind {kind} not in the grammar data"
            );
            match decision(kind) {
                None => assert!(
                    !data.contains(kind),
                    "{kind}: a command kind without a decision"
                ),
                Some(Decision::Door(_)) => {}
                Some(Decision::NoElaborator(_))
                    if lake_only.contains(&kind.to_string().as_str()) => {}
                Some(d) => panic!("{kind}: a door kind decided {d:?}, not by the table"),
            }
        }
        for (k, d) in TOOLCHAIN_DECISIONS {
            if matches!(d, Decision::Door(_)) {
                let n = Name::from_display(k).unwrap_or_else(|_| Name::dotted(k));
                assert!(doors.contains_key(&n), "{k}: Door without a row");
            }
        }
    }

    /// A kind with a toolchain macro is never "without effect" by itself: it is followed, a
    /// handler's, expanded or a named gap.
    #[test]
    fn macro_kinds_are_not_without_effect() {
        for (k, d) in TOOLCHAIN_DECISIONS {
            let n = Name::from_display(k).unwrap_or_else(|_| Name::dotted(k));
            let kind = super::super::cmdkinds::toolchain_kinds().get(&n).copied();
            if kind.is_some_and(|t| t.macros > 0) {
                assert!(
                    !matches!(d, Decision::NoEffect(_) | Decision::NoElaborator(_)),
                    "{k}: a macro kind decided {d:?}"
                );
            }
        }
    }
}
