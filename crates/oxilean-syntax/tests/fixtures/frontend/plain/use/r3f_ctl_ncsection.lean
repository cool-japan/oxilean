import Lean
noncomputable section
mutual
def zzg : Nat := 1
@[term_parser] def zzk12 : Lean.Parser.Parser := leading_parser "zzt12"
end
end
example (zzt12 : Nat) : Nat := zzt12
