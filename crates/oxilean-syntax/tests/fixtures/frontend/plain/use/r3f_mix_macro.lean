import Lean
macro "zzblock" : command => `(mutual
  theorem zzth : True := trivial
  @[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zzt6"
  end)
zzblock
example (zzt6 : Nat) : Nat := zzt6
