-- W11 S4p entry 1, the wide side: `OfNat` has two parameters (the discrimination tree filters on both), so `instance : OfNat S 5` stays foreign; Lean registers the later syntax
import Lean
open Lean Parser
structure S where
  x : Nat
instance : OfNat S 5 := ⟨⟨5⟩⟩
syntax "fooO2" : term
#check fooO2
