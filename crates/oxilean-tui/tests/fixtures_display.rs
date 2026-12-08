//! Display rules checked on every T1 fixture (`oxilean-elab/tests/fixtures/steps/`), each
//! traced declaration elaborated as a session does and drawn as the tableau (mode 2) and the
//! compact tree (mode 3) draw it:
//!
//! - **Completion mark (GK-B06).** A box carries the completion mark (state `Complete`, a
//!   `✓ goal closed` row) only when its node is complete, has no error, and no step of its
//!   syntactic subtree failed visibly (a reported error or the `unsupported` outcome).
//! - **One box per written tactic (GK-M11).** The drawn tactic units of a declaration are
//!   exactly real Lean's `tactic` records (by source range), no two drawn boxes share a kind
//!   and a range, and in the compact tree a tactic hangs under the unit of its parent tactic
//!   in Lean's records (a bullet is the parent of its tactics).

mod data_gate;
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_infoview::protocol::{NodeKind, ProofDag, ProofState, StepErrorKind};
use oxilean_infoview::snapshot::block_at;
use oxilean_tui::scene::content::BoxState;
use oxilean_tui::scene::units::Units;
use oxilean_tui::scene::{proof_scene, SceneParams};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oxilean-elab/tests/fixtures/steps")
}

fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "lean"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn elaborate(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.timing = false;
    opts.term_info = true;
    elaborate_source(src, &mut env, &opts)
}

/// Real Lean's `tactic` records of a fixture: (cmd, byte range) -> parent's byte range.
type LeanTactics = BTreeMap<(usize, (usize, usize)), Option<(usize, usize)>>;

fn lean_tactics(name: &str) -> LeanTactics {
    let path = fixtures_dir().join(format!("{name}.steps.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut by_id: BTreeMap<(usize, u64), (usize, usize)> = BTreeMap::new();
    let mut recs = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v["rec"] != "tactic" {
            continue;
        }
        let cmd = v["cmd"].as_u64().unwrap_or(0) as usize;
        let b = &v["range"]["byte"];
        let range = (
            b[0].as_u64().unwrap_or(0) as usize,
            b[1].as_u64().unwrap_or(0) as usize,
        );
        by_id.insert((cmd, v["id"].as_u64().unwrap_or(0)), range);
        recs.push((cmd, range, v["parent"].as_u64(), v["ran"] == true));
    }
    recs.into_iter()
        .filter(|r| r.3)
        .map(|(cmd, range, parent, _)| {
            let p = parent.and_then(|p| by_id.get(&(cmd, p)).copied());
            ((cmd, range), p)
        })
        .collect()
}

/// The decls of real Lean's records: (cmd, byte range).
fn lean_decls(name: &str) -> Vec<(usize, (usize, usize))> {
    let path = fixtures_dir().join(format!("{name}.steps.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["rec"] == "decl")
        .map(|v| {
            let b = &v["range"]["byte"];
            (
                v["cmd"].as_u64().unwrap_or(0) as usize,
                (
                    b[0].as_u64().unwrap_or(0) as usize,
                    b[1].as_u64().unwrap_or(0) as usize,
                ),
            )
        })
        .collect()
}

fn failed_visibly(dag: &ProofDag, id: usize) -> bool {
    dag.nodes.get(id).is_some_and(|n| {
        n.unsupported.is_some()
            || n.error
                .as_ref()
                .is_some_and(|e| e.reported || matches!(e.kind, StepErrorKind::Unsupported { .. }))
    })
}

/// The rule, written out again here (not the TUI's function).
fn done(dag: &ProofDag, id: usize) -> bool {
    let Some(n) = dag.nodes.get(id) else {
        return false;
    };
    if !n.is_complete || n.error.is_some() {
        return false;
    }
    let mut stack: Vec<usize> = n.step_children.clone();
    while let Some(c) = stack.pop() {
        if failed_visibly(dag, c) {
            return false;
        }
        if let Some(k) = dag.nodes.get(c) {
            stack.extend(k.step_children.iter().copied());
        }
    }
    true
}

struct Traced {
    fixture: String,
    decl: String,
    cmd_range: (usize, usize),
    dag: ProofDag,
    current: oxilean_infoview::protocol::Current,
}

fn traced() -> Vec<Traced> {
    let mut out = Vec::new();
    for name in fixture_names() {
        let src = std::fs::read_to_string(fixtures_dir().join(format!("{name}.lean")))
            .unwrap_or_default();
        let file = elaborate(&src);
        for (i, d) in file.decls.iter().enumerate() {
            let Some(b) = block_at(&file, i, d.bytes.start, true) else {
                continue;
            };
            let ProofState::Traced { dag, current } = b.proof else {
                continue;
            };
            out.push(Traced {
                fixture: name.clone(),
                decl: d.name.clone().unwrap_or_else(|| format!("#{i}")),
                cmd_range: (d.bytes.start, d.bytes.end),
                dag,
                current,
            });
        }
    }
    out
}

fn params() -> SceneParams {
    SceneParams {
        max_text: 60,
        zoom: oxilean_tui::scene::content::Zoom::Full,
        timing: false,
        flip: false,
    }
}

/// Declarations without a `decl` record in Lean's records: each is the body of an
/// `open … in` / `variable … in` command, which Lean records as one `in` command (cmds 22-24 of
/// `p14_decl_heads.steps.jsonl`; cmd 10 of `r3_variable_commands.steps.jsonl`, `set_option
/// pp.all true in theorem r_imp`).
const NOT_DECLS_IN_LEAN: &[(&str, &str)] = &[
    ("p14_decl_heads", "h20"),
    ("p14_decl_heads", "h21"),
    ("p14_decl_heads", "h22"),
    ("r3_variable_commands", "r_imp"),
];

/// Tactic ranges where OxiLean's legacy parser and Lean's parser read different text (each
/// checked against the fixture's records): for a tactic name core Lean does not know
/// (`absurd hp`, `trans b`, `frobnicate hp`) Lean's tactic record covers the name only and the
/// rest is an error, OxiLean's step the whole line; Lean rejects a tab as indentation
/// (`v13_unicode_text`'s `after_tab`: message "tabs are not allowed", no tactic record), the
/// legacy parser accepts it. (The legacy parser is fixer 2's area; the dialect stays.)
const PARSE_DIFFERS: &[(&str, &str, (usize, usize))] = &[
    ("gk01_legacy", "k_absurd", (1270, 1276)),
    ("gk01_legacy", "k_absurd", (1270, 1279)),
    ("gk01_legacy", "k_trans", (1817, 1822)),
    ("gk01_legacy", "k_trans", (1817, 1824)),
    ("v07_unknown_unsolved", "unknown_name", (139, 149)),
    ("v07_unknown_unsolved", "unknown_name", (139, 152)),
    ("v13_unicode_text", "after_tab", (953, 961)),
];

/// A tactic Lean's parser cuts: Lean reports "Unexpected tactic" at it and records no tactic
/// step there (the error belongs to the enclosing sequence), while OxiLean's walker gives it a
/// failed step with the same error, drawn as a box. Round 3e (`tui-r3-fix1`):
/// `r3e_cut_semicolon` (`skip; assumption` before a comment that never ends).
const CUT_TACTIC_DRAWN: &[(&str, &str, (usize, usize))] =
    &[("r3e_cut_semicolon", "semicolon_cut", (60, 70))];

fn known(fixture: &str, decl: &str, range: (usize, usize)) -> bool {
    PARSE_DIFFERS.contains(&(fixture, decl, range))
        || CUT_TACTIC_DRAWN.contains(&(fixture, decl, range))
}

#[test]
fn completion_mark_only_on_done_boxes() {
    if crate::data_gate::absent() {
        return;
    }
    let mut bad = Vec::new();
    let mut checked = 0;
    for t in traced() {
        let scene = proof_scene(&t.dag, &t.current, params());
        for b in &scene.boxes {
            let units = scene
                .units
                .as_ref()
                .map_or(Vec::new(), |u| u.members_of(b.content.node).to_vec());
            let all_done = !units.is_empty() && units.iter().all(|m| done(&t.dag, *m));
            let tick_row = b
                .content
                .rows
                .iter()
                .any(|r| r.lines.iter().flatten().any(|s| s.text.contains('✓')));
            let complete = b.content.state == BoxState::Complete;
            checked += 1;
            if (complete || tick_row) && !all_done {
                bad.push(format!(
                    "{} {} node {} `{}`: complete={complete} tick={tick_row}",
                    t.fixture, t.decl, b.content.node, b.content.title
                ));
            }
        }
    }
    assert!(checked > 1000, "only {checked} boxes checked");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Lean's declarations of a fixture: (command index, byte range).
type LeanDecls = Vec<(usize, (usize, usize))>;

#[test]
fn one_box_per_written_tactic() {
    if crate::data_gate::absent() {
        return;
    }
    let mut bad = Vec::new();
    let mut compared = 0usize;
    let mut after_unsupported = 0usize;
    let mut lean_cache: BTreeMap<String, (LeanTactics, LeanDecls)> = BTreeMap::new();
    for t in traced() {
        let (lean, decls) = lean_cache
            .entry(t.fixture.clone())
            .or_insert_with(|| (lean_tactics(&t.fixture), lean_decls(&t.fixture)));
        let units = Units::of(&t.dag);
        let scene = proof_scene(&t.dag, &t.current, params());
        // No two drawn boxes share a kind and a range.
        let mut seen = BTreeSet::new();
        for b in &scene.boxes {
            let n = &t.dag.nodes[b.content.node];
            let key = (format!("{:?}", n.kind), n.range.start, n.range.end);
            if !seen.insert(key) {
                bad.push(format!(
                    "{} {}: two boxes of `{}` at {:?}",
                    t.fixture, t.decl, n.text, n.range
                ));
            }
        }
        if scene.boxes.len() != units.reps.len() {
            bad.push(format!(
                "{} {}: {} boxes for {} units",
                t.fixture,
                t.decl,
                scene.boxes.len(),
                units.reps.len()
            ));
        }
        // The decl's command in Lean's records (same start byte).
        let Some(&(cmd, _)) = decls.iter().find(|(_, r)| r.0 == t.cmd_range.0) else {
            if !NOT_DECLS_IN_LEAN.contains(&(t.fixture.as_str(), t.decl.as_str())) {
                bad.push(format!("{} {}: no Lean decl record", t.fixture, t.decl));
            }
            continue;
        };
        let range_of = |id: usize| {
            t.dag
                .nodes
                .get(id)
                .and_then(|n| Some((n.range.start.byte?, n.range.end.byte?)))
        };
        let drawn: BTreeSet<(usize, usize)> = units
            .reps
            .iter()
            .filter(|r| t.dag.nodes[**r].kind == NodeKind::Tactic)
            .filter_map(|r| range_of(*r))
            .collect();
        let expected: BTreeSet<(usize, usize)> = lean
            .keys()
            .filter(|(c, _)| *c == cmd)
            .map(|(_, r)| *r)
            .collect();
        // Where OxiLean stopped: the start of the first step with the `unsupported` outcome (the
        // legacy engine runs nothing inside or after it; Lean's tactics there are not drawn, the
        // nested ones included, such as the alternatives of a tactic `match`).
        let stop = t
            .dag
            .nodes
            .iter()
            .filter(|n| {
                n.unsupported.is_some()
                    || n.error
                        .as_ref()
                        .is_some_and(|e| matches!(e.kind, StepErrorKind::Unsupported { .. }))
            })
            .filter_map(|n| n.range.start.byte)
            .min();
        compared += expected.len();
        for r in expected.difference(&drawn) {
            if stop.is_some_and(|s| r.0 >= s) {
                after_unsupported += 1;
                continue;
            }
            if known(&t.fixture, &t.decl, *r) {
                continue;
            }
            bad.push(format!(
                "{} {}: Lean tactic {r:?} not drawn",
                t.fixture, t.decl
            ));
        }
        for r in drawn.difference(&expected) {
            if known(&t.fixture, &t.decl, *r) {
                continue;
            }
            bad.push(format!(
                "{} {}: drawn tactic {r:?} not in Lean",
                t.fixture, t.decl
            ));
        }
        // The compact tree: a tactic's nearest drawn tactic ancestor is Lean's parent.
        for &r in &units.reps {
            if t.dag.nodes[r].kind != NodeKind::Tactic {
                continue;
            }
            let Some(range) = range_of(r) else { continue };
            let Some(lean_parent) = lean.get(&(cmd, range)) else {
                continue;
            };
            let mut at = units.step_parent(&t.dag, r);
            while let Some(p) = at {
                if t.dag.nodes[p].kind == NodeKind::Tactic {
                    break;
                }
                at = units.step_parent(&t.dag, p);
            }
            let ours = at.and_then(range_of);
            if ours != *lean_parent {
                bad.push(format!(
                    "{} {}: `{}` under {ours:?}, Lean: {lean_parent:?}",
                    t.fixture, t.decl, t.dag.nodes[r].text
                ));
            }
        }
    }
    eprintln!("{compared} Lean tactics compared, {after_unsupported} after an unsupported step");
    assert!(compared > 500, "only {compared} Lean tactics compared");
    assert!(
        bad.is_empty(),
        "{} problems:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The targets of the goal rows of `rows` per `run k of N` header (one group without headers).
fn targets_per_run(rows: &[oxilean_tui::state::StateRow]) -> Vec<Vec<String>> {
    use oxilean_tui::state::ItemKind;
    let mut out: Vec<Vec<String>> = Vec::new();
    for r in rows {
        match r.kind {
            ItemKind::Header if r.line.iter().any(|s| s.text.starts_with("run ")) => {
                out.push(Vec::new())
            }
            ItemKind::Goal => {
                if out.is_empty() {
                    out.push(Vec::new());
                }
                if let Some(last) = out.last_mut() {
                    last.push(r.copy.clone());
                }
            }
            _ => {}
        }
    }
    out
}

/// GK-B07: where the cursor selects several runs of a tactic, the Before and After columns
/// of mode 1 show every run's goals, in Lean's order (the order of `shown`), each under its
/// `run k of N` header. Checked at every byte of every node that has another run at the same
/// place, in every traced declaration of every fixture.
#[test]
fn before_and_after_show_every_run() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_infoview::protocol::Side;
    use oxilean_tui::state::{shown_nodes, side_rows};
    let mut bad = Vec::new();
    let mut positions = 0usize;
    for name in fixture_names() {
        let src = std::fs::read_to_string(fixtures_dir().join(format!("{name}.lean")))
            .unwrap_or_default();
        let file = elaborate(&src);
        for (i, d) in file.decls.iter().enumerate() {
            let Some(b) = block_at(&file, i, d.bytes.start, true) else {
                continue;
            };
            let ProofState::Traced { dag, .. } = b.proof else {
                continue;
            };
            let units = Units::of(&dag);
            let mut bytes = BTreeSet::new();
            for &r in &units.reps {
                if units.members_of(r).len() < 2 {
                    continue;
                }
                for m in units.members_of(r) {
                    let n = &dag.nodes[*m];
                    if let (Some(a), Some(e)) = (n.range.start.byte, n.range.end.byte) {
                        bytes.extend(a..=e);
                    }
                }
            }
            for byte in bytes {
                let Some(b) = block_at(&file, i, byte, true) else {
                    continue;
                };
                let ProofState::Traced { dag, current } = b.proof else {
                    continue;
                };
                let nodes = shown_nodes(&current.shown);
                if nodes.len() < 2 {
                    continue;
                }
                positions += 1;
                for side in [Side::Before, Side::After] {
                    let got = targets_per_run(&side_rows(&dag, &current.shown, side));
                    let want: Vec<Vec<String>> = nodes
                        .iter()
                        .map(|n| {
                            let node = &dag.nodes[*n];
                            let goals = if side == Side::After {
                                &node.goals_after
                            } else {
                                &node.goals_before
                            };
                            goals.iter().map(|g| g.target.clone()).collect()
                        })
                        .collect();
                    if got != want {
                        bad.push(format!(
                            "{name} {:?} byte {byte} {side:?}: shown {got:?}, runs {want:?}",
                            d.name
                        ));
                    }
                }
            }
        }
    }
    eprintln!("{positions} positions with several shown runs");
    assert!(positions > 50, "only {positions} positions");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// D5: with the cursor in a command that did not parse, every mode says so and shows the
/// parse error (its first words), at every byte of every unparsed command of every fixture.
#[test]
fn every_mode_names_an_unparsed_command() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_infoview::flow::FlowGraphs;
    use oxilean_infoview::protocol::Position;
    use oxilean_infoview::snapshot::snapshot_cached;
    use oxilean_tui::model::{DisplayMode, Model, Source};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    let mut bad = Vec::new();
    let mut positions = 0usize;
    let mut distinct = 0usize;
    let mut fixtures = BTreeSet::new();
    for name in fixture_names() {
        let src = std::fs::read_to_string(fixtures_dir().join(format!("{name}.lean")))
            .unwrap_or_default();
        let file = elaborate(&src);
        let mut graphs = FlowGraphs::new();
        let mut drawn = BTreeSet::new();
        let mut byte = 0;
        while byte <= src.len() {
            if !src.is_char_boundary(byte) {
                byte += 1;
                continue;
            }
            let pos = Position::new(0, 0, Some(byte));
            let snap = snapshot_cached(&file, pos, true, &mut graphs);
            let Some(u) = snap.unparsed.clone() else {
                byte += 1;
                continue;
            };
            positions += 1;
            fixtures.insert(name.clone());
            // Positions whose snapshots differ only in the position draw the same panels: draw
            // each distinct one once (the status line's position is not what is checked).
            let mut same = snap.clone();
            same.position = Position::new(0, 0, None);
            let key = serde_json::to_string(&same).unwrap_or_default();
            if !drawn.insert(key) {
                byte += 1;
                continue;
            }
            distinct += 1;
            let words: String = u
                .message
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(30)
                .collect();
            for mode in DisplayMode::ALL {
                let mut model = Model::new(
                    Source::Standalone {
                        file: format!("{name}.lean"),
                    },
                    (140, 45),
                );
                model.mode = mode;
                oxilean_tui::update::show_snapshot(&mut model, snap.clone().for_file("f", 1));
                oxilean_tui::update::graph::ensure_scene(&mut model);
                let mut term = match Terminal::new(TestBackend::new(140, 45)) {
                    Ok(t) => t,
                    Err(e) => panic!("{e}"),
                };
                if let Err(e) = term.draw(|f| {
                    let _ = oxilean_tui::view::view(&model, f);
                }) {
                    panic!("{e}");
                }
                let buf = term.backend().buffer().clone();
                let mut text = String::new();
                for y in 0..buf.area.height {
                    for x in 0..buf.area.width {
                        if let Some(c) = buf.cell((x, y)) {
                            text.push_str(c.symbol());
                        }
                    }
                    text.push('\n');
                }
                let says = text.contains("not parse") || text.contains("not parsed");
                if !says || !text.contains(&words) {
                    bad.push(format!(
                        "{name} byte {byte} {mode:?}: says-not-parsed={says} error-shown={}",
                        text.contains(&words)
                    ));
                }
            }
            byte += 1;
        }
    }
    eprintln!(
        "{positions} positions in unparsed commands of {} fixtures, {distinct} distinct snapshots drawn in every mode",
        fixtures.len()
    );
    assert!(positions > 100, "only {positions} positions");
    bad.truncate(40);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
