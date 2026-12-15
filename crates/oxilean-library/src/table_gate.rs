//! The table round-trip gate (gatekeeper GK-5) and the table digests that
//! `verify` checks (final check, carry entry 8).
//!
//! *Gate.* For every module and level, the tables the cache serves
//! (`ModuleFile::tables`) equal the dump's rows of that module, record by
//! record and in order; the records without a module equal the cache's global
//! file. The expected side does not go through the builder: the dump's table
//! files are grouped by module here, line by line, by the `module` field of
//! each line's JSON value ([`group_dump_lines`], a second implementation
//! beside the builder's `TableSet::split_by_module`), and each group is read
//! on its own. That the reader keeps every field is gate GK-4's
//! re-serialization ([`crate::crosscheck::reserialize_level`]).
//!
//! The exported-only `visibility` table is not a table of the cache: the
//! build folds it into each module's constant entries, which gate G-2
//! compares with the dump's rows ([`crate::gates::g2_exported`]); it is left
//! out here.
//!
//! The two sides index different pools (the dump's level space against each
//! module file's own pool), so every reference is replaced by a canonical id
//! before the records are compared: a name by its structural hash
//! ([`crate::hash`]), an expression by its full-strength hash (binder names,
//! binder infos, `mdata` and `nondep` included), interned in the order of
//! first occurrence. Equal ids on both sides mean equal names and equal terms
//! up to a 64-bit hash collision.
//!
//! *Digests.* The build records, per cache file and level, the SHA-256 of the
//! canonical records of the dump's group ([`dump_table_digests`]); `verify`
//! recomputes it from what the cache serves ([`verify_table_digests`]), so a
//! cache whose tables differ from the dump it was built from fails `verify`
//! without the dump at hand.

use std::collections::{BTreeMap, HashMap};
use std::io::BufRead;

use oxilean_export::RecordStore;
use sha2::{Digest, Sha256};

use crate::build::comps;
use crate::cache::index::{GlobalAsBase, TableDigest};
use crate::dump::{components_of, DumpDir, DumpLevel};
use crate::error::{LibraryError, LibraryResult};
use crate::hash::{HashPlant, StoreHasher};
use crate::loader::{module_text, Library};
use crate::tables::refs::NameRole;
use crate::tables::{TableId, TableSet, TableVisitor};

/// Interns 64-bit hashes as dense `u32` ids in the order of first use.
#[derive(Default)]
struct Interner {
    names: HashMap<u64, u32>,
    exprs: HashMap<u64, u32>,
}

impl Interner {
    fn id(map: &mut HashMap<u64, u32>, h: u64) -> u32 {
        let next = u32::try_from(map.len()).unwrap_or(u32::MAX);
        *map.entry(h).or_insert(next)
    }
}

/// Replaces every reference of a table set by its canonical id.
struct Canon<'a, 'b> {
    hasher: &'a StoreHasher<'b>,
    ids: &'a mut Interner,
    error: Option<LibraryError>,
}

impl TableVisitor for Canon<'_, '_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, _table: TableId, idx: &mut u32, _role: NameRole) {
        match self.hasher.name_at(*idx) {
            Ok(h) => *idx = Interner::id(&mut self.ids.names, h),
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
    fn expr(&mut self, _table: TableId, idx: &mut u32) {
        match self.hasher.expr_at(*idx) {
            Ok(h) => *idx = Interner::id(&mut self.ids.exprs, h[0]),
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
}

fn canonical(
    mut tables: TableSet,
    hasher: &StoreHasher<'_>,
    ids: &mut Interner,
) -> LibraryResult<TableSet> {
    let mut v = Canon {
        hasher,
        ids,
        error: None,
    };
    tables.visit_refs(&mut v);
    match v.error {
        Some(e) => Err(e),
        None => Ok(tables),
    }
}

/// Whether a table is a cache table at `level` (the `visibility` table is
/// folded into the constant entries; it exists at the exported level only).
fn cache_table(id: TableId) -> bool {
    !id.exported_only()
}

/// The SHA-256 of a table set's canonical records: every reference replaced
/// by its id in the order of first use (a fresh interner), then every cache
/// table written as JSON lines, each preceded by its stem.
///
/// # Errors
/// A reference out of range of `hasher`'s store.
pub fn canonical_digest(tables: &TableSet, hasher: &StoreHasher<'_>) -> LibraryResult<String> {
    let mut ids = Interner::default();
    let mut set = canonical(tables.clone(), hasher, &mut ids)?;
    set.visibility.clear();
    let mut sha = Sha256::new();
    let mut buf: Vec<u8> = Vec::new();
    for &id in TableId::ALL {
        if !cache_table(id) {
            continue;
        }
        buf.clear();
        set.write_table(id, &mut buf)?;
        sha.update(id.stem().as_bytes());
        sha.update(b"\n");
        sha.update(&buf);
    }
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The dump's table lines of one level, grouped by module (a second
/// implementation beside `TableSet::split_by_module`).
#[derive(Debug, Default)]
pub struct GroupedLines {
    /// The module name index (the dump's level space) → the environment
    /// index (`module.jsonl`'s `idx`), in file order.
    pub modules: Vec<(u32, u32)>,
    /// Per module name index: per table, the lines in file order.
    pub by_module: HashMap<u32, BTreeMap<TableId, Vec<String>>>,
    /// The lines whose `module` is `null`, per table.
    pub global: BTreeMap<TableId, Vec<String>>,
}

impl GroupedLines {
    /// Read one group into a table set (each table through its reader).
    ///
    /// # Errors
    /// A line that is not a record of its table.
    pub fn table_set(group: Option<&BTreeMap<TableId, Vec<String>>>) -> LibraryResult<TableSet> {
        let mut set = TableSet::default();
        if let Some(g) = group {
            for (&id, lines) in g {
                let text = lines.join("\n");
                set.read_table(id, std::io::BufReader::new(text.as_bytes()))?;
            }
        }
        Ok(set)
    }
}

/// Group the table files of `level` by the `module` field of every line.
///
/// # Errors
/// A missing or unreadable file, or a line without a `module` field.
pub fn group_dump_lines(dump: &DumpDir, level: DumpLevel) -> LibraryResult<GroupedLines> {
    let dir = dump.tables_path(level);
    let mut out = GroupedLines::default();
    let module_of = |v: &serde_json::Value,
                     file: &str,
                     line: usize|
     -> LibraryResult<Option<u32>> {
        match v.get("module") {
            Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::Number(n)) => n
                .as_u64()
                .and_then(|x| u32::try_from(x).ok())
                .map(Some)
                .ok_or_else(|| LibraryError::Invalid(format!("{file} line {line}: bad module"))),
            _ => Err(LibraryError::Invalid(format!(
                "{file} line {line}: no module field"
            ))),
        }
    };
    for &id in TableId::ALL {
        if !cache_table(id) {
            continue;
        }
        let path = dir.join(id.file_name());
        let file = std::fs::File::open(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
        let name = id.file_name();
        for (i, line) in std::io::BufReader::new(file).lines().enumerate() {
            let line = line.map_err(|e| LibraryError::io(&name, &e))?;
            let v: serde_json::Value = serde_json::from_str(&line)
                .map_err(|e| LibraryError::Invalid(format!("{name} line {}: {e}", i + 1)))?;
            if id == TableId::Module {
                let m = module_of(&v, &name, i + 1)?.ok_or_else(|| {
                    LibraryError::Invalid(format!(
                        "{name} line {}: a module row without a module",
                        i + 1
                    ))
                })?;
                let idx = v
                    .get("idx")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|x| u32::try_from(x).ok())
                    .ok_or_else(|| {
                        LibraryError::Invalid(format!("{name} line {}: no idx", i + 1))
                    })?;
                out.modules.push((m, idx));
            }
            match module_of(&v, &name, i + 1)? {
                Some(m) => out
                    .by_module
                    .entry(m)
                    .or_default()
                    .entry(id)
                    .or_default()
                    .push(line),
                None => out.global.entry(id).or_default().push(line),
            }
        }
    }
    Ok(out)
}

/// The cache file name of an environment index (the build's naming).
#[must_use]
pub fn module_file_name(env_idx: u32) -> String {
    format!("m{env_idx:04}.oxlib")
}

/// The cache file of the records without a module.
pub const GLOBAL_FILE: &str = "global.oxlib";

/// The digests of every module's and the global file's tables at each given
/// level, from the dump's table files ([`group_dump_lines`]) and the level's
/// store.
///
/// # Errors
/// An unreadable table file, a malformed line, or a reference out of range.
pub fn dump_table_digests(
    dump: &DumpDir,
    levels: &[(DumpLevel, &RecordStore)],
) -> LibraryResult<Vec<TableDigest>> {
    dump_table_digests_without(dump, levels, &[])
}

/// One table alone, as a table set.
fn single_table(tables: &TableSet, id: TableId) -> TableSet {
    let mut one = TableSet::default();
    one.copy_table_from(tables, id);
    one
}

/// The tables of a layered dump's records without a module that equal the
/// same table of `base`'s cache at the same level (wave E0 decision D2.5: the
/// process tables are stored once): a table with records whose canonical
/// digest, taken alone, is the digest of the base's table taken alone.
///
/// # Errors
/// An unreadable table file or cache file, or a reference out of range.
pub fn global_tables_as_base(
    dump: &DumpDir,
    levels: &[(DumpLevel, &RecordStore)],
    base: &Library,
) -> LibraryResult<Vec<GlobalAsBase>> {
    let meta = base.meta();
    let mut out = Vec::new();
    for &(level, store) in levels {
        let hasher = StoreHasher::new(store, HashPlant::None)?;
        let g = group_dump_lines(dump, level)?;
        let mut bf = base.open_global()?;
        let base_tables = bf.tables(level)?;
        let base_store = bf.full_store(&meta)?;
        let base_hasher = StoreHasher::new(&base_store, HashPlant::None)?;
        for (&id, lines) in &g.global {
            if lines.is_empty() || !cache_table(id) || base_tables.len_of(id) != lines.len() {
                continue;
            }
            let mut group = BTreeMap::new();
            group.insert(id, lines.clone());
            let own = canonical_digest(&GroupedLines::table_set(Some(&group))?, &hasher)?;
            let theirs = canonical_digest(&single_table(&base_tables, id), &base_hasher)?;
            if own == theirs {
                out.push(GlobalAsBase {
                    level: level.label().to_string(),
                    table: id.stem().to_string(),
                    records: lines.len() as u64,
                    sha256: own,
                });
            }
        }
    }
    Ok(out)
}

/// Recompute, from the base's cache, the digest of every table a layered
/// library's index lists "as the base's": the number compared and the ones
/// that differ (`level table`).
///
/// # Errors
/// An unreadable cache file, an unknown level or table.
pub fn verify_global_as_base(
    library: &Library,
    base: &Library,
) -> LibraryResult<(u64, Vec<String>)> {
    let Some(layer) = library.layer() else {
        return Ok((0, Vec::new()));
    };
    let meta = base.meta();
    let mut bf = base.open_global()?;
    let store = bf.full_store(&meta)?;
    let hasher = StoreHasher::new(&store, HashPlant::None)?;
    let mut differing = Vec::new();
    for g in &layer.global_as_base {
        let level = DumpLevel::from_label(&g.level)
            .ok_or_else(|| LibraryError::Invalid(format!("no level {}", g.level)))?;
        let id = TableId::from_stem(&g.table)
            .ok_or_else(|| LibraryError::Invalid(format!("no table {}", g.table)))?;
        let tables = bf.tables(level)?;
        let one = single_table(&tables, id);
        if one.len_of(id) as u64 != g.records || canonical_digest(&one, &hasher)? != g.sha256 {
            differing.push(format!("{} {}", g.level, g.table));
        }
    }
    Ok((layer.global_as_base.len() as u64, differing))
}

/// [`dump_table_digests`] where the global file does not hold the tables of
/// `as_base` (a layered library's, stored once in its base's cache): the
/// digest recorded for the global file is that of what the file holds.
///
/// # Errors
/// As [`dump_table_digests`], or a table of `as_base` the dump lacks.
pub fn dump_table_digests_without(
    dump: &DumpDir,
    levels: &[(DumpLevel, &RecordStore)],
    as_base: &[GlobalAsBase],
) -> LibraryResult<Vec<TableDigest>> {
    let mut out = Vec::new();
    for &(level, store) in levels {
        let hasher = StoreHasher::new(store, HashPlant::None)?;
        let mut g = group_dump_lines(dump, level)?;
        for a in as_base.iter().filter(|a| a.level == level.label()) {
            let id = TableId::from_stem(&a.table)
                .ok_or_else(|| LibraryError::Invalid(format!("no table {}", a.table)))?;
            if g.global.remove(&id).is_none() {
                return Err(LibraryError::Invalid(format!(
                    "{} {}: said to be the base's, not a table of the dump's records without a \
                     module",
                    a.level, a.table
                )));
            }
        }
        for &(m, idx) in &g.modules {
            let set = GroupedLines::table_set(g.by_module.get(&m))?;
            out.push(TableDigest {
                file: module_file_name(idx),
                level: level.label().to_string(),
                sha256: canonical_digest(&set, &hasher)?,
            });
        }
        let set = GroupedLines::table_set(Some(&g.global))?;
        out.push(TableDigest {
            file: GLOBAL_FILE.to_string(),
            level: level.label().to_string(),
            sha256: canonical_digest(&set, &hasher)?,
        });
        let unknown: Vec<u32> = g
            .by_module
            .keys()
            .filter(|m| !g.modules.iter().any(|(x, _)| x == *m))
            .copied()
            .collect();
        if !unknown.is_empty() {
            return Err(LibraryError::Invalid(format!(
                "{} tables: records of {} modules that module.jsonl does not list (name indices {:?})",
                level.label(),
                unknown.len(),
                &unknown[..unknown.len().min(5)]
            )));
        }
    }
    Ok(out)
}

/// The outcome of [`verify_table_digests`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DigestReport {
    /// Per level: files compared and files differing.
    pub levels: BTreeMap<String, (u64, u64)>,
    /// The first differing files (at most 20).
    pub examples: Vec<String>,
}

impl DigestReport {
    /// `true` when every level the index names was compared and nothing differs.
    #[must_use]
    pub fn passed(&self, levels: &[String]) -> bool {
        !levels.is_empty()
            && levels
                .iter()
                .all(|l| self.levels.get(l).is_some_and(|(n, d)| *n > 0 && *d == 0))
    }
}

/// Recompute every table digest the index records from what the cache serves.
///
/// # Errors
/// An unreadable module file, an unknown level, or a reference out of range.
pub fn verify_table_digests(library: &Library) -> LibraryResult<DigestReport> {
    let meta = library.meta();
    let mut report = DigestReport::default();
    let mut file_slot: HashMap<&str, Option<usize>> = HashMap::new();
    for (slot, m) in library.index().modules.iter().enumerate() {
        file_slot.insert(m.file.as_str(), Some(slot));
    }
    file_slot.insert(library.index().global.file.as_str(), None);
    for d in &library.index().table_digests {
        let level = DumpLevel::from_label(&d.level).ok_or_else(|| {
            LibraryError::Invalid(format!("table digest of an unknown level {}", d.level))
        })?;
        let slot = *file_slot.get(d.file.as_str()).ok_or_else(|| {
            LibraryError::Invalid(format!("table digest of an unknown file {}", d.file))
        })?;
        let mut mf = match slot {
            Some(s) => library.open_module(s)?,
            None => library.open_global()?,
        };
        let got = mf.tables(level)?;
        let store = mf.full_store(&meta)?;
        let hasher = StoreHasher::new(&store, HashPlant::None)?;
        let sha = canonical_digest(&got, &hasher)?;
        let e = report.levels.entry(d.level.clone()).or_insert((0, 0));
        e.0 += 1;
        if sha != d.sha256 {
            e.1 += 1;
            if report.examples.len() < 20 {
                report.examples.push(format!(
                    "{} {}: {} recorded, {sha} served",
                    d.level, d.file, d.sha256
                ));
            }
        }
    }
    Ok(report)
}

/// The outcome of [`table_round_trip`].
#[derive(Debug, Clone, Default)]
pub struct TableGateReport {
    /// Module files compared (the global file not counted).
    pub modules: usize,
    /// Per level: records compared and records differing.
    pub levels: BTreeMap<&'static str, (u64, u64)>,
    /// Per (level, table): records compared and records differing.
    pub tables: BTreeMap<(&'static str, &'static str), (u64, u64)>,
    /// The first differences (at most 20): level, module, table, record.
    pub examples: Vec<String>,
}

impl TableGateReport {
    /// `true` when no record differs at any level and something was compared.
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.levels.is_empty() && self.levels.values().all(|(n, d)| *n > 0 && *d == 0)
    }

    /// A multi-line summary.
    #[must_use]
    pub fn render(&self) -> String {
        let mut s = format!(
            "TABLES {}: {} module files and the global file\n",
            if self.passed() { "PASS" } else { "FAIL" },
            self.modules
        );
        for (l, (n, d)) in &self.levels {
            s.push_str(&format!("  {l}: {n} records compared, {d} differing\n"));
        }
        for ((l, t), (n, d)) in &self.tables {
            if *d != 0 {
                s.push_str(&format!("  {l} {t}: {d} of {n} differ\n"));
            }
        }
        for e in &self.examples {
            s.push_str(&format!("  e.g. {e}\n"));
        }
        s
    }
}

/// Gatekeeper GK-5: compare the cache's tables with the dump's, for every
/// module and every level given with its record store.
///
/// # Errors
/// A module of the dump the cache lacks, an unreadable file, or a reference
/// out of range.
pub fn table_round_trip(
    library: &Library,
    dump: &DumpDir,
    levels: &[(DumpLevel, &RecordStore)],
) -> LibraryResult<TableGateReport> {
    table_round_trip_over(library, None, dump, levels)
}

/// [`table_round_trip`] of a library over a base: the tables of the records
/// without a module that the library's index lists "as the base's" are
/// compared with `base`'s cache, the others with the library's own global
/// file. Without `base`, a layered library's tables of that kind count as
/// missing from the cache.
///
/// # Errors
/// As [`table_round_trip`].
pub fn table_round_trip_over(
    library: &Library,
    base: Option<&Library>,
    dump: &DumpDir,
    levels: &[(DumpLevel, &RecordStore)],
) -> LibraryResult<TableGateReport> {
    let mut report = TableGateReport {
        modules: library.index().modules.len(),
        ..TableGateReport::default()
    };
    let meta = library.meta();
    for &(level, store) in levels {
        let label = level.label();
        let hasher = StoreHasher::new(store, HashPlant::None)?;
        let grouped = group_dump_lines(dump, level)?;
        // the dump's module name index -> cache slot
        let mut want_of_slot: Vec<Option<u32>> = vec![None; report.modules];
        for &(m, _) in &grouped.modules {
            let c = comps(components_of(store, m)?);
            let slot = library.module_slot(&c).ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "table gate: module {} is not in the cache",
                    module_text(&c)
                ))
            })?;
            if let Some(w) = want_of_slot.get_mut(slot) {
                *w = Some(m);
            }
        }
        let mut ids = Interner::default();
        let mut compare = |want: TableSet,
                           got: TableSet,
                           got_store: &RecordStore,
                           where_: String,
                           report: &mut TableGateReport|
         -> LibraryResult<()> {
            let got_hasher = StoreHasher::new(got_store, HashPlant::None)?;
            let want = canonical(want, &hasher, &mut ids)?;
            let got = canonical(got, &got_hasher, &mut ids)?;
            for (id, n, d, first) in want.diff_by_table(&got) {
                if !cache_table(id) {
                    continue;
                }
                let e = report.tables.entry((label, id.stem())).or_insert((0, 0));
                e.0 += n;
                e.1 += d;
                let l = report.levels.entry(label).or_insert((0, 0));
                l.0 += n;
                l.1 += d;
                if let Some(i) = first {
                    if report.examples.len() < 20 {
                        report.examples.push(format!(
                            "{label} {where_} {}: record {i} ({} in the dump, {} in the cache)",
                            id.stem(),
                            want.len_of(id),
                            got.len_of(id)
                        ));
                    }
                }
            }
            Ok(())
        };
        for (slot, m) in want_of_slot.iter().enumerate() {
            let want = GroupedLines::table_set(m.and_then(|m| grouped.by_module.get(&m)))?;
            let mut mf = library.open_module(slot)?;
            let got = mf.tables(level)?;
            let store = mf.full_store(&meta)?;
            let name = library
                .index()
                .modules
                .get(slot)
                .map_or_else(|| format!("slot {slot}"), |m| module_text(&m.module));
            compare(want, got, &store, name, &mut report)?;
        }
        let mut want = GroupedLines::table_set(Some(&grouped.global))?;
        if let (Some(layer), Some(base)) = (library.layer(), base) {
            let mut bf = base.open_global()?;
            let base_tables = bf.tables(level)?;
            let base_store = bf.full_store(&base.meta())?;
            let mut want_base = TableSet::default();
            let mut got_base = TableSet::default();
            for g in layer.global_as_base.iter().filter(|g| g.level == label) {
                let id = TableId::from_stem(&g.table)
                    .ok_or_else(|| LibraryError::Invalid(format!("no table {}", g.table)))?;
                want_base.copy_table_from(&want, id);
                want.clear_table(id);
                got_base.copy_table_from(&base_tables, id);
            }
            let where_ = "(no module, as the base's)".to_string();
            compare(want_base, got_base, &base_store, where_, &mut report)?;
        }
        let mut gf = library.open_global()?;
        let got = gf.tables(level)?;
        let store = gf.full_store(&meta)?;
        compare(want, got, &store, "(no module)".to_string(), &mut report)?;
    }
    Ok(report)
}
