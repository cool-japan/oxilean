import Lean
open Lean Meta Simp

def fooSp : Simproc := dbgTrace "USER CODE: fooSp evaluated" fun _ _ => do
  IO.println "USER CODE: fooSp ran on a term"
  return .continue

simproc_pattern% (1 + 1 : Nat) => fooSp

example : (1 + 1 : Nat) = 2 := by simp only [fooSp]
