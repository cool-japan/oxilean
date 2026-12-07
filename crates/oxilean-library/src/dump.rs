//! A dump directory of `tools/lean-library-dump` (`RECORDS.md`, section 1):
//! its files, its manifest, its own counts, and its three pool spaces.
//!
//! The file names start with the dump's root module (`R` below), which the
//! private run writes to `root-module.txt`; nothing here assumes one. The
//! private files (`R.ndjson` + `R.extra.ndjson` + `tables.private/`) share one
//! index space, the exported files (`R.exported.ndjson` +
//! `R.exported.extra.ndjson` + `tables.exported/`) another, and the server
//! level a third: its declarations are the exported level's, so its space is
//! `R.exported.ndjson` + `R.server.extra.ndjson` (+ `tables.server/`). The export and its
//! extra file are read as **one** stream by `oxilean-export`'s reader: the
//! extra file continues the export's numbering, so chaining the two files
//! makes the reader check that every extra index equals its pool's length,
//! as `RECORDS.md` requires, with no second parser.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use oxilean_export::{DeclSpan, ExportDecl, Limits, RecordStore};

use crate::error::{LibraryError, LibraryResult};
use crate::tables::{read_table_dir, TableSet};

/// Which level of the dump (Lean's `OLeanLevel`, `Lean/Environment.lean:1896-1903`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DumpLevel {
    /// `OLeanLevel.private` (the level the kernel replays).
    Private,
    /// `OLeanLevel.exported` (what a module importer sees).
    Exported,
    /// `OLeanLevel.server` (what the language server gives a module file:
    /// the exported level's constants and the `.olean.server` parts'
    /// entries, gatekeeper GK-9).
    Server,
}

impl DumpLevel {
    /// The three levels, in the order the dump writes them.
    pub const ALL: [DumpLevel; 3] = [DumpLevel::Private, DumpLevel::Exported, DumpLevel::Server];

    /// `private` / `exported` / `server`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            DumpLevel::Private => "private",
            DumpLevel::Exported => "exported",
            DumpLevel::Server => "server",
        }
    }

    /// The level of a label.
    #[must_use]
    pub fn from_label(label: &str) -> Option<DumpLevel> {
        DumpLevel::ALL.into_iter().find(|l| l.label() == label)
    }

    /// Whether the level's constants are the exported level's (the exported
    /// and server levels).
    #[must_use]
    pub fn exported_constants(self) -> bool {
        self != DumpLevel::Private
    }
}

/// The file holding the root module's name key, written by the private run.
pub const ROOT_MODULE_FILE: &str = "root-module.txt";

/// The files of a dump directory.
#[derive(Debug, Clone)]
pub struct DumpDir {
    root: PathBuf,
    /// The root module's name text (the base of the file names).
    root_module: String,
    /// The root module's name components.
    root_components: Vec<NameComponent>,
}

/// One row of `MANIFEST.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestRow {
    /// SHA-256 (hex).
    pub sha256: String,
    /// Line count.
    pub lines: u64,
    /// Byte count.
    pub bytes: u64,
}

/// The `COUNTS` line a dump run printed (`logs/dump-<level>.out`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DumpCounts {
    /// `modules=`: every module of the environment (a layered dump's bases'
    /// modules too).
    pub modules: u64,
    /// `base_modules=`: the bases' modules (0, or absent, for a dump without
    /// bases).
    pub base_modules: u64,
    /// `listed=`: the constants the export holds.
    pub listed: u64,
    /// `constant_rows=`.
    pub constant_rows: u64,
    /// `names=`: the name pool, export and extra file together.
    pub names: u64,
    /// `exprs=`: the expression pool, export and extra file together.
    pub exprs: u64,
    /// `tables=`.
    pub tables: u64,
    /// `root=`: the root module's name text.
    pub root: String,
}

impl DumpDir {
    /// The dump directory at `root`; its root module is read from
    /// [`ROOT_MODULE_FILE`].
    ///
    /// # Errors
    /// A missing or malformed [`ROOT_MODULE_FILE`].
    pub fn open(root: impl Into<PathBuf>) -> LibraryResult<Self> {
        let root = root.into();
        let path = root.join(ROOT_MODULE_FILE);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
        let comps = parse_name_key(text.trim_end_matches('\n'))?;
        if comps.is_empty() {
            return Err(LibraryError::Invalid(format!(
                "{}: an empty root module",
                path.display()
            )));
        }
        let root_module = name_text(&comps);
        Ok(Self {
            root,
            root_module,
            root_components: comps,
        })
    }

    /// The directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The root module's name text (`Init`, `Std`, ...).
    #[must_use]
    pub fn root_module(&self) -> &str {
        &self.root_module
    }

    /// The root module's name components.
    #[must_use]
    pub fn root_components(&self) -> &[NameComponent] {
        &self.root_components
    }

    /// The export's file name of a level (the server level's declarations
    /// are the exported level's).
    #[must_use]
    pub fn export_file_name(&self, level: DumpLevel) -> String {
        match level {
            DumpLevel::Private => format!("{}.ndjson", self.root_module),
            DumpLevel::Exported | DumpLevel::Server => {
                format!("{}.exported.ndjson", self.root_module)
            }
        }
    }

    /// The extra pool file's name of a level.
    #[must_use]
    pub fn extra_file_name(&self, level: DumpLevel) -> String {
        match level {
            DumpLevel::Private => format!("{}.extra.ndjson", self.root_module),
            DumpLevel::Exported => format!("{}.exported.extra.ndjson", self.root_module),
            DumpLevel::Server => format!("{}.server.extra.ndjson", self.root_module),
        }
    }

    /// The export of a level.
    #[must_use]
    pub fn export_path(&self, level: DumpLevel) -> PathBuf {
        self.root.join(self.export_file_name(level))
    }

    /// The extra pool file of a level.
    #[must_use]
    pub fn extra_path(&self, level: DumpLevel) -> PathBuf {
        self.root.join(self.extra_file_name(level))
    }

    /// The table directory of a level.
    #[must_use]
    pub fn tables_path(&self, level: DumpLevel) -> PathBuf {
        self.root.join(format!("tables.{}", level.label()))
    }

    /// Read `MANIFEST.tsv` (path → row).
    ///
    /// # Errors
    /// A missing file or a malformed row.
    pub fn manifest(&self) -> LibraryResult<BTreeMap<String, ManifestRow>> {
        let path = self.root.join("MANIFEST.tsv");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
        let mut out = BTreeMap::new();
        for (i, line) in text.lines().enumerate().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() != 5 {
                return Err(LibraryError::Invalid(format!(
                    "MANIFEST.tsv line {}: {} columns",
                    i + 1,
                    cols.len()
                )));
            }
            let num = |s: &str| {
                s.parse::<u64>().map_err(|_| {
                    LibraryError::Invalid(format!("MANIFEST.tsv line {}: bad number {s}", i + 1))
                })
            };
            out.insert(
                cols[0].to_string(),
                ManifestRow {
                    sha256: cols[1].to_string(),
                    lines: num(cols[2])?,
                    bytes: num(cols[3])?,
                },
            );
        }
        Ok(out)
    }

    /// The `COUNTS` line of a level's dump run, if its log is there.
    ///
    /// # Errors
    /// An unreadable log or a malformed `COUNTS` line.
    pub fn counts(&self, level: DumpLevel) -> LibraryResult<Option<DumpCounts>> {
        let path = self
            .root
            .join("logs")
            .join(format!("dump-{}.out", level.label()));
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(None);
        };
        let Some(line) = text.lines().find(|l| l.starts_with("COUNTS\t")) else {
            return Ok(None);
        };
        parse_counts_line(line).map(Some)
    }

    /// The export and its extra file of a level, chained into one reader.
    ///
    /// # Errors
    /// A missing file.
    pub fn export_reader(&self, level: DumpLevel) -> LibraryResult<impl BufRead> {
        let open =
            |p: PathBuf| File::open(&p).map_err(|e| LibraryError::io(&p.display().to_string(), &e));
        let export = open(self.export_path(level))?;
        let extra = open(self.extra_path(level))?;
        Ok(BufReader::with_capacity(1 << 20, export.chain(extra)))
    }

    /// Read a level's pools and declaration records, building no kernel term.
    ///
    /// # Errors
    /// What the export reader refuses.
    pub fn read_space(&self, level: DumpLevel) -> LibraryResult<RecordStore> {
        let (store, _) = oxilean_export::read_records(self.export_reader(level)?)
            .map_err(|e| LibraryError::Export(e.to_string()))?;
        Ok(store)
    }

    /// Read a level's pools and records and hand every declaration, as the
    /// kernel-typed [`ExportDecl`] the replay checks, to `on_decl` as it is
    /// read (the materializer's corpus limits: `Init` is trusted input).
    ///
    /// # Errors
    /// What the export reader refuses, or what `on_decl` returns.
    pub fn stream_space(
        &self,
        level: DumpLevel,
        mut on_decl: impl FnMut(ExportDecl, DeclSpan) -> LibraryResult<()>,
    ) -> LibraryResult<RecordStore> {
        let mut inner: Option<LibraryError> = None;
        let res = oxilean_export::read_streaming_records(
            self.export_reader(level)?,
            Limits::corpus(),
            |d, span| match on_decl(d, span) {
                Ok(()) => Ok(()),
                Err(e) => {
                    let msg = e.to_string();
                    inner = Some(e);
                    Err(oxilean_export::ExportError::internal(
                        oxilean_export::Position::line_only(0),
                        msg,
                    ))
                }
            },
        );
        match res {
            Ok((store, _)) => Ok(store),
            Err(e) => Err(inner.unwrap_or_else(|| LibraryError::Export(e.to_string()))),
        }
    }

    /// Read every table of a level.
    ///
    /// # Errors
    /// A missing table file or a malformed record.
    pub fn read_tables(&self, level: DumpLevel) -> LibraryResult<TableSet> {
        read_table_dir(&self.tables_path(level), level == DumpLevel::Exported)
    }

    /// The module names of `modules.txt`, as name keys (component lists).
    ///
    /// # Errors
    /// A missing file or a line that is not a name key.
    pub fn modules_txt(&self) -> LibraryResult<Vec<Vec<NameComponent>>> {
        let path = self.root.join("modules.txt");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
        text.lines().map(parse_name_key).collect()
    }
}

/// One component of a name key (`RECORDS.md` 2.4).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NameComponent {
    /// A string component.
    Str(String),
    /// A numeric component.
    Num(u64),
}

/// Parse a name key: the compressed JSON array of a name's components.
///
/// # Errors
/// Text that is not such an array.
pub fn parse_name_key(text: &str) -> LibraryResult<Vec<NameComponent>> {
    let v: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| LibraryError::Invalid(format!("name key {text}: {e}")))?;
    let arr = v
        .as_array()
        .ok_or_else(|| LibraryError::Invalid(format!("name key {text}: not an array")))?;
    arr.iter()
        .map(|c| match c {
            serde_json::Value::String(s) => Ok(NameComponent::Str(s.clone())),
            serde_json::Value::Number(n) => n
                .as_u64()
                .map(NameComponent::Num)
                .ok_or_else(|| LibraryError::Invalid(format!("name key {text}: bad number"))),
            _ => Err(LibraryError::Invalid(format!(
                "name key {text}: bad component"
            ))),
        })
        .collect()
}

/// The text of name-key components (`Init.Data.List`): string components as
/// they are, numeric ones in decimal, joined by `.`.
#[must_use]
pub fn name_text(components: &[NameComponent]) -> String {
    components
        .iter()
        .map(|c| match c {
            NameComponent::Str(s) => s.clone(),
            NameComponent::Num(n) => n.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// The kernel name of name-key components.
#[must_use]
pub fn kernel_name_of(components: &[NameComponent]) -> oxilean_kernel::Name {
    let mut n = oxilean_kernel::Name::anonymous();
    for c in components {
        n = match c {
            NameComponent::Str(s) => n.append_str(s.clone()),
            NameComponent::Num(i) => n.append_num(*i),
        };
    }
    n
}

/// The components of a kernel name, read from a record store's name pool.
///
/// # Errors
/// A name index out of range.
pub fn components_of(store: &RecordStore, idx: u32) -> LibraryResult<Vec<NameComponent>> {
    let mut out = Vec::new();
    let mut i = idx;
    loop {
        match store.names.get(i as usize) {
            Some(oxilean_export::records::NameRec::Anonymous) => break,
            Some(oxilean_export::records::NameRec::Str { pre, s }) => {
                out.push(NameComponent::Str(s.to_string()));
                i = *pre;
            }
            Some(oxilean_export::records::NameRec::Num { pre, i: k }) => {
                out.push(NameComponent::Num(*k));
                i = *pre;
            }
            None => {
                return Err(LibraryError::Invalid(format!(
                    "name index {i} out of range"
                )))
            }
        }
    }
    out.reverse();
    Ok(out)
}

/// Parse a `COUNTS` line of a dump run (`LD/Run.lean`): the counted fields,
/// with the level and the timings (`level`, `import_s`, `export_s`,
/// `tables_s`, `write_s`) read past.
///
/// # Errors
/// A malformed value, or a key this reader does not know (named): the
/// crate refuses unknown fields rather than dropping them (gatekeeper GK-15).
pub fn parse_counts_line(line: &str) -> LibraryResult<DumpCounts> {
    let mut c = DumpCounts::default();
    for field in line.split('\t').skip(1) {
        let Some((k, v)) = field.split_once('=') else {
            return Err(LibraryError::Invalid(format!(
                "COUNTS: field without '=': {field}"
            )));
        };
        let parse = || {
            v.parse::<u64>()
                .map_err(|_| LibraryError::Invalid(format!("COUNTS: bad {k}={v}")))
        };
        match k {
            "modules" => c.modules = parse()?,
            "base_modules" => c.base_modules = parse()?,
            "listed" => c.listed = parse()?,
            "constant_rows" => c.constant_rows = parse()?,
            "names" => c.names = parse()?,
            "exprs" => c.exprs = parse()?,
            "tables" => c.tables = parse()?,
            "root" => c.root = v.to_string(),
            "level" | "import_s" | "export_s" | "tables_s" | "write_s" => {}
            other => {
                return Err(LibraryError::Invalid(format!(
                    "COUNTS: unknown key {other}"
                )));
            }
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::parse_counts_line;

    const LINE: &str = "COUNTS\tlevel=private\troot=Init\tmodules=678\tlisted=68748\tconstant_rows=69587\tnames=368226\texprs=6833002\ttables=77\timport_s=0.1\texport_s=19.3\ttables_s=15.0\twrite_s=0.03";

    #[test]
    fn a_counts_line_parses() {
        let c = parse_counts_line(LINE).expect("parses");
        assert_eq!((c.modules, c.listed, c.tables), (678, 68748, 77));
        assert_eq!(c.root, "Init");
    }

    #[test]
    fn a_layered_counts_line_parses() {
        let line = "COUNTS\tlevel=private\troot=Std\tmodules=1182\tbase_modules=678\tlisted=52456\tconstant_rows=52977\tnames=1\texprs=1\ttables=81";
        let c = parse_counts_line(line).expect("parses");
        assert_eq!((c.modules, c.base_modules, c.listed), (1182, 678, 52456));
        assert_eq!(parse_counts_line(LINE).expect("parses").base_modules, 0);
    }

    #[test]
    fn an_unknown_counts_key_is_refused_by_name() {
        let line = format!("{LINE}\tbodies=12");
        let e = parse_counts_line(&line).expect_err("refused");
        assert!(e.to_string().contains("unknown key bodies"), "{e}");
    }
}
