/-
GD.Structures: the structures of an environment with what Lean's structure extension records
about their fields and parents (side file `<env>.structures.jsonl`; shipped as
`data/core.structures.jsonl` of oxilean-syntax for `--import Lean,Lake`; the reader is
`oxilean_syntax::env::structures`).

The tool writes raw facts only: the entries of `structureExt` (`Lean/Structure.lean:88-94`) as
Lean's own accessors give them, and the answer of `getStructureFieldsFlattened` for each. Every
decision (which name below a structure Lean refuses) is the reader's.

One JSON record per line, sorted by `Name.toString` of the structure:

    {"name":S,"fields":[F…],"sub":{F:P…},"parents":[{"struct":P,"sub":B,"proj":F}…],"flat":[F…]}

* a record for every constant `c` with `isStructure env c` (`Lean/Structure.lean:278-279`: a
  structure information was registered for it by `registerStructure`, the `structure` and
  `class` commands), whatever its visibility (the environment is imported at the private level;
  `structureExt` exports every entry unfiltered, `:93`);
* `fields`: `getStructureFields env c` (`:165-166`, `StructureInfo.fieldNames`: the direct fields
  in the order of the constructor, the subobject fields `toP` included), each a one-component
  name, written as that component;
* `sub`: for each direct field that is a subobject field (`isSubobjectField? env c f`,
  `StructureFieldInfo.subobject?`, `:26-37`): the embedded parent structure; left out when
  there is none;
* `parents`: `getStructureParentInfo env c` (`:186-187`), in the order of the `extends` clause:
  the parent structure, whether it is represented as a subobject, and the last component of the
  projection function (`c ++ proj` is a constant: the subobject field's projection or the
  function `mkCoercionToCopiedParent` made, `Lean/Elab/Structure.lean:1410-1441`); left out
  when there is none;
* `flat`: `getStructureFieldsFlattened env c` with its default `includeSubobjectFields := true`
  (`:247-269`), the list `checkIfShadowingStructureField` reads
  (`Lean/Elab/DeclModifiers.lean:256-264`); left out when it equals `fields`.
-/
import GD.Env
open Lean

namespace GD

structure StructuresCfg where
  imports : Array Name
  out : System.FilePath
  command : String := ""

/-- The last component of a field or projection name as a string (`none`: not a string
component, which the structure commands never make). -/
def lastStr? (n : Name) : Option String :=
  match n with
  | .str _ s => some s
  | _ => none

unsafe def dumpStructuresUnsafe (cfg : StructuresCfg) : IO UInt32 := do
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let mut names : Array Name := #[]
  for (c, _) in env.constants.toList do
    if isStructure env c then
      names := names.push c
  names := names.qsort fun a b => toString a < toString b
  let mut lines : Array String := #[]
  let mut odd : Nat := 0
  let mut withParents : Nat := 0
  let mut withSub : Nat := 0
  let mut nFields : Nat := 0
  let mut nFlat : Nat := 0
  for c in names do
    let fields := getStructureFields env c
    let flat := getStructureFieldsFlattened env c
    let parents := getStructureParentInfo env c
    let mut fieldStrs : Array String := #[]
    let mut subs : List (String × Json) := []
    for f in fields do
      match lastStr? f with
      | some s =>
        unless f == Name.mkSimple s do odd := odd + 1
        fieldStrs := fieldStrs.push s
        if let some p := isSubobjectField? env c f then
          subs := subs ++ [(s, jname p)]
      | none => odd := odd + 1
    let mut flatStrs : Array String := #[]
    for f in flat do
      match lastStr? f with
      | some s =>
        unless f == Name.mkSimple s do odd := odd + 1
        flatStrs := flatStrs.push s
      | none => odd := odd + 1
    let mut parentJs : Array Json := #[]
    for p in parents do
      match lastStr? p.projFn with
      | some s =>
        unless p.projFn == c ++ Name.mkSimple s do odd := odd + 1
        parentJs := parentJs.push (Json.mkObj [("struct", jname p.structName),
          ("sub", Json.bool p.subobject), ("proj", jstr s)])
      | none => odd := odd + 1
    let mut obj : List (String × Json) := [("name", jname c),
      ("fields", Json.arr (fieldStrs.map jstr))]
    unless subs.isEmpty do
      obj := obj ++ [("sub", Json.mkObj subs)]
      withSub := withSub + 1
    unless parentJs.isEmpty do
      obj := obj ++ [("parents", Json.arr parentJs)]
      withParents := withParents + 1
    unless flatStrs == fieldStrs do
      obj := obj ++ [("flat", Json.arr (flatStrs.map jstr))]
    nFields := nFields + fieldStrs.size
    nFlat := nFlat + flatStrs.size
    lines := lines.push (Json.mkObj obj).compress
  writeLines cfg.out lines
  IO.println s!"COUNTS\tstructures={lines.size}\twith_parents={withParents}\twith_subobjects={withSub}\tfields={nFields}\tflattened={nFlat}\todd={odd}"
  IO.println s!"COMMAND\t{cfg.command}"
  return if odd == 0 then 0 else 4

@[implemented_by dumpStructuresUnsafe]
opaque dumpStructures (cfg : StructuresCfg) : IO UInt32

end GD
