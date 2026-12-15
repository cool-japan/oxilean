//! One module's cache file: layout, pins, and lazy decoding.
//!
//! ```text
//! magic "OXLIBMOD" (8 bytes) | format version (u32 LE)
//! | head length (u64 LE) | head: zstd(oxicode(ModuleHead))
//! | body length (u64 LE) | body: zstd(oxicode(ModuleBody))
//! ```
//!
//! A file is accepted only when (1) its SHA-256 is the pin the library index
//! records for it, checked on the raw bytes before anything is decompressed,
//! and (2) its format version is [`FORMAT_VERSION`], checked before the head is
//! decoded. The **head** (the module's names, levels, constant index and
//! declaration index) is decoded when the file is opened; the **body** (its
//! expression and declaration records, each encoded on its own, the kernel
//! overrides, the tables) is decompressed at the first lookup that needs it,
//! and a declaration's records are decoded only when one of its constants is
//! looked up ([`ModuleFile::decode_decl`]).

use std::collections::{BTreeSet, HashMap};

use oxicode::{Decode, Encode};
use oxilean_export::{materialize, ExportDecl, Limits, Meta, Position, RecordStore};
use oxilean_kernel::ConstantInfo;
use sha2::{Digest, Sha256};

use super::format::{
    decl_rec, decode, encode, expr_rec, level_rec, name_rec, CDecl, CExpr, CLevel, CName,
};
use crate::dump::DumpLevel;
use crate::error::{LibraryError, LibraryResult};
use crate::tables::common::{ConstKind, Exclusion};
use crate::tables::types::ValueVisibility;
use crate::tables::TableSet;

/// The cache format version this build writes and reads. Version 0 is never
/// written: a file that says 0 is refused like any other version.
///
/// The rule (gatekeeper GK-18): any change of what the builder writes for the
/// same dump — a field, the order of fields, the encoding configuration
/// ([`super::format::CACHE_CONFIG`]), the kernel terms of the overrides —
/// bumps this number. Version 2 (2026-12-06): the index records its producer
/// and the override counts per kind. Version 3 (2026-12-06): a table equal at
/// both levels is stored once (`ModuleBody::exported_same`). Version 4
/// (2026-12-07): the server level's tables (`ModuleBody::tables_server`,
/// `ModuleBody::server_same`), the four tables of gatekeeper GK-8's reader
/// survey, and the index records the root module, the levels it holds and a
/// digest of every module's tables per level (`LibraryIndex::table_digests`).
/// Version 5 (2026-12-07): every module's own copy of a constant that has
/// rows in several modules (`ModuleBody::copies`, `ConstEntry::copy`;
/// gatekeeper GK-6 (2)), which the loader resolves as Lean's
/// `resolveImportedEntry` does. Version 6 (2026-12-08, wave E1 G11): the
/// installed `isProp` bit of every inductive type (`DeclEntry::props`; it is
/// not one of Lean's fields, so no record carries it, and the replay installs
/// the kernel's constants, which equal their records on Lean's fields: no
/// override rows, and `OverrideRec` lost its `is_prop`), and
/// `deprecated_syntax_replacement.declName` is optional (gatekeeper A9).
pub const FORMAT_VERSION: u32 = 6;

/// The magic of a module file.
pub const MODULE_MAGIC: [u8; 8] = *b"OXLIBMOD";

/// The zstd level of the cache.
pub const ZSTD_LEVEL: i32 = 9;

/// A name component of a module name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Encode, Decode)]
pub enum CComp {
    /// A string component.
    Str(String),
    /// A numeric component.
    Num(u64),
}

/// A module import.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CImport {
    /// The imported module.
    pub module: Vec<CComp>,
    /// `public import`.
    pub public: bool,
    /// `meta import`.
    pub meta: bool,
    /// `import all`.
    pub all: bool,
}

/// What the exported level says of a constant row (`visibility`, RECORDS 5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub struct VisEntry {
    /// The module's exported part has the name.
    pub visible: bool,
    /// The value's visibility.
    pub value: ValueVisibility,
    /// The kind at the exported level.
    pub exported_kind: Option<ConstKind>,
}

/// Where a constant's declaration record is: a module file (by environment
/// index) and a declaration slot of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode)]
pub struct RecordLoc {
    /// The environment index of the module whose file holds the record.
    pub env_idx: u32,
    /// The declaration slot in that file.
    pub slot: u32,
}

/// Where the record of a constant row is.
///
/// The library's own records are named by a place ([`RecordLoc`]); a record of
/// a base library is never named by a place: a module file holds no slot and no
/// environment index of another library's file (wave E0, decision D2.5). A row
/// whose name a base owns is in the third state and carries the module's own
/// copy ([`ConstEntry::copy`], from the layered dump's `constant_copy` row),
/// and which copy an environment keeps is Lean's import rule
/// ([`crate::resolve`]) over the libraries of the session.
///
/// The first two states are encoded as `Option<RecordLoc>` was before the third
/// existed (variant index 0 and 1 as one byte each, then the place): a cache of
/// a library without a base has the bytes it had (test
/// `holder_is_encoded_as_the_option_it_was`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode)]
pub enum Holder {
    /// The constant is excluded: the library has no record of it.
    Excluded,
    /// A record of this library.
    Record(RecordLoc),
    /// A record of a base library, found by the constant's name.
    Base,
}

impl Holder {
    /// Whether the row's constant is excluded.
    #[must_use]
    pub fn is_excluded(self) -> bool {
        self == Self::Excluded
    }

    /// The place of the record, when this library holds it.
    #[must_use]
    pub fn record(self) -> Option<RecordLoc> {
        match self {
            Self::Record(loc) => Some(loc),
            Self::Excluded | Self::Base => None,
        }
    }

    /// Whether a base library holds the record.
    #[must_use]
    pub fn in_base(self) -> bool {
        self == Self::Base
    }
}

/// One `constant` row of the module, with its declaration slot and its
/// exported-level visibility.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct ConstEntry {
    /// The constant (a name index of the module's pool).
    pub name: u32,
    /// The row's position in `constNames`.
    pub pos: u32,
    /// The kind.
    pub kind: ConstKind,
    /// This module is the first that has the name.
    pub first: bool,
    /// Why the constant is not exported, if it is not.
    pub excluded: Option<Exclusion>,
    /// The slot of the declaration record that introduces it, when this
    /// module holds that record (first and not excluded).
    pub decl: Option<u32>,
    /// The exported-level visibility.
    pub vis: Option<VisEntry>,
    /// `isUnsafe` of the axiom the constant would become at the exported
    /// level (see [`crate::exported::PrivateShape`]); `false` without a
    /// declaration record.
    pub unsafe_as_axiom: bool,
    /// Where the constant's record is (this module for the first row; the
    /// first module for a theorem several modules declare; a base library
    /// for a name a base owns).
    pub holder: Holder,
    /// For a constant that has rows in several modules (a theorem realized
    /// in several modules): the index in [`ModuleBody::copies`] of this
    /// module's own copy (`ModuleData.constants[k]`, the dump's
    /// `constant_copy` row), which may differ from the record the export
    /// holds. `None` for a constant with one row.
    pub copy: Option<u32>,
}

/// One declaration record of the module.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct DeclEntry {
    /// The record's index among the export's declaration records (the
    /// export is dependency-first, so a replay goes by this order).
    pub seq: u32,
    /// The names it introduces (name indices of the module's pool).
    pub names: Vec<u32>,
    /// The installed `isProp` of each inductive type the record introduces,
    /// in the record's order (empty for any other record). `isProp` is not
    /// one of Lean's fields: the kernel computes it (`normalizes_to_zero` of
    /// the type's result level), the build stores it, the decoder sets it.
    pub props: Vec<bool>,
}

/// The eager part of a module file.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct ModuleHead {
    /// The module (empty for the file of the records that belong to no module).
    pub module: Vec<CComp>,
    /// The environment index (`u32::MAX` for that file).
    pub env_idx: u32,
    /// A `module` file.
    pub is_module: bool,
    /// The imports, in `.olean` order.
    pub imports: Vec<CImport>,
    /// The name pool (index `k + 1` is `names[k]`).
    pub names: Vec<CName>,
    /// The level pool (index `k + 1` is `levels[k]`).
    pub levels: Vec<CLevel>,
    /// The size of the expression pool.
    pub expr_count: u32,
    /// The declaration records.
    pub decls: Vec<DeclEntry>,
    /// The constant rows.
    pub consts: Vec<ConstEntry>,
    /// The number of kernel overrides.
    pub override_count: u32,
}

/// A constant whose checked form is not, on Lean's fields, what its record
/// materializes to (see [`crate::build`]): the declaration as the kernel
/// installed it. A build of Lean's libraries has none.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct OverrideRec {
    /// The constant (a name index of the module's pool).
    pub name: u32,
    /// The installed declaration, as a one-constant record.
    pub decl: CDecl,
}

/// The lazily decompressed part of a module file.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct ModuleBody {
    /// `expr_offsets[k]..expr_offsets[k + 1]` of `expr_bytes` is expression `k`.
    pub expr_offsets: Vec<u32>,
    /// The encoded expression records.
    pub expr_bytes: Vec<u8>,
    /// `decl_offsets[k]..decl_offsets[k + 1]` of `decl_bytes` is declaration `k`.
    pub decl_offsets: Vec<u32>,
    /// The encoded declaration records.
    pub decl_bytes: Vec<u8>,
    /// The kernel overrides.
    pub overrides: Vec<OverrideRec>,
    /// The module's private-level table records (encoded [`TableSet`]).
    pub tables_private: Vec<u8>,
    /// The module's exported-level table records (encoded [`TableSet`]),
    /// without the tables listed in `exported_same`.
    pub tables_exported: Vec<u8>,
    /// The tables (by their position in [`crate::tables::TableId::ALL`]) whose
    /// exported records equal the private ones, stored once in
    /// `tables_private` (gatekeeper GK-19 (a)).
    pub exported_same: Vec<u16>,
    /// The module's server-level table records (encoded [`TableSet`]),
    /// without the tables listed in `server_same` (gatekeeper GK-9).
    pub tables_server: Vec<u8>,
    /// The tables whose server records equal another level's, stored once:
    /// (position in [`crate::tables::TableId::ALL`], the level they are
    /// stored at: [`SAME_AS_PRIVATE`] or [`SAME_AS_EXPORTED`]).
    pub server_same: Vec<(u16, u8)>,
    /// The module's own copies of constants that have rows in several
    /// modules, as one-constant records of the module's pools (private
    /// level; see [`ConstEntry::copy`]).
    pub copies: Vec<CDecl>,
}

/// `ModuleBody::server_same`: the table is stored in `tables_private`.
pub const SAME_AS_PRIVATE: u8 = 0;
/// `ModuleBody::server_same`: the table is stored at the exported level.
pub const SAME_AS_EXPORTED: u8 = 1;

/// The SHA-256 of bytes, as lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn zstd(bytes: &[u8]) -> LibraryResult<Vec<u8>> {
    oxiarc_zstd::compress_with_level(bytes, ZSTD_LEVEL)
        .map_err(|e| LibraryError::Invalid(format!("zstd compress: {e}")))
}

fn unzstd(bytes: &[u8], file: &str) -> LibraryResult<Vec<u8>> {
    oxiarc_zstd::decompress(bytes)
        .map_err(|e| LibraryError::Invalid(format!("{file}: zstd decompress: {e}")))
}

/// Encode a module file.
///
/// # Errors
/// An encoding or compression failure.
pub fn encode_module_file(
    head: &ModuleHead,
    body: &ModuleBody,
    version: u32,
) -> LibraryResult<Vec<u8>> {
    let head_z = zstd(&encode(head)?)?;
    let body_z = zstd(&encode(body)?)?;
    let mut out = Vec::with_capacity(28 + head_z.len() + body_z.len());
    out.extend_from_slice(&MODULE_MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(head_z.len() as u64).to_le_bytes());
    out.extend_from_slice(&head_z);
    out.extend_from_slice(&(body_z.len() as u64).to_le_bytes());
    out.extend_from_slice(&body_z);
    Ok(out)
}

/// Check the magic and the format version of a cache file and return the
/// bytes after them. Called only after the file's SHA-256 matched its pin.
///
/// # Errors
/// Another magic, or another format version.
pub fn check_version<'b>(bytes: &'b [u8], magic: &[u8; 8], file: &str) -> LibraryResult<&'b [u8]> {
    if bytes.len() < 12 || &bytes[..8] != magic {
        return Err(LibraryError::Invalid(format!(
            "{file}: not a cache file of this kind"
        )));
    }
    let mut v = [0u8; 4];
    v.copy_from_slice(&bytes[8..12]);
    let found = u32::from_le_bytes(v);
    if found != FORMAT_VERSION {
        return Err(LibraryError::FormatVersion {
            file: file.to_string(),
            found,
            expected: FORMAT_VERSION,
        });
    }
    Ok(&bytes[12..])
}

/// Split a length-prefixed section off the front of `bytes`.
fn section<'b>(bytes: &'b [u8], file: &str) -> LibraryResult<(&'b [u8], &'b [u8])> {
    if bytes.len() < 8 {
        return Err(LibraryError::Invalid(format!("{file}: truncated")));
    }
    let mut l = [0u8; 8];
    l.copy_from_slice(&bytes[..8]);
    let len = usize::try_from(u64::from_le_bytes(l))
        .map_err(|_| LibraryError::Invalid(format!("{file}: section too large")))?;
    let rest = &bytes[8..];
    if rest.len() < len {
        return Err(LibraryError::Invalid(format!("{file}: truncated section")));
    }
    Ok((&rest[..len], &rest[len..]))
}

/// The SHA-256 check every cache file goes through first.
///
/// # Errors
/// [`LibraryError::PinMismatch`].
pub fn check_pin(bytes: &[u8], expected: &str, file: &str) -> LibraryResult<()> {
    let actual = sha256_hex(bytes);
    if actual != expected {
        return Err(LibraryError::PinMismatch {
            file: file.to_string(),
            expected: expected.to_string(),
            actual,
        });
    }
    Ok(())
}

/// An opened module file: its head decoded, its body still compressed until
/// the first lookup that needs it.
#[derive(Debug)]
pub struct ModuleFile {
    /// The file's label (for messages).
    pub label: String,
    /// The head.
    pub head: ModuleHead,
    body_z: Vec<u8>,
    body: Option<ModuleBody>,
}

impl ModuleFile {
    /// Open a module file: pin, version, head.
    ///
    /// # Errors
    /// A pin mismatch, another format version, or a malformed file.
    pub fn open(bytes: &[u8], expected_sha256: &str, label: &str) -> LibraryResult<Self> {
        check_pin(bytes, expected_sha256, label)?;
        let rest = check_version(bytes, &MODULE_MAGIC, label)?;
        let (head_z, rest) = section(rest, label)?;
        let (body_z, rest) = section(rest, label)?;
        if !rest.is_empty() {
            return Err(LibraryError::Invalid(format!("{label}: trailing bytes")));
        }
        let head: ModuleHead = decode(&unzstd(head_z, label)?)?;
        Ok(Self {
            label: label.to_string(),
            head,
            body_z: body_z.to_vec(),
            body: None,
        })
    }

    /// Whether the body has been decompressed.
    #[must_use]
    pub fn body_loaded(&self) -> bool {
        self.body.is_some()
    }

    /// The body, decompressed and decoded at the first call.
    ///
    /// # Errors
    /// A malformed body.
    pub fn body(&mut self) -> LibraryResult<&ModuleBody> {
        if self.body.is_none() {
            let body: ModuleBody = decode(&unzstd(&self.body_z, &self.label)?)?;
            if body.expr_offsets.len() != self.head.expr_count as usize + 1
                || body.decl_offsets.len() != self.head.decls.len() + 1
            {
                return Err(LibraryError::Invalid(format!(
                    "{}: body does not match its head",
                    self.label
                )));
            }
            self.body = Some(body);
            self.body_z = Vec::new();
        }
        self.body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))
    }

    /// The module's table records of a level.
    ///
    /// # Errors
    /// A malformed body.
    pub fn tables(&mut self, level: DumpLevel) -> LibraryResult<TableSet> {
        let label = self.label.clone();
        let body = self.body()?;
        let table_of = |k: u16| {
            crate::tables::TableId::ALL
                .get(usize::from(k))
                .copied()
                .ok_or_else(|| LibraryError::Invalid(format!("{label}: table {k} out of range")))
        };
        let exported_set = |body: &ModuleBody| -> LibraryResult<TableSet> {
            let mut set: TableSet = decode(&body.tables_exported)?;
            if !body.exported_same.is_empty() {
                let private: TableSet = decode(&body.tables_private)?;
                for &k in &body.exported_same {
                    set.copy_table_from(&private, table_of(k)?);
                }
            }
            Ok(set)
        };
        match level {
            DumpLevel::Private => decode(&body.tables_private),
            DumpLevel::Exported => exported_set(body),
            DumpLevel::Server => {
                let mut set: TableSet = decode(&body.tables_server)?;
                if !body.server_same.is_empty() {
                    let private: TableSet = decode(&body.tables_private)?;
                    let exported = exported_set(body)?;
                    for &(k, from) in &body.server_same {
                        let src = match from {
                            SAME_AS_PRIVATE => &private,
                            SAME_AS_EXPORTED => &exported,
                            other => {
                                return Err(LibraryError::Invalid(format!(
                                    "{label}: table {k} stored at an unknown level {other}"
                                )))
                            }
                        };
                        set.copy_table_from(src, table_of(k)?);
                    }
                }
                Ok(set)
            }
        }
    }

    /// Decode declaration `slot` and the records it reaches into a store of
    /// their own, materialize it, and return its constants as the kernel
    /// installed them (overrides applied).
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn decode_decl(&mut self, slot: u32, meta: &Meta) -> LibraryResult<Vec<ConstantInfo>> {
        self.body()?;
        let label = self.label.as_str();
        let head = &self.head;
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))?;
        let entry = head
            .decls
            .get(slot as usize)
            .ok_or_else(|| LibraryError::Invalid(format!("{label}: no declaration {slot}")))?;
        let names_of_decl = &entry.names;
        let decl: CDecl = decode(slice_of(&body.decl_offsets, &body.decl_bytes, slot, label)?)?;
        let mut out = materialize_one(&decl, body, &head.names, &head.levels, meta, label)?;
        // Overrides: the kernel's own form of some constants of the record.
        for ov in &body.overrides {
            if !names_of_decl.contains(&ov.name) {
                continue;
            }
            let installed =
                materialize_one(&ov.decl, body, &head.names, &head.levels, meta, label)?;
            apply_override(&mut out, installed, label)?;
        }
        set_props(&mut out, &entry.props, label)?;
        Ok(out)
    }

    /// Decode and materialize every declaration of the module at once, over
    /// one store of all its records (subterms shared across declarations).
    /// Returns, per declaration slot, its constants (overrides applied).
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn decode_all(&mut self, meta: &Meta) -> LibraryResult<Vec<Vec<ConstantInfo>>> {
        let store = self.full_store(meta)?;
        let label = self.label.clone();
        let mut st = materialize::MatState::for_store(&store, Limits::corpus());
        let n = self.head.decls.len();
        let mut out = Vec::with_capacity(n);
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))?;
        let mut mat = |d: &CDecl| -> LibraryResult<Vec<ConstantInfo>> {
            let rec = decl_rec(d);
            let decl = materialize::materialize_decl(&store, &mut st, &rec, Position::line_only(0))
                .map_err(|e| LibraryError::Export(format!("{label}: {e}")))?;
            Ok(constant_infos(decl))
        };
        for k in 0..n {
            let d: CDecl = decode(slice_of(
                &body.decl_offsets,
                &body.decl_bytes,
                k as u32,
                &label,
            )?)?;
            out.push(mat(&d)?);
        }
        for ov in &body.overrides {
            let slot = self
                .head
                .decls
                .iter()
                .position(|d| d.names.contains(&ov.name))
                .ok_or_else(|| {
                    LibraryError::Invalid(format!("{label}: override of no declaration"))
                })?;
            let installed = mat(&ov.decl)?;
            apply_override(&mut out[slot], installed, &label)?;
        }
        for (cs, entry) in out.iter_mut().zip(&self.head.decls) {
            set_props(cs, &entry.props, &label)?;
        }
        Ok(out)
    }

    /// The module's declaration records as kernel-typed declarations (the
    /// records as the export has them, no overrides), with their export
    /// positions: what `verify` replays.
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn export_decls(&mut self, meta: &Meta) -> LibraryResult<Vec<(u32, ExportDecl)>> {
        let store = self.full_store(meta)?;
        let label = self.label.clone();
        let mut st = materialize::MatState::for_store(&store, Limits::corpus());
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))?;
        let mut out = Vec::with_capacity(self.head.decls.len());
        for (k, entry) in self.head.decls.iter().enumerate() {
            let d: CDecl = decode(slice_of(
                &body.decl_offsets,
                &body.decl_bytes,
                k as u32,
                &label,
            )?)?;
            let rec = decl_rec(&d);
            let decl = materialize::materialize_decl(
                &store,
                &mut st,
                &rec,
                Position::line_only(entry.seq as usize),
            )
            .map_err(|e| LibraryError::Export(format!("{label}: {e}")))?;
            out.push((entry.seq, decl));
        }
        Ok(out)
    }

    /// Decode every expression record of the module (for a whole-module
    /// decode, which shares subterms across the module's declarations).
    ///
    /// # Errors
    /// A malformed record.
    pub fn full_store(&mut self, meta: &Meta) -> LibraryResult<RecordStore> {
        let label = self.label.clone();
        let names: Vec<_> = std::iter::once(oxilean_export::records::NameRec::Anonymous)
            .chain(self.head.names.iter().map(name_rec))
            .collect();
        let levels: Vec<_> = std::iter::once(oxilean_export::records::LevelRec::Zero)
            .chain(self.head.levels.iter().map(level_rec))
            .collect();
        let count = self.head.expr_count;
        let body = self.body()?;
        let mut exprs = Vec::with_capacity(count as usize);
        for k in 0..count {
            let c: CExpr = decode(slice_of(&body.expr_offsets, &body.expr_bytes, k, &label)?)?;
            exprs.push(expr_rec(&c));
        }
        RecordStore::from_parts(meta.clone(), names, levels, exprs, Vec::new())
            .map_err(|e| LibraryError::Invalid(format!("{label}: {e}")))
    }

    /// The declaration record of a slot (module-pool indices).
    ///
    /// # Errors
    /// A malformed record.
    pub fn decl_record(&mut self, slot: u32) -> LibraryResult<CDecl> {
        let label = self.label.clone();
        let body = self.body()?;
        decode(slice_of(
            &body.decl_offsets,
            &body.decl_bytes,
            slot,
            &label,
        )?)
    }

    /// The overrides of the module.
    ///
    /// # Errors
    /// A malformed body.
    pub fn overrides(&mut self) -> LibraryResult<Vec<OverrideRec>> {
        Ok(self.body()?.overrides.clone())
    }

    /// The module's own copy `k` ([`ConstEntry::copy`]).
    ///
    /// # Errors
    /// A malformed body or an index out of range.
    pub fn copy_record(&mut self, k: u32) -> LibraryResult<CDecl> {
        let label = self.label.clone();
        self.body()?
            .copies
            .get(k as usize)
            .cloned()
            .ok_or_else(|| LibraryError::Invalid(format!("{label}: no copy {k}")))
    }

    /// A one-constant record of the module's pools (a declaration part, a
    /// copy, or a derived axiom) with exactly the records it reaches, in a
    /// store of its own (indices renumbered densely, children before
    /// parents): what [`ModuleFile::materialize_record`] materializes and
    /// what the hash gate hashes.
    ///
    /// # Errors
    /// A malformed record.
    pub fn record_store(
        &mut self,
        decl: &CDecl,
        meta: &Meta,
    ) -> LibraryResult<(RecordStore, CDecl)> {
        self.body()?;
        let label = self.label.as_str();
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))?;
        minimal_store(decl, body, &self.head.names, &self.head.levels, meta, label)
    }

    /// Materialize a record of the module's pools as kernel constants (no
    /// overrides: they belong to declaration slots, [`ModuleFile::decode_decl`]).
    ///
    /// # Errors
    /// A malformed record, or what the materializer refuses.
    pub fn materialize_record(
        &mut self,
        decl: &CDecl,
        meta: &Meta,
    ) -> LibraryResult<Vec<ConstantInfo>> {
        self.body()?;
        let label = self.label.as_str();
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| LibraryError::Invalid("body not loaded".into()))?;
        materialize_one(decl, body, &self.head.names, &self.head.levels, meta, label)
    }
}

fn apply_override(
    out: &mut [ConstantInfo],
    installed: Vec<ConstantInfo>,
    label: &str,
) -> LibraryResult<()> {
    let [ci]: [ConstantInfo; 1] = installed
        .try_into()
        .map_err(|_| LibraryError::Invalid(format!("{label}: an override is not one constant")))?;
    let pos = out
        .iter()
        .position(|c| c.name() == ci.name())
        .ok_or_else(|| {
            LibraryError::Invalid(format!("{label}: override of a constant the record lacks"))
        })?;
    out[pos] = ci;
    Ok(())
}

/// Set the stored `isProp` bits ([`DeclEntry::props`]) on a declaration's
/// inductive types, in order: one bit per inductive type, no more, no less.
fn set_props(out: &mut [ConstantInfo], props: &[bool], label: &str) -> LibraryResult<()> {
    let mut bits = props.iter();
    for ci in out.iter_mut() {
        if let ConstantInfo::Inductive(iv) = ci {
            iv.is_prop = *bits.next().ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "{label}: no isProp bit stored for {}",
                    iv.common.name
                ))
            })?;
        }
    }
    if bits.next().is_some() {
        return Err(LibraryError::Invalid(format!(
            "{label}: more isProp bits stored than inductive types"
        )));
    }
    Ok(())
}

fn slice_of<'b>(offsets: &[u32], bytes: &'b [u8], k: u32, label: &str) -> LibraryResult<&'b [u8]> {
    let k = k as usize;
    let (Some(&a), Some(&b)) = (offsets.get(k), offsets.get(k + 1)) else {
        return Err(LibraryError::Invalid(format!(
            "{label}: record {k} out of range"
        )));
    };
    bytes
        .get(a as usize..b as usize)
        .ok_or_else(|| LibraryError::Invalid(format!("{label}: record {k} out of the body")))
}

/// Materialize one declaration record of a module from the records it
/// reaches only: a store of its own is built (indices renumbered densely,
/// children before parents) and handed to `oxilean_export::materialize`, the
/// one place that turns records into kernel terms.
fn materialize_one(
    decl: &CDecl,
    body: &ModuleBody,
    names: &[CName],
    levels: &[CLevel],
    meta: &Meta,
    label: &str,
) -> LibraryResult<Vec<ConstantInfo>> {
    let (store, d) = minimal_store(decl, body, names, levels, meta, label)?;
    let rec = decl_rec(&d);
    let mut st = materialize::MatState::for_store(&store, Limits::corpus());
    let decl = materialize::materialize_decl(&store, &mut st, &rec, Position::line_only(0))
        .map_err(|e| LibraryError::Export(format!("{label}: {e}")))?;
    Ok(constant_infos(decl))
}

/// The store of exactly the records `decl` reaches, renumbered, and `decl`
/// renumbered into it.
fn minimal_store(
    decl: &CDecl,
    body: &ModuleBody,
    names: &[CName],
    levels: &[CLevel],
    meta: &Meta,
    label: &str,
) -> LibraryResult<(RecordStore, CDecl)> {
    // Reachable expressions (decoded once each), then levels and names.
    let mut decoded: HashMap<u32, CExpr> = HashMap::new();
    let mut roots: Vec<u32> = Vec::new();
    let mut name_set: BTreeSet<u32> = BTreeSet::new();
    let mut d = decl.clone();
    d.refs_mut(
        &mut |n| {
            name_set.insert(*n);
        },
        &mut |e| roots.push(*e),
    );
    let mut stack = roots;
    while let Some(i) = stack.pop() {
        if decoded.contains_key(&i) {
            continue;
        }
        let c: CExpr = decode(slice_of(&body.expr_offsets, &body.expr_bytes, i, label)?)?;
        for ch in c.children() {
            if !decoded.contains_key(&ch) {
                stack.push(ch);
            }
        }
        decoded.insert(i, c);
    }
    let mut level_set: BTreeSet<u32> = BTreeSet::new();
    for c in decoded.values() {
        let mut c = c.clone();
        c.refs_mut(
            &mut |n| {
                name_set.insert(*n);
            },
            &mut |l| {
                level_set.insert(*l);
            },
            &mut |_| {},
        );
    }
    // Close levels under their children, collecting their names.
    let mut lstack: Vec<u32> = level_set.iter().copied().collect();
    while let Some(l) = lstack.pop() {
        if l == 0 {
            continue;
        }
        let mut rec = *levels
            .get(l as usize - 1)
            .ok_or_else(|| LibraryError::Invalid(format!("{label}: level {l} out of range")))?;
        rec.refs_mut(
            &mut |n| {
                name_set.insert(*n);
            },
            &mut |c| {
                if level_set.insert(*c) {
                    lstack.push(*c);
                }
            },
        );
    }
    // Close names under their prefixes.
    let mut nstack: Vec<u32> = name_set.iter().copied().collect();
    while let Some(n) = nstack.pop() {
        if n == 0 {
            continue;
        }
        let pre = match names.get(n as usize - 1) {
            Some(CName::Str(p, _) | CName::Num(p, _)) => *p,
            None => {
                return Err(LibraryError::Invalid(format!(
                    "{label}: name {n} out of range"
                )))
            }
        };
        if name_set.insert(pre) {
            nstack.push(pre);
        }
    }
    name_set.remove(&0);
    level_set.remove(&0);
    let nmap: HashMap<u32, u32> = std::iter::once((0, 0))
        .chain(name_set.iter().enumerate().map(|(k, &n)| (n, k as u32 + 1)))
        .collect();
    let lmap: HashMap<u32, u32> = std::iter::once((0, 0))
        .chain(
            level_set
                .iter()
                .enumerate()
                .map(|(k, &l)| (l, k as u32 + 1)),
        )
        .collect();
    let mut expr_keys: Vec<u32> = decoded.keys().copied().collect();
    expr_keys.sort_unstable();
    let emap: HashMap<u32, u32> = expr_keys
        .iter()
        .enumerate()
        .map(|(k, &e)| (e, k as u32))
        .collect();
    let bad = || LibraryError::Invalid(format!("{label}: index not mapped"));
    let mut store = RecordStore::new(meta.clone());
    for &n in &name_set {
        let mut rec = names[n as usize - 1].clone();
        match &mut rec {
            CName::Str(p, _) | CName::Num(p, _) => *p = *nmap.get(p).ok_or_else(bad)?,
        }
        store
            .push_name(name_rec(&rec))
            .map_err(|e| LibraryError::Invalid(format!("{label}: {e}")))?;
    }
    let failed = std::cell::Cell::new(false);
    for &l in &level_set {
        let mut rec = levels[l as usize - 1];
        rec.refs_mut(
            &mut |n| match nmap.get(n) {
                Some(&m) => *n = m,
                None => failed.set(true),
            },
            &mut |c| match lmap.get(c) {
                Some(&m) => *c = m,
                None => failed.set(true),
            },
        );
        store
            .push_level(level_rec(&rec))
            .map_err(|e| LibraryError::Invalid(format!("{label}: {e}")))?;
    }
    for &e in &expr_keys {
        let mut rec = decoded.get(&e).cloned().ok_or_else(bad)?;
        rec.refs_mut(
            &mut |n| match nmap.get(n) {
                Some(&m) => *n = m,
                None => failed.set(true),
            },
            &mut |l| match lmap.get(l) {
                Some(&m) => *l = m,
                None => failed.set(true),
            },
            &mut |x| match emap.get(x) {
                Some(&m) => *x = m,
                None => failed.set(true),
            },
        );
        store
            .push_expr(expr_rec(&rec))
            .map_err(|e| LibraryError::Invalid(format!("{label}: {e}")))?;
    }
    d.refs_mut(
        &mut |n| match nmap.get(n) {
            Some(&m) => *n = m,
            None => failed.set(true),
        },
        &mut |x| match emap.get(x) {
            Some(&m) => *x = m,
            None => failed.set(true),
        },
    );
    if failed.get() {
        return Err(bad());
    }
    Ok((store, d))
}

/// The constants of a kernel-typed declaration, in record order (an
/// inductive record: its types, constructors, recursors).
#[must_use]
pub fn constant_infos(d: ExportDecl) -> Vec<ConstantInfo> {
    match d {
        ExportDecl::Axiom(v) => vec![ConstantInfo::Axiom(v)],
        ExportDecl::Definition(v) => vec![ConstantInfo::Definition(v)],
        ExportDecl::Theorem(v) => vec![ConstantInfo::Theorem(v)],
        ExportDecl::Opaque(v) => vec![ConstantInfo::Opaque(v)],
        ExportDecl::Quot(v) => vec![ConstantInfo::Quotient(v)],
        ExportDecl::Inductive(b) => b
            .types
            .into_iter()
            .map(ConstantInfo::Inductive)
            .chain(b.ctors.into_iter().map(ConstantInfo::Constructor))
            .chain(b.recs.into_iter().map(ConstantInfo::Recursor))
            .collect(),
        ExportDecl::Oversized(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Holder, RecordLoc};
    use crate::cache::format::{decode, encode};

    /// The first two states of [`Holder`] have the bytes `Option<RecordLoc>`
    /// had before the third state existed, so the cache of a library without
    /// a base keeps its bytes (and its pin); the third state has bytes no
    /// option has.
    #[test]
    fn holder_is_encoded_as_the_option_it_was() {
        let places = [
            RecordLoc {
                env_idx: 0,
                slot: 0,
            },
            RecordLoc {
                env_idx: 677,
                slot: 250,
            },
            RecordLoc {
                env_idx: 1181,
                slot: 70_000,
            },
            RecordLoc {
                env_idx: u32::MAX,
                slot: u32::MAX,
            },
        ];
        let none: Option<RecordLoc> = None;
        assert_eq!(
            encode(&Holder::Excluded).expect("encode"),
            encode(&none).expect("encode")
        );
        for loc in places {
            let as_option = encode(&Some(loc)).expect("encode");
            let as_holder = encode(&Holder::Record(loc)).expect("encode");
            assert_eq!(as_holder, as_option, "{loc:?}");
            let back: Holder = decode(&as_option).expect("decode");
            assert_eq!(back, Holder::Record(loc));
            let back: Option<RecordLoc> = decode(&as_holder).expect("decode");
            assert_eq!(back, Some(loc));
        }
        let base = encode(&Holder::Base).expect("encode");
        assert!(decode::<Option<RecordLoc>>(&base).is_err());
        assert_eq!(decode::<Holder>(&base).expect("decode"), Holder::Base);
        assert!(Holder::Base.in_base() && Holder::Base.record().is_none());
        assert!(!Holder::Base.is_excluded() && Holder::Excluded.is_excluded());
    }
}
