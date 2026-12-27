import Lean
mutual
protected def zzA.foo : Lean.Parser.Parser := leading_parser "zzta"
theorem Nat.add_comm : True := trivial
end
def zzA.foo : Lean.Parser.Parser := leading_parser "zztb"
open zzA
syntax "zzs7 " foo : term
example (zzs7 : Nat) : Nat := zzs7
