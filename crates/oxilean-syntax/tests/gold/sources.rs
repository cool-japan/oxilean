//! The sources of the corpus (`MATHLIB4_ROOT`) as Lean parses them.
//!
//! A gold key `Mathlib/…`, `Archive/…`, `Counterexamples/…` names `<MATHLIB4_ROOT>/<key>`; a
//! package key `<pkg>/<path>` names `<MATHLIB4_ROOT>/.lake/packages/<pkg>/<path>`
//! (`gold-full/_FORMAT.txt`, "File keys"). Lean's frontend parses `String.crlfToLf` of the file
//! ([`oxilean_syntax::module::crlf_to_lf`]); gold's byte offsets are offsets into that text.

use super::reader::is_mathlib_key;
use oxilean_syntax::module::crlf_to_lf;
use std::path::{Path, PathBuf};

/// The path of the source of a gold key.
pub fn source_path(mathlib_root: &Path, key: &str) -> PathBuf {
    if is_mathlib_key(key) {
        mathlib_root.join(key)
    } else {
        mathlib_root.join(".lake").join("packages").join(key)
    }
}

/// A source as Lean parses it.
pub struct Source {
    /// The text after `crlfToLf`.
    pub text: String,
    /// Carriage returns in the file on disk.
    pub carriage_returns: usize,
    /// Bytes of the file on disk.
    pub disk_bytes: usize,
}

/// Reads the source of a gold key.
pub fn read_source(mathlib_root: &Path, key: &str) -> Source {
    let path = source_path(mathlib_root, key);
    let disk = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let carriage_returns = disk.bytes().filter(|&b| b == b'\r').count();
    let disk_bytes = disk.len();
    let text = crlf_to_lf(&disk).into_owned();
    Source {
        text,
        carriage_returns,
        disk_bytes,
    }
}
