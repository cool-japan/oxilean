import Lean
open Lean

def tacStx : Syntax := dbgTrace "USER CODE: tacStx evaluated" fun _ =>
  Unhygienic.run `(tactic| rfl)

def f (h : @autoParam (1 = 1) tacStx) : Nat := 1

example : Nat := f
