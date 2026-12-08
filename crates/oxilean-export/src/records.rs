//! The record model: what an export file says, kept as the file says it.
//!
//! The reader interns every record of a lean4export NDJSON file into four
//! dense pools — names, levels, expressions, declarations — whose entries
//! refer to each other by pool index, exactly as the file does. Nothing is
//! dropped: an `mdata` node keeps its key/value payload, a `letE` keeps its
//! `nondep` flag, and every declaration field the format has is a field here.
//! (The conversion to the kernel's `Expr` is where `mdata` and `nondep` are
//! erased today; that is one function, `materialize::kernel_shape`, and wave
//! E1 of the elaborator-core port removes the erasure.)
//!
//! A [`RecordStore`] is plain index-based data with no sharing semantics of its
//! own: the export's sharing *is* its index structure. It is what the writer
//! ([`crate::writer`]) re-emits and what [`crate::records_compare`] compares,
//! and it is the format-independent payload a library cache can serialize.
//!
//! ## Pools and their invariants
//!
//! * `names[0]` is the anonymous name and `levels[0]` is `Level.zero`; neither
//!   appears as a record in a file. Expressions start at index 0.
//! * Every reference points at a strictly smaller index of its pool (or at
//!   an existing entry of another pool): the export is written children
//!   first. [`RecordStore::from_parts`] re-checks this for a store that was
//!   not produced by the reader.
//! * Declaration records refer to names and expressions only; an inductive
//!   record bundles a whole mutual group (types, constructors, recursors).
//!
//! The format's `def`/`thm`/`opaque` payload may be a single object (format
//! 3.1.0) or an array of member objects (3.0.0 mutual groups); each member is
//! one [`DeclRec`] here, and the writer always writes the 3.1.0 shape.

use oxilean_kernel::{BigNat, BinderInfo, DefinitionSafety, Name, QuotKind, ReducibilityHint};

use crate::model::Meta;

/// An index into [`RecordStore::names`].
pub type NameIdx = u32;
/// An index into [`RecordStore::levels`].
pub type LevelIdx = u32;
/// An index into [`RecordStore::exprs`].
pub type ExprIdx = u32;

/// A name record (`Name.str` / `Name.num`; index 0 is the anonymous name).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NameRec {
    /// The anonymous name (only at index 0).
    Anonymous,
    /// `pre.s`.
    Str {
        /// The prefix.
        pre: NameIdx,
        /// The string component.
        s: Box<str>,
    },
    /// `pre.i`.
    Num {
        /// The prefix.
        pre: NameIdx,
        /// The numeric component.
        i: u64,
    },
}

/// A universe level record (index 0 is `Level.zero`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LevelRec {
    /// `Level.zero` (only at index 0).
    Zero,
    /// `Level.succ l`.
    Succ(LevelIdx),
    /// `Level.max a b`.
    Max(LevelIdx, LevelIdx),
    /// `Level.imax a b`.
    IMax(LevelIdx, LevelIdx),
    /// `Level.param n`.
    Param(NameIdx),
}

/// One entry of an `mdata` payload, as the file writes it.
///
/// LeanExport writes a `KVMap` as a JSON object from `Name.toString` of each
/// key to `reprStr` of its `DataValue` (`LeanExport/Basic.lean`,
/// `Lean.KVMap.toJson`), and `Json.compress` writes the object's keys in
/// sorted order, so the map's own entry order is not in the file. The entries
/// here are in the file's (sorted) order, the text of each kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MDataEntry {
    /// The key (`Name.toString`).
    pub key: Box<str>,
    /// The value (`reprStr` of the `DataValue`, e.g. `Lean.DataValue.ofBool true`).
    pub value: Box<str>,
}

/// The payload of a `lam` / `forallE` record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BinderRec {
    /// The binder name.
    pub name: NameIdx,
    /// The binder type.
    pub ty: ExprIdx,
    /// The body.
    pub body: ExprIdx,
    /// The binder info.
    pub info: BinderInfo,
}

/// An expression record.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExprRec {
    /// `Expr.bvar i`.
    BVar(u32),
    /// `Expr.sort l`.
    Sort(LevelIdx),
    /// `Expr.const name us`.
    Const {
        /// The constant's name.
        name: NameIdx,
        /// The universe arguments.
        us: Box<[LevelIdx]>,
    },
    /// `Expr.app fun arg`.
    App {
        /// The function.
        fun: ExprIdx,
        /// The argument.
        arg: ExprIdx,
    },
    /// `Expr.lam`.
    Lam(BinderRec),
    /// `Expr.forallE`.
    ForallE(BinderRec),
    /// `Expr.letE`, with Lean's `nondep` flag kept.
    LetE {
        /// The bound name.
        name: NameIdx,
        /// The type.
        ty: ExprIdx,
        /// The value.
        value: ExprIdx,
        /// The body.
        body: ExprIdx,
        /// Lean's `nondep` flag (a `have`).
        nondep: bool,
    },
    /// `Expr.lit (.natVal n)`.
    NatLit(Box<BigNat>),
    /// `Expr.lit (.strVal s)`.
    StrLit(Box<str>),
    /// `Expr.mdata data expr`, with the payload kept.
    MData {
        /// The payload entries, in the file's order.
        data: Box<[MDataEntry]>,
        /// The annotated expression.
        expr: ExprIdx,
    },
    /// `Expr.proj typeName idx struct`.
    Proj {
        /// The structure type's name.
        type_name: NameIdx,
        /// The field index.
        idx: u32,
        /// The projected expression.
        structure: ExprIdx,
    },
}

impl ExprRec {
    /// The expression children, in the order LeanExport visits them
    /// (`LeanExport/Basic.lean`, `dumpExprAux`).
    pub fn children(&self) -> impl Iterator<Item = ExprIdx> {
        let (a, b, c) = match self {
            ExprRec::BVar(_)
            | ExprRec::Sort(_)
            | ExprRec::Const { .. }
            | ExprRec::NatLit(_)
            | ExprRec::StrLit(_) => (None, None, None),
            ExprRec::App { fun, arg } => (Some(*fun), Some(*arg), None),
            ExprRec::Lam(b) | ExprRec::ForallE(b) => (Some(b.ty), Some(b.body), None),
            ExprRec::LetE {
                ty, value, body, ..
            } => (Some(*ty), Some(*value), Some(*body)),
            ExprRec::MData { expr, .. } => (Some(*expr), None, None),
            ExprRec::Proj { structure, .. } => (Some(*structure), None, None),
        };
        a.into_iter().chain(b).chain(c)
    }
}

/// The `name` / `levelParams` / `type` fields every declaration has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstRec {
    /// The constant's name.
    pub name: NameIdx,
    /// The universe parameter names.
    pub level_params: Box<[NameIdx]>,
    /// The type.
    pub ty: ExprIdx,
}

/// A `def` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefnRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// The value.
    pub value: ExprIdx,
    /// The reducibility hints.
    pub hints: ReducibilityHint,
    /// The safety.
    pub safety: DefinitionSafety,
    /// The mutual group.
    pub all: Box<[NameIdx]>,
}

/// A `thm` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThmRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// The proof.
    pub value: ExprIdx,
    /// The mutual group.
    pub all: Box<[NameIdx]>,
}

/// An `opaque` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpaqueRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// The value.
    pub value: ExprIdx,
    /// The mutual group.
    pub all: Box<[NameIdx]>,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// One inductive type of an inductive record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InductTypeRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// `numParams`.
    pub num_params: u32,
    /// `numIndices`.
    pub num_indices: u32,
    /// `all`.
    pub all: Box<[NameIdx]>,
    /// `ctors`.
    pub ctors: Box<[NameIdx]>,
    /// `numNested`.
    pub num_nested: u32,
    /// `isRec`.
    pub is_rec: bool,
    /// `isReflexive`.
    pub is_reflexive: bool,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// One constructor of an inductive record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtorRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// The inductive type.
    pub induct: NameIdx,
    /// `cidx`.
    pub cidx: u32,
    /// `numParams`.
    pub num_params: u32,
    /// `numFields`.
    pub num_fields: u32,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// One recursor rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRec {
    /// The constructor.
    pub ctor: NameIdx,
    /// `nfields`.
    pub nfields: u32,
    /// The right-hand side.
    pub rhs: ExprIdx,
}

/// One recursor of an inductive record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecursorRec {
    /// Name, universe parameters, type.
    pub common: ConstRec,
    /// `all`.
    pub all: Box<[NameIdx]>,
    /// `numParams`.
    pub num_params: u32,
    /// `numIndices`.
    pub num_indices: u32,
    /// `numMotives`.
    pub num_motives: u32,
    /// `numMinors`.
    pub num_minors: u32,
    /// The rules.
    pub rules: Vec<RuleRec>,
    /// `k`.
    pub k: bool,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// An inductive record: a mutual group with its constructors and recursors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InductiveRec {
    /// The types.
    pub types: Vec<InductTypeRec>,
    /// The constructors of all types.
    pub ctors: Vec<CtorRec>,
    /// The recursors (exporter-derived; the replay re-derives and compares).
    pub recs: Vec<RecursorRec>,
}

/// A declaration record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclRec {
    /// `axiom`.
    Axiom {
        /// Name, universe parameters, type.
        common: ConstRec,
        /// `isUnsafe`.
        is_unsafe: bool,
    },
    /// A `def` member.
    Defn(DefnRec),
    /// A `thm` member.
    Thm(ThmRec),
    /// An `opaque` member.
    Opaque(OpaqueRec),
    /// A `quot` record.
    Quot {
        /// Name, universe parameters, type.
        common: ConstRec,
        /// The quotient primitive's kind.
        kind: QuotKind,
    },
    /// An `inductive` record.
    Inductive(InductiveRec),
}

impl DeclRec {
    /// The kind label, the same one [`crate::ExportDecl::kind_label`] gives.
    #[must_use]
    pub fn kind_label(&self) -> &'static str {
        match self {
            DeclRec::Axiom { .. } => "axiom",
            DeclRec::Defn(_) => "def",
            DeclRec::Thm(_) => "thm",
            DeclRec::Opaque(_) => "opaque",
            DeclRec::Quot { .. } => "quot",
            DeclRec::Inductive(_) => "inductive",
        }
    }

    /// The primary name: the constant's, or an inductive record's first type
    /// (`None` for an inductive record without types, which no exporter
    /// writes).
    #[must_use]
    pub fn primary_name(&self) -> Option<NameIdx> {
        match self {
            DeclRec::Axiom { common, .. } | DeclRec::Quot { common, .. } => Some(common.name),
            DeclRec::Defn(d) => Some(d.common.name),
            DeclRec::Thm(d) => Some(d.common.name),
            DeclRec::Opaque(d) => Some(d.common.name),
            DeclRec::Inductive(b) => b.types.first().map(|t| t.common.name),
        }
    }

    /// Every constant name this record introduces (an inductive record: its
    /// types, then its constructors, then its recursors).
    #[must_use]
    pub fn introduced_names(&self) -> Vec<NameIdx> {
        match self {
            DeclRec::Inductive(b) => b
                .types
                .iter()
                .map(|t| t.common.name)
                .chain(b.ctors.iter().map(|c| c.common.name))
                .chain(b.recs.iter().map(|r| r.common.name))
                .collect(),
            other => other.primary_name().into_iter().collect(),
        }
    }

    /// Every expression root of the record, in the order LeanExport dumps its
    /// dependencies (`dumpConstant`: types, then values; for an inductive
    /// record the types, the constructor types, the recursor types, then the
    /// rule right-hand sides).
    #[must_use]
    pub fn expr_roots(&self) -> Vec<ExprIdx> {
        match self {
            DeclRec::Axiom { common, .. } | DeclRec::Quot { common, .. } => vec![common.ty],
            DeclRec::Defn(d) => vec![d.common.ty, d.value],
            DeclRec::Thm(d) => vec![d.common.ty, d.value],
            DeclRec::Opaque(d) => vec![d.common.ty, d.value],
            DeclRec::Inductive(b) => {
                let mut out: Vec<ExprIdx> = b.types.iter().map(|t| t.common.ty).collect();
                out.extend(b.ctors.iter().map(|c| c.common.ty));
                out.extend(b.recs.iter().map(|r| r.common.ty));
                for r in &b.recs {
                    out.extend(r.rules.iter().map(|rule| rule.rhs));
                }
                out
            }
        }
    }

    /// Every name this record refers to outside its expressions (names,
    /// universe parameters, `all`, `ctors`, `induct`, rule constructors).
    #[must_use]
    pub fn referenced_names(&self) -> Vec<NameIdx> {
        fn common(c: &ConstRec, out: &mut Vec<NameIdx>) {
            out.push(c.name);
            out.extend(c.level_params.iter().copied());
        }
        let mut out = Vec::new();
        match self {
            DeclRec::Axiom { common: c, .. } | DeclRec::Quot { common: c, .. } => {
                common(c, &mut out);
            }
            DeclRec::Defn(d) => {
                common(&d.common, &mut out);
                out.extend(d.all.iter().copied());
            }
            DeclRec::Thm(d) => {
                common(&d.common, &mut out);
                out.extend(d.all.iter().copied());
            }
            DeclRec::Opaque(d) => {
                common(&d.common, &mut out);
                out.extend(d.all.iter().copied());
            }
            DeclRec::Inductive(b) => {
                for t in &b.types {
                    common(&t.common, &mut out);
                    out.extend(t.all.iter().copied());
                    out.extend(t.ctors.iter().copied());
                }
                for c in &b.ctors {
                    common(&c.common, &mut out);
                    out.push(c.induct);
                }
                for r in &b.recs {
                    common(&r.common, &mut out);
                    out.extend(r.all.iter().copied());
                    out.extend(r.rules.iter().map(|rule| rule.ctor));
                }
            }
        }
        out
    }
}

/// The records of one export file (or of anything written in its format).
#[derive(Debug, Clone)]
pub struct RecordStore {
    /// The header.
    pub meta: Meta,
    /// The name pool (`names[0]` is anonymous).
    pub names: Vec<NameRec>,
    /// The level pool (`levels[0]` is zero).
    pub levels: Vec<LevelRec>,
    /// The expression pool.
    pub exprs: Vec<ExprRec>,
    /// The declaration records, in file order.
    pub decls: Vec<DeclRec>,
    /// `names` resolved to kernel names (same indices).
    kernel_names: Vec<Name>,
    /// Per declaration record: the lengths of the name and expression pools
    /// when it was added (see [`RecordStore::decl_mark`]).
    decl_marks: Vec<(u32, u32)>,
}

impl RecordStore {
    /// An empty store with the given header: the anonymous name and the zero
    /// level pre-seeded, as in every export file.
    #[must_use]
    pub fn new(meta: Meta) -> Self {
        Self {
            meta,
            names: vec![NameRec::Anonymous],
            levels: vec![LevelRec::Zero],
            exprs: Vec::new(),
            decls: Vec::new(),
            kernel_names: vec![Name::anonymous()],
            decl_marks: Vec::new(),
        }
    }

    /// Build a store from its pools, checking every invariant of the module
    /// docs: index 0 of the name and level pools, references only to smaller
    /// indices of the same pool or to existing entries of another pool, and
    /// declaration references in range.
    ///
    /// # Errors
    /// A description of the first violated invariant.
    pub fn from_parts(
        meta: Meta,
        names: Vec<NameRec>,
        levels: Vec<LevelRec>,
        exprs: Vec<ExprRec>,
        decls: Vec<DeclRec>,
    ) -> Result<Self, String> {
        let mut store = Self::new(meta);
        if names.first() != Some(&NameRec::Anonymous) {
            return Err("names[0] must be the anonymous name".to_string());
        }
        if levels.first() != Some(&LevelRec::Zero) {
            return Err("levels[0] must be Level.zero".to_string());
        }
        for (i, n) in names.into_iter().enumerate().skip(1) {
            store.push_name(n).map_err(|e| format!("name {i}: {e}"))?;
        }
        for (i, l) in levels.into_iter().enumerate().skip(1) {
            store.push_level(l).map_err(|e| format!("level {i}: {e}"))?;
        }
        for (i, e) in exprs.into_iter().enumerate() {
            store.push_expr(e).map_err(|e| format!("expr {i}: {e}"))?;
        }
        for (i, d) in decls.into_iter().enumerate() {
            store.push_decl(d).map_err(|e| format!("decl {i}: {e}"))?;
        }
        Ok(store)
    }

    /// The kernel name of a name index.
    #[must_use]
    pub fn kernel_name(&self, idx: NameIdx) -> Option<&Name> {
        self.kernel_names.get(idx as usize)
    }

    /// All kernel names, indexed like [`RecordStore::names`].
    #[must_use]
    pub fn kernel_names(&self) -> &[Name] {
        &self.kernel_names
    }

    fn check_name(&self, idx: NameIdx) -> Result<(), String> {
        if (idx as usize) < self.names.len() {
            Ok(())
        } else {
            Err(format!("name index {idx} not yet defined"))
        }
    }

    fn check_level(&self, idx: LevelIdx, below: usize) -> Result<(), String> {
        if (idx as usize) < below {
            Ok(())
        } else {
            Err(format!("level index {idx} not yet defined"))
        }
    }

    fn check_expr(&self, idx: ExprIdx, below: usize) -> Result<(), String> {
        if (idx as usize) < below {
            Ok(())
        } else {
            Err(format!("expr index {idx} not yet defined"))
        }
    }

    /// Append a name record (its prefix must exist) and return its index.
    ///
    /// # Errors
    /// A forward reference, or an anonymous record after index 0.
    pub fn push_name(&mut self, rec: NameRec) -> Result<NameIdx, String> {
        let kernel = match &rec {
            NameRec::Anonymous => return Err("anonymous name record after index 0".to_string()),
            NameRec::Str { pre, s } => {
                self.check_name(*pre)?;
                self.kernel_names[*pre as usize]
                    .clone()
                    .append_str(s.to_string())
            }
            NameRec::Num { pre, i } => {
                self.check_name(*pre)?;
                self.kernel_names[*pre as usize].clone().append_num(*i)
            }
        };
        let idx = index_u32(self.names.len(), "name")?;
        self.names.push(rec);
        self.kernel_names.push(kernel);
        Ok(idx)
    }

    /// Append a level record (its references must exist) and return its index.
    ///
    /// # Errors
    /// A forward reference, or a zero record after index 0.
    pub fn push_level(&mut self, rec: LevelRec) -> Result<LevelIdx, String> {
        let below = self.levels.len();
        match rec {
            LevelRec::Zero => return Err("zero level record after index 0".to_string()),
            LevelRec::Succ(a) => self.check_level(a, below)?,
            LevelRec::Max(a, b) | LevelRec::IMax(a, b) => {
                self.check_level(a, below)?;
                self.check_level(b, below)?;
            }
            LevelRec::Param(n) => self.check_name(n)?,
        }
        let idx = index_u32(below, "level")?;
        self.levels.push(rec);
        Ok(idx)
    }

    /// Append an expression record (its references must exist) and return its
    /// index.
    ///
    /// # Errors
    /// A forward reference.
    pub fn push_expr(&mut self, rec: ExprRec) -> Result<ExprIdx, String> {
        let below = self.exprs.len();
        let levels = self.levels.len();
        match &rec {
            ExprRec::BVar(_) | ExprRec::NatLit(_) | ExprRec::StrLit(_) => {}
            ExprRec::Sort(l) => self.check_level(*l, levels)?,
            ExprRec::Const { name, us } => {
                self.check_name(*name)?;
                for u in us.iter() {
                    self.check_level(*u, levels)?;
                }
            }
            ExprRec::Lam(b) | ExprRec::ForallE(b) => self.check_name(b.name)?,
            ExprRec::LetE { name, .. } => self.check_name(*name)?,
            ExprRec::Proj { type_name, .. } => self.check_name(*type_name)?,
            ExprRec::App { .. } | ExprRec::MData { .. } => {}
        }
        for child in rec.children() {
            self.check_expr(child, below)?;
        }
        let idx = index_u32(below, "expr")?;
        self.exprs.push(rec);
        Ok(idx)
    }

    /// Append a declaration record (its references must exist) and return its
    /// index.
    ///
    /// # Errors
    /// A reference out of range.
    pub fn push_decl(&mut self, rec: DeclRec) -> Result<usize, String> {
        for n in rec.referenced_names() {
            self.check_name(n)?;
        }
        let exprs = self.exprs.len();
        for e in rec.expr_roots() {
            self.check_expr(e, exprs)?;
        }
        let names = index_u32(self.names.len(), "name")?;
        let exprs = index_u32(exprs, "expr")?;
        self.decls.push(rec);
        self.decl_marks.truncate(self.decls.len() - 1);
        self.decl_marks.push((names, exprs));
        Ok(self.decls.len() - 1)
    }

    /// The lengths of the name and expression pools when declaration record
    /// `k` was added: in a file, every name and expression record before the
    /// declaration's line has a smaller index.
    #[must_use]
    pub fn decl_mark(&self, k: usize) -> Option<(u32, u32)> {
        self.decl_marks.get(k).copied()
    }

    /// Drop the declaration records from index `len` on.
    pub fn truncate_decls(&mut self, len: usize) {
        self.decls.truncate(len);
        self.decl_marks.truncate(len);
    }

    /// The number of `mdata` expression records.
    #[must_use]
    pub fn mdata_count(&self) -> usize {
        self.exprs
            .iter()
            .filter(|e| matches!(e, ExprRec::MData { .. }))
            .count()
    }

    /// The number of `letE` records with `nondep` set.
    #[must_use]
    pub fn nondep_let_count(&self) -> usize {
        self.exprs
            .iter()
            .filter(|e| matches!(e, ExprRec::LetE { nondep: true, .. }))
            .count()
    }

    /// The level index of `Level.param n` for every name `n` that has one,
    /// as a map from name index to level index (the first such record wins).
    #[must_use]
    pub fn param_levels(&self) -> std::collections::HashMap<NameIdx, LevelIdx> {
        let mut out = std::collections::HashMap::new();
        for (i, l) in self.levels.iter().enumerate() {
            if let LevelRec::Param(n) = l {
                if let Ok(i) = u32::try_from(i) {
                    out.entry(*n).or_insert(i);
                }
            }
        }
        out
    }
}

/// A pool length as the next `u32` index.
fn index_u32(len: usize, what: &str) -> Result<u32, String> {
    u32::try_from(len).map_err(|_| format!("{what} pool exceeds u32 indices"))
}
