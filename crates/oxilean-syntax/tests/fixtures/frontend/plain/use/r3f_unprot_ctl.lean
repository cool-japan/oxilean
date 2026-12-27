import Lean
def zzA.foo : Lean.Parser.Parser := leading_parser "zztb"
open zzA
syntax "zzs7 " foo : term
example (zzs7 : Nat) : Nat := zzs7
