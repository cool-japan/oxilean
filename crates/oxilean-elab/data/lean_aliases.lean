-- The aliases of Lean v4.37.0-rc1's `Init` (the library every file has without imports), made by
-- `export` declarations (`export Bool (true false)` in `Init/Prelude.lean` makes `true` an
-- alias of `Bool.true`). Lean's name resolution (`Lean/ResolveName.lean`, `getAliases`)
-- consults them after the namespaces in force and the `open` declarations. One line
-- `alias<TAB>target` per alias entry of a module of `Init`, sorted. Run through
-- ~/work/oxilean-corpus/bin/lean-guarded.sh (toolchain only); its output, below the two comment
-- lines, is data/lean_aliases.txt (read by src/elaborate/resolve.rs, checked by tests/lean_aliases.rs).
import Lean
open Lean

#eval show CoreM Unit from do
  let env ← getEnv
  let mut out : Array String := #[]
  for i in [0:env.header.moduleNames.size] do
    let m := env.header.moduleNames[i]!
    unless (`Init).isPrefixOf m do continue
    for (a, e) in aliasExtension.getModuleEntries env i do
      out := out.push s!"{a.toString (escape := false)}\t{e.toString (escape := false)}"
  let sorted := out.qsort (· < ·)
  for l in sorted do
    IO.println l
