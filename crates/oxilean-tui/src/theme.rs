//! Colours: every piece of text has a [`Role`]; a [`Theme`] (dark or light) maps roles to
//! styles. The scene and the views store roles only, so switching the theme never rebuilds a
//! layout.

use ratatui::style::{Color, Modifier, Style};

/// What a piece of text is, for colouring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Ordinary text.
    Plain,
    /// Secondary text (hints, counts, unselected steps).
    Dim,
    /// A hypothesis name.
    HypName,
    /// A goal target or a type.
    Goal,
    /// The `⊢` and `:` separators.
    Separator,
    /// A case tag.
    Tag,
    /// Added by the step (diff).
    Added,
    /// Changed by the step (diff).
    Changed,
    /// Removed by the step (diff).
    Removed,
    /// An error.
    Error,
    /// A warning.
    Warning,
    /// The named outcome `unsupported tactic: X`.
    Unsupported,
    /// A completed goal or step.
    Complete,
    /// A step that leaves goals open.
    Incomplete,
    /// A title.
    Title,
    /// A highlighted key or accent.
    Accent,
    /// An edge of the proof tree.
    Edge,
    /// A border of an inactive box.
    Border,
    /// The border of the current box.
    CurrentBorder,
    /// A parameter chip of the input pane.
    Chip,
    /// Data flow: a binding node (border, icon, legend).
    FlowBinding,
    /// Data flow: a lambda node.
    FlowLambda,
    /// Data flow: a branch node (`if`, `match`).
    FlowBranch,
    /// Data flow: the condition of an `if`.
    FlowCondition,
    /// Data flow: an operand of a condition.
    FlowConditionPart,
    /// Data flow: a scrutinee of a `match`.
    FlowScrutinee,
    /// Data flow: a value in result position.
    FlowResult,
    /// Data flow: any other value.
    FlowOther,
    /// Data flow: a node kind this client does not know (a newer server).
    FlowUnknown,
    /// Data flow: the label of a use edge (the name used).
    UseLabel,
}

/// Which palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ThemeKind {
    /// Light text on a dark terminal (the default).
    #[default]
    Dark,
    /// Dark text on a light terminal.
    Light,
}

impl ThemeKind {
    /// The other palette.
    pub fn toggled(self) -> Self {
        match self {
            ThemeKind::Dark => ThemeKind::Light,
            ThemeKind::Light => ThemeKind::Dark,
        }
    }

    /// The name shown in the help (`dark` / `light`).
    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
        }
    }
}

/// A palette: a style per role, plus the selection background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Which palette this is.
    pub kind: ThemeKind,
    fg: Color,
    dim: Color,
    hyp: Color,
    goal: Color,
    tag: Color,
    added: Color,
    changed: Color,
    removed: Color,
    error: Color,
    warning: Color,
    unsupported: Color,
    complete: Color,
    incomplete: Color,
    accent: Color,
    edge: Color,
    border: Color,
    chip_bg: Color,
    chip_fg: Color,
    selection_bg: Color,
    background: Color,
    /// Data-flow node kinds, in the order of [`FLOW_KIND_ROLES`].
    kinds: [Color; 9],
}

/// The roles of the data-flow node kinds, in the order of the theme's kind colours.
pub const FLOW_KIND_ROLES: [Role; 9] = [
    Role::FlowBinding,
    Role::FlowLambda,
    Role::FlowBranch,
    Role::FlowCondition,
    Role::FlowConditionPart,
    Role::FlowScrutinee,
    Role::FlowResult,
    Role::FlowOther,
    Role::FlowUnknown,
];

impl Theme {
    /// The palette of `kind`.
    pub fn of(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Dark => Self::dark(),
            ThemeKind::Light => Self::light(),
        }
    }

    /// The dark palette.
    pub fn dark() -> Self {
        Self {
            kind: ThemeKind::Dark,
            fg: Color::Rgb(220, 220, 220),
            dim: Color::Rgb(130, 130, 140),
            hyp: Color::Rgb(110, 175, 250),
            goal: Color::Rgb(245, 185, 110),
            tag: Color::Rgb(190, 150, 240),
            added: Color::Rgb(110, 205, 120),
            changed: Color::Rgb(225, 190, 90),
            removed: Color::Rgb(225, 110, 110),
            error: Color::Rgb(240, 90, 90),
            warning: Color::Rgb(235, 175, 60),
            unsupported: Color::Rgb(230, 120, 200),
            complete: Color::Rgb(165, 125, 215),
            incomplete: Color::Rgb(240, 200, 85),
            accent: Color::Rgb(90, 200, 220),
            edge: Color::Rgb(105, 105, 115),
            border: Color::Rgb(95, 95, 105),
            chip_bg: Color::Rgb(35, 60, 105),
            chip_fg: Color::Rgb(225, 235, 250),
            selection_bg: Color::Rgb(50, 50, 85),
            background: Color::Reset,
            kinds: [
                Color::Rgb(120, 170, 250),
                Color::Rgb(195, 145, 245),
                Color::Rgb(240, 150, 90),
                Color::Rgb(235, 205, 95),
                Color::Rgb(205, 185, 125),
                Color::Rgb(95, 205, 205),
                Color::Rgb(120, 210, 130),
                Color::Rgb(175, 175, 185),
                Color::Rgb(130, 130, 140),
            ],
        }
    }

    /// The light palette (darker hues, readable on a white background).
    pub fn light() -> Self {
        Self {
            kind: ThemeKind::Light,
            fg: Color::Rgb(30, 30, 35),
            dim: Color::Rgb(115, 115, 125),
            hyp: Color::Rgb(20, 90, 180),
            goal: Color::Rgb(160, 80, 10),
            tag: Color::Rgb(110, 60, 170),
            added: Color::Rgb(20, 125, 40),
            changed: Color::Rgb(150, 110, 0),
            removed: Color::Rgb(180, 40, 40),
            error: Color::Rgb(195, 25, 25),
            warning: Color::Rgb(170, 100, 0),
            unsupported: Color::Rgb(165, 30, 130),
            complete: Color::Rgb(105, 60, 165),
            incomplete: Color::Rgb(160, 115, 0),
            accent: Color::Rgb(0, 120, 140),
            edge: Color::Rgb(150, 150, 160),
            border: Color::Rgb(165, 165, 175),
            chip_bg: Color::Rgb(205, 220, 245),
            chip_fg: Color::Rgb(20, 40, 80),
            selection_bg: Color::Rgb(215, 220, 245),
            background: Color::Reset,
            kinds: [
                Color::Rgb(25, 85, 185),
                Color::Rgb(115, 55, 175),
                Color::Rgb(175, 80, 15),
                Color::Rgb(145, 110, 0),
                Color::Rgb(125, 100, 40),
                Color::Rgb(0, 120, 125),
                Color::Rgb(25, 125, 45),
                Color::Rgb(90, 90, 100),
                Color::Rgb(120, 120, 130),
            ],
        }
    }

    /// The style of `role`.
    pub fn style(&self, role: Role) -> Style {
        let fg = |c: Color| Style::default().fg(c);
        match role {
            Role::Plain => fg(self.fg),
            Role::Dim => fg(self.dim),
            Role::HypName => fg(self.hyp),
            Role::Goal => fg(self.goal),
            Role::Separator => fg(self.dim),
            Role::Tag => fg(self.tag).add_modifier(Modifier::ITALIC),
            Role::Added => fg(self.added),
            Role::Changed => fg(self.changed),
            Role::Removed => fg(self.removed).add_modifier(Modifier::CROSSED_OUT),
            Role::Error => fg(self.error),
            Role::Warning => fg(self.warning),
            Role::Unsupported => fg(self.unsupported),
            Role::Complete => fg(self.complete),
            Role::Incomplete => fg(self.incomplete),
            Role::Title => fg(self.fg).add_modifier(Modifier::BOLD),
            Role::Accent => fg(self.accent).add_modifier(Modifier::BOLD),
            Role::Edge => fg(self.edge),
            Role::Border => fg(self.border),
            Role::CurrentBorder => fg(self.fg).add_modifier(Modifier::BOLD),
            Role::Chip => Style::default().fg(self.chip_fg).bg(self.chip_bg),
            Role::UseLabel => fg(self.accent),
            kind => {
                let i = FLOW_KIND_ROLES
                    .iter()
                    .position(|r| *r == kind)
                    .unwrap_or(FLOW_KIND_ROLES.len() - 1);
                fg(self.kinds[i])
            }
        }
    }

    /// The background of the selected row.
    pub fn selection(&self) -> Style {
        Style::default().bg(self.selection_bg)
    }

    /// The base style of the whole screen.
    pub fn base(&self) -> Style {
        Style::default().fg(self.fg).bg(self.background)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_differ_and_toggle() {
        assert_ne!(
            Theme::dark().style(Role::Goal),
            Theme::light().style(Role::Goal)
        );
        assert_eq!(ThemeKind::Dark.toggled(), ThemeKind::Light);
        assert_eq!(ThemeKind::Light.toggled(), ThemeKind::Dark);
        assert_eq!(Theme::of(ThemeKind::Light).kind, ThemeKind::Light);
    }
}
