/-
MacroKinds: the syntax kinds that have a macro in the environment of `import Init`, builtin macros
included (every key of `macroAttribute`'s table and of its scoped entries: the builtins come from the `lean` binary's own table,
`Lean/KeyedDeclsAttribute.lean` `mkInitial`), one name key (a JSON array of components) per line,
sorted. Used by `macro_trace_check.py` (gatekeeper GK-7) to tell a macro step of a trace from nested
evaluation; it reads Lean's table, not the macro census it checks.

  lean --run MacroKinds.lean OUT_FILE
-/
import Lean
open Lean Elab

def key (n : Name) : String :=
  (Json.arr (n.components.toArray.map fun c => match c with
    | .str _ s => Json.str s
    | .num _ k => toJson k
    | .anonymous => Json.null)).compress

def main (args : List String) : IO UInt32 := do
  let some out := args.head? | IO.eprintln "usage: lean --run MacroKinds.lean OUT_FILE"; return 2
  initSearchPath (← findSysroot)
  unsafe enableInitializersExecution
  let env ← importModules #[{ module := `Init }] {} (loadExts := true)
  let st := macroAttribute.ext.getState env
  let keys := st.table.fold (fun acc k es => if es.isEmpty then acc else acc.push (key k)) #[]
  -- scoped macros (active after `open`): their keys too
  let scopedMap := (macroAttribute.ext.ext.getState (asyncMode := .local) env).scopedEntries.map
  let keys := scopedMap.fold (fun acc _ es => es.foldl (fun acc e =>
    let k := key e.key
    if acc.contains k then acc else acc.push k) acc) keys
  let keys := keys.qsort (· < ·)
  IO.FS.writeFile out (String.intercalate "\n" keys.toList ++ "\n")
  IO.println s!"MACRO-KINDS\t{keys.size}"
  return 0
