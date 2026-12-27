import Lean
mutual
inductive zzQ where | d : zzQ
inductive Function where | comp : Function
end
open zzQ in
example : Nat := 1
