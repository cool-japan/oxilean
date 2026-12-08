//! Every key binding, in one place: the tables drive the key dispatch, the help overlay and the
//! status bar, so the three cannot disagree.
//!
//! Matching compares the key code and the Control and Alt modifiers; for a character key the
//! Shift modifier is ignored (the character's case already says it). Only key presses count
//! (not repeats' releases). `Ctrl-C` always quits, before any table is consulted.

use crate::model::DisplayMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Quit.
    Quit,
    /// Close the open overlay (or dismiss the error banner).
    Close,
    /// Toggle the help overlay.
    Help,
    /// Toggle the legend overlay.
    Legend,
    /// Next display mode.
    NextMode,
    /// Previous display mode.
    PrevMode,
    /// Switch to mode 1–5.
    Mode(DisplayMode),
    /// Toggle the input (parameters) pane.
    ToggleInput,
    /// Toggle the output (type) pane.
    ToggleOutput,
    /// Toggle the diagnostics pane.
    ToggleDiagnostics,
    /// Toggle the time per step.
    ToggleTiming,
    /// Go to the selection in the editor (attached) or move the cursor there (standalone).
    Goto,
    /// Copy the selection (OSC 52).
    Copy,
    /// Open the declaration selector.
    Outline,
    /// Toggle follow mode.
    ToggleFollow,
    /// Toggle the light theme.
    ToggleTheme,
    /// Show the full message of the selected error.
    ShowError,
    /// Move the cursor to the next tactic step.
    NextStep,
    /// Move the cursor to the previous tactic step.
    PrevStep,
    /// Move the cursor to the next declaration.
    NextDecl,
    /// Move the cursor to the previous declaration.
    PrevDecl,
    /// Move the cursor one line down.
    LineDown,
    /// Move the cursor one line up.
    LineUp,
    /// Move the selection left.
    NavLeft,
    /// Move the selection right.
    NavRight,
    /// Move the selection up.
    NavUp,
    /// Move the selection down.
    NavDown,
    /// Flip the tree (roots at the bottom).
    Flip,
    /// More detail in the boxes.
    ZoomIn,
    /// Less detail in the boxes.
    ZoomOut,
    /// Scroll the view left.
    ScrollLeft,
    /// Scroll the view right.
    ScrollRight,
    /// Scroll the view up.
    ScrollUp,
    /// Scroll the view down.
    ScrollDown,
    /// Centre the view on the selection again.
    Recenter,
    /// Toggle the Before column.
    ToggleBefore,
    /// Toggle the After column.
    ToggleAfter,
    /// Select the next row.
    SelectNext,
    /// Select the previous row.
    SelectPrev,
    /// Scroll the steps sidebar left.
    SidebarLeft,
    /// Scroll the steps sidebar right.
    SidebarRight,
    /// Overlay list: up.
    ListUp,
    /// Overlay list: down.
    ListDown,
    /// Overlay list: choose.
    ListPick,
    /// Open the selector of the live language servers (attached).
    Servers,
}

/// One key: a code and the modifiers that must be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// The key code.
    pub code: KeyCode,
    /// Control / Alt that must be held (Shift is ignored for characters).
    pub mods: KeyModifiers,
}

const fn ch(c: char) -> Key {
    Key {
        code: KeyCode::Char(c),
        mods: KeyModifiers::NONE,
    }
}

const fn shift(code: KeyCode) -> Key {
    Key {
        code,
        mods: KeyModifiers::SHIFT,
    }
}

const fn code(code: KeyCode) -> Key {
    Key {
        code,
        mods: KeyModifiers::NONE,
    }
}

/// One binding: the keys, the action, and its texts.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    /// The keys that trigger it.
    pub keys: &'static [Key],
    /// What it does.
    pub action: Action,
    /// The keys as shown (`j/k`, `Enter`).
    pub label: &'static str,
    /// The line in the help overlay.
    pub help: &'static str,
    /// The short text in the status bar (`None`: not shown there).
    pub status: Option<&'static str>,
}

macro_rules! b {
    ($keys:expr, $action:expr, $label:expr, $help:expr) => {
        Binding {
            keys: $keys,
            action: $action,
            label: $label,
            help: $help,
            status: None,
        }
    };
    ($keys:expr, $action:expr, $label:expr, $help:expr, $status:expr) => {
        Binding {
            keys: $keys,
            action: $action,
            label: $label,
            help: $help,
            status: Some($status),
        }
    };
}

/// The bindings of every mode.
pub const GLOBAL: &[Binding] = &[
    b!(&[ch('?')], Action::Help, "?", "help (this overlay)", "help"),
    b!(&[ch('q')], Action::Quit, "q", "quit (Ctrl-C too)", "quit"),
    b!(
        &[code(KeyCode::Esc)],
        Action::Close,
        "Esc",
        "close the overlay / dismiss the error banner"
    ),
    b!(
        &[ch(']')],
        Action::NextMode,
        "]",
        "next display mode",
        "mode"
    ),
    b!(&[ch('[')], Action::PrevMode, "[", "previous display mode"),
    b!(
        &[ch('1')],
        Action::Mode(DisplayMode::Compact),
        "1",
        "mode 1: compact (before / current / after)"
    ),
    b!(
        &[ch('2')],
        Action::Mode(DisplayMode::Tableau),
        "2",
        "mode 2: semantic tableau"
    ),
    b!(
        &[ch('3')],
        Action::Mode(DisplayMode::Tree),
        "3",
        "mode 3: compact tree"
    ),
    b!(
        &[ch('4')],
        Action::Mode(DisplayMode::DataFlow),
        "4",
        "mode 4: data flow"
    ),
    b!(
        &[ch('5')],
        Action::Mode(DisplayMode::EffectFlow),
        "5",
        "mode 5: effect flow"
    ),
    b!(
        &[ch('n')],
        Action::NextStep,
        "n",
        "cursor to the next tactic step",
        "step"
    ),
    b!(
        &[ch('p')],
        Action::PrevStep,
        "p",
        "cursor to the previous tactic step"
    ),
    b!(
        &[ch('N')],
        Action::NextDecl,
        "N",
        "cursor to the next declaration"
    ),
    b!(
        &[ch('P')],
        Action::PrevDecl,
        "P",
        "cursor to the previous declaration"
    ),
    b!(&[ch('+')], Action::LineDown, "+", "cursor one line down"),
    b!(&[ch('-')], Action::LineUp, "-", "cursor one line up"),
    b!(
        &[ch('f')],
        Action::Outline,
        "f",
        "declarations of the file (jump)",
        "decls"
    ),
    b!(
        &[ch('g'), code(KeyCode::Enter)],
        Action::Goto,
        "g/Enter",
        "goto: the editor shows the selection (attached) / the cursor moves there (standalone)",
        "goto"
    ),
    b!(
        &[ch('y')],
        Action::Copy,
        "y",
        "copy the selected hypothesis, goal or error (OSC 52)",
        "copy"
    ),
    b!(
        &[ch('e')],
        Action::ShowError,
        "e",
        "full message of the selected error"
    ),
    b!(
        &[ch('F')],
        Action::ToggleFollow,
        "F",
        "follow the editor's cursor / stay (manual)",
        "follow"
    ),
    b!(
        &[ch('i')],
        Action::ToggleInput,
        "i",
        "input pane (parameters)"
    ),
    b!(&[ch('o')], Action::ToggleOutput, "o", "output pane (type)"),
    b!(
        &[ch('d')],
        Action::ToggleDiagnostics,
        "d",
        "diagnostics pane"
    ),
    b!(&[ch('m')], Action::ToggleTiming, "m", "time per step"),
    b!(&[ch('T')], Action::ToggleTheme, "T", "light / dark theme"),
    b!(
        &[ch('s')],
        Action::Servers,
        "s",
        "language servers: choose the one to follow (attached)"
    ),
    b!(
        &[ch('L')],
        Action::Legend,
        "L",
        "legend (colours and marks)"
    ),
];

/// The bindings of the semantic tableau (mode 2).
pub const TABLEAU: &[Binding] = &[
    b!(
        &[ch('h'), code(KeyCode::Left)],
        Action::NavLeft,
        "h/←",
        "select the row to the left"
    ),
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::NavDown,
        "j/↓",
        "select the row below",
        "nav"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::NavUp,
        "k/↑",
        "select the row above"
    ),
    b!(
        &[ch('l'), code(KeyCode::Right)],
        Action::NavRight,
        "l/→",
        "select the row to the right"
    ),
    b!(&[ch('t')], Action::Flip, "t", "flip the tree", "flip"),
    b!(
        &[ch('z')],
        Action::ZoomOut,
        "z",
        "zoom out (less detail per box)",
        "zoom"
    ),
    b!(
        &[ch('Z')],
        Action::ZoomIn,
        "Z",
        "zoom in (more detail per box)"
    ),
    b!(
        &[shift(KeyCode::Left)],
        Action::ScrollLeft,
        "S-←",
        "scroll left (mouse wheel scrolls too; Shift+wheel sideways)"
    ),
    b!(
        &[shift(KeyCode::Down)],
        Action::ScrollDown,
        "S-↓",
        "scroll down"
    ),
    b!(&[shift(KeyCode::Up)], Action::ScrollUp, "S-↑", "scroll up"),
    b!(
        &[shift(KeyCode::Right)],
        Action::ScrollRight,
        "S-→",
        "scroll right"
    ),
    b!(&[ch('c')], Action::Recenter, "c", "centre on the selection"),
];

/// The bindings of the compact mode.
pub const COMPACT: &[Binding] = &[
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::SelectNext,
        "j/↓",
        "select the next row",
        "select"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::SelectPrev,
        "k/↑",
        "select the previous row"
    ),
    b!(
        &[ch('b')],
        Action::ToggleBefore,
        "b",
        "Before column",
        "before"
    ),
    b!(
        &[ch('a')],
        Action::ToggleAfter,
        "a",
        "After column",
        "after"
    ),
];

/// The bindings of the compact tree.
pub const TREE: &[Binding] = &[
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::SelectNext,
        "j/↓",
        "select the next row",
        "select"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::SelectPrev,
        "k/↑",
        "select the previous row"
    ),
    b!(
        &[ch('h'), code(KeyCode::Left)],
        Action::SidebarLeft,
        "h/←",
        "scroll the steps left",
        "scroll"
    ),
    b!(
        &[ch('l'), code(KeyCode::Right)],
        Action::SidebarRight,
        "l/→",
        "scroll the steps right"
    ),
];

/// The bindings of the data-flow graph (mode 4): the tableau's navigation, over the drawn
/// rows of the data-flow boxes.
pub const FLOW: &[Binding] = &[
    b!(
        &[ch('h'), code(KeyCode::Left)],
        Action::NavLeft,
        "h/←",
        "select the row to the left"
    ),
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::NavDown,
        "j/↓",
        "select the row below",
        "nav"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::NavUp,
        "k/↑",
        "select the row above"
    ),
    b!(
        &[ch('l'), code(KeyCode::Right)],
        Action::NavRight,
        "l/→",
        "select the row to the right"
    ),
    b!(
        &[ch('t')],
        Action::Flip,
        "t",
        "flip the graph: top-down (inputs on top) / bottom-up",
        "flip"
    ),
    b!(
        &[ch('z')],
        Action::ZoomOut,
        "z",
        "zoom out: all bindings / introduced bindings / titles only",
        "zoom"
    ),
    b!(
        &[ch('Z')],
        Action::ZoomIn,
        "Z",
        "zoom in (more detail per box)"
    ),
    b!(
        &[shift(KeyCode::Left)],
        Action::ScrollLeft,
        "S-←",
        "scroll left (mouse wheel scrolls too; Shift+wheel sideways)"
    ),
    b!(
        &[shift(KeyCode::Down)],
        Action::ScrollDown,
        "S-↓",
        "scroll down"
    ),
    b!(&[shift(KeyCode::Up)], Action::ScrollUp, "S-↑", "scroll up"),
    b!(
        &[shift(KeyCode::Right)],
        Action::ScrollRight,
        "S-→",
        "scroll right"
    ),
    b!(&[ch('c')], Action::Recenter, "c", "centre on the selection"),
];

/// The bindings of the effect-flow pane (mode 5): none besides the global ones (the pane names
/// the effect slot's state; there is no graph to move in).
pub const EFFECT: &[Binding] = &[];

/// The bindings of the declaration selector.
pub const OUTLINE: &[Binding] = &[
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::ListDown,
        "j/↓",
        "next declaration"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::ListUp,
        "k/↑",
        "previous declaration"
    ),
    b!(
        &[code(KeyCode::Enter), ch('g')],
        Action::ListPick,
        "Enter",
        "move the cursor to it"
    ),
    b!(
        &[code(KeyCode::Esc), ch('f')],
        Action::Close,
        "Esc/f",
        "close"
    ),
];

/// The bindings of the server selector.
pub const SERVERS: &[Binding] = &[
    b!(
        &[ch('j'), code(KeyCode::Down)],
        Action::ListDown,
        "j/↓",
        "next server"
    ),
    b!(
        &[ch('k'), code(KeyCode::Up)],
        Action::ListUp,
        "k/↑",
        "previous server"
    ),
    b!(
        &[code(KeyCode::Enter), ch('g')],
        Action::ListPick,
        "Enter",
        "follow it"
    ),
    b!(
        &[code(KeyCode::Esc), ch('s')],
        Action::Close,
        "Esc/s",
        "close"
    ),
    b!(&[ch('q')], Action::Quit, "q", "quit"),
];

/// The table of a display mode.
pub fn mode_table(mode: DisplayMode) -> &'static [Binding] {
    match mode {
        DisplayMode::Compact => COMPACT,
        DisplayMode::Tableau => TABLEAU,
        DisplayMode::Tree => TREE,
        DisplayMode::DataFlow => FLOW,
        DisplayMode::EffectFlow => EFFECT,
    }
}

fn matches(key: &Key, event: &KeyEvent) -> bool {
    if key.code != event.code {
        return false;
    }
    let strict = KeyModifiers::CONTROL | KeyModifiers::ALT;
    let held = event.modifiers & strict;
    match event.code {
        KeyCode::Char(_) => held == key.mods & strict,
        _ => (event.modifiers & (strict | KeyModifiers::SHIFT)) == key.mods,
    }
}

/// Whether `event` is `Ctrl-C`.
pub fn is_interrupt(event: &KeyEvent) -> bool {
    event.kind != KeyEventKind::Release
        && event.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(event.code, KeyCode::Char('c') | KeyCode::Char('C'))
}

/// The action of `event` in `tables`, searched in order (the first match wins).
pub fn lookup(tables: &[&[Binding]], event: &KeyEvent) -> Option<Action> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    tables
        .iter()
        .flat_map(|t| t.iter())
        .find(|b| b.keys.iter().any(|k| matches(k, event)))
        .map(|b| b.action)
}

/// The tables consulted in `mode`, most specific first: the mode's table, then the global
/// one.
pub fn tables_for(mode: DisplayMode) -> [&'static [Binding]; 2] {
    [mode_table(mode), GLOBAL]
}

/// The status-bar text for `mode`: the bindings with a status text, `label: status`.
pub fn status_items(mode: DisplayMode) -> Vec<(String, &'static str)> {
    GLOBAL
        .iter()
        .chain(mode_table(mode).iter())
        .filter_map(|b| b.status.map(|s| (b.label.to_string(), s)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn every_action_key_is_unique_within_its_tables() {
        for mode in DisplayMode::ALL {
            for table in tables_for(mode) {
                let mut seen: Vec<Key> = Vec::new();
                for b in table {
                    for k in b.keys {
                        assert!(!seen.contains(k), "{k:?} bound twice in {mode:?}");
                        seen.push(*k);
                    }
                }
            }
        }
    }

    #[test]
    fn shift_is_ignored_for_characters_but_control_is_not() {
        let t = tables_for(DisplayMode::Tableau);
        assert_eq!(
            lookup(&t, &press(KeyCode::Char('F'), KeyModifiers::SHIFT)),
            Some(Action::ToggleFollow)
        );
        assert_eq!(
            lookup(&t, &press(KeyCode::Char('f'), KeyModifiers::CONTROL)),
            None
        );
        assert!(is_interrupt(&press(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        )));
        assert!(!is_interrupt(&press(
            KeyCode::Char('c'),
            KeyModifiers::NONE
        )));
    }

    #[test]
    fn arrows_navigate_and_shift_arrows_scroll() {
        let t = tables_for(DisplayMode::Tableau);
        assert_eq!(
            lookup(&t, &press(KeyCode::Left, KeyModifiers::NONE)),
            Some(Action::NavLeft)
        );
        assert_eq!(
            lookup(&t, &press(KeyCode::Left, KeyModifiers::SHIFT)),
            Some(Action::ScrollLeft)
        );
        assert_eq!(
            lookup(&t, &press(KeyCode::Char('L'), KeyModifiers::SHIFT)),
            Some(Action::Legend)
        );
    }

    #[test]
    fn status_items_come_from_the_tables() {
        let items = status_items(DisplayMode::Tableau);
        assert!(items.iter().any(|(l, s)| l == "?" && *s == "help"));
        assert!(items.iter().any(|(l, s)| l == "t" && *s == "flip"));
        assert!(!status_items(DisplayMode::Compact)
            .iter()
            .any(|(_, s)| *s == "flip"));
    }
}
