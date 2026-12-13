import Lean
open Lean Elab Term Tactic Meta
/-! A5 alone: a simproc stored by the toolchain attribute, run by toolchain `simp`. The check
between the simproc and the def separates the attribute's own evaluation from the run in simp. -/
def tkSimp := 1
simproc ↓ atkSp (Nat.succ _) := fun _ => do Lean.Parser.addToken "tkSimp" .global; return .continue
#check tkSimp
def dSimp : Nat.succ 2 = 3 := by simp
#check tkSimp
