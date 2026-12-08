//! The pinned numbers of the step gate (`tests/step_oracle.rs`).

/// The totals the gate measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// Written tactics compared (in the declarations OxiLean elaborated far enough).
    pub written: usize,
    /// Of them, equal to Lean on every compared field.
    pub equal: usize,
    /// Of them, the named outcome `unsupported tactic: <name>`.
    pub written_unsupported: usize,
    /// Of them, not run because an unsupported tactic before them stopped their sequence.
    pub not_run_after_unsupported: usize,
    /// Lean's runs of the compared written tactics.
    pub lean_runs: usize,
    /// Goals whose target was compared as text, and of them equal.
    pub targets_compared: usize,
    pub targets_equal: usize,
    /// Goals whose target was not compared (the printers may differ).
    pub targets_skipped: usize,
    /// Kernel errors `unknown constant: sorry` (none since admitted proofs, step 1d).
    pub kernel_sorry_errors: usize,
    /// Declarations admitted, per reason (a declaration may count under several).
    pub admitted_user_sorry: usize,
    pub admitted_proof_failed: usize,
    /// Admitted because a step was the named outcome "unsupported" and no step failed.
    pub admitted_unsupported_tactic: usize,
    pub admitted_without_term: usize,
    /// OxiLean's `Unverified` diagnostics (one per declaration admitted without a term).
    pub unverified_diagnostics: usize,
    /// Declarations whose diagnostics were compared with Lean's / not compared (not elaborated).
    pub diag_compared: usize,
    pub diag_not_compared: usize,
    /// Selection ranges compared with Lean's.
    pub selection_compared: usize,
}

/// Measured 2026-12-06 (first run of the gate, before any tactic work: written 126, equal 9,
/// unsupported 4, not run after one 6, differs 107; targets compared 2, skipped 35 under the first
/// printers-agree rule). Step 1c pinned `sorry_proofs: 28`: 28 of the 34 compared declarations
/// had the kernel error `unknown constant: sorry` as their only error. Step 1d admits those
/// proofs: they are the 28 declarations admitted without a term, with one `Unverified`
/// diagnostic each, and the kernel error is gone. First run of the 1d gate (2026-12-06): every
/// predicted number held (admitted 1 / 6 / 28, unverified 28, kernel `sorry` errors 0, no
/// diagnostic or selection mismatch); the three counts not predicted were measured then:
/// diagnostics compared for 38 declarations (54 not elaborated), selection ranges compared 37.
/// Step 3a added the fixture `s18_term_forms` (12 term-mode declarations, no tactic): the
/// tactic numbers are unchanged; its three declarations OxiLean elaborates (`compose`, `Pair`,
/// `shadow_term`) add 3 diagnostics compared and 3 selection ranges, its six elaboration errors
/// are listed in [`ELAB_ERROR_NOT_COMPARED`] and its other declarations add 9 not compared.
/// The fixture `p14_decl_heads` (every way a declaration can begin, fixer round 2) adds 37
/// written tactics, all equal (53 targets, all equal), 21 declarations admitted without a term
/// (21 unverified diagnostics, 21 compared), 2 instances not elaborated (`Inhabited` is not in
/// the prelude: 2 not compared) and 20 selection ranges.
/// Fixer round 2, GK-M07 / GK-B04: a step whose term needs a construct OxiLean does not elaborate
/// yet is the named outcome "unsupported" (`v05 cases_named`'s `exact Nat.succ_ne_zero …`: written
/// unsupported 55 -> 56, one target fewer compared-or-skipped: skipped 131 -> 130); a block
/// stopped only by such outcomes is admitted for `unsupported_tactic`, no longer for
/// `proof_failed` (proof_failed 103 -> 47, unsupported_tactic 56); `eq_chain` is checked and
/// `gk12 m1`/`m2` are traced (diagnostics compared 321 -> 324, not compared 104 -> 101,
/// selection ranges 316 -> 319). The fixture `r2_binder_goals` (goals from applied binders:
/// `refine`, `apply`, `constructor`, `exists`, and `case`/`next` bodies on the next line) adds 24
/// written tactics, all equal (37 targets compared, all equal; 4 skipped), 7 declarations
/// admitted without a term (7 unverified diagnostics, 7 compared) and 7 selection ranges.
/// Fixer round 3 (`tui-r3-parse`): the `r3_` fixtures add 28 written tactics (22 equal; 4 named
/// outcomes "unsupported": `exact h ▸ rfl`, `exact id <| hp`, the tactics `suffices` and `let`,
/// with the 2 tactics after them not run); 12 declarations admitted without a term (`gk12 m1`,
/// whose `suffices` body is now read as Lean reads it, and 11 of the `r3_` fixtures), 3 after a
/// failed proof (the comments that never end), 4 for an unsupported tactic.
/// Fixer round 3 (`tui-r3-parse2`): the fixtures `r3_scope_errors`, `r3_unread_commands`,
/// `r3_variable_commands`, `r3_attribute_command` and `r3_error_position` add 18 compared written
/// tactics, all equal (25 targets compared, all equal; 1 skipped), 10 declarations admitted
/// without a term (10 unverified diagnostics), 20 diagnostics compared and 20 more not compared,
/// 19 selection ranges; `Geo.len_self` is not elaborated (`List.length`, in [`NOT_ELABORATED`]).
/// Fixer round 3e (`tui-r3-fix1`, steps 1-3 of the verdict design), measured 2026-12-07: the
/// `r3e_` fixtures (the verdict's cases: blame, numerals, kernel mismatches, statuses, classes,
/// cut blocks, tactic sites, distinct types of tactics and terms, `rfl` shapes) add 126 written
/// tactics (115 equal), 109 Lean runs, 158 targets compared (all equal), 15 skipped, 120
/// diagnostics compared and 62 not compared, 117 selection ranges. The written tactics
/// unsupported grow by 2 (`simp` of `r3e_d5 h12`; `exact Or.inr (Nat.succ_ne_zero m)` of
/// `r3e_d2 z5`, a constant of Lean's library), those not run after one by 5. Admitted:
/// `user_sorry` +2 (`r3e_d5 h14`/`h15`), `proof_failed` +31 (the user errors the verdict now
/// certifies, the cut blocks), `unsupported_tactic` +13 (8 declarations whose failure was the
/// user's before and is now OxiLean's named outcome, D1: a tactic failure without a certificate
/// is not caught by `first`/`try`/`<|>` and is not the user's error; 5 of the new fixtures),
/// `without_term` +14 (the new fixtures). `contradiction` fails as the user's error only under
/// the guard of `ContradictionAtomsOnly` (`p02 t_contradiction_none`, `p8 f6`,
/// `r3e_rfl_shapes tc1`; in `s08 try_then` the certified failure is caught by `try`).
/// The fixture `r3e_duplicate_name` (a name declared again, Lean's "has already been declared"
/// before the header is elaborated) adds 4 diagnostics compared and 4 selection ranges (the
/// first declarations, checked) and 4 not compared (the declarations declared again: their
/// status is an elaboration error, whose message the LSP diagnostics gate and `verdict_sites`
/// compare with Lean's).
/// Fixer round 3e, step 4 (decision D3, `tui-r3-fix2`), measured 2026-12-07: 8 structures that
/// OxiLean showed `checked` (an axiom stub of the type's name) are named outcomes now and their
/// diagnostics and selection ranges are no longer compared (diag 509 -> 501, not compared
/// 199 -> 207, selection 500 -> 492): `r3e_d1a Pair2`, `r3e_d3 Span`, `Witness`, `Wide`, `Opts`,
/// `s14 Config`, `s18 Pair`, `v11 Pair`. No written tactic and no compared target moved.
/// Fixer round 3e, step 5 (decision D2, `tui-r3-fix2`), measured 2026-12-07: the literal
/// equations of `Nat` in the unifier, the literal `0` in the zero case of `cases` / `induction`,
/// the printer that no longer turns `Nat.zero` / `Nat.succ` chains into numerals, and `rw`'s
/// closing `rfl` up to the literal equations. 3 more written tactics equal (`r3e_d2 z5`,
/// `z13` `exact Or.inl rfl`, `z11` `rw [h]`); 15 more targets compared (1608 -> 1623, all
/// equal: the goals after those steps and the alternatives after them), 15 fewer skipped;
/// `z11`, `z13` admitted without a term (were unsupported tactic); `zw1`, `zw2`, `w15` are
/// Lean's "Type mismatch" at `rfl` (were named), so their diagnostics are compared (diag
/// 501 -> 510, not compared 207 -> 198, selection 492 -> 501, with `z5`, `z11`, `z13`,
/// whose traces now run to Lean's end). No compared target differs from Lean.
/// Fixer round 3e, step 6 (S1-10, S1-02, `tui-r3-fix2`): `r3e_d1a` `k7`, `n4`, `n6` and
/// `r3e_rfl_shapes`-like `id_fun` are checked now (a beta-redex and `Not` / `Ne` unfolded where
/// a `fun` or a unification meets them), so their diagnostics are compared (diag 510 -> 514,
/// not compared 198 -> 194, selection 501 -> 505).
/// Fixer round 3e, the class fixtures `r3f_*` of `tui-r3-fix2` (recorded with real Lean before
/// the fixes): 48 written tactics more (44 equal; `r3f_cases_literal c8` `exact
/// Nat.noConfusion h` and `r3f_other_eliminators r3` tactic `match` are the named outcome
/// unsupported, the 2 tactics after them not run), 50 Lean runs, 47 targets more (all equal),
/// 25 skipped (after an unsupported tactic, or the goals of a declaration not elaborated);
/// admitted: 2 proofs failed (`cw2`, `rp2`, Lean's errors), 2 unsupported tactics, 13 tactic
/// proofs without a term; diagnostics of 49 more declarations compared, 49 more not compared
/// (named outcomes of D3, universe parameters, gaps), 47 more selection ranges.
/// The class fixtures `r3g_*` (`tui-r3-fix3`, recorded with real Lean before the fixes of
/// steps 7 and 8): 36 written tactics more, all equal (`specialize` 20, `apply` 12, the others
/// 4), 36 Lean runs, 58 targets more (all equal); admitted: 11 proofs failed (`r3g_apply_fail`
/// `ap1`..`ap7`, `ap9`; `r3g_unknown_names` `un3`, `un5`, `un7`: Lean's errors), 1 unsupported
/// tactic (`ap10`, `apply h` against `a = b`: a named outcome), 11 tactic proofs without a term
/// (`sp1`..`sp8`, `ap8`, `ap11`, the second `example` of `r3g_decl_heads`); diagnostics of 42
/// more declarations compared, 3 more not compared (`ap10` and `un6`, `un9`: named outcomes),
/// 39 more selection ranges. No number of an earlier fixture moved.
/// The parser's third fixer (`tui-r3-parse3`, measured 2026-12-07): `v10_unterminated_string
/// also_fine` is read since S2-03 (the unterminated string before it ends at its quote, as in
/// Lean): 1 written tactic more, equal (`exact ⟨hp, hp⟩`), 1 Lean run, 1 target compared and
/// equal, admitted without a term (1 unverified diagnostic), its diagnostics compared (it was not
/// compared). The class fixtures `r3h_*` (recorded with real Lean before the fixes): no tactic
/// OxiLean runs (`r3h_lit_tactic t_str` is not parsed), diagnostics of 16 declarations compared
/// (the `checked` declarations after each literal error, `do_after`, `where_after`) with 16
/// selection ranges, 34 not compared (the commands of the literal errors, 9; the `do`
/// definitions, 16 named outcomes of `Id` / `Option` / `IO` not loaded and `interp`'s `s!`; the
/// classes, instances and `f` of `r3h_where_fields`, 8). Diagnostics compared 605 -> 622, not
/// compared 246 -> 279, selection ranges 591 -> 607.
/// The elaborator's fourth fixer (`tui-r3-fix4`, measured 2026-12-08): no number of an earlier
/// fixture moved. The class fixtures `r3i_*` (recorded with real Lean before the fixes): 39
/// written tactics more (34 equal; 4 unsupported, `simp` three times and `omega`, in
/// `r3i_not_run`, and 1 not run after one), 43 Lean runs, 82 targets more (all equal);
/// admitted: 2 proofs failed (`nr_failed`, `nr_case`: Lean's errors), 4 unsupported tactics, 4
/// tactic proofs without a term (`rr1`..`rr3`, `«a b»`); diagnostics of 50 more declarations
/// compared, 27 more not compared (named outcomes), 50 more selection ranges.
/// The release fixer of round 3 (`tui-r3-release`, measured 2026-12-08), with the class fixtures
/// `r3j_*` (recorded with real Lean before the changes: `all_goals` keeps the goals of its last
/// run on an abort, a failed `any_goals` its last goal, the compiler rule): 65 written tactics
/// more (all equal), 87 Lean runs, 208 targets more (all equal); admitted: 11 proofs failed,
/// 2 `any_goals` failing on every goal (counted with the unsupported steps), 1 tactic proof
/// without a term; diagnostics of 24 more declarations compared, 5 more not compared (named
/// outcomes), 24 more selection ranges. No admitted entry or diagnostic of an earlier fixture
/// moved.
pub const COUNTS: Counts = Counts {
    written: 1296,
    equal: 1189,
    written_unsupported: 68,
    not_run_after_unsupported: 38,
    lean_runs: 1342,
    targets_compared: 2019,
    targets_equal: 2019,
    targets_skipped: 160,
    kernel_sorry_errors: 0,
    admitted_user_sorry: 7,
    admitted_proof_failed: 107,
    admitted_unsupported_tactic: 80,
    admitted_without_term: 257,
    unverified_diagnostics: 257,
    diag_compared: 696,
    diag_not_compared: 311,
    selection_compared: 681,
};

/// Lean's error messages in the declarations whose diagnostics are compared (each matched by
/// severity and byte range), and in the declarations that are not compared (not elaborated by
/// OxiLean, or in [`ELAB_ERROR_NOT_COMPARED`]). Measured 2026-12-06 (step 2j): 6 compared,
/// all equal (three `Type mismatch` of a whole `exact` term at the tactic, `rfl` failed, two
/// `unsolved goals`); the one not compared is in `s10 fail_then_more`, whose statement needs
/// `>` (pinned in [`NOT_ELABORATED`]).
/// Fixer round 3: 4 more compared (the comments that never end: `by` not elaborated, the bare
/// token after `<;>` twice, the unsolved goals of a block cut before a tactic), 3 more not
/// compared (declarations not elaborated).
/// Fixer round 3e (`tui-r3-fix1`): the `r3e_` fixtures add 63 compared (the errors the verdict
/// cases are about) and 8 not compared (declarations not elaborated, or with a named outcome).
/// `r3e_duplicate_name`: 4 more not compared (the declarations declared again, see [`COUNTS`]).
/// Fixer round 3e, step 5 (`tui-r3-fix2`, D2): 6 more compared, the two errors each of
/// `r3e_d2 zw1`, `zw2` and `r3e_d1b w15` (a term-mode `rfl` whose sides differ, named before).
/// The class fixtures `r3f_*` (`tui-r3-fix2`): 4 more compared (`r3f_cases_literal cw1` twice,
/// `cw2`, `r3f_repeat_ok rp2`), 2 more not compared (`r3f_class_instances myNat`, an `instance`
/// of a type that is no class, and `r3f_universes sortTwo`, `Prop` against `Sort 2`: named
/// outcomes).
/// The class fixtures `r3g_*` (`tui-r3-fix3`): 18 more compared (the 9 `apply` failures and the
/// 7 unknown names, Lean's errors with Lean's text; the two `Type mismatch` of
/// `r3g_decl_heads`), 1 more not compared (`r3g_apply_fail ap10`, a named outcome).
/// The class fixtures `r3h_*` (`tui-r3-parse3`): 3 more not compared: the "Type mismatch" and
/// "Fields missing" of `r3h_where_fields`'s `instance : Two Nat` (a named outcome: it uses the
/// class `Two`, D3) and the "unsolved goals" of `r3h_lit_tactic t_str` (not parsed by OxiLean).
/// Their literal errors lie after Lean's partial commands, in no declaration.
/// The class fixtures `r3i_*` (`tui-r3-fix4`): 17 more compared (the unknown names, the
/// prelude's rejected declarations OxiLean charges with Lean's text, the failed steps of
/// `r3i_not_run`), 16 more not compared (named outcomes: the declarations of
/// `r3i_prelude_soundness` that use constants or types OxiLean's prelude no longer states,
/// `⟨1, 2⟩` without an expected type, the binder of `c7` and the hole of `c10`).
/// The class fixtures `r3j_*` (`tui-r3-release`): 23 more compared (the failed steps of
/// `all_goals`, `any_goals` and `<;>`, and Lean's kernel error "declaration has metavariables"
/// of `ar1`, `ar3`, `fr6`, at the name where OxiLean names the declaration as not checked), 5
/// more not compared (the declarations Lean's compiler rejects, named outcomes).
pub const LEAN_ERRORS: (usize, usize) = (228, 43);

/// Declarations OxiLean declares after a term failed where Lean reports no error (step 2j,
/// `exceptionToSorry`): their terms need what OxiLean does not have, the missing elaborator
/// core (pattern-matching `fun` and `match` need match compilation; `eq_chain` an implicit
/// argument only unification with postponement finds; `IO`, the monad transformers and
/// structures as types). Not compared: (fixture, declaration, first diagnostic).
/// Fixer round 2 (GK-M07): a declaration stopped by a construct OxiLean does not elaborate yet has
/// the status `unsupported` (its diagnostics are not compared, as for every declaration not
/// elaborated), so the 28 entries of that kind left this list; `eq_chain` is checked since `calc`
/// chains its steps with `Eq.trans` and its implicit arguments. What is left is a parser gap.
/// Fixer round 3 (`tui-r3-parse`): empty. `v11 area` left the list: its `where` clause is a
/// part of the declaration Lean's grammar goes on with, so OxiLean's parser no longer reads the
/// declaration up to it and elaborates the body without `go` (a command that did not parse, not
/// compared, as every declaration not elaborated).
pub const ELAB_ERROR_NOT_COMPARED: &[(&str, &str, &str)] = &[];

/// The steps compared with Lean's node of the same range that are not a written tactic's run
/// (`compare::compare_new_nodes`), all equal, by kind. Measured 2026-12-06 (step 2j), as
/// predicted before the first run: the `by` token of every block, the parts (`intro` names,
/// `rw` rules and `]`, the head `cases h with`), the separators `;` / `<;>`, the `case`
/// headers, the alternative headers. Fixer round 2: `p14_decl_heads` adds 20 `by` tokens; the
/// block of `v09 second`, cut by a block comment that never ends, adds its `by` token (now
/// equal: its goal is admitted inside the block, as Lean's broken `tacticSeqBracketed` does) and
/// the token step of that broken sequence (a `Separator`, equal to Lean's node on the token).
/// Fixer round 2 (`tui-r2-elab`): `r2_binder_goals` adds 7 `by` tokens and 6 `case` / `next`
/// headers. Fixer round 3 (`tui-r3-parse`): the `r3_` fixtures add 15 `by` tokens and one
/// `<;>` separator. Fixer round 3 (`tui-r3-parse2`): its five `r3_` fixtures add 10 `by` tokens.
/// Fixer round 3e (`tui-r3-fix1`): the `r3e_` fixtures add 56 `by` tokens, 9 alternative
/// headers, 1 `case` header, 9 parts and 2 separators; one `by` more is equal than before the
/// round (`s08 try_then`, whose `try contradiction` failure is now certified, so `try` catches it).
/// Fixer round 3e, step 5 (`tui-r3-fix2`, D2): `r3e_d2 z5`, `z11`, `z13` run to Lean's end
/// (the zero case is `0`): 2 alternative headers, 1 `by` token and 1 part more are equal.
/// (Their `r3e_d2_numerals` entries left `DIFFERS`.)
/// The class fixtures `r3f_*` (`tui-r3-fix2`): 9 alternative headers, 16 `by` tokens and 7
/// parts more, all equal.
/// The class fixtures `r3g_*` (`tui-r3-fix3`): 23 `by` tokens and 1 part (`intro h` of
/// `r3g_specialize sp4`) more, all equal.
/// The parser's third fixer (`tui-r3-parse3`, S2-03): the `by` of `v10_unterminated_string
/// also_fine`, read since the unterminated string before it no longer swallows the file, equal.
/// The elaborator's fourth fixer (`tui-r3-fix4`, S2-04): the goals after a node that did not
/// run are not compared, so the 40 `by` tokens after an unsupported tactic are equal on their
/// goals before (`NEW_NODES_AFTER_OUTCOME`); with the class fixtures `r3i_*`, 48 `by` tokens,
/// 3 alternative headers, 2 `case` headers and 2 separators more are equal.
/// The release fixer of round 3 (`tui-r3-release`): the class fixtures `r3j_*` add 17 `by`
/// tokens, 6 separators and the 2 parts of `r3j_failed_run fr6`'s `all_goals intro h`
/// (one per run), all equal; a part is no longer matched with a run of its written tactic.
pub const NEW_NODES: &[(&str, usize)] = &[
    ("AltHeader", 46),
    ("ByToken", 470),
    ("CaseHeader", 30),
    ("Part", 93),
    ("Separator", 118),
];

/// Declarations admitted, with their reasons (see `compare::reasons_text`):
/// (fixture, declaration, reasons). The tactic proofs that ran to the end without a term are
/// the 28 compared declarations whose `by` blocks all succeeded; the 6 with Lean errors are
/// admitted after their failed proofs; `with_sorry_term` is the user's `sorry`.
pub const ADMITTED: &[(&str, &str, &str)] = &[
    ("gk01_legacy", "k_absurd", "unsupported_tactic"),
    ("gk01_legacy", "k_and_comm", "unsupported_tactic"),
    ("gk01_legacy", "k_change", "unsupported_tactic"),
    ("gk01_legacy", "k_clear", "unsupported_tactic"),
    ("gk01_legacy", "k_congr", "unsupported_tactic"),
    ("gk01_legacy", "k_contradiction", "without_term"),
    ("gk01_legacy", "k_decide", "unsupported_tactic"),
    ("gk01_legacy", "k_done", "unsupported_tactic"),
    ("gk01_legacy", "k_exact_q", "unsupported_tactic"),
    ("gk01_legacy", "k_exfalso", "proof_failed"),
    ("gk01_legacy", "k_exists", "without_term"),
    ("gk01_legacy", "k_ext", "unsupported_tactic"),
    ("gk01_legacy", "k_funext", "unsupported_tactic"),
    ("gk01_legacy", "k_grind", "unsupported_tactic"),
    ("gk01_legacy", "k_native", "unsupported_tactic"),
    ("gk01_legacy", "k_omega", "unsupported_tactic"),
    ("gk01_legacy", "k_or_false", "unsupported_tactic"),
    ("gk01_legacy", "k_revert", "unsupported_tactic"),
    ("gk01_legacy", "k_simp_all", "unsupported_tactic"),
    ("gk01_legacy", "k_simp_at", "unsupported_tactic"),
    ("gk01_legacy", "k_simp_none", "unsupported_tactic"),
    ("gk01_legacy", "k_split", "unsupported_tactic"),
    ("gk01_legacy", "k_subst", "unsupported_tactic"),
    ("gk01_legacy", "k_symm", "unsupported_tactic"),
    ("gk01_legacy", "k_trans", "unsupported_tactic"),
    ("gk01_legacy", "k_trivial_and", "without_term"),
    ("gk01_legacy", "k_trivial_true", "without_term"),
    ("gk02_user", "and_assoc'", "without_term"),
    ("gk02_user", "and_comm'", "without_term"),
    ("gk02_user", "bool_cases", "without_term"),
    ("gk02_user", "contra", "without_term"),
    ("gk02_user", "demorgan", "without_term"),
    ("gk02_user", "ex_true", "without_term"),
    ("gk02_user", "idfun_eq", "without_term"),
    ("gk02_user", "iff_swap", "without_term"),
    ("gk02_user", "imp_trans'", "without_term"),
    ("gk02_user", "modus", "without_term"),
    ("gk02_user", "nat_cases", "without_term"),
    ("gk02_user", "or_comm'", "without_term"),
    ("gk03_env", "b1", "without_term"),
    ("gk03_env", "b2", "without_term"),
    ("gk03_env", "b3", "without_term"),
    ("gk03_env", "e1", "without_term"),
    ("gk03_env", "e2", "without_term"),
    ("gk03_env", "eq1", "without_term"),
    ("gk03_env", "f1", "without_term"),
    ("gk03_env", "i1", "without_term"),
    ("gk03_env", "l1", "without_term"),
    ("gk03_env", "n1", "without_term"),
    ("gk03_env", "n2", "without_term"),
    ("gk03_env", "ob", "without_term"),
    ("gk03_env", "or3", "without_term"),
    ("gk03_env", "pr", "without_term"),
    ("gk03_env", "u1", "without_term"),
    ("gk04_syntax", "s07", "without_term"),
    ("gk04_syntax", "s09", "without_term"),
    ("gk04_syntax", "s11", "without_term"),
    ("gk04_syntax", "s13", "without_term"),
    ("gk04_syntax", "s16", "without_term"),
    ("gk04_syntax", "s17", "without_term"),
    ("gk04_syntax", "s18", "without_term"),
    ("gk04_syntax", "s19", "without_term"),
    ("gk04_syntax", "s21", "without_term"),
    ("gk04_syntax", "s22", "without_term"),
    ("gk04_syntax", "s24", "without_term"),
    ("gk05_state", "and_assoc'", "without_term"),
    ("gk05_state", "b2", "without_term"),
    ("gk05_state", "bool_cases", "without_term"),
    ("gk05_state", "demorgan", "without_term"),
    ("gk05_state", "eq1", "without_term"),
    ("gk05_state", "k_simp_at", "unsupported_tactic"),
    ("gk05_state", "k_subst", "unsupported_tactic"),
    ("gk05_state", "nat_cases", "without_term"),
    ("gk05_state", "or3", "without_term"),
    ("gk05_state", "pr", "without_term"),
    ("gk05_state", "u1", "without_term"),
    ("gk09_orelse", "o1", "unsupported_tactic"),
    ("gk09_orelse", "o2", "unsupported_tactic"),
    ("gk09_orelse", "o3", "unsupported_tactic"),
    ("gk10_combinators", "t1", "proof_failed"),
    ("gk10_combinators", "t2", "proof_failed"),
    ("gk10_combinators", "t3", "without_term"),
    ("gk10_combinators", "t4", "without_term"),
    ("gk10_combinators", "t5", "without_term"),
    ("gk10_combinators", "t6", "without_term"),
    ("gk11_unknown_field", "u2", "proof_failed"),
    ("gk11_unknown_field", "u3", "without_term"),
    ("gk11_unknown_field", "u4", "proof_failed"),
    ("gk12_misc", "m1", "without_term"),
    ("gk12_misc", "m10", "without_term"),
    ("gk12_misc", "m11", "without_term"),
    ("gk12_misc", "m12", "without_term"),
    ("gk12_misc", "m13", "without_term"),
    ("gk12_misc", "m14", "without_term"),
    ("gk12_misc", "m15", "without_term"),
    ("gk12_misc", "m16", "without_term"),
    ("gk12_misc", "m17", "unsupported_tactic"),
    ("gk12_misc", "m18", "proof_failed"),
    ("gk12_misc", "m3", "unsupported_tactic"),
    ("gk12_misc", "m4", "unsupported_tactic"),
    ("gk12_misc", "m5", "without_term"),
    ("gk12_misc", "m6", "without_term"),
    ("gk12_misc", "m7", "without_term"),
    ("gk12_misc", "m8", "without_term"),
    ("gk12_misc", "m9", "without_term"),
    ("gk13_private", "a11", "without_term"),
    ("gk13_private", "a6", "without_term"),
    ("gk13_private", "a7", "without_term"),
    ("gk13_private", "a8", "without_term"),
    ("p01_heuristic_close", "aesop_like", "without_term"),
    (
        "p01_heuristic_close",
        "decide_noproof",
        "unsupported_tactic",
    ),
    (
        "p01_heuristic_close",
        "decide_on_prop",
        "unsupported_tactic",
    ),
    ("p01_heuristic_close", "omega_false", "unsupported_tactic"),
    ("p01_heuristic_close", "omega_on_prop", "unsupported_tactic"),
    ("p01_heuristic_close", "simp_uses_hyp", "unsupported_tactic"),
    ("p02_logic_tactics", "t_apply_and", "without_term"),
    ("p02_logic_tactics", "t_assumption_none", "proof_failed"),
    ("p02_logic_tactics", "t_constructor_iff", "without_term"),
    ("p02_logic_tactics", "t_contradiction_none", "proof_failed"),
    ("p02_logic_tactics", "t_exact_wrong", "proof_failed"),
    ("p02_logic_tactics", "t_exfalso_then_exact", "proof_failed"),
    ("p02_logic_tactics", "t_intro_extra", "proof_failed"),
    ("p02_logic_tactics", "t_linarith", "unsupported_tactic"),
    ("p02_logic_tactics", "t_norm_num", "unsupported_tactic"),
    ("p02_logic_tactics", "t_rfl_iff", "without_term"),
    ("p02_logic_tactics", "t_simp_all", "unsupported_tactic"),
    ("p02_logic_tactics", "t_simp_and", "unsupported_tactic"),
    (
        "p02_logic_tactics",
        "t_simp_only_none",
        "unsupported_tactic",
    ),
    ("p02_logic_tactics", "t_trivial_and", "without_term"),
    ("p10_simp2", "g7", "unsupported_tactic"),
    ("p10_simp2", "g8", "unsupported_tactic"),
    ("p10_simp2", "g9", "unsupported_tactic"),
    ("p11_ppgoal", "pg1", "without_term"),
    ("p11_ppgoal", "pg2", "without_term"),
    ("p12_ppgoal", "pg1", "without_term"),
    ("p12_ppgoal", "pg2", "without_term"),
    ("p13_steppable", "t_admit", "user_sorry"),
    ("p13_steppable", "t_rename", "without_term"),
    ("p13_steppable", "t_rewrite", "without_term"),
    ("p13_steppable", "t_rewrite_rev", "without_term"),
    ("p14_decl_heads", "<example cmd 20>", "without_term"),
    ("p14_decl_heads", "Ns.h7", "without_term"),
    ("p14_decl_heads", "Ns.h8", "without_term"),
    ("p14_decl_heads", "h1", "without_term"),
    ("p14_decl_heads", "h10", "without_term"),
    ("p14_decl_heads", "h11", "without_term"),
    ("p14_decl_heads", "h12", "without_term"),
    ("p14_decl_heads", "h13", "without_term"),
    ("p14_decl_heads", "h14", "without_term"),
    ("p14_decl_heads", "h15", "without_term"),
    ("p14_decl_heads", "h16", "without_term"),
    ("p14_decl_heads", "h19", "without_term"),
    ("p14_decl_heads", "h2", "without_term"),
    ("p14_decl_heads", "h23", "without_term"),
    ("p14_decl_heads", "h24", "without_term"),
    ("p14_decl_heads", "h25", "without_term"),
    ("p14_decl_heads", "h3", "without_term"),
    ("p14_decl_heads", "h4", "without_term"),
    ("p14_decl_heads", "h5", "without_term"),
    ("p14_decl_heads", "h6", "without_term"),
    ("p14_decl_heads", "h9", "without_term"),
    ("p1_allgoals_abort", "t1", "proof_failed"),
    ("p2_anygoals_recover", "t2", "proof_failed"),
    ("p3_first_nested_by", "t3", "without_term"),
    ("p4_shadow", "t4", "without_term"),
    ("p4_shadow", "t5", "without_term"),
    ("p5_steps", "s1", "without_term"),
    ("p5_steps", "s2", "without_term"),
    ("p5_steps", "s3", "without_term"),
    ("p5_steps", "s4", "without_term"),
    ("p6_sorry", "f", "elab_error"),
    ("p6_sorry", "h1", "elab_error"),
    ("p6_sorry", "h3", "user_sorry"),
    ("p7_layout", "l1", "unsupported_tactic"),
    ("p7_layout", "l2", "without_term"),
    ("p7_layout", "l3", "without_term"),
    ("p8_fake", "f1", "unsupported_tactic"),
    ("p8_fake", "f10", "unsupported_tactic"),
    ("p8_fake", "f2", "unsupported_tactic"),
    ("p8_fake", "f3", "unsupported_tactic"),
    ("p8_fake", "f4", "unsupported_tactic"),
    ("p8_fake", "f5", "unsupported_tactic"),
    ("p8_fake", "f6", "proof_failed"),
    ("p8_fake", "f7", "unsupported_tactic"),
    ("p8_fake", "f8", "unsupported_tactic"),
    ("p8_fake", "f9", "unsupported_tactic"),
    ("p9_simp", "g1", "unsupported_tactic"),
    ("p9_simp", "g2", "unsupported_tactic"),
    ("p9_simp", "g3", "without_term"),
    ("p9_simp", "g4", "without_term"),
    ("p9_simp", "g5", "without_term"),
    ("p9_simp", "g6", "without_term"),
    ("r2_binder_goals", "apply_exists", "without_term"),
    ("r2_binder_goals", "case_body_below", "without_term"),
    ("r2_binder_goals", "constructor_exists", "without_term"),
    ("r2_binder_goals", "exists_right", "without_term"),
    ("r2_binder_goals", "next_body_below", "without_term"),
    ("r2_binder_goals", "refine_and", "without_term"),
    ("r2_binder_goals", "refine_exists", "without_term"),
    ("r3_attribute_command", "known", "without_term"),
    ("r3_attribute_command", "my_id_eq", "without_term"),
    ("r3_binder_notations", "e10", "without_term"),
    ("r3_binder_notations", "e2", "without_term"),
    ("r3_binder_notations", "e3", "without_term"),
    ("r3_binder_notations", "e4", "without_term"),
    ("r3_comment_after_by", "t", "proof_failed"),
    ("r3_comment_combinator", "t", "proof_failed"),
    ("r3_comment_later_tactic", "t", "proof_failed"),
    ("r3_cut_declarations", "r1", "unsupported_tactic"),
    ("r3_cut_declarations", "r7", "unsupported_tactic"),
    ("r3_cut_declarations", "r8", "without_term"),
    ("r3_error_position", "U.ok9", "without_term"),
    ("r3_error_position", "ok2", "without_term"),
    ("r3_local_layout", "a5", "without_term"),
    ("r3_local_layout", "a8", "without_term"),
    ("r3_local_layout", "after_s1", "without_term"),
    ("r3_local_layout", "m1", "without_term"),
    ("r3_local_layout", "m2", "unsupported_tactic"),
    ("r3_local_layout", "m3", "unsupported_tactic"),
    ("r3_local_layout", "m4", "without_term"),
    ("r3_scope_errors", "Geo.and_swap", "without_term"),
    ("r3_scope_errors", "keep_p", "without_term"),
    ("r3_unclosed_bracket", "d", "without_term"),
    ("r3_unread_commands", "after_mutual", "without_term"),
    ("r3_unread_commands", "and_left", "without_term"),
    ("r3_unread_commands", "incl", "without_term"),
    ("r3_variable_commands", "pq", "without_term"),
    ("r3e_cut_by_body", "body_cut", "proof_failed"),
    ("r3e_cut_no_goals", "nested_unfinished", "proof_failed"),
    ("r3e_cut_semicolon", "semicolon_cut", "proof_failed"),
    ("r3e_cut_seq", "open_seq", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w1", "elab_error"),
    ("r3e_d1b_blame_wrong", "w10", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w11", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w12", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w13", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w14", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w15", "elab_error"),
    ("r3e_d1b_blame_wrong", "w16", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w17", "proof_failed"),
    ("r3e_d1b_blame_wrong", "w2", "elab_error"),
    ("r3e_d1b_blame_wrong", "w3", "elab_error"),
    ("r3e_d1b_blame_wrong", "w4", "elab_error"),
    ("r3e_d1b_blame_wrong", "w5", "elab_error"),
    ("r3e_d1b_blame_wrong", "w6", "elab_error"),
    ("r3e_d1b_blame_wrong", "w8", "elab_error"),
    ("r3e_d1b_blame_wrong", "w9", "proof_failed"),
    ("r3e_d2_numerals", "z11", "without_term"),
    ("r3e_d2_numerals", "z13", "without_term"),
    ("r3e_d2_numerals", "z5", "unsupported_tactic"),
    ("r3e_d2_numerals", "z6", "without_term"),
    ("r3e_d2_numerals", "z7", "without_term"),
    ("r3e_d2_numerals", "z8", "without_term"),
    ("r3e_d2_numerals", "zw1", "elab_error"),
    ("r3e_d2_numerals", "zw2", "elab_error"),
    ("r3e_d2_numerals", "zw3", "proof_failed"),
    ("r3e_d4_kernel", "t1", "elab_error"),
    ("r3e_d4_kernel", "t10", "elab_error"),
    ("r3e_d4_kernel", "t2", "elab_error"),
    ("r3e_d4_kernel", "t3", "elab_error"),
    ("r3e_d4_kernel", "t4", "elab_error"),
    ("r3e_d4_kernel", "t5", "elab_error"),
    ("r3e_d4_kernel", "t6", "elab_error"),
    ("r3e_d4_kernel", "t7", "elab_error"),
    ("r3e_d4_kernel", "t8", "elab_error"),
    ("r3e_d4_kernel", "t9", "elab_error"),
    ("r3e_d5_status", "<example cmd 8>", "without_term"),
    ("r3e_d5_status", "<example cmd 9>", "elab_error"),
    ("r3e_d5_status", "h11", "without_term"),
    ("r3e_d5_status", "h12", "unsupported_tactic"),
    ("r3e_d5_status", "h13", "proof_failed"),
    ("r3e_d5_status", "h14", "user_sorry"),
    ("r3e_d5_status", "h15", "user_sorry"),
    ("r3e_d6_classes", "a1", "proof_failed"),
    ("r3e_d6_classes", "a2", "proof_failed"),
    ("r3e_d6_classes", "a3", "proof_failed"),
    ("r3e_d6_classes", "s1", "without_term"),
    ("r3e_d6_classes", "s2", "without_term"),
    ("r3e_d6_classes", "s3", "without_term"),
    ("r3e_d6_classes", "s4", "without_term"),
    ("r3e_distinct_tactics", "a1", "proof_failed"),
    ("r3e_distinct_tactics", "a2", "without_term"),
    ("r3e_distinct_tactics", "e1", "proof_failed"),
    ("r3e_distinct_tactics", "e2", "without_term"),
    ("r3e_distinct_tactics", "e3", "proof_failed"),
    ("r3e_distinct_tactics", "r1", "proof_failed"),
    ("r3e_distinct_tactics", "r2", "proof_failed"),
    ("r3e_distinct_tactics", "s1", "proof_failed"),
    ("r3e_distinct_tactics", "s2", "without_term"),
    ("r3e_distinct_terms", "dp", "elab_error"),
    ("r3e_distinct_terms", "ea", "elab_error"),
    ("r3e_distinct_terms", "eb", "elab_error"),
    ("r3e_distinct_terms", "ed", "elab_error"),
    ("r3e_rfl_shapes", "rn1", "proof_failed"),
    ("r3e_rfl_shapes", "rn2", "proof_failed"),
    ("r3e_rfl_shapes", "rn3", "proof_failed"),
    ("r3e_rfl_shapes", "rn4", "proof_failed"),
    ("r3e_rfl_shapes", "rn5", "proof_failed"),
    ("r3e_rfl_shapes", "rn6", "without_term"),
    ("r3e_rfl_shapes", "rn7", "without_term"),
    ("r3e_rfl_shapes", "rn8", "unsupported_tactic"),
    ("r3e_rfl_shapes", "tc1", "proof_failed"),
    ("r3e_tactic_sites", "ctor_not_inductive", "proof_failed"),
    ("r3e_tactic_sites", "extra_exact", "proof_failed"),
    ("r3e_tactic_sites", "focus_none", "proof_failed"),
    ("r3e_tactic_sites", "left_not_inductive", "proof_failed"),
    ("r3e_tactic_sites", "next_none", "proof_failed"),
    ("r3e_tactic_sites", "tag_many", "proof_failed"),
    ("r3e_tactic_sites", "tag_none", "proof_failed"),
    ("r3e_tactic_sites", "tag_one", "proof_failed"),
    ("r3e_tactic_sites", "then_none", "proof_failed"),
    ("r3e_tactic_sites", "unfinished", "proof_failed"),
    ("s03_intro_exact_apply", "<example cmd 5>", "without_term"),
    ("s03_intro_exact_apply", "and_intro_refine", "without_term"),
    ("s03_intro_exact_apply", "iff_constructor", "without_term"),
    ("s03_intro_exact_apply", "imp_self_intros", "without_term"),
    ("s03_intro_exact_apply", "imp_trans", "without_term"),
    ("s04_cases_rcases_obtain", "and_swap_rcases", "without_term"),
    ("s04_cases_rcases_obtain", "exfalso_absurd", "without_term"),
    ("s04_cases_rcases_obtain", "false_elim_tac", "without_term"),
    ("s04_cases_rcases_obtain", "or_swap_cases", "without_term"),
    ("s05_induction_simp_omega", "rw_chain", "without_term"),
    ("s06_have_show_specialize", "have_chain", "without_term"),
    ("s06_have_show_specialize", "nested_have_by", "without_term"),
    ("s06_have_show_specialize", "specialize_hyp", "without_term"),
    ("s07_structure_combinators", "all_sides", "without_term"),
    ("s07_structure_combinators", "bullets", "without_term"),
    ("s07_structure_combinators", "case_tags", "without_term"),
    ("s07_structure_combinators", "semi_seq", "without_term"),
    ("s08_first_try_repeat", "all_goals_first", "without_term"),
    ("s08_first_try_repeat", "any_goals_rfl", "without_term"),
    ("s08_first_try_repeat", "first_alt", "without_term"),
    ("s08_first_try_repeat", "repeat_split", "without_term"),
    ("s08_first_try_repeat", "try_then", "without_term"),
    ("s09_unicode", "and_or_mix", "without_term"),
    ("s09_unicode", "astral", "without_term"),
    ("s09_unicode", "astral_comment", "without_term"),
    ("s09_unicode", "forall_exists_swap", "without_term"),
    ("s09_unicode", "iff_not_not", "without_term"),
    ("s10_fail_mid", "fail_mid", "proof_failed"),
    ("s11_fail_nested", "fail_in_bullet", "proof_failed"),
    ("s11_fail_nested", "fail_in_case", "proof_failed"),
    ("s11_fail_nested", "fail_in_have", "proof_failed"),
    ("s12_unsolved_sorry", "unfinished", "proof_failed"),
    ("s12_unsolved_sorry", "unfinished_bullet", "proof_failed"),
    ("s12_unsolved_sorry", "with_sorry_term", "user_sorry"),
    ("s17_term_in_tactic", "refine_nested", "without_term"),
    ("v01_linear_long", "<example cmd 3>", "unsupported_tactic"),
    ("v01_linear_long", "chain_long", "without_term"),
    ("v01_linear_long", "iff_trans'", "without_term"),
    ("v01_linear_long", "or_shuffle", "without_term"),
    ("v02_nested_focus", "deep_bullets", "without_term"),
    ("v02_nested_focus", "deep_cases", "without_term"),
    ("v02_nested_focus", "mixed_focus", "without_term"),
    ("v02_nested_focus", "next_nested", "without_term"),
    ("v03_combinators", "all_goals_fail", "proof_failed"),
    ("v03_combinators", "any_goals_some", "without_term"),
    ("v03_combinators", "first_fails_inside", "without_term"),
    ("v03_combinators", "repeat_constructor", "proof_failed"),
    ("v03_combinators", "seq_chain", "without_term"),
    ("v03_combinators", "try_fail_then", "without_term"),
    ("v04_have_nested", "exact_nested_by", "without_term"),
    ("v04_have_nested", "have_anon", "without_term"),
    ("v04_have_nested", "have_three", "without_term"),
    ("v04_have_nested", "show_then", "without_term"),
    ("v05_calc_induction", "calc_eq", "unsupported_tactic"),
    ("v05_calc_induction", "cases_anon", "without_term"),
    ("v05_calc_induction", "cases_named", "unsupported_tactic"),
    ("v05_calc_induction", "rcases_deep", "without_term"),
    ("v06_fail_positions", "fail_first", "proof_failed"),
    ("v06_fail_positions", "fail_in_case", "proof_failed"),
    ("v06_fail_positions", "fail_in_deep_bullet", "proof_failed"),
    ("v06_fail_positions", "fail_in_first", "unsupported_tactic"),
    ("v06_fail_positions", "fail_in_have3", "proof_failed"),
    ("v06_fail_positions", "fail_in_nested_by", "proof_failed"),
    ("v06_fail_positions", "fail_in_next", "proof_failed"),
    ("v06_fail_positions", "fail_last", "proof_failed"),
    ("v07_unknown_unsolved", "term_sorry", "user_sorry"),
    ("v07_unknown_unsolved", "unknown_name", "unsupported_tactic"),
    ("v07_unknown_unsolved", "unsolved_in_bullet", "proof_failed"),
    ("v07_unknown_unsolved", "unsolved_two", "proof_failed"),
    ("v07_unknown_unsolved", "uses_contradiction", "without_term"),
    ("v07_unknown_unsolved", "uses_exfalso", "without_term"),
    ("v07_unknown_unsolved", "uses_exists", "without_term"),
    ("v07_unknown_unsolved", "uses_funext", "unsupported_tactic"),
    ("v07_unknown_unsolved", "uses_subst", "unsupported_tactic"),
    (
        "v07_unknown_unsolved",
        "with_sorry",
        "user_sorry+without_term",
    ),
    ("v08_parse_errors", "after_broken", "without_term"),
    ("v08_parse_errors", "after_oops", "proof_failed"),
    ("v08_parse_errors", "before_ok", "without_term"),
    ("r3f_cases_literal", "c1", "without_term"),
    ("r3f_cases_literal", "c6", "without_term"),
    ("r3f_cases_literal", "c7", "without_term"),
    ("r3f_cases_literal", "c8", "unsupported_tactic"),
    ("r3f_cases_literal", "cw1", "elab_error"),
    ("r3f_cases_literal", "cw2", "proof_failed"),
    ("r3f_other_eliminators", "r1", "without_term"),
    ("r3f_other_eliminators", "r2", "without_term"),
    ("r3f_other_eliminators", "r3", "unsupported_tactic"),
    ("r3f_other_eliminators", "r4", "without_term"),
    ("r3f_other_eliminators", "r5", "without_term"),
    ("r3f_repeat_ok", "rp2", "proof_failed"),
    ("r3f_scopes_nested", "A.a2", "without_term"),
    ("r3f_section_vars", "<example cmd 2>", "without_term"),
    ("r3f_section_vars", "<example cmd 5>", "without_term"),
    ("r3f_section_vars", "d1", "without_term"),
    ("r3f_section_vars", "t1", "without_term"),
    ("r3f_section_vars", "t2", "without_term"),
    // The class fixtures `r3g_*` (`tui-r3-fix3`).
    ("r3g_apply_fail", "ap1", "proof_failed"),
    ("r3g_apply_fail", "ap10", "unsupported_tactic"),
    ("r3g_apply_fail", "ap11", "without_term"),
    ("r3g_apply_fail", "ap2", "proof_failed"),
    ("r3g_apply_fail", "ap3", "proof_failed"),
    ("r3g_apply_fail", "ap4", "proof_failed"),
    ("r3g_apply_fail", "ap5", "proof_failed"),
    ("r3g_apply_fail", "ap6", "proof_failed"),
    ("r3g_apply_fail", "ap7", "proof_failed"),
    ("r3g_apply_fail", "ap8", "without_term"),
    ("r3g_apply_fail", "ap9", "proof_failed"),
    ("r3g_decl_heads", "<example cmd 10>", "without_term"),
    ("r3g_decl_heads", "<example cmd 15>", "elab_error"),
    ("r3g_specialize", "sp1", "without_term"),
    ("r3g_specialize", "sp2", "without_term"),
    ("r3g_specialize", "sp3", "without_term"),
    ("r3g_specialize", "sp4", "without_term"),
    ("r3g_specialize", "sp5", "without_term"),
    ("r3g_specialize", "sp6", "without_term"),
    ("r3g_specialize", "sp7", "without_term"),
    ("r3g_specialize", "sp8", "without_term"),
    ("r3g_unknown_names", "un1", "elab_error"),
    ("r3g_unknown_names", "un2", "elab_error"),
    ("r3g_unknown_names", "un3", "proof_failed"),
    ("r3g_unknown_names", "un4", "elab_error"),
    ("r3g_unknown_names", "un5", "proof_failed"),
    ("r3g_unknown_names", "un7", "proof_failed"),
    ("r3g_unknown_names", "un8", "elab_error"),
    ("v08_parse_errors", "broken_by", "unsupported_tactic"),
    ("v08_parse_errors", "tail_ok", "without_term"),
    ("v09_unterminated_comment", "first_ok", "without_term"),
    ("v09_unterminated_comment", "second", "proof_failed"),
    ("v10_unterminated_string", "fine", "without_term"),
    ("v10_unterminated_string", "also_fine", "without_term"),
    ("v13_unicode_text", "after_tab", "without_term"),
    ("v13_unicode_text", "café", "without_term"),
    ("v13_unicode_text", "αβ_comm", "without_term"),
    ("v13_unicode_text", "ω_imp", "without_term"),
    ("v13_unicode_text", "𝔸𝔹", "without_term"),
    ("v14_crlf_bom", "crlf_one", "without_term"),
    ("v14_crlf_bom", "crlf_two", "without_term"),
    ("v15_long_line", "wide", "without_term"),
    ("v15_long_line", "wide_tactics", "without_term"),
    ("v19_lsp_edited", "fail_first", "proof_failed"),
    ("v19_lsp_edited", "fail_in_case", "proof_failed"),
    ("v19_lsp_edited", "fail_in_deep_bullet", "proof_failed"),
    ("v19_lsp_edited", "fail_in_first", "unsupported_tactic"),
    ("v19_lsp_edited", "fail_in_have3", "proof_failed"),
    ("v19_lsp_edited", "fail_in_nested_by", "proof_failed"),
    ("v19_lsp_edited", "fail_in_next", "proof_failed"),
    ("v19_lsp_edited", "fail_last", "without_term"),
    // The class fixtures `r3i_*` (`tui-r3-fix4`): Lean's errors (unknown names, the prelude's
    // rejected declarations, failed steps), steps OxiLean does not run, tactic proofs without a
    // term.
    ("r3i_export_names", "inl_bad", "elab_error"),
    ("r3i_export_names", "succ_body", "elab_error"),
    ("r3i_guillemets", "«a b»", "without_term"),
    ("r3i_not_run", "nr_bullet", "unsupported_tactic"),
    ("r3i_not_run", "nr_case", "proof_failed"),
    ("r3i_not_run", "nr_failed", "proof_failed"),
    ("r3i_not_run", "nr_nested", "unsupported_tactic"),
    ("r3i_not_run", "nr_try", "unsupported_tactic"),
    ("r3i_not_run", "nr_unsupported", "unsupported_tactic"),
    ("r3i_prelude_soundness", "ble_bad", "elab_error"),
    ("r3i_prelude_soundness", "decEqDecide", "elab_error"),
    ("r3i_prelude_soundness", "efi", "elab_error"),
    ("r3i_prelude_soundness", "eti", "elab_error"),
    ("r3i_prelude_soundness", "pe_bad", "elab_error"),
    ("r3i_prelude_soundness", "sbeq", "elab_error"),
    ("r3i_prelude_soundness", "sub_bad", "elab_error"),
    ("r3i_prelude_soundness", "u0", "elab_error"),
    ("r3i_prelude_soundness", "unitRec", "elab_error"),
    ("r3i_repeat_runs", "rr1", "without_term"),
    ("r3i_repeat_runs", "rr2", "without_term"),
    ("r3i_repeat_runs", "rr3", "without_term"),
    // The class fixtures `r3j_*` (`tui-r3-release`): the failed steps of `all_goals`,
    // `any_goals` and `<;>` (Lean's errors; `ar5`, `fr4`: `any_goals` failing on every goal,
    // "could not check this step", counted with the steps OxiLean does not check), `fr7` a
    // tactic proof without a term. `ar1`, `ar3` and `fr6` are not admitted: Lean's kernel
    // rejects them ("declaration has metavariables"), and OxiLean leaves them out (`unsupported`).
    ("r3j_aborted_runs", "ar2", "proof_failed"),
    ("r3j_aborted_runs", "ar4", "proof_failed"),
    ("r3j_aborted_runs", "ar5", "unsupported_tactic"),
    ("r3j_aborted_runs", "ar6", "proof_failed"),
    ("r3j_aborted_runs", "ar7", "proof_failed"),
    ("r3j_aborted_runs", "ar8", "proof_failed"),
    ("r3j_aborted_runs", "ar9", "proof_failed"),
    ("r3j_failed_run", "fr1", "proof_failed"),
    ("r3j_failed_run", "fr2", "proof_failed"),
    ("r3j_failed_run", "fr3", "proof_failed"),
    ("r3j_failed_run", "fr4", "unsupported_tactic"),
    ("r3j_failed_run", "fr5", "proof_failed"),
    ("r3j_failed_run", "fr7", "without_term"),
    ("r3j_failed_run", "fr8", "proof_failed"),
];

/// Written tactics allowed to differ from Lean: (fixture, declaration, written path).
/// Fixer round 3e (`tui-r3-fix1`), each a named outcome, never the user's error:
/// - `r3e_tactic_sites then_none`: `exact hp <;> exact hp` where `t₁` closes the goal: Lean runs
///   `t₂` on no goal and reports nothing at that node, OxiLean's traced step holds the error of
///   the block's end (the run of the separator has no step for an unrun `t₂`).
pub const DIFFERS: &[(&str, &str, &[usize])] = &[("r3e_tactic_sites", "then_none", &[1])];

/// Steps that are the named outcome `unsupported tactic: <name>`, per name (at most).
pub const UNSUPPORTED: &[(&str, usize)] = &[
    ("absurd", 1),
    ("aesop", 1),
    ("calc", 1),
    ("change", 1),
    ("clear", 1),
    ("congr", 1),
    ("decide", 4),
    ("done", 2),
    ("exact", 5),
    ("exact?", 2),
    ("ext", 1),
    ("fail", 1),
    ("frobnicate", 1),
    ("funext", 2),
    ("grind", 1),
    ("let", 1),
    ("linarith", 2),
    ("match", 1),
    ("native_decide", 1),
    ("norm_num", 2),
    ("omega", 5),
    ("revert", 1),
    ("simp", 17),
    ("simp_all", 3),
    ("simpa", 1),
    ("split", 1),
    ("subst", 3),
    ("suffices", 1),
    ("symm", 2),
    ("tauto", 1),
    ("trans", 1),
];

/// Declarations with written tactics whose `by` blocks OxiLean does not reach:
/// (fixture, declaration, reason).
/// Two causes: the prelude has no arithmetic or order notation (`+`, `*`, `%`, `≤`, `<`, `>`,
/// `++`), and the definitions of `s14`-`s16` are not parsed or elaborated (`do` lambdas `(· + 1)`,
/// equation-style `def`s, `deriving`).
/// Fixer round 3e, step 4 (decision D3, `tui-r3-fix2`): an `instance` is the named outcome of
/// D3 (`h17`, `h18`: before, the library class `Inhabited`); a declaration that uses a type of
/// the file OxiLean did not elaborate names that type's own line (S1-11: `Color` is declared at
/// line 21, line 27 is the unread `def Color.next`).
pub const NOT_ELABORATED: &[(&str, &str, &str)] = &[
    (
        "gk03_env",
        "o1",
        "not elaborated: `Option` is a constant of Lean's library, which OxiLean does not",
    ),
    (
        "gk11_unknown_field",
        "u1",
        "Invalid field `foo`: The environment does not contain `List.foo`, so it is not p",
    ),
    (
        "p14_decl_heads",
        "h17",
        "not elaborated: OxiLean does not elaborate `instance` declarations yet (it would",
    ),
    (
        "p14_decl_heads",
        "h18",
        "not elaborated: OxiLean does not elaborate `instance` declarations yet (it would",
    ),
    (
        "v05_calc_induction",
        "add_zero'",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "v05_calc_induction",
        "zero_add'",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "v05_calc_induction",
        "list_len",
        "not elaborated: `List.length` is a constant of Lean's library, which OxiLean doe",
    ),
    // The class fixture `r3h_lit_tactic` (`tui-r3-parse3`, S2-03): an unterminated string inside
    // a tactic block. Lean reports it at its quote and keeps the partial command (its block cut
    // there: unsolved goals); OxiLean's command does not parse (deferred: partial commands).
    // (`v10_unterminated_string also_fine`, pinned here before, is read and checked since S2-03.)
    ("r3h_lit_tactic", "t_str", "not parsed as a command"),
    // Fixer round 3 (`tui-r3-parse`): an unclosed bracket in a tactic before the next command
    // (`a`: a doc comment, `c`: `theorem` after a line break). Lean reports the error at that
    // token and elaborates the partial syntax; OxiLean's command does not parse.
    ("r3_unclosed_bracket", "a", "not parsed as a command"),
    ("r3_unclosed_bracket", "c", "not parsed as a command"),
    // Fixer round 3: binder notations expanded as Lean expands them (`∃ x > 0, p`,
    // `∀ x ≤ n, p`, `∃ x ∈ s, p`), whose expansions need the order notation or `Membership`.
    (
        "r3_binder_notations",
        "e6",
        "not elaborated: OxiLean does not elaborate the notation `>` yet: Lean elaborates",
    ),
    (
        "r3_binder_notations",
        "e7",
        "not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates",
    ),
    (
        "r3_binder_notations",
        "e15",
        "not elaborated: `Membership` is a constant of Lean's library, which OxiLean does",
    ),
    // Fixer round 3 (`tui-r3-parse2`): a theorem of a namespace whose statement needs
    // `List.length` (the commands of the namespace around a parse error stay in it).
    (
        "r3_scope_errors",
        "Geo.len_self",
        "not elaborated: `List.length` is a constant of Lean's library, which OxiLean doe",
    ),
    (
        "s03_intro_exact_apply",
        "eq_rfl_tac",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "s04_cases_rcases_obtain",
        "exists_obtain",
        "not elaborated: OxiLean does not elaborate the notation `>` yet: Lean elaborates",
    ),
    (
        "s04_cases_rcases_obtain",
        "or_cases_plain",
        "not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates",
    ),
    (
        "s05_induction_simp_omega",
        "zero_add_ind",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "s05_induction_simp_omega",
        "length_append_ind",
        "not elaborated: OxiLean does not elaborate the notation `++` yet: Lean elaborate",
    ),
    (
        "s05_induction_simp_omega",
        "lin_arith",
        "not elaborated: OxiLean does not elaborate the notation `<` yet: Lean elaborates",
    ),
    (
        "s05_induction_simp_omega",
        "small_decide",
        "not elaborated: OxiLean does not elaborate the notation `*` yet: Lean elaborates",
    ),
    (
        "s05_induction_simp_omega",
        "simp_hyp",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "s06_have_show_specialize",
        "show_goal",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    (
        "s06_have_show_specialize",
        "have_this",
        "not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates",
    ),
    (
        "s07_structure_combinators",
        "next_blocks",
        "not elaborated: OxiLean does not elaborate the notation `%` yet: Lean elaborates",
    ),
    (
        "s09_unicode",
        "ne_le",
        "not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates",
    ),
    (
        "s10_fail_mid",
        "fail_then_more",
        "not elaborated: OxiLean does not elaborate the notation `>` yet: Lean elaborates",
    ),
    (
        "s12_unsolved_sorry",
        "with_sorry_tactic",
        "not elaborated: OxiLean does not elaborate the notation `*` yet: Lean elaborates",
    ),
    (
        "s14_do_state",
        "tick_run",
        "not elaborated: uses `tick` (line 3), which OxiLean did not elaborate",
    ),
    (
        "s15_defs_match",
        "fib_five",
        "not elaborated: uses `fib` (line 3), which OxiLean did not elaborate",
    ),
    (
        "s15_defs_match",
        "sumList_append",
        "not elaborated: uses `sumList` (line 8), which OxiLean did not elaborate",
    ),
    (
        "s15_defs_match",
        "headOr_cons",
        "not elaborated: uses `headOr` (line 12), which OxiLean did not elaborate",
    ),
    (
        "s16_structures",
        "Point.add_origin",
        "not elaborated: uses `Point` (line 3), which OxiLean did not elaborate",
    ),
    (
        "s16_structures",
        "next_next_next",
        "not elaborated: uses `Color` (line 21), which OxiLean did not elaborate",
    ),
    (
        "s16_structures",
        "double_eq",
        "not elaborated: OxiLean does not elaborate the notation `*` yet: Lean elaborates",
    ),
    (
        "s17_term_in_tactic",
        "calc_tactic",
        "not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates",
    ),
    (
        "s17_term_in_tactic",
        "nested_by_in_term",
        "not elaborated: OxiLean does not elaborate the notation `>` yet: Lean elaborates",
    ),
    (
        "s17_term_in_tactic",
        "show_from_tactic",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
    // Fixer round 3e (`tui-r3-fix1`): a declaration of the fixture `r3e_distinct_tactics` whose
    // statement needs `+`.
    (
        "r3e_distinct_tactics",
        "r3",
        "not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates",
    ),
];

/// Declarations with written tactics that are compared: (fixture, declaration).
pub const COMPARED: &[(&str, &str)] = &[
    ("s03_intro_exact_apply", "imp_trans"),
    ("s03_intro_exact_apply", "imp_self_intros"),
    ("s03_intro_exact_apply", "and_intro_refine"),
    ("s03_intro_exact_apply", "iff_constructor"),
    ("s03_intro_exact_apply", "<example cmd 5>"),
    ("s04_cases_rcases_obtain", "or_swap_cases"),
    ("s04_cases_rcases_obtain", "and_swap_rcases"),
    ("s04_cases_rcases_obtain", "false_elim_tac"),
    ("s04_cases_rcases_obtain", "exfalso_absurd"),
    ("s05_induction_simp_omega", "rw_chain"),
    ("s06_have_show_specialize", "have_chain"),
    ("s06_have_show_specialize", "specialize_hyp"),
    ("s06_have_show_specialize", "nested_have_by"),
    ("s07_structure_combinators", "semi_seq"),
    ("s07_structure_combinators", "all_sides"),
    ("s07_structure_combinators", "bullets"),
    ("s07_structure_combinators", "case_tags"),
    ("s08_first_try_repeat", "first_alt"),
    ("s08_first_try_repeat", "try_then"),
    ("s08_first_try_repeat", "repeat_split"),
    ("s08_first_try_repeat", "all_goals_first"),
    ("s08_first_try_repeat", "any_goals_rfl"),
    ("s09_unicode", "forall_exists_swap"),
    ("s09_unicode", "iff_not_not"),
    ("s09_unicode", "and_or_mix"),
    ("s09_unicode", "astral"),
    ("s09_unicode", "astral_comment"),
    ("s10_fail_mid", "fail_mid"),
    ("s11_fail_nested", "fail_in_bullet"),
    ("s11_fail_nested", "fail_in_have"),
    ("s11_fail_nested", "fail_in_case"),
    ("s12_unsolved_sorry", "unfinished"),
    ("s12_unsolved_sorry", "unfinished_bullet"),
    ("s17_term_in_tactic", "refine_nested"),
    // GK-M01..M03: all_goals with a failing goal, any_goals with a term error, a nested `by`
    // under `first`/`try` (steps and diagnostics equal Lean's).
    ("gk10_combinators", "t1"),
    ("gk10_combinators", "t2"),
    ("gk10_combinators", "t3"),
];

/// Written tactics whose term names a constant of Lean's library that OxiLean's prelude does not
/// have (fixture, declaration, path, constant): OxiLean reports the unknown constant (and the
/// term stands as `sorry`), Lean has none. Not a difference of the tactic. Empty since fixer
/// round 2 (GK-M07): such a step is the named outcome "unsupported" (a constant of Lean's
/// library), counted with the unsupported steps.
pub const ENVIRONMENT_GAPS: &[(&str, &str, &[usize], &str)] = &[];

/// Declarations whose diagnostics differ from Lean's for a named cause (fixture, declaration, a
/// text of the difference, the cause). Every entry must still be measured.
pub const DIAG_EXPLAINED: &[(&str, &str, &str, &str)] = &[
    ("gk01_legacy", "k_simp_all", "unsupported tactic: simp_all", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_omega", "unsupported tactic: omega", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_clear", "unsupported tactic: clear", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_revert", "unsupported tactic: revert", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_subst", "unsupported tactic: subst", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_symm", "unsupported tactic: symm", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_funext", "unsupported tactic: funext", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_change", "unsupported tactic: change", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_absurd", "unsupported tactic: absurd", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_congr", "unsupported tactic: congr", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_exact_q", "unsupported tactic: exact?", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_simp_at", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_exists", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("gk01_legacy", "k_trans", "unsupported tactic: trans", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_ext", "unsupported tactic: ext", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_and_comm", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("gk01_legacy", "k_or_false", "unsupported tactic: simpa", "named outcome: unsupported tactic"),
    ("gk05_state", "k_subst", "unsupported tactic: subst", "named outcome: unsupported tactic"),
    ("gk05_state", "k_simp_at", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("gk09_orelse", "o3", "cannot read the term", "term-level `<|>` (orElse) inside parentheses is not read by the present parser (deferred: engine port)"),
    ("gk10_combinators", "t3", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("gk12_misc", "m2", "its kernel rejected the term", "Lean reports `hpq` against `p` at the term of the `suffices` continuation, which is not in OxiLean's surface tree (GK-B04): no certificate places the mismatch, so OxiLean's kernel rejection is the declaration's kernel-only sentence (step 3 of the verdict design)"),
    ("gk12_misc", "m17", "unsupported tactic: done", "named outcome: unsupported tactic"),
    ("gk13_private", "a4", "Lean [(\"warning\"", "Lean's simp linter warns (variable head symbol); OxiLean has no linter"),
    ("p01_heuristic_close", "omega_on_prop", "unsupported tactic: omega", "named outcome: unsupported tactic"),
    ("p02_logic_tactics", "t_simp_and", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("p02_logic_tactics", "t_norm_num", "unsupported tactic: norm_num", "named outcome: unsupported tactic"),
    ("p02_logic_tactics", "t_linarith", "unsupported tactic: linarith", "named outcome: unsupported tactic"),
    ("p02_logic_tactics", "t_simp_all", "unsupported tactic: simp_all", "named outcome: unsupported tactic"),
    ("p02_logic_tactics", "t_intro_extra", "Tactic `introN` failed", "Lean reports the extra `intro` name, OxiLean the whole tactic"),
    ("p10_simp2", "g8", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("p10_simp2", "g9", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("p11_ppgoal", "pg1", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("p12_ppgoal", "pg1", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("p3_first_nested_by", "t3", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("p8_fake", "f4", "unsupported tactic: tauto", "named outcome: unsupported tactic"),
    ("p8_fake", "f5", "unsupported tactic: aesop", "named outcome: unsupported tactic"),
    ("p8_fake", "f7", "unsupported tactic: exact?", "named outcome: unsupported tactic"),
    ("p8_fake", "f9", "unsupported tactic: norm_num", "named outcome: unsupported tactic"),
    ("p8_fake", "f10", "unsupported tactic: linarith", "named outcome: unsupported tactic"),
    ("p9_simp", "g1", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("p9_simp", "g2", "unsupported tactic: simp", "named outcome: unsupported tactic"),
    ("v01_linear_long", "<example cmd 3>", "unsupported tactic: symm", "named outcome: unsupported tactic"),
    ("v05_calc_induction", "calc_eq", "unsupported tactic: calc", "named outcome: unsupported tactic"),
    ("v05_calc_induction", "cases_named", "`Nat.succ_ne_zero` is a constant of Lean's library", "named outcome: unsupported (a constant of Lean's library, which OxiLean does not load)"),
    ("v07_unknown_unsolved", "unknown_name", "unsupported tactic: frobnicate", "named outcome: unsupported tactic"),
    ("v07_unknown_unsolved", "uses_funext", "unsupported tactic: funext", "named outcome: unsupported tactic"),
    ("v07_unknown_unsolved", "uses_subst", "unsupported tactic: subst", "named outcome: unsupported tactic"),
    ("v13_unicode_text", "tabbed", "Lean [(\"error\"", "Lean rejects a tab character; OxiLean's lexer accepts it"),
    ("v13_unicode_text", "after_tab", "Lean [(\"error\"", "Lean rejects a tab character; OxiLean's lexer accepts it"),
    ("r3_comment_combinator", "t", "Unexpected tactic", "Lean logs the error of the bare token once per goal of `<;>`; a traced step holds one error"),
    ("r3_comment_later_tactic", "t", "Lean [(\"error\", (54, 81)), (\"warning\"", "Lean warns at the token cut from the block (unused `termination_by?`); OxiLean has no warning of a command's partial syntax"),
    ("r3_cut_declarations", "r1", "does not elaborate the notation `▸`", "named outcome: unsupported (`▸` is elaborated by a function of Lean's elaborator OxiLean does not have)"),
    ("r3_cut_declarations", "r7", "does not read the token `<|`", "named outcome: unsupported (a tactic's term with a token OxiLean's parser does not read)"),
    ("r3_local_layout", "m2", "unsupported tactic: suffices", "named outcome: unsupported tactic"),
    ("r3_local_layout", "m3", "unsupported tactic: let", "named outcome: unsupported tactic"),
    // Fixer round 3e (`tui-r3-fix1`).
    ("r3e_d1b_blame_wrong", "w16", "Tactic `introN` failed", "Lean reports the extra `intro` name, OxiLean the whole tactic"),
    // Fixer round 3e, step 5 (`tui-r3-fix2`, D2): the zero case is Lean's now; `z5`'s
    // successor case uses a constant of Lean's library.
    ("r3e_d2_numerals", "z5", "`Nat.succ_ne_zero` is a constant of Lean's library", "named outcome: unsupported (a constant of Lean's library, which OxiLean does not load)"),
    // Lean reports `rfl` twice: "Type mismatch" at `rfl` and the kernel's "Not a definitional
    // equality" at the declaration's name; OxiLean the first (D2 of the design).
    ("r3e_d1b_blame_wrong", "w15", "[\"Type mismatch\"], Lean [(\"error\", (952, 955)), (\"error\", (984, 987))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),
    ("r3e_d2_numerals", "zw1", "[\"Type mismatch\"], Lean [(\"error\", (1182, 1185)), (\"error\", (1205, 1208))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),
    ("r3e_d2_numerals", "zw2", "[\"Type mismatch\"], Lean [(\"error\", (1218, 1221)), (\"error\", (1249, 1252))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),
    ("r3e_d5_status", "h4", "Lean [(\"warning\"", "Lean's linters warn (a `def` of a proposition, a `simp` lemma with a variable head); OxiLean has no linter"),
    ("r3e_d6_classes", "s1", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3e_d6_classes", "s2", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3e_d6_classes", "s3", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3e_distinct_tactics", "s2", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3e_scope_variable", "plain", "Lean [(\"warning\"", "Lean warns of a section variable included but unused; OxiLean has no such warning"),
    ("r3e_tactic_sites", "next_none", "No goals to be solved", "Lean reports `next` without a goal at its `=>`, OxiLean at the whole `next` block"),
    // The class fixtures `r3f_*` (`tui-r3-fix2`).
    ("r3f_cases_literal", "c8", "`Nat.noConfusion` is a name Lean generates", "named outcome: unsupported (a constant Lean generates for `Nat`, which OxiLean's prelude does not have)"),
    ("r3f_cases_literal", "cw1", "[\"Type mismatch\"], Lean [(\"error\", (718, 721)), (\"error\", (742, 745))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),
    ("r3f_other_eliminators", "r3", "unsupported tactic: match", "named outcome: unsupported tactic (the tactic `match` needs Lean's match compilation)"),
    ("r3f_section_vars", "d1", "Lean [(\"warning\"", "Lean's linter warns (a `def` of a proposition); OxiLean has no linter"),
    // The class fixtures `r3g_*` (`tui-r3-fix3`).
    ("r3g_apply_fail", "ap8", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3g_decl_heads", "dh3", "Lean [(\"warning\"", "Lean's linter warns (a `simp` lemma with a variable head); OxiLean has no linter"),
    ("r3g_decl_heads", "dh9", "Lean [(\"error\"", "Lean rejects `@[reducible]` on an `abbrev` (already reducible: \"failed to set `[reducible]`\"); OxiLean does not validate attributes"),
    ("r3g_specialize", "sp1", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3g_specialize", "sp2", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3g_specialize", "sp3", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3g_specialize", "sp6", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3g_specialize", "sp8", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    // The class fixtures `r3i_*` (`tui-r3-fix4`).
    ("r3i_let_fun", "c3", "Lean [(\"warning\"", "Lean's unused-variables linter warns; OxiLean has no linter"),
    ("r3i_not_run", "nr_bullet", "unsupported tactic: omega", "named outcome: unsupported tactic"),
    ("r3i_not_run", "nr_try", "unsupported tactic: simp", "named outcome: unsupported tactic (`try` catches a failure, never a step OxiLean does not run)"),
    ("r3i_prelude_soundness", "sub_bad", "[\"Type mismatch\"], Lean [(\"error\", (1256, 1263)), (\"error\", (1285, 1288))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),
    ("r3i_prelude_soundness", "ble_bad", "[\"Type mismatch\"], Lean [(\"error\", (1298, 1305)), (\"error\", (1330, 1333))]", "Lean also reports the kernel's `Not a definitional equality` at the name; OxiLean reports the elaborator's `Type mismatch` at `rfl` only"),    // The class fixtures `r3j_*` (`tui-r3-release`).
    ("r3j_failed_run", "fr6", "Tactic `introN` failed", "Lean reports the extra `intro` name, OxiLean the whole tactic"),
];

/// Declarations whose `by` token / alternative headers differ from Lean's nodes after a named
/// outcome (an unsupported tactic, a declaration not elaborated): (fixture, declaration, count).
/// The elaborator's fourth fixer (`tui-r3-fix4`, S2-04): the goals after a step that did not
/// run, or that a failure stopped, are not known and not compared (OxiLean shows none); the 40
/// `by` tokens whose goals after followed an unsupported tactic left this list (they are equal
/// on their goals before).
pub const NEW_NODES_AFTER_OUTCOME: &[(&str, &str, usize)] = &[
    ("v13_unicode_text", "after_tab", 1),
    // Fixer round 3e (`tui-r3-fix1`): after the named outcomes of `DIFFERS`; `body_cut` is a
    // block whose `by` Lean's tree has no node for (the body cut by the next command).
    ("r3e_cut_by_body", "body_cut", 1),
];
