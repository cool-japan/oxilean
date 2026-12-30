module
public import Lean
import Lake
section
open Lean Parser
attribute [local irreducible] Lake.instCoeHoleTerm
local macro "zzxce70 " t:Lean.Parser.Term.hole : command => `(theorem zztce70 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce70 " : term)
zzxce70 _
example (zzkce70 : Nat) : Nat := zzkce70
end
