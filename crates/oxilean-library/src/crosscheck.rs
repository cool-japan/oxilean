//! The cross-check of a dump (item 3a): every reference resolves, and every
//! count equals the dump's own.
//!
//! *Counts.* Each table's record count equals its `MANIFEST.tsv` line count;
//! the export and its extra file together have exactly one line per pool and
//! declaration record (plus the header); the pools and the constant count
//! equal the `COUNTS` line the dump run printed; there is one `visibility`
//! row per private `constant` row.
//!
//! *References.* Every name and expression index of every table record is in
//! range of its pool, and every name used **as a constant** (the
//! [`crate::tables::refs::ConstRef`] fields, and the constants inside the
//! tables' expressions) resolves, with a named outcome:
//! [`RefOutcome::Constant`] (a constant of the level's export),
//! [`RefOutcome::Excluded`] (a constant of the `constant` table that the
//! export leaves out, `RECORDS.md` section 3), [`RefOutcome::DroppedAtLevel`]
//! (exported level: a constant of the private level that this level does not
//! load) or [`RefOutcome::InheritedField`] (a `decl_range` name
//! `<Structure>.<field>` of a field the structure inherits, by the
//! `structure` table). Anything else is unexplained and fails the check. At
//! the exported level, the constants the declarations use and the level does
//! not have must be exactly the `dangling` table.
//!
//! *A layered dump* ([`crate::layered`], `Std` over `Init`) is checked with a
//! [`Layer`]: its `COUNTS` modules are the bases' modules plus its own
//! `module` rows (`base_modules` the bases' count); each `module` row is the
//! line of `modules.txt` at its position, at the environment index base
//! modules + position; every record's `module` is an own module; a constant
//! reference may also resolve to [`RefOutcome::BaseConstant`] (a constant of
//! a base at this level; a base's excluded constant is
//! [`RefOutcome::Excluded`], a base's private constant the exported level
//! drops [`RefOutcome::DroppedAtLevel`], a field a base's structure gives
//! [`RefOutcome::InheritedField`]); and `dangling` lists the constants that
//! neither the dump nor a base has at the level.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxilean_export::records::{DeclRec, ExprRec};
use oxilean_export::RecordStore;
use oxilean_kernel::{Name, NameView};

use crate::dump::{DumpCounts, DumpLevel, ManifestRow};
use crate::layered::{structure_fields, BaseFacts, BaseLevelFacts, StructureFields};
use crate::tables::refs::NameRole;
use crate::tables::types::DanglingPart;
use crate::tables::{TableId, TableSet, TableVisitor};

/// How a constant reference resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RefOutcome {
    /// A constant of the level's export.
    Constant,
    /// A constant the export excludes (unsafe, or partial).
    Excluded,
    /// Exported level: a private-level constant this level does not load.
    DroppedAtLevel,
    /// A `decl_range` name of an inherited structure field.
    InheritedField,
    /// A layered dump: a constant of a base at this level.
    BaseConstant,
    /// Nothing explains it.
    Unexplained,
}

/// What the exported level's check needs from the private level.
#[derive(Debug, Clone, Default)]
pub struct PrivateFacts {
    /// The constants of the private export.
    pub exported_constants: HashSet<Name>,
    /// The constants of the `constant` table with an exclusion.
    pub excluded: HashSet<Name>,
    /// The private `constant` row count.
    pub constant_rows: usize,
}

/// One count comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountCheck {
    /// What is compared.
    pub what: String,
    /// The dump's own figure.
    pub expected: u64,
    /// The figure read.
    pub measured: u64,
}

/// The outcome of [`cross_check`].
#[derive(Debug, Clone, Default)]
pub struct CrossCheckReport {
    /// The level.
    pub level: Option<DumpLevel>,
    /// Every count comparison.
    pub counts: Vec<CountCheck>,
    /// Constant references per table and outcome.
    pub outcomes: BTreeMap<(String, RefOutcome), u64>,
    /// Name and expression references checked in range.
    pub refs_checked: u64,
    /// The constants the level's declarations use that the level lacks,
    /// as (declaration, part, missing) triples.
    pub dangling_computed: usize,
    /// The `dangling` table's records.
    pub dangling_table: usize,
    /// Per table: lines of the file, and lines whose record, re-serialized,
    /// is not the line's JSON value (gatekeeper GK-4).
    pub reserialized: BTreeMap<String, (u64, u64)>,
    /// Failures (at most 50 kept), and their total.
    pub failures: Vec<String>,
    /// The number of failures.
    pub failure_count: u64,
}

impl CrossCheckReport {
    /// `true` when every count agrees and nothing is unexplained.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failure_count == 0
    }

    fn fail(&mut self, msg: String) {
        self.failure_count += 1;
        if self.failures.len() < 50 {
            self.failures.push(msg);
        }
    }

    fn count(&mut self, what: impl Into<String>, expected: u64, measured: u64) {
        let what = what.into();
        if expected != measured {
            self.fail(format!("{what}: expected {expected}, measured {measured}"));
        }
        self.counts.push(CountCheck {
            what,
            expected,
            measured,
        });
    }

    /// The total of an outcome over all tables.
    #[must_use]
    pub fn outcome_total(&self, outcome: RefOutcome) -> u64 {
        self.outcomes
            .iter()
            .filter(|((_, o), _)| *o == outcome)
            .map(|(_, n)| *n)
            .sum()
    }

    /// A multi-line summary.
    #[must_use]
    pub fn render(&self) -> String {
        let mut s = format!(
            "cross-check {}: {} counts, {} references in range, dangling computed {} / table {}, failures {}\n",
            self.level.map_or("?", DumpLevel::label),
            self.counts.len(),
            self.refs_checked,
            self.dangling_computed,
            self.dangling_table,
            self.failure_count
        );
        let lines: u64 = self.reserialized.values().map(|(l, _)| l).sum();
        let bad: u64 = self.reserialized.values().map(|(_, m)| m).sum();
        s.push_str(&format!(
            "  re-serialized: {} tables, {lines} records, {bad} differing from their lines\n",
            self.reserialized.len()
        ));
        for (t, (l, m)) in &self.reserialized {
            if *m != 0 {
                s.push_str(&format!("    {t}: {m} of {l} differ\n"));
            }
        }
        for o in [
            RefOutcome::Constant,
            RefOutcome::Excluded,
            RefOutcome::DroppedAtLevel,
            RefOutcome::InheritedField,
            RefOutcome::BaseConstant,
            RefOutcome::Unexplained,
        ] {
            // a dump without bases has no base outcome: its lines stay as they were
            if o == RefOutcome::BaseConstant && self.outcome_total(o) == 0 {
                continue;
            }
            s.push_str(&format!("  {o:?}: {}\n", self.outcome_total(o)));
        }
        for f in &self.failures {
            s.push_str(&format!("  FAIL {f}\n"));
        }
        s
    }
}

/// The constants every declaration record of a store introduces.
#[must_use]
pub fn declared_constants(store: &RecordStore) -> HashSet<Name> {
    let mut out = HashSet::new();
    for d in &store.decls {
        for n in d.introduced_names() {
            if let Some(k) = store.kernel_name(n) {
                out.insert(k.clone());
            }
        }
    }
    out
}

/// The constants an expression uses (`Expr.getUsedConstants`).
fn used_constants(store: &RecordStore, root: u32, memo: &mut HashMap<u32, Vec<u32>>) -> Vec<u32> {
    if let Some(v) = memo.get(&root) {
        return v.clone();
    }
    let mut seen: HashSet<u32> = HashSet::new();
    let mut out: BTreeSet<u32> = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(cached) = memo.get(&i) {
            out.extend(cached.iter().copied());
            continue;
        }
        match store.exprs.get(i as usize) {
            Some(ExprRec::Const { name, .. }) => {
                out.insert(*name);
            }
            Some(ExprRec::Proj { type_name, .. }) => {
                // `getUsedConstants` folds over `.const` only; a projection's
                // structure name is not a use. Its child is visited below.
                let _ = type_name;
            }
            _ => {}
        }
        if let Some(r) = store.exprs.get(i as usize) {
            stack.extend(r.children());
        }
    }
    let v: Vec<u32> = out.into_iter().collect();
    memo.insert(root, v.clone());
    v
}

/// What a layered dump's cross-check knows of its bases (see the module
/// documentation).
#[derive(Debug, Clone, Copy)]
pub struct Layer<'a> {
    /// The bases' facts.
    pub base: &'a BaseFacts,
    /// The number of the bases' modules (`bases.tsv`).
    pub base_modules: u64,
    /// The dump's own modules, in `modules.txt` order.
    pub own_modules: &'a [Name],
}

struct WalkLayer<'a> {
    at_level: &'a BaseLevelFacts,
    private: &'a BaseLevelFacts,
    own_modules: HashSet<Name>,
}

struct RefWalk<'a> {
    store: &'a RecordStore,
    level: DumpLevel,
    declared: &'a HashSet<Name>,
    private: Option<&'a PrivateFacts>,
    excluded: &'a HashSet<Name>,
    inherited: &'a HashSet<Name>,
    layer: Option<WalkLayer<'a>>,
    report: CrossCheckReport,
    table_exprs: Vec<(TableId, u32)>,
}

impl RefWalk<'_> {
    fn classify(&self, table: TableId, n: &Name) -> RefOutcome {
        if self.declared.contains(n) {
            return RefOutcome::Constant;
        }
        if self.excluded.contains(n) {
            return RefOutcome::Excluded;
        }
        if let Some(p) = self.private {
            if p.excluded.contains(n) {
                return RefOutcome::Excluded;
            }
        }
        if let Some(l) = &self.layer {
            if l.at_level.declared.contains(n) {
                return RefOutcome::BaseConstant;
            }
            if l.at_level.excluded.contains(n) || l.private.excluded.contains(n) {
                return RefOutcome::Excluded;
            }
        }
        if let Some(p) = self.private {
            if p.exported_constants.contains(n) {
                return RefOutcome::DroppedAtLevel;
            }
            if let Some(l) = &self.layer {
                if l.private.declared.contains(n) {
                    return RefOutcome::DroppedAtLevel;
                }
            }
        }
        if table == TableId::DeclRange && self.inherited.contains(n) {
            return RefOutcome::InheritedField;
        }
        RefOutcome::Unexplained
    }

    fn note(&mut self, table: TableId, n: &Name) {
        let o = self.classify(table, n);
        *self
            .report
            .outcomes
            .entry((table.stem().to_string(), o))
            .or_insert(0) += 1;
        if o == RefOutcome::Unexplained {
            self.report.fail(format!(
                "{} ({}): constant {n} does not resolve",
                table.stem(),
                self.level.label()
            ));
        }
    }
}

impl TableVisitor for RefWalk<'_> {
    fn record(&mut self, table: TableId, module: Option<u32>) {
        let (Some(l), Some(m)) = (&self.layer, module) else {
            return;
        };
        let own = self
            .store
            .kernel_name(m)
            .is_some_and(|n| l.own_modules.contains(n));
        if !own {
            let text = self
                .store
                .kernel_name(m)
                .map_or_else(|| format!("index {m}"), ToString::to_string);
            self.report.fail(format!(
                "{} ({}): module {text} is not one of the dump's own modules",
                table.stem(),
                self.level.label()
            ));
        }
    }

    fn name(&mut self, table: TableId, idx: &mut u32, role: NameRole) {
        self.report.refs_checked += 1;
        let Some(n) = self.store.kernel_name(*idx).cloned() else {
            self.report.fail(format!(
                "{}: name index {} out of range",
                table.stem(),
                *idx
            ));
            return;
        };
        if role == NameRole::Constant {
            self.note(table, &n);
        }
    }

    fn expr(&mut self, table: TableId, idx: &mut u32) {
        self.report.refs_checked += 1;
        if (*idx as usize) < self.store.exprs.len() {
            self.table_exprs.push((table, *idx));
        } else {
            self.report.fail(format!(
                "{}: expression index {} out of range",
                table.stem(),
                *idx
            ));
        }
    }
}

/// The `decl_range` names a structure inherits: `S ++ f` for every structure
/// `S` of the table and every field `f` of a structure `S` extends (through
/// `parentInfo`, transitively) that `S` itself does not declare; the
/// structures of `base` (a layered dump's bases) are the parents' too.
fn inherited_field_names(
    store: &RecordStore,
    tables: &TableSet,
    base: Option<&StructureFields>,
) -> HashSet<Name> {
    let own_fields = structure_fields(store, tables);
    let parent = |p: &Name| own_fields.get(p).or_else(|| base.and_then(|b| b.get(p)));
    let mut out = HashSet::new();
    for (s, (own, parents)) in &own_fields {
        let mut stack: Vec<Name> = parents.clone();
        let mut seen: HashSet<Name> = HashSet::new();
        while let Some(p) = stack.pop() {
            if !seen.insert(p.clone()) {
                continue;
            }
            if let Some((pf, pp)) = parent(&p) {
                for f in pf {
                    if !own.contains(f) {
                        if let NameView::Str(_, last) = f.view() {
                            out.insert(s.clone().append_str(last.to_string()));
                        }
                    }
                }
                stack.extend(pp.iter().cloned());
            }
        }
    }
    out
}

/// The export and extra file names of a level (`DumpDir::export_file_name`,
/// `DumpDir::extra_file_name`), as `MANIFEST.tsv` keys.
#[derive(Debug, Clone)]
pub struct LevelFiles {
    /// The export's file name.
    pub export: String,
    /// The extra pool file's name.
    pub extra: String,
}

impl LevelFiles {
    /// The file names of `level` in `dump`.
    #[must_use]
    pub fn of(dump: &crate::dump::DumpDir, level: DumpLevel) -> Self {
        Self {
            export: dump.export_file_name(level),
            extra: dump.extra_file_name(level),
        }
    }
}

/// Cross-check one level of a dump: `store` is the level's pool space
/// (export and extra file, named by `files`), `tables` its tables,
/// `manifest` and `counts` the dump's own figures, `private` (exported and
/// server levels) the private facts.
#[must_use]
pub fn cross_check(
    level: DumpLevel,
    store: &RecordStore,
    tables: &TableSet,
    manifest: &BTreeMap<String, ManifestRow>,
    counts: Option<&DumpCounts>,
    private: Option<&PrivateFacts>,
    files: &LevelFiles,
) -> CrossCheckReport {
    cross_check_layered(level, store, tables, manifest, counts, private, files, None)
}

/// [`cross_check`] of a layered dump's level (`layer`: its bases), or of a
/// dump without bases (`None`, the same as [`cross_check`]).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn cross_check_layered(
    level: DumpLevel,
    store: &RecordStore,
    tables: &TableSet,
    manifest: &BTreeMap<String, ManifestRow>,
    counts: Option<&DumpCounts>,
    private: Option<&PrivateFacts>,
    files: &LevelFiles,
    layer: Option<&Layer<'_>>,
) -> CrossCheckReport {
    let mut report = CrossCheckReport {
        level: Some(level),
        ..CrossCheckReport::default()
    };
    let dir = format!("tables.{}", level.label());
    // Table record counts against the manifest.
    let mut tables_read = 0u64;
    for &id in TableId::ALL {
        if id.exported_only() && level != DumpLevel::Exported {
            continue;
        }
        tables_read += 1;
        let key = format!("{dir}/{}", id.file_name());
        match manifest.get(&key) {
            Some(row) => report.count(
                format!("{key} records"),
                row.lines,
                tables.len_of(id) as u64,
            ),
            None => report.fail(format!("{key} is not in MANIFEST.tsv")),
        }
    }
    // Export and extra file: one line per record.
    let (base, extra) = (files.export.as_str(), files.extra.as_str());
    let lines =
        manifest.get(base).map_or(0, |r| r.lines) + manifest.get(extra).map_or(0, |r| r.lines);
    let records = 1
        + (store.names.len() - 1)
        + (store.levels.len() - 1)
        + store.exprs.len()
        + store.decls.len();
    report.count(format!("{base} + {extra} lines"), lines, records as u64);
    let declared = declared_constants(store);
    if let Some(c) = counts {
        report.count("COUNTS names", c.names, store.names.len() as u64);
        report.count("COUNTS exprs", c.exprs, store.exprs.len() as u64);
        report.count(
            "COUNTS listed (constants of the export)",
            c.listed,
            declared.len() as u64,
        );
        report.count(
            "COUNTS constant_rows",
            c.constant_rows,
            tables.constant.len() as u64,
        );
        if let Some(l) = layer {
            report.count("COUNTS base_modules", c.base_modules, l.base_modules);
            report.count(
                "COUNTS modules (base modules + module rows)",
                c.modules,
                l.base_modules + tables.module.len() as u64,
            );
        } else {
            if c.base_modules != 0 {
                report.fail(format!(
                    "COUNTS base_modules={} but no base was given",
                    c.base_modules
                ));
            }
            report.count("COUNTS modules", c.modules, tables.module.len() as u64);
        }
        report.count("COUNTS tables", c.tables, tables_read);
    } else {
        report.fail(format!("no COUNTS line for the {} run", level.label()));
    }
    if let (Some(p), DumpLevel::Exported) = (private, level) {
        report.count(
            "visibility rows = private constant rows",
            p.constant_rows as u64,
            tables.visibility.len() as u64,
        );
    }
    if let Some(l) = layer {
        check_own_module_rows(store, tables, l, &mut report);
    }
    // References.
    let mut excluded: HashSet<Name> = HashSet::new();
    for r in &tables.constant {
        if r.excluded.is_some() {
            if let Some(n) = store.kernel_name(r.name.0) {
                excluded.insert(n.clone());
            }
        }
    }
    let inherited = inherited_field_names(
        store,
        tables,
        layer.map(|l| &l.base.level(level).structures),
    );
    let walk_layer = layer.map(|l| WalkLayer {
        at_level: l.base.level(level),
        private: &l.base.private,
        own_modules: l.own_modules.iter().cloned().collect(),
    });
    let base_declared = walk_layer.as_ref().map(|l| &l.at_level.declared);
    let mut walk = RefWalk {
        store,
        level,
        declared: &declared,
        private,
        excluded: &excluded,
        inherited: &inherited,
        layer: walk_layer,
        report,
        table_exprs: Vec::new(),
    };
    // `visibility` holds private-space indices: checked by the caller against
    // the private store, not here.
    let mut copy = tables.clone();
    copy.visibility.clear();
    copy.visit_refs(&mut walk);
    // Constants inside the tables' expressions.
    let mut memo: HashMap<u32, Vec<u32>> = HashMap::new();
    let exprs = std::mem::take(&mut walk.table_exprs);
    for (table, e) in exprs {
        for c in used_constants(store, e, &mut memo) {
            if let Some(n) = store.kernel_name(c).cloned() {
                walk.note(table, &n);
            }
        }
    }
    // Constants the declarations use that the level lacks = `dangling`. One
    // bottom-up pass marks the expressions whose subterms use such a
    // constant (children have smaller indices); only marked roots are walked.
    // A base's constant at this level is not lacking.
    let lacks = |n: &Name| !declared.contains(n) && !base_declared.is_some_and(|b| b.contains(n));
    let mut missing_below = vec![false; store.exprs.len()];
    for (i, e) in store.exprs.iter().enumerate() {
        let own = match e {
            ExprRec::Const { name, .. } => store.kernel_name(*name).is_some_and(lacks),
            _ => false,
        };
        missing_below[i] = own
            || e.children()
                .any(|c| missing_below.get(c as usize).copied().unwrap_or(false));
    }
    let mut computed: BTreeSet<(Name, DanglingPart, Name)> = BTreeSet::new();
    for d in &store.decls {
        for (owner, part, root) in decl_parts(d) {
            if !missing_below.get(root as usize).copied().unwrap_or(false) {
                continue;
            }
            for c in used_constants(store, root, &mut memo) {
                let (Some(o), Some(cn)) = (store.kernel_name(owner), store.kernel_name(c)) else {
                    continue;
                };
                if lacks(cn) {
                    computed.insert((o.clone(), part, cn.clone()));
                }
            }
        }
    }
    let mut table: BTreeSet<(Name, DanglingPart, Name)> = BTreeSet::new();
    for r in &tables.dangling {
        if let (Some(o), Some(m)) = (store.kernel_name(r.name.0), store.kernel_name(r.missing.0)) {
            table.insert((o.clone(), r.part, m.clone()));
        }
    }
    let mut report = walk.report;
    report.dangling_computed = computed.len();
    report.dangling_table = tables.dangling.len();
    report.count(
        "dangling records (distinct)",
        tables.dangling.len() as u64,
        table.len() as u64,
    );
    for x in computed.symmetric_difference(&table).take(20) {
        let side = if computed.contains(x) {
            "computed, not in the dangling table"
        } else {
            "in the dangling table, not computed"
        };
        report.fail(format!("dangling {} {:?} {}: {side}", x.0, x.1, x.2));
    }
    let diff = computed.symmetric_difference(&table).count();
    if diff > 20 {
        report.fail(format!("{} more dangling differences", diff - 20));
    }
    report
}

/// A layered dump's `module` rows: row `k` is line `k` of `modules.txt`, at
/// the environment index base modules + `k`.
fn check_own_module_rows(
    store: &RecordStore,
    tables: &TableSet,
    layer: &Layer<'_>,
    report: &mut CrossCheckReport,
) {
    report.count(
        "module rows = own modules (modules.txt)",
        layer.own_modules.len() as u64,
        tables.module.len() as u64,
    );
    for (k, row) in tables.module.iter().enumerate() {
        let name = store.kernel_name(row.module.0);
        if name != layer.own_modules.get(k) {
            report.fail(format!(
                "module row {k}: {:?} is not line {k} of modules.txt ({:?})",
                name.map(ToString::to_string),
                layer.own_modules.get(k).map(ToString::to_string)
            ));
        }
        let want = layer.base_modules + k as u64;
        if u64::from(row.idx) != want {
            report.fail(format!(
                "module row {k}: environment index {}, expected base modules + {k} = {want}",
                row.idx
            ));
        }
    }
}

/// The parts of a declaration record whose constants `dangling` lists: per
/// introduced constant, its type, its value, its recursor rules.
fn decl_parts(d: &DeclRec) -> Vec<(u32, DanglingPart, u32)> {
    let mut out = Vec::new();
    match d {
        DeclRec::Axiom { common, .. } | DeclRec::Quot { common, .. } => {
            out.push((common.name, DanglingPart::Type, common.ty));
        }
        DeclRec::Defn(x) => {
            out.push((x.common.name, DanglingPart::Type, x.common.ty));
            out.push((x.common.name, DanglingPart::Value, x.value));
        }
        DeclRec::Thm(x) => {
            out.push((x.common.name, DanglingPart::Type, x.common.ty));
            out.push((x.common.name, DanglingPart::Value, x.value));
        }
        DeclRec::Opaque(x) => {
            out.push((x.common.name, DanglingPart::Type, x.common.ty));
            out.push((x.common.name, DanglingPart::Value, x.value));
        }
        DeclRec::Inductive(b) => {
            for t in &b.types {
                out.push((t.common.name, DanglingPart::Type, t.common.ty));
            }
            for c in &b.ctors {
                out.push((c.common.name, DanglingPart::Type, c.common.ty));
            }
            for r in &b.recs {
                out.push((r.common.name, DanglingPart::Type, r.common.ty));
                for rule in &r.rules {
                    out.push((r.common.name, DanglingPart::Rule, rule.rhs));
                }
            }
        }
    }
    out
}

/// The visibility table's references (private-space indices) checked against
/// the private store: every row's module and name in range, and its
/// `(module, pos)` one of the private `constant` rows with the same name.
#[must_use]
pub fn check_visibility(
    private_store: &RecordStore,
    private_tables: &TableSet,
    exported_tables: &TableSet,
) -> Vec<String> {
    let mut rows: HashMap<(u32, u32), u32> = HashMap::new();
    for r in &private_tables.constant {
        rows.insert((r.module.0, r.pos), r.name.0);
    }
    let mut out = Vec::new();
    for (i, v) in exported_tables.visibility.iter().enumerate() {
        if private_store.kernel_name(v.name.0).is_none()
            || private_store.kernel_name(v.module.0).is_none()
        {
            out.push(format!("visibility row {i}: index out of range"));
            continue;
        }
        match rows.get(&(v.module.0, v.pos)) {
            Some(&n) if n == v.name.0 => {}
            _ => out.push(format!(
                "visibility row {i}: no private constant row ({}, {})",
                v.module.0, v.pos
            )),
        }
    }
    out
}

/// The private facts the exported level's check needs.
#[must_use]
pub fn private_facts(private_store: &RecordStore, private_tables: &TableSet) -> PrivateFacts {
    let mut excluded = HashSet::new();
    for r in &private_tables.constant {
        if r.excluded.is_some() {
            if let Some(n) = private_store.kernel_name(r.name.0) {
                excluded.insert(n.clone());
            }
        }
    }
    PrivateFacts {
        exported_constants: declared_constants(private_store),
        excluded,
        constant_rows: private_tables.constant.len(),
    }
}

/// The pool space and the tables of one level of a dump.
#[derive(Debug, Clone, Copy)]
pub struct LevelInput<'a> {
    /// The level's pool space (export and extra file).
    pub store: &'a RecordStore,
    /// The level's tables.
    pub tables: &'a TableSet,
}

/// The cross-checks of the three levels.
#[derive(Debug, Clone, Default)]
pub struct LevelReports {
    /// The private level.
    pub private: CrossCheckReport,
    /// The exported level.
    pub exported: CrossCheckReport,
    /// The server level.
    pub server: CrossCheckReport,
}

impl LevelReports {
    /// `true` when all three passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.private.passed() && self.exported.passed() && self.server.passed()
    }

    /// The three reports, rendered.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "{}{}{}",
            self.private.render(),
            self.exported.render(),
            self.server.render()
        )
    }
}

/// Cross-check the three levels of a dump from their stores and tables (the
/// build's step 3, and the `crosscheck` driver).
///
/// # Errors
/// An unreadable manifest or `COUNTS` log.
pub fn cross_check_levels(
    dump: &crate::dump::DumpDir,
    private: LevelInput<'_>,
    exported: LevelInput<'_>,
    server: LevelInput<'_>,
) -> crate::error::LibraryResult<LevelReports> {
    cross_check_levels_layered(dump, private, exported, server, None)
}

/// [`cross_check_levels`] of a layered dump (`layer`: its bases).
///
/// # Errors
/// An unreadable manifest or `COUNTS` log.
pub fn cross_check_levels_layered(
    dump: &crate::dump::DumpDir,
    private: LevelInput<'_>,
    exported: LevelInput<'_>,
    server: LevelInput<'_>,
    layer: Option<&Layer<'_>>,
) -> crate::error::LibraryResult<LevelReports> {
    let manifest = dump.manifest()?;
    let counts = |level| -> crate::error::LibraryResult<Option<DumpCounts>> {
        let c = dump.counts(level)?;
        if let Some(c) = &c {
            if c.root != dump.root_module() {
                return Err(crate::error::LibraryError::Invalid(format!(
                    "the {} run's COUNTS root {:?} is not the dump's root module {:?}",
                    level.label(),
                    c.root,
                    dump.root_module()
                )));
            }
        }
        Ok(c)
    };
    let counts_p = counts(DumpLevel::Private)?;
    let counts_e = counts(DumpLevel::Exported)?;
    let counts_s = counts(DumpLevel::Server)?;
    let mut rp = cross_check_layered(
        DumpLevel::Private,
        private.store,
        private.tables,
        &manifest,
        counts_p.as_ref(),
        None,
        &LevelFiles::of(dump, DumpLevel::Private),
        layer,
    );
    let facts = private_facts(private.store, private.tables);
    let mut re = cross_check_layered(
        DumpLevel::Exported,
        exported.store,
        exported.tables,
        &manifest,
        counts_e.as_ref(),
        Some(&facts),
        &LevelFiles::of(dump, DumpLevel::Exported),
        layer,
    );
    for f in check_visibility(private.store, private.tables, exported.tables) {
        re.fail(f);
    }
    let mut rs = cross_check_layered(
        DumpLevel::Server,
        server.store,
        server.tables,
        &manifest,
        counts_s.as_ref(),
        Some(&facts),
        &LevelFiles::of(dump, DumpLevel::Server),
        layer,
    );
    reserialize_level(dump, DumpLevel::Private, private.tables, &mut rp)?;
    reserialize_level(dump, DumpLevel::Exported, exported.tables, &mut re)?;
    reserialize_level(dump, DumpLevel::Server, server.tables, &mut rs)?;
    Ok(LevelReports {
        private: rp,
        exported: re,
        server: rs,
    })
}

/// Gatekeeper GK-4: every record a level's tables hold, serialized again,
/// equals the JSON value of its line in the dump's table file; the counts per
/// table go into the report, and every differing table is a failure that
/// shows the first differing line.
///
/// # Errors
/// A table file that cannot be read, or a line that is not JSON.
pub fn reserialize_level(
    dump: &crate::dump::DumpDir,
    level: DumpLevel,
    tables: &TableSet,
    report: &mut CrossCheckReport,
) -> crate::error::LibraryResult<()> {
    let dir = dump.tables_path(level);
    for &id in TableId::ALL {
        if id.exported_only() && level != DumpLevel::Exported {
            continue;
        }
        let path = dir.join(id.file_name());
        let file = std::fs::File::open(&path)
            .map_err(|e| crate::error::LibraryError::io(&path.display().to_string(), &e))?;
        let c = tables.reserialize_check(id, std::io::BufReader::new(file))?;
        report
            .reserialized
            .insert(id.stem().to_string(), (c.lines, c.mismatches));
        if c.mismatches != 0 {
            report.fail(format!(
                "{}: {} of {} records differ from their lines when serialized again; first: {}",
                id.stem(),
                c.mismatches,
                c.lines,
                c.first.unwrap_or_default()
            ));
        }
    }
    Ok(())
}
