//! The tables of a library dump (`RECORDS.md`, section 4): record types, the
//! set of all tables of one level, and their reader.

pub mod common;
pub mod extra;
pub mod refs;
pub mod types;

use std::io::BufRead;
use std::path::Path;

use oxicode::{Decode, Encode};

use crate::error::{LibraryError, LibraryResult};
use extra::*;
use refs::{RefVisitor, Refs};
use types::*;

/// A record of a table: its module field (`None` for the tables that are not
/// module entries: `builtin_simproc`, `builtin_simproc_decl`, `option`,
/// `dangling`).
pub trait TableRecord: Refs + Clone {
    /// The module name index, if the record belongs to a module.
    fn module(&self) -> Option<u32>;
}

macro_rules! module_field {
    ($($t:ty),* $(,)?) => {
        $(impl TableRecord for $t {
            fn module(&self) -> Option<u32> {
                Some(self.module.0)
            }
        })*
    };
}
macro_rules! no_module_field {
    ($($t:ty),* $(,)?) => {
        $(impl TableRecord for $t {
            fn module(&self) -> Option<u32> {
                self.module.map(|m| m.0)
            }
        })*
    };
}

module_field!(
    ModuleRec,
    ConstantRec,
    NameEntryRec,
    NamespaceRec,
    AliasRec,
    OriginalConstKindRec,
    ReducibilityRec,
    ClassRec,
    InstanceRec,
    DefaultInstanceRec,
    StructureRec,
    ProjectionFnRec,
    AuxParentProjRec,
    SparseCasesOnInfoRec,
    NoConfusionRec,
    MatcherRec,
    StructuralEqnInfoRec,
    WfEqnInfoRec,
    PartialFixpointEqnInfoRec,
    StructuralRecArgPosRec,
    EqnOptionsRec,
    CongrRec,
    SimprocDeclRec,
    ExtRec,
    KeyedNameRec,
    CoeRec,
    CustomEliminatorRec,
    DeprecatedRec,
    UnificationHintRec,
    RecursorAttrRec,
    KeyedDeclRec,
    DeclRangeRec,
    DocStringRec,
    InheritDocRec,
    ModuleDocRec,
    SimpRec,
    SimprocRec,
    VisibilityRec,
    ConstantCopyRec,
    SuggestToExistingRec,
    SuggestToIncorrectRec,
    DeprecatedArgRec,
    DeprecatedSyntaxRec,
    DeprecatedSyntaxReplacementRec,
    DeprecatedModuleRec,
    ExportedAxiomsRec,
    AttributeRec,
    VersoDocStringRec,
    RecommendedSpellingRec,
    RecommendedSpellingByNameRec,
    TacticPairRec,
    TacticDocExtRec,
    TacticNameRec,
    ExternRec,
    ImplementedByRec,
    CongrKindsRec,
    FunIndInfoRec,
    MethodSpecsRec,
);
no_module_field!(
    BuiltinSimprocDeclRec,
    BuiltinSimprocRec,
    OptionRec,
    DanglingRec
);

/// Defines [`TableId`] and [`TableSet`] from one list: field (= file stem),
/// variant, record type.
macro_rules! tables {
    ($( $field:ident : $variant:ident : $ty:ty ),* $(,)?) => {
        /// The identity of a table.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum TableId {
            $(
                #[doc = concat!("`", stringify!($field), ".jsonl`")]
                $variant,
            )*
        }

        impl TableId {
            /// Every table, in the order of this list.
            pub const ALL: &'static [TableId] = &[$(TableId::$variant),*];

            /// The file stem (`<stem>.jsonl`).
            #[must_use]
            pub fn stem(self) -> &'static str {
                match self {
                    $(TableId::$variant => stringify!($field),)*
                }
            }

            /// The table of a file stem.
            #[must_use]
            pub fn from_stem(stem: &str) -> Option<TableId> {
                match stem {
                    $(stringify!($field) => Some(TableId::$variant),)*
                    _ => None,
                }
            }
        }

        /// The records of every table of one level (or of one module of it).
        #[derive(Debug, Clone, Default, PartialEq, Encode, Decode)]
        pub struct TableSet {
            $(
                #[doc = concat!("`", stringify!($field), "` records, in file order.")]
                pub $field: Vec<$ty>,
            )*
        }

        impl TableSet {
            /// The number of records of a table.
            #[must_use]
            pub fn len_of(&self, id: TableId) -> usize {
                match id {
                    $(TableId::$variant => self.$field.len(),)*
                }
            }

            /// The total number of records.
            #[must_use]
            pub fn total(&self) -> usize {
                0 $(+ self.$field.len())*
            }

            /// Read one table's file into this set (the table must be empty).
            ///
            /// # Errors
            /// An I/O error, or a line that is not a record of the table.
            pub fn read_table<R: BufRead>(&mut self, id: TableId, reader: R) -> LibraryResult<()> {
                match id {
                    $(TableId::$variant => read_lines(id, reader, &mut self.$field),)*
                }
            }

            /// Re-serialize every record of a table and compare it, as a JSON
            /// value, with the corresponding line of the table's file
            /// (gatekeeper GK-4: a reader that drops or changes a field while
            /// the counts stay equal is caught here).
            ///
            /// # Errors
            /// An I/O error, or a line that is not JSON.
            pub fn reserialize_check<R: BufRead>(&self, id: TableId, reader: R) -> LibraryResult<ReserializeCount> {
                match id {
                    $(TableId::$variant => reserialize_lines(id, reader, &self.$field),)*
                }
            }

            /// Compare every table with `other`'s, record by record and in
            /// order: per table, (records compared, records differing, the
            /// index of the first difference). A record only one side has is
            /// a difference.
            #[must_use]
            pub fn diff_by_table(&self, other: &TableSet) -> Vec<(TableId, u64, u64, Option<usize>)> {
                let mut out = Vec::new();
                $(
                    {
                        let (a, b) = (&self.$field, &other.$field);
                        let n = a.len().max(b.len());
                        let mut differ = 0u64;
                        let mut first = None;
                        for i in 0..n {
                            if a.get(i) != b.get(i) {
                                differ += 1;
                                first.get_or_insert(i);
                            }
                        }
                        out.push((TableId::$variant, n as u64, differ, first));
                    }
                )*
                out
            }

            /// Replace table `id` of this set by `other`'s.
            pub fn copy_table_from(&mut self, other: &TableSet, id: TableId) {
                match id {
                    $(TableId::$variant => self.$field = other.$field.clone(),)*
                }
            }

            /// Empty table `id`.
            pub fn clear_table(&mut self, id: TableId) {
                match id {
                    $(TableId::$variant => self.$field.clear(),)*
                }
            }

            /// Keep the records for which `keep(table, index in the table)`
            /// is true.
            pub fn retain_records(&mut self, keep: &mut dyn FnMut(TableId, usize) -> bool) {
                $(
                    {
                        let mut i = 0usize;
                        self.$field.retain(|_| {
                            let k = keep(TableId::$variant, i);
                            i += 1;
                            k
                        });
                    }
                )*
            }

            /// Write one table as JSON lines (the dump's record shape).
            ///
            /// # Errors
            /// An I/O or serialization error.
            pub fn write_table(&self, id: TableId, out: &mut dyn std::io::Write) -> LibraryResult<()> {
                match id {
                    $(TableId::$variant => write_lines(id, &self.$field, out),)*
                }
            }

            /// Visit every reference of every record, with its table.
            pub fn visit_refs(&mut self, v: &mut dyn TableVisitor) {
                $(
                    for r in &mut self.$field {
                        v.record(TableId::$variant, r.module());
                        let mut adapter = Adapter { inner: v, table: TableId::$variant };
                        r.visit_refs(&mut adapter);
                    }
                )*
            }

            /// Split into one set per module (by the record's `module` field)
            /// and one set of the records without a module. `module_of` maps
            /// a module name index to a slot; records of a module it does not
            /// know are an error.
            ///
            /// # Errors
            /// A record whose module `module_of` does not map.
            pub fn split_by_module(
                self,
                slots: usize,
                module_of: &dyn Fn(u32) -> Option<usize>,
            ) -> LibraryResult<(Vec<TableSet>, TableSet)> {
                let mut out: Vec<TableSet> = (0..slots).map(|_| TableSet::default()).collect();
                let mut global = TableSet::default();
                $(
                    for r in self.$field {
                        match r.module() {
                            None => global.$field.push(r),
                            Some(m) => {
                                let slot = module_of(m).ok_or_else(|| LibraryError::Invalid(format!(
                                    "table {}: a record of an unknown module (name index {m})",
                                    stringify!($field)
                                )))?;
                                out[slot].$field.push(r);
                            }
                        }
                    }
                )*
                Ok((out, global))
            }
        }
    };
}

tables! {
    module: Module: ModuleRec,
    constant: Constant: ConstantRec,
    builtin_simproc_decl: BuiltinSimprocDecl: BuiltinSimprocDeclRec,
    builtin_simproc: BuiltinSimproc: BuiltinSimprocRec,
    option: OptionDecl: OptionRec,
    dangling: Dangling: DanglingRec,
    protected: Protected: NameEntryRec,
    namespace: Namespace: NamespaceRec,
    alias: Alias: AliasRec,
    original_const_kind: OriginalConstKind: OriginalConstKindRec,
    reducibility: Reducibility: ReducibilityRec,
    class: Class: ClassRec,
    instance: Instance: InstanceRec,
    default_instance: DefaultInstance: DefaultInstanceRec,
    structure: Structure: StructureRec,
    projection_fn: ProjectionFn: ProjectionFnRec,
    aux_parent_proj: AuxParentProj: AuxParentProjRec,
    aux_recursor: AuxRecursor: NameEntryRec,
    sparse_cases_on: SparseCasesOn: NameEntryRec,
    sparse_cases_on_info: SparseCasesOnInfo: SparseCasesOnInfoRec,
    no_confusion: NoConfusion: NoConfusionRec,
    rec_ext: RecExt: NameEntryRec,
    matcher_like: MatcherLike: NameEntryRec,
    matcher: Matcher: MatcherRec,
    structural_eqn_info: StructuralEqnInfo: StructuralEqnInfoRec,
    wf_eqn_info: WfEqnInfo: WfEqnInfoRec,
    partial_fixpoint_eqn_info: PartialFixpointEqnInfo: PartialFixpointEqnInfoRec,
    structural_rec_arg_pos: StructuralRecArgPos: StructuralRecArgPosRec,
    eqn_options: EqnOptions: EqnOptionsRec,
    congr: Congr: CongrRec,
    simproc_decl: SimprocDecl: SimprocDeclRec,
    ext: Ext: ExtRec,
    refl: Refl: KeyedNameRec,
    symm: Symm: KeyedNameRec,
    defeq: Defeq: NameEntryRec,
    backward_defeq: BackwardDefeq: NameEntryRec,
    elab_as_elim: ElabAsElim: NameEntryRec,
    elab_without_expected_type: ElabWithoutExpectedType: NameEntryRec,
    match_pattern: MatchPattern: NameEntryRec,
    coe_decl: CoeDecl: NameEntryRec,
    coe: Coe: CoeRec,
    custom_eliminator: CustomEliminator: CustomEliminatorRec,
    deprecated: Deprecated: DeprecatedRec,
    unification_hint: UnificationHint: UnificationHintRec,
    recursor: Recursor: RecursorAttrRec,
    macro_attr: Macro: KeyedDeclRec,
    app_unexpander: AppUnexpander: KeyedDeclRec,
    delab: Delab: KeyedDeclRec,
    decl_range: DeclRange: DeclRangeRec,
    doc_string: DocString: DocStringRec,
    inherit_doc: InheritDoc: InheritDocRec,
    module_doc: ModuleDoc: ModuleDocRec,
    simp: Simp: SimpRec,
    simproc: Simproc: SimprocRec,
    visibility: Visibility: VisibilityRec,
    // gatekeeper GK-6 (2) and GK-8
    constant_copy: ConstantCopy: ConstantCopyRec,
    pp_using_anonymous_constructor: PpUsingAnonymousConstructor: NameEntryRec,
    pp_nodot: PpNodot: NameEntryRec,
    meta: Meta: NameEntryRec,
    identifier_suggest_incorrect_to_existing: IdentifierSuggestIncorrectToExisting: SuggestToExistingRec,
    identifier_suggest_existing_to_incorrect: IdentifierSuggestExistingToIncorrect: SuggestToIncorrectRec,
    deprecated_arg: DeprecatedArg: DeprecatedArgRec,
    deprecated_syntax: DeprecatedSyntax: DeprecatedSyntaxRec,
    deprecated_syntax_replacement: DeprecatedSyntaxReplacement: DeprecatedSyntaxReplacementRec,
    deprecated_module: DeprecatedModule: DeprecatedModuleRec,
    exported_axioms: ExportedAxioms: ExportedAxiomsRec,
    attribute: Attribute: AttributeRec,
    completion_black_list: CompletionBlackList: NameEntryRec,
    verso_doc_string: VersoDocString: VersoDocStringRec,
    recommended_spelling_by_name: RecommendedSpellingByName: RecommendedSpellingByNameRec,
    recommended_spelling: RecommendedSpelling: RecommendedSpellingRec,
    tactic_alternative: TacticAlternative: TacticPairRec,
    tactic_tag: TacticTag: TacticPairRec,
    tactic_doc_ext: TacticDocExt: TacticDocExtRec,
    tactic_name: TacticName: TacticNameRec,
    noncomputable: Noncomputable: NameEntryRec,
    extern_attr: Extern: ExternRec,
    implemented_by: ImplementedBy: ImplementedByRec,
    // GK-8, round 2
    congr_kinds: CongrKinds: CongrKindsRec,
    fun_ind_info: FunIndInfo: FunIndInfoRec,
    monotone: Monotone: KeyedNameRec,
    method_specs: MethodSpecs: MethodSpecsRec,
}

impl TableId {
    /// The file name of the table (`macro.jsonl` for [`TableId::Macro`],
    /// `extern.jsonl` for [`TableId::Extern`]: the stems are Rust keywords).
    #[must_use]
    pub fn file_name(self) -> String {
        match self {
            TableId::Macro => "macro.jsonl".to_string(),
            TableId::Extern => "extern.jsonl".to_string(),
            other => format!("{}.jsonl", other.stem()),
        }
    }

    /// The table of a file name.
    #[must_use]
    pub fn from_file_name(file: &str) -> Option<TableId> {
        let stem = file.strip_suffix(".jsonl")?;
        if stem == "macro" {
            return Some(TableId::Macro);
        }
        if stem == "extern" {
            return Some(TableId::Extern);
        }
        if stem == "macro_attr" || stem == "extern_attr" {
            return None;
        }
        TableId::from_stem(stem)
    }

    /// Whether the table is written by the exported run only.
    #[must_use]
    pub fn exported_only(self) -> bool {
        matches!(self, TableId::Visibility)
    }
}

/// A visitor of the references of a [`TableSet`].
pub trait TableVisitor {
    /// The next record (of `table`, in `module`) begins.
    fn record(&mut self, table: TableId, module: Option<u32>);
    /// A name reference of the current record.
    fn name(&mut self, table: TableId, idx: &mut u32, role: refs::NameRole);
    /// An expression reference of the current record.
    fn expr(&mut self, table: TableId, idx: &mut u32);
}

struct Adapter<'v> {
    inner: &'v mut dyn TableVisitor,
    table: TableId,
}

impl RefVisitor for Adapter<'_> {
    fn name(&mut self, idx: &mut u32, role: refs::NameRole) {
        self.inner.name(self.table, idx, role);
    }
    fn expr(&mut self, idx: &mut u32) {
        self.inner.expr(self.table, idx);
    }
}

/// The outcome of [`TableSet::reserialize_check`] for one table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReserializeCount {
    /// Lines of the file.
    pub lines: u64,
    /// Records held.
    pub records: u64,
    /// Lines whose record, serialized again, is not the line's JSON value
    /// (a missing record counts as a mismatch).
    pub mismatches: u64,
    /// The first mismatch: line number, the line, and what the record gives.
    pub first: Option<String>,
}

/// Compare every record of `records` serialized again with the JSON value of
/// the corresponding line of `reader`.
///
/// # Errors
/// An I/O error, a line that is not JSON, or a record that does not
/// serialize.
pub fn reserialize_lines<R: BufRead, T: serde::Serialize>(
    id: TableId,
    reader: R,
    records: &[T],
) -> LibraryResult<ReserializeCount> {
    let mut c = ReserializeCount {
        records: records.len() as u64,
        ..ReserializeCount::default()
    };
    for (i, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| LibraryError::io(&id.file_name(), &e))?;
        c.lines += 1;
        let source: serde_json::Value = serde_json::from_str(&line).map_err(|e| {
            LibraryError::Invalid(format!("{} line {}: {e}", id.file_name(), i + 1))
        })?;
        let back = match records.get(i) {
            Some(r) => Some(serde_json::to_value(r).map_err(|e| {
                LibraryError::Invalid(format!("{} record {}: {e}", id.file_name(), i + 1))
            })?),
            None => None,
        };
        if back.as_ref() != Some(&source) {
            c.mismatches += 1;
            if c.first.is_none() {
                let shown = back.map_or_else(|| "no record".to_string(), |v| v.to_string());
                c.first = Some(format!(
                    "{} line {}: {} read back as {}",
                    id.file_name(),
                    i + 1,
                    line,
                    shown
                ));
            }
        }
    }
    if c.records > c.lines {
        c.mismatches += c.records - c.lines;
    }
    Ok(c)
}

fn read_lines<R: BufRead, T: serde::de::DeserializeOwned>(
    id: TableId,
    reader: R,
    out: &mut Vec<T>,
) -> LibraryResult<()> {
    if !out.is_empty() {
        return Err(LibraryError::Invalid(format!(
            "table {} read twice",
            id.stem()
        )));
    }
    for (i, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| LibraryError::io(&id.file_name(), &e))?;
        if line.is_empty() {
            return Err(LibraryError::Invalid(format!(
                "{} line {}: empty line",
                id.file_name(),
                i + 1
            )));
        }
        let rec: T = serde_json::from_str(&line).map_err(|e| {
            LibraryError::Invalid(format!("{} line {}: {e}", id.file_name(), i + 1))
        })?;
        out.push(rec);
    }
    Ok(())
}

fn write_lines<T: serde::Serialize>(
    id: TableId,
    records: &[T],
    out: &mut dyn std::io::Write,
) -> LibraryResult<()> {
    for r in records {
        let line = serde_json::to_string(r)
            .map_err(|e| LibraryError::Invalid(format!("{}: {e}", id.file_name())))?;
        out.write_all(line.as_bytes())
            .and_then(|()| out.write_all(b"\n"))
            .map_err(|e| LibraryError::io(&id.file_name(), &e))?;
    }
    Ok(())
}

/// Write every table of a set into a `tables.<level>/` directory, one file
/// per table (the exported-only `visibility` table when `exported`).
///
/// # Errors
/// An I/O or serialization error.
pub fn write_table_dir(set: &TableSet, dir: &Path, exported: bool) -> LibraryResult<()> {
    std::fs::create_dir_all(dir).map_err(|e| LibraryError::io(&dir.display().to_string(), &e))?;
    for &id in TableId::ALL {
        if id.exported_only() && !exported {
            continue;
        }
        let path = dir.join(id.file_name());
        let mut buf: Vec<u8> = Vec::new();
        set.write_table(id, &mut buf)?;
        std::fs::write(&path, &buf)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
    }
    Ok(())
}

/// Read every table file of a `tables.<level>/` directory. A table without a
/// file is an error, except the exported-only `visibility` table when
/// `exported` is false.
///
/// # Errors
/// A missing or unreadable file, or a line that is not a record.
pub fn read_table_dir(dir: &Path, exported: bool) -> LibraryResult<TableSet> {
    let mut set = TableSet::default();
    for &id in TableId::ALL {
        if id.exported_only() && !exported {
            continue;
        }
        let path = dir.join(id.file_name());
        let file = std::fs::File::open(&path)
            .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
        set.read_table(id, std::io::BufReader::new(file))?;
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::{reserialize_lines, TableId};
    use serde::{Deserialize, Serialize};

    /// A record read faithfully.
    #[derive(Serialize, Deserialize)]
    struct Faithful {
        priority: u64,
        name: u32,
    }

    /// The planted fault of gatekeeper GK-4 (the `priority_reader` mutation
    /// of the verifier): the priority is read as 0, so the record count and
    /// every reference stay the same.
    #[derive(Serialize, Deserialize)]
    struct PriorityReadAsZero {
        #[serde(deserialize_with = "zero")]
        priority: u64,
        name: u32,
    }

    fn zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        let _read: u64 = Deserialize::deserialize(d)?;
        Ok(0)
    }

    const LINES: &str = "{\"priority\":1000,\"name\":3}\n{\"priority\":0,\"name\":4}\n{\"priority\":100,\"name\":5}\n";

    fn parse<T: for<'de> Deserialize<'de>>() -> Vec<T> {
        LINES
            .lines()
            .map(|l| serde_json::from_str(l).expect("a record"))
            .collect()
    }

    #[test]
    fn a_faithful_reader_reserializes_every_line() {
        let recs: Vec<Faithful> = parse();
        let c = reserialize_lines(TableId::Instance, LINES.as_bytes(), &recs).expect("checked");
        assert_eq!((c.lines, c.records, c.mismatches), (3, 3, 0));
    }

    #[test]
    fn a_reader_that_zeroes_the_priority_is_caught_with_equal_counts() {
        let recs: Vec<PriorityReadAsZero> = parse();
        let c = reserialize_lines(TableId::Instance, LINES.as_bytes(), &recs).expect("checked");
        assert_eq!((c.lines, c.records, c.mismatches), (3, 3, 2));
        let first = c.first.expect("a first mismatch");
        assert!(
            first.contains("line 1") && first.contains("\"priority\":0"),
            "{first}"
        );
    }

    #[test]
    fn a_dropped_record_is_a_mismatch() {
        let recs: Vec<Faithful> = parse();
        let c =
            reserialize_lines(TableId::Instance, LINES.as_bytes(), &recs[..2]).expect("checked");
        assert_eq!(c.mismatches, 1);
    }
}
