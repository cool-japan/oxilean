module
public import Lean
import Lake
section
open Lean Parser
set_option allowUnsafeReducibility true in
attribute [local semireducible] Lake.instCoeHoleTerm
macro "zzxce64 " t:Lean.Parser.Term.hole : command => `(theorem zztce64 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce64 " : term)
zzxce64 _
example (zzkce64 : Nat) : Nat := zzkce64
end
