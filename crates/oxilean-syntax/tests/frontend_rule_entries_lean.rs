//! **The file's own macro and elaborator entries per scope level** (wave W11, step S4d, entry
//! 2 (a)), checked against real Lean.
//!
//! `macroAttribute` and `commandElabAttribute` are `KeyedDeclsAttribute`s whose state lives in
//! a `ScopedEnvExtension` (`Lean/KeyedDeclsAttribute.lean`, lines 63-183;
//! `Lean/ScopedEnvExtension.lean`): `attribute [local command_elab k] f` adds an entry at the
//! current scope level only, so it ends with the `section` or `namespace` (`popScope`); an
//! erasure (`attribute [-command_elab] f`, `ExtensionState.erase`, lines 112-115) marks the
//! constant erased at the current level only, so it ends there too, and it removes every entry
//! of the constant, builtin ones included. The driver keeps the file's entries per level
//! (crate-private `frontend::rules`); an erasure it cannot place (a builtin or imported
//! constant) is the named gap `ElabCommandEffectUnknown`.
//!
//! The fixtures (`tests/fixtures/frontend/rule_entries/`, toolchain imports only; every rule is
//! an elaborator or macro of the file that does nothing, bound to `namespace` or `open`, so the
//! trees show whether the scoped syntax of `namespace Foo` came into force): a local
//! `command_elab` and a local `macro` entry inside a section, the commands after its `end`
//! (`r_local_end`: Lean's trees parse `fooTok`, known); the same command inside the section
//! (`r_local_in`, `r_local_macro_sec`: the named gap); a global entry erased
//! (`r_erase`: the builtin `namespace` runs again, known); an erasure inside a section, which
//! ends with it (`r_erase_sec`: the gap at the `namespace` after `end`); an erasure of the
//! builtin `Lean.Elab.Command.elabNamespace` (`r_erase_builtin`: Lean's "elaboration function
//! for `Lean.Parser.Command.namespace` has not been implemented"; the port's gap at the erasure);
//! one constant named twice by a command that adds and erases (`r_twice`: `elabAttr`,
//! `Lean/Elab/Declaration.lean` lines 301-340, adds and then erases per identifier, so the entry
//! is erased at the end, known; generator `handover/w11-s4d-work/rules3/gen-rules3.sh`); an
//! erasure naming a constant without the entry, which throws ("Cannot erase attribute", lines
//! 112-115 of `KeyedDeclsAttribute.lean`) and stops the command: written before the tagged
//! constant (`r_untag1`: the entry stays, Lean's `namespace` does nothing; the port's gap at the
//! `namespace`, since the entry is Lean code) and after it (`r_untag2`: the earlier erasure is
//! kept, known); an erasure through the other attribute (`r_erase_other`: `attribute [-macro]`
//! of a constant with only a `command_elab` entry throws, the entry stays: the gap at the
//! `namespace`; step S4f, finding B1, generator `handover/w11-s4f-work/re/gen-re.sh`).
//! Real Lean answered every file with `goldparse` of `gold-tools-v2` (`gold/<id>.jsonl`) and with
//! `lean` (`lean/<id>.txt`); the generator is `handover/w11-s4d-work/rules2/gen-rules2.sh` of the
//! corpus directory, and [`rule_entry_fixtures_regenerate`] runs `lean` again when
//! `OXILEAN_LEAN_BIN` is set, and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set (with the
//! toolchain's `lib/lean` in the caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/rule_entries")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every fixture compared tree by tree, with the command whose own gap is expected and its
/// cause.
const FILES: &[(&str, Option<(usize, &str)>)] = &[
    ("r_local_end", None),
    ("r_erase", None),
    ("r_twice", None),
    ("r_untag2", None),
    ("r_untag1", Some((8, "ElabCommandEffectUnknown"))),
    ("r_erase_other", Some((7, "ElabCommandEffectUnknown"))),
    ("r_local_in", Some((7, "ElabCommandEffectUnknown"))),
    ("r_local_macro_sec", Some((7, "ElabCommandEffectUnknown"))),
    ("r_erase_sec", Some((9, "ElabCommandEffectUnknown"))),
    ("r_erase_builtin", Some((3, "ElabCommandEffectUnknown"))),
    ("f_nested_elab_ns", Some((6, "ElabCommandEffectUnknown"))),
    ("f_nested_open_rule", Some((5, "MacroNotExpanded"))),
    ("f_open_in_rule", Some((4, "ElabCommandEffectUnknown"))),
    ("f_mutual_rule", Some((6, "ElabCommandEffectUnknown"))),
    ("f_mutual_preamble", None),
    ("f_mutual_plain", None),
    ("f_hygiene_false", Some((6, "MacroNotExpanded"))),
    ("f_attr_parser", Some((2, "ElabCommandEffectUnknown"))),
    ("f_attr_parser_local", Some((3, "ElabCommandEffectUnknown"))),
    ("f_init_body", None),
];

/// Rule E (step S4i): the fixtures tag their own elaborators and macros
/// (`@[command_elab …] def skipElab`, `@[macro …] def skipMacro`, Lean code outside
/// `command::macro_code`'s set); `command_elab` and `macro` are `R` rows of the door table, so
/// the state is the gap `UserCodeInForce` from that command on, before the gap each fixture
/// was written for (which the expectations below still name). The rules under test are
/// unchanged: every tree up to the expected gap is still compared with Lean's.
fn rule_e_gap(cause: &str) -> bool {
    common::is_rule_e_attribute_gap(cause, &["command_elab", "macro"])
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

fn run(frontend: &Frontend, id: &str) -> FileOutput {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

fn cause_name(cause: &StateGapCause) -> &'static str {
    match cause {
        StateGapCause::MacroScopeUnknown(_) => "MacroScopeUnknown",
        StateGapCause::MacroNotExpanded(_) => "MacroNotExpanded",
        StateGapCause::ElabCommandEffectUnknown(_) => "ElabCommandEffectUnknown",
        _ => "other",
    }
}

/// Compares one run with its gold file: the trees up to the expected gap and the gaps.
fn compare(id: &str, run: &FileOutput, expected: Option<(usize, &str)>, out: &mut Vec<Difference>) {
    let records: Vec<serde_json::Value> = read(&dir().join("gold").join(format!("{id}.jsonl")))
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    let gap = expected.map(|(g, _)| g);
    if commands.len() != ran.len() && gap.is_none() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        let gap_expected = gap.is_some_and(|g| i >= g);
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree && gap.is_none_or(|g| i <= g) {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        let rule_e = real_gap(&step.after).is_some_and(|g| rule_e_gap(&format!("{:?}", g.cause)));
        if !rule_e && real_gap(&step.after).is_some() != gap_expected {
            out.push((id.to_owned(), format!("c{i}: {:?}", step.after.unknown)));
        }
    }
    if let Some((g, name)) = expected {
        let cause = ran
            .get(g)
            .and_then(|c| real_gap(&c.after))
            .map(|g| g.cause.clone());
        let rule_e = cause
            .as_ref()
            .is_some_and(|c| rule_e_gap(&format!("{c:?}")));
        if !rule_e && cause.as_ref().map(cause_name) != Some(name) {
            out.push((
                id.to_owned(),
                format!("the gap: {cause:?}, expected {name}"),
            ));
        }
    }
}

/// The state's gap when it is a real one (`CommandStatus::Gap`): an Assumed state (step S4j,
/// `Frontend::assume_user_code`) passed over user code only.
fn real_gap(
    state: &oxilean_syntax::frontend::FrontendState,
) -> Option<&oxilean_syntax::frontend::StateGap> {
    match state.status() {
        oxilean_syntax::frontend::CommandStatus::Gap(g) => Some(g),
        _ => None,
    }
}

fn differences(frontend: &Frontend) -> Vec<Difference> {
    let mut out = Vec::new();
    for (id, expected) in FILES {
        compare(id, &run(frontend, id), *expected, &mut out);
    }
    out
}

/// **The gate**: every fixture read from text gives real Lean's trees; an entry in force
/// that the port cannot run, or an erasure it cannot place, is a named gap.
#[test]
fn rule_entries_equal_real_lean() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let d = differences(&frontend);
    assert!(d.is_empty(), "{d:#?}");
}

/// The base of the fault runs under the opt-in Assumed (`Frontend::assume_user_code(true)`,
/// step S4j): without a fault, every fixture is real Lean's with the expectations of [`FILES`]
/// (the gaps each fixture was written for) as its first real gaps; the user code of these
/// fixtures leaves the parser state alone.
#[test]
fn assumed_rule_entries_equal_real_lean() {
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .assume_user_code(true);
    let d = differences(&frontend);
    assert!(d.is_empty(), "{d:#?}");
}

/// The planted fault `LocalRuleEntriesSurviveEnd`: the local entries and erasures of a section
/// stay in force after its `end`, so the `namespace` after it is a gap where Lean's state is
/// known (`r_local_end` c10, and the carried state of every later row), and the erasure of
/// `r_erase_sec` still hides the global entry (no gap where Lean's `namespace` does nothing).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_local_rule_entries_surviving_end_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    // Rule E (step S4i): the fixtures' own `command_elab` / `macro` tags are registrations
    // whose gap hides the fault; the run passes over user code (the opt-in Assumed, step S4j).
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .assume_user_code(true)
        .with_fault(FrontendFault::LocalRuleEntriesSurviveEnd);
    let d = differences(&frontend);
    eprintln!("LocalRuleEntriesSurviveEnd: {d:#?}");
    let rows: std::collections::BTreeSet<String> = d
        .iter()
        .map(|(f, text)| format!("{f} {}", text.split(':').next().unwrap_or_default()))
        .collect();
    assert_eq!(
        rows.into_iter().collect::<Vec<_>>(),
        vec![
            "r_erase_sec c10",
            "r_erase_sec c9",
            "r_erase_sec the gap",
            "r_local_end c10",
            "r_local_end c11",
            "r_local_end c12",
            "r_local_end c13",
            "r_local_end c14",
        ]
    );
}

/// The planted fault `ErasureAnyAttribute` (the rule before step S4f, finding B1):
/// `attribute [-macro] skipElab` erases the `command_elab` entry, so the `namespace` of
/// `r_erase_other` is followed with the state known where Lean's entry still runs.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_erasure_of_any_attribute_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    // Rule E (step S4i): the fixtures' own `command_elab` / `macro` tags are registrations
    // whose gap hides the fault; the run passes over user code (the opt-in Assumed, step S4j).
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .assume_user_code(true)
        .with_fault(FrontendFault::ErasureAnyAttribute);
    let d = differences(&frontend);
    eprintln!("ErasureAnyAttribute: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(files.into_iter().collect::<Vec<_>>(), vec!["r_erase_other"]);
}

/// The regeneration: real Lean answers every file with the recorded output.
#[test]
fn rule_entry_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let out = std::env::temp_dir().join(format!("oxilean-w11-rentries-{}", std::process::id()));
    let strip = |text: &str| -> Vec<serde_json::Value> {
        text.lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).expect("JSON");
                if let Some(s) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
                    s.remove("seconds");
                }
                v
            })
            .collect()
    };
    for id in FILES.iter().map(|(id, _)| *id) {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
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
        let Some(goldparse) = &goldparse else {
            continue;
        };
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(&out)
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(format!("{id}.lean"))
            .current_dir(dir().join("use"))
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{id}: goldparse failed");
        let fresh = read(&out.join(format!("{id}.jsonl")));
        let recorded = read(&dir().join("gold").join(format!("{id}.jsonl")));
        assert!(
            strip(&fresh) == strip(&recorded),
            "{id}: goldparse's answer changed"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

/// Runs every fixture with a planted fault and returns the files with a difference.
#[cfg(feature = "instrument-faults")]
fn files_under(fault: oxilean_syntax::frontend::FrontendFault) -> Vec<String> {
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(fault);
    let d = differences(&frontend);
    eprintln!("{fault:?}: {d:#?}");
    let files: std::collections::BTreeSet<String> = d.into_iter().map(|(f, _)| f).collect();
    files.into_iter().collect()
}

/// The planted fault `MutualPreambleUnscoped` (finding A-F6): the `open Foo` of
/// `f_mutual_preamble`'s `mutual` block stays in force after it, so `zzz_mut` is read as Foo's
/// token where Lean reads an identifier.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_mutual_preamble_unscoped_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    assert_eq!(
        files_under(FrontendFault::MutualPreambleUnscoped),
        vec!["f_mutual_preamble".to_owned()]
    );
}

/// The planted fault `HygieneOptionIgnored` (finding A-F7): `mk_ns_unhyg`'s template is
/// instantiated with a macro scope, so its `namespace Foo` is an invalid scope and `fooTok`
/// is an identifier, in a state counted as known.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_hygiene_option_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    assert_eq!(
        files_under(FrontendFault::HygieneOptionIgnored),
        vec!["f_hygiene_false".to_owned()]
    );
}

/// The planted fault `ParserAttributeCommandIgnored` (finding A-F5): `attribute [term_parser]
/// zzzAttrP` is taken as without effect, so `zzz_attr` is an identifier in a state counted
/// as known.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_parser_attribute_command_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    assert_eq!(
        files_under(FrontendFault::ParserAttributeCommandIgnored),
        vec!["f_attr_parser".to_owned(), "f_attr_parser_local".to_owned()]
    );
}
