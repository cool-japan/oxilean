import Lean
open Lean
-- S4l entry 5: a term template whose right side holds an `autoParam` head, in a module.
def tacStx : Syntax := dbgTrace "USER CODE: tacStx evaluated" fun _ =>
  Unhygienic.run `(tactic| rfl)

macro "ap" : term => `(autoParam (1 = 1) tacStx)
