//! Record types of the tables added by the gatekeeper's fixes (GK-6 (2):
//! `constant_copy`; GK-8: the extensions the extension survey decided to
//! dump), `tools/lean-library-dump/RECORDS.md` section 4.
//!
//! As in [`super::types`], field names follow the dump (camelCase in the
//! files) and every record rejects unknown keys.

use oxicode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::common::{ConstKind, Exclusion};
use super::refs::{no_refs, refs_struct, ConstRef, ExprRef, NameRef, RefVisitor, Refs};

/// The reducibility hints of a definition copy (`ReducibilityHints`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum HintsRec {
    /// `opaque`.
    Opaque,
    /// `abbrev`.
    Abbrev,
    /// `regular h`.
    Regular(u32),
}
no_refs!(HintsRec);

/// The safety of a definition copy (`DefinitionSafety`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum SafetyRec {
    /// `unsafe`.
    Unsafe,
    /// `safe`.
    Safe,
    /// `partial`.
    Partial,
}
no_refs!(SafetyRec);

/// `constant_copy` (GK-6 (2)): the copy each module holds
/// (`ModuleData.constants[k]`) of a constant that has rows in several modules
/// (a theorem realized in several modules); `envCopy` says whether it is the
/// copy `env.find?` resolves, the one the export holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConstantCopyRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's constants.
    pub pos: u32,
    /// The constant.
    pub name: ConstRef,
    /// The kind of this copy.
    pub kind: ConstKind,
    /// The kind of the module's `constant` row.
    pub row_kind: ConstKind,
    /// The exclusion of the constant, if any.
    pub excluded: Option<Exclusion>,
    /// The level parameter names.
    pub level_params: Vec<NameRef>,
    /// The type (an expression of the level's extra pool).
    #[serde(rename = "type")]
    pub ty: ExprRef,
    /// The value, if the copy has one.
    pub value: Option<ExprRef>,
    /// This copy is the environment's.
    pub env_copy: bool,
    /// `all` (theorems, definitions, opaque constants).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Vec<ConstRef>>,
    /// The hints (definitions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hints: Option<HintsRec>,
    /// The safety (definitions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<SafetyRec>,
    /// `isUnsafe` (axioms, opaque constants).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_unsafe: Option<bool>,
}
refs_struct!(ConstantCopyRec {
    module,
    name,
    level_params,
    ty,
    value,
    all
});

/// `identifier_suggest_incorrect_to_existing`
/// (`Lean.identifierSuggestForAttr.incorrectToExisting`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SuggestToExistingRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The incorrect identifier (not a constant).
    pub incorrect: NameRef,
    /// The constants it suggests.
    pub existing: Vec<ConstRef>,
}
refs_struct!(SuggestToExistingRec {
    module,
    incorrect,
    existing
});

/// `identifier_suggest_existing_to_incorrect`
/// (`Lean.identifierSuggestForAttr.existingToIncorrect`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SuggestToIncorrectRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The constant.
    pub existing: ConstRef,
    /// The incorrect identifiers that suggest it.
    pub incorrect: Vec<NameRef>,
}
refs_struct!(SuggestToIncorrectRec {
    module,
    existing,
    incorrect
});

/// `deprecated_arg` (`Lean.Elab.deprecatedArgExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeprecatedArgRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The declaration.
    pub decl_name: ConstRef,
    /// The deprecated argument name.
    pub old_arg: NameRef,
    /// Its replacement, if any.
    pub new_arg: Option<NameRef>,
    /// The message, if any.
    pub text: Option<String>,
    /// Since when, if given.
    pub since: Option<String>,
}
refs_struct!(DeprecatedArgRec {
    module,
    decl_name,
    old_arg,
    new_arg
});

/// `deprecated_syntax` (`Lean.Elab.deprecatedSyntaxExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeprecatedSyntaxRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The syntax kind.
    pub kind: NameRef,
    /// The message, if any.
    pub text: Option<String>,
    /// Since when, if given.
    pub since: Option<String>,
}
refs_struct!(DeprecatedSyntaxRec { module, kind });

/// `deprecated_syntax_replacement` (`Lean.Elab.deprecatedSyntaxReplacementExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeprecatedSyntaxReplacementRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The syntax kind.
    pub kind: NameRef,
    /// The replacement declaration, if one is given (Lean's entry is
    /// `SyntaxNodeKind × Option Name`, `Lean/Elab/DeprecatedSyntax/Basic.lean:52`;
    /// the dump writes `null` for none).
    #[oxicode(with = "decl_name_v5")]
    pub decl_name: Option<ConstRef>,
}

/// The cache codec of [`DeprecatedSyntaxReplacementRec::decl_name`] in cache
/// format 5: a present name is the bare index, as when the field was not
/// optional (so a format-5 cache, `Init`'s among them, is byte for byte what
/// it was); a row without a replacement has no format-5 encoding and is
/// refused by name (a cache of a library with one needs the next format).
mod decl_name_v5 {
    use super::ConstRef;

    pub(super) fn encode<E: oxicode::enc::Encoder>(
        v: &Option<ConstRef>,
        encoder: &mut E,
    ) -> Result<(), oxicode::Error> {
        match v {
            Some(c) => oxicode::Encode::encode(&c.0, encoder),
            None => Err(oxicode::Error::Custom {
                message:
                    "deprecated_syntax_replacement: a row without a replacement (declName null) \
                          has no encoding in cache format 5",
            }),
        }
    }

    pub(super) fn decode<D: oxicode::de::Decoder>(
        decoder: &mut D,
    ) -> Result<Option<ConstRef>, oxicode::Error> {
        let i: u32 = oxicode::Decode::decode(decoder)?;
        Ok(Some(ConstRef(i)))
    }
}
refs_struct!(DeprecatedSyntaxReplacementRec {
    module,
    kind,
    decl_name
});

/// `deprecated_module` (`Lean.deprecatedModuleExt`): one row per module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeprecatedModuleRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The module is deprecated.
    pub deprecated: bool,
    /// The message, if any.
    pub message: Option<String>,
    /// Since when, if given.
    pub since: Option<String>,
}
refs_struct!(DeprecatedModuleRec { module });

/// `exported_axioms` (`Lean.exportedAxiomsExt`): the axioms each constant
/// depends on, as the module recorded them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportedAxiomsRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The constant.
    pub name: ConstRef,
    /// Its axioms.
    pub axioms: Vec<ConstRef>,
}
refs_struct!(ExportedAxiomsRec {
    module,
    name,
    axioms
});

/// A `DataValue` of a user attribute's arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum DataValueRec {
    /// A string.
    String(String),
    /// A Boolean.
    Bool(bool),
    /// A name.
    Name(NameRef),
    /// A natural number.
    Nat(u64),
    /// An integer (decimal text).
    Int(String),
    /// Syntax (text).
    Syntax(String),
}

impl Refs for DataValueRec {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        if let DataValueRec::Name(n) = self {
            n.visit_refs(v);
        }
    }
}

/// `attribute` (`Lean.attributeExtension`, `AttributeExtensionOLeanEntry`):
/// user attributes declared in a module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttributeRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The attribute implementation builder.
    pub builder_id: NameRef,
    /// The declaration that registers it.
    #[serde(rename = "ref")]
    pub reference: ConstRef,
    /// The builder's arguments.
    pub args: Vec<DataValueRec>,
}
refs_struct!(AttributeRec {
    module,
    builder_id,
    reference,
    args
});

/// `verso_doc_string` (`Lean.versoDocStringExt`): a Verso docstring, as the
/// Markdown Lean renders it (`Lean.Doc.ToMarkdown`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersoDocStringRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// The rendered text.
    pub markdown: String,
}
refs_struct!(VersoDocStringRec { module, name });

/// A recommended spelling (`RecommendedSpelling`, `Lean/Parser/Term/Doc.lean`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpellingRec {
    /// The notation.
    pub notation: String,
    /// The spelling in identifiers.
    pub recommended_spelling: String,
    /// More text, if any.
    pub additional_information: Option<String>,
}
no_refs!(SpellingRec);

/// `recommended_spelling` (`Lean.Parser.Term.Doc.recommendedSpellingExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecommendedSpellingRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The spelling.
    pub spelling: SpellingRec,
}
refs_struct!(RecommendedSpellingRec { module });

/// `recommended_spelling_by_name`
/// (`Lean.Parser.Term.Doc.recommendedSpellingByNameExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecommendedSpellingByNameRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The declaration (a syntax kind or constant name).
    pub name: NameRef,
    /// Its spellings.
    pub spellings: Vec<SpellingRec>,
}
refs_struct!(RecommendedSpellingByNameRec { module, name });

/// A pair of a tactic and a name (`tactic_alternative`:
/// `Lean.Parser.Tactic.Doc.tacticAlternativeExt`, tactic and canonical
/// form; `tactic_tag`: `tacticTagExt`, tactic and tag).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TacticPairRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The tactic (a syntax kind).
    pub tactic: NameRef,
    /// The canonical form (`tactic_alternative`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<NameRef>,
    /// The tag (`tactic_tag`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<NameRef>,
}
refs_struct!(TacticPairRec {
    module,
    tactic,
    canonical,
    tag
});

/// `tactic_doc_ext` (`Lean.Parser.Tactic.Doc.tacticDocExtExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TacticDocExtRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The tactic.
    pub tactic: NameRef,
    /// The extension texts.
    pub extensions: Vec<String>,
}
refs_struct!(TacticDocExtRec { module, tactic });

/// `tactic_name` (`Lean.Parser.Tactic.Doc.tacticNameExt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TacticNameRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The tactic.
    pub tactic: NameRef,
    /// Its user-facing name.
    pub name: String,
}
refs_struct!(TacticNameRec { module, tactic });

/// One entry of an `@[extern]` attribute (`ExternEntry`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum ExternEntryRec {
    /// `adhoc backend`.
    Adhoc(NameRef),
    /// `inline backend pattern`.
    Inline {
        /// The backend.
        backend: NameRef,
        /// The pattern.
        pattern: String,
    },
    /// `standard backend fn`.
    Standard {
        /// The backend.
        backend: NameRef,
        /// The function.
        #[serde(rename = "fn")]
        function: String,
    },
    /// `opaque`.
    Opaque,
}

impl Refs for ExternEntryRec {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        match self {
            ExternEntryRec::Adhoc(b)
            | ExternEntryRec::Inline { backend: b, .. }
            | ExternEntryRec::Standard { backend: b, .. } => b.visit_refs(v),
            ExternEntryRec::Opaque => {}
        }
    }
}

/// `extern` (`Lean.externAttr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// Its entries.
    pub entries: Vec<ExternEntryRec>,
}
refs_struct!(ExternRec {
    module,
    name,
    entries
});

/// `implemented_by` (`Lean.Compiler.implementedByAttr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImplementedByRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The declaration.
    pub name: ConstRef,
    /// Its implementation.
    #[serde(rename = "impl")]
    pub implementation: ConstRef,
}
refs_struct!(ImplementedByRec {
    module,
    name,
    implementation
});

/// A congruence argument kind (`Lean.Meta.CongrArgKind`,
/// `Lean/Meta/CongrTheorems.lean:16-40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum CongrArgKindRec {
    /// `fixed`.
    Fixed,
    /// `fixedNoParam`.
    FixedNoParam,
    /// `eq`.
    Eq,
    /// `cast`.
    Cast,
    /// `heq`.
    Heq,
    /// `subsingletonInst`.
    SubsingletonInst,
}
no_refs!(CongrArgKindRec);

/// `congr_kinds` (`Lean.Meta.congrKindsExt`, `MapDeclarationExtension (Array
/// CongrArgKind)`, `Lean/Meta/CongrTheorems.lean:403`): the argument kinds
/// of a realized congruence theorem (GK-8, round 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CongrKindsRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The congruence theorem.
    pub name: ConstRef,
    /// Its argument kinds.
    pub kinds: Vec<CongrArgKindRec>,
}
refs_struct!(CongrKindsRec {
    module,
    name,
    kinds
});

/// How a function argument maps to the functional induction principle
/// (`Lean.Meta.FunIndParamKind`, `Lean/Meta/Tactic/FunIndInfo.lean:23-27`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase")]
pub enum FunIndParamKindRec {
    /// `dropped`.
    Dropped,
    /// `param`.
    Param,
    /// `target`.
    Target,
}
no_refs!(FunIndParamKindRec);

/// `fun_ind_info` (`Lean.Meta.funIndInfoExt`, `MapDeclarationExtension
/// FunIndInfo`, `Lean/Meta/Tactic/FunIndInfo.lean:35-46`) (GK-8, round 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FunIndInfoRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The entry's declaration (the key of the map).
    pub name: ConstRef,
    /// `funName`.
    pub fun_name: ConstRef,
    /// `funIndName`: the induction (or cases) principle.
    pub fun_ind_name: ConstRef,
    /// `levelMask`: which level parameters the principle keeps.
    pub level_mask: Vec<bool>,
    /// `params`: per function argument.
    pub params: Vec<FunIndParamKindRec>,
}
refs_struct!(FunIndInfoRec {
    module,
    name,
    fun_name,
    fun_ind_name,
    params
});

/// `method_specs` (the private `Lean.methodSpecsAttr`, `ParametricAttribute
/// MethodSpecsAttrData`, `Lean/Meta/MethodSpecs.lean:89-93,115`) (GK-8,
/// round 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Encode, Decode)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MethodSpecsRec {
    /// The module.
    pub module: NameRef,
    /// The position among the module's entries.
    pub pos: u32,
    /// The instance.
    pub name: ConstRef,
    /// `clsName`: its class.
    pub cls_name: ConstRef,
    /// `privateSpecs`: whether the spec theorems are private.
    pub private_specs: bool,
}
refs_struct!(MethodSpecsRec {
    module,
    name,
    cls_name
});

#[cfg(test)]
mod tests {
    use super::{ConstRef, DeprecatedSyntaxReplacementRec, NameRef};
    use crate::cache::format::{decode, encode};

    /// The format-5 shape of the record before `decl_name` became optional.
    #[derive(oxicode::Encode)]
    struct V5Shape {
        module: NameRef,
        pos: u32,
        kind: NameRef,
        decl_name: ConstRef,
    }

    fn rec(decl_name: Option<ConstRef>) -> DeprecatedSyntaxReplacementRec {
        DeprecatedSyntaxReplacementRec {
            module: NameRef(7),
            pos: 3,
            kind: NameRef(300),
            decl_name,
        }
    }

    #[test]
    fn decl_name_some_encodes_as_the_bare_index() {
        let new = encode(&rec(Some(ConstRef(70_000)))).expect("encode Some");
        let old = encode(&V5Shape {
            module: NameRef(7),
            pos: 3,
            kind: NameRef(300),
            decl_name: ConstRef(70_000),
        })
        .expect("encode v5 shape");
        assert_eq!(new, old);
        let back: DeprecatedSyntaxReplacementRec = decode(&new).expect("decode");
        assert_eq!(back, rec(Some(ConstRef(70_000))));
    }

    #[test]
    fn decl_name_none_is_refused_by_the_cache_codec() {
        let err = encode(&rec(None)).expect_err("None has no format-5 encoding");
        assert!(err.to_string().contains("declName null"), "{err}");
    }

    #[test]
    fn decl_name_null_round_trips_through_json() {
        let line = r#"{"module":7,"pos":3,"kind":300,"declName":null}"#;
        let r: DeprecatedSyntaxReplacementRec = serde_json::from_str(line).expect("parse null");
        assert_eq!(r, rec(None));
        assert_eq!(serde_json::to_string(&r).expect("render"), line);
        let some = r#"{"module":7,"pos":3,"kind":300,"declName":9}"#;
        let r: DeprecatedSyntaxReplacementRec = serde_json::from_str(some).expect("parse some");
        assert_eq!(r, rec(Some(ConstRef(9))));
    }
}
