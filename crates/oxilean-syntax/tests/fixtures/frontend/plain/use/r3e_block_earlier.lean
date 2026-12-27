import Lean
def zzh (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
mutual
theorem zzh.match_1 : True := trivial
@[term_parser] def zzk : Lean.Parser.Parser := leading_parser "zz5"
end
example (zz5 : Nat) : Nat := zz5
