import Lean
mutual
inductive zzA.b where | c : zzA.b
inductive zzA where | b : zzA
end
open zzA.b in
example : Nat := 1
