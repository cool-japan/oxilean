import Lean
section
open Lean Parser
@[term_parser] private protected def zzrp4 : Parser := leading_parser "zzkrp4 " >> ident
end
example (zzkrp4 : Nat) : Nat := zzkrp4
