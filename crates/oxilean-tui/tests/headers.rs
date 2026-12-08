//! The header and the declaration list (key `f`) on `r3e_d5_status` (decision D5 of round 3,
//! entry R3-E6): the kind and the name come from the declaration inside its attributes,
//! modifiers and doc comment; an `example` and an `instance` without a name show no name (the
//! header shows the keyword and the line); the internal key `_example_N` appears nowhere. The
//! same in the standalone TUI and attached to a server, in every mode.

mod data_gate;
mod support;

use oxilean_infoview::protocol::{Mode, ServerMessage};
use oxilean_tui::model::{Model, Source};
use support::{
    buffer_text, check_golden, feed, golden_text, model, press, record, render, StreamSpec, HEIGHT,
    WIDTH,
};

/// The cursors (0-based line, column) and the start of the header each one must show.
const HEADERS: &[((u32, u32), &str)] = &[
    ((0, 20), "theorem h1  "),
    ((2, 12), "def h2  "),
    ((4, 16), "def h3  "),
    ((6, 20), "def h4  "),
    ((8, 20), "theorem h5  "),
    ((10, 22), "theorem Nat.h6  "),
    ((12, 18), "def h7  "),
    ((14, 10), "example line 15  "),
    ((16, 10), "example line 17  "),
    ((21, 10), "example line 22  "),
    ((23, 8), "abbrev h8  "),
    ((58, 20), "theorem h17  "),
    ((60, 10), "instance h18  "),
    ((62, 10), "instance line 63  "),
];

/// The rows of the declaration list (keyword and name columns, then the line).
const ROWS: &[(&str, &str, u32)] = &[
    ("theorem", "h1", 1),
    ("def", "h2", 3),
    ("def", "h3", 5),
    ("def", "h4", 7),
    ("theorem", "h5", 9),
    ("theorem", "Nat.h6", 11),
    ("def", "h7", 13),
    ("example", "", 15),
    ("example", "", 17),
    ("example", "", 22),
    ("abbrev", "h8", 24),
    ("#check", "", 48),
    ("#eval", "", 52),
    ("#print", "", 54),
    // The range of `h17` starts at its doc comment, as Lean's declaration range does.
    ("theorem", "h17", 58),
    ("instance", "h18", 61),
    ("instance", "", 63),
];

const D5: StreamSpec = StreamSpec {
    name: "d5_headers",
    source: "r3e_d5_status",
    positions: &[],
};

/// The messages of a fresh session on d5 with the cursor at `at`, as a standalone TUI or a
/// server the TUI is attached to sends them.
fn messages(at: (u32, u32), attached: bool) -> Vec<ServerMessage> {
    let positions: &'static [(u32, u32)] = Box::leak(vec![at].into_boxed_slice());
    let spec = StreamSpec { positions, ..D5 };
    let mut out = record(&spec);
    if attached {
        if let Some(ServerMessage::Connected { mode, editor, .. }) = out.first_mut() {
            *mode = Mode::Lsp;
            *editor = Some("neovim".to_string());
        }
    }
    out
}

fn tui(attached: bool) -> Model {
    if attached {
        Model::new(
            Source::Attach {
                endpoint: "the discovery directory $XDG_RUNTIME_DIR/oxilean".to_string(),
            },
            (WIDTH, HEIGHT),
        )
    } else {
        model()
    }
}

fn at(cursor: (u32, u32), attached: bool) -> Model {
    let mut m = tui(attached);
    feed(&mut m, &messages(cursor, attached));
    m
}

fn screen(m: &mut Model) -> Vec<String> {
    buffer_text(&render(m))
}

#[test]
fn the_header_names_the_inner_declaration_in_every_mode() {
    if crate::data_gate::absent() {
        return;
    }
    for attached in [false, true] {
        for (cursor, head) in HEADERS {
            for mode in ["1", "2", "3", "4", "5"] {
                let mut m = at(*cursor, attached);
                press(&mut m, &[mode]);
                let text = screen(&mut m);
                let top = text[0].trim_start_matches(['╭', ' ']);
                assert!(
                    top.starts_with(head),
                    "attached {attached}, mode {mode}, cursor {cursor:?}: header {top:?}, \
                     expected it to start with {head:?}"
                );
                assert!(
                    !text
                        .iter()
                        .any(|l| l.contains("_example") || l.contains("(anonymous)")),
                    "attached {attached}, mode {mode}, cursor {cursor:?}:\n{}",
                    text.join("\n")
                );
            }
        }
    }
}

/// The row of the list for (`keyword`, `name`, `line`): the keyword column (9 wide), the name
/// column (29 wide), `L<line>`.
fn row_text(keyword: &str, name: &str, line: u32) -> String {
    format!("{keyword:<9} {name:<29}L{line}")
}

#[test]
fn the_declaration_list_names_the_inner_declaration() {
    if crate::data_gate::absent() {
        return;
    }
    for attached in [false, true] {
        let mut m = at((0, 20), attached);
        press(&mut m, &["f"]);
        let text = screen(&mut m).join("\n");
        for (keyword, name, line) in ROWS {
            let row = row_text(keyword, name, *line);
            assert!(
                text.contains(&row),
                "attached {attached}: no row {row:?} in\n{text}"
            );
        }
        assert!(!text.contains("_example"), "{text}");
        assert!(!text.contains("attribute"), "{text}");
    }
}

#[test]
fn golden_d5_header_and_list() {
    if crate::data_gate::absent() {
        return;
    }
    for (attached, name) in [(false, "d5_list_standalone"), (true, "d5_list_attached")] {
        let mut m = at((14, 10), attached);
        press(&mut m, &["f"]);
        let buf = render(&mut m);
        check_golden(name, &golden_text(name, &buf));
    }
}
