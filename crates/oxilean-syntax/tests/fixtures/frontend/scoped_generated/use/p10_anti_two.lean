import Lean
macro "zzmk" n:ident m:ident : command => `(def $n (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def $m : Lean.Parser.Parser := leading_parser "zze1")
zzmk zzf zzf.match_1
example (zze1 : Nat) : Nat := zze1
