//! **Rule R-10: the doubt about a name with macro scopes** (step S4w, package 10, entry S4w-48),
//! checked against real Lean's answers. A template of the file writes `zzf.match_1` with macro
//! scopes, and Lean's `match` in the same template makes the constant of just that name: Lean
//! refuses the parser definition, its token never exists. Before the package the port held the
//! state after it known, WITH the token.
//!
//! Inputs: `tests/fixtures/frontend/scoped_generated/use/`; Lean's output (4.37.0-rc1, one
//! process per file, started in `use/`): `lean/`. A row that stays known is compared with it
//! message by message: the last command of every file is `example (tok : Nat) : Nat := tok`, a
//! parse error exactly where the token `tok` exists. A row Lean answers otherwise than the known
//! state of the base must be a named gap at the command that uses the macro.
//!
//! `scoped_generated_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without
//! it).

#[path = "common/mod.rs"]
mod common;
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use plain_support::{check_status, gap_of, layered, read, Expected, NOT_PLAIN};
use std::path::PathBuf;

const DOUBT: &str = "GeneratedNameInDoubt";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/scoped_generated")
}

/// A gap at the first command that begins with the text, its cause naming the word.
macro_rules! gap {
    ($at:literal, $word:literal) => {
        Expected::GapAt($at, &[NOT_PLAIN, DOUBT, $word])
    };
}

/// A gap of clause W6 at the first command that begins with the text, naming the two names Lean
/// joins to the anonymous one.
macro_rules! joined {
    ($at:literal, $left:literal, $right:literal) => {
        Expected::GapAt(
            $at,
            &[
                NOT_PLAIN,
                DOUBT,
                concat!("joins `", $left, "✝` and ", $right),
                "`Name.append` gives the anonymous name",
            ],
        )
    };
}

/// Lean refuses the definition, or holds a constant the port does not: the known state of the
/// base was wrong.
const WRONG_ON_THE_BASE: &[(&str, Expected)] = &[
    ("k23_macro", gap!("zzmk", "match_1")),
    ("v2_macro_two_commands", gap!("zzmk", "match_1")),
    ("p10_struct_ii", gap!("zzmk", "injEq")),
    ("p10_proof", gap!("zzmk", "_proof_1")),
    // The private and the public form (`checkNotAlreadyDeclared` asks both).
    ("p10_priv_first", gap!("zzmk", "the private form")),
    ("p10_priv_second", gap!("zzmk", "match_1")),
    ("p10_ns_first", gap!("zzmk", "ZzN.zzf")),
    // `where zzgo` of a template below a definition whose name has no scopes (clause W2), the
    // identifier of `open N (x)` and `export N (x)` made by a macro inside the template.
    ("p10_where_anti", gap!("zzmk", "zzf.go")),
    ("p10_nest_open", gap!("zzmk", "zzq.zzgo")),
    ("p10_nest_export", gap!("zzmk", "zzq.zzgo")),
    // The same below an instance without a name: no text declares its name, which has no scopes
    // (clause W2, second half).
    // Clause W6 makes the gap first: the name of the instance may have scopes too.
    ("p10_inst_where", joined!("zzmk", "inst", "`zzgo✝")),
    ("p10_inst_where_ns", joined!("zzmk", "inst", "`zzgo✝")),
    // A definition whose body a macro of the file rewrites (clause W4).
    ("p10_abs_open", gap!("zzmk", "zzS.zzx")),
    // The same below a namespace that exists: Lean finds two constants for the identifier of
    // `open zzN (x)` and of `export zzN (x)`. The tables of the possible targets take no name with
    // scopes that the port does not hold (entry S4w-60); the question about each absent candidate
    // makes the gap.
    ("p10_abs_set2", gap!("zzmk", "zzS.zzN.zzx")),
    ("p10_abs_exp2", gap!("zzmk", "zzS.zzN.zzx")),
];

/// Clause W6: Lean refuses a later declaration of the file, whose parser definition the known
/// state of the base held with its token. (`Error: invalid `Name.append`, ..` in the recorded
/// answers is a panic of Lean: what a command writes to standard error is one of its messages,
/// `stderrAsMessages`, `Lean/CoreM.lean`.)
const JOINED_WRONG_ON_THE_BASE: &[(&str, Expected)] = &[
    // A `let rec` inside `zzgo` lands at the root: its name given to a second macro, and by the use.
    ("c10_anon_letrec_arg", joined!("zzmk", "zzf", "`zzgo✝")),
    ("c10_anon_letrec_out", joined!("zzmk zzh", "zzf", "`zzgo✝")),
    // `injEq` of an anonymous constructor stands at the root.
    ("c10_anon_ctor", joined!("zzmk", "zzI", "`zzc✝")),
    ("c10_anon_sctor", joined!("zzmk", "zzS", "`zzc✝")),
    // Two anonymous constructors in one type, and in two commands: Lean refuses the type.
    ("c10_anon_two_ctors", joined!("zzmk zzN", "zzN.zzI", "`zz")),
    ("c10_anon_two_uses", joined!("zzmk zzN", "zzN.zzI", "`zzc✝")),
    // The current namespace has the scopes: `with_weak_namespace` takes such a name.
    ("c10_weakns_casesOn", joined!("zzmk", "zzW", "`zzS✝")),
    ("p10_w6_syntax", joined!("zzmk", "zzW", "`zzK✝")),
    // A computed field is a `def` with the joined name: here it declares the namespace's own name.
    ("p10_w6_cfield", joined!("zzmk zzc", "zzN.zzE", "`zzhash✝")),
    // Two `let rec` with scopes, one inside the other, below a definition without.
    (
        "p10_w6_letrec2",
        joined!("zzmk zzf zzh", "zzf.zzgo", "`zzin✝"),
    ),
    // An instance without a name, on a type with scopes: its name has fresh ones.
    ("p10_w6_inst", joined!("zzmk zzh", "inst", "`zzgo✝")),
    // The `let rec` of a term macro stands below the `where zzgo` of the text; the definition has
    // no scopes.
    (
        "c2_where_hidden",
        joined!("zzmk zzf zzh", "zzf.zzgo", "a `let rec` of another text"),
    ),
    // `initialize zzr`: the `let rec` of the body stands below the written name, not `initFn`;
    // of its own text, of a term macro of the file, and of one of an import.
    ("c2_init_own", joined!("zzmk", "zzr", "`zzg✝")),
    (
        "c2_init_hidden",
        joined!("zzmk zzh", "zzr", "a `let rec` of another text"),
    ),
    (
        "c2_imp_init",
        joined!("zzmk zzh", "zzx", "a `let rec` of another text"),
    ),
    // `initFn` itself below a current namespace with scopes.
    ("c2_init_weakns", joined!("zzmk zzr", "zzW", "`initFn✝")),
];

/// The rows that import a module of `use/`, and the module.
const IMPORTS: &[(&str, &str)] = &[("c2_imp_init", "C2Mod")];

/// Clause W6 by reading: a macro of the file puts a `let rec` of its template below a definition
/// whose name has scopes, and below a `let rec` with scopes of an `initialize` whose name has none.
/// Lean was not asked (no answer in `lean/`).
const JOINED_BY_READING: &[(&str, Expected)] = &[
    (
        "p10_w6_rewritten",
        joined!("zzmk", "zzf", "a `let rec` of another text"),
    ),
    (
        "p10_w6_init_within",
        joined!("zzmk zzr zzh", "zzr.zzgo", "a `let rec` of another text"),
    ),
];

/// Clause W6 where the known state of the base was Lean's: a cost.
const JOINED_COST: &[(&str, Expected)] = &[
    // The matcher of the anonymous name is no `match_1` with the scopes of the template.
    ("c10_rootaux", joined!("zzmk", "zzf", "`zzgo✝")),
    // Lean refuses the definition of the block, but adds the parser definition beside it.
    ("c10_anon_mutual", joined!("zzmka", "zzf", "`zzgo✝")),
];

/// Lean accepts the name, and so did the base: gaps by the width of rule (a), a cost. The
/// constant Lean makes is `Name.str`-built (`rec`, `eq_def`: the component stands BEHIND the
/// scopes), or no constant at all (an inherited field).
const COST: &[(&str, Expected)] = &[
    ("p10_struct_iii", gap!("zzmk", "zzS.rec")),
    ("p10_eq_def", gap!("zzmk", "eq_def")),
    ("p10_inh_field", gap!("zzmk", "zzS.zzx")),
];

/// The landed gap of a name without scopes, whose generator a template runs.
const AS_LANDED: &[(&str, Expected)] = &[
    ("p10_anti_two", gap!("zzmk zzf zzf.match_1", "match_1")),
    ("p10_anti_mutual", gap!("zzmk zzf zzf.match_1", "match_1")),
    (
        "p10_inst_erased",
        gap!("@[term_parser] def instZzCNat", "instZzCNat"),
    ),
    // Clause W6 leaves the template alone, no name of which has scopes: the gap is the instance of
    // a class of the toolchain, at the parser definition.
    (
        "p10_w6_inst_plain",
        Expected::GapAt("@[term_parser] def zzh", &["ForeignInstance"]),
    ),
];

/// The gap of the default run of three rows above, whose template writes the class of an instance:
/// which constant that is, is not known (step S4w, part B, entry S4w-81), and the instance is the
/// gap before the rule is asked. The opt-in does not ask for it: there they are rows of the rule.
const CLASS_OF_A_TEMPLATE: &[(&str, Expected)] = &[
    (
        "p10_inst_where",
        Expected::GapAt("zzmk", &["ForeignInstance"]),
    ),
    (
        "p10_inst_where_ns",
        Expected::GapAt("zzmk", &["ForeignInstance"]),
    ),
    (
        "p10_inst_erased",
        Expected::GapAt("@[term_parser] def instZzCNat", &["ForeignInstance"]),
    ),
];

/// The gap of the row in the default run, where it is not the rule's.
fn before_the_rule(id: &str) -> Option<Expected> {
    let row = CLASS_OF_A_TEMPLATE.iter().find(|(i, _)| *i == id);
    row.map(|(_, exp)| *exp)
}

/// The controls: another expansion, no scopes on one side, a name no generator makes, a root
/// auxiliary, the conditional members of a structure (`Name.str`-built, and kept so). Known, with
/// Lean's messages.
const CONTROLS: &[&str] = &[
    "p10_ctl_two_macros",
    "p10_ctl_same_twice",
    "p10_ctl_nested",
    "p10_ctl_plain_then_template",
    "p10_ctl_template_then_plain",
    "p10_ctl_free_below",
    "p10_ctl_rootaux",
    "p10_ext",
    "p10_ext_iff",
    // Clause W6: one side of every join, or neither, has scopes.
    "c10_anon_letrec_arg_plain",
    "c10_anon_letrec_plain",
    "c10_anon_ctor_plain",
    "c10_anon_rest_plain",
    "c10_weakns_casesOn_plain",
    "p10_w6_match",
    "c2_where_hidden_plain",
    "c2_init_own_plain",
];

/// The run of a file of `use/`, and the differences between it and the expectation.
fn row(frontend: &Frontend, id: &str, exp: Expected) -> (FileOutput, Vec<String>) {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let run = frontend.parse_file(&text, &config);
    let mut out = Vec::new();
    check_status(id, &run, &text, exp, &mut out);
    if gap_of(&run).is_none() {
        let port: Vec<String> = run
            .commands
            .iter()
            .flat_map(|c| &c.output.messages)
            .map(|m| {
                let (line, column) = (m.position.line, m.position.column);
                format!("{}:{line}:{column}: error: {}", m.file_name, m.data)
            })
            .collect();
        let answer = dir().join("lean").join(format!("{id}.txt"));
        let recorded =
            std::fs::read_to_string(&answer).unwrap_or_else(|e| format!("no answer: {e}"));
        let lean: Vec<&str> = recorded.lines().filter(|l| !l.starts_with("rc=")).collect();
        if port != lean {
            out.push(format!("{id}: messages {port:?}, Lean {lean:?}"));
        }
    }
    (run, out)
}

/// Every row that is a named gap.
fn gap_rows() -> impl Iterator<Item = &'static (&'static str, Expected)> {
    WRONG_ON_THE_BASE
        .iter()
        .chain(JOINED_WRONG_ON_THE_BASE)
        .chain(JOINED_COST)
        .chain(COST)
        .chain(AS_LANDED)
}

/// The differences of every row, in the default run and under the opt-in (the doubt is no user
/// code: both have the same rows, but for [`CLASS_OF_A_TEMPLATE`]).
fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for (tag, opt_in) in [("", false), (" (opt-in)", true)] {
        let made = |summaries| frontend_of(summaries).assume_user_code(opt_in);
        let alone = made(Vec::new());
        let mut importing = Vec::new();
        for &(id, module) in IMPORTS {
            let (run, wrong) = row(&alone, module, Expected::Known);
            out.push((format!("{module}{tag}"), wrong));
            importing.push((id, made(vec![ModuleSummary::of_run(&run)])));
        }
        let controls = CONTROLS.iter().map(|&id| (id, Expected::Known));
        let gaps = gap_rows().chain(JOINED_BY_READING).copied();
        for (id, exp) in gaps.chain(controls) {
            let frontend = importing
                .iter()
                .find(|(importer, _)| *importer == id)
                .map_or(&alone, |(_, frontend)| frontend);
            let exp = before_the_rule(id).filter(|_| !opt_in).unwrap_or(exp);
            out.push((format!("{id}{tag}"), row(frontend, id, exp).1));
        }
    }
    out
}

#[test]
fn names_with_macro_scopes_follow_lean() {
    let out: Vec<String> = differences(&|summaries| Frontend::new(layered(summaries)))
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// The rows a planted defect turns and should not, or does not turn and should.
#[cfg(feature = "instrument-faults")]
fn wrongly_turned<const N: usize>(
    faults: [(oxilean_syntax::env::generated::ScopedFault, Vec<&str>); N],
) -> Vec<String> {
    use oxilean_syntax::frontend::FrontendFault;
    let mut wrong = Vec::new();
    for (fault, caught) in faults {
        let planted = FrontendFault::ScopedNames(fault);
        for (label, d) in
            differences(&|summaries| Frontend::new(layered(summaries)).with_fault(planted))
        {
            let id = label.trim_end_matches(" (opt-in)");
            let asked = label != id || before_the_rule(id).is_none();
            if d.is_empty() == (asked && caught.contains(&id)) {
                wrong.push(format!("{fault:?} on {label}: {d:?}"));
            }
        }
    }
    wrong
}

/// The planted defects of the rule, each with the rows it turns and no other.
#[cfg(feature = "instrument-faults")]
#[test]
fn scoped_name_faults_are_caught() {
    use oxilean_syntax::env::generated::ScopedFault;
    let below_scoped = [
        "k23_macro",
        "v2_macro_two_commands",
        "p10_struct_ii",
        "p10_priv_first",
        "p10_priv_second",
        "p10_ns_first",
        "p10_struct_iii",
        "p10_eq_def",
        "p10_inh_field",
    ];
    let by_plain_parent = ["p10_where_anti", "p10_nest_open", "p10_nest_export"];
    let by_rewritten = ["p10_abs_open", "p10_abs_set2", "p10_abs_exp2"];
    let every_gap = [
        &below_scoped[..],
        &by_plain_parent,
        &by_rewritten,
        &["p10_proof"],
    ]
    .concat();
    let wrong = wrongly_turned([
        (ScopedFault::NameNotAsked, every_gap.clone()),
        (ScopedFault::GapQuestionsAsResolution, every_gap),
        (
            ScopedFault::ErasedAcrossViews,
            [
                &below_scoped[..],
                &[
                    "p10_ctl_plain_then_template",
                    "p10_ctl_rootaux",
                    "p10_w6_match",
                ],
            ]
            .concat(),
        ),
        (
            ScopedFault::RecordsNotTransported,
            vec![
                "p10_ctl_same_twice",
                "p10_ctl_free_below",
                "p10_ext",
                "p10_ext_iff",
            ],
        ),
        (ScopedFault::TwinNotAsked, vec!["p10_priv_first"]),
        (ScopedFault::PlainParentNotAsked, by_plain_parent.to_vec()),
        (
            ScopedFault::EveryPlainParentAsked,
            vec!["p10_ctl_plain_then_template"],
        ),
        // The parent `zzS.zzN` of the two other rows of `by_rewritten` is in doubt itself: the
        // second half of clause W2 holds them too.
        (ScopedFault::PlainEntriesDropped, vec!["p10_abs_open"]),
        (
            ScopedFault::RootAuxAsked,
            vec!["p10_ctl_rootaux", "p10_w6_match"],
        ),
        (ScopedFault::PrivatePrefixFirst, vec!["p10_priv_first"]),
        // `GeneratedParentNotAsked` turns no row: clause W6 holds the instances without a name
        // (its unit test: `a_generated_parent_without_scopes_is_asked`).
        (ScopedFault::GeneratedParentNotAsked, vec![]),
    ]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The planted defects of clause W6, as a whole and one per place.
#[cfg(feature = "instrument-faults")]
#[test]
fn joined_name_faults_are_caught() {
    use oxilean_syntax::env::generated::ScopedFault;
    // The rows of clause W6, by the place that makes the gap.
    let joins: [&[&str]; 8] = [
        &[
            "c10_anon_letrec_arg",
            "c10_anon_letrec_out",
            "c10_rootaux",
            "c10_anon_mutual",
            "c2_init_own",
        ],
        &[
            "c10_anon_ctor",
            "c10_anon_sctor",
            "c10_anon_two_ctors",
            "c10_anon_two_uses",
        ],
        &["c10_weakns_casesOn", "c2_init_weakns"],
        &["p10_w6_syntax"],
        &["p10_w6_cfield"],
        &["p10_w6_letrec2"],
        &["p10_w6_inst", "p10_inst_where", "p10_inst_where_ns"],
        &[
            "p10_w6_rewritten",
            "c2_where_hidden",
            "c2_init_hidden",
            "c2_imp_init",
            "p10_w6_init_within",
        ],
    ];
    let wrong = wrongly_turned([
        // Clause W6. Off as a whole every row of it has the known state of the base again, or the
        // landed gap of another clause (the instances of W2, the uses of two constructors).
        (ScopedFault::JoinsNotAsked, joins.concat()),
        (ScopedFault::JoinWithLetRecNotAsked, joins[0].to_vec()),
        (ScopedFault::JoinWithConstructorNotAsked, joins[1].to_vec()),
        (ScopedFault::JoinWithNamespaceNotAsked, joins[2].to_vec()),
        (ScopedFault::JoinWithSyntaxNameNotAsked, joins[3].to_vec()),
        (
            ScopedFault::JoinWithComputedFieldNotAsked,
            joins[4].to_vec(),
        ),
        (ScopedFault::JoinBelowLetRecNotAsked, joins[5].to_vec()),
        (ScopedFault::JoinBelowUnnamedNotAsked, joins[6].to_vec()),
        (ScopedFault::JoinWithHiddenLetRecNotAsked, joins[7].to_vec()),
    ]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn scoped_generated_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    // The modules first: their `.olean` files go to a directory of their own on Lean's path.
    let made = std::env::temp_dir().join(format!("oxilean-scoped-{}", std::process::id()));
    std::fs::create_dir_all(&made).expect("the directory of the modules");
    for (_, module) in IMPORTS {
        let status = common::lean_command(&lean)
            .arg("-o")
            .arg(made.join(format!("{module}.olean")))
            .arg(format!("{module}.lean"))
            .current_dir(dir().join("use"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{module}: not compiled");
    }
    let mut path = vec![made.clone()];
    if let Some(callers) = std::env::var_os("LEAN_PATH") {
        path.extend(std::env::split_paths(&callers));
    }
    let path = std::env::join_paths(path).expect("Lean's path");
    let ids = gap_rows()
        .map(|(id, _)| *id)
        .chain(CONTROLS.iter().copied());
    for id in ids {
        let output = common::lean_command(&lean)
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &path)
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded: Vec<&str> = recorded.lines().filter(|l| !l.starts_with("rc=")).collect();
        assert_eq!(
            text.trim_end(),
            recorded.join("\n").trim_end(),
            "{id}: lean's answer changed"
        );
    }
    std::fs::remove_dir_all(&made).expect("the directory of the modules goes");
}
