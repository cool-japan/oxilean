//! **The engine on the corpus** (phase 3b, gate G-h; timing G-j): the mode-G driver hands every
//! command's snapshot to [`EngineFrontend`] (the real parser: the entries the instrument filed
//! carry the engine's functions, [`super::builder`]) and the result is compared with gold.
//!
//! The pass is the context gates' pass ([`super::gates::measure_with`]) with this run hooked in
//! after the comparison of step 7, so every W8 gate (removal fork, derived start, snapshot
//! against gold, records, activations, open … in) is measured in the same pass and must still
//! hold.
//!
//! Per command the outcome is one of
//!
//! * `identical`: gold's tree and gold's parse messages (as the context gates compare them);
//! * `different`: the tree differs; the kind of difference is also counted:
//!   `error where Lean has none` (ours reports a parse message, gold none), `no error where Lean
//!   has one`, `tree` (both or neither report one);
//! * `message mismatch`: gold's tree, other parse messages;
//! * `not implemented: <name>`: the run reached a gap ([`oxilean_syntax::parser::EngineGap`]),
//!   by its name.
//!
//! and separately whether the position after the command (ours) is where gold's next command
//! starts (`end`); for a different tree, the first position of the canonical texts where they
//! differ and the innermost node kind of gold's text open there. The module header of every file
//! is its own row (`parseHeader` against gold's header tree and header messages).
//!
//! Timing (G-j; since phase 3d the gate E-s): wall-clock microseconds on the pass's one thread,
//! in parts: the setup (dumps loaded, base compiler and frontend built, once per pass), per file
//! the header (the driver's state for the file and the engine's `parseHeader`), per command the
//! preparation of the snapshot (the driver's `prepare` on the real state), the parse (the
//! engine's `parseCommand`) and the effects (the driver's `finish_from`, which advances the state
//! past the command). The mean is the sum of every part over the commands (setup and headers
//! amortized); a command's own time is its preparation, parse and effects. The removal fork's
//! preparation (instrument work, the gates' step 5) is timed and reported apart, outside the
//! total. The 20 slowest commands by their own time, with the split, and the slowest header are
//! written to the notes and to `<name>-engine-slowest.tsv`; the deepest category nesting.
//!
//! **The gate** (W9 instrument 2, K1; [`EngineRun::report`]): the number of commands, no
//! `different`, no `message mismatch`, no `not implemented` without a gap, no difference of any
//! kind, no end position different, every header identical are expectations
//! ([`checks`]); since phase 3d also no command at a gap outside phase 3e ([`Phase3e`], read
//! from the dump's `opaque.tsv`, its size an expectation),
//! a mean of at most 1,500 microseconds per command and no command over 2 seconds (the plan's
//! thresholds). The identical commands, the commands of every gap by its name, the commands
//! whose end is gold's, the deepest nesting and the commands of every depth decade are pinned
//! ([`pinned`]); an outcome name or a depth decade outside the pinned lists is a moved pin. The
//! timing parts are reported.
//!
//! **Positions** (the W9 gatekeeper's GK-8): the outcome `identical` compares printed trees,
//! which carry no positions; every identical command also has its leaves' source
//! information read back against the source and gold's range ([`super::positions`]: text,
//! empty leading at `pos`, trailing from `endPos`, contiguous leaves, the last trailing at the
//! parse's end, gold's `range`), an expectation of 0 commands breaking a rule, and the number
//! of commands checked pinned. The planted fault `LeadingSpanOverToken` (the leading substring of
//! every token over the token; no parser reads it) is caught by it alone
//! (`fault_leading_span_over_token`).
//!
//! **This gate is valid only together with its planted-fault passes** (GK-13, from verifier 3's
//! X_SELF_COMPARE): a comparison that reads the same value twice passes; the faults over the
//! gold dump (`tests/gold_context.rs`, each with the exact list of expectations it breaks) show
//! that the comparison reads the engine's result and gold's separately.
//!
//! **Timing** (GK-13): the two timing expectations hold for the pass with Lean's two caches
//! on, as the crate ships (`context_engine` and every planted fault). The three cache-switch
//! passes (`NoParserCache`, `NoTokenCache`, `NoCaches`) write their times as notes without
//! expecting them: amended by the orchestrator at the merge of the two W9 tracks
//! (2026-12-06), because with a cache off the engine repeats parses neither Lean nor the crate
//! repeats, and one command measured 1.98 s with both caches off, 16 ms under the limit, so the
//! expectation would decide by the load of the machine.

use super::context::{after_whitespace, classify, Outcome};
use super::positions;
use super::reader::Oracle;
use super::table::{Gate, Table};
use oxilean_syntax::api::{CommandOutput, CommandParser, ModuleParserState};
use oxilean_syntax::canon::print;
use oxilean_syntax::engine::EngineFrontend;
use oxilean_syntax::parser::{InputContext, ParserModuleContext};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The comparable part of every row of a baseline run, by (file, command index).
type BaselineRows = BTreeMap<(String, usize), String>;

/// The number of slowest commands kept.
const SLOWEST: usize = 20;

/// The names of the engine's expectations (a planted engine fault names those it breaks).
pub mod checks {
    /// Commands parsed by the engine (every command of the dump).
    pub const COMMANDS: &str = "engine: commands";
    /// Commands whose tree differs from gold's.
    pub const DIFFERENT: &str = "engine outcome: different";
    /// Commands with gold's tree and other parse messages.
    pub const MESSAGE_MISMATCH: &str = "engine outcome: message mismatch";
    /// Commands answered with nothing and no gap.
    pub const STAND_IN: &str = "engine outcome: not implemented without a gap";
    /// Different commands where the engine reports a parse message and Lean none.
    pub const ERROR_WHERE_NONE: &str = "engine difference: error where Lean has none";
    /// Different commands where Lean reports a parse message and the engine none.
    pub const NO_ERROR_WHERE_ONE: &str = "engine difference: no error where Lean has one";
    /// Different commands, both or neither reporting a parse message.
    pub const TREE: &str = "engine difference: tree";
    /// Commands (without a gap) whose end is not where gold's next command starts.
    pub const END_DIFFERENT: &str = "engine end position: different";
    /// Module headers identical to gold's.
    pub const HEADERS_IDENTICAL: &str = "engine headers: identical";
    /// Module headers that differ.
    pub const HEADERS_DIFFERENT: &str = "engine headers: different";
    /// Module headers that reached a gap.
    pub const HEADERS_GAP: &str = "engine headers: not implemented";
    /// Phase 3c (G-n): commands whose row (outcome, kind of difference, end, first difference
    /// and gold's kind there) differs from the row of the same command in the run with both
    /// caches on (`context-engine-engine-commands.tsv` of the same output directory).
    pub const BASELINE_DIFFERENT: &str = "engine rows different from the run with caches on";
    /// Phase 3c (G-n): commands of the run that the run with caches on does not have.
    pub const BASELINE_MISSING: &str = "engine rows missing from the run with caches on";
    /// Phase 3d (E-r): commands (and headers) at a gap that is not one of phase 3e
    /// ([`super::Phase3e`]).
    pub const GAP_OUTSIDE_3E: &str = "engine outcome: not implemented outside the gaps of phase 3e";
    /// Phase 3d (E-r): the size of the class of gaps of phase 3e ([`super::PHASE_3E_NAMES`]).
    pub const PHASE_3E_CLASS: &str =
        "engine: gap names of phase 3e (opaque.tsv without the 3 switches of phase 3b, and 2 primitives)";
    /// Phase 3d (E-r): the switches implemented in phase 3b that `opaque.tsv` lists (all 3).
    pub const OPAQUE_3B_LISTED: &str =
        "engine: hand-written parsers implemented in phase 3b listed in opaque.tsv";
    /// Phase 3d (E-s): 1 when the mean per command (setup, headers, preparation, parse, effects;
    /// microseconds) is above 1,500, else 0.
    pub const TIMING_MEAN: &str =
        "engine timing: mean per command above 1,500 microseconds (setup, headers, preparation, parse, effects)";
    /// Phase 3d (E-s): commands whose own time (preparation, parse, effects) is above 2 seconds.
    pub const TIMING_OVER_2S: &str =
        "engine timing: commands over 2 seconds (preparation, parse, effects)";
    /// The W9 gatekeeper's fix GK-8: identical commands whose leaves break a rule of
    /// [`super::super::positions`] (text, leading, trailing, contiguity, gold's range).
    pub const POSITIONS: &str =
        "engine positions: commands whose leaf positions break a rule (text, leading, trailing, contiguous, range; GK-8)";
}

/// Phase 3d (E-s): the plan's thresholds of the timing gate, microseconds.
pub mod thresholds {
    /// The mean per command.
    pub const MEAN_MICROS: u64 = 1_500;
    /// A command's own time.
    pub const COMMAND_MICROS: u64 = 2_000_000;
}

/// Phase 3d (E-r): the primitives of the engine table that stay not implemented until phase 3e
/// (written here from the plan, not read from the engine's table, which is under test).
pub const PRIMITIVES_3E: [&str; 2] = [
    "Lean.Parser.Command.versoCommentBody",
    "Lean.Parser.interpolatedStrNoAntiquot",
];

/// Phase 3d (E-r): the hand-written parsers of the dump's `opaque.tsv` the engine implements
/// since phase 3b (the Verso switches; written here, not read from the engine's table).
pub const OPAQUE_IMPLEMENTED_3B: [&str; 3] = [
    "Lean.Doc.Parser.ifVerso",
    "Lean.Doc.Parser.ifVersoModuleDocs",
    "Lean.Doc.Parser.withoutVersoSyntax",
];

/// Phase 3d (E-r): the size of the class of gaps of phase 3e ([`Phase3e`]): the 77 hand-written
/// parsers of the grammar dump's `opaque.tsv` (69 of the toolchain, 8 of Mathlib's layer) less
/// the 3 of [`OPAQUE_IMPLEMENTED_3B`], and the 2 of [`PRIMITIVES_3E`] (written before the first
/// run of the gate from the dump `grammar-v2`; an expectation of the gate, so the class cannot
/// grow unnoticed).
pub const PHASE_3E_NAMES: u64 = 76;

/// Phase 3d (E-r): the gaps phase 3e owns. The hand-written parsers of the grammar dump's
/// `opaque.tsv` (Lean's list, written by the dump tool from the records; corpus side, under
/// `OXILEAN_GRAMMAR_ROOT`, not a table of the crate, which is under test) other than
/// [`OPAQUE_IMPLEMENTED_3B`], and [`PRIMITIVES_3E`]. Every other gap name (another primitive,
/// the depth limit) is outside. The size of the class ([`PHASE_3E_NAMES`]) and the presence of
/// the three implemented switches in the list are expectations of the gate
/// ([`checks::PHASE_3E_CLASS`], [`checks::OPAQUE_3B_LISTED`]).
pub struct Phase3e {
    names: BTreeSet<String>,
    /// Of [`OPAQUE_IMPLEMENTED_3B`], the names `opaque.tsv` lists.
    implemented_listed: u64,
}

impl Phase3e {
    /// The class from `<grammar root>/opaque.tsv` (first column `name`); panics when the list is
    /// missing or has another first column (the engine pass needs the dump).
    pub fn read(grammar_root: &Path) -> Phase3e {
        let path = grammar_root.join("opaque.tsv");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e} (the gaps of phase 3e)", path.display()));
        let mut lines = text.lines();
        let header = lines.next().unwrap_or_default();
        assert!(
            header.split('\t').next() == Some("name"),
            "{}: first column `name` expected, found {header:?}",
            path.display()
        );
        let opaque: BTreeSet<String> = lines
            .filter_map(|line| line.split('\t').next())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        let implemented_listed = OPAQUE_IMPLEMENTED_3B
            .iter()
            .filter(|name| opaque.contains(**name))
            .count() as u64;
        let mut names: BTreeSet<String> = opaque
            .into_iter()
            .filter(|name| !OPAQUE_IMPLEMENTED_3B.contains(&name.as_str()))
            .collect();
        names.extend(PRIMITIVES_3E.iter().map(|name| (*name).to_owned()));
        Phase3e {
            names,
            implemented_listed,
        }
    }

    /// Whether the gap `name` belongs to phase 3e.
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// The size of the class.
    pub fn size(&self) -> u64 {
        self.names.len() as u64
    }
}

/// The expected and pinned numbers of the engine pass over the gold dump (phase 3d's first run,
/// 2026-12-04, `w9-3d-work/out1/w8d-context/context-engine.summary.json`; moved from phase 3c's
/// run by `parserOfStack`: the 210 commands with a dynamic quotation that stopped at it now parse
/// the quoted body, 144 of them identical to gold and 66 reaching a gap of phase 3e:
/// `interpolatedStrNoAntiquot` +59, one each of `rawSymbol`, `dlmfIdNoAntiquot`,
/// `oeisIdNoAntiquot`, `stacksTagNoAntiquot`, `wikidataIdNoAntiquot` and the two new names
/// `lmfdbIdNoAntiquot`, `pibaseIdNoAntiquot`; every other command's row is the row of phase 3c.
/// Phase 3c's run had moved the merged W9a run's numbers by the category antiquotation: 4,151
/// commands, 3,924 of them identical, `interpolatedStrNoAntiquot` +190, `parserOfStack` +30,
/// `scriptParser` +5, `jsxText` +2).
pub mod pinned {
    /// Commands of the dump.
    pub const COMMANDS: u64 = 443_238;
    /// Module headers of the dump.
    pub const HEADERS: u64 = 9_308;
    /// Commands identical to gold.
    pub const IDENTICAL: u64 = 417_599;
    /// Commands whose end is gold's next start (every command without a gap).
    pub const END_EQUAL: u64 = 417_599;
    /// Commands that reach a gap, by the gap's name (`not implemented: <name>`).
    pub const GAPS: [(&str, u64); 13] = [
        ("Lean.Html.Syntax.rawSymbol", 39),
        ("Lean.Parser.Command.versoCommentBody", 23_494),
        ("Lean.Parser.interpolatedStrNoAntiquot", 1_132),
        // Implemented in phase 3c (`engine::quotation`); pinned at 0 so that it stays implemented.
        ("Lean.Parser.mkCategoryAntiquotParser", 0),
        // Implemented in phase 3d (`engine::stack_parser`); pinned at 0 so that it stays
        // implemented.
        ("Lean.Parser.parserOfStack", 0),
        ("Mathlib.CrossRef.dlmfIdNoAntiquot", 22),
        ("Mathlib.CrossRef.lmfdbIdNoAntiquot", 1),
        ("Mathlib.CrossRef.oeisIdNoAntiquot", 44),
        ("Mathlib.CrossRef.pibaseIdNoAntiquot", 1),
        ("Mathlib.CrossRef.stacksTagNoAntiquot", 537),
        ("Mathlib.CrossRef.wikidataIdNoAntiquot", 154),
        ("Mathlib.Tactic.Superscript.scriptParser", 213),
        ("ProofWidgets.Jsx.jsxText", 2),
    ];
    /// The deepest category nesting of a command.
    pub const DEEPEST: u64 = 37;
    /// Commands by deepest nesting, by decade (`0` = 0..9). Phase 3d: the 210 commands with a
    /// dynamic quotation now descend into the quoted body (3c: 414,465 / 28,548 / 217 / 8).
    pub const DEPTH_DECADES: [(usize, u64); 4] = [(0, 414_406), (10, 28_593), (20, 228), (30, 11)];
    /// Phase 3c (G-n): commands by deepest nesting with the **parser cache off** (the switches
    /// `NoParserCache` and `NoCaches`; measured in their first run, 2026-12-02, then pinned). A
    /// hit of the parser cache does not descend into the category it answers for, a re-parse
    /// does: 846 commands nest one or two levels deeper (none shallower, the deepest stays 37),
    /// 111 of them cross a decade. The depth measures the engine's recursion, not the result:
    /// every row stays equal to the run with the caches on. Phase 3d (measured 2026-12-04 with
    /// the first run's table as the baseline, every row equal): the dynamic quotations' bodies
    /// (3c: 414,354 / 28,659 / 217 / 8).
    pub const DEPTH_DECADES_PARSER_CACHE_OFF: [(usize, u64); 4] =
        [(0, 414_293), (10, 28_704), (20, 230), (30, 11)];
    /// GK-8: identical commands that report a parse message (the rules `contiguous`,
    /// `last trailing` and `range` skip them). Mathlib compiles, so the dump has no command with
    /// a parse message outside the gaps (counted on the identical commands of the run before the
    /// pin, w9c-fixes, 2026-12-06: 0 of 417,599).
    pub const POSITIONS_WITH_MESSAGES: u64 = 0;
    /// GK-8: commands by exception class of the position rules (first run of the rules, w9c-fixes,
    /// 2026-12-06: `Mathlib/Tactic/Have.lean` #11-#13 and `Mathlib/Tactic/Replace.lean` #8, the
    /// token before `$n:optBinderIdent` in a quotation).
    pub const POSITION_EXCEPTIONS: [(&str, u64); 1] =
        [(super::positions::exceptions::TRAILING_TAKEN, 4)];
}

/// The engine's part of a corpus pass.
pub struct EngineRun {
    frontend: EngineFrontend,
    rows: Table,
    headers: Table,
    /// GK-8: the first violation of every rule a command breaks (`<name>-engine-positions.tsv`).
    positions: Table,
    /// GK-8: commands with a violation of a position rule.
    pub positions_commands: u64,
    /// GK-8: commands by the rule they break.
    pub positions_by_rule: BTreeMap<String, u64>,
    /// GK-8: commands whose positions were checked (every identical command).
    pub positions_checked: u64,
    /// GK-8: commands with a parse message, for which the rules `contiguous`, `last trailing`
    /// and `range` are not checked (an exception class of [`positions`], counted and pinned).
    pub positions_with_messages: u64,
    /// GK-8: commands by the exception class of [`positions::exceptions`] they fall under.
    pub positions_excepted: BTreeMap<String, u64>,
    /// Commands parsed.
    pub commands: u64,
    /// Outcomes by name (`not implemented: <gap>` by gap).
    pub outcomes: BTreeMap<String, u64>,
    /// Kinds of difference of the `different` outcomes.
    pub difference_kinds: BTreeMap<String, u64>,
    /// Innermost gold node kind at the first difference, for the `different` outcomes.
    pub difference_at_kind: BTreeMap<String, u64>,
    /// Commands whose end position is gold's next start / is not (gap commands excluded).
    pub end_equal: u64,
    /// See [`EngineRun::end_equal`].
    pub end_different: u64,
    /// Headers: identical / different (tree or messages).
    pub headers_identical: u64,
    /// See [`EngineRun::headers_identical`].
    pub headers_different: u64,
    /// Headers with a gap.
    pub headers_gap: u64,
    /// Microseconds of the parses.
    pub parse_micros: u64,
    /// Microseconds of the preparations (the driver's `prepare` on the real state), given by
    /// the pass ([`EngineRun::command`]).
    pub prepare_micros: u64,
    /// Phase 3d: microseconds of the effects (the driver's `finish_from`), given by the pass
    /// ([`EngineRun::finish_command`]).
    pub effects_micros: u64,
    /// Phase 3d: microseconds of the headers (the driver's state of the file, given by the pass,
    /// and the engine's `parseHeader`).
    pub header_micros: u64,
    /// Phase 3d: the slowest header: microseconds, file.
    pub slowest_header: (u64, String),
    /// Phase 3d: microseconds of the removal fork's preparations (reported apart, not in the
    /// total).
    pub fork_micros: u64,
    /// Phase 3d: microseconds of the pass's setup, given by the pass
    /// ([`EngineRun::set_setup_micros`]).
    pub setup_micros: u64,
    /// Phase 3d: commands whose own time is above [`thresholds::COMMAND_MICROS`].
    pub over_2s: u64,
    /// The slowest commands by their own time: (own, preparation, parse, effects) microseconds,
    /// file, command.
    pub slowest: Vec<(Timing, String, usize)>,
    /// The row of the command parsed last, until its effects are timed: cells, preparation and
    /// parse microseconds.
    pending: Option<(Vec<String>, u64, u64)>,
    /// Phase 3d: headers at a gap outside phase 3e.
    pub headers_gap_outside_3e: u64,
    /// Phase 3d: the gaps of phase 3e.
    phase_3e: Phase3e,
    /// The output directory and the name of the run (for `<name>-engine-slowest.tsv`).
    dir: PathBuf,
    name: String,
    /// Deepest category nesting of a command, and how many commands reached each depth decade.
    pub deepest: usize,
    /// Commands by deepest nesting, in buckets of 10.
    pub depth_buckets: BTreeMap<usize, u64>,
    /// Phase 3c (G-n): the comparable part of every row of the run with caches on, by (file,
    /// command), when this run is compared with it ([`EngineRun::with_baseline`]).
    baseline: Option<(BaselineRows, Table)>,
    /// Whether the two timing expectations ([`checks::TIMING_MEAN`], [`checks::TIMING_OVER_2S`])
    /// are expectations of this run; false after [`EngineRun::without_timing_expectations`].
    timing_expected: bool,
    /// Rows that differ from the baseline.
    pub baseline_different: u64,
    /// Rows the baseline does not have.
    pub baseline_missing: u64,
    /// The pins of the depth decades of this run ([`pinned::DEPTH_DECADES`] unless a run sets
    /// its own, [`EngineRun::with_depth_pins`]).
    depth_pins: &'static [(usize, u64)],
}

/// Phase 3d: the time of one command, microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timing {
    /// Preparation, parse and effects.
    pub own: u64,
    /// The driver's `prepare`.
    pub prepare: u64,
    /// The engine's `parseCommand`.
    pub parse: u64,
    /// The driver's `finish_from`.
    pub effects: u64,
}

/// The columns of a commands row compared with the baseline (outcome, kind, end, first
/// difference, gold's kind there; not the depth and the time).
fn comparable(cells: &[String]) -> String {
    cells.get(2..7).map(|c| c.join("\t")).unwrap_or_default()
}

/// Where two canonical texts first differ (a byte offset of `gold`), and the innermost node
/// kind of `gold` open at that offset.
pub fn first_difference(ours: &str, gold: &str) -> (usize, String) {
    let at = ours
        .bytes()
        .zip(gold.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| ours.len().min(gold.len()));
    let mut open: Vec<&str> = Vec::new();
    let bytes = gold.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < at.min(bytes.len()) {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_string = false;
            }
        } else if c == b'"' {
            in_string = true;
        } else if c == b'(' {
            let rest = &gold[i + 1..];
            let end = rest.find([' ', ')']).unwrap_or(rest.len());
            open.push(&rest[..end]);
        } else if c == b')' {
            open.pop();
        }
        i += 1;
    }
    (at, open.last().copied().unwrap_or("<top>").to_owned())
}

impl EngineRun {
    /// A run writing its tables to `dir` (`<name>-engine-commands.tsv`,
    /// `<name>-engine-headers.tsv`); the gaps of phase 3e are read from the grammar dump at
    /// `grammar_root` ([`Phase3e::read`]).
    pub fn new(frontend: EngineFrontend, dir: &Path, name: &str, grammar_root: &Path) -> EngineRun {
        EngineRun {
            frontend,
            rows: Table::create(
                dir,
                &format!("{name}-engine-commands"),
                &[
                    "file",
                    "i",
                    "outcome",
                    "kind",
                    "end",
                    "first_diff",
                    "at_kind",
                    "deepest",
                    "us",
                    "prepare_us",
                    "effects_us",
                    "own_us",
                ],
            ),
            headers: Table::create(
                dir,
                &format!("{name}-engine-headers"),
                &["file", "outcome", "first_diff", "at_kind"],
            ),
            positions: Table::create(
                dir,
                &format!("{name}-engine-positions"),
                &["file", "i", "rule", "first violation"],
            ),
            positions_commands: 0,
            positions_by_rule: BTreeMap::new(),
            positions_checked: 0,
            positions_excepted: BTreeMap::new(),
            positions_with_messages: 0,
            commands: 0,
            outcomes: BTreeMap::new(),
            difference_kinds: BTreeMap::new(),
            difference_at_kind: BTreeMap::new(),
            end_equal: 0,
            end_different: 0,
            headers_identical: 0,
            headers_different: 0,
            headers_gap: 0,
            parse_micros: 0,
            prepare_micros: 0,
            effects_micros: 0,
            header_micros: 0,
            slowest_header: (0, String::new()),
            fork_micros: 0,
            setup_micros: 0,
            over_2s: 0,
            slowest: Vec::new(),
            pending: None,
            headers_gap_outside_3e: 0,
            phase_3e: Phase3e::read(grammar_root),
            dir: dir.to_path_buf(),
            name: name.to_owned(),
            deepest: 0,
            depth_buckets: BTreeMap::new(),
            baseline: None,
            timing_expected: true,
            baseline_different: 0,
            baseline_missing: 0,
            depth_pins: &pinned::DEPTH_DECADES,
        }
    }

    /// Phase 3c (G-n): the depth decades of this run are pinned to `pins` instead of
    /// [`pinned::DEPTH_DECADES`] (a run whose recursion differs by construction, the parser cache
    /// switched off: [`pinned::DEPTH_DECADES_PARSER_CACHE_OFF`]).
    pub fn with_depth_pins(mut self, pins: &'static [(usize, u64)]) -> EngineRun {
        self.depth_pins = pins;
        self
    }

    /// The timing gate of phase 3d (E-s) is not an expectation of this run: the times are still
    /// measured and written as notes. For the passes with a cache switched off, a configuration
    /// Lean does not have and the crate does not ship (see `engine_pass` of
    /// `tests/gold_context.rs`).
    pub fn without_timing_expectations(mut self) -> EngineRun {
        self.timing_expected = false;
        self
    }

    /// Phase 3c (G-n): compares every command's row with the row of the same command in
    /// `baseline` (a commands table of an earlier run, normally the run with caches on); the rows
    /// that differ are written to `<dir>/<name>-engine-vs-baseline.tsv`.
    pub fn with_baseline(mut self, dir: &Path, name: &str, baseline: &Path) -> EngineRun {
        let text = std::fs::read_to_string(baseline)
            .unwrap_or_else(|e| panic!("{}: {e} (run context_engine first)", baseline.display()));
        let rows: BaselineRows = text
            .lines()
            .skip(1)
            .filter_map(|line| {
                let cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
                let i = cells.get(1)?.parse().ok()?;
                Some(((cells.first()?.clone(), i), comparable(&cells)))
            })
            .collect();
        let table = Table::create(
            dir,
            &format!("{name}-engine-vs-baseline"),
            &["file", "i", "this run", "baseline"],
        );
        self.baseline = Some((rows, table));
        self
    }

    /// Phase 3d: the microseconds of the pass's setup (amortized over the commands in the mean).
    pub fn set_setup_micros(&mut self, micros: u64) {
        self.setup_micros = micros;
    }

    /// Phase 3d: the microseconds of one removal fork's preparation (reported apart).
    pub fn fork(&mut self, micros: u64) {
        self.fork_micros += micros;
    }

    /// The module header of a file against gold's header tree and header messages;
    /// `driver_micros` is the time of the driver's state for the file (phase 3d), added to the
    /// time of the parse.
    pub fn header(
        &mut self,
        key: &str,
        input: &InputContext,
        gold_tree: &str,
        gold_msgs: &[&str],
        driver_micros: u64,
    ) {
        let started = Instant::now();
        let out = self.frontend.parse_header(input);
        let micros = driver_micros
            .saturating_add(u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX));
        self.header_micros = self.header_micros.saturating_add(micros);
        if micros > self.slowest_header.0 {
            self.slowest_header = (micros, key.to_owned());
        }
        let (outcome, diff, at_kind) = if let Some(gap) = &out.gap {
            self.headers_gap += 1;
            if !self.phase_3e.contains(&gap.name()) {
                self.headers_gap_outside_3e += 1;
            }
            (
                format!("not implemented: {}", gap.name()),
                String::new(),
                String::new(),
            )
        } else {
            let ours = print(&out.syntax);
            let msgs: Vec<&str> = out.messages.iter().map(|m| m.data.as_str()).collect();
            if ours == gold_tree && msgs == gold_msgs {
                self.headers_identical += 1;
                ("identical".to_owned(), String::new(), String::new())
            } else {
                self.headers_different += 1;
                let (at, kind) = first_difference(&ours, gold_tree);
                ("different".to_owned(), at.to_string(), kind)
            }
        };
        self.headers.row(&[key.to_owned(), outcome, diff, at_kind]);
    }

    /// One command: parsed from the snapshot the driver prepared (in `prepare_micros`), compared
    /// with gold. The end is compared with gold's `range[1]` after the whitespace that follows
    /// it. The row is written by [`EngineRun::finish_command`], with the time of the effects.
    #[allow(clippy::too_many_arguments)]
    pub fn command(
        &mut self,
        key: &str,
        k: usize,
        input: &InputContext,
        context: &ParserModuleContext,
        state: &ModuleParserState,
        oracle: &Oracle,
        prepare_micros: u64,
    ) -> CommandOutput {
        self.flush_pending();
        let gold_parse_error = oracle.has_parse_error();
        let started = Instant::now();
        let out = self.frontend.parse_command(input, context, state);
        let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.parse_micros += micros;
        self.prepare_micros += prepare_micros;
        self.commands += 1;
        self.deepest = self.deepest.max(out.deepest);
        *self.depth_buckets.entry(out.deepest / 10 * 10).or_default() += 1;
        let outcome = classify(&out, state, oracle);
        let (name, kind, end, diff, at_kind) = match (&out.gap, outcome) {
            (Some(gap), _) => (
                format!("not implemented: {}", gap.name()),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
            (None, outcome) => {
                let expected_end = after_whitespace(input, oracle.range[1]);
                let end_ok = out.state.pos.byte_idx() == expected_end;
                if end_ok {
                    self.end_equal += 1;
                } else {
                    self.end_different += 1;
                }
                let end = if end_ok { "equal" } else { "DIFFERENT" }.to_owned();
                // GK-8: the positions of every identical command (the gatekeeper's done_when: a
                // command whose tree differs is already a failure of the gate).
                if outcome.name() == "identical" {
                    self.check_positions(key, k, input, oracle, &out);
                }
                if outcome == Outcome::Different {
                    let ours_error = !out.messages.is_empty();
                    let kind = match (ours_error, gold_parse_error) {
                        (true, false) => "error where Lean has none",
                        (false, true) => "no error where Lean has one",
                        _ => "tree",
                    };
                    *self.difference_kinds.entry(kind.to_owned()).or_default() += 1;
                    let (at, at_kind) = first_difference(&print(&out.syntax), &oracle.tree);
                    *self.difference_at_kind.entry(at_kind.clone()).or_default() += 1;
                    (
                        outcome.name().to_owned(),
                        kind.to_owned(),
                        end,
                        at.to_string(),
                        at_kind,
                    )
                } else {
                    (
                        outcome.name().to_owned(),
                        String::new(),
                        end,
                        String::new(),
                        String::new(),
                    )
                }
            }
        };
        *self.outcomes.entry(name.clone()).or_default() += 1;
        let cells = vec![
            key.to_owned(),
            k.to_string(),
            name,
            kind,
            end,
            diff,
            at_kind,
            out.deepest.to_string(),
            micros.to_string(),
        ];
        if let Some((rows, table)) = &mut self.baseline {
            let ours = comparable(&cells);
            match rows.get(&(key.to_owned(), k)) {
                Some(theirs) if *theirs == ours => {}
                Some(theirs) => {
                    self.baseline_different += 1;
                    table.row(&[key.to_owned(), k.to_string(), ours, theirs.clone()]);
                }
                None => {
                    self.baseline_missing += 1;
                    table.row(&[key.to_owned(), k.to_string(), ours, String::new()]);
                }
            }
        }
        self.pending = Some((cells, prepare_micros, micros));
        out
    }

    /// GK-8: the rules of [`positions`] on the tree of an identical command.
    fn check_positions(
        &mut self,
        key: &str,
        k: usize,
        input: &InputContext,
        oracle: &Oracle,
        out: &CommandOutput,
    ) {
        self.positions_checked += 1;
        if !out.messages.is_empty() {
            self.positions_with_messages += 1;
        }
        let skip = |pos: usize| after_whitespace(input, pos);
        let (found, excepted) = positions::violations(
            &out.syntax,
            input.input_string(),
            oracle.range,
            out.state.pos.byte_idx(),
            !out.messages.is_empty(),
            &skip,
        );
        for (class, what) in excepted {
            *self.positions_excepted.entry(class.to_owned()).or_default() += 1;
            self.positions.row(&[
                key.to_owned(),
                k.to_string(),
                format!("exception: {class}"),
                what,
            ]);
        }
        if found.is_empty() {
            return;
        }
        self.positions_commands += 1;
        for (rule, what) in found {
            *self.positions_by_rule.entry(rule.to_owned()).or_default() += 1;
            self.positions
                .row(&[key.to_owned(), k.to_string(), rule.to_owned(), what]);
        }
    }

    /// Phase 3d: the effects of the command parsed last took `effects_micros`; its own time is
    /// counted (slowest, over 2 seconds) and its row written.
    pub fn finish_command(&mut self, effects_micros: u64) {
        let Some((mut cells, prepare, parse)) = self.pending.take() else {
            return;
        };
        self.effects_micros += effects_micros;
        let own = prepare.saturating_add(parse).saturating_add(effects_micros);
        if own > thresholds::COMMAND_MICROS {
            self.over_2s += 1;
        }
        let timing = Timing {
            own,
            prepare,
            parse,
            effects: effects_micros,
        };
        let key = cells.first().cloned().unwrap_or_default();
        let k = cells.get(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        self.slowest.push((timing, key, k));
        if self.slowest.len() > 4 * SLOWEST {
            self.slowest.sort_by_key(|b| std::cmp::Reverse(b.0));
            self.slowest.truncate(SLOWEST);
        }
        cells.push(prepare.to_string());
        cells.push(effects_micros.to_string());
        cells.push(own.to_string());
        self.rows.row(&cells);
    }

    /// A row whose effects were never timed is written with effects 0 (the pass calls
    /// [`EngineRun::finish_command`] after every command; this keeps no row from being lost).
    fn flush_pending(&mut self) {
        if self.pending.is_some() {
            self.finish_command(0);
        }
    }

    /// Phase 3d: the mean per command of every part together (setup and headers amortized).
    pub fn mean_micros(&self) -> u64 {
        let total = self
            .setup_micros
            .saturating_add(self.header_micros)
            .saturating_add(self.prepare_micros)
            .saturating_add(self.parse_micros)
            .saturating_add(self.effects_micros);
        total.checked_div(self.commands).unwrap_or(0)
    }

    /// Writes the measurement to the gate: the expectations ([`checks`]) and the pins
    /// ([`pinned`]) of the module documentation, the timings as reported quantities; every count
    /// also as a note, with the slowest commands and the kinds of gold's node at the first
    /// difference.
    pub fn report(&mut self, gate: &mut Gate) {
        self.flush_pending();
        self.check(gate);
        self.notes(gate);
    }

    /// The expectations and the pins.
    fn check(&self, gate: &mut Gate) {
        let outcome = |name: &str| self.outcomes.get(name).copied().unwrap_or(0);
        let kind = |name: &str| self.difference_kinds.get(name).copied().unwrap_or(0);
        gate.expect(checks::COMMANDS, pinned::COMMANDS, self.commands);
        gate.expect(checks::DIFFERENT, 0, outcome("different"));
        gate.expect(checks::MESSAGE_MISMATCH, 0, outcome("message mismatch"));
        gate.expect(checks::STAND_IN, 0, outcome("not implemented"));
        gate.expect(
            checks::ERROR_WHERE_NONE,
            0,
            kind("error where Lean has none"),
        );
        gate.expect(
            checks::NO_ERROR_WHERE_ONE,
            0,
            kind("no error where Lean has one"),
        );
        gate.expect(checks::TREE, 0, kind("tree"));
        gate.expect(checks::END_DIFFERENT, 0, self.end_different);
        gate.expect(checks::POSITIONS, 0, self.positions_commands);
        gate.pin(
            "engine positions: commands checked (every identical command)",
            pinned::END_EQUAL,
            self.positions_checked,
        );
        gate.pin(
            "engine positions: commands with a parse message (contiguous, last trailing and range not checked)",
            pinned::POSITIONS_WITH_MESSAGES,
            self.positions_with_messages,
        );
        let mut classes: BTreeSet<String> = pinned::POSITION_EXCEPTIONS
            .iter()
            .map(|(c, _)| (*c).to_owned())
            .collect();
        classes.extend(self.positions_excepted.keys().cloned());
        for class in classes {
            let pin = pinned::POSITION_EXCEPTIONS
                .iter()
                .find(|(c, _)| *c == class)
                .map_or(0, |(_, n)| *n);
            gate.pin(
                &format!("engine positions: commands of the exception class {class}"),
                pin,
                self.positions_excepted.get(&class).copied().unwrap_or(0),
            );
        }
        gate.expect(
            checks::HEADERS_IDENTICAL,
            pinned::HEADERS,
            self.headers_identical,
        );
        gate.expect(checks::HEADERS_DIFFERENT, 0, self.headers_different);
        gate.expect(checks::HEADERS_GAP, 0, self.headers_gap);
        let outside_3e: u64 = self
            .outcomes
            .iter()
            .filter_map(|(o, n)| Some((o.strip_prefix("not implemented: ")?, n)))
            .filter(|(gap, _)| !self.phase_3e.contains(gap))
            .map(|(_, n)| *n)
            .sum();
        gate.expect(
            checks::GAP_OUTSIDE_3E,
            0,
            outside_3e + self.headers_gap_outside_3e,
        );
        gate.expect(checks::PHASE_3E_CLASS, PHASE_3E_NAMES, self.phase_3e.size());
        gate.expect(
            checks::OPAQUE_3B_LISTED,
            OPAQUE_IMPLEMENTED_3B.len() as u64,
            self.phase_3e.implemented_listed,
        );
        if self.timing_expected {
            gate.expect(
                checks::TIMING_MEAN,
                0,
                u64::from(self.mean_micros() > thresholds::MEAN_MICROS),
            );
            gate.expect(checks::TIMING_OVER_2S, 0, self.over_2s);
        } else {
            gate.note(format!(
                "engine timing: not an expectation of this pass (a cache is switched off): mean {} us/command, {} commands over 2 s",
                self.mean_micros(),
                self.over_2s
            ));
        }
        if self.baseline.is_some() {
            gate.expect(checks::BASELINE_DIFFERENT, 0, self.baseline_different);
            gate.expect(checks::BASELINE_MISSING, 0, self.baseline_missing);
        }
        gate.pin(
            "engine outcome: identical",
            pinned::IDENTICAL,
            outcome("identical"),
        );
        gate.pin(
            "engine end position: equal",
            pinned::END_EQUAL,
            self.end_equal,
        );
        // Every gap by its name: the pinned ones and any other the run reached.
        let expected_names = [
            "identical",
            "different",
            "message mismatch",
            "not implemented",
        ];
        let mut gaps: BTreeSet<String> =
            pinned::GAPS.iter().map(|(g, _)| (*g).to_owned()).collect();
        gaps.extend(
            self.outcomes
                .keys()
                .filter(|o| !expected_names.contains(&o.as_str()))
                .map(|o| o.strip_prefix("not implemented: ").unwrap_or(o).to_owned()),
        );
        for gap in &gaps {
            let pin = pinned::GAPS
                .iter()
                .find(|(g, _)| g == gap)
                .map_or(0, |(_, n)| *n);
            gate.pin(
                &format!("engine outcome: not implemented: {gap}"),
                pin,
                outcome(&format!("not implemented: {gap}")),
            );
        }
        gate.pin(
            "engine deepest nesting",
            pinned::DEEPEST,
            u64::try_from(self.deepest).unwrap_or(u64::MAX),
        );
        let mut decades: BTreeSet<usize> = self.depth_pins.iter().map(|(d, _)| *d).collect();
        decades.extend(self.depth_buckets.keys().copied());
        for decade in decades {
            let pin = self
                .depth_pins
                .iter()
                .find(|(d, _)| *d == decade)
                .map_or(0, |(_, n)| *n);
            gate.pin(
                &format!("engine commands of depth {decade}..{}", decade + 9),
                pin,
                self.depth_buckets.get(&decade).copied().unwrap_or(0),
            );
        }
        let per = |total: u64| total.checked_div(self.commands).unwrap_or(0);
        gate.report(
            "engine microseconds per command, all parts (the gate's mean)",
            self.mean_micros(),
        );
        gate.report(
            "engine microseconds per command, setup (amortized)",
            per(self.setup_micros),
        );
        gate.report(
            "engine microseconds per command, headers (amortized)",
            per(self.header_micros),
        );
        gate.report(
            "engine microseconds per command, preparation (driver)",
            per(self.prepare_micros),
        );
        gate.report(
            "engine microseconds per command, parse (engine)",
            per(self.parse_micros),
        );
        gate.report(
            "engine microseconds per command, effects (driver)",
            per(self.effects_micros),
        );
        gate.report(
            "engine microseconds per command, removal fork (instrument, not in the mean)",
            per(self.fork_micros),
        );
        gate.report("engine microseconds, setup", self.setup_micros);
        gate.report("engine microseconds, slowest header", self.slowest_header.0);
        gate.report(
            "engine microseconds, slowest command (own time)",
            self.slowest
                .iter()
                .map(|(t, _, _)| t.own)
                .max()
                .unwrap_or(0),
        );
    }

    /// Every count as a note (the summary's readable part).
    fn notes(&mut self, gate: &mut Gate) {
        self.slowest.sort_by_key(|b| std::cmp::Reverse(b.0));
        self.slowest.truncate(SLOWEST);
        gate.note(format!("engine: {} commands", self.commands));
        for (name, n) in &self.outcomes {
            gate.note(format!("engine outcome\t{name}\t{n}"));
        }
        for (name, n) in &self.difference_kinds {
            gate.note(format!("engine difference kind\t{name}\t{n}"));
        }
        let mut at: Vec<(&String, &u64)> = self.difference_at_kind.iter().collect();
        at.sort_by(|a, b| b.1.cmp(a.1));
        for (name, n) in at.iter().take(40) {
            gate.note(format!("engine first difference in\t{name}\t{n}"));
        }
        gate.note(format!(
            "engine end position: {} equal, {} different",
            self.end_equal, self.end_different
        ));
        gate.note(format!(
            "engine positions (GK-8): {} commands checked, {} with a violation",
            self.positions_checked, self.positions_commands
        ));
        for (class, n) in &self.positions_excepted {
            gate.note(format!("engine positions: exception class\t{class}\t{n}"));
        }
        for (rule, n) in &self.positions_by_rule {
            gate.note(format!("engine positions: rule broken\t{rule}\t{n}"));
        }
        gate.note(format!(
            "engine headers: {} identical, {} different, {} not implemented",
            self.headers_identical, self.headers_different, self.headers_gap
        ));
        let per = |total: u64| total.checked_div(self.commands).unwrap_or(0);
        gate.note(format!(
            "engine timing: mean {} us/command = setup {} + headers {} + prepare {} + parse {} + effects {} (totals s: setup {}, headers {}, prepare {}, parse {}, effects {}); removal fork {} us/command apart; slowest header {} us ({}); commands over 2 s: {}",
            self.mean_micros(),
            per(self.setup_micros),
            per(self.header_micros),
            per(self.prepare_micros),
            per(self.parse_micros),
            per(self.effects_micros),
            self.setup_micros / 1_000_000,
            self.header_micros / 1_000_000,
            self.prepare_micros / 1_000_000,
            self.parse_micros / 1_000_000,
            self.effects_micros / 1_000_000,
            per(self.fork_micros),
            self.slowest_header.0,
            self.slowest_header.1,
            self.over_2s
        ));
        let mut slowest = Table::create(
            &self.dir,
            &format!("{}-engine-slowest", self.name),
            &[
                "file",
                "i",
                "own_us",
                "prepare_us",
                "parse_us",
                "effects_us",
            ],
        );
        for (t, key, k) in &self.slowest {
            gate.note(format!(
                "engine slowest\t{} us\t(prepare {}, parse {}, effects {})\t{key}\t{k}",
                t.own, t.prepare, t.parse, t.effects
            ));
            slowest.row(&[
                key.clone(),
                k.to_string(),
                t.own.to_string(),
                t.prepare.to_string(),
                t.parse.to_string(),
                t.effects.to_string(),
            ]);
        }
        gate.note(format!("engine deepest nesting: {}", self.deepest));
        for (bucket, n) in &self.depth_buckets {
            gate.note(format!("engine depth {bucket}..{}\t{n}", bucket + 9));
        }
        gate.note(format!(
            "engine max_depth of the run: {}",
            self.frontend.max_depth()
        ));
    }
}
