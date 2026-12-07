//! The library index: the one file that pins every module file.
//!
//! ```text
//! magic "OXLIBIDX" (8 bytes) | format version (u32 LE) | zstd(oxicode(LibraryIndex))
//! ```
//!
//! The index lists every module file with its SHA-256; the SHA-256 of the
//! index file itself is **the pin** of the whole cache (written to
//! `library.pin` beside it). The cache is trusted under that pin, as Lean
//! imports `.olean` files without checking them again (plan D7); `verify`
//! replays it on request.

use oxicode::{Decode, Encode};
use oxilean_export::Meta;

use super::format::{decode, encode};
use super::module::{check_pin, check_version, sha256_hex, CComp, CImport, FORMAT_VERSION};
use crate::error::{LibraryError, LibraryResult};

/// The magic of the index file.
pub const INDEX_MAGIC: [u8; 8] = *b"OXLIBIDX";

/// The index file's name.
pub const INDEX_FILE: &str = "library.idx";

/// The pin file's name.
pub const PIN_FILE: &str = "library.pin";

/// The export header the cache was built from.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CMeta {
    /// Exporter name.
    pub exporter_name: String,
    /// Exporter version.
    pub exporter_version: String,
    /// Lean githash.
    pub lean_githash: String,
    /// Lean version.
    pub lean_version: String,
    /// Format version.
    pub format_version: String,
}

impl CMeta {
    /// From an export header.
    #[must_use]
    pub fn of(m: &Meta) -> Self {
        Self {
            exporter_name: m.exporter_name.clone(),
            exporter_version: m.exporter_version.clone(),
            lean_githash: m.lean_githash.clone(),
            lean_version: m.lean_version.clone(),
            format_version: m.format_version.clone(),
        }
    }

    /// As an export header.
    #[must_use]
    pub fn meta(&self) -> Meta {
        Meta {
            exporter_name: self.exporter_name.clone(),
            exporter_version: self.exporter_version.clone(),
            lean_githash: self.lean_githash.clone(),
            lean_version: self.lean_version.clone(),
            format_version: self.format_version.clone(),
        }
    }
}

/// One module file of the cache.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct ModuleFileEntry {
    /// The module (empty for the file of records without a module).
    pub module: Vec<CComp>,
    /// The environment index (`u32::MAX` for that file).
    pub env_idx: u32,
    /// The file name, relative to the cache directory.
    pub file: String,
    /// The file's SHA-256 (hex).
    pub sha256: String,
    /// The file's size.
    pub bytes: u64,
    /// A `module` file.
    pub is_module: bool,
    /// The imports.
    pub imports: Vec<CImport>,
    /// The module's constant rows.
    pub constants: u32,
    /// The module's declaration records.
    pub decls: u32,
}

/// The source files of the cache, as the dump's manifest pins them.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct SourcePins {
    /// `(path, sha256)` of every file of the dump's `MANIFEST.tsv`.
    pub files: Vec<(String, String)>,
    /// SHA-256 of `MANIFEST.tsv` itself.
    pub manifest_sha256: String,
}

/// Counts recorded when the cache was built.
#[derive(Debug, Clone, Default, PartialEq, Eq, Encode, Decode)]
pub struct CacheCounts {
    /// Declaration records replayed and written.
    pub decl_records: u64,
    /// Constants they introduce.
    pub constants: u64,
    /// Constants whose installed form is a kernel override.
    pub overrides: u64,
    /// Replay verdicts: verified.
    pub verified: u64,
    /// Replay verdicts: unsupported.
    pub unsupported: u64,
    /// Replay verdicts: rejected.
    pub rejected: u64,
}

/// The library index.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct LibraryIndex {
    /// The export header.
    pub meta: CMeta,
    /// The source pins.
    pub source: SourcePins,
    /// The module files, in environment order.
    pub modules: Vec<ModuleFileEntry>,
    /// The file of the records without a module.
    pub global: ModuleFileEntry,
    /// Counts.
    pub counts: CacheCounts,
    /// The writer: `oxilean-library <crate version>`.
    pub producer: String,
    /// Kernel overrides per kind of constant (`induct`, `quot`, `rec`, …),
    /// sorted by kind.
    pub override_counts: Vec<(String, u64)>,
    /// The dump's root module (`Init`, `Std`, ...).
    pub root_module: Vec<CComp>,
    /// The levels whose tables the cache holds (`private`, `exported`,
    /// `server`), in that order.
    pub levels: Vec<String>,
    /// The digest of every file's tables per level, computed by the build
    /// from the dump's table files through a second implementation
    /// ([`crate::table_gate::dump_table_digests`]), which `verify`
    /// recomputes from what the cache serves (`ModuleFile::tables`).
    pub table_digests: Vec<TableDigest>,
}

/// The digest of one file's tables at one level.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct TableDigest {
    /// The cache file (`m0000.oxlib`, …, `global.oxlib`).
    pub file: String,
    /// The level's label.
    pub level: String,
    /// The SHA-256 (hex) of the file's canonical table records
    /// ([`crate::table_gate::canonical_digest`]).
    pub sha256: String,
}

/// Encode an index file.
///
/// # Errors
/// An encoding failure.
pub fn encode_index(index: &LibraryIndex, version: u32) -> LibraryResult<Vec<u8>> {
    let z = oxiarc_zstd::compress_with_level(&encode(index)?, super::module::ZSTD_LEVEL)
        .map_err(|e| LibraryError::Invalid(format!("zstd compress: {e}")))?;
    let mut out = Vec::with_capacity(12 + z.len());
    out.extend_from_slice(&INDEX_MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&z);
    Ok(out)
}

/// Open an index file under a pin: SHA-256 first, then the format version,
/// then the contents.
///
/// # Errors
/// A pin mismatch, another format version, or a malformed file.
pub fn open_index(bytes: &[u8], pin: &str) -> LibraryResult<LibraryIndex> {
    check_pin(bytes, pin, INDEX_FILE)?;
    let rest = check_version(bytes, &INDEX_MAGIC, INDEX_FILE)?;
    let raw = oxiarc_zstd::decompress(rest)
        .map_err(|e| LibraryError::Invalid(format!("{INDEX_FILE}: zstd decompress: {e}")))?;
    decode(&raw)
}

/// The pin of index bytes.
#[must_use]
pub fn pin_of(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

/// The format version this build reads (re-exported for callers of the index).
pub const INDEX_FORMAT_VERSION: u32 = FORMAT_VERSION;
