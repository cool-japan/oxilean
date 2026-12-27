import Lean
mutual
@[term_parser] nonrec def zzk21 : Lean.Parser.Parser := leading_parser "zzt21"
end
example (zzt21 : Nat) : Nat := zzt21
