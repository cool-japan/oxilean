//! The corpus gate of the verdict (decision D1, section 2.10 of the design): over every step
//! fixture (recorded with real Lean 4.37), no diagnostic OxiLean charges to the user stands in a
//! command where Lean reports no error. There is no list of exceptions: a new false accusation
//! fails this test.
//!
//! It also asserts the claim of the status `checked` (no declaration OxiLean shows `checked` has
//! an error in Lean's record), and counts the true errors OxiLean turns into named outcomes
//! (commands where Lean reports an error and OxiLean names only its own limits); the count is
//! pinned, so a certificate that is lost shows.

#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{
    elaborate_source, environment, DeclStatus, EnvSetup, FrontendOptions, Severity,
};

/// Declarations OxiLean shows `checked` where Lean's record has an error in the command: a
/// new one fails the gate (the claim of `checked`, section 6 of the design). Each is an open
/// entry of round 3, named here with its reason.
const CHECKED_WITH_LEAN_ERROR: &[(&str, &str, &str)] = &[
    (
        "r3g_decl_heads",
        "dh9",
        "Lean's validation of the reducibility attributes (`@[reducible] abbrev`: \"failed to set \
         `[reducible]`, `dh9` is not currently `[semireducible]`, but `[reducible]`\"): OxiLean \
         does not validate attributes, so the declaration checks (round 3, tui-r3-fix3)",
    ),
    (
        "v13_unicode_text",
        "tabbed",
        "Lean's whitespace rule \"tabs are not allowed\" (a tab before the comment after the \
         value): OxiLean's tokenizer accepts a tab as whitespace, so the command parses and checks",
    ),
];

/// Commands with an error of Lean where OxiLean shows a named outcome and no user-charged error
/// (the design allows it: a lost message, never a false accusation). Pinned, with the number of
/// commands where Lean reports an error ([`LEAN_ERROR_COMMANDS`]) as its denominator. After
/// step 3 of the design: 45 of 162 (28 %) over every fixture (the 4 errors of
/// `r3e_duplicate_name` are certified). Decision D1 asks for a report when more than a third of
/// the true errors turn named (29 of 87 on the corpus of M2, another population): over the
/// fixtures before round 3e it is 38 of 86 (44 %), more than a third, reported as an open
/// point of round 3e. Measured against the pins before the round: 28 were named before (a tactic
/// or construct OxiLean does not implement: `gk01`, `p01`, `p02`, `p8`, `p10`, `gk09 o1`,
/// `v07 unknown_name`, `s10 fail_then_more`), 8 are decision D1's conversions (a failure
/// without a certificate is no longer caught by `first`: `gk09 o2`/`o3`, `gk12 m3`/`m4`,
/// `p7 l1`, `v06`/`v19 fail_in_first`, `v08 broken_by`), `gk12 m2` is a rejection of OxiLean's
/// kernel (the `suffices` continuation is not in OxiLean's surface tree), and
/// `r3_cut_declarations r9` (`h ¤ rfl`) withholds the certificate of a mismatch because a parse
/// error cuts the command on the line of its term.
/// Round 3 (`tui-r3-fix2`, decision D2): 42. A term-mode `rfl` whose two sides are certainly
/// distinct is Lean's "Type mismatch" at `rfl`, charged to the user (`r3e_d2_numerals` `zw1`,
/// `zw2`, `r3e_d1b_blame_wrong` `w15`, named before).
/// The class fixtures `r3f_*` (`tui-r3-fix2`): 44 of 167. Of their 5 commands with an error of
/// Lean, 3 are charged to the user (`r3f_cases_literal cw1`, `cw2`, `r3f_repeat_ok rp2`) and 2
/// are named outcomes: `r3f_class_instances myNat` (an `instance` of `Nat`, which is no class:
/// every `instance` is a named outcome of D3, OxiLean has no type classes to certify it by) and
/// `r3f_universes sortTwo` (`Prop` against `Sort 2`: the verdict certifies the distinctness of
/// propositions only, so a mismatch of sorts is the kernel's rejection, a limit).
/// The class fixtures `r3g_*` (`tui-r3-fix3`): 45 of 187. Of their 20 commands with an error of
/// Lean, 18 are charged to the user with Lean's message (8 `apply` failures, 7 unknown names, the
/// unknown name of a `#check`, the two `Type mismatch` of `r3g_decl_heads`), `r3g_decl_heads dh9`
/// is shown `checked` ([`CHECKED_WITH_LEAN_ERROR`]) and 1 is a named outcome:
/// `r3g_apply_fail ap10` (`apply h` with `h : ∀ n, n = n` against `a = b`: the conclusion
/// `?n = ?n` holds one metavariable twice, and OxiLean's verdict does not certify that no
/// assignment of it unifies with `a = b`, so the step is "OxiLean could not check this step"
/// with Lean's text after it).
/// The class fixtures `r3h_*` (`tui-r3-parse3`): 46 of 188. Their one declaration OxiLean reads
/// with an error of Lean is `r3h_where_fields`'s `instance : Two Nat where op := f 1` (Lean's
/// "Type mismatch" and "Fields missing"), a named outcome: it uses the class `Two`, which OxiLean
/// does not elaborate (D3). The commands of their literal errors are not parsed by OxiLean (no
/// declaration to count; Lean keeps the partial command, deferred).
/// The class fixtures `r3i_*` (`tui-r3-fix4`): 63 of 219. Of their 31 commands with an error
/// of Lean, none is shown `checked` (R4-S1: `bad : False := Classical.choice True` among them),
/// 14 carry an error charged to the user, and 17 are named outcomes: 9 of `r3i_prelude_soundness` (declarations that
/// use `Classical.choice`, `propext`, `Empty`, `False.rec`, `Eq.subst`, `DecidableEq`, `Int` or
/// a theorem of a type that is no proposition, whose mismatch the verdict does not certify), 3
/// of `r3i_export_names` (`open Or (inr) in`, `open Or hiding inl in`, the protected `add` under
/// `open Nat in`: Lean resolves nothing, OxiLean names its limit), `c7` (`fun x => x` without a
/// type) and `c10` (the hole `_`) of `r3i_let_fun`, `no_expected` (`⟨1, 2⟩` without an expected
/// type) of `r3i_pairs`, and `nr_unsupported`, `nr_nested` of `r3i_not_run` (Lean's `simp`
/// fails where OxiLean does not run `simp`). No entry of an earlier fixture moved.
/// The class fixtures `r3j_*` (`tui-r3-release`): 71 of 241. Of their 22 commands with an error
/// of Lean, none is shown `checked`, 14 carry an error charged to the user (the failed steps of
/// `r3j_failed_run` and `r3j_aborted_runs`, Lean's text at Lean's place; `ar1`, `ar3` and `fr6`,
/// whose aborted `all_goals` Lean's kernel rejects, add the named outcome at the name where
/// Lean's kernel reports "declaration has metavariables"), and 8 are named outcomes: the 6
/// definitions and `example` of `r3j_compiler_noncomputable` that Lean's compiler rejects
/// (OxiLean has no compiler: "OxiLean could not check …"), and `r3j_aborted_runs ar5` and
/// `r3j_failed_run fr4` (`any_goals` failing on every goal: "could not check this step: failed
/// on all goals", no certificate for the runs' errors). No entry of an earlier fixture moved.
const TRUE_ERRORS_NAMED: usize = 71;

/// Commands (declarations) of the fixtures with an error in Lean's record.
const LEAN_ERROR_COMMANDS: usize = 241;

#[derive(Default)]
struct Tally {
    accusations: Vec<String>,
    named_true_errors: Vec<String>,
    checked_with_lean_error: Vec<String>,
    lean_error_commands: usize,
    user_errors: usize,
}

fn tally() -> Tally {
    let mut t = Tally::default();
    for name in records::fixture_names() {
        let src = records::source(&name);
        let recs = records::load(&name);
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = elaborate_source(&src, &mut env, &FrontendOptions::default());
        let lean_error_in = |lo: usize, hi: usize| {
            recs.msgs
                .iter()
                .any(|m| m.severity == "error" && lo <= m.bytes.0 && m.bytes.0 <= hi)
        };
        for (index, decl) in file.decls.iter().enumerate() {
            let (lo, hi) = (decl.bytes.start, decl.bytes.end);
            let errors: Vec<_> = file
                .diagnostics
                .iter()
                .filter(|d| d.decl == Some(index) && d.severity == Severity::Error)
                .collect();
            let user: Vec<_> = errors.iter().filter(|d| d.blame.is_user()).collect();
            t.user_errors += user.len();
            let lean = lean_error_in(lo, hi);
            t.lean_error_commands += usize::from(lean);
            for d in &user {
                // The diagnostic's own place may lie past the command's range (a step of a block
                // the command owns): Lean's error must stand in the command or at that place.
                if !lean && !lean_error_in(d.bytes.start, d.bytes.end) {
                    t.accusations.push(format!(
                        "{name} {:?} ({lo}..{hi}): {}",
                        decl.name,
                        d.message.lines().next().unwrap_or_default()
                    ));
                }
            }
            if lean && decl.status == DeclStatus::Checked {
                t.checked_with_lean_error
                    .push(format!("{name} {:?}", decl.name));
            }
            if lean && user.is_empty() && errors.iter().any(|d| d.blame.is_limit()) {
                t.named_true_errors.push(format!("{name} {:?}", decl.name));
            }
        }
    }
    t
}

#[test]
fn no_user_charged_error_where_lean_reports_none() {
    let t = tally();
    assert!(
        t.accusations.is_empty(),
        "{} false accusations (an error charged to the user where Lean reports none):\n{}",
        t.accusations.len(),
        t.accusations.join("\n")
    );
    assert!(
        t.user_errors > 0,
        "the gate saw no user-charged error at all"
    );
    let known: Vec<String> = CHECKED_WITH_LEAN_ERROR
        .iter()
        .map(|(f, d, _)| format!("{f} {:?}", Some(*d)))
        .collect();
    assert_eq!(
        t.checked_with_lean_error, known,
        "declarations shown `checked` where Lean reports an error changed"
    );
    assert_eq!(
        (t.named_true_errors.len(), t.lean_error_commands),
        (TRUE_ERRORS_NAMED, LEAN_ERROR_COMMANDS),
        "true errors turned into named outcomes / commands with an error of Lean changed:\n{}",
        t.named_true_errors.join("\n")
    );
}
