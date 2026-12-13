-- W11 S4o entry 1: an instance of a TOOLCHAIN class at a user type is foreign whatever its arguments (the wide side: Lean registers the later syntax)
import Lean
open Lean Parser
structure S where
  x : Nat
instance : Inhabited S := ⟨⟨0⟩⟩
syntax "fooT" : term
#check fooT
