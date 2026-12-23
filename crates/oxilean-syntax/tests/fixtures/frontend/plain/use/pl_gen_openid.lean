-- W11 S4v (finding B-F5): `resolveId` (`Lean/Elab/Open.lean:39-44`) finds the generated
-- `N.instReprT`; the open declaration is added and `pN` resolves through it.
namespace N
structure T where
  x : Nat
deriving Repr
syntax pN := "zzN"
end N
open N hiding instReprT
syntax "fooN" pN : term
#check fooN zzN
