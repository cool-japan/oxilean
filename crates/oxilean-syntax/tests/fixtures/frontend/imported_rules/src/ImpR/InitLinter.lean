import Lean

-- An `initialize` outside the closed set of `frontend::initializers` that adds a linter (step
-- S4h): real Lean's probe (`tests/fixtures/frontend/init_probe/ImpR.InitLinter.tsv`) records no
-- change of a parser table, only `info_linters` (one linter more). A linter is a function the
-- initializer stores, run after every command of an importer (`runLinters`,
-- `Lean/Elab/Command.lean`, lines 359-390): the probe does not answer for it, so the importer
-- `u_init_linter` stays the gap `UserCodeInForce` with and without the measured answers.
open Lean Elab Command
initialize addLinter { name := `impRLinter, run := fun _ => pure () }
syntax "zzlinter" : term
