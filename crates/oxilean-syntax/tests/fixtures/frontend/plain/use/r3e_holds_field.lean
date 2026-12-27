import Lean
mutual
structure zzS where
  b : Nat
inductive zzS.b where | c : zzS.b
end
example : Nat := 1
