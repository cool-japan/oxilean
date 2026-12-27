import Lean
mutual
inductive zzC where | protected foo : zzC
inductive Nat.succ where | d : Nat.succ
end
def zzC.foo : Lean.Parser.Parser := leading_parser "zztc"
open zzC
syntax "zzs9 " foo : term
example (zzs9 : Nat) : Nat := zzs9
