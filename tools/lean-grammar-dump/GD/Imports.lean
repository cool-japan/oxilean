/-
GD.Imports: the import edges of every module of the toolchain as its `.olean` header records them
(dump format 2, side file `<env>.imports.jsonl`).

What `Lean.importModulesCore` (`Lean/Environment.lean`) reads of a module before it decides which
modules to load and whether their data is loaded: `ModuleData.imports` (each `Lean.Import` with
`importAll`, `isExported`, `isMeta`; `Init` is listed unless the module is a prelude module) and
`ModuleData.isModule`. One record per module:

  {"type":"imports","module":M,"is_module":B,"imports":[{"module":I,"all":B,"exported":B,"meta":B},…]}

Modules: first those of `env.header.moduleNames` after importing `--import` (in that order),
then, with `--all-oleans`, every other `.olean` of the search path's toolchain directory
(`<sysroot>/lib/lean`), sorted by name: modules no import of the environment reaches (such as
`Lake.Load.Manifest` outside `import Lean, Lake`). Their headers are read with `readModuleData`
and the region freed at once; their data is never imported. Modules listed by
`--exclude-modules` are skipped.
-/
import GD.Env
open Lean

namespace GD

/-- The JSON record of one module's header. -/
def importsRecord (m : Name) (isModule : Bool) (imports : Array Import) : Json :=
  Json.mkObj [("type", jstr "imports"), ("module", jname m), ("is_module", Json.bool isModule),
    ("imports", Json.arr (imports.map fun i => Json.mkObj [("module", jname i.module),
      ("all", Json.bool i.importAll), ("exported", Json.bool i.isExported),
      ("meta", Json.bool i.isMeta)]))]

/-- The header record of the module whose `.olean` is `fname`, read and freed again (no object of
the region survives: the record is compressed to a fresh string before the region is freed). -/
unsafe def oleanHeaderUnsafe (m : Name) (fname : System.FilePath) : IO String := do
  let (data, region) ← readModuleData fname
  let line := (importsRecord m data.isModule data.imports).compress
  let line := String.ofList line.toList
  region.free
  return line

@[implemented_by oleanHeaderUnsafe]
opaque oleanHeader (m : Name) (fname : System.FilePath) : IO String

/-- The module name of `path` below `root` (`Lean/Elab/Command.olean` ↦ `Lean.Elab.Command`). -/
def moduleOfPath (root path : System.FilePath) : Option Name := do
  let r := root.toString
  let p := path.toString
  guard (p.startsWith r && p.endsWith ".olean")
  let rel := (p.drop (r.length + 1)).toString
  let rel := (rel.dropEnd 6).toString
  let comps := rel.splitOn System.FilePath.pathSeparator.toString
  return comps.foldl (init := Name.anonymous) fun n c => Name.mkStr n c

structure ImportsCfg where
  imports : Array Name
  out : System.FilePath
  allOleans : Bool := false
  excludeModules : Option System.FilePath := none
  command : String := ""

def dumpImports (cfg : ImportsCfg) : IO UInt32 := do
  let exclMods ← readNameSet cfg.excludeModules
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := false)
    (level := .private)
  let modNames := env.header.moduleNames
  let mut lines : Array String := #[]
  let mut seen : NameSet := {}
  let mut nEdges := 0
  for h : mi in [0:modNames.size] do
    let m := modNames[mi]
    seen := seen.insert m
    if exclMods.contains m then continue
    let some data := env.header.moduleData[mi]? | continue
    nEdges := nEdges + data.imports.size
    lines := lines.push (importsRecord m data.isModule data.imports).compress
  let nEnv := lines.size
  let mut nExtra := 0
  if cfg.allOleans then
    let root := (← findSysroot) / "lib" / "lean"
    let files ← root.walkDir
    let mut extra : Array (Name × System.FilePath) := #[]
    for f in files do
      if !f.toString.endsWith ".olean" then continue
      let some m := moduleOfPath root f | continue
      if seen.contains m || exclMods.contains m then continue
      extra := extra.push (m, f)
    extra := extra.qsort (fun a b => a.1.toString < b.1.toString)
    for (m, f) in extra do
      let line ← oleanHeader m f
      lines := lines.push line
      nExtra := nExtra + 1
  writeLines cfg.out lines
  IO.println s!"COUNTS\tmodules={lines.size}\tenv_modules={nEnv}\tenv_edges={nEdges}\tother_oleans={nExtra}"
  IO.println s!"COMMAND\t{cfg.command}"
  return 0

end GD
