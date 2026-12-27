import Lean
mutual
structure zzD where protected foo : Nat
inductive Nat.succ where | c : Nat.succ
end
def zzD.foo : Lean.Parser.Parser := leading_parser "zztd"
open zzD
syntax "zzs12 " foo : term
example (zzs12 : Nat) : Nat := zzs12
