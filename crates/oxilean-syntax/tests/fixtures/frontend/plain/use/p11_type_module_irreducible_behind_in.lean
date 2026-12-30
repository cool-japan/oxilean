module
public import Lean
import Lake
section
open Lean Parser
open Nat in
attribute [local irreducible] Lake.instCoeHoleTerm
macro "zzxce63 " t:Lean.Parser.Term.hole : command => `(theorem zztce63 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce63 " : term)
zzxce63 _
example (zzkce63 : Nat) : Nat := zzkce63
end
