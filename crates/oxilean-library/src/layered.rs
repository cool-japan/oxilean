//! Layered dumps (`tools/lean-library-dump/RECORDS.md`, section 3): a
//! library's dump over the dumps of the libraries below it (`Std` over
//! `Init`).
//!
//! A layered dump holds its own modules only. It names its bases in
//! [`BASES_FILE`] (`root`, `modules`, `modules_sha256`, `manifest_sha256`,
//! one row per base, lowest first) and refers into them **by name** only:
//! every pool starts at 0 in every dump. [`LayeredDump::open`] opens a dump
//! with the base directories it is given and refuses a base whose root,
//! module count, `modules.txt` hash or `MANIFEST.tsv` hash differs from the
//! dump's row, a base list of another length, and a base directory given
//! to a dump without [`BASES_FILE`] (or none given to one with it).
//!
//! * [`BaseFacts`] are the names a cross-check of the layered dump needs
//!   from its bases, per level: the constants of each base's export, the
//!   excluded ones, and the structures' fields (an inherited field's
//!   `decl_range` name).
//! * [`DumpGraph`] is a [`ModuleGraph`] over the `module` tables of the
//!   dumps (bases first): [`closure_gate`] runs [`import_closure`] on a
//!   header and compares the module list, order and flags with what real
//!   Lean's header processing gave (`libraryprobe header`), without a cache
//!   (gate G-L3).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxilean_kernel::Name;

use crate::cache::module::{sha256_hex, CComp, CImport};
use crate::closure::{import_closure, ClosurePlant, Header, ModuleGraph};
use crate::crosscheck::declared_constants;
use crate::dump::{components_of, kernel_name_of, DumpDir, DumpLevel, NameComponent};
use crate::error::{LibraryError, LibraryResult};
use crate::header_gate::{compare_module_rows, parse_probe_modules, probe_file, HeaderGateReport};
use crate::tables::TableSet;

/// The file of a layered dump that names its bases.
pub const BASES_FILE: &str = "bases.tsv";

/// The header line of [`BASES_FILE`].
pub const BASES_HEADER: &str = "root\tmodules\tmodules_sha256\tmanifest_sha256";

/// One row of [`BASES_FILE`]: what a base dump must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasePin {
    /// The base's root module, as the name key of its `root-module.txt`.
    pub root: String,
    /// The number of lines of its `modules.txt`.
    pub modules: u64,
    /// The SHA-256 (hex) of its `modules.txt`.
    pub modules_sha256: String,
    /// The SHA-256 (hex) of its `MANIFEST.tsv`.
    pub manifest_sha256: String,
}

impl BasePin {
    /// The pin of a base dump directory, computed from its files.
    ///
    /// # Errors
    /// A missing `root-module.txt`, `modules.txt` or `MANIFEST.tsv`.
    pub fn of(base: &Path) -> LibraryResult<Self> {
        let read = |f: &str| {
            let p = base.join(f);
            std::fs::read(&p).map_err(|e| LibraryError::io(&p.display().to_string(), &e))
        };
        let root_bytes = read(crate::dump::ROOT_MODULE_FILE)?;
        let root_text = String::from_utf8_lossy(&root_bytes);
        let root = root_text.lines().next().unwrap_or_default().to_string();
        let modules_txt = read("modules.txt")?;
        let modules = modules_txt.iter().filter(|&&b| b == b'\n').count() as u64;
        Ok(Self {
            root,
            modules,
            modules_sha256: sha256_hex(&modules_txt),
            manifest_sha256: sha256_hex(&read("MANIFEST.tsv")?),
        })
    }

    /// The row's line in [`BASES_FILE`].
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}",
            self.root, self.modules, self.modules_sha256, self.manifest_sha256
        )
    }
}

/// Parse the text of [`BASES_FILE`].
///
/// # Errors
/// Another header, a row without four columns, or a bad module count.
pub fn parse_bases(text: &str) -> LibraryResult<Vec<BasePin>> {
    let mut lines = text.lines();
    if lines.next() != Some(BASES_HEADER) {
        return Err(LibraryError::Invalid(format!(
            "{BASES_FILE}: the header is not {BASES_HEADER:?}"
        )));
    }
    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 4 {
            return Err(LibraryError::Invalid(format!(
                "{BASES_FILE} line {}: {} columns",
                i + 2,
                cols.len()
            )));
        }
        let modules = cols[1].parse::<u64>().map_err(|_| {
            LibraryError::Invalid(format!(
                "{BASES_FILE} line {}: bad count {}",
                i + 2,
                cols[1]
            ))
        })?;
        out.push(BasePin {
            root: cols[0].to_string(),
            modules,
            modules_sha256: cols[2].to_string(),
            manifest_sha256: cols[3].to_string(),
        });
    }
    Ok(out)
}

/// The rows of a dump's [`BASES_FILE`] (empty when the dump has none: a
/// dump of a library with no base).
///
/// # Errors
/// An unreadable or malformed file.
pub fn read_bases(dump: &Path) -> LibraryResult<Vec<BasePin>> {
    let path = dump.join(BASES_FILE);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
    parse_bases(&text)
}

/// A dump opened with its bases, each checked against the dump's pins.
#[derive(Debug, Clone)]
pub struct LayeredDump {
    /// The dump.
    pub dump: DumpDir,
    /// Its bases, lowest first.
    pub bases: Vec<DumpDir>,
    /// The pins of [`BASES_FILE`].
    pub pins: Vec<BasePin>,
}

impl LayeredDump {
    /// Open the dump at `root` over the base dumps `bases` (lowest first).
    ///
    /// # Errors
    /// A base list that is not the dump's (another length, a base given to
    /// a dump without [`BASES_FILE`]), a base whose pin differs from its row
    /// (named, with the field), or what [`DumpDir::open`] refuses.
    pub fn open(root: impl Into<PathBuf>, bases: &[PathBuf]) -> LibraryResult<Self> {
        let root = root.into();
        let dump = DumpDir::open(&root)?;
        let pins = read_bases(&root)?;
        if pins.len() != bases.len() {
            return Err(LibraryError::Invalid(format!(
                "{}: {BASES_FILE} names {} base(s), {} given",
                root.display(),
                pins.len(),
                bases.len()
            )));
        }
        let mut opened = Vec::with_capacity(bases.len());
        for (pin, dir) in pins.iter().zip(bases) {
            let got = BasePin::of(dir)?;
            let field = if got.root != pin.root {
                Some(("root", &pin.root, &got.root))
            } else if got.modules_sha256 != pin.modules_sha256 {
                Some(("modules_sha256", &pin.modules_sha256, &got.modules_sha256))
            } else if got.manifest_sha256 != pin.manifest_sha256 {
                Some((
                    "manifest_sha256",
                    &pin.manifest_sha256,
                    &got.manifest_sha256,
                ))
            } else {
                None
            };
            if let Some((what, want, have)) = field {
                return Err(LibraryError::Invalid(format!(
                    "base {}: {what} is {have}, {BASES_FILE} of {} pins {want}",
                    dir.display(),
                    root.display()
                )));
            }
            if got.modules != pin.modules {
                return Err(LibraryError::Invalid(format!(
                    "base {}: {} modules, {BASES_FILE} of {} pins {}",
                    dir.display(),
                    got.modules,
                    root.display(),
                    pin.modules
                )));
            }
            opened.push(DumpDir::open(dir)?);
        }
        Ok(Self {
            dump,
            bases: opened,
            pins,
        })
    }

    /// The number of the bases' modules (the environment index of the dump's
    /// first own module).
    #[must_use]
    pub fn base_modules(&self) -> u64 {
        self.pins.iter().map(|p| p.modules).sum()
    }

    /// The bases' facts of [`BaseFacts`], read one level at a time.
    ///
    /// # Errors
    /// What reading a base's spaces and tables refuses.
    pub fn base_facts(&self) -> LibraryResult<BaseFacts> {
        BaseFacts::read(&self.bases)
    }
}

/// The structures of a table set by name: each one's own field names and its
/// parents (`structure`'s `fieldNames` and `parentInfo`).
pub type StructureFields = HashMap<Name, (Vec<Name>, Vec<Name>)>;

/// The structures of a level's `structure` table, by name.
#[must_use]
pub fn structure_fields(store: &oxilean_export::RecordStore, tables: &TableSet) -> StructureFields {
    let name = |i: u32| store.kernel_name(i).cloned();
    let mut out = HashMap::new();
    for s in &tables.structure {
        let Some(sn) = name(s.name.0) else { continue };
        let own: Vec<Name> = s.field_names.iter().filter_map(|f| name(f.0)).collect();
        let parents: Vec<Name> = s
            .parent_info
            .iter()
            .filter_map(|p| name(p.struct_name.0))
            .collect();
        out.insert(sn, (own, parents));
    }
    out
}

/// What the bases hold at one level, by name.
#[derive(Debug, Clone, Default)]
pub struct BaseLevelFacts {
    /// The constants of the bases' exports at the level.
    pub declared: HashSet<Name>,
    /// The constants of the bases' `constant` tables with an exclusion.
    pub excluded: HashSet<Name>,
    /// The bases' structures.
    pub structures: StructureFields,
}

/// What a layered dump's cross-check needs of its bases.
#[derive(Debug, Clone, Default)]
pub struct BaseFacts {
    /// The private level.
    pub private: BaseLevelFacts,
    /// The exported level.
    pub exported: BaseLevelFacts,
    /// The server level.
    pub server: BaseLevelFacts,
    /// The bases' module names, in environment order.
    pub modules: Vec<Name>,
}

impl BaseFacts {
    /// Read the facts of `bases`, one level's space at a time.
    ///
    /// # Errors
    /// What reading a base's spaces and tables refuses.
    pub fn read(bases: &[DumpDir]) -> LibraryResult<Self> {
        let mut out = BaseFacts::default();
        for b in bases {
            for m in b.modules_txt()? {
                out.modules.push(kernel_name_of(&m));
            }
            for level in DumpLevel::ALL {
                let store = b.read_space(level)?;
                let tables = b.read_tables(level)?;
                let facts = out.level_mut(level);
                facts.declared.extend(declared_constants(&store));
                for r in &tables.constant {
                    if r.excluded.is_some() {
                        if let Some(n) = store.kernel_name(r.name.0) {
                            facts.excluded.insert(n.clone());
                        }
                    }
                }
                facts.structures.extend(structure_fields(&store, &tables));
            }
        }
        Ok(out)
    }

    /// The facts of a level.
    #[must_use]
    pub fn level(&self, level: DumpLevel) -> &BaseLevelFacts {
        match level {
            DumpLevel::Private => &self.private,
            DumpLevel::Exported => &self.exported,
            DumpLevel::Server => &self.server,
        }
    }

    fn level_mut(&mut self, level: DumpLevel) -> &mut BaseLevelFacts {
        match level {
            DumpLevel::Private => &mut self.private,
            DumpLevel::Exported => &mut self.exported,
            DumpLevel::Server => &mut self.server,
        }
    }
}

fn ccomps(comps: &[NameComponent]) -> Vec<CComp> {
    comps
        .iter()
        .map(|c| match c {
            NameComponent::Str(s) => CComp::Str(s.clone()),
            NameComponent::Num(n) => CComp::Num(*n),
        })
        .collect()
}

/// One module of a [`DumpGraph`].
#[derive(Debug, Clone)]
struct GraphModule {
    module: Vec<CComp>,
    imports: Vec<CImport>,
    is_module: bool,
}

/// The module graph of dumps (bases first): every module of their `module`
/// tables, at the environment index the table gives.
#[derive(Debug, Clone, Default)]
pub struct DumpGraph {
    modules: Vec<GraphModule>,
    slots: HashMap<Vec<CComp>, usize>,
}

impl DumpGraph {
    /// Read the `module` tables of `dumps` (lowest first) at `level`. The
    /// tables together must give every environment index from 0 once, in
    /// order, and each dump's rows must be its `modules.txt` in order.
    ///
    /// # Errors
    /// A gap, a repeated index or module, a module table that is not the
    /// dump's `modules.txt`, or what reading a dump refuses.
    pub fn read(dumps: &[&DumpDir], level: DumpLevel) -> LibraryResult<Self> {
        let mut g = DumpGraph::default();
        for d in dumps {
            let store = d.read_space(level)?;
            let tables = d.read_tables(level)?;
            let listed = d.modules_txt()?;
            if listed.len() != tables.module.len() {
                return Err(LibraryError::Invalid(format!(
                    "{}: {} module rows, modules.txt {} lines",
                    d.root().display(),
                    tables.module.len(),
                    listed.len()
                )));
            }
            for (k, row) in tables.module.iter().enumerate() {
                let comps = components_of(&store, row.module.0)?;
                if Some(&comps) != listed.get(k) {
                    return Err(LibraryError::Invalid(format!(
                        "{}: module row {k} is not line {k} of modules.txt",
                        d.root().display()
                    )));
                }
                if row.idx as usize != g.modules.len() {
                    return Err(LibraryError::Invalid(format!(
                        "{}: module row {k} has index {}, expected {}",
                        d.root().display(),
                        row.idx,
                        g.modules.len()
                    )));
                }
                let mut imports = Vec::with_capacity(row.imports.len());
                for i in &row.imports {
                    imports.push(CImport {
                        module: ccomps(&components_of(&store, i.module.0)?),
                        public: i.public,
                        meta: i.meta,
                        all: i.all,
                    });
                }
                let module = ccomps(&comps);
                if g.slots.insert(module.clone(), g.modules.len()).is_some() {
                    return Err(LibraryError::Invalid(format!(
                        "{}: module {} twice",
                        d.root().display(),
                        crate::loader::module_text(&module)
                    )));
                }
                g.modules.push(GraphModule {
                    module,
                    imports,
                    is_module: row.is_module,
                });
            }
        }
        Ok(g)
    }

    /// The number of modules.
    #[must_use]
    pub fn len(&self) -> usize {
        self.modules.len()
    }

    /// Whether the graph has no module.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty()
    }

    /// The module of a slot.
    #[must_use]
    pub fn module(&self, slot: usize) -> Vec<CComp> {
        self.modules
            .get(slot)
            .map(|m| m.module.clone())
            .unwrap_or_default()
    }
}

impl ModuleGraph for DumpGraph {
    fn slot(&self, module: &[CComp]) -> Option<usize> {
        self.slots.get(module).copied()
    }

    fn imports(&self, slot: usize) -> &[CImport] {
        self.modules.get(slot).map_or(&[], |m| m.imports.as_slice())
    }

    fn is_module(&self, slot: usize) -> bool {
        self.modules.get(slot).is_some_and(|m| m.is_module)
    }
}

/// Gate G-L3 on one header: the import closure of `text` (`in_server` the
/// probe's `--server`) over `graph` against the probe's
/// `PREFIX.modules.tsv` (`probe` the prefix): the module list, its order
/// and every module's flags. Only the module fields of the report are set.
///
/// # Errors
/// An unreadable probe file, a malformed header, or a closure
/// [`import_closure`] refuses.
pub fn closure_gate(
    graph: &DumpGraph,
    text: &str,
    in_server: bool,
    probe: &Path,
    plant: ClosurePlant,
) -> LibraryResult<HeaderGateReport> {
    let path = probe_file(probe, "modules.tsv");
    let want = parse_probe_modules(
        &std::fs::read_to_string(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?,
    )?;
    let header = Header::parse(text, in_server)?;
    let got = import_closure(graph, &header, plant)?;
    let mut report = HeaderGateReport {
        header: header.text(),
        ..HeaderGateReport::default()
    };
    compare_module_rows(&|slot| graph.module(slot), &got, &want, &mut report);
    Ok(report)
}

/// Whether a [`closure_gate`] report passed (the module rows only).
#[must_use]
pub fn closure_passed(report: &HeaderGateReport) -> bool {
    report.module_differences == 0 && report.lean_modules == report.loader_modules
}

#[cfg(test)]
mod tests {
    use super::{parse_bases, BasePin, LayeredDump, BASES_FILE, BASES_HEADER};
    use std::path::{Path, PathBuf};

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "oxilean-library-layered-{tag}-{}",
            std::process::id()
        ));
        if d.exists() {
            std::fs::remove_dir_all(&d).expect("clear");
        }
        std::fs::create_dir_all(&d).expect("create");
        d
    }

    fn fake_dump(dir: &Path, root: &str, modules: &[&str]) {
        std::fs::write(dir.join("root-module.txt"), format!("[\"{root}\"]\n")).expect("root");
        let text: String = modules.iter().map(|m| format!("[\"{m}\"]\n")).collect();
        std::fs::write(dir.join("modules.txt"), text).expect("modules");
        std::fs::write(
            dir.join("MANIFEST.tsv"),
            "path\tsha256\tlines\tbytes\tgzip\n",
        )
        .expect("manifest");
    }

    #[test]
    fn a_bases_file_parses_and_a_bad_header_is_refused() {
        let text = format!("{BASES_HEADER}\n[\"Init\"]\t678\taa\tbb\n");
        let rows = parse_bases(&text).expect("parses");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].modules, 678);
        assert_eq!(rows[0].line(), "[\"Init\"]\t678\taa\tbb");
        assert!(parse_bases("root\tmodules\n").is_err());
        assert!(parse_bases(&format!("{BASES_HEADER}\nx\ty\tz\tw\n")).is_err());
    }

    #[test]
    fn a_base_whose_pin_differs_is_refused_by_field() {
        let base = temp("base");
        fake_dump(&base, "Init", &["Init", "Init.Prelude"]);
        let top = temp("top");
        fake_dump(&top, "Std", &["Std"]);
        let pin = BasePin::of(&base).expect("pin");
        assert_eq!(pin.modules, 2);
        std::fs::write(
            top.join(BASES_FILE),
            format!("{BASES_HEADER}\n{}\n", pin.line()),
        )
        .expect("bases");
        let ok = LayeredDump::open(&top, std::slice::from_ref(&base)).expect("opens");
        assert_eq!(ok.base_modules(), 2);
        // no base given to a layered dump, and a base given to a plain one
        assert!(LayeredDump::open(&top, &[]).is_err());
        assert!(LayeredDump::open(&base, std::slice::from_ref(&top)).is_err());
        // one hex digit of the manifest pin changed (planted fault base_pin_wrong)
        let mut wrong = pin.clone();
        let first = wrong.manifest_sha256.remove(0);
        wrong
            .manifest_sha256
            .insert(0, if first == '0' { '1' } else { '0' });
        std::fs::write(
            top.join(BASES_FILE),
            format!("{BASES_HEADER}\n{}\n", wrong.line()),
        )
        .expect("bases");
        let e = LayeredDump::open(&top, std::slice::from_ref(&base)).expect_err("refused");
        assert!(e.to_string().contains("manifest_sha256"), "{e}");
        std::fs::remove_dir_all(&base).ok();
        std::fs::remove_dir_all(&top).ok();
    }
}
