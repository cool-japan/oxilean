//! Helpers of the `canon` tests: the environment, a minimal streaming reader of gold records,
//! the gate on names (gate 2 of the track) and a deliberately wrong name reader for gate 4.
#![allow(dead_code)]

use oxilean_syntax::canon::{IdentReading, KindReading, NameSource};
use oxilean_syntax::name::{Name, NameComponent, NameError};
use oxilean_syntax::syntax::{kinds, Syntax};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The gold dump (see the crate documentation).
pub const ENV_GOLD_ROOT: &str = "OXILEAN_GOLD_ROOT";
/// Where long tests write their reports.
pub const ENV_OUT: &str = "OXILEAN_SYNTAX_OUT";
/// A real Lean binary of the pinned version.
pub const ENV_LEAN_BIN: &str = "OXILEAN_LEAN_BIN";

/// The value of a path variable, or `None` with a note on standard error.
pub fn env_path(var: &str) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => {
            eprintln!("skipped: {var} is not set");
            None
        }
    }
}

/// The value of a path variable an **ignored** gate needs: it fails without it (W8 leftovers,
/// L2), so a gate run without its data is never a pass.
pub fn required_path(var: &str) -> PathBuf {
    env_path(var).unwrap_or_else(|| panic!("{var} is not set: this ignored gate needs it"))
}

/// The report directory: `OXILEAN_SYNTAX_OUT`, or a directory below the system's temporary
/// directory. Created if needed.
pub fn out_dir() -> PathBuf {
    let dir = match std::env::var_os(ENV_OUT) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => std::env::temp_dir().join("oxilean-syntax-canon"),
    };
    std::fs::create_dir_all(&dir)
        .unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    dir
}

/// Every record file of the gold dump (`.jsonl` below the root, directories whose name starts
/// with `_` skipped), sorted. Only paths are held, never contents.
pub fn gold_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()));
        for entry in entries {
            let entry = entry.expect("a directory entry");
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let kind = entry.file_type().expect("a file type");
            if kind.is_dir() {
                if !name.starts_with('_') {
                    dirs.push(path);
                }
            } else if name.ends_with(".jsonl") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// The fields of a gold record this track needs; every other field is ignored.
#[derive(Deserialize)]
struct MinimalRecord {
    #[serde(rename = "type")]
    record_type: String,
    #[serde(default)]
    tree: Option<String>,
    #[serde(default)]
    header_tree: Option<String>,
}

/// One tree of a gold file.
pub struct GoldTree {
    /// 1-based line number in the file.
    pub line: usize,
    /// `true` for the `header_tree` of the header record.
    pub is_header: bool,
    /// The canonical text.
    pub text: String,
}

/// The trees of one gold file, in order: the header tree (line 1), then the tree of every
/// command. A record without its tree is an error.
pub fn gold_trees(path: &Path) -> Result<Vec<GoldTree>, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut trees = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let record: MinimalRecord = serde_json::from_str(line)
            .map_err(|e| format!("{}:{}: {e}", path.display(), index + 1))?;
        let (is_header, text) = match record.record_type.as_str() {
            "header" => (true, record.header_tree),
            "cmd" => (false, record.tree),
            other => {
                return Err(format!(
                    "{}:{}: record type {other}",
                    path.display(),
                    index + 1
                ))
            }
        };
        let text = text.ok_or_else(|| format!("{}:{}: no tree", path.display(), index + 1))?;
        trees.push(GoldTree {
            line: index + 1,
            is_header,
            text,
        });
    }
    Ok(trees)
}

/// A deliberately wrong name reader: kinds and identifiers kept as opaque strings (one
/// component holding the whole text). Paired with [`print_opaque`] it round-trips every text,
/// which is why the round trip alone is no gate on names (review-modes F8).
pub struct OpaqueNames;

impl NameSource for OpaqueNames {
    fn kind(&self, text: &str) -> Result<KindReading, NameError> {
        Ok(KindReading {
            name: Name::mk_simple(text),
            doubt: None,
        })
    }

    fn ident(&self, text: &str) -> Result<IdentReading, NameError> {
        Ok(IdentReading {
            raw: text.into(),
            val: Name::mk_simple(text),
            doubt: None,
        })
    }
}

/// The printer that matches [`OpaqueNames`]: names written without escaping.
pub fn print_opaque(stx: &Syntax) -> String {
    fn go(out: &mut String, stx: &Syntax) {
        match stx {
            Syntax::Missing => out.push_str("<missing>"),
            Syntax::Atom(atom) => oxilean_syntax::canon::print::push_atom(out, &atom.val),
            Syntax::Ident(id) => {
                if id.raw_val.is_empty() {
                    out.push_str(&id.val.to_string_with(false));
                } else {
                    out.push_str(&id.raw_val);
                }
            }
            Syntax::Node(node) => {
                let null = node.kind == *kinds::null();
                if null {
                    out.push('[');
                } else {
                    out.push('(');
                    out.push_str(&node.kind.to_string_with(false));
                }
                for (i, child) in node.args.iter().enumerate() {
                    if !null || i > 0 {
                        out.push(' ');
                    }
                    go(out, child);
                }
                out.push(if null { ']' } else { ')' });
            }
        }
    }
    let mut out = String::new();
    go(&mut out, stx);
    out
}

/// A name source that records every text it is asked about and the reading it gave, so that
/// the gate on names checks exactly what the tree reader used.
pub struct Recording<'a> {
    inner: &'a dyn NameSource,
    pub kinds: RefCell<HashMap<String, KindReading>>,
    pub idents: RefCell<HashMap<String, IdentReading>>,
}

impl<'a> Recording<'a> {
    pub fn new(inner: &'a dyn NameSource) -> Recording<'a> {
        Recording {
            inner,
            kinds: RefCell::new(HashMap::new()),
            idents: RefCell::new(HashMap::new()),
        }
    }
}

impl NameSource for Recording<'_> {
    fn kind(&self, text: &str) -> Result<KindReading, NameError> {
        let reading = self.inner.kind(text)?;
        self.kinds
            .borrow_mut()
            .entry(text.to_owned())
            .or_insert_with(|| reading.clone());
        Ok(reading)
    }

    fn ident(&self, text: &str) -> Result<IdentReading, NameError> {
        if let Some(reading) = self.idents.borrow().get(text) {
            return Ok(reading.clone());
        }
        let reading = self.inner.ident(text)?;
        self.idents
            .borrow_mut()
            .insert(text.to_owned(), reading.clone());
        Ok(reading)
    }
}

/// Gate 2 for a node kind: the name the reader built for the text
///
/// 1. printed with Lean's `Name.toString` (`Display`) is the text,
/// 2. is the reading of the text by `Name::from_display` (the inverse of `Display` that splits
///    at dots and takes `«…»` as one component), and
/// 3. is determined by the text (no doubt).
///
/// Point 2 matters: a one-component name holding the whole text `«term_+_»` also prints as the
/// text, because `Name.toString` cannot escape a component that contains `»`. That `Display` of
/// these names is Lean's `toString` is checked against real Lean by `tests/canon_lean.rs`.
pub fn kind_passes(text: &str, reading: &KindReading) -> bool {
    reading.doubt.is_none()
        && reading.name.to_string() == text
        && Name::from_display(text).is_ok_and(|n| n == reading.name)
}

/// Gate 2 for an identifier with raw text `text` (the gold printer writes the raw text, not
/// `toString val`; see `identText`). The reading passes when
///
/// 1. the text is a complete identifier of Lean's source grammar (no doubt), the raw text is
///    kept, and every component of the value is a string component (identifiers have no
///    numeric components);
/// 2. the value is what Lean's `Name.toString` reader gives for the text
///    (`Name::from_display(text) == val`): the text is a `toString` form of the value, possibly
///    with guillemets that `toString` would not write;
/// 3. `toString` of the value reads back to the value (`display_round_trips`).
///
/// The value itself is checked against Lean's `identFn` by `tests/canon_lean.rs`.
pub fn ident_passes(text: &str, reading: &IdentReading) -> bool {
    reading.doubt.is_none()
        && &*reading.raw == text
        && reading
            .val
            .components()
            .iter()
            .all(|c| matches!(c, NameComponent::Str(_)))
        && Name::from_display(text).is_ok_and(|n| n == reading.val)
        && reading.val.display_round_trips()
}

/// Whether `Name.toString` changes the text of `name` by escaping.
pub fn needs_escaping(name: &Name) -> bool {
    name.to_string() != name.to_string_with(false)
}
