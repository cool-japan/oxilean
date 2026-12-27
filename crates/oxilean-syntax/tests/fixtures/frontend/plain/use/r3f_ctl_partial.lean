import Lean
mutual
partial def zzf : Nat := 1
@[term_parser] partial def zzk11 : Lean.Parser.Parser := leading_parser "zzt11"
end
example (zzt11 : Nat) : Nat := zzt11
