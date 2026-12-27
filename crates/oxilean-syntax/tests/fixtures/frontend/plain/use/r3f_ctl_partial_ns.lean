import Lean
mutual
partial def zzN.f : Nat := 1
partial def zzM.g : Nat := 2
end
open zzN in
example : Nat := 1
