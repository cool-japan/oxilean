//! `frontend::decl_terms_at`: the term information of the declaration under a position (the API
//! step 3b builds on), for a term proof, a definition, and the outcomes of declarations whose
//! terms were not (all) elaborated.

use oxilean_elab::frontend::{
    decl_terms_at, elaborate_source, environment, EnvSetup, FileElab, FrontendOptions, TermsOutcome,
};
use oxilean_elab::info_tree::BinderOrigin;

fn elaborate(src: &str, term_info: bool) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.term_info = term_info;
    elaborate_source(src, &mut env, &opts)
}

fn at(src: &str, needle: &str) -> usize {
    src.find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in the source"))
}

#[test]
fn term_proof() {
    let src =
        "theorem and_swap (p q : Prop) (h : And p q) : And q p :=\n  And.intro h.right h.left\n";
    let file = elaborate(src, true);
    let terms = decl_terms_at(&file, at(src, "h.right")).unwrap_or_else(|| panic!("no decl"));
    assert_eq!(terms.outcome, TermsOutcome::Elaborated);
    assert_eq!(terms.decl.name.as_deref(), Some("and_swap"));
    let binders: Vec<String> = terms
        .binders()
        .iter()
        .map(|(_, b)| b.name.to_string())
        .collect();
    assert_eq!(binders, ["and_swap", "p", "q", "h"]);
    let (_, decl) = terms.binders()[0];
    assert_eq!(decl.origin, BinderOrigin::Declaration);
    // The innermost term at the `.` of `h.right`: the projection `h.right : q`, in a context
    // p q h (at `right` itself is the node of the projection function, as in Lean).
    let (info, data) = terms
        .term_at(at(src, ".right"))
        .unwrap_or_else(|| panic!("no term"));
    let data = data.unwrap_or_else(|| panic!("not elaborated: {info:?}"));
    let text = data.text.clone().unwrap_or_default();
    assert_eq!(text.ty.as_deref(), Some("q"));
    let locals: Vec<String> = data.lctx.iter().map(|e| e.name.to_string()).collect();
    assert_eq!(locals, ["p", "q", "h"]);
    // The body's expected type is the statement.
    let body = terms
        .terms()
        .into_iter()
        .find(|(r, _)| *r == (at(src, "And.intro"), src.trim_end().len()))
        .unwrap_or_else(|| panic!("no body term"));
    let body_text = body.1.text.clone().unwrap_or_default();
    assert_eq!(body_text.expected.as_deref(), Some("q ∧ p"));
    assert!(terms
        .references()
        .iter()
        .any(|(_, r)| r.name.to_string() == "h"));
}

#[test]
fn definition() {
    let src = "def twice (f : Nat → Nat) (x : Nat) : Nat := f (f x)\n";
    let file = elaborate(src, true);
    let terms = decl_terms_at(&file, at(src, "(f x)")).unwrap_or_else(|| panic!("no decl"));
    assert_eq!(terms.outcome, TermsOutcome::Elaborated);
    // At `f` inside the parentheses: the function `f : Nat → Nat`; at the space after it, the
    // application `f x : Nat`.
    let (_, data) = terms
        .term_at(at(src, "(f x)") + 1)
        .unwrap_or_else(|| panic!("no term"));
    let text = data.and_then(|d| d.text.clone()).unwrap_or_default();
    assert_eq!(text.expr.as_deref(), Some("f"));
    assert_eq!(text.ty.as_deref(), Some("Nat → Nat"));
    let (_, data) = terms
        .term_at(at(src, "(f x)") + 2)
        .unwrap_or_else(|| panic!("no term"));
    let text = data.and_then(|d| d.text.clone()).unwrap_or_default();
    assert_eq!(text.expr.as_deref(), Some("f x"));
    assert_eq!(text.ty.as_deref(), Some("Nat"));
    let binders: Vec<String> = terms
        .binders()
        .iter()
        .map(|(_, b)| b.name.to_string())
        .collect();
    assert_eq!(binders, ["twice", "f", "x"]);
}

#[test]
fn outcomes_of_terms_not_elaborated() {
    // A `match` on several scrutinees is part of the missing elaborator core.
    let src = "def both (a b : Nat) : Bool :=\n  match a, b with\n  | 0, 0 => true\n  | _, _ => false\n\nopen Nat\n";
    let file = elaborate(src, true);
    let terms = decl_terms_at(&file, at(src, "match")).unwrap_or_else(|| panic!("no decl"));
    assert_eq!(terms.outcome, TermsOutcome::Partly);
    let missing = terms.not_elaborated();
    assert!(
        missing
            .iter()
            .any(|(_, n)| n.form == "match" && n.cause.contains("several scrutinees")),
        "{missing:?}"
    );
    // The binders before the failure are there.
    assert!(terms
        .binders()
        .iter()
        .any(|(_, b)| b.name.to_string() == "a"));
    let open = decl_terms_at(&file, at(src, "open")).unwrap_or_else(|| panic!("no command"));
    assert_eq!(open.outcome, TermsOutcome::NoDeclaration);
    // Without recording.
    let plain = elaborate(src, false);
    let terms = decl_terms_at(&plain, at(src, "match")).unwrap_or_else(|| panic!("no decl"));
    assert_eq!(terms.outcome, TermsOutcome::NotRecorded);
    assert!(terms.terms().is_empty());
    // Between commands: nothing.
    assert!(decl_terms_at(&file, src.len() + 10).is_none());
}
