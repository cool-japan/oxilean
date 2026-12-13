/- Exploration helper for GD.Doors (not part of the hand-over). -/
import GD.Env
open Lean

namespace GD

unsafe def doorsProbeUnsafe (imports : Array Name) (names : Array Name) : IO UInt32 := do
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let mut nF := 0
  let mut nE := 0
  let mut nIRF := 0
  for i in [0:env.header.moduleNames.size] do
    let m : ModuleIdx := i
    for d in IR.declMapExt.getModuleIREntries env m do
      if d.isExtern then nE := nE + 1 else nIRF := nIRF + 1
    for d in IR.declMapExt.getModuleEntries env m do
      if d.isExtern then pure () else nF := nF + 1
  IO.println s!"modules={env.header.moduleNames.size} ir_fdecl={nIRF} ir_extern={nE} olean_fdecl={nF}"
  for n in names do
    let ns := n.toString (escape := false)
    if ns.startsWith "~" then
      let pat := (ns.drop 1).toString
      for i in [0:env.header.moduleNames.size] do
        let m : ModuleIdx := i
        for d in IR.declMapExt.getModuleIREntries env m do
          if ((toString d.name).splitOn pat).length > 1 then IO.println s!"{d.name}"
      continue
    match IR.findEnvDecl env n with
    | some d => IO.println s!"== {n}\n{d}"
    | none => IO.println s!"== {n}: no IR"
  return 0

@[implemented_by doorsProbeUnsafe]
opaque doorsProbe (imports : Array Name) (names : Array Name) : IO UInt32

end GD
