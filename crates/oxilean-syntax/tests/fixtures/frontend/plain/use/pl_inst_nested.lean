-- W11 S4p entry 1, the wide side: only the top head of the argument counts; `Repr (List S)` (a user type under a toolchain type constructor) stays foreign; Lean registers the later syntax
import Lean
open Lean Parser
structure S where
  x : Nat
instance : Repr (List S) := ⟨fun _ _ => "L"⟩
syntax "fooN2" : term
#check fooN2
