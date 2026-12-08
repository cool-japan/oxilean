//! Unit tests of the verdict: one per rule of the names verdict (a to h), the field verdict,
//! the guards, the certificates about goals and the surface text of [`present`].

use super::*;
use crate::elaborate::missing_core::{clear_file_gaps, note_file_gap};
use crate::elaborate::ElabError;
use oxilean_kernel::Environment;

/// Runs `f` with `cx` installed and no file gaps, and leaves the defaults behind.
fn with<R>(cx: VerdictCx, f: impl FnOnce() -> R) -> R {
    clear_file_gaps();
    install(cx);
    let out = f();
    clear();
    clear_file_gaps();
    out
}

fn limit_kind(e: &ElabError) -> Option<LimitKind> {
    match e {
        ElabError::Limit(l) => Some(l.kind),
        ElabError::User(_) => None,
    }
}

#[test]
fn rule_notation_head_is_a_named_outcome() {
    let env = Environment::new();
    let e = with(VerdictCx::default(), || names::unknown_name(&env, "+"));
    assert!(e.is_unsupported(), "{e:?}");
}

#[test]
fn rule_a_a_lean_keyword_is_never_an_unknown_name() {
    let env = Environment::new();
    for word in ["mutual", "termination_by", "deriving", "where"] {
        let e = with(VerdictCx::default(), || names::unknown_name(&env, word));
        assert_eq!(
            limit_kind(&e),
            Some(LimitKind::NotElaborated),
            "{word}: {e:?}"
        );
        assert!(e.text().contains("keyword"), "{word}: {}", e.text());
    }
}

#[test]
fn rule_b_the_declaration_itself_is_recursion() {
    let env = Environment::new();
    let cx = VerdictCx {
        decl_names: vec!["Foo.spin".to_string(), "spin".to_string()],
        namespace: Some("Foo".to_string()),
        ..VerdictCx::default()
    };
    let e = with(cx, || names::unknown_name(&env, "spin"));
    assert_eq!(limit_kind(&e), Some(LimitKind::NotElaborated), "{e:?}");
    assert!(e.text().contains("recursion"), "{}", e.text());
}

#[test]
fn rule_c_a_file_gap_by_prefix_is_named() {
    let env = Environment::new();
    let e = with(VerdictCx::default(), || {
        note_file_gap("o", 3);
        names::unknown_constant(&env, "o.x")
    });
    assert_eq!(limit_kind(&e), Some(LimitKind::FileGap), "{e:?}");
    assert!(e.text().contains("line 3"), "{}", e.text());
}

#[test]
fn rule_d_lean_library_names_and_generated_suffixes_are_named() {
    let env = Environment::new();
    // A generated name on a library base.
    let e = with(VerdictCx::default(), || {
        names::unknown_constant(&env, "Nat.succ.inj")
    });
    assert_eq!(limit_kind(&e), Some(LimitKind::LibraryConstant), "{e:?}");
    // A library name through an opened namespace.
    let cx = VerdictCx {
        opened: vec!["Classical".to_string()],
        ..VerdictCx::default()
    };
    let e = with(cx, || names::unknown_name(&env, "em"));
    assert_eq!(limit_kind(&e), Some(LimitKind::LibraryConstant), "{e:?}");
    // The same name with nothing opened is Lean's error too.
    let e = with(VerdictCx::default(), || names::unknown_name(&env, "em"));
    assert!(matches!(e, ElabError::User(_)), "{e:?}");
}

#[test]
fn rule_d_a_typo_on_a_library_base_stays_certain() {
    let env = Environment::new();
    let e = with(VerdictCx::default(), || {
        names::unknown_constant(&env, "Nat.succ_ne_zerox")
    });
    assert!(matches!(e, ElabError::User(_)), "{e:?}");
}

#[test]
fn rule_g_reading_guards_withhold_the_certificate() {
    let env = Environment::new();
    for cx in [
        VerdictCx {
            tail_unread: Some(4),
            ..VerdictCx::default()
        },
        VerdictCx {
            names_open: Some(2),
            ..VerdictCx::default()
        },
        VerdictCx {
            syntax_changed: Some(1),
            ..VerdictCx::default()
        },
    ] {
        let e = with(cx.clone(), || names::unknown_name(&env, "zzq_undefined"));
        assert_eq!(
            limit_kind(&e),
            Some(LimitKind::UnreadContext),
            "{cx:?}: {e:?}"
        );
    }
    // R2 does not withhold a certificate about goals; R1 and R3 do.
    let faithful = GoalEvidence {
        faithful: true,
        propositions: true,
    };
    let names_only = VerdictCx {
        names_open: Some(2),
        ..VerdictCx::default()
    };
    assert!(with(names_only, || certify_goals_remain(faithful)).is_ok());
    let tail = VerdictCx {
        tail_unread: Some(2),
        ..VerdictCx::default()
    };
    assert!(with(tail, || certify_goals_remain(faithful)).is_err());
}

#[test]
fn rule_h_an_unknown_name_is_lean_s_error() {
    let env = Environment::new();
    let e = with(VerdictCx::default(), || {
        names::unknown_name(&env, "zzq_undefined")
    });
    match e {
        ElabError::User(u) => {
            assert_eq!(u.cert.kind(), CertKind::UnknownName);
            assert_eq!(u.message, "Unknown identifier `zzq_undefined`");
            assert_eq!(u.subject.as_deref(), Some("zzq_undefined"));
        }
        other => panic!("expected a certified error, got {other:?}"),
    }
}

#[test]
fn field_verdict_certifies_only_field_complete_types() {
    let lean = || "Invalid field `foo`".to_string();
    let e = with(VerdictCx::default(), || {
        fields::unknown_field("Nat", "foo", lean)
    });
    assert!(matches!(e, ElabError::User(_)), "{e:?}");
    let e = with(VerdictCx::default(), || {
        fields::unknown_field("MyStruct", "foo", lean)
    });
    assert_eq!(limit_kind(&e), Some(LimitKind::CouldNotCheck), "{e:?}");
    let e = with(VerdictCx::default(), || {
        fields::unknown_field("List", "length", lean)
    });
    assert_eq!(limit_kind(&e), Some(LimitKind::LibraryConstant), "{e:?}");
    let e = with(VerdictCx::default(), || {
        fields::unknown_field("", "foo", lean)
    });
    assert_eq!(limit_kind(&e), Some(LimitKind::CouldNotCheck), "{e:?}");
}

#[test]
fn goal_certificates_need_fidelity_and_rigid_shapes() {
    let unfaithful = GoalEvidence {
        faithful: false,
        propositions: true,
    };
    let not_props = GoalEvidence {
        faithful: true,
        propositions: false,
    };
    let good = GoalEvidence {
        faithful: true,
        propositions: true,
    };
    with(VerdictCx::default(), || {
        assert!(certify_goals_remain(unfaithful).is_err());
        assert!(certify_goals_remain(not_props).is_err());
        assert!(certify_goals_remain(good).is_ok());
        assert!(certify_goal_shape(GoalShape::NoBinder, false, good).is_err());
        assert!(certify_goal_shape(GoalShape::NoBinder, true, unfaithful).is_err());
        assert!(certify_goal_shape(GoalShape::NoBinder, true, good).is_ok());
        assert!(certify_goal_shape(GoalShape::NoGoals, false, good).is_ok());
    });
}

#[test]
fn confirmed_classes_and_duplicates() {
    with(VerdictCx::default(), || {
        assert!(certify_confirmed(ConfirmedClass::ScopeVariable, true).is_ok());
        assert!(certify_confirmed(ConfirmedClass::CaseTagNotFound, false).is_err());
        assert!(certify_duplicate(true).is_ok());
        assert!(certify_duplicate(false).is_err());
    });
    // A scope variable may come from a `variable` OxiLean did not read.
    let names_open = VerdictCx {
        names_open: Some(1),
        ..VerdictCx::default()
    };
    assert!(with(names_open.clone(), || {
        certify_confirmed(ConfirmedClass::ScopeVariable, true)
    })
    .is_err());
    // The classes of Lean's own partial syntax hold whatever follows.
    let tail = VerdictCx {
        tail_unread: Some(1),
        ..VerdictCx::default()
    };
    assert!(with(tail, || certify_confirmed(
        ConfirmedClass::ByCutByComment,
        true
    ))
    .is_ok());
    assert_eq!(certify_written_sorry().kind(), CertKind::WrittenSorry);
}

#[test]
fn no_certificate_without_a_planted_fault() {
    assert!(forged_certificate().is_none());
}

#[test]
fn the_suffix_table_is_the_one_front_code_reads() {
    let script = include_str!("../../data/front_code.py");
    assert!(
        script.contains("generated_suffixes.txt"),
        "front_code.py must read the suffix table of the names verdict"
    );
    for row in names::generated_suffixes() {
        let sample = row.replace("_N", "_12");
        assert!(names::is_generated_suffix(&sample), "{row}");
    }
    assert!(names::is_generated_suffix("eq_1"));
    assert!(!names::is_generated_suffix("eq_"));
    assert!(!names::is_generated_suffix("succ_ne_zero"));
}

mod surface {
    use super::super::present::step_not_checked;
    use super::*;
    use crate::frontend::{DiagnosticCause, Severity};
    use oxilean_parse::{ByteRange, LspPosition, LspRange, Span};

    fn place() -> Place {
        Place {
            decl: Some(0),
            span: Span::new(0, 1, 1, 1),
            bytes: ByteRange { start: 0, end: 1 },
            range: LspRange {
                start: LspPosition {
                    line: 0,
                    character: 0,
                },
                end: LspPosition {
                    line: 0,
                    character: 1,
                },
            },
            precise: true,
        }
    }

    fn cause(what: &str) -> DiagnosticCause {
        DiagnosticCause::Elaboration(crate::elab_decl::DeclElabError::not_elaborated(what))
    }

    #[test]
    fn a_limit_of_a_declaration_is_not_elaborated() {
        let blame = Blame::Limit(Limit::new(LimitKind::NotElaborated, "x"));
        let d = present(blame, Site::Declaration, "x", cause("x"), place());
        assert_eq!(d.message, "not elaborated: x");
        assert_eq!(d.severity, Severity::Error);
        assert!(d.blame.is_limit());
    }

    #[test]
    fn a_user_error_carries_lean_s_words_alone() {
        let cert = certify_written_sorry();
        let d = present(
            Blame::User(cert),
            Site::Declaration,
            "declaration uses `sorry`",
            cause("x"),
            place(),
        );
        assert_eq!(d.message, "declaration uses `sorry`");
        assert_eq!(d.severity, Severity::Warning);
        assert!(d.blame.is_user());
    }

    #[test]
    fn a_step_oxilean_could_not_check_says_so() {
        let blame = Blame::Limit(Limit::new(LimitKind::CouldNotCheck, "x"));
        let d = present(blame, Site::Step, "the unifier failed", cause("x"), place());
        assert_eq!(
            d.message,
            "OxiLean could not check this step: the unifier failed. Lean may accept it."
        );
        assert_eq!(
            step_not_checked("Tactic `t` failed:\n\n⊢ p"),
            "OxiLean could not check this step: Tactic `t` failed. Lean may accept it.\n⊢ p"
        );
    }

    #[test]
    fn a_parse_error_is_named() {
        let d = present(
            Blame::Parser,
            Site::Declaration,
            "unexpected token",
            cause("x"),
            place(),
        );
        assert_eq!(d.message, "parse error: unexpected token");
    }
}
