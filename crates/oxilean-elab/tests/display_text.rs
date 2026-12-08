//! No internal form on any surface (part 4 of decision D4 of the verdict design): over every
//! step fixture (the acceptance inputs `r3e_*` among them), no text OxiLean shows the user
//! contains a fallback of the printer or a debug form of the kernel. The texts read are the
//! ones the command line, the language server and the terminal client print: every
//! diagnostic message, every goal of every traced step before and after it (its `case`
//! header, hypothesis lines and target, as `$/lean/plainGoal` prints it), every step error,
//! and the term hover at every position of the source (the subject, its type, the expected
//! type, the "not elaborated" cause, the local context).
//!
//! The forbidden texts: `#` before a digit (a loose bound variable), `fvar_` / `_fvar` (a free
//! variable without a name), `.{` (universe levels of a constant), `?m.` (an anonymous
//! metavariable), `λ ` / `Π ` (the kernel's binders), `Name(` / `Str(` / `Anonymous` (a
//! `Debug` name), `_example_` / `_instance_` before a digit (OxiLean's internal names of
//! anonymous commands), `line <n>, column <n>` (a position of the message's own, S2-09: the
//! surface shows one position, in Lean's convention, beside the message). A named
//! metavariable `?n` is Lean's own text and is allowed.

#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use oxilean_elab::info_tree::hover_info_in;

/// The forbidden text `text` contains, if any.
fn internal_form(text: &str) -> Option<&'static str> {
    const PLAIN: &[&str] = &[
        "fvar_",
        "_fvar",
        ".{",
        "?m.",
        "λ ",
        "Π ",
        "Name(",
        "Str(",
        "Anonymous",
    ];
    if let Some(p) = PLAIN.iter().find(|p| text.contains(**p)) {
        return Some(p);
    }
    let before_digit = |prefix: &str| {
        text.match_indices(prefix).any(|(i, _)| {
            text[i + prefix.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
    };
    [
        ("#", "#<digit>"),
        ("_example_", "_example_<digit>"),
        ("_instance_", "_instance_<digit>"),
    ]
    .into_iter()
    .find(|(prefix, _)| before_digit(prefix))
    .map(|(_, name)| name)
    .or_else(|| own_position(text).then_some("line <n>, column <n>"))
}

/// Whether `text` carries a position of its own (`line 3, column 20`): the surface shows the
/// position once, in Lean's convention, beside the message (S2-09), and a second one in the
/// text (the legacy parser's, column from 1) would contradict it.
fn own_position(text: &str) -> bool {
    text.match_indices("line ").any(|(i, _)| {
        let rest = &text[i + "line ".len()..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && rest[digits..].starts_with(", column ")
    })
}

/// Every text of `source` (fixture `name`) OxiLean shows, with where it is shown.
fn shown_texts(name: &str, source: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let (mut env, _) = environment(EnvSetup::Prelude);
    let file = elaborate_source(source, &mut env, &FrontendOptions::default());
    for d in &file.diagnostics {
        out.push((
            format!("{name} diagnostic {:?}", d.bytes),
            d.message.clone(),
        ));
    }
    for decl in &file.decls {
        let Some(trace) = &decl.trace else {
            continue;
        };
        for step in &trace.steps {
            let at = format!("{name} {} step {:?} {:?}", trace.decl, step.path, step.text);
            for goal in step.goals_before.iter().chain(&step.goals_after) {
                out.push((format!("{at} goal"), goal.pretty.clone()));
                for hyp in &goal.hyps {
                    out.push((format!("{at} hypothesis"), hyp.ty.clone()));
                    if let Some(v) = &hyp.value {
                        out.push((format!("{at} hypothesis value"), v.clone()));
                    }
                }
            }
            if let Some(e) = &step.error {
                out.push((format!("{at} error"), e.message.clone()));
            }
        }
    }
    let mut last: Option<(usize, usize)> = None;
    for (byte, _) in source.char_indices() {
        let Some(h) = hover_info_in(&file.info_trees, byte) else {
            continue;
        };
        if last == Some(h.range) {
            continue;
        }
        last = Some(h.range);
        let at = format!("{name} hover {:?}", h.range);
        let texts = [
            h.name.as_ref().map(|n| n.to_string()),
            h.expr_text.clone(),
            h.type_text.clone(),
            h.expected_text.clone(),
            h.not_elaborated.clone(),
        ];
        for t in texts.into_iter().flatten() {
            out.push((at.clone(), t));
        }
        for entry in &h.local_context {
            out.push((format!("{at} context"), entry.to_string()));
        }
    }
    out
}

#[test]
fn no_internal_form_on_any_surface() {
    let names = records::fixture_names();
    assert!(!names.is_empty(), "no step fixtures found");
    let mut found: Vec<String> = Vec::new();
    let mut read = 0usize;
    for name in &names {
        let source = records::source(name);
        for (at, text) in shown_texts(name, &source) {
            read += 1;
            if let Some(form) = internal_form(&text) {
                found.push(format!("{at}: `{form}` in {text:?}"));
            }
        }
    }
    assert!(read > 0, "no text was read");
    assert!(
        found.is_empty(),
        "{} texts shown with an internal form:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn the_forbidden_texts_are_recognised() {
    for bad in [
        "#0 = a",
        "_fvar.12",
        "fvar_3",
        "Eq.{1} a b",
        "?m.3 = b",
        "λ x, x",
        "Π x, p",
        "Name(\"x\")",
        "Str(Anonymous, \"x\")",
        "_example_4",
        "_instance_2",
        "parse error at line 3, column 21: unterminated string literal",
    ] {
        assert!(internal_form(bad).is_some(), "{bad}");
    }
    for good in [
        "?n = b",
        "fun x => x",
        "∀ (x : Nat), p x",
        "a #check",
        "my_example",
        "x.1",
        "uses `tick` (line 3), which OxiLean did not elaborate",
    ] {
        assert_eq!(internal_form(good), None, "{good}");
    }
}
