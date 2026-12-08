/-
LD.Premise: the premise of the second corpus (plan `PLAN-elab-core.md`, D14; wave E0 part 1g).

  librarydump premise --src FILE --module NAME --out DIR [-D name=value]…

Real Lean re-elaborates one module of the toolchain's library from its source, **as a module**:
`Parser.parseHeader`, `processHeader` with the file's own header (`module`, `prelude`, its
imports with their `public`/`meta`/`all` flags, which `processHeaderCore` turns into
`importModules (level := .exported)`, `Lean/Elab/Import.lean:150-160`) and `mainModule := NAME`,
then Lean's frontend loop `IO.processCommands` (`Lean/Elab/Frontend.lean:129`) with
`Elab.async false`. The result is turned into module data exactly as `lean -o` does
(`mkModuleData`, `Lean/Environment.lean:2235`) at the private and at the exported level, and
compared with the toolchain's own `.olean.private` and `.olean` of the same module, read with
`readModuleData` (`Lean/Environment.lean:2176`; no environment is imported for them).

Per constant: present in both, kind, universe parameters, type and value by `Expr.equal`
(`Expr.eqv` as a diagnostic: binder names and binder info ignored), and the other fields of the
constant's kind. Per extension: the number of exported entries. Writes `DIR/premise.<NAME>.tsv`
(one row per constant and level) and `DIR/premise.<NAME>.json` (counts, messages).
Exit 0 when the comparison ran (whatever it found); the counts are the result.
-/
import LD.Run
open Lean Elab

namespace LD.Premise

def kindOf : ConstantInfo → String
  | .axiomInfo _ => "axiom" | .defnInfo _ => "defn" | .thmInfo _ => "thm" | .opaqueInfo _ => "opaque"
  | .quotInfo _ => "quot" | .inductInfo _ => "induct" | .ctorInfo _ => "ctor" | .recInfo _ => "rec"

def valueOf? : ConstantInfo → Option Expr
  | .defnInfo v => some v.value
  | .thmInfo v => some v.value
  | .opaqueInfo v => some v.value
  | _ => none

def hintsStr : ReducibilityHints → String
  | .opaque => "opaque" | .abbrev => "abbrev" | .regular n => s!"regular {n}"

def safetyStr : DefinitionSafety → String
  | .unsafe => "unsafe" | .safe => "safe" | .partial => "partial"

/-- The fields that differ between two constants of the same name (empty: equal), and whether the
differences vanish up to `Expr.eqv` (binder names and binder info). -/
def diffConst (a b : ConstantInfo) : Array String × Bool := Id.run do
  let mut d : Array String := #[]
  let mut eqvOnly := true
  if kindOf a != kindOf b then return (#[s!"kind {kindOf a}/{kindOf b}"], false)
  if a.levelParams != b.levelParams then d := d.push "levelParams"; eqvOnly := false
  if !a.type.equal b.type then
    d := d.push "type"
    unless a.type.eqv b.type do eqvOnly := false
  match valueOf? a, valueOf? b with
  | some x, some y =>
    if !x.equal y then
      d := d.push "value"
      unless x.eqv y do eqvOnly := false
  | none, none => pure ()
  | _, _ => d := d.push "hasValue"; eqvOnly := false
  if a.isUnsafe != b.isUnsafe then d := d.push "isUnsafe"; eqvOnly := false
  match a, b with
  | .defnInfo x, .defnInfo y =>
    if hintsStr x.hints != hintsStr y.hints then d := d.push "hints"; eqvOnly := false
    if safetyStr x.safety != safetyStr y.safety then d := d.push "safety"; eqvOnly := false
    if x.all != y.all then d := d.push "all"; eqvOnly := false
  | .thmInfo x, .thmInfo y => if x.all != y.all then d := d.push "all"; eqvOnly := false
  | .opaqueInfo x, .opaqueInfo y => if x.all != y.all then d := d.push "all"; eqvOnly := false
  | .inductInfo x, .inductInfo y =>
    if x.numParams != y.numParams || x.numIndices != y.numIndices || x.all != y.all || x.ctors != y.ctors
        || x.numNested != y.numNested || x.isRec != y.isRec || x.isReflexive != y.isReflexive then
      d := d.push "inductive fields"; eqvOnly := false
  | .ctorInfo x, .ctorInfo y =>
    if x.induct != y.induct || x.cidx != y.cidx || x.numParams != y.numParams || x.numFields != y.numFields then
      d := d.push "constructor fields"; eqvOnly := false
  | .recInfo x, .recInfo y =>
    if x.all != y.all || x.numParams != y.numParams || x.numIndices != y.numIndices
        || x.numMotives != y.numMotives || x.numMinors != y.numMinors || x.k != y.k
        || x.rules.length != y.rules.length then
      d := d.push "recursor fields"; eqvOnly := false
    else
      for (r, s) in x.rules.zip y.rules do
        if r.ctor != s.ctor || r.nfields != s.nfields then d := d.push "rule fields"; eqvOnly := false
        else if !r.rhs.equal s.rhs then
          d := d.push "rule rhs"
          unless r.rhs.eqv s.rhs do eqvOnly := false
  | .quotInfo x, .quotInfo y =>
    if x.kind != y.kind then d := d.push "quot kind"; eqvOnly := false
  | _, _ => pure ()
  return (d, eqvOnly && !d.isEmpty)

structure Counts where
  compared : Nat := 0
  equal : Nat := 0
  differ : Nat := 0
  differEqvOnly : Nat := 0
  onlyReproduced : Nat := 0
  onlyOriginal : Nat := 0
  orderEqual : Bool := false
  extensionsCompared : Nat := 0
  extensionsEqualCount : Nat := 0

def countsJson (c : Counts) : Json := Json.mkObj [
  ("constants_compared", toJson c.compared), ("equal", toJson c.equal), ("different", toJson c.differ),
  ("different_only_up_to_eqv", toJson c.differEqvOnly),
  ("only_in_reproduced", toJson c.onlyReproduced), ("only_in_original", toJson c.onlyOriginal),
  ("constNames_order_equal", toJson c.orderEqual),
  ("extensions_compared", toJson c.extensionsCompared),
  ("extensions_same_entry_count", toJson c.extensionsEqualCount)]

/-- Compare reproduced and original module data of one level; rows go to `rows`. -/
def compareLevel (lvl : String) (re orig : ModuleData) (rows : IO.Ref (Array String))
    (extRows : IO.Ref (Array String)) : IO Counts := do
  let mut c : Counts := { orderEqual := re.constNames == orig.constNames }
  let mut origMap : Std.HashMap Name ConstantInfo := {}
  for ci in orig.constants do origMap := origMap.insert ci.name ci
  let mut reMap : Std.HashMap Name ConstantInfo := {}
  for ci in re.constants do reMap := reMap.insert ci.name ci
  for ci in re.constants do
    match origMap[ci.name]? with
    | none =>
      c := { c with onlyReproduced := c.onlyReproduced + 1 }
      rows.modify (·.push s!"{lvl}\t{nameKey ci.name}\t{kindOf ci}\tonly_reproduced\t")
    | some o =>
      c := { c with compared := c.compared + 1 }
      let (d, eqvOnly) := diffConst ci o
      if d.isEmpty then
        c := { c with equal := c.equal + 1 }
        rows.modify (·.push s!"{lvl}\t{nameKey ci.name}\t{kindOf ci}\tequal\t")
      else
        c := { c with differ := c.differ + 1, differEqvOnly := c.differEqvOnly + (if eqvOnly then 1 else 0) }
        rows.modify (·.push s!"{lvl}\t{nameKey ci.name}\t{kindOf ci}\t{if eqvOnly then "differs_eqv_equal" else "differs"}\t{",".intercalate d.toList}")
  for ci in orig.constants do
    unless reMap.contains ci.name do
      c := { c with onlyOriginal := c.onlyOriginal + 1 }
      rows.modify (·.push s!"{lvl}\t{nameKey ci.name}\t{kindOf ci}\tonly_original\t")
  -- extension entries: per extension, the number of entries of the module
  let mut reExt : Std.HashMap Name Nat := {}
  for (n, es) in re.entries do reExt := reExt.insert n es.size
  let mut origExt : Std.HashMap Name Nat := {}
  for (n, es) in orig.entries do origExt := origExt.insert n es.size
  let mut names : Array Name := (re.entries.map (·.1))
  for (n, _) in orig.entries do unless names.contains n do names := names.push n
  for n in names.qsort (fun a b => a.toString < b.toString) do
    let a := reExt.getD n 0
    let b := origExt.getD n 0
    c := { c with extensionsCompared := c.extensionsCompared + 1,
                  extensionsEqualCount := c.extensionsEqualCount + (if a == b then 1 else 0) }
    extRows.modify (·.push s!"{lvl}\t{n}\t{a}\t{b}\t{if a == b then "same" else "differs"}")
  return c

/-- `.olean` path of a module part (`OLeanLevel.adjustFileName`, `Lean/Environment.lean:2199`). -/
def partPath (base : System.FilePath) (lvl : OLeanLevel) : System.FilePath :=
  match lvl with
  | .exported => base
  | .server => base.addExtension "server"
  | .private => base.addExtension "private"

def run (src : System.FilePath) (mod : Name) (out : System.FilePath) (extra : Array (Name × DataValue)) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let input ← IO.FS.readFile src
  let ictx := Parser.mkInputContext input src.toString
  let (header, pstate, hmsgs) ← Parser.parseHeader ictx
  let mut opts : Options := ({} : Options).setBool `Elab.async false
  for (n, v) in extra do opts := opts.insert n v
  unsafe enableInitializersExecution
  let (env, msgs) ← processHeader header opts hmsgs ictx (leakEnv := true) (mainModule := mod)
  let t1 ← IO.monoNanosNow
  IO.eprintln s!"premise: header processed ({(t1 - t0).toFloat / 1e9} s)"
  let s ← IO.processCommands ictx pstate (Command.mkState env msgs opts)
  let t2 ← IO.monoNanosNow
  let env := s.commandState.env
  let mut msgJs : Array Json := #[]
  let mut nErr := 0
  for m in s.commandState.messages.toList do
    if m.severity == .error then nErr := nErr + 1
    msgJs := msgJs.push (Json.mkObj [
      ("severity", toJson (match m.severity with | .error => "error" | .warning => "warning" | .information => "info")),
      ("line", toJson m.pos.line), ("col", toJson m.pos.column), ("text", toJson (← m.data.toString))])
  IO.eprintln s!"premise: {s.commands.size} commands elaborated, {nErr} errors"
  -- write the module as `lean -o` does (`writeModule`, `Lean/Environment.lean:2279`: the extension
  -- entries are computed once, on the environment as it is, for all three parts), then read the
  -- written parts back
  let base ← findOLean mod
  let written : System.FilePath := out / "olean" / s!"{mod}.olean"
  IO.FS.createDirAll (out / "olean")
  writeModule env written (writeIR := false)
  let mut sameBytes : Array Json := #[]
  for lvl in [OLeanLevel.exported, .server, .private] do
    let a ← IO.FS.readBinFile (partPath written lvl)
    let b ← IO.FS.readBinFile (partPath base lvl)
    sameBytes := sameBytes.push (Json.mkObj [("part", toJson (partPath written lvl).toString),
      ("bytes_written", toJson a.size), ("bytes_toolchain", toJson b.size), ("identical", toJson (a == b))])
  let reParts ← readModuleDataParts #[partPath written .exported, partPath written .server, partPath written .private]
  let some (reExp, _) := reParts[0]? | throw (IO.userError "no written exported part")
  let some (rePriv, _) := reParts[2]? | throw (IO.userError "no written private part")
  IO.eprintln s!"premise: module written and read back: {sameBytes.map (·.compress)}"
  -- the parts must be read together, in order: a later part points into the regions of the
  -- earlier ones (`readModuleDataParts`, `Lean/Environment.lean:2163`)
  let parts ← readModuleDataParts #[partPath base .exported, partPath base .server, partPath base .private]
  let some (origExp, _) := parts[0]? | throw (IO.userError "no exported part")
  let some (origPriv, _) := parts[2]? | throw (IO.userError "no private part")
  IO.eprintln s!"premise: toolchain module data read: private {origPriv.constNames.size}/{origPriv.constants.size} exported {origExp.constNames.size}/{origExp.constants.size}; reproduced {rePriv.constNames.size}/{rePriv.constants.size} {reExp.constNames.size}"

  let rows ← IO.mkRef (#[] : Array String)
  let extRows ← IO.mkRef (#[] : Array String)
  let cPriv ← compareLevel "private" rePriv origPriv rows extRows
  let cExp ← compareLevel "exported" reExp origExp rows extRows
  let t3 ← IO.monoNanosNow
  IO.FS.createDirAll out
  let key := mod.toString
  writeLines (out / s!"premise.{key}.tsv") (#["level\tname\tkind\tstatus\tfields"] ++ (← rows.get))
  writeLines (out / s!"premise.{key}.extensions.tsv") (#["level\textension\treproduced\toriginal\tstatus"] ++ (← extRows.get))
  let summary := Json.mkObj [
    ("module", toJson key), ("source", toJson src.toString),
    ("is_module", toJson (Elab.HeaderSyntax.isModule header)), ("olean", toJson base.toString),
    ("imports", toJson ((Elab.HeaderSyntax.imports header).map fun i => Json.mkObj [("module", toJson i.module.toString),
      ("public", toJson i.isExported), ("meta", toJson i.isMeta), ("all", toJson i.importAll)])),
    ("commands", toJson s.commands.size), ("messages", Json.arr msgJs), ("errors", toJson nErr),
    ("options", toJson (toString opts)),
    ("private", countsJson cPriv), ("exported", countsJson cExp), ("olean_parts", Json.arr sameBytes),
    ("seconds", Json.mkObj [("import", toJson ((t1 - t0).toFloat / 1e9)),
      ("elaborate", toJson ((t2 - t1).toFloat / 1e9)), ("compare", toJson ((t3 - t2).toFloat / 1e9))])]
  writeLines (out / s!"premise.{key}.json") #[summary.compress]
  IO.println s!"PREMISE\t{key}\tprivate={(countsJson cPriv).compress}\texported={(countsJson cExp).compress}\terrors={nErr}"
  return 0

end LD.Premise

namespace LD.OleanNames

/-- A second route to a library's constant names for gate G-2 (wave E0): no environment, only the
`.olean` files below `root`, found by walking the filesystem. A module file's parts are read
together (`readModuleDataParts #[olean, olean.server, olean.private]`, the private part holds every
name); a non-module file's `.olean` alone. Writes the distinct names as sorted name keys, one per
line, and prints the counts. -/
def run (root out : System.FilePath) : IO UInt32 := do
  let files ← root.walkDir
  let oleans := (files.filter (·.extension == some "olean")).qsort (·.toString < ·.toString)
  let mut names : NameHashSet := {}
  let mut modules := 0
  for f in oleans do
    let priv := LD.Premise.partPath f .private
    let parts ← if ← priv.pathExists then
        readModuleDataParts #[f, LD.Premise.partPath f .server, priv]
      else readModuleDataParts #[f]
    let some (md, _) := parts.back? | throw (IO.userError s!"no module data in {f}")
    for n in md.constNames do names := names.insert n
    modules := modules + 1
  let keys := (names.toArray.map nameKey).qsort (· < ·)
  writeLines out keys
  IO.println s!"OLEAN_NAMES\tmodules={modules}\tnames={keys.size}"
  return 0

end LD.OleanNames
