import Lean
mutual
nonrec def zzn1 : Nat := 1
@[term_parser] def zzk1 : Lean.Parser.Parser := leading_parser "zzt11"
end
example (zzt11 : Nat) : Nat := zzt11
