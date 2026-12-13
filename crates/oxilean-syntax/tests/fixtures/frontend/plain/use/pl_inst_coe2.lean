-- W11 S4p entry 1, the wide side: `Coe` has two parameters, both open (a semi-out-parameter; `instCoeTCOfCoe` asks its second with an unassigned binder), so `instance : Coe String S` stays foreign; Lean registers the later syntax
import Lean
open Lean Parser
structure S where
  x : Nat
instance : Coe String S := ⟨fun _ => ⟨0⟩⟩
syntax "fooC2" : term
#check fooC2
