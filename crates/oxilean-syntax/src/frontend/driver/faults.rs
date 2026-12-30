//! The planted defects of the driver (the feature `instrument-faults` only): moved out of
//! `driver/mod.rs` in step S4l to keep that file below the line limit.

/// A planted defect of the driver (the feature `instrument-faults` only): the gates of mode N
/// must catch each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FrontendFault {
    /// Step S4t (`env::generated`): a conclusion from the absence of a constant (a new name
    /// accepted, an identifier unknown or resolving to one candidate) is taken without asking
    /// whether Lean may have generated the name.
    GeneratedNamesUnchecked,
    /// Step S4t: a namespace the port's set lacks is read as unknown without asking whether
    /// Lean may have registered it (`open instReprS N`).
    GeneratedNamespacesUnchecked,
    /// Step S4t: an identifier of a macro's term antiquotation (finding B1 of the S4b review)
    /// that resolves to nothing is read as unknown without asking whether Lean may have
    /// generated a candidate (`pl_gen_b1`: `instMkNat.f`).
    GeneratedIdentsUnchecked,
    /// Step S4v (rule (e) of `env::generated`, finding A-F1): a reserved name below a constant
    /// (`Nat.pred.eq_def`) is taken as free.
    ReservedNamesUnchecked,
    /// Step S4v, fifth run (rule (e), finding A3): a numbered reserved shape whose number has
    /// a digit separator (`Nat.pred.eq_1_0`, `fR.eq_1_0`, `Nat.pred.hcongr_1_0`; `String.isNat`
    /// admits it) is taken as free, as the test of ASCII digits alone read it.
    NumberSeparatorsUnchecked,
    /// Step S4v, fifth run (rule (f), finding A1): the target of a declaring attribute or
    /// command is recorded as `p ++ id` and `N ++ id` of the simple opens only; the candidates
    /// of the resolution (explicit opens, renamings, `export` aliases, private forms) are
    /// dropped (`TrackerFault::TouchedCandidatesDropped`).
    TouchedCandidatesDropped,
    /// Step S4v, sixth run (rule (f), finding F1 of the check of the fifth run): the touched
    /// set is what the port's own stopping resolution asks
    /// (`TrackerFault::TouchedStopsAtFirstHit`): behind a constant the port holds and Lean
    /// refused, the name Lean reaches is not touched (`pl_gen_touchref`,
    /// `pl_gen_touchreftwice`, `pl_gen_touchrefexport`).
    TouchedStopsAtFirstHit,
    /// Step S4v, sixth run (finding F2): the record of a structure is made from the first hit
    /// of the port's resolution of each parent (`TrackerFault::ParentFirstHitTaken`): behind a
    /// structure the port holds and Lean refused, the fields of the wrong parent are
    /// flattened (`pl_gen_parentref`, `pl_gen_parentrefopen`).
    ParentFirstHitTaken,
    /// Step S4v, sixth run (point 3): the refusal of a second declaration of a name is
    /// concluded from a constant of the FILE (the hits of
    /// `env::generated::DoubtRule::Redeclared` are dropped: the behaviour of the fifth run).
    /// Behind a first declaration the port holds and Lean refused, Lean accepts the second:
    /// its members exist, a parser definition has the second value, `declare_syntax_cat`
    /// registers its quotation parser (`pl_gen_redecl`, `pl_gen_redeclpfield`,
    /// `pl_gen_redeclcat`).
    RedeclaredUnchecked,
    /// Step S4v, seventh run (findings F-a1 and F-a2 of the check of the sixth run): the open
    /// declarations and `export` aliases the port computed are read as Lean's
    /// (`TrackerFault::TablesReadAsLeans`): behind a constant the port holds and Lean refused,
    /// `open N (x)` and `export N (x)` have another target in Lean (`pl_gen_tblopen`,
    /// `pl_gen_tblexport`, `pl_gen_tblparent`, `pl_gen_tblnscert`).
    TablesReadAsLeans,
    /// Step S4v, seventh run (finding B1-F1): a constant of the summary of a module read from
    /// its text is taken as certain (`TrackerFault::SummaryConstantsCertain`): Lean refused it
    /// under `#guard_msgs` and the module compiled all the same (`pl_gen_sumparent`,
    /// `pl_gen_sumredecl`).
    SummaryConstantsCertain,
    /// Step S4v, seventh run (found in its review): the closed list of a structure without
    /// parents answers below a constant whose kind is not known
    /// (`TrackerFault::ContestedNamesKept`): two modules read from text declare the name, Lean
    /// refused one of the declarations under `#guard_msgs` (`pl_gen_sumtwice`).
    ContestedNamesKept,
    /// Step S4v, seventh run (found in its review): a toolchain constant is taken as the parent
    /// of a structure however the port reached it (`TrackerFault::CertainHitTrusted`): through
    /// an open declaration or an `export` alias Lean does not have (`pl_gen_tblnscert`,
    /// `pl_gen_tblalias`).
    CertainHitTrusted,
    /// Step S4v, seventh run (found in its review): the `protected` flag of a constant read
    /// from text is taken as Lean's when a structure's parent is resolved
    /// (`TrackerFault::ProtectedFlagTrusted`): another module declares the name without
    /// `protected`, and Lean refused the protected declaration (`pl_gen_sumprot`).
    ProtectedFlagTrusted,
    /// Step S4v, seventh run (found in its review): rule (a) skips a level whose name the port
    /// holds from text (`TrackerFault::DoubtfulLevelSkipped`): Lean refused that declaration
    /// and a later one generated the name, with constants below it (`pl_gen_belowbase`).
    DoubtfulLevelSkipped,
    /// Each element of a `mutual` block is elaborated in the namespace of its own name
    /// (`TrackerFault::MutualElementsNamespaced`; step S4v, eighth run, findings A-H6a, A-N1).
    MutualElementsNamespaced,
    /// A parent of a structure is resolved among the global constants only
    /// (`TrackerFault::ParentLocalsIgnored`; step S4v, eighth run, finding A-H6b).
    ParentLocalsIgnored,
    /// The kind and the record of a name stay when another constant of that name enters
    /// (`TrackerFault::DerivedStateKept`; step S4v, eighth run, finding B-F1).
    DerivedStateKept,
    /// The text of a definition and of a structure's parents is read as what Lean elaborates
    /// (`TrackerFault::RewrittenTextRead`; step S4v, eighth run, findings A-M1 and A-M2 of its
    /// check: `pl_gen_rwparent`, `pl_gen_rwletrec` and their siblings).
    RewrittenTextRead,
    /// The `let rec` declarations of `variable` commands and templates, and the names a macro
    /// can make up in such a command, are not recorded
    /// (`TrackerFault::VariableLetRecsDropped`; step S4v, eighth run, `pl_gen_varletrec`).
    VariableLetRecsDropped,
    /// The name a `with_decl_name%` term sets is not recorded
    /// (`TrackerFault::DeclNameTermIgnored`; step S4v, eighth run, `pl_gen_declname`).
    DeclNameTermIgnored,
    /// The tactic of an `autoParam` is not seen as text another declaration elaborates
    /// (`TrackerFault::StoredTacticsIgnored`; step S4v, eighth run, findings R2A-2 and R2A-3).
    StoredTacticsIgnored,
    /// The `x_iff` of an `@[ext]` theorem declared by `where` or `let rec` is not recorded
    /// (`TrackerFault::LetRecIffFree`; step S4v, eighth run, finding R2A-1).
    LetRecIffFree,
    /// The name of a `syntax` command under `_root_` keeps the component
    /// (`TrackerFault::SyntaxRootKept`; step S4v, eighth run, finding R2b-F2).
    SyntaxRootKept,
    /// The constants the handlers of the syntax commands declare are not handed to the tracker
    /// (step S4v, eighth run, findings R2b-F1, F3 and F4): `pl_gen_catns`, `pl_gen_genconst`.
    HandlerConstantsHidden,
    /// An element of a `mutual` block registers the namespaces of a namespaced declaration
    /// (`TrackerFault::BlockElementNamespaces`; step S4v, eighth run, finding R1b-F1).
    BlockElementNamespaces,
    /// The elements of a refused `mutual` block are elaborated
    /// (`TrackerFault::RefusedBlockRuns`; step S4v, eighth run, finding R1b-F2).
    RefusedBlockRuns,
    /// A reserved shape below a name Lean may have generated reads free
    /// (`TrackerFault::ReservedBelowGeneratedFree`; step S4v, eighth run, finding A-N2).
    ReservedBelowGeneratedFree,
    /// The flag "shipped data" of a module is read from the toolchain's import graph, which
    /// also knows modules without data (step S4v, eighth run, finding B-F2).
    GraphModulesCertain,
    /// Step S4v (rule (f), findings A-F2, A-F5): a name below a constant a declaring attribute
    /// or command was applied to (`Add.ext` after `attribute [ext] Add`) is taken as free.
    TouchedConstantsUnchecked,
    /// Step S4v (rule (g), finding A-F3): a flattened field of a toolchain structure
    /// (`Monad.pure`, `Monad.map`; the shipped structure table) is taken as free.
    ShadowedFieldsUnchecked,
    /// Step S4v (third run, third instance): the other form of a declaration name (the private
    /// form of a public name, the user name of a private one, which
    /// `checkNotAlreadyDeclared` asks as well) is not asked: `syntax (name := foo)` after
    /// `private def foo` registers.
    PrivateFormUnchecked,
    /// Step S4w, part B (entry S4w-101): the companions of a definition (`f.eq_1`, `f.eq_def`,
    /// `f.eq_unfold`; `f.induct`, `f.mutual_induct`) are not asked: `syntax (name := f)` after
    /// `def f.eq_1` registers.
    EqnCompanionUnchecked,
    /// Step S4w, part B (entries S4w-104 to S4w-106, S4w-108): what the text of a declaration
    /// shows of its refusal (`protected` outside every namespace, a universe name without a use or
    /// declared by a `variable` in force) is not asked:
    /// `@[term_parser] protected def p` at the root registers a token.
    RefusedHeaderUnchecked,
    /// Step S4v (finding B-F1): the candidates the resolution of a parser name passes over are
    /// taken as absent.
    ParserNameCandidatesUnchecked,
    /// Step S4v (findings A-F4, B-F2): the generated kind name is taken as the first free one.
    KindNameLoopUnchecked,
    /// Step S4v (findings B-F3, A-F7): the name of a parser definition is taken as free.
    ParserDefNameUnchecked,
    /// Step S4v (finding B-F5): the identifier of `open N hiding x` / `renaming` / `(x)` is
    /// read as an unknown constant.
    OpenIdUnchecked,
    /// Step S4v, fourth run: Batteries' `alias` of a description constant enters its name
    /// after the bare `contains` test (the command fault `AliasNameUnchecked`): an alias under
    /// a name Lean generated, a reserved name, the other form of a name or an inherited field
    /// is entered in a known state where Lean refuses it.
    AliasNameUnchecked,
    /// Step S4v, fourth run: `declare_syntax_cat` declares its quotation parser `c.quot` and
    /// `Lean.Parser.Category.c` without `checkNotAlreadyDeclared` (the command fault
    /// `CategoryDeclsUnchecked`): after `def foocat.quot`, `` `(foocat| x)`` is read by the
    /// category's own quotation parser where Lean reads `dynamicQuot`.
    CategoryDeclsUnchecked,
    /// Step S4v, fourth run: the tracker enters the members of a declaration whose own name
    /// is in doubt (generated, reserved, an inherited field) without asking the predicate
    /// (the hits of [`crate::env::generated::AbsentSite::Declaration`] are dropped): after
    /// `structure GS.rec` below a structure `GS`, which Lean refuses, `syntax (name :=
    /// GS.rec.b)` is refused in a known state where Lean registers it.
    DeclarationMembersUnchecked,
    /// Step S4t (rule (a)'s narrowing of `env::generated`): the tracker records no written
    /// auxiliary name (`where` / `let rec` declarations, `extends h : P`, computed fields) and no
    /// extending structure, so an uppercase name below a constant reads free where Lean
    /// declared it or refuses it (`pl_gen_free`: `S.f.Go`; `pl_gen_letrec`: `g.Loop`;
    /// `pl_gen_kindwhere`: the kind name `f.termGo` where Lean gives `f.termGo_1`). Since the
    /// third run of step S4v the parent projections and inherited fields (`pl_gen_parent`:
    /// `S.Hp`; `pl_gen_inherit`: `S.X`) are placed in doubt by another source of rule (a) as
    /// well, so the fault does not reach them (they stay gaps under it).
    WrittenAuxNamesDropped,
    /// Step S4v, entry 4: the conditional members of the closed list below a structure without
    /// parents are dropped (`TrackerFault::ParentlessWithoutCondition`): `E.ext` below an
    /// `@[ext]` structure reads free where Lean declared it (`pl_gen_structext`).
    ParentlessConditionDropped,
    /// Step S4v, entry 4: the closed list answers on rule (f)'s pass too
    /// (`TrackerFault::ClosedListOnTouched`): `S.ext` after `attribute [ext] S` reads free where
    /// Lean declared it (`pl_gen_structext`).
    ClosedListOnTouched,
    /// Step S4v, point 3: a declaration whose name exists is entered all the same
    /// (`TrackerFault::RefusedDeclarationsEntered`): the field `Foo.y` of a refused second
    /// `structure Foo` makes the free name `Foo.y` read as declared (`pl_gen_refstruct`).
    RefusedDeclarationsEntered,
    /// Step S4v, third run, item 1: rule (a)'s list below a definition is empty
    /// (`TrackerFault::DefinitionListEmpty`): the matcher `d.match_1` of a definition, of a
    /// named instance and of an imported definition reads free where Lean declared it
    /// (`pl_gen_defkind`, `pl_gen_instkind`, `pl_gen_defkindimp`).
    DefinitionListEmpty,
    /// Step S4v, third run, item 1: rule (a)'s list below an inductive type is empty
    /// (`TrackerFault::InductiveListEmpty`): `I.casesOn` reads free where Lean declared it
    /// (`pl_gen_indkind`).
    InductiveListEmpty,
    /// Step S4v, third run, item 2: below a structure with parents the fields and parent
    /// projections the parents bring are not asked (`TrackerFault::InheritedSetDropped`): an
    /// inherited field, an ancestor's subobject projection, a copied parent's projection and
    /// a field of a toolchain or imported parent read free where Lean refuses them
    /// (`pl_gen_parents`, `pl_gen_parentsanc`, `pl_gen_parentscopy`, `pl_gen_parentstc`,
    /// `pl_gen_parentsimp`).
    InheritedSetDropped,
    /// Step S4t, entry 2 (finding A-F3 of the check of S4s): an initializer that registers a
    /// deriving handler (the `reg` row of the door table whose time is `deriving`,
    /// `registerDerivingHandler`, `Lean/Elab/Deriving/Basic.lean:282-288`) gives no user-code
    /// entry, every other registration unchanged: the premise of S4s's
    /// `deriving` rule (a clause runs user code only through such a registration) dropped
    /// (`Uc.Hd` and its importer `drv_handler`).
    DerivingHandlerRegistrationDropped,
    /// The driver applies no scoped activation to the state stack (`namespace`, `open`): scoped
    /// syntax is never in force.
    NoScopedActivation,
    /// The driver expands no command macro of the file (the macro step of `elabCommand` is
    /// skipped): the commands of a `macro` stay leaves, and the state after the first one is
    /// not known.
    NoMacroExpansion,
    /// The driver ignores the file's macros and elaborators for kinds it did not register
    /// (`macro_rules | `(#print $x) => …`, `@[command_elab check]`): such commands keep the
    /// toolchain's effect and the state stays known.
    NoForeignRules,
    /// Commands Lean elaborates with exporting on (`withExporting`: a non-local `syntax` of a
    /// `module` file and the commands that expand into one) read the private part of the
    /// environment, so parser constants and categories of modules imported without `public`
    /// stay visible.
    NoExporting,
    /// The context tracker counts the file's own declarations without a visibility modifier
    /// as public in a `module` file too (no private-by-default, `public section` not needed):
    /// a non-local `syntax` sees the file's private syntax abbreviations and parsers.
    NoOwnVisibility,
    /// The context tracker elaborates a namespaced declaration (`@[scoped term_parser] def
    /// Foo.p`) in the current scope instead of `namespace Foo … end Foo`
    /// (`expandNamespacedDeclaration`): its scoped attribute names the wrong namespace.
    NoNamespacedExpansion,
    /// The context tracker does not tell the driver's observer `set_delimits_local`
    /// (`end_local_scope`): a local entry of a namespaced declaration ends with `end Foo`.
    SkipDelimitsLocal,
    /// The `meta` check of a parser constant (`elabParserName?`, `getIRPhases`) is skipped: a
    /// `syntax` names the file's own non-`meta` parser of a `module` file.
    NoMetaCheck,
    /// Every imported toolchain parser is taken as not marked `meta` (`isMarkedMeta` false),
    /// so its module's `irPhases` decide alone.
    NoMetaMarks,
    /// The handler of declarations leaves a `ParserDescr` definition written as constructor
    /// applications unevaluated (the command fault `PdefDescrNotEvaluated`): a `syntax` naming
    /// it finds no parser.
    NoDescrEvaluation,
    /// The `meta` marks of summaries' parser constants are ignored (every one taken as not
    /// marked): a `module` importer refuses a marked constant of a module it imports for run
    /// time.
    NoSummaryMarks,
    /// The summary of a run ([`super::super::summary::ModuleSummary::of_run`]) exports the file's
    /// `local` parser registrations too.
    ExportLocalEntries,
    /// Every parser alias of every summary is in force in every file (the initializer rule of
    /// [`super::super::alias`] lost).
    NoAliasRule,
    /// The summary of a run leaves out the constants the command handlers declared (a syntax
    /// command's generated definition): an importer's `mkUnusedBaseName` does not see them
    /// and repeats an imported generated name.
    NoGeneratedDecls,
    /// A partial summary in the import closure is ignored: the file starts in a state counted
    /// as known (the silent guess `ImportedSummaryPartial` replaces).
    NoPartialImports,
    /// The handler of declarations leaves a mapping definition (`def m := mkMapping "…" "…"`)
    /// unevaluated (the command fault `PdefMappingNotEvaluated`): the summary has no mapping
    /// record and a parser naming the constant finds no mapping.
    NoMappingValues,
    /// The body of a parser definition is read as if the definition itself and the elements of
    /// its `mutual` block were no locals of it (`CommandFault::PdefLocalsIgnored`; step S4v,
    /// eighth run).
    PdefLocalsIgnored,
    /// Batteries' `alias` of a description constant declares nothing the parser reads (the
    /// command fault `AliasOfDescrDropped`): a `syntax` naming the alias finds no parser.
    AliasOfDescrDropped,
    /// Imported parsers are compiled with every alias of the source, not the file's alias table
    /// (`mkLazyImportedParser`'s `s.aliases` lost): an imported `syntax` naming an alias that is
    /// not in force in the file parses.
    ImportedEveryAlias,
    /// The identifiers of a command macro's antiquotation terms are resolved as if `Lean` were
    /// always open (the scope of the `macro` command ignored): a macro whose right-hand side
    /// does not elaborate in Lean (an unknown `mkIdent`) gets its rule.
    MacroTermsUnscoped,
    /// The elaborator attributes inside syntax quotations count as rules of the command that
    /// writes the quotation (they are data until the quotation's command is elaborated).
    AttributesInQuotations,
    /// The driver reads no macro or elaborator of the imports and no `data/core.cmdkinds.jsonl`:
    /// every command of a kind the file did not register is a toolchain command without a
    /// parser effect (the rule of steps S2 to S4b, findings A-F1 and B2 of the S4b review).
    ImportedRulesIgnored,
    /// A command node nested in a command is judged by the file's own entries of its kind in
    /// force at the node alone: that the command's start had one, which a leaf before it in the
    /// command erased, is not asked (step S4e, entry 1 (b)).
    NestedForeignUnchecked,
    /// The preamble of a `mutual` block is elaborated in the current scope
    /// (`expandMutualPreamble` skipped: `TrackerFault::MutualPreambleUnscoped`; step S4f,
    /// finding A-F6).
    MutualPreambleUnscoped,
    /// The option `hygiene` is not read where a macro is defined (the rule before step S4f,
    /// finding A-F7): a template quoted under `set_option hygiene false` is instantiated with
    /// macro scopes Lean does not add.
    HygieneOptionIgnored,
    /// A parser attribute given to an existing constant by an `attribute` command
    /// (`attribute [term_parser] p`) is taken as without effect (the rule before step S4f,
    /// finding A-F5).
    ParserAttributeCommandIgnored,
    /// The imports' macros and elaborators for a toolchain kind (and other modules' entries
    /// for a kind ported by hand) are asked for the top-level command only (the rule before
    /// step S4f, findings A-F1, B3, B4): a nested `open` follows the builtin elaborator, and a
    /// hand-ported kind registered by its declaring module ignores other modules' entries.
    ImportedRulesAtTopOnly,
    /// The hand ports of kinds of modules outside the toolchain apply to any kind of that name,
    /// whoever registered it (the rule before step S4c, finding A-F5).
    PortedKindsUnbound,
    /// The driver instantiates no template of an imported `macro` command (the rule before
    /// step S4c's third instance): every command of such a kind is `MacroNotExpanded`.
    ImportedTemplatesNotRun,
    /// Every expansion after the first of a command gets one macro scope more than Lean's
    /// `nextMacroScope` (step S4d, entry 1): nested templates and templates under `… in`
    /// declare their kinds under other hygienic names.
    MacroScopeNestedOffByOne,
    /// The file's local macro and elaborator entries (`attribute [local command_elab k] f`)
    /// and its erasures do not end with their section or namespace (step S4d, entry 2 (a)).
    LocalRuleEntriesSurviveEnd,
    /// Batteries' `alias` ignores its target's `meta` mark and its own `meta` / `noncomputable`
    /// modifier (the rule before step S4d's third instance): in a `module` file every alias is
    /// a compile-time constant, so a `syntax` naming an alias of a run-time description is
    /// accepted where Lean refuses it.
    AliasMetaMarkIgnored,
    /// Every toolchain command kind no handler takes keeps the state known (the class-1 rule
    /// before step S4f, findings A-F2 to A-F4, A-F9, B2): code runners, unexpanded toolchain
    /// macros and the kinds decided a gap are taken for commands without effect.
    ToolchainDecisionsIgnored,
    /// The carried command of `#guard_msgs in`, `#time`, `#info_trees in`, `#with_exporting`
    /// and a written `without_check_deprecated` is not elaborated (step S4f, entry 1 (c)).
    CarriersNotFollowed,
    /// `attribute [-macro] f` also erases `f`'s `command_elab` entries and the reverse (the
    /// rule before step S4f, finding B1: one erased set for both attributes).
    ErasureAnyAttribute,
    /// The `[init]` declarations whose code the port does not follow are not recorded in the
    /// summary, so an importer in which Lean runs them is taken for known (step S4f, entry 1
    /// (d)).
    InitializersIgnored,
    /// The toolchain macros the port expands ([`crate::frontend::decisions::Decision::Expanded`],
    /// step S4g: `register_option`; and the elaborator `register_linter_set`,
    /// [`crate::frontend::decisions::Decision::ElabExpanded`]) are not expanded: their commands
    /// are named gaps.
    ToolchainMacrosNotExpanded,
    /// A pure `let` item of an `initialize` block is taken for code (the check before step
    /// S4g, entry 3), so an importer of a module whose initializer binds a pure function with
    /// `let` before a closed-set registration is a header gap.
    InitializerLetsAsCode,
    /// The functions the closed-set registrations of an initializer store are taken for data
    /// (the check before step S4h: a `fun`, an identifier that does not resolve, any argument
    /// without `←` or `do`), so an importer of a module whose registration stores user code is
    /// taken for known.
    StoredCodeUnchecked,
    /// Values the port computes from text are taken for what Lean's compiled code gives under
    /// every hatch (`implemented_by`, `extern`, `csimp`: the check before step S4h, S-U0), so a
    /// `syntax` naming a constant under one, or an importer of a module with such a constant,
    /// is taken for known.
    TextHatchIgnored,
    /// InForce of rule E taken as empty (step S4i, decision D6.2): attribute applications, rules
    /// with code, deriving handlers and declaration forms of the file and of the closure are
    /// not registrations.
    UserCodeInForceIgnored,
    /// RunAt of rule E taken as empty (step S4i): no node is looked up in the door table.
    DoorKindIgnored,
    /// A `macro` / `macro_rules` whose right side is code (`=> do …`) taken as a template.
    TemplateExemptionTooWide,
    /// A template rule whose right side holds a door taken as exempt (the template exemption of
    /// D3.2 without the narrowing of finding K1/K2 of the door rounds).
    TemplateWithDoorExempt,
    /// Under [`super::Frontend::assume_user_code`], the assumed cause leaves the state `None` (step
    /// S4j, decision D6.2): Assumed counted as known.
    AssumedCountedKnown,
    /// The door table's condition `quot-parser-decl` is never C (step S4k): a dynamic quotation
    /// whose identifier names a parser constant outside the toolchain is taken as running
    /// nothing at its parse.
    QuotParserDeclIgnored,
    /// The candidates of a dynamic quotation's resolution whose class the port cannot decide
    /// are dropped (step S4l, entry 2): only constants of the constant table count, as in
    /// step S4k.
    UndecidedParserCandidatesIgnored,
    /// The macro rules in force for an attribute node's kind are not looked at (step S4l,
    /// entry 1): the attribute is named from the node as parsed, as in step S4k.
    AttrMacrosIgnored,
    /// The in-force markers on a rule's right side are not looked for (step S4l, entry 5 (b);
    /// finding B-F6): a template that puts an `autoParam` head, an attribute or a registering
    /// command where it is used is taken for an inert template, as in step S4k.
    RhsMarkersIgnored,
    /// The calls of `reg` rows of the door table outside the closed set of registrations are
    /// not looked for in an initializer (step S4l, entry 3 (a); findings A3 and B2-F1): the
    /// module's summary does not name the function the registration stores (until step S4m a
    /// measured answer that lifted the module's `Initializer` entry then left its importers
    /// known; since S4m the importers stay behind that entry and the summary is what differs).
    RegRowCallsIgnored,
    /// The section variables of a declaration's scope are not looked at (step S4m, entry 2;
    /// finding F2 of the final check of S4l): a parser definition that names a section
    /// variable (`variable (ident : Parser)` then `def p : Parser := ident`) is entered as a
    /// parser constant evaluated with the global, although Lean's constant takes the variable
    /// as a binder and is no parser.
    SectionVarsIgnored,
    /// Channel I of the plain elaboration context not looked at (step S4n; findings C1, C8): a
    /// section variable of a type the port cannot show is no class is taken for no local
    /// instance (`variable (i : AndThen Parser)`, `variable [OfNat Nat 1024]`).
    LocalInstancesIgnored,
    /// The predicate not consulted for the commands whose effect a toolchain elaborator
    /// generates (E2) nor for rule right sides (E3) (step S4n; findings C2, C8): only
    /// declarations consult it, as in step S4m.
    GeneratingUnchecked,
    /// The consumer rule not applied (step S4n, entry 1; findings C3, C4): "unknown parser" for
    /// a declared candidate the constant table lacks stays Lean's error text in a known state,
    /// as in step S4m (except for S4m's section-variable doubts).
    ConsumerRuleIgnored,
    /// Entry 3 of the plain elaboration context not looked at (step S4n; finding C7): a rule
    /// from outside the toolchain on a toolchain kind is taken for none.
    ForeignRulesIgnored,
    /// Entry 4 of the plain elaboration context not looked at (step S4n): an instance from
    /// outside the toolchain is taken for none.
    ForeignInstancesIgnored,
    /// The registration of a parser definition in doubt (E1) is dropped after its gap, as
    /// before instance 3 of step S4n, and a definition in doubt that the port's evaluation
    /// rejects is not looked at for a parser attribute: under the opt-in an assumed row then
    /// continues without the parser Lean registered (`pl_inst_attrp`), and a rejected
    /// definition with `@[term_parser]` leaves the state known (`pl_var_attrp`).
    E1RegistrationSkipped,
    /// Entry 5 (a) of the plain elaboration context not looked at (step S4n, instance 3): a
    /// parser definition with `noncomputable` or `@[implemented_by …]` is entered from its text
    /// (`pl_noncomp`, `pl_implby`).
    WhatRunsIgnored,
    /// Entry 5 (c) (step S4n, instance 3): a name of an evaluated parser term that resolves to
    /// several globals is taken for its one parser candidate (the command fault
    /// `AmbiguousNameFirstOfKind`; `pl_ambig`).
    AmbiguousNamesResolved,
    /// Step S4r: every argument of the parser evaluator is taken at its position without the
    /// type test (the command fault `PdefValueTypeUnchecked`; `pl_val_*`: a parameter of a
    /// user type or of `Bool` at `checkPrec`, literals of the wrong type, directly and
    /// through a user parser function, are registered in a known state where Lean registers
    /// nothing).
    ValueTypesUnchecked,
    /// Step S4r, instance 2: a definition whose evaluation the port rejects (an elaboration
    /// error it can show, such as an unknown identifier) leaves the state known, as before: Lean
    /// adds it with `sorry`, and where its compiler drops the `sorry` a parser attribute, an
    /// `attribute` command or a later definition registers (`pl_val_err`).
    ElabErrorDeclKnown,
    /// Step S4s, entry 0: the toolchain `deriving instance … for …` command and every `deriving`
    /// clause are counted as unknown again (the gap `ElabCommandEffectUnknown` at the command),
    /// as before the rule of the text (`frontend::usercode`, module doc): `drv_def_tostring`,
    /// `drv_no_handler` (clauses), `pl_deriv_inst`, `pl_inst_drepr` (the command).
    DerivingCountedUnknown,
    /// Entry 5 (b) (step S4n, instance 3): the options set in a scope are not looked at
    /// (`pl_option`).
    OptionsIgnored,
    /// Entry 4 (step S4n, instance 3): `attribute [-instance] c` is not read as a change of the
    /// instances in force (`pl_inst_erase`).
    InstanceErasureIgnored,
    /// E4 (step S4n, instance 4) consults every condition again, also those that change only
    /// what a definition elaborates to (instances from outside the toolchain, options off the
    /// list, local instances): a `deriving` command after a foreign instance is a gap although
    /// the toolchain's handlers generate declarations only (`pl_deriv_inst`).
    E4AllConditions,
    /// Entry 4 as step S4n had it (step S4o restores it as the planted fault): an instance from
    /// outside the toolchain is harmless when the head of ONE ARGUMENT of its conclusion is a
    /// type declared outside the toolchain (also the derived class at the declared type of a
    /// `structure` / `inductive` `deriving` clause, and `deriving instance C for T` with a user
    /// `T`); false at an out-parameter (`pl_inst_outparam`) and for every instance of a
    /// toolchain class at a user type (`pl_inst_tcuser`).
    ArgumentHeadsHarmless,
    /// Entry 5 (b) as step S4n had it (step S4o restores it as the planted fault): the limit
    /// options are allowed by name at any value (`pl_lim_def`, `pl_lim_syntax`, `pl_lim_cat`,
    /// `pl_lim_global`).
    LimitsByName,
    /// Step S4s, entry D1: `maxSynthPendingDepth` off the option allow-list again, at every
    /// value (`pl_msd_plain`, `pl_msd_notation3`).
    SynthPendingDepthOffList,
    /// The narrowing of step S4p without its class table: an instance of any toolchain class
    /// with a user type as the head of any argument is harmless (`pl_inst_outparam`:
    /// `HAndThen Parser Parser T` at the out-parameter; `pl_inst_tcuser`: `Inhabited`, whose
    /// toolchain instances at the top priority include variable-headed ones; `pl_inst_coe2`:
    /// `Coe`, whose positions are open).
    ClassTableIgnored,
    /// The `SizeOf` guard of step S4p without the table's answer: the `SizeOf` instance Lean
    /// makes for every inductive type, structure and class counts as foreign, as if the table
    /// did not narrow `SizeOf` (`pl_inst_repr`, `pl_inst_safe`: their type declarations then
    /// stand before the `syntax`).
    SizeOfNarrowingDropped,
    /// Entry 2 of step S4p without its guards: every section variable whose written type has a
    /// constant head is no local instance, whatever the head names (`pl_var_cls`: a toolchain
    /// class; `pl_var_outp`: `outParam` around one; `pl_var_attr`: `attribute [class]` given by
    /// hand on a toolchain inductive).
    VarHeadsNoClass,
    /// The narrowing of step S4p decided over the whole class table (`import Lean, Lake`), not
    /// over the file's set of modules (step S4q, finding C1): `pl_inst_closure` (`AndThen` in a
    /// file that imports only `Init`, where no toolchain instance of `AndThen` exists).
    NarrowingClosureIgnored,
    /// Step S4w, part B (rule R1 of `env::generated`): the kinds of root auxiliaries are cut to
    /// `match_`.
    RootAuxOnlyMatch,
    /// Step S4w, part B (rule R1): a root auxiliary is read with one index only.
    RootAuxOneIndex,
    /// Step S4w, part B (rule R1): the rule is off.
    RootAuxOff,
    /// Step S4w, part B (rule G2-1, the parts of one command): the handlers of every leaf read
    /// the tracker as it was BEFORE the command, not at the leaf's moment: a later part does
    /// not see the constant or the alias an earlier part's text made (`w3_def_first`,
    /// `w3_export_first`, `w4_def_in`, `w4_two_parsers`).
    LeafTablesBeforeCommand,
    /// Step S4w, part 3b (the parts of one command in Lean's order): the constants a leaf's
    /// handlers declared enter the tracker only behind the whole command, as before the step:
    /// a later part of the command is elaborated on tables without them.
    HandlerConstantsBehindCommand,
    /// Step S4w, part 3b: the constants a leaf's handlers declare stand in the tables those
    /// same handlers read (entered BEFORE the leaf's own handler ran; the plant finds them by
    /// a dry run of the handlers on a copy of the state): the handler meets its own constant
    /// as an earlier declaration.
    OwnHandlerConstantsFirst,
    /// Step S4w, part 3b: they enter between the parts, but without the namespaces of their
    /// prefixes (`open Foo` behind `declare_syntax_cat Foo` in one command).
    HandlerConstantsWithoutNamespaces,
    /// Step S4w, part 3b: the tracker has them between the parts, but the HANDLERS of a later
    /// part read the declarations and the namespaces of before the last entering.
    LaterHandlerBeforeEntering,
    /// Step S4w, part 3c (rule R-3c, entry S4w-41): the expander of a command keeps the file's
    /// rules of before the command for the whole command (the form before the part): a later
    /// part of a kind of the file is expanded by its template although an earlier part of
    /// the same command added a newer rule (`r3c_not_in`, `r3c_not_list`).
    ExpanderRulesOfCommandStart,
    /// Step S4w, part 3c (rule R-3c): the tracker asks the expander about a node before it
    /// played the scope operations of the earlier parts (`r3c_local_closed`: the local rule of
    /// a closed section still counts).
    ExpanderBeforePendingScopes,
    /// Step S4w, part 3c (the landed guard): its flag is decided by the last leaf that handed
    /// constants (`r3c_guard_three`).
    GuardFlagLastLeaf,
    /// Step S4w, part 3d (rule R-3d, entry S4w-42): the doubt about a generated name is not
    /// asked between the elements of a `mutual` block (the form before the part:
    /// `r3c_mut_match` and `r3d_mut_rev` are known, with a token Lean does not have).
    MutualDoubtNotAsked,
    /// Step S4w, part 3d: it is asked only against the elements before the asked one in the
    /// text (`r3d_mut_rev`).
    MutualDoubtEarlierOnly,
    /// Step S4w, part 3d: the name asked is the element's name as written, not the full
    /// declared name (`r3d_mut_ns`).
    MutualDoubtByText,
    /// Step S4w, part 3e (entry S4w-46; part 3f, rule R-3f-1): the check of a declared name
    /// that certainly stands is not made for a `mutual` block (the registration skips that
    /// declaration only). A block of ONE element is then called known without Lean's error
    /// (`r3f_one_certain`); a block of two or more stays a gap with another sentence: a
    /// theorem beside a definition is rule R-3f-2's (`r3e_refused_tc`, `r3f_prot_def`), a
    /// block of types the pair question's (`r3e_refused_ind`).
    MutualRefusedElementSkippedOnly,
    /// Step S4w, part 3f (rule R-3f-2, entry S4w-50): the headers of a block of definitions
    /// are not compared (the form before the part: a theorem beside a definition is known
    /// with its handlers run, `r3f_mix_thm`).
    MutualHeaderMixNotAsked,
    /// Step S4w, part 3g (rule R-3g-1): `nonrec` in a block of two or more definitions is
    /// not asked (the form before the part: the block is known with its handlers run,
    /// `r3g_mix_nonrec`).
    MutualNonrecNotAsked,
    /// Step S4w, part 3e (rule R-3e-2, entry S4w-47): between the elements of a block the
    /// members of an element are not asked (`r3e_member_earlier`).
    MutualDoubtConstantsOnly,
    /// Step S4w, part 3e (item A2): the expander keeps the template of the command's start
    /// for a kind of the file that has NO entry at the moment (`r3e_start_gone`).
    ExpanderStartTemplateKept,
    /// Step S4w, part 3c (the landed guard): the driver asks the flag of the observer's
    /// tracker, a leaf's moment, in place of the pass's own.
    GuardAsksLeafMoment,
    /// Step S4w, part 3c (the landed guard): the guard never speaks.
    GuardSilent,
    /// Step S4w, part B (rule G2-2): the section variables are moved by the TEXT of the outer
    /// command, after it, not by the scope operations of the elaboration: a `variable` or a
    /// `section` that a macro of the file makes is not seen (`w11_macvar`, `w11_macsec`).
    SectionVarsOuterOnly,
    /// Step S4w, part B (rule G2-2): a scope that ends keeps its section variables for the
    /// scope around it (a push without its pop).
    SectionVarsPushNoPop,
    /// Step S4w, package 9 (rule R-9a, entry S4w-44): `setDelimitsLocal` is not told to the
    /// file's rules (the form before the package): a local rule behind `end_local_scope` ends
    /// with the `end` (`p9_local_mr_own`, `p9_local_macro`, `p9_attr_local_macro`,
    /// `p9_namespaced_decl`, `p9_nested_in`).
    RulesDelimitsNotTold,
    /// Package 9 (rule R-9b): the rule of `macro` / `elab` gets the command's written
    /// attribute kind (the form before the package, harmless then because a scoped entry
    /// counted everywhere): a `scoped macro`'s rule ends with its namespace
    /// (`a1_scoped_gone`, `a2_scoped_quot`), the rule of a `local elab` with its section and
    /// the rule of a `scoped elab` with its namespace (`p9_def_local_elab`,
    /// `p9_def_scoped_elab`, both in the opt-in run).
    DefinerRuleScopeAsWritten,
    /// Package 9, fix turn 1 (finding F-2): a rule of the imports on a kind private to a module
    /// outside the toolchain (the global rule of a `local elab`, a global rule on a `local
    /// syntax`) counts as a rule on a toolchain kind, so every importer of the module has a
    /// foreign rule (`p9i_ls_mr`; `p9i_ls_er`, `p9i_le_term`, `p9i_le_tac` in the opt-in run).
    PrivateKindRulesForeign,
    /// Package 9, fix turn 1 (rule R-9b, the other side of `DefinerRuleScopeAsWritten`): the
    /// rule of every definer is global, whatever the command's written kind: the rule of a
    /// `local macro` outlives its section (`p9_def_local_macro`).
    DefinerRuleScopeGlobal,
    /// Package 9 (rule R-9b): the activation of a namespace is not told to the file's rules:
    /// no scoped entry of the file is ever in force (`p9_sc_inside`, `p9_sc_open`).
    RulesActivationNotTold,
    /// Package 9 (rule R-9a): the flag is cleared at the top level only, whatever the depth
    /// (`p9_namespaced_two`: `end_local_scope 2`).
    RulesDelimitsTopOnly,
    /// Package 9 (rule R-9a): `pushScope` copies the flags of the level below
    /// (`p9_push_resets`).
    RulesPushKeepsDelimits,
    /// Package 9 (rule R-9c): every activation sets the flags again (`p9_reset_without`).
    RulesActivationAlwaysResets,
    /// Package 9 (rule R-9c): no activation puts a flag in doubt (`p9_reset_with`).
    RulesActivationNeverResets,
    /// Package 9 (rule R-9b, entry S4w-45): a scoped entry of the file is entered at every
    /// level (the form before the package: `p9_sc_outside`, `p9_sc_open_in_next`,
    /// `p9_sc_section_end`, `p9_sc_open_forms`).
    ScopedRulesEverywhere,
    /// Package 9 (rule R-9b): the entries an activation folds in are entered as the OLDEST of
    /// their kind (the unit test `an_activated_entry_is_the_newest`).
    ActivatedRulesOldest,
    /// Package 9 (rule R-9b): `popScope` keeps what the popped level activated
    /// (`p9_sc_section_end`, `p9_sc_open_in_next`).
    RulesActivationSurvivesEnd,
    /// Package 9: an erasure reaches the levels below (the unit test
    /// `an_erasure_ends_with_its_level`).
    RulesErasureAllLevels,
    /// Package 9, fix turn 2 (finding N-2): a WRITTEN `end_local_scope n` is not played
    /// (the tracker before the turn: `n9_els_rule_b`, `n9_els_parser_b`, `n9_els_macro`,
    /// `n9_els_in`).
    WrittenEndLocalScopeNotPlayed,
    /// Package 9, fix turn 2 (finding N-3): the steps a toolchain macro's quotation makes
    /// (`section`, `end_local_scope`, `end`, `namespace`) do not ask the rules of the moment
    /// (the port before the turn: `n9_syn_end`, `n9_syn_scoped`, `n9_syn_mutual`,
    /// `n9_syn_ns`).
    SynthesizedStepNotAsked,
    /// Package 9, fix turn 3 (finding T-1): the inner `mutual` that `expandMutualPreamble`,
    /// `expandMutualNamespace` and `expandMutualElement` make asks no rule of its moment
    /// (the copy before the turn: `t2_d_inner`, `t2_d_innerns`, `t2_s_scopedmr`).
    InnerMutualNotAsked,
    /// Package 9, fix turn 3 (finding T-5): `section` and `end` of `expandMutualPreamble`
    /// ask no rule (the base: `t2_d_preamble`, `t2_d_presec`).
    MutualPreambleStepsNotAsked,
    /// Package 9, fix turn 5 (clause E4): a configuration item is read by its kind, not by
    /// its atoms as `foldConfigM` does (the base: `t5a_cmdneg`).
    ConfigItemsByKind,
    /// Package 9, fix turn 5 (clause E5): the name of an attribute is compared with its macro
    /// scopes (the base: `t5b_scoped_name`).
    AttributeNameRaw,
    /// Package 9, fix turn 5 (clause E5): the name of an ERASED attribute is compared with its
    /// macro scopes (the base: `t5_unerase`).
    ErasureNameRaw,
    /// Package 9, fix turn 5 (clause E6): a pattern variable below a quotation inside the
    /// pattern is no door (the base: `t5a_patmr`).
    PatternBelowQuotationFree,
    /// Package 9, fix turn 5 (clause E7): a node is data for the searches because its kind ends
    /// in `quot` (the base: `t5_quotkind2`; `t5a_quotkind` is held by clause E6 too).
    QuotByLastComponent,
    /// Package 9, fix turn 6: the `macro` attribute outside the toolchain is no user code in
    /// force (the question of rule E's `attribute_entry` left out for it): the entry stays one
    /// the port cannot follow, and a node of the kind that the port does not see leaves the
    /// state known (`c5a_use`, `d6_use`, `d6_foreign3`, `t6_do_lift`).
    MacroAttributeNotAsked,
    /// Package 9, fix turn 7 (R1): a rule is not asked for the attribute it makes
    /// (`usercode::rule_attrs`): an attribute that a rule turns into `macro` escapes where it is
    /// used before the rule is in force, or where no command shows it (`t7_s1` to `t7_s3`).
    RuleAttributeNotAsked,
    /// Package 9, fix turn 7 (R1's exception): every rule that makes an attribute is user code in
    /// force, also one that makes one written attribute of class N (the control `t7_ctl_zzin`).
    RuleAttributeAlwaysEntry,
    /// Package 9, fix turn 7 (R4): a parser attribute is exempt wherever it stands, on a
    /// `let rec` too (`t7_p1` to `t7_p3`).
    ParserAttributesExemptEverywhere,
    /// Package 9, fix turn 8: an attribute written in no instance is not asked where it is
    /// written; a rule puts it into one (`t8_d5` to `t8_d7`, `t8_e1`, `t8_e3_use`, `t8_role`).
    AttributeOutsideInstanceNotAsked,
    /// Package 9, fix turn 8: the content of a term of a user's kind `X.quot` is a command, so
    /// that a parser attribute in it is exempt (`t8_q3`).
    UserQuotKeepsCommand,
    /// Package 9, fix turn 8: `(kind := k)` and `[macro k]` do not find the private kind of a
    /// `local syntax` (`t8_k1`).
    PrivateKindsNotTried,
    /// Step S4w, part B (entry S4w-65): the term of an antiquotation is data like the rest of the
    /// quotation: `` `(term| $(by_elab ..)) `` in a definition runs its code and nothing says so.
    AntiquotationTermsAsData,
    /// Step S4w, part B (entry S4w-43): an `instance`, `default_instance` or `csimp` attribute that
    /// stands below a definition (on a `where` function, a `let rec`, in a macro) is not asked:
    /// the instance or the replacement is in force and nothing says so.
    AttributesBelowNotAsked,
    /// Step S4w, part B (entry S4w-70): the word `autoParam` is resolved in the scope of the
    /// command that writes it, and a name literal is none: a macro, a stored tactic or a renamed
    /// name puts it where Lean reads it otherwise.
    AutoParamResolved,
    /// Step S4w, part B (entry S4w-81): the readers of a command's text take a template's
    /// identifier for the constant its name, without macro scopes, denotes at the use.
    TemplateNamesAtTheUse,
    /// Step S4w, part B (entry S4w-90): the type of an antiquotation's term in a macro's template is
    /// not compared with the kinds of its place.
    AntiquotTypesNotAsked,
    /// Package 10 (rule R-10, entry S4w-48): a defect of the question about a name with macro
    /// scopes (`env::generated`, module `scoped`; `tests/frontend_scoped_generated_lean.rs`).
    ScopedNames(crate::env::generated::ScopedFault),
}

/// The attribute kind of a definer's rule under the planted faults `DefinerRuleScopeAsWritten`
/// (the command's `written` kind) and `DefinerRuleScopeGlobal` (always global); `right`, what
/// [`crate::frontend::rules::definer_rule_scope`] says, without one of them.
#[cfg(feature = "instrument-faults")]
pub(super) fn definer_scope_fault(
    fault: Option<FrontendFault>,
    written: crate::command::cmd_macro::RuleScope,
    right: crate::command::cmd_macro::RuleScope,
) -> crate::command::cmd_macro::RuleScope {
    match fault {
        Some(FrontendFault::DefinerRuleScopeAsWritten) => written,
        Some(FrontendFault::DefinerRuleScopeGlobal) => crate::command::cmd_macro::RuleScope::Global,
        _ => right,
    }
}

/// The fault of the file's rule table ([`crate::frontend::rules::RulesFault`]) that a driver
/// fault plants (step S4w, package 9).
pub(super) fn rules_fault(
    fault: Option<FrontendFault>,
) -> Option<crate::frontend::rules::RulesFault> {
    use crate::frontend::rules::RulesFault as R;
    Some(match fault? {
        FrontendFault::RulesDelimitsTopOnly => R::DelimitsTopOnly,
        FrontendFault::RulesPushKeepsDelimits => R::PushKeepsDelimits,
        FrontendFault::RulesActivationAlwaysResets => R::ActivationAlwaysResets,
        FrontendFault::RulesActivationNeverResets => R::ActivationNeverResets,
        FrontendFault::ScopedRulesEverywhere => R::ScopedEverywhere,
        FrontendFault::ActivatedRulesOldest => R::ActivatedOldest,
        FrontendFault::RulesActivationSurvivesEnd => R::ActivationSurvivesEnd,
        FrontendFault::RulesErasureAllLevels => R::ErasureAllLevels,
        _ => return None,
    })
}

/// The planted fault of the searches of rule E ([`crate::frontend::usercode::planted`]; fix
/// turn 5 of package 9 of step S4w).
#[cfg(feature = "instrument-faults")]
pub(super) fn search_fault(
    fault: Option<FrontendFault>,
) -> Option<crate::frontend::usercode::planted::Fault> {
    use crate::frontend::usercode::planted::Fault as F;
    Some(match fault? {
        FrontendFault::ConfigItemsByKind => F::ConfigItemsByKind,
        FrontendFault::AttributeNameRaw => F::AttributeNameRaw,
        FrontendFault::ErasureNameRaw => F::ErasureNameRaw,
        FrontendFault::PatternBelowQuotationFree => F::PatternBelowQuotation,
        FrontendFault::QuotByLastComponent => F::QuotByLastComponent,
        FrontendFault::MacroAttributeNotAsked => F::MacroAttributeNotAsked,
        FrontendFault::RuleAttributeNotAsked => F::RuleAttributeNotAsked,
        FrontendFault::RuleAttributeAlwaysEntry => F::RuleAttributeAlwaysEntry,
        FrontendFault::ParserAttributesExemptEverywhere => F::ParserAttributesExemptEverywhere,
        FrontendFault::AttributeOutsideInstanceNotAsked => F::AttributeOutsideInstanceNotAsked,
        FrontendFault::UserQuotKeepsCommand => F::UserQuotKeepsCommand,
        FrontendFault::PrivateKindsNotTried => F::PrivateKindsNotTried,
        FrontendFault::AntiquotationTermsAsData => F::AntiquotationTermsAsData,
        FrontendFault::AttributesBelowNotAsked => F::AttributesBelowNotAsked,
        FrontendFault::AutoParamResolved => F::AutoParamResolved,
        FrontendFault::TemplateNamesAtTheUse => F::TemplateNamesAtTheUse,
        FrontendFault::AntiquotTypesNotAsked => F::AntiquotTypesNotAsked,
        _ => return None,
    })
}
