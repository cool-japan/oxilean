/-
libraryprobe: Lean's own counts of what `import R` holds for a library root module `R` (`--root`,
e.g. `Init`), written BEFORE the library dump runs (part 1a of wave E0). It shares no code with the dump tool (`Main.lean`, `LD/*`): the dump reads
each table through the typed extension it belongs to, this probe counts

* the module entries of EVERY registered persistent environment extension generically, through the
  extension registry (`Lean.persistentEnvExtensionsRef`, `PersistentEnvExtension.getModuleEntries`,
  `Lean/Environment.lean:2011`), so the per-module counts of a table do not depend on the dump's
  typed reader, and
* semantic totals through Lean's query functions over the constants (`isInstanceCore`, `isClass`,
  `getReducibilityStatusCore`, ...), the second route of the plan's D7 "Checks".

Exactly one environment per process (the machine's memory rule): an imported environment is never
freed.

Usage (locations only from the command line; the search path from `LEAN_PATH`):

  libraryprobe tables  --level private|exported|server --root R [--base-root B]… --modules FILE --out DIR
      `--level private`: `importModules #[B…, R]` (what a non-module file with `import R` sees;
      with `--base-root`, lowest library first, the canonical environment of a layered dump).
      `init-modules.txt` and `init-constants.tsv` then hold the whole environment (bases
      included); also DIR/inductive-blocks.tsv (every inductive block: first type, module, the
      `InductiveVal` fields).
      Writes DIR/init-modules.txt (the modules, in `env.header.moduleNames` order),
      DIR/init-constants.tsv, DIR/excluded-unsafe.tsv, DIR/excluded-unsafe.counts.tsv,
      DIR/expected-tables.private.tsv, DIR/extension-census.private.tsv, DIR/options.tsv,
      DIR/mdata-census.tsv, DIR/exported-vs-private.tsv and DIR/exported-diffs.tsv (every module's
      exported `.olean` part read with `readModuleData` and compared constant by constant with the
      private environment by `Expr.equal`). `--modules` is ignored.
      `--level exported`: imports every module listed in FILE (one name per line, written by the
      private run) as a plain `import` at `OLeanLevel.exported`, the view a module file that imports
      it without `all` gets. Writes DIR/expected-tables.exported.tsv,
      DIR/extension-census.exported.tsv and DIR/exported-constants.tsv.

  libraryprobe level --module M --level private|exported --out FILE
      imports the header imports of module M (with their `public`/`meta`/`all` modifiers, read
      from M's `.olean`) at the given level, as Lean does when it elaborates M as a module, and
      writes one summary TSV (constants, bodies, per kind).

  libraryprobe leanexport --root R --names FILE --out FILE [LEANEXPORT_OPTION…]
      `importModules #[R]` and the toolchain's own `LeanExport.dumpEnv` (LeanExport/Basic.lean)
      over the names of FILE (one canonical name per line, in order), written to the output file:
      LeanExport's own export of a given name list, without the 1 MB argument limit of the
      `leanexport` binary. With no option it is LeanExport's default export (no `mdata`, sharing
      up to `Expr.eqv`), the reference of the writer's strip mode (gatekeeper GK-1 (d)).

  libraryprobe values --level private|exported|server --root R [--base-root B]… --out DIR [--modules FILE]
      the second route of the per-entry value gate (LP/Values.lean): every extension entry read
      again from the `.olean` parts and written by the probe's own serializers, plus the state route
      (namespaces, scoped instances). `--modules` (the private run's modules.txt) at exported/server.

  libraryprobe docs --level private|server --root R [--base-root B]… --out DIR [--modules FILE]
      `findDocString?` of every constant, with and without the builtin docstrings (LP/Docs.lean).

  libraryprobe header --text FILE --out PREFIX [--server]
      Lean's own header processing of the header text in FILE (`parseHeader`, `headerToImports`,
      the level of `processHeaderCore`; `--server`: a `module` file in the language server), then
      PREFIX.modules.tsv (`env.header.modules` in order, with their effective flags),
      PREFIX.hash.tsv (the structural hash of every constant of the kernel environment),
      PREFIX.excluded.tsv (its unsafe and partial constants) and PREFIX.summary.tsv
      (LP/Header.lean): the reference of the loader gate of `oxilean-library` (GK-6).

Names are written as their canonical text: the JSON array of the components, compressed
(`["Nat","add"]`, numeric components as JSON numbers), which a script can rebuild exactly from the
`in` records of an export.
-/
import Lean
import LeanExport.Basic
import LP.Common
import LP.Values
import LP.Docs
import LP.Header
open Lean Meta

namespace LP

/-- Count `mdata` nodes of `e` as a tree (shared subterms counted once per occurrence),
memoized on the expression. -/
partial def mdataTree (e : Expr) : StateM (Std.HashMap Expr Nat) Nat := do
  if let some n := (← get)[e]? then return n
  let n ← match e with
    | .mdata _ b => return (← mdataTree b) + 1
    | .app f a => return (← mdataTree f) + (← mdataTree a)
    | .lam _ d b _ | .forallE _ d b _ => return (← mdataTree d) + (← mdataTree b)
    | .letE _ t v b _ => return (← mdataTree t) + (← mdataTree v) + (← mdataTree b)
    | .proj _ _ s => mdataTree s
    | _ => pure 0
  modify (·.insert e n)
  return n

/-- The expressions LeanExport writes for one constant record (`LeanExport/Basic.lean`,
`dumpConstant`): type and value; for a recursor also the right-hand sides of its rules. -/
def exportedExprs : ConstantInfo → Array Expr
  | .defnInfo v => #[v.type, v.value]
  | .thmInfo v => #[v.type, v.value]
  | .opaqueInfo v => #[v.type, v.value]
  | .recInfo v => #[v.type] ++ v.rules.toArray.map (·.rhs)
  | c => #[c.type]

/-- `Expr.equal` (binder names, binder infos and `mdata` count) of two expression lists. -/
def eqExprs (a b : Array Expr) : Bool :=
  a.size == b.size && (a.zip b).all fun (x, y) => x.equal y

/-- Compare a constant of an exported `.olean` part with the private one. Returns `same`,
`value_hidden` (same name, level parameters and type; the private constant has a value and the
exported one is an axiom without it), or `changed:<fields>`. -/
def compareConst (priv expo : ConstantInfo) : String := Id.run do
  let mut diffs : Array String := #[]
  if priv.levelParams != expo.levelParams then diffs := diffs.push "levelParams"
  if !priv.type.equal expo.type then diffs := diffs.push "type"
  match priv, expo with
  | .defnInfo p, .defnInfo x =>
    if !p.value.equal x.value then diffs := diffs.push "value"
    if p.hints != x.hints then diffs := diffs.push "hints"
    if p.safety != x.safety then diffs := diffs.push "safety"
    if p.all != x.all then diffs := diffs.push "all"
  | .thmInfo p, .thmInfo x =>
    if !p.value.equal x.value then diffs := diffs.push "value"
    if p.all != x.all then diffs := diffs.push "all"
  | .opaqueInfo p, .opaqueInfo x =>
    if !p.value.equal x.value then diffs := diffs.push "value"
    if p.isUnsafe != x.isUnsafe then diffs := diffs.push "isUnsafe"
    if p.all != x.all then diffs := diffs.push "all"
  | .axiomInfo p, .axiomInfo x =>
    if p.isUnsafe != x.isUnsafe then diffs := diffs.push "isUnsafe"
  | .quotInfo p, .quotInfo x =>
    if p.kind != x.kind then diffs := diffs.push "kind"
  | .inductInfo p, .inductInfo x =>
    if p.numParams != x.numParams || p.numIndices != x.numIndices || p.all != x.all ||
       p.ctors != x.ctors || p.numNested != x.numNested || p.isRec != x.isRec ||
       p.isUnsafe != x.isUnsafe || p.isReflexive != x.isReflexive then
      diffs := diffs.push "inductive_fields"
  | .ctorInfo p, .ctorInfo x =>
    if p.induct != x.induct || p.cidx != x.cidx || p.numParams != x.numParams ||
       p.numFields != x.numFields || p.isUnsafe != x.isUnsafe then
      diffs := diffs.push "ctor_fields"
  | .recInfo p, .recInfo x =>
    if p.all != x.all || p.numParams != x.numParams || p.numIndices != x.numIndices ||
       p.numMotives != x.numMotives || p.numMinors != x.numMinors || p.k != x.k ||
       p.isUnsafe != x.isUnsafe then
      diffs := diffs.push "rec_fields"
    if !eqExprs (p.rules.toArray.map (·.rhs)) (x.rules.toArray.map (·.rhs)) ||
       p.rules.map (·.ctor) != x.rules.map (·.ctor) ||
       p.rules.map (·.nfields) != x.rules.map (·.nfields) then
      diffs := diffs.push "rec_rules"
  | _, .axiomInfo x =>
    if x.isUnsafe != priv.isUnsafe then diffs := diffs.push s!"isUnsafe:{priv.isUnsafe}->{x.isUnsafe}"
    if diffs.isEmpty then
      if priv.hasValue (allowOpaque := true) then return "value_hidden"
      else diffs := diffs.push s!"kind:{kindStr priv}->axiom"
    else diffs := diffs.push s!"kind:{kindStr priv}->axiom"
  | _, _ => diffs := diffs.push s!"kind:{kindStr priv}->{kindStr expo}"
  if diffs.isEmpty then "same" else "changed:" ++ ",".intercalate diffs.toList

structure ExpoCounts where
  privConsts : Nat := 0
  expoConsts : Nat := 0
  privBodies : Nat := 0
  expoBodies : Nat := 0
  dropped : Nat := 0
  hidden : Nat := 0
  same : Nat := 0
  changed : Nat := 0
  extra : Nat := 0

/-- Read module `m`'s exported `.olean` part, compare it with the private environment, free the
region. Only strings and numbers leave this function. -/
unsafe def compareExportedUnsafe (m : Name) (privConsts : Array ConstantInfo) :
    IO (ExpoCounts × Array String) := do
  -- the module's own private constants: a theorem realized in several modules has one copy per
  -- module (120 names in Init), and `env.find?` returns only the first module's copy
  let mut privMap : Std.HashMap Name ConstantInfo := {}
  for ci in privConsts do privMap := privMap.insert ci.name ci
  let fname ← findOLean m
  let (data, region) ← readModuleData fname
  let mut c : ExpoCounts := {}
  let mut diffOut : Array String := #[]
  let mut seen : Std.HashSet Name := {}
  for ci in data.constants do
    seen := seen.insert ci.name
    c := { c with expoConsts := c.expoConsts + 1 }
    if ci.hasValue (allowOpaque := true) then c := { c with expoBodies := c.expoBodies + 1 }
    match privMap[ci.name]? with
    | none =>
      c := { c with extra := c.extra + 1 }
      diffOut := diffOut.push s!"{nameKey m}\t{nameKey ci.name}\textra_in_exported\t{kindStr ci}"
    | some p =>
      let r := compareConst p ci
      if r == "same" then c := { c with same := c.same + 1 }
      else if r == "value_hidden" then
        c := { c with hidden := c.hidden + 1 }
        diffOut := diffOut.push s!"{nameKey m}\t{nameKey ci.name}\tvalue_hidden\t{kindStr p}->{kindStr ci}"
      else
        c := { c with changed := c.changed + 1 }
        diffOut := diffOut.push s!"{nameKey m}\t{nameKey ci.name}\t{r}\t{kindStr p}->{kindStr ci}"
  for p in privConsts do
    let n := p.name
    c := { c with privConsts := c.privConsts + 1 }
    if p.hasValue (allowOpaque := true) then c := { c with privBodies := c.privBodies + 1 }
    unless seen.contains n do
      c := { c with dropped := c.dropped + 1 }
  -- copy the strings out of anything that might share with the region before freeing it
  let fresh := diffOut.map fun s => String.ofList s.toList
  region.free
  return (c, fresh)

@[implemented_by compareExportedUnsafe]
opaque compareExported (m : Name) (privConsts : Array ConstantInfo) :
    IO (ExpoCounts × Array String)

/-- The header imports of module `m`, read from its `.olean` (region freed). -/
unsafe def moduleImportsUnsafe (m : Name) : IO (Array Import) := do
  let (data, region) ← readModuleData (← findOLean m)
  let imps := data.imports.map fun i =>
    ({ module := (toString i.module).toName, importAll := i.importAll, isExported := i.isExported,
       isMeta := i.isMeta } : Import)
  -- `toName` of the text gives a fresh name; check it round-trips before trusting it
  for (a, b) in data.imports.zip imps do
    if toString a.module != toString b.module || a.module != b.module then
      throw (IO.userError s!"module name {a.module} does not round-trip through its text")
  region.free
  return imps

@[implemented_by moduleImportsUnsafe]
opaque moduleImports (m : Name) : IO (Array Import)

def dataValueStr : DataValue → String × String
  | .ofString s => ("String", (Json.str s).compress)
  | .ofBool b => ("Bool", toString b)
  | .ofName n => ("Name", nameKey n)
  | .ofNat n => ("Nat", toString n)
  | .ofInt i => ("Int", toString i)
  | .ofSyntax _ => ("Syntax", "<syntax>")

structure Row where
  table : String
  module : String
  key : String
  count : Nat
  accessor : String

def rowLine (level : String) (r : Row) : String :=
  s!"{r.table}\t{level}\t{r.module}\t{r.key}\t{r.count}\t{r.accessor}"

/-- Semantic per-constant predicates (the second route). Each yields an optional key; the counts
are grouped by (predicate, module of the constant, key). -/
def semantic (env : Environment) (simpThms : SimpTheorems) (n : Name) : MetaM (Array (String × String × String)) := do
  let mut out : Array (String × String × String) := #[]
  if isInstanceCore env n then
    let p ← getInstancePriority? n
    out := out.push ("sem:instance", toString (p.getD 0), "Lean.Meta.isInstanceCore+getInstancePriority?")
  if isClass env n then
    let k := match getOutParamPositions? env n with
      | some ps => toString ps.toList
      | none => "none"
    out := out.push ("sem:class", k, "Lean.isClass+getOutParamPositions?")
  if isStructure env n then out := out.push ("sem:structure", "", "Lean.isStructure")
  if let some info := env.getProjectionFnInfo? n then
    out := out.push ("sem:projection_fn", toString info.fromClass, "Lean.Environment.getProjectionFnInfo?")
  if (Match.Extension.getMatcherInfo? env n).isSome then
    out := out.push ("sem:matcher", "", "Lean.Meta.Match.Extension.getMatcherInfo?")
  if isMatcherLikeCore env n then out := out.push ("sem:matcher_like", "", "Lean.Meta.isMatcherLikeCore")
  if isAuxRecursor env n then out := out.push ("sem:aux_recursor", "", "Lean.isAuxRecursor")
  if isSparseCasesOn env n then out := out.push ("sem:sparse_cases_on", "", "Lean.isSparseCasesOn")
  if isNoConfusion env n then out := out.push ("sem:no_confusion", "", "Lean.isNoConfusion")
  if isRecCore env n then out := out.push ("sem:rec", "", "Lean.isRecCore")
  if hasMatchPatternAttribute env n then out := out.push ("sem:match_pattern", "", "Lean.hasMatchPatternAttribute")
  if Elab.Term.elabAsElim.hasTag env n then out := out.push ("sem:elab_as_elim", "", "Lean.Elab.Term.elabAsElim.hasTag")
  if Elab.Term.elabWithoutExpectedTypeAttr.hasTag env n then
    out := out.push ("sem:elab_without_expected_type", "", "Lean.Elab.Term.elabWithoutExpectedTypeAttr.hasTag")
  if Meta.coeDeclAttr.hasTag env n then out := out.push ("sem:coe_decl", "", "Lean.Meta.coeDeclAttr.hasTag")
  if defeqAttr.hasTag env n then out := out.push ("sem:defeq", "", "Lean.defeqAttr.hasTag")
  if backwardDefeqAttr.hasTag env n then out := out.push ("sem:backward_defeq", "", "Lean.backwardDefeqAttr.hasTag")
  if isProtected env n then out := out.push ("sem:protected", "", "Lean.isProtected")
  let st := match getReducibilityStatusCore env n with
    | .reducible => "reducible" | .semireducible => "semireducible" | .irreducible => "irreducible"
    | .implicitReducible => "implicitReducible" | .instanceReducible => "instanceReducible"
  out := out.push ("sem:reducibility", st, "Lean.getReducibilityStatusCore")
  if simpThms.isLemma (.decl n) then out := out.push ("sem:simp_lemma", "", "Lean.Meta.getSimpTheorems+SimpTheorems.isLemma")
  if simpThms.isDeclToUnfold n then out := out.push ("sem:simp_to_unfold", "", "Lean.Meta.getSimpTheorems+SimpTheorems.isDeclToUnfold")
  if (Linter.deprecatedAttr.getParam? env n).isSome then out := out.push ("sem:deprecated", "", "Lean.Linter.deprecatedAttr.getParam?")
  if (Elab.Structural.eqnInfoExt.find? env n).isSome then out := out.push ("sem:structural_eqn_info", "", "Lean.Elab.Structural.eqnInfoExt.find?")
  if (Elab.WF.eqnInfoExt.find? env n).isSome then out := out.push ("sem:wf_eqn_info", "", "Lean.Elab.WF.eqnInfoExt.find?")
  if (Elab.PartialFixpoint.eqnInfoExt.find? env n).isSome then out := out.push ("sem:partial_fixpoint_eqn_info", "", "Lean.Elab.PartialFixpoint.eqnInfoExt.find?")
  if (structuralRecArgPosExt.find? env n).isSome then out := out.push ("sem:structural_rec_arg_pos", "", "Lean.Meta.structuralRecArgPosExt.find?")
  if (Meta.eqnOptionsExt.find? env n).isSome then out := out.push ("sem:eqn_options", "", "Lean.Meta.eqnOptionsExt.find?")
  if (recursorAttribute.getParam? env n).isSome then out := out.push ("sem:recursor", "", "Lean.Meta.recursorAttribute.getParam?")
  if (declRangeExt.find? (level := .server) env n).isSome then out := out.push ("sem:decl_range", "", "Lean.declRangeExt.find?(level := .server)")
  if (docStringExt.find? (level := .server) env n).isSome then out := out.push ("sem:doc_string", "", "Lean.docStringExt.find?(level := .server)")
  return out

/-- The `tables` mode. -/
def tables (level : OLeanLevel) (roots : Array Name) (modulesFile : String) (outDir : System.FilePath) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let lvl := levelName level
  let imports ← if level == .private then pure (roots.map fun r => ({ module := r } : Import)) else do
    let ls ← IO.FS.lines modulesFile
    pure <| (ls.filter (!·.isEmpty)).map fun l =>
      ({ module := nameOfKey l, isExported := true } : Import)
  unsafe enableInitializersExecution
  let env ← importModules imports {} (loadExts := true) (level := level)
  let t1 ← IO.monoNanosNow
  let modNames := env.header.moduleNames
  let mods := modNames.map nameKey
  -- constants per module (constNames order) and the module of each constant
  let mut rows : Array Row := #[]
  let mut constLines : Array String := #["idx\tname\tmodule\tkind\tunsafe\tsafety\thas_value\tunsafe_rec"]
  let mut exclLines : Array String := #["name\tmodule\tkind\treason"]
  let mut exclCounts : Std.HashMap String Nat := {}
  let mut idx := 0
  let mut total := 0
  for i in [0:modNames.size] do
    let data := env.header.moduleData[i]!
    rows := rows.push { table := "constant", module := mods[i]!, key := "", count := data.constNames.size,
                        accessor := "env.header.moduleData[i].constNames.size" }
    for n in data.constNames do
      total := total + 1
      let some ci := env.find? n | throw (IO.userError s!"listed constant {n} not found")
      -- the compiler's own predicate (`Lean/Compiler/Old.lean:51`), a second rule beside the
      -- dump's safety field (gatekeeper GK-14)
      let unsafeRec := (Compiler.isUnsafeRecName? n).isSome
      let safety := match ci with | .defnInfo v => safetyStr v.safety | _ => ""
      constLines := constLines.push
        s!"{idx}\t{nameKey n}\t{mods[i]!}\t{kindStr ci}\t{if ci.isUnsafe then 1 else 0}\t{safety}\t{if ci.hasValue (allowOpaque := true) then 1 else 0}\t{if unsafeRec then 1 else 0}"
      idx := idx + 1
      if ci.isUnsafe || unsafeRec then
        let reason := if ci.isUnsafe && unsafeRec then "isUnsafe+isUnsafeRecName"
          else if ci.isUnsafe then "isUnsafe" else "isUnsafeRecName"
        exclLines := exclLines.push s!"{nameKey n}\t{mods[i]!}\t{kindStr ci}\t{reason}"
        exclCounts := exclCounts.insert s!"{kindStr ci}\t{reason}" ((exclCounts.getD s!"{kindStr ci}\t{reason}" 0) + 1)
  -- second route for the constant count: the kernel constant map, grouped by getModuleIdxFor?
  let mut byMod : Std.HashMap Nat Nat := {}
  let mut mapTotal := 0
  for (n, _) in env.constants.map₁.toArray do
    mapTotal := mapTotal + 1
    if let some mi := env.getModuleIdxFor? n then
      byMod := byMod.insert mi.toNat ((byMod.getD mi.toNat 0) + 1)
  for i in [0:modNames.size] do
    rows := rows.push { table := "sem:constant_by_module_idx", module := mods[i]!, key := "",
                        count := byMod.getD i 0, accessor := "env.constants.map₁+env.getModuleIdxFor?" }
  rows := rows.push { table := "sem:constant_total", module := "*", key := "", count := mapTotal,
                      accessor := "env.constants.map₁.size(toList)" }
  -- generic per-module entry counts of every persistent extension
  let exts ← allExts
  let mut census : Array String := #["extension\tlevel\tmodules_with_entries\tentries"]
  for ext in exts do
    let mut extTotal := 0
    let mut withEntries := 0
    for i in [0:modNames.size] do
      let k := moduleEntryCount ext env i (if level == .server then .server else .exported)
      if k > 0 then
        withEntries := withEntries + 1
        extTotal := extTotal + k
        rows := rows.push { table := s!"ext:{ext.name}", module := mods[i]!, key := "", count := k,
                            accessor := s!"persistentEnvExtensionsRef[{ext.name}].getModuleEntries" }
    census := census.push s!"{ext.name}\t{lvl}\t{withEntries}\t{extTotal}"
  -- semantic counts per module of the constant
  let simpThms ← runMeta env getSimpTheorems
  let semRows ← runMeta env do
    let mut acc : Std.HashMap (String × String × String) (Nat × String) := {}
    for i in [0:modNames.size] do
      let data := env.header.moduleData[i]!
      for n in data.constNames do
        for (t, k, a) in ← semantic env simpThms n do
          let key := (t, mods[i]!, k)
          acc := acc.insert key (((acc.getD key (0, a)).1) + 1, a)
    return acc.toArray.map fun ((t, m, k), (c, a)) => ({ table := t, module := m, key := k, count := c, accessor := a } : Row)
  rows := rows ++ semRows
  -- state-level totals (no module)
  let defInsts := (defaultInstanceExtension.getState env).defaultInstances
  let mut nDef := 0
  for (_, l) in defInsts.toList do nDef := nDef + l.length
  rows := rows.push { table := "sem:default_instance_total", module := "*", key := "", count := nDef,
                      accessor := "Lean.Meta.defaultInstanceExtension.getState.defaultInstances" }
  let aliases := (getAliasState env).toList.foldl (fun s (_, l) => s + l.length) 0
  rows := rows.push { table := "sem:alias_total", module := "*", key := "", count := aliases,
                      accessor := "Lean.getAliasState" }
  -- (no namespace total: `namespacesExt` and its state are private to `Lean.Namespace` in 4.37;
  -- its module entries are counted generically above)
  rows := rows.push { table := "sem:simp_lemma_names_total", module := "*", key := "",
                      count := simpThms.lemmaNames.fold (fun s _ => s + 1) 0,
                      accessor := "Lean.Meta.getSimpTheorems.lemmaNames" }
  rows := rows.push { table := "sem:simp_to_unfold_total", module := "*", key := "",
                      count := simpThms.toUnfold.fold (fun s _ => s + 1) 0,
                      accessor := "Lean.Meta.getSimpTheorems.toUnfold" }
  rows := rows.push { table := "sem:simp_erased_total", module := "*", key := "",
                      count := simpThms.erased.fold (fun s _ => s + 1) 0,
                      accessor := "Lean.Meta.getSimpTheorems.erased" }
  let lines := rows.map (rowLine lvl)
  let lines := lines.qsort (· < ·)
  writeLines (outDir / s!"expected-tables.{lvl}.tsv")
    (#["table\tlevel\tmodule\tkey\tcount\taccessor"] ++ lines)
  writeLines (outDir / s!"extension-census.{lvl}.tsv") census
  if level == .private then
    writeLines (outDir / "init-modules.txt") mods
    writeLines (outDir / "init-constants.tsv") constLines
    writeLines (outDir / "excluded-unsafe.tsv") exclLines
    let ec := exclCounts.toArray.qsort (fun a b => a.1 < b.1)
    writeLines (outDir / "excluded-unsafe.counts.tsv")
      (#["kind\treason\tcount"] ++ ec.map (fun (k, c) => s!"{k}\t{c}") ++ #[s!"TOTAL\t*\t{exclLines.size - 1}"])
    -- every option declaration this process has registered (`getOptionDecls`,
    -- `Lean/Data/Options.lean`), sorted by name text (gatekeeper GK-8 (3))
    let decls ← getOptionDecls
    let mut opt : Array String := #[]
    for (n, d) in decls.toList do
      let (ty, v) := dataValueStr d.defValue
      let dep := match d.deprecation? with
        | some x => (Json.mkObj [("since", Json.str x.since),
            ("text", match x.text? with | some s => Json.str s | none => Json.null),
            ("newName", match x.newName? with | some n => Json.str (nameKey n) | none => Json.null)]).compress
        | none => ""
      opt := opt.push s!"{nameKey n}\t{ty}\t{v}\t{nameKey d.declName}\t{(Json.str d.descr).compress}\t{dep}"
    writeLines (outDir / "options.tsv") (#["name\ttype\tdefault\tdecl_name\tdescr\tdeprecation"] ++ opt.qsort (· < ·))
    -- mdata census over the safe constants
    let mut md : Array String := #["name\tmdata_tree_count"]
    let mut memo : Std.HashMap Expr Nat := {}
    let mut withMdata := 0
    let mut mdTotal := 0
    for i in [0:modNames.size] do
      for n in env.header.moduleData[i]!.constNames do
        let some ci := env.find? n | continue
        if ci.isUnsafe || (Compiler.isUnsafeRecName? n).isSome then continue
        let mut k := 0
        for e in exportedExprs ci do
          let (c, m') := (mdataTree e).run memo
          memo := m'
          k := k + c
        if k > 0 then
          withMdata := withMdata + 1
          mdTotal := mdTotal + k
          md := md.push s!"{nameKey n}\t{k}"
    md := md.push s!"TOTAL\t{mdTotal}"
    writeLines (outDir / "mdata-census.tsv") md
    -- every inductive block of the environment (D4 of the Std design: the second route of the
    -- nested classes and the mutual grouping of `expected-replay.py`): one line per block, keyed
    -- by its first type, at the first module that has it, with Lean's `InductiveVal` fields
    let mut blocks : Array String := #["first_type\tmodule\ttypes\tnum_params\tnum_indices\tnum_nested\tis_unsafe\tis_rec\tall"]
    let mut seenInd : NameHashSet := {}
    for i in [0:modNames.size] do
      for n in env.header.moduleData[i]!.constNames do
        if seenInd.contains n then continue
        seenInd := seenInd.insert n
        let some (.inductInfo v) := env.find? n | continue
        if v.all.head? != some n then continue
        let allText := ",".intercalate (v.all.map nameKey)
        blocks := blocks.push s!"{nameKey n}\t{mods[i]!}\t{v.all.length}\t{v.numParams}\t{v.numIndices}\t{v.numNested}\t{if v.isUnsafe then 1 else 0}\t{if v.isRec then 1 else 0}\t{allText}"
    writeLines (outDir / "inductive-blocks.tsv") blocks
    -- exported parts against the private environment
    let mut ev : Array String := #["module\tpriv_consts\texpo_consts\tpriv_bodies\texpo_bodies\tdropped\tvalue_hidden\tsame\tchanged\textra"]
    let mut diffs : Array String := #["module\tname\toutcome\tkinds"]
    let mut tot : ExpoCounts := {}
    for i in [0:modNames.size] do
      let (c, d) ← compareExported modNames[i]! env.header.moduleData[i]!.constants
      ev := ev.push s!"{mods[i]!}\t{c.privConsts}\t{c.expoConsts}\t{c.privBodies}\t{c.expoBodies}\t{c.dropped}\t{c.hidden}\t{c.same}\t{c.changed}\t{c.extra}"
      diffs := diffs ++ d
      tot := { privConsts := tot.privConsts + c.privConsts, expoConsts := tot.expoConsts + c.expoConsts,
               privBodies := tot.privBodies + c.privBodies, expoBodies := tot.expoBodies + c.expoBodies,
               dropped := tot.dropped + c.dropped, hidden := tot.hidden + c.hidden, same := tot.same + c.same,
               changed := tot.changed + c.changed, extra := tot.extra + c.extra }
    ev := ev.push s!"TOTAL\t{tot.privConsts}\t{tot.expoConsts}\t{tot.privBodies}\t{tot.expoBodies}\t{tot.dropped}\t{tot.hidden}\t{tot.same}\t{tot.changed}\t{tot.extra}"
    writeLines (outDir / "exported-vs-private.tsv") ev
    writeLines (outDir / "exported-diffs.tsv") diffs
    IO.println s!"MDATA\tconstants_with_mdata={withMdata}\tnodes={mdTotal}"
    IO.println s!"EXPORTED_VS_PRIVATE\tpriv={tot.privConsts}\texpo={tot.expoConsts}\tpriv_bodies={tot.privBodies}\texpo_bodies={tot.expoBodies}\tdropped={tot.dropped}\thidden={tot.hidden}\tsame={tot.same}\tchanged={tot.changed}\textra={tot.extra}"
  else
    -- the constants of the exported-level environment, per module
    let mut ec : Array String := #["name\tmodule\tkind\thas_value"]
    -- the excluded constants of this level, by the probe's rule (`isUnsafe`, or the compiler's
    -- `isUnsafeRecName?`), first module only (one line per constant of the environment)
    let mut ex : Array String := #["name\tmodule\tkind\treason"]
    let mut seen : NameHashSet := {}
    for i in [0:modNames.size] do
      for n in env.header.moduleData[i]!.constNames do
        let some ci := env.find? n | throw (IO.userError s!"listed constant {n} not found")
        ec := ec.push s!"{nameKey n}\t{mods[i]!}\t{kindStr ci}\t{if ci.hasValue (allowOpaque := true) then 1 else 0}"
        let unsafeRec := (Compiler.isUnsafeRecName? n).isSome
        if !seen.contains n && (ci.isUnsafe || unsafeRec) then
          ex := ex.push s!"{nameKey n}\t{mods[i]!}\t{kindStr ci}\t{if ci.isUnsafe && unsafeRec then "isUnsafe+isUnsafeRecName" else if ci.isUnsafe then "isUnsafe" else "isUnsafeRecName"}"
        seen := seen.insert n
    writeLines (outDir / s!"{lvl}-constants.tsv") ec
    writeLines (outDir / s!"excluded-unsafe.{lvl}.tsv") ex
  let t2 ← IO.monoNanosNow
  IO.println s!"COUNTS\tlevel={lvl}\tmodules={modNames.size}\tconstants={total}\tmap_total={mapTotal}\trows={rows.size}\textensions={exts.size}\timport_s={(t1 - t0).toFloat / 1e9}\tprobe_s={(t2 - t1).toFloat / 1e9}"
  return 0

def importText (i : Import) : String :=
  let pub := if i.isExported then "public " else ""
  let met := if i.isMeta then "meta " else ""
  let all := if i.importAll then "all " else ""
  pub ++ met ++ "import " ++ all ++ toString i.module

/-- The `level` mode: what module `m` sees of its imports at `level`. -/
def levelMode (m : Name) (level : OLeanLevel) (out : System.FilePath) : IO UInt32 := do
  let imps ← moduleImports m
  unsafe enableInitializersExecution
  let env ← importModules imps {} (loadExts := true) (level := level)
  let mut consts := 0
  let mut bodies := 0
  let mut kinds : Std.HashMap String Nat := {}
  for (_, ci) in env.constants.map₁.toArray do
    consts := consts + 1
    if ci.hasValue (allowOpaque := true) then bodies := bodies + 1
    kinds := kinds.insert (kindStr ci) ((kinds.getD (kindStr ci) 0) + 1)
  let lvl := if level == .private then "private" else "exported"
  let ks := kinds.toArray.qsort (fun a b => a.1 < b.1)
  let impText := ",".intercalate (imps.toList.map importText)
  writeLines out (#["module\tlevel\timports\tloaded_modules\tconstants\tbodies"] ++
    #[s!"{nameKey m}\t{lvl}\t{impText}\t{env.header.moduleNames.size}\t{consts}\t{bodies}"] ++
    ks.map (fun (k, c) => s!"kind\t{lvl}\t{k}\t\t{c}\t"))
  IO.println s!"LEVEL\tmodule={m}\tlevel={lvl}\tloaded_modules={env.header.moduleNames.size}\tconstants={consts}\tbodies={bodies}"
  return 0


/-- An import spec of the `hash` mode: `[public+][meta+][all+]MODULE` (the flags of `Import`). -/
def parseImportSpec (t : String) : Import := Id.run do
  let parts := t.splitOn "+"
  let m := parts.getLast!
  let flags := parts.dropLast
  return { module := m.toName, isExported := flags.contains "public", isMeta := flags.contains "meta",
           importAll := flags.contains "all" }

/-- The `hash` mode: `importModules` as Lean's header processing does it
(`Lean/Elab/Import.lean:141-160`, `processHeaderCore`: a `module` file imports at `.exported`,
in the server at `.server`, a non-module file at `.private`), then one hash line per constant. -/
def hashMode (imports : Array Import) (level : OLeanLevel) (out : System.FilePath) : IO UInt32 := do
  unsafe enableInitializersExecution
  let env ← importModules imports {} (loadExts := true) (level := level)
  let lines := H.hashLines env
  writeLines out lines
  IO.println s!"HASH\tlevel={levelName level}\tmodules={env.header.moduleNames.size}\tconstants={lines.size}\timports={",".intercalate (imports.toList.map importText)}"
  return 0

end LP

/-- `--base-root M` (repeatable, lowest library first): the roots imported before `--root` at the
private level of `tables`, `values` and `docs` (a layered dump's canonical environment,
`importModules #[M…, R]`). -/
def baseRoots : List String → Array Name
  | "--base-root" :: m :: r => #[m.toName] ++ baseRoots r
  | _ :: r => baseRoots r
  | [] => #[]

def main (argv : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let rec get (k : String) : List String → Option String
    | a :: b :: r => if a == k then some b else get k (b :: r)
    | _ => none
  let level : OLeanLevel := match get "--level" argv with
    | some "exported" => .exported
    | some "server" => .server
    | _ => .private
  match argv with
  | "tables" :: _ =>
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required"; return 2
    LP.tables level (baseRoots argv |>.push root.toName) ((get "--modules" argv).getD "") out
  | "level" :: _ =>
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    let some m := get "--module" argv | IO.eprintln "--module M required"; return 2
    LP.levelMode m.toName level out
  | "hash" :: _ =>
    -- `hash --out FILE (--modules FILE | --import SPEC… ) [--module] [--server] [--level L]`:
    -- `--modules`: every listed module as a `public import` (the dump's exported-level import);
    -- `--import SPEC`: a header, SPEC = `[public+][meta+][all+]MODULE`; the level is
    -- `.exported` for a `module` importer (`--module`), `.server` with `--server`, else `.private`,
    -- unless `--level` names one
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    let rec specs : List String → Array String
      | "--import" :: m :: r => #[m] ++ specs r
      | _ :: r => specs r
      | [] => #[]
    let imports ← match get "--modules" argv with
      | some f => do
        let ls ← IO.FS.lines f
        pure <| (ls.filter (!·.isEmpty)).map fun l => ({ module := LP.nameOfKey l, isExported := true } : Import)
      | none => pure ((specs argv).map LP.parseImportSpec)
    if imports.isEmpty then IO.eprintln "--modules FILE or --import SPEC required"; return 2
    let lvl : OLeanLevel := match get "--level" argv with
      | some "private" => .private
      | some "exported" => .exported
      | some "server" => .server
      | _ => if argv.contains "--server" then .server else if argv.contains "--module" then .exported else .private
    LP.hashMode imports lvl out
  | "leanexport" :: rest =>
    let some namesFile := get "--names" argv | IO.eprintln "--names FILE required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required"; return 2
    let opts := rest.filter fun a => a.startsWith "--" && a != "--names" && a != "--out" && a != "--root" && a != root
    let names := ((← IO.FS.lines namesFile).filter (!·.isEmpty)).map LP.nameOfKey
    let env ← importModules #[{ module := root.toName }] {}
    let h ← IO.FS.Handle.mk out .write
    let old ← IO.setStdout (IO.FS.Stream.ofHandle h)
    LeanExport.dumpEnv env (some names.toList) opts
    h.flush
    let _ ← IO.setStdout old
    IO.println s!"LEANEXPORT\tnames={names.size}\topts={opts}"
    return 0
  | "values" :: _ =>
    -- `values --level L --root R --out DIR [--modules FILE]` (LP/Values.lean)
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required"; return 2
    LP.V.valuesMode level (baseRoots argv |>.push root.toName) ((get "--modules" argv).map System.FilePath.mk) out
  | "docs" :: _ =>
    -- `docs --level L --root R --out DIR [--modules FILE]` (LP/Docs.lean)
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required"; return 2
    LP.D.docsMode level (baseRoots argv |>.push root.toName) ((get "--modules" argv).map System.FilePath.mk) out
  | "header" :: _ =>
    -- `header --text FILE --out PREFIX [--server]` (LP/Header.lean)
    let some text := get "--text" argv | IO.eprintln "--text FILE required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out PREFIX required"; return 2
    LP.Hdr.headerMode text (argv.contains "--server") out
  | _ => IO.eprintln "usage: libraryprobe tables|level|hash|leanexport|values|docs|header ..."; return 64
