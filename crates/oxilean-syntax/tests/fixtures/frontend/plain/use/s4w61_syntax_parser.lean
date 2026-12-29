import Lean
macro "zzm" : command => `(@[term_parser] syntax (name := zzk) "zzold" : command)
zzm
example : Nat := zzold
