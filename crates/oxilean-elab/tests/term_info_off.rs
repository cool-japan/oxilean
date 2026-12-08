//! Recording term information (`FrontendOptions::term_info`, off by default) changes nothing but
//! the info tree: on every step fixture, the declarations (status, type, trace, …) and the
//! diagnostics are the same with recording on and off, and the info tree with recording on,
//! once its term, binder, reference and not-elaborated nodes (and the scopes they open) are
//! removed, is the tree recorded with it off.

mod data_gate;
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_elab::info_tree::{serialize_info_tree, ContextOrigin, InfoData, InfoTree};
use oxilean_elab::tactic::trace::{with_fault, TraceFault};
use std::path::PathBuf;

fn fixtures() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steps");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "lean"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{e}"));
            (p.display().to_string(), text)
        })
        .collect();
    out.sort();
    out
}

fn elaborate(src: &str, term_info: bool) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.term_info = term_info;
    opts.timing = false;
    elaborate_source(src, &mut env, &opts)
}

fn is_term_record(data: &InfoData) -> bool {
    matches!(
        data,
        InfoData::TermInfo(_)
            | InfoData::BinderInfo(_)
            | InfoData::RefInfo(_)
            | InfoData::NotElaborated(_)
    )
}

/// `trees` without the term records: a removed node's other children take its place; a binder
/// scope is removed the same way.
fn strip(trees: &[InfoTree]) -> Vec<InfoTree> {
    let mut out = Vec::new();
    for t in trees {
        match t {
            InfoTree::Node { info, children } if is_term_record(&info.data) => {
                out.extend(strip(children));
            }
            InfoTree::Node { info, children } => out.push(InfoTree::Node {
                info: info.clone(),
                children: strip(children),
            }),
            InfoTree::Context {
                origin: ContextOrigin::Binder,
                children,
                ..
            } => out.extend(strip(children)),
            // A context's range defaults to the span of its children, which the term records
            // may widen: compared without it.
            InfoTree::Context {
                lctx,
                origin,
                children,
                ..
            } => out.push(InfoTree::Context {
                lctx: lctx.clone(),
                origin: origin.clone(),
                children: strip(children),
                range: None,
            }),
            InfoTree::Hole { .. } => out.push(t.clone()),
        }
    }
    out
}

fn text(trees: &[InfoTree]) -> Vec<String> {
    trees.iter().map(serialize_info_tree).collect()
}

/// The declarations without their timing.
fn decls(file: &FileElab) -> Vec<String> {
    file.decls
        .iter()
        .map(|d| {
            let mut d = d.clone();
            d.elapsed = None;
            format!("{d:?}")
        })
        .collect()
}

#[test]
fn recording_is_off_by_default() {
    assert!(!FrontendOptions::default().term_info);
    let file = elaborate("theorem t (p : Prop) (h : p) : p := h", false);
    let mut records = 0;
    fn count(trees: &[InfoTree], n: &mut usize) {
        for t in trees {
            match t {
                InfoTree::Node { info, children } => {
                    *n += usize::from(is_term_record(&info.data));
                    count(children, n);
                }
                InfoTree::Context { children, .. } => count(children, n),
                InfoTree::Hole { .. } => {}
            }
        }
    }
    count(&file.info_trees, &mut records);
    assert_eq!(records, 0, "term records with recording off");
}

/// The first difference between the results with recording off and on, over every fixture.
fn first_difference() -> Result<usize, String> {
    let mut compared = 0;
    for (path, src) in fixtures() {
        let off = elaborate(&src, false);
        let on = elaborate(&src, true);
        if decls(&off) != decls(&on) {
            return Err(format!("{path}: declarations differ"));
        }
        if format!("{:?}", off.diagnostics) != format!("{:?}", on.diagnostics) {
            return Err(format!("{path}: diagnostics differ"));
        }
        if off.stopped_early != on.stopped_early {
            return Err(format!("{path}: stopped_early differs"));
        }
        if text(&strip(&off.info_trees)) != text(&strip(&on.info_trees)) {
            return Err(format!(
                "{path}: the info trees differ beyond the term records"
            ));
        }
        compared += 1;
    }
    Ok(compared)
}

#[test]
fn results_with_recording_on_and_off_are_equal_apart_from_the_tree() {
    if crate::data_gate::absent() {
        return;
    }
    match first_difference() {
        Ok(compared) => assert!(compared >= 18, "only {compared} fixtures"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn planted_fault_recording_side_effect_is_caught() {
    let result = with_fault(TraceFault::TermRecordingSideEffect, first_difference);
    assert!(
        result
            .as_ref()
            .is_err_and(|e| e.contains("declarations differ")),
        "a recording that shifts the free variables went unnoticed: {result:?}"
    );
}
