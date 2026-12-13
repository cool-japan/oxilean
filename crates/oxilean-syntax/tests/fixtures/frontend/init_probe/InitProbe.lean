/-
Wave W11, steps S4g (entry 1) and S4l (entry 3) of oxilean-syntax (test data): what the `[init]`
declarations of ONE module add to the process-wide tables the importer's parser state reads, and
whether they plant anything that Lean runs later, measured in real Lean.

usage: lean --run InitProbe.lean <Module> <out.tsv> <doors.seeds.tsv>

The third argument is the registry table of the door tool
(`tools/lean-grammar-dump/doors/doors.seeds.tsv`): a written registry whose row is `registry <ref>
cut … data: …` holds no function (the tool checked the value type) and is reported `data`; every
other written reference is reported `plant`.

One process, one environment: `import <Module>` with every initializer of the closure run EXCEPT the
module's own (the module is put into `interpretedModInits` first, the guard of
`runInitAttrForMod`, Lean/Compiler/InitAttr.lean:214-216), a snapshot; a CONTROL run of the same
harness with no module (`runInitAttrsForModules env #[]`), a second snapshot; then the module is
taken out of that set and `runInitAttrsForModules` (InitAttr.lean:250-256, the same
`runInitAttrForMod`) runs the module's own initializers alone; a third snapshot. The importer is a
plain (non-`module`) file: `initRuntime` is true (InitAttr.lean:195), so every `[init]` declaration
runs.

The parser tables (each read by the importer's parser state or command elaboration):
  alias        parserAliasesRef               Lean/Parser/Extension.lean:233
  token        builtinTokenTable              Lean/Parser/Extension.lean:20
  kind         builtinSyntaxNodeKindSetRef    Lean/Parser/Extension.lean:23
  category / catkind / catparsers
               builtinParserCategoriesRef     Lean/Parser/Extension.lean:40
  hooks        parserAttributeHooks           Lean/Parser/Extension.lean:340
  macro        macroAttribute.tableRef        Lean/KeyedDeclsAttribute.lean:85,105
  command_elab commandElabAttribute.tableRef  same
Output: `version`, `module`, `init_entries`, `ran`, then `+<line>` / `-<line>` for every line of
the third snapshot not in the second and the reverse.

What is planted for later runs (step S4l): EVERY reference of the toolchain (a constant of a module
of `Init`, `Std`, `Lean` or `Lake` that is an `opaque` of type `IO.Ref _` / `ST.Ref _ _`, which is
what `builtin_initialize r : IO.Ref _ ← IO.mkRef _` declares) and the `tableRef` of every
`KeyedDeclsAttribute` constant of the toolchain. Their values are held across the run, so a write
makes a new object (`ptrAddrUnsafe` differs): a reference written by the module's initializers is
a line `wrote <ref> data|plant`. References written by the control run (the harness itself) are
lines `noise <ref>` and are not judged; `Lean.interpretedModInits` (the guard the probe sets) is
the line `harness`. A reference the probe cannot read is a line `unreadable <ref>`.
Premise (INIT-REFS): the process-wide state that toolchain code of an initializer can write is the
toolchain's references and keyed tables; a reference declared by a module outside the toolchain is
read only by code outside the toolchain, which is itself an entry of user code in its importers.
-/
import Lean
open Lean Lean.Parser Lean.Elab

def snap : IO (Array String) := do
  let mut out : Array String := #[]
  for (n, _) in (← parserAliasesRef.get).toList do
    out := out.push s!"alias\t{n}"
  for t in (← builtinTokenTable.get).values do
    out := out.push s!"token\t{t}"
  for (k, _) in (← builtinSyntaxNodeKindSetRef.get).toList do
    out := out.push s!"kind\t{k}"
  for (c, cat) in (← builtinParserCategoriesRef.get).toList do
    out := out.push s!"category\t{c}"
    for (k, _) in cat.kinds.toList do
      out := out.push s!"catkind\t{c}\t{k}"
    out := out.push s!"catparsers\t{c}\t{cat.tables.leadingParsers.length}\t{cat.tables.trailingParsers.length}\t{cat.tables.leadingTable.size}\t{cat.tables.trailingTable.size}"
  out := out.push s!"hooks\t{(← parserAttributeHooks.get).length}"
  for (k, es) in (← macroAttribute.tableRef.get).toList do
    for e in es do
      out := out.push s!"macro\t{k}\t{e.declName}"
  for (k, es) in (← Command.commandElabAttribute.tableRef.get).toList do
    for e in es do
      out := out.push s!"command_elab\t{k}\t{e.declName}"
  return out.qsort (· < ·)

def isToolchainModule (m : Name) : Bool :=
  m.getRoot == `Init || m.getRoot == `Std || m.getRoot == `Lean || m.getRoot == `Lake

/-- The references of the toolchain: `(name, ref)`, and the names the probe could not read. -/
unsafe def toolchainRefs (env : Environment) : IO (Array (Name × IO.Ref NonScalar) × Array Name) := do
  let mut refs : Array (Name × IO.Ref NonScalar) := #[]
  let mut unreadable : Array Name := #[]
  for h : i in [0:env.header.moduleData.size] do
   let some mod := env.header.moduleNames[i]? | continue
   unless isToolchainModule mod do continue
   for info in env.header.moduleData[i].constants do
    let c := info.name
    let ConstantInfo.opaqueInfo _ := info | continue
    let head := info.type.getAppFn.constName?
    if head == some ``IO.Ref || head == some ``ST.Ref then
      match env.evalConst (IO.Ref NonScalar) {} c (checkMeta := false) with
      | .ok r => refs := refs.push (c, r)
      | .error _ => unreadable := unreadable.push c
    else if head == some ``KeyedDeclsAttribute then
      match env.evalConst (KeyedDeclsAttribute NonScalar) {} c (checkMeta := false) with
      | .ok a => refs := refs.push (c ++ `tableRef, unsafeCast a.tableRef)
      | .error _ => unreadable := unreadable.push c
  return (refs.qsort (fun a b => a.1.toString < b.1.toString), unreadable)

/-- The values of the references now (held by the caller: a later write makes a new object). -/
def values (refs : Array (Name × IO.Ref NonScalar)) : IO (Array NonScalar) :=
  refs.mapM (·.2.get)

/-- The references whose value is another object than in `before`. -/
unsafe def written (refs : Array (Name × IO.Ref NonScalar)) (before : Array NonScalar) :
    IO (Array Name) := do
  let mut out := #[]
  for h : i in [0:refs.size] do
    let v ← refs[i].2.get
    match before[i]? with
    | some b => if ptrAddrUnsafe b != ptrAddrUnsafe v then out := out.push refs[i].1
    | none => out := out.push refs[i].1
  return out

/-- The `registry <ref> cut <src> data: …` rows of the door tool's table. -/
def dataRegistries (seeds : String) : Std.HashSet String := Id.run do
  let mut out : Std.HashSet String := {}
  for line in seeds.splitOn "\n" do
    match line.splitOn "\t" with
    | ["registry", r, "cut", _, reason] =>
      if reason.startsWith "data" then out := out.insert r
    | _ => pure ()
  return out

unsafe def main (args : List String) : IO UInt32 := do
  let [modStr, outPath, seedsPath] := args
    | throw (IO.userError "usage: InitProbe <Module> <out.tsv> <doors.seeds.tsv>")
  let m := modStr.toName
  let data := dataRegistries (← IO.FS.readFile seedsPath)
  -- The toolchain of the running `lean` (`LEAN_SYSROOT` when set), the rest from `LEAN_PATH`.
  let sysroot := (← IO.getEnv "LEAN_SYSROOT").map System.FilePath.mk |>.getD ((← IO.appDir) / "..")
  initSearchPath sysroot
  enableInitializersExecution
  interpretedModInits.modify (·.insert m)
  let env ← importModules #[{ module := m }] {} (loadExts := true)
  let some idx := env.getModuleIdx? m | throw (IO.userError s!"{m} not imported")
  let n := (regularInitAttr.ext.getModuleEntries env idx).size
  let (refs, unreadable) ← toolchainRefs env
  -- The control: the same harness with no module.
  let c0 ← values refs
  enableInitializersExecution
  withImporting (runInitAttrsForModules env #[] {})
  let noise ← written refs c0
  let s0 ← snap
  interpretedModInits.modify (·.erase m)
  let v0 ← values refs
  -- `importModules` runs inside `withImporting` (Lean/ImportingFlag.lean:54-60: the importing flag
  -- set, initializer execution disabled again at the end); the second run does the same.
  enableInitializersExecution
  withImporting (runInitAttrsForModules env #[idx] {})
  let w ← written refs v0
  let s1 ← snap
  let ran := (← interpretedModInits.get).contains m
  let set0 : Std.HashSet String := Std.HashSet.ofArray s0
  let set1 : Std.HashSet String := Std.HashSet.ofArray s1
  let mut lines : Array String :=
    #["version\tinitprobe-2", s!"module\t{m}", s!"init_entries\t{n}", s!"ran\t{ran}",
      s!"refs\t{refs.size}"]
  if (← IO.getEnv "INITPROBE_LIST_REFS").isSome then
    for (c, _) in refs do
      lines := lines.push s!"ref\t{c}"
  for c in unreadable.qsort (·.toString < ·.toString) do
    lines := lines.push s!"unreadable\t{c}"
  let noiseSet : Std.HashSet Name := Std.HashSet.ofArray noise
  for c in noise do
    lines := lines.push s!"noise\t{c}"
  for c in w do
    if noiseSet.contains c then continue
    if c == ``interpretedModInits then
      lines := lines.push s!"harness\t{c}"
    else
      let cls := if data.contains c.toString then "data" else "plant"
      lines := lines.push s!"wrote\t{c}\t{cls}"
  for l in s1 do
    if !set0.contains l then lines := lines.push s!"+{l}"
  for l in s0 do
    if !set1.contains l then lines := lines.push s!"-{l}"
  IO.FS.writeFile outPath (String.intercalate "\n" lines.toList ++ "\n")
  -- Keep the held values alive until the end (the comparison above needs them shared).
  if c0.size + v0.size == 0 then IO.println ""
  return 0
