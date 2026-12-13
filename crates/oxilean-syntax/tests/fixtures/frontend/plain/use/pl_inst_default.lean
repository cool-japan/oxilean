-- W11 S4o entry 1: a default instance is applied to a problem stuck on a metavariable (Lean/Elab/SyntheticMVars.lean): the numeral of a later definition takes the user type (control first); foreign always
import Lean
open Lean Parser
def nC := 65
#check (nC : Nat)
structure T where
  n : Nat
@[default_instance high] instance instOfNatT (n : Nat) : OfNat T n := ⟨⟨n⟩⟩
def nD := 65
#check (nD : Nat)
syntax "fooD" : term
#check fooD
