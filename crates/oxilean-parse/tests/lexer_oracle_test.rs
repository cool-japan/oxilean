//! Lexer oracle tests (D2): OxiLean's tokenizer against real Lean's.
//!
//! `tests/oracle/lex_cases.txt` lists inputs in groups, with preamble commands
//! (lines starting with `> `) that add tokens, as `cases.txt` of the term
//! oracle does. `tests/oracle/lex_expected.tsv` holds the token stream Lean's
//! own tokenizer (`Lean.Parser.tokenFn` with the environment's token table)
//! produces for each input, written by the ignored test
//! [`regenerate_lexer_oracle_data`], which runs the Lean binary named by
//! `OXILEAN_LEAN_BIN` on files made of `tests/oracle/lex.lean` and the
//! group's commands. Lean is needed only to regenerate the data.
//!
//! A stream is a list of `kind@start-end` (UTF-8 byte offsets), ending with
//! `ERROR@offset` where the tokenizer fails. Whether whitespace comes before a
//! token is part of it (the offsets give it). Both sides apply the same
//! context after a `.` token (rule 9: field index or raw identifier), so the
//! test checks Lean's tokenizer proper: identifier characters, the dotted
//! identifier against the longest token, numbers, literals, comments.
//!
//! OxiLean's stream comes from [`read_token`] and the context readers, the
//! functions the lexer is a loop over. A keyword of OxiLean's grammar read as
//! an identifier counts as a token of the same length (Lean has those
//! keywords in its token table). The test also checks that
//! [`Lexer::tokenize`] splits the same input into the same tokens, a dotted
//! identifier being `Ident` `.` `Ident` … there.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use oxilean_parse::lexer::read::{
    read_field_idx, read_raw_ident, read_token, skip_whitespace, Lexeme, LexemeKind,
};
use oxilean_parse::lexer::types::keyword_kind;
use oxilean_parse::{Lexer, Parser, SyntaxEnv, TokenKind};

const GAP: &str = "token of Lean's core table that OxiLean's core environment does not have \
     yet (see src/notation_system/lean_term_tokens.tsv)";
const GAP_D8: &str = "token of a builtin Lean term form OxiLean does not have yet (stage 2, D8)";
const GAP_CMD: &str = "token of Lean's command/tactic table; OxiLean's core environment holds \
     the term-level part only";
const GAP_ESCAPE: &str = "OxiLean's string and character escapes also accept `\\0` and \
     `\\u{…}` (see the module documentation of `lexer::read`); Lean rejects them";
const GAP_INTERP: &str = "OxiLean reads an interpolated string (`s!\"…\"`, `f!\"…\"`) whole; Lean \
     reads the `s!` token and then the string (stage 2, D8)";

/// Inputs where OxiLean's stream differs from Lean's for a known reason:
/// (group, input, reason). Nearly all are a token Lean's table has and
/// OxiLean's core environment lacks, so the tokenizer rules themselves agree;
/// the others are the escapes and interpolated strings described with their
/// reasons.
const DELIBERATE: &[(&str, &str, &str)] = &[
    ("letter-like", "\u{3a3}", GAP),
    ("letter-like", "x\u{3a3}", GAP),
    ("dotted", "f.{u}", GAP_D8),
    ("dotted", "Nat.succ.{u}", GAP_D8),
    ("numbers", "2...5", GAP),
    ("literals", "` x", GAP_D8),
    ("literals", "`1", GAP_D8),
    ("symbols", "a <| b", GAP_D8),
    ("symbols", "a<|b", GAP_D8),
    ("symbols", "a <|> b", GAP),
    ("symbols", "a<|>b", GAP),
    ("symbols", "a |> b", GAP),
    ("symbols", "a|>b", GAP),
    ("symbols", "a |>. b", GAP_D8),
    ("symbols", "a|>.b", GAP_D8),
    ("symbols", "a $ b", GAP_D8),
    ("symbols", "a$b", GAP_D8),
    ("symbols", "a&&&&b", GAP_CMD),
    ("symbols", "\u{2191}x", GAP),
    ("symbols", "\u{21d1}f", GAP),
    // The W6a review groups (`rv-…`): inputs where the gatekeeper found the
    // tokenizers to differ, all tokens or forms OxiLean does not have yet.
    ("rv-lx-ident", "Σx", GAP),
    ("rv-lx-ident", "Σ", GAP),
    ("rv-lx-ident", "x...", GAP),
    ("rv-lx-ident", "x.{u}", GAP_D8),
    ("rv-lx-ident", "x·", GAP_D8),
    ("rv-lx-numbers", "1...2", GAP),
    ("rv-lx-literals", "\"\\u{41}\"", GAP_ESCAPE),
    ("rv-lx-literals", "` x", GAP_D8),
    ("rv-lx-literals", "`1", GAP_D8),
    ("rv-lx-literals", "``foo", GAP_D8),
    ("rv-lx-literals", "s!\"a{b}c\"", GAP_INTERP),
    ("rv-lx-literals", "f!\"x\"", GAP_INTERP),
    ("rv-lx-literals", "'\\0'", GAP_ESCAPE),
    ("rv-lx-literals", "'\\u{41}'", GAP_ESCAPE),
    ("rv-lx-literals", "\"\\0\"", GAP_ESCAPE),
    ("rv-lx-symbols", "a&&&&b", GAP),
    ("rv-lx-symbols", "a<*>b", GAP),
    ("rv-lx-symbols", "a>>b", GAP),
    ("rv-lx-symbols", "a$b", GAP_D8),
    ("rv-lx-symbols", "a~b", GAP),
    ("rv-lx-symbols", "‹a›", GAP_D8),
    ("rv-lx-symbols", "(·+1)", GAP_D8),
    ("rv-lx-symbols", "·", GAP_D8),
    ("rv-lx-symbols", "a·b", GAP_D8),
    ("rv-lx-symbols", "x▸y", GAP),
    ("rv-lx-symbols", "a<|b", GAP_D8),
    ("rv-lx-symbols", "a|>b", GAP),
    ("rv-lx-symbols", "a|>.b", GAP_D8),
    ("rv-lx-symbols", "a//b", GAP),
    ("rv-lx-symbols", "a▸▸b", GAP),
    ("rv-lx-symbols", "a↦b", GAP_D8),
    ("rv-lx-symbols", "@[a]", GAP_CMD),
    ("rv-lx-symbols", "$a", GAP_D8),
    ("rv-lx-symbols", "&a", GAP),
    ("rv-lx-symbols", "~a", GAP),
    ("rv-lx-symbols", "...", GAP),
    ("rv-lx-symbols", "....", GAP),
    ("rv-lx-symbols", "⊢", GAP_CMD),
    ("rv-lx-symbols", "⋯", GAP_D8),
    ("rv-lx-symbols", "↑", GAP),
    ("rv-lx-symbols", "↓", GAP),
    ("rv-lx-symbols", "↦", GAP_D8),
    ("rv-lx-symbols", "⇑", GAP),
    ("rv-lx-symbols", "‹", GAP_D8),
    ("rv-lx-symbols", "›", GAP_D8),
    ("rv-lx-symbols", "⌜", GAP),
    ("rv-lx-symbols", "⌝", GAP),
    ("rv-lx-symbols", "▸", GAP),
    ("rv-lx-symbols-ws", "/-! mod -/ a", GAP_CMD),
    ("rv-lx-symbols-ws", "a& &b", GAP),
    ("rv-lx-symbols-ws", "( · + 1 )", GAP_D8),
    ("rv-lx-symbols-ws", "x ▸ y", GAP),
    ("rv-lx-symbols-ws", "fun x ↦ x", GAP_D8),
    ("rv-lx-symbols-ws", "a/-!x-/b", GAP_CMD),
];

fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("oracle")
}

/// One line of a group.
#[derive(Clone, Debug)]
enum Line {
    Command(String),
    Input(usize, String),
}

#[derive(Clone, Debug)]
struct Group {
    name: String,
    lines: Vec<Line>,
}

fn read_cases() -> Vec<Group> {
    let path = oracle_dir().join("lex_cases.txt");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    };
    let mut groups: Vec<Group> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.starts_with('#') {
            continue;
        }
        if let Some(name) = raw.strip_prefix("== ") {
            groups.push(Group {
                name: name.trim().to_string(),
                lines: Vec::new(),
            });
            continue;
        }
        let Some(group) = groups.last_mut() else {
            panic!("case outside a group: {raw}");
        };
        if let Some(cmd) = raw.strip_prefix("> ") {
            group.lines.push(Line::Command(cmd.to_string()));
        } else {
            let index = group
                .lines
                .iter()
                .filter(|l| matches!(l, Line::Input(..)))
                .count();
            group.lines.push(Line::Input(index, raw.to_string()));
        }
    }
    groups
}

/// Lean's stream for each (group, index): (input, stream).
fn read_expected() -> HashMap<(String, usize), (String, String)> {
    let path = oracle_dir().join("lex_expected.tsv");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    };
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(4, '\t').collect();
        let [group, index, input, stream] = cols.as_slice() else {
            panic!("malformed line in lex_expected.tsv: {line}");
        };
        let Ok(index) = index.parse::<usize>() else {
            panic!("malformed index in lex_expected.tsv: {line}");
        };
        out.insert(
            (group.to_string(), index),
            (input.to_string(), stream.to_string()),
        );
    }
    out
}

/// The environment after the preamble commands of a group, read by the
/// parser itself ([`Parser::from_source`]): notation commands, `namespace`,
/// `section`, `end` and `open` go through the same code as in a file. A
/// block still open at the end of the preamble (`namespace N` before the
/// terms that are inside it) is not an error.
fn env_after(preamble: &str) -> Result<SyntaxEnv, String> {
    let mut parser = Parser::from_source(preamble);
    let mut errors = Vec::new();
    while !parser.is_eof() {
        if let Err(e) = parser.parse_decl() {
            let open_block = parser.is_eof() && e.to_string().contains("`end`");
            if !open_block {
                errors.push(e.to_string());
                parser.advance();
            }
        }
    }
    if errors.is_empty() {
        Ok(parser.env().clone())
    } else {
        Err(errors.join("; "))
    }
}

/// Append one preamble command (`set_option` changes no syntax and is not
/// read) and return the environment after the preamble so far.
fn apply_command(preamble: &mut String, cmd: &str) -> Result<SyntaxEnv, String> {
    if !cmd.trim_start().starts_with("set_option") {
        preamble.push_str(cmd);
        preamble.push('\n');
    }
    env_after(preamble)
}

/// Byte offset of each character offset of `chars` (one more entry for the
/// end).
fn byte_offsets(chars: &[char]) -> Vec<usize> {
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut b = 0;
    for c in chars {
        out.push(b);
        b += c.len_utf8();
    }
    out.push(b);
    out
}

fn kind_name(lexeme: &Lexeme, raw: bool, chars: &[char]) -> &'static str {
    match &lexeme.kind {
        LexemeKind::Ident => {
            let single = !raw && lexeme.parts.len() == 1 && !lexeme.parts[0].escaped;
            if single && keyword_kind(&lexeme.text(chars)).is_some() {
                "tok"
            } else {
                "ident"
            }
        }
        LexemeKind::Token => "tok",
        LexemeKind::Nat => "num",
        LexemeKind::Scientific => "sci",
        LexemeKind::Str => "str",
        LexemeKind::Char => "char",
        LexemeKind::NameLit => "name",
        LexemeKind::FieldIdx => "field",
        LexemeKind::Error(_) => "error",
    }
}

/// OxiLean's lexemes of `input` (character offsets), each with whether a
/// context reader (rule 9) read it, and the error offset if any.
fn oxi_lexemes(input: &str, env: &SyntaxEnv) -> (Vec<(Lexeme, bool)>, Option<usize>) {
    let chars: Vec<char> = input.chars().collect();
    let mut out: Vec<(Lexeme, bool)> = Vec::new();
    let mut pos = match skip_whitespace(&chars, 0) {
        Ok(p) => p,
        Err(_) => return (out, Some(0)),
    };
    // After a `.` token: whether whitespace came before that dot.
    let mut after_dot: Option<bool> = None;
    let mut prev_end: Option<usize> = None;
    while pos < chars.len() {
        let ws_before = prev_end.is_none_or(|e| pos > e);
        let mut lexeme = None;
        if let (Some(dot_ws), false) = (after_dot, ws_before) {
            if !dot_ws {
                lexeme = read_field_idx(&chars, pos);
            }
            if lexeme.is_none() {
                lexeme = read_raw_ident(&chars, pos);
            }
        }
        let raw = lexeme.is_some();
        let Some(lexeme) = lexeme.or_else(|| read_token(&chars, pos, env)) else {
            break;
        };
        if lexeme.is_error() {
            return (out, Some(lexeme.start));
        }
        let is_dot = lexeme.kind == LexemeKind::Token && lexeme.text(&chars) == ".";
        after_dot = is_dot.then_some(ws_before);
        prev_end = Some(lexeme.end);
        pos = match skip_whitespace(&chars, lexeme.end) {
            Ok(p) => p,
            // Lean reads the whitespace after a token as part of it: the
            // error is at that token.
            Err(_) => return (out, Some(lexeme.start)),
        };
        out.push((lexeme, raw));
    }
    (out, None)
}

/// OxiLean's stream in the oracle's format.
fn oxi_stream(input: &str, env: &SyntaxEnv) -> String {
    let chars: Vec<char> = input.chars().collect();
    let bytes = byte_offsets(&chars);
    let (lexemes, error) = oxi_lexemes(input, env);
    let mut parts: Vec<String> = lexemes
        .iter()
        .map(|(l, raw)| {
            format!(
                "{}@{}-{}",
                kind_name(l, *raw, &chars),
                bytes[l.start],
                bytes[l.end]
            )
        })
        .collect();
    if let Some(at) = error {
        parts.push(format!("ERROR@{}", bytes[at.min(chars.len())]));
    }
    parts.join(" ")
}

/// The character ranges of [`Lexer::tokenize`]'s tokens up to the first
/// error, with a dotted identifier (`Ident` `.` `Ident` …, touching) joined
/// into one range; `None` when a doc comment comes first.
fn lexer_ranges(input: &str, env: &SyntaxEnv) -> Option<Vec<(usize, usize)>> {
    let tokens = Lexer::with_env(input, env).tokenize();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        // A number beyond OxiLean's 64-bit literals is read whole and then
        // reported (an error of its value, not of where it ends).
        if matches!(&t.kind, TokenKind::Error(m) if m.starts_with("natural number literal")) {
            out.push((t.span.start, t.span.end));
            i += 1;
            continue;
        }
        if matches!(t.kind, TokenKind::Eof | TokenKind::Error(_)) {
            break;
        }
        // The lexer reads a doc comment whole (Lean reads the `/--` token
        // and its doc-comment parser the rest): no comparison past it.
        if matches!(t.kind, TokenKind::DocComment(_)) {
            return None;
        }
        let (start, mut end) = (t.span.start, t.span.end);
        if matches!(t.kind, TokenKind::Ident(_)) {
            while i + 2 < tokens.len()
                && tokens[i + 1].kind == TokenKind::Dot
                && tokens[i + 1].span.start == end
                && matches!(tokens[i + 2].kind, TokenKind::Ident(_))
                && tokens[i + 2].span.start == tokens[i + 1].span.end
            {
                end = tokens[i + 2].span.end;
                i += 2;
            }
        }
        out.push((start, end));
        i += 1;
    }
    Some(out)
}

#[test]
fn oxilean_tokenizes_as_lean_does() {
    let groups = read_cases();
    let expected = read_expected();
    let mut total = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut deliberate_hit = 0usize;
    for group in &groups {
        let mut env = SyntaxEnv::core();
        let mut preamble = String::new();
        for line in &group.lines {
            match line {
                Line::Command(cmd) => match apply_command(&mut preamble, cmd) {
                    Ok(next) => env = next,
                    Err(e) => {
                        failures.push(format!("[{}] command `{cmd}` rejected: {e}", group.name))
                    }
                },
                Line::Input(index, input) => {
                    total += 1;
                    let Some((lean_input, lean)) = expected.get(&(group.name.clone(), *index))
                    else {
                        failures.push(format!(
                            "[{}] #{index} `{input}`: no Lean result (regenerate the data)",
                            group.name
                        ));
                        continue;
                    };
                    if lean_input != input {
                        failures.push(format!(
                            "[{}] #{index}: data is for `{lean_input}`, case is `{input}`",
                            group.name
                        ));
                        continue;
                    }
                    let ours = oxi_stream(input, &env);
                    let deliberate = DELIBERATE
                        .iter()
                        .any(|(g, t, _)| *g == group.name && *t == input);
                    if deliberate {
                        deliberate_hit += 1;
                        if ours == *lean {
                            failures.push(format!(
                                "[{}] `{input}` is listed as a deliberate difference but agrees",
                                group.name
                            ));
                        }
                        continue;
                    }
                    if ours != *lean {
                        let mut msg = String::new();
                        let _ = write!(
                            msg,
                            "[{}] `{input}`\n    lean:    {lean}\n    oxilean: {ours}",
                            group.name
                        );
                        failures.push(msg);
                        continue;
                    }
                    // The lexer the parser uses splits the input the same way.
                    let chars: Vec<char> = input.chars().collect();
                    let (lexemes, error) = oxi_lexemes(input, &env);
                    let want: Vec<(usize, usize)> =
                        lexemes.iter().map(|(l, _)| (l.start, l.end)).collect();
                    let Some(mut got) = lexer_ranges(input, &env) else {
                        continue;
                    };
                    // Before an error the lexer may emit the token whose
                    // trailing whitespace fails (Lean counts the error at it).
                    if error.is_some() {
                        got.truncate(want.len());
                    }
                    if got != want {
                        let show = |rs: &[(usize, usize)]| {
                            rs.iter()
                                .map(|(a, b)| chars[*a..*b].iter().collect::<String>())
                                .collect::<Vec<_>>()
                                .join(" | ")
                        };
                        failures.push(format!(
                            "[{}] `{input}`: Lexer::tokenize splits it as `{}`, read_token as `{}`",
                            group.name,
                            show(&got),
                            show(&want)
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(
        deliberate_hit,
        DELIBERATE.len(),
        "every deliberate difference must name an existing case"
    );
    assert!(
        total >= 300,
        "the lexer oracle needs at least 300 cases, has {total}"
    );
    assert!(
        failures.is_empty(),
        "{} of {total} lexer oracle cases disagree with Lean:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// A Lean string literal for `s`.
fn lean_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The Lean file of a group: the header, the commands, and one `#eval
/// lexProbe [...]` per run of inputs.
fn lean_file(header: &str, group: &Group) -> String {
    let mut out = String::from(header);
    out.push('\n');
    let mut batch: Vec<(usize, &str)> = Vec::new();
    let flush = |batch: &mut Vec<(usize, &str)>, out: &mut String| {
        if batch.is_empty() {
            return;
        }
        let items: Vec<String> = batch
            .iter()
            .map(|(i, t)| format!("({i}, {})", lean_string(t)))
            .collect();
        let _ = writeln!(out, "#eval lexProbe [{}]", items.join(", "));
        batch.clear();
    };
    for line in &group.lines {
        match line {
            Line::Command(cmd) => {
                flush(&mut batch, &mut out);
                out.push_str(cmd);
                out.push('\n');
            }
            Line::Input(i, t) => batch.push((*i, t)),
        }
    }
    flush(&mut batch, &mut out);
    out
}

#[test]
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) and rewrites tests/oracle/lex_expected.tsv"]
fn regenerate_lexer_oracle_data() {
    let Ok(lean) = std::env::var("OXILEAN_LEAN_BIN") else {
        panic!("set OXILEAN_LEAN_BIN to the Lean binary (Lean v4.37.0-rc1)");
    };
    let header = match std::fs::read_to_string(oracle_dir().join("lex.lean")) {
        Ok(h) => h,
        Err(e) => panic!("cannot read lex.lean: {e}"),
    };
    let groups = read_cases();
    let work = std::env::temp_dir().join(format!("oxilean-lex-oracle-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&work) {
        panic!("cannot create {}: {e}", work.display());
    }
    let mut data = String::from(
        "# Lean v4.37.0-rc1 token streams of tests/oracle/lex_cases.txt (group, index, input, \
         stream).\n# Generated by `regenerate_lexer_oracle_data` in tests/lexer_oracle_test.rs; \
         do not edit.\n",
    );
    let mut problems = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        let file = work.join(format!("lex{gi}.lean"));
        if let Err(e) = std::fs::write(&file, lean_file(&header, group)) {
            panic!("cannot write {}: {e}", file.display());
        }
        let output = match std::process::Command::new(&lean).arg(&file).output() {
            Ok(o) => o,
            Err(e) => panic!("cannot run {lean}: {e}"),
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut results: HashMap<usize, String> = HashMap::new();
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("@@LEX\t") {
                if let Some((index, stream)) = rest.split_once('\t') {
                    if let Ok(index) = index.parse::<usize>() {
                        results.insert(index, stream.to_string());
                    }
                }
            } else if line.contains("error") {
                problems.push(format!("[{}] {line}", group.name));
            }
        }
        for line in &group.lines {
            if let Line::Input(i, t) = line {
                match results.get(i) {
                    Some(stream) => {
                        let _ = writeln!(data, "{}\t{i}\t{t}\t{stream}", group.name);
                    }
                    None => problems.push(format!("[{}] no result for `{t}`", group.name)),
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    if let Err(e) = std::fs::write(oracle_dir().join("lex_expected.tsv"), data) {
        panic!("cannot write lex_expected.tsv: {e}");
    }
    assert!(
        problems.is_empty(),
        "Lean reported problems:\n{}",
        problems.join("\n")
    );
}
