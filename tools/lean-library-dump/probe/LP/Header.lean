/-
LP.Header: the `header` mode of the probe, the reference of the loader gate of `oxilean-library`
(gatekeeper GK-6 (4)): Lean's own header processing of a header text, then what the resulting
environment holds.

* The header text is parsed by Lean's own parser (`Lean.Parser.parseHeader`,
  `Lean/Parser/Module.lean:85`) and turned into imports by `Lean.Elab.headerToImports`
  (`Lean/Elab/Import.lean:29-43`: without `prelude` the header imports `Init` and `meta import
  Init` first; outside `module` every import is public), so the flags are Lean's, not the probe's.
* The level is `processHeaderCore`'s (`Lean/Elab/Import.lean:150-157`): `.exported` for a
  `module` file, `.server` for one in the language server (`--server`), `.private` otherwise.
* `importModules` with that level (`Lean/Environment.lean:2918`), extensions loaded.

Written for one header (one environment per process, the machine's memory rule), with PREFIX the
output prefix:

* `PREFIX.modules.tsv`: `env.header.modules` in order (the `ModuleIdx` order, the order
  `resolveImportedEntry` sees the modules in): idx, module (canonical name text), importAll,
  isExported, isMeta, hasData, irPhases (`runtime`, `comptime`, `all`), isModule of the module's
  main data (empty for a module loaded for its IR only).
* `PREFIX.hash.tsv`: one structural hash line per constant of `env.constants` (the kernel
  environment: the private scope), `LP.H.hashLines`.
* `PREFIX.excluded.tsv`: the constants of the environment the library leaves out, by Lean's own
  fields: `ConstantInfo.isUnsafe` (reason `isUnsafe`) or `ConstantInfo.isPartial` (reason
  `partial`); name hash, reason, kind, name.
* `PREFIX.summary.tsv`: isModule, level, the imports as Lean made them, counts.
-/
import Lean
import LP.Common
open Lean

namespace LP.Hdr

def irPhasesStr : IRPhases → String
  | .runtime => "runtime" | .comptime => "comptime" | .all => "all"

def boolStr (b : Bool) : String := if b then "true" else "false"

def importText (i : Import) : String :=
  let pub := if i.isExported then "public " else ""
  let met := if i.isMeta then "meta " else ""
  let all := if i.importAll then "all " else ""
  pub ++ met ++ "import " ++ all ++ toString i.module

/-- The `header` mode. -/
def headerMode (textFile : System.FilePath) (inServer : Bool) (pfx : String) : IO UInt32 := do
  let text ← IO.FS.readFile textFile
  let inputCtx := Parser.mkInputContext text textFile.toString
  let (stx, _, msgs) ← Parser.parseHeader inputCtx
  if msgs.hasErrors then
    for m in msgs.toList do
      IO.eprintln (← m.toString)
    return 3
  let header : Elab.HeaderSyntax := stx
  let isModule := header.isModule
  let imports := Elab.headerToImports header
  -- `processHeaderCore` (Lean/Elab/Import.lean:150-157)
  let level : OLeanLevel := if isModule then (if inServer then .server else .exported) else .private
  unsafe enableInitializersExecution
  let env ← importModules imports {} (loadExts := true) (level := level)
  let mut mods : Array String := #["idx\tmodule\timportAll\tisExported\tisMeta\thasData\tirPhases\tisModule"]
  let mut k := 0
  for m in env.header.modules do
    let isMod := match env.header.moduleData[k]? with
      | some d => if m.hasData then boolStr d.isModule else ""
      | none => ""
    mods := mods.push s!"{k}\t{nameKey m.module}\t{boolStr m.importAll}\t{boolStr m.isExported}\t{boolStr m.isMeta}\t{boolStr m.hasData}\t{irPhasesStr m.irPhases}\t{isMod}"
    k := k + 1
  writeLines (pfx ++ ".modules.tsv") mods
  let hashes := H.hashLines env
  writeLines (pfx ++ ".hash.tsv") hashes
  let mut excl : Array String := #[]
  for (_, ci) in env.constants.map₁.toArray do
    let reason? := if ci.isUnsafe then some "isUnsafe" else if ci.isPartial then some "partial" else none
    if let some r := reason? then
      excl := excl.push s!"{H.hex (H.hname ci.name)}\t{r}\t{kindStr ci}\t{(toString ci.name).replace "\t" " "}"
  excl := excl.qsort (· < ·)
  writeLines (pfx ++ ".excluded.tsv") excl
  let lvl := levelName level
  let impText := ",".intercalate (imports.toList.map importText)
  writeLines (pfx ++ ".summary.tsv") #[
    "isModule\tlevel\timports\tmodules\twithData\tconstants\texcluded",
    s!"{boolStr isModule}\t{lvl}\t{impText}\t{env.header.modules.size}\t{(env.header.modules.filter (·.hasData)).size}\t{hashes.size}\t{excl.size}"]
  IO.println s!"HEADER\tisModule={isModule}\tlevel={lvl}\tmodules={env.header.modules.size}\tconstants={hashes.size}\texcluded={excl.size}\timports={impText}"
  return 0

end LP.Hdr
