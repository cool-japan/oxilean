/-
LP.Docs: Lean's own docstring of every constant (gatekeeper GK-8 (2)), the reference that
`gates/check_docs.py` rebuilds from the dumped tables.

For every constant of the imported environment, `Lean.findDocString?` (`Lean/DocString.lean:35`) with
`includeBuiltin := false` and with `includeBuiltin := true` (the builtin docstrings of the Lean
binary, `Lean/DocString/Extension.lean:120`, are no table: the script names the constants whose text
comes from them). `rewriteManualLinks` uses `Lean.manualRoot` (from `LEAN_MANUAL_ROOT`,
`Lean/DocString/Links.lean:33-44`), printed on the summary line so the script can check it uses the
same root.

Output `docs.<level>.jsonl`: one line per constant, sorted by name text:
`{"name": <canonical name text>, "doc": <text or null>, "docBuiltin": <text or null>}`.
-/
import Lean
import LP.Common
open Lean

namespace LP.D

def nameJ (n : Name) : Json :=
  Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)

def optJ : Option String → Json
  | some s => Json.str s
  | none => Json.null

/-- The `docs` mode: import as the dump imports at `level` (private: `import R`; server: every module
of `modules.txt` at `.server`), then one line per constant. -/
def docsMode (level : OLeanLevel) (roots : Array Name) (modulesFile : Option System.FilePath)
    (outDir : System.FilePath) : IO UInt32 := do
  unsafe enableInitializersExecution
  let imports ← match level, modulesFile with
    | .private, _ => pure (roots.map fun r => ({ module := r } : Import))
    | _, some f => do
      let ls ← IO.FS.lines f
      pure <| (ls.filter (!·.isEmpty)).map fun l => ({ module := nameOfKey l, isExported := true } : Import)
    | _, none => throw (IO.userError "--modules FILE is required at the exported and server levels")
  let env ← importModules imports {} (loadExts := true) (level := level)
  let names := (env.constants.map₁.toArray.map (·.1)).qsort
    (fun a b => a.toString (escape := false) < b.toString (escape := false))
  let mut lines : Array String := #[]
  let mut withDoc := 0
  let mut withBuiltin := 0
  for n in names do
    let d ← findDocString? env n (includeBuiltin := false)
    let b ← findDocString? env n (includeBuiltin := true)
    if d.isSome then withDoc := withDoc + 1
    if b.isSome then withBuiltin := withBuiltin + 1
    lines := lines.push (Json.mkObj [("name", nameJ n), ("doc", optJ d), ("docBuiltin", optJ b)]).compress
  let lvl := levelName level
  writeLines (outDir / s!"docs.{lvl}.jsonl") lines
  IO.println s!"DOCS\tlevel={lvl}\troot={roots}\tconstants={names.size}\twith_doc={withDoc}\twith_doc_builtin={withBuiltin}\tmanual_root={manualRoot}"
  return 0

end LP.D
