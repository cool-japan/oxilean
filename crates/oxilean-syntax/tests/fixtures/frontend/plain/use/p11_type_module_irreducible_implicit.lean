module
public import Lean
import Lake
section
open Lean Parser
attribute [local implicit_reducible] Lake.instCoeHoleTerm
macro "zzxce61 " t:Lean.Parser.Term.hole : command => `(theorem zztce61 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce61 " : term)
zzxce61 _
example (zzkce61 : Nat) : Nat := zzkce61
end
