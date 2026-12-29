import Lean
section
open Lean Parser
@[term_parser] protected def zzrp1 : Parser := leading_parser "zzkrp1 " >> ident
end
example (zzkrp1 : Nat) : Nat := zzkrp1
