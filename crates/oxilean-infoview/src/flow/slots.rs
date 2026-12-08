//! The flow graphs of an elaborated file, built once per elaboration and declaration
//! ([`FlowGraphs`]), and the states of the two flow slots for a cursor.

use super::analyse::{analyse, BodyFlow, DeclFlows};
use super::build::BuiltDag;
use super::records::Bytes;
use crate::convert;
use crate::dag::faults::{self, AnalysisFault};
use crate::protocol::{
    DataFlowSlot, Diagnostic, EffectFlowSlot, FlowCurrent, NotApplicableReason, UnsupportedCause,
};
use oxilean_elab::frontend::{CommandKind, DiagnosticCause, FileElab};
use oxilean_parse::{CommandParser, Lexer, TokenKind};
use std::collections::HashMap;

/// A command the parser did not parse (in full): the text from one command keyword to the next
/// that holds a parse error, and the first such error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unparsed {
    /// The byte range of the command's text.
    pub segment: Bytes,
    /// The parser's first error in it.
    pub diagnostic: Diagnostic,
}

/// The flow analyses of one elaboration of a file, made on demand and kept: a cursor move only
/// picks the current node. Make a new one (or [`FlowGraphs::clear`] it) when the file is
/// elaborated again.
#[derive(Debug, Default)]
pub struct FlowGraphs {
    decls: HashMap<usize, Option<DeclFlows>>,
    unparsed: Option<Vec<Unparsed>>,
    builds: usize,
}

impl FlowGraphs {
    /// No analyses yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every analysis (the file was elaborated again).
    pub fn clear(&mut self) {
        self.decls.clear();
        self.unparsed = None;
    }

    /// How many declaration analyses were made since this value was created (the gate of
    /// "built once per elaboration and declaration").
    pub fn builds(&self) -> usize {
        self.builds
    }

    /// The analysis of declaration `index` of `file`, made on first use.
    pub fn decl(&mut self, file: &FileElab, index: usize) -> Option<&DeclFlows> {
        if !self.decls.contains_key(&index) || faults::active(AnalysisFault::FlowCacheBypass) {
            self.builds += 1;
            let flows = analyse(file, index);
            self.decls.insert(index, flows);
        }
        self.decls.get(&index).and_then(Option::as_ref)
    }

    /// The unparsed commands of `file`, found on first use.
    pub fn unparsed(&mut self, file: &FileElab) -> &[Unparsed] {
        self.unparsed.get_or_insert_with(|| unparsed_commands(file))
    }

    /// The unparsed command whose text holds byte `byte`, when the byte lies in no parsed
    /// declaration.
    pub fn unparsed_at(&mut self, file: &FileElab, byte: usize) -> Option<Unparsed> {
        if innermost_decl(file, byte).is_some() {
            return None;
        }
        self.unparsed(file)
            .iter()
            .find(|u| u.segment.0 <= byte && byte < u.segment.1)
            .cloned()
    }
}

/// Whether a command contains other commands.
fn is_container(kind: CommandKind) -> bool {
    matches!(
        kind,
        CommandKind::Namespace | CommandKind::Section | CommandKind::Mutual
    )
}

/// The innermost parsed declaration (not a container) whose range holds byte `byte`.
pub fn innermost_decl(file: &FileElab, byte: usize) -> Option<usize> {
    file.decls_at_byte(byte)
        .filter(|(_, d)| !is_container(d.kind))
        .min_by_key(|(_, d)| d.bytes.end - d.bytes.start)
        .map(|(i, _)| i)
}

/// The commands of `file` that hold a parse error: the text is cut at every token the parser's
/// error recovery stops at (`CommandParser::is_command_keyword`: `def`, `theorem`, `example`,
/// `structure`, `namespace`, `end`, …) and at the start of every parsed declaration; a piece
/// that holds a parse error is an unparsed command, with its first error.
fn unparsed_commands(file: &FileElab) -> Vec<Unparsed> {
    let map = &file.positions;
    let text = map.text();
    let mut cuts: Vec<usize> = Lexer::new(text)
        .tokenize()
        .into_iter()
        .filter(|t| !matches!(t.kind, TokenKind::Eof) && CommandParser::is_command_keyword(&t.kind))
        .map(|t| map.char_to_byte(t.span.start))
        .chain(file.decls.iter().map(|d| d.bytes.start))
        .chain([0, map.len_bytes()])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Unparsed> = Vec::new();
    for d in &file.diagnostics {
        if !matches!(d.cause, DiagnosticCause::Parse(_)) {
            continue;
        }
        let at = d.bytes.start;
        // An error at a cut ("expected …, but got def") is about the command before it: the
        // parser reached the next command's keyword while it was still reading that one.
        let start = cuts
            .iter()
            .rev()
            .find(|&&c| if cuts.contains(&at) { c < at } else { c <= at })
            .copied()
            .unwrap_or(0);
        let end = cuts
            .iter()
            .find(|&&c| c > start)
            .copied()
            .unwrap_or(map.len_bytes());
        if out.iter().any(|u| u.segment == (start, end)) {
            continue;
        }
        out.push(Unparsed {
            segment: (start, end),
            diagnostic: convert::diagnostic(map, d),
        });
    }
    out.sort_by_key(|u| u.segment);
    out
}

fn present(built: &BuiltDag, byte: usize) -> DataFlowSlot {
    DataFlowSlot::Present {
        dag: built.dag.clone(),
        current: FlowCurrent {
            node: built.node_at(byte),
        },
    }
}

fn not_parsed(u: &Unparsed) -> (DataFlowSlot, EffectFlowSlot) {
    (
        DataFlowSlot::Unsupported {
            construct: "command".to_string(),
            cause: UnsupportedCause::CommandNotParsed,
            message: Some(u.diagnostic.message.clone()),
        },
        EffectFlowSlot::Unsupported {
            construct: "command".to_string(),
            cause: UnsupportedCause::CommandNotParsed,
            message: Some(u.diagnostic.message.clone()),
        },
    )
}

/// The states of the data-flow and effect-flow slots for the cursor at byte `byte` of `file`.
///
/// - The cursor in a command that did not parse (outside every parsed declaration): both slots
///   are `unsupported` with [`UnsupportedCause::CommandNotParsed`] and the parser's message.
/// - Inside a parsed declaration, effect flow: `unsupported` ([`UnsupportedCause::DoNotElaborated`])
///   when a `do` block the parser read holds the cursor, else `not_applicable`
///   ([`NotApplicableReason::NoDoBlock`]).
/// - Inside a parsed declaration, data flow: the graph of the innermost term argument of a
///   tactic that holds the cursor (or `unsupported` with
///   [`UnsupportedCause::NoTermInformation`] when it has no term records); else by the body:
///   its graph, `not_applicable` (`tactic_proof`, `no_term_under_cursor`), or `unsupported`
///   (`not_reached_by_elaborator` with the first error, `no_term_information`,
///   `term_info_not_recorded`).
/// - Elsewhere: `not_applicable` (`no_term_under_cursor`, `no_do_block`).
pub fn slots_at(
    file: &FileElab,
    graphs: &mut FlowGraphs,
    byte: usize,
) -> (DataFlowSlot, EffectFlowSlot) {
    let Some(index) = innermost_decl(file, byte) else {
        if let Some(u) = graphs.unparsed_at(file, byte) {
            return not_parsed(&u);
        }
        // Right after the last character of a declaration that ends with a `do` block (the
        // end of its last line): Lean's infoview counts the cursor as in the block.
        let ending = byte
            .checked_sub(1)
            .and_then(|b| innermost_decl(file, b))
            .filter(|&i| file.decls.get(i).is_some_and(|d| d.bytes.end == byte));
        let in_do = ending
            .and_then(|i| graphs.decl(file, i))
            .is_some_and(|f| f.do_blocks.iter().any(|&(s, e)| s <= byte && byte <= e))
            && !faults::active(AnalysisFault::DoNotApplicable);
        if in_do {
            return (
                DataFlowSlot::NotApplicable {
                    reason: NotApplicableReason::NoTermUnderCursor,
                },
                EffectFlowSlot::Unsupported {
                    construct: "do".to_string(),
                    cause: UnsupportedCause::DoNotElaborated,
                    message: None,
                },
            );
        }
        return (
            DataFlowSlot::NotApplicable {
                reason: NotApplicableReason::NoTermUnderCursor,
            },
            EffectFlowSlot::NotApplicable {
                reason: NotApplicableReason::NoDoBlock,
            },
        );
    };
    let Some(flows) = graphs.decl(file, index) else {
        return (
            DataFlowSlot::NotApplicable {
                reason: NotApplicableReason::NoTermUnderCursor,
            },
            EffectFlowSlot::NotApplicable {
                reason: NotApplicableReason::NoDoBlock,
            },
        );
    };
    let holds = |(s, e): Bytes| s <= byte && byte < e.max(s + 1);
    // A `do` block holds its end too: Lean's infoview counts a cursor right after the last
    // character of a term as in it (a cursor at the end of the last line of a `do` block,
    // e.g. after `pure 0` of a `match` arm, is in the block).
    let in_do = flows.do_blocks.iter().any(|&(s, e)| s <= byte && byte <= e)
        && !faults::active(AnalysisFault::DoNotApplicable);
    let effect = if in_do {
        EffectFlowSlot::Unsupported {
            construct: "do".to_string(),
            cause: UnsupportedCause::DoNotElaborated,
            message: None,
        }
    } else {
        EffectFlowSlot::NotApplicable {
            reason: NotApplicableReason::NoDoBlock,
        }
    };
    let tactic_term = flows
        .tactic_terms
        .iter()
        .filter(|t| holds(t.bytes))
        .min_by_key(|t| t.bytes.1 - t.bytes.0);
    let data = match (tactic_term, &flows.body) {
        (Some(t), _) => match &t.graph {
            Some(g) => present(g, byte),
            None => DataFlowSlot::Unsupported {
                construct: format!("term of `{}`", t.tactic),
                cause: if file.term_info {
                    UnsupportedCause::NoTermInformation
                } else {
                    UnsupportedCause::TermInfoNotRecorded
                },
                message: None,
            },
        },
        (None, BodyFlow::Graph(g)) => present(g, byte),
        (None, BodyFlow::TacticProof) => DataFlowSlot::NotApplicable {
            reason: NotApplicableReason::TacticProof,
        },
        (None, BodyFlow::NoTerm) => DataFlowSlot::NotApplicable {
            reason: NotApplicableReason::NoTermUnderCursor,
        },
        (None, BodyFlow::NotReached(message)) => DataFlowSlot::Unsupported {
            construct: "declaration body".to_string(),
            cause: UnsupportedCause::NotReachedByElaborator,
            message: Some(message.clone()),
        },
        (None, BodyFlow::NoTermInformation(construct)) => DataFlowSlot::Unsupported {
            construct: construct.clone(),
            cause: UnsupportedCause::NoTermInformation,
            message: None,
        },
        (None, BodyFlow::NotRecorded) => DataFlowSlot::Unsupported {
            construct: "declaration".to_string(),
            cause: UnsupportedCause::TermInfoNotRecorded,
            message: None,
        },
    };
    (data, effect)
}
