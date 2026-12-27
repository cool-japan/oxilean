import Lean
def zzh : Nat := 1
mutual
theorem zzh : True := trivial
theorem Nat.add_comm : True := trivial
@[term_parser] def zzk1 : Lean.Parser.Parser := leading_parser "zz1x"
end
example (zz1x : Nat) : Nat := zz1x
