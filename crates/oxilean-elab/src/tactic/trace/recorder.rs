//! The per-thread step recorder.
//!
//! A declaration is traced by [`crate::elab_decl::elaborate_decl_traced`]: it installs a recorder
//! with [`begin`], elaborates the declaration, and takes the steps with [`finish`]. While it is
//! installed, every `by` block the elaborator meets (the declaration's own blocks, and the blocks
//! nested in the terms of tactic arguments, which the elaborator reaches through
//! `elaborate_by_tactic` again) records its steps here. A step opened while another is open
//! becomes its child, so a block nested in the term of `exact ⟨by omega, by omega⟩` hangs under
//! the `exact` step.
//!
//! The recorder lives beside the elaborator in a thread-local, as the error-span record of
//! `crate::elaborate::error_span` does, instead of in a field of `ElabContext`: the contexts are
//! created in many places of the declaration elaborator, and none of them has to change.
//!
//! The elaborator may elaborate the same term twice (an expected-type-first attempt and a
//! fallback). A block that starts again under the same parent at the same place replaces the
//! earlier attempt, and the run counters are rolled back, so the runs and keys are those of the
//! last attempt.

use super::types::{DeclTrace, GoalKey, GoalView, StepError, StepKind, StepPath, TraceStep};
use oxilean_parse::{ByteRange, Span, TacticBlock};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

/// Written paths of a declaration's tactics, by span.
#[derive(Clone, Debug, Default)]
pub struct PathIndex {
    by_span: HashMap<(usize, usize), StepPath>,
    block_entry: HashMap<(usize, usize), StepPath>,
    /// The declaration's blocks as written: span, byte range, text (to place a span in bytes).
    sources: Vec<(Span, ByteRange, String)>,
}

impl PathIndex {
    /// The index of the written tactics of `blocks` (a declaration's `by` blocks, in source
    /// order): the top-level tactics are numbered across the blocks.
    pub fn new(blocks: &[&TacticBlock]) -> Self {
        let mut index = PathIndex::default();
        let mut offset = 0;
        for block in blocks {
            index.add_block(block, &[], offset);
            offset += block.items().len();
            if let (Some(bytes), true) = (block.bytes, block.text_is_exact) {
                index
                    .sources
                    .push((block.span.clone(), bytes, block.text.clone()));
            }
        }
        index
    }

    /// The byte range of `span` (character offsets of the source), read off the written block
    /// that contains it. A block the leaf tactics parsed again from a term's text has byte
    /// ranges of that text, not of the source; this places it in the source.
    pub fn bytes_of(&self, span: &Span) -> Option<ByteRange> {
        let (block, bytes, text) = self
            .sources
            .iter()
            .find(|(b, _, _)| b.start <= span.start && span.end <= b.end)?;
        let byte_len =
            |chars: usize| -> usize { text.chars().take(chars).map(char::len_utf8).sum() };
        Some(ByteRange {
            start: bytes.start + byte_len(span.start - block.start),
            end: bytes.start + byte_len(span.end - block.start),
        })
    }

    fn add_block(&mut self, block: &TacticBlock, prefix: &[usize], offset: usize) {
        let mut entry = prefix.to_vec();
        entry.push(offset);
        self.block_entry
            .insert((block.span.start, block.span.end), entry);
        for written in block.tactics() {
            let mut path = prefix.to_vec();
            let mut rel = written.path.clone();
            if let Some(first) = rel.first_mut() {
                *first += offset;
            }
            path.extend(rel);
            let span = &written.node.span;
            self.by_span
                .entry((span.start, span.end))
                .or_insert_with(|| path.clone());
            // Blocks nested in this tactic's arguments: their entry paths.
            let mut child_offset = 0;
            for nested in nested_blocks_of(written.node) {
                let mut entry = path.clone();
                entry.push(child_offset);
                self.block_entry
                    .entry((nested.span.start, nested.span.end))
                    .or_insert(entry);
                child_offset += nested.items().len();
            }
        }
    }

    /// The source text of `span` (character offsets), read off the written block that contains
    /// it.
    pub fn text_of(&self, span: &Span) -> Option<String> {
        let (block, _, text) = self
            .sources
            .iter()
            .find(|(b, _, _)| b.start <= span.start && span.end <= b.end)?;
        Some(
            text.chars()
                .skip(span.start - block.start)
                .take(span.end - span.start)
                .collect(),
        )
    }

    /// See [`token_after`].
    pub fn token_after(&self, from: usize, limit: usize, tokens: &[&str]) -> Option<Span> {
        let (block, _, text) = self
            .sources
            .iter()
            .find(|(b, _, _)| b.start <= from && from <= b.end)?;
        let chars: Vec<char> = text.chars().collect();
        let mut i = from - block.start;
        loop {
            let start = i;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if chars[i..].starts_with(&['-', '-']) {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            } else if chars[i..].starts_with(&['/', '-']) {
                let mut depth = 0usize;
                while i < chars.len() {
                    if chars[i..].starts_with(&['/', '-']) {
                        depth += 1;
                        i += 2;
                    } else if chars[i..].starts_with(&['-', '/']) {
                        depth = depth.saturating_sub(1);
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            if i == start {
                break;
            }
        }
        let at = block.start + i;
        if at >= limit {
            return None;
        }
        tokens.iter().find_map(|tok| {
            let tok_chars: Vec<char> = tok.chars().collect();
            chars[i..].starts_with(&tok_chars).then(|| Span {
                start: at,
                end: at + tok_chars.len(),
                line: 0,
                column: 0,
            })
        })
    }

    /// The written path of the tactic at `span`.
    pub fn path_of(&self, span: &Span) -> Option<StepPath> {
        self.by_span.get(&(span.start, span.end)).cloned()
    }

    /// The path the first tactic of the block at `span` has (or would have).
    pub fn block_entry(&self, span: &Span) -> Option<StepPath> {
        self.block_entry.get(&(span.start, span.end)).cloned()
    }
}

/// The `by` blocks directly in the arguments of a written tactic, in source order.
fn nested_blocks_of(node: &oxilean_parse::TacticNode) -> Vec<&TacticBlock> {
    use oxilean_parse::{TacticArg, TacticKind};
    let mut out = Vec::new();
    if let TacticKind::Call(call) = &node.kind {
        for arg in &call.args {
            match arg {
                TacticArg::Term(term) => {
                    oxilean_parse::tactic_parser::block::term_blocks(term, &mut out)
                }
                TacticArg::By(block) => out.push(block.as_ref()),
                _ => {}
            }
        }
    }
    out
}

struct Recorder {
    decl: String,
    paths: PathIndex,
    /// The spans (characters) of the blocks that are tactic-level in Lean (the block of a tactic
    /// `have h : t := by tacs`, which Lean's macro moves out of the term): their block steps
    /// are not canonical.
    tactic_blocks: std::collections::HashSet<(usize, usize)>,
    steps: Vec<TraceStep>,
    removed: Vec<bool>,
    open: Vec<usize>,
    /// Runs counted per (is a block, path).
    runs: HashMap<(bool, StepPath), usize>,
    /// Whether step times are measured (`FrontendOptions::timing`): without it no clock is read.
    timing: bool,
}

thread_local! {
    static STACK: RefCell<Vec<Recorder>> = const { RefCell::new(Vec::new()) };
}

/// Installs a recorder for the declaration `decl` with the given `by` blocks (in source order),
/// without step times. Recorders nest: a declaration elaborated while another is traced gets
/// its own.
pub fn begin(decl: &str, blocks: &[&TacticBlock]) {
    begin_timed(decl, blocks, false);
}

/// [`begin`], measuring the time of every step when `timing` (no clock is read otherwise).
pub fn begin_timed(decl: &str, blocks: &[&TacticBlock], timing: bool) {
    let recorder = Recorder {
        timing,
        decl: decl.to_string(),
        paths: PathIndex::new(blocks),
        tactic_blocks: std::collections::HashSet::new(),
        steps: Vec::new(),
        removed: Vec::new(),
        open: Vec::new(),
        runs: HashMap::new(),
    };
    STACK.with(|s| s.borrow_mut().push(recorder));
}

/// Removes the innermost recorder and returns its steps (ids dense again after the replaced
/// attempts are dropped).
pub fn finish() -> DeclTrace {
    let Some(rec) = STACK.with(|s| s.borrow_mut().pop()) else {
        return DeclTrace::default();
    };
    let mut new_id: HashMap<usize, usize> = HashMap::new();
    let mut steps = Vec::new();
    for (old, step) in rec.steps.into_iter().enumerate() {
        if rec.removed.get(old).copied().unwrap_or(false) {
            continue;
        }
        new_id.insert(old, steps.len());
        steps.push(step);
    }
    for step in &mut steps {
        step.id = new_id.get(&step.id).copied().unwrap_or(step.id);
        step.parent = step.parent.and_then(|p| new_id.get(&p).copied());
    }
    DeclTrace {
        decl: rec.decl,
        steps,
    }
}

/// Whether the innermost recorder measures step times.
pub fn timing() -> bool {
    with_top(|r| r.timing).unwrap_or(false)
}

/// The written path of the recorded step `id`.
pub fn path_of_step(id: usize) -> Option<StepPath> {
    with_top(|r| r.steps.get(id).and_then(|s| s.path.clone())).flatten()
}

/// Whether a recorder is installed on this thread.
pub fn is_active() -> bool {
    STACK.with(|s| !s.borrow().is_empty())
}

fn with_top<R>(f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    STACK.with(|s| s.borrow_mut().last_mut().map(f))
}

/// The declaration name of the innermost recorder.
pub fn decl_name() -> Option<String> {
    with_top(|r| r.decl.clone())
}

/// The written path of the tactic at `span`.
pub fn path_of(span: &Span) -> Option<StepPath> {
    with_top(|r| r.paths.path_of(span)).flatten()
}

/// The entry path of the block at `span`.
pub fn block_entry(span: &Span) -> Option<StepPath> {
    with_top(|r| r.paths.block_entry(span)).flatten()
}

/// The focused goal of the innermost open step (the goal a `by` block nested in that step's
/// term comes from).
pub fn current_focus() -> Option<super::types::GoalKey> {
    with_top(|r| {
        r.open
            .last()
            .and_then(|id| r.steps.get(*id))
            .and_then(|s| s.focus_before.clone())
    })
    .flatten()
}

/// What a step is when it starts.
pub struct StepStart {
    /// The kind.
    pub kind: StepKind,
    /// The written path, if any.
    pub path: Option<StepPath>,
    /// The tactic name.
    pub name: String,
    /// The source text.
    pub text: String,
    /// The span.
    pub span: Span,
    /// The span in bytes.
    pub bytes: Option<ByteRange>,
    /// The goals before.
    pub goals_before: Vec<GoalView>,
    /// Whether Lean's node has a canonical range (see [`TraceStep::canonical`]).
    pub canonical: bool,
    /// The part index of a [`StepKind::Part`] step.
    pub part: Option<usize>,
}

/// Marks the block at `span` (characters) as tactic-level: its block step will not be canonical
/// (see [`StepKind::Block`]).
pub fn mark_tactic_block(span: &Span) {
    with_top(|r| {
        r.tactic_blocks.insert((span.start, span.end));
    });
}

/// The span (characters) of the first of `tokens` that follows the character offset `from` of
/// the source after whitespace and comments, when it starts before `limit`. Read off the
/// declaration's written blocks (see [`PathIndex::bytes_of`]); `None` outside them.
pub fn token_after(from: usize, limit: usize, tokens: &[&str]) -> Option<Span> {
    with_top(|r| r.paths.token_after(from, limit, tokens)).flatten()
}

/// The source text of `span` (characters), read off the declaration's written blocks; `None`
/// outside them or when no recorder is installed.
pub fn text_of(span: &Span) -> Option<String> {
    with_top(|r| r.paths.text_of(span)).flatten()
}

/// Opens a step as a child of the innermost open step; returns its id and run index (`None`
/// when no recorder is installed).
pub fn open_step(start: StepStart) -> Option<(usize, usize)> {
    with_top(|r| {
        let parent = r.open.last().copied();
        if start.kind == StepKind::Block {
            r.drop_earlier_attempt(parent, &start.span);
        }
        let run = match (&start.kind, &start.path) {
            (StepKind::Tactic | StepKind::Block, Some(path)) => {
                let key = (start.kind == StepKind::Block, path.clone());
                let counter = r.runs.entry(key).or_insert(0);
                let run = *counter;
                *counter += 1;
                run
            }
            // The `by` token belongs to its block's current run; the token, header and part
            // steps of a written tactic to the tactic's current run.
            (kind, Some(path)) => r
                .runs
                .get(&(*kind == StepKind::ByToken, path.clone()))
                .copied()
                .unwrap_or(1)
                .saturating_sub(1),
            _ => 0,
        };
        let canonical = start.canonical
            && !(start.kind == StepKind::Block
                && r.tactic_blocks
                    .contains(&(start.span.start, start.span.end)));
        let id = r.steps.len();
        let focus_before = start.goals_before.first().map(|g| g.key.clone());
        r.steps.push(TraceStep {
            id,
            parent,
            kind: start.kind,
            path: start.path,
            run,
            name: start.name,
            text: start.text,
            bytes: r.paths.bytes_of(&start.span).or(start.bytes),
            span: start.span,
            focus_before,
            goals_before: start.goals_before,
            goals_after: Vec::new(),
            error: None,
            elapsed: None,
            canonical,
            part: start.part,
            admitted: Vec::new(),
        });
        r.removed.push(false);
        r.open.push(id);
        (id, run)
    })
}

/// Closes the step `id` (and any step still open inside it).
pub fn close_step(
    id: usize,
    goals_after: Vec<GoalView>,
    error: Option<StepError>,
    elapsed: Option<Duration>,
) {
    with_top(|r| {
        while let Some(top) = r.open.pop() {
            if top == id {
                break;
            }
        }
        if let Some(step) = r.steps.get_mut(id) {
            step.goals_after = goals_after;
            // An error the step reported while it was open (a bullet's unsolved goals) stays.
            if error.is_some() {
                step.error = error;
            }
            step.elapsed = elapsed;
        }
    });
}

/// Records that goal `key` was admitted (see [`TraceStep::admitted`]): on the innermost open
/// step, where Lean's info tree has the admission.
pub fn admit_goal(key: Option<GoalKey>, by: super::types::AdmissionCause) {
    let Some(key) = key else {
        return;
    };
    with_top(|r| {
        if let Some(step) = r.open.last().copied().and_then(|id| r.steps.get_mut(id)) {
            step.admitted.push(super::types::Admission { key, by });
        }
    });
}

/// Sets the goals before of step `id` (a block's goals get their keys after it opened).
pub fn set_goals_before(id: usize, goals: Vec<GoalView>) {
    with_top(|r| {
        if let Some(step) = r.steps.get_mut(id) {
            step.focus_before = goals.first().map(|g| g.key.clone());
            step.goals_before = goals;
        }
    });
}

/// Gives step `id` the reported error `error` (the owner of a failure that reached a recovery
/// point).
pub fn report(id: usize, error: StepError) {
    with_top(|r| {
        if let Some(step) = r.steps.get_mut(id) {
            step.error = Some(error);
        }
    });
}

/// Gives step `id` the error of `fail`, not reported (a block that left goals while not
/// recovering: the failure travels up instead).
pub fn report_unreported(id: usize, fail: &super::walker::Fail) {
    with_top(|r| {
        if let Some(step) = r.steps.get_mut(id) {
            step.error = Some(StepError {
                kind: fail.kind.clone(),
                message: fail.message.clone(),
                reported: false,
                at: fail.at.clone(),
            });
        }
    });
}

impl Recorder {
    /// A block that starts again at the same place under the same parent replaces the earlier
    /// attempt: the earlier block and every step under it are dropped and their runs uncounted.
    fn drop_earlier_attempt(&mut self, parent: Option<usize>, span: &Span) {
        let earlier = self.steps.iter().position(|s| {
            s.kind == StepKind::Block
                && s.parent == parent
                && s.span.start == span.start
                && s.span.end == span.end
                && !self.removed[s.id]
        });
        let Some(root) = earlier else {
            return;
        };
        let mut doomed = vec![root];
        let mut i = 0;
        while i < doomed.len() {
            let current = doomed[i];
            for s in &self.steps {
                if s.parent == Some(current) && !self.removed[s.id] {
                    doomed.push(s.id);
                }
            }
            i += 1;
        }
        for id in doomed {
            self.removed[id] = true;
            let step = &self.steps[id];
            if let (StepKind::Tactic | StepKind::Block, Some(path)) = (&step.kind, &step.path) {
                let key = (step.kind == StepKind::Block, path.clone());
                if let Some(counter) = self.runs.get_mut(&key) {
                    *counter = counter.saturating_sub(1);
                }
            }
        }
    }
}
