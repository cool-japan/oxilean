import Lean
section
open Lean Parser
universe u
def zzru20.alts.{u} : Parser := symbol "zziru20"
@[term_parser] def zzru20 : Parser := leading_parser "zzkru20 " >> zzru20.alts
end
example (zzkru20 : Nat) : Nat := zzkru20
