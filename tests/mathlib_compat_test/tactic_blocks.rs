//! Tactic blocks of the Mathlib corpus as the present parser reads them.
//!
//! The parse-rate summary ([`super::tests_summary`]) measures statements: it puts `sorry` in
//! place of every body, so it never sees a `by` block. This module reads each declaration
//! command of the corpus as it is written — its doc comment, attributes, modifiers, statement
//! and proof — and counts the `by` blocks that come out with no tactic at all.
//!
//! Lean's grammar does produce an empty block (`tacticSeqIndentGt` falls back to an empty
//! sequence when nothing indented past the command follows `by`), but such a block always fails
//! to elaborate (`unsolved goals`), and every Mathlib declaration elaborates. So every empty
//! block in a declaration the parser accepted is a defect of the parser (or of the cut of the
//! command), never a property of the source.
//!
//! The command is cut from the file without the normalizer: from its first line (a doc comment
//! in front of it included, see [`command_chunks`]) to the line before the next command. It is
//! parsed in the assisted environment ([`super::assisted_env`]), as the summary parses the
//! normalized statements.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use oxilean_parse::{Parser, TacticBlock};

use super::assisted_env::assisted_env;
use super::extract::{blank_comments, extract_decls, indent_of};

/// Stack size of one scanner thread (the parser recurses on nested terms).
const SCAN_STACK_BYTES: usize = 32 * 1024 * 1024;

/// Lines between the first line of a command and its keyword that the cutter accepts (long
/// attribute lists).
const MAX_HEADER_LINES: usize = 400;

/// Lines a doc comment in front of a command may span.
const MAX_DOC_LINES: usize = 400;

/// Examples kept per class of empty block.
const EXAMPLES_PER_CLASS: usize = 3;

/// Words that continue a command when a line starts with them in column 0.
const CONTINUATION_WORDS: [&str; 7] = [
    "termination_by",
    "decreasing_by",
    "where",
    "deriving",
    "with",
    "else",
    "then",
];

/// One declaration command cut from a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Chunk {
    /// 1-based line of the chunk's first line in the file.
    pub(super) line: usize,
    /// The command's text, lines joined by `\n`, ending with `\n`.
    pub(super) text: String,
}

/// Whether `line` contains `word` as a whole word.
fn contains_word(line: &str, word: &str) -> bool {
    let is_word_char = |c: char| c.is_alphanumeric() || c == '_' || c == '\'' || c == '.';
    let mut from = 0;
    while let Some(at) = line[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = line[..start].chars().next_back();
        let after = line[end..].chars().next();
        if !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char) {
            return true;
        }
        from = end;
    }
    false
}

/// Whether a line of the comment-blanked text, in column 0, continues the command before it.
fn continues_command(blanked: &str) -> bool {
    let trimmed = blanked.trim_start();
    let word = trimmed.split_whitespace().next().unwrap_or_default();
    CONTINUATION_WORDS.contains(&word)
        || trimmed.starts_with('|')
        || trimmed.starts_with(')')
        || trimmed.starts_with(']')
        || trimmed.starts_with('}')
        || trimmed.starts_with('⟩')
        || trimmed.starts_with(":=")
}

/// The declaration commands of `content`, each with the doc comment in front of it.
///
/// A command starts at the line the extractor gives ([`super::extract::ExtractedDecl::line`]:
/// its first attribute, modifier or prefix command), or at the `/--` of a doc comment that ends
/// on the line before. It ends before the next command the extractor lists, before a doc
/// comment that starts in column 0, or before the first line after its keyword that starts in
/// column 0 and does not continue it (`end`, `namespace`, `open`, `variable`, `#…`, …).
pub(super) fn command_chunks(content: &str) -> Vec<Chunk> {
    let raw: Vec<&str> = content.lines().collect();
    let blanked_text = blank_comments(content);
    let blanked: Vec<&str> = blanked_text.lines().collect();
    if raw.len() != blanked.len() {
        return Vec::new();
    }
    let decls = extract_decls(content);
    let mut chunks = Vec::new();
    for (k, decl) in decls.iter().enumerate() {
        let start = decl.line.saturating_sub(1);
        if start >= raw.len() {
            continue;
        }
        let keyword = decl.kind.keyword();
        let Some(keyword_line) = (start..raw.len().min(start + MAX_HEADER_LINES))
            .find(|&i| contains_word(blanked[i], keyword))
        else {
            continue;
        };
        let next_start = decls
            .get(k + 1)
            .map(|d| d.line.saturating_sub(1))
            .filter(|&n| n > keyword_line)
            .unwrap_or(raw.len());
        let end = (keyword_line + 1..next_start)
            .find(|&i| {
                let line = blanked[i];
                raw[i].starts_with("/--")
                    || raw[i].starts_with("/-!")
                    || (!line.trim().is_empty() && indent_of(line) == 0 && !continues_command(line))
            })
            .unwrap_or(next_start);
        let first = doc_comment_start(&raw, &blanked, start).unwrap_or(start);
        let mut text = raw[first..end].join("\n");
        text.push('\n');
        chunks.push(Chunk {
            line: first + 1,
            text,
        });
    }
    chunks
}

/// The index of the `/--` line of a doc comment that ends on the line before `start`.
fn doc_comment_start(raw: &[&str], blanked: &[&str], start: usize) -> Option<usize> {
    let before = start.checked_sub(1)?;
    if !raw[before].trim_end().ends_with("-/") {
        return None;
    }
    let lowest = before.saturating_sub(MAX_DOC_LINES);
    let mut j = before;
    loop {
        if !blanked[j].trim().is_empty() {
            return None;
        }
        if raw[j].starts_with("/--") {
            return Some(j);
        }
        if raw[j].starts_with("/-") || j == lowest || j == 0 {
            return None;
        }
        j -= 1;
    }
}

/// How the tactic blocks of a set of commands came out.
#[derive(Debug, Default, Clone)]
pub(super) struct BlockStats {
    /// Files read.
    pub(super) files: usize,
    /// Declaration commands cut.
    pub(super) commands: usize,
    /// Commands the parser accepted (`parse_decl` returned a declaration).
    pub(super) accepted: usize,
    /// Accepted commands with tokens left over after the declaration.
    pub(super) leftover: usize,
    /// Where the leftover tokens begin (`file:line: text of that line`), for every such command.
    pub(super) leftover_at: Vec<String>,
    /// `by` blocks in the accepted commands, nested ones included.
    pub(super) blocks: usize,
    /// Of those, the blocks with no tactic.
    pub(super) empty: usize,
    /// The empty blocks by class: count and examples (`file:line: text`).
    pub(super) classes: BTreeMap<String, (usize, Vec<String>)>,
}

impl BlockStats {
    pub(super) fn add(&mut self, other: BlockStats) {
        self.files += other.files;
        self.commands += other.commands;
        self.accepted += other.accepted;
        self.leftover += other.leftover;
        self.leftover_at.extend(other.leftover_at);
        self.blocks += other.blocks;
        self.empty += other.empty;
        for (class, (count, examples)) in other.classes {
            let entry = self.classes.entry(class).or_default();
            entry.0 += count;
            for example in examples {
                if entry.1.len() < EXAMPLES_PER_CLASS {
                    entry.1.push(example);
                }
            }
        }
    }
}

/// The first word of a command chunk, as a class name: what the command begins with.
fn head_class(text: &str) -> &'static str {
    let trimmed = text.trim_start();
    if trimmed.starts_with("/--") {
        "doc comment"
    } else if trimmed.starts_with("@[") {
        "attribute"
    } else {
        let word = trimmed.split_whitespace().next().unwrap_or_default();
        match word {
            "private" | "protected" | "noncomputable" | "unsafe" | "partial" | "nonrec" => {
                "modifier"
            }
            "open" | "variable" | "set_option" | "omit" | "include" | "universe" => {
                "prefix command"
            }
            _ => "keyword",
        }
    }
}

/// The class of an empty block: how the command begins, and what follows the `by`.
fn empty_class(chunk: &str, block: &TacticBlock) -> String {
    let lines: Vec<&str> = chunk.lines().collect();
    let line_index = block.span.line.saturating_sub(1);
    let command_col = lines
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .unwrap_or(0);
    let by_line = lines.get(line_index).copied().unwrap_or_default();
    let after_by: String = by_line
        .chars()
        .skip(block.span.column.saturating_sub(1) + 2)
        .collect();
    let after_by = after_by.trim();
    let follow = if after_by.is_empty() || after_by.starts_with("--") {
        let next = lines
            .iter()
            .skip(line_index + 1)
            .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--"));
        match next {
            Some(next) if indent_of(next) > command_col => {
                "`by` ends its line; the next line is indented past the command"
            }
            Some(_) => "`by` ends its line; the next line is not indented past the command",
            None => "`by` ends the command",
        }
        .to_string()
    } else {
        let token: String = after_by
            .chars()
            .take_while(|c| !c.is_whitespace())
            .collect();
        format!("`by` followed on its line by `{token}`")
    };
    format!("{}; {follow}", head_class(chunk))
}

/// Every `by` block of `block`'s tree: the block itself and the blocks nested in it.
fn all_blocks(block: &TacticBlock) -> Vec<&TacticBlock> {
    let mut out = vec![block];
    out.extend(block.nested_blocks());
    out
}

/// Parse one command and count its blocks into `stats`.
pub(super) fn measure_chunk(file: &str, chunk: &Chunk, stats: &mut BlockStats) {
    stats.commands += 1;
    let env = assisted_env();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let mut parser = Parser::from_source_with_env(&chunk.text, env);
        let decl = parser.parse_decl().ok()?;
        let leftover = (!parser.is_eof()).then(|| {
            let token = parser.advance();
            let line = chunk.line + token.span.line.saturating_sub(1);
            let text: String = chunk
                .text
                .lines()
                .nth(token.span.line.saturating_sub(1))
                .unwrap_or_default()
                .trim()
                .chars()
                .take(140)
                .collect();
            format!("{file}:{line}: {text}")
        });
        let mut found = (0usize, Vec::new());
        for top in decl.value.tactic_blocks() {
            for block in all_blocks(top) {
                found.0 += 1;
                if block.seq.items.is_empty() {
                    let class = empty_class(&chunk.text, block);
                    let line = chunk.line + block.span.line.saturating_sub(1);
                    let text = chunk
                        .text
                        .lines()
                        .nth(block.span.line.saturating_sub(1))
                        .unwrap_or_default()
                        .trim()
                        .chars()
                        .take(140)
                        .collect::<String>();
                    found.1.push((class, format!("{file}:{line}: {text}")));
                }
            }
        }
        Some((leftover, found))
    }));
    let Ok(Some((leftover, (blocks, empties)))) = outcome else {
        return;
    };
    stats.accepted += 1;
    if let Some(at) = leftover {
        stats.leftover += 1;
        stats.leftover_at.push(at);
    }
    stats.blocks += blocks;
    stats.empty += empties.len();
    for (class, example) in empties {
        let entry = stats.classes.entry(class).or_default();
        entry.0 += 1;
        if entry.1.len() < EXAMPLES_PER_CLASS {
            entry.1.push(example);
        }
    }
}

/// Measure the blocks of one source text (named `file` in the examples).
pub(super) fn measure_source(file: &str, content: &str) -> BlockStats {
    let mut stats = BlockStats {
        files: 1,
        ..BlockStats::default()
    };
    for chunk in command_chunks(content) {
        measure_chunk(file, &chunk, &mut stats);
    }
    stats
}

/// Measure `files` on every available core; file names in the examples are relative to `base`.
pub(super) fn measure_files(base: &Path, files: &[PathBuf]) -> BlockStats {
    let mut total = BlockStats::default();
    if files.is_empty() {
        return total;
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(files.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                std::thread::Builder::new()
                    .name(format!("block-scan-{worker}"))
                    .stack_size(SCAN_STACK_BYTES)
                    .spawn_scoped(scope, move || {
                        let mut stats = BlockStats::default();
                        for path in files.iter().skip(worker).step_by(workers) {
                            let Ok(content) = std::fs::read_to_string(path) else {
                                continue;
                            };
                            let name = path
                                .strip_prefix(base)
                                .unwrap_or(path)
                                .to_string_lossy()
                                .into_owned();
                            stats.add(measure_source(&name, &content));
                        }
                        stats
                    })
                    .expect("spawning a scanner thread")
            })
            .collect();
        for handle in handles {
            total.add(handle.join().expect("a scanner thread panicked"));
        }
    });
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_cut_with_its_doc_comment_and_attribute_lines() {
        let src = "namespace X\n\n/-- doc\n  more -/\n@[simp]\ntheorem a (p : Prop) (hp : p) : p := by\n  exact hp\n\ntheorem b : True := trivial\nend X\n";
        let chunks = command_chunks(src);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].line, 3);
        assert_eq!(
            chunks[0].text,
            "/-- doc\n  more -/\n@[simp]\ntheorem a (p : Prop) (hp : p) : p := by\n  exact hp\n\n"
        );
        assert_eq!(chunks[1].text, "theorem b : True := trivial\n");
    }

    #[test]
    fn continuation_lines_in_column_zero_stay_in_the_command() {
        let src = "def f : Nat → Nat\n| 0 => 0\n| n + 1 => f n\ntermination_by n => n\n#check f\n";
        let chunks = command_chunks(src);
        assert_eq!(chunks.len(), 1);
        assert_eq!(
            chunks[0].text,
            "def f : Nat → Nat\n| 0 => 0\n| n + 1 => f n\ntermination_by n => n\n"
        );
    }

    #[test]
    fn the_attribute_shapes_of_lean_have_no_empty_block() {
        // The shapes of `tui-final-work/probes2/a1_attr.lean`, each accepted by real Lean.
        let src = "@[simp] theorem a1 (p : Prop) (hp : p) : p ∧ True := by\n  constructor\n  · exact hp\n  · trivial\n\n/-- doc -/\n@[simp] theorem a5 (p : Prop) (hp : p) : p := by\n  exact hp\n\nprivate theorem a6 (p : Prop) (hp : p) : p := by\n  exact hp\n";
        let stats = measure_source("a1_attr.lean", src);
        assert_eq!(stats.accepted, 3, "{stats:?}");
        assert_eq!(stats.blocks, 3, "{stats:?}");
        assert_eq!(stats.empty, 0, "{stats:?}");
    }

    /// Planted fault: a block that is empty in Lean's reading too (the tactic stands in the
    /// command's column) must be counted, or the measurement could not see the defect class.
    #[test]
    fn planted_fault_an_empty_block_is_counted() {
        let src = "theorem t (p : Prop) (hp : p) : p := by\nexact hp\n";
        let stats = measure_source("planted.lean", src);
        assert_eq!(stats.accepted, 1, "{stats:?}");
        assert_eq!(stats.empty, 1, "{stats:?}");
        // The cut ends before `exact hp` (a line in column 0 that continues nothing): the
        // block is the last thing of the command.
        let classes: Vec<&String> = stats.classes.keys().collect();
        assert_eq!(classes, ["keyword; `by` ends the command"]);
    }
}
