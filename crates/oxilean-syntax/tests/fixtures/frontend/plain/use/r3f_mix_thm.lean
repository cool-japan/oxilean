import Lean
mutual
theorem zzth : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zzt5"
end
example (zzt5 : Nat) : Nat := zzt5
