import Lean
def zzh (n : Nat) : Nat := n
mutual
theorem zzh : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
example (zz5 : Nat) : Nat := zz5
