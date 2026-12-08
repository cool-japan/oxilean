/-
GD.Decls: the declarations of an environment as name resolution sees them (dump format 2, side
files `<env>.declnames.tsv` and `<env>.exports.jsonl`).

`resolveId` and `resolveGlobalName` (`Lean/Elab/Open.lean`, `Lean/ResolveName.lean`) ask the
environment three things about declarations: whether a constant exists (`env.contains`), whether
it is `protected` (`isProtected`), and which declarations `export` made available under a name
(`aliasExtension`, `getAliases`). This module writes them per module, so that an importer's view
can be rebuilt from the modules whose data it loads:

* `<env>.declnames.tsv`: one line per constant of every module (header line
  `name\tmodule\tprotected\texported`), modules in `env.header.moduleNames` order, constants in
  the order of the module's private `.olean` part (`constNames`). `name` and `module` are written
  as `Name.toString` when `fromDisplay` reads that text back to the same name, otherwise as a JSON
  array of components (as `jname` does). `protected` is `isProtected env name`; `exported` is
  whether the name is a constant of the module's exported part (its `.olean` file, what a module
  file that imports the module without `all` loads).
* `<env>.exports.jsonl`: one record per entry of `aliasExtension` of every module:
  `{"type":"export","module":M,"alias":A,"target":T}`, in the order of the module's entries.

Modules listed by `--exclude-modules` (the lower environment's `.modules.txt`) are skipped.
-/
import GD.Env
open Lean

namespace GD

/-- `name` as one field of a TSV line: the display text when it reads back, else the JSON array. -/
def nameField (n : Name) : String :=
  match jname n with
  | .str s => s
  | j => j.compress

/-- The constant names of a module's exported `.olean` part, read and freed again (the region is
not kept: no object of it survives this function; the names are rebuilt as strings). -/
unsafe def exportedNamesUnsafe (m : Name) : IO (Std.HashSet String) := do
  let fname ← findOLean m
  let (data, region) ← readModuleData fname
  let mut out : Std.HashSet String := {}
  for n in data.constNames do
    -- `toString` builds a fresh string outside the region
    out := out.insert (String.ofList (toString n).toList)
  region.free
  return out

@[implemented_by exportedNamesUnsafe]
opaque exportedNames (m : Name) : IO (Std.HashSet String)

structure DeclsCfg where
  imports : Array Name
  out : System.FilePath
  tag : String
  excludeModules : Option System.FilePath := none
  command : String := ""

def dumpDecls (cfg : DeclsCfg) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let exclMods ← readNameSet cfg.excludeModules
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let t1 ← IO.monoNanosNow
  let modNames := env.header.moduleNames
  let mut declLines : Array String := #["name\tmodule\tprotected\texported"]
  let mut exportLines : Array String := #[]
  let mut nConst := 0
  let mut nProtected := 0
  let mut nExported := 0
  let mut nModules := 0
  let mut nReadFailed := 0
  for h : mi in [0:modNames.size] do
    let m := modNames[mi]
    if exclMods.contains m then continue
    nModules := nModules + 1
    let some data := env.header.moduleData[mi]? | continue
    let exported ← try exportedNames m catch e => do
      IO.eprintln s!"READ_FAILED\t{m}\t{e}"
      nReadFailed := nReadFailed + 1
      pure {}
    let mf := nameField m
    for n in data.constNames do
      let p := isProtected env n
      let x := exported.contains (toString n)
      nConst := nConst + 1
      if p then nProtected := nProtected + 1
      if x then nExported := nExported + 1
      declLines := declLines.push
        s!"{nameField n}\t{mf}\t{if p then 1 else 0}\t{if x then 1 else 0}"
    for (a, t) in aliasExtension.getModuleEntries env mi do
      exportLines := exportLines.push (Json.mkObj [("type", jstr "export"), ("module", jname m),
        ("alias", jname a), ("target", jname t)]).compress
  let base := cfg.out.toString
  let base := if base.endsWith ".jsonl" then (base.dropEnd 6).toString else base
  writeLines (base ++ ".declnames.tsv") declLines
  writeLines (base ++ ".exports.jsonl") exportLines
  let t2 ← IO.monoNanosNow
  IO.println s!"COUNTS\tmodules={nModules}\tconsts={nConst}\tprotected={nProtected}\texported={nExported}\texports={exportLines.size}\tread_failed={nReadFailed}\timport_s={(t1 - t0).toFloat / 1e9}\tdump_s={(t2 - t1).toFloat / 1e9}"
  IO.println s!"COMMAND\t{cfg.command}"
  return (if nReadFailed == 0 then 0 else 4)

end GD
