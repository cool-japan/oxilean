import Lean
macro "zzmk" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzg1")
namespace ZzN
zzmk
end ZzN
example (zzg1 : Nat) : Nat := zzg1
