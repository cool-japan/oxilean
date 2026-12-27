import Lean
mutual
protected inductive zzB.foo where | c : zzB.foo
inductive Nat.succ where | d : Nat.succ
end
def zzB.foo : Lean.Parser.Parser := leading_parser "zztb"
open zzB
syntax "zzs8 " foo : term
example (zzs8 : Nat) : Nat := zzs8
