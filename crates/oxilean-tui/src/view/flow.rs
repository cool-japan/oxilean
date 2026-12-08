//! Modes 4 and 5 around the graph: the header of the data-flow graph, the panel of mode 4 when
//! there is no graph, the pane of mode 5 (the effect slot's state in plain words), and the hint
//! that says which mode has something to show for the code under the cursor.
//!
//! Every text here comes from a named state of the snapshot; a state this client does not know
//! (a newer server) is shown as unknown, never guessed.

use super::panels::draw_panel;
use super::put_line;
use crate::model::{ClickAction, ClickTarget, DisplayMode, Model};
use crate::scene::content::{Line, Seg};
use crate::text;
use crate::theme::{Role, Theme};
use oxilean_infoview::protocol::{
    Block, DataFlowSlot, EffectFlowSlot, ElaboratedSignature, FlowScope, NotApplicableReason,
    ProofState, Severity, UnsupportedCause,
};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

/// The most error lines the graph header shows (the rest are counted).
const MAX_HEADER_ERRORS: usize = 3;

/// The lines a half-open range covers, 1-based (`lines 3-8`; a range ending at the start of a
/// line does not cover that line).
pub fn line_span(range: &oxilean_infoview::protocol::Range) -> String {
    let first = range.start.line + 1;
    let last = if range.end.character == 0 && range.end.line > range.start.line {
        range.end.line
    } else {
        range.end.line.max(range.start.line) + 1
    };
    if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}-{last}")
    }
}

/// The plain text of styled lines, one per line.
pub fn plain_text(lines: &[Line]) -> String {
    lines
        .iter()
        .map(crate::scene::content::line_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn block_label(block: &Block) -> String {
    format!(
        "{} {}",
        block.keyword,
        shown_name(block.name.as_deref(), &block.range)
    )
}

/// The name a header shows for a declaration: its name as written, or, for one without a name
/// (an `example`, an `instance` without a name), the line it starts on (`line 20`). Decision D5
/// of round 3: the internal key `_example_N` never reaches a surface, and neither does a made-up
/// word for "no name".
pub fn shown_name(name: Option<&str>, range: &oxilean_infoview::protocol::Range) -> String {
    match name {
        Some(n) => n.to_string(),
        None => format!("line {}", range.start.line + 1),
    }
}

/// The elaborated header of `block` as one line (`name (x : T) : U`), or why there is none.
pub fn signature_line(block: &Block) -> Line {
    let name = block.name.clone().unwrap_or_else(|| block.keyword.clone());
    match &block.signature.elaborated {
        Some(ElaboratedSignature::Elaborated { binders, ty }) => {
            let mut line: Line = vec![Seg::new("header ", Role::Dim), Seg::new(name, Role::Title)];
            for b in binders {
                let (open, close) = written_brackets(block, &b.name);
                line.push(Seg::new(format!(" {open}"), Role::Separator));
                line.push(Seg::new(b.name.clone(), Role::HypName));
                line.push(Seg::new(" : ", Role::Separator));
                line.push(Seg::new(b.ty.clone(), Role::Goal));
                line.push(Seg::new(close, Role::Separator));
            }
            if let Some(t) = ty {
                line.push(Seg::new(" : ", Role::Separator));
                line.push(Seg::new(t.clone(), Role::Goal));
            }
            line
        }
        Some(ElaboratedSignature::NotElaborated { cause }) => vec![
            Seg::new("header not elaborated: ", Role::Warning),
            Seg::new(cause.clone(), Role::Plain),
            Seg::new(
                format!("   as written: {}", written_signature(block)),
                Role::Dim,
            ),
        ],
        // Unknown, or a state of a newer protocol crate.
        Some(_) => vec![
            Seg::new(
                "header: a state this oxilean-tui does not know (newer server)",
                Role::Warning,
            ),
            Seg::new(
                format!("   as written: {}", written_signature(block)),
                Role::Dim,
            ),
        ],
        None => vec![
            Seg::new("header as written: ", Role::Dim),
            Seg::new(written_signature(block), Role::Plain),
        ],
    }
}

/// The brackets the parameter `name` is written with (explicit when not found).
pub fn written_brackets(block: &Block, name: &str) -> (&'static str, &'static str) {
    use oxilean_infoview::protocol::BinderKind;
    match block
        .signature
        .binders
        .iter()
        .find(|b| b.name.split_whitespace().any(|n| n == name))
        .map(|b| b.binder)
    {
        Some(BinderKind::Implicit) => ("{", "}"),
        Some(BinderKind::Instance) => ("[", "]"),
        Some(BinderKind::StrictImplicit) => ("⦃", "⦄"),
        _ => ("(", ")"),
    }
}

/// The header as written (`name (x : T) : U`).
pub fn written_signature(block: &Block) -> String {
    let mut s = block.name.clone().unwrap_or_else(|| block.keyword.clone());
    for b in &block.signature.binders {
        let (open, close) = written_brackets(block, &b.name);
        match &b.ty {
            Some(t) => s.push_str(&format!(" {open}{} : {t}{close}", b.name)),
            None => s.push_str(&format!(" {open}{}{close}", b.name)),
        }
    }
    if let Some(t) = &block.signature.ty {
        s.push_str(&format!(" : {t}"));
    }
    s
}

/// The lines of the graph header, with what a click on each does.
pub fn header_lines(model: &Model) -> Vec<(Line, Option<ClickAction>)> {
    let Some((dag, _)) = model.flow_dag() else {
        return Vec::new();
    };
    let Some(block) = model.snapshot.as_ref().and_then(|s| s.block.as_ref()) else {
        return Vec::new();
    };
    let what = match &dag.scope {
        FlowScope::DeclarationBody => format!("the body of {}", block_label(block)),
        FlowScope::TacticTerm { tactic } => {
            format!("the term of `{tactic}` in {}", block_label(block))
        }
        // Unknown, or a scope of a newer protocol crate.
        _ => format!(
            "a term of {} (a scope this oxilean-tui does not know)",
            block_label(block)
        ),
    };
    let mut first: Line = vec![
        Seg::new("Data flow of ", Role::Dim),
        Seg::new(what, Role::Title),
        Seg::new(
            format!("  · {}", text::count(dag.nodes.len(), "node")),
            Role::Dim,
        ),
    ];
    if dag.is_complete {
        first.push(Seg::new("  · ✓ complete", Role::Complete));
    } else {
        first.push(Seg::new("  · incomplete", Role::Incomplete));
    }
    let mut out = vec![(first, None), (signature_line(block), None)];
    let errors: Vec<_> = dag
        .errors
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    for d in errors.iter().take(MAX_HEADER_ERRORS) {
        out.push((
            vec![
                Seg::new("✗ ", Role::Error),
                Seg::new(text::first_line(&d.message).to_string(), Role::Error),
                Seg::new(
                    "  (outside every node; click for the whole message)",
                    Role::Dim,
                ),
            ],
            Some(ClickAction::ShowMessage {
                title: "Error of the term".to_string(),
                text: d.message.clone(),
            }),
        ));
    }
    if errors.len() > MAX_HEADER_ERRORS {
        out.push((
            vec![Seg::new(
                format!(
                    "… {} more errors (d: diagnostics)",
                    errors.len() - MAX_HEADER_ERRORS
                ),
                Role::Dim,
            )],
            None,
        ));
    }
    out
}

/// The rows the graph header takes (mode 4 with a non-empty graph), else `None`.
pub fn header_height(model: &Model) -> Option<u16> {
    if model.mode != DisplayMode::DataFlow {
        return None;
    }
    let (dag, _) = model.flow_dag()?;
    if dag.nodes.is_empty() {
        return None;
    }
    u16::try_from(header_lines(model).len()).ok()
}

/// Draws the graph header in `area`; error lines are clickable.
pub fn draw_header(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    for (i, (line, action)) in header_lines(model).into_iter().enumerate() {
        let y = area.y + u16::try_from(i).unwrap_or(u16::MAX);
        if y >= area.y + area.height {
            break;
        }
        put_line(
            buf,
            theme,
            area.x + 1,
            y,
            &line,
            area.width.saturating_sub(2),
            Style::default(),
        );
        if let Some(action) = action {
            targets.push(ClickTarget {
                area: Rect::new(area.x, y, area.width, 1),
                action,
            });
        }
    }
}

/// What is under the cursor, for the panels of modes 4 and 5 (`None`: no declaration).
fn under_cursor(model: &Model) -> Option<String> {
    let block = model.snapshot.as_ref()?.block.as_ref()?;
    let proof = match &block.proof {
        ProofState::Traced { .. } => ", a tactic proof",
        _ => "",
    };
    Some(format!("{}{proof}", block_label(block)))
}

fn unparsed_lines(model: &Model, view: &str) -> Vec<Line> {
    let snap = model.snapshot.as_ref();
    match snap.and_then(|s| s.unparsed.as_ref()) {
        Some(u) => vec![
            vec![
                Seg::new("Under the cursor: ", Role::Dim),
                Seg::new("a command that did not parse", Role::Title),
                Seg::new(format!(" ({})", line_span(&u.range)), Role::Dim),
            ],
            Vec::new(),
            vec![
                Seg::new(format!("No {view}: "), Role::Warning),
                Seg::new("the parse error: ", Role::Plain),
                Seg::new(u.message.clone(), Role::Error),
            ],
        ],
        None => vec![
            vec![
                Seg::new("Under the cursor: ", Role::Dim),
                Seg::new("no declaration", Role::Title),
            ],
            Vec::new(),
            vec![Seg::new(
                "Move the cursor into a declaration (n / N / f).",
                Role::Dim,
            )],
        ],
    }
}

/// The title and lines of mode 5: the effect slot's state in plain words (`None` without a
/// snapshot).
pub fn effect_lines(model: &Model) -> Option<(String, Vec<Line>)> {
    let snap = model.snapshot.as_ref()?;
    let mut lines: Vec<Line> = match &snap.block {
        None => unparsed_lines(model, "effect-flow graph"),
        Some(block) => {
            let mut out: Vec<Line> = vec![vec![
                Seg::new("Under the cursor: ", Role::Dim),
                Seg::new(under_cursor(model).unwrap_or_default(), Role::Title),
            ]];
            out.push(Vec::new());
            let fault =
                crate::faults::active(crate::faults::TuiFault::EffectUnsupportedAsNotApplicable);
            match &block.effect_flow {
                EffectFlowSlot::Unsupported { .. } if fault => out.push(vec![
                    Seg::new("No effect-flow graph: ", Role::Warning),
                    Seg::new("not applicable: no `do` block here.", Role::Plain),
                ]),
                EffectFlowSlot::NotApplicable { reason } => out.push(vec![
                    Seg::new("No effect-flow graph: ", Role::Warning),
                    Seg::new(
                        match reason {
                            NotApplicableReason::NoDoBlock => "no `do` block here.".to_string(),
                            other => format!("not applicable: {}.", other.describe()),
                        },
                        Role::Plain,
                    ),
                ]),
                EffectFlowSlot::Unsupported {
                    construct,
                    cause,
                    message,
                } => {
                    let (what, why) = match cause {
                        UnsupportedCause::DoNotElaborated => (
                            "a `do` block".to_string(),
                            "`do` blocks are not elaborated by OxiLean yet.".to_string(),
                        ),
                        UnsupportedCause::CommandNotParsed => (
                            "a command that did not parse".to_string(),
                            "the parse error:".to_string(),
                        ),
                        other => (
                            format!("unsupported: {construct}"),
                            format!("{}.", other.describe()),
                        ),
                    };
                    out[0].push(Seg::new(format!(" · {what}"), Role::Accent));
                    let mut l = vec![
                        Seg::new("No effect-flow graph: ", Role::Warning),
                        Seg::new(why, Role::Plain),
                    ];
                    if let Some(m) = message {
                        l.push(Seg::new(format!(" {m}"), Role::Error));
                    }
                    out.push(l);
                }
                // Unknown, or a state of a newer protocol crate.
                _ => {
                    out.push(vec![Seg::new(
                        "The server sent an effect-flow state this oxilean-tui does not know (a newer server; the status line named the value once, when it arrived).",
                        Role::Warning,
                    )]);
                    out.push(vec![Seg::new(
                        "Nothing is guessed: an oxilean-tui of the server's release shows it.",
                        Role::Plain,
                    )]);
                }
            }
            out
        }
    };
    lines.push(Vec::new());
    lines.push(vec![Seg::new(
        "This release draws no effect-flow graph: OxiLean neither parses `do` blocks in full nor elaborates them.",
        Role::Dim,
    )]);
    if let Some(h) = content_hint(model) {
        lines.push(vec![Seg::new(format!("▸ {h}"), Role::Accent)]);
    }
    Some(("Effect flow".to_string(), lines))
}

/// The title and lines of mode 4 without a graph: the data-flow slot's state.
pub fn data_flow_lines(model: &Model) -> Option<(String, Vec<Line>)> {
    let snap = model.snapshot.as_ref()?;
    let mut lines: Vec<Line> = match &snap.block {
        None => unparsed_lines(model, "data-flow graph"),
        Some(block) => {
            let mut out: Vec<Line> = vec![vec![
                Seg::new("Under the cursor: ", Role::Dim),
                Seg::new(under_cursor(model).unwrap_or_default(), Role::Title),
            ]];
            out.push(Vec::new());
            let message = match &block.data_flow {
                DataFlowSlot::Present { dag, .. } if dag.nodes.is_empty() => {
                    "data flow: the graph of this term is empty".to_string()
                }
                slot => slot.message().unwrap_or_default(),
            };
            out.push(vec![Seg::new(message, Role::Accent)]);
            out
        }
    };
    lines.push(Vec::new());
    lines.push(vec![Seg::new(
        "Data flow is drawn for term proofs, definitions and the term arguments of tactics.",
        Role::Dim,
    )]);
    if let Some(h) = content_hint(model) {
        lines.push(vec![Seg::new(format!("▸ {h}"), Role::Accent)]);
    }
    Some(("Data flow".to_string(), lines))
}

/// Draws mode 4 without a graph.
pub fn draw_data_flow_panel(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    if let Some((title, lines)) = data_flow_lines(model) {
        draw_panel(theme, buf, area, &title, &lines, Role::Accent);
    }
}

/// Draws mode 5.
pub fn draw_effect_pane(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    if let Some((title, lines)) = effect_lines(model) {
        draw_panel(theme, buf, area, &title, &lines, Role::Accent);
    }
}

/// Which other mode has something to show for the code under the cursor, when the current
/// mode has nothing (the status bar and the panels say it; the mode never changes by itself).
pub fn content_hint(model: &Model) -> Option<String> {
    let block = model.snapshot.as_ref()?.block.as_ref()?;
    let traced = matches!(block.proof, ProofState::Traced { .. });
    let graph = model.flow_dag().is_some_and(|(d, _)| !d.nodes.is_empty());
    match model.mode {
        DisplayMode::Compact | DisplayMode::Tableau | DisplayMode::Tree if !traced && graph => {
            Some("term code here: mode 4 (data flow) shows its graph".to_string())
        }
        DisplayMode::DataFlow if !graph && traced => {
            Some("a tactic proof here: modes 1-3 show its steps".to_string())
        }
        DisplayMode::EffectFlow if graph => {
            Some("mode 4 (data flow) has a graph for the term here".to_string())
        }
        DisplayMode::EffectFlow if traced => {
            Some("modes 1-3 show the tactic steps here".to_string())
        }
        _ => None,
    }
}
