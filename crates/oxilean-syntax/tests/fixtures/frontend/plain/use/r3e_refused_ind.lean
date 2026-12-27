import Lean
mutual
inductive Nat.succ where | c : Nat.succ
inductive zzQ where | d : zzQ
end
open zzQ in
example : Nat := 1
