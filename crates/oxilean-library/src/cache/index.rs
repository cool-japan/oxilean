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
//!
//! *A library over a base* (wave E0 decision D2.5, built in wave E1 step S7a:
//! `Std` over `Init`). Each library has its own cache directory, index and
//! pin. The index of a library that has bases says so in a second record
//! after the first, inside the same compressed payload and so under the same
//! pin:
//!
//! ```text
//! zstd(oxicode(LibraryIndex) ++ oxicode(LayerInfo))
//! ```
//!
//! [`LayerInfo`] names every base by its root module and by the pin of the
//! base's cache, as the dump's `bases.tsv` names it by its manifest. A library
//! without a base has no second record, as its dump has no `bases.tsv`: its
//! index is byte for byte what it was before layered caches existed, so its
//! pin did not change when they came (format 6 either way).

use oxicode::{Decode, Encode};
use oxilean_export::Meta;

use super::format::{decode, decode_prefix, encode};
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

/// One base of a layered library.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct BaseRef {
    /// The base's root module (`Init`).
    pub root_module: Vec<CComp>,
    /// The pin of the base's cache (the SHA-256 of its index file): the
    /// library was built over exactly that cache.
    pub pin: String,
    /// The number of modules of the base (the library's first module has the
    /// environment index of the sum over its bases).
    pub modules: u64,
    /// The SHA-256 of the base dump's `MANIFEST.tsv`, as the library's dump
    /// pins it (`bases.tsv`).
    pub manifest_sha256: String,
}

/// A table of the records without a module that a layered library does not
/// store, because it equals its base's (the process tables: Lean's built-in
/// simprocs and options are the same in every environment of a toolchain).
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct GlobalAsBase {
    /// The level's label.
    pub level: String,
    /// The table's stem (`option`, `builtin_simproc`, …).
    pub table: String,
    /// The number of records.
    pub records: u64,
    /// The SHA-256 (hex) of the table's canonical records
    /// ([`crate::table_gate::canonical_digest`] of the table alone), equal
    /// for the library's dump and for the base's cache.
    pub sha256: String,
}

/// What the index of a library over bases adds: see the module
/// documentation.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct LayerInfo {
    /// The bases, lowest first (the order of `bases.tsv`).
    pub bases: Vec<BaseRef>,
    /// The tables of the records without a module that are stored once, in
    /// the first base's cache ("as the base's").
    pub global_as_base: Vec<GlobalAsBase>,
}

/// Encode an index file.
///
/// # Errors
/// An encoding failure.
pub fn encode_index(index: &LibraryIndex, version: u32) -> LibraryResult<Vec<u8>> {
    encode_layered_index(index, None, version)
}

/// Encode the index file of a library, with its layer record when it has
/// bases.
///
/// # Errors
/// An encoding failure, or a layer record without a base.
pub fn encode_layered_index(
    index: &LibraryIndex,
    layer: Option<&LayerInfo>,
    version: u32,
) -> LibraryResult<Vec<u8>> {
    let mut raw = encode(index)?;
    if let Some(layer) = layer {
        if layer.bases.is_empty() {
            return Err(LibraryError::Invalid(
                "a layer record without a base: a library without a base has none".into(),
            ));
        }
        raw.extend_from_slice(&encode(layer)?);
    }
    let z = oxiarc_zstd::compress_with_level(&raw, super::module::ZSTD_LEVEL)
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
    match open_layered_index(bytes, pin)? {
        (index, None) => Ok(index),
        (_, Some(layer)) => Err(LibraryError::Invalid(format!(
            "{INDEX_FILE}: the index of a library over {} base(s): open it with its layer record",
            layer.bases.len()
        ))),
    }
}

/// Open the index file of any library under a pin, as [`open_index`] does:
/// the index and, for a library over bases, its layer record.
///
/// # Errors
/// A pin mismatch, another format version, or a malformed file.
pub fn open_layered_index(
    bytes: &[u8],
    pin: &str,
) -> LibraryResult<(LibraryIndex, Option<LayerInfo>)> {
    check_pin(bytes, pin, INDEX_FILE)?;
    let rest = check_version(bytes, &INDEX_MAGIC, INDEX_FILE)?;
    let raw = oxiarc_zstd::decompress(rest)
        .map_err(|e| LibraryError::Invalid(format!("{INDEX_FILE}: zstd decompress: {e}")))?;
    let (index, after): (LibraryIndex, &[u8]) = decode_prefix(&raw)?;
    if after.is_empty() {
        return Ok((index, None));
    }
    let layer: LayerInfo = decode(after)?;
    if layer.bases.is_empty() {
        return Err(LibraryError::Invalid(format!(
            "{INDEX_FILE}: a layer record without a base"
        )));
    }
    Ok((index, Some(layer)))
}

/// The pin of index bytes.
#[must_use]
pub fn pin_of(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

/// The format version this build reads (re-exported for callers of the index).
pub const INDEX_FORMAT_VERSION: u32 = FORMAT_VERSION;

#[cfg(test)]
mod tests {
    use super::{
        encode_index, encode_layered_index, open_index, open_layered_index, pin_of, BaseRef, CMeta,
        CacheCounts, GlobalAsBase, LayerInfo, LibraryIndex, ModuleFileEntry, SourcePins,
    };
    use crate::cache::module::{CComp, FORMAT_VERSION};

    fn index() -> LibraryIndex {
        let text = |s: &str| s.to_string();
        LibraryIndex {
            meta: CMeta {
                exporter_name: text("lean4export"),
                exporter_version: text("3.1.0"),
                lean_githash: text("0"),
                lean_version: text("4.37.0-rc1"),
                format_version: text("3.1.0"),
            },
            source: SourcePins {
                files: vec![(text("Std.ndjson"), text("00"))],
                manifest_sha256: text("11"),
            },
            modules: vec![ModuleFileEntry {
                module: vec![CComp::Str(text("Std")), CComp::Str(text("Basic"))],
                env_idx: 678,
                file: text("m0678.oxlib"),
                sha256: text("22"),
                bytes: 9,
                is_module: true,
                imports: Vec::new(),
                constants: 3,
                decls: 2,
            }],
            global: ModuleFileEntry {
                module: Vec::new(),
                env_idx: u32::MAX,
                file: text("global.oxlib"),
                sha256: text("33"),
                bytes: 1,
                is_module: false,
                imports: Vec::new(),
                constants: 0,
                decls: 0,
            },
            counts: CacheCounts::default(),
            producer: text("oxilean-library test"),
            override_counts: Vec::new(),
            root_module: vec![CComp::Str(text("Std"))],
            levels: vec![text("private"), text("exported"), text("server")],
            table_digests: Vec::new(),
        }
    }

    fn layer() -> LayerInfo {
        LayerInfo {
            bases: vec![BaseRef {
                root_module: vec![CComp::Str("Init".to_string())],
                pin: "ab".repeat(32),
                modules: 678,
                manifest_sha256: "cd".repeat(32),
            }],
            global_as_base: vec![GlobalAsBase {
                level: "private".to_string(),
                table: "option".to_string(),
                records: 700,
                sha256: "ef".repeat(32),
            }],
        }
    }

    /// A library without a base: the index file is what it was before the
    /// layer record existed (the same bytes from both encoders), and it
    /// opens without one.
    #[test]
    fn an_index_without_a_base_has_no_layer_record() {
        let index = index();
        let bytes = encode_index(&index, FORMAT_VERSION).expect("encode");
        let same = encode_layered_index(&index, None, FORMAT_VERSION).expect("encode");
        assert_eq!(bytes, same);
        let pin = pin_of(&bytes);
        assert_eq!(open_index(&bytes, &pin).expect("open"), index);
        let (back, none) = open_layered_index(&bytes, &pin).expect("open");
        assert_eq!(back, index);
        assert!(none.is_none());
    }

    /// A library over a base: the layer record follows the index, comes
    /// back as written, changes the pin, and the opener of a single library
    /// refuses the file; a layer record without a base is not written.
    #[test]
    fn a_layered_index_round_trips_and_is_refused_as_a_single_library() {
        let (index, layer) = (index(), layer());
        let bytes = encode_layered_index(&index, Some(&layer), FORMAT_VERSION).expect("encode");
        let pin = pin_of(&bytes);
        let (back, got) = open_layered_index(&bytes, &pin).expect("open");
        assert_eq!(back, index);
        assert_eq!(got.as_ref(), Some(&layer));
        let plain = encode_index(&index, FORMAT_VERSION).expect("encode");
        assert_ne!(pin_of(&plain), pin);
        let refused = open_index(&bytes, &pin).expect_err("a layered index");
        assert!(refused.to_string().contains("1 base(s)"), "{refused}");
        // another base pin is another index, and so another pin
        let mut other = layer.clone();
        other.bases[0].pin = "00".repeat(32);
        let other_bytes =
            encode_layered_index(&index, Some(&other), FORMAT_VERSION).expect("encode");
        assert_ne!(pin_of(&other_bytes), pin);
        assert!(open_layered_index(&other_bytes, &pin).is_err());
        let empty = LayerInfo {
            bases: Vec::new(),
            global_as_base: Vec::new(),
        };
        assert!(encode_layered_index(&index, Some(&empty), FORMAT_VERSION).is_err());
    }
}
