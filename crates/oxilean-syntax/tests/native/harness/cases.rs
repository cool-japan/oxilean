//! **The case files of the native oracles** (W10 decision N5.2 point 1): one case per line of
//! `cases.tsv` (the oracle author's) and `cases-port.tsv` (the porter's additions):
//!
//! ```text
//! id <TAB> covers <TAB> expr <TAB> input <TAB> start <TAB> ctx <TAB> pending
//! ```
//!
//! * `id`: the id of the output line (unique over both files of a family);
//! * `covers`: comma-separated labels of the author's `branches.tsv` (may be empty);
//! * `expr`: the case language ([`super::expr`]): the engine's case language with full constant
//!   names, wrapper defs and mangled private names;
//! * `input`: a JSON string literal; the whole text (text before `start` and after `end=` is part
//!   of it);
//! * `start`: the start byte position (decimal; empty means 0);
//! * `ctx`: `;`-separated settings, empty or `-` for none: `prec=n`, `quot=n`, `forbid=tk` (or
//!   `forbid="…"`, a JSON string literal, for a token that contains `;`, a tab or a line end,
//!   or starts with `"`: S0c1b; the plain spelling is unchanged for every other token),
//!   `saved=n`, `end=n` (the input context's end position, `mkInputContext … (endPos := ⟨n⟩)`:
//!   a byte position of the **given** text, at most its length; Lean carries it over to the
//!   text with normalized line ends as a line and a column, `FileMap.toPosition` then
//!   `ofPosition` (`Lean/Parser/Extension.lean:535-538`), so an end inside `\r\n` or after it
//!   moves with the text, and an end **inside a character** becomes the end of the whole text
//!   (the column walk of `toPosition` never meets it); an end past the text is refused, see
//!   [`end_past_the_input`]: Lean's function takes a proof that it is not),
//!   `opt:<name>=<true|false>` (an option of the module context), `open=<namespace>` (an open
//!   declaration `OpenDecl.simple ns []`, in the order given), and the flag `grammar=mathlib`
//!   (the expression needs a record or a mapping of Mathlib's grammar layer);
//! * `pending`: `true` when the state starts with a pending error (`mkUnexpectedError "pending
//!   error"`); `false`, `-` or empty otherwise.
//!
//! Empty lines and lines starting with `#` are skipped; a first line whose first two fields are
//! `id` and `covers` is a header and skipped. Every other line must have exactly seven fields.

use oxilean_syntax::native::registry::FAMILIES;
use std::path::Path;

/// The author's case file of a family directory.
pub const CASES_FILE: &str = "cases.tsv";
/// The porter's case file of a family directory.
pub const PORT_FILE: &str = "cases-port.tsv";
/// The generated Lean program, beside the case files.
pub const PROGRAM_FILE: &str = "cases.lean";
/// Real Lean's output on the program (toolchain families: in the repository).
pub const OUT_FILE: &str = "cases.out";

/// The context settings of a case (the `ctx` field).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeCtx {
    /// `prec=n`: `prec := n`.
    pub prec: Option<u32>,
    /// `quot=n`: `quotDepth := n`.
    pub quot: Option<usize>,
    /// `forbid=tk`: `forbiddenTks := #[tk]`.
    pub forbid: Option<String>,
    /// `saved=n`: `savedPos? := some ⟨n⟩`.
    pub saved: Option<usize>,
    /// `end=n`: the end position of the input context.
    pub end: Option<usize>,
    /// `opt:<name>=<bool>`, in the order given.
    pub opts: Vec<(String, bool)>,
    /// `open=<ns>`, in the order given.
    pub opens: Vec<String>,
    /// `grammar=mathlib`.
    pub mathlib: bool,
}

impl NativeCtx {
    /// Whether the cacheable context changes (`adaptCacheableContextFn` around the parser).
    pub fn changes_cacheable(&self) -> bool {
        self.prec.is_some() || self.quot.is_some() || self.forbid.is_some() || self.saved.is_some()
    }
}

/// One case of a native family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCase {
    /// The id of the output line.
    pub id: String,
    /// The branch labels it covers.
    pub covers: Vec<String>,
    /// The parser, in the case language.
    pub expr: String,
    /// The input (decoded).
    pub input: String,
    /// The start position (bytes).
    pub start: usize,
    /// The context settings.
    pub ctx: NativeCtx,
    /// Whether the state starts with a pending error.
    pub pending: bool,
    /// Where the case is written (`<file>:<line>`), for messages.
    pub origin: String,
    /// The family whose program runs the case (the directory above the step directory, set by
    /// [`read_dir`]): decides the environment of a `grammar=mathlib` case (`super::menv`).
    pub family: Option<String>,
}

fn number<T: std::str::FromStr>(key: &str, text: &str) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    text.parse::<T>()
        .map_err(|e| format!("{key}={text}: not a number ({e})"))
}

/// Reads the `ctx` field.
pub fn parse_ctx(text: &str) -> Result<NativeCtx, String> {
    let mut ctx = NativeCtx::default();
    if text.is_empty() || text == "-" {
        return Ok(ctx);
    }
    for item in split_items(text)? {
        let item = item.as_str();
        if item == "grammar=mathlib" {
            if ctx.mathlib {
                return Err("grammar=mathlib given twice".to_owned());
            }
            ctx.mathlib = true;
            continue;
        }
        if let Some(rest) = item.strip_prefix("opt:") {
            let (name, value) = rest
                .split_once('=')
                .ok_or_else(|| format!("{item}: an option needs opt:<name>=<bool>"))?;
            let value = match value {
                "true" => true,
                "false" => false,
                other => return Err(format!("{item}: {other} is not a Boolean")),
            };
            if name.is_empty() || ctx.opts.iter().any(|(n, _)| n == name) {
                return Err(format!("{item}: empty or repeated option name"));
            }
            ctx.opts.push((name.to_owned(), value));
            continue;
        }
        let (key, value) = item
            .split_once('=')
            .ok_or_else(|| format!("{item}: a setting is key=value"))?;
        let twice = || format!("{key} given twice");
        match key {
            "prec" => {
                if ctx.prec.replace(number(key, value)?).is_some() {
                    return Err(twice());
                }
            }
            "quot" => {
                if ctx.quot.replace(number(key, value)?).is_some() {
                    return Err(twice());
                }
            }
            "saved" => {
                if ctx.saved.replace(number(key, value)?).is_some() {
                    return Err(twice());
                }
            }
            "end" => {
                if ctx.end.replace(number(key, value)?).is_some() {
                    return Err(twice());
                }
            }
            "forbid" => {
                let token = if value.starts_with('"') {
                    serde_json::from_str::<String>(value)
                        .map_err(|e| format!("forbid={value}: not a JSON string literal ({e})"))?
                } else {
                    value.to_owned()
                };
                if token.is_empty() {
                    return Err("forbid= needs a token".to_owned());
                }
                if ctx.forbid.replace(token).is_some() {
                    return Err(twice());
                }
            }
            "open" => {
                if value.is_empty() {
                    return Err("open= needs a namespace".to_owned());
                }
                ctx.opens.push(value.to_owned());
            }
            other => return Err(format!("unknown setting {other}")),
        }
    }
    Ok(ctx)
}

/// The prefix of a forbidden token written as a JSON string literal.
const FORBID_JSON: &str = "forbid=\"";

/// The `;`-separated items of a `ctx` field; an item `forbid="…"` extends to its closing quote
/// (escapes honoured), so its token may contain `;`.
fn split_items(text: &str) -> Result<Vec<String>, String> {
    let mut items = Vec::new();
    let mut rest = text;
    loop {
        if rest.starts_with(FORBID_JSON) {
            let mut end = None;
            let mut escaped = false;
            for (i, c) in rest.char_indices().skip(FORBID_JSON.len()) {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => {
                        end = Some(i + 1);
                        break;
                    }
                    _ => {}
                }
            }
            let end = end.ok_or_else(|| format!("{rest}: unterminated JSON string"))?;
            items.push(rest[..end].to_owned());
            rest = &rest[end..];
            if rest.is_empty() {
                return Ok(items);
            }
            rest = rest
                .strip_prefix(';')
                .ok_or_else(|| format!("{rest}: expected ';' after the JSON string"))?;
            continue;
        }
        match rest.split_once(';') {
            Some((item, more)) => {
                items.push(item.to_owned());
                rest = more;
            }
            None => {
                items.push(rest.to_owned());
                return Ok(items);
            }
        }
    }
}

/// The spelling of a forbidden token in the `ctx` field: plain, or a JSON string literal when
/// the plain spelling could not carry it.
pub fn forbid_text(tk: &str) -> String {
    if tk.starts_with('"') || tk.contains([';', '\t', '\n', '\r']) {
        format!("forbid={}", serde_json::Value::String(tk.to_owned()))
    } else {
        format!("forbid={tk}")
    }
}

/// Why `end=n` past the end of the input is refused (S0e: the reason is in the message, two
/// oracle authors read the bare refusal as a gap of the harness): Lean's `mkInputContext` takes
/// a proof `endPos_valid : endPos ≤ input.rawEndPos` (default `by simp`,
/// `Lean/Parser/Extension.lean:530`), so no Lean program builds an input context with such an
/// end, and the generated runner could only drop it: the case would not test what it says. A
/// **start** position past the end is another matter (`setPos` takes any number).
pub fn end_past_the_input(origin: &str, end: usize, len: usize) -> String {
    format!(
        "{origin}: end={end} is past the end of the input ({len} bytes). Lean cannot be asked \
         for this: `mkInputContext` takes a proof of `endPos ≤ input.rawEndPos` \
         (Lean/Parser/Extension.lean:530), so no input context has an end past its text and \
         real Lean has no answer to compare with. Use an end within the text (any byte, also \
         inside a character or inside \\r\\n: Lean maps it through line and column, and an end \
         inside a character becomes the end of the whole text); a start position past the end \
         is allowed"
    )
}

/// Reads one case file (`label` names it in messages).
pub fn parse_cases(label: &str, text: &str) -> Result<Vec<NativeCase>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let origin = format!("{label}:{}", i + 1);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if i == 0 && fields.first() == Some(&"id") && fields.get(1) == Some(&"covers") {
            continue;
        }
        let [id, covers, expr, input, start, ctx, pending] = fields.as_slice() else {
            return Err(format!(
                "{origin}: {} fields, expected 7 (id covers expr input start ctx pending)",
                fields.len()
            ));
        };
        if id.is_empty() {
            return Err(format!("{origin}: empty id"));
        }
        let input: String = serde_json::from_str(input)
            .map_err(|e| format!("{origin}: the input is not a JSON string literal: {e}"))?;
        let start = if start.is_empty() {
            0
        } else {
            number("start", start).map_err(|e| format!("{origin}: {e}"))?
        };
        // Any number is a start position, as for Lean's `setPos ⟨n⟩`: inside a character, and
        // past the end of the input too (`atEnd` is `pos ≥ endPos`, and the readers answer an
        // end of input there; the comment author's cases `cm-cb-start-beyond-end` and
        // `cm-do-start-beyond` record it; allowed since S0c2).
        let ctx = parse_ctx(ctx).map_err(|e| format!("{origin}: {e}"))?;
        if let Some(end) = ctx.end {
            if end > input.len() {
                return Err(end_past_the_input(&origin, end, input.len()));
            }
        }
        let pending = match *pending {
            "true" => true,
            "false" | "-" | "" => false,
            other => return Err(format!("{origin}: pending {other} is not a Boolean")),
        };
        out.push(NativeCase {
            id: (*id).to_owned(),
            covers: covers
                .split(',')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_owned)
                .collect(),
            expr: (*expr).to_owned(),
            input,
            start,
            ctx,
            pending,
            origin,
            family: None,
        });
    }
    Ok(out)
}

/// The cases of a family directory: `cases.tsv` (required), then `cases-port.tsv` (when it
/// exists); ids must be unique over both.
pub fn read_dir(dir: &Path) -> Result<Vec<NativeCase>, String> {
    let read = |name: &str| -> Result<Option<String>, String> {
        let path = dir.join(name);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    };
    let author = read(CASES_FILE)?.ok_or_else(|| format!("{}: no {CASES_FILE}", dir.display()))?;
    let mut cases = parse_cases(CASES_FILE, &author)?;
    if let Some(port) = read(PORT_FILE)? {
        cases.extend(parse_cases(PORT_FILE, &port)?);
    }
    check_unique(&cases)?;
    let family = dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|n| FAMILIES.iter().any(|f| f.name == *n))
        .map(str::to_owned);
    for case in &mut cases {
        case.family = family.clone();
    }
    Ok(cases)
}

/// The `ctx` field of a context (`-` for none), in the order prec, quot, forbid, saved, end,
/// options, opens, grammar; [`parse_ctx`] reads it back.
pub fn ctx_text(ctx: &NativeCtx) -> String {
    let mut items = Vec::new();
    if let Some(n) = ctx.prec {
        items.push(format!("prec={n}"));
    }
    if let Some(n) = ctx.quot {
        items.push(format!("quot={n}"));
    }
    if let Some(tk) = &ctx.forbid {
        items.push(forbid_text(tk));
    }
    if let Some(n) = ctx.saved {
        items.push(format!("saved={n}"));
    }
    if let Some(n) = ctx.end {
        items.push(format!("end={n}"));
    }
    for (name, value) in &ctx.opts {
        items.push(format!("opt:{name}={value}"));
    }
    for ns in &ctx.opens {
        items.push(format!("open={ns}"));
    }
    if ctx.mathlib {
        items.push("grammar=mathlib".to_owned());
    }
    if items.is_empty() {
        "-".to_owned()
    } else {
        items.join(";")
    }
}

/// The line of a case in a case file; [`parse_cases`] reads it back.
pub fn case_line(case: &NativeCase) -> Result<String, String> {
    let input = serde_json::to_string(&case.input).map_err(|e| format!("{}: {e}", case.id))?;
    let fields = [
        case.id.clone(),
        case.covers.join(","),
        case.expr.clone(),
        input,
        case.start.to_string(),
        ctx_text(&case.ctx),
        case.pending.to_string(),
    ];
    if let Some(bad) = fields.iter().find(|f| f.contains('\t') || f.contains('\n')) {
        return Err(format!(
            "{}: a field contains a tab or a newline: {bad:?}",
            case.id
        ));
    }
    Ok(fields.join("\t"))
}

/// Every id occurs once.
pub fn check_unique(cases: &[NativeCase]) -> Result<(), String> {
    let mut seen = std::collections::BTreeMap::new();
    for case in cases {
        if let Some(first) = seen.insert(case.id.as_str(), case.origin.as_str()) {
            return Err(format!(
                "case id {} at {} and {first}",
                case.id, case.origin
            ));
        }
    }
    Ok(())
}
