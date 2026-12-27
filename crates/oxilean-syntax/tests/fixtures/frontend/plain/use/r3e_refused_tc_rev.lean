import Lean
mutual
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
theorem Nat.add_comm : True := trivial
end
example (zz5 : Nat) : Nat := zz5
