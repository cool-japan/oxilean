/-
LP.Values: the second route of the per-entry value gate (gatekeeper GK-3, `gates/check_table_values.py`).

The dump (`LD/Tables.lean`) reads every table through `PersistentEnvExtension.getModuleEntries` of an
imported environment and writes names and expressions as indices into its pools. This mode shares no
code with it and reads the entries another way:

* every module's `.olean` parts are read again from disk (`readModuleData` / `readModuleDataParts`,
  `Lean/Environment.lean:2163-2177`), the part of the level taken (exported: the `.olean`; server: the
  `.olean.server`; private: the `.olean.private`; a non-`module` file has one part), and the entries
  of each extension taken from `ModuleData.entries` by the extension's registered name
  (`Lean/Environment.lean:126`);
* each entry is written by this file's own serializer, field by field from the entry's Lean type
  (cited at each spec): a name as `{"N": <canonical name text>}`, an expression as
  `{"E": <its full structural hash>}` (RECORDS.md section 10, `LP.H.hexpr`), so a script can compare
  it with the dump's record without the dump's pools deciding what the value is.

The environment is imported as the dump imports it (private: `import R`; exported and server: every
module of `modules.txt` at the level), for the module order (`idx`) and for the Markdown rendering of
Verso docstrings (`Doc.runMarkdown`, as `findSimpleDocString?` does, `Lean/DocString/Markdown.lean:654`).

Output `values.<level>.jsonl`: one line `<table>\t<record>` per entry, in module order and, per module,
in the order of `ModuleData.entries`; `values.<level>.unread.tsv`: the extensions with entries this
mode has no serializer for (the script lists them as not compared); `state.<level>.jsonl`: the state
route, the namespaces through `Environment.getNamespaces` and the instances each namespace's
activation adds (the scoped instance entries, compared by the script with the dumped scoped rows).
-/
import Lean
import LP.Common
open Lean Meta

namespace LP.V

abbrev VM := StateT H.Memo IO
abbrev Fields := List (String × Json)

def obj (fs : List (String × Json)) : Json := Json.mkObj fs

/-- A name: `{"N": [components]}`. -/
def N (n : Name) : Json :=
  obj [("N", Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null))]

def Ns (ns : Array Name) : Json := Json.arr (ns.map N)
def Nl (ns : List Name) : Json := Ns ns.toArray
def nat (n : Nat) : Json := toJson n
def nats (a : Array Nat) : Json := Json.arr (a.map toJson)
def str (s : String) : Json := Json.str s
def bool (b : Bool) : Json := Json.bool b
def optN : Option Name → Json | some n => N n | none => Json.null
def optS : Option String → Json | some s => str s | none => Json.null

/-- An expression: `{"E": <full structural hash, hex>}`. -/
def E (e : Expr) : VM Json := do
  let m ← get
  let ((h, _, _), m') := (H.hexpr e).run m
  set m'
  return obj [("E", str (H.hex h))]

def optE : Option Expr → VM Json
  | some e => E e
  | none => pure Json.null

/-- `Lean.Literal`. -/
def litJ : Literal → Json
  | .natVal n => obj [("natVal", str (toString n))]
  | .strVal s => obj [("strVal", str s)]

/-- `Lean.Meta.DiscrTree.Key` (`Lean/Meta/DiscrTree/Types.lean:36-46`). -/
def keyJ : DiscrTree.Key → Json
  | .const n a => obj [("const", obj [("name", N n), ("arity", nat a)])]
  | .fvar f a => obj [("fvar", obj [("id", N f.name), ("arity", nat a)])]
  | .lit l => obj [("lit", litJ l)]
  | .star => str "star"
  | .other => str "other"
  | .arrow => str "arrow"
  | .proj s i a => obj [("proj", obj [("struct", N s), ("idx", nat i), ("arity", nat a)])]

def keysJ (ks : Array DiscrTree.Key) : Json := Json.arr (ks.map keyJ)

/-- `ScopedEnvExtension.Entry` (`Lean/ScopedEnvExtension.lean:17-19`). -/
def scopeJ : ScopedEnvExtension.Entry α → Fields × α
  | .global a => ([("scope", str "global")], a)
  | .scoped ns a => ([("scope", str "scoped"), ("ns", N ns)], a)

/-- `Lean.DataValue` (`Lean/Data/KVMap.lean`). -/
def dataJ : DataValue → Json
  | .ofString s => obj [("string", str s)]
  | .ofBool b => obj [("bool", bool b)]
  | .ofName n => obj [("name", N n)]
  | .ofNat n => obj [("nat", nat n)]
  | .ofInt i => obj [("int", str (toString i))]
  | .ofSyntax s => obj [("syntax", str (toString s))]

def biJ : BinderInfo → Json
  | .default => str "default" | .implicit => str "implicit"
  | .strictImplicit => str "strictImplicit" | .instImplicit => str "instImplicit"

def reducJ : ReducibilityStatus → Json
  | .reducible => str "reducible" | .semireducible => str "semireducible"
  | .irreducible => str "irreducible" | .implicitReducible => str "implicitReducible"
  | .instanceReducible => str "instanceReducible"

def attrKindJ : AttributeKind → Json
  | .global => str "global" | .local => str "local" | .scoped => str "scoped"

def constKindJ : ConstantKind → Json
  | .defn => str "defn" | .thm => str "thm" | .axiom => str "axiom" | .opaque => str "opaque"
  | .quot => str "quot" | .induct => str "induct" | .ctor => str "ctor" | .recursor => str "recursor"

def posJ (p : Position) : Json := obj [("line", nat p.line), ("column", nat p.column)]

/-- `DeclarationRange` (`Lean/Data/DeclarationRange.lean:22-31`). -/
def rangeJ (r : DeclarationRange) : Json :=
  obj [("pos", posJ r.pos), ("charUtf16", nat r.charUtf16), ("endPos", posJ r.endPos),
       ("endCharUtf16", nat r.endCharUtf16)]

/-- `Elab.FixedParamPerms` (`Lean/Elab/PreDefinition/FixedParams.lean`). -/
def fixedPermsJ (p : Elab.FixedParamPerms) : Json :=
  obj [("numFixed", nat p.numFixed),
       ("perms", Json.arr (p.perms.map fun a => Json.arr (a.map fun o => match o with
          | some k => nat k
          | none => Json.null))),
       ("revDeps", Json.arr (p.revDeps.map fun a => Json.arr (a.map nats)))]

/-- `Lean.Meta.Origin` (`Lean/Meta/Tactic/Simp/SimpTheorems.lean:72-90`). -/
def originJ : Origin → Json
  | .decl n post inv => obj [("decl", obj [("name", N n), ("post", bool post), ("inv", bool inv)])]
  | .fvar f => obj [("fvar", N f.name)]
  | .stx id ref => obj [("stx", obj [("id", N id), ("ref", str (toString ref))])]
  | .other n => obj [("other", N n)]

/-- `SimpEntry` / `SimpTheorem` (`SimpTheorems.lean:158-200,564-567`). -/
def simpEntryJ : SimpEntry → VM Json
  | .thm t => do
    return obj [("thm", obj [("keys", keysJ t.keys), ("levelParams", Ns t.levelParams),
      ("proof", ← E t.proof), ("priority", nat t.priority), ("post", bool t.post), ("perm", bool t.perm),
      ("origin", originJ t.origin), ("rfl", bool t.rfl), ("backwardRfl", bool t.backwardRfl)])]
  | .toUnfold n => return obj [("toUnfold", N n)]
  | .toUnfoldThms n ts => return obj [("toUnfoldThms", obj [("name", N n), ("thms", Ns ts)])]

/-- `RecommendedSpelling` (`Lean/Parser/Term/Doc.lean:20-27`). -/
def spellingJ (r : Parser.Term.Doc.RecommendedSpelling) : Json :=
  obj [("notation", str r.«notation»), ("recommendedSpelling", str r.recommendedSpelling),
       ("additionalInformation", optS r.additionalInformation?)]

/-- `ExternEntry` (`Lean/Compiler/ExternAttr.lean:19-24`). -/
def externJ : ExternEntry → Json
  | .adhoc b => obj [("adhoc", N b)]
  | .inline b p => obj [("inline", obj [("backend", N b), ("pattern", str p)])]
  | .standard b f => obj [("standard", obj [("backend", N b), ("fn", str f)])]
  | .opaque => str "opaque"

/-- One serializer: the table it fills, the extension (registered name, or the user name of a
private one), and the fields of one entry. -/
structure Spec where
  table : String
  ext : Name
  ser : Environment → EnvExtensionEntry → VM Fields

unsafe def spec (α : Type) (table : String) (ext : Name) (f : Environment → α → VM Fields) : Spec :=
  { table, ext, ser := fun env e => f env (unsafeCast e) }

unsafe def tag (table : String) (ext : Name) : Spec :=
  spec Name table ext fun _ n => pure [("name", N n)]

unsafe def pairNames (table : String) (ext : Name) (k1 k2 : String) : Spec :=
  spec (Name × Name) table ext fun _ (a, b) => pure [(k1, N a), (k2, N b)]

unsafe def nameArray (table : String) (ext : Name) (k1 k2 : String) : Spec :=
  spec (Name × Array Name) table ext fun _ (a, bs) => pure [(k1, N a), (k2, Ns bs)]

unsafe def nameKeys (table : String) (ext : Name) : Spec :=
  spec (ScopedEnvExtension.Entry (Name × Array DiscrTree.Key)) table ext fun _ e =>
    let (sc, (n, ks)) := scopeJ e
    pure (sc ++ [("name", N n), ("keys", keysJ ks)])

/-- `KeyedDeclsAttribute` (`Lean/KeyedDeclsAttribute.lean:57,82`). -/
unsafe def keyed (table : String) (ext : Name) : Spec :=
  spec (ScopedEnvExtension.Entry KeyedDeclsAttribute.OLeanEntry) table ext fun _ e =>
    let (sc, a) := scopeJ e
    pure (sc ++ [("key", N a.key), ("declName", N a.declName)])

def congrArgKindJ : CongrArgKind → Json
  | .fixed => str "fixed" | .fixedNoParam => str "fixedNoParam" | .eq => str "eq"
  | .cast => str "cast" | .heq => str "heq" | .subsingletonInst => str "subsingletonInst"

def funIndParamKindJ : FunIndParamKind → Json
  | .dropped => str "dropped" | .param => str "param" | .target => str "target"

def fixpointTypeJ : Elab.PartialFixpointType → Json
  | .partialFixpoint => str "partialFixpoint"
  | .coinductiveFixpoint => str "coinductiveFixpoint"
  | .inductiveFixpoint => str "inductiveFixpoint"

/-- The serializers of the extension tables (the simp and simproc sets come from the registries). -/
unsafe def specs : Array Spec := #[
  tag "protected" `Lean.protectedExt,
  spec Name "namespace" `Lean.namespacesExt fun _ n => pure [("name", N n)],
  pairNames "alias" `Lean.aliasExtension "alias" "target",
  -- `MapDeclarationExtension ConstantKind` (`Lean/OriginalConstKind.lean:16`)
  spec (Name × ConstantKind) "original_const_kind" `Lean.privateConstKindsExt fun _ (n, k) =>
    pure [("name", N n), ("kind", constKindJ k)],
  -- `Lean/ReducibilityAttrs.lean:51,72`
  spec (Name × ReducibilityStatus) "reducibility" `reducibilityCore fun _ (n, s) =>
    pure [("ext", str "core"), ("scope", str "global"), ("name", N n), ("status", reducJ s)],
  spec (ScopedEnvExtension.Entry (Name × ReducibilityStatus)) "reducibility" `reducibilityExtra fun _ e =>
    let (sc, (n, s)) := scopeJ e
    pure ([("ext", str "extra")] ++ sc ++ [("name", N n), ("status", reducJ s)]),
  -- `ClassEntry` (`Lean/Class.lean:14-24`)
  spec ClassEntry "class" `Lean.classExtension fun _ c =>
    pure [("name", N c.name), ("outParams", nats c.outParams), ("outLevelParams", nats c.outLevelParams)],
  -- `InstanceEntry` (`Lean/Meta/Instances.lean:52-64`)
  spec (ScopedEnvExtension.Entry InstanceEntry) "instance" `Lean.Meta.instanceExtension fun _ e => do
    let (sc, a) := scopeJ e
    return sc ++ [("globalName", optN a.globalName?), ("val", ← E a.val), ("priority", nat a.priority),
      ("synthOrder", nats a.synthOrder), ("attrKind", attrKindJ a.attrKind), ("keys", keysJ a.keys)],
  -- `DefaultInstanceEntry` (`Instances.lean:472-476`)
  spec DefaultInstanceEntry "default_instance" `Lean.Meta.defaultInstanceExtension fun _ d =>
    pure [("className", N d.className), ("instanceName", N d.instanceName), ("priority", nat d.priority)],
  -- `StructureInfo` / `StructureFieldInfo` / `StructureParentInfo` (`Lean/Structure.lean:26-71`)
  spec StructureInfo "structure" `Lean.structureExt fun _ s => do
    let fields ← s.fieldInfo.mapM fun f => do
      return obj [("fieldName", N f.fieldName), ("projFn", N f.projFn), ("subobject", optN f.subobject?),
        ("binderInfo", biJ f.binderInfo), ("autoParam", ← optE f.autoParam?)]
    let parents := s.parentInfo.map fun p =>
      obj [("structName", N p.structName), ("subobject", bool p.subobject), ("projFn", N p.projFn)]
    return [("name", N s.structName), ("fieldNames", Ns s.fieldNames), ("fieldInfo", Json.arr fields),
      ("parentInfo", Json.arr parents)],
  -- `ProjectionFunctionInfo` (`Lean/ProjFns.lean:13-24`)
  spec (Name × ProjectionFunctionInfo) "projection_fn" `Lean.projectionFnInfoExt fun _ (n, p) =>
    pure [("name", N n), ("ctorName", N p.ctorName), ("numParams", nat p.numParams), ("i", nat p.i),
      ("fromClass", bool p.fromClass)],
  -- `AuxParentProjectionInfo` (`Lean/ProjFns.lean:60-70`)
  spec (Name × AuxParentProjectionInfo) "aux_parent_proj" `Lean.auxParentProjInfoExt fun _ (n, p) =>
    pure [("name", N n), ("numParams", nat p.numParams), ("fromClass", bool p.fromClass)],
  tag "aux_recursor" `Lean.auxRecExt,
  tag "sparse_cases_on" `Lean.sparseCasesOnExt,
  -- `SparseCasesOnInfo` (`Lean/Meta/Constructions/SparseCasesOn.lean:20-31`)
  spec (Name × SparseCasesOnInfo) "sparse_cases_on_info" `Lean.Meta.sparseCasesOnInfoExt fun _ (n, s) =>
    pure [("name", N n), ("indName", N s.indName), ("majorPos", nat s.majorPos), ("arity", nat s.arity),
      ("insterestingCtors", Ns s.insterestingCtors)],
  -- `NoConfusionInfo` (`Lean/AuxRecursor.lean:60-80`)
  spec (Name × NoConfusionInfo) "no_confusion" `Lean.noConfusionExt fun _ (n, c) =>
    let info := match c with
      | .regular a l r => obj [("regular", obj [("arity", nat a), ("lhs", nat l), ("rhs", nat r)])]
      | .perCtor a f => obj [("perCtor", obj [("arity", nat a), ("fields", nat f)])]
    pure [("name", N n), ("info", info)],
  tag "rec_ext" `recExt,
  tag "matcher_like" `Lean.Meta.matcherLikeExt,
  -- `Match.Extension.Entry` / `MatcherInfo` (`Lean/Meta/Match/MatcherInfo.lean:16-72,112`); the
  -- overlap map is a hash map: written sorted by key, each set ascending
  spec Match.Extension.Entry "matcher" `Lean.Meta.Match.Extension.extension fun _ e =>
    let m := e.info
    let ov := (m.overlaps.map.toList.toArray.qsort (fun a b => a.1 < b.1)).map fun (a, s) =>
      Json.arr #[nat a, nats s.toList.toArray]
    pure [("name", N e.name), ("numParams", nat m.numParams), ("numDiscrs", nat m.numDiscrs),
      ("altInfos", Json.arr (m.altInfos.map fun a => obj [("numFields", nat a.numFields),
        ("numOverlaps", nat a.numOverlaps), ("hasUnitThunk", bool a.hasUnitThunk)])),
      ("uElimPos", match m.uElimPos? with | some p => nat p | none => Json.null),
      ("discrInfos", Json.arr (m.discrInfos.map fun d => obj [("hName", optN d.hName?)])),
      ("overlaps", Json.arr ov)],
  -- `Structural.EqnInfo` (`Lean/Elab/PreDefinition/Structural/Eqns.lean:18-24`)
  spec (Name × Elab.Structural.EqnInfo) "structural_eqn_info" `Lean.Elab.Structural.eqnInfoExt fun _ (n, q) => do
    return [("name", N n), ("declName", N q.declName), ("levelParams", Nl q.levelParams),
      ("type", ← E q.type), ("value", ← E q.value), ("recArgPos", nat q.recArgPos),
      ("declNames", Ns q.declNames), ("fixedParamPerms", fixedPermsJ q.fixedParamPerms)],
  -- `WF.EqnInfo` (`Lean/Elab/PreDefinition/WF/Eqns.lean:15-24`)
  spec (Name × Elab.WF.EqnInfo) "wf_eqn_info" `Lean.Elab.WF.eqnInfoExt fun _ (n, q) => do
    return [("name", N n), ("declName", N q.declName), ("levelParams", Nl q.levelParams),
      ("type", ← E q.type), ("value", ← E q.value), ("declNames", Ns q.declNames),
      ("declNameNonRec", N q.declNameNonRec),
      ("argsPacker", obj [("varNamess", Json.arr (q.argsPacker.varNamess.map Ns))]),
      ("fixedParamPerms", fixedPermsJ q.fixedParamPerms)],
  -- `PartialFixpoint.EqnInfo` (`Lean/Elab/PreDefinition/PartialFixpoint/Eqns.lean:17-28`)
  spec (Name × Elab.PartialFixpoint.EqnInfo) "partial_fixpoint_eqn_info" `Lean.Elab.PartialFixpoint.eqnInfoExt fun _ (n, q) => do
    return [("name", N n), ("declName", N q.declName), ("levelParams", Nl q.levelParams),
      ("type", ← E q.type), ("value", ← E q.value), ("declNames", Ns q.declNames),
      ("declNameNonRec", N q.declNameNonRec), ("fixedParamPerms", fixedPermsJ q.fixedParamPerms),
      ("fixpointType", Json.arr (q.fixpointType.map fixpointTypeJ)), ("fixEq", optN q.fixEq?)],
  spec (Name × Nat) "structural_rec_arg_pos" `Lean.Meta.structuralRecArgPosExt fun _ (n, p) =>
    pure [("name", N n), ("argPos", nat p)],
  -- `Lean/Meta/Eqns.lean:49`
  spec (Name × Array (Name × DataValue)) "eqn_options" `Lean.Meta.eqnOptionsExt fun _ (n, os) =>
    pure [("name", N n), ("options", Json.arr (os.map fun (o, v) => Json.arr #[N o, dataJ v]))],
  -- `SimpCongrTheorem` (`Lean/Meta/Tactic/Simp/SimpCongrTheorems.lean:15-23`)
  spec (ScopedEnvExtension.Entry SimpCongrTheorem) "congr" `Lean.Meta.congrExtension fun _ e =>
    let (sc, c) := scopeJ e
    pure (sc ++ [("theoremName", N c.theoremName), ("funName", N c.funName),
      ("hypothesesPos", nats c.hypothesesPos), ("priority", nat c.priority)]),
  -- `SimprocDecl` (`Lean/Meta/Tactic/Simp/Simproc.lean:36-40`)
  spec Simp.SimprocDecl "simproc_decl" `Lean.Meta.Simp.simprocDeclExt fun _ d =>
    pure [("declName", N d.declName), ("keys", keysJ d.keys)],
  -- `ExtTheorem` (`Lean/Meta/Tactic/Ext.lean:15-25`)
  spec (ScopedEnvExtension.Entry Ext.ExtTheorem) "ext" `Lean.Meta.Ext.extExtension fun _ e =>
    let (sc, t) := scopeJ e
    pure (sc ++ [("declName", N t.declName), ("priority", nat t.priority), ("keys", keysJ t.keys)]),
  nameKeys "refl" `Lean.Meta.Rfl.reflExt,
  nameKeys "symm" `Lean.Meta.Symm.symmExt,
  tag "defeq" `Lean.defeqAttr,
  tag "backward_defeq" `Lean.backwardDefeqAttr,
  tag "elab_as_elim" `Lean.Elab.Term.elabAsElim,
  tag "elab_without_expected_type" `Lean.Elab.Term.elabWithoutExpectedTypeAttr,
  tag "match_pattern" `Lean.matchPatternAttr,
  tag "coe_decl" `Lean.Meta.coeDeclAttr,
  -- `CoeFnInfo` (`Lean/Meta/CoeAttr.lean:29-45`)
  spec (ScopedEnvExtension.Entry (Name × CoeFnInfo)) "coe" `Lean.Meta.coeExt fun _ e =>
    let (sc, (n, c)) := scopeJ e
    let ty := match c.type with | .coe => "coe" | .coeFun => "coeFun" | .coeSort => "coeSort"
    pure (sc ++ [("name", N n), ("numArgs", nat c.numArgs), ("coercee", nat c.coercee), ("type", str ty)]),
  -- `CustomEliminator` (`Lean/Meta/Tactic/ElimInfo.lean:135-140`)
  spec (ScopedEnvExtension.Entry CustomEliminator) "custom_eliminator" `Lean.Meta.customEliminatorExt fun _ e =>
    let (sc, c) := scopeJ e
    pure (sc ++ [("induction", bool c.induction), ("typeNames", Ns c.typeNames), ("elimName", N c.elimName)]),
  -- `DeprecationEntry` (`Lean/Linter/Deprecated.lean:42-50`)
  spec (Name × Linter.DeprecationEntry) "deprecated" `Lean.Linter.deprecatedAttr fun _ (n, d) =>
    pure [("name", N n), ("newName", optN d.newName?), ("text", optS d.text?), ("since", optS d.since?)],
  -- `UnificationHintEntry` (`Lean/Meta/UnificationHint.lean:17-20`)
  spec (ScopedEnvExtension.Entry UnificationHintEntry) "unification_hint" `Lean.Meta.unificationHintExtension fun _ e =>
    let (sc, u) := scopeJ e
    pure (sc ++ [("keys", keysJ u.keys), ("val", N u.val)]),
  spec (Name × Nat) "recursor" `Lean.Meta.recursorAttribute fun _ (n, p) =>
    pure [("name", N n), ("majorPos", nat p)],
  keyed "macro" `Lean.Elab.macroAttribute,
  keyed "app_unexpander" `Lean.PrettyPrinter.Delaborator.appUnexpanderAttribute,
  keyed "delab" `Lean.PrettyPrinter.Delaborator.delabAttribute,
  -- `DeclarationRanges` (`Lean/Data/DeclarationRange.lean:33-41`)
  spec (Name × DeclarationRanges) "decl_range" `Lean.declRangeExt fun _ (n, r) =>
    pure [("name", N n), ("range", rangeJ r.range), ("selectionRange", rangeJ r.selectionRange)],
  spec (Name × String) "doc_string" `Lean.docStringExt fun _ (n, d) =>
    pure [("name", N n), ("doc", str d)],
  pairNames "inherit_doc" `Lean.inheritDocStringExt "name" "target",
  -- `ModuleDoc` (`Lean/DocString/Extension.lean:239-243`)
  spec ModuleDoc "module_doc" `Lean.moduleDocExt fun _ d =>
    pure [("doc", str d.doc), ("declarationRange", rangeJ d.declarationRange)],
  tag "pp_using_anonymous_constructor" `Lean.ppUsingAnonymousConstructorAttr,
  tag "pp_nodot" `Lean.ppNoDotAttr,
  tag "meta" `Lean.metaExt,
  nameArray "identifier_suggest_incorrect_to_existing" `Lean.identifierSuggestForAttr.incorrectToExisting "incorrect" "existing",
  nameArray "identifier_suggest_existing_to_incorrect" `Lean.identifierSuggestForAttr.existingToIncorrect "existing" "incorrect",
  -- `DeprecatedArgEntry` (`Lean/Elab/DeprecatedArg.lean:25-33`)
  spec Elab.DeprecatedArgEntry "deprecated_arg" `Lean.Elab.deprecatedArgExt fun _ e =>
    pure [("declName", N e.declName), ("oldArg", N e.oldArg), ("newArg", optN e.newArg?),
      ("text", optS e.text?), ("since", optS e.since?)],
  -- `SyntaxDeprecationEntry` (`Lean/Elab/DeprecatedSyntax/Basic.lean:29-35`)
  spec Elab.SyntaxDeprecationEntry "deprecated_syntax" `Lean.Elab.deprecatedSyntaxExt fun _ e =>
    pure [("kind", N e.kind), ("text", optS e.text?), ("since", optS e.since?)],
  spec (Name × Option Name) "deprecated_syntax_replacement" `Lean.Elab.deprecatedSyntaxReplacementExt fun _ (n, d) =>
    pure [("kind", N n), ("declName", optN d)],
  -- `Option DeprecatedModuleEntry` (`Lean/DeprecatedModule.lean:16-25`)
  spec (Option DeprecatedModuleEntry) "deprecated_module" `Lean.deprecatedModuleExt fun _ e =>
    pure [("deprecated", bool e.isSome), ("message", optS (e.bind (·.message?))),
      ("since", optS (e.bind (·.since?)))],
  nameArray "exported_axioms" `Lean.exportedAxiomsExt "name" "axioms",
  -- `AttributeExtensionOLeanEntry` (`Lean/Attributes.lean:459-463`)
  spec AttributeExtensionOLeanEntry "attribute" `Lean.attributeExtension fun _ e =>
    pure [("builderId", N e.builderId), ("ref", N e.ref), ("args", Json.arr (e.args.toArray.map dataJ))],
  tag "completion_black_list" `Lean.Meta.completionBlackListExt,
  -- `VersoDocString`, rendered as `findSimpleDocString?` renders it (default options)
  spec (Name × VersoDocString) "verso_doc_string" `Lean.versoDocStringExt fun env (n, v) => do
    let md ← Doc.runMarkdown env (Doc.MarkdownM.run' (Doc.ToMarkdown.toMarkdown v))
    return [("name", N n), ("markdown", str md)],
  spec (Name × Array Parser.Term.Doc.RecommendedSpelling) "recommended_spelling_by_name"
      `Lean.Parser.Term.Doc.recommendedSpellingByNameExt fun _ (n, rs) =>
    pure [("name", N n), ("spellings", Json.arr (rs.map spellingJ))],
  spec Parser.Term.Doc.RecommendedSpelling "recommended_spelling" `Lean.Parser.Term.Doc.recommendedSpellingExt fun _ r =>
    pure [("spelling", spellingJ r)],
  pairNames "tactic_alternative" `Lean.Parser.Tactic.Doc.tacticAlternativeExt "tactic" "canonical",
  pairNames "tactic_tag" `Lean.Parser.Tactic.Doc.tacticTagExt "tactic" "tag",
  spec (Name × Array String) "tactic_doc_ext" `Lean.Parser.Tactic.Doc.tacticDocExtExt fun _ (n, ss) =>
    pure [("tactic", N n), ("extensions", Json.arr (ss.map str))],
  spec (Name × String) "tactic_name" `Lean.Parser.Tactic.Doc.tacticNameExt fun _ (n, t) =>
    pure [("tactic", N n), ("name", str t)],
  tag "noncomputable" `Lean.noncomputableExt,
  -- `ExternAttrData` (`Lean/Compiler/ExternAttr.lean:26-28`)
  spec (Name × ExternAttrData) "extern" `Lean.externAttr fun _ (n, d) =>
    pure [("name", N n), ("entries", Json.arr (d.entries.toArray.map externJ))],
  pairNames "implemented_by" `Lean.Compiler.implementedByAttr "name" "impl",
  -- GK-8 round 2: `Lean/Meta/CongrTheorems.lean:16-40,403`
  spec (Name × Array CongrArgKind) "congr_kinds" `Lean.Meta.congrKindsExt fun _ (n, ks) =>
    pure [("name", N n), ("kinds", Json.arr (ks.map congrArgKindJ))],
  -- `FunIndInfo` (`Lean/Meta/Tactic/FunIndInfo.lean:23-46`)
  spec (Name × FunIndInfo) "fun_ind_info" `Lean.Meta.funIndInfoExt fun _ (n, f) =>
    pure [("name", N n), ("funName", N f.funName), ("funIndName", N f.funIndName),
      ("levelMask", Json.arr (f.levelMask.map bool)), ("params", Json.arr (f.params.map funIndParamKindJ))],
  -- `Lean/Elab/Tactic/Monotonicity.lean:29`
  nameKeys "monotone" `Lean.Meta.Monotonicity.monotoneExt,
  -- `MethodSpecsAttrData` (`Lean/Meta/MethodSpecs.lean:89-93,115`)
  spec (Name × MethodSpecsAttrData) "method_specs" `Lean.methodSpecsAttr fun _ (n, d) =>
    pure [("name", N n), ("clsName", N d.clsName), ("privateSpecs", bool d.privateSpecs)]
]

/-- A simp set's serializer (`SimpExtension`'s entries `ScopedEnvExtension.Entry SimpEntry`,
`SimpTheorems.lean:865`); `set` is the extension's registered name. -/
unsafe def simpSpec (ext : Name) : Spec :=
  spec (ScopedEnvExtension.Entry SimpEntry) "simp" ext fun _ e => do
    let (sc, a) := scopeJ e
    return [("set", N ext)] ++ sc ++ [("entry", ← simpEntryJ a)]

/-- A simproc set's serializer (entries `ScopedEnvExtension.Entry SimprocOLeanEntry`,
`Lean/Meta/Tactic/Simp/Types.lean:398`, `Simproc.lean:121`). -/
unsafe def simprocSpec (ext : Name) : Spec :=
  spec (ScopedEnvExtension.Entry Simp.SimprocOLeanEntry) "simproc" ext fun _ e =>
    let (sc, a) := scopeJ e
    pure ([("set", N ext)] ++ sc ++ [("declName", N a.declName), ("post", bool a.post), ("keys", keysJ a.keys)])

/-- The simp and simproc sets: Lean's registries (`simpExtensionMapRef`, `SimpTheorems.lean:899`;
`simprocExtensionMapRef`, `Simproc.lean:368`) and the `norm_cast` sets made with `mkSimpExt`
outside the registry (`Lean/Meta/Tactic/NormCast.lean:98,114`). -/
unsafe def registrySpecs : IO (Array Spec) := do
  let mut out : Array Spec := #[]
  let mut seen : NameSet := {}
  for (_, e) in (← simpExtensionMapRef.get).toList do
    unless seen.contains e.ext.name do
      seen := seen.insert e.ext.name
      out := out.push (simpSpec e.ext.name)
  for e in #[NormCast.pushCastExt, NormCast.normCastExt.up, NormCast.normCastExt.down, NormCast.normCastExt.squash] do
    unless seen.contains e.ext.name do
      seen := seen.insert e.ext.name
      out := out.push (simpSpec e.ext.name)
  for (_, e) in (← Simp.simprocExtensionMapRef.get).toList do
    unless seen.contains e.ext.name do
      seen := seen.insert e.ext.name
      out := out.push (simprocSpec e.ext.name)
  return out

/-- The module data parts of module `m` at `level` (the last part read is the level's). -/
def levelPart (m : Name) (isModule : Bool) (level : OLeanLevel) : IO ModuleData := do
  let f ← findOLean m
  if !isModule then
    return (← readModuleData f).1
  let fnames := match level with
    | .exported => #[f]
    | .server => #[f, OLeanLevel.server.adjustFileName f]
    | .private => #[f, OLeanLevel.server.adjustFileName f, OLeanLevel.private.adjustFileName f]
  let parts ← readModuleDataParts fnames
  match parts.back? with
  | some (d, _) => return d
  | none => throw (IO.userError s!"no part read for {m}")

def kindJ : ConstantInfo → Json
  | .axiomInfo _ => str "axiom" | .defnInfo _ => str "defn" | .thmInfo _ => str "thm"
  | .opaqueInfo _ => str "opaque" | .quotInfo _ => str "quot" | .inductInfo _ => str "induct"
  | .ctorInfo _ => str "ctor" | .recInfo _ => str "rec"

/-- Write the values of every table at `level` (see the module doc). -/
unsafe def valuesModeU (level : OLeanLevel) (roots : Array Name) (modulesFile : Option System.FilePath)
    (outDir : System.FilePath) : IO UInt32 := do
  enableInitializersExecution
  let imports ← match level, modulesFile with
    | .private, _ => pure (roots.map fun r => ({ module := r } : Import))
    | _, some f => do
      let ls ← IO.FS.lines f
      pure <| (ls.filter (!·.isEmpty)).map fun l => ({ module := nameOfKey l, isExported := true } : Import)
    | _, none => throw (IO.userError "--modules FILE (modules.txt of the private run) is required at the exported and server levels")
  let env ← importModules imports {} (loadExts := true) (level := level)
  let all := specs ++ (← registrySpecs)
  let lvl := levelName level
  IO.FS.createDirAll outDir
  let outPath := outDir / s!"values.{lvl}.jsonl"
  let tmp : System.FilePath := outPath.toString ++ s!".tmp{← IO.Process.getPID}"
  let h ← IO.FS.Handle.mk tmp .write
  let mut unread : Std.HashMap Name Nat := {}
  let mut nRecords : Nat := 0
  let mut perTable : Std.HashMap String Nat := {}
  for i in [0:env.header.moduleNames.size] do
    let m := env.header.moduleNames[i]!
    let isModule := env.header.moduleData[i]!.isModule
    let data ← levelPart m isModule level
    let mj := N m
    let emit (table : String) (fs : Fields) : IO Unit :=
      h.putStrLn s!"{table}\t{(obj fs).compress}"
    -- the module list and its imports (table `module`)
    emit "module" [("module", mj), ("idx", nat i), ("isModule", bool data.isModule),
      ("imports", Json.arr (data.imports.map fun imp => obj [("module", N imp.module),
        ("public", bool imp.isExported), ("meta", bool imp.isMeta), ("all", bool imp.importAll)]))]
    -- the constants of the part (table `constant`): name and the kind of the part's own copy, by
    -- position (a theorem realized in several modules is an axiom in a module whose copy hides the
    -- value; check_table_values.py resolves a name held by several modules by Lean's rule)
    for hk : k in [0:data.constNames.size] do
      let n := data.constNames[k]
      let kind := match data.constants[k]? with | some ci => kindJ ci | none => Json.null
      emit "constant" [("module", mj), ("pos", nat k), ("name", N n), ("kind", kind)]
    let mut memo : H.Memo := {}
    for (extName, entries) in data.entries do
      if entries.isEmpty then continue
      let some sp := all.find? (fun s => s.ext == extName || privateToUserName extName == s.ext)
        | unread := unread.insert extName (unread.getD extName 0 + entries.size)
      for hk : k in [0:entries.size] do
        let (fs, memo') ← (sp.ser env entries[k]).run memo
        memo := memo'
        emit sp.table ([("module", mj), ("pos", nat k)] ++ fs)
        nRecords := nRecords + 1
        perTable := perTable.insert sp.table (perTable.getD sp.table 0 + 1)
  h.flush
  IO.FS.rename tmp outPath
  -- the state route: the namespace set through the public accessor (`Environment.getNamespaces`,
  -- `Lean/Namespace.lean:62-66`), and every namespace activated for the instance extension
  -- (`ScopedEnvExtension.activateScoped`, `Lean/ScopedEnvExtension.lean:305`): the instances it adds
  -- to the state (`Meta.Instances.instanceNames`, `Lean/Meta/Instances.lean:80`)
  let nss := (env.getNamespaces.fold (init := #[]) fun a n => a.push n).qsort Name.quickLt
  let base := Meta.instanceExtension.getState env
  let mut stateLines : Array String := nss.map fun n => (obj [("kind", str "namespace"), ("name", N n)]).compress
  let mut nScoped := 0
  for ns in nss do
    let env' := Meta.instanceExtension.activateScoped env ns
    let st := Meta.instanceExtension.getState env'
    -- activation adds through `addEntry`: the new names are in the map's `added` part
    let added := (st.instanceNames.added.toList.filter fun (n, _) => !base.instanceNames.contains n).toArray.qsort
      (fun a b => Name.quickLt a.1 b.1)
    for (n, e) in added do
      nScoped := nScoped + 1
      stateLines := stateLines.push (obj [("kind", str "scoped_instance"), ("ns", N ns), ("name", N n),
        ("priority", nat e.priority), ("attrKind", attrKindJ e.attrKind)]).compress
  writeLines (outDir / s!"state.{lvl}.jsonl") stateLines
  IO.println s!"STATE\tlevel={lvl}\tnamespaces={nss.size}\tscoped_instances={nScoped}"
  let unreadRows := unread.toArray.qsort (fun a b => a.1.toString < b.1.toString) |>.map fun (n, c) =>
    s!"{nameKey n}\t{c}"
  writeLines (outDir / s!"values.{lvl}.unread.tsv") (#["extension\tentries"] ++ unreadRows)
  let tabs := perTable.toArray.qsort (fun a b => a.1 < b.1) |>.map fun (t, c) => s!"{t}={c}"
  IO.println s!"VALUES\tlevel={lvl}\troot={roots}\tmodules={env.header.moduleNames.size}\trecords={nRecords}\tunread_extensions={unread.size}\t{"\t".intercalate tabs.toList}"
  return 0

@[implemented_by valuesModeU]
opaque valuesMode (level : OLeanLevel) (roots : Array Name) (modulesFile : Option System.FilePath)
    (outDir : System.FilePath) : IO UInt32

end LP.V
