//! The planted faults of the context tracker (cargo feature `instrument-faults`).

/// A deliberate defect, for the instruments' planted-fault tests only (cargo feature
/// `instrument-faults`, off by default): each must make one of their gates fail.
/// [`TrackerFault::None`] is the tracker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrackerFault {
    /// No fault.
    #[default]
    None,
    /// FAULT (step S4w, part 3b): the constants a leaf's handlers declared enter the tracker
    /// only behind the whole command (the form of before the step).
    HandlerConstantsBehindCommand,
    /// FAULT (part 3b): they enter without the namespaces of their prefixes.
    HandlerConstantsWithoutNamespaces,
    /// FAULT (step S4w, part 3c, rule R-3c): the tracker does not play the recorded operations
    /// before it asks the expander about a node: a scope an earlier part of the command closed
    /// (and no leaf followed) still counts for the rules of the moment.
    ExpanderBeforePendingScopes,
    /// FAULT (step S4w, part 3c): the flag of the driver's landed guard is decided by the LAST
    /// leaf that handed constants, not by any leaf of the command.
    GuardFlagLastLeaf,
    /// FAULT (step S4w, part 3d): the doubt between the elements of a `mutual` block is not asked.
    MutualDoubtNotAsked,
    /// FAULT (part 3d): it is asked only against the elements before the asked one.
    MutualDoubtEarlierOnly,
    /// FAULT (part 3d): the name asked is the element's name as written.
    MutualDoubtByText,
    /// FAULT (part 3e; part 3f, rule R-3f-1): a block with a name that certainly stands skips
    /// that declaration only.
    MutualRefusedElementSkippedOnly,
    /// FAULT (part 3f, rule R-3f-2): the headers of a block of definitions are not compared.
    MutualHeaderMixNotAsked,
    /// FAULT (part 3g, rule R-3g-1): `nonrec` in a block of definitions is not asked.
    MutualNonrecNotAsked,
    /// FAULT (part 3e): the members of an element are not asked between the elements.
    MutualDoubtConstantsOnly,
    /// FAULT (part 3b): the handlers of a later part read the declarations and the namespaces
    /// of before the last entering.
    LaterHandlerBeforeEntering,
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
    /// FAULT: a WRITTEN `end_local_scope n` records no operation (step S4w, part B).
    WrittenDelimitsSkipped,
    /// FAULT (step S4w, part B): `section` and `end` of a `mutual` preamble ask no rule.
    MutualPreambleStepsUnasked,
    /// FAULT (step S4w, part B): the inner `mutual` of a `mutual` expansion asks no rule.
    InnerMutualUnasked,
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
    /// FAULT (step S4v, entry 4): the conditional members of the closed list below a structure
    /// without parents (`ext`, `ext_iff` under `@[ext]`; `ofNat_ctorIdx` with a `deriving`
    /// clause) are not recorded.
    ParentlessWithoutCondition,
    /// FAULT (step S4v, entry 4): the closed list below a structure without parents also
    /// answers on rule (f)'s pass (`attribute [ext] S` after the structure adds `S.ext`).
    ClosedListOnTouched,
    /// FAULT (step S4v, point 3): a declaration whose name exists is entered all the same
    /// (members included), as if Lean accepted it.
    RefusedDeclarationsEntered,
    /// FAULT (step S4v, third run, item 1): rule (a)'s list below a definition answers "free"
    /// for every component (`f.match_1` below a definition reads free).
    DefinitionListEmpty,
    /// FAULT (step S4v, third run, item 1): the same for the list below an inductive type
    /// (`T.casesOn` reads free).
    InductiveListEmpty,
    /// FAULT (step S4v, third run, item 2): below a structure with parents the flattened
    /// fields and the parent projections are not asked (`D.a`, inherited, reads free).
    InheritedSetDropped,
    /// FAULT (step S4v, fifth run, finding A1): the touched set of a declaring attribute or
    /// command keeps only `p ++ id` and the simple opens' `N ++ id`; the candidates of the
    /// identifier's resolution (explicit opens, renamings, `export` aliases, private forms)
    /// are dropped.
    TouchedCandidatesDropped,
    /// FAULT (step S4v, sixth run, finding F1): the touched set takes the names the port's own
    /// stopping resolution asks (the fifth run's behaviour): behind a constant the port holds
    /// and Lean refused, the explicit open, the alias or the root name Lean reaches is not
    /// touched.
    TouchedStopsAtFirstHit,
    /// FAULT (step S4v, sixth run, finding F2): the record of a structure is made from the
    /// first hit of the port's resolution of each parent, whatever else can resolve (the
    /// third run's behaviour).
    ParentFirstHitTaken,
    /// FAULT (step S4v, seventh run, findings F-a1 and F-a2 of the check of the sixth run):
    /// the open declarations and the `export` aliases the port computed are read as Lean's
    /// (the sixth run's behaviour): the targets Lean can have where the port resolved the
    /// identifier of an `open N (x)`, a renaming, a hiding list or an `export` through a
    /// constant Lean may not hold are not asked.
    TablesReadAsLeans,
    /// FAULT (step S4v, ninth run): no entry counts as absorbed when `open` stores it: all of
    /// them are kept one by one (the eighth run's cost; the outcomes are the same).
    AbsorbedKeptOneByOne,
    /// FAULT (step S4w): the doubt of rule (a) about a component below a declared constant
    /// counts as lasting whatever answers it (`env::generated`, module `cones`).
    EveryPairLasts,
    /// FAULT (step S4w, rule R1): the kinds of root auxiliaries are cut to `match_`.
    RootAuxOnlyMatch,
    /// FAULT (step S4w, rule R1): a root auxiliary is read with one index only.
    RootAuxOneIndex,
    /// FAULT (step S4w, rule R1): the rule is off.
    RootAuxOff,
    /// FAULT (step S4v, ninth run): the names touched through absorbed open declarations are
    /// not recorded.
    TouchedPatternsDropped,
    /// FAULT (step S4w): the set of the targets of an `export` ([`targets`]) is made without the
    /// `hiding` lists of the open declarations.
    TargetsHidingIgnored,
    /// FAULT (step S4w, second review): the same without the `hiding` list of the last opened
    /// identifier behind an entry.
    TargetsStepHidingIgnored,
    /// FAULT (step S4w): the same set without the private forms of the names asked.
    TargetsPrivateDropped,
    /// FAULT (step S4w, second fix of part A): an earlier set is read for names in doubt without
    /// asking whether what it rests on still holds (`TargetSet::rests_on`).
    TargetsRestNotAsked,
    /// FAULT (step S4w, third fix of part A): a set of targets is written with its states as they
    /// were made: a copy of an earlier set inside it shares nothing, and an `export` that takes in
    /// the sets of its own alias doubles them (`env::generated`, module `targets`).
    TargetsCopiesKept,
    /// FAULT (step S4w, third fix of part A): a target that the alias of an `export` lists already
    /// counts against the length up to which targets are listed, so a list that would not grow is
    /// left for a set.
    ListedTargetsCounted,
    /// FAULT (step S4w, third fix of part A): a set of targets that is given up is read to the end
    /// of its part and finished all the same, as before that fix (`targets`: `Build::part`,
    /// `Parts::finish`). The answers are the same; the work behind that moment is counted.
    GivenUpSetReadOn,
    /// FAULT (step S4w): what the port opened itself stays in the set of what an `open N (x)`
    /// can open ([`deferred`]).
    OpenSetKeepsThePorts,
    /// FAULT (step S4w): a touched name `x.r` below an `x` opened as a set touches the targets
    /// of `x` without `r`.
    OpenSetRestDropped,
    /// FAULT (step S4w): a later `open` or `export` does not follow the sets of the opened
    /// identifiers its names begin with.
    OpenSetsNotFollowed,
    /// FAULT (step S4w): an `open N (x)` whose result is found later reads the open declarations
    /// that the command of that kind before it kept.
    KeptScopeStale,
    /// FAULT (step S4w): an identifier that shows the first of the entries kept ends the search
    /// for a parent although entries were left out before it.
    LateShownForgotten,
    /// FAULT (step S4w): the constants with macro scopes the file holds are not among the names
    /// for which an entry matters.
    ScopedHeldForgotten,
    /// FAULT (step S4v, seventh run, finding B1-F1): a constant of the summary of a module
    /// read from its text is taken as certain (the sixth run's behaviour: "the import
    /// succeeded"), as the parent of a structure and as Lean's refusal of a declaration.
    SummaryConstantsCertain,
    /// FAULT (step S4v, seventh run, found in its review): below a constant without a known
    /// kind the closed list of a structure without parents answers all the same: what the
    /// summary of a module that Lean refused the declaration in says is taken for the
    /// constant another module declares.
    ContestedNamesKept,
    /// FAULT (step S4v, seventh run, found in its review): a toolchain constant is taken as
    /// the parent of a structure however the port's resolution reached it (the first
    /// instance's behaviour): also through an open declaration or an alias Lean does not have.
    CertainHitTrusted,
    /// FAULT (step S4v, seventh run): the `protected` flag of a constant read from text is
    /// taken as Lean's: a name the port's resolution passed over as protected is no other
    /// candidate for the parent of a structure.
    ProtectedFlagTrusted,
    /// FAULT (step S4v, seventh run, found in its review): rule (a) does not ask a level whose
    /// name the port holds from text (the behaviour since step S4t): behind a refused
    /// declaration of that name the generator's constant is not seen.
    DoubtfulLevelSkipped,
    /// FAULT (step S4v, eighth run, findings A-H6a and A-N1 of the check of the seventh): each
    /// element of a `mutual` block is elaborated in the namespace of its own name, as a
    /// declaration outside a block is (the behaviour since step S4g).
    MutualElementsNamespaced,
    /// FAULT (step S4v, eighth run, finding A-H6b): a parent identifier is resolved among the
    /// global constants only: neither the structure's own local (`structure P extends P`,
    /// which Lean skips) nor another local is seen.
    ParentLocalsIgnored,
    /// FAULT (step S4v, eighth run, finding B-F1): the kind and the record of a name stay when
    /// another constant of that name enters.
    DerivedStateKept,
    /// FAULT (step S4v, eighth run, findings A-M1 and A-M2 of its check): the text of a
    /// definition and of a structure's parents is read as what Lean elaborates, whatever macros
    /// and rules from outside the toolchain are in force.
    RewrittenTextRead,
    /// FAULT (step S4v, eighth run, found by its fix round): the `let rec` declarations in the
    /// binders of a `variable` command, and what a macro can make in them, are not recorded.
    VariableLetRecsDropped,
    /// FAULT (step S4v, eighth run, found by its second fix round): the name a
    /// `with_decl_name%` term sets is not recorded.
    DeclNameTermIgnored,
    /// FAULT (step S4v, eighth run, findings R2A-2 and R2A-3): the tactic of an `autoParam` is
    /// not seen as text another declaration elaborates.
    StoredTacticsIgnored,
    /// FAULT (step S4v, eighth run, finding R2A-1): the `x_iff` of an `@[ext]` theorem `x`
    /// declared by `where` or `let rec` is not recorded.
    LetRecIffFree,
    /// FAULT (step S4v, eighth run, finding R2b-F2): the name of a `syntax` command written under
    /// `_root_` keeps the component below the current namespace (the behaviour since step S4g).
    SyntaxRootKept,
    /// FAULT (step S4v, eighth run, finding R1b-F1): an element of a `mutual` block registers
    /// the namespaces `expandNamespacedDeclaration` would open outside a block (the behaviour
    /// since step S4g).
    BlockElementNamespaces,
    /// FAULT (step S4v, eighth run, finding R1b-F2): the elements of a `mutual` block Lean
    /// refuses are elaborated (the behaviour since step S4g).
    RefusedBlockRuns,
    /// FAULT (step S4v, eighth run, finding A-N2): a reserved shape is asked for only below a
    /// constant the port holds, not below a name Lean may have generated.
    ReservedBelowGeneratedFree,
    /// FAULT (step S4w, part B): a defect of rule R-10 (`env::generated`, module `scoped`).
    Scoped(crate::env::generated::ScopedFault),
}
