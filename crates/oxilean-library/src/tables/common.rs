//! Field types shared by several tables (`RECORDS.md`, section 4, "Common fields").

use oxicode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::refs::{no_refs, refs_struct, ConstRef, NameRef, RefVisitor, Refs};

/// `scope` of a scoped extension's entry (`ScopedEnvExtension.Entry`,
/// `Lean/ScopedEnvExtension.lean:17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// A global entry.
    Global,
    /// A scoped entry (the record's `ns` names the namespace).
    Scoped,
}
no_refs!(Scope);

/// A discrimination-tree literal key (`DiscrTree.Key.lit`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum DtLit {
    /// A natural number literal, as decimal text.
    NatVal(String),
    /// A string literal.
    StrVal(String),
}
no_refs!(DtLit);

/// A discrimination-tree key (`DiscrTree.Key`, `Lean/Meta/DiscrTree/Types.lean:36`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum DtKey {
    /// `.const name arity`.
    Const {
        /// The constant.
        name: ConstRef,
        /// The arity.
        arity: u32,
    },
    /// `.fvar id arity`.
    Fvar {
        /// The free variable's id (a name).
        id: NameRef,
        /// The arity.
        arity: u32,
    },
    /// `.lit v`.
    Lit(DtLit),
    /// `.proj structName idx arity`.
    Proj {
        /// The structure.
        #[serde(rename = "struct")]
        structure: ConstRef,
        /// The field index.
        idx: u32,
        /// The arity.
        arity: u32,
    },
    /// `.star`.
    Star,
    /// `.other`.
    Other,
    /// `.arrow`.
    Arrow,
}

impl Refs for DtKey {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        match self {
            DtKey::Const { name, .. } => name.visit_refs(v),
            DtKey::Fvar { id, .. } => id.visit_refs(v),
            DtKey::Proj { structure, .. } => structure.visit_refs(v),
            DtKey::Lit(_) | DtKey::Star | DtKey::Other | DtKey::Arrow => {}
        }
    }
}

/// A line/column position (`Lean.Position`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct LinePos {
    /// The line (1-based).
    pub line: u32,
    /// The column (codepoints).
    pub column: u32,
}
no_refs!(LinePos);

/// A declaration range (`Lean.DeclarationRange`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeclRange {
    /// The start.
    pub pos: LinePos,
    /// The start's UTF-16 column.
    pub char_utf16: u32,
    /// The end.
    pub end_pos: LinePos,
    /// The end's UTF-16 column.
    pub end_char_utf16: u32,
}
no_refs!(DeclRange);

/// A constant kind as the `constant` table writes it (`ConstantKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum ConstKind {
    /// `axiom`.
    Axiom,
    /// `defn`.
    Defn,
    /// `thm`.
    Thm,
    /// `opaque`.
    Opaque,
    /// `quot`.
    Quot,
    /// `induct`.
    Induct,
    /// `ctor`.
    Ctor,
    /// `rec`.
    Rec,
    /// `recursor` (the spelling of `original_const_kind`).
    Recursor,
}
no_refs!(ConstKind);

/// Why a constant is not in the export (`RECORDS.md` section 3): the
/// dump's rule (`LD/Basic.lean`, `exclusion`), by the constant's safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
pub enum Exclusion {
    /// `ConstantInfo.isUnsafe`.
    #[serde(rename = "isUnsafe")]
    IsUnsafe,
    /// `ConstantInfo.isPartial` (a definition of safety `partial`: in `Init`
    /// exactly the compiler's unsafe-rec auxiliaries that
    /// `Compiler.isUnsafeRecName?` names, which the probe lists).
    #[serde(rename = "partial")]
    Partial,
}
no_refs!(Exclusion);

/// A reducibility status (`ReducibilityStatus`, `ReducibilityAttrs.lean:40-41`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum ReducibilityStatus {
    /// `reducible`.
    Reducible,
    /// `semireducible`.
    Semireducible,
    /// `irreducible`.
    Irreducible,
    /// `implicitReducible`.
    ImplicitReducible,
    /// `instanceReducible`.
    InstanceReducible,
}
no_refs!(ReducibilityStatus);

/// A binder info as the tables write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum TableBinderInfo {
    /// `default`.
    Default,
    /// `implicit`.
    Implicit,
    /// `strictImplicit`.
    StrictImplicit,
    /// `instImplicit`.
    InstImplicit,
}
no_refs!(TableBinderInfo);

/// `attrKind` of an instance (`AttributeKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum AttrKind {
    /// `global`.
    Global,
    /// `local`.
    Local,
    /// `scoped`.
    Scoped,
}
no_refs!(AttrKind);

/// `Elab.FixedParamPerms`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FixedParamPerms {
    /// `numFixed`.
    pub num_fixed: u32,
    /// `perms`.
    pub perms: Vec<Vec<Option<u32>>>,
    /// `revDeps`.
    pub rev_deps: Vec<Vec<Vec<u32>>>,
}
no_refs!(FixedParamPerms);

/// A module import (`Import`, with `isExported`, `isMeta`, `importAll`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct ImportRec {
    /// The imported module.
    pub module: NameRef,
    /// `public import`.
    pub public: bool,
    /// `meta import`.
    pub meta: bool,
    /// `import all`.
    pub all: bool,
}
refs_struct!(ImportRec { module });
