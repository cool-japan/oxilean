import Lean
mutual
inductive zzA where | b : zzA
inductive zzA.b where | c : zzA.b
end
open zzA.b in
example : Nat := 1
