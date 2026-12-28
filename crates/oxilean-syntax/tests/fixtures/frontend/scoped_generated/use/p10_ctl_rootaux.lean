import Lean
macro "zzmk" : command => `(@[term_parser] def match_1 : Lean.Parser.Parser := leading_parser "zzr1")
#guard_expr (match (3 : Nat) with | 0 => 1 | _ => 2) =~ 2
zzmk
example (zzr1 : Nat) : Nat := zzr1
