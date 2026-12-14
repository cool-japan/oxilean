//! **The plain elaboration context** (wave W11, step S4n; [`oxilean_syntax::frontend::plain`]),
//! checked against real Lean.
//!
//! A decision of the port that depends on what Lean's elaboration does (E1 a parser constant,
//! E2 what a syntax-defining command registers, E3 a template, entry 1 an "unknown parser"
//! answer) is certain only where the port shows the context is plain; else the gap
//! `ContextNotPlain` names the first condition not shown.
//!
//! The fixtures (`tests/fixtures/frontend/plain/`; `use/` and `src/` with Lean's output in
//! `lean/`, goldparse records of `gold-tools-v2` in `gold/` and `gold-src/`; generator
//! `handover/w11-s4n-work/gen.sh` of the corpus directory, `KIND=plain`), taken from the probes
//! of the narrow check of S4m (`handover/w11-s4m-check/probes/`) where one exists:
//! - `pl_class` (finding C1, `SvClass.lean`): `variable (i : AndThen Parser)` and `{j : …}`:
//!   Lean makes them local instances, `pExplCls (i : AndThen Parser) : Parser`, the `syntax`
//!   naming it fails; the gap at that `syntax` (channel I, then the consumer rule);
//! - `pl_syntax_inst` (C8, `SvSyntaxInst.lean`): under `variable [OfNat Nat 1024]` every
//!   `syntax` fails in Lean ("unexpected parser type"); the gap at the first (E2);
//! - `pl_macro` (C2, `SvMacro.lean`): `variable (mkIdent : Name → Ident)` and a `macro` whose
//!   antiquotation names `mkIdent`: Lean's `[macro]` attribute fails, no category `catV`; the
//!   gap at the `macro` (E3, channel N);
//! - `pl_undec` (C3, `UndecClasses.lean`): a `syntax` naming an own undecided constant
//!   (`opaque pOpq : Parser`): Lean registers it; the gap at that `syntax` (entry 1);
//! - `src/PlM.lean` + `pl_use` (C4, `SvM.lean` + `SvUse.lean`): the importer's `syntax`
//!   naming the imported doubted `pInstU`: Lean registers it; the gap there (entry 1 over the
//!   imported declaration set: no new summary field is needed);
//! - `pl_inst_syntax` (C5): an instance-implicit variable that `>>` uses, and a `syntax`
//!   naming the constant: Lean "unknown parser"; the gap at that `syntax`;
//! - `pl_by` (C5): a `by` block (in a `where` declaration) under variables of universe and
//!   variable-headed types: Lean keeps `pBy : Parser` and registers the `syntax`; the port's
//!   evaluator refuses the body (`where`, and `by` in a body: "parser term of kind
//!   byTactic") before the hidden-use branch of the predicate could decide: the gap at the
//!   definition. The hidden-use branch has therefore no input of its own and no planted fault
//!   (a fault no fixture can catch would prove nothing); it stays in the predicate for the
//!   definitions a later evaluator accepts;
//! - `pl_sorts`: variables whose types are universes, a variable-headed arrow and an arrow
//!   ending in `Prop`: no local instance, the definition does not name them: known, with
//!   Lean's trees (the narrowing the text shows);
//! - entry 3 (probes `handover/w11-s4n-work/probes/Rule3a.lean`, `Rule3b.lean`):
//!   `pl_rule_term` (a template rule on the toolchain kind of `>>`: Lean's later `pR` reads
//!   `ident "zz" ident`; the port enters no constant, the gap at the `syntax` naming it),
//!   `pl_rule_decl` (a rule on `declaration` reaches the definition `syntax` generates: Lean
//!   "maximum recursion depth", no syntax; the gap at the `syntax`, E2), `pl_deriv_cmd`
//!   (finding C7, `DerivHijack2.lean`: a rule on `mutual` rewrites what the `deriving` handler
//!   generates; the gap at `deriving instance`, E4), `pl_deriv_clause` (the same through a
//!   `deriving` clause of `inductive`), `pl_rule_tactic` (a rule on a toolchain tactic kind:
//!   Lean registers the later `syntax`; known, the categories `tactic` and `conv` do not
//!   count for E1 to E3).
//! - entry 4 (probes `handover/w11-s4n-work/probes/Inst4.lean`, `Coe4.lean`, `OfNat4.lean`,
//!   each with a control): `pl_inst_andthen` (an `AndThen Parser` instance of the file: Lean's
//!   later `pA` reads `ident "zz" ident`; the definition is in doubt, the gap at the `syntax`
//!   naming it), `pl_inst_coe` and `pl_inst_attr` (a `Coe String Parser` instance, by
//!   `instance` and by `attribute [instance]`: Lean's `"kw" >> ident` reads `kwq`),
//!   `pl_inst_ofnat` (an `OfNat Nat 1024` instance: the later plain `syntax` gets precedence 5
//!   in Lean; the gap at that `syntax`, E2), `src/PlI.lean` + `pl_inst_imp` (the instance of an
//!   import, through the summary's `foreign_instances`), `pl_inst_safe` (since step S4o:
//!   instances whose CLASS is a class of the file, and the `SizeOf` instances Lean makes for
//!   the file's types: known), `pl_inst_wide` (the wide side: since S4o the first foreign
//!   instance is the `deriving BEq, Repr` clause of the file's structure; Lean registers the
//!   later `syntax`, the port gaps it).
//! - step S4o (the class-head rule, finding N1 of the narrow check of S4n):
//!   `pl_inst_outparam` (the check's `OutParam.lean`: `instance : HAndThen Parser Parser T`,
//!   a user type at the out-parameter only; Lean's later `def pB1 : Parser := ident >> ident`
//!   is a type mismatch and the `syntax` naming it fails; with `Coe T Parser` beside it the
//!   parser `pB2` is the user's; the control `pC` before is known; the port enters no `pB1`,
//!   the gap at the `syntax` naming it), `pl_inst_tcuser` (`instance : Inhabited S`: an
//!   instance of a toolchain class at a user type, foreign; Lean registers, the wide side),
//!   `pl_inst_parent` (the parent `Monad m` of a class), `pl_inst_abbrev` (the parents of a
//!   `class abbrev`: the port does not expand the toolchain macro, `MacroNotExpanded` at the
//!   command), `pl_inst_default` (`@[default_instance]` on an `OfNat T n` instance:
//!   Lean gives a later `def nD := 65` the type `T`; foreign always). Planted
//!   `FrontendFault::ArgumentHeadsHarmless` (S4n's argument rule) is caught by
//!   `pl_inst_outparam`, `pl_inst_tcuser` and `pl_inst_wide`.
//! - step S4p (the class table, `data/core.classes.jsonl`; the argument in the crate-private
//!   module `frontend::instances`): `pl_inst_repr` (`instance : Repr S`) and `pl_inst_drepr`
//!   (`deriving Repr` on a structure, `deriving instance Repr for U` on an inductive type):
//!   harmless, known, every tree Lean's (`pl_inst_drepr` with the measured kind answer of the
//!   `deriving` command, `deriving_differences`, and since step S4s without it too: the
//!   command is decided by the rule of the text); the wide side, Lean registers and the port
//!   gaps:
//!   `pl_inst_coe2` (`Coe String S`: two parameters, both open), `pl_inst_ofnat2`
//!   (`OfNat S 5`: two parameters), `pl_inst_nested` (`Repr (List S)`: a user type below a
//!   toolchain type constructor); foreign with a different Lean answer: `pl_inst_abbrevtc`
//!   (`AndThen P` for `abbrev P := Parser`: Lean picks it for `>>`, `fooAB a zz b` parses).
//!   Planted `FrontendFault::ClassTableIgnored` (the narrowing without the table: a user head
//!   at any argument of any toolchain class) is caught by `pl_inst_outparam`, `pl_inst_tcuser`,
//!   `pl_inst_coe2`, `pl_inst_ofnat2`, for the `deriving` clause `pl_inst_wide`, and for
//!   `deriving instance C for T` `pl_inst_dbeq` (`deriving instance BEq for U`: `BEq` is not
//!   narrowed, the gap at the later `syntax`, with the measured kind answer and since step S4s
//!   without it; Lean registers it). Step S4s (entry 0): planted
//!   `FrontendFault::DerivingCountedUnknown` (the `deriving` command and clauses counted as
//!   unknown again) is caught by `pl_deriv_inst` and `pl_inst_drepr`.
//! - step S4p, entry 2 (channel I with the class table; probes
//!   `handover/w11-s4p-work/probes/entry2/SvTable.lean` and `SvLocal.lean`, the latter reading
//!   Lean's local instances): `pl_var_tc` (variables of `Nat`, `String`, `List Nat`,
//!   `TSyntax` of a quoted kind, `Lean.PrefixTree …` (a definition that is not reducible), `Nat → String`:
//!   no local instances, known, the definition a parser constant and a `syntax` in the section
//!   registered); `pl_var_cls` (`AndThen Parser`), `pl_var_outp` (`outParam (AndThen
//!   Parser)`: the reducible `outParam` unfolds), `pl_var_user` (a user `abbrev` of the class):
//!   Lean's `>>` uses the local instance, the `syntax` naming the definition fails, the gap;
//!   the wide side, Lean registers: `pl_var_inh` (`Inhabited Nat`, `Nat → AndThen Parser`:
//!   local instances `>>` does not use), `pl_var_attr` (`attribute [class] Nat` of the file:
//!   every toolchain head undecided after it). Planted `FrontendFault::VarHeadsNoClass` (every
//!   constant head no class) is caught by all five; `FrontendFault::SizeOfNarrowingDropped`
//!   (the `SizeOf` guard as if the table did not narrow `SizeOf`) by `pl_inst_repr` and
//!   `pl_inst_safe`.
//! - step S4q (finding C1 of the check of S4o and S4p: the narrowing decided over the toolchain
//!   instances of the file's import closure, `frontend::classes::exported_closure`):
//!   `pl_inst_closure` (a file that imports only `Init`, `instance : AndThen U`, then a
//!   `syntax`: no module of `closure(Init)` declares an instance of `AndThen`, so the instance
//!   is foreign, the gap at the `syntax`; Lean registers it: the wide side) and its positive
//!   control `pl_inst_clp` (the same after `import Lean.Parser`: known, every tree Lean's).
//!   Planted `FrontendFault::NarrowingClosureIgnored` (the whole table) is caught by
//!   `pl_inst_closure`.
//! - step S4q (finding C2: premise P0 names the definition's parameters of any type):
//!   `pl_lit_user` (the check's probe `LitUserParam`: a numeral and a string at a parameter
//!   of a user type `W`, Lean fails each definition and registers the same parser; `fW 0`
//!   after the narrowed `instance : Zero W`, Lean elaborates through `Zero.toOfNat0`; known,
//!   every tree Lean's; the probe's positive control `fW ⟨5⟩` moved last: the evaluator does not
//!   take an anonymous constructor at a data parameter, the gap there, the wide side) and
//!   `pl_lit_proj` (`checkPrec w.n`: a projection of a user-typed parameter reaches toolchain
//!   data; the evaluator refuses it, the gap at the first use of the function, the wide side).
//!   Step S4r moved both gaps: `pl_lit_user` to `def qW` (a numeral is not shown accepted at
//!   `W`), `pl_lit_proj` to `def fP` (a projection of a local is not decided).
//! - step S4r (every value position of the evaluator shown accepted by Lean's elaborator,
//!   `command::pdef::accept`): `pl_val_pu` (the route S4q measured: `checkPrec w` with
//!   `w : W`), `pl_val_bool` (`checkPrec b` with `b : Bool`), `pl_val_strnat` (`checkPrec
//!   "a"`), `pl_val_natstr` (`symbol 5`), `pl_val_fnstr` (`g 5` at a `String` parameter of a
//!   user function that passes it to `symbol`), `pl_val_fnnat` (`g "a"` at a `Nat` parameter
//!   passed to `checkPrec`); each with a positive control first that stays known; real Lean
//!   fails each mismatch and registers nothing for the syntax naming it; the port's gap at the
//!   definition. Planted `FrontendFault::ValueTypesUnchecked` (the type test skipped).
//!   Instance 2: `pl_val_err` (a definition with an error the evaluation can show, an unknown
//!   identifier at an unused parameter of a user type: Lean adds it with `sorry` and the
//!   parser attribute on it, a `syntax`, a later attributed definition and an `attribute`
//!   command register; the port's gap at the first such definition). Planted
//!   `FrontendFault::ElabErrorDeclKnown` (the state left known).
//! - instance 3 of step S4n: `pl_inst_attrp` (a `@[term_parser]` definition after an instance
//!   `Inhabited Nat` of the file: Lean registers `fooP`; the port's gap at the definition, E1,
//!   and under the opt-in the assumed state holds the registration: every tree is Lean's, the
//!   check `assumed_inert_differences`), `pl_var_attrp` (a `@[term_parser]` definition naming
//!   the section variable `p : Parser`: Lean refuses the parser type, the port's evaluation
//!   rejects the body; the gap at the definition, E1, the wide side).
//! - entry 5 (a) (probes `handover/w11-s4n-work/probes5/`): `pl_noncomp` (`noncomputable`:
//!   Lean's `syntax` naming it fails "(interpreter) unknown declaration"; the definition is in
//!   doubt, `WhatRuns`, then the consumer rule's gap at that `syntax`), `pl_implby`
//!   (`@[implemented_by]`: the same in Lean; step S4h's hatch of text evaluation, the gap
//!   `TextEvaluationDiffers` at that `syntax`), `pl_nc_scalar` (a `noncomputable` scalar read
//!   as a later parser's precedence: Lean "failed to compile"; the gap at that definition); `pl_partial` (`partial`, off the allow-list: Lean
//!   registers; the port's handler already refuses a `partial` parser definition, the gap
//!   `CommandNotImplemented` at it: the wide side); `pl_unsafe` (the allow-list's controls: a doc
//!   comment, `protected unsafe`, `@[inline, term_parser]`: known with Lean's trees).
//! - entry 5 (c) (`probes5/Ambig2.lean`): `pl_ambig` (a parser body names `p`, which resolves
//!   to `A.p : Parser` and `B.p : String`: Lean "Ambiguous term"; the port's evaluation is
//!   undecided unless exactly one candidate exists: the gap at the definition).
//! - entry 5 (b): `pl_option` (`linter.unusedVariables` and `maxRecDepth`, on the allow-list:
//!   the `syntax` after them known; `backward.synthInstance.canonInstances`, off the list: the
//!   gap at the next `syntax`, E2, Lean registers it: the wide side), `pl_hyg`
//!   (`probes5/Hyg.lean`: `set_option hygiene false in macro …` whose expansion is a `syntax`;
//!   Lean registers `termFooH`; the driver does not expand a template defined without hygiene:
//!   the gap `MacroNotExpanded` at its use).
//! - entry 4, erasure (`handover/w11-s4n-work/probes6/Erase.lean` with its control
//!   `EraseCtl.lean`): `pl_inst_erase` (`attribute [-instance] Lean.Parser.instAndThenParser`:
//!   Lean's later `ident >> ident` fails to synthesize `HAndThen Parser Parser`; the
//!   definition is in doubt, the gap at the `syntax` naming it).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGap};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/plain")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The port's expected status of a fixture.
#[derive(Clone, Copy)]
enum Expected {
    /// Every state known.
    Known,
    /// The first gap at the command whose source starts with the text, its cause naming every
    /// word.
    GapAt(&'static str, &'static [&'static str]),
}

const NOT_PLAIN: &str = "ContextNotPlain";

/// The modules, in import order: (path below `src/`, module name, expected status).
const MODULES: &[(&str, &str, Expected)] = &[
    ("PlM", "PlM", Expected::Known),
    ("PlI", "PlI", Expected::Known),
    // Step S4t: the generating command of the two-module case (`deriving Repr`).
    ("PlGenM", "PlGenM", Expected::Known),
];

/// The files of `use/`.
const FILES: &[(&str, Expected)] = &[
    (
        "pl_class",
        Expected::GapAt(
            "syntax \"fooExplCls \"",
            &[NOT_PLAIN, "UndecidedParserName", "pExplCls"],
        ),
    ),
    (
        "pl_syntax_inst",
        Expected::GapAt("syntax \"fooO\"", &[NOT_PLAIN, "LocalInstance", "E2"]),
    ),
    (
        "pl_macro",
        Expected::GapAt(
            "macro \"mkcatV\"",
            &[NOT_PLAIN, "VariableNamed", "mkIdent", "E3"],
        ),
    ),
    (
        "pl_undec",
        Expected::GapAt(
            "syntax \"fooOpq \"",
            &[NOT_PLAIN, "UndecidedParserName", "pOpq"],
        ),
    ),
    (
        "pl_use",
        Expected::GapAt(
            "syntax \"fooU \"",
            &[NOT_PLAIN, "UndecidedParserName", "pInstU"],
        ),
    ),
    (
        "pl_inst_syntax",
        Expected::GapAt(
            "syntax \"fooInst2 \"",
            &[NOT_PLAIN, "UndecidedParserName", "pInst2"],
        ),
    ),
    // The evaluator refuses a parser body with `where` (or `by`) itself: the gap at the
    // definition. No input was found where the hidden-use branch decides (see the module doc).
    (
        "pl_by",
        Expected::GapAt("def pBy", &["CommandNotImplemented", "where"]),
    ),
    ("pl_sorts", Expected::Known),
    // Entry 3: rules from outside the toolchain on toolchain kinds.
    (
        "pl_rule_term",
        Expected::GapAt(
            "syntax \"fooR \"",
            &[NOT_PLAIN, "UndecidedParserName", "pR"],
        ),
    ),
    (
        "pl_rule_decl",
        Expected::GapAt("syntax \"fooD\"", &[NOT_PLAIN, "ForeignRule", "E2"]),
    ),
    (
        "pl_deriv_cmd",
        Expected::GapAt("deriving instance", &[NOT_PLAIN, "ForeignRule", "E4"]),
    ),
    (
        "pl_deriv_clause",
        Expected::GapAt("inductive Foo", &[NOT_PLAIN, "ForeignRule", "E4"]),
    ),
    ("pl_rule_tactic", Expected::Known),
    // Entry 4: instances from outside the toolchain.
    // The definition after the instance is in doubt (E1: no constant), so the `syntax` naming
    // it is the consumer rule's gap; `pl_inst_ofnat`'s `syntax` is E2 itself.
    (
        "pl_inst_andthen",
        Expected::GapAt(
            "syntax \"fooA \"",
            &[NOT_PLAIN, "UndecidedParserName", "pA"],
        ),
    ),
    (
        "pl_inst_coe",
        Expected::GapAt(
            "syntax \"fooB \"",
            &[NOT_PLAIN, "UndecidedParserName", "pB"],
        ),
    ),
    (
        "pl_inst_ofnat",
        Expected::GapAt(
            "syntax \"fooC\"",
            &[NOT_PLAIN, "ForeignInstance", "myOfNat", "E2"],
        ),
    ),
    (
        "pl_inst_attr",
        Expected::GapAt(
            "syntax \"fooB2 \"",
            &[NOT_PLAIN, "UndecidedParserName", "pB2"],
        ),
    ),
    ("pl_inst_safe", Expected::Known),
    // The wide side: since step S4o the `deriving BEq, Repr` clause of the file's structure is
    // the first foreign instance (instances of toolchain classes at the declared type); Lean
    // registers the later `syntax`. (S4n: the parent `Monad m`; that form is `pl_inst_parent`.)
    (
        "pl_inst_wide",
        Expected::GapAt(
            "syntax \"fooW\"",
            &[
                NOT_PLAIN,
                "ForeignInstance",
                "deriving` clause of a type",
                "BEq",
            ],
        ),
    ),
    // Step S4o, the class-head rule. A user type at the out-parameter of `HAndThen`: the
    // definition after the instance is in doubt (E1), so the `syntax` naming it is the
    // consumer rule's gap; the control before the instance is known.
    (
        "pl_inst_outparam",
        Expected::GapAt(
            "syntax \"fooB1 \"",
            &[NOT_PLAIN, "UndecidedParserName", "pB1"],
        ),
    ),
    (
        "pl_inst_tcuser",
        Expected::GapAt(
            "syntax \"fooT\"",
            &[NOT_PLAIN, "ForeignInstance", "Inhabited", "E2"],
        ),
    ),
    (
        "pl_inst_parent",
        Expected::GapAt(
            "syntax \"fooW\"",
            &[
                NOT_PLAIN,
                "ForeignInstance",
                "parent `Monad` of a class",
                "E2",
            ],
        ),
    ),
    (
        "pl_inst_abbrev",
        // The port does not expand the toolchain macro `classAbbrev` (an earlier gap at the
        // command itself; the parents are read by `frontend::instances` for the day it does).
        Expected::GapAt("class abbrev", &["MacroNotExpanded", "classAbbrev"]),
    ),
    (
        "pl_inst_default",
        Expected::GapAt(
            "syntax \"fooD\"",
            &[NOT_PLAIN, "ForeignInstance", "default_instance", "E2"],
        ),
    ),
    // Step S4p, the class table: an instance of a narrowed toolchain class (`Repr`) at a user
    // type, a `deriving Repr` clause and `deriving instance Repr for U` (and the `SizeOf`
    // instances Lean makes for both types) are harmless: known, every tree Lean's.
    ("pl_inst_repr", Expected::Known),
    // Since step S4s (entry 0) the `deriving instance` command is decided by the rule of the
    // text, with or without the measured kind answer: known, every tree Lean's (until S4r the
    // gap `ElabCommandEffectUnknown` at `deriving instance` without the answer).
    ("pl_inst_drepr", Expected::Known),
    // The same command form with a class the table does not narrow (`BEq`): the foreign
    // instance is the gap at the later `syntax` (the wide side: Lean registers it); until S4r
    // without the kind answer the gap `ElabCommandEffectUnknown` at `deriving instance`.
    (
        "pl_inst_dbeq",
        Expected::GapAt(
            "syntax \"fooDB\"",
            &[NOT_PLAIN, "ForeignInstance", "BEq", "E2"],
        ),
    ),
    // The wide side of the narrowing: classes with two parameters (`Coe`, `OfNat`) and a user
    // type below a toolchain type constructor (`Repr (List S)`); Lean registers the syntax.
    (
        "pl_inst_coe2",
        Expected::GapAt(
            "syntax \"fooC2\"",
            &[NOT_PLAIN, "ForeignInstance", "Coe", "E2"],
        ),
    ),
    (
        "pl_inst_ofnat2",
        Expected::GapAt(
            "syntax \"fooO2\"",
            &[NOT_PLAIN, "ForeignInstance", "OfNat", "E2"],
        ),
    ),
    (
        "pl_inst_nested",
        Expected::GapAt(
            "syntax \"fooN2\"",
            &[NOT_PLAIN, "ForeignInstance", "Repr", "E2"],
        ),
    ),
    // Foreign: `AndThen` is narrowed, but `P` is an `abbrev` of a toolchain type; real Lean
    // picks the instance for `>>` (`fooAB a zz b` parses, `fooAB a b` fails): the definition
    // is in doubt, the `syntax` naming it the consumer rule's gap.
    (
        "pl_inst_abbrevtc",
        Expected::GapAt(
            "syntax \"fooAB \"",
            &[NOT_PLAIN, "UndecidedParserName", "pB"],
        ),
    ),
    // Step S4q (finding C1): the narrowing in the file's import closure. `AndThen` has no
    // toolchain instance in `closure(Init)`: the instance stays foreign (the wide side; Lean
    // registers the syntax); with `import Lean.Parser` it is harmless and the file known.
    (
        "pl_inst_closure",
        Expected::GapAt(
            "syntax \"zzcl\"",
            &[NOT_PLAIN, "ForeignInstance", "AndThen", "E2"],
        ),
    ),
    ("pl_inst_clp", Expected::Known),
    // Step S4q (finding C2): literals at a parameter of a user type of a user parser function
    // (`fW 5`, `fW "abc"`: Lean fails and registers the same parser; `fW 0` after the narrowed
    // `instance : Zero W`: Lean elaborates through `Zero.toOfNat0`): the parser does not depend
    // on the argument, known, every tree Lean's up to the probe's positive control `fW ⟨5⟩`,
    // whose anonymous constructor the evaluator does not take at a data parameter (the gap,
    // Lean registers: the wide side).
    //
    // Step S4r: the numeral at the `W`-typed parameter is not shown accepted (Lean: `OfNat W
    // 5` fails; it registers only because the compiler drops the unused argument with its
    // `sorry`, which the port does not model): the gap moves from `def qW2` to `def qW`, the
    // wide side.
    (
        "pl_lit_user",
        Expected::GapAt(
            "def qW :",
            &["CommandNotImplemented", "a numeral", "position of type `W`"],
        ),
    ),
    // A value of a user type that reaches toolchain data through a projection (`checkPrec
    // w.n`): the evaluator has no projection of a parameter, so `fP` is no parser function
    // with a known signature and its first use is the gap (Lean registers: the wide side).
    //
    // Step S4r: `w.n` with `w` a parameter is a projection of the local, not an unknown
    // identifier (a claimed rejection the port no longer makes): the gap moves from `def qP1`
    // to `def fP`, the wide side.
    (
        "pl_lit_proj",
        Expected::GapAt(
            "def fP",
            &["CommandNotImplemented", "projection of the local 'w'"],
        ),
    ),
    // Step S4r (the route S4q measured; README's open route): every value position of the
    // evaluator shown accepted by Lean's elaborator, else a gap at the definition. Each file
    // starts with a positive control that stays known (a `Nat` at `checkPrec`, a `String` at
    // `symbol`), then one mismatch, where real Lean fails the definition and the syntax
    // naming it registers nothing ("cannot evaluate code because ... uses 'sorry'").
    (
        "pl_val_pu",
        Expected::GapAt(
            "def h ",
            &[
                "CommandNotImplemented",
                "the parameter 'w'",
                "position of type `Nat`",
            ],
        ),
    ),
    (
        "pl_val_bool",
        Expected::GapAt(
            "def hb ",
            &[
                "CommandNotImplemented",
                "the parameter 'b' of type `Bool`",
                "position of type `Nat`",
            ],
        ),
    ),
    (
        "pl_val_strnat",
        Expected::GapAt(
            "def qs ",
            &[
                "CommandNotImplemented",
                "a string literal",
                "position of type `Nat`",
            ],
        ),
    ),
    (
        "pl_val_natstr",
        Expected::GapAt(
            "def qn ",
            &[
                "CommandNotImplemented",
                "a numeral",
                "position of type `String`",
            ],
        ),
    ),
    (
        "pl_val_fnstr",
        Expected::GapAt(
            "def q5 ",
            &[
                "CommandNotImplemented",
                "a numeral",
                "position of type `String`",
            ],
        ),
    ),
    (
        "pl_val_fnnat",
        Expected::GapAt(
            "def qs ",
            &[
                "CommandNotImplemented",
                "a string literal",
                "position of type `Nat`",
            ],
        ),
    ),
    // Step S4r, instance 2: a definition with an elaboration error the port can show (an
    // unknown identifier at an unused parameter of a user type): Lean adds it with `sorry`, its
    // compiler drops the `sorry` and the parser attribute, the `syntax`, the later attributed
    // definition and the `attribute` command all register; the port's gap at the first such
    // definition (before: known, `zzqa x` parsed without Lean's parser). The positive control
    // `qOk` stays known.
    (
        "pl_val_err",
        Expected::GapAt(
            "@[term_parser] def qA",
            &["CommandNotImplemented", "evaluation rejects", "step S4r"],
        ),
    ),
    // Step S4p, entry 2 (channel I with the class table): toolchain heads that are no class
    // (an inductive type, a structure, a definition that is not reducible): known, the
    // definition a parser constant and the `syntax` in the section registered.
    ("pl_var_tc", Expected::Known),
    // A toolchain class, `outParam` around one, a user `abbrev` of one: Lean makes the
    // variable a local instance that `>>` uses (the later `syntax` fails); the definition is
    // in doubt, the `syntax` naming it the consumer rule's gap.
    (
        "pl_var_cls",
        Expected::GapAt(
            "syntax \"fooVarCls \"",
            &[NOT_PLAIN, "UndecidedParserName", "pVarCls"],
        ),
    ),
    (
        "pl_var_outp",
        Expected::GapAt(
            "syntax \"fooVarOutp \"",
            &[NOT_PLAIN, "UndecidedParserName", "pVarOutp"],
        ),
    ),
    (
        "pl_var_user",
        Expected::GapAt(
            "syntax \"fooVarUser \"",
            &[NOT_PLAIN, "UndecidedParserName", "pVarUser"],
        ),
    ),
    // The wide side: local instances `>>` does not use (`Inhabited Nat`, a function type
    // ending in `AndThen Parser`), and every head after `attribute [class]` of the file (here
    // on `Nat` itself); Lean registers the `syntax`.
    (
        "pl_var_inh",
        Expected::GapAt(
            "syntax \"fooVarInh \"",
            &[NOT_PLAIN, "UndecidedParserName", "pVarInh"],
        ),
    ),
    (
        "pl_var_attr",
        Expected::GapAt(
            "syntax \"fooVarAttr \"",
            &[NOT_PLAIN, "UndecidedParserName", "pVarAttr"],
        ),
    ),
    (
        "pl_inst_imp",
        Expected::GapAt(
            "syntax \"fooI \"",
            &[NOT_PLAIN, "UndecidedParserName", "pI"],
        ),
    ),
    // Instance 3: a definition in doubt that registers a parser (`@[term_parser]`): the gap at
    // the definition (E1); `pl_var_attrp`: the port's evaluation rejects the definition in
    // doubt and it carries a parser attribute (the wide side: Lean refuses the parser type).
    (
        "pl_inst_attrp",
        Expected::GapAt(
            "@[term_parser] def fooP",
            &[NOT_PLAIN, "ForeignInstance", "myInhabitedNat", "E1"],
        ),
    ),
    (
        "pl_var_attrp",
        Expected::GapAt("@[term_parser] def fooV", &[NOT_PLAIN, "E1"]),
    ),
    // Entry 5 (a): a modifier or attribute off the allow-list keeps the definition in doubt
    // (no constant); the `syntax` naming it is the consumer rule's gap. `pl_partial` is the
    // wide side (Lean registers; the handler refuses `partial` before the predicate).
    (
        "pl_noncomp",
        Expected::GapAt(
            "syntax \"fooN \"",
            &[NOT_PLAIN, "UndecidedParserName", "pNc"],
        ),
    ),
    // `implemented_by` is step S4h's hatch of text evaluation: the gap at the consumer.
    (
        "pl_implby",
        Expected::GapAt(
            "syntax \"fooM \"",
            &["TextEvaluationDiffers", "pImpl", "ImplementedBy"],
        ),
    ),
    (
        "pl_partial",
        Expected::GapAt("partial def pP", &["CommandNotImplemented", "partial"]),
    ),
    ("pl_unsafe", Expected::Known),
    // A `noncomputable` scalar that a later parser definition reads: the scalar is in doubt
    // (not entered), the parser definition is undecided (Lean: "failed to compile").
    (
        "pl_nc_scalar",
        Expected::GapAt("def p", &["CommandNotImplemented", "data identifier 'n'"]),
    ),
    // Entry 5 (c): a name of the parser body resolves to a parser and to a `String` (Lean:
    // "Ambiguous term"); the gap at the definition.
    (
        "pl_ambig",
        Expected::GapAt("def q", &["CommandNotImplemented", "several globals"]),
    ),
    // Entry 5 (b): an allow-listed option (known) and one off the list before a `syntax`
    // (the gap there, E2; Lean registers: the wide side); `hygiene false` before a template
    // whose expansion declares a syntax (Lean registers `termFooH`; the driver does not
    // expand a template defined under `hygiene false`, the gap at its use: the wide side).
    (
        "pl_option",
        Expected::GapAt(
            "syntax \"fooOpt\"",
            &[
                NOT_PLAIN,
                "OptionSet",
                "backward.synthInstance.canonInstances",
                "E2",
            ],
        ),
    ),
    // Step S4o, entry 2 (finding N2): a limit is allowed only at a value not below Lean's
    // default (heartbeats: or 0). Before a parser definition the definition is in doubt (E1,
    // `OptionSet`: no constant entered), so the `syntax` naming it is the consumer rule's gap.
    (
        "pl_lim_def",
        Expected::GapAt(
            "syntax \"foo1 \"",
            &[NOT_PLAIN, "UndecidedParserName", "p1"],
        ),
    ),
    (
        "pl_lim_hb",
        Expected::GapAt(
            "syntax \"foo3 \"",
            &[NOT_PLAIN, "UndecidedParserName", "p3"],
        ),
    ),
    (
        "pl_lim_syntax",
        Expected::GapAt(
            "set_option maxHeartbeats 1 in",
            &[NOT_PLAIN, "OptionSet", "maxHeartbeats", "E2"],
        ),
    ),
    (
        "pl_lim_cat",
        Expected::GapAt(
            "set_option maxRecDepth 4 in",
            &[NOT_PLAIN, "OptionSet", "maxRecDepth", "E2"],
        ),
    ),
    (
        "pl_lim_global",
        Expected::GapAt(
            "syntax \"foo1 \"",
            &[NOT_PLAIN, "UndecidedParserName", "p1"],
        ),
    ),
    // The wide side: Lean registers `foo1` at `maxUniverseOffset 0`.
    (
        "pl_lim_univ",
        Expected::GapAt(
            "set_option maxUniverseOffset 0 in\nsyntax",
            &[NOT_PLAIN, "UndecidedParserName", "p1"],
        ),
    ),
    ("pl_lim_zero", Expected::Known),
    // Step S4r: `pA 5` at a parameter whose type `α` is unbound (no type the port can print):
    // the numeral is not shown accepted; Lean declares `pA` and `qA` with `sorry` and still
    // registers (the argument is dropped with its `sorry`): known before S4r, now the gap at
    // `def qA`, the wide side.
    (
        "pl_autoimp",
        Expected::GapAt(
            "def qA ",
            &["CommandNotImplemented", "a numeral", "position of type ``"],
        ),
    ),
    // The raised side: a chain of 600 command macros under `maxRecDepth 4000`; Lean expands it
    // and registers `fooZ` (at the default depth it fails: `w11-s4o-work/probes/DepthCtl.lean`);
    // the port stops at its own bound (`MAX_EXPANSION_DEPTH` 512) with a named gap.
    (
        "pl_depth_raised",
        Expected::GapAt("c0", &["MacroNotExpanded"]),
    ),
    (
        "pl_hyg",
        Expected::GapAt("mkS", &["MacroNotExpanded", "commandMkS"]),
    ),
    // Entry 4, instance 3: `attribute [-instance]` of the toolchain's `AndThen Parser` instance
    // (Lean: the later `ident >> ident` fails to synthesize); the definition is in doubt, the
    // gap at the `syntax` naming it.
    (
        "pl_inst_erase",
        Expected::GapAt(
            "syntax \"fooE \"",
            &[NOT_PLAIN, "UndecidedParserName", "pE"],
        ),
    ),
    // Instance 4 of step S4n: E4 after conditions that change only what a definition
    // elaborates to. Since step S4s (entry 0) the `deriving` command is decided by the rule of
    // the text without the measured kind answer too: known, every tree Lean's (until S4r the
    // gap `ElabCommandEffectUnknown` at `deriving instance`).
    ("pl_deriv_inst", Expected::Known),
    // Instance 4: `set_option Elab.async false` is on the option allow-list (real Lean registers
    // every syntax at the same commands with `true`, `false` and without the option).
    ("pl_async", Expected::Known),
    // Step S4s, entry D1: `maxSynthPendingDepth` is a limit allowed at a value not below Lean's
    // default 1 (`frontend::plain::option_off_list`). Mathlib's value 3 before plain parser
    // definitions, a `syntax`, a `notation` and a `macro`: known, every tree Lean's.
    ("pl_msd_plain", Expected::Known),
    // A `notation` and a `macro_rules` whose right side needs `T 0` (three nested pending
    // instance problems: Lean fails at 1, finds it at 3): only the elaboration at the use
    // depends on the value, the registration does not.
    ("pl_msd_notation3", Expected::Known),
    // Below the default: the gap at the first decision that elaborates (E1).
    (
        "pl_msd_zero",
        Expected::GapAt(
            "@[term_parser] def pZ",
            &[NOT_PLAIN, "OptionSet", "maxSynthPendingDepth", "E1"],
        ),
    ),
    // Where the value decides a registration in Lean (an instance argument of a user parser
    // function that needs `T 0`: Lean registers `pT` at 3 and not at 1), the port names the gap
    // at both values, at the parser function with the instance binder (the command macros of
    // [`MSD_TWO_RUNS`] likewise).
    (
        "pl_msd_pdef1",
        Expected::GapAt(
            "def fT ",
            &[
                "CommandNotImplemented",
                "an instance binder on a parser-typed definition",
            ],
        ),
    ),
    (
        "pl_msd_pdef3",
        Expected::GapAt(
            "def fT ",
            &[
                "CommandNotImplemented",
                "an instance binder on a parser-typed definition",
            ],
        ),
    ),
    // Step S4t (group R3, `env::generated`): a conclusion from the absence of a name or a
    // namespace Lean may have generated is the named gap `GeneratedNameInDoubt`. Lean refuses
    // each `syntax (name := …)` below ('has already been declared', no token) and accepts
    // `open instReprS N` (finding A-F1 / A-F2 of the check of S4s, probes P1Names, P2Forms,
    // P3Import).
    (
        "pl_gen_clause",
        Expected::GapAt(
            "syntax (name := instReprS)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    (
        "pl_gen_cmd",
        Expected::GapAt(
            "syntax (name := instReprS)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    (
        "pl_gen_anon",
        Expected::GapAt(
            "syntax (name := instReprW)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprW"],
        ),
    ),
    // The delta deriving and `DecidableEq` (no class of the table's narrowing) are foreign
    // instances: the earlier gap at E2 (the S4s review's observation).
    (
        "pl_gen_delta",
        Expected::GapAt(
            "syntax (name := instReprD)",
            &[NOT_PLAIN, "ForeignInstance", "E2"],
        ),
    ),
    (
        "pl_gen_enum",
        Expected::GapAt(
            "syntax (name := E.ofNat)",
            &[NOT_PLAIN, "ForeignInstance", "E2"],
        ),
    ),
    (
        "pl_gen_open",
        Expected::GapAt(
            "open instReprS N",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    // The control: nothing of the file can have made `NoSuchNs`; Lean drops the whole `open`
    // as the port does, and the free `syntax (name := freeCtl)` registers.
    ("pl_gen_open_ctl", Expected::Known),
    (
        "pl_gen_import",
        Expected::GapAt(
            "syntax (name := instReprS)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    // Finding B1 of the S4b review: the antiquotation term `instMkNat.f` of the `macro` (the
    // generated instance's projection; Lean expands `mk_tok foo` and registers `zzz`; the port
    // without the check reads it as unknown and leaves `zzz` an identifier in a known state).
    (
        "pl_gen_b1",
        Expected::GapAt(
            "macro \"mk_tok\"",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instMkNat.f"],
        ),
    ),
    // B1's `where` variant (S4b's probe `p1_where_decl.lean`): the port enters the auxiliary
    // `helper.go`, so the identifier resolves; the macro's right side calls user code (Lean
    // expands `mk_tok foo` and registers `zzz`): user code in force at the `macro`, a gap.
    (
        "pl_gen_b1where",
        Expected::GapAt("macro \"mk_tok\"", &["UserCodeInForce"]),
    ),
    (
        "pl_gen_b9",
        Expected::GapAt(
            "syntax (name := zzk)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    (
        "pl_gen_twomod",
        Expected::GapAt(
            "syntax (name := instReprS)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instReprS"],
        ),
    ),
    // Rule (a)'s narrowing: an uppercase component right below a constant that no written
    // `where` / `let rec` / parent name gives is free (`syntax (name := S.Free)` registers,
    // `open Other N` is dropped whole, as Lean does: known until the written `where` name
    // `S.f.Go`, which Lean declared and refuses); a named parent `S.Hp`; a `let rec` `g.Loop`.
    (
        "pl_gen_free",
        Expected::GapAt(
            "syntax (name := S.f.Go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.f.Go"],
        ),
    ),
    (
        "pl_gen_parent",
        Expected::GapAt(
            "syntax (name := S.Hp)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.Hp"],
        ),
    ),
    (
        "pl_gen_letrec",
        Expected::GapAt(
            "syntax (name := g.Loop)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "g.Loop"],
        ),
    ),
    // An inherited field (`checkIfShadowingStructureField`, flattened fields): Lean refuses
    // `S.X` with no constant `S.X`; the control `Q.Free` below a structure without parents
    // registers (known until there).
    (
        "pl_gen_inherit",
        Expected::GapAt(
            "syntax (name := S.X)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.X"],
        ),
    ),
];

/// Step S4s, entry D1: the command macros whose antiquotation term needs `T 0` (three nested
/// pending instance problems): Lean registers `zzm7` at `maxSynthPendingDepth 3` and nothing
/// at 1 (the macro fails to elaborate). The port: the `macro` is a rule with code (rule E,
/// `UserCodeInForce`) in the plain run; under the opt-in Assumed it is passed over and the use
/// `zzmk` is the real gap `MacroNotExpanded` (`T.val 0` is outside the closed set the port
/// evaluates). (file, plain run, opt-in Assumed.)
const MSD_TWO_RUNS: &[(&str, Expected, Expected)] = &[
    (
        "pl_msd_macro1",
        Expected::GapAt("macro \"zzmk\"", &["UserCodeInForce"]),
        Expected::GapAt("zzmk\n", &["MacroNotExpanded", "commandZzmk"]),
    ),
    (
        "pl_msd_macro3",
        Expected::GapAt("macro \"zzmk\"", &["UserCodeInForce"]),
        Expected::GapAt("zzmk\n", &["MacroNotExpanded", "commandZzmk"]),
    ),
];

/// **Step S4s, entry D1**: the [`MSD_TWO_RUNS`] files in the plain run and under the opt-in,
/// each status as expected, every tree Lean's up to the gap.
#[test]
fn synth_pending_depth_follows_lean() {
    for assume in [false, true] {
        let frontend = Frontend::new(layered(Vec::new())).assume_user_code(assume);
        let mut out = Vec::new();
        for &(id, plain, assumed) in MSD_TWO_RUNS {
            let text = read(&dir().join("use").join(format!("{id}.lean")));
            let mut config = FileConfig::plain(&format!("{id}.lean"));
            config.main_module = Name::mk_simple(id);
            let run = frontend.parse_file(&text, &config);
            let exp = if assume { assumed } else { plain };
            let upto = check_status(id, &run, &text, exp, &mut out);
            compare_trees(
                id,
                &run,
                &dir().join("gold").join(format!("{id}.jsonl")),
                upto,
                &mut out,
            );
        }
        assert!(
            out.is_empty(),
            "assume={assume}: differences:\n{}",
            out.join("\n")
        );
    }
}

/// The measured kind answer for the toolchain's `deriving` command (as the corpus driver's
/// command-kind list gives it).
fn deriving_answered(frontend: Frontend) -> Frontend {
    let kinds: std::collections::HashSet<Name> = [Name::dotted("Lean.Parser.Command.deriving")]
        .into_iter()
        .collect();
    frontend.with_measured_no_effect(Arc::new(kinds))
}

/// The files run with the measured kind answer: (file, expected status in the plain run,
/// expected status under the opt-in Assumed). `pl_deriv_inst`: an instance from outside the
/// toolchain and an option off the list come before the `deriving` command and clauses; the
/// toolchain's handlers generate declarations only. `pl_inst_drepr` (step S4p): the `Repr`
/// instances of a `deriving` clause and of `deriving instance Repr for U` at the file's types
/// are harmless by the class table. `pl_inst_dbeq` (step S4p, the catcher of the `deriving
/// instance C for T` narrowing): `BEq` is not narrowed (its one position is top-open), so the
/// instance stays foreign, the wide side (real Lean registers the syntax); under the opt-in the
/// row is assumed, its tree Lean's. Since step S4s the answer changes nothing for these files
/// (the `deriving` command is decided by the rule of the text): the same expectations as the
/// plain list, kept as the check that the answer adds nothing.
const DERIVING_ANSWERED: &[(&str, Expected, Expected)] = &[
    ("pl_deriv_inst", Expected::Known, Expected::Known),
    ("pl_inst_drepr", Expected::Known, Expected::Known),
    (
        "pl_inst_dbeq",
        Expected::GapAt(
            "syntax \"fooDB\"",
            &[NOT_PLAIN, "ForeignInstance", "BEq", "E2"],
        ),
        Expected::GapAt(
            "syntax \"fooDB\"",
            &["UserCodeAssumed", "ForeignInstance", "BEq"],
        ),
    ),
];

/// The differences of the [`DERIVING_ANSWERED`] files with the measured kind answer (`assume`:
/// the frontend runs under the opt-in Assumed): each status as expected, every tree Lean's up to
/// the gap.
fn deriving_differences(frontend: &Frontend, assume: bool) -> Vec<String> {
    let mut out = Vec::new();
    for &(id, plain, assumed) in DERIVING_ANSWERED {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        let exp = if assume { assumed } else { plain };
        let upto = check_status(id, &run, &text, exp, &mut out);
        compare_trees(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            upto,
            &mut out,
        );
    }
    out
}

/// **E4 takes only the conditions that change which commands Lean elaborates** (instance 4):
/// with the measured kind answer, `deriving` after a foreign instance and an option off the
/// list is known, in the plain run and under the opt-in (and `pl_inst_dbeq` keeps its foreign
/// instance, step S4p).
#[test]
fn deriving_is_plain_after_definition_conditions() {
    for assume in [false, true] {
        let frontend =
            deriving_answered(Frontend::new(layered(Vec::new())).assume_user_code(assume));
        let d = deriving_differences(&frontend, assume);
        assert!(
            d.is_empty(),
            "assume={assume}: differences:\n{}",
            d.join("\n")
        );
    }
}

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

fn gap_of(run: &FileOutput) -> Option<StateGap> {
    run.commands
        .last()
        .map_or(&run.header.after, |c| &c.after)
        .unknown
        .clone()
}

fn index_of(run: &FileOutput, text: &str, prefix: &str) -> Option<usize> {
    run.commands.iter().position(|c| {
        c.range.is_some_and(|(start, _)| {
            text.get(run.clamped_byte_offset(start)..)
                .is_some_and(|t| t.starts_with(prefix))
        })
    })
}

/// The status of one run against the expectation; the index of the expected gap.
fn check_status(
    id: &str,
    run: &FileOutput,
    text: &str,
    exp: Expected,
    out: &mut Vec<String>,
) -> Option<usize> {
    let gap = gap_of(run);
    match exp {
        Expected::Known => {
            if let Some(g) = gap {
                out.push(format!("{id}: expected known, ours {g:?}"));
            }
            None
        }
        Expected::GapAt(prefix, words) => {
            let Some(at) = index_of(run, text, prefix) else {
                out.push(format!("{id}: no command starts with {prefix:?}"));
                return None;
            };
            let ok = gap.as_ref().is_some_and(|g| {
                let cause = format!("{:?}", g.cause);
                g.command_index == Some(at) && words.iter().all(|w| cause.contains(w))
            });
            if !ok {
                out.push(format!(
                    "{id}: expected the gap at {prefix:?} (c{at}) with {words:?}, ours {gap:?}"
                ));
            }
            Some(at)
        }
    }
}

/// The trees against Lean's up to the gap (inclusive).
fn compare_trees(
    id: &str,
    run: &FileOutput,
    gold: &Path,
    upto: Option<usize>,
    out: &mut Vec<String>,
) {
    let records: Vec<serde_json::Value> = read(gold)
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    if upto.is_none() && commands.len() != ran.len() {
        out.push(format!(
            "{id}: commands: lean {}, ours {}",
            commands.len(),
            ran.len()
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        if upto.is_some_and(|u| i > u) {
            break;
        }
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push(format!("{id}: c{i}: tree\nours {printed}\nlean {tree}"));
        }
    }
}

/// The runs of the modules and of the files; the differences, each line starting with the
/// fixture's name.
fn runs(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<String> {
    let mut out = Vec::new();
    let mut summaries = Vec::new();
    for (path, module, exp) in MODULES {
        let frontend = frontend_of(summaries.clone());
        let text = read(&dir().join("src").join(format!("{path}.lean")));
        let mut config = FileConfig::plain(&format!("{path}.lean"));
        config.main_module = Name::dotted(module);
        let run = frontend.parse_file(&text, &config);
        let upto = check_status(module, &run, &text, *exp, &mut out);
        compare_trees(
            module,
            &run,
            &dir().join("gold-src").join(format!("{path}.jsonl")),
            upto,
            &mut out,
        );
        summaries.push(ModuleSummary::of_run(&run));
    }
    let frontend = frontend_of(summaries);
    for (id, exp) in FILES {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        let upto = check_status(id, &run, &text, *exp, &mut out);
        compare_trees(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            upto,
            &mut out,
        );
    }
    out
}

/// **The gate**: every fixture is known exactly where the port can show the context plain,
/// with Lean's trees, and the first gap names the condition.
#[test]
fn plain_context_follows_lean() {
    let d = runs(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "differences:\n{}", d.join("\n"));
}

/// The fixtures of entries 3 and 4 whose first undecided decision is a gap the opt-in may turn
/// into an assumed row: E2 to E4, and a definition in doubt that registers a parser (E1,
/// `pl_inst_attrp`; the registration applied). The fixtures whose first undecided decision is
/// a definition without a registration (E1: `pl_rule_term`, `pl_inst_andthen`, `pl_inst_coe`,
/// `pl_inst_attr`, `pl_inst_imp`, `pl_inst_erase`) keep the definition in doubt under the
/// opt-in too, so they end at the same real gap as without it (the consumer rule at the
/// `syntax` naming the constant).
const ENTRY3: &[(&str, &str)] = &[
    ("pl_rule_decl", "ForeignRule"),
    ("pl_deriv_cmd", "ForeignRule"),
    ("pl_deriv_clause", "ForeignRule"),
    ("pl_inst_ofnat", "ForeignInstance"),
    ("pl_inst_wide", "ForeignInstance"),
    ("pl_inst_tcuser", "ForeignInstance"),
    ("pl_inst_parent", "ForeignInstance"),
    ("pl_inst_default", "ForeignInstance"),
    ("pl_inst_attrp", "ForeignInstance"),
    ("pl_inst_coe2", "ForeignInstance"),
    ("pl_inst_ofnat2", "ForeignInstance"),
    ("pl_inst_nested", "ForeignInstance"),
    ("pl_inst_closure", "ForeignInstance"),
    // Step S4s, entry 0: the `deriving instance BEq for U` command is decided by the rule of the
    // text, so its foreign instance reaches the later `syntax` (E2) without the kind answer.
    ("pl_inst_dbeq", "ForeignInstance"),
];

/// The fixtures whose assumed code is inert in Lean (the instance changes nothing the port
/// reads): under the opt-in every tree, after the assumed decision too, is Lean's (an assumed
/// row that differs from Lean is a fault; instance 3 of step S4n found 4 in the corpus: the
/// registration of a definition in doubt was dropped after its gap).
const ASSUMED_INERT: &[&str] = &[
    "pl_inst_attrp",
    "pl_inst_coe2",
    "pl_inst_ofnat2",
    "pl_inst_nested",
    "pl_inst_closure",
];

/// The differences of the [`ASSUMED_INERT`] fixtures under the opt-in, every tree compared.
fn assumed_inert_differences(frontend: &Frontend) -> Vec<String> {
    let mut out = Vec::new();
    for id in ASSUMED_INERT {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        compare_trees(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            None,
            &mut out,
        );
    }
    out
}

/// Step S4t: fixtures whose first gap is a foreign instance or user code that the opt-in passes
/// over, behind which the conclusion from absence on a possibly generated name is the real gap
/// (`pl_gen_delta`: `instReprD`; `pl_gen_enum`: `E.ofNat`).
const GENERATED_BEHIND_USER_CODE: &[&str] = &["pl_gen_delta", "pl_gen_enum"];

/// Step S4t: fixtures whose user code the opt-in passes over, behind which a real gap of
/// another cause comes (`pl_gen_b1where`: the macro calls the user function `helper.go`, which
/// the port does not evaluate, so its use `mk_tok foo` is `MacroNotExpanded`; Lean registers
/// `zzz` there: a gap, never another known or assumed state).
const REAL_GAP_BEHIND_ASSUMED: &[(&str, &str)] = &[("pl_gen_b1where", "MacroNotExpanded")];

/// The same under the opt-in Assumed: the conditions of the section variables and the
/// consumer rule are no user-code cause, so they are not passed over (a registration Lean
/// refuses never becomes an assumed row); a foreign rule (entry 3) or instance (entry 4) is,
/// at E2 to E4: those fixtures are Assumed from the first decision it reaches (`pl_deriv_cmd`
/// too since step S4s: until S4r it kept the real gap of the `deriving` command without the
/// kind answer); at E1 it is not (the definition stays in doubt, the same state as without the
/// opt-in).
#[test]
fn plain_context_is_not_assumed() {
    let d = runs(&|s| Frontend::new(layered(s)).assume_user_code(true));
    let other: Vec<&String> = d
        .iter()
        .filter(|l| !ENTRY3.iter().any(|(f, _)| l.starts_with(&format!("{f}:"))))
        .filter(|l| {
            !GENERATED_BEHIND_USER_CODE
                .iter()
                .any(|f| l.starts_with(&format!("{f}:")))
        })
        .filter(|l| {
            !REAL_GAP_BEHIND_ASSUMED
                .iter()
                .any(|(f, _)| l.starts_with(&format!("{f}:")))
        })
        .collect();
    assert!(other.is_empty(), "differences:\n{other:#?}");
    // Step S4t: the conclusion from absence behind a foreign instance or user code is the real
    // gap under the opt-in (never passed over).
    for f in GENERATED_BEHIND_USER_CODE {
        assert!(
            d.iter()
                .any(|l| l.starts_with(&format!("{f}: expected the gap"))
                    && l.contains("GeneratedNameInDoubt")),
            "{f}: no GeneratedNameInDoubt under the opt-in: {d:#?}"
        );
    }
    for (f, cause) in REAL_GAP_BEHIND_ASSUMED {
        let lines: Vec<&String> = d
            .iter()
            .filter(|l| l.starts_with(&format!("{f}:")))
            .collect();
        assert!(
            lines.len() == 1
                && lines[0].starts_with(&format!("{f}: expected the gap"))
                && lines[0].contains(&format!("cause: {cause}")),
            "{f}: not the real gap {cause} under the opt-in: {lines:#?}"
        );
    }
    for (f, condition) in ENTRY3 {
        let line = d
            .iter()
            .find(|l| l.starts_with(&format!("{f}: expected the gap")))
            .unwrap_or_else(|| panic!("{f}: no status line under the opt-in: {d:#?}"));
        assert!(
            line.contains(&format!("UserCodeAssumed {{ first: {condition}")),
            "{line}"
        );
    }
    let inert =
        assumed_inert_differences(&Frontend::new(layered(Vec::new())).assume_user_code(true));
    assert!(
        inert.is_empty(),
        "assumed rows differ:\n{}",
        inert.join("\n")
    );
}

/// The planted faults of the step: each is caught by the fixtures named.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_plain_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    for (fault, files) in [
        (
            FrontendFault::LocalInstancesIgnored,
            &["pl_class", "pl_syntax_inst", "pl_inst_syntax"][..],
        ),
        (
            FrontendFault::GeneratingUnchecked,
            &["pl_syntax_inst", "pl_macro"][..],
        ),
        (
            FrontendFault::ConsumerRuleIgnored,
            &["pl_undec", "pl_use"][..],
        ),
        (
            FrontendFault::ForeignRulesIgnored,
            &[
                "pl_rule_term",
                "pl_rule_decl",
                "pl_deriv_cmd",
                "pl_deriv_clause",
            ][..],
        ),
        (
            FrontendFault::ForeignInstancesIgnored,
            &[
                "pl_inst_andthen",
                "pl_inst_coe",
                "pl_inst_ofnat",
                "pl_inst_attr",
                "pl_inst_imp",
            ][..],
        ),
        (
            FrontendFault::WhatRunsIgnored,
            &["pl_noncomp", "pl_nc_scalar"][..],
        ),
        (FrontendFault::AmbiguousNamesResolved, &["pl_ambig"][..]),
        (FrontendFault::OptionsIgnored, &["pl_option"][..]),
        (
            FrontendFault::InstanceErasureIgnored,
            &["pl_inst_erase"][..],
        ),
        (
            FrontendFault::E1RegistrationSkipped,
            &["pl_inst_attrp", "pl_var_attrp"][..],
        ),
        (FrontendFault::E4AllConditions, &["pl_deriv_inst"][..]),
        // Step S4s, entry 0: the `deriving` command (and clauses) counted as unknown again.
        (
            FrontendFault::DerivingCountedUnknown,
            &["pl_deriv_inst", "pl_inst_drepr"][..],
        ),
        (
            FrontendFault::ArgumentHeadsHarmless,
            &["pl_inst_outparam", "pl_inst_tcuser", "pl_inst_wide"][..],
        ),
        (
            FrontendFault::ClassTableIgnored,
            &[
                "pl_inst_outparam",
                "pl_inst_tcuser",
                "pl_inst_coe2",
                "pl_inst_ofnat2",
                // The `deriving` clause of a type declaration (`BEq` is not narrowed).
                "pl_inst_wide",
                // `deriving instance BEq for U`, with the measured kind answer.
                "pl_inst_dbeq",
            ][..],
        ),
        // Step S4p: the `SizeOf` guard without the table's answer (the type declarations of
        // these files then stand as foreign instances before their `syntax`).
        // Step S4p, entry 2: every constant head no class (`pl_var_cls`, `pl_var_outp`,
        // `pl_var_user`: Lean's `syntax` fails where the port would call the state known;
        // `pl_var_inh`, `pl_var_attr`: the wide side's expectation).
        (
            FrontendFault::VarHeadsNoClass,
            &[
                "pl_var_cls",
                "pl_var_outp",
                "pl_var_user",
                "pl_var_inh",
                "pl_var_attr",
            ][..],
        ),
        (
            FrontendFault::SizeOfNarrowingDropped,
            &["pl_inst_repr", "pl_inst_safe"][..],
        ),
        // Step S4q (finding C1): the narrowing over the whole table, not the file's closure.
        (
            FrontendFault::NarrowingClosureIgnored,
            &["pl_inst_closure"][..],
        ),
        // Step S4r: the value positions without the type test.
        (
            FrontendFault::ValueTypesUnchecked,
            &[
                "pl_val_pu",
                "pl_val_bool",
                "pl_val_strnat",
                "pl_val_natstr",
                "pl_val_fnstr",
                "pl_val_fnnat",
            ][..],
        ),
        // Step S4r, instance 2: a definition the evaluation rejects leaves the state known.
        (FrontendFault::ElabErrorDeclKnown, &["pl_val_err"][..]),
        (
            FrontendFault::LimitsByName,
            &[
                "pl_lim_def",
                "pl_lim_hb",
                "pl_lim_syntax",
                "pl_lim_cat",
                "pl_lim_global",
                // Step S4s, entry D1: `maxSynthPendingDepth 0` allowed by name.
                "pl_msd_zero",
            ][..],
        ),
        // Step S4s, entry D1: `maxSynthPendingDepth` off the allow-list again.
        (
            FrontendFault::SynthPendingDepthOffList,
            &["pl_msd_plain", "pl_msd_notation3"][..],
        ),
        // Step S4t: the conclusions from absence taken without the check, one fault per class
        // of site; each is caught where Lean's answer differs from the faulty port's (the
        // refused `syntax` registered in a known state; the namespace read as unknown).
        (
            FrontendFault::GeneratedNamesUnchecked,
            &[
                "pl_gen_clause",
                "pl_gen_cmd",
                "pl_gen_anon",
                "pl_gen_import",
                "pl_gen_twomod",
            ][..],
        ),
        (
            FrontendFault::GeneratedNamespacesUnchecked,
            &["pl_gen_open"][..],
        ),
        // The identifier of a macro's term read as unknown (B1): `zzz` stays an identifier in
        // a known state where Lean registers it.
        (FrontendFault::GeneratedIdentsUnchecked, &["pl_gen_b1"][..]),
        // Rule (a)'s narrowing without the written auxiliary names: the refused `syntax`
        // registered in a known state.
        (
            FrontendFault::WrittenAuxNamesDropped,
            &[
                "pl_gen_free",
                "pl_gen_parent",
                "pl_gen_letrec",
                "pl_gen_inherit",
            ][..],
        ),
    ] {
        let mut d = runs(&|s| Frontend::new(layered(s)).with_fault(fault));
        d.extend(deriving_differences(
            &deriving_answered(Frontend::new(layered(Vec::new())).with_fault(fault)),
            false,
        ));
        d.extend(assumed_inert_differences(
            &Frontend::new(layered(Vec::new()))
                .assume_user_code(true)
                .with_fault(fault),
        ));
        let caught: std::collections::BTreeSet<String> = d
            .iter()
            .filter_map(|l| l.split_once(':').map(|(f, _)| f.to_owned()))
            .collect();
        for f in files {
            assert!(
                caught.contains(*f),
                "{fault:?} not caught by {f}: {caught:?}"
            );
        }
    }
}

/// The regeneration: real Lean builds `PlM` (below `std::env::temp_dir()`) and answers every
/// file of `use/` with the recorded output.
#[test]
fn plain_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let build = std::env::temp_dir().join(format!("oxilean-w11-plain-{}", std::process::id()));
    std::fs::create_dir_all(&build).expect("the build directory");
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    for (path, _, _) in MODULES {
        let status = std::process::Command::new(&lean)
            .arg("-o")
            .arg(build.join(format!("{path}.olean")))
            .arg("-i")
            .arg(build.join(format!("{path}.ilean")))
            .arg(format!("{path}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{path}: lean -o failed");
    }
    let ids = FILES
        .iter()
        .map(|(id, _)| *id)
        .chain(MSD_TWO_RUNS.iter().map(|(id, _, _)| *id));
    for id in ids {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}

/// Step S4o, entry 2: the INITIAL options a caller gives (`FileConfig::options`, what a lake
/// file sets) follow the same rule as `set_option`: a limit below Lean's default makes the
/// first decision a gap, a raised one leaves the file known (`pl_inst_safe`: known plain).
#[test]
fn initial_limit_options_follow_the_value_rule() {
    use oxilean_syntax::parser::DataValue;
    let frontend = Frontend::new(layered(Vec::new()));
    let text = read(&dir().join("use").join("pl_inst_safe.lean"));
    for (value, known) in [(4u64, false), (2000u64, true)] {
        let mut config = FileConfig::plain("pl_inst_safe.lean");
        config.main_module = Name::mk_simple("pl_inst_safe");
        config.options = config.options.set(
            Name::mk_simple("maxRecDepth"),
            DataValue::OfNat(value.into()),
        );
        let run = frontend.parse_file(&text, &config);
        let gap = format!("{:?}", gap_of(&run));
        if known {
            assert_eq!(gap, "None", "maxRecDepth {value}");
        } else {
            assert!(
                gap.contains("OptionSet") && gap.contains("maxRecDepth"),
                "maxRecDepth {value}: {gap}"
            );
        }
    }
}

/// Step S4o, entry 2: the defaults of [`oxilean_syntax::frontend::plain::LIMIT_OPTION_DEFAULTS`]
/// are real Lean's (`getOptionDecls` of the pinned toolchain, through `OXILEAN_LEAN_BIN`; the
/// probe file is written below `std::env::temp_dir()`).
#[test]
fn limit_defaults_are_leans() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    use oxilean_syntax::frontend::plain::LIMIT_OPTION_DEFAULTS;
    let work = std::env::temp_dir().join(format!("oxilean-w11-limits-{}", std::process::id()));
    std::fs::create_dir_all(&work).expect("the work directory");
    let names: Vec<String> = LIMIT_OPTION_DEFAULTS
        .iter()
        .map(|l| format!("`{}", l.name))
        .collect();
    let probe = format!(
        "import Lean\nopen Lean in\n#eval show IO Unit from do\n  let decls ← getOptionDecls\n  for n in [{}] do\n    match decls.find? n with\n    | some d => IO.println s!\"{{n}} {{d.defValue}}\"\n    | none => IO.println s!\"{{n}} none\"\n",
        names.join(", ")
    );
    std::fs::write(work.join("Defaults.lean"), probe).expect("the probe file");
    let output = std::process::Command::new(&lean)
        .arg("Defaults.lean")
        .current_dir(&work)
        .output()
        .expect("the Lean binary can be started");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let expected: Vec<String> = LIMIT_OPTION_DEFAULTS
        .iter()
        .map(|l| format!("{} {}", l.name, l.default))
        .collect();
    let got: Vec<String> = text.lines().map(str::to_owned).collect();
    assert_eq!(got, expected, "lean's defaults: {text}");
    let _ = std::fs::remove_dir_all(&work);
}
