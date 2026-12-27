import Lean
mutual
structure zzB.default (Inhabited : Type) where a : Nat
structure zzB extends Inhabited Nat where b : Nat
end
example : Nat := 0
