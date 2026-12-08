/-
LD.Run: one level of the library dump in one process.

* `importModules` at the level (`Lean/Environment.lean:2918`): `private` imports the root module
  (`--root`, e.g. `Init` or `Std`) as a non-module file does; `exported` imports every module of the private run's module list as a plain
  `public import`, the view a module file importing it without `all` gets.
* Layered dumps (`--base DIR`, repeatable, lowest library first): the private level imports the
  bases' roots and then the root (`importModules #[B1, …, R]`), the exported and server levels every
  module of the bases' `modules.txt` and then of the dump's own list. The bases' module lists must be
  the exact prefix of the environment's module list (else exit 7, naming the first differing
  index). The dump OWNS the modules after that prefix: every per-module table, the `module` and
  `constant` rows, `constant_copy` and `modules.txt` cover own modules only, and the export holds the
  constants whose first module is an own module (`TabState.skipBelow`); a base's constant is referred
  to by name. Without `--base` the behaviour is unchanged (no base, every module is own).
* The declarations: every constant of every own module, in module order and within a module in
  the order of its `.olean` part (`ModuleData.constNames`), once per name (a theorem realized in
  several modules is one constant of the environment: the record is the copy `env.find?` resolves,
  which is the LAST subsuming copy in module order, `resolveImportedEntry`,
  `Lean/Environment.lean:2707-2714`, attributed to the FIRST module that has the name,
  `getModuleIdxFor?`), without the excluded ones (`LD/Basic.lean` `exclusion`, by the
  safety field: `isUnsafe`, or `isPartial`; plan D7, gatekeeper GK-14). They go through
  `dumpConstantE`, the port of `LeanExport.dumpConstant` with the exact pool (`LD/Basic.lean`),
  as `LeanExport.dumpEnv` does it (`LeanExport/Basic.lean`, `dumpEnv`), into `<base>.ndjson`
  (`<base>` is the root module's name text, `.exported` / `.server` appended at those levels;
  the private level writes it to `root-module.txt` for the readers of the dump).
* `server` (gatekeeper GK-9): the exported level's constants and the `.olean.server` parts' entries;
  `run.sh` keeps only its tables and extra pool (its export equals the exported one).
* The tables (`LD.Tables`) on the same `LeanExport.State`; new pool records go to
  `<base>.extra.ndjson`.
* `exported` only: the visibility record of every constant of the private run.
-/
import LD.Tables
open Lean Meta

namespace LD

structure Cfg where
  level : OLeanLevel
  /-- the root module of the dump (`--root`): the private level imports it -/
  root : Name
  out : System.FilePath
  /-- module list of the private run (`modules.txt`), for the exported level -/
  modules : Option System.FilePath := none
  /-- exported level only: write the visibility record (needs the private run's files in `out`);
  `--no-visibility` turns it off, for a dump of an arbitrary import set (premise check, part 1g) -/
  visibility : Bool := true
  /-- the base dumps (`--base DIR`, lowest library first): their `root-module.txt` and
  `modules.txt` are read; empty: the dump has no base -/
  bases : Array System.FilePath := #[]
  command : String := ""

def levelStr : OLeanLevel → String
  | .private => "private" | .exported => "exported" | .server => "server"

/-- The canonical text of a name (the JSON array of its components), as the probe writes it. -/
def nameKey (n : Name) : String :=
  (Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)).compress

def nameOfKey (l : String) : Name :=
  match Json.parse l with
  | .ok (.arr cs) => cs.foldl (init := Name.anonymous) fun n c =>
    match c with
    | .str s => n.str s
    | .num k => n.num k.mantissa.toNat
    | _ => n
  | _ => l.toName

/-- The declarations to export, in order, and the `constant` rows of every module of the
environment (base modules included: `first` means that no earlier module of the environment has the
name). A declaration is listed only when its first module is an own module (index `nBase` or
above); the callers emit rows of own modules only. -/
def constantList (env : Environment) (nBase : Nat := 0) : Array Name × Array (Nat × Nat × Name × String × Bool × Option String) := Id.run do
  let mut seen : NameHashSet := {}
  let mut out : Array Name := #[]
  let mut rows := #[]
  for h : i in [0:env.header.moduleNames.size] do
    let data := env.header.moduleData[i]!
    for h : k in [0:data.constNames.size] do
      let n := data.constNames[k]
      let first := !seen.contains n
      let ci := (env.find? n).getD (data.constants[k]?.getD (.axiomInfo { name := n, levelParams := [], type := .sort .zero, isUnsafe := false }))
      let ex := exclusion ci
      rows := rows.push (i, k, n, kindStr ci, first, ex)
      if first then
        seen := seen.insert n
        if ex.isNone && i ≥ nBase then out := out.push n
  return (out, rows)

/-- The tables over every simp set and simproc set Lean has registered, sorted by extension name
(`simpExtensionMapRef`, `SimpTheorems.lean:899`; `simprocExtensionMapRef`, `Simproc.lean:368`),
plus the `norm_cast` sets that are made with `mkSimpExt` and not registered there
(`NormCast.lean:98,114`). -/
def registryTables : IO (Array Table) := do
  let simps ← simpExtensionMapRef.get
  let mut setNames : Array Name := simps.toArray.map (·.2.ext.name)
  for e in #[NormCast.pushCastExt, NormCast.normCastExt.up, NormCast.normCastExt.down, NormCast.normCastExt.squash] do
    unless setNames.contains e.ext.name do setNames := setNames.push e.ext.name
  let names := setNames.qsort (fun a b => a.toString < b.toString)
  let procs ← Simp.simprocExtensionMapRef.get
  let pnames := (procs.toArray.map (·.2.ext.name)).qsort (fun a b => a.toString < b.toString)
  return names.map simpSetTable ++ pnames.map simprocSetTable

def dataValueText : DataValue → String × String
  | .ofString s => ("String", (Json.str s).compress)
  | .ofBool b => ("Bool", toString b)
  | .ofName n => ("Name", nameKey n)
  | .ofNat n => ("Nat", toString n)
  | .ofInt i => ("Int", toString i)
  | .ofSyntax _ => ("Syntax", "<syntax>")

/-- Tables that are not module entries of an extension: the module list and import graph, the
`constant` rows, the builtin simprocs of the Lean binary, the `linter.*` options. -/
def otherTables (env : Environment) (rows : Array (Nat × Nat × Name × String × Bool × Option String))
    (modJs : Array Json) (nBase : Nat := 0) : M Unit := do
  for h : i in [nBase:env.header.moduleNames.size] do
    let data := env.header.moduleData[i]!
    let imps ← data.imports.mapM fun imp => return Json.mkObj [("module", ← jn imp.module),
      ("public", jbool imp.isExported), ("meta", jbool imp.isMeta), ("all", jbool imp.importAll)]
    emit "module" [("module", modJs[i]!), ("idx", jnat i), ("isModule", jbool data.isModule),
      ("imports", Json.arr imps)]
  for (i, k, n, kind, first, ex) in rows do
    if i < nBase then continue
    emit "constant" [("module", modJs[i]!), ("pos", jnat k), ("name", ← jn n), ("kind", jstr kind),
      ("first", jbool first), ("excluded", match ex with | some r => jstr r | none => Json.null)]
  -- the builtin simprocs registered by the Lean binary (`Simproc.lean:23-34,116-119`); their
  -- order in each tree is Lean's (`DiscrTree.toArray`, `Lean/Meta/DiscrTree/Util.lean:239`)
  declareTable "builtin_simproc_decl"
  let decls ← Simp.builtinSimprocDeclsRef.get
  for (n, ks) in decls.keys.toArray.qsort (fun a b => a.1.toString < b.1.toString) do
    emit "builtin_simproc_decl" [("module", Json.null), ("declName", ← jn n), ("keys", ← keysJson ks)]
  declareTable "builtin_simproc"
  for (set, ref) in #[("simprocs", Simp.builtinSimprocsRef), ("seval", Simp.builtinSEvalprocsRef)] do
    let s ← ref.get
    for (phase, t) in #[("pre", s.pre), ("post", s.post)] do
      let arr := t.toArray
      for h : q in [0:arr.size] do
        let (path, e) := arr[q]
        emit "builtin_simproc" [("module", Json.null), ("set", jstr set), ("phase", jstr phase), ("seq", jnat q),
          ("path", ← keysJson path), ("declName", ← jn e.declName), ("post", jbool e.post),
          ("keys", ← keysJson e.keys)]
  -- every option this process has registered (Lean's builtin options and the initializers of the
  -- imported modules), `getOptionDecls` (`Lean/Data/Options.lean`), sorted by name text
  -- (gatekeeper GK-8 (3)); `OptionDecl` has no group field in 4.37 (`Lean/Data/Options.lean:92`)
  declareTable "option"
  let decls := (← getOptionDecls).toArray.qsort (fun a b => a.1.toString < b.1.toString)
  for (n, d) in decls do
    let (ty, v) := dataValueText d.defValue
    let dep ← match d.deprecation? with
      | some x => pure (Json.mkObj [("since", jstr x.since), ("text", match x.text? with | some t => jstr t | none => Json.null),
          ("newName", ← jopt jn x.newName?)])
      | none => pure Json.null
    emit "option" [("module", Json.null), ("name", ← jn n), ("type", jstr ty), ("default", jstr v),
      ("declName", ← jn d.declName), ("descr", jstr d.descr), ("deprecation", dep)]
  -- the copy each module holds of a constant that has rows in several modules (a theorem realized
  -- in several modules, `eq_1`/`eq_def`/...): `ModuleData.constants[k]`, the module's own record,
  -- while the export holds the copy `env.find?` resolves (`resolveImportedEntry`,
  -- `Lean/Environment.lean:2707`); `envCopy` says whether this copy is that one (`Expr.equal` of
  -- type and value, equal level parameters and kind) (gatekeeper GK-6 (2))
  declareTable "constant_copy"
  let mut nRows : Std.HashMap Name Nat := {}
  for (_, _, n, _, _, _) in rows do nRows := nRows.insert n (nRows.getD n 0 + 1)
  for (i, k, n, kind, _, ex) in rows do
    if i < nBase || nRows.getD n 0 < 2 then continue
    let some ci := env.header.moduleData[i]!.constants[k]? | throw (IO.userError s!"no constant {k} in module {i}")
    let val? := ci.value? (allowOpaque := true)
    let envCopy := match env.find? n with
      | some e => kindStr e == kindStr ci && e.levelParams == ci.levelParams && e.type.equal ci.type &&
          (match e.value? (allowOpaque := true), val? with
           | some a, some b => a.equal b
           | none, none => true
           | _, _ => false)
      | none => false
    let extra : List (String × Json) ← match ci with
      | .thmInfo v => pure [("all", ← jnl v.all)]
      | .defnInfo v => pure [("all", ← jnl v.all), ("hints", hintsJson v.hints), ("safety", safetyJson v.safety)]
      | .opaqueInfo v => pure [("all", ← jnl v.all), ("isUnsafe", jbool v.isUnsafe)]
      | .axiomInfo v => pure [("isUnsafe", jbool v.isUnsafe)]
      | _ => pure []
    emit "constant_copy" ([("module", modJs[i]!), ("pos", jnat k), ("name", ← jn n), ("kind", jstr (kindStr ci)),
      ("rowKind", jstr kind), ("excluded", match ex with | some r => jstr r | none => Json.null),
      ("levelParams", ← jnl ci.levelParams), ("type", ← je ci.type), ("value", ← jopt je val?),
      ("envCopy", jbool envCopy)] ++ extra)

/-- The constants a declaration's expressions use that the environment does not have (at the
exported level: private constants that an exposed value or a type refers to; `exportedExprs` as
LeanExport writes them). One record per (declaration, part, missing constant), in list order. -/
def dangling (env : Environment) (list : Array Name) : M Nat := do
  declareTable "dangling"
  let mut n := 0
  for c in list do
    let some ci := env.find? c | continue
    let parts : Array (String × Expr) := match ci with
      | .defnInfo v => #[("type", v.type), ("value", v.value)]
      | .thmInfo v => #[("type", v.type), ("value", v.value)]
      | .opaqueInfo v => #[("type", v.type), ("value", v.value)]
      | .recInfo v => #[("type", v.type)] ++ v.rules.toArray.map (("rule", ·.rhs))
      | ci => #[("type", ci.type)]
    for (part, e) in parts do
      let used := e.getUsedConstants.qsort (fun a b => a.quickLt b)
      for u in used do
        if (env.find? u).isNone then
          n := n + 1
          emit "dangling" [("module", Json.null), ("name", ← jn c), ("part", jstr part), ("missing", ← jn u)]
  return n

/-- The visibility record (exported level): for every `constant` row of the private run, whether
the module's exported part has the constant, and whether its value is exposed. -/
def visibility (env : Environment) (privNames : Array Name) (privConstLines : Array String)
    (privModules : Array Name) : M Unit := do
  declareTable "visibility"
  let mut byModule : Std.HashMap Name (Std.HashMap Name ConstantInfo) := {}
  for h : i in [0:env.header.moduleNames.size] do
    let mut m : Std.HashMap Name ConstantInfo := {}
    for ci in env.header.moduleData[i]!.constants do m := m.insert ci.name ci
    byModule := byModule.insert env.header.moduleNames[i] m
  for line in privConstLines do
    let .ok j := Json.parse line | throw (IO.userError s!"bad constant record {line}")
    let .ok mi := j.getObjValAs? Nat "module" | throw (IO.userError s!"bad constant record {line}")
    let .ok ni := j.getObjValAs? Nat "name" | throw (IO.userError s!"bad constant record {line}")
    let .ok kind := j.getObjValAs? String "kind" | throw (IO.userError s!"bad constant record {line}")
    let .ok pos := j.getObjValAs? Nat "pos" | throw (IO.userError s!"bad constant record {line}")
    let modName := privNames[mi]!
    let n := privNames[ni]!
    unless privModules.contains modName do throw (IO.userError s!"module {modName} not in the module list")
    let some m := byModule[modName]? | throw (IO.userError s!"module {modName} not loaded at the exported level")
    let (visible, value, ekind) := match m[n]? with
      | some ci => (true, if ci.hasValue (allowOpaque := true) then "exposed" else
          (if kind == "defn" || kind == "thm" || kind == "opaque" then "hidden" else "none"), Json.str (kindStr ci))
      | none => (false, "none", Json.null)
    emit "visibility" [("module", toJson mi), ("pos", jnat pos), ("name", toJson ni), ("kind", jstr kind),
      ("visible", jbool visible), ("value", jstr value), ("exportedKind", ekind)]

/-- Write every table to `<dir>/<table>.jsonl` and the list of tables with their extensions. -/
def writeTables (dir : System.FilePath) (st : TabState) (exts : Array (String × Name)) : IO Unit := do
  IO.FS.createDirAll dir
  for t in st.order do
    writeLines (dir / s!"{t}.jsonl") (st.tables.getD t #[])
  let rows := exts.map fun (t, e) => s!"{t}\t{e}"
  writeLines (dir / "TABLES.tsv") (#["table\textension"] ++ rows)

def run (cfg : Cfg) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let lvl := levelStr cfg.level
  -- the bases: each one's root (one line of `root-module.txt`) and module list
  let mut baseRoots : Array Name := #[]
  let mut baseModules : Array Name := #[]
  for b in cfg.bases do
    let rl := (← IO.FS.lines (b / "root-module.txt")).filter (!·.isEmpty)
    unless rl.size == 1 do
      throw (IO.userError s!"{b / "root-module.txt"}: {rl.size} roots; this version reads exactly one")
    baseRoots := baseRoots.push (nameOfKey rl[0]!)
    baseModules := baseModules ++ ((← IO.FS.lines (b / "modules.txt")).filter (!·.isEmpty)).map nameOfKey
  let nBase := baseModules.size
  let ownListed ← match cfg.level, cfg.modules with
    | .private, _ => pure #[]
    | _, some f => do
      let ls ← IO.FS.lines f
      pure <| (ls.filter (!·.isEmpty)).map nameOfKey
    | _, none => throw (IO.userError "--modules FILE (modules.txt of the private run) is required at the exported level")
  let imports : Array Import := match cfg.level with
    | .private => (baseRoots.push cfg.root).map fun r => ({ module := r } : Import)
    | _ => (baseModules ++ ownListed).map fun m => ({ module := m, isExported := true } : Import)
  unsafe enableInitializersExecution
  let env ← importModules imports {} (loadExts := true) (level := cfg.level)
  let t1 ← IO.monoNanosNow
  -- the prefix assertion: the bases' modules are the first modules of the environment, in order;
  -- at the exported and server levels the rest is the dump's own list
  let envMods := env.header.moduleNames
  let expectedPrefix := if cfg.level == .private then baseModules else baseModules ++ ownListed
  for h : j in [0:expectedPrefix.size] do
    if envMods[j]? != some expectedPrefix[j] then
      IO.eprintln s!"PREFIX\tindex={j}\texpected={expectedPrefix[j]}\tenvironment={(envMods[j]?).getD .anonymous}\tbase_modules={nBase}"
      return 7
  if cfg.level != .private && envMods.size != expectedPrefix.size then
    IO.eprintln s!"PREFIX\tindex={expectedPrefix.size}\texpected=<end>\tenvironment={(envMods[expectedPrefix.size]?).getD .anonymous}\tbase_modules={nBase}"
    return 7
  -- the exported and server levels continue the private run of the same root
  if cfg.level != .private && cfg.visibility then
    let recorded ← IO.FS.lines (cfg.out / "root-module.txt")
    unless recorded == #[nameKey cfg.root] do
      throw (IO.userError s!"--root {cfg.root} differs from the private run's root-module.txt {recorded}")
  -- the server level has the exported level's constants (`ImportedModule.mainModule?`,
  -- `Lean/Environment.lean:2429-2433`) and the `.olean.server` parts' entries; its export file is
  -- the same as the exported one (run.sh checks it byte for byte and keeps only the extra pool)
  let rootText := cfg.root.toString (escape := false)
  let base := match cfg.level with
    | .private => rootText | .exported => s!"{rootText}.exported" | .server => s!"{rootText}.server"
  if cfg.level == .server then serverEntriesRef.set true
  let (list, rows) := constantList env nBase
  let ownRows := rows.filter (·.1 ≥ nBase)
  -- private-level inputs of the visibility record
  let (privNames, privConst, privModules) ← if cfg.level != .exported || !cfg.visibility then pure (#[], #[], #[]) else do
    let n1 ← readExportNames (cfg.out / s!"{rootText}.ndjson")
    -- the extra file continues the numbering of the export
    let names ← readExportNames (cfg.out / s!"{rootText}.extra.ndjson") n1
    let consts ← IO.FS.lines (cfg.out / "tables.private" / "constant.jsonl")
    let mods ← IO.FS.lines (cfg.modules.getD "")
    pure (names, consts, mods.filter (!·.isEmpty) |>.map nameOfKey)
  let exportFile := cfg.out / s!"{base}.ndjson"
  let extraFile := cfg.out / s!"{base}.extra.ndjson"
  IO.FS.createDirAll cfg.out
  let regTables ← registryTables
  let allTables := fixedTables ++ extraTables ++ regTables
  let stdout ← IO.getStdout
  let hExport ← IO.FS.Handle.mk exportFile .write
  let hExtra ← IO.FS.Handle.mk extraFile .write
  let t2Ref ← IO.mkRef t1
  let (tabState, nNames, nExprs) ← LeanExport.M.run env do
    let _ ← IO.setStdout (IO.FS.Stream.ofHandle hExport)
    -- `LeanExport.initState` (the `recursorMap`, `ignoreMissing`): at the exported level an
    -- exposed value can refer to a private constant the level does not load (table `dangling`);
    -- it is then skipped, as LeanExport's `--ignore-missing` does
    LeanExport.initState env (if cfg.level == .private then ["--export-mdata"] else ["--export-mdata", "--ignore-missing"])
    LeanExport.dumpMetadata
    let ((), tabs) ← (show M Unit from do
      modify fun s => { s with skipBelow := nBase }
      -- `LeanExport.dumpEnv` with our list (LeanExport/Basic.lean, `dumpEnv`), through the port
      -- `dumpConstantE` and its exact pool (GK-1)
      for c in list do
        dumpConstantE c
      hExport.flush
      t2Ref.set (← IO.monoNanosNow)
      let _ ← IO.setStdout (IO.FS.Stream.ofHandle hExtra)
      -- the name records of the own modules (a base module's name is written only where a record
      -- refers to it, inside `module.imports`)
      let mut modJs : Array Json := Array.replicate nBase Json.null
      for i in [nBase:env.header.moduleNames.size] do
        modJs := modJs.push (← jn env.header.moduleNames[i]!)
      for t in allTables do
        declareTable t.name
        for i in [nBase:env.header.moduleNames.size] do
          t.dump env i modJs[i]!
      otherTables env rows modJs nBase
      let _ ← dangling env list
      if cfg.level == .exported && cfg.visibility then
        visibility env privNames privConst privModules).run {}
    hExtra.flush
    let st ← get
    return (tabs, st.visitedNames.size, tabs.exprKeys.size)
  let _ ← IO.setStdout stdout
  let t3 ← IO.monoNanosNow
  writeTables (cfg.out / s!"tables.{lvl}") tabState (allTables.map fun t => (t.name, t.ext))
  if cfg.level == .private then
    writeLines (cfg.out / "modules.txt") ((env.header.moduleNames.extract nBase env.header.moduleNames.size).map nameKey)
    writeLines (cfg.out / "root-module.txt") #[nameKey cfg.root]
  let t4 ← IO.monoNanosNow
  let t2 ← t2Ref.get
  IO.println s!"COUNTS\tlevel={lvl}\troot={rootText}\tmodules={env.header.moduleNames.size}\tbase_modules={nBase}\tlisted={list.size}\tconstant_rows={ownRows.size}\tnames={nNames}\texprs={nExprs}\ttables={tabState.order.size}\timport_s={(t1 - t0).toFloat / 1e9}\texport_s={(t2 - t1).toFloat / 1e9}\ttables_s={(t3 - t2).toFloat / 1e9}\twrite_s={(t4 - t3).toFloat / 1e9}"
  IO.println s!"COMMAND\t{cfg.command}"
  return 0

end LD
