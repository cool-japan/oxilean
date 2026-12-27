import Lean
mutual
theorem Nat.add_comm : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
example (zz5 : Nat) : Nat := zz5
