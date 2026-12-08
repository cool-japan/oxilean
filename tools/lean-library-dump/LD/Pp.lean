/-
LD.Pp: Lean's pretty printer as a reference (plan `PLAN-elab-core.md` D7 `--pp`; wave E0 part 1c).

  librarydump pp --names FILE --out FILE --import MODULE [--import MODULE]… [-D name=value]…

Imports the given modules (at least one `--import`) into one environment, then for every constant named in
`--names` (one `nameKey` per line) writes one JSON line: `name`, `signature`
(`PrettyPrinter.ppSignature`, `Lean/PrettyPrinter.lean`), `type` (`Meta.ppExpr` of the type) and,
for definitions and theorems, `value` (`Meta.ppExpr` of the value), each rendered with the
default width (`Std.Format.defWidth`, 120) and the given options; an unknown name or a printer
error gives an `error` field instead. The output order is the input order.
-/
import LD.Run
open Lean

namespace LD.Pp

def ppOne (c : Name) (withValue : Bool) : MetaM Json := do
  let some ci := (← getEnv).find? c | return Json.mkObj [("name", Json.str (nameKey c)), ("error", Json.str "unknown constant")]
  let sig ← PrettyPrinter.ppSignature c
  let ty ← Meta.ppExpr ci.type
  let mut fields : List (String × Json) := [("name", Json.str (nameKey c)), ("kind", Json.str (kindStr ci)),
    ("signature", Json.str (toString sig.fmt)), ("type", Json.str (toString ty))]
  if withValue then
    if let some v := ci.value? (allowOpaque := false) then
      fields := fields ++ [("value", Json.str (toString (← Meta.ppExpr v)))]
  return Json.mkObj fields

def run (namesFile out : System.FilePath) (imports : Array Name) (withValue : Bool)
    (extra : Array (Name × DataValue)) : IO UInt32 := do
  let mut opts : Options := {}
  for (n, v) in extra do opts := opts.insert n v
  let mods := imports
  unsafe enableInitializersExecution
  let env ← importModules (mods.map fun m => { module := m }) opts (loadExts := true)
  let names := ((← IO.FS.lines namesFile).filter (· ≠ "")).map nameOfKey
  let mut lines : Array String := #[]
  let mut errors := 0
  for c in names do
    let ctx : Core.Context := { fileName := "<pp>", fileMap := default, options := opts }
    let st : Core.State := { env }
    let j ← match ← ((ppOne c withValue).run' {} {} |>.run ctx st).toBaseIO with
      | .ok (j, _) => pure j
      | .error e =>
        pure (Json.mkObj [("name", Json.str (nameKey c)), ("error", Json.str (← e.toMessageData.toString))])
    if (j.getObjVal? "error").isOk then errors := errors + 1
    lines := lines.push j.compress
  writeLines out lines
  IO.println s!"PP\tnames={names.size}\terrors={errors}"
  return 0

end LD.Pp
