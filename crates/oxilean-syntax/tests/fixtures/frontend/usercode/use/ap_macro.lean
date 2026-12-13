import Lean
open Lean

def tacStx : Syntax := dbgTrace "USER CODE: tacStx evaluated" fun _ =>
  Unhygienic.run `(tactic| rfl)

macro "ap" : term => `(autoParam (1 = 1) tacStx)

def f (h : ap) : Nat := 1

example : Nat := f
