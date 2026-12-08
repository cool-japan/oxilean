//! **The toolchain's declarations as shipped data** (`data/core.decls.txt`): every constant of
//! every toolchain module with its `protected` and `exported` flags, and the aliases `export`
//! adds, in a compact line format.
//!
//! The source is the grammar dump's pair of side files `core.declnames.tsv` and
//! `core.exports.jsonl` (`grammardump decls --import Lean,Lake --tag core`, see
//! [`crate::grammar`]): 233,739 constants, 18.8 MB as a table. Name resolution of a file
//! (`open X (a)`, `hiding`, `renaming`, `export`, `env.contains`) needs them for the modules whose
//! data the file loads ([`crate::env::decls`]). [`encode`] turns the two side files into the
//! shipped text, [`decode`] reads it back into [`ModuleDecls`]; the test
//! `tests/frontend_header_gold.rs` regenerates the shipped file from the dump and compares it byte
//! for byte.
//!
//! # Format (version 1)
//!
//! ```text
//! oxilean-decls 1
//! M\t<module>
//! <shared>\t<protected><exported>\t<rest>
//! E\t<alias>\t<target>
//! ```
//!
//! After the first line, a `M` line starts the block of a module (modules in the dump's order,
//! `env.header.moduleNames`). Each constant line is front-coded against the previous constant
//! line of the same block (the constants of a block are sorted by their text, byte order):
//! `<shared>` is the number of leading bytes of the previous name text the name starts with (on a
//! character boundary), `<rest>` the remaining text; the two flag digits are `1` or `0`. An `E`
//! line is an `export` alias of the module (`aliasExtension` entries, in the dump's order). A name
//! text is the dump's field: `Name.toString` when the reader of [`Name::from_display`] reads it
//! back, else the JSON array of the components.
//!
//! ```
//! use oxilean_syntax::frontend::decls::{decode, encode};
//! let tsv = "name\tmodule\tprotected\texported\nNat.add\tInit.Prelude\t0\t1\nNat.add_comm\tInit.Prelude\t0\t1\n";
//! let exports = r#"{"type":"export","module":"Init.Prelude","alias":"true","target":"Bool.true"}"#;
//! let text = encode(tsv, exports).expect("encodes");
//! assert_eq!(text, "oxilean-decls 1\nM\tInit.Prelude\n0\t01\tNat.add\n7\t01\t_comm\nE\ttrue\tBool.true\n");
//! let decls = decode(&text).expect("decodes");
//! assert_eq!(decls.len(), 2);
//! assert_eq!(decls.alias_count(), 1);
//! ```

use super::FrontendError;
use crate::env::decls::DeclFlags;
use crate::env::ModuleDecls;
use crate::name::Name;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The first line of the format.
pub const MAGIC: &str = "oxilean-decls 1";

#[derive(Deserialize)]
struct ExportLine {
    module: Name,
    alias: Name,
    target: Name,
}

/// A name field of the dump (display text, or the JSON array of the components).
pub fn read_name_field(text: &str) -> Result<Name, FrontendError> {
    if text.starts_with('[') {
        if let Ok(name) = serde_json::from_str::<Name>(text) {
            return Ok(name);
        }
    }
    Name::from_display(text).map_err(|e| FrontendError::Data(format!("name {text:?}: {e:?}")))
}

/// The number of leading bytes `a` and `b` share, ending on a character boundary of both.
fn shared_prefix(a: &str, b: &str) -> usize {
    let mut n = 0;
    for ((i, ca), cb) in a.char_indices().zip(b.chars()) {
        if ca != cb {
            return i;
        }
        n = i + ca.len_utf8();
    }
    n
}

/// One module's block while encoding: its constants (text → flags) and its export lines.
#[derive(Default)]
struct Block {
    consts: BTreeMap<String, (bool, bool)>,
    exports: Vec<(String, String)>,
}

/// The shipped text from the dump's `core.declnames.tsv` (with its header line) and
/// `core.exports.jsonl`. Modules keep the order of their first appearance in the table, then
/// modules that have only exports in the order of the exports file.
pub fn encode(declnames_tsv: &str, exports_jsonl: &str) -> Result<String, FrontendError> {
    let mut order: Vec<String> = Vec::new();
    let mut blocks: BTreeMap<String, Block> = BTreeMap::new();
    for (i, line) in declnames_tsv.lines().enumerate().skip(1) {
        if line.is_empty() {
            continue;
        }
        let mut f = line.split('\t');
        let (Some(name), Some(module), Some(protected), Some(exported), None) =
            (f.next(), f.next(), f.next(), f.next(), f.next())
        else {
            return Err(FrontendError::Data(format!(
                "declnames line {}: {line:?}",
                i + 1
            )));
        };
        let flag = |s: &str| match s {
            "1" => Ok(true),
            "0" => Ok(false),
            other => Err(FrontendError::Data(format!(
                "declnames line {}: flag {other:?}",
                i + 1
            ))),
        };
        let flags = (flag(protected)?, flag(exported)?);
        if !blocks.contains_key(module) {
            order.push(module.to_owned());
        }
        let block = blocks.entry(module.to_owned()).or_default();
        // A constant listed twice in one module keeps its first flags (the reader's rule).
        block.consts.entry(name.to_owned()).or_insert(flags);
    }
    for (i, line) in exports_jsonl.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let rec: ExportLine = serde_json::from_str(line)
            .map_err(|e| FrontendError::Data(format!("exports line {}: {e}", i + 1)))?;
        let module = rec.module.to_string();
        if !blocks.contains_key(&module) {
            order.push(module.clone());
        }
        let field = |n: &Name| -> Result<String, FrontendError> {
            let text = n.to_string();
            if read_name_field(&text).ok().as_ref() == Some(n) {
                Ok(text)
            } else {
                serde_json::to_string(n).map_err(|e| FrontendError::Data(e.to_string()))
            }
        };
        let alias = field(&rec.alias)?;
        let target = field(&rec.target)?;
        blocks
            .entry(module)
            .or_default()
            .exports
            .push((alias, target));
    }
    let mut out = String::with_capacity(declnames_tsv.len() / 4);
    out.push_str(MAGIC);
    out.push('\n');
    for module in &order {
        let Some(block) = blocks.get(module) else {
            continue;
        };
        let _ = writeln!(out, "M\t{module}");
        let mut previous = "";
        for (name, (protected, exported)) in &block.consts {
            let shared = shared_prefix(previous, name);
            let _ = writeln!(
                out,
                "{shared}\t{}{}\t{}",
                u8::from(*protected),
                u8::from(*exported),
                &name[shared..]
            );
            previous = name;
        }
        for (alias, target) in &block.exports {
            let _ = writeln!(out, "E\t{alias}\t{target}");
        }
    }
    Ok(out)
}

/// Reads the shipped text into the per-module index of [`crate::env::decls`].
pub fn decode(text: &str) -> Result<ModuleDecls, FrontendError> {
    let mut lines = text.lines().enumerate();
    match lines.next() {
        Some((_, MAGIC)) => {}
        other => {
            return Err(FrontendError::Data(format!(
                "decls: first line {:?}, expected {MAGIC:?}",
                other.map(|(_, l)| l)
            )))
        }
    }
    let mut out = ModuleDecls::new();
    let mut module: Option<u32> = None;
    let mut previous = String::new();
    let bad = |i: usize, line: &str| FrontendError::Data(format!("decls line {}: {line:?}", i + 1));
    for (i, line) in lines {
        if line.is_empty() {
            continue;
        }
        let mut f = line.splitn(3, '\t');
        let (Some(first), Some(second), Some(third)) = (f.next(), f.next(), f.next()) else {
            if let Some(name) = line.strip_prefix("M\t") {
                module = Some(out.intern(&read_name_field(name)?));
                previous.clear();
                continue;
            }
            return Err(bad(i, line));
        };
        if first == "M" {
            return Err(bad(i, line));
        }
        let Some(m) = module else {
            return Err(bad(i, line));
        };
        if first == "E" {
            out.add_alias(m, read_name_field(second)?, read_name_field(third)?);
            continue;
        }
        let shared: usize = first.parse().map_err(|_| bad(i, line))?;
        if shared > previous.len() || !previous.is_char_boundary(shared) {
            return Err(bad(i, line));
        }
        let flags = match second.as_bytes() {
            [p @ (b'0' | b'1'), x @ (b'0' | b'1')] => DeclFlags {
                protected: *p == b'1',
                exported: *x == b'1',
            },
            _ => return Err(bad(i, line)),
        };
        previous.truncate(shared);
        previous.push_str(third);
        out.add_const(m, read_name_field(&previous)?, flags);
    }
    Ok(out)
}
