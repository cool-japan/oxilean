//! The recorded protocol streams (`tests/streams/`): they must equal what 2a's file session
//! produces now, and together they must cover the outcomes the views show (gate G-e's input).

mod data_gate;
mod support;

use oxilean_infoview::protocol::{
    CursorPlace, DeclStatus, ProofState, ServerMessage, Snapshot, Stage, StepErrorKind,
    UntracedReason,
};
use support::{bless, encode_stream, load_stream, record, stream_path, STREAMS};

#[test]
fn streams_match_the_session() {
    if crate::data_gate::absent() {
        return;
    }
    let mut stale = Vec::new();
    for spec in STREAMS {
        let fresh = encode_stream(&record(spec));
        let path = stream_path(spec.name);
        if bless() {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
            }
            std::fs::write(&path, &fresh).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            continue;
        }
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        if old != fresh {
            stale.push(spec.name);
        }
    }
    assert!(
        stale.is_empty(),
        "recorded streams differ from the session: {stale:?} (the back end changed; check the views, then OXILEAN_TUI_BLESS=1)"
    );
}

fn snapshots() -> Vec<(String, Snapshot)> {
    STREAMS
        .iter()
        .flat_map(|s| {
            load_stream(s.name)
                .into_iter()
                .filter_map(move |m| match m {
                    ServerMessage::Snapshot(snap) => Some((s.name.to_string(), *snap)),
                    _ => None,
                })
        })
        .collect()
}

#[test]
fn streams_cover_the_outcomes_the_views_show() {
    if crate::data_gate::absent() {
        return;
    }
    let snaps = snapshots();
    let traced = |s: &Snapshot| match s.block.as_ref().map(|b| &b.proof) {
        Some(ProofState::Traced { dag, current }) => Some((dag.clone(), current.clone())),
        _ => None,
    };
    let any = |f: &dyn Fn(&Snapshot) -> bool| snaps.iter().any(|(_, s)| f(s));
    assert!(
        any(
            &|s| traced(s).is_some_and(|(dag, _)| dag.nodes.iter().any(|n| n
                .error
                .as_ref()
                .is_some_and(|e| e.reported && e.kind == StepErrorKind::Failed)))
        ),
        "a traced declaration with a failed step"
    );
    assert!(
        any(&|s| traced(s).is_some_and(|(dag, _)| dag
            .nodes
            .iter()
            .any(|n| n.error.as_ref().is_some_and(|e| !e.reported)))),
        "a caught (unreported) failure"
    );
    assert!(
        any(&|s| traced(s)
            .is_some_and(|(dag, _)| dag.nodes.iter().any(|n| n.unsupported.is_some()))),
        "the named outcome unsupported tactic"
    );
    assert!(
        any(&|s| traced(s).is_some_and(|(_, c)| c.shown.len() > 1)),
        "several runs at one place"
    );
    assert!(
        any(&|s| traced(s).is_some_and(|(_, c)| c.node.is_none())),
        "a cursor that selects no step"
    );
    assert!(
        any(&|s| matches!(
            s.block.as_ref().map(|b| &b.proof),
            Some(ProofState::Untraced {
                reason: UntracedReason::NoTacticBlocks
            })
        )),
        "a declaration without a by block"
    );
    assert!(
        any(&|s| matches!(
            s.block.as_ref().map(|b| &b.proof),
            Some(ProofState::Untraced {
                reason: UntracedReason::NotReachedByElaborator { cause: Some(_) }
            })
        )),
        "a declaration the elaborator did not reach, with its cause"
    );
    assert!(
        any(&|s| s.block.as_ref().is_some_and(|b| matches!(
            b.status,
            DeclStatus::Admitted {
                proof_failed: true,
                ..
            }
        ))),
        "an admitted declaration whose proof failed"
    );
    assert!(
        any(&|s| s
            .block
            .as_ref()
            .is_some_and(|b| b.diagnostics.iter().any(|d| d.stage == Stage::Unverified))),
        "an unverified-proof warning"
    );
    assert!(
        any(&|s| matches!(s.at, CursorPlace::AfterDeclaration { .. })),
        "a cursor after a declaration"
    );
    assert!(
        any(&|s| matches!(s.at, CursorPlace::BeforeFirstDeclaration)),
        "a cursor before the first declaration"
    );
    assert!(
        any(&|s| traced(s).is_some_and(|(dag, _)| dag.nodes.iter().any(|n| n.elapsed_us.is_some()))),
        "step times (the timed stream)"
    );
}

#[test]
fn streams_match_the_session_catches_a_changed_message() {
    if crate::data_gate::absent() {
        return;
    }
    // The drift check compares the encoded streams: one changed field must make them differ.
    let spec = &STREAMS[0];
    let fresh = record(spec);
    let mut changed = fresh.clone();
    let snap = changed
        .iter_mut()
        .find_map(|m| match m {
            ServerMessage::Snapshot(s) => Some(s),
            _ => None,
        })
        .expect("a snapshot");
    snap.generation += 1;
    assert_eq!(
        encode_stream(&fresh),
        encode_stream(&record(spec)),
        "recording is deterministic"
    );
    assert_ne!(encode_stream(&fresh), encode_stream(&changed));
}
