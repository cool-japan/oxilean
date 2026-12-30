module
public import Lean
import Lake
namespace Zzn
open Lean Parser
set_option allowUnsafeReducibility true in
attribute [scoped irreducible] Lake.instCoeHoleTerm
macro "zzxce71 " t:Lean.Parser.Term.hole : command => `(theorem zztce71 : (1 : Nat) = 1 := Eq.refl $t
  syntax "zzkce71 " : term)
zzxce71 _
example (zzkce71 : Nat) : Nat := zzkce71
end Zzn
