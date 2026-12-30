//! What compares the port's run of a file with real Lean's answer: the rows of
//! `tests/frontend_template_names_lean.rs` and `tests/frontend_refused_headers_lean.rs`.

use super::common;
use super::plain_support;
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileOutput, Frontend};
use plain_support::gaps::{
    check_gap, lean_errors_and_coded, parse, port_errors, sources, summaries_of, At,
};
use plain_support::{dir, gap_of, layered, read};

/// The place and the text of an error.
pub type Error = (String, String);

/// A file: its modules of `src/`, its name in `use/`, the file it is a part of, and the lines of
/// that file it is made of (first and last of each piece; none: its text behind `import Lean`
/// stands there once).
#[derive(Clone, Copy)]
pub struct File {
    pub modules: &'static [&'static str],
    pub id: &'static str,
    pub of: Option<&'static str>,
    pub lines: &'static [(usize, usize)],
}

pub const fn file(id: &'static str) -> File {
    using(&[], id)
}

pub const fn using(modules: &'static [&'static str], id: &'static str) -> File {
    File {
        modules,
        id,
        of: None,
        lines: &[],
    }
}

pub const fn part(id: &'static str, of: &'static str) -> File {
    File {
        modules: &[],
        id,
        of: Some(of),
        lines: &[],
    }
}

pub const fn pieces(
    modules: &'static [&'static str],
    id: &'static str,
    of: &'static str,
    lines: &'static [(usize, usize)],
) -> File {
    File {
        modules,
        id,
        of: Some(of),
        lines,
    }
}

/// A file known to the end, with the places (line and column) of Lean's parse errors.
pub type KnownRow = (File, &'static [&'static str]);
/// A file with a gap: the command at which the first one stands, and words of its cause.
pub type GapRow = (File, At, &'static [&'static str]);

pub fn text_of(id: &str) -> String {
    read(&dir().join("use").join(format!("{id}.lean")))
}

/// Lean's errors for `file`: those of its own run, or those of the lines of the file it is a part
/// of, counted from its own first line.
pub fn answer(file: File) -> Vec<Error> {
    let Some(of) = file.of else {
        return lean_errors_and_coded(file.id);
    };
    let (whole, own) = (text_of(of), text_of(file.id));
    if !file.lines.is_empty() {
        return answer_of_lines(file, of, &whole, &own);
    }
    let head = "import Lean\n";
    let body = own.strip_prefix(head).expect("a part imports Lean");
    let at: Vec<usize> = whole.match_indices(body).map(|(at, _)| at).collect();
    assert_eq!(at.len(), 1, "{}: once in {of}", file.id);
    let before = whole[..at[0]].lines().count();
    let last = before + body.lines().count();
    let shifted = |(at, text): Error| {
        let (line, column) = at.split_once(':')?;
        let line: usize = line.parse().ok()?;
        (line > before && line <= last).then(|| (format!("{}:{column}", line + 1 - before), text))
    };
    lean_errors_and_coded(of)
        .into_iter()
        .filter_map(shifted)
        .collect()
}

/// Lean's errors for the lines `file.lines` of the file `of`, of which the text of `file` consists.
pub fn answer_of_lines(file: File, of: &str, whole: &str, own: &str) -> Vec<Error> {
    let taken: Vec<usize> = file.lines.iter().flat_map(|&(a, b)| a..=b).collect();
    let lines: Vec<&str> = whole.lines().collect();
    let text: Vec<&str> = taken.iter().map(|&n| lines[n - 1]).collect();
    assert_eq!(own.lines().collect::<Vec<_>>(), text, "{}: {of}", file.id);
    let moved = |(at, text): Error| {
        let (line, column) = at.split_once(':')?;
        let line: usize = line.parse().ok()?;
        let place = taken.iter().position(|&n| n == line)?;
        Some((format!("{}:{column}", place + 1), text))
    };
    lean_errors_and_coded(of)
        .into_iter()
        .filter_map(moved)
        .collect()
}

pub fn line(error: &Error) -> usize {
    let first = error.0.split(':').next();
    first.and_then(|l| l.parse().ok()).expect("a line")
}

/// The parser's errors.
pub fn parse_errors(errors: &[Error]) -> Vec<Error> {
    let parser = ["unexpected token", "unexpected identifier"];
    let is_one = |e: &&Error| parser.iter().any(|s| e.1.starts_with(s));
    errors.iter().filter(is_one).cloned().collect()
}

/// `text` without the macro scopes of the names in it: they hold the name of the file, which a part
/// does not share with the whole.
pub fn without_scopes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, scopes)) = rest.split_once("._@.") {
        let end = scopes.find("._hyg.").map_or(scopes.len(), |i| i + 6);
        out.push_str(before);
        rest = scopes[end..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + rest
}

/// The errors of Lean's elaborator that the repairs of this file predict: the line and the text
/// (the port says them at the start of the command).
pub fn refusals(errors: &[Error]) -> Vec<(usize, String)> {
    let said = [
        "invalid namespace",
        "unknown namespace",
        "invalid macro_rules alternative",
        "invalid syntax node kind",
        "unexpected antiquotation splice",
        "unknown parser declaration",
        "unknown category",
        "unexpected precedence",
        "expected non-overloaded constant name",
    ];
    let of = |e: &'_ &Error| said.iter().any(|s| e.1.starts_with(s));
    errors
        .iter()
        .filter(of)
        .map(|e| (line(e), without_scopes(&e.1)))
        .collect()
}

/// The differences between the port's errors and Lean's on the lines before `end`: the parse
/// errors, the [`refusals`], and an error of the port on a line where Lean has none.
pub fn differences_before(end: usize, ours: Vec<Error>, lean: Vec<Error>) -> Vec<String> {
    let cut = |errors: Vec<Error>| -> Vec<Error> {
        errors.into_iter().filter(|e| line(e) < end).collect()
    };
    let (ours, lean) = (cut(ours), cut(lean));
    let mut out = Vec::new();
    let (shown, expected) = (parse_errors(&ours), parse_errors(&lean));
    if shown != expected {
        out.push(format!("parse errors {shown:?}, Lean's {expected:?}"));
    }
    let (said, refused) = (refusals(&ours), refusals(&lean));
    if said != refused {
        out.push(format!("refused {said:?}, Lean's {refused:?}"));
    }
    let lines: Vec<usize> = lean.iter().map(line).collect();
    let alone: Vec<&Error> = ours.iter().filter(|e| !lines.contains(&line(e))).collect();
    if !alone.is_empty() {
        out.push(format!("on lines without an error of Lean {alone:?}"));
    }
    out
}

/// The line of the command at which the first gap stands: the first line for a gap of the header,
/// and behind the end for none.
pub fn line_of_gap(run: &FileOutput, text: &str) -> usize {
    let Some(gap) = gap_of(run) else {
        return usize::MAX;
    };
    let command = gap.command_index.and_then(|i| run.commands.get(i));
    let start = command
        .and_then(|c| c.range)
        .map_or(0, |(start, _)| run.clamped_byte_offset(start));
    text[..start].matches('\n').count() + 1
}

pub fn shipped(summaries: Vec<ModuleSummary>) -> Frontend {
    Frontend::new(layered(summaries))
}

pub fn run_of(file: File, text: &str) -> FileOutput {
    let frontend = shipped(summaries_of(&shipped, &sources(file.modules)));
    parse(&frontend, file.id, text)
}

/// The rows that do not follow Lean: a line for each difference.
pub fn differences(known: &[KnownRow], gaps: &[GapRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut say = |id: &str, wrong: Vec<String>| {
        out.extend(wrong.into_iter().map(|l| format!("{id}: {l}")));
    };
    for &(file, places) in known {
        let run = run_of(file, &text_of(file.id));
        let ours = port_errors(&run);
        let mut wrong = Vec::new();
        if let Some(gap) = gap_of(&run) {
            wrong.push(format!("a gap: {gap:?}"));
        }
        let shown = parse_errors(&ours);
        if !shown.iter().map(|(at, _)| at).eq(places) {
            wrong.push(format!("parse errors {shown:?}, expected at {places:?}"));
        }
        wrong.extend(differences_before(usize::MAX, ours, answer(file)));
        say(file.id, wrong);
    }
    for &(file, at, words) in gaps {
        let text = text_of(file.id);
        let run = run_of(file, &text);
        let mut wrong = check_gap(file.id, &run, &text, at, words);
        let end = line_of_gap(&run, &text);
        wrong.extend(differences_before(end, port_errors(&run), answer(file)));
        say(file.id, wrong);
    }
    out
}

/// The regeneration: real Lean answers every whole file again with the recorded output.
pub fn regenerate(folder: &str, known: &[KnownRow], gaps: &[GapRow], wholes: &[&'static str]) {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let rows = known.iter().map(|r| r.0).chain(gaps.iter().map(|r| r.0));
    let mut modules: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<&str> = wholes.to_vec();
    for file in rows {
        if file.of.is_none() {
            ids.push(file.id);
        }
        for &m in file.modules {
            if !modules.contains(&(m, m)) {
                modules.push((m, m));
            }
        }
    }
    plain_support::regenerate(&lean, folder, &modules, &ids);
}
