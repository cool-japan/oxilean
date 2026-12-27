//! **Root auxiliaries, rule R1** (step S4w, part B, package 1), checked against real Lean's
//! answers. A command that names no declaration makes its auxiliary constants
//! (`mkAuxDeclName`) below the ROOT namespace, so a later `syntax (name := match_1)` is refused
//! by Lean. Inputs: `tests/fixtures/frontend/plain/use/pl_gen_rootaux_*.lean`, Lean's output in
//! `lean/`, goldparse records in `gold/`: the status is compared, and every tree up to the gap
//! (the whole file where known).
//!
//! `rootaux_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without it).

#[path = "common/mod.rs"]
mod common;
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::Frontend;
use plain_support::{layered, row_differences, Expected, NOT_PLAIN};

const DOUBT: &str = "GeneratedNameInDoubt";

macro_rules! refused {
    ($name:literal) => {
        Expected::GapAt(
            concat!("#guard_msgs (drop error) in\nsyntax (name := ", $name, ")"),
            &[NOT_PLAIN, DOUBT, $name],
        )
    };
}

/// The default run.
const ROWS: &[(&str, Expected)] = &[
    ("pl_gen_rootaux_guard_match", refused!("match_1")),
    ("pl_gen_rootaux_guard_grind", refused!("grind_1")),
    ("pl_gen_rootaux_discr", refused!("unsafe_1")),
    ("pl_gen_rootaux_discr_impl", refused!("unsafe_impl_2")),
    ("pl_gen_rootaux_discr_match", refused!("match_1")),
    ("pl_gen_rootaux_discr_simp", refused!("unsafe_1")),
    ("pl_gen_rootaux_omit", refused!("unsafe_6")),
    ("pl_gen_rootaux_grindpat", refused!("unsafe_5")),
    ("pl_gen_rootaux_var_unsafe", refused!("unsafe_1")),
    ("pl_gen_rootaux_var_grind", refused!("grind_2")),
    // A name with two indices (`mkChild`). Lean accepts it here (no auxiliary of the file has
    // it): the rule is wider than this file needs.
    (
        "pl_gen_rootaux_two_idx",
        Expected::GapAt(
            "syntax (name := match_1_2)",
            &[NOT_PLAIN, DOUBT, "match_1_2"],
        ),
    ),
];

/// The default run names the pattern command; under the opt-in the doubt stays a gap.
const TWO_RUNS: &[(&str, Expected, Expected)] = &[
    (
        "pl_gen_rootaux_simproc",
        Expected::GapAt("simproc_pattern%", &["UserCodeInForce"]),
        refused!("unsafe_4"),
    ),
    (
        "pl_gen_rootaux_simproc_match",
        Expected::GapAt("simproc_pattern%", &["UserCodeInForce"]),
        refused!("match_4"),
    ),
    (
        "pl_gen_rootaux_cbv",
        Expected::GapAt("cbv_simproc_pattern%", &["UserCodeInForce"]),
        refused!("unsafe_4"),
    ),
];

/// The free control: names of the same shape without an index (`match_x` at the root,
/// `N.unsafe_x` below a namespace) and a name with an index below a namespace (`N.match_1`).
/// Lean refuses none of them; its one message is the parse error at the last command.
const CONTROL: &str = "pl_gen_rootaux_ctl";

/// The differences of every row, under its label; the free control is a row that stays known.
fn differences(frontend_of: &dyn Fn() -> Frontend) -> Vec<(String, Vec<String>)> {
    let plain = frontend_of();
    let assumed = frontend_of().assume_user_code(true);
    let mut out = Vec::new();
    for &(id, exp) in ROWS.iter().chain([(CONTROL, Expected::Known)].iter()) {
        out.push((id.to_string(), row_differences(&plain, id, exp)));
    }
    for &(id, exp, under_opt_in) in TWO_RUNS {
        out.push((id.to_string(), row_differences(&plain, id, exp)));
        let label = format!("{id} (opt-in)");
        out.push((label, row_differences(&assumed, id, under_opt_in)));
    }
    out
}

#[test]
fn root_auxiliaries_follow_lean() {
    let out: Vec<String> = differences(&|| Frontend::new(layered(Vec::new())))
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// The planted faults of rule R1, each with the rows it changes and no other: the kinds cut to
/// `match_` (`RootAuxOnlyMatch`), the shape cut to one index (`RootAuxOneIndex`), the clause off
/// (`RootAuxOff`).
#[cfg(feature = "instrument-faults")]
#[test]
fn root_auxiliary_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let mut wrong = Vec::new();
    for (fault, caught) in [
        (
            FrontendFault::RootAuxOnlyMatch,
            &[
                "pl_gen_rootaux_guard_grind",
                "pl_gen_rootaux_discr",
                "pl_gen_rootaux_discr_impl",
                "pl_gen_rootaux_discr_simp",
                "pl_gen_rootaux_omit",
                "pl_gen_rootaux_grindpat",
                "pl_gen_rootaux_var_unsafe",
                "pl_gen_rootaux_var_grind",
                "pl_gen_rootaux_simproc (opt-in)",
                "pl_gen_rootaux_cbv (opt-in)",
            ][..],
        ),
        (
            FrontendFault::RootAuxOneIndex,
            &["pl_gen_rootaux_two_idx"][..],
        ),
        (
            FrontendFault::RootAuxOff,
            &[
                "pl_gen_rootaux_guard_match",
                "pl_gen_rootaux_guard_grind",
                "pl_gen_rootaux_discr",
                "pl_gen_rootaux_discr_impl",
                "pl_gen_rootaux_discr_match",
                "pl_gen_rootaux_discr_simp",
                "pl_gen_rootaux_omit",
                "pl_gen_rootaux_grindpat",
                "pl_gen_rootaux_var_unsafe",
                "pl_gen_rootaux_var_grind",
                "pl_gen_rootaux_two_idx",
                "pl_gen_rootaux_simproc (opt-in)",
                "pl_gen_rootaux_simproc_match (opt-in)",
                "pl_gen_rootaux_cbv (opt-in)",
            ][..],
        ),
    ] {
        for (label, d) in differences(&|| Frontend::new(layered(Vec::new())).with_fault(fault)) {
            if d.is_empty() == caught.contains(&label.as_str()) {
                wrong.push(format!("{fault:?} on {label}: {d:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn rootaux_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let ids: Vec<&str> = ROWS
        .iter()
        .map(|(id, _)| *id)
        .chain(TWO_RUNS.iter().map(|(id, _, _)| *id))
        .chain([CONTROL])
        .collect();
    plain_support::regenerate(&lean, "w11-s4w-rootaux", &[], &ids);
}
