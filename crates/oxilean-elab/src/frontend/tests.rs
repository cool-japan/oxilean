//! Tests of the frontend.

use super::*;
use oxilean_parse::LspPosition;

fn elab(src: &str) -> FileElab {
    let (mut env, failures) = environment(EnvSetup::Prelude);
    assert!(failures.is_empty(), "{failures:?}");
    elaborate_source(src, &mut env, &FrontendOptions::default())
}

#[test]
fn empty_source_has_nothing() {
    let file = elab("  \n\t ");
    assert!(file.decls.is_empty());
    assert!(file.diagnostics.is_empty());
    assert!(file.info_trees.is_empty());
}

#[test]
fn every_command_gets_a_command_info_at_its_bytes() {
    let src = "-- ∀ → ⟨⟩\ndef a : Nat := 1\n\ndef b : Nat := 2\n";
    let file = elab(src);
    assert_eq!(file.decls.len(), 2);
    assert_eq!(file.info_trees.len(), 2);
    for (decl, tree) in file.decls.iter().zip(&file.info_trees) {
        let crate::info_tree::InfoTree::Node { info, .. } = tree else {
            panic!("root is not a node: {tree:?}");
        };
        assert_eq!(info.stx_range, (decl.bytes.start, decl.bytes.end));
        let text = &src[decl.bytes.start..decl.bytes.end];
        assert!(text.starts_with("def "), "{text:?}");
    }
    assert_eq!(file.decls[0].range.start, LspPosition::new(1, 0));
}

#[test]
fn elaboration_error_points_at_the_expression() {
    let src = "def d (h₁ : Nat) : Nat := Nat.add h₁ NoSuchName\n";
    let file = elab(src);
    let diag = file
        .first_error()
        .unwrap_or_else(|| panic!("expected an error: {file:?}"));
    assert!(diag.precise, "{diag:?}");
    let text = &src[diag.bytes.start..diag.bytes.end];
    assert!(text.contains("NoSuchName"), "{text:?}");
    // The range is in UTF-16 columns: `h₁` is one UTF-16 unit per character.
    let col = src[..diag.bytes.start]
        .chars()
        .map(char::len_utf16)
        .sum::<usize>();
    assert_eq!(diag.range.start, LspPosition::new(0, col as u32));
}

/// The kernel boundary (D4): a term OxiLean's kernel rejects without a certificate on the way
/// is the named outcome at the declaration's name, in words, never the kernel's expressions.
#[test]
fn kernel_rejection_is_a_named_outcome_at_the_name() {
    let src = "def a : Nat := 1\ntheorem bad : a = a := Nat.zero\n";
    let file = elab(src);
    let errors: Vec<_> = file
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{:?}", file.diagnostics);
    let d = errors[0];
    assert_eq!(d.decl, Some(1));
    assert_eq!(Some(d.bytes), file.decls[1].name_bytes);
    if matches!(d.cause, DiagnosticCause::Kernel(_)) {
        assert!(d.blame.is_limit());
        assert_eq!(file.decls[1].status, DeclStatus::Unsupported);
        assert!(
            d.message
                .starts_with("not elaborated: OxiLean could not check 'bad': its kernel"),
            "{}",
            d.message
        );
    }
}

#[test]
fn parse_error_is_reported_and_parsing_goes_on() {
    let src = "def a : Nat := 1\n)\ndef b : Nat := 2\n";
    let file = elab(src);
    assert!(file
        .diagnostics
        .iter()
        .any(|d| matches!(d.cause, DiagnosticCause::Parse(_))));
    assert_eq!(file.decls.len(), 2, "{:?}", file.decls);
}

#[test]
fn stop_at_first_error_marks_the_rest_not_reached() {
    let src = "def a : Nat := NoSuch\ndef b : Nat := 2\n";
    let (mut env, _) = environment(EnvSetup::Prelude);
    let file = elaborate_source(src, &mut env, &FrontendOptions::check_command());
    assert!(file.stopped_early);
    assert_eq!(file.decls[1].status, DeclStatus::NotReached);
}

#[test]
fn tactic_blocks_come_with_the_declaration() {
    let src = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
    let file = elab(src);
    assert_eq!(file.decls[0].tactic_blocks.len(), 1);
    assert_eq!(
        file.decls[0].tactic_blocks[0].step_texts(),
        vec!["exact hp"]
    );
}

#[test]
fn std_helpers_register_on_the_prelude() {
    let env = prelude_environment().unwrap_or_else(|e| panic!("{e}"));
    let mut again = env.clone();
    assert!(register_std_helpers(&mut again).is_empty());
    // The prelude states Lean's declarations only (R4-S1 of round 4): the std helpers' `Int`
    // constants are not in it (Lean's `Int` is not in OxiLean's prelude); `Eq.symm` is Lean's.
    assert!(env.contains(&oxilean_kernel::Name::str("Eq.symm")));
    for name in ["Int.le_refl", "Int.add_comm"] {
        assert!(
            !env.contains(&oxilean_kernel::Name::str(name)),
            "{name} is in the prelude"
        );
        assert!(
            again.contains(&oxilean_kernel::Name::str(name)),
            "{name} not registered"
        );
    }
}

/// GK-m07: Lean's `repeat` (`Lean.Elab.Tactic.evalRepeat`, a `while true` loop) has no bound; a
/// tactic that never fails never ends there (Lean 4.37, measured: memory grows until the process
/// is killed). OxiLean stops after `REPEAT_LIMIT` rounds and reports that, at the `repeat`.
#[test]
fn repeat_reports_reaching_its_bound() {
    let src = "theorem t3 : True := by\n  repeat skip\n  trivial\n";
    let file = elab(src);
    let errors: Vec<&FrontendDiagnostic> = file
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    let at = src.find("repeat skip").unwrap_or(0);
    assert_eq!(
        (errors[0].bytes.start, errors[0].bytes.end),
        (at, at + "repeat skip".len())
    );
    assert!(
        errors[0].message.contains(&format!(
            "OxiLean stopped `repeat` after {} rounds",
            crate::tactic::trace::walker::REPEAT_LIMIT
        )),
        "{}",
        errors[0].message
    );
    // R3-m6: the bound is said to be OxiLean's, and the step is not "Lean may accept it":
    // Lean's `repeat` runs into the heartbeat limit (recorded with real Lean 4.37).
    assert!(
        errors[0].message.contains("this bound is OxiLean's")
            && errors[0].message.contains("(deterministic) timeout")
            && !errors[0].message.contains("Lean may accept it"),
        "{}",
        errors[0].message
    );
    assert!(errors[0].blame.is_limit(), "{:?}", errors[0].blame);
    // A `repeat` whose tactic fails ends normally, without an error.
    let ok = elab("theorem t4 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  repeat constructor\n  exact hp\n  exact hq\n");
    assert!(
        !ok.diagnostics.iter().any(|d| d.severity == Severity::Error),
        "{:?}",
        ok.diagnostics
    );
}

/// GK-m08: a bare `anonymous`, `str`, `num` or `Name` does not reach into Lean's namespace
/// `Lean` (no file has it open without `open Lean`): Lean reports the unknown identifier.
#[test]
fn bare_names_do_not_resolve_into_lean_namespace() {
    for name in ["anonymous", "str", "num", "Name"] {
        let src = format!("theorem nm : True := by\n  have := {name}\n  trivial\n");
        let file = elab(&src);
        let at = src.find(&format!(":= {name}")).map_or(0, |k| k + 3);
        let unknown: Vec<(usize, usize)> = file
            .diagnostics
            .iter()
            .filter(|d| {
                d.message
                    .starts_with(&format!("Unknown identifier `{name}`"))
            })
            .map(|d| (d.bytes.start, d.bytes.end))
            .collect();
        assert_eq!(
            unknown,
            vec![(at, at + name.len())],
            "{name}: {:?}",
            file.diagnostics
        );
    }
    // The qualified name still names the constant.
    let file = elab("theorem nm : True := by\n  have := Lean.Name.anonymous\n  trivial\n");
    assert!(
        !file
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "{:?}",
        file.diagnostics
    );
}
