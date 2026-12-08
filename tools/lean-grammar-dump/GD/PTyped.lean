/-
GD.PTyped: every parser-typed constant of an environment, found independently of the dump's walk.

A constant is *parser-typed* when its type, after all leading binders (`forallTelescope`, no
reduction), is `Lean.Parser.Parser`, `Lean.Parser.TrailingParser`, `Lean.ParserDescr` or
`Lean.TrailingParserDescr`: the parsers Lean can evaluate by name (`evalParserConst`,
`mkParserOfConstant`, the aliases) and the combinators they are built from. The dump must have,
for each of them, either a `parser` record (a registered parser), a `def` record, or an entry in
the native table (a primitive of `primitives.txt`).

`grammardump ptyped --import M1,M2 --out FILE.tsv --prims primitives.txt [--exclude-modules L]`
writes one row per constant (header `name\tmodule\tresult\tarity\tclass\treason\ttype`), rows in
module order, then by name; `class` is the dump's own classification (`classify`: `prim`, `comb`,
`opaque`, or `descr` for a description constant; `ctor` for a constructor of `ParserDescr` /
`TrailingParserDescr`, a node of the description vocabulary), `reason` the reason of `opaque`.

As a check of the definition of the class it also reports (stdout, `REDUCIBLE_ONLY` lines and a
`COUNTS` line) every constant whose result type is a parser type only after unfolding reducible
definitions (`whnfR`) and not syntactically: such a constant would escape the syntactic test.
Theorems are not inspected (their type is a proposition).
-/
import GD.Decls
open Lean Meta

namespace GD

/-- The result type of a parser-typed constant (`Parser`, `TrailingParser`, `ParserDescr`,
`TrailingParserDescr`), or `none`. Syntactic: no reduction (as `resultIsParser`, `isDescrTy`). -/
def parserResult (ty : Expr) : MetaM (Option Name) :=
  forallTelescope ty fun _ b => do
    let b := b.cleanupAnnotations
    match b with
    | .const n _ =>
      if n == ``Lean.Parser.Parser || n == ``Lean.Parser.TrailingParser ||
         n == ``Lean.ParserDescr || n == ``Lean.TrailingParserDescr then return some n
      return none
    | _ => return none

/-- Whether the result type is a parser type after `whnfR` (reducible unfolding). -/
def parserResultReducible (ty : Expr) : MetaM Bool :=
  forallTelescopeReducing ty fun _ b => do
    let b ← whnfR b
    match b.cleanupAnnotations with
    | .const n _ => return n == ``Lean.Parser.Parser || n == ``Lean.Parser.TrailingParser ||
         n == ``Lean.ParserDescr || n == ``Lean.TrailingParserDescr
    | _ => return false

def tsvField (s : String) : String :=
  (s.replace "\t" " ").replace "\n" " "

def listParserTyped (imports : Array Name) (out : System.FilePath) (prims : System.FilePath)
    (excludeModules : Option System.FilePath) : IO UInt32 := do
  let primSet ← readPrims prims
  let exclMods ← readNameSet excludeModules
  let opts : Options := ({} : Options).set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let modPos : Std.HashMap Name Nat :=
    env.header.moduleNames.foldl (init := {}) fun m n => m.insert n m.size
  let (rows, redOnly, inspected) ← runMeta env opts do withoutExporting do
    let mut rows : Array (Nat × String × String) := #[]
    let mut redOnly : Array String := #[]
    let mut inspected : Nat := 0
    let mut st : St := { prims := primSet }
    for (c, ci) in env.constants.toList do
      if ci.isTheorem then continue
      let some m := moduleOf env c | continue
      if exclMods.contains m then continue
      inspected := inspected + 1
      match ← parserResult ci.type with
      | some res =>
        let (cls, reason) ← if ci.isCtor then
            -- a constructor of `ParserDescr` / `TrailingParserDescr`: a node of the description
            -- vocabulary (the "c" trees), not a definition
            pure ("ctor", "")
          else if res == ``Lean.ParserDescr || res == ``Lean.TrailingParserDescr then
            pure ("descr", "")
          else
            let (k, st') ← ((classify c).run {}).run st
            st := st'
            pure <| match k with
              | .prim => ("prim", "")
              | .comb => ("comb", "")
              | .opaque r => ("opaque", r)
        let line := "\t".intercalate [tsvField (nameField c), tsvField (nameField m),
          toString res, toString (arityOf ci.type), cls, tsvField reason,
          tsvField (← ppE ci.type)]
        rows := rows.push (modPos.getD m 0, toString c, line)
      | none =>
        if (← try parserResultReducible ci.type catch _ => pure false) then
          redOnly := redOnly.push s!"{c}\t{m}\t{tsvField (← ppE ci.type)}"
    return (rows, redOnly, inspected)
  let sorted := rows.qsort fun (a, n, _) (b, n', _) => a < b || (a == b && n < n')
  writeLines out (#["name\tmodule\tresult\tarity\tclass\treason\ttype"] ++ sorted.map (·.2.2))
  for r in redOnly do IO.println s!"REDUCIBLE_ONLY\t{r}"
  IO.println s!"COUNTS\tinspected={inspected}\tparser_typed={rows.size}\treducible_only={redOnly.size}"
  return 0

end GD
