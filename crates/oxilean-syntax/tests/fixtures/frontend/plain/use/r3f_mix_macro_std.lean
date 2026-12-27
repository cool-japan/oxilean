import Lean
macro "zzmk" : command => `(mutual
 theorem Nat.add_comm : True := trivial
 @[term_parser] def zzk1 : Lean.Parser.Parser := leading_parser "zz1x"
end)
zzmk
example (zz1x : Nat) : Nat := zz1x
