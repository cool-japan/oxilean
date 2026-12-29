import Lean
section
open Lean Parser
unsafe def zzgrf9 : Parser := symbol "zzirf9"
@[term_parser] def zzbrf9 : Parser := leading_parser "zzkrf9 " >> zzgrf9
end
example (zzkrf9 : Nat) : Nat := zzkrf9
