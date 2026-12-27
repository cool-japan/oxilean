import Lean
mutual
abbrev zza : Nat := 1
@[term_parser] def zzk10 : Lean.Parser.Parser := leading_parser "zzt10"
end
example (zzt10 : Nat) : Nat := zzt10
