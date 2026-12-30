module
public import Lean
import Lake
section
open Lean Parser
attribute [local irreducible] Lake.instCoeHoleTerm in
macro "zzxce62 " t:Lean.Parser.Term.hole : command => `(theorem zztce62 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce62 " : term)
zzxce62 _
example (zzkce62 : Nat) : Nat := zzkce62
end
