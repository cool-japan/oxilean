//! One record type per table of `tools/lean-library-dump/RECORDS.md`, section 4.
//!
//! Field names follow the dump (camelCase in the files, snake_case here); each
//! type's documentation names the Lean extension or accessor the dump reads,
//! as `RECORDS.md` and `TABLES.tsv` give it. Every record rejects unknown keys,
//! so a dump that grows a field fails to read instead of losing it.

use oxicode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::common::{
    AttrKind, ConstKind, DeclRange, DtKey, Exclusion, FixedParamPerms, ImportRec,
    ReducibilityStatus, Scope, TableBinderInfo,
};
use super::refs::{no_refs, refs_struct, ConstRef, ExprRef, NameRef, RefVisitor, Refs};

/// `module` (4.1): `ModuleData.imports` of one module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleRec {
    /// The module.
    pub module: NameRef,
    /// Its environment index.
    pub idx: u32,
    /// A `module` file.
    pub is_module: bool,
    /// Its imports, in `.olean` order.
    pub imports: Vec<ImportRec>,
}
refs_struct!(ModuleRec { module, imports });

/// `constant` (4.1): one row per `ModuleData.constNames` row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConstantRec {
    /// The module.
    pub module: NameRef,
    /// The index in `constNames`.
    pub pos: u32,
    /// The constant.
    pub name: ConstRef,
    /// Its kind.
    pub kind: ConstKind,
    /// Whether this module is the first that has the name.
    pub first: bool,
    /// Why it is not exported, if it is not.
    pub excluded: Option<Exclusion>,
}
refs_struct!(ConstantRec { module, name });

/// `builtin_simproc_decl` (4.1): `Simp.builtinSimprocDeclsRef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuiltinSimprocDeclRec {
    /// Always `null`.
    pub module: Option<NameRef>,
    /// The simproc's declaration name (a constant of `Lean`, not of `Init`).
    pub decl_name: NameRef,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(BuiltinSimprocDeclRec {
    module,
    decl_name,
    keys
});

/// The simp set of a builtin simproc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum BuiltinSimprocSet {
    /// `simprocs`.
    Simprocs,
    /// `seval`.
    Seval,
}
no_refs!(BuiltinSimprocSet);

/// The phase of a builtin simproc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum SimprocPhase {
    /// `pre`.
    Pre,
    /// `post`.
    Post,
}
no_refs!(SimprocPhase);

/// `builtin_simproc` (4.1): `Simp.builtinSimprocsRef`, `builtinSEvalprocsRef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuiltinSimprocRec {
    /// Always `null`.
    pub module: Option<NameRef>,
    /// The set.
    pub set: BuiltinSimprocSet,
    /// The phase.
    pub phase: SimprocPhase,
    /// Position in `DiscrTree.toArray`.
    pub seq: u32,
    /// The tree path.
    pub path: Vec<DtKey>,
    /// The simproc's declaration name (a constant of `Lean`, not of `Init`).
    pub decl_name: NameRef,
    /// `post`.
    pub post: bool,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(BuiltinSimprocRec {
    module,
    path,
    decl_name,
    keys
});

/// The deprecation of an option (`OptionDeprecation`, `Lean/Data/Options.lean`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionDeprecationRec {
    /// The replacement option, if any.
    pub new_name: Option<NameRef>,
    /// Since when (a date text), if given.
    pub since: Option<String>,
    /// The message, if given.
    pub text: Option<String>,
}
refs_struct!(OptionDeprecationRec { new_name });

/// `option` (4.1): every declaration of `getOptionDecls`, sorted by name
/// (gatekeeper GK-8 (3); it replaces the earlier `linter_option`, which held
/// only the options under `linter`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionRec {
    /// Always `null`.
    pub module: Option<NameRef>,
    /// The option.
    pub name: NameRef,
    /// The type (`Bool String Name Nat Int Syntax`).
    #[serde(rename = "type")]
    pub ty: String,
    /// The default, as text.
    pub default: String,
    /// The declaration of the option.
    pub decl_name: NameRef,
    /// The description.
    pub descr: String,
    /// The deprecation, if the option is deprecated.
    pub deprecation: Option<OptionDeprecationRec>,
}
refs_struct!(OptionRec {
    module,
    name,
    decl_name,
    deprecation
});

/// Which part of a declaration uses a missing constant.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Encode, Decode,
)]
#[serde(rename_all = "lowercase")]
pub enum DanglingPart {
    /// The type.
    Type,
    /// The value.
    Value,
    /// A recursor rule.
    Rule,
}
no_refs!(DanglingPart);

/// `dangling` (4.1): a use of a constant the environment does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DanglingRec {
    /// Always `null`.
    pub module: Option<NameRef>,
    /// The listed declaration.
    pub name: ConstRef,
    /// The part.
    pub part: DanglingPart,
    /// The missing constant.
    pub missing: NameRef,
}
refs_struct!(DanglingRec {
    module,
    name,
    missing
});

/// A table with only a constant name: `protected` (`Lean.protectedExt`),
/// `aux_recursor`, `sparse_cases_on`, `rec_ext`, `matcher_like`, `defeq`,
/// `backward_defeq`, `elab_as_elim`, `elab_without_expected_type`,
/// `match_pattern`, `coe_decl` (see `TABLES.tsv` for each extension).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NameEntryRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The constant.
    pub name: ConstRef,
}
refs_struct!(NameEntryRec { module, name });

/// `namespace` (`Lean.namespacesExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamespaceRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The namespace.
    pub name: NameRef,
}
refs_struct!(NamespaceRec { module, name });

/// `alias` (`Lean.aliasExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AliasRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The alias.
    pub alias: NameRef,
    /// The target constant.
    pub target: ConstRef,
}
refs_struct!(AliasRec {
    module,
    alias,
    target
});

/// `original_const_kind` (`Lean.privateConstKindsExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OriginalConstKindRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The constant.
    pub name: ConstRef,
    /// Its original kind.
    pub kind: ConstKind,
}
refs_struct!(OriginalConstKindRec { module, name });

/// Which reducibility extension an entry comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum ReducibilityExt {
    /// `reducibilityCore`.
    Core,
    /// `reducibilityExtra`.
    Extra,
}
no_refs!(ReducibilityExt);

/// `reducibility` (`reducibilityCore` / `reducibilityExtra`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReducibilityRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The extension.
    pub ext: ReducibilityExt,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The constant.
    pub name: ConstRef,
    /// The status.
    pub status: ReducibilityStatus,
}
refs_struct!(ReducibilityRec { module, ns, name });

/// `class` (`Lean.classExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClassRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The class.
    pub name: ConstRef,
    /// The outParam positions.
    pub out_params: Vec<u32>,
    /// The outParam level parameter positions.
    pub out_level_params: Vec<u32>,
}
refs_struct!(ClassRec { module, name });

/// `instance` (`Lean.Meta.instanceExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstanceRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The instance's constant.
    pub global_name: ConstRef,
    /// The instance term.
    pub val: ExprRef,
    /// The priority.
    pub priority: u64,
    /// The synthesis order.
    pub synth_order: Vec<u32>,
    /// The attribute kind.
    pub attr_kind: AttrKind,
    /// The discrimination-tree keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(InstanceRec {
    module,
    ns,
    global_name,
    val,
    keys
});

/// `default_instance` (`Lean.Meta.defaultInstanceExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefaultInstanceRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The class.
    pub class_name: ConstRef,
    /// The instance.
    pub instance_name: ConstRef,
    /// The priority.
    pub priority: u64,
}
refs_struct!(DefaultInstanceRec {
    module,
    class_name,
    instance_name
});

/// A structure field (`StructureFieldInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldInfoRec {
    /// The field name.
    pub field_name: NameRef,
    /// The projection function.
    pub proj_fn: ConstRef,
    /// The parent structure of a subobject field.
    pub subobject: Option<ConstRef>,
    /// The binder info.
    pub binder_info: TableBinderInfo,
    /// The auto-param term.
    pub auto_param: Option<ExprRef>,
}
refs_struct!(FieldInfoRec {
    field_name,
    proj_fn,
    subobject,
    auto_param
});

/// A structure parent (`StructureParentInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParentInfoRec {
    /// The parent structure.
    pub struct_name: ConstRef,
    /// Whether it is a subobject.
    pub subobject: bool,
    /// The projection to it.
    pub proj_fn: ConstRef,
}
refs_struct!(ParentInfoRec {
    struct_name,
    proj_fn
});

/// `structure` (`Lean.structureExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StructureRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The structure.
    pub name: ConstRef,
    /// The field names.
    pub field_names: Vec<NameRef>,
    /// The fields.
    pub field_info: Vec<FieldInfoRec>,
    /// The parents.
    pub parent_info: Vec<ParentInfoRec>,
}
refs_struct!(StructureRec {
    module,
    name,
    field_names,
    field_info,
    parent_info
});

/// `projection_fn` (`Lean.projectionFnInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectionFnRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The projection.
    pub name: ConstRef,
    /// The constructor.
    pub ctor_name: ConstRef,
    /// The parameter count.
    pub num_params: u32,
    /// The field index.
    pub i: u32,
    /// From a class.
    pub from_class: bool,
}
refs_struct!(ProjectionFnRec {
    module,
    name,
    ctor_name
});

/// `aux_parent_proj` (`Lean.auxParentProjInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuxParentProjRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The projection.
    pub name: ConstRef,
    /// The parameter count.
    pub num_params: u32,
    /// From a class.
    pub from_class: bool,
}
refs_struct!(AuxParentProjRec { module, name });

/// `sparse_cases_on_info` (`Lean.Meta.sparseCasesOnInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SparseCasesOnInfoRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The inductive type.
    pub ind_name: ConstRef,
    /// The major premise position.
    pub major_pos: u32,
    /// The arity.
    pub arity: u32,
    /// The constructors it distinguishes (Lean's spelling).
    pub insteresting_ctors: Vec<ConstRef>,
}
refs_struct!(SparseCasesOnInfoRec {
    module,
    name,
    ind_name,
    insteresting_ctors
});

/// The arity, lhs and rhs of a regular `noConfusion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct NoConfusionRegular {
    /// The arity.
    pub arity: u32,
    /// The lhs position.
    pub lhs: u32,
    /// The rhs position.
    pub rhs: u32,
}

/// The arity and field count of a per-constructor `noConfusion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct NoConfusionPerCtor {
    /// The arity.
    pub arity: u32,
    /// The field count.
    pub fields: u32,
}

/// `NoConfusionInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum NoConfusionInfo {
    /// `regular`.
    Regular(NoConfusionRegular),
    /// `perCtor`.
    PerCtor(NoConfusionPerCtor),
}
no_refs!(NoConfusionInfo);

/// `no_confusion` (`Lean.noConfusionExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoConfusionRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// Its info.
    pub info: NoConfusionInfo,
}
refs_struct!(NoConfusionRec { module, name });

/// One alternative of a matcher (`Match.AltParamInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AltInfoRec {
    /// The field count.
    pub num_fields: u32,
    /// The overlap count.
    pub num_overlaps: u32,
    /// Whether it has a unit thunk.
    pub has_unit_thunk: bool,
}
no_refs!(AltInfoRec);

/// One discriminant of a matcher (`Match.DiscrInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscrInfoRec {
    /// The `h :` name.
    pub h_name: Option<NameRef>,
}
refs_struct!(DiscrInfoRec { h_name });

/// `matcher` (`Lean.Meta.Match.Extension.extension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MatcherRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The matcher.
    pub name: ConstRef,
    /// The parameter count.
    pub num_params: u32,
    /// The discriminant count.
    pub num_discrs: u32,
    /// The alternatives.
    pub alt_infos: Vec<AltInfoRec>,
    /// The position of the universe of the motive.
    pub u_elim_pos: Option<u32>,
    /// The discriminants.
    pub discr_infos: Vec<DiscrInfoRec>,
    /// Overlaps, sorted by alternative.
    pub overlaps: Vec<(u32, Vec<u32>)>,
}
refs_struct!(MatcherRec {
    module,
    name,
    discr_infos
});

/// `structural_eqn_info` (`Lean.Elab.Structural.eqnInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StructuralEqnInfoRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The key.
    pub name: ConstRef,
    /// The declaration.
    pub decl_name: ConstRef,
    /// Its level parameters.
    pub level_params: Vec<NameRef>,
    /// Its type.
    #[serde(rename = "type")]
    pub ty: ExprRef,
    /// Its value.
    pub value: ExprRef,
    /// The recursive argument position.
    pub rec_arg_pos: u32,
    /// The mutual group.
    pub decl_names: Vec<ConstRef>,
    /// The fixed parameter permutations.
    pub fixed_param_perms: FixedParamPerms,
}
refs_struct!(StructuralEqnInfoRec {
    module,
    name,
    decl_name,
    level_params,
    ty,
    value,
    decl_names
});

/// `argsPacker` of a well-founded definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArgsPackerRec {
    /// `varNamess`.
    pub var_namess: Vec<Vec<NameRef>>,
}
refs_struct!(ArgsPackerRec { var_namess });

/// `wf_eqn_info` (`Lean.Elab.WF.eqnInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WfEqnInfoRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The key.
    pub name: ConstRef,
    /// The declaration.
    pub decl_name: ConstRef,
    /// Its level parameters.
    pub level_params: Vec<NameRef>,
    /// Its type.
    #[serde(rename = "type")]
    pub ty: ExprRef,
    /// Its value.
    pub value: ExprRef,
    /// The mutual group.
    pub decl_names: Vec<ConstRef>,
    /// The non-recursive declaration.
    pub decl_name_non_rec: ConstRef,
    /// The argument packer.
    pub args_packer: ArgsPackerRec,
    /// The fixed parameter permutations.
    pub fixed_param_perms: FixedParamPerms,
}
refs_struct!(WfEqnInfoRec {
    module,
    name,
    decl_name,
    level_params,
    ty,
    value,
    decl_names,
    decl_name_non_rec,
    args_packer
});

/// A partial fixpoint's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum FixpointType {
    /// `partialFixpoint`.
    PartialFixpoint,
    /// `coinductiveFixpoint`.
    CoinductiveFixpoint,
    /// `inductiveFixpoint`.
    InductiveFixpoint,
}
no_refs!(FixpointType);

/// `partial_fixpoint_eqn_info` (`Lean.Elab.PartialFixpoint.eqnInfoExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartialFixpointEqnInfoRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The key.
    pub name: ConstRef,
    /// The declaration.
    pub decl_name: ConstRef,
    /// Its level parameters.
    pub level_params: Vec<NameRef>,
    /// Its type.
    #[serde(rename = "type")]
    pub ty: ExprRef,
    /// Its value.
    pub value: ExprRef,
    /// The mutual group.
    pub decl_names: Vec<ConstRef>,
    /// The non-recursive declaration.
    pub decl_name_non_rec: ConstRef,
    /// The fixed parameter permutations.
    pub fixed_param_perms: FixedParamPerms,
    /// The fixpoint kinds.
    pub fixpoint_type: Vec<FixpointType>,
    /// The fixpoint equation.
    pub fix_eq: Option<ConstRef>,
}
refs_struct!(PartialFixpointEqnInfoRec {
    module,
    name,
    decl_name,
    level_params,
    ty,
    value,
    decl_names,
    decl_name_non_rec,
    fix_eq
});

/// `structural_rec_arg_pos` (`Lean.Meta.structuralRecArgPosExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StructuralRecArgPosRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The argument position.
    pub arg_pos: u32,
}
refs_struct!(StructuralRecArgPosRec { module, name });

/// An option value of `eqn_options`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum OptionValue {
    /// A string.
    String(String),
    /// A Boolean.
    Bool(bool),
    /// A name.
    Name(NameRef),
    /// A natural number (decimal).
    Nat(String),
    /// An integer (decimal).
    Int(String),
    /// Syntax (text).
    Syntax(String),
}

impl Refs for OptionValue {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        if let OptionValue::Name(n) = self {
            n.visit_refs(v);
        }
    }
}

/// `eqn_options` (`Lean.Meta.eqnOptionsExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EqnOptionsRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The options.
    pub options: Vec<(NameRef, OptionValue)>,
}
refs_struct!(EqnOptionsRec {
    module,
    name,
    options
});

/// `congr` (`Lean.Meta.congrExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CongrRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The theorem.
    pub theorem_name: ConstRef,
    /// The function.
    pub fun_name: ConstRef,
    /// The hypothesis positions.
    pub hypotheses_pos: Vec<u32>,
    /// The priority.
    pub priority: u64,
}
refs_struct!(CongrRec {
    module,
    ns,
    theorem_name,
    fun_name
});

/// `simproc_decl` (`Lean.Meta.Simp.simprocDeclExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SimprocDeclRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The simproc.
    pub decl_name: ConstRef,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(SimprocDeclRec {
    module,
    decl_name,
    keys
});

/// `ext` (`Lean.Meta.Ext.extExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The lemma.
    pub decl_name: ConstRef,
    /// The priority.
    pub priority: u64,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(ExtRec {
    module,
    ns,
    decl_name,
    keys
});

/// `refl` (`Lean.Meta.Rfl.reflExt`) and `symm` (`Lean.Meta.Symm.symmExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyedNameRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The lemma.
    pub name: ConstRef,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(KeyedNameRec {
    module,
    ns,
    name,
    keys
});

/// The kind of a coercion (`CoeFnType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum CoeType {
    /// `coe`.
    Coe,
    /// `coeFun`.
    CoeFun,
    /// `coeSort`.
    CoeSort,
}
no_refs!(CoeType);

/// `coe` (`Lean.Meta.coeExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CoeRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The coercion function.
    pub name: ConstRef,
    /// The argument count.
    pub num_args: u32,
    /// The coercee position.
    pub coercee: u32,
    /// The kind.
    #[serde(rename = "type")]
    pub ty: CoeType,
}
refs_struct!(CoeRec { module, ns, name });

/// `custom_eliminator` (`Lean.Meta.customEliminatorExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomEliminatorRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// For `induction` (else `cases`).
    pub induction: bool,
    /// The type names.
    pub type_names: Vec<ConstRef>,
    /// The eliminator.
    pub elim_name: ConstRef,
}
refs_struct!(CustomEliminatorRec {
    module,
    ns,
    type_names,
    elim_name
});

/// `deprecated` (`Lean.Linter.deprecatedAttr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeprecatedRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The deprecated constant.
    pub name: ConstRef,
    /// Its replacement.
    pub new_name: Option<ConstRef>,
    /// The text.
    pub text: Option<String>,
    /// Since when.
    pub since: Option<String>,
}
refs_struct!(DeprecatedRec {
    module,
    name,
    new_name
});

/// `unification_hint` (`Lean.Meta.unificationHintExtension`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnificationHintRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// Its keys.
    pub keys: Vec<DtKey>,
    /// The hint declaration (a name, not an expression).
    pub val: ConstRef,
}
refs_struct!(UnificationHintRec {
    module,
    ns,
    keys,
    val
});

/// `recursor` (`Lean.Meta.recursorAttribute`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecursorAttrRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The recursor.
    pub name: ConstRef,
    /// The major premise position.
    pub major_pos: u32,
}
refs_struct!(RecursorAttrRec { module, name });

/// `macro`, `app_unexpander`, `delab` (`Lean.Elab.macroAttribute`,
/// `appUnexpanderAttribute`, `delabAttribute`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyedDeclRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The key: a syntax kind or a constant.
    pub key: NameRef,
    /// The declaration.
    pub decl_name: ConstRef,
}
refs_struct!(KeyedDeclRec {
    module,
    ns,
    key,
    decl_name
});

/// `decl_range` (`Lean.declRangeExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeclRangeRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration (48 names in `Init` are inherited structure fields,
    /// not constants; the cross-check explains them from the `structure` table).
    pub name: ConstRef,
    /// The range.
    pub range: DeclRange,
    /// The selection range.
    pub selection_range: DeclRange,
}
refs_struct!(DeclRangeRec { module, name });

/// `doc_string` (`Lean.docStringExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocStringRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The text.
    pub doc: String,
}
refs_struct!(DocStringRec { module, name });

/// `inherit_doc` (`Lean.inheritDocStringExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InheritDocRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The declaration it inherits from.
    pub target: ConstRef,
}
refs_struct!(InheritDocRec {
    module,
    name,
    target
});

/// `module_doc` (`Lean.moduleDocExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleDocRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The text.
    pub doc: String,
    /// The range.
    pub declaration_range: DeclRange,
}
refs_struct!(ModuleDocRec { module });

/// A simp theorem's origin (`Lean.Meta.Origin`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum SimpOrigin {
    /// `.decl name post inv`.
    Decl {
        /// The declaration.
        name: ConstRef,
        /// `post`.
        post: bool,
        /// `inv`.
        inv: bool,
    },
    /// `.fvar id`.
    Fvar(NameRef),
    /// `.stx id ref`.
    Stx {
        /// The id.
        id: NameRef,
        /// The syntax, as text.
        #[serde(rename = "ref")]
        reference: String,
    },
    /// `.other name`.
    Other(NameRef),
}

impl Refs for SimpOrigin {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        match self {
            SimpOrigin::Decl { name, .. } => name.visit_refs(v),
            SimpOrigin::Fvar(n) | SimpOrigin::Other(n) => n.visit_refs(v),
            SimpOrigin::Stx { id, .. } => id.visit_refs(v),
        }
    }
}

/// A simp theorem (`Lean.Meta.SimpTheorem`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SimpTheoremRec {
    /// The keys.
    pub keys: Vec<DtKey>,
    /// The level parameters of the proof.
    pub level_params: Vec<NameRef>,
    /// The proof.
    pub proof: ExprRef,
    /// The priority.
    pub priority: u64,
    /// `post`.
    pub post: bool,
    /// `perm`.
    pub perm: bool,
    /// The origin.
    pub origin: SimpOrigin,
    /// `rfl`.
    pub rfl: bool,
    /// `backwardRfl`.
    pub backward_rfl: bool,
}
refs_struct!(SimpTheoremRec {
    keys,
    level_params,
    proof,
    origin
});

/// `toUnfoldThms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct ToUnfoldThmsRec {
    /// The declaration.
    pub name: ConstRef,
    /// Its equation theorems.
    pub thms: Vec<ConstRef>,
}
refs_struct!(ToUnfoldThmsRec { name, thms });

/// A simp set entry (`Lean.Meta.SimpEntry`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum SimpEntry {
    /// `.thm`.
    Thm(SimpTheoremRec),
    /// `.toUnfold`.
    ToUnfold(ConstRef),
    /// `.toUnfoldThms`.
    ToUnfoldThms(ToUnfoldThmsRec),
}

impl Refs for SimpEntry {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        match self {
            SimpEntry::Thm(t) => t.visit_refs(v),
            SimpEntry::ToUnfold(n) => n.visit_refs(v),
            SimpEntry::ToUnfoldThms(t) => t.visit_refs(v),
        }
    }
}

/// `simp` (every set of `simpExtensionMapRef` and the `norm_cast` sets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SimpRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The set (its extension name).
    pub set: NameRef,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The entry.
    pub entry: SimpEntry,
}
refs_struct!(SimpRec {
    module,
    set,
    ns,
    entry
});

/// `simproc` (every set of `simprocExtensionMapRef`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SimprocRec {
    /// The module.
    pub module: NameRef,
    /// The position.
    pub pos: u32,
    /// The set.
    pub set: NameRef,
    /// The scope.
    pub scope: Scope,
    /// The namespace of a scoped entry (absent for a global one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<NameRef>,
    /// The simproc.
    pub decl_name: ConstRef,
    /// `post`.
    pub post: bool,
    /// Its keys.
    pub keys: Vec<DtKey>,
}
refs_struct!(SimprocRec {
    module,
    set,
    ns,
    decl_name,
    keys
});

/// A value's visibility at the exported level (`RECORDS.md` 5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "lowercase")]
pub enum ValueVisibility {
    /// The value is there at this level.
    Exposed,
    /// The value is at the private level only.
    Hidden,
    /// No value at either level, or not visible.
    None,
}
no_refs!(ValueVisibility);

/// `visibility` (exported run only, 5.2): one per private `constant` row.
/// `module` and `name` are **private-space** indices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VisibilityRec {
    /// The module (private space).
    pub module: NameRef,
    /// The private row's position.
    pub pos: u32,
    /// The constant (private space).
    pub name: ConstRef,
    /// The private row's kind.
    pub kind: ConstKind,
    /// Whether the module's exported part has the name.
    pub visible: bool,
    /// The value's visibility.
    pub value: ValueVisibility,
    /// The kind at the exported level.
    pub exported_kind: Option<ConstKind>,
}
refs_struct!(VisibilityRec { module, name });
