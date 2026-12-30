//! **The rules in force** (step S4w, part B, package 9; entries S4w-44 and S4w-45), checked
//! against real Lean's answers. The file's macro and elaborator entries are a model of Lean's
//! two scoped extensions `macroAttribute` and `commandElabAttribute`
//! (`oxilean_syntax::frontend::rules`), and three rules say where an entry stands:
//!
//! - **R-9a** (S4w-44): a `local` entry added behind `end_local_scope` (the middle of every
//!   `C₁ in C₂`, a namespaced declaration) stands at every level whose flag `delimitsLocal`
//!   is cleared and at the first one below: it survives the `end`
//!   (`Lean/ScopedEnvExtension.lean`, lines 246-255 and 275-281);
//! - **R-9b** (S4w-45): a `scoped` entry stands where its namespace is active, and an
//!   activation folds the namespace's entries in as the newest (lines 135-153 and 305-322);
//!   the rule of a `scoped macro` is GLOBAL (`Lean/Elab/Macro.lean`, lines 32-36);
//! - **R-9c**: an activation sets a level's flag again exactly when the extension has scoped
//!   entries for the namespace, which the port does not know; the flag is in DOUBT, and a
//!   local rule whose levels a doubted flag decides is the gap `RulesScopeInDoubt` at its
//!   command.
//!
//! **Macros written as Lean code** (`@[macro k] def f : Macro := …`, `attribute [macro k] f`)
//! are user code in force from their attribute on (fix turn 6: `tests/frontend_macro_code_lean.rs`;
//! the port ran the bodies of a closed set until then, and the rules R-9d and R-9f and the
//! clauses E1 to E4 of fix turn 5, which said where a body may be run, are gone with it). So a
//! row of [`ROWS`] that has such a macro is the gap `MACRO_CODE` there, and what its rule
//! decides behind the attribute is compared in the opt-in run ([`OPT_IN`]).
//!
//! Inputs: `tests/fixtures/frontend/plain/use/p9_*.lean` and the inputs `a1`..`a6` of the
//! check that found the entries (their names of the record, so that Lean's saved answers
//! stand byte for byte); Lean's output in `lean/`. How a row shows a rule: the command the
//! rule decides declares the notation `zzold` or `zznew`, and `example (zzold : Nat) …` is
//! a parse error exactly where that token exists. What is compared, per row:
//!
//! - the status (known to the end, or the first gap at its command with its cause);
//! - for a file known to the end, EVERY error line of Lean against the port's errors (a
//!   message of the port's parser equal in place and text; an error the effect predicts,
//!   "elaboration function … has not been implemented", equal in text, at the command).
//!
//! **The module pairs** (fix turn 1, F-2; `PAIRS`): the rule of a `local elab`, and a global
//! `macro_rules` / `elab_rules` on a `local syntax`, is a GLOBAL entry on a kind that is
//! private to the module (`mkPrivateName`, `Lean/Elab/Syntax.lean`, `elabSyntax`), so the
//! summary records the rule and not the syntax. Such a rule is no rule on a toolchain kind
//! (`ImportedRules::foreign_rule`): the importer's own parser definition and `syntax` stay
//! known (`src/P9LsMr.lean` + `p9i_ls_mr` in the default run; `P9LsEr`, `P9LeT`, `P9LeTac`
//! with their importers in the opt-in run, an elaborator being user code), and an importer's
//! node of the private kind, made by a macro of the module, still finds the rule
//! (`P9LeCmd` + `p9i_le_cmd`). The port runs each module itself and reads its own summary.
//!
//! **The arms of `definer_rule_scope`** (fix turn 1, F-3): `p9_def_local_macro`,
//! `p9_def_local_elab`, `p9_def_scoped_elab`, and `p9_def_all` with every definer in one file,
//! whose summary `the_summary_records_the_rule_of_each_definer` reads.
//!
//! **Rows over several modules** (`CHAINS`): two routes of finding T4-3 that the port alone had
//! found (a foreign rule, and an instance `Pure MacroM`, of a module that the defining module
//! imports PRIVATELY: `t3g_use`, `t3j_use`, three modules each), and an `elab` in a quotation of
//! macro code (`t4_m_elab`). The first is real: in real Lean's answer to `t3g_use` the word
//! `zzmid2` is a token (10:9), so the rule of `T3C` rewrote the body. The second is not: real
//! Lean refuses the module `T3J` (`REFUSED_MODULE`), so its importer has no answer, and that row
//! holds only that the port, which does not see the refusal, has the gap. In the third the name
//! of the category gets macro scopes and Lean says "unsupported syntax category" (8:0).
//!
//! **Fix turn 5** (the findings F-1 to F-4 of the check of turn 4; the rows `t5*`): the name of
//! an attribute is compared without its macro scopes (`t5b_scoped_name`, `t5b_sib`,
//! `t5_attrname`, `t5_unerase`); a pattern variable below a quotation inside the pattern is a
//! door (`t5a_patmr`); a quotation is one of the toolchain's kinds (`t5_quotkind2`). Its other
//! rows have code in a macro, which Lean fired where the port did not look: they hold the
//! attribute's gap now.
//!
//! No row has a goldparse record: the trees are not compared here (the status and the
//! errors are). `rules_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped
//! without it).

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::api::Severity;
use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryScope};
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use plain_support::{check_status, dir, gap_of, layered, read, Expected};

const MNE: &str = "MacroNotExpanded";
const DOUBT: &str = "RulesScopeInDoubt";
const USER_CODE: &str = "UserCodeInForce";
const EFFECT: &str = "ElabCommandEffectUnknown";

/// The gap at a `macro` attribute (fix turn 6): a macro written as Lean code is user code in
/// force from its attribute on.
const MACRO_CODE: &[&str] = &[USER_CODE, "attr: `macro,"];

/// The gap of rule R-9c at the command that adds the local macro rule.
const MACRO_DOUBT: Expected = Expected::GapAt(
    "open Nat in both! open Zz",
    &[DOUBT, "`macro`", "commandFoo1"],
);
/// The same for a local elaborator rule (opt-in: by default the rule is user code in force).
const ELAB_DOUBT: Expected = Expected::GapAt(
    "open Nat in both! open ZzN local elab_rules",
    &[DOUBT, "`command_elab`", "zza"],
);
/// A local elaborator rule behind `in` whose command is user code in force (default run).
const ELAB_RULE_IN: Expected = Expected::GapAt(
    "open Nat in both! open ZzN local elab_rules",
    &[USER_CODE, "elab_rules"],
);
/// A scoped `elab_rules` rule: user code in force at its command (default run).
const SCOPED_ELAB_RULE: Expected = Expected::GapAt("scoped elab_rules", &[USER_CODE, "elab_rules"]);

/// Every row of the default run: (input, the port's expected status). Lean's answer stands
/// beside each row in words; the file `lean/<input>.txt` holds it. `MACRO_CODE`: the row's
/// `macro` attribute is the gap, whatever the words beside it say of the rule it was written
/// for (that part is read in [`OPT_IN`]).
const ROWS: &[(&str, Expected)] = &[
    // --- the rule of a `scoped macro` is global (the guard of rule R-9b's first clause).
    // Lean: 6:9 `zzold` (the macro runs outside its namespace).
    ("a1_scoped_gone", Expected::Known),
    // Lean: 7:9 `zzold`.
    ("a2_scoped_quot", Expected::Known),
    // --- S4w-44: a local rule behind `end_local_scope`.
    // Lean: 6:9 `zznew` (the local rule survives the `end` and is tried first). The port
    // holds two macro entries for the kind and does not run a `macro_rules` rule: the gap at
    // the use. Before the package: KNOWN with `zzold` (the wrong known state).
    (
        "a3_local_in",
        Expected::GapAt("foo1", &[MNE, "commandFoo1"]),
    ),
    (
        "a4_local_in_list",
        Expected::GapAt("both! open Nat in local", &[MNE, "commandFoo1"]),
    ),
    // Lean: 4:9 `zznew`. A local rule of a toolchain kind: the gap at the command.
    (
        "a5_local_in_foreign",
        Expected::GapAt("both! open Nat in local", &[EFFECT, "print"]),
    ),
    (
        "p9_local_mr_own",
        Expected::GapAt("foo1", &[MNE, "commandFoo1"]),
    ),
    (
        "p9_local_mr_toolchain",
        Expected::GapAt("#print \"f\"", &[EFFECT, "print"]),
    ),
    // Lean: 4:9 `zznew`: `local macro` behind `in`: the syntax is local and gone, the rule is
    // local and stays; the token of the kind is gone, so the command is not asked again.
    // Before the package: KNOWN with "elaboration function … has not been implemented".
    ("p9_local_macro", Expected::Known),
    // Lean: 7:9 `zzold`: `attribute [local macro k] f` behind `in`: the entry is in force
    // behind the `end`. Before: KNOWN, no elaborator.
    (
        "p9_attr_local_macro",
        Expected::GapAt(
            "open Nat in attribute [local macro zza] zzSetKind",
            MACRO_CODE,
        ),
    ),
    // Lean: 6:9 `zzold`: `@[local macro k] def N.f` is expanded to `namespace N …
    // end_local_scope 1 … end N`. Before: KNOWN, no elaborator.
    (
        "p9_namespaced_decl",
        Expected::GapAt("@[local macro zza] def ZzM.zzSetKind", MACRO_CODE),
    ),
    // Lean: 6:9 `zzold`: the same with two components (`end_local_scope 2`).
    (
        "p9_namespaced_two",
        Expected::GapAt("@[local macro zza] def ZzM.ZzK.zzSetKind", MACRO_CODE),
    ),
    // Lean: 7:9 `zznew`, 8:9 `zzold`: `C₁ in C₂ in R` inside a section: the rule reaches the
    // section's level and ends with it. The use inside the section: two entries, the gap.
    (
        "p9_nested_in",
        Expected::GapAt("foo1", &[MNE, "commandFoo1"]),
    ),
    // Lean: 4:9 `zzold` only: a section opened behind `end_local_scope` delimits again
    // (`pushScope`, line 232).
    ("p9_push_resets", Expected::Known),
    // Lean: 6:9, 6:9, 7:9 `zznew`: the elaborator extension has the same stack; the port
    // names the user code at the command (default run).
    (
        "p9_local_elab",
        Expected::GapAt("open Nat in local elab", &[USER_CODE]),
    ),
    (
        "p9_local_elab_rules",
        Expected::GapAt("open Nat in local elab_rules", &[USER_CODE, "elab_rules"]),
    ),
    (
        "p9_attr_local_elab",
        Expected::GapAt(
            "open Nat in attribute [local command_elab",
            &[USER_CODE, "zzEl"],
        ),
    ),
    // Lean: 8:9 `zzold`: an erasure behind `in` ends with the `end` (the top level only).
    // The erasing command behind `in` is the landed gap.
    (
        "p9_erase_in",
        Expected::GapAt("attribute [macro zza] zzSetKind", MACRO_CODE),
    ),
    // --- R-9c: an activation behind `end_local_scope`.
    // Lean: 9:9 `zzold` (the namespace has a scoped MACRO rule: the flag is set again and the
    // local rule ends with the `end`). The port holds the scoped rule as opaque and cannot
    // say that Lean accepted it as an entry of this extension: the doubt.
    ("p9_reset_with", MACRO_DOUBT),
    // Lean: 9:9 `zzold` (the scoped rule is of a TERM kind: the same extension).
    ("p9_reset_term", MACRO_DOUBT),
    // Lean: 9:9 `zznew` (the namespace has no scoped entry: the flag stays cleared and the
    // local rule survives). Before the package: KNOWN with `zzold` (a wrong known state).
    ("p9_reset_without", MACRO_DOUBT),
    // Lean: 11:9 `zzold`: the namespace's scoped entry is a macro written as Lean code.
    (
        "p9_reset_code",
        Expected::GapAt("@[scoped macro zzq] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 12:9 `zznew`: the same activation, a local ELABORATOR rule: the reset of the
    // macro extension's flag says nothing about the elaborator extension's.
    (
        "p9_reset_code_elab",
        Expected::GapAt("@[scoped macro zzq] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 11:9 `zznew` (a scoped macro rule, a local elaborator rule: two flags).
    ("p9_reset_macro_only", ELAB_RULE_IN),
    // Lean: 12:9 `zznew`; 10:0 no elaborator. The scoped `elab_rules` is user code in force.
    ("p9_reset_elab_only", SCOPED_ELAB_RULE),
    ("p9_reset_elab_with", SCOPED_ELAB_RULE),
    // --- S4w-45: a scoped entry stands where its namespace is active.
    // Lean: 8:0 "elaboration function for `zza` has not been implemented" (outside the
    // namespace). Before the package: KNOWN with `zzold` (the wrong known state).
    (
        "a6_scoped_code",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    (
        "p9_sc_outside",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 8:9 `zzold` (inside the namespace).
    (
        "p9_sc_inside",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 9:9 `zzold` (`open N`).
    (
        "p9_sc_open",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 9:9 `zzold` (`open scoped N`).
    (
        "p9_sc_open_scoped",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 8:9 `zzold` (`open N in <the command>`: the activation inside the command).
    (
        "p9_sc_open_in",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 8:0 no elaborator (the command behind `open N in …`: the activation ended).
    (
        "p9_sc_open_in_next",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 10:0 no elaborator (`open N` in a section, behind the section's `end`).
    (
        "p9_sc_section_end",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 10:9 `zzold` (the namespace entered again).
    (
        "p9_sc_reenter",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 9:0 and 11:0 no elaborator (`open N (x)`, `open N renaming` do not activate),
    // 15:9 `zzold` (`open N hiding` does).
    // The gap at the third use (line 14) of the opt-in run: `GAP_AT_INDEX`.
    (
        "p9_sc_open_forms",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // Lean: 5:0 no elaborator (a `scoped macro_rules` outside its namespace; the kind has no
    // entry in force). Before the package: a gap.
    ("p9_sc_rules_outside", Expected::Known),
    // Lean: prints `f`, no error (a scoped code macro on `#print`, used outside the
    // namespace: the toolchain's elaborator runs). Before the package: a gap.
    (
        "p9_sc_foreign_outside",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.print] def zzSetB",
            MACRO_CODE,
        ),
    ),
    // Lean: 7:0 no elaborator. The scoped `elab_rules` is user code in force (default run).
    ("p9_sc_elab_outside", SCOPED_ELAB_RULE),
    // --- the order of an activated entry: two entries of a kind are a gap in the port; the
    // order is shown by the unit tests of `frontend::rules`.
    // Lean: 11:9 `zzold` (the activated scoped entry is newer than the global one).
    (
        "p9_sc_order_scoped_newer",
        Expected::GapAt("@[scoped macro zza] def zzSetB", MACRO_CODE),
    ),
    // Lean: 12:9 `zznew` (a global entry added after the activation is newer).
    (
        "p9_sc_order_global_newer",
        Expected::GapAt("@[scoped macro zza] def zzSetB", MACRO_CODE),
    ),
    // Lean: 10:9 `zzold` / 11:9 `zznew` (the same on a toolchain kind): the landed gap E3 at
    // the definition.
    (
        "p9_sc_order_foreign_scoped_newer",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.print] def zzSetB",
            MACRO_CODE,
        ),
    ),
    (
        "p9_sc_order_foreign_global_newer",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.print] def zzSetB",
            MACRO_CODE,
        ),
    ),
    // --- Lean: 10:9 `zznew` (the code is the LOCAL entry's, which ended with its section; the
    // older `macro_rules` rule answers). Before the package: KNOWN with `zzold` (a wrong known
    // state, found by this package).
    (
        "p9_attach_local",
        Expected::GapAt("@[local macro zza] def zzSetKind", MACRO_CODE),
    ),
    // --- the arms of `definer_rule_scope` (fix turn 1, F-3).
    // Lean: 5:0 no elaborator for the private kind, nothing at line 6: the rule of a `local
    // macro` is LOCAL and ends with its section (the node comes from a template made inside).
    ("p9_def_local_macro", Expected::Known),
    // Lean: 8:9 `zznew`: the rule of a `local elab` is GLOBAL and outlives its section; the
    // rule of a `scoped elab` is GLOBAL and in force outside its namespace. The commands are
    // user code in force (default run); the opt-in run reaches the use.
    (
        "p9_def_local_elab",
        Expected::GapAt("local elab", &[USER_CODE]),
    ),
    (
        "p9_def_scoped_elab",
        Expected::GapAt("scoped elab", &[USER_CODE]),
    ),
    // Lean: no error (every definer with every attribute kind is accepted).
    (
        "p9_def_all",
        Expected::GapAt("elab \"zze_g\"", &[USER_CODE]),
    ),
    // Fix turn 2 of the package. The inputs `n9_*` are the narrow check's, `q_*` the run
    // check's, with Lean's answers as those checks recorded them; `p9n_*` are the turn's.
    // Finding N-1: a definition Lean refuses adds no entry (a `noncomputable` one, a name a
    // toolchain constant has, in a `module` file one that is not `meta` or not public): the
    // attribute is the gap in each, and in the opt-in run the local rule behind the `open` is
    // in doubt.
    // Finding N-2, the written `end_local_scope` (`n9_els_*`): known.
    // The run check's rows: an outer level that has the namespace active (form w7), the
    // doubt at a `local macro` held at its command (form w3), a rule of `A.B` used in `A`,
    // `scoped` at the root (Lean's message about the attribute is not the port's to
    // predict: `UNMODELLED`), a local rule behind two `in`.
    // Finding N-3, the synthesized steps (`n9_syn_*`), and the control `p9n_syn_ctl`.
    (
        "n9_ctl",
        Expected::GapAt("@[scoped macro zzq] def zzF", MACRO_CODE),
    ),
    (
        "n9_ref_unsafe",
        Expected::GapAt("@[scoped macro zzq] private unsafe def zzF", MACRO_CODE),
    ),
    (
        "n9_new_all",
        Expected::GapAt(
            "open Nat in attribute [local macro zzq1] zzF1",
            &[USER_CODE],
        ),
    ),
    (
        "n9_run_noncomp",
        Expected::GapAt("@[macro zzq] noncomputable def zzF", MACRO_CODE),
    ),
    (
        "n9_run_declared",
        Expected::GapAt("@[macro zzq] def add", MACRO_CODE),
    ),
    (
        "n9_ref_noncomp_b",
        Expected::GapAt("@[scoped macro zzq] noncomputable def zzF", MACRO_CODE),
    ),
    (
        "n9_ref_declared_b",
        Expected::GapAt("@[scoped macro zzq] def add", MACRO_CODE),
    ),
    (
        "n9_module_all",
        Expected::GapAt("@[macro zzq1] def zzF1", MACRO_CODE),
    ),
    (
        "p9n_nc_section",
        Expected::GapAt("@[macro zzq] def zzF", MACRO_CODE),
    ),
    (
        "n9_els_rule_b",
        Expected::GapAt("attribute [local macro zza] zzSetKind", MACRO_CODE),
    ),
    ("n9_els_parser_b", Expected::Known),
    ("n9_els_macro", Expected::Known),
    ("n9_els_in", Expected::Known),
    (
        "q_w7_outer_active",
        Expected::GapAt("@[scoped macro zzq] def fa", MACRO_CODE),
    ),
    (
        "q_w3_definer_doubt",
        Expected::GapAt("open Nat in both! open ZzE local macro", &[DOUBT]),
    ),
    (
        "q_dotted_use_outer",
        Expected::GapAt("@[scoped macro zzq] def fa", MACRO_CODE),
    ),
    (
        "q_root_scoped",
        Expected::GapAt("@[scoped macro zzq] def fa", MACRO_CODE),
    ),
    ("q_in_two", Expected::GapAt("foo1", &[MNE])),
    (
        "n9_syn_end",
        Expected::GapAt("open Nat in #check 1", &[EFFECT, "Command.end"]),
    ),
    (
        "n9_syn_scoped",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.section] def zzF",
            MACRO_CODE,
        ),
    ),
    (
        "n9_syn_mutual",
        Expected::GapAt("@[macro Lean.Parser.Command.namespace] def zzF", MACRO_CODE),
    ),
    (
        "n9_syn_ns",
        Expected::GapAt("@[macro Lean.Parser.Command.namespace] def zzF", MACRO_CODE),
    ),
    // The scoped rule on `section` out of force at the step: the step names nothing (known in
    // the opt-in run).
    (
        "p9n_syn_ctl",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.section] def zzF",
            MACRO_CODE,
        ),
    ),
    // Fix turn 3 (findings T-1, T-5 of the re-check): the commands `expandMutualPreamble`,
    // `expandMutualNamespace` and `expandMutualElement` make ask the rules of their moment.
    // The inner `mutual` behind the preamble's `open ZzN` (Lean: the scoped macro runs).
    (
        "t2_d_inner",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.mutual] def zzF",
            MACRO_CODE,
        ),
    ),
    // The inner `mutual` inside the common namespace.
    (
        "t2_d_innerns",
        Expected::GapAt(
            "@[scoped macro Lean.Parser.Command.mutual] def zzF",
            MACRO_CODE,
        ),
    ),
    // The preamble's `end` and `section`.
    (
        "t2_d_preamble",
        Expected::GapAt("mutual", &[EFFECT, "Command.end"]),
    ),
    (
        "t2_d_presec",
        Expected::GapAt("@[macro Lean.Parser.Command.section] def zzF", MACRO_CODE),
    ),
    // A scoped `macro_rules (kind := mutual) | _ => …` that the preamble's `open ZzN` would
    // put in force: Lean refuses the rule itself (4:0, the alternative `_` is no quotation);
    // the port keeps an opaque rule and names the gap at the inner `mutual`.
    (
        "t2_s_scopedmr",
        Expected::GapAt("mutual", &[EFFECT, "Command.mutual"]),
    ),
    // Fix turn 3 (finding T-7): the `mutual` Lean makes of an inductive's computed fields
    // (real Lean: the macro on `mutual` takes it, 11:9).
    (
        "t3_s_cf",
        Expected::GapAt("@[macro Lean.Parser.Command.mutual] def zzF", MACRO_CODE),
    ),
    // The controls: a preamble, a common namespace, and no rule on these kinds.
    ("t3_ctl_pre", Expected::Known),
    ("t3_ctl_ns", Expected::Known),
    // Fix turn 3 (finding T-2): what a body names in a `module` file decides whether Lean takes
    // the definition; no question any more: the attribute is the gap.
    (
        "t2_b3_priv",
        Expected::GapAt("@[macro zzq1] public meta def zzF1", MACRO_CODE),
    ),
    (
        "t2_b3_syn",
        Expected::GapAt("@[macro zzq1] public meta def zzF1", MACRO_CODE),
    ),
    (
        "t2_b3_pub",
        Expected::GapAt("@[macro zzq1] public meta def zzF1", MACRO_CODE),
    ),
    (
        "t2_b3_both",
        Expected::GapAt("@[macro zzq1] public meta def zzF1", MACRO_CODE),
    ),
    (
        "t2_b3_meta",
        Expected::GapAt("@[macro zzq1] public meta def zzF1", MACRO_CODE),
    ),
    // Fix turn 3 (finding T-3): the definition's context decides what Lean compiles
    // (`set_option maxRecDepth 5 in`, `variable [Pure MacroM]`): the same.
    (
        "t2_b4_maxrec",
        Expected::GapAt("attribute [macro zzq1] zzF1", &[USER_CODE]),
    ),
    (
        "t2_b4_varinst",
        Expected::GapAt("attribute [macro zzq1] zzF1", &[USER_CODE]),
    ),
    // Fix turn 4 (finding T4-1): code with a door in a quotation (Lean: the token `zzold` of
    // the `by_elab` / `run_tac` exists after the use).
    (
        "t3c_a_own",
        Expected::GapAt("@[macro zzt] def zzF", &[USER_CODE]),
    ),
    (
        "t3c_a_tac",
        Expected::GapAt("attribute [local macro zzt] zzF", &[USER_CODE]),
    ),
    // The form without any quotation: `setKind s `Lean.byElab` (Lean: 6:9, the token exists).
    (
        "t3c_a_setkind",
        Expected::GapAt("@[macro zzt2] def zzG2", &[USER_CODE]),
    ),
    // Fix turn 4 (finding T4-4): a `module` file that is `prelude` with `Init.Prelude` only.
    // Lean refuses both definitions (8:22, 11:21) and line 14 is "not implemented".
    (
        "t3b1_prelude",
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    // Fix turn 5 (findings F-1 to F-4 of the check of turn 4): Lean fires the code in a term,
    // on an attribute's node, on a configuration item, and the port asked nothing of what it
    // makes:
    // Lean 6:33 and 7:0 (`t5a_attr`), 16:9 (`t5a_native`), 16:7 (`t5a_native2`), 6:9 the token
    // of the `by_elab` (`t5a_unquote`). Before the turn: KNOWN in all four.
    ("t5a_attr", Expected::GapAt("@[macro zztk]", &[USER_CODE])),
    ("t5a_native", Expected::GapAt("@[macro zzt]", &[USER_CODE])),
    ("t5a_native2", Expected::GapAt("@[macro zzt]", &[USER_CODE])),
    (
        "t5a_unquote",
        Expected::GapAt("@[macro zztk]", &[USER_CODE]),
    ),
    // Code of a command kind that makes `decide -native` with the atom `+` (Lean 16:7: the
    // user's code ran). Before the turn: KNOWN. That an item is a door by its atom is held by
    // the unit test `config_items_are_read_by_their_atoms`.
    (
        "t5a_cmdneg",
        Expected::GapAt("@[macro zztk] def zzF", MACRO_CODE),
    ),
    // Clause E6, the pattern: `($x)` below a quotation inside the pattern (Lean 11:9, 13:9).
    // Before the turn: KNOWN.
    ("t5a_pats", Expected::GapAt("@[macro zztk]", &[USER_CODE])),
    // Clause E7, the quotation: a user's kind `Zz.quot` is no quotation (Lean 7:9). Here the
    // pattern's own question (E6) names it first; `t5_quotkind2` has no pattern.
    (
        "t5a_quotkind",
        Expected::GapAt("macro_rules", &[USER_CODE, "below a quotation"]),
    ),
    // Clause E5, the attribute's name: `«macro».«_@».x._hyg` is `macro` for Lean (12:9 and
    // 15:9, 9:9 and 14:0). Before the turn: KNOWN with "elaboration function … has not been
    // implemented".
    (
        "t5b_scoped_name",
        Expected::GapAt("attribute [«macro».«_@».x._hyg zzk] zzF", MACRO_CODE),
    ),
    (
        "t5b_sib",
        Expected::GapAt("@[«macro».«_@».x._hyg zzk] def zzF", MACRO_CODE),
    ),
    // `implemented_by` beside `macro` on a term kind (Lean 10:19, 18:9).
    ("t5c_comb", Expected::GapAt("@[macro zztk", &[USER_CODE])),
    // A term parser of the same kind beside the command's (Lean 7:9); an earlier term macro
    // whose template holds the kind (Lean 10:9; no tree after the code shows it).
    // Before the turn: KNOWN in both.
    ("t5_two_cats", Expected::GapAt("@[macro zzk]", &[USER_CODE])),
    ("t5_order", Expected::GapAt("@[macro zzK]", &[USER_CODE])),
    // A node of the kind in a term, by a later parser of the kind (Lean 7:9; before the turn:
    // KNOWN); in the expansion of other code (Lean: no error, the inner macro did not fire); in
    // a template and in a `macro_rules` right side.
    (
        "t5_cat_later",
        Expected::GapAt("@[macro zzk] def zzF", MACRO_CODE),
    ),
    (
        "t5a_nested",
        Expected::GapAt("@[macro zzbk] def zzB", MACRO_CODE),
    ),
    (
        "t5_lem_made",
        Expected::GapAt("@[macro zzLem] def expandZzlem", MACRO_CODE),
    ),
    (
        "t5_lem_mr",
        Expected::GapAt("@[macro zzLem] def expandZzlem", MACRO_CODE),
    ),
    // A node of `namespace` with the atom of another command (Lean runs it like
    // `namespace ZzN`).
    (
        "t5_badtree",
        Expected::GapAt("@[macro zzK] def zzF", MACRO_CODE),
    ),
    // Clause E6 for `macro_rules` (Lean 7:9); clause E7 without a pattern: the door at the
    // `def` (Lean 5:9). Before the turn: KNOWN in both.
    (
        "t5a_patmr",
        Expected::GapAt("macro_rules", &[USER_CODE, "below a quotation"]),
    ),
    (
        "t5_quotkind2",
        Expected::GapAt("def zzuse", &["UserCodeRunAt", "byElab"]),
    ),
    // Clause E5: the addition alone (Lean 9:9), the erasure alone (Lean 8:0; the erasing
    // command is the landed gap of an own attribute's entry). Before the turn: KNOWN, the
    // first with a wrong error, the second with a token Lean has not.
    (
        "t5_attrname",
        Expected::GapAt("attribute [«macro».«_@».x._hyg zzk] zzF", MACRO_CODE),
    ),
    (
        "t5_unerase",
        Expected::GapAt("@[macro zzl] def zzG", MACRO_CODE),
    ),
    // The re-check's `«macro».«_@».x._hyg` beside a rule of an unmatched syntax (Lean 9:0): a
    // landed gap at the use before it. A rule of the file on the toolchain's `declaration`
    // (Lean: no error): the landed question E4 of step S4n.
    (
        "t5b_unmac",
        Expected::GapAt("@[macro zzk] def zzF", MACRO_CODE),
    ),
    (
        "t5_tk_deriving",
        Expected::GapAt(
            "@[macro Lean.Parser.Command.declaration] def zzF",
            MACRO_CODE,
        ),
    ),
    // Known until fix turn 6 (but `t5_quotdata`, which stays known), equal to Lean: the cost of
    // the decision. Mathlib's `lemma` (the texts of `Mathlib/Tactic/Lemma.lean`) in its
    // forms and positions; a scoped code macro whose result is a tree of the parser, inside
    // its namespace and with every form of `open`; the quotations of the toolchain and of a
    // declared category; the marks of a `module` file (`t5_b3_*`: the inputs `t2_b3_*` with
    // the atom the kind's parser reads).
    (
        "t5_lem_forms",
        Expected::GapAt("@[macro zzLem] def expandZzlem", MACRO_CODE),
    ),
    (
        "t5_lem_pos",
        Expected::GapAt("@[macro zzLem] def expandZzlem", MACRO_CODE),
    ),
    (
        "t5_sc_inside",
        Expected::GapAt("@[scoped macro zza] def zzF", MACRO_CODE),
    ),
    (
        "t5_sc_open",
        Expected::GapAt("@[scoped macro zza] def zzF", MACRO_CODE),
    ),
    (
        "t5_sc_forms2",
        Expected::GapAt("@[scoped macro zza] def zzSetKind", MACRO_CODE),
    ),
    // The same file without `import Lean`: Lean refuses the definition (5:76, the constant
    // `Syntax.modifyArg` is not there), so nothing is in force (9:0, 11:0, 14:0).
    (
        "t5_sc_forms",
        Expected::GapAt("@[scoped macro zza]", &[USER_CODE]),
    ),
    ("t5_quotdata", Expected::Known),
    (
        "t5_b3_pub",
        Expected::GapAt("@[macro zzq2] public meta def zzF2", MACRO_CODE),
    ),
    (
        "t5_b3_priv",
        Expected::GapAt("@[macro zzq2] public meta def zzF2", MACRO_CODE),
    ),
];

/// The rows of the opt-in run (`assume_user_code`): the doubt is no user-code cause and
/// stays a gap; where the default run names the user code of a local elaborator rule, the
/// opt-in reaches the doubt of the ELABORATOR extension's flag.
const OPT_IN: &[(&str, Expected)] = &[
    ("p9_reset_with", MACRO_DOUBT),
    ("p9_reset_term", MACRO_DOUBT),
    ("p9_reset_without", MACRO_DOUBT),
    ("p9_reset_code", MACRO_DOUBT),
    ("p9_reset_code_elab", ELAB_DOUBT),
    ("p9_reset_macro_only", ELAB_DOUBT),
    ("a6_scoped_code", Expected::Known),
    (
        "p9_sc_open_in",
        Expected::GapAt("open ZzN in", &[EFFECT, "zza"]),
    ),
    (
        "p9_namespaced_two",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    // The use behind the `end`: the node of the private kind finds the GLOBAL elaborator
    // rule, whose effect the port does not know. Under a rule that ended, the port would
    // answer "no elaborator" with the state known: the fault `DefinerRuleScopeAsWritten`.
    ("p9_def_local_elab", Expected::GapAt("mk1", &[EFFECT])),
    ("p9_def_scoped_elab", Expected::GapAt("mk1", &[EFFECT])),
    ("p9_def_all", Expected::Known),
    // Fix turn 6: the rows whose `macro` attribute is the gap of the default run; what the
    // rule decides behind it is read here.
    (
        "p9_attr_local_macro",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    (
        "p9_namespaced_decl",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    (
        "p9_erase_in",
        Expected::GapAt("open Nat in attribute [-macro]", &[EFFECT, "attribute"]),
    ),
    ("p9_sc_outside", Expected::Known),
    ("p9_sc_inside", Expected::GapAt("zzcmda", &[EFFECT, "zza"])),
    ("p9_sc_open", Expected::GapAt("zzcmda", &[EFFECT, "zza"])),
    (
        "p9_sc_open_scoped",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    ("p9_sc_open_in_next", Expected::Known),
    ("p9_sc_section_end", Expected::Known),
    ("p9_sc_reenter", Expected::GapAt("zzcmda", &[EFFECT, "zza"])),
    ("p9_sc_foreign_outside", Expected::Known),
    (
        "p9_sc_order_scoped_newer",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    (
        "p9_sc_order_global_newer",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    (
        "p9_sc_order_foreign_scoped_newer",
        Expected::GapAt("#print", &[EFFECT, "Command.print"]),
    ),
    (
        "p9_sc_order_foreign_global_newer",
        Expected::GapAt("#print", &[EFFECT, "Command.print"]),
    ),
    (
        "p9_attach_local",
        Expected::GapAt("zzcmda", &[EFFECT, "zza"]),
    ),
    // An attribute's name with macro scopes adds its entry to the rules (clause E5).
    (
        "t5b_scoped_name",
        Expected::GapAt("zzcmdq", &[EFFECT, "zzk"]),
    ),
    ("t5b_sib", Expected::GapAt("zzcmdq", &[EFFECT, "zzk"])),
    ("t5_attrname", Expected::GapAt("zzcmdq", &[EFFECT, "zzk"])),
    ("n9_ctl", Expected::GapAt("open List in both!", &[DOUBT])),
    (
        "n9_ref_unsafe",
        Expected::GapAt("open List in both!", &[DOUBT]),
    ),
    (
        "n9_ref_noncomp_b",
        Expected::GapAt("open List in both!", &[DOUBT]),
    ),
    (
        "n9_ref_declared_b",
        Expected::GapAt("open List in both!", &[DOUBT]),
    ),
    (
        "n9_module_all",
        Expected::GapAt("open List in both!", &[DOUBT]),
    ),
    ("n9_els_rule_b", Expected::GapAt("zzcmda", &[EFFECT, "zza"])),
    (
        "q_w7_outer_active",
        Expected::GapAt("zzcmdq", &[EFFECT, "zzq"]),
    ),
    ("q_dotted_use_outer", Expected::Known),
    ("q_root_scoped", Expected::Known),
    (
        "n9_syn_scoped",
        Expected::GapAt(
            "open ZzN in open Nat in #check 1",
            &[EFFECT, "Command.section"],
        ),
    ),
    (
        "n9_syn_mutual",
        Expected::GapAt("mutual", &[EFFECT, "Command.namespace"]),
    ),
    (
        "n9_syn_ns",
        Expected::GapAt("def ZzM.zzd", &[EFFECT, "Command.namespace"]),
    ),
    ("p9n_syn_ctl", Expected::Known),
    (
        "t2_d_inner",
        Expected::GapAt("mutual", &[EFFECT, "Command.mutual"]),
    ),
    (
        "t2_d_innerns",
        Expected::GapAt("mutual", &[EFFECT, "Command.mutual"]),
    ),
    (
        "t2_d_presec",
        Expected::GapAt("mutual", &[EFFECT, "Command.section"]),
    ),
    (
        "t3_s_cf",
        Expected::GapAt("inductive ZzE", &[EFFECT, "Command.mutual"]),
    ),
    (
        "t5_unerase",
        Expected::GapAt("attribute [-", &[EFFECT, "attribute"]),
    ),
];

/// The module pairs (fix turn 1, F-2): the module of `src/`, its importer of `use/`, whether
/// both are run under the opt-in (a module with an elaborator is user code in force for its
/// importers), and the importer's expected status. Lean's answer for the first four: 5:9
/// `zzfoo` (the importer's `def zzp : Parser` and `syntax "zzfoo " zzp` are registered).
const PAIRS: &[(&str, &str, bool, Expected)] = &[
    // `local syntax` + a global `macro_rules`: the shape the landed tree had too (there the
    // importer was the gap of a foreign rule at its `syntax`).
    ("P9LsMr", "p9i_ls_mr", false, Expected::Known),
    // `local syntax` + a global `elab_rules`.
    ("P9LsEr", "p9i_ls_er", true, Expected::Known),
    // `local elab … : term` and `: tactic`: the rule is global since this package.
    ("P9LeT", "p9i_le_term", true, Expected::Known),
    ("P9LeTac", "p9i_le_tac", true, Expected::Known),
    // A module with a code macro (`@[macro zzq] noncomputable def`; Lean compiles none, so its
    // kind has no elaborator): user code in force for its importers, so the pair runs under the
    // opt-in, and the entry is one the port does not follow.
    (
        "P9NcMod",
        "p9n_nc_imp",
        true,
        Expected::GapAt("zzcmdq", &[MNE]),
    ),
    (
        "P9NcMod",
        "p9n_nc_imp2",
        true,
        Expected::GapAt("zzcmdq", &[MNE]),
    ),
    // Finding N-4 (the run check's pair): the importer's macro of the module's kind and the
    // module's scoped macro of it, in force together: which is the newer is the order of the
    // `open` and the file's entry (Lean: `u_d` runs the module's, `u_d2` the file's). The
    // port follows neither (both are code: the header's gap in the default run), so the order
    // decides nothing: the file's entry is the gap in both.
    ("R9Q", "u_d", true, Expected::GapAt("zzcmdq", &[EFFECT])),
    ("R9Q", "u_d2", true, Expected::GapAt("zzcmdq", &[EFFECT])),
    // Fix turn 3 (finding T-4): `attribute [macro zzq] zzF` on the definition of an imported
    // `module`, in a `module` file: with `import T2F` Lean refuses the attribute (5:11), with
    // `public meta import T2F` it accepts. Since fix turn 6 the port asks neither: the attribute
    // is the gap in every form.
    (
        "T2F",
        "t2_f_use",
        false,
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    (
        "T2F",
        "t2_f_use2",
        false,
        Expected::GapAt("attribute [macro zzq] zzF", MACRO_CODE),
    ),
    (
        "T2F",
        "t3_f_use2",
        false,
        Expected::GapAt("attribute [macro zzq] zzF", MACRO_CODE),
    ),
    // Fix turn 4 (finding T4-2): `attribute [local macro k] f` on an import's code in a
    // `module` file: Lean accepts it and expands (8:9).
    (
        "T2F",
        "t4_f_local",
        false,
        Expected::GapAt("attribute [local macro zzq] zzF", &[USER_CODE]),
    ),
    // Fix turn 4 (finding T4-1): an import's code with a door.
    (
        "T3A",
        "t3a_global",
        false,
        Expected::GapAt("attribute [macro zzt] zzF", &[USER_CODE]),
    ),
    (
        "T3A",
        "t3a_local",
        false,
        Expected::GapAt("attribute [local macro zzt] zzF", &[USER_CODE]),
    ),
    // Fix turn 4 (finding T4-3): the definition is made below a `local` rule of the module on a
    // toolchain term kind (Lean's `zzF` is the rewritten one: 7:9, where the definition's text
    // would give 6:9): a body cannot be read from its text.
    (
        "T4A",
        "t4_c_use",
        false,
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    // The same without the section, the re-check's pair (Lean: 5:9 `zzmid2`).
    (
        "T3D",
        "t3d_use",
        false,
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    // The rule stays in the summary: the node of the private kind finds it.
    (
        "P9LeCmd",
        "p9i_le_cmd",
        true,
        Expected::GapAt("zzmk", &[EFFECT]),
    ),
];

fn run(frontend: &Frontend, id: &str) -> (String, FileOutput) {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let out = frontend.parse_file(&text, &config);
    (text, out)
}

/// One error of the port: its place `line:column`, its text, whether the effect predicts it
/// (else it is a message of the port's parser).
type PortError = (String, String, bool);

/// Lean's errors (`place`, `text`) in their order against the port's in the order of the
/// commands: a message of the port's parser is equal to Lean's next error in place and text;
/// a predicted error is equal in text, and Lean's place does not lie before the command's
/// start, where the port places it. Every error of either side has to be matched.
fn errors_match(lean: &[(String, String)], ours: &[PortError]) -> bool {
    let place = |at: &str| -> Option<(usize, usize)> {
        let (line, column) = at.split_once(':')?;
        Some((line.parse().ok()?, column.parse().ok()?))
    };
    lean.len() == ours.len()
        && lean
            .iter()
            .zip(ours)
            .all(|((at, text), (p, t, predicted))| {
                if *predicted {
                    t == text && place(p) <= place(at)
                } else {
                    p == at && t == text
                }
            })
}

/// The module of [`CHAINS`] that real Lean refuses, and words of its reason
/// (`lean/src-T3J.txt`).
const REFUSED_MODULE: (&str, &str) = ("T3J", "`zzinst` is not accessible here");

/// Rows over several modules (the module doc): the modules of `src/` in the order they are
/// built, each over the summaries of the earlier ones, then the file `use/{id}.lean` over all
/// of them. None is `Known`.
const CHAINS: &[(&[&str], &str, Expected)] = &[
    // Finding T4-3: `T3G` imports `T3C` privately, whose global `macro_rules` rewrites the
    // body of `T3G`'s `zzF`; the importer loads no rule of `T3C`.
    (
        &["T3K", "T3C", "T3G"],
        "t3g_use",
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    // The same with an instance `Pure MacroM` of the privately imported `T3I`.
    (
        &["T3K", "T3I", "T3J"],
        "t3j_use",
        Expected::GapAt("attribute [macro zzq] zzF", &[USER_CODE]),
    ),
    // Finding T4-1, the in-force markers: an `elab` command in a quotation of the code. The
    // gap stands at the attribute since fix turn 6.
    (
        &[],
        "t4_m_elab",
        Expected::GapAt("attribute [local macro zzq] zzF", MACRO_CODE),
    ),
];

/// A row of the opt-in run whose gap stands at a command that another command of the same text
/// precedes: the index of the command and the words of the cause. `p9_sc_open_forms`: Lean 9:0
/// and 11:0 no elaborator (`open N (x)`, `open N renaming` do not activate), 15:9 `zzold`
/// (`open N hiding` does): the first two uses are followed, the third finds the entry.
const GAP_AT_INDEX: &[(&str, usize, &[&str])] = &[("p9_sc_open_forms", 13, &[EFFECT, "zza"])];

/// Errors of Lean's elaborator that the port does not predict (it predicts the messages of
/// its parser and "elaboration function … has not been implemented"), by row: left out of the
/// comparison of that row, whose other error lines carry it.
const UNMODELLED: &[(&str, &str)] = &[(
    "q_root_scoped",
    "Scoped attributes must be used inside namespaces",
)];

/// Lean's error lines of `lean/{id}.txt` (`<file>:<line>:<column>: error: <text>`) against the
/// errors of the run.
fn error_differences(id: &str, out: &FileOutput) -> Vec<String> {
    let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
    let file = format!("{id}.lean:");
    let lean: Vec<(String, String)> = recorded
        .lines()
        .filter_map(|l| {
            let (at, text) = l.strip_prefix(&file)?.split_once(": error: ")?;
            Some((at.to_string(), text.to_string()))
        })
        .filter(|(_, text)| !UNMODELLED.contains(&(id, text.as_str())))
        .collect();
    differences_from(id, &lean, out)
}

/// The errors `lean` against the errors of the run.
fn differences_from(id: &str, lean: &[(String, String)], out: &FileOutput) -> Vec<String> {
    let mut ours: Vec<PortError> = Vec::new();
    for c in &out.commands {
        for (messages, predicted) in [(&c.output.messages, false), (&c.effect_messages, true)] {
            for m in messages.iter().filter(|m| m.severity == Severity::Error) {
                let at = format!("{}:{}", m.position.line, m.position.column);
                ours.push((at, m.data.to_string(), predicted));
            }
        }
    }
    if errors_match(lean, &ours) {
        Vec::new()
    } else {
        vec![format!("{id}: errors: lean {lean:?}, ours {ours:?}")]
    }
}

/// The differences of the file `use/{id}.lean` from the expectation (the module doc).
fn row_differences(frontend: &Frontend, id: &str, exp: Expected, opt_in: bool) -> Vec<String> {
    let (text, out) = run(frontend, id);
    let mut differences = Vec::new();
    if opt_in && matches!(exp, Expected::Known) {
        check_assumed(id, &out, &mut differences);
    } else {
        check_status(id, &out, &text, exp, &mut differences);
    }
    if matches!(exp, Expected::Known) {
        differences.extend(error_differences(id, &out));
    }
    differences
}

/// Under the opt-in a file with user code in force ends in the state the port calls assumed
/// (`UserCodeAssumed`: known under the assumption that the user code does nothing the port
/// follows); "known" of an opt-in row means known or assumed, and no other gap.
fn check_assumed(id: &str, run: &FileOutput, out: &mut Vec<String>) {
    if let Some(g) = gap_of(run) {
        if !format!("{:?}", g.cause).starts_with("UserCodeAssumed") {
            out.push(format!("{id}: expected known or assumed, ours {g:?}"));
        }
    }
}

/// The summary of the module `src/{module}.lean` from the port's own run of it, which has
/// to be known to its end (under the opt-in: known or assumed).
fn module_summary(
    frontend: &Frontend,
    module: &str,
    opt_in: bool,
    out: &mut Vec<String>,
) -> ModuleSummary {
    let text = read(&dir().join("src").join(format!("{module}.lean")));
    let mut config = FileConfig::plain(&format!("{module}.lean"));
    config.main_module = Name::dotted(module);
    let run = frontend.parse_file(&text, &config);
    if opt_in {
        check_assumed(module, &run, out);
    } else {
        check_status(module, &run, &text, Expected::Known, out);
    }
    ModuleSummary::of_run(&run)
}

/// The differences of every row, under its label; `frontend_of` makes the driver over the
/// summaries of the imports.
fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<(String, Vec<String>)> {
    let plain = frontend_of(Vec::new());
    let assumed = frontend_of(Vec::new()).assume_user_code(true);
    let mut out = Vec::new();
    for &(id, exp) in ROWS {
        out.push((id.to_string(), row_differences(&plain, id, exp, false)));
    }
    for &(id, exp) in OPT_IN {
        out.push((
            format!("{id} (opt-in)"),
            row_differences(&assumed, id, exp, true),
        ));
    }
    for &(module, id, opt_in, exp) in PAIRS {
        let mut d = Vec::new();
        let declaring = if opt_in { &assumed } else { &plain };
        let summary = module_summary(declaring, module, opt_in, &mut d);
        let importer = frontend_of(vec![summary]).assume_user_code(opt_in);
        d.extend(row_differences(&importer, id, exp, opt_in));
        let label = if opt_in {
            format!("{id} (opt-in)")
        } else {
            id.to_string()
        };
        out.push((label, d));
    }
    for &(modules, id, exp) in CHAINS {
        assert!(
            !matches!(exp, Expected::Known),
            "{id}: its errors are not compared"
        );
        let mut d = Vec::new();
        let mut summaries: Vec<ModuleSummary> = Vec::new();
        for module in modules {
            let declaring = frontend_of(summaries.clone());
            summaries.push(module_summary(&declaring, module, false, &mut d));
        }
        d.extend(row_differences(&frontend_of(summaries), id, exp, false));
        out.push((id.to_string(), d));
    }
    for &(id, at, words) in GAP_AT_INDEX {
        let gap = gap_of(&run(&assumed, id).1);
        let ok = gap.as_ref().is_some_and(|g| {
            let cause = format!("{:?}", g.cause);
            g.command_index == Some(at) && words.iter().all(|w| cause.contains(w))
        });
        let d = if ok {
            Vec::new()
        } else {
            vec![format!(
                "{id}: expected the gap at c{at} with {words:?}, ours {gap:?}"
            )]
        };
        out.push((format!("{id} (opt-in)"), d));
    }
    out
}

#[test]
fn the_rules_in_force_follow_lean() {
    let out: Vec<String> = differences(&|s| Frontend::new(layered(s)))
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// Every row that is known to the end shows at least one error line of Lean or is one of
/// the two rows whose point is that Lean shows none: a row cannot pass by comparing nothing.
#[test]
fn every_known_row_compares_an_answer_of_lean() {
    let mut empty = Vec::new();
    for &(id, exp) in ROWS.iter().chain(OPT_IN) {
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        assert!(
            recorded.lines().any(|l| l.starts_with("rc=")),
            "{id}: no exit code"
        );
        let errors = recorded.lines().filter(|l| l.contains(": error: ")).count();
        if matches!(exp, Expected::Known) && errors == 0 {
            empty.push(id);
        }
    }
    for &(module, id, _, exp) in PAIRS {
        // The module was built by real Lean without a message.
        let built = read(&dir().join("lean").join(format!("src-{module}.txt")));
        assert_eq!(built.trim(), "rc=0", "{module}");
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        assert!(
            recorded.lines().any(|l| l.starts_with("rc=")),
            "{id}: no exit code"
        );
        let errors = recorded.lines().filter(|l| l.contains(": error: ")).count();
        if matches!(exp, Expected::Known) && errors == 0 {
            empty.push(id);
        }
    }
    assert_eq!(empty, ["p9_def_all", "p9_sc_foreign_outside"]);
    let (refused, why) = REFUSED_MODULE;
    for &(modules, id, _) in CHAINS {
        for module in modules {
            let built = read(&dir().join("lean").join(format!("src-{module}.txt")));
            let expected = if *module == refused { "rc=1" } else { "rc=0" };
            assert_eq!(built.lines().last(), Some(expected), "{module}");
            assert_eq!(built.contains(why), *module == refused, "{module}");
        }
        let answer = dir().join("lean").join(format!("{id}.txt"));
        assert_eq!(answer.exists(), !modules.contains(&refused), "{id}");
    }
}

/// The rule of each definer of `p9_def_all` as the port's summary of the file records it
/// (run under the opt-in: an `elab` is user code): the definer's token (`Zz<m|n|b|e>_<g|l|s>`:
/// `macro`, `notation`, `binder_predicate`, `elab`; global, local, scoped), whether it is an
/// elaborator rule, and its scope.
fn definer_rules(frontend: Frontend) -> Vec<(String, bool, String)> {
    let (_, out) = run(&frontend.assume_user_code(true), "p9_def_all");
    let summary = ModuleSummary::of_run(&out);
    let mut rules: Vec<(String, bool, String)> = summary
        .command_rules
        .iter()
        .flatten()
        .map(|r| {
            let kind = r.kind.as_ref().map(Name::to_string).unwrap_or_default();
            let token = kind
                .rfind("Zz")
                .and_then(|at| kind.get(at..at + 5))
                .unwrap_or("?")
                .to_owned();
            let scope = match &r.scope {
                SummaryScope::Global => "global".to_owned(),
                SummaryScope::Scoped(ns) => format!("scoped {ns}"),
            };
            (token, r.elab, scope)
        })
        .collect();
    rules.sort();
    rules
}

fn definer_rows(rows: &[(&str, bool, &str)]) -> Vec<(String, bool, String)> {
    rows.iter()
        .map(|(token, elab, scope)| (token.to_string(), *elab, scope.to_string()))
        .collect()
}

/// **Every arm of `definer_rule_scope` in the summary** (fix turn 1, F-3), from Lean's source:
/// `macro` keeps `local` and elides `scoped` (`Lean/Elab/Macro.lean`, lines 32-36); `elab` and
/// `binder_predicate` write a rule without an attribute kind (`ElabRules.lean`, `elabElab`;
/// `BinderPredicates.lean`, line 29); `notation` keeps the written kind (`Notation.lean`, line
/// 151). A local rule is not exported, so it is not in the list. Real Lean accepts the file
/// without a message (`lean/p9_def_all.txt`).
#[test]
fn the_summary_records_the_rule_of_each_definer() {
    let rules = definer_rules(Frontend::new(layered(Vec::new())));
    let expected = definer_rows(&[
        ("Zzb_g", false, "global"),
        ("Zzb_l", false, "global"),
        ("Zzb_s", false, "global"),
        ("Zze_g", true, "global"),
        ("Zze_l", true, "global"),
        ("Zze_s", true, "global"),
        ("Zzm_g", false, "global"),
        ("Zzm_s", false, "global"),
        ("Zzn_g", false, "global"),
        ("Zzn_s", false, "scoped ZzN"),
    ]);
    assert_eq!(rules, expected);
}

/// The two planted faults of the definer's rule scope change exactly their arms of the
/// summary: under `DefinerRuleScopeAsWritten` the rules of `scoped macro`, `scoped elab` and
/// `scoped binder_predicate` are scoped and those of `local elab` and `local
/// binder_predicate` are gone; under `DefinerRuleScopeGlobal` the rules of `local macro` and
/// `local notation` are exported and the one of `scoped notation` is global.
#[cfg(feature = "instrument-faults")]
#[test]
fn definer_scope_faults_change_the_summary() {
    use oxilean_syntax::frontend::FrontendFault;
    let with = |fault| definer_rules(Frontend::new(layered(Vec::new())).with_fault(fault));
    assert_eq!(
        with(FrontendFault::DefinerRuleScopeAsWritten),
        definer_rows(&[
            ("Zzb_g", false, "global"),
            ("Zzb_s", false, "scoped ZzN"),
            ("Zze_g", true, "global"),
            ("Zze_s", true, "scoped ZzN"),
            ("Zzm_g", false, "global"),
            ("Zzm_s", false, "scoped ZzN"),
            ("Zzn_g", false, "global"),
            ("Zzn_s", false, "scoped ZzN"),
        ])
    );
    assert_eq!(
        with(FrontendFault::DefinerRuleScopeGlobal),
        definer_rows(&[
            ("Zzb_g", false, "global"),
            ("Zzb_l", false, "global"),
            ("Zzb_s", false, "global"),
            ("Zze_g", true, "global"),
            ("Zze_l", true, "global"),
            ("Zze_s", true, "global"),
            ("Zzm_g", false, "global"),
            ("Zzm_l", false, "global"),
            ("Zzm_s", false, "global"),
            ("Zzn_g", false, "global"),
            ("Zzn_l", false, "global"),
            ("Zzn_s", false, "global"),
        ])
    );
}

/// The comparison of the errors holds in each direction, on lists made here.
#[test]
fn the_comparison_of_the_errors_holds_each_direction() {
    let l = |at: &str, text: &str| (at.to_string(), text.to_string());
    let o = |at: &str, text: &str, predicted: bool| (at.to_string(), text.to_string(), predicted);
    assert!(errors_match(&[], &[]));
    assert!(errors_match(&[l("6:9", "t")], &[o("6:9", "t", false)]));
    // A parser message at another place, or with another text.
    assert!(!errors_match(&[l("6:9", "t")], &[o("5:9", "t", false)]));
    assert!(!errors_match(&[l("6:9", "t")], &[o("6:9", "u", false)]));
    // An error of one side the other does not have.
    assert!(!errors_match(&[l("6:9", "t")], &[]));
    assert!(!errors_match(&[], &[o("6:9", "t", false)]));
    assert!(!errors_match(&[], &[o("6:0", "t", true)]));
    // A predicted error: equal in text, Lean's place not before the command's start.
    assert!(errors_match(&[l("7:4", "e")], &[o("7:0", "e", true)]));
    assert!(!errors_match(&[l("7:0", "e")], &[o("8:0", "e", true)]));
    assert!(!errors_match(&[l("7:0", "e")], &[o("7:0", "f", true)]));
    // The order counts.
    assert!(!errors_match(
        &[l("6:9", "t"), l("7:0", "e")],
        &[o("7:0", "e", true), o("6:9", "t", false)]
    ));
}

/// Each planted fault of the package turns exactly its rows red (the lists are pinned from a
/// run of this test; what each fault is stands at `FrontendFault`). The faults
/// `ActivatedRulesOldest` and `RulesErasureAllLevels` turn no row of a file red (two entries
/// of a kind, an erasure behind `in` are gaps of the port): the unit test
/// `frontend::rules::tests::planted_table_faults_are_caught` catches them. Nor does
/// `ConfigItemsByKind`, since the code that made `t5a_cmdneg`'s item is no longer run: the unit
/// test `frontend::usercode::shapes::tests::config_items_are_read_by_their_atoms` catches it.
#[cfg(feature = "instrument-faults")]
#[test]
fn rule_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let expected: Vec<(FrontendFault, Vec<&str>)> = vec![
        (
            FrontendFault::RulesDelimitsNotTold,
            vec![
                "a3_local_in",
                "a4_local_in_list",
                "a5_local_in_foreign",
                "p9_local_mr_own",
                "p9_local_mr_toolchain",
                "p9_local_macro",
                "p9_nested_in",
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "q_w3_definer_doubt",
                "q_in_two",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "p9_namespaced_two (opt-in)",
                "p9_attr_local_macro (opt-in)",
                "p9_namespaced_decl (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
                "n9_els_rule_b (opt-in)",
            ],
        ),
        (
            FrontendFault::RulesDelimitsTopOnly,
            vec!["p9_namespaced_two (opt-in)"],
        ),
        (
            FrontendFault::RulesPushKeepsDelimits,
            vec!["p9_push_resets"],
        ),
        (
            FrontendFault::RulesActivationAlwaysResets,
            vec![
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "q_w3_definer_doubt",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
            ],
        ),
        (
            FrontendFault::RulesActivationNeverResets,
            vec![
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "q_w3_definer_doubt",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
            ],
        ),
        (
            FrontendFault::DefinerRuleScopeAsWritten,
            vec![
                "a1_scoped_gone",
                "a2_scoped_quot",
                "p9_def_local_elab (opt-in)",
                "p9_def_scoped_elab (opt-in)",
            ],
        ),
        (
            FrontendFault::DefinerRuleScopeGlobal,
            vec!["p9_def_local_macro", "q_w3_definer_doubt"],
        ),
        (
            FrontendFault::PrivateKindRulesForeign,
            vec![
                "p9i_ls_mr",
                "p9i_ls_er (opt-in)",
                "p9i_le_term (opt-in)",
                "p9i_le_tac (opt-in)",
            ],
        ),
        (
            FrontendFault::WrittenEndLocalScopeNotPlayed,
            vec![
                "n9_els_parser_b",
                "n9_els_macro",
                "n9_els_in",
                "n9_els_rule_b (opt-in)",
            ],
        ),
        (
            FrontendFault::SynthesizedStepNotAsked,
            vec![
                "n9_syn_end",
                "t2_d_preamble",
                "t2_s_scopedmr",
                "n9_syn_scoped (opt-in)",
                "n9_syn_mutual (opt-in)",
                "n9_syn_ns (opt-in)",
                "t2_d_inner (opt-in)",
                "t2_d_innerns (opt-in)",
                "t2_d_presec (opt-in)",
                "t3_s_cf (opt-in)",
            ],
        ),
        (
            FrontendFault::RulesActivationNotTold,
            vec![
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "q_w3_definer_doubt",
                "t2_s_scopedmr",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "p9_sc_open_in (opt-in)",
                "p9_sc_inside (opt-in)",
                "p9_sc_open (opt-in)",
                "p9_sc_open_scoped (opt-in)",
                "p9_sc_reenter (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
                "q_w7_outer_active (opt-in)",
                "n9_syn_scoped (opt-in)",
                "t2_d_inner (opt-in)",
                "t2_d_innerns (opt-in)",
                "p9_sc_open_forms (opt-in)",
            ],
        ),
        (
            FrontendFault::ScopedRulesEverywhere,
            vec![
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "p9_sc_rules_outside",
                "q_w3_definer_doubt",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "a6_scoped_code (opt-in)",
                "p9_sc_outside (opt-in)",
                "p9_sc_open_in_next (opt-in)",
                "p9_sc_section_end (opt-in)",
                "p9_sc_foreign_outside (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
                "q_dotted_use_outer (opt-in)",
                "q_root_scoped (opt-in)",
                "p9n_syn_ctl (opt-in)",
                "p9_sc_open_forms (opt-in)",
            ],
        ),
        (FrontendFault::ActivatedRulesOldest, vec![]),
        (
            FrontendFault::RulesActivationSurvivesEnd,
            vec![
                "p9_reset_with",
                "p9_reset_term",
                "p9_reset_without",
                "p9_sc_rules_outside",
                "n9_els_in",
                "q_w3_definer_doubt",
                "p9_reset_with (opt-in)",
                "p9_reset_term (opt-in)",
                "p9_reset_without (opt-in)",
                "p9_reset_code (opt-in)",
                "p9_reset_code_elab (opt-in)",
                "p9_reset_macro_only (opt-in)",
                "a6_scoped_code (opt-in)",
                "p9_sc_outside (opt-in)",
                "p9_sc_open_in_next (opt-in)",
                "p9_sc_section_end (opt-in)",
                "p9_sc_foreign_outside (opt-in)",
                "n9_ctl (opt-in)",
                "n9_ref_unsafe (opt-in)",
                "n9_ref_noncomp_b (opt-in)",
                "n9_ref_declared_b (opt-in)",
                "n9_module_all (opt-in)",
                "q_dotted_use_outer (opt-in)",
                "p9n_syn_ctl (opt-in)",
                "p9_sc_open_forms (opt-in)",
            ],
        ),
        (
            FrontendFault::InnerMutualNotAsked,
            vec![
                "t2_s_scopedmr",
                "t2_d_inner (opt-in)",
                "t2_d_innerns (opt-in)",
                "t3_s_cf (opt-in)",
            ],
        ),
        (
            FrontendFault::MutualPreambleStepsNotAsked,
            vec!["t2_d_preamble", "t2_d_presec (opt-in)"],
        ),
        (FrontendFault::RulesErasureAllLevels, vec![]),
        // Fix turn 5.
        (FrontendFault::ConfigItemsByKind, vec![]),
        (
            FrontendFault::AttributeNameRaw,
            vec![
                "t5b_scoped_name (opt-in)",
                "t5b_sib (opt-in)",
                "t5_attrname (opt-in)",
            ],
        ),
        (FrontendFault::ErasureNameRaw, vec!["t5_unerase (opt-in)"]),
        (
            FrontendFault::PatternBelowQuotationFree,
            vec!["t5a_quotkind", "t5a_patmr"],
        ),
        (FrontendFault::QuotByLastComponent, vec!["t5_quotkind2"]),
    ];
    // Every fault runs all rows: as many at a time as `RUST_TEST_THREADS` allows the binary.
    let workers = std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, expected.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut wrong = Vec::new();
        loop {
            let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((fault, caught)) = expected.get(at) else {
                return wrong;
            };
            let fault = *fault;
            let red: Vec<String> = differences(&|s| Frontend::new(layered(s)).with_fault(fault))
                .into_iter()
                .filter(|(_, d)| !d.is_empty())
                .map(|(label, _)| label)
                .collect();
            eprintln!("{fault:?}: {red:?}");
            if red != *caught {
                wrong.push((at, format!("({fault:?}, vec!{red:?}),")));
            }
        }
    };
    let mut wrong: Vec<(usize, String)> = std::thread::scope(|s| {
        let running: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        running
            .into_iter()
            .flat_map(|w| w.join().expect("a worker ends"))
            .collect()
    });
    wrong.sort();
    let wrong: Vec<String> = wrong.into_iter().map(|(_, line)| line).collect();
    assert!(
        wrong.is_empty(),
        "the rows each fault turns red:\n{}",
        wrong.join("\n")
    );
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn rules_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let mut ids: Vec<&str> = ROWS.iter().map(|(id, _)| *id).collect();
    ids.extend(PAIRS.iter().map(|(_, id, _, _)| *id));
    let mut modules: Vec<(&str, &str)> = PAIRS.iter().map(|(m, _, _, _)| (*m, *m)).collect();
    for &(chain, id, _) in CHAINS {
        for &module in chain {
            if module != REFUSED_MODULE.0 && !modules.contains(&(module, module)) {
                modules.push((module, module));
            }
        }
        if !chain.contains(&REFUSED_MODULE.0) {
            ids.push(id);
        }
    }
    let refused = format!("src-{}", REFUSED_MODULE.0);
    ids.push(&refused);
    plain_support::regenerate(&lean, "w11-s4w-rules", &modules, &ids);
}
