/-
LD.ExportNames: the export of a given list of constants and their dependencies, with the library
dump's exact pool (wave E1, step S2; design `e1-kernel-design.DECISION.md` G12.c, gate G12-DUMP).

  librarydump export-names --names FILE --import MODULE [--import MODULE]… [--level private|exported]
                           --out DIR

`importModules` of the given modules at the level (default `private`: what a non-module file with
these imports sees), then, on one `LeanExport.State`, `LeanExport.initState` with `--export-mdata`
(and `--ignore-missing` at the exported level, as `LD.Run` does), `LeanExport.dumpMetadata`, and
`LD.dumpConstantE` (the port of `LeanExport.dumpConstant` with the `Expr.equal` pool, `LD/Basic.lean`)
for every name of FILE in its order: dependencies first, an inductive block as types, constructors,
recursors (the recursors of LeanExport's `recursorMap`, so the auxiliary recursors `rec_<i>` of a
nested block come with it), the whole `Quot` package after `Eq`. This is `LeanExport.dumpEnv` with a
name list in place of the environment's constants (`LeanExport/Basic.lean`, `dumpEnv`).

FILE holds one canonical name text per line (the JSON array of the components, as `nameKey` writes
it). Every listed name must be a constant of the environment and not excluded (`LD.exclusion`:
unsafe or partial); otherwise the run writes nothing and exits 3, naming the first such name.
Writes DIR/export.ndjson (lean4export 3.1.0 records, RECORDS.md section 2) and DIR/names.txt (the
input list as read); prints one `EXPORT_NAMES` summary line. One environment per process.
-/
import LD.Run
open Lean

namespace LD.ExportNames

def run (namesFile : System.FilePath) (imports : Array Name) (level : OLeanLevel)
    (out : System.FilePath) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let names := ((← IO.FS.lines namesFile).filter (!·.isEmpty)).map nameOfKey
  if names.isEmpty then
    IO.eprintln s!"{namesFile}: no name"
    return 2
  let env ← importModules (imports.map fun m => ({ module := m } : Import)) {} (level := level)
  let t1 ← IO.monoNanosNow
  for n in names do
    match env.find? n with
    | none =>
      IO.eprintln s!"MISSING\t{nameKey n}"
      return 3
    | some ci =>
      if let some r := exclusion ci then
        IO.eprintln s!"EXCLUDED\t{nameKey n}\t{r}"
        return 3
  IO.FS.createDirAll out
  let exportFile := out / "export.ndjson"
  let tmp : System.FilePath := exportFile.toString ++ s!".tmp{← IO.Process.getPID}"
  let h ← IO.FS.Handle.mk tmp .write
  let stdout ← IO.getStdout
  let opts := if level == .private then ["--export-mdata"] else ["--export-mdata", "--ignore-missing"]
  let (nNames, nLevels, nExprs, nConsts) ← LeanExport.M.run env do
    let _ ← IO.setStdout (IO.FS.Stream.ofHandle h)
    LeanExport.initState env opts
    LeanExport.dumpMetadata
    let ((), tabs) ← (show M Unit from do
      for c in names do
        dumpConstantE c).run {}
    h.flush
    let st ← get
    return (st.visitedNames.size, st.visitedLevels.size, tabs.exprKeys.size, st.visitedConstants.size)
  let _ ← IO.setStdout stdout
  IO.FS.rename tmp exportFile
  writeLines (out / "names.txt") (names.map nameKey)
  let t2 ← IO.monoNanosNow
  IO.println s!"EXPORT_NAMES\tlevel={levelStr level}\timports={",".intercalate (imports.toList.map toString)}\tmodules={env.header.moduleNames.size}\tlisted={names.size}\tconstants={nConsts}\tnames={nNames}\tlevels={nLevels}\texprs={nExprs}\timport_s={(t1 - t0).toFloat / 1e9}\texport_s={(t2 - t1).toFloat / 1e9}"
  return 0

end LD.ExportNames
