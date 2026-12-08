//! The cases of the token oracle (`tests/fixtures/token_cases.txt`; the format is described at the
//! top of that file).
//!
//! Included by `tests/token_lean.rs` and by the unit tests of `src/token` (planted faults), so it
//! uses nothing but the standard library.

/// The text of the cases file.
pub const CASES_TEXT: &str = include_str!("../fixtures/token_cases.txt");

/// What the inputs of a group are run through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// The token stream (`lexProbe`).
    Lex,
    /// Every leaf parser function (`leafProbe`); inputs carry two parameters.
    Leaf,
    /// The token cache scenarios (`cacheProbe`); inputs carry one parameter.
    Cache,
    /// The character classes of code points (`classProbe`).
    Class,
}

impl GroupKind {
    /// The kind of a group, from its name.
    pub fn of_group(name: &str) -> GroupKind {
        if name.starts_with("w8b-leaf") {
            GroupKind::Leaf
        } else if name.starts_with("w8b-cache") {
            GroupKind::Cache
        } else if name.starts_with("w8b-class") {
            GroupKind::Class
        } else {
            GroupKind::Lex
        }
    }
}

/// One input of a group.
#[derive(Clone, Debug)]
pub struct Case {
    /// The index of the input in its group (commands are not counted).
    pub index: usize,
    /// The input text (decoded).
    pub input: String,
    /// The parameters (`Leaf`: two tokens; `Cache`: one token; otherwise none).
    pub params: Vec<String>,
    /// The line in the cases file (1-based), for messages.
    pub line_no: usize,
}

/// One line of a group.
#[derive(Clone, Debug)]
pub enum Line {
    /// A Lean command.
    Command(String),
    /// An input.
    Input(Case),
}

/// A group of the cases file.
#[derive(Clone, Debug)]
pub struct Group {
    /// The name after `== `.
    pub name: String,
    /// The kind, from the name.
    pub kind: GroupKind,
    /// The commands and inputs in order.
    pub lines: Vec<Line>,
}

impl Group {
    /// The inputs of the group.
    pub fn cases(&self) -> impl Iterator<Item = &Case> {
        self.lines.iter().filter_map(|line| match line {
            Line::Input(case) => Some(case),
            Line::Command(_) => None,
        })
    }

    /// The input with index `index`.
    pub fn case(&self, index: usize) -> Option<&Case> {
        self.cases().find(|case| case.index == index)
    }
}

/// Decodes an escaped input (the text after `\ `): `\n`, `\t`, `\r`, `\\` and `\u{<hex>}`.
pub fn decode_escaped(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                if chars.next() != Some('{') {
                    return Err(format!("bad \\u escape in {text:?}"));
                }
                let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                let cp = u32::from_str_radix(&hex, 16)
                    .map_err(|e| format!("bad \\u escape in {text:?}: {e}"))?;
                let ch = char::from_u32(cp).ok_or_else(|| format!("bad code point in {text:?}"))?;
                out.push(ch);
            }
            other => return Err(format!("unknown escape {other:?} in {text:?}")),
        }
    }
    Ok(out)
}

/// Reads the cases file.
pub fn read_cases() -> Result<Vec<Group>, String> {
    let mut groups: Vec<Group> = Vec::new();
    for (i, raw) in CASES_TEXT.lines().enumerate() {
        let line_no = i + 1;
        if raw.trim().is_empty() || raw.starts_with('#') {
            continue;
        }
        if let Some(name) = raw.strip_prefix("== ") {
            let name = name.trim().to_owned();
            groups.push(Group {
                kind: GroupKind::of_group(&name),
                name,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(group) = groups.last_mut() else {
            return Err(format!("line {line_no}: input outside a group"));
        };
        if let Some(cmd) = raw.strip_prefix("> ") {
            group.lines.push(Line::Command(cmd.to_owned()));
            continue;
        }
        let (params, text) = match group.kind {
            GroupKind::Leaf | GroupKind::Cache => {
                let Some((params, text)) = raw.split_once(" @@ ") else {
                    return Err(format!("line {line_no}: missing ` @@ `"));
                };
                let params: Vec<String> = params.split(' ').map(str::to_owned).collect();
                let wanted = if group.kind == GroupKind::Leaf { 2 } else { 1 };
                if params.len() != wanted {
                    return Err(format!("line {line_no}: {wanted} parameters expected"));
                }
                (params, text)
            }
            GroupKind::Lex | GroupKind::Class => (Vec::new(), raw),
        };
        let input = match text.strip_prefix("\\ ") {
            Some(escaped) => decode_escaped(escaped).map_err(|e| format!("line {line_no}: {e}"))?,
            None => text.to_owned(),
        };
        let index = group.cases().count();
        group.lines.push(Line::Input(Case {
            index,
            input,
            params,
            line_no,
        }));
    }
    Ok(groups)
}
