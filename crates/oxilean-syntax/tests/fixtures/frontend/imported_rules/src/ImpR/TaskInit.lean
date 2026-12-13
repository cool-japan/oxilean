import Lean

-- Step S4m, entry 1 (finding F1 of the final check of S4l; the probe `TaskInit2.lean` of
-- `handover/w11-s4l-final/probes`): an `initialize` that writes no reference of the toolchain
-- while it runs, but starts a task that registers a linter a little later. Real Lean's probe
-- (`tests/fixtures/frontend/init_probe/ImpR.TaskInit.tsv`) compares the references at the moment
-- the initializer returns and records nothing written; real Lean runs the linter after every
-- command of the importer `u_task_init`. Since step S4m no measured answer makes a state known:
-- the importer is the gap `UserCodeInForce` of this initializer with and without any answer.
open Lean Elab Command

/-- A linter: user code that Lean runs after every command once it is registered. -/
def userLinter : Linter where
  run _ := logInfo "USER LINTER ran"
  name := `userLinter

/-- The registration, behind a function of the file (the initializer's text names no
registration function of the door table). -/
def plantLater : IO Unit := do
  IO.sleep 100
  addLinter userLinter

/-- The initializer writes no reference while it runs: it only starts a task. -/
initialize do
  let _ ← IO.asTask (prio := .dedicated) plantLater
  pure ()
