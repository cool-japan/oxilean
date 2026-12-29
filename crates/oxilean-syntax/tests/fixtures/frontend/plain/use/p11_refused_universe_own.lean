import Lean
section
open Lean Parser
def zzru2.alts.{u} : Parser := symbol "zziru2"
@[term_parser] def zzru2 : Parser := leading_parser "zzkru2 " >> zzru2.alts
end
example (zzkru2 : Nat) : Nat := zzkru2
