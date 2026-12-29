import Lean
section
open Lean Parser
def zzrp2.alts : Parser := symbol "zzirp2"
@[term_parser] protected def zzrp2 : Parser := leading_parser "zzkrp2 " >> zzrp2.alts
end
example (zzkrp2 : Nat) : Nat := zzkrp2
