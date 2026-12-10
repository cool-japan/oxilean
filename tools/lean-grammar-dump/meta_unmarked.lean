/-
The parser-typed constants of the toolchain (`Lean.Parser.Parser`, `Lean.Parser.TrailingParser`,
`Lean.ParserDescr`, `Lean.TrailingParserDescr`) that are NOT `isMarkedMeta`, one name per line,
sorted by `Name.toString`: `data/core.meta-unmarked.txt` of `oxilean-syntax`. In a `module` file such
a constant has the `irPhases` of its module (`getIRPhases`, `Lean/Compiler/MetaAttr.lean`), so
`elabParserName?` refuses it when the module is imported for run time only.

Run with the pinned toolchain (no build needed):
  LEAN_PATH=<toolchain>/lib/lean lean meta_unmarked.lean > core.meta-unmarked.txt
-/
import Lean
import Lake
open Lean Meta

#eval show CoreM Unit from do
  let env ← getEnv
  let tys : List Name :=
    [``Lean.Parser.Parser, ``Lean.Parser.TrailingParser, ``Lean.ParserDescr, ``Lean.TrailingParserDescr]
  let mut unmarked : Array Name := #[]
  for (n, ci) in env.constants.toList do
    match ci.type with
    | .const t _ =>
      if tys.contains t && !isMarkedMeta env n then
        unmarked := unmarked.push n
    | _ => pure ()
  for n in unmarked.qsort (fun a b => a.toString < b.toString) do
    IO.println n
