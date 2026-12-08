/-
LD.Tables: the elaborator tables LIB-2 to LIB-14 of the plan (`PLAN-elab-core.md`, D7), per module,
read from the module entries of each environment extension at the level the environment was
imported with (`PersistentEnvExtension.getModuleEntries`, `Lean/Environment.lean:2011`).

Every record has `module` (name index) and `pos` (the entry's position among the module's entries
of that extension, i.e. Lean's own order). The record shapes are documented in `RECORDS.md`;
each table's source extension and entry type are named at its dumper below and in `TABLES`.
-/
import LD.Basic
open Lean Meta

namespace LD

/-- One table: its file name, the extension it reads (the `name` field Lean registers it under,
or the user name of a private one) and its per-module dumper. -/
structure Table where
  name : String
  ext : Name
  dump : Environment → Nat → Json → M Unit

/-- Records of one module for a table whose entries are plain names (a `TagDeclarationExtension`
or the `ext` of a `TagAttribute`; entries `Name`, `Lean/EnvExtension.lean`, `Lean/Attributes.lean:207`). -/
def tagTable (name : String) (ext : Name) : Table where
  name := name
  ext := ext
  dump env i mj := do
    let es ← moduleEntries Name ext env i
    for h : k in [0:es.size] do
      emit name [("module", mj), ("pos", jnat k), ("name", ← jn es[k])]

/-- Every record of `table` for module `i`, numbered by position. -/
def eachEntry (α : Type) (ext : Name) (env : Environment) (i : Nat) (f : Nat → α → M Unit) : M Unit := do
  let es ← moduleEntries α ext env i
  for h : k in [0:es.size] do f k es[k]

def noConfusionJson : NoConfusionInfo → Json
  | .regular a l r => Json.mkObj [("regular", Json.mkObj [("arity", jnat a), ("lhs", jnat l), ("rhs", jnat r)])]
  | .perCtor a f => Json.mkObj [("perCtor", Json.mkObj [("arity", jnat a), ("fields", jnat f)])]

def constantKindStr : ConstantKind → String
  | .defn => "defn" | .thm => "thm" | .axiom => "axiom" | .opaque => "opaque" | .quot => "quot"
  | .induct => "induct" | .ctor => "ctor" | .recursor => "recursor"

def positionJson (p : Position) : Json := Json.mkObj [("line", jnat p.line), ("column", jnat p.column)]

def declRangeJson (r : DeclarationRange) : Json :=
  Json.mkObj [("pos", positionJson r.pos), ("charUtf16", jnat r.charUtf16),
              ("endPos", positionJson r.endPos), ("endCharUtf16", jnat r.endCharUtf16)]

def fixedParamPermsJson (p : Elab.FixedParamPerms) : Json :=
  Json.mkObj [("numFixed", jnat p.numFixed),
    ("perms", Json.arr (p.perms.map fun perm => Json.arr (perm.map fun o => match o with
      | some n => jnat n
      | none => Json.null))),
    ("revDeps", Json.arr (p.revDeps.map fun a => Json.arr (a.map jnats)))]

def partialFixpointTypeStr : Elab.PartialFixpointType → String
  | .partialFixpoint => "partialFixpoint"
  | .coinductiveFixpoint => "coinductiveFixpoint"
  | .inductiveFixpoint => "inductiveFixpoint"

/-- `Lean.Meta.Origin` (`Lean/Meta/Tactic/Simp/SimpTheorems.lean:72`). -/
def originJson : Origin → M Json
  | .decl n post inv => return Json.mkObj [("decl", Json.mkObj [("name", ← jn n), ("post", jbool post), ("inv", jbool inv)])]
  | .fvar f => return Json.mkObj [("fvar", ← jn f.name)]
  | .stx id ref => return Json.mkObj [("stx", Json.mkObj [("id", ← jn id), ("ref", jstr (toString ref))])]
  | .other n => return Json.mkObj [("other", ← jn n)]

/-- `Lean.Meta.SimpEntry` (`Lean/Meta/Tactic/Simp/SimpTheorems.lean:564`) with its
`SimpTheorem` (`:158`). -/
def simpEntryJson : SimpEntry → M Json
  | .thm t => return Json.mkObj [("thm", Json.mkObj [
      ("keys", ← keysJson t.keys), ("levelParams", ← jns t.levelParams), ("proof", ← je t.proof),
      ("priority", jnat t.priority), ("post", jbool t.post), ("perm", jbool t.perm),
      ("origin", ← originJson t.origin), ("rfl", jbool t.rfl), ("backwardRfl", jbool t.backwardRfl)])]
  | .toUnfold n => return Json.mkObj [("toUnfold", ← jn n)]
  | .toUnfoldThms n ts => return Json.mkObj [("toUnfoldThms", Json.mkObj [("name", ← jn n), ("thms", ← jns ts)])]

/-- A table over a simp set's extension (`SimpExtension :=
SimpleScopedEnvExtension SimpEntry SimpTheorems`, `SimpTheorems.lean:865`; entries
`ScopedEnvExtension.Entry SimpEntry`). All simp sets share the file `simp`; `set` is the
extension's name. -/
def simpSetTable (ext : Name) : Table where
  name := "simp"
  ext := ext
  dump env i mj := eachEntry (ScopedEnvExtension.Entry SimpEntry) ext env i fun k e => do
    let (sc, a) ← scopeFields e
    emit "simp" ([("module", mj), ("pos", jnat k), ("set", ← jn ext)] ++ sc ++ [("entry", ← simpEntryJson a)])

/-- A table over a simproc attribute's extension (`SimprocExtension :=
ScopedEnvExtension SimprocOLeanEntry SimprocEntry Simprocs`, `Simproc.lean:121`; module entries
`Entry SimprocOLeanEntry`, `Lean/Meta/Tactic/Simp/Types.lean:398`). -/
def simprocSetTable (ext : Name) : Table where
  name := "simproc"
  ext := ext
  dump env i mj := eachEntry (ScopedEnvExtension.Entry Simp.SimprocOLeanEntry) ext env i fun k e => do
    let (sc, a) ← scopeFields e
    emit "simproc" ([("module", mj), ("pos", jnat k), ("set", ← jn ext)] ++ sc ++
      [("declName", ← jn a.declName), ("post", jbool a.post), ("keys", ← keysJson a.keys)])

/-- A table over a `KeyedDeclsAttribute` (`Lean/KeyedDeclsAttribute.lean:82`; its `ext` is a
`ScopedEnvExtension OLeanEntry …`, module entries `Entry OLeanEntry`, `:57`). -/
def keyedTable (name : String) (ext : Name) : Table where
  name := name
  ext := ext
  dump env i mj := eachEntry (ScopedEnvExtension.Entry KeyedDeclsAttribute.OLeanEntry) ext env i fun k e => do
    let (sc, a) ← scopeFields e
    emit name ([("module", mj), ("pos", jnat k)] ++ sc ++ [("key", ← jn a.key), ("declName", ← jn a.declName)])

/-- The fixed tables (the simp and simproc sets are added from Lean's registries, see
`Main.lean`). -/
def fixedTables : Array Table := #[
  -- LIB-2: names
  tagTable "protected" `Lean.protectedExt,
  { name := "namespace", ext := `Lean.namespacesExt   -- private; `PersistentEnvExtension Name Name State`, `Lean/Namespace.lean:23`
    dump := fun env i mj => eachEntry Name `Lean.namespacesExt env i fun k n => do
      emit "namespace" [("module", mj), ("pos", jnat k), ("name", ← jn n)] },
  { name := "alias", ext := `Lean.aliasExtension      -- `AliasEntry := Name × Name`, `Lean/ResolveName.lean:78,85`
    dump := fun env i mj => eachEntry (Name × Name) `Lean.aliasExtension env i fun k (a, t) => do
      emit "alias" [("module", mj), ("pos", jnat k), ("alias", ← jn a), ("target", ← jn t)] },
  { name := "original_const_kind", ext := `Lean.privateConstKindsExt  -- private; `MapDeclarationExtension ConstantKind`, `Lean/OriginalConstKind.lean:16`
    dump := fun env i mj => eachEntry (Name × ConstantKind) `Lean.privateConstKindsExt env i fun k (n, c) => do
      emit "original_const_kind" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("kind", jstr (constantKindStr c))] },
  -- LIB-3: reducibility (`Lean/ReducibilityAttrs.lean:51,72`)
  { name := "reducibility", ext := `reducibilityCore   -- `PersistentEnvExtension (Name × ReducibilityStatus) …`
    dump := fun env i mj => eachEntry (Name × ReducibilityStatus) `reducibilityCore env i fun k (n, s) => do
      emit "reducibility" [("module", mj), ("pos", jnat k), ("ext", jstr "core"), ("scope", jstr "global"),
        ("name", ← jn n), ("status", jstr (reducibilityStr s))] },
  { name := "reducibility", ext := `reducibilityExtra  -- `SimpleScopedEnvExtension (Name × ReducibilityStatus) …`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry (Name × ReducibilityStatus)) `reducibilityExtra env i fun k e => do
      let (sc, (n, s)) ← scopeFields e
      emit "reducibility" ([("module", mj), ("pos", jnat k), ("ext", jstr "extra")] ++ sc ++
        [("name", ← jn n), ("status", jstr (reducibilityStr s))]) },
  -- LIB-4: classes (`ClassEntry`, `Lean/Class.lean:14,70`)
  { name := "class", ext := `Lean.classExtension
    dump := fun env i mj => eachEntry ClassEntry `Lean.classExtension env i fun k c => do
      emit "class" [("module", mj), ("pos", jnat k), ("name", ← jn c.name), ("outParams", jnats c.outParams),
        ("outLevelParams", jnats c.outLevelParams)] },
  -- LIB-5: instances (`InstanceEntry`, `Lean/Meta/Instances.lean:52,172`)
  { name := "instance", ext := `Lean.Meta.instanceExtension
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry InstanceEntry) `Lean.Meta.instanceExtension env i fun k e => do
      let (sc, a) ← scopeFields e
      emit "instance" ([("module", mj), ("pos", jnat k)] ++ sc ++
        [("globalName", ← jopt jn a.globalName?), ("val", ← je a.val), ("priority", jnat a.priority),
         ("synthOrder", jnats a.synthOrder), ("attrKind", jstr (attrKindStr a.attrKind)),
         ("keys", ← keysJson a.keys)]) },
  -- LIB-6: default instances (`DefaultInstanceEntry`, `Instances.lean:472,490`)
  { name := "default_instance", ext := `Lean.Meta.defaultInstanceExtension
    dump := fun env i mj => eachEntry DefaultInstanceEntry `Lean.Meta.defaultInstanceExtension env i fun k d => do
      emit "default_instance" [("module", mj), ("pos", jnat k), ("className", ← jn d.className),
        ("instanceName", ← jn d.instanceName), ("priority", jnat d.priority)] },
  -- LIB-7: structures (`StructureInfo`, `Lean/Structure.lean:26-71,88`, private extension)
  { name := "structure", ext := `Lean.structureExt
    dump := fun env i mj => eachEntry StructureInfo `Lean.structureExt env i fun k s => do
      let fields ← s.fieldInfo.mapM fun f => return Json.mkObj [("fieldName", ← jn f.fieldName),
        ("projFn", ← jn f.projFn), ("subobject", ← jopt jn f.subobject?),
        ("binderInfo", jstr (binderInfoStr f.binderInfo)), ("autoParam", ← jopt je f.autoParam?)]
      let parents ← s.parentInfo.mapM fun p => return Json.mkObj [("structName", ← jn p.structName),
        ("subobject", jbool p.subobject), ("projFn", ← jn p.projFn)]
      emit "structure" [("module", mj), ("pos", jnat k), ("name", ← jn s.structName),
        ("fieldNames", ← jns s.fieldNames), ("fieldInfo", Json.arr fields), ("parentInfo", Json.arr parents)] },
  { name := "projection_fn", ext := `Lean.projectionFnInfoExt   -- `Lean/ProjFns.lean:19,30`
    dump := fun env i mj => eachEntry (Name × ProjectionFunctionInfo) `Lean.projectionFnInfoExt env i fun k (n, p) => do
      emit "projection_fn" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("ctorName", ← jn p.ctorName),
        ("numParams", jnat p.numParams), ("i", jnat p.i), ("fromClass", jbool p.fromClass)] },
  { name := "aux_parent_proj", ext := `Lean.auxParentProjInfoExt  -- `Lean/ProjFns.lean:67,74`
    dump := fun env i mj => eachEntry (Name × AuxParentProjectionInfo) `Lean.auxParentProjInfoExt env i fun k (n, p) => do
      emit "aux_parent_proj" [("module", mj), ("pos", jnat k), ("name", ← jn n),
        ("numParams", jnat p.numParams), ("fromClass", jbool p.fromClass)] },
  -- LIB-8: auxiliary recursors and companions (`Lean/AuxRecursor.lean:26,54,84`, `Lean/Meta/RecExt.lean:20`)
  tagTable "aux_recursor" `Lean.auxRecExt,
  tagTable "sparse_cases_on" `Lean.sparseCasesOnExt,
  { name := "sparse_cases_on_info", ext := `Lean.Meta.sparseCasesOnInfoExt  -- `Lean/Meta/Constructions/SparseCasesOn.lean:31,38`
    dump := fun env i mj => eachEntry (Name × SparseCasesOnInfo) `Lean.Meta.sparseCasesOnInfoExt env i fun k (n, s) => do
      emit "sparse_cases_on_info" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("indName", ← jn s.indName),
        ("majorPos", jnat s.majorPos), ("arity", jnat s.arity), ("insterestingCtors", ← jns s.insterestingCtors)] },
  { name := "no_confusion", ext := `Lean.noConfusionExt
    dump := fun env i mj => eachEntry (Name × NoConfusionInfo) `Lean.noConfusionExt env i fun k (n, c) => do
      emit "no_confusion" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("info", noConfusionJson c)] },
  tagTable "rec_ext" `recExt,
  tagTable "matcher_like" `Lean.Meta.matcherLikeExt,
  -- LIB-9: matchers (`Lean/Meta/Match/MatcherInfo.lean:16-60,112-128`)
  { name := "matcher", ext := `Lean.Meta.Match.Extension.extension
    dump := fun env i mj => eachEntry Match.Extension.Entry `Lean.Meta.Match.Extension.extension env i fun k e => do
      let m := e.info
      let ov := m.overlaps.map.toArray.qsort (fun a b => a.1 < b.1) |>.map fun (a, s) =>
        Json.arr #[jnat a, jnats s.toArray]
      emit "matcher" [("module", mj), ("pos", jnat k), ("name", ← jn e.name), ("numParams", jnat m.numParams),
        ("numDiscrs", jnat m.numDiscrs),
        ("altInfos", Json.arr (m.altInfos.map fun a => Json.mkObj [("numFields", jnat a.numFields),
          ("numOverlaps", jnat a.numOverlaps), ("hasUnitThunk", jbool a.hasUnitThunk)])),
        ("uElimPos", match m.uElimPos? with | some p => jnat p | none => Json.null),
        ("discrInfos", Json.arr (← m.discrInfos.mapM fun d => return Json.mkObj [("hName", ← jopt jn d.hName?)])),
        ("overlaps", Json.arr ov)] },
  -- LIB-10: equation information
  { name := "structural_eqn_info", ext := `Lean.Elab.Structural.eqnInfoExt  -- `Elab/PreDefinition/Structural/Eqns.lean:24,150`
    dump := fun env i mj => eachEntry (Name × Elab.Structural.EqnInfo) `Lean.Elab.Structural.eqnInfoExt env i fun k (n, q) => do
      emit "structural_eqn_info" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("declName", ← jn q.declName),
        ("levelParams", ← jnl q.levelParams), ("type", ← je q.type), ("value", ← je q.value),
        ("recArgPos", jnat q.recArgPos), ("declNames", ← jns q.declNames),
        ("fixedParamPerms", fixedParamPermsJson q.fixedParamPerms)] },
  { name := "wf_eqn_info", ext := `Lean.Elab.WF.eqnInfoExt  -- `Elab/PreDefinition/WF/Eqns.lean:15,26`
    dump := fun env i mj => eachEntry (Name × Elab.WF.EqnInfo) `Lean.Elab.WF.eqnInfoExt env i fun k (n, q) => do
      emit "wf_eqn_info" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("declName", ← jn q.declName),
        ("levelParams", ← jnl q.levelParams), ("type", ← je q.type), ("value", ← je q.value),
        ("declNames", ← jns q.declNames), ("declNameNonRec", ← jn q.declNameNonRec),
        ("argsPacker", Json.mkObj [("varNamess", Json.arr (← q.argsPacker.varNamess.mapM jns))]),
        ("fixedParamPerms", fixedParamPermsJson q.fixedParamPerms)] },
  { name := "partial_fixpoint_eqn_info", ext := `Lean.Elab.PartialFixpoint.eqnInfoExt  -- `Elab/PreDefinition/PartialFixpoint/Eqns.lean:17,30`
    dump := fun env i mj => eachEntry (Name × Elab.PartialFixpoint.EqnInfo) `Lean.Elab.PartialFixpoint.eqnInfoExt env i fun k (n, q) => do
      emit "partial_fixpoint_eqn_info" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("declName", ← jn q.declName),
        ("levelParams", ← jnl q.levelParams), ("type", ← je q.type), ("value", ← je q.value),
        ("declNames", ← jns q.declNames), ("declNameNonRec", ← jn q.declNameNonRec),
        ("fixedParamPerms", fixedParamPermsJson q.fixedParamPerms),
        ("fixpointType", Json.arr (q.fixpointType.map (jstr ∘ partialFixpointTypeStr))),
        ("fixEq", ← jopt jn q.fixEq?)] },
  { name := "structural_rec_arg_pos", ext := `Lean.Meta.structuralRecArgPosExt  -- `Lean/Meta/WHNF.lean:46`
    dump := fun env i mj => eachEntry (Name × Nat) `Lean.Meta.structuralRecArgPosExt env i fun k (n, p) => do
      emit "structural_rec_arg_pos" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("argPos", jnat p)] },
  { name := "eqn_options", ext := `Lean.Meta.eqnOptionsExt  -- `Lean/Meta/Eqns.lean:49`
    dump := fun env i mj => eachEntry (Name × Array (Name × DataValue)) `Lean.Meta.eqnOptionsExt env i fun k (n, os) => do
      let os ← os.mapM fun (o, v) => return Json.arr #[← jn o, ← dataValueJson v]
      emit "eqn_options" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("options", Json.arr os)] },
  -- LIB-11: congruence, simprocs, ext, rfl, symm, defeq (the simp sets come from the registry)
  { name := "congr", ext := `Lean.Meta.congrExtension  -- `SimpCongrTheorem`, `SimpCongrTheorems.lean:23,49`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry SimpCongrTheorem) `Lean.Meta.congrExtension env i fun k e => do
      let (sc, c) ← scopeFields e
      emit "congr" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("theoremName", ← jn c.theoremName),
        ("funName", ← jn c.funName), ("hypothesesPos", jnats c.hypothesesPos), ("priority", jnat c.priority)]) },
  { name := "simproc_decl", ext := `Lean.Meta.Simp.simprocDeclExt  -- `SimprocDecl`, `Simproc.lean:36,49`
    dump := fun env i mj => eachEntry Simp.SimprocDecl `Lean.Meta.Simp.simprocDeclExt env i fun k d => do
      emit "simproc_decl" [("module", mj), ("pos", jnat k), ("declName", ← jn d.declName), ("keys", ← keysJson d.keys)] },
  { name := "ext", ext := `Lean.Meta.Ext.extExtension  -- `ExtTheorem`, `Lean/Meta/Tactic/Ext.lean:15-45`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry Ext.ExtTheorem) `Lean.Meta.Ext.extExtension env i fun k e => do
      let (sc, t) ← scopeFields e
      emit "ext" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("declName", ← jn t.declName),
        ("priority", jnat t.priority), ("keys", ← keysJson t.keys)]) },
  { name := "refl", ext := `Lean.Meta.Rfl.reflExt  -- `Lean/Meta/Tactic/Rfl.lean:26`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry (Name × Array DiscrTree.Key)) `Lean.Meta.Rfl.reflExt env i fun k e => do
      let (sc, (n, ks)) ← scopeFields e
      emit "refl" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("name", ← jn n), ("keys", ← keysJson ks)]) },
  { name := "symm", ext := `Lean.Meta.Symm.symmExt  -- `Lean/Meta/Tactic/Symm.lean:26`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry (Name × Array DiscrTree.Key)) `Lean.Meta.Symm.symmExt env i fun k e => do
      let (sc, (n, ks)) ← scopeFields e
      emit "symm" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("name", ← jn n), ("keys", ← keysJson ks)]) },
  tagTable "defeq" `Lean.defeqAttr,
  tagTable "backward_defeq" `Lean.backwardDefeqAttr,
  -- LIB-12: elaboration attributes
  tagTable "elab_as_elim" `Lean.Elab.Term.elabAsElim,
  tagTable "elab_without_expected_type" `Lean.Elab.Term.elabWithoutExpectedTypeAttr,
  tagTable "match_pattern" `Lean.matchPatternAttr,
  tagTable "coe_decl" `Lean.Meta.coeDeclAttr,
  { name := "coe", ext := `Lean.Meta.coeExt  -- `CoeFnInfo`, `Lean/Meta/CoeAttr.lean:29-61`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry (Name × CoeFnInfo)) `Lean.Meta.coeExt env i fun k e => do
      let (sc, (n, c)) ← scopeFields e
      let ty := match c.type with | .coe => "coe" | .coeFun => "coeFun" | .coeSort => "coeSort"
      emit "coe" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("name", ← jn n), ("numArgs", jnat c.numArgs),
        ("coercee", jnat c.coercee), ("type", jstr ty)]) },
  { name := "custom_eliminator", ext := `Lean.Meta.customEliminatorExt  -- `Lean/Meta/Tactic/ElimInfo.lean:135,149`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry CustomEliminator) `Lean.Meta.customEliminatorExt env i fun k e => do
      let (sc, c) ← scopeFields e
      emit "custom_eliminator" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("induction", jbool c.induction),
        ("typeNames", ← jns c.typeNames), ("elimName", ← jn c.elimName)]) },
  { name := "deprecated", ext := `Lean.Linter.deprecatedAttr  -- `DeprecationEntry`, `Lean/Linter/Deprecated.lean:42,80`
    dump := fun env i mj => eachEntry (Name × Linter.DeprecationEntry) `Lean.Linter.deprecatedAttr env i fun k (n, d) => do
      emit "deprecated" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("newName", ← jopt jn d.newName?),
        ("text", match d.text? with | some t => jstr t | none => Json.null),
        ("since", match d.since? with | some t => jstr t | none => Json.null)] },
  { name := "unification_hint", ext := `Lean.Meta.unificationHintExtension  -- `Lean/Meta/UnificationHint.lean:17,37`
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry UnificationHintEntry) `Lean.Meta.unificationHintExtension env i fun k e => do
      let (sc, u) ← scopeFields e
      emit "unification_hint" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("keys", ← keysJson u.keys), ("val", ← jn u.val)]) },
  { name := "recursor", ext := `Lean.Meta.recursorAttribute  -- `ParametricAttribute Nat`, `Lean/Meta/RecursorInfo.lean:232`
    dump := fun env i mj => eachEntry (Name × Nat) `Lean.Meta.recursorAttribute env i fun k (n, p) => do
      emit "recursor" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("majorPos", jnat p)] },
  -- LIB-13: macros, unexpanders, delaborators
  keyedTable "macro" `Lean.Elab.macroAttribute,
  keyedTable "app_unexpander" `Lean.PrettyPrinter.Delaborator.appUnexpanderAttribute,
  keyedTable "delab" `Lean.PrettyPrinter.Delaborator.delabAttribute,
  -- LIB-14: declaration ranges and docstrings
  { name := "decl_range", ext := `Lean.declRangeExt  -- `DeclarationRanges`, `Lean/Data/DeclarationRange.lean:22-41`, `Lean/DeclarationRange.lean:20`
    dump := fun env i mj => eachEntry (Name × DeclarationRanges) `Lean.declRangeExt env i fun k (n, r) => do
      emit "decl_range" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("range", declRangeJson r.range),
        ("selectionRange", declRangeJson r.selectionRange)] },
  { name := "doc_string", ext := `Lean.docStringExt  -- `MapDeclarationExtension String`, `Lean/DocString/Extension.lean:127`
    dump := fun env i mj => eachEntry (Name × String) `Lean.docStringExt env i fun k (n, d) => do
      emit "doc_string" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("doc", jstr d)] },
  { name := "inherit_doc", ext := `Lean.inheritDocStringExt  -- private; `MapDeclarationExtension Name`, `:133`
    dump := fun env i mj => eachEntry (Name × Name) `Lean.inheritDocStringExt env i fun k (n, t) => do
      emit "inherit_doc" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("target", ← jn t)] },
  { name := "module_doc", ext := `Lean.moduleDocExt  -- private; `ModuleDoc`, `:239,243`
    dump := fun env i mj => eachEntry ModuleDoc `Lean.moduleDocExt env i fun k d => do
      emit "module_doc" [("module", mj), ("pos", jnat k), ("doc", jstr d.doc),
        ("declarationRange", declRangeJson d.declarationRange)] }
]

def optStr : Option String → Json
  | some t => jstr t
  | none => Json.null

/-- `ExternEntry` (`Lean/Compiler/ExternAttr.lean:19`). -/
def externEntryJson : ExternEntry → M Json
  | .adhoc b => return Json.mkObj [("adhoc", ← jn b)]
  | .inline b p => return Json.mkObj [("inline", Json.mkObj [("backend", ← jn b), ("pattern", jstr p)])]
  | .standard b f => return Json.mkObj [("standard", Json.mkObj [("backend", ← jn b), ("fn", jstr f)])]
  | .opaque => return jstr "opaque"

/-- `RecommendedSpelling` (`Lean/Parser/Term/Doc.lean:20`). -/
def spellingJson (r : Parser.Term.Doc.RecommendedSpelling) : Json :=
  Json.mkObj [("notation", jstr r.«notation»), ("recommendedSpelling", jstr r.recommendedSpelling),
    ("additionalInformation", optStr r.additionalInformation?)]

/-- A table over a `(Name × Array Name)` extension. -/
def nameArrayTable (name : String) (ext : Name) (k1 k2 : String) : Table where
  name := name
  ext := ext
  dump env i mj := eachEntry (Name × Array Name) ext env i fun k (n, ns) => do
    emit name [("module", mj), ("pos", jnat k), (k1, ← jn n), (k2, ← jns ns)]

/-- A table over a `(Name × Name)` extension. -/
def namePairTable (name : String) (ext : Name) (k1 k2 : String) : Table where
  name := name
  ext := ext
  dump env i mj := eachEntry (Name × Name) ext env i fun k (n, t) => do
    emit name [("module", mj), ("pos", jnat k), (k1, ← jn n), (k2, ← jn t)]

/-- Lean's own Markdown rendering of a Verso docstring (`findSimpleDocString?`,
`Lean/DocString/Markdown.lean:654-665`: `Doc.ToMarkdown.toMarkdown` under `Doc.runMarkdown` with
the default options). -/
def versoMarkdown (env : Environment) (v : VersoDocString) : IO String :=
  Doc.runMarkdown env (Doc.MarkdownM.run' (Doc.ToMarkdown.toMarkdown v))

/-- `CongrArgKind` (`Lean/Meta/CongrTheorems.lean:16-40`). -/
def congrArgKindStr : CongrArgKind → String
  | .fixed => "fixed" | .fixedNoParam => "fixedNoParam" | .eq => "eq" | .cast => "cast"
  | .heq => "heq" | .subsingletonInst => "subsingletonInst"

/-- `FunIndParamKind` (`Lean/Meta/Tactic/FunIndInfo.lean:23-27`). -/
def funIndParamKindStr : FunIndParamKind → String
  | .dropped => "dropped" | .param => "param" | .target => "target"

/-- The tables that ported units of M1-M4 read beyond LIB-2..14 (gatekeeper GK-8; the reader
survey `gates/extension_readers.py` names the reading files). -/
def extraTables : Array Table := #[
  -- delaborator (`Lean/PrettyPrinter/Delaborator/Attributes.lean:23,28`)
  tagTable "pp_using_anonymous_constructor" `Lean.ppUsingAnonymousConstructorAttr,
  tagTable "pp_nodot" `Lean.ppNoDotAttr,
  -- module system: `meta` declarations (private `metaExt`, `Lean/Compiler/MetaAttr.lean:16`)
  tagTable "meta" `Lean.metaExt,
  -- `suggest_for` (`Lean/IdentifierSuggestion.lean:23-55`; entries `Name × Array Name`)
  nameArrayTable "identifier_suggest_incorrect_to_existing" `Lean.identifierSuggestForAttr.incorrectToExisting "incorrect" "existing",
  nameArrayTable "identifier_suggest_existing_to_incorrect" `Lean.identifierSuggestForAttr.existingToIncorrect "existing" "incorrect",
  -- `deprecated_arg` (`DeprecatedArgEntry`, `Lean/Elab/DeprecatedArg.lean:25,40`)
  { name := "deprecated_arg", ext := `Lean.Elab.deprecatedArgExt
    dump := fun env i mj => eachEntry Elab.DeprecatedArgEntry `Lean.Elab.deprecatedArgExt env i fun k e => do
      emit "deprecated_arg" [("module", mj), ("pos", jnat k), ("declName", ← jn e.declName), ("oldArg", ← jn e.oldArg),
        ("newArg", ← jopt jn e.newArg?), ("text", optStr e.text?), ("since", optStr e.since?)] },
  -- `deprecated_syntax` (`Lean/Elab/DeprecatedSyntax/Basic.lean:29-56`)
  { name := "deprecated_syntax", ext := `Lean.Elab.deprecatedSyntaxExt
    dump := fun env i mj => eachEntry Elab.SyntaxDeprecationEntry `Lean.Elab.deprecatedSyntaxExt env i fun k e => do
      emit "deprecated_syntax" [("module", mj), ("pos", jnat k), ("kind", ← jn e.kind), ("text", optStr e.text?),
        ("since", optStr e.since?)] },
  { name := "deprecated_syntax_replacement", ext := `Lean.Elab.deprecatedSyntaxReplacementExt
    dump := fun env i mj => eachEntry (Name × Option Name) `Lean.Elab.deprecatedSyntaxReplacementExt env i fun k (n, d) => do
      emit "deprecated_syntax_replacement" [("module", mj), ("pos", jnat k), ("kind", ← jn n), ("declName", ← jopt jn d)] },
  -- `deprecated_module` (`ModuleEnvExtension (Option DeprecatedModuleEntry)`, `Lean/DeprecatedModule.lean:16,25`;
  -- one entry per module, `none` when the module is not deprecated)
  { name := "deprecated_module", ext := `Lean.deprecatedModuleExt
    dump := fun env i mj => eachEntry (Option DeprecatedModuleEntry) `Lean.deprecatedModuleExt env i fun k e => do
      emit "deprecated_module" [("module", mj), ("pos", jnat k), ("deprecated", jbool e.isSome),
        ("message", optStr (e.bind (·.message?))), ("since", optStr (e.bind (·.since?)))] },
  -- axiom dependencies (private `exportedAxiomsExt`, `Lean/Util/CollectAxioms.lean:120-152`)
  nameArrayTable "exported_axioms" `Lean.exportedAxiomsExt "name" "axioms",
  -- user attributes (`AttributeExtensionOLeanEntry`, `Lean/Attributes.lean:459,507`)
  { name := "attribute", ext := `Lean.attributeExtension
    dump := fun env i mj => eachEntry AttributeExtensionOLeanEntry `Lean.attributeExtension env i fun k e => do
      emit "attribute" [("module", mj), ("pos", jnat k), ("builderId", ← jn e.builderId), ("ref", ← jn e.ref),
        ("args", Json.arr (← e.args.toArray.mapM dataValueJson))] },
  -- completion (`Lean/Meta/CompletionName.lean:29`)
  tagTable "completion_black_list" `Lean.Meta.completionBlackListExt,
  -- docstrings beyond LIB-14 (`Lean/DocString/Extension.lean:133`, `Lean/Parser/Term/Doc.lean:32,45`,
  -- `Lean/Parser/Tactic/Doc.lean:34,169,237,278`)
  { name := "verso_doc_string", ext := `Lean.versoDocStringExt
    dump := fun env i mj => eachEntry (Name × VersoDocString) `Lean.versoDocStringExt env i fun k (n, v) => do
      emit "verso_doc_string" [("module", mj), ("pos", jnat k), ("name", ← jn n),
        ("markdown", jstr (← versoMarkdown env v))] },
  { name := "recommended_spelling_by_name", ext := `Lean.Parser.Term.Doc.recommendedSpellingByNameExt
    dump := fun env i mj => eachEntry (Name × Array Parser.Term.Doc.RecommendedSpelling)
        `Lean.Parser.Term.Doc.recommendedSpellingByNameExt env i fun k (n, rs) => do
      emit "recommended_spelling_by_name" [("module", mj), ("pos", jnat k), ("name", ← jn n),
        ("spellings", Json.arr (rs.map spellingJson))] },
  { name := "recommended_spelling", ext := `Lean.Parser.Term.Doc.recommendedSpellingExt
    dump := fun env i mj => eachEntry Parser.Term.Doc.RecommendedSpelling `Lean.Parser.Term.Doc.recommendedSpellingExt env i fun k r => do
      emit "recommended_spelling" ([("module", mj), ("pos", jnat k)] ++ [("spelling", spellingJson r)]) },
  namePairTable "tactic_alternative" `Lean.Parser.Tactic.Doc.tacticAlternativeExt "tactic" "canonical",
  namePairTable "tactic_tag" `Lean.Parser.Tactic.Doc.tacticTagExt "tactic" "tag",
  { name := "tactic_doc_ext", ext := `Lean.Parser.Tactic.Doc.tacticDocExtExt
    dump := fun env i mj => eachEntry (Name × Array String) `Lean.Parser.Tactic.Doc.tacticDocExtExt env i fun k (n, ss) => do
      emit "tactic_doc_ext" [("module", mj), ("pos", jnat k), ("tactic", ← jn n), ("extensions", Json.arr (ss.map jstr))] },
  { name := "tactic_name", ext := `Lean.Parser.Tactic.Doc.tacticNameExt
    dump := fun env i mj => eachEntry (Name × String) `Lean.Parser.Tactic.Doc.tacticNameExt env i fun k (n, t) => do
      emit "tactic_name" [("module", mj), ("pos", jnat k), ("tactic", ← jn n), ("name", jstr t)] },
  -- compiler attributes kept as attributes (D15; `Lean/Compiler/NoncomputableAttr.lean:16`,
  -- `ExternAttr.lean:61`, `ImplementedByAttr.lean:46`)
  tagTable "noncomputable" `Lean.noncomputableExt,
  { name := "extern", ext := `Lean.externAttr
    dump := fun env i mj => eachEntry (Name × ExternAttrData) `Lean.externAttr env i fun k (n, d) => do
      emit "extern" [("module", mj), ("pos", jnat k), ("name", ← jn n),
        ("entries", Json.arr (← d.entries.toArray.mapM externEntryJson))] },
  namePairTable "implemented_by" `Lean.Compiler.implementedByAttr "name" "impl",
  -- gatekeeper GK-8 (round 2): the four extensions the reader survey lists beyond the 22 above
  -- congruence argument kinds of realized congruence theorems
  -- (`MapDeclarationExtension (Array CongrArgKind)`, `Lean/Meta/CongrTheorems.lean:16-40,403`)
  { name := "congr_kinds", ext := `Lean.Meta.congrKindsExt
    dump := fun env i mj => eachEntry (Name × Array CongrArgKind) `Lean.Meta.congrKindsExt env i fun k (n, ks) => do
      emit "congr_kinds" [("module", mj), ("pos", jnat k), ("name", ← jn n),
        ("kinds", Json.arr (ks.map (jstr ∘ congrArgKindStr)))] },
  -- functional induction (`MapDeclarationExtension FunIndInfo`, `Lean/Meta/Tactic/FunIndInfo.lean:23-46`)
  { name := "fun_ind_info", ext := `Lean.Meta.funIndInfoExt
    dump := fun env i mj => eachEntry (Name × FunIndInfo) `Lean.Meta.funIndInfoExt env i fun k (n, f) => do
      emit "fun_ind_info" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("funName", ← jn f.funName),
        ("funIndName", ← jn f.funIndName), ("levelMask", Json.arr (f.levelMask.map jbool)),
        ("params", Json.arr (f.params.map (jstr ∘ funIndParamKindStr)))] },
  -- monotonicity lemmas of `partial_fixpoint` (`SimpleScopedEnvExtension (Name × Array DiscrTree.Key)`,
  -- `Lean/Elab/Tactic/Monotonicity.lean:29`)
  { name := "monotone", ext := `Lean.Meta.Monotonicity.monotoneExt
    dump := fun env i mj => eachEntry (ScopedEnvExtension.Entry (Name × Array DiscrTree.Key))
        `Lean.Meta.Monotonicity.monotoneExt env i fun k e => do
      let (sc, (n, ks)) ← scopeFields e
      emit "monotone" ([("module", mj), ("pos", jnat k)] ++ sc ++ [("name", ← jn n), ("keys", ← keysJson ks)]) },
  -- `method_specs` (private `ParametricAttribute MethodSpecsAttrData`, entries `Name × MethodSpecsAttrData`,
  -- `Lean/Meta/MethodSpecs.lean:89-93,115`)
  { name := "method_specs", ext := `Lean.methodSpecsAttr
    dump := fun env i mj => eachEntry (Name × MethodSpecsAttrData) `Lean.methodSpecsAttr env i fun k (n, d) => do
      emit "method_specs" [("module", mj), ("pos", jnat k), ("name", ← jn n), ("clsName", ← jn d.clsName),
        ("privateSpecs", jbool d.privateSpecs)] }
]

end LD
