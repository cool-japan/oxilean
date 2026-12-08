//! Shared helpers of the integration tests: the recorded protocol streams (`tests/streams/`),
//! replaying them through the update, rendering on ratatui's `TestBackend`, and the golden
//! files (`tests/golden/`).
//!
//! - Streams are recorded once from 2a's file session on the T1 fixtures
//!   (`oxilean-elab/tests/fixtures/steps/`) and on two small sources of our own (a tactic
//!   OxiLean does not implement, and a stream with synthetic step times for `m`). The test
//!   `streams_match_the_session` re-records them and fails on any difference.
//! - `OXILEAN_TUI_BLESS=1` rewrites the streams and the golden files instead of comparing. A
//!   mismatch writes the actual output under `std::env::temp_dir()` and names it.

#![allow(dead_code)]

use oxilean_infoview::protocol::{
    decode_line, encode_line, CursorSource, Mode, Position, ProofState, ServerMessage,
};
use oxilean_infoview::session::{FileSession, SessionOptions};
use oxilean_infoview::transport::ClientEvent;
use oxilean_tui::message::Msg;
use oxilean_tui::model::{Model, Source};
use oxilean_tui::update::update;
use oxilean_tui::view::view;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};
use ratatui::Terminal;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The golden terminal size.
pub const WIDTH: u16 = 140;
/// The golden terminal size.
pub const HEIGHT: u16 = 45;

/// Whether the run rewrites the recorded files.
pub fn bless() -> bool {
    std::env::var("OXILEAN_TUI_BLESS").is_ok_and(|v| v == "1")
}

/// The crate directory.
pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The T1 fixtures (the step oracle's sources).
pub fn fixtures_dir() -> PathBuf {
    crate_dir().join("../oxilean-elab/tests/fixtures/steps")
}

/// A source of our own: a tactic OxiLean does not implement, between supported ones.
pub const UNSUPPORTED_SOURCE: &str = "theorem uses_unknown (p q : Prop) (hp : p) (hq : q) : p ∧ q := by\n  constructor\n  · tauto_oxi\n  · exact hq\n";

/// One recorded stream: its name, the source (a fixture name or one of our own) and the cursor
/// positions (0-based line, UTF-16 column).
pub struct StreamSpec {
    /// The stream file name (without `.jsonl`).
    pub name: &'static str,
    /// The fixture (`s10_fail_mid`) or `@unsupported` / `@timed`.
    pub source: &'static str,
    /// The cursors, in order.
    pub positions: &'static [(u32, u32)],
}

/// Every recorded stream.
pub const STREAMS: &[StreamSpec] = &[
    StreamSpec {
        name: "fail_mid",
        source: "s10_fail_mid",
        // exact hp (fails) · after the failure · fail_then_more (not reached) · before the
        // first declaration.
        positions: &[(6, 2), (7, 4), (10, 4), (0, 0)],
    },
    StreamSpec {
        name: "structure",
        source: "s07_structure_combinators",
        // inner bullet · case right · `<;> exact hp` (three runs at one place) · next (no trace)
        positions: &[(12, 6), (17, 17), (6, 26), (22, 4)],
    },
    StreamSpec {
        name: "intro",
        source: "s03_intro_exact_apply",
        // intro · exact hp · after the declaration · intros · on the name (no step)
        positions: &[(3, 2), (6, 4), (7, 0), (9, 2), (2, 10)],
    },
    StreamSpec {
        name: "combinators",
        source: "s08_first_try_repeat",
        // try contradiction (caught) · repeat · any_goals rfl
        positions: &[(8, 2), (12, 10), (20, 12)],
    },
    StreamSpec {
        name: "unsolved",
        source: "s12_unsolved_sorry",
        // unfinished · term sorry · skip in an unfinished bullet
        positions: &[(3, 2), (11, 30), (16, 4)],
    },
    StreamSpec {
        name: "term",
        source: "s01_term_fun",
        // a term proof the elaborator rejects · a term proof the kernel checked · on the
        // keyword of `or_swap_term`'s header (`--line 6 --col 3`, GK-B05)
        positions: &[(3, 3), (6, 4), (5, 2)],
    },
    StreamSpec {
        name: "have",
        source: "s06_have_show_specialize",
        // nested `have … := by` · show · specialize
        positions: &[(5, 4), (10, 2), (14, 2)],
    },
    StreamSpec {
        name: "cases",
        source: "s04_cases_rcases_obtain",
        // right in an alternative · rcases · obtain
        positions: &[(5, 4), (12, 2), (16, 2)],
    },
    StreamSpec {
        name: "not_reached",
        source: "s05_induction_simp_omega",
        positions: &[(12, 4)],
    },
    StreamSpec {
        name: "unicode",
        source: "s09_unicode",
        positions: &[(21, 26), (24, 23)],
    },
    StreamSpec {
        name: "structures",
        source: "s16_structures",
        positions: &[(2, 0), (15, 2)],
    },
    StreamSpec {
        name: "nested",
        source: "s11_fail_nested",
        positions: &[(4, 4), (9, 4), (15, 16)],
    },
    StreamSpec {
        name: "flow_term",
        source: "s01_term_fun",
        // Data flow (3c): `twice`, cursor on the inner `f x` · `or_swap_term`, on `Or.inr hp`
        // inside a lambda · `exists_succ`, the elaborator stopped in the header.
        positions: &[(19, 14), (6, 29), (11, 8)],
    },
    StreamSpec {
        name: "flow_forms",
        source: "s18_term_forms",
        // Data flow (3c): `compose`, on `f y` · `id_fun`, on `x` on a line with `α` ·
        // `shadow_term`, on the inner `h` · `maxOf`, on its `if` (not elaborated: `Le`) ·
        // `compose`, between its two parameters (no current node).
        positions: &[(26, 21), (43, 27), (47, 24), (14, 2), (25, 27)],
    },
    StreamSpec {
        name: "flow_tactic_term",
        source: "s17_term_in_tactic",
        // Data flow (3c): the terms of two `exact`s in `refine_nested`.
        positions: &[(10, 27), (11, 8)],
    },
    StreamSpec {
        name: "flow_effect",
        source: "s13_do_io",
        // Effect slot (3c): inside `classify`'s `do` (effect: unsupported, do; data: unsupported,
        // not reached: `IO` is unknown) · inside `safeDiv`'s `try`, an element of its `do` read
        // by Lean's layout (S2-02) and not elaborated (effect: unsupported, do) · inside `main`,
        // whose `s!` the parser does not read (not parsed: no block, only `unparsed` says so).
        positions: &[(11, 2), (19, 6), (27, 6)],
    },
    StreamSpec {
        name: "flow_cut",
        source: "v08_parse_errors",
        // Effect slot (3c): after `broken_by`, which the parser ended at its stray `)`, on the
        // `exact hq` after it (both slots: unsupported, command not parsed).
        positions: &[(8, 2)],
    },
    StreamSpec {
        name: "flow_effect_state",
        source: "s14_do_state",
        // Effect slot (3c): inside `greet`'s `do` (unsupported, do) · inside `countdown`'s `do`
        // (its `let mut` and `for` read by Lean's layout since S2-02: unsupported, do) · inside
        // `labelled`, whose `s!` the parser does not read (not parsed: no block, only
        // `unparsed`) · the tactic proof `tick_run` (effect: no do block; data: tactic proof).
        positions: &[(18, 4), (6, 4), (24, 4), (29, 2)],
    },
    StreamSpec {
        name: "simp",
        source: "p10_simp2",
        // g7 (`theorem g7 … := by simp`, line 1): on its header · on `simp` (GK-B01: the
        // legacy engine's named outcome `unsupported tactic: simp`, from a real stream).
        positions: &[(0, 8), (1, 2)],
    },
    StreamSpec {
        name: "unsupported",
        source: "@unsupported",
        positions: &[(2, 4), (3, 4)],
    },
    StreamSpec {
        name: "timed",
        source: "@timed",
        positions: &[(6, 2)],
    },
];

/// The spec named `name`.
pub fn spec(name: &str) -> &'static StreamSpec {
    STREAMS
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no stream spec {name}"))
}

fn source_text(spec: &StreamSpec) -> (String, String) {
    match spec.source {
        "@unsupported" => (
            "file:///fixtures/uses_unknown.lean".to_string(),
            UNSUPPORTED_SOURCE.to_string(),
        ),
        "@timed" => {
            let name = "s10_fail_mid";
            let path = fixtures_dir().join(format!("{name}.lean"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            (format!("file:///fixtures/{name}.lean"), text)
        }
        name => {
            let path = fixtures_dir().join(format!("{name}.lean"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            (format!("file:///fixtures/{name}.lean"), text)
        }
    }
}

/// Records the stream of `spec` from a fresh file session: `connected` (standalone),
/// `diagnostics`, then `cursor` and `snapshot` per position. Times are removed; the `@timed`
/// stream gets synthetic step times (`120 µs × (id + 1)`) so that `m` has something to show.
pub fn record(spec: &StreamSpec) -> Vec<ServerMessage> {
    let (uri, text) = source_text(spec);
    let mut opts = SessionOptions::default();
    opts.frontend.timing = false;
    let session = FileSession::from_source(uri.clone(), text, opts);
    let mut out = vec![
        ServerMessage::Connected {
            protocol_version: oxilean_infoview::PROTOCOL_VERSION,
            server: oxilean_infoview::protocol::ServerInfo::new(
                "oxilean-tui".to_string(),
                "test".to_string(),
            ),
            file_uri: Some(uri.clone()),
            editor: None,
            mode: Mode::Standalone,
            instance: None,
            workspace_folders: Vec::new(),
        },
        session.diagnostics_message(),
    ];
    for (line, character) in spec.positions {
        let mut snap = session.snapshot(Position::lsp(*line, *character));
        if spec.source == "@timed" {
            if let Some(block) = snap.block.as_mut() {
                if let ProofState::Traced { dag, .. } = &mut block.proof {
                    for n in &mut dag.nodes {
                        n.elapsed_us = Some(120 * (n.id as u64 + 1));
                    }
                }
            }
        }
        out.push(ServerMessage::Cursor {
            uri: uri.clone(),
            position: snap.position,
            source: CursorSource::Keyboard,
        });
        out.push(ServerMessage::Snapshot(Box::new(snap)));
    }
    out
}

/// The path of a stream file.
pub fn stream_path(name: &str) -> PathBuf {
    crate_dir()
        .join("tests/streams")
        .join(format!("{name}.jsonl"))
}

/// The recorded stream `name`, read from its file.
pub fn load_stream(name: &str) -> Vec<ServerMessage> {
    let path = stream_path(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (bless?)", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            decode_line::<ServerMessage>(l).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect()
}

/// The stream as JSON lines.
pub fn encode_stream(messages: &[ServerMessage]) -> String {
    messages
        .iter()
        .map(|m| encode_line(m).unwrap_or_else(|e| panic!("encode: {e}")))
        .collect()
}

/// A standalone model at the golden size.
pub fn model() -> Model {
    Model::new(
        Source::Standalone {
            file: "fixture.lean".to_string(),
        },
        (WIDTH, HEIGHT),
    )
}

/// Feeds `messages` to `model` as server events.
pub fn feed(model: &mut Model, messages: &[ServerMessage]) {
    for m in messages {
        update(model, Msg::Server(ClientEvent::Message(m.clone())));
    }
}

/// The messages of stream `name` up to and including its `n`-th snapshot (1-based).
pub fn up_to_snapshot(name: &str, n: usize) -> Vec<ServerMessage> {
    let mut out = Vec::new();
    let mut seen = 0;
    for m in load_stream(name) {
        let is_snap = matches!(m, ServerMessage::Snapshot(_));
        out.push(m);
        if is_snap {
            seen += 1;
            if seen == n {
                break;
            }
        }
    }
    assert_eq!(seen, n, "stream {name} has fewer than {n} snapshots");
    out
}

/// A model that has seen stream `name` up to its `n`-th snapshot.
pub fn model_at(name: &str, n: usize) -> Model {
    let mut m = model();
    feed(&mut m, &up_to_snapshot(name, n));
    m
}

/// A key press. Characters: `"q"`; named keys: `"Enter"`, `"Esc"`, `"Up"`, `"Down"`,
/// `"Left"`, `"Right"`, `"S-Left"` (Shift), `"C-c"` (Control).
pub fn key(name: &str) -> KeyEvent {
    let (mods, rest) = if let Some(r) = name.strip_prefix("C-") {
        (KeyModifiers::CONTROL, r)
    } else if let Some(r) = name.strip_prefix("S-") {
        (KeyModifiers::SHIFT, r)
    } else {
        (KeyModifiers::NONE, name)
    };
    let code = match rest {
        "Enter" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Tab" => KeyCode::Tab,
        s => {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => KeyCode::Char(c),
                _ => panic!("unknown key {name}"),
            }
        }
    };
    let mods = match code {
        KeyCode::Char(c) if c.is_ascii_uppercase() => mods | KeyModifiers::SHIFT,
        _ => mods,
    };
    KeyEvent::new(code, mods)
}

/// Presses `keys` (see [`key`]) in order; returns every effect.
pub fn press(model: &mut Model, keys: &[&str]) -> Vec<oxilean_tui::message::Effect> {
    let mut effects = Vec::new();
    for k in keys {
        effects.extend(update(model, Msg::Key(key(k))));
    }
    effects
}

/// Draws `model` on a `TestBackend` of its size; stores the click targets in the model.
pub fn render(model: &mut Model) -> Buffer {
    let (w, h) = model.size;
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap_or_else(|e| panic!("{e}"));
    let mut targets = Vec::new();
    term.draw(|f| targets = view(model, f))
        .unwrap_or_else(|e| panic!("{e}"));
    model.click_targets = targets;
    term.backend().buffer().clone()
}

/// The text of a buffer, one line per row (trailing spaces kept out).
pub fn buffer_text(buf: &Buffer) -> Vec<String> {
    let area = buf.area;
    (0..area.height)
        .map(|y| {
            let mut s = String::new();
            for x in 0..area.width {
                if let Some(cell) = buf.cell((x, y)) {
                    s.push_str(cell.symbol());
                }
            }
            s.trim_end().to_string()
        })
        .collect()
}

fn color_name(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        other => format!("{other:?}"),
    }
}

/// The golden form of a buffer: the text, a style map (one letter per cell, `.` for the
/// default style) and the legend of the letters (in order of first appearance).
pub fn golden_text(name: &str, buf: &Buffer) -> String {
    let area = buf.area;
    let mut out = format!(
        "# oxilean-tui golden {name} {}x{}\n",
        area.width, area.height
    );
    for l in buffer_text(buf) {
        out.push_str(&l);
        out.push('\n');
    }
    out.push_str("# styles\n");
    let mut legend: BTreeMap<String, char> = BTreeMap::new();
    let mut order: Vec<(char, String)> = Vec::new();
    let letters: Vec<char> = ('a'..='z').chain('A'..='Z').chain('0'..='9').collect();
    for y in 0..area.height {
        let mut line = String::new();
        for x in 0..area.width {
            let Some(cell) = buf.cell((x, y)) else {
                continue;
            };
            let fg = cell.fg;
            let bg = cell.bg;
            let m = cell.modifier;
            let desc = format!(
                "fg={} bg={} mods={}",
                color_name(fg),
                color_name(bg),
                if m.is_empty() {
                    "-".to_string()
                } else {
                    format!("{m:?}")
                        .trim_start_matches("Modifier(")
                        .trim_end_matches(')')
                        .to_string()
                }
            );
            let plain = fg == Color::Reset && bg == Color::Reset && m == Modifier::empty();
            if plain {
                line.push('.');
                continue;
            }
            let next = letters.get(order.len()).copied().unwrap_or('?');
            let letter = *legend.entry(desc.clone()).or_insert_with(|| {
                order.push((next, desc.clone()));
                next
            });
            line.push(letter);
        }
        out.push_str(line.trim_end_matches('.'));
        out.push('\n');
    }
    out.push_str("# legend\n");
    for (c, d) in order {
        out.push_str(&format!("{c} {d}\n"));
    }
    out
}

/// Compares `actual` with the golden file `name` (or writes it when blessing). Panics with
/// the first differing line and the path of the actual output.
pub fn check_golden(name: &str, actual: &str) {
    let path = crate_dir().join("tests/golden").join(format!("{name}.txt"));
    if bless() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
        }
        std::fs::write(&path, actual).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}: run with OXILEAN_TUI_BLESS=1 to create it",
            path.display()
        )
    });
    if expected != actual {
        let out = std::env::temp_dir()
            .join("oxilean-tui-golden")
            .join(format!("{name}.actual.txt"));
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&out, actual);
        let first = expected
            .lines()
            .zip(actual.lines())
            .enumerate()
            .find(|(_, (e, a))| e != a)
            .map(|(i, (e, a))| format!("line {}:\n  expected: {e}\n  actual:   {a}", i + 1))
            .unwrap_or_else(|| "the files differ in length".to_string());
        panic!(
            "golden {name} differs; actual output in {}\n{first}",
            out.display()
        );
    }
}

/// Renders `model` and checks it against golden `name`.
pub fn golden(name: &str, model: &mut Model) {
    let buf = render(model);
    check_golden(name, &golden_text(name, &buf));
}
