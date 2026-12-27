import Lean
mutual
partial def zzf : Nat := 1
@[term_parser] def zzk2 : Lean.Parser.Parser := leading_parser "zzt22"
end
example (zzt22 : Nat) : Nat := zzt22
