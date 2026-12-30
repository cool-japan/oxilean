//! **Instances from outside the toolchain** (wave W11, step S4n, entry 4): the instances a
//! command makes whose conclusion the port cannot show to be unable to match a goal of the
//! terms Lean elaborates for the decisions E1 to E4 ([`super::plain`]).
//!
//! Lean's instance synthesis (`Lean/Meta/SynthInstance.lean`, `getInstances`: the discrimination
//! tree of `instanceExtension`, newest first at equal priority) finds a global instance of the
//! file or of an import before the toolchain's own. Real Lean (probes
//! `handover/w11-s4n-work/probes/Inst4.lean`, `Coe4.lean`, `OfNat4.lean`, each with a control;
//! fixtures `pl_inst_andthen`, `pl_inst_coe`, `pl_inst_ofnat`, `pl_inst_attr`, `pl_inst_imp`):
//! an instance of `AndThen Parser`, of `Coe String Parser` (also made by `attribute
//! [instance]`) or of `OfNat Nat 1024` changes what a later parser definition elaborates to, or
//! the precedence in the description a later `syntax` generates; the port, which reads the
//! text, neither sees nor runs it.
//!
//! **The rule (step S4o, finding N1 of the narrow check of S4n; narrowed by step S4p)**: an
//! instance from outside the toolchain is harmless when
//! - (S4o) the CLASS of its conclusion (the head after the premises: `→`, `∀`, dependent arrows
//!   are skipped, their binders become locals) is a constant the port knows as a `structure`,
//!   `inductive`, `class`, `class inductive` or `class abbrev` declared outside the toolchain
//!   (the file's own and the import closure's, [`super::summary::ModuleSummary::user_types`]);
//!   or
//! - (S4p, decided in the file's import closure since S4q) the class is a toolchain class the
//!   class table narrows IN THE FILE ([`super::classes::ClassTable::user_head_harmless_in`]: one
//!   parameter, that position not top-open, and a witness in force: an unscoped toolchain
//!   instance of the class, declared by a module of [`super::classes::exported_closure`], whose
//!   priority is above every variable-headed toolchain instance of the class)
//!   and the conclusion's one argument has such a user type as its head (`instance : Repr T`,
//!   `deriving Repr` on a structure `T`, `deriving instance Repr for T`, and the `SizeOf`
//!   instance Lean makes for every type, below).
//!
//! Every other instance of a toolchain class is foreign, whatever its arguments.
//!
//! **The argument of step S4p** (written, and attacked, before its code). Facts of Lean's
//! source:
//! - (L1) Candidates: `getInstancesLazy` (`Lean/Meta/SynthInstance.lean:223-262`) takes the
//!   discrimination-tree candidates of the goal (`getUnify`), sorts them by priority (stable,
//!   ascending) and appends the local instances; the generator tries them from the end
//!   (`:278`, `:620-649`): local instances first, then the highest priority.
//! - (L2) The search runs at a new metavariable-context depth (`:1297`, `withNewMCtxDepth`) with
//!   `isDefEqStuckEx := true` at instances transparency (`:1260-1262`). A metavariable the
//!   elaborator made is read-only there: the discrimination tree keys it as a star
//!   (`Lean/Meta/DiscrTree/Main.lean:392-416`), so every instance is a candidate, and unifying it
//!   with a term whose head is not assignable throws `isDefEqStuck`
//!   (`Lean/Meta/ExprDefEq.lean:2092-2150`; `:2187-2210` for a reduction stuck on it), which
//!   `synthInstance?`'s callers turn into "not yet" (`Lean/Meta/SynthInstance.lean:1413-1421`):
//!   the problem is postponed, to be retried when the metavariable is assigned or to get a
//!   default instance (`Lean/Elab/SyntheticMVars.lean:136-202`).
//! - (L3) Assignable metavariables appear at an argument of a goal in two ways only: the
//!   out-parameters of the query (`preprocessOutParam`, `Lean/Meta/SynthInstance.lean:804-846`;
//!   semi-out-parameters are not replaced) and the arguments of a premise's subgoal that hold a
//!   binder of the instance not assigned yet (`computeSynthOrder`,
//!   `Lean/Meta/Instances.lean:230-312`). The table's top-open and deep-open sets
//!   ([`super::classes`]) are these positions, from Lean's records of every toolchain instance.
//! - (L4) Unification at instances transparency unfolds `reducible` and `instanceReducible`
//!   constants only (`canUnfoldDefault`, `Lean/Meta/GetUnfoldableConst.lean:17-32`); a
//!   structure, inductive type or class never unfolds. So a user type head `T` unifies only
//!   with `T`, with a metavariable, or with a head that reduces to one of these; an `abbrev`
//!   or reducible definition of the user is never in `user_types` (it unfolds).
//!
//! Premise (P0, the port's side; restated in step S4q, finding C2 of the check of S4o and
//! S4p): the terms the port takes as plain for E1 to E4 consist of toolchain constants,
//! literals, the user's parser, scalar and mapping constants, whose types are toolchain types
//! (the evaluators of `command::pdef` and the text evaluation refuse every other global
//! identifier), and the PARAMETERS of the definition and of the user parser functions its
//! body applies, OF ANY TYPE. The goals the toolchain's terms raise name no user type (the
//! claim below is about them). A parameter of a user type is the exception, and it does raise
//! such goals: a literal at `fW (w : W) : Parser` raises `OfNat W 5` (Lean fails the definition,
//! `pl_lit_user`) and, after a narrowed `instance : Zero W`, `fW 0` elaborates through the
//! toolchain instance `Zero.toOfNat0` (real Lean on the check's probe
//! `handover/w11-s4p-check/probes/LitUserParam.lean`, the fixture `pl_lit_user`). Since step S4r
//! the evaluator takes no argument whose acceptance it cannot show
//! ([`crate::command::pdef::accept`]): a literal only at a position of its own type (a numeral
//! only at `Nat`), a parameter or variable only at a position of its written type, a constant
//! only at the type of its value; an anonymous constructor or a projection of a parameter is
//! refused. So a value of a user type reaches only a position of that same user type (a
//! parameter of a user parser function), where the evaluator reads no value of it, and the
//! goals above are never raised by a term the port takes: `fW 5` and the route S4q measured
//! (`def h (w : W) : Parser := checkPrec w >> ident`, where Lean fails `h` and the `syntax`
//! naming its user with "cannot evaluate code because 'h._redArg' uses 'sorry'") are gaps at
//! the definition (`pl_lit_user`, `pl_val_pu`). Whether Lean registers after such an error
//! depends on whether its compiler drops the `sorry` with an unused argument (`pl_lit_user`:
//! registers; `pl_val_pu`: registers nothing), which the port does not decide.
//!
//! Claim: with the instance `I : C U…` (U a user type at the one position of `C`, `C` narrowed
//! in the file) added, every resolution the decisions E1 to E4 run ends as without it.
//! Invariant, by induction over the steps of a resolution: no user type constant occurs in a
//! goal or a metavariable assignment. Base: P0. Step: a toolchain instance brings toolchain
//! constants only. `I` is tried on a goal `C g`: by the invariant `g`'s head is not `U`; by
//! (L3) and "not top-open" it is no assignable metavariable and reduces to none; so either it
//! is rigid and different (`I` fails, as if absent), or it is read-only (L2): `I` throws, the
//! query is postponed. In the read-only case without `I` the first candidate tried is a
//! toolchain instance of `C` IN FORCE in the file at their highest priority (L1; `I`'s own
//! priority does not matter: above, `I` is tried first and throws; at or below, a toolchain
//! instance at that priority is tried first). A witness is in force (step S4q: its module is in
//! the file's exported closure, every importer loads it too), so that set is not empty and its
//! highest priority is at least the witness's, above every variable-headed toolchain instance
//! of `C`, scoped ones included: the first candidate is rigid there and throws too. Without a
//! witness in force the class is not narrowed: in `closure(Init)` no module declares an
//! instance of `AndThen` (the 46 classes narrowed there are the independent model's figure,
//! `handover/w11-s4q-work/model/closure_rule.py`), Lean answers a goal of it with no candidate
//! `.none` at once (`Lean/Meta/SynthInstance.lean:1413-1416`), and a user instance makes it
//! stuck: a different outcome (`pl_inst_closure`, the wide side; `pl_inst_clp` with `import
//! Lean.Parser` is known). So the query is postponed either way, the same problems reach the
//! default instances, and `I` is never chosen: the invariant holds. Which data maps an instance
//! to its module: `data/core.decls.txt` through the file's declaration view
//! (`env::FileDecls::declaring_modules`, read by the driver in `note_instances`).
//!
//! Where the orchestrator's sketch broke (each point settled as stated):
//! - "A metavariable the synthesis may not assign" does not make a user head harmless: it makes
//!   the query throw (L2, by source). Harmless only where the toolchain-only search throws as
//!   well, which needs a rigid head at the top priority: `Inhabited` (variable-headed
//!   `instInhabitedOfMonad`-like instances at priority 1000), `Nonempty` and `CoeOut` are not
//!   narrowed (by the table).
//! - "A variable not determined by the conclusion": a binder assigned by an earlier premise in
//!   the stored synthesis order is determined (Lean solves `Coe β γ` before `CoeTC α β`,
//!   `Init/Coe.lean:147`), and a binder of the conclusion is determined only at a position
//!   that is not deep-open; the open sets are least fixpoints over every instance (by source,
//!   computed from the table).
//! - Several parameters: the discrimination tree filters candidates on every argument key, so
//!   a goal `C ?r 7` may have no toolchain candidate (the query answers "none", and an optional
//!   query such as coercion insertion takes another path) while `C U 7` passes the filter and
//!   throws ("not yet"): the outcome differs. Not narrowed (the wide side): `OfNat T 5`,
//!   `HAndThen`, every coercion class (by source; not probed).
//! - Coercions: every coercion class has two or three parameters (`Init/Coe.lean:131-287`) and
//!   is never narrowed; both positions of `Coe` are top-open (semi-out-parameter, and
//!   `instCoeTCOfCoe`). Positive control (real Lean,
//!   `handover/w11-s4p-work/probes/CoeChainPos.lean`): without user instances `((5 : Nat) :
//!   Parser)` is a type mismatch; with `Coe Nat T` and `Coe T Parser` it elaborates through
//!   `T` and the `syntax` naming it registers. `instance : Coe String T` stays foreign.
//! - Heads: only the top head of the one argument (after parentheses and `@`) counts. A user
//!   type under a toolchain type constructor (`Repr (List T)`, `Repr (T → Nat)`) is foreign: at
//!   a position that is not top-open a goal may still hold an assignable metavariable below a
//!   rigid head (`List ?x`), which `List T` would assign to `T`. A one-parameter class has no
//!   dependent position; universe levels are no positions.
//! - The `SizeOf` instance Lean makes for every inductive type, structure and class
//!   (`Lean/Meta/SizeOf.lean:528`, `T._sizeOf_inst : SizeOf (T params)`, default priority) is a
//!   case of the rule: `SizeOf` has one parameter, it is not top-open, and its 2,767 toolchain
//!   instances at priority 1000 are rigid; the only variable-headed one is `instSizeOfDefault`
//!   at priority `low` (`Init/SizeOf.lean:53`). If the table stopped showing it, every type
//!   declaration would count (`declaration` below).
//! - Unification hints change what unifies (`isDefEqOnFailure` tries them,
//!   `Lean/Meta/ExprDefEq.lean:2217-2220`): the `unification_hint` attribute is a door of the
//!   user-code rule (`data/doors.tsv`, `attr unification_hint R undecided`), so a file with one
//!   is not known (a condition today). Reducibility given later by the user: Lean refuses a
//!   global change of an imported constant and `local reducible`
//!   (`Lean/ReducibilityAttrs.lean:146-147,172`), and accepts `local irreducible`,
//!   `local semireducible` and `local instance_reducible` on a toolchain constant (`:175-184`),
//!   which the door table marks `N` and the plain predicate does not read: neither a door nor a
//!   condition (a finding of step S4p, not probed; it concerns every decision, not only this
//!   rule). On a user type it changes nothing (an inductive type has no value).
//! - Default instances of the user: always foreign (below). Local instances are tried first
//!   (L1): section variables that may be local instances make a context non-plain (channel I
//!   of [`super::plain`]).
//!
//! - Priorities (`instance (priority := p)`) change the ORDER in which matching instances are
//!   tried (`Lean/Meta/SynthInstance.lean:237`, `insertionSort` by priority), never which
//!   instances match: the rule is the same at every priority.
//! - `@[default_instance]` / `attribute [default_instance]` (`Lean/Parser/Attr.lean:48`,
//!   `Lean/Meta/Instances.lean:500-518`): Lean applies a default instance to a problem stuck
//!   on a metavariable (`Lean/Elab/SyntheticMVars.lean:136-202`, `synthesizeUsingDefault`),
//!   also on a toolchain instance; always foreign, whatever the class (the wide side).
//! - The instances Lean makes unasked: the `SizeOf` instance of every type (above). The parent
//!   projections of a class
//!   (`Lean/Elab/Structure.lean:1509-1517`, `addParentInstances`, only for a `class` keyword
//!   and a parent that is a class) and the delta deriving (`Lean/Elab/Deriving/Basic.lean:267`)
//!   are read below. These three are every `registerInstance` / `addInstance` call on the
//!   command path at the pinned version (`Lean/Meta/Instances.lean:414,433` define them); the
//!   other callers are `Lean/Elab/Tactic/Classical.lean:24-29` (a local instance inside one
//!   tactic block, its scope popped after it) and `Sym.registerInstance` of `grind` (a cache
//!   of one tactic run, `Lean/Meta/Sym/Arith/Classify.lean:38`), neither visible to a later
//!   command.
//!
//! Every way of making an instance counts, each with its own label (the run tables count rows
//! by form): an `instance` declaration (any `attrKind`: `scoped` and `local` ones count from
//! their command on, the wide side), the `instance` attribute on a declaration or in an
//! `attribute` command (the latter always: the port does not read the constant's type there;
//! the wide side for `class abbrev`'s `attribute [instance] C.mk`, whose class is the user's),
//! the parents of a `class` (`toParent` projections are instances), the parents of a
//! `class abbrev` (`Init/NotationExtra.lean:302`: it expands to `class C extends D₁, …, Dₙ`
//! and `attribute [instance] C.mk`), `deriving instance C for T` (harmless when `C` has a user
//! head, or `C` is narrowed and `T` has a user head), the `deriving` clause of `structure`,
//! `inductive`, `class` and `def` (`optDeriving` / `optDefDeriving`,
//! `Lean/Parser/Command.lean:220-243`: an instance of each class for the declared type;
//! harmless when the class has a user head or, for a type declaration, is narrowed; step S4s:
//! the `RpcEncodable` handler also declares a packet type with `deriving FromJson, ToJson`,
//! whose two instances and `SizeOf` instance count by the same rule, `Lean/Server/Rpc/
//! Deriving.lean:47-60,100-115`; the other toolchain handlers make one instance of the class
//! per type, their auxiliary definitions and local instances are no global instances),
//! `attribute [-instance]` (an erased instance the toolchain's terms may need; always) and the
//! `default_instance` attribute (always). `@[class] structure S extends D` makes no parent
//! instance (`view.isClass` is the `class` keyword only, `Lean/Elab/Structure.lean:416,1415`).
//! A head that names a binder of the instance or a section variable is a local, not the global.
//!
//! **Entry 2 of step S4p: section variables with the table** (channel I of [`super::plain`];
//! the code is `command::pdef::vars::ScopeVars::classified` and `Effects::classified_vars` of
//! the driver). Points settled, each by Lean's source and by real Lean
//! (`handover/w11-s4p-work/probes/entry2/SvLocal.lean` reads `Meta.getLocalInstances` inside
//! `runTermElabM`; `SvTable.lean` shows whether `>>` takes the variable):
//! - WHICH locals: every local whose type `isClass?` answers, whatever its binder
//!   (`withNewFVar`, `Lean/Meta/Basic.lean:2037-2041`). `isClassQuick?` (`:1610-1632`): a
//!   function type is its body's answer, a sort, a literal, a local or an application headed
//!   by a local are `none`; a constant head goes to `isClassQuickConst?` (`:1602-1608`): a
//!   class is `some`, a constant that is no definition (inductive type, structure,
//!   constructor, axiom, opaque, recursor, theorem) is `none`, a definition is `undef`
//!   (`getDefInfoTemp`, `:1580-1588`, at the default transparency of the elaborator), and then
//!   `isClassExpensive?` (`:1772-1774`) opens the function type and takes `whnf` under
//!   `withReducible`: only reducible definitions unfold, matchers reduce too
//!   (`whnfMatcher`, `Lean/Meta/WHNF.lean:532-545`), projections and recursors once their
//!   major argument is a constructor. So the class table lists every definition that is not
//!   rigid there, with the head of its unfolding over fresh variables (`GD/Classes.lean`,
//!   `reducibleTypeRecord`: `class`, `var`, `stuck`); every other toolchain constant head
//!   gives no class whatever its arguments (probe: `Nat`, `String`, `List Nat`, `n = 1`,
//!   `TSyntax k`, `Lean.PrefixTree …` give none; `Inhabited Nat`, `outParam (Inhabited Nat)`,
//!   a user `abbrev` of it, `Nat → Inhabited Nat`, `DecidableEq Nat` give one; a user `def`
//!   that is not reducible gives none). A value that is no type gets a coercion to a sort:
//!   the toolchain's only `CoeSort` instance is `boolToSort` (`b = true`, no class), a user one
//!   is a foreign instance (entry 4), checked first.
//! - WHEN: Lean elaborates the scope's variables again at every command (`runTermElabM`,
//!   `Lean/Elab/Command.lean:1065-1092`), in that command's scope and environment (probe,
//!   section I: a structure made a class by `attribute [class]` after the `variable` command
//!   makes the variable a local instance at the later commands). So the head is resolved in
//!   the consuming command's scope.
//! - User data that changes the answer: `attribute [class] c` (`addClass`,
//!   `Lean/Class.lean:167-178`: any inductive type or axiom, an imported one too; Mathlib does
//!   it for `WellFounded`): after one in the file, or in an importer of any module outside the
//!   toolchain (the summaries do not record it), no toolchain head is shown no class
//!   (`pl_var_attr`: `attribute [class] Nat`, accepted by real Lean). `attribute [local
//!   irreducible]` on a toolchain definition only shrinks what unfolds (a global change or
//!   `local reducible` of an imported constant is refused, `Lean/ReducibilityAttrs.lean:
//!   146-147,172`): no route for this rule. A user head (a type, `abbrev` or `def` of the file
//!   or of a module outside the toolchain) is not decided: the wide side (`pl_var_user`).

#[cfg(feature = "instrument-faults")]
use super::usercode::planted;
use crate::name::Name;
use crate::syntax::Syntax;

fn k(s: &str) -> Name {
    Name::dotted(s)
}

/// What the reader needs from the command's scope.
pub(crate) struct InstanceScope<'a> {
    /// Whether an identifier denotes (in the command's scope, [`crate::env::ident`]) at least one
    /// constant and every candidate is a type declared outside the toolchain.
    pub(crate) user_type: &'a dyn Fn(&Syntax) -> bool,
    /// The toolchain class an identifier denotes (in the command's scope): `Some` only when
    /// every candidate is the same constant and it is a class of the toolchain's table
    /// ([`super::classes`]).
    pub(crate) toolchain_class: &'a dyn Fn(&Syntax) -> Option<Name>,
    /// The names of the section variables in scope (locals: they win over globals).
    pub(crate) var_names: &'a [Name],
    /// Whether a toolchain instance (by name, as the class table writes it) is declared by a
    /// module of the file's set ([`super::classes::exported_closure`], step S4q): the
    /// narrowing is decided over the instances in force there.
    pub(crate) instance_in_force: &'a dyn Fn(&str) -> bool,
    /// Whether the file's environment contains the constant `SizeOf` (`env.contains`, through
    /// the file's declaration view): Lean makes the `SizeOf` instance of a type declaration
    /// only then (`mkSizeOfInstances`, `Lean/Meta/SizeOf.lean:496`); a `prelude` file without
    /// `Init.SizeOf` makes none.
    pub(crate) size_of_in_env: bool,
    /// The planted fault `InstanceErasureIgnored` (feature `instrument-faults`).
    #[cfg(feature = "instrument-faults")]
    pub(crate) erasures_ignored: bool,
    /// The planted fault `ArgumentHeadsHarmless` (feature `instrument-faults`): S4n's argument
    /// rule.
    #[cfg(feature = "instrument-faults")]
    pub(crate) argument_heads: bool,
    /// The planted fault `ClassTableIgnored` (feature `instrument-faults`): the narrowing of
    /// step S4p without its table (a user head at any argument of any toolchain class).
    #[cfg(feature = "instrument-faults")]
    pub(crate) class_table_ignored: bool,
    /// The planted fault `SizeOfNarrowingDropped` (feature `instrument-faults`): the `SizeOf`
    /// guard as if the table did not narrow `SizeOf`.
    #[cfg(feature = "instrument-faults")]
    pub(crate) size_of_dropped: bool,
}

impl InstanceScope<'_> {
    /// Whether the planted fault `ClassTableIgnored` is on (never without the feature).
    fn class_table_ignored(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.class_table_ignored
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// Whether the class term `class` (an identifier, possibly applied, parenthesized or under
    /// `@`) names a toolchain class at which an instance with a user type as the head of its
    /// argument is harmless (the narrowing of step S4p, module doc; the planted fault
    /// `ClassTableIgnored` takes every toolchain class).
    fn class_narrowed(&self, class: &Syntax, locals: &[Name]) -> bool {
        let Some(c) = head_ident(class, locals).and_then(|id| (self.toolchain_class)(id)) else {
            return false;
        };
        if self.class_table_ignored() {
            return true;
        }
        super::classes::toolchain()
            .is_some_and(|t| t.user_head_harmless_in(&c, self.instance_in_force))
    }

    /// Whether the toolchain class `class` (by name) is one at which an instance with a user
    /// type as the head of its argument is harmless (as [`Self::class_narrowed`], for a class
    /// the text does not write: the instances a deriving handler adds besides its own).
    fn name_narrowed(&self, class: &Name) -> bool {
        if self.class_table_ignored() {
            return true;
        }
        super::classes::toolchain()
            .is_some_and(|t| t.user_head_harmless_in(class, self.instance_in_force))
    }

    /// Whether the `SizeOf` instance Lean makes for a type declared outside the toolchain is
    /// harmless here (the table narrows `SizeOf` in the file's set; the planted fault
    /// `SizeOfNarrowingDropped` drops it).
    fn size_of_narrowed(&self) -> bool {
        !self.size_of_dropped()
            && super::classes::toolchain().is_some_and(|t| {
                t.user_head_harmless_in(&Name::mk_simple("SizeOf"), self.instance_in_force)
            })
    }

    /// Whether the planted fault `SizeOfNarrowingDropped` is on (never without the feature).
    fn size_of_dropped(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.size_of_dropped
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// Whether S4n's argument rule is planted (never without the feature).
    fn argument_heads(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.argument_heads
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }
}

/// The instances the command `stx` makes whose conclusion is not shown harmless, described
/// for the gap (`instance `name` of `C``, …). Empty: none.
pub(crate) fn instances_not_shown_harmless(stx: &Syntax, scope: &InstanceScope<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        let kind = t.get_kind();
        if kind == k("Lean.Parser.Command.declaration") {
            declaration(t, scope, &mut out);
            continue;
        }
        if kind == k("Lean.Parser.Command.attribute") {
            let adds =
                t.get_arg(2).get_args().iter().any(|a| {
                    a.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_instance_attr(a)
                });
            if adds {
                out.push(format!(
                    "`attribute [instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            let defaults = t.get_arg(2).get_args().iter().any(|a| {
                a.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_default_instance_attr(a)
            });
            if defaults {
                out.push(format!(
                    "`attribute [default_instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            // `attribute [-instance] c` (`eraseAttr`, `"-" rawIdent`): an instance the
            // toolchain's terms may need is no longer found (real Lean on
            // `handover/w11-s4n-work/probes6/Erase.lean`: after erasing
            // `Lean.Parser.instAndThenParser`, `ident >> ident` fails to synthesize; fixture
            // `pl_inst_erase`). Always, whatever the constant (the wide side).
            #[cfg(feature = "instrument-faults")]
            let erasures_read = !scope.erasures_ignored;
            #[cfg(not(feature = "instrument-faults"))]
            let erasures_read = true;
            let erases = erasures_read
                && t.get_arg(2).get_args().iter().any(|a| {
                    a.is_of_kind(&k("Lean.Parser.Command.eraseAttr"))
                        && a.get_arg(1).get_id().erase_macro_scopes() == Name::mk_simple("instance")
                });
            if erases {
                out.push(format!(
                    "`attribute [-instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            continue;
        }
        if kind == k("Lean.Parser.Command.deriving") {
            // `"deriving " >> optional "noncomputable " >> "instance " >> derivingClasses >>
            // " for " >> sepBy1 term ", "` (`Lean/Parser/Command.lean:334-335`): an instance of
            // each class for each type; harmless only when the class has a user head.
            let classes = derived_classes(t.get_arg(3));
            for c in &classes {
                // The handlers' extra instances (Lean takes the handlers unless a named
                // declaration is a definition; counted whatever the types are: the wide side).
                rpc_packet_instances(c, scope, &mut out);
                for ty in t.get_arg(5).get_args().iter().filter(|a| !a.is_atom()) {
                    let locals = Vec::new();
                    let argument = scope.argument_heads() && head_is_user_type(ty, scope, &locals);
                    // S4p: a narrowed toolchain class for a type with a user head.
                    let narrowed =
                        scope.class_narrowed(c, &locals) && head_is_user_type(ty, scope, &locals);
                    if !head_is_user_type(c, scope, &locals) && !argument && !narrowed {
                        out.push(format!("`deriving instance` of `{}`", head_text(c)));
                    }
                }
            }
            continue;
        }
        if kind == k("Lean.Parser.Command.classAbbrev") {
            // `declModifiers "class " "abbrev " declId bracketedBinder* (":" term)? ":="
            // withPosition(group(colGe term ","?)*)` (`Init/NotationExtra.lean:296-304`): the
            // macro elaborates `class C … extends D₁, …, Dₙ` (each `toDᵢ` an instance of `Dᵢ`)
            // and `attribute [instance] C.mk` (class `C`, the user's: harmless).
            let mut locals = binder_names(t.get_arg(4));
            locals.extend(scope.var_names.iter().cloned());
            for g in t.get_arg(7).get_args() {
                let parent = g.get_arg(0);
                if !parent.is_missing() && !conclusion_harmless(parent, scope, &locals) {
                    out.push(format!(
                        "the parent `{}` of a `class abbrev`",
                        head_text(parent)
                    ));
                }
            }
            continue;
        }
        stack.extend(t.get_args().iter());
    }
    // An `instance` or `default_instance` attribute that stands elsewhere: on a constant of any
    // type (step S4w, part B, entry S4w-43).
    let list = |parent: &Syntax, index: usize| {
        (index == 0 && parent.is_of_kind(&k("Lean.Parser.Command.declaration")))
            || (index == 2 && parent.is_of_kind(&k("Lean.Parser.Command.attribute")))
    };
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AttributesBelowNotAsked) {
        return out;
    }
    let elsewhere = super::attr_place::instances(stx, &list);
    if let Some((a, _)) = elsewhere
        .iter()
        .find(|(a, given)| !given && (is_instance_attr(a) || is_default_instance_attr(a)))
    {
        out.push(format!(
            "the `{}` attribute on a constant the command does not name",
            if is_instance_attr(a) {
                "instance"
            } else {
                "default_instance"
            }
        ));
    }
    out
}

/// One declaration: an `instance`, a declaration with the `instance` attribute, the parents
/// of a `class`, the `deriving` clause of a `def`.
fn declaration(stx: &Syntax, scope: &InstanceScope<'_>, out: &mut Vec<String>) {
    let d = stx.get_arg(1);
    let dk = d.get_kind();
    let attr = has_instance_attr(stx.get_arg(0));
    if has_default_instance_attr(stx.get_arg(0)) {
        out.push(format!(
            "the `default_instance` attribute on {}",
            crate::env::context::declared_names(stx)
                .first()
                .map(|n| format!("`{}`", n.name))
                .unwrap_or_else(|| "an instance".to_owned())
        ));
    }
    if dk == k("Lean.Parser.Command.instance") {
        let name = d
            .get_arg(3)
            .get_args()
            .first()
            .map(|id| format!("`{}`", head_text(id)))
            .unwrap_or_default();
        conclusion_of_sig(d.get_arg(4), scope, &format!("instance {name}"), out);
        return;
    }
    let is_class_structure = dk == k("Lean.Parser.Command.structure")
        && d.get_arg(0).is_of_kind(&k("Lean.Parser.Command.classTk"));
    if is_class_structure {
        // The parents of a class: `toParent` projections with the `instance` attribute.
        let mut locals = binder_names(d.get_arg(2));
        locals.extend(scope.var_names.iter().cloned());
        let mut stack = vec![d];
        while let Some(t) = stack.pop() {
            if t.is_of_kind(&k("Lean.Parser.Command.extends")) {
                for p in t.get_arg(1).get_args().iter().filter(|a| !a.is_atom()) {
                    let term = if p.is_of_kind(&k("Lean.Parser.Command.structParent")) {
                        p.get_arg(1)
                    } else {
                        p
                    };
                    if !conclusion_harmless(term, scope, &locals) {
                        out.push(format!("the parent `{}` of a class", head_text(term)));
                    }
                }
                continue;
            }
            stack.extend(t.get_args().iter());
        }
    }
    if dk == k("Lean.Parser.Command.definition") {
        // `optDefDeriving` (`Lean/Parser/Command.lean:220-224`): instances for the defined
        // constant; harmless only when the class has a user head.
        for c in derived_classes(d.get_arg(4).get_args().get(1).unwrap_or(&Syntax::Missing)) {
            if !head_is_user_type(&c, scope, &[]) {
                out.push(format!(
                    "a `deriving` clause of `def` with `{}`",
                    head_text(&c)
                ));
            }
        }
    }
    let derives_for_declared = dk == k("Lean.Parser.Command.structure")
        || dk == k("Lean.Parser.Command.inductive")
        || dk == k("Lean.Parser.Command.classInductive");
    // The `SizeOf` instance Lean makes for every inductive type, structure and class
    // (`Lean/Meta/SizeOf.lean:528`) when its environment contains `SizeOf` (`:496`): harmless
    // while the class table narrows `SizeOf` in the file (module doc; step S4q: a witness in
    // the file's exported closure); counted otherwise.
    let size_of_narrowed = scope.size_of_narrowed();
    if derives_for_declared && scope.size_of_in_env && !size_of_narrowed {
        out.push(format!(
            "the `SizeOf` instance Lean makes for {}",
            crate::env::context::declared_names(stx)
                .first()
                .map(|n| format!("`{}`", n.name))
                .unwrap_or_else(|| "a type".to_owned())
        ));
    }
    if derives_for_declared && !scope.argument_heads() {
        // `optDeriving` (`Lean/Parser/Command.lean:242-243`, at the end of `inductive`,
        // `classInductive` and `structure`): an instance of each class for the declared type,
        // a user type at an argument position only; harmless only when the class has a user
        // head (S4n's argument rule called every such clause harmless).
        let mut stack = vec![d];
        while let Some(t) = stack.pop() {
            if t.is_of_kind(&k("Lean.Parser.Command.optDeriving")) {
                let classes = t
                    .get_arg(0)
                    .get_args()
                    .get(1)
                    .cloned()
                    .unwrap_or(Syntax::Missing);
                for c in derived_classes(&classes) {
                    rpc_packet_instances(&c, scope, out);
                    // S4p: the instance is of `c` at the declared type, a user type.
                    if !head_is_user_type(&c, scope, &[]) && !scope.class_narrowed(&c, &[]) {
                        out.push(format!(
                            "a `deriving` clause of a type declaration with `{}`",
                            head_text(&c)
                        ));
                    }
                }
                continue;
            }
            stack.extend(t.get_args().iter());
        }
    }
    if attr {
        let label = format!(
            "the `instance` attribute on {}",
            crate::env::context::declared_names(stx)
                .first()
                .map(|n| format!("`{}`", n.name))
                .unwrap_or_else(|| "a declaration".to_owned())
        );
        match d.get_args().iter().find(|a| {
            a.is_of_kind(&k("Lean.Parser.Command.declSig"))
                || a.is_of_kind(&k("Lean.Parser.Command.optDeclSig"))
        }) {
            Some(sig) => conclusion_of_sig(sig, scope, &label, out),
            None => out.push(label),
        }
    }
}

/// The conclusion of a `declSig` / `optDeclSig` (binders, then `typeSpec`).
fn conclusion_of_sig(sig: &Syntax, scope: &InstanceScope<'_>, label: &str, out: &mut Vec<String>) {
    let mut locals = binder_names(sig.get_arg(0));
    locals.extend(scope.var_names.iter().cloned());
    let spec = sig.get_arg(1);
    let spec = if spec.is_of_kind(&k("Lean.Parser.Term.typeSpec")) {
        Some(spec)
    } else {
        spec.get_args()
            .iter()
            .find(|a| a.is_of_kind(&k("Lean.Parser.Term.typeSpec")))
    };
    let harmless = spec.is_some_and(|s| conclusion_harmless(s.get_arg(1), scope, &locals));
    if !harmless {
        let class = spec
            .map(|s| format!("of `{}`", head_text(conclusion(s.get_arg(1)))))
            .unwrap_or_else(|| "without a written type".to_owned());
        out.push(format!(
            "{label} {class} (its class is not shown declared outside the toolchain)"
        ));
    }
}

/// The conclusion of a type: premises (`→`, `∀`, dependent arrows) and parentheses skipped.
fn conclusion(ty: &Syntax) -> &Syntax {
    let mut t = ty;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.paren")) {
            t = t.get_arg(1);
        } else if t.is_of_kind(&k("Lean.Parser.Term.arrow"))
            || t.is_of_kind(&k("Lean.Parser.Term.depArrow"))
        {
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.forall")) {
            t = t.get_arg(4);
        } else {
            return t;
        }
    }
}

/// Whether the CLASS head of the conclusion of the type `ty` is a type declared outside the
/// toolchain (the module doc gives the argument). Premises (`→`, `∀`, dependent arrows) are
/// skipped, their binders become locals.
fn conclusion_harmless(ty: &Syntax, scope: &InstanceScope<'_>, locals: &[Name]) -> bool {
    let mut locals = locals.to_vec();
    let mut t = ty;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.paren")) {
            t = t.get_arg(1);
        } else if t.is_of_kind(&k("Lean.Parser.Term.arrow")) {
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.depArrow")) {
            locals.extend(binder_names(t.get_arg(0)));
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.forall")) {
            locals.extend(binder_names(t.get_arg(1)));
            t = t.get_arg(4);
        } else {
            break;
        }
    }
    if head_is_user_type(t, scope, &locals) {
        return true;
    }
    // S4p: a toolchain class the table narrows, applied to exactly one argument whose head is a
    // user type (only the top head: `Repr (List T)` stays foreign; under the planted fault any
    // argument of any toolchain class counts).
    if t.is_of_kind(&k("Lean.Parser.Term.app")) && scope.class_narrowed(t.get_arg(0), &locals) {
        let args: Vec<&Syntax> = t.get_arg(1).get_args().iter().collect();
        let user = |a: &Syntax| head_is_user_type(a, scope, &locals);
        if args.len() == 1 && args.iter().all(|a| user(a)) {
            return true;
        }
        if scope.class_table_ignored() && args.iter().any(|a| user(a)) {
            return true;
        }
    }
    if scope.argument_heads() && t.is_of_kind(&k("Lean.Parser.Term.app")) {
        return t
            .get_arg(1)
            .get_args()
            .iter()
            .any(|a| head_is_user_type(a, scope, &locals));
    }
    false
}

/// Whether the head constant of the term (an identifier, an application, `@c`, parentheses)
/// is a type declared outside the toolchain and not a local.
fn head_is_user_type(term: &Syntax, scope: &InstanceScope<'_>, locals: &[Name]) -> bool {
    head_ident(term, locals).is_some_and(|id| (scope.user_type)(id))
}

/// The global identifier at the head of a term (an identifier, an application, `@c`,
/// parentheses, a `derivingClass`); `None` for a local (compared without macro scopes, the wide
/// side) or another form.
fn head_ident<'s>(term: &'s Syntax, locals: &[Name]) -> Option<&'s Syntax> {
    let mut t = term;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.app")) {
            t = t.get_arg(0);
        } else if t.is_of_kind(&k("Lean.Parser.Term.paren"))
            || t.is_of_kind(&k("Lean.Parser.Term.explicit"))
            || t.is_of_kind(&k("Lean.Parser.Command.derivingClass"))
        {
            t = t.get_arg(1);
        } else {
            break;
        }
    }
    if !t.is_ident() {
        return None;
    }
    let id = t.get_id().erase_macro_scopes();
    let first = id.components().first().cloned();
    let local = locals
        .iter()
        .any(|l| l.components().len() == 1 && l.components().first() == first.as_ref());
    (!local).then_some(t)
}

/// **Step S4p, entry 2**: the first `attribute [class] c …` command in `stx` (the attribute
/// `Lean.Parser.Attr.class`, `Lean/Parser/Attr.lean:46`), described; `None`: none. `addClass`
/// (`Lean/Class.lean:167-178`) makes any inductive type or axiom a class, an imported one too.
pub(crate) fn class_attribute_by_hand(stx: &Syntax) -> Option<String> {
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k("Lean.Parser.Command.attribute")) {
            let adds = t.get_arg(2).get_args().iter().any(|a| {
                a.is_of_kind(&k("Lean.Parser.Term.attrInstance"))
                    && a.get_arg(1).is_of_kind(&k("Lean.Parser.Attr.class"))
            });
            if adds {
                return Some(format!(
                    "`attribute [class]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            continue;
        }
        stack.extend(t.get_args().iter());
    }
    None
}

/// The text of a term's head for a message.
fn head_text(term: &Syntax) -> String {
    let mut stack = vec![term];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            return t.get_id().to_string();
        }
        stack.extend(t.get_args().iter().rev());
    }
    "?".to_owned()
}

/// The atomic identifiers among the binders (every identifier of a binder group: names and
/// type parts alike, the wide side for a local).
fn binder_names(binders: &Syntax) -> Vec<Name> {
    let mut out = Vec::new();
    let mut stack = vec![binders];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            let id = t.get_id().erase_macro_scopes();
            if id.components().len() == 1 {
                out.push(id);
            }
            continue;
        }
        stack.extend(t.get_args().iter());
    }
    out
}

/// The identifiers of a node, as text.
fn idents(stx: &Syntax) -> Vec<String> {
    stx.get_args()
        .iter()
        .filter(|a| a.is_ident())
        .map(|a| format!("`{}`", a.get_id()))
        .collect()
}

/// The instances the `RpcEncodable` deriving handler makes besides its own
/// (`Lean/Server/Rpc/Deriving.lean:47-60` for a structure, `:100-115` for an inductive type):
/// a packet type, a structure or inductive type with a hygienic name (`RpcEncodablePacket` in
/// the handler's quotation), declared `deriving FromJson, ToJson`, so an instance of each at the
/// packet, a user type, and the `SizeOf` instance Lean makes for every type declaration
/// (`Lean/Meta/SizeOf.lean:528`) when the environment holds `SizeOf`. Each counts unless the
/// class table narrows its class (the rule of a type declaration's clause). Nothing for another
/// class, and nothing for the delta deriving (no handler runs there).
fn rpc_packet_instances(class: &Syntax, scope: &InstanceScope<'_>, out: &mut Vec<String>) {
    let rpc = head_ident(class, &[])
        .and_then(|id| (scope.toolchain_class)(id))
        .is_some_and(|c| c == k("Lean.Server.RpcEncodable"));
    if !rpc {
        return;
    }
    for c in ["Lean.FromJson", "Lean.ToJson"] {
        if !scope.name_narrowed(&k(c)) {
            out.push(format!(
                "the `{c}` instance of the packet type the `RpcEncodable` handler declares"
            ));
        }
    }
    if scope.size_of_in_env && !scope.size_of_narrowed() {
        out.push(
            "the `SizeOf` instance Lean makes for the packet type of the `RpcEncodable` handler"
                .to_owned(),
        );
    }
}

/// The classes of a `derivingClasses` list.
fn derived_classes(list: &Syntax) -> Vec<Syntax> {
    list.get_args()
        .iter()
        .filter(|a| !a.is_atom())
        .cloned()
        .collect()
}

/// Whether an `attrInstance` node is the `instance` attribute (`Lean.Parser.Attr.instance`).
fn is_instance_attr(attr_instance: &Syntax) -> bool {
    attr_instance
        .get_arg(1)
        .is_of_kind(&k("Lean.Parser.Attr.instance"))
}

/// Whether an `attrInstance` node is the `default_instance` attribute
/// (`Lean.Parser.Attr.default_instance`, `Lean/Parser/Attr.lean:48`).
fn is_default_instance_attr(attr_instance: &Syntax) -> bool {
    attr_instance
        .get_arg(1)
        .is_of_kind(&k("Lean.Parser.Attr.default_instance"))
}

/// Whether the declaration modifiers carry the `default_instance` attribute.
fn has_default_instance_attr(modifiers: &Syntax) -> bool {
    let mut stack = vec![modifiers];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_default_instance_attr(t) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}

/// Whether the declaration modifiers carry the `instance` attribute.
fn has_instance_attr(modifiers: &Syntax) -> bool {
    let mut stack = vec![modifiers];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_instance_attr(t) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}
