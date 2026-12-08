//! [`snapshot_at`]: the snapshot of an elaborated file for one cursor position.

use crate::convert;
use crate::dag::{build_dag, current_at};
use crate::flow::{slots_at, FlowGraphs};
use crate::protocol::{
    Block, CursorPlace, Diagnostic, FileSummary, OutlineEntry, Position, ProofState, Severity,
    Snapshot, UnparsedCommand, UntracedReason,
};
use oxilean_elab::frontend::{CommandKind, DeclElab, DeclStatus, FileElab, Severity as Sev};
use oxilean_parse::{LspPosition, PositionMap};

/// Whether a command contains other commands (its range covers theirs).
fn is_container(kind: CommandKind) -> bool {
    matches!(
        kind,
        CommandKind::Namespace | CommandKind::Section | CommandKind::Mutual
    )
}

/// The byte offset of `position`: its `byte` when given (clamped to a character boundary of
/// the text), else its line and UTF-16 column.
pub fn byte_of(map: &PositionMap, position: Position) -> usize {
    match position.byte {
        Some(b) => map.floor_char_boundary(b.min(map.len_bytes())),
        None => map.lsp_to_byte(LspPosition::new(position.line, position.character)),
    }
}

/// The outline of `file`: every parsed declaration in source order.
pub fn outline(file: &FileElab) -> Vec<OutlineEntry> {
    let map = &file.positions;
    file.decls
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let count = |sev: Sev| {
                file.diagnostics
                    .iter()
                    .filter(|x| x.decl == Some(i) && x.severity == sev)
                    .count()
            };
            OutlineEntry {
                index: i,
                // Lean's `Name.toString` (`«…»` around a component that needs it; S2-08).
                name: d
                    .name
                    .as_deref()
                    .map(oxilean_parse::lean_name::to_lean_string),
                keyword: d.keyword(),
                status: convert::status(d.status),
                range: convert::range(map, d.bytes),
                selection: d.name_bytes.map(|b| convert::range(map, b)),
                tactic_blocks: d.tactic_blocks.len(),
                steps: d.trace.as_ref().map_or(0, |t| t.steps.len()),
                errors: count(Sev::Error),
                warnings: count(Sev::Warning),
            }
        })
        .collect()
}

/// File-level counts of `file`.
pub fn file_summary(file: &FileElab) -> FileSummary {
    FileSummary {
        decls: file.decls.len(),
        errors: file
            .diagnostics
            .iter()
            .filter(|d| d.severity == Sev::Error)
            .count(),
        warnings: file
            .diagnostics
            .iter()
            .filter(|d| d.severity == Sev::Warning)
            .count(),
        stopped_early: file.stopped_early,
        elapsed_us: convert::micros(file.elapsed),
    }
}

/// Every diagnostic of `file`, in order.
pub fn diagnostics(file: &FileElab) -> Vec<Diagnostic> {
    file.diagnostics
        .iter()
        .map(|d| convert::diagnostic(&file.positions, d))
        .collect()
}

/// Where the cursor at byte `byte` is (see [`CursorPlace`]).
pub fn place_at(file: &FileElab, byte: usize) -> CursorPlace {
    let inside = file
        .decls_at_byte(byte)
        .min_by_key(|(_, d)| (is_container(d.kind), d.bytes.end - d.bytes.start));
    if let Some((i, d)) = inside {
        if !is_container(d.kind) {
            return CursorPlace::Declaration { decl: i };
        }
    }
    let before = file
        .decls
        .iter()
        .enumerate()
        .filter(|(_, d)| !is_container(d.kind) && d.bytes.end <= byte)
        .max_by_key(|(_, d)| (d.bytes.start, d.bytes.end));
    match (before, inside) {
        (Some((_, d)), Some((c, container))) if d.bytes.start < container.bytes.start => {
            // The last declaration ended before the container began: the cursor is in the
            // container.
            CursorPlace::Declaration { decl: c }
        }
        (Some((i, _)), _) => CursorPlace::AfterDeclaration { decl: i },
        (None, Some((c, _))) => CursorPlace::Declaration { decl: c },
        (None, None) => CursorPlace::BeforeFirstDeclaration,
    }
}

/// The place of a cursor that lies in the text of a command the parser did not parse
/// (`unparsed`): [`CursorPlace::UnparsedCommand`] unless the declaration of `at` is the parsed
/// start of that same command (its range reaches into the command's text: the parser ended the
/// declaration early), which stays the place.
fn unparsed_place(
    file: &FileElab,
    at: CursorPlace,
    in_unparsed: bool,
    unparsed: Option<crate::flow::Unparsed>,
) -> CursorPlace {
    let Some(u) = unparsed.filter(|_| in_unparsed) else {
        return at;
    };
    let same_command = |i: usize| {
        file.decls
            .get(i)
            .is_some_and(|d| !is_container(d.kind) && d.bytes.end > u.segment.0)
    };
    let before = |end: usize| {
        file.decls
            .iter()
            .enumerate()
            .filter(|(_, d)| !is_container(d.kind) && d.bytes.end <= end)
            .max_by_key(|(_, d)| (d.bytes.start, d.bytes.end))
            .map(|(i, _)| i)
    };
    match at {
        CursorPlace::AfterDeclaration { decl } if same_command(decl) => at,
        CursorPlace::Declaration { decl } if same_command(decl) => at,
        _ => CursorPlace::UnparsedCommand {
            after: before(u.segment.0),
        },
    }
}

/// Why `decl` has no trace (it has none: `decl.trace` is `None` or empty).
fn untraced_reason(file: &FileElab, index: usize, decl: &DeclElab) -> UntracedReason {
    if decl.status == DeclStatus::NotReached {
        return UntracedReason::NotProcessed;
    }
    if decl.tactic_blocks.is_empty() {
        return UntracedReason::NoTacticBlocks;
    }
    UntracedReason::NotReachedByElaborator {
        cause: file
            .diagnostics
            .iter()
            .find(|d| d.decl == Some(index) && d.severity == Sev::Error)
            .map(|d| Box::new(convert::diagnostic(&file.positions, d))),
    }
}

/// The block of declaration `index` for the cursor at byte `byte`.
pub fn block_at(file: &FileElab, index: usize, byte: usize, tracing: bool) -> Option<Block> {
    block_cached(file, index, byte, tracing, &mut FlowGraphs::new())
}

/// [`block_at`], with the flow graphs built once into `graphs`.
pub fn block_cached(
    file: &FileElab,
    index: usize,
    byte: usize,
    tracing: bool,
    graphs: &mut FlowGraphs,
) -> Option<Block> {
    let decl = file.decls.get(index)?;
    let map = &file.positions;
    let diagnostics = convert::decl_diagnostics(file, index);
    let proof = match decl.trace.as_ref().filter(|t| !t.steps.is_empty()) {
        Some(trace) => ProofState::Traced {
            dag: build_dag(map, trace, &diagnostics),
            current: current_at(map, trace, byte),
        },
        None if !tracing && !decl.tactic_blocks.is_empty() => ProofState::Untraced {
            reason: UntracedReason::TracingOff,
        },
        None => ProofState::Untraced {
            reason: untraced_reason(file, index, decl),
        },
    };
    let (data_flow, effect_flow) = slots_at(file, graphs, byte);
    let mut signature = convert::signature(map, &decl.surface);
    signature.elaborated = graphs
        .decl(file, index)
        .and_then(|flows| flows.signature.clone());
    Some(Block {
        decl: index,
        name: decl
            .name
            .as_deref()
            .map(oxilean_parse::lean_name::to_lean_string),
        keyword: decl.keyword(),
        status: convert::status(decl.status),
        range: convert::range(map, decl.bytes),
        selection: decl.name_bytes.map(|b| convert::range(map, b)),
        signature,
        proof,
        data_flow,
        effect_flow,
        diagnostics,
        elapsed_us: convert::micros(decl.elapsed),
    })
}

/// The diagnostics whose range holds byte `byte` (an empty range holds its start).
pub fn diagnostics_at(file: &FileElab, byte: usize) -> Vec<Diagnostic> {
    file.diagnostics
        .iter()
        .filter(|d| d.bytes.start <= byte && byte < d.bytes.end.max(d.bytes.start + 1))
        .map(|d| convert::diagnostic(&file.positions, d))
        .collect()
}

/// The snapshot of `file` for the cursor at `position` (its byte offset, when given, else its
/// line and UTF-16 column). `uri` is `null` and `generation` 0; a session sets both
/// ([`Snapshot::for_file`]).
///
/// The file must have been elaborated with tactic tracing on
/// (`FrontendOptions::trace_tactics`, the default) for proofs to be traced; without it, a
/// declaration with `by` blocks has the reason [`UntracedReason::TracingOff`] when
/// `tracing` is false (see [`snapshot_with`]).
pub fn snapshot_at(file: &FileElab, position: Position) -> Snapshot {
    snapshot_with(file, position, true)
}

/// [`snapshot_at`], saying whether the elaboration traced tactics.
pub fn snapshot_with(file: &FileElab, position: Position, tracing: bool) -> Snapshot {
    snapshot_cached(file, position, tracing, &mut FlowGraphs::new())
}

/// [`snapshot_with`], with the flow graphs of `file` built once into `graphs` and reused for
/// every later cursor (`graphs` must belong to this elaboration of the file; a session clears
/// it when it elaborates the file again).
pub fn snapshot_cached(
    file: &FileElab,
    position: Position,
    tracing: bool,
    graphs: &mut FlowGraphs,
) -> Snapshot {
    let map = &file.positions;
    let byte = byte_of(map, position);
    let at = place_at(file, byte);
    let unparsed = graphs.unparsed_at(file, byte).map(|u| UnparsedCommand {
        range: convert::range(
            map,
            oxilean_parse::ByteRange {
                start: u.segment.0,
                end: u.segment.1,
            },
        ),
        message: u.diagnostic.message,
    });
    let at = unparsed_place(file, at, unparsed.is_some(), graphs.unparsed_at(file, byte));
    let block = match at {
        CursorPlace::Declaration { decl } | CursorPlace::AfterDeclaration { decl } => {
            block_cached(file, decl, byte, tracing, graphs)
        }
        // `place_at` never returns `Unknown` (only a newer peer's message can hold it).
        CursorPlace::BeforeFirstDeclaration
        | CursorPlace::UnparsedCommand { .. }
        | CursorPlace::Unknown => None,
    };
    Snapshot {
        uri: None,
        generation: 0,
        position: convert::position(map, byte),
        at,
        block,
        diagnostics_here: diagnostics_at(file, byte),
        unparsed,
        outline: outline(file),
        file: file_summary(file),
    }
}

impl Snapshot {
    /// The snapshot with its file and elaboration set.
    pub fn for_file(mut self, uri: impl Into<String>, generation: u64) -> Self {
        self.uri = Some(uri.into());
        self.generation = generation;
        self
    }

    /// The goals shown at the cursor (empty when the cursor selects no tactic step).
    pub fn shown_goals(&self) -> &[crate::protocol::Goal] {
        match self.block.as_ref().map(|b| &b.proof) {
            Some(ProofState::Traced { current, .. }) => &current.goals,
            _ => &[],
        }
    }

    /// The number of error diagnostics of the block.
    pub fn block_errors(&self) -> usize {
        self.block.as_ref().map_or(0, |b| {
            b.diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .count()
        })
    }
}
