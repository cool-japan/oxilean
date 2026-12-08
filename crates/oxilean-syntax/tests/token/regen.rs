//! Regeneration of `tests/fixtures/token_fixture.out` with real Lean: the Lean file of each group
//! and the assembly of Lean's output into the fixture.

use super::cases::{Group, GroupKind, Line};
use super::common::hex;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The Lean header of every group file.
pub const HEADER: &str = include_str!("../fixtures/token_fixture.lean");

/// A Lean string literal for `s`.
pub fn lean_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The Lean file of a group: the header, the commands, and one `#eval` per run of inputs.
pub fn lean_file(group: &Group) -> Result<String, String> {
    let mut out = String::from(HEADER);
    out.push('\n');
    let mut batch: Vec<String> = Vec::new();
    let probe = match group.kind {
        GroupKind::Lex => "lexProbe",
        GroupKind::Leaf => "leafProbe",
        GroupKind::Cache => "cacheProbe",
        GroupKind::Class => "classProbe",
    };
    let flush = |batch: &mut Vec<String>, out: &mut String| {
        if !batch.is_empty() {
            let _ = writeln!(out, "#eval {probe} [{}]", batch.join(", "));
            batch.clear();
        }
    };
    for line in &group.lines {
        match line {
            Line::Command(cmd) => {
                flush(&mut batch, &mut out);
                out.push_str(cmd);
                out.push('\n');
            }
            Line::Input(case) => {
                let i = case.index;
                let item = match group.kind {
                    GroupKind::Lex => format!("({i}, {})", lean_string(&case.input)),
                    GroupKind::Leaf => format!(
                        "({i}, {}, {}, {})",
                        lean_string(&case.params[0]),
                        lean_string(&case.params[1]),
                        lean_string(&case.input)
                    ),
                    GroupKind::Cache => format!(
                        "({i}, {}, {})",
                        lean_string(&case.params[0]),
                        lean_string(&case.input)
                    ),
                    GroupKind::Class => {
                        let cp = u32::from_str_radix(case.input.trim(), 16)
                            .map_err(|e| format!("line {}: bad code point: {e}", case.line_no))?;
                        format!("({i}, {cp})")
                    }
                };
                batch.push(item);
            }
        }
    }
    flush(&mut batch, &mut out);
    Ok(out)
}

fn table_of(line: &str) -> BTreeSet<String> {
    line.split(',')
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Assembles the fixture from Lean's output for every group (`outputs[i]` is the standard output
/// of the file of `groups[i]`).
pub fn assemble(groups: &[Group], outputs: &[String]) -> Result<String, String> {
    if groups.len() != outputs.len() {
        return Err("one output per group expected".to_owned());
    }
    // The base table: the table of the first stream group without commands.
    let mut base: Option<BTreeSet<String>> = None;
    for (group, stdout) in groups.iter().zip(outputs) {
        let has_commands = group.lines.iter().any(|l| matches!(l, Line::Command(_)));
        if group.kind == GroupKind::Lex && !has_commands {
            if let Some(line) = stdout.lines().find_map(|l| l.strip_prefix("@@TABLE\t")) {
                base = Some(table_of(line));
                break;
            }
        }
    }
    let Some(base) = base else {
        return Err("no group printed the base token table".to_owned());
    };
    let mut out = String::from(
        "# Real Lean v4.37.0-rc1 on tests/fixtures/token_cases.txt (header token_fixture.lean).\n\
         # Written by `token_fixture_is_what_real_lean_prints` in tests/token_lean.rs; do not edit.\n\
         # B <hex token>: the token table of `import Lean` (the base table)\n\
         # G <group>; T <added>\\t<removed>: the table of the next inputs, against the base\n\
         # LEX|LEAF|CACHE|CLASS <group> <index> <hex input> <records…>: see token_fixture.lean\n",
    );
    for token in &base {
        let _ = writeln!(out, "B\t{token}");
    }
    for (group, stdout) in groups.iter().zip(outputs) {
        let _ = writeln!(out, "G\t{}", group.name);
        let mut seen = BTreeSet::new();
        for line in stdout.lines() {
            let Some(rest) = line.strip_prefix("@@") else {
                continue;
            };
            let Some((tag, rest)) = rest.split_once('\t') else {
                return Err(format!("[{}] malformed line {line:?}", group.name));
            };
            if tag == "TABLE" {
                let table = table_of(rest);
                let added: Vec<&str> = table.difference(&base).map(String::as_str).collect();
                let removed: Vec<&str> = base.difference(&table).map(String::as_str).collect();
                let _ = writeln!(out, "T\t{}\t{}", added.join(","), removed.join(","));
                continue;
            }
            let Some((index, records)) = rest.split_once('\t') else {
                return Err(format!("[{}] malformed line {line:?}", group.name));
            };
            let index: usize = index
                .parse()
                .map_err(|e| format!("[{}] bad index in {line:?}: {e}", group.name))?;
            let Some(case) = group.case(index) else {
                return Err(format!("[{}] no input {index}", group.name));
            };
            seen.insert(index);
            let _ = writeln!(
                out,
                "{tag}\t{}\t{index}\t{}\t{records}",
                group.name,
                hex(&case.input)
            );
        }
        let missing: Vec<usize> = group
            .cases()
            .map(|c| c.index)
            .filter(|i| !seen.contains(i))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "[{}] Lean printed nothing for inputs {missing:?}; its output:\n{stdout}",
                group.name
            ));
        }
        if let Some(problem) = stdout.lines().find(|l| l.contains(": error")) {
            return Err(format!("[{}] Lean reported: {problem}", group.name));
        }
    }
    Ok(out)
}
