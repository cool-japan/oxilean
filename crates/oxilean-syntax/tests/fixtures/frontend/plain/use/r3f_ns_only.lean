import Lean
mutual
def Function : Nat := 1
@[term_parser] def zzk1 : Lean.Parser.Parser := leading_parser "zz1x"
end
example (zz1x : Nat) : Nat := zz1x
mutual
def Lean.Parser : Nat := 2
@[term_parser] def zzk2 : Lean.Parser.Parser := leading_parser "zz2x"
end
example (zz2x : Nat) : Nat := zz2x
