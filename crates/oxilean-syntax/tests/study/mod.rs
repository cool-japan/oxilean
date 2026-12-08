//! Loader of the fixtures of task 1.5: `tests/fixtures/study/`, the real-Lean tests of the engine
//! study with Lean's answers to them (Lean v4.37.0-rc1, toolchain only).
//!
//! # Layout
//!
//! ```text
//! tests/fixtures/study/
//!   MANIFEST.tsv               one row per test file: class, source, counts, which tool writes which
//!                              file (the header lines of the manifest give the regeneration commands)
//!   sets/tokens/<hash>.txt     token tables after the header (gold's `_tokensets/`)
//!   sets/kinds/<hash>.txt      "<category>:<kind>" sets after the header (gold's `_allkindsets/`)
//!   <id>/<id>.lean             the input: the bytes real Lean read, under the name it read them
//!   <id>/gold.jsonl            classes A, A', B, C: goldparse's records (format of the gold dump,
//!                              `OXILEAN_GOLD_ROOT/_FORMAT.txt`), `stats.seconds` removed
//!   <id>/grammar.jsonl         classes A, A', B, C: the per-file grammar dump of format 2 (what the file
//!                              itself registers; module `grammar`)
//!   <id>/messages.jsonl        classes B, C, D: `lean --json <id>.lean`, verbatim
//!   <id>/probes.jsonl          classes B, C: one record per message (and per frontdump doc line), see [`Probe`]
//!   g01_options/frontdump.*    the driver `frontdump.lean` and its output for `g01_options.lean`
//! ```
//!
//! # The state of a command
//!
//! The parser state a command was parsed with is the header's token table and kind set plus the
//! `*_add` and minus the `*_del` lists of every command up to and including it
//! ([`StateWalk`]). A probe (`#eval runCat …`, `#w7parse`, `#w7tok`) runs with the state of its
//! command (an `#eval` does not change the parser state) in Lean's probe context:
//! `Lean.Parser.runParserCategory env cat input "<input>"` (`Lean/Parser/Extension.lean`):
//! empty options, no namespace, no open declarations, the token table of the environment,
//! `whitespace` before the category parser, and after it the check that the whole input was
//! read (`expected end of input` otherwise). A failure is printed as `<input>:<line>:<column>`,
//! the column counted in code points ([`ProbeFail::byte`] is the same position in bytes).
//!
//! # What the tests check today, and what waits
//!
//! See `tests/study_fixtures.rs`.

#![allow(dead_code)]

use oxilean_syntax::grammar::{embedded, Grammar, GrammarLayer, LayerKind};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The fixture directory `tests/fixtures/study`.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/study")
}

/// Reads a file of the fixtures (panics with the path on failure).
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The class of a test file (review-modes F6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// Gold format; the states resolve against the toolchain grammar.
    A,
    /// Gold format; the states need the file's own grammar dump.
    APrime,
    /// Probes, with a full gold run for the states.
    B,
    /// Direct calls of Lean's parser functions (ported by hand).
    D,
    /// Gold format and probes like B, but the answers need Mathlib or a package (Qq): corpus
    /// side only (`OXILEAN_STUDY_MATHLIB_ROOT`, `tests/study_mathlib.rs`), the states resolve
    /// with Mathlib's layer of the grammar dump.
    C,
}

/// One row of `MANIFEST.tsv`.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub class: Class,
    pub group: String,
    pub source: String,
    pub bytes: usize,
    pub commands: usize,
    pub grammar_records: usize,
    pub messages: usize,
    pub parse_ok: usize,
    pub parse_fail: usize,
    pub token_probes: usize,
    pub doc_probes: usize,
    pub data_messages: usize,
    pub diagnostics: usize,
    pub regen: Vec<String>,
}

/// The columns of `MANIFEST.tsv`, in order.
pub const MANIFEST_COLUMNS: [&str; 15] = [
    "id",
    "class",
    "group",
    "source",
    "bytes",
    "commands",
    "grammar_records",
    "messages",
    "parse_ok",
    "parse_fail",
    "token_probes",
    "doc_probes",
    "data_messages",
    "diagnostics",
    "regen",
];

/// Reads `MANIFEST.tsv` of the repository's fixtures.
pub fn manifest() -> Vec<Row> {
    manifest_in(&root())
}

/// Reads `MANIFEST.tsv` of a fixture directory of this layout (lines starting with `#` are
/// documentation). The corpus-side fixtures of class C use the same layout and this loader with
/// their own directory (`tests/study_mathlib.rs`).
pub fn manifest_in(base: &Path) -> Vec<Row> {
    let text = read(&base.join("MANIFEST.tsv"));
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let head: Vec<&str> = lines.next().expect("a column line").split('\t').collect();
    assert_eq!(head, MANIFEST_COLUMNS, "the columns of MANIFEST.tsv");
    lines
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            assert_eq!(f.len(), MANIFEST_COLUMNS.len(), "manifest line {line:?}");
            let n = |i: usize| -> usize {
                f[i].parse()
                    .unwrap_or_else(|e| panic!("column {} of {line:?}: {e}", f[i]))
            };
            Row {
                id: f[0].to_owned(),
                class: match f[1] {
                    "A" => Class::A,
                    "A'" => Class::APrime,
                    "B" => Class::B,
                    "D" => Class::D,
                    "C" => Class::C,
                    other => panic!("unknown class {other:?}"),
                },
                group: f[2].to_owned(),
                source: f[3].to_owned(),
                bytes: n(4),
                commands: n(5),
                grammar_records: n(6),
                messages: n(7),
                parse_ok: n(8),
                parse_fail: n(9),
                token_probes: n(10),
                doc_probes: n(11),
                data_messages: n(12),
                diagnostics: n(13),
                regen: f[14]
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            }
        })
        .collect()
}

/// The header record of `gold.jsonl` (the fields the fixtures use).
#[derive(Clone, Debug, Deserialize)]
pub struct GoldHeader {
    pub file: String,
    pub module: String,
    pub tokenset: String,
    pub allkindset: String,
    pub categories: Vec<String>,
    pub header_range: [usize; 2],
    pub header_tree: String,
    pub import_failed: bool,
}

/// A message of a command record.
#[derive(Clone, Debug, Deserialize)]
pub struct GoldError {
    pub phase: String,
    pub line: usize,
    pub col: usize,
    pub msg: String,
}

/// A command record of `gold.jsonl`.
#[derive(Clone, Debug, Deserialize)]
pub struct GoldCommand {
    pub i: usize,
    pub kind: String,
    pub range: [usize; 2],
    pub line: usize,
    pub ns: String,
    pub open: Vec<String>,
    pub tok_add: Vec<String>,
    pub tok_del: Vec<String>,
    pub akind_add: Vec<String>,
    pub akind_del: Vec<String>,
    pub cat_add: Vec<String>,
    pub cat_del: Vec<String>,
    pub errors: Vec<GoldError>,
    pub tree: String,
}

impl GoldCommand {
    /// Whether Lean reported a parse error for the command.
    pub fn has_parse_error(&self) -> bool {
        self.errors.iter().any(|e| e.phase == "parse")
    }
}

/// A position of a Lean message (`lean --json`).
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct MessagePos {
    pub line: usize,
    pub column: usize,
}

/// One line of `messages.jsonl`.
#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub pos: MessagePos,
    pub severity: String,
    pub kind: String,
    pub data: String,
}

/// The position of a failed probe.
#[derive(Clone, Debug, Deserialize)]
pub struct ProbeFail {
    /// The line printed by Lean (from 1).
    pub line: usize,
    /// The column printed by Lean (code points from the line start).
    pub col: usize,
    /// The same position as a byte offset into the input.
    pub byte: usize,
    /// The message after the position (a phase-7 gate; data before).
    pub msg: String,
}

/// One line of `probes.jsonl`. `class` is one of
///
/// * `parse`: a category parse (`harness` `runCat` or `w7parse`) of `input` in category `cat`,
///   with the expected tree `ok` (gold's canonical text) or the failure `fail`;
/// * `token`: `#w7tok`: whether `token` is in the token table (`present`);
/// * `doc`: a documentation comment of command `cmd` as Lean's frontend parsed it (`doc_kind`,
///   `verso`; `source` `frontdump`, `msg` absent);
/// * `diagnostic`: a warning or error of Lean (`severity`);
/// * data for later phases: `syn` (`#syn`: kinds, tokens, first tokens of a syntax command),
///   `descr` (`#w7descr`), `alias` (the alias table), `print` (`#print` of a `ParserDescr`, Lean's
///   pretty printer over several lines), `category-tables`, `eval-info`, `info`.
#[derive(Clone, Debug, Deserialize)]
pub struct Probe {
    pub msg: Option<usize>,
    pub cmd: Option<usize>,
    pub class: String,
    pub harness: Option<String>,
    pub cat: Option<String>,
    pub input: Option<String>,
    pub ok: Option<String>,
    pub fail: Option<ProbeFail>,
    pub token: Option<String>,
    pub present: Option<bool>,
    pub doc_kind: Option<String>,
    /// `doc`: the first 60 characters of the comment's `Syntax.reprint`, a newline written `⏎`.
    pub text: Option<String>,
    pub verso: Option<bool>,
    pub severity: Option<String>,
    /// Class C: a `parse` or `token` probe of a command `open … in #eval …` (what the `open`
    /// activates is not recorded by gold; reported apart, phase 5).
    pub under_in: Option<bool>,
}

/// One test file with everything stored for it.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub row: Row,
    /// The fixture directory the row belongs to (where `sets/` is).
    pub base: PathBuf,
    pub dir: PathBuf,
    pub input: String,
    pub header: Option<GoldHeader>,
    pub commands: Vec<GoldCommand>,
    /// The text of `grammar.jsonl`.
    pub grammar: Option<String>,
    /// The lines of `messages.jsonl`, as stored.
    pub message_lines: Vec<String>,
    pub messages: Vec<Message>,
    pub probes: Vec<Probe>,
}

fn jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Vec<T> {
    read(path)
        .lines()
        .enumerate()
        .map(|(n, l)| {
            serde_json::from_str(l).unwrap_or_else(|e| panic!("{}:{}: {e}", path.display(), n + 1))
        })
        .collect()
}

impl Fixture {
    /// Loads the files of one row of the repository's manifest.
    pub fn load(row: &Row) -> Fixture {
        Fixture::load_in(&root(), row)
    }

    /// Loads the files of one manifest row of the fixture directory `base`.
    pub fn load_in(base: &Path, row: &Row) -> Fixture {
        let dir = base.join(&row.id);
        let input = read(&dir.join(format!("{}.lean", row.id)));
        let gold = dir.join("gold.jsonl");
        let (header, commands) = if gold.exists() {
            let text = read(&gold);
            let mut lines = text.lines();
            let header: GoldHeader =
                serde_json::from_str(lines.next().expect("a header line")).expect("gold header");
            let commands = lines
                .map(|l| serde_json::from_str(l).expect("gold command record"))
                .collect();
            (Some(header), commands)
        } else {
            (None, Vec::new())
        };
        let grammar_path = dir.join("grammar.jsonl");
        let grammar = grammar_path.exists().then(|| read(&grammar_path));
        let messages_path = dir.join("messages.jsonl");
        let message_lines: Vec<String> = if messages_path.exists() {
            read(&messages_path).lines().map(str::to_owned).collect()
        } else {
            Vec::new()
        };
        let messages = if messages_path.exists() {
            jsonl(&messages_path)
        } else {
            Vec::new()
        };
        let probes_path = dir.join("probes.jsonl");
        let probes = if probes_path.exists() {
            jsonl(&probes_path)
        } else {
            Vec::new()
        };
        Fixture {
            row: row.clone(),
            base: base.to_path_buf(),
            dir,
            input,
            header,
            commands,
            grammar,
            message_lines,
            messages,
            probes,
        }
    }

    /// The parser states of the commands, in order ([`StateWalk`]).
    pub fn states(&self) -> Vec<State> {
        let header = self.header.as_ref().expect("a gold header");
        let mut walk = StateWalk::new_in(&self.base, header);
        self.commands.iter().map(|c| walk.step(c)).collect()
    }

    /// The grammar of this file: the embedded toolchain layer, then the file's own dump.
    pub fn grammar(&self) -> Arc<Grammar> {
        self.grammar_over(&[core_layer()])
    }

    /// The grammar of this file over the given environment layers (the toolchain, and for class
    /// C the Mathlib layer of `OXILEAN_GRAMMAR_ROOT`), then the file's own dump.
    pub fn grammar_over(&self, layers: &[Arc<GrammarLayer>]) -> Arc<Grammar> {
        let mut grammar = Grammar::new();
        for layer in layers {
            grammar.push_shared(layer.clone());
        }
        if let Some(text) = &self.grammar {
            let layer = GrammarLayer::parse(LayerKind::File, text)
                .unwrap_or_else(|e| panic!("{}: grammar.jsonl: {e}", self.row.id));
            grammar.push(layer);
        }
        Arc::new(grammar)
    }
}

/// Every fixture of the manifest, in manifest order.
pub fn load_all() -> Vec<Fixture> {
    manifest().iter().map(Fixture::load).collect()
}

/// The embedded toolchain layer, loaded once.
pub fn core_layer() -> Arc<GrammarLayer> {
    static CORE: OnceLock<Arc<GrammarLayer>> = OnceLock::new();
    CORE.get_or_init(|| Arc::new(embedded::core_layer().expect("the shipped grammar loads")))
        .clone()
}

/// The parser state of one command: token table, `<category>:<kind>` entries and categories.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub tokens: BTreeSet<String>,
    pub kinds: BTreeSet<String>,
    pub categories: BTreeSet<String>,
}

/// Rebuilds the states command by command from the header sets and the differences.
pub struct StateWalk {
    state: State,
}

fn set_file(base: &Path, dir: &str, hash: &str) -> BTreeSet<String> {
    read(&base.join("sets").join(dir).join(format!("{hash}.txt")))
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

impl StateWalk {
    /// The state after the header, with the sets of the repository's fixtures.
    pub fn new(header: &GoldHeader) -> StateWalk {
        StateWalk::new_in(&root(), header)
    }

    /// The state after the header, with the sets of the fixture directory `base`.
    pub fn new_in(base: &Path, header: &GoldHeader) -> StateWalk {
        StateWalk {
            state: State {
                tokens: set_file(base, "tokens", &header.tokenset),
                kinds: set_file(base, "kinds", &header.allkindset),
                categories: header.categories.iter().cloned().collect(),
            },
        }
    }

    /// The state command `c` was parsed with (the next call continues from it).
    pub fn step(&mut self, c: &GoldCommand) -> State {
        let s = &mut self.state;
        s.tokens.extend(c.tok_add.iter().cloned());
        for t in &c.tok_del {
            s.tokens.remove(t);
        }
        s.kinds.extend(c.akind_add.iter().cloned());
        for k in &c.akind_del {
            s.kinds.remove(k);
        }
        s.categories.extend(c.cat_add.iter().cloned());
        for k in &c.cat_del {
            s.categories.remove(k);
        }
        s.clone()
    }
}

/// Lean's `String.quote` (what `repr` prints for a string), for the `#w7parse` and `#w7tok` lines.
pub fn lean_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The message a probe was converted from, printed again from the probe's fields (`None` for the
/// classes that keep the message as data).
pub fn probe_message(p: &Probe) -> Option<String> {
    let fail_text = |f: &ProbeFail| format!("<input>:{}:{}: {}", f.line, f.col, f.msg);
    match (p.class.as_str(), p.harness.as_deref()) {
        ("parse", Some("runCat")) => {
            let cat = p.cat.as_deref()?;
            let input = p.input.as_deref()?;
            match (&p.ok, &p.fail) {
                (Some(tree), None) => Some(format!("OK   {cat} «{input}» => {tree}")),
                (None, Some(f)) => Some(format!("FAIL {cat} «{input}» => {}", fail_text(f))),
                _ => None,
            }
        }
        ("parse", Some("w7parse")) => {
            let cat = p.cat.as_deref()?;
            let input = lean_quote(p.input.as_deref()?);
            match (&p.ok, &p.fail) {
                (Some(tree), None) => Some(format!("PARSE {cat} {input} => {tree}")),
                (None, Some(f)) => Some(format!("PARSE {cat} {input} => ERROR {}", fail_text(f))),
                _ => None,
            }
        }
        ("token", _) => {
            let answer = if p.present? { "yes" } else { "no" };
            Some(format!(
                "TOKEN {}: {answer}",
                lean_quote(p.token.as_deref()?)
            ))
        }
        _ => None,
    }
}
