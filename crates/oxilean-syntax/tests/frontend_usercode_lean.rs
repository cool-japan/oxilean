//! **Rule E: user code in force and doors** (wave W11, step S4i, S-U2 and S-U3 of the user-code
//! decision), checked against real Lean.
//!
//! The state before a command is known only if Lean ran no code from outside the toolchain up
//! to there (`frontend::usercode`): a registration of user code (an attribute whose `add`,
//! `erase` or import evaluates the tagged constant, a rule with code or with a door on its
//! right side, an explicit `autoParam`,
//! `deprecated_syntax` with code) is the gap `UserCodeInForce` from its command on; a door of
//! the door table (`data/doors.tsv`) in a command's tree, or in the `by` defaults of the import
//! closure, is the gap `UserCodeRunAt`.
//!
//! The fixtures (`tests/fixtures/frontend/usercode/`):
//! - `use/` with `gold/` (goldparse of `gold-tools-v2`) and `lean/` (`lean`'s output), answered
//!   by real Lean: the fourth door checker's probe `p2` cases G (a template `macro_rules` for
//!   `get_elem_tactic_extensible` whose right side is `decide +native`: Lean runs user compiled
//!   code at a plain `def … := a[i]`), T (the same through `trivial`), K (`decide +«native»`:
//!   the escaped item name is `native`), each with a control whose right side or item has no
//!   door (Lean runs nothing: known with Lean's trees); `u_attrs_n` (every attribute an `N`
//!   row: `inline`, `reducible`, `simp` on a theorem, `instance`, `ext`, `coe`, `norm_cast`:
//!   known); `u_template_only` (template-only `notation`, mixfix, `macro`, `macro_rules`:
//!   known), `u_simp_instance` (only `@[simp]` on a theorem and `instance`: known),
//!   `u_undecided` (`@[pp_nodot]`, an `R undecided` row: the gap names the attribute),
//!   `u_decide_user` (`decide (native := nb)` with a user constant: a door), `u_autoparam` (an
//!   explicit `autoParam` with a user constant), `u_deprecated_syntax` (`deprecated_syntax` with
//!   code and a later use), each with Lean's output showing whether the user code ran;
//!   `drv_def_tostring`, `drv_no_handler`, `drv_clause_inst` (step S4s, entry 0: a `deriving`
//!   clause or command registers no user code; generator `handover/w11-s4s-work/gen-drv.sh`);
//!   `src/Uc/Hd.lean` with its importer `drv_handler` (step S4t, entry 2: a module whose only
//!   user code registers a deriving handler, and a `deriving` clause of its class: user code in
//!   force from the header; generator `handover/w11-s4t-work/gen-e2.sh`);
//!   `src/UcAuto.lean` (a module with
//!   `(h : p := by native_decide)`: the gap at its declaration, and through its summary's
//!   `auto_tactic_kinds` at every importer's header). Generator: `handover/w11-s4i-work/gen-uc.sh`
//!   of the corpus directory; [`usercode_fixtures_regenerate`] reruns `lean` on them when
//!   `OXILEAN_LEAN_BIN` is set.
//! - `decision/` with `decision/lean/` (`lean`'s output): the self-contained fixtures of the
//!   decision's D6.1 (`t2_io`, `t2_local`, `r1_renaming` to `r7_variable`, `s2_more` C1,
//!   `guard_check`, `final/doors`), copied with the outputs real Lean gave them in the decision
//!   rounds. They are checked for the port's status only (no goldparse record exists for them):
//!   the first gap is at the first command that registers user code (each of these files shows
//!   in Lean's output that the code ran), `doors` is known up to D4 and the gap at D5.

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
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/usercode")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What the port must answer for a file: known, or the first gap at the command whose source
/// starts with the text (`""`: the header), with a cause whose `Debug` form holds the words.
#[derive(Debug, Clone, Copy)]
enum Expected {
    Known,
    GapAt(&'static str, &'static [&'static str]),
}

const RUN_AT: &str = "UserCodeRunAt";
const IN_FORCE: &str = "UserCodeInForce";
/// The rule makes the attribute `command_elab` (fix turn 7 of package 9 of step S4w).
const MAKES_ELAB: &str = "\"attribute command_elab on the right side\"";

/// The declaring modules (path below `src/` without `.lean`, module name).
const MODULES: &[(&str, &str, Expected)] = &[
    (
        "UcAuto",
        "UcAuto",
        Expected::GapAt("def needs", &[RUN_AT, "nativeDecide"]),
    ),
    // The decision's probe module (D6.1): initializers that write the builtin token table, a
    // user extension's `addImportedFn`, an attribute `uc_tk`, a deriving handler and a linter;
    // none of them runs in the declaring file, which is known with Lean's trees.
    ("Uc/M", "Uc.M", Expected::Known),
    // Step S4j: the decision's `use_attr` probe with an attribute whose `add` does nothing
    // (D6.1, "Expected Assumed"); its own file runs no initializer: known.
    ("Uc/Inert", "Uc.Inert", Expected::Known),
    // Step S4j: a module whose own run passes over a door (`#eval`) and then declares a
    // notation: a summary `Partial` without the opt-in, `Assumed` with it.
    (
        "Uc/AsmMod",
        "Uc.AsmMod",
        Expected::GapAt("#eval", &[RUN_AT, "Lean.Parser.Command.eval"]),
    ),
    // Step S4k: the two-module probe of checker C7-6 (`check7/probes/mod/IhA.lean`): a
    // registered inline renderer (`doc_inline_md`, an `R` row) before two `run_cmd`.
    (
        "Ih7/A",
        "Ih7.A",
        Expected::GapAt("@[doc_inline_md]", &[IN_FORCE, "doc_inline_md"]),
    ),
    // Step S4l, entry 1: a template rule on the toolchain attribute kind `simp`. It turns `simp`
    // into `command_elab`: user code in force at the rule, though no attribute is applied here,
    // since fix turn 7 of package 9 of step S4w (`tests/frontend_rule_attributes_lean.rs`).
    (
        "Uc/AttrRule",
        "Uc.AttrRule",
        Expected::GapAt(
            "set_option hygiene false in\nmacro_rules",
            &[IN_FORCE, MAKES_ELAB],
        ),
    ),
    // Step S4l, entry 2: parser constants the port's table lacks (an `opaque` with
    // `implemented_by`, a definition without a written type); nothing runs here.
    ("Uc/UndecP", "Uc.UndecP", Expected::Known),
    // Step S4l, entry 5 (b): `ap_macro`'s term template in a module (Lean prints nothing while
    // building it; its importer `ap_imported` evaluates `tacStx`).
    (
        "Uc/ApRule",
        "Uc.ApRule",
        Expected::GapAt("macro \"ap\"", &[IN_FORCE, "in-force marker"]),
    ),
    // Step S4t, entry 2 (finding A-F3 of the check of S4s): a module whose only user code is
    // `initialize registerDerivingHandler` (the handler elaborates a `syntax`); the
    // initializer does not run in its own file: known with Lean's trees.
    ("Uc/Hd", "Uc.Hd", Expected::Known),
];

/// The importers with Lean's trees.
const IMPORTERS: &[(&str, Expected)] = &[
    (
        "p2_g",
        Expected::GapAt(
            "macro_rules",
            &[IN_FORCE, "Rule", "Lean.Parser.Tactic.decide"],
        ),
    ),
    ("p2_g_control", Expected::Known),
    (
        "p2_t",
        Expected::GapAt(
            "macro_rules",
            &[IN_FORCE, "Rule", "Lean.Parser.Tactic.decide"],
        ),
    ),
    ("p2_t_control", Expected::Known),
    (
        "p2_k",
        Expected::GapAt("example", &[RUN_AT, "Lean.Parser.Tactic.decide"]),
    ),
    ("p2_k_control", Expected::Known),
    ("u_attrs_n", Expected::Known),
    // `pp_nodot` was an `R undecided` row when this fixture was made (its comment says so);
    // since door round six it is an `attrnot` row (a tag attribute without validation,
    // `Lean/PrettyPrinter/Delaborator/Attributes.lean:27-29`, checker C7-3, probe p7a): known
    // with Lean's trees (Lean prints `1 : Nat`, nothing ran).
    ("u_undecided", Expected::Known),
    // Template-only `notation`, mixfix, `macro` and `macro_rules` (no door on a right side).
    ("u_template_only", Expected::Known),
    // Only `@[simp]` on a theorem and an `instance` (`N` rows; `simp` is `R-if-simproc`).
    // Since step S4o the `instance : Inhabited S` is an instance of a toolchain class at a
    // user type, foreign whatever its arguments (the class-head rule of the plain context,
    // finding N1 of the narrow check of S4n): the later `syntax` is its gap (E2), the wide side
    // (Lean registers it); rule E still finds nothing before it.
    (
        "u_simp_instance",
        Expected::GapAt(
            "syntax \"u \"",
            &["ContextNotPlain", "ForeignInstance", "Inhabited", "E2"],
        ),
    ),
    // `decide (native := nb)`: a value other than the literals `true` / `false` is a door
    // (check3 probe N1; Lean: `n1 abc` parses, the user code ran).
    (
        "u_decide_user",
        Expected::GapAt("example", &[RUN_AT, "Lean.Parser.Tactic.decide"]),
    ),
    // An explicit `autoParam (1 = 1) myStx` with a user constant (`decl:autoParam`; Lean:
    // `pa abc` parses).
    (
        "u_autoparam",
        Expected::GapAt("def g", &[IN_FORCE, "autoParam"]),
    ),
    // `deprecated_syntax … | _ => code` (`decl:deprecatedSyntax`; Lean: `h3 abc` parses after
    // the later `#check`).
    (
        "u_deprecated_syntax",
        Expected::GapAt("deprecated_syntax", &[IN_FORCE, "deprecatedSyntax"]),
    ),
    // The importers of `Uc.M` (D6.1 `use_import`, `use_attr`, `use_lint`; Lean's output shows
    // the imported code ran: `uctkInit` is a token, `@[uc_tk]` adds `uctkAttr`, the deriving
    // handler adds `uctkDeriv`, the linter replaces the alias `num`): the header gap of the
    // imported user code (its first entry by position, an `Initializer`).
    ("use_import", Expected::GapAt("", &[IN_FORCE, "Uc.M"])),
    // `use_attr` stays the header gap after step S4s: its `deriving Uc.UcClass` runs the
    // handler that `Uc.M`'s initializer registered, user code in force from the header.
    ("use_attr", Expected::GapAt("", &[IN_FORCE, "Uc.M"])),
    ("use_lint", Expected::GapAt("", &[IN_FORCE, "Uc.M"])),
    // A Verso docstring (`set_option doc.verso true`, the doors probe `verso.lean`): Lean's parser
    // builds `versoCommentBody`, whose `lean` code block runs the user's compiled `hij` (Lean:
    // `pv1 abc` parses); the same file without the option reads a plain docstring and runs
    // nothing (known with Lean's trees).
    (
        "v_verso",
        Expected::GapAt("/--", &[RUN_AT, "versoCommentBody"]),
    ),
    ("v_verso_control", Expected::Known),
    // The importer of `UcAuto`: the closure's `auto_tactic_kinds` hold `nativeDecide`, a door
    // at every command that elaborates terms: the header gap (D3.2, RunAt).
    (
        "u_auto_import",
        Expected::GapAt("", &[RUN_AT, "nativeDecide"]),
    ),
    // A user `@[command_parser]` `ParserDescr.node` that names the kind
    // `Lean.Parser.Command.eval` with a token of its own (door round r5b, probe p3e): real Lean
    // runs the builtin `#eval` elaborator on it (`HIJACK-G ran`, `lean/u_kind_name.txt`), so a
    // `kind` row of the door table applies by the kind NAME of a node, whatever parser built
    // it. The port stops one command earlier: the registration of a parser from an evaluated
    // `ParserDescr` definition is not ported, a real gap at the definition (Lean parses
    // `myeval3 …` as a third command; the port, without the parser, does not), so the file is
    // not known from there on, which is what rule E asks; the door itself is reached only by
    // the unit tests of `frontend::usercode`.
    (
        "u_kind_name",
        Expected::GapAt(
            "@[command_parser]",
            &["CommandNotImplemented", "ParserDescr"],
        ),
    ),
    // Step S4k: the condition `quot-parser-decl` of `Lean.Parser.Term.dynamicQuot` (door round
    // six with checker C6-4; probes `audit-cost/dq.lean`, `check6/probes/dq6.lean`, one file
    // per case): a gap AT the command whose parse evaluates a user parser constant (its own
    // tree not claimed), none for a category, an alias, a toolchain parser, a name Lean cannot
    // resolve to exactly one parser.
    ("dq_cat", Expected::Known),
    ("dq_alias", Expected::Known),
    (
        "dq_user",
        Expected::GapAt("def u3", &[RUN_AT, "dynamicQuot"]),
    ),
    // A description is a value the port evaluates from the text (the gate
    // `TextEvaluationDiffers`, audit (d)): not a door of this row.
    ("dq_descr", Expected::Known),
    (
        "dq_parse_time",
        Expected::GapAt("def u5", &[RUN_AT, "dynamicQuot"]),
    ),
    ("dq_toolchain", Expected::Known),
    ("dq_syntax", Expected::Known),
    // With audit-cost/dq.lean's detector: real Lean ran `userP` while it parsed `def u3` (the
    // check `q3 abc` parses), the port marks that command.
    (
        "dq_user_detect",
        Expected::GapAt("def u3", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq6_open_in",
        Expected::GapAt("open A B in", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq6_private",
        Expected::GapAt("def u2", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq6_export",
        Expected::GapAt("def u3", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq6_shadow_alias",
        Expected::GapAt("def u4", &[RUN_AT, "dynamicQuot"]),
    ),
    ("dq6_ns_level", Expected::Known),
    ("dq6_abbrev", Expected::Known),
    // A written description whose value names a compiled user parser (`def d7 : ParserDescr :=
    // ParserDescr.parser ``inner7`): Lean's `compileParserDescr` evaluates the compiled
    // `inner7` at the parse of `def u7` (Lean: the quotation parses); the port follows what
    // the description read (its text-evaluation record, step S4h) to `inner7`.
    (
        "dq6_descr_parser",
        Expected::GapAt("def u7", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq6_trailing",
        Expected::GapAt("def u8", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq_open_in_scope",
        Expected::GapAt("open Foo in", &[RUN_AT, "dynamicQuot"]),
    ),
    // Step S4l, entry 2 (finding A2, probe `w11-s4k-review/a/probes/p2_quot_parser_types`):
    // Lean's `isParser` reads the ELABORATED type; a constant the port's table lacks is a door
    // unless the port reads its type as certainly no parser type. `opaque` (Lean tries to
    // evaluate `pOpaque`: "(interpreter) unknown declaration"), `@Parser`, `(Parser : Type)`,
    // no written type: the door; a name nothing declares and an own `def … : Nat` stay known
    // (Lean: "unknown parser" twice).
    (
        "dq7_opaque",
        Expected::GapAt("def c1", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq7_at",
        Expected::GapAt("def c2", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq7_asc",
        Expected::GapAt("def c3", &[RUN_AT, "dynamicQuot"]),
    ),
    (
        "dq7_notype",
        Expected::GapAt("def c5", &[RUN_AT, "dynamicQuot"]),
    ),
    ("dq7_unknown", Expected::Known),
    // Step S4l, entry 2: the imported constants of `Uc.UndecP` are undecided: a door at the
    // first quotation naming one (Lean evaluates `pImpOpaque` there: "(interpreter) unknown
    // declaration", and `pImpInf` without a message).
    (
        "dq7_imported",
        Expected::GapAt("def c8", &[RUN_AT, "dynamicQuot"]),
    ),
    // Step S4l, entry 2 (the probe the brief asks for): `isParser` matches the elaborated type
    // syntactically (`Lean/Parser/Extension.lean:798-803`), so a type written as an `abbrev` or
    // a `def` equal to `Parser` is not a parser type; Lean says "unknown parser" twice and
    // evaluates nothing: known (the port's "certainly not a parser" reading of an identifier
    // type that resolves to another constant).
    ("dq7_abbrev", Expected::Known),
    // Step S4m, entry 2 (finding F2 of the final check of S4l; probes
    // `w11-s4l-final/probes/ParserShadow.lean`, `ParserVars.lean`): a definition that names a
    // section variable takes it as a binder (`Lean/Elab/MutualDef.lean:595-611`) and is no
    // parser (Lean: "unknown parser declaration" at the `syntax` naming it); the port enters no
    // constant for it (undecided): the `syntax` is the gap of an unknown constant. In the
    // written type (`sv_type`), under `variable … in` (`sv_in`), and with an instance-implicit
    // variable the body's `>>` uses (`sv_inst`, Lean: `pInst2 [inst : AndThen Parser] :
    // Parser`, a door at the quotation). Controls: no variables (`sv_ctl`) stays a parser
    // constant; an explicit variable the body does not name (`sv_unused`, Lean: a parser
    // constant) was known until step S4n, whose channel I makes it undecided (below). Since
    // step S4n the gaps are `ContextNotPlain` (the consumer rule names the constant).
    (
        "sv_shadow",
        Expected::GapAt("syntax \"fooShadow \"", &["ContextNotPlain"]),
    ),
    (
        "sv_type",
        Expected::GapAt("syntax \"fooTy \"", &["ContextNotPlain"]),
    ),
    (
        "sv_in",
        Expected::GapAt("syntax \"fooIn \"", &["ContextNotPlain"]),
    ),
    (
        "sv_inst",
        Expected::GapAt("def q", &[RUN_AT, "dynamicQuot"]),
    ),
    // `sv_ctl`'s quotation names its own compiled parser: a door since step S4k (Lean
    // evaluates `pCtl` there), the `syntax` before it is known.
    (
        "sv_ctl",
        Expected::GapAt("def qc", &[RUN_AT, "dynamicQuot"]),
    ),
    // Step S4n made `k : Nat` channel I's gap (a constant head needed `isClass` of the
    // environment); since entry 2 of step S4p the class table shows `Nat` no class, so the
    // expectation of step S4m is back: known, Lean registers `fooUnused` (its output beside
    // the fixture).
    ("sv_unused", Expected::Known),
    // Step S4l, entry 1 (findings A1, B-F1; probes `w11-s4k-review/a/probes/p1_attr_hijack`,
    // `p1_control`, `w11-s4k-review/b/probes/attr_macro2`): `elabAttr` expands an attribute's
    // macros before it names it (`Lean/Elab/Attributes.lean:56`): Lean ran the user elaborator
    // in `at_hijack`, `at_simp_rule` and `at_imported`, and a later command parses differently.
    // Since fix turn 7 of package 9 of step S4w the gap stands at the RULE that makes
    // `command_elab` (the file's or the import's), whether it is used or not: so the control
    // `at_hijack_ctl` (`elabFoo` untagged: Lean runs nothing) is a gap too, a cost. That the use
    // of an attribute with a rule in force is a registration named by the kind is held by
    // `tests/frontend_rule_attributes_lean.rs`. The variant of
    // B-F1 with `macro (name := inline) … : attr` is Lean's "`inline` has already been
    // declared" and "Unknown attribute `[my_inl]`" (nothing runs); the port takes the unknown
    // attribute for a registration (decision D3.3, the wide side).
    (
        "at_hijack",
        Expected::GapAt("macro_rules", &[IN_FORCE, MAKES_ELAB]),
    ),
    (
        "at_hijack_ctl",
        Expected::GapAt("macro_rules", &[IN_FORCE, MAKES_ELAB]),
    ),
    (
        "at_simp_rule",
        Expected::GapAt(
            "set_option hygiene false in\nmacro_rules",
            &[IN_FORCE, MAKES_ELAB],
        ),
    ),
    ("at_imported", Expected::GapAt("", &[IN_FORCE, MAKES_ELAB])),
    // Step S4l, entry 4 (finding B-F2; probes `w11-s4k-review/b/probes/sp_b`, `sp_c_noreg`):
    // `simproc_pattern%` makes the plain `def fooSp` a simproc (`registerSimproc`), which the
    // later `simp only [fooSp]` runs (Lean prints both USER CODE lines); without it nothing runs.
    (
        "sp_b",
        Expected::GapAt("simproc_pattern%", &[IN_FORCE, "simproc"]),
    ),
    ("sp_c_noreg", Expected::Known),
    // Step S4l, entry 5 (findings B-F3, B-F6; probes `w11-s4k-review/b/probes/
    // autoparam_explicit`, `ap_macro`): `@autoParam T c` is read as Lean resolves the head, and
    // a term template whose right side holds an `autoParam` head is a rule with an in-force
    // marker (Lean evaluates `tacStx` at the use of `f`).
    (
        "ap_explicit",
        Expected::GapAt("def f", &[IN_FORCE, "autoParam"]),
    ),
    (
        "ap_macro",
        Expected::GapAt("macro \"ap\"", &[IN_FORCE, "in-force marker"]),
    ),
    // Step S4l, entry 7 (finding R2A-F1 of the second review; probe `w11-s4k-review/r2/a/
    // probes/bp_code`): `binder_predicate`'s right side is the right side of the `macro_rules`
    // that `elabBinderPred` elaborates (`Lean/Elab/BinderPredicates.lean:16-31`). A template
    // stays known; a code right side is a rule Lean runs at each use (Lean prints "USER CODE:
    // binder_predicate right side ran"); a template holding a door kind is the door's rule.
    (
        "bp_code",
        Expected::GapAt(
            "binder_predicate x \" >>> \"",
            &[IN_FORCE, "code on the right side"],
        ),
    ),
    (
        "bp_door",
        Expected::GapAt("binder_predicate", &[IN_FORCE, "nativeDecide"]),
    ),
    // Step S4l, entry 5 (b): the importer of `Uc.ApRule` (the rule is in the summary's
    // `user_code`; Lean prints "USER CODE: tacStx evaluated").
    (
        "ap_imported",
        Expected::GapAt("", &[IN_FORCE, "in-force marker"]),
    ),
    (
        "at_inline_macro",
        Expected::GapAt("macro (name := inline)", &[IN_FORCE, MAKES_ELAB]),
    ),
    // Step S4k: `inherit_doc`, `tactic_alt`, `defeq`, `backward_defeq` are `attrnot` rows since
    // door round six (checker C7-3, probes ih, ih2, ih6, p7a): the registration of a renderer
    // (`doc_block_md`, `doc_inline_md`, `R` rows) is the door, `inherit_doc` itself is none.
    ("ih_plain", Expected::Known),
    ("ih_unregistered", Expected::Known),
    (
        "ih_block_reg",
        Expected::GapAt("@[doc_block_md]", &[IN_FORCE, "doc_block_md"]),
    ),
    (
        "ih_inline_reg",
        Expected::GapAt("@[doc_inline_md]", &[IN_FORCE, "doc_inline_md"]),
    ),
    // Lean runs nothing here, but the Verso docstring body is an unconditional `kind … C` row
    // (the table's safe side): the gap at the command whose docstring the port builds.
    (
        "ih_verso_toolchain",
        Expected::GapAt("set_option doc.verso", &[RUN_AT, "versoCommentBody"]),
    ),
    ("attr_tactic_alt", Expected::Known),
    ("attr_defeq", Expected::Known),
    ("ih7_two_module", Expected::GapAt("", &[IN_FORCE, "Ih7.A"])),
    // Step S4j's importers, read without the opt-in: the inert attribute's module is user code
    // in force at the header (its stored `add`); the importer of `Uc.AsmMod` reads a partial
    // summary; the file with a real gap after an assumed one is the header gap here.
    (
        "as_inert_attr",
        Expected::GapAt("", &[IN_FORCE, "Uc.Inert"]),
    ),
    (
        "as_import",
        Expected::GapAt("", &["ImportedSummaryPartial", "Uc.AsmMod"]),
    ),
    (
        "as_real_after",
        Expected::GapAt("", &[IN_FORCE, "Uc.Inert"]),
    ),
    // Step S4s, entry 0 (S4k's probes of its entry 4a, answered again by real Lean): a
    // `deriving` clause registers no user code whatever its class (`frontend::usercode`,
    // module doc). Cli's form `def ModuleName := Lean.Name deriving …, ToString` (the delta
    // deriving, no handler: Lean finds the instance) and classes without a handler on
    // structures (Lean: "No deriving handlers", nothing runs): known, every tree Lean's (Lean's
    // two errors in `drv_no_handler` are not reported by the port: a message difference).
    ("drv_def_tostring", Expected::Known),
    ("drv_no_handler", Expected::Known),
    // Step S4t, entry 2: the premise of the rule above has a fixture of its own. The importer
    // of `Uc.Hd` derives `HC`: Lean runs the handler `Uc.Hd`'s initializer registered, whose
    // `syntax "tkH"` makes `#check tkH` "elaboration function for `termTkH` has not been
    // implemented" (a token). The port: user code in force from the header, naming `Uc.Hd`
    // (Assumed under the opt-in: `assumed_follows_lean`).
    ("drv_handler", Expected::GapAt("", &[IN_FORCE, "Uc.Hd"])),
    // Clauses and a `deriving instance` command whose toolchain handlers add instances a later
    // plain decision sees: `Repr` (narrowed by the class table) harmless, the first `syntax`
    // known; `BEq` (not narrowed) foreign, the gap at the second `syntax` (the wide side: Lean
    // registers both).
    (
        "drv_clause_inst",
        Expected::GapAt(
            "syntax \"fooDC2\"",
            &["ContextNotPlain", "ForeignInstance", "BEq", "E2"],
        ),
    ),
];

/// The decision's self-contained fixtures (status only).
const DECISION: &[(&str, Expected)] = &[
    (
        "t2_io",
        Expected::GapAt("elab \"uc_hijack_num\"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "t2_local",
        Expected::GapAt("elab \"uc_add_tk \"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "r1_renaming",
        Expected::GapAt("open Lean.Parser renaming", &[IN_FORCE, "elaborator"]),
    ),
    (
        "r2_simproc",
        Expected::GapAt("simproc ↓ atkSp", &[IN_FORCE, "simproc"]),
    ),
    // Step S4o made `instance : Lean.Widget.ToModule AtkW` foreign (a toolchain class at a
    // user type); since step S4p the class table narrows `ToModule` (one parameter, its two
    // toolchain instances rigid), so the instance is harmless again and rule E's gap at
    // `@[widget_module]` is the first, as before S4o.
    (
        "r3_widget",
        Expected::GapAt("@[widget_module]", &[IN_FORCE, "widget_module"]),
    ),
    (
        "r4_reimport",
        Expected::GapAt("elab \"atk_reimport\"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "r5_check",
        Expected::GapAt("elab \"atk_p \"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "r6_macro",
        Expected::GapAt("macro \"atk_n\"", &[IN_FORCE, "code on the right side"]),
    ),
    (
        "r7_variable",
        Expected::GapAt("elab \"atk_var\"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "s2_more",
        Expected::GapAt("@[delab app.AtkD.f]", &[IN_FORCE, "delab"]),
    ),
    (
        "guard_check",
        Expected::GapAt("elab \"abG\"", &[IN_FORCE, "elaborator"]),
    ),
    (
        "doors",
        Expected::GapAt("def d5", &[RUN_AT, "nativeDecide"]),
    ),
];

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// The first gap of a run.
fn gap_of(run: &FileOutput) -> Option<StateGap> {
    run.commands
        .last()
        .map_or(&run.header.after, |c| &c.after)
        .unknown
        .clone()
}

/// The index of the first command whose source starts with `prefix` (`usize::MAX` for `""`,
/// the header).
fn index_of(run: &FileOutput, text: &str, prefix: &str) -> Option<usize> {
    if prefix.is_empty() {
        return Some(usize::MAX);
    }
    run.commands.iter().position(|c| {
        c.range.is_some_and(|(start, _)| {
            text.get(run.clamped_byte_offset(start)..)
                .is_some_and(|t| t.starts_with(prefix))
        })
    })
}

/// Checks the status of one run; returns the index of the expected gap (`None`: known).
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
                g.command_index.unwrap_or(usize::MAX) == at
                    && words.iter().all(|w| cause.contains(w))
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

/// Compares the trees with Lean's up to the gap (inclusive); a gap at the header (`usize::MAX`)
/// leaves no command known (imported code ran before the first command: `use_import`'s
/// `uctkInit` is a token in Lean), so nothing is compared.
fn compare_trees(
    id: &str,
    run: &FileOutput,
    gold: &Path,
    upto: Option<usize>,
    out: &mut Vec<String>,
) {
    if upto == Some(usize::MAX) {
        return;
    }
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
    // After a gap the port claims nothing, so a different command count there is no
    // difference (`u_kind_name`: the port has no parser for Lean's third command).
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
        // A command whose parse ran user code (step S4k, `EngineGap::UserCodeAtParse`): its
        // own tree is not claimed.
        if matches!(
            step.output.gap,
            Some(oxilean_syntax::parser::EngineGap::UserCodeAtParse { .. })
        ) {
            continue;
        }
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push(format!("{id}: c{i}: tree\nours {printed}\nlean {tree}"));
        }
    }
}

/// The runs of the modules, the importers and the decision's fixtures.
fn runs(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> (Vec<ModuleSummary>, Vec<String>) {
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
    let frontend = frontend_of(summaries.clone());
    for (id, exp) in IMPORTERS {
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
    for (id, exp) in DECISION {
        let text = read(&dir().join("decision").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        check_status(id, &run, &text, *exp, &mut out);
    }
    (summaries, out)
}

/// **The gate**: every file is known exactly where Lean ran no code from outside the toolchain,
/// with Lean's trees, and the first gap is the named registration or door.
#[test]
fn rule_e_follows_lean() {
    let (summaries, d) = runs(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "differences:\n{}", d.join("\n"));
    // `UcAuto` records the tactic kinds of its `by` default, and its summary reads back.
    let auto = summaries.first().expect("the summary of UcAuto");
    assert!(auto
        .auto_tactic_kinds
        .as_ref()
        .is_some_and(|k| k.contains(&Name::dotted("Lean.Parser.Tactic.nativeDecide"))));
    // `Uc.M` names the attribute its initializer registers (D4.1).
    let uc = summaries.get(1).expect("the summary of Uc.M");
    assert_eq!(
        uc.attributes_defined
            .as_ref()
            .map(|a| a.iter().map(|d| d.attr.to_string()).collect::<Vec<_>>()),
        Some(vec!["uc_tk".to_owned()])
    );
    let text = auto.to_json().expect("serializes");
    assert_eq!(ModuleSummary::from_json(&text).as_ref(), Ok(auto));
}

/// The importer of `UcAuto` is the header gap through the closure's `auto_tactic_kinds`.
#[test]
fn imported_by_default_is_a_header_door() {
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    let frontend = Frontend::new(layered(summaries));
    let run = frontend.parse_file("import UcAuto\ndef y := 1\n", &FileConfig::plain("I.lean"));
    let gap = run.header.after.unknown.expect("a header gap");
    assert!(
        gap.command_index.is_none() && format!("{:?}", gap.cause).contains(RUN_AT),
        "{gap:?}"
    );
}

/// The trees of a run against Lean's record of the file: the indices of the commands whose
/// tree differs (every command compared).
fn tree_differences(run: &FileOutput, gold: &Path) -> Vec<usize> {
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
    let mut out: Vec<usize> = commands
        .iter()
        .zip(ran.iter())
        .enumerate()
        .filter(|(_, (c, step))| {
            c["tree"].as_str().unwrap_or_default() != print(&step.output.syntax)
        })
        .map(|(i, _)| i)
        .collect();
    if commands.len() != ran.len() {
        out.push(usize::MAX);
    }
    out
}

/// The summaries of [`MODULES`] made under the opt-in Assumed.
fn assumed_summaries() -> Vec<ModuleSummary> {
    let mut summaries = Vec::new();
    for (path, module, _) in MODULES {
        let frontend = Frontend::new(layered(summaries.clone())).assume_user_code(true);
        let text = read(&dir().join("src").join(format!("{path}.lean")));
        let mut config = FileConfig::plain(&format!("{path}.lean"));
        config.main_module = Name::dotted(module);
        summaries.push(ModuleSummary::of_run(&frontend.parse_file(&text, &config)));
    }
    summaries
}

/// One importer of `use/` run by `frontend`.
fn run_use(frontend: &Frontend, id: &str) -> FileOutput {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

/// **The opt-in Assumed against real Lean** (step S4j; decision D3.5, D6.1): what Assumed
/// means is fixed here by fixtures Lean answered.
/// - `as_inert_attr` (D6.1's `use_attr` with `add := fun _ _ _ => pure ()`): Assumed from the
///   header on, and every tree is Lean's (the assumption holds; Lean's output shows the
///   attribute ran and `uctkAttr` stayed an identifier);
/// - `use_attr` (the decision's probe, `uc_tk`'s `add` adds the token `uctkAttr`): the
///   assumption is FALSE; the state is Assumed all the same, and the port's tree of the
///   `#check uctkAttr` after `@[uc_tk]` differs from Lean's (Lean: "unexpected token
///   'uctkAttr'"). Assumed claims nothing more than its name says;
/// - `as_import`: the importer of `Uc.AsmMod`, whose summary made under the opt-in is
///   `Assumed`: `UserCodeAssumed` naming the import under the opt-in, with Lean's trees;
///   `ImportedSummaryPartial` without it;
/// - `as_real_after`: Assumed at the header (the inert attribute's stored `add`), then the
///   file's own elaborator runs on `as_e`, whose effect the port does not follow: the real gap
///   `ElabCommandEffectUnknown` replaces the assumed cause (the first real gap wins), and the
///   trees up to it are Lean's.
#[test]
fn assumed_follows_lean() {
    use oxilean_syntax::frontend::summary::SummaryStatus;
    use oxilean_syntax::frontend::{AssumedUserCode, CommandStatus, StateGapCause};
    let summaries = assumed_summaries();
    let asm = summaries
        .iter()
        .find(|s| s.module == Name::dotted("Uc.AsmMod"))
        .expect("Uc.AsmMod");
    assert!(asm.assumed_user_code);
    assert!(
        matches!(&asm.status, SummaryStatus::Assumed { first_command: Some(2), entry } if entry.contains("Lean.Parser.Command.eval")),
        "{:?}",
        asm.status
    );
    let trusting = Frontend::new(layered(summaries.clone())).assume_user_code(true);
    let plain = Frontend::new(layered(summaries));
    let gold = |id: &str| dir().join("gold").join(format!("{id}.jsonl"));
    let all_assumed = |run: &FileOutput| {
        std::iter::once(&run.header.after)
            .chain(run.commands.iter().map(|c| &c.after))
            .all(|s| matches!(s.status(), CommandStatus::Assumed(_)))
    };
    // The assumption holds: Assumed, and Lean's trees.
    let run = run_use(&trusting, "as_inert_attr");
    assert!(all_assumed(&run), "{:?}", run.header.after.unknown);
    assert_eq!(
        tree_differences(&run, &gold("as_inert_attr")),
        Vec::<usize>::new()
    );
    // The assumption is false: Assumed all the same, and the tree differs from Lean's.
    let run = run_use(&trusting, "use_attr");
    assert!(all_assumed(&run), "{:?}", run.header.after.unknown);
    let differ = tree_differences(&run, &gold("use_attr"));
    let text = read(&dir().join("use").join("use_attr.lean"));
    let second_check = run
        .commands
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.range.is_some_and(|(start, _)| {
                text.get(run.clamped_byte_offset(start)..)
                    .is_some_and(|t| t.starts_with("#check uctkAttr"))
            })
        })
        .map(|(i, _)| i)
        .nth(1)
        .expect("the second `#check uctkAttr`");
    assert!(differ.contains(&second_check), "{differ:?}");
    assert!(matches!(
        run.commands[second_check].after.status(),
        CommandStatus::Assumed(_)
    ));
    // The importer of an Assumed module, with and without the opt-in.
    let run = run_use(&trusting, "as_import");
    match run.header.after.status() {
        CommandStatus::Assumed(g) => assert!(
            matches!(&g.cause, StateGapCause::UserCodeAssumed { first: AssumedUserCode::ImportedAssumed { module, .. }, .. } if *module == Name::dotted("Uc.AsmMod")),
            "{g:?}"
        ),
        other => panic!("as_import: {other:?}"),
    }
    assert_eq!(
        tree_differences(&run, &gold("as_import")),
        Vec::<usize>::new()
    );
    let run = run_use(&plain, "as_import");
    match run.header.after.status() {
        CommandStatus::Gap(g) => assert!(
            matches!(&g.cause, StateGapCause::ImportedSummaryPartial { module, cause } if *module == Name::dotted("Uc.AsmMod") && cause.starts_with("UserCodeAssumed")),
            "{g:?}"
        ),
        other => panic!("as_import without the opt-in: {other:?}"),
    }
    // A real gap after an assumed one: the real gap wins.
    let run = run_use(&trusting, "as_real_after");
    assert!(matches!(
        run.header.after.status(),
        CommandStatus::Assumed(_)
    ));
    let text = read(&dir().join("use").join("as_real_after.lean"));
    let at = index_of(&run, &text, "as_e\n").expect("the use of `as_e`");
    for (i, c) in run.commands.iter().enumerate() {
        match c.after.status() {
            CommandStatus::Assumed(_) if i < at => {}
            CommandStatus::Gap(g) if i >= at => assert!(
                g.command_index == Some(at)
                    && matches!(g.cause, StateGapCause::ElabCommandEffectUnknown(_)),
                "{g:?}"
            ),
            other => panic!("as_real_after c{i}: {other:?}"),
        }
    }
    let differ = tree_differences(&run, &gold("as_real_after"));
    assert!(differ.iter().all(|i| *i > at), "{differ:?}");
    // Step S4t, entry 2: the importer whose `deriving` clause runs the handler `Uc.Hd`
    // registered is Assumed from the header under the opt-in, naming `Uc.Hd`; the assumption
    // is false (Lean's handler registers `tkH`), so the tree of `#check tkH` differs.
    let run = run_use(&trusting, "drv_handler");
    match run.header.after.status() {
        CommandStatus::Assumed(g) => assert!(format!("{g:?}").contains("Uc.Hd"), "{g:?}"),
        other => panic!("drv_handler: {other:?}"),
    }
    assert!(all_assumed(&run), "{:?}", run.header.after.unknown);
}

/// The files each planted fault must make differ (by file name).
#[cfg(feature = "instrument-faults")]
fn caught_by(fault: oxilean_syntax::frontend::FrontendFault) -> std::collections::BTreeSet<String> {
    let (_, d) = runs(&|s| Frontend::new(layered(s)).with_fault(fault));
    d.iter()
        .filter_map(|l| l.split_once(':').map(|(f, _)| f.to_owned()))
        .collect()
}

/// The planted faults of the step (decision D6.2 and the narrowing K1/K2): each is caught by
/// the fixtures named.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_rule_e_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    for (fault, files) in [
        (
            FrontendFault::UserCodeInForceIgnored,
            // `r3_widget` catches it again since step S4p (S4o had moved its first gap to the
            // plain context's foreign instance before the attribute).
            &[
                "r2_simproc",
                "r3_widget",
                "r7_variable",
                "t2_io",
                "p2_g",
                "p2_t",
                "u_autoparam",
                "u_deprecated_syntax",
            ][..],
        ),
        // D6.2 names `guard_check` as the catcher of `DoorKindIgnored`; its first gap is the
        // `elab` registration before the `#guard` (InForce, not RunAt), so the fault does not
        // move it. The catchers are the files whose first gap is a door: `doors` (D5),
        // `p2_k`, `u_decide_user`, `UcAuto` and its importer `u_auto_import`.
        (
            FrontendFault::DoorKindIgnored,
            &["doors", "p2_k", "UcAuto", "u_decide_user", "u_auto_import"][..],
        ),
        // Step S4l, entry 7: `bp_code` and `bp_door` (finding R2A-F1) catch them on a
        // `binder_predicate` right side too.
        (
            FrontendFault::TemplateExemptionTooWide,
            &["r6_macro", "bp_code"][..],
        ),
        (
            FrontendFault::TemplateWithDoorExempt,
            &["p2_g", "p2_t", "bp_door"][..],
        ),
        // Step S4k: the condition `quot-parser-decl` never C.
        (
            FrontendFault::QuotParserDeclIgnored,
            &[
                "dq_user",
                "dq_parse_time",
                "dq6_open_in",
                "dq6_private",
                "dq6_descr_parser",
                "dq_open_in_scope",
            ][..],
        ),
        // Step S4l, entry 1 (`AttrMacrosIgnored`, the attribute named from the node as parsed) is
        // caught in `tests/frontend_rule_attributes_lean.rs`: here the rules are gaps themselves.
        // Step S4l, entry 5 (b): the in-force markers of a rule's right side not looked for.
        (
            FrontendFault::RhsMarkersIgnored,
            &["ap_macro", "ap_imported", "Uc.ApRule"][..],
        ),
        // Step S4l: the undecided candidates dropped (the hole of finding A2). `dq7_notype`
        // does not catch it: the port reads `def pInf := ident` as a parser constant of its
        // table (a door since step S4k).
        (
            FrontendFault::UndecidedParserCandidatesIgnored,
            &["dq7_opaque", "dq7_at", "dq7_asc", "dq7_imported"][..],
        ),
        // Step S4m, entry 2: the section variables of a declaration's scope not looked at
        // (`sv_inst` does not catch it: its quotation is a door either way, for a compiled
        // user parser or for an undecided candidate). Since step S4n `sv_type` does not
        // either: the plain context's other checks give its `syntax` the same gap whether or
        // not the declaration was doubted. `sv_shadow` and `sv_in` catch it (asserted below);
        // `sv_unused` was the channel-I gap from step S4n to entry 2 of step S4p and is not
        // asserted (it names no variable: the fault changes nothing there).
        (
            FrontendFault::SectionVarsIgnored,
            &["sv_shadow", "sv_in"][..],
        ),
        // Step S4s, entry 0: the `deriving` clause and command counted as unknown again.
        (
            FrontendFault::DerivingCountedUnknown,
            &["drv_def_tostring", "drv_no_handler", "drv_clause_inst"][..],
        ),
        // Step S4t, entry 2: the `registerDerivingHandler` registration dropped (only it).
        (
            FrontendFault::DerivingHandlerRegistrationDropped,
            &["drv_handler"][..],
        ),
    ] {
        let caught = caught_by(fault);
        for f in files {
            assert!(
                caught.contains(*f),
                "{fault:?} not caught by {f}: {caught:?}"
            );
        }
    }
}

/// The fixtures whose answer by real Lean is not the same in every run: each with the place that
/// varies, in all its forms, the recorded one first. Their user code replaces a parser alias of the
/// whole process at a time of its own, while Lean already reads the commands behind it. All other
/// lines, and the answers to every other fixture of this file, were the same in ten runs.
const VARYING: &[(&str, &[&[&str]])] = &[
    // The linter of `Uc.M`: `#check ucn1 abc` is read with the old alias `num` and
    // `#check ucn1 3` with the new one, or the other way round.
    (
        "use_lint",
        &[
            &[
                "use_lint.lean:11:7: error: elaboration function for `termUcn1_` has not been implemented",
                "  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)",
                "use_lint.lean:12:11: error: unexpected token; expected identifier",
            ],
            &[
                "use_lint.lean:11:11: error: unexpected identifier; expected numeral",
                "use_lint.lean:12:7: error: elaboration function for `termUcn1_` has not been implemented",
                "  ucn1 3",
            ],
        ],
    ),
    // The delaborator of C1 runs when the message of `#check AtkD.f 1` is formatted: the alias
    // `char` is the new one for `atkd2` and `atkd3`, for `atkd3` alone, or for neither.
    (
        "s2_more",
        &[
            &[
                "s2_more.lean:15:7: error: elaboration function for `termAtkd2_` has not been implemented",
                "  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)",
                "s2_more.lean:19:7: error: elaboration function for `termAtkd3_` has not been implemented",
                "  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)",
            ],
            &[
                "s2_more.lean:15:12: error: unexpected identifier; expected character literal",
                "s2_more.lean:19:7: error: elaboration function for `termAtkd3_` has not been implemented",
                "  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)",
            ],
            &[
                "s2_more.lean:15:12: error: unexpected identifier; expected character literal",
                "s2_more.lean:19:12: error: unexpected identifier; expected character literal",
            ],
        ],
    ),
    // The tactic in the proof of `t1`, which is elaborated beside the next commands: `ucq` has the
    // new alias `num` or the old one.
    (
        "t2_io",
        &[
            &[
                "t2_io.lean:11:7: error: elaboration function for `termUcq_` has not been implemented",
                "  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)",
            ],
            &["t2_io.lean:11:10: error: unexpected identifier; expected numeral"],
        ],
    ),
];

/// The lines of real Lean's answer to the fixture `id`, with a mark in the place that varies
/// ([`VARYING`]); `None` unless exactly one of its forms stands there whole, once.
fn settled(id: &str, lines: &[&str]) -> Option<Vec<String>> {
    let owned = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect();
    let Some((_, forms)) = VARYING.iter().find(|(varying, _)| *varying == id) else {
        return Some(owned(lines));
    };
    let mut places = forms.iter().flat_map(|form| {
        let starts = (0..lines.len()).filter(|i| lines[*i..].starts_with(form));
        starts.map(|i| (i, i + form.len()))
    });
    let (start, end) = places.next()?;
    if places.next().is_some() {
        return None;
    }
    Some(owned(
        &[&lines[..start], &["(one of the forms)"], &lines[end..]].concat(),
    ))
}

#[test]
fn an_answer_that_varies_has_exactly_one_of_its_forms() {
    for (id, forms) in VARYING {
        let decision = DECISION.iter().any(|(d, _)| d == id);
        let folder = dir().join(if decision { "decision/lean" } else { "lean" });
        let text = read(&folder.join(format!("{id}.txt")));
        let record: Vec<&str> = text.lines().collect();
        let recorded = forms[0];
        let place = (0..record.len()).find(|i| record[*i..].starts_with(recorded));
        let (before, rest) = record.split_at(place.expect("the record has the first form"));
        let after = &rest[recorded.len()..];
        let with = |form: &[&str]| settled(id, &[before, form, after].concat());
        let answer = with(recorded);
        assert!(answer.is_some(), "{id}: {record:?}");
        assert_eq!(with(&[]), None, "{id}: no form");
        for form in *forms {
            assert_eq!(with(form), answer, "{id}");
            assert_eq!(with(&[*form, recorded].concat()), None, "{id}: two");
            for left_out in 0..form.len() {
                let part = [&form[..left_out], &form[left_out + 1..]].concat();
                assert_eq!(with(&part), None, "{id}: without line {left_out}");
            }
        }
        // A line of another form beside a whole one is a difference.
        for other in &forms[1..] {
            let mixed = with(&[recorded, &other[..1]].concat());
            assert_ne!(mixed, answer, "{id}: a line of another form");
        }
    }
}

/// The regeneration: real Lean builds `UcAuto` (below `std::env::temp_dir()`) and answers every
/// importer and decision fixture with the recorded output.
#[test]
fn usercode_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let build = std::env::temp_dir().join(format!("oxilean-w11-usercode-{}", std::process::id()));
    std::fs::create_dir_all(&build).expect("the build directory");
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    for (path, _, _) in MODULES {
        if let Some(parent) = build.join(path).parent() {
            std::fs::create_dir_all(parent).expect("the build directory");
        }
        let status = common::lean_command(&lean)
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
    let files = IMPORTERS
        .iter()
        .map(|(id, _)| (dir().join("use"), dir().join("lean"), *id))
        .chain(DECISION.iter().map(|(id, _)| {
            (
                dir().join("decision"),
                dir().join("decision").join("lean"),
                *id,
            )
        }));
    for (src, recorded_dir, id) in files {
        let output = common::lean_command(&lean)
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(&src)
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&recorded_dir.join(format!("{id}.txt")));
        let answer = |text: &str| -> Vec<String> {
            let kept = text.trim_end().lines().filter(|l| !l.starts_with("rc="));
            let lines: Vec<&str> = kept.collect();
            settled(id, &lines)
                .unwrap_or_else(|| panic!("{id}: not one of its forms, once:\n{text}"))
        };
        assert_eq!(
            answer(&text),
            answer(&recorded),
            "{id}: lean's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}
