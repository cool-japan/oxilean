import Lean
section
open Lean Parser
macro "zzmrp16" : command => `(@[term_parser] protected def zzrp16 : Parser := leading_parser "zzkrp16 " >> ident)
zzmrp16
end
example (zzkrp16 : Nat) : Nat := zzkrp16
