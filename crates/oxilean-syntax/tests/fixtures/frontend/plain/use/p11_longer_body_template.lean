import Lean
def zzblo15.alts : Lean.Parser.Parser := Lean.Parser.symbol "zzilo15"
macro "zzmlo15" : command => `(@[term_parser] def zzblo15 : Lean.Parser.Parser :=
  leading_parser "zzklo15 " >> zzblo15.alts)
zzmlo15
example (zzklo15 : Nat) : Nat := zzklo15
